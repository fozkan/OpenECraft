//! The split format on disk: a project folder with the index file (`<name>.oecp`)
//! and the folders `pages`, `data` and `files` next to it. Other files of the folder
//! are left alone; a folder without a `.gitattributes` gets one, so that git leaves
//! the files as they are.
//!
//! A project has thousands of files, so what a save costs is counted in files:
//!
//! - A save writes the files that changed and removes those of deleted pages and
//!   records. A working copy that remembers the files as it read them ([`Tracked`])
//!   neither reads the folder again nor writes a page it did not change, and it
//!   tells its own changes from those of another program (git, another editor).
//! - A save is one step: the changed files are written next to the old ones, a
//!   journal names them, and only then they take their places. A crash before the
//!   journal leaves the project as it was; after it, the next access finishes the
//!   save. What a step needs is flushed to the disk before the next one: the new files
//!   before the journal, the journal before the renames, the folders of the renames and
//!   removals before the journal goes. So a power cut is as a crash, and a save that
//!   returned is on the disk (folders as far as the file system can flush them).
//! - Files are found with the times and sizes the folder listing gives ([`stamps`]), and
//!   read and written on all threads.

use super::stamps::{self, Listed, Stamp, Table};
use super::{graphics, join, split, split_in, split_since_in, Files, EMBEDDED, INDEX, INDEX_EXT};
use crate::archive::Conversion;
use crate::fsys::{self, FileSystem};
use crate::model::Project;
use crate::parallel::par_map;
use openecraft_i18n::{io_error, tr, tr_fmt};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Folders of the format next to the index.
const FOLDERS: [&str; 3] = ["pages", "data", "files"];
const TMP: &str = ".tmp";
/// Names the files of a save that are written but not in their places yet.
pub const JOURNAL: &str = ".oecp-save";
/// Written into a project folder that has none: git must not convert line ends (a
/// saved project would differ from its files, embedded files would be damaged) and
/// merges the JSON files with the merge driver, once it is set up (`merge`).
const ATTRIBUTES_FILE: &str = ".gitattributes";
const ATTRIBUTES: &str = "# OpenECraft split project: no conversion of line ends, merged record by record\n# (git config merge.openecraft.driver, see docs/command-line.md).\n*.oecp -text merge=openecraft\npages/*.json -text merge=openecraft\ndata/**/*.json -text merge=openecraft\nfiles/** binary\n";

/// Written with it: the journal and the temporary files of a save are no part of
/// the project.
const IGNORE_FILE: &str = ".gitignore";
const IGNORE: &str = "# OpenECraft: files of a save in progress\n.oecp-save\n.oecp-save.tmp\n*.tmp\n";

/// The path names the index of a split project.
pub fn is_index(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(INDEX_EXT))
}

/// Where a split project saved as `chosen` goes: there, if the folder is empty or
/// holds this project already, otherwise into a new folder named like the project (a
/// split project needs a folder of its own).
pub fn place(chosen: &Path) -> PathBuf {
    let fs = fsys::Native;
    let mut index = chosen.to_path_buf();
    if !is_index(chosen) {
        index.as_mut_os_string().push(format!(".{INDEX_EXT}"));
    }
    let dir = folder(&index);
    let free = fs.is_file(&index) || fs.list(dir).map_or(true, |entries| entries.is_empty());
    match (free, index.file_stem(), index.file_name()) {
        (false, Some(stem), Some(name)) => dir.join(stem).join(name),
        _ => index,
    }
}

/// The files of a split project among those of a folder the user picked (a browser
/// hands over a folder as paths below it, separated by `/`): the index named like
/// `index` nearest to the top (any index if none is), and the files of the format
/// next to it, each with its name in [`Files`]. Hidden folders (`.git`) are skipped.
/// A folder with the journal of a stopped save ([`JOURNAL`] next to the index) is
/// refused: only the desktop program finishes that save.
pub fn pick(index: &str, paths: &[String]) -> Result<Vec<(usize, String)>, String> {
    let file_name = |path: &str| path.rsplit('/').next().unwrap_or(path).to_string();
    let depth = |at: usize| paths[at].matches('/').count();
    let indexes: Vec<usize> = (0..paths.len()).filter(|&at| is_index(Path::new(&paths[at])) && !paths[at].split('/').any(|part| part.starts_with('.'))).collect();
    let named: Vec<usize> = indexes.iter().copied().filter(|&at| file_name(&paths[at]).eq_ignore_ascii_case(&file_name(index))).collect();
    let candidates = if named.is_empty() { indexes } else { named };
    let Some(top) = candidates.iter().map(|&at| depth(at)).min() else {
        return Err(tr("The folder holds no split project (.oecp file).").to_string());
    };
    let found: Vec<usize> = candidates.into_iter().filter(|&at| depth(at) == top).collect();
    if found.len() > 1 {
        return Err(tr("The folder holds several split projects: choose the folder of one of them.").to_string());
    }
    let at = found[0];
    let dir = paths[at].rsplit_once('/').map(|(dir, _)| format!("{dir}/")).unwrap_or_default();
    if paths.iter().any(|path| path.strip_prefix(&dir) == Some(JOURNAL)) {
        return Err(save_stopped());
    }
    let mut picked = vec![(at, INDEX.to_string())];
    for (i, path) in paths.iter().enumerate() {
        if let Some(name) = path.strip_prefix(&dir).filter(|name| i != at && *name != INDEX && confined(name)) {
            picked.push((i, name.to_string()));
        }
    }
    Ok(picked)
}

/// The path of the index among the files of a picked folder and the files of its
/// project (see [`pick`]).
pub fn read_picked(index: &str, files: Vec<(String, Vec<u8>)>) -> Result<(String, Files), String> {
    let paths: Vec<String> = files.iter().map(|(path, _)| path.clone()).collect();
    let names = pick(index, &paths)?;
    let found = names.first().map(|(at, _)| paths[*at].clone()).unwrap_or_default();
    let mut contents: Vec<Option<Vec<u8>>> = files.into_iter().map(|(_, content)| Some(content)).collect();
    Ok((found, names.into_iter().filter_map(|(at, name)| Some((name, contents[at].take()?))).collect()))
}

/// A save of the project in the folder was stopped and has not been finished.
pub fn save_stopped() -> String {
    tr("A save of this project was stopped before it was finished. Open the project once in the desktop program, which finishes the save, then open it here again.").to_string()
}

/// Files that another program changed in the folder and the open project changed too.
pub fn changed_by_both(names: &[&str]) -> String {
    let more = if names.len() > 5 { ", \u{2026}" } else { "" };
    let text = tr_fmt!("Changed in the project folder by another program and also in the open project: {}{}. Save the project under another name, or open it again and repeat the changes", names.iter().take(5).copied().collect::<Vec<_>>().join(", "), more);
    crate::error_kind::coded(crate::error_kind::ErrorKind::ChangedElsewhere, text)
}

/// The files this version writes of the project of `files` if they differ from them in their
/// form only (`storage::form_only`: an older layout, no conversion; none otherwise): a save that
/// would write one of them unchanged changes only its form.
pub fn reformed(files: &Files) -> Files {
    let (index, structures) = (files.get(INDEX).map(Vec::as_slice), files.get(STRUCTURES).map(Vec::as_slice));
    if !super::older(index) {
        return Files::new();
    }
    match join(files) {
        Ok((prj, _)) if super::form_only(index, structures, &prj) => {
            let mut reformed = split_in(&prj, &|name| files.contains_key(name)).unwrap_or_default();
            reformed.retain(|name, _| super::only_reformed(index, name));
            reformed
        }
        _ => Files::new(),
    }
}

