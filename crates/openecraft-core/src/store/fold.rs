//! The save journal of a project folder (plan 3.26 PR 2): the files of one fold, of one
//! commit or of one whole save take their places as one step. Each new file is written beside its place
//! (`<file>.tmp`) and flushed to the disk; then a journal, [`JOURNAL`], names them and is
//! flushed; then they are renamed into place, the files to remove are removed, the folders
//! are flushed and the journal goes. A crash before the journal leaves the folder as it was
//! (the temporary files are no part of the project); after it, the next open finishes the
//! step ([`recover`]). The journal names the hashes of the new files and of those they replace,
//! so a file another program changed meanwhile (a `git pull` after a crash, an older version)
//! stays as it is. A rename or a removal that another program refuses for a moment (a
//! virus scanner, a search indexer, a sync client) is tried again with a growing wait
//! ([`Retry`]). Folder flushes are as good as the file system offers
//! ([`fsys::flush_unsupported`]); Windows cannot flush a folder.
//!
//! A host under the lease of a share ([`lease`]) stages its steps in its fence `.save/<n>/`
//! instead ([`apply_staged`], plan 3.26 PR 5c): a host whose fence a new host moved aside
//! changes no file more, also in the middle of a repair ([`recover_as`]). Its journal is
//! [`STAGED`], which programs before staged saves do not finish as a step of their own. On a local disk, where the lock of the operating system guards the
//! folder, the steps stay beside their places (the plan's amendment with PR 5c).

use super::lease;
use crate::error_kind::{coded, ErrorKind};
use crate::fsys::{self, FileSystem};
use crate::parallel::par_map;
use crate::storage::stamps;
use openecraft_i18n::{io_error, tr_fmt};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The folder of the files of a save in progress in a project folder (no part of the project).
pub const DIR: &str = ".save";
/// The journal of a step, in [`DIR`].
pub const JOURNAL: &str = ".save/fold.json";
/// The journal of a step staged in the fence of its host ([`apply_staged`]): another name
/// than [`JOURNAL`], which programs before staged saves finish as a step beside its places.
pub const STAGED: &str = ".save/staged.json";
/// The file whose lock a program holds while it writes the folder ([`turn`]). It is empty and stays; only the lock counts.
pub const TURN: &str = ".save/turn";
/// How often the lock of [`TURN`] is asked for and the pause between: 10 s in all.
const TURN_TRIES: (u32, Duration) = (400, Duration::from_millis(25));
/// As [`TURN_TRIES`] for [`turn_of_host`]: 1 s.
const HOST_TRIES: (u32, Duration) = (40, Duration::from_millis(25));
/// The name of the journal of a staged step in the fence of its host.
const JOURNAL_NAME: &str = "fold.json";
/// The suffix of a file written beside its place.
const TMP: &str = ".tmp";

/// Whether `name` is that of a file a step makes in the fence of its host: a file to write
/// (`w<i>`), one to remove (`r<i>`) or its journal.
pub(crate) fn is_staged_name(name: &str) -> bool {
    name == JOURNAL_NAME || name.strip_prefix(['w', 'r']).is_some_and(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit()))
}

/// How often a rename or a removal refused by another program is tried, and the first wait,
/// doubled after every try.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retry {
    pub tries: u32,
    pub first: Duration,
}

impl Default for Retry {
    /// 6 tries, 20 ms to 320 ms apart: about 0.6 s in all.
    fn default() -> Retry {
        Retry { tries: 6, first: Duration::from_millis(20) }
    }
}

impl Retry {
    /// Runs `f` until it succeeds, fails with another error than a file held by another
    /// program, or the tries are used up.
    pub(crate) fn run(&self, mut f: impl FnMut() -> io::Result<()>) -> io::Result<()> {
        let mut wait = self.first;
        for _ in 1..self.tries.max(1) {
            match f() {
                Err(e) if fsys::held(&e) => {
                    std::thread::sleep(wait);
                    wait = wait.saturating_mul(2);
                }
                done => return done,
            }
        }
        f()
    }
}

/// The right to write the folder ([`turn`]), given back when it is dropped.
#[derive(Default)]
pub struct Turn {
    _held: Option<Box<dyn Send>>,
    /// Another program has it: [`turn_of_host`] went on without.
    busy: bool,
}

/// Waits until no other program writes the project folder `dir`: whoever commits, saves, repairs or finishes a step holds
/// the turn from its look at the files to its last rename, so that two programs never both find a file unchanged and write
/// it. The lock is one of the operating system, which gives it back when a program dies. An error after 10 s. Where the
/// file system has no locks, or the folder takes no file, the look right before the journal ([`apply_over`]) is all there
/// is.
pub fn turn(fs: &dyn FileSystem, dir: &Path) -> Result<Turn, String> {
    turn_within(fs, dir, TURN_TRIES)
}

/// [`turn`] for the host of a share, whose lease keeps other hosts out: programs without a lease write under the turn alone.
/// One that keeps it for more than a second, as a computer that sleeps, holds up no host, unless it stands in the middle of
/// its step: that is an error, the files are its own until it ends.
pub fn turn_of_host(fs: &dyn FileSystem, dir: &Path) -> Result<Turn, String> {
    match turn_within(fs, dir, HOST_TRIES) {
        Err(e) if fs.is_file(&dir.join(JOURNAL)) => Err(e),
        turn => Ok(turn.unwrap_or(Turn { _held: None, busy: true })),
    }
}

impl Turn {
    /// [`recover_as`] by who has this turn; without it only a staged step is finished, as the other journal is that of a step
    /// another program is making.
    pub fn recover_as(&self, fs: &dyn FileSystem, dir: &Path, own: Option<u64>, retry: &Retry) -> Result<Option<Repaired>, String> {
        if self.busy { repair_one(fs, dir, STAGED, Some(own), retry) } else { recover_as(fs, dir, own, retry) }
    }
}

/// How long after its last write a journal counts as that of a program still writing, where the file system has no locks.
const FRESH: Duration = Duration::from_secs(5);

/// Whether the journal of `dir` was written less than [`FRESH`] ago, by the clock of its file system.
fn fresh_journal(fs: &dyn FileSystem, dir: &Path) -> bool {
    let Some(made) = fs.stat(&dir.join(JOURNAL)).ok().and_then(|stat| stat.modified) else { return false };
    stamps::now(fs, dir).is_some_and(|now| now.duration_since(made).unwrap_or_default() < FRESH)
}

fn turn_within(fs: &dyn FileSystem, dir: &Path, (tries, pause): (u32, Duration)) -> Result<Turn, String> {
    if fs.create_dir_all(&dir.join(DIR)).is_err() {
        return Ok(Turn::default());
    }
    for left in (0..tries).rev() {
        match fs.try_hold(&dir.join(TURN)) {
            Ok(Some(held)) => return Ok(Turn { _held: Some(held), busy: false }),
            Ok(None) if left > 0 => std::thread::sleep(pause),
            Ok(None) => {}
            // No locks here: a journal made just now is of a program that is writing, an older one of a stopped step.
            Err(_) if !fresh_journal(fs, dir) => return Ok(Turn::default()),
            Err(_) if left > 0 => std::thread::sleep(pause),
            Err(_) => {}
        }
    }
    Err(coded(ErrorKind::Locked, tr_fmt!("Another program is writing the project folder {} and does not finish: nothing was written. Try again", dir.display())))
}

/// What [`JOURNAL`] holds: the files written beside their places and the files to remove,
/// by their paths in the project folder, in the order the step takes, with the hashes that
/// tell whether a file is still the one the step was made for.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Entry {
    write: Vec<String>,
    remove: Vec<String>,
    /// The BLAKE3 hashes of the new files of `write`, and of those in their places before the
    /// step (empty: there was none).
    blake3: Vec<String>,
    before: Vec<String>,
    /// The hashes of the files of `remove`.
    removed: Vec<String>,
    /// The session of a step staged in its fence `.save/<n>/` ([`apply_staged`]), which holds
    /// the files of `write` as `w<i>`.
    #[serde(skip_serializing_if = "Option::is_none")]
    stage: Option<u64>,
}

impl Entry {
    /// Whether every file of the step has its hashes.
    fn hashed(&self) -> bool {
        self.blake3.len() == self.write.len() && self.before.len() == self.write.len() && self.removed.len() == self.remove.len()
    }
}

/// Why a step did not end. `journaled`: its journal is on the disk, so the next open, commit
/// or save finishes it; otherwise the folder is as it was before.
#[derive(Clone, Debug, PartialEq)]
pub struct Stopped {
    pub error: String,
    pub journaled: bool,
}

impl Stopped {
    /// The error for the user of a folder no lease guards: with a journal the step ends later all the same.
    pub(crate) fn message(self) -> String {
        if !self.journaled {
            return self.error;
        }
        crate::storage::folder::recorded(&self.error)
    }
}

impl From<String> for Stopped {
    fn from(error: String) -> Stopped {
        Stopped { error, journaled: false }
    }
}