/// The file of the structure rows.
const STRUCTURES: &str = "data/structures.json";

/// What a save of the files `new` changes in a folder that holds `old`: the names of
/// the files to write (new or changed) and of those to remove.
pub fn changes(old: &Files, new: &Files) -> (Vec<String>, Vec<String>) {
    let writes = new.iter().filter(|(name, content)| old.get(*name) != Some(content)).map(|(name, _)| name.clone()).collect();
    let removes = old.keys().filter(|name| !new.contains_key(*name)).cloned().collect();
    (writes, removes)
}

/// The files of a project folder as a working copy knows them: as they were when it
/// read the project or last saved it, and the project it saved. A save compares the
/// folder and the project with them.
///
/// It can be stored with a session that is restored later (the editor keeps the
/// project between runs): the files may change while the program is closed, and
/// only the stamps of the time the project was read tell that. The stamps are stored
/// under `stamps`; those of a version before BLAKE3 (SHA-256, under `files`) are kept
/// and compared once by SHA-256 at the next save ([`Tracked::migrated`]). A version
/// before finds no `files` in the stored form of this one: to it the files are unknown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tracked {
    index: PathBuf,
    #[serde(rename = "stamps")]
    files: Table,
    /// The stamps of a version before, with SHA-256 hashes.
    #[serde(rename = "files", skip_serializing_if = "BTreeMap::is_empty")]
    sha256: Table,
    /// The project of the last save: what equals it needs no writing. None after
    /// reading, as a project that was read may differ from its files (conversions).
    #[serde(skip)]
    last: Option<Project>,
    /// The files another program had changed at the last save.
    #[serde(skip)]
    foreign: BTreeSet<String>,
    /// Why the last save is recorded in its journal but not finished ([`Tracked::pending`]).
    #[serde(skip)]
    pending: Option<String>,
    /// What the last read or save found out of order and dealt with ([`Tracked::notes`]).
    #[serde(skip)]
    notes: Vec<String>,
    /// Files of an older layout that were read without a conversion (`storage::form_only`):
    /// the hashes of the files this version writes of the project as it was read. A file the
    /// first save changes only in its form was not changed by the user. Stored with the
    /// stamps: the first save may come in a later run.
    #[serde(rename = "reformed_stamps", skip_serializing_if = "BTreeMap::is_empty")]
    reformed: BTreeMap<String, String>,
    /// `reformed` of a version before, with SHA-256 hashes.
    #[serde(rename = "reformed", skip_serializing_if = "BTreeMap::is_empty")]
    reformed_sha256: BTreeMap<String, String>,
    /// The files of the last save that did not take their place while it is [`Tracked::pending`]. Stored with the stamps:
    /// a later run may finish it.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    unfinished: BTreeMap<String, Unfinished>,
    /// The files a save that was pending did not put in place, which `last` has all the same, each with the content its
    /// changes count from where that is known (group files).
    #[serde(skip)]
    unplaced: BTreeMap<String, Option<Vec<u8>>>,
}

/// A file that did not take its place yet in a save that is recorded: another program may write it before.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Unfinished {
    /// The hash of the file the save wrote; none for one it removes.
    wrote: Option<String>,
    /// What was known of the file before the save.
    was: Option<Stamp>,
    /// The content of a group file the save was made from.
    #[serde(skip)]
    before: Option<Vec<u8>>,
}

impl Unfinished {
    /// The file `name` at `path` is as the save wrote it, or gone if it removes it.
    fn is_in_place(&self, fs: &dyn FileSystem, path: &Path, name: &str) -> Result<bool, String> {
        match fs.read(path) {
            Ok(content) => Ok(self.wrote.as_ref() == Some(&hash(name, &content))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(self.wrote.is_none()),
            Err(e) => Err(cannot_read(path, &e)),
        }
    }
}

impl Tracked {
    /// For a project whose files were not seen when it was read (a session restored
    /// without its stamps): nothing is known, so a save overwrites no file that
    /// differs from the project, and names those files.
    pub fn unknown(index: &Path) -> Tracked {
        Tracked { index: index.to_path_buf(), ..Default::default() }
    }

    /// The files are those of the project of this index file.
    pub fn is_for(&self, index: &Path) -> bool {
        self.index == index
    }

    /// The files another program had changed at the last save ([`Saved::foreign`]):
    /// what [`super::take_over`] takes from the project read again.
    pub fn foreign(&self) -> &BTreeSet<String> {
        &self.foreign
    }

    /// The last save is recorded and on the disk, but a file did not take its place (another program holds it): why.
    /// The next access to the folder finishes it; the files known are those it leaves.
    pub fn pending(&self) -> Option<&str> {
        self.pending.as_deref()
    }

    /// What the last read or save found out of order and dealt with, for the user: a stopped save finished without the
    /// files another program changed or given up, a file beside the project that could not be written.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// [`Tracked::notes`], each told once.
    pub fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    /// Once [`recover`] ended a save that was pending: a file that is not as the save wrote it (another program's, or
    /// the one of before after a save given up) is known as it was before the save, so that what the save
    /// changed in it still counts as changed here.
    fn settle(&mut self, fs: &dyn FileSystem) -> Result<(), String> {
        let mut unplaced = Vec::new();
        for (name, file) in &self.unfinished {
            if !file.is_in_place(fs, &file_path(folder(&self.index), &self.index, name), name)? {
                unplaced.push(name.clone());
            }
        }
        for name in unplaced {
            let Unfinished { was, before, .. } = self.unfinished.remove(&name).unwrap_or_default();
            match was {
                Some(stamp) => self.files.insert(name.clone(), stamp),
                None => self.files.remove(&name),
            };
            self.unplaced.insert(name, before);
        }
        self.unfinished.clear();
        self.pending = None;
        Ok(())
    }

    /// Puts `notes` of a step before the read ([`ready`]) before its own.
    pub(crate) fn note_first(&mut self, mut notes: Vec<String>) {
        notes.append(&mut self.notes);
        self.notes = notes;
    }

    /// Tells the content of the files known from any other: a hash of their names and hashes.
    pub fn fingerprint(&self) -> String {
        let all: String = self.files.iter().map(|(name, stamp)| format!("{name}\n{}\n", stamp.hash)).collect();
        stamps::hash(all.as_bytes())
    }

    /// The stamps of a version before BLAKE3 as stamps of this one, against the files as
    /// they are now and those of `prj`: a file whose SHA-256 hash is its stamp's gets the
    /// BLAKE3 hash of that content; any other holds what another program wrote. The stamps
    /// have no time, so the check hashes every file once.
    fn migrated(&self, fs: &dyn FileSystem, prj: &Project) -> Result<Tracked, String> {
        let dir = folder(&self.index);
        let mut files = self.files.clone();
        let mut ours: Option<Files> = None;
        for (name, old) in &self.sha256 {
            let disk = fs.read(&file_path(dir, &self.index, name)).ok().filter(|content| super::sha256(content) == old.hash);
            let hash = if old.hash.is_empty() {
                String::new()
            } else if let Some(content) = disk {
                stamps::hash(&content)
            } else {
                // The file was as the project has it: the content it saved, now changed by another program.
                if ours.is_none() {
                    ours = Some(split_in(prj, &|name| self.sha256.contains_key(name))?);
                }
                match ours.as_ref().and_then(|ours| ours.get(name)).filter(|content| super::sha256(content) == old.hash) {
                    Some(content) => stamps::hash(content),
                    None => format!("sha256:{}", old.hash),
                }
            };
            files.insert(name.clone(), Stamp { hash, taken: None, ..old.clone() });
        }
        Ok(Tracked { index: self.index.clone(), files, sha256: Table::new(), last: self.last.clone(), foreign: self.foreign.clone(), reformed: self.reformed.clone(), reformed_sha256: self.reformed_sha256.clone(), ..Default::default() })
    }
}

/// What [`save_tracked`] did.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Saved {
    /// Files written or removed.
    pub changed: usize,
    /// Files another program changed since the project was read. They were left as
    /// they are: the project in memory lacks their changes until it is read again.
    pub foreign: usize,
}