/// Writes `writes` and removes `removes` (paths in the project folder `dir`, `/` separated)
/// as one step, in their order: all of it happens, also after a crash, or nothing. A
/// file is written to the target of a link that has its path. A step of one file needs no
/// journal: its rename is one step.
pub fn apply(fs: &dyn FileSystem, dir: &Path, writes: &[(String, Vec<u8>)], removes: &[String], retry: &Retry) -> Result<(), Stopped> {
    apply_over(fs, dir, writes, removes, &Looked::new(), retry)
}

/// What a step was made for: the hash of each file it writes or removes as it was then, by path (empty: there was none).
pub type Looked = BTreeMap<String, String>;

/// [`apply`] only while the files are as in `looked`: they are looked at a last time when the new ones are on the disk, right
/// before the journal is, from which on the step counts. An error of the kind [`ErrorKind::ChangedElsewhere`] otherwise, and
/// nothing is changed.
pub fn apply_over(fs: &dyn FileSystem, dir: &Path, writes: &[(String, Vec<u8>)], removes: &[String], looked: &Looked, retry: &Retry) -> Result<(), Stopped> {
    if writes.is_empty() && removes.is_empty() {
        return Ok(());
    }
    let paths: Vec<PathBuf> = writes.iter().map(|(rel, _)| fsys::written_path(fs, &dir.join(rel))).collect();
    for folder in paths.iter().filter_map(|p| p.parent()).collect::<BTreeSet<_>>() {
        fs.create_dir_all(folder).map_err(|e| cannot_write(folder, &e))?;
    }
    // A step that did not begin leaves nothing beside the files.
    let unstage = |error: String| {
        for path in &paths {
            let _ = fs.remove_file(&tmp_path(path));
        }
        Stopped::from(error)
    };
    // Beside their places and on the disk first: the project stays as it was until all are.
    let staged: Vec<(&PathBuf, &Vec<u8>)> = paths.iter().zip(writes.iter().map(|(_, content)| content)).collect();
    let written = par_map(&staged, |(path, content)| {
        let tmp = tmp_path(path);
        fsys::write_new(fs, &tmp, content).and_then(|()| fs.flush(&tmp)).map_err(|e| cannot_write(path, &e))
    });
    if let Some(error) = written.into_iter().find_map(Result::err) {
        return Err(unstage(error));
    }
    let hashes = |paths: &[PathBuf]| par_map(paths, |path| hash_of(fs, path)).into_iter().collect::<Result<Vec<_>, _>>();
    let gone: Vec<PathBuf> = removes.iter().map(|rel| dir.join(rel)).collect();
    let (before, removed) = hashes(&paths).and_then(|before| Ok((before, hashes(&gone)?))).map_err(unstage)?;
    let others = changed_since(looked, writes.iter().map(|(rel, _)| rel), &before) + changed_since(looked, removes, &removed);
    if others > 0 {
        return Err(unstage(super::kept_as_they_are(others)));
    }
    if writes.len() + removes.len() == 1 {
        return place(fs, dir, writes.iter().map(|(rel, _)| rel.as_str()), removes, retry).map_err(unstage);
    }
    // The names of the new files too: the journal counts on them.
    fsys::flush_folders(fs, dir, paths.iter().filter_map(|p| p.parent().map(Path::to_path_buf)));
    let path = dir.join(JOURNAL);
    let journal = || -> Result<(), String> {
        let entry = Entry {
            write: writes.iter().map(|(rel, _)| rel.clone()).collect(),
            remove: removes.to_vec(),
            blake3: writes.iter().map(|(_, content)| stamps::hash(content)).collect(),
            before,
            removed,
            stage: None,
        };
        let json = serde_json::to_vec(&entry).map_err(|e| e.to_string())?;
        fsys::write_durable(fs, &path, &json).map_err(|e| cannot_write(&path, &e))
    };
    journal().map_err(unstage)?;
    let done = place(fs, dir, writes.iter().map(|(rel, _)| rel.as_str()), removes, retry).and_then(|()| drop_journal(fs, dir, &path, retry));
    done.map_err(|error| Stopped { error, journaled: true })
}

/// How many of `rels`, whose hashes are `now`, are not as they were `looked` at.
fn changed_since<'a>(looked: &Looked, rels: impl IntoIterator<Item = &'a String>, now: &[String]) -> usize {
    rels.into_iter().zip(now).filter(|(rel, now)| looked.get(*rel).is_some_and(|then| then != *now)).count()
}

/// [`apply`] by the host of session `n` under the lease of a share (ADR 0008, "Fencing
/// without locks"): the files are written into its fence `.save/<n>/` (named `w<i>` by their
/// place in the step) and renamed into place from there, the files to remove are moved into
/// the fence and removed there, and the journal is written in the fence, renamed beside it
/// and moved back when the step is done. Every rename thus needs the fence, which is never
/// made again: once a new host moved it aside, this host changes no file more and the error
/// says it lost the lease ([`lease::lost`]). Once its journal is beside the fence, the next
/// repair finishes the step ([`Stopped::journaled`]).
pub fn apply_staged(fs: &dyn FileSystem, dir: &Path, n: u64, writes: &[(String, Vec<u8>)], removes: &[String], retry: &Retry) -> Result<(), Stopped> {
    apply_staged_over(fs, dir, n, writes, removes, &Looked::new(), retry)
}

/// [`apply_staged`] that compares the files with `looked` before the step begins, as [`apply_over`] does.
pub fn apply_staged_over(fs: &dyn FileSystem, dir: &Path, n: u64, writes: &[(String, Vec<u8>)], removes: &[String], looked: &Looked, retry: &Retry) -> Result<(), Stopped> {
    if writes.is_empty() && removes.is_empty() {
        return Ok(());
    }
    let fence = lease::fence(dir, n);
    // A failure while the fence is gone: the lease was lost.
    let fenced = |error: String| if fs.is_dir(&fence) { error } else { lease::lost(fs, dir, n).to_string() };
    if !fs.is_dir(&fence) {
        return Err(fenced(String::new()).into());
    }
    let paths: Vec<PathBuf> = writes.iter().map(|(rel, _)| fsys::written_path(fs, &dir.join(rel))).collect();
    for folder in paths.iter().filter_map(|p| p.parent()).collect::<BTreeSet<_>>() {
        fs.create_dir_all(folder).map_err(|e| Stopped::from(cannot_write(folder, &e)))?;
    }
    let staged: Vec<(PathBuf, &Vec<u8>)> = writes.iter().enumerate().map(|(i, (_, content))| (fence.join(format!("w{i}")), content)).collect();
    let unstage = || {
        for (at, _) in &staged {
            let _ = fs.remove_file(at);
        }
    };
    let written = par_map(&staged, |(at, content)| fsys::write_new(fs, at, content).and_then(|()| fs.flush(at)).map_err(|e| cannot_write(at, &e)));
    if let Some(error) = written.into_iter().find_map(Result::err) {
        unstage();
        return Err(fenced(error).into());
    }
    let mut entry = Entry { write: writes.iter().map(|(rel, _)| rel.clone()).collect(), remove: removes.to_vec(), stage: Some(n), ..Entry::default() };
    let journal = writes.len() + removes.len() > 1;
    let (path, kept) = (dir.join(STAGED), fence.join(JOURNAL_NAME));
    if journal || !looked.is_empty() {
        let hashes = |paths: &[PathBuf]| par_map(paths, |path| hash_of(fs, path)).into_iter().collect::<Result<Vec<_>, _>>();
        let gone: Vec<PathBuf> = removes.iter().map(|rel| dir.join(rel)).collect();
        match hashes(&paths).and_then(|before| hashes(&gone).map(|removed| (before, removed))) {
            Ok((before, removed)) => (entry.before, entry.removed) = (before, removed),
            Err(error) => {
                unstage();
                return Err(fenced(error).into());
            }
        }
        let others = changed_since(looked, writes.iter().map(|(rel, _)| rel), &entry.before) + changed_since(looked, removes, &entry.removed);
        if others > 0 {
            unstage();
            return Err(fenced(super::kept_as_they_are(others)).into());
        }
    }
    if journal {
        flush_folder(fs, &fence);
        entry.blake3 = writes.iter().map(|(_, content)| stamps::hash(content)).collect();
        let json = serde_json::to_vec(&entry).map_err(|e| Stopped::from(e.to_string()))?;
        let placed = fsys::write_new(fs, &kept, &json).and_then(|()| fs.flush(&kept)).and_then(|()| retry.run(|| fs.rename(&kept, &path)));
        if let Err(e) = placed {
            unstage();
            let _ = fs.remove_file(&kept);
            return Err(fenced(cannot_write(&path, &e)).into());
        }
        flush_folder(fs, &dir.join(DIR));
    }
    let journaled = |error: String| Stopped { error: fenced(error), journaled: journal };
    let all: (Vec<usize>, Vec<usize>) = ((0..writes.len()).collect(), (0..removes.len()).collect());
    place_staged(fs, dir, &fence, &entry, (&all.0, &all.1), retry, Some(&fence)).map_err(journaled)?;
    if journal {
        retry.run(|| fs.rename(&path, &kept)).map_err(|e| journaled(cannot_write(&path, &e)))?;
        let _ = fs.remove_file(&kept);
        flush_folder(fs, &dir.join(DIR));
    }
    Ok(())
}