/// Reads the project of an index file.
pub fn open(index: &Path) -> Result<(Project, Conversion), String> {
    open_in(&fsys::Native, index)
}

/// [`open`] on the file system `fs`.
pub(crate) fn open_in(fs: &dyn FileSystem, index: &Path) -> Result<(Project, Conversion), String> {
    open_tracked_in(fs, index).map(|(prj, conv, _)| (prj, conv))
}

/// Reads the project of an index file and remembers its files for [`save_tracked`].
pub fn open_tracked(index: &Path) -> Result<(Project, Conversion, Tracked), String> {
    open_tracked_in(&fsys::Native, index)
}

pub(crate) fn open_tracked_in(fs: &dyn FileSystem, index: &Path) -> Result<(Project, Conversion, Tracked), String> {
    let notes = recover(fs, index)?;
    // A read writes nothing: the stamps have no time and are hashed at the first save.
    let (listed, _) = list(fs, index)?;
    let read = par_map(&listed, |file| read_own(fs, file).map(|content| (file.stamp(fs, hash(&file.name, content.as_deref().unwrap_or_default()), None), content)));
    let (mut files, mut stamps) = (Files::new(), Table::new());
    for (file, read) in listed.into_iter().zip(read) {
        let (stamp, content) = read?;
        stamps.insert(file.name.clone(), stamp);
        if let Some(content) = content {
            files.insert(file.name, content);
        }
    }
    if !files.contains_key(INDEX) {
        // Missing or unreadable: say why.
        read_file(fs, index)?;
    }
    let (prj, conv) = join(&files)?;
    let index_file = files.get(INDEX).map(Vec::as_slice);
    let reformed = if super::form_only(index_file, files.get(STRUCTURES).map(Vec::as_slice), &prj) {
        split_in(&prj, &|name| files.contains_key(name))?.iter().filter(|(name, _)| super::only_reformed(index_file, name)).map(|(name, content)| (name.clone(), hash(name, content))).collect()
    } else {
        BTreeMap::new()
    };
    Ok((prj, conv, Tracked { index: index.to_path_buf(), files: stamps, reformed, notes, ..Default::default() }))
}

/// Writes the project into the folder of the index file. Returns the number of
/// files written or removed (0: the project on disk was the same).
pub fn save(index: &Path, prj: &Project) -> Result<usize, String> {
    write(index, &split(prj)?)
}

/// The files of the project of an index file.
pub fn read(index: &Path) -> Result<Files, String> {
    read_in(&fsys::Native, index)
}

/// [`read`] on the file system `fs`.
pub(crate) fn read_in(fs: &dyn FileSystem, index: &Path) -> Result<Files, String> {
    recover(fs, index)?;
    read_listed(fs, index)
}

/// Finishes a save of the project of `index` that was stopped; an error without an index to read.
/// What it noted ([`Tracked::notes`]).
pub(crate) fn ready(fs: &dyn FileSystem, index: &Path) -> Result<Vec<String>, String> {
    let notes = recover(fs, index)?;
    if fs.is_file(index) { Ok(notes) } else { read_file(fs, index).map(|_| notes) }
}

/// The names of the files of the project of `index` ([`Files`]) as they are now.
pub(crate) fn names(fs: &dyn FileSystem, index: &Path) -> Result<Vec<String>, String> {
    Ok(list(fs, index)?.0.into_iter().map(|file| file.name).collect())
}

/// The path of the file `name` of the project of `index`.
pub(crate) fn path_of(index: &Path, name: &str) -> PathBuf {
    file_path(folder(index), index, name)
}

/// The files of the project of `index` as [`read`] lists them, read without finishing a save
/// that was stopped: for tools that check the files themselves.
pub fn files_of(index: &Path) -> Result<Files, String> {
    read_listed(&fsys::Native, index)
}

/// Whether a save of the project of `index` was stopped: its journal is left next to it.
pub fn stopped_save(index: &Path) -> bool {
    fsys::Native.exists(&folder(index).join(JOURNAL))
}

/// The files [`list`] names, read in parallel.
fn read_listed(fs: &dyn FileSystem, index: &Path) -> Result<Files, String> {
    let (listed, _) = list(fs, index)?;
    let read = par_map(&listed, |file| read_own(fs, file));
    let mut files = Files::new();
    for (file, content) in listed.into_iter().zip(read) {
        if let Some(content) = content? {
            files.insert(file.name, content);
        }
    }
    if !files.contains_key(INDEX) {
        read_file(fs, index)?;
    }
    Ok(files)
}

/// The files of the project folder as they are now.
pub fn track(index: &Path) -> Result<Tracked, String> {
    track_in(&fsys::Native, index)
}

/// [`track`] on the file system `fs`.
pub(crate) fn track_in(fs: &dyn FileSystem, index: &Path) -> Result<Tracked, String> {
    recover(fs, index)?;
    Ok(Tracked { index: index.to_path_buf(), files: on_disk(fs, index, None, None)?, ..Default::default() })
}

/// Writes the changes of the project into the folder of the index file: the files
/// that differ from `tracked`. Files another program changed meanwhile stay as they
/// are ([`Saved::foreign`]); a file changed by both is not overwritten: nothing is
/// written and the files are named. Without `tracked` for this index (a new place)
/// the folder is made to hold the project, like [`save`].
pub fn save_tracked(index: &Path, prj: &Project, tracked: &mut Option<Tracked>) -> Result<Saved, String> {
    save_tracked_in(&fsys::Native, index, prj, tracked)
}