/// What a repair finished ([`recover_as`]): the files of the step put in place or removed, and
/// those left as they were: another program changed them since the step was made, or their
/// staged bytes lost their hash.
#[derive(Debug, Default, PartialEq)]
pub struct Repaired {
    pub changed: Vec<String>,
    pub damaged: Vec<String>,
}

/// Finishes a step a crash stopped after its journal was written: none when there was none,
/// otherwise the files left as they are because another program changed them since the step
/// was made. A journal that cannot be read is refused: it was whole before the step took its first file into place, so
/// nothing tells what is missing. Only paths inside the folder are touched, whatever it names ([`confined`]). A step
/// staged under the lease of a share is left to the host ([`recover_as`]): a program that only
/// reads (a guest, a tool, a host that lost the lease) changes no file of it, also when its
/// fence was moved aside.
pub fn recover(fs: &dyn FileSystem, dir: &Path, retry: &Retry) -> Result<Option<Vec<String>>, String> {
    // A step under way in another program is finished by it.
    let _turn = if fs.is_file(&dir.join(JOURNAL)) { Some(turn(fs, dir)?) } else { None };
    repair(fs, dir, None, retry).map(|done| done.map(|r| r.damaged))
}

/// [`recover`] by a program that writes the folder: the host of session `own` under the lease
/// of a share (none: a program under the lock of the operating system, whose turn it is: [`turn`]). A step staged by a
/// host whose fence is still there is that host's to finish: left to it unless it is `own`.
/// A step of a host whose fence a new host moved aside is finished from there
/// (`.save/stale/<n>/`), each file only when it holds the hash the journal names and its place
/// still holds the file the step was made for. Under a
/// lease the repair needs the fence of `own` as a step of its own does: a file to remove and
/// the journal are moved into it and removed there, and a staged file renamed into place is
/// gone from where a later host would find it, so a host that lost the lease in the middle
/// of a repair removes nothing of the host after it. None when no step was finished.
pub fn recover_as(fs: &dyn FileSystem, dir: &Path, own: Option<u64>, retry: &Retry) -> Result<Option<Repaired>, String> {
    repair(fs, dir, Some(own), retry)
}

/// [`recover`] (`writer` none) and [`recover_as`] (`writer`: the session it writes as): the
/// journal of a step beside its places, then that of a staged step.
fn repair(fs: &dyn FileSystem, dir: &Path, writer: Option<Option<u64>>, retry: &Retry) -> Result<Option<Repaired>, String> {
    let mut done: Option<Repaired> = None;
    for journal in [JOURNAL, STAGED] {
        if let Some(one) = repair_one(fs, dir, journal, writer, retry)? {
            let all = done.get_or_insert_with(Repaired::default);
            all.changed.extend(one.changed);
            all.damaged.extend(one.damaged);
        }
    }
    Ok(done)
}

/// [`repair`] of the journal `journal`.
fn repair_one(fs: &dyn FileSystem, dir: &Path, journal: &str, writer: Option<Option<u64>>, retry: &Retry) -> Result<Option<Repaired>, String> {
    let path = dir.join(journal);
    let bytes = match fs.read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(cannot_read(&path, &e)),
    };
    // The fence of a writer under a lease: once it is gone, the lease was lost.
    let own_fence = writer.flatten().map(|k| (k, lease::fence(dir, k)));
    let fenced = |error: String| match &own_fence {
        Some((k, fence)) if !fs.is_dir(fence) => lease::lost(fs, dir, *k).to_string(),
        _ => error,
    };
    if own_fence.as_ref().is_some_and(|(_, fence)| !fs.is_dir(fence)) {
        return Err(fenced(String::new()));
    }
    let mut repaired = Repaired::default();
    let Ok(entry) = serde_json::from_slice::<Entry>(&bytes) else {
        // A staged step is the host's, which refuses it.
        if journal == STAGED && writer.is_none() {
            return Ok(None);
        }
        return Err(tr_fmt!("The record of a stopped save of this project ({}) cannot be read: its files may be of two states. Restore the project from a backup, or delete the record when the project is complete", path.display()));
    };
    {
        if entry.write.iter().chain(&entry.remove).all(|rel| confined(rel)) {
            // The journal may come with a folder from somebody else, and so may a link that leads out of it.
            super::layout::refuse_links(fs, dir, entry.write.iter().chain(&entry.remove))?;
            let staged_in = entry.stage.map(|n| {
                let fence = lease::fence(dir, n);
                if fs.is_dir(&fence) { fence } else { dir.join(DIR).join(lease::STALE_DIR).join(n.to_string()) }
            });
            refuse_ways_out(fs, dir, &entry, staged_in.as_deref())?;
            match entry.stage {
                None => repaired.damaged = finish(fs, dir, &entry, retry).map_err(fenced)?,
                Some(n) => {
                    let Some(own) = writer else { return Ok(None) };
                    let fence = lease::fence(dir, n);
                    let from = match fs.is_dir(&fence) {
                        true if own != Some(n) => return Ok(None),
                        true => fence,
                        false => dir.join(DIR).join(lease::STALE_DIR).join(n.to_string()),
                    };
                    let aside = own_fence.as_ref().map(|(_, fence)| fence.as_path());
                    repaired.damaged = finish_staged(fs, dir, &from, &entry, retry, aside).map_err(fenced)?;
                    // What was not put in place leaves the fence of this host.
                    if own == Some(n) {
                        for i in 0..entry.write.len() {
                            let _ = fs.remove_file(&from.join(format!("w{i}")));
                        }
                    }
                }
            }
            repaired.changed = entry.write.iter().chain(&entry.remove).filter(|rel| !repaired.damaged.contains(rel)).cloned().collect();
        }
    }
    match &own_fence {
        Some((_, fence)) => {
            let kept = fence.join(JOURNAL_NAME);
            retry.run(|| fs.rename(&path, &kept)).map_err(|e| fenced(cannot_write(&path, &e)))?;
            let _ = fs.remove_file(&kept);
            flush_folder(fs, &dir.join(DIR));
        }
        // The program that made the step may run still, and have gone on with its next one.
        None if fs.read(&path).is_ok_and(|now| now == bytes) => drop_journal(fs, dir, &path, retry)?,
        None => {}
    }
    Ok(Some(repaired))
}

/// Refuses to finish the step `entry` where a link takes one of its files out of the folder `dir`, whatever its name: a
/// journal from somebody else could have any file of the user removed or written. Only a file named by the hash of its
/// content may lie elsewhere (`documents/`, `revisions/`), while the content is that. `staged`: where the new files of a
/// staged step lie. The link to remove itself leads nowhere: it is removed, not its target.
fn refuse_ways_out(fs: &dyn FileSystem, dir: &Path, entry: &Entry, staged: Option<&Path>) -> Result<(), String> {
    let out = |rel: &str| rel.match_indices('/').map(|(at, _)| at).chain([rel.len()]).map(|end| dir.join(&rel[..end])).find(|path| fs.link_target(path).is_some() && ends_outside(fs, dir, path));
    // A file that is not there (any more) is neither written nor removed.
    let named = |rel: &str, source: &Path| fs.read(source).map_or_else(|e| e.kind() == io::ErrorKind::NotFound, |content| named_by_hash(rel, &content));
    for (i, rel) in entry.write.iter().enumerate() {
        let source = staged.map_or_else(|| tmp_path(&fsys::written_path(fs, &dir.join(rel))), |from| from.join(format!("w{i}")));
        if let Some(link) = out(rel).filter(|_| !named(rel, &source)) {
            return Err(crate::storage::link_refused(fs, &link));
        }
    }
    for rel in &entry.remove {
        let folder = rel.rsplit_once('/').map_or("", |(folder, _)| folder);
        if let Some(link) = out(folder).filter(|_| !folder.is_empty() && !named(rel, &dir.join(rel))) {
            return Err(crate::storage::link_refused(fs, &link));
        }
    }
    Ok(())
}

/// Whether `rel` is a file of `documents/` or `revisions/` and `content` what its name is the hash of.
fn named_by_hash(rel: &str, content: &[u8]) -> bool {
    let hash = rel.rsplit('/').next().and_then(|name| name.split('.').next()).unwrap_or_default();
    match rel.split('/').next() {
        Some("documents") => hash == crate::storage::sha256(content),
        Some("revisions") => hash == stamps::hash(content),
        _ => false,
    }
}