/// [`save_tracked`] on the file system `fs`.
pub(crate) fn save_tracked_in(fs: &dyn FileSystem, index: &Path, prj: &Project, tracked: &mut Option<Tracked>) -> Result<Saved, String> {
    let mut notes = recover(fs, index)?;
    settled(fs, index, tracked, &notes)?;
    super::refuse_newer_index(fs.read(index).ok().as_deref())?;
    let Some(base) = tracked.as_ref().filter(|t| t.index == index) else {
        let files = split_in(prj, &|name| fs.is_file(&folder(index).join(name)))?;
        let (changed, seen) = write_whole(fs, index, &files)?;
        let mut seen = Tracked { last: Some(prj.clone()), ..seen };
        seen.note_first(notes);
        *tracked = Some(seen);
        return Ok(Saved { changed, foreign: 0 });
    };
    let migrated;
    let base = if base.sha256.is_empty() {
        base
    } else {
        migrated = base.migrated(fs, prj)?;
        &migrated
    };
    let dir = folder(index);
    let disk = on_disk(fs, index, Some(base), stamps::now(fs, dir))?;
    // Only what differs from the project saved before is serialized. A large record keeps the
    // file of its own the folder has (`storage::split_in`), also one the stamps do not know.
    let present = |name: &str| base.files.contains_key(name) || disk.contains_key(name);
    // After a save that left files unplaced all of it: `last` has what they lack.
    let (new, kept) = split_since_in(prj, base.last.as_ref().filter(|_| base.unplaced.is_empty()), false, &present)?;
    let names: BTreeSet<&String> = base.files.keys().chain(disk.keys()).chain(new.keys()).collect();
    // The graphics file of a page that stays stays too ([`graphics::stay`]).
    let (empty, empty_hash) = (graphics::empty_file(), stamps::hash(&graphics::empty_file()));
    let stays = |name: &str| graphics::page_file(name).is_some_and(|page| new.contains_key(&page) || kept.covers(&page));
    // A group file whose last record went stays, empty ([`super::emptied_groups`]).
    let emptied = super::emptied_groups(disk.keys(), &new);
    // A record file of an older layout that holds what its group file (or the part file of its
    // number) now holds goes, also one another program wrote; one that holds other values is a
    // file changed by both.
    let ungrouped = |name: &str| -> Option<super::Ungrouped> {
        let content = fs.read(&file_path(dir, index, name)).ok()?;
        super::ungrouped(name, &content, &new)
    };
    // The files of the grouped kinds as the project saved before has them: a group file changed
    // by both is merged record by record.
    let before: Option<Files> = match &base.last {
        Some(last) if new.keys().any(|name| super::group_kind(name).is_some()) => Some(split_in(last, &present)?),
        _ => None,
    };
    let before_of = |name: &str| match base.unplaced.get(name) {
        Some(content) => content.as_deref(),
        None => before.as_ref().map(|before| before.get(name).map(Vec::as_slice).unwrap_or_default()),
    };
    let mut merged: Vec<(String, Vec<u8>)> = Vec::new();
    // What to write (content) or remove (none), files of others, files of both.
    let (mut ours, mut foreign, mut both) = (Vec::new(), BTreeSet::new(), Vec::new());
    let mut files = BTreeMap::new();
    for name in names {
        let is = disk.get(name).map(|s| &s.hash);
        // An empty graphics file of a page that stays is the project's, also one without a stamp
        // (kept by a save without stamps, or a session restored without them).
        let was = base.files.get(name).map(|s| &s.hash).or_else(|| is.filter(|is| **is == empty_hash && stays(name)));
        // What was left out is as it was. An embedded file that is new is in the
        // split, although those of the pages left out are not.
        let content = new.get(name).or_else(|| emptied.get(name)).or_else(|| (!kept.covers(name) && was.is_some() && is.is_some() && stays(name)).then_some(&empty));
        let wanted = match content {
            Some(content) => Some(hash(name, content)),
            None if kept.covers(name) => was.cloned(),
            None => None,
        };
        // Written again in the form of this version only: another program's change is kept.
        let reformed_before = || content.is_some_and(|content| base.reformed_sha256.get(name) == Some(&super::sha256(content)));
        let reformed = base.last.is_none() && wanted.is_some() && (base.reformed.get(name) == wanted.as_ref() || reformed_before());
        let kind_written = super::older_kind(name).is_some_and(|kind| super::kind_written(kind, &new));
        let old_record = if content.is_none() && is.is_some() && is != was && kind_written { ungrouped(name) } else { None };
        match (wanted.as_ref() != was, is != was) {
            // Another program's record file of an older layout: it goes if its group file holds
            // the same record, and is changed by both if that holds other values.
            (_, true) if old_record == Some(super::Ungrouped::Same) => ours.push((name, None, None)),
            (_, true) if old_record == Some(super::Ungrouped::Other) => both.push(&name[..]),
            (true, false) => ours.push((name, content, wanted.clone())),
            (false, true) => {
                foreign.insert(name.clone());
            }
            // Both made the same change.
            (true, true) if wanted.as_ref() == is => {}
            (true, true) if reformed => {
                foreign.insert(name.clone());
            }
            // A group file both changed: merged record by record from the file as we saved it;
            // the project takes theirs over when it is read again.
            (true, true) if content.is_some() && super::group_kind(name).is_some() => {
                let base_file = before_of(name);
                let theirs = fs.read(&file_path(dir, index, name)).unwrap_or_default();
                match super::merge::merge_file(name, base_file.unwrap_or_default(), content.unwrap_or(&empty), &theirs) {
                    Ok(m) if m.conflicts.is_empty() && base_file.is_some() => {
                        merged.push((name.clone(), m.content));
                        foreign.insert(name.clone());
                    }
                    _ => both.push(&name[..]),
                }
            }
            (true, true) => both.push(&name[..]),
            (false, false) => {}
        }
        // Files of others stay unknown, so that the next save leaves them again.
        let stamp = if is != was && wanted.as_ref() != is { base.files.get(name) } else { disk.get(name) };
        if let Some(stamp) = stamp {
            files.insert(name.clone(), stamp.clone());
        }
    }
    if !both.is_empty() {
        return Err(changed_by_both(&both));
    }
    check_folder(fs, dir, index)?;
    let (mut writes, mut removes) = (Vec::new(), Vec::new());
    // A merged group file keeps the stamp of before: the next save merges it again until the
    // project took it over.
    let merged_hashes: BTreeSet<&String> = merged.iter().map(|(name, _)| name).collect();
    for (name, content) in &merged {
        writes.push((name.clone(), content.as_slice(), String::new()));
    }
    for (name, content, hash) in ours {
        match content {
            Some(content) => writes.push((name.clone(), content.as_slice(), hash.unwrap_or_default())),
            // An embedded file may be used by a page another program added.
            None if !foreign.is_empty() && embedded(name) => {}
            None => removes.push(name.clone()),
        }
    }
    let recorded = commit(fs, dir, index, &writes.iter().map(|(name, content, _)| (name.as_str(), *content)).collect::<Vec<_>>(), &removes)?;
    let (pending, mut unfinished) = Recorded::parts(recorded);
    for (name, file) in &mut unfinished {
        file.was = base.files.get(name).cloned();
        file.before = before_of(name).filter(|_| super::group_kind(name).is_some()).map(<[u8]>::to_vec);
    }
    for name in &removes {
        files.remove(name);
    }
    for (name, _, hash) in writes.iter().filter(|(name, _, _)| !merged_hashes.contains(name)) {
        files.insert(name.clone(), written_stamp(fs, &file_path(dir, index, name), hash.clone(), &pending));
    }
    if !removes.is_empty() {
        tidy(fs, dir);
    }
    notes.extend(write_attributes(fs, dir));
    let changed = writes.len() + removes.len();
    let saved = Saved { changed, foreign: foreign.len() };
    *tracked = Some(Tracked { index: index.to_path_buf(), files, last: Some(prj.clone()), foreign, pending, notes, unfinished, ..Default::default() });
    Ok(saved)
}

/// Before a save or commit, after [`recover`]: what `tracked` knows of the files once a pending save ended
/// ([`Tracked::settle`]), and the `notes` of its end, which are told when the save fails too.
fn settled(fs: &dyn FileSystem, index: &Path, tracked: &mut Option<Tracked>, notes: &[String]) -> Result<(), String> {
    let Some(seen) = tracked.as_mut().filter(|t| t.index == index) else { return Ok(()) };
    seen.settle(fs)?;
    seen.notes = notes.to_vec();
    Ok(())
}