/// [`fsys::leads_out`], also for the link `path` to a file or folder that is not there yet, which a write would make.
fn ends_outside(fs: &dyn FileSystem, dir: &Path, path: &Path) -> bool {
    if fs.exists(path) {
        return fsys::leads_out(fs, dir, path);
    }
    let target = fsys::written_path(fs, path);
    let there = target.ancestors().skip(1).find_map(|folder| fs.canonicalize(folder).ok());
    let root = fs.canonicalize(dir).ok();
    !matches!((there, root), (Some(there), Some(root)) if there.starts_with(&root))
}

/// Puts the files of `entry` that are not in place yet there, and returns those left as they
/// are ([`left_to_do`]).
fn finish(fs: &dyn FileSystem, dir: &Path, entry: &Entry, retry: &Retry) -> Result<Vec<String>, String> {
    if !entry.hashed() {
        // A journal without hashes (a build of the development).
        place(fs, dir, entry.write.iter().map(String::as_str), &entry.remove, retry)?;
        return Ok(Vec::new());
    }
    let (writes, removes, kept) = left_to_do(fs, dir, entry, |_, path| tmp_path(path))?;
    let removes: Vec<String> = removes.into_iter().map(|i| entry.remove[i].clone()).collect();
    place(fs, dir, writes.into_iter().map(|i| entry.write[i].as_str()), &removes, retry)?;
    Ok(kept)
}

/// [`finish`] of a step staged in a fence, now at `from`, by the host with the fence `aside`.
/// A journal without all hashes tells nothing of the files in place: all of them stay.
fn finish_staged(fs: &dyn FileSystem, dir: &Path, from: &Path, entry: &Entry, retry: &Retry, aside: Option<&Path>) -> Result<Vec<String>, String> {
    if !entry.hashed() {
        return Ok(entry.write.iter().chain(&entry.remove).cloned().collect());
    }
    let (writes, removes, kept) = left_to_do(fs, dir, entry, |i, _| from.join(format!("w{i}")))?;
    place_staged(fs, dir, from, entry, (&writes, &removes), retry, aside)?;
    Ok(kept)
}

/// See [`left_to_do`]: the places in `write` and in `remove`, the files that stay.
type LeftToDo = (Vec<usize>, Vec<usize>, Vec<String>);

/// What a repair of the step `entry` has left to do: the places in `write` and in `remove`, as
/// far as each file is still the one the step was made for and the new file (`staged`, by its
/// place in the step and its path) is whole, and the files that stay as they are. The graphics
/// of a page stay with its page. When files of the project stay, so do those of the journal
/// (the folded number, the record of the hashes): its lines are not all in the files.
fn left_to_do(fs: &dyn FileSystem, dir: &Path, entry: &Entry, staged: impl Fn(usize, &Path) -> PathBuf) -> Result<LeftToDo, String> {
    let of_journal = |rel: &str| rel.strip_prefix(super::journal::DIR).is_some_and(|rest| rest.starts_with('/'));
    let (mut writes, mut kept): (Vec<usize>, Vec<String>) = (Vec::new(), Vec::new());
    for (i, ((rel, new), before)) in entry.write.iter().zip(&entry.blake3).zip(&entry.before).enumerate() {
        let path = fsys::written_path(fs, &dir.join(rel));
        let source = staged(i, &path);
        // The staged file first: a program that still runs may move it meanwhile.
        let whole = hash_of(fs, &source)? == *new;
        let now = hash_of(fs, &path)?;
        if now == *new {
            if whole {
                let _ = fs.remove_file(&source);
            }
        } else if whole && now == *before {
            writes.push(i);
        } else if !of_journal(rel) {
            kept.push(rel.clone());
        }
    }
    let page = |rel: &str| rel.strip_prefix("pages/").and_then(|file| file.split('.').next()).map(str::to_string);
    let theirs: BTreeSet<String> = kept.iter().filter_map(|rel| page(rel)).collect();
    writes.retain(|&i| {
        let rel = &entry.write[i];
        let stays = page(rel).is_some_and(|page| theirs.contains(&page));
        if stays {
            kept.push(rel.clone());
        }
        !stays
    });
    let mut removes = Vec::new();
    for (i, (rel, before)) in entry.remove.iter().zip(&entry.removed).enumerate() {
        let now = hash_of(fs, &dir.join(rel))?;
        if now.is_empty() {
            continue;
        }
        if now == *before {
            removes.push(i);
        } else {
            kept.push(rel.clone());
        }
    }
    if !kept.is_empty() {
        writes.retain(|&i| !of_journal(&entry.write[i]));
    }
    Ok((writes, removes, kept))
}

/// Removes the journal `path` of a step that is in place; another program may have done it already.
fn drop_journal(fs: &dyn FileSystem, dir: &Path, path: &Path, retry: &Retry) -> Result<(), String> {
    match retry.run(|| fs.remove_file(path)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(cannot_write(path, &e)),
        _ => {}
    }
    flush_folder(fs, &dir.join(DIR));
    Ok(())
}

/// The hash of the file `path`, empty when there is none.
fn hash_of(fs: &dyn FileSystem, path: &Path) -> Result<String, String> {
    match fs.read(path) {
        Ok(bytes) => Ok(stamps::hash(&bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(cannot_read(path, &e)),
    }
}

/// Renames the written files into place and removes the others, then flushes their folders
/// (the second part of a step; it may be repeated).
fn place<'a>(fs: &dyn FileSystem, dir: &Path, writes: impl Iterator<Item = &'a str>, removes: &[String], retry: &Retry) -> Result<(), String> {
    let mut folders = BTreeSet::new();
    for rel in writes {
        let path = fsys::written_path(fs, &dir.join(rel));
        let tmp = tmp_path(&path);
        match retry.run(|| fs.rename(&tmp, &path)) {
            // Moved before a crash.
            Err(e) if e.kind() == io::ErrorKind::NotFound && fs.exists(&path) => {}
            done => done.map_err(|e| cannot_write(&path, &e))?,
        }
        folders.extend(path.parent().map(Path::to_path_buf));
    }
    for rel in removes {
        let path = dir.join(rel);
        match retry.run(|| fs.remove_file(&path)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(cannot_write(&path, &e)),
            _ => {}
        }
        folders.extend(path.parent().map(Path::to_path_buf));
    }
    fsys::flush_folders(fs, dir, folders);
    Ok(())
}

/// Renames the files of the staged step `entry` from `from` (the fence of its host, or where
/// a new host moved it) into place and removes the others, then flushes their folders; `todo`:
/// the places in `write` and in `remove` of those still to do. `aside`: the fence of the host
/// that writes, which a file to remove is moved into first, so that the removal needs the fence
/// (none: a program under the lock of the operating system removes it where it is).
fn place_staged(fs: &dyn FileSystem, dir: &Path, from: &Path, entry: &Entry, todo: (&[usize], &[usize]), retry: &Retry, aside: Option<&Path>) -> Result<(), String> {
    let mut folders = BTreeSet::new();
    for &i in todo.0 {
        let path = fsys::written_path(fs, &dir.join(&entry.write[i]));
        retry.run(|| fs.rename(&from.join(format!("w{i}")), &path)).map_err(|e| cannot_write(&path, &e))?;
        folders.extend(path.parent().map(Path::to_path_buf));
    }
    for &i in todo.1 {
        let path = dir.join(&entry.remove[i]);
        match aside {
            Some(fence) => {
                let aside = fence.join(format!("r{i}"));
                match retry.run(|| fs.rename(&path, &aside)) {
                    Ok(()) => {
                        let _ = fs.remove_file(&aside);
                    }
                    // Gone already; with the fence gone the lease was lost.
                    Err(e) if e.kind() == io::ErrorKind::NotFound && fs.is_dir(fence) => {}
                    Err(e) => return Err(cannot_write(&path, &e)),
                }
            }
            None => match retry.run(|| fs.remove_file(&path)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(cannot_write(&path, &e)),
                _ => {}
            },
        }
        folders.extend(path.parent().map(Path::to_path_buf));
    }
    fsys::flush_folders(fs, dir, folders);
    Ok(())
}

/// Flushes a folder as far as the file system can; a failure costs only the durability of
/// the names in it against a power cut, never the step.
fn flush_folder(fs: &dyn FileSystem, folder: &Path) {
    let _ = fs.flush(folder);
}

/// A relative path inside the project folder: no root, no drive, no `.` or `..`. `\` and `:`
/// are characters of a name outside Windows.
fn confined(rel: &str) -> bool {
    !rel.is_empty() && rel.split('/').all(|part| !part.is_empty() && part != "." && part != ".." && !(cfg!(windows) && part.contains(['\\', ':'])))
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(TMP);
    tmp.into()
}

fn cannot_read(path: &Path, e: &io::Error) -> String {
    tr_fmt!("Cannot read {}: {}", path.display(), io_error(e))
}

fn cannot_write(path: &Path, e: &io::Error) -> String {
    tr_fmt!("Cannot write {}: {}", path.display(), io_error(e))
}

#[cfg(test)]
mod tests;