/// [`write`] with the stamps of the files written.
pub(crate) fn write_whole(fs: &dyn FileSystem, index: &Path, files: &Files) -> Result<(usize, Tracked), String> {
    // Taken before the files are compared and written: never after what it stamps.
    let _ = fs.create_dir_all(folder(index));
    let taken = stamps::now(fs, folder(index));
    let (changed, recorded, notes) = write_recorded(fs, index, files)?;
    let (pending, unfinished) = Recorded::parts(recorded);
    // The save is made: files that cannot be listed now are known by their content alone.
    let listed = if pending.is_none() { list(fs, index).ok() } else { None };
    let stamps = match listed {
        Some((listed, _)) => listed.into_iter().filter_map(|file| Some((file.name.clone(), file.stamp(fs, hash(&file.name, files.get(&file.name)?), taken)))).collect(),
        None => files.iter().map(|(name, content)| (name.clone(), Stamp { hash: hash(name, content), ..Stamp::default() })).collect(),
    };
    Ok((changed, Tracked { index: index.to_path_buf(), files: stamps, pending, notes, unfinished, ..Default::default() }))
}

/// Writes the files `write` and removes those named in `remove` in the folder of the index file, as
/// one step. Without `tracked` for this index the files count as they are now. A file another program
/// changed since stays as it is ([`Saved::foreign`]), the others are written. A file the save before could not put in
/// place has to be among them: the changes given count from the project of that save.
pub(crate) fn commit_tracked_in(fs: &dyn FileSystem, index: &Path, write: &[&Files], remove: &BTreeSet<String>, tracked: &mut Option<Tracked>) -> Result<Saved, String> {
    let mut notes = recover(fs, index)?;
    settled(fs, index, tracked, &notes)?;
    super::refuse_newer_index(fs.read(index).ok().as_deref())?;
    let dir = folder(index);
    let base = match tracked.as_ref().filter(|t| t.index == index) {
        // A file of the stamps of a version before that differs from them counts as another program's.
        Some(seen) if !seen.sha256.is_empty() => seen.migrated(fs, &Project::default())?,
        Some(seen) => Tracked { last: None, ..seen.clone() },
        None => track_in(fs, index)?,
    };
    let disk = on_disk(fs, index, Some(&base), stamps::now(fs, dir))?;
    let left = base.unplaced.keys().filter(|name| !remove.contains(*name) && !write.iter().any(|files| files.contains_key(*name)));
    let (lost, both): (Vec<&str>, Vec<&str>) = left.map(String::as_str).partition(|name| disk.get(*name).map(|now| &now.hash) == base.files.get(*name).map(|was| &was.hash));
    if !both.is_empty() {
        return Err(changed_by_both(&both));
    }
    if !lost.is_empty() {
        return Err(save_lost(&lost));
    }
    let empty_hash = stamps::hash(&graphics::empty_file());
    let mut files = base.files.clone();
    files.extend(disk.iter().filter(|(name, now)| base.files.get(*name).is_some_and(|was| was.hash == now.hash)).map(|(name, now)| (name.clone(), now.clone())));
    let (mut writes, mut removes, mut foreign) = (Vec::new(), Vec::new(), BTreeSet::new());
    let changes = write.iter().flat_map(|files| files.iter()).map(|(name, content)| (name, Some(content))).chain(remove.iter().map(|name| (name, None)));
    for (name, content) in changes {
        let is = disk.get(name).map(|stamp| &stamp.hash);
        // An empty graphics file is the project's, also one without a stamp ([`save_tracked`]).
        let was = base.files.get(name).map(|stamp| &stamp.hash).or_else(|| is.filter(|is| **is == empty_hash && graphics::page_file(name).is_some()));
        let wanted = content.map(|content| hash(name, content));
        if is == wanted.as_ref() {
            match disk.get(name) {
                Some(stamp) => files.insert(name.clone(), stamp.clone()),
                None => files.remove(name),
            };
        } else if is != was {
            foreign.insert(name.clone());
        } else {
            match content {
                Some(content) => writes.push((name.as_str(), content.as_slice())),
                None => removes.push(name.clone()),
            }
        }
    }
    // An embedded file may be used by a page another program added or changed ([`save_tracked`]).
    if disk.iter().any(|(name, now)| base.files.get(name).is_none_or(|was| was.hash != now.hash)) {
        removes.retain(|name| !embedded(name));
    }
    check_folder(fs, dir, index)?;
    let (pending, mut unfinished) = Recorded::parts(commit(fs, dir, index, &writes, &removes)?);
    for (name, file) in &mut unfinished {
        file.was = base.files.get(name).cloned();
    }
    for name in &removes {
        files.remove(name);
    }
    for (name, content) in &writes {
        files.insert(name.to_string(), written_stamp(fs, &file_path(dir, index, name), hash(name, content), &pending));
    }
    if !removes.is_empty() {
        tidy(fs, dir);
    }
    notes.extend(write_attributes(fs, dir));
    let saved = Saved { changed: writes.len() + removes.len(), foreign: foreign.len() };
    let reformed = base.reformed.iter().filter(|(name, _)| !writes.iter().any(|(written, _)| written == name)).map(|(name, hash)| (name.clone(), hash.clone())).collect();
    *tracked = Some(Tracked { index: index.to_path_buf(), files, foreign, reformed, pending, notes, unfinished, ..Default::default() });
    Ok(saved)
}

/// Makes the folder of the index file hold exactly `files`. Returns the number of
/// files written or removed.
pub fn write(index: &Path, files: &Files) -> Result<usize, String> {
    write_in(&fsys::Native, index, files)
}

/// [`write`] on the file system `fs`.
pub(crate) fn write_in(fs: &dyn FileSystem, index: &Path, files: &Files) -> Result<usize, String> {
    match write_recorded(fs, index, files)? {
        (changed, None, _) => Ok(changed),
        (_, Some(left), _) => Err(recorded(&left.why)),
    }
}

/// The message of a save that is recorded but not finished ([`Tracked::pending`]) because of `error`.
pub(crate) fn recorded(error: &str) -> String {
    tr_fmt!("{}. The save is recorded and is finished when the project is next opened or saved: close the other program that uses the file first", error)
}

/// The stamp of the file `path` a save wrote with the hash `hash`; one without a time while the save is not finished, or
/// when the file does not tell it: the save is made all the same.
fn written_stamp(fs: &dyn FileSystem, path: &Path, hash: String, pending: &Option<String>) -> Stamp {
    match fs.stat(path) {
        Ok(stat) if pending.is_none() => Stamp::written(&stat, hash),
        _ => Stamp { hash, ..Stamp::default() },
    }
}

/// [`write_in`], with why the save is not finished if it is only recorded, and the notes ([`Tracked::notes`]).
fn write_recorded(fs: &dyn FileSystem, index: &Path, files: &Files) -> Result<(usize, Option<Recorded>, Vec<String>), String> {
    let dir = folder(index);
    check_folder(fs, dir, index)?;
    let mut notes = recover(fs, index)?;
    let (listed, left) = list(fs, index)?;
    // Without an index the folder holds no project: files in `pages`, `data` and
    // `files` are someone else's and must neither be replaced nor removed. (Unless
    // a first save of this project was stopped: its journal says so.)
    if !fs.exists(index) && !listed.is_empty() && !first_save_stopped(fs, dir, index) {
        let names: Vec<&str> = listed.iter().take(3).map(|file| file.name.as_str()).collect();
        return Err(tr_fmt!("The folder {} holds files that belong to no project ({}): a split project needs a folder of its own", dir.display(), names.join(", ")));
    }
    for path in left {
        let _ = fs.remove_file(&path);
    }
    let on_disk: BTreeMap<&str, &Listed> = listed.iter().map(|file| (file.name.as_str(), file)).collect();
    let differs = |(name, content): &(&String, &Vec<u8>)| match on_disk.get(name.as_str()) {
        None => true,
        Some(file) if file.through(fs).map(|stat| stat.len) != Some(content.len() as u64) => true,
        // Embedded files are named by their content.
        Some(_) if embedded(name) => false,
        Some(file) => fs.read(&file.path).map_or(true, |old| old != **content),
    };
    // The graphics file of a page that stays stays too ([`graphics::stay`]).
    let stay = graphics::stay(listed.iter().map(|file| &file.name), files);
    let candidates: Vec<(&String, &Vec<u8>)> = files.iter().chain(&stay).collect();
    let changed = par_map(&candidates, differs);
    let writes: Vec<(&str, &[u8])> = candidates.iter().zip(changed).filter(|(_, changed)| *changed).map(|((name, content), _)| (name.as_str(), content.as_slice())).collect();
    let removes: Vec<String> = listed.iter().filter(|file| !files.contains_key(&file.name) && !stay.contains_key(&file.name)).map(|file| file.name.clone()).collect();
    let pending = commit(fs, dir, index, &writes, &removes)?;
    if !removes.is_empty() {
        tidy(fs, dir);
    }
    notes.extend(write_attributes(fs, dir));
    Ok((writes.len() + removes.len(), pending, notes))
}

fn folder(index: &Path) -> &Path {
    match index.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    }
}

/// Path of a file of the project (the index has its own name).
fn file_path(dir: &Path, index: &Path, name: &str) -> PathBuf {
    if name == INDEX {
        index.to_path_buf()
    } else {
        dir.join(name)
    }
}

/// The file a save writes for `name`: the target of a link, so that the link stays.
fn placed(fs: &dyn FileSystem, dir: &Path, index: &Path, name: &str) -> PathBuf {
    fsys::written_path(fs, &file_path(dir, index, name))
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(TMP);
    tmp.into()
}

fn cannot_read(path: &Path, e: &std::io::Error) -> String {
    tr_fmt!("Cannot read {}: {}", path.display(), io_error(e))
}

fn cannot_write(path: &Path, e: &std::io::Error) -> String {
    tr_fmt!("Cannot write {}: {}", path.display(), io_error(e))
}

fn read_file(fs: &dyn FileSystem, path: &Path) -> Result<Vec<u8>, String> {
    fs.read(path).map_err(|e| cannot_read(path, &e))
}

/// The content of a listed file; none for an embedded file that is not the project's
/// ([`super::read_embedded`]): the reader reports it missing when the project names it.
fn read_own(fs: &dyn FileSystem, file: &Listed) -> Result<Option<Vec<u8>>, String> {
    if !embedded(&file.name) {
        return read_file(fs, &file.path).map(Some);
    }
    match super::read_embedded(fs, &file.path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        content => content.map(Some).map_err(|e| cannot_read(&file.path, &e)),
    }
}

fn embedded(name: &str) -> bool {
    name.starts_with(EMBEDDED)
}

/// What tells the content of a file: its hash ([`stamps::hash`]); for an embedded file
/// its name does.
fn hash(name: &str, content: &[u8]) -> String {
    if embedded(name) {
        String::new()
    } else {
        stamps::hash(content)
    }
}

/// A file the format writes (and may remove): JSON files of pages and data,
/// embedded files named by their hash.
fn owned(name: &str) -> bool {
    match name.strip_prefix(EMBEDDED) {
        Some(file) => file.split_once('.').is_some_and(|(hash, ext)| hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) && !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric())),
        None => name.ends_with(".json"),
    }
}

/// The files of the project: the index and the files of the format in its folders,
/// with the size and time of the folder listing (no access to the files), and the
/// temporary files a crash left. A link that leads out of the folder is refused
/// ([`super::refuse_link`]), except for embedded files, which [`read_own`] checks.
fn list(fs: &dyn FileSystem, index: &Path) -> Result<(Vec<Listed>, Vec<PathBuf>), String> {
    let dir = folder(index);
    let (mut files, mut left) = (Vec::new(), Vec::new());
    super::refuse_links(fs, dir, [index.file_name().and_then(|name| name.to_str()).unwrap_or_default(), "pages", "data"])?;
    if let Ok(stat) = fs.stat(index) {
        if !stat.is_dir {
            files.push(Listed { name: INDEX.into(), path: index.to_path_buf(), stat });
        }
    }
    let mut dirs: Vec<(String, PathBuf)> = FOLDERS.iter().map(|f| (f.to_string(), dir.join(f))).filter(|(_, path)| fs.is_dir(path)).collect();
    while let Some((folder, path)) = dirs.pop() {
        for entry in fs.list(&path).map_err(|e| cannot_read(&path, &e))? {
            let name = format!("{folder}/{}", entry.name);
            // The listing goes into no linked folder: its files would be missing without a word.
            if entry.stat.is_link && !embedded(&name) && (owned(&name) || fs.is_dir(&entry.path)) {
                super::refuse_link(fs, dir, &entry.path)?;
            }
            if entry.stat.is_dir {
                dirs.push((name, entry.path));
            } else if owned(&name) {
                files.push(Listed { name, path: entry.path, stat: entry.stat });
            } else if name.strip_suffix(TMP).is_some_and(owned) {
                left.push(entry.path);
            }
        }
    }
    Ok((files, left))
}

/// The files of the folder as they are now; those that look as `known` has them
/// are not read ([`stamps::check`]). `taken`: [`stamps::now`] before, on a save.
fn on_disk(fs: &dyn FileSystem, index: &Path, known: Option<&Tracked>, taken: Option<std::time::SystemTime>) -> Result<Table, String> {
    let (listed, left) = list(fs, index)?;
    for path in left {
        let _ = fs.remove_file(&path);
    }
    let none = Table::new();
    stamps::check(fs, &listed, known.map_or(&none, |t| &t.files), taken, &|name| !embedded(name))
}

/// The files of a save that were written next to their places when it stopped.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Journal {
    /// File name of the index.
    index: String,
    /// The first save into a folder: files are written to their places, there is
    /// no project yet until the index is written.
    new: bool,
    write: Vec<String>,
    remove: Vec<String>,
    /// The hashes ([`stamps::hash`]) of the new files of `write`, of those in their places before the save (empty:
    /// there was none) and of the files of `remove`. None in the journal of an earlier version.
    blake3: Vec<String>,
    before: Vec<String>,
    removed: Vec<String>,
}

impl Journal {
    /// Whether every file of the save has its hashes.
    fn hashed(&self) -> bool {
        self.blake3.len() == self.write.len() && self.before.len() == self.write.len() && self.removed.len() == self.remove.len()
    }

    /// Its files as [`Tracked`] keeps them until it is finished.
    fn unfinished(&self) -> BTreeMap<String, Unfinished> {
        // An embedded file is known by its name ([`hash`]).
        let known = |name: &str, hash: &str| if embedded(name) { String::new() } else { hash.to_string() };
        let was = |name: &str, hash: &str| (!hash.is_empty()).then(|| Stamp { hash: known(name, hash), ..Stamp::default() });
        let written = self.write.iter().zip(&self.blake3).zip(&self.before).map(|((name, new), before)| (name.clone(), Unfinished { wrote: Some(known(name, new)), was: was(name, before), before: None }));
        let removed = self.remove.iter().zip(&self.removed).map(|(name, before)| (name.clone(), Unfinished { wrote: None, was: was(name, before), before: None }));
        written.chain(removed).collect()
    }
}

/// A save whose journal is on the disk while a file did not take its place.
struct Recorded {
    why: String,
    /// Those not in their places: what another program makes of the others comes after the save.
    files: BTreeMap<String, Unfinished>,
}

impl Recorded {
    fn parts(recorded: Option<Recorded>) -> (Option<String>, BTreeMap<String, Unfinished>) {
        recorded.map_or_else(Default::default, |r| (Some(r.why), r.files))
    }
}

/// Writes and removes files of the project as one step: all of it happens, also
/// after a crash, or nothing. The index takes its place last. Once the journal of the step is on
/// the disk the save counts: the answer then is why a file did not take its place, if one did not,
/// and the next access finishes the step ([`recover`]).
fn commit(fs: &dyn FileSystem, dir: &Path, index: &Path, writes: &[(&str, &[u8])], removes: &[String]) -> Result<Option<Recorded>, String> {
    if writes.is_empty() && removes.is_empty() {
        return Ok(None);
    }
    let folders: BTreeSet<PathBuf> = writes.iter().filter_map(|(name, _)| placed(fs, dir, index, name).parent().map(Path::to_path_buf)).collect();
    for folder in &folders {
        fs.create_dir_all(folder).map_err(|e| cannot_write(folder, &e))?;
    }
    // A folder without an index holds no project yet: there is nothing to keep
    // whole, the files are written to their places and the index last, once they are on the disk.
    if !fs.exists(index) && removes.is_empty() {
        let started = Journal { index: index.file_name().unwrap_or_default().to_string_lossy().into_owned(), new: true, ..Default::default() };
        let journal = dir.join(JOURNAL);
        fsys::write_durable(fs, &journal, &serde_json::to_vec(&started).unwrap_or_default()).map_err(|e| cannot_write(&journal, &e))?;
        let (last, first): (Vec<_>, Vec<_>) = writes.iter().partition(|(name, _)| *name == INDEX);
        let put = |(name, content): &&(&str, &[u8])| {
            let path = placed(fs, dir, index, name);
            fs.write(&path, content).and_then(|()| fs.flush(&path)).map_err(|e| cannot_write(&path, &e))
        };
        par_map(&first, put).into_iter().collect::<Result<Vec<()>, String>>()?;
        fsys::flush_folders(fs, dir, folders);
        for (name, content) in last {
            let path = placed(fs, dir, index, name);
            fsys::write_durable(fs, &path, content).map_err(|e| cannot_write(&path, &e))?;
        }
        fsys::flush_above(fs, dir);
        // The project is there with its index; a journal that stays is dropped by the next access.
        let _ = drop_journal(fs, dir, &journal);
        return Ok(None);
    }
    // Next to their places first: the project stays as it was until all are written.
    let staged = par_map(writes, |(name, content)| {
        let path = placed(fs, dir, index, name);
        let tmp = tmp_path(&path);
        fs.write(&tmp, content).and_then(|()| fs.flush(&tmp)).map_err(|e| cannot_write(&path, &e))
    });
    // A save that did not begin leaves nothing beside the files.
    let unstage = |error: String| {
        for (name, _) in writes {
            let _ = fs.remove_file(&tmp_path(&placed(fs, dir, index, name)));
        }
        error
    };
    if let Some(error) = staged.into_iter().find_map(Result::err) {
        return Err(unstage(error));
    }
    let names: Vec<&str> = writes.iter().map(|(name, _)| *name).collect();
    // One file needs no journal: it takes its place in one step.
    if writes.len() + removes.len() == 1 {
        return apply(fs, dir, index, &names, removes).map(|()| None).map_err(unstage);
    }
    // The names of the new files too: the journal counts on them.
    fsys::flush_folders(fs, dir, folders);
    let path = dir.join(JOURNAL);
    let journal = || -> Result<Journal, String> {
        let before: Vec<PathBuf> = names.iter().map(|name| placed(fs, dir, index, name)).collect();
        let gone: Vec<PathBuf> = removes.iter().map(|name| file_path(dir, index, name)).collect();
        let hashes = |paths: &[PathBuf]| par_map(paths, |path| hash_of(fs, path)).into_iter().collect::<Result<Vec<_>, _>>();
        let entry = Journal {
            index: index.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            new: false,
            write: names.iter().map(|name| name.to_string()).collect(),
            remove: removes.to_vec(),
            blake3: writes.iter().map(|(_, content)| stamps::hash(content)).collect(),
            before: hashes(&before)?,
            removed: hashes(&gone)?,
        };
        fsys::write_durable(fs, &path, &serde_json::to_vec(&entry).map_err(|e| e.to_string())?).map_err(|e| cannot_write(&path, &e))?;
        Ok(entry)
    };
    let entry = journal().map_err(unstage)?;
    Ok(apply(fs, dir, index, &names, removes).and_then(|()| drop_journal(fs, dir, &path)).err().map(|why| {
        let mut files = entry.unfinished();
        files.retain(|name, file| !file.is_in_place(fs, &placed(fs, dir, index, name), name).unwrap_or(false));
        Recorded { why, files }
    }))
}

/// The hash of the file `path`, empty when there is none.
fn hash_of(fs: &dyn FileSystem, path: &Path) -> Result<String, String> {
    match fs.read(path) {
        Ok(bytes) => Ok(stamps::hash(&bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(cannot_read(path, &e)),
    }
}

/// Moves the written files to their places and removes the others, then flushes their
/// folders (the second part of a save; it may be repeated).
fn apply(fs: &dyn FileSystem, dir: &Path, index: &Path, writes: &[&str], removes: &[String]) -> Result<(), String> {
    let patience = Patience::default();
    let place = |name: &&str| {
        let path = placed(fs, dir, index, name);
        match patience.run(|| fs.rename(&tmp_path(&path), &path)) {
            // Moved before the crash.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && fs.exists(&path) => Ok(()),
            result => result.map_err(|e| cannot_write(&path, &e)),
        }
    };
    let (last, first): (Vec<&str>, Vec<&str>) = writes.iter().partition(|name| **name == INDEX);
    par_map(&first, place).into_iter().collect::<Result<Vec<()>, String>>()?;
    for name in removes {
        let path = file_path(dir, index, name);
        match patience.run(|| fs.remove_file(&path)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(cannot_write(&path, &e)),
            _ => {}
        }
    }
    last.iter().try_for_each(place)?;
    let changed = writes.iter().map(|name| placed(fs, dir, index, name)).chain(removes.iter().map(|name| file_path(dir, index, name)));
    fsys::flush_folders(fs, dir, changed.filter_map(|path| path.parent().map(Path::to_path_buf)));
    Ok(())
}

/// How long a save waits in all, in milliseconds, for files another program holds for a moment (a virus scanner, a sync
/// client), however many they are. Counted, not measured: the browser has no clock here.
struct Patience(std::sync::atomic::AtomicU32);

impl Default for Patience {
    fn default() -> Patience {
        Patience(600.into())
    }
}

impl Patience {
    /// Runs `f` again while the file is held and there is time left. A plain refusal is no such file but on Windows.
    fn run(&self, mut f: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
        use std::sync::atomic::Ordering::Relaxed;
        const WAIT: u32 = 20;
        loop {
            match f() {
                Err(e) if fsys::held(&e) && (cfg!(windows) || e.kind() != std::io::ErrorKind::PermissionDenied) => {
                    if self.0.fetch_update(Relaxed, Relaxed, |left| left.checked_sub(WAIT)).is_err() {
                        return Err(e);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(WAIT.into()));
                }
                done => return done,
            }
        }
    }
}

/// Finishes a save that a crash stopped after its files were written.
///
/// A journal is a file like any other: it can come with a repository. Only the
/// files of the format in this folder are touched, whatever it names; a journal
/// that names anything else is dropped.
///
/// A file another program changed since stays as it is. When a new file of the save is
/// lost (its bytes do not have their hash), the save is given up while no file took its
/// place; afterwards the folder holds files of both, and is refused.
/// What it left or gave up is in the answer, for the user. A journal that cannot be read is refused: it was whole
/// before the save took its first file into place, so nothing tells what is missing.
fn recover(fs: &dyn FileSystem, index: &Path) -> Result<Vec<String>, String> {
    let dir = folder(index);
    let path = dir.join(JOURNAL);
    let bytes = match fs.read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(cannot_read(&path, &e)),
    };
    let mut notes = Vec::new();
    let Ok(journal) = serde_json::from_slice::<Journal>(&bytes) else {
        return Err(tr_fmt!("The record of a stopped save of this project ({}) cannot be read: its files may be of two states. Restore the project from a backup, or delete the record when the project is complete", path.display()));
    };
    {
        let named = dir.join(&journal.index);
        let index_name = Path::new(&journal.index).file_name().is_some_and(|name| name == journal.index.as_str()) && is_index(&named);
        if journal.new {
            // A first save that was stopped: the next save finishes it (`write`).
            if !index_name || !fs.exists(&named) {
                return Ok(notes);
            }
        } else if index_name && journal.write.iter().chain(&journal.remove).all(|name| confined(name)) {
            // Nor through a link that leads out of it.
            let names = journal.write.iter().chain(&journal.remove).filter(|name| !embedded(name));
            super::refuse_links(fs, dir, names.map(|name| if name == INDEX { journal.index.as_str() } else { name }))?;
            let (writes, removes) = left_to_do(fs, dir, &named, &journal, &mut notes)?;
            apply(fs, dir, &named, &writes, &removes).map_err(|e| tr_fmt!("A save of this project is not finished yet: {}. Close the other program that uses the file", e))?;
        }
    }
    drop_journal(fs, dir, &path)?;
    Ok(notes)
}

/// The message of a recorded save that was given up: its new files `lost` were gone.
fn save_lost(lost: &[&str]) -> String {
    tr_fmt!("A recorded save of this project was lost, the project is as it was before it: new files were gone ({})", lost.join(", "))
}

/// What is left to do of the save `journal`: the files to put in place and those to remove.
fn left_to_do<'a>(fs: &dyn FileSystem, dir: &Path, index: &Path, journal: &'a Journal, notes: &mut Vec<String>) -> Result<(Vec<&'a str>, Vec<String>), String> {
    if !journal.hashed() {
        return Ok((journal.write.iter().map(String::as_str).collect(), journal.remove.clone()));
    }
    let (mut writes, mut lost, mut theirs, mut begun) = (Vec::new(), Vec::new(), BTreeSet::new(), false);
    for ((name, new), before) in journal.write.iter().zip(&journal.blake3).zip(&journal.before) {
        let path = placed(fs, dir, index, name);
        // The staged file first: a program that still runs may move it meanwhile.
        let whole = hash_of(fs, &tmp_path(&path))? == *new;
        let now = hash_of(fs, &path)?;
        if now == *new {
            begun = true;
        } else if now != *before {
            theirs.insert(name.as_str());
        } else if whole {
            writes.push(name.as_str());
        } else {
            lost.push(name.as_str());
        }
    }
    let mut removes = Vec::new();
    for (name, before) in journal.remove.iter().zip(&journal.removed) {
        let now = hash_of(fs, &file_path(dir, index, name))?;
        begun |= now.is_empty() && !before.is_empty();
        if now == *before && !now.is_empty() {
            removes.push(name.clone());
        } else if !now.is_empty() {
            theirs.insert(name.as_str());
        }
    }
    if !lost.is_empty() {
        if begun {
            return Err(tr_fmt!("A save of this project was stopped and new files of it are lost ({}): the folder holds files of two states. Restore it from a backup", lost.join(", ")));
        }
        notes.push(save_lost(&lost));
        return Ok((Vec::new(), Vec::new()));
    }
    if !theirs.is_empty() {
        notes.push(tr_fmt!("Files of a recorded save were changed by another program before they took their place, its version is kept: {}", theirs.iter().copied().collect::<Vec<_>>().join(", ")));
    }
    // The page and its graphics stay together.
    let page = |name: &str| graphics::page_file(name).unwrap_or_else(|| name.to_string());
    let pages: BTreeSet<String> = theirs.iter().filter(|name| name.starts_with("pages/")).map(|name| page(name)).collect();
    writes.retain(|name| !pages.contains(&page(name)));
    Ok((writes, removes))
}

/// Removes the journal of a save that is in place. A power cut must not bring it back: it would
/// remove files that a later save writes.
fn drop_journal(fs: &dyn FileSystem, dir: &Path, path: &Path) -> Result<(), String> {
    match Patience::default().run(|| fs.remove_file(path)) {
        // Another program finished the save meanwhile.
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(cannot_write(path, &e)),
        _ => {}
    }
    let _ = fs.flush(dir);
    Ok(())
}

/// The name is the index or a file of the format inside the project folder: a
/// relative path through `pages`, `data` or `files` without `..`.
fn confined(name: &str) -> bool {
    let inside = || {
        let mut parts = name.split('/');
        FOLDERS.contains(&parts.next().unwrap_or_default()) && parts.all(|part| !part.is_empty() && part != "." && part != ".." && !part.contains(['\\', ':']))
    };
    name == INDEX || (owned(name) && inside())
}

/// The journal of a first save of this project that did not reach its index.
fn first_save_stopped(fs: &dyn FileSystem, dir: &Path, index: &Path) -> bool {
    let journal = fs.read(&dir.join(JOURNAL)).ok().and_then(|bytes| serde_json::from_slice::<Journal>(&bytes).ok());
    journal.is_some_and(|journal| journal.new && index.file_name().is_some_and(|name| name == journal.index.as_str()))
}

/// Creates the folder; it must not hold another project.
fn check_folder(fs: &dyn FileSystem, dir: &Path, index: &Path) -> Result<(), String> {
    fs.create_dir_all(dir).map_err(|e| cannot_write(dir, &e))?;
    for entry in fs.list(dir).map_err(|e| cannot_read(dir, &e))? {
        let other = &entry.path;
        if is_index(other) && other.file_name() != index.file_name() {
            return Err(tr_fmt!("The folder {} already holds the project {}: a split project needs a folder of its own", dir.display(), entry.name));
        }
    }
    Ok(())
}

/// Removes folders without records left (not empty ones are kept by the file system).
fn tidy(fs: &dyn FileSystem, dir: &Path) {
    let folders = |path: &Path| -> Vec<PathBuf> { fs.list(path).unwrap_or_default().into_iter().filter(|e| e.stat.is_dir).map(|e| e.path).collect() };
    for field in folders(&dir.join("data")) {
        for part in folders(&field) {
            let _ = fs.remove_dir(&part);
        }
        let _ = fs.remove_dir(&field);
    }
    for name in FOLDERS {
        let _ = fs.remove_dir(&dir.join(name));
    }
}

/// Writes the files for git a project folder has none of. They are no part of the project: one that cannot be written
/// is told, and is tried again by the next save.
fn write_attributes(fs: &dyn FileSystem, dir: &Path) -> Vec<String> {
    let missing = [(ATTRIBUTES_FILE, ATTRIBUTES), (IGNORE_FILE, IGNORE)].map(|(name, content)| (dir.join(name), content)).into_iter().filter(|(path, _)| !fs.exists(path));
    missing.filter_map(|(path, content)| fsys::write_durable(fs, &path, content.as_bytes()).err().map(|e| cannot_write(&path, &e))).collect()
}

#[cfg(test)]
mod tests;
