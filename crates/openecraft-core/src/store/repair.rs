//! The repair of a project folder that does not open because files of it are damaged or
//! half-merged (roadmap 3.17b), from its daily backup and its history. [`plan`] writes
//! nothing: it reads the backup in memory, replays the lines of the history the backup lacks
//! over it (`engine::replay`, which applies a change that is there already only once) and
//! takes the damaged and missing files, and only those, from the result. The other files stay
//! as they are in the folder, however old the backup is; the index alone is written without the
//! pages that could not be recovered, as the folder would not open otherwise, and the drawings
//! of those pages leave it, as the next save would delete them. [`apply`] first
//! copies the files it changes beside the folder, then writes the repaired ones as one step of
//! the save journal ([`fold`]), so that a crash leaves the folder damaged as it was or repaired.
//! The lines of the operation journal that no fold holds are left to the next open
//! ([`super::replay`]).

use super::integrity::{self, BACKUP};
use super::layout::{self, cannot_read, cannot_write, disk_name, folder_of, INDEX_FILE};
use super::{fold, journal, journal_history, local, replay as open_replay, ProjectFolder};
use crate::engine::journal::Line;
use crate::engine::replay::{replay, Report};
use crate::error_kind::{coded, kind_of, ErrorKind};
use crate::fsys::{self, FileSystem, Fs};
use crate::storage::{self, file_check, graphics, merge, snapshots, stamps, Files, INDEX};
use crate::archive;
use openecraft_i18n::{tr, tr_fmt};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io;
use std::path::{Path, PathBuf};

/// Where the repaired content of a file comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// The backup; the history holds no later change of it.
    Backup,
    /// The backup and the changes of the history after it.
    History,
    /// Neither holds the file, or it is the sound drawing of a page that neither holds: it is lost.
    Lost,
}

/// A damaged or missing file of the folder and its repair.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Repaired {
    /// Its path in the folder.
    pub file: String,
    /// What is wrong with it.
    pub damage: String,
    pub source: Source,
    /// Whether the repaired file is the one this app wrote last, by the record of the hashes:
    /// `false` when changes after the backup are missing; none when that is not recorded.
    pub as_saved: Option<bool>,
    /// The file holds both sides of a merge conflict: the repaired one has the changes of this
    /// side alone, those of the other are only in the copy of the file as it was.
    pub half_merged: bool,
}

/// What a repair of a folder will do ([`plan`]).
#[derive(Clone, Debug)]
pub struct Plan {
    /// The date of the backup (`YYYY-MM-DD`).
    pub backup: String,
    pub files: Vec<Repaired>,
    /// What the user is to know of changes that could not be recovered.
    pub notes: Vec<String>,
    fs: Fs,
    manifest: PathBuf,
    writes: Vec<(String, Vec<u8>)>,
    removes: Vec<String>,
    /// The hashes of the files written and removed as they were planned (none: missing).
    before: BTreeMap<String, Option<String>>,
}

/// Plans the repair of the project folder of `manifest`; nothing is written but the end of a
/// save a crash stopped, as at every open. An error for a folder that opens, one another
/// program has open, one without a sound backup of this project, and one the repair would not
/// make open.
pub fn plan(manifest: &Path) -> Result<Plan, String> {
    plan_in(&fsys::native(), manifest)
}

/// [`plan`] on the file system `fs`.
pub(crate) fn plan_in(fs: &Fs, manifest: &Path) -> Result<Plan, String> {
    let dir = folder_of(manifest);
    refuse_open_elsewhere(&**fs, dir)?;
    if !fs.is_file(manifest) {
        return Err(cannot_read(manifest, &io::ErrorKind::NotFound.into()));
    }
    fold::recover(&**fs, dir, &fold::Retry::default())?;
    let folder = ProjectFolder::open_in(fs, manifest);
    let error = match folder.as_ref().map_err(Clone::clone).and_then(ProjectFolder::peek) {
        Ok(_) => return Err(tr_fmt!("{} opens: there is nothing to repair", manifest.display())),
        Err(e) if kind_of(&e) == ErrorKind::NeedsUpgrade => return Err(e),
        Err(e) => e,
    };
    let name = manifest.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let files = layout::project_files(&**fs, manifest)?;
    let mut damaged = damaged_files(&name, &files, folder.as_ref().err());
    // Two working copies took one client number: one side's file would leave the IDs of both in the project.
    if let Some(client) = damaged.keys().find(|rel| merge::client_file(rel) && files.get(*rel).is_some_and(|content| storage::conflict_line(content).is_some())) {
        return Err(merge::client_conflict(client));
    }

    let bytes = match fs.read(&dir.join(BACKUP)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(tr_fmt!("The project folder has no backup ({}) to repair it from: {}", BACKUP, error)),
        Err(e) => return Err(cannot_read(&dir.join(BACKUP), &e)),
    };
    let broken = |e: String| if kind_of(&e) == ErrorKind::NeedsUpgrade { e } else { tr_fmt!("The backup {} is damaged itself: {}", BACKUP, e) };
    let date = archive::manifest(&bytes).map_err(broken)?.archived;
    let backup = Backup(ProjectFolder::of_archive(&bytes).map_err(broken)?);
    let mut prj = backup.0.peek().map_err(broken)?.project;

    let index = files.get(INDEX_FILE).filter(|_| !damaged.contains_key(INDEX_FILE));
    let mut notes = Vec::new();
    // The ID of the folder; with a damaged manifest that of the project in the index, if it has one.
    let ids = match (&folder, index) {
        (Ok(folder), _) => Some((folder.manifest.id.clone(), backup.0.manifest.id.clone())),
        (Err(_), Some(index)) => Some((project_id(index)?, prj.info.id.clone())),
        (Err(_), None) => None,
    };
    if ids.as_ref().is_none_or(|(ours, theirs)| ours.is_empty() && theirs.is_empty()) {
        notes.push(tr("The files that name the project are damaged or hold no project ID: whether the backup belongs to this project cannot be checked").to_string());
    }
    if ids.is_some_and(|(ours, theirs)| ours != theirs) {
        return Err(tr_fmt!("The backup {} belongs to another project ({})", BACKUP, backup.0.manifest.name));
    }
    // The files of the folder are named and grouped by its layout: those of the repair must be too.
    let current = match (&folder, index) {
        (Ok(folder), _) => folder.is_current(),
        (Err(_), Some(index)) => storage::is_current(index)?,
        (Err(_), None) => true,
    };
    let fits = match (&folder, index) {
        (Err(_), None) => backup.0.is_current(),
        (Ok(folder), _) if !current => folder.manifest.layout == backup.0.manifest.layout,
        _ => current || !backup.0.is_current(),
    };
    if !fits {
        return Err(tr_fmt!("The backup {} has another file layout than the project folder: the files of the two cannot be put together", BACKUP));
    }

    if current && !backup.0.is_current() {
        backup.0.save(&prj)?;
    }
    let old = backup.files()?;
    let lines = lines_after(&**fs, dir, &backup);
    let mut report = Report::default();
    if current {
        for line in &lines {
            replay(&mut prj, line, &mut report);
        }
        if report.changed() {
            backup.0.save(&prj)?;
        }
    }
    let new = if report.changed() { backup.files()? } else { old.clone() };
    // The manifest may have another name in the backup.
    let backup_name = backup.name();
    let recovered = |rel: &str| {
        let rel = if rel == name { backup_name.as_str() } else { rel };
        new.get(rel).or_else(|| old.get(rel))
    };

    let recorded = integrity::read_hashes(&**fs, dir);
    let was_there = |rel: &String| recorded.as_ref().is_none_or(|r| r.hashes.contains_key(rel) || r.blake3.contains_key(rel));
    // A restored index can name pages removed since the backup: those the record does not know.
    if damaged.contains_key(INDEX_FILE) {
        for page in recovered(INDEX_FILE).map(|index| storage::index_pages(index)).transpose()?.unwrap_or_default() {
            if !files.contains_key(&page) && was_there(&page) {
                damaged.entry(page.clone()).or_insert_with(|| storage::missing_file(&page));
            }
        }
    }
    // The drawing of a missing page is missing with it.
    let drawings = new.keys().filter(|rel| !files.contains_key(*rel) && was_there(rel) && graphics::page_file(rel).is_some_and(|page| damaged.contains_key(&page) && !files.contains_key(&page)));
    let drawings: Vec<String> = drawings.cloned().collect();
    damaged.extend(drawings.into_iter().map(|rel| (rel.clone(), storage::missing_file(&rel))));

    let mut repaired = files.clone();
    let mut done = Vec::new();
    for (rel, damage) in damaged {
        let content = recovered(&rel);
        let source = match content {
            None => Source::Lost,
            Some(content) if old.get(if rel == name { &backup_name } else { &rel }) == Some(content) => Source::Backup,
            Some(_) => Source::History,
        };
        match content {
            Some(content) => repaired.insert(rel.clone(), content.clone()),
            None => repaired.remove(&rel),
        };
        let as_saved = content.map_or(Some(false), |content| as_recorded(recorded.as_ref(), &rel, content));
        let half_merged = files.get(&rel).is_some_and(|content| storage::conflict_line(content).is_some());
        done.push(Repaired { file: rel, damage, source, as_saved, half_merged });
    }
    // What the repaired files bring with them: records too large for their group file and the snapshots of the revisions.
    let beside = |rel: &String| storage::group_of_alone(rel).is_some_and(|group| done.iter().any(|d| d.file == group)) || rel.starts_with(snapshots::DIR) && done.iter().any(|d| d.file == "data/revisions.json");
    for (rel, content) in new.iter().filter(|(rel, _)| !files.contains_key(*rel) && beside(rel)) {
        repaired.insert(rel.clone(), content.clone());
    }
    // Pages the index names that are gone for good.
    let index = repaired.get(INDEX_FILE).ok_or_else(|| storage::missing_file(INDEX_FILE))?;
    let gone: BTreeSet<String> = storage::index_pages(index)?.into_iter().filter(|page| !repaired.contains_key(page)).collect();
    if let Some(index) = storage::index_without(index, &gone)? {
        repaired.insert(INDEX_FILE.to_string(), index);
    }
    // The drawing of a lost page, though sound: no page takes it, and the next save would delete it.
    let drawings: Vec<(String, String)> = repaired.keys().filter_map(|rel| Some((rel.clone(), graphics::page_file(rel)?))).filter(|(_, page)| done.iter().any(|d| d.source == Source::Lost && d.file == *page)).collect();
    for (rel, page) in drawings {
        repaired.remove(&rel);
        done.retain(|d| d.file != rel);
        done.push(Repaired { file: rel, damage: tr_fmt!("The page {} of this drawing is lost: the drawing is kept beside the folder", page), source: Source::Lost, as_saved: Some(false), half_merged: false });
    }
    // The embedded files the project names, by their content. The snapshots of the revisions keep their own.
    let named: BTreeSet<String> = repaired.iter().filter(|(rel, _)| rel.ends_with(".json") && !rel.starts_with(snapshots::DIR)).flat_map(|(_, content)| storage::named_embedded(content)).map(|path| disk_name(&path)).collect();
    for rel in named.into_iter().filter(|rel| !repaired.contains_key(rel)).collect::<Vec<_>>() {
        let content = recovered(&rel);
        let source = if content.is_some() { Source::Backup } else { Source::Lost };
        done.push(Repaired { damage: storage::missing_file(&rel), source, as_saved: Some(content.is_some()), half_merged: false, file: rel.clone() });
        if let Some(content) = content {
            repaired.insert(rel, content.clone());
        }
    }
    if done.is_empty() {
        return Err(tr_fmt!("No damaged file was found, but the project does not open: {}", error));
    }
    ProjectFolder::of_files(&name, &repaired).and_then(|folder| folder.peek()).map_err(|e| tr_fmt!("The backup {} and the history do not give a project that opens: {}", BACKUP, e))?;

    let writes: Vec<(String, Vec<u8>)> = repaired.iter().filter(|(rel, content)| files.get(*rel) != Some(*content)).map(|(rel, content)| (rel.clone(), content.clone())).collect();
    let removes: Vec<String> = files.keys().filter(|rel| !repaired.contains_key(*rel)).cloned().collect();
    let before = writes.iter().map(|(rel, _)| rel).chain(&removes).map(|rel| (rel.clone(), files.get(rel).map(|content| stamps::hash(content)))).collect();
    // Told of files as they were saved too: the backup and the record of the hashes stay when git switches the branch.
    let recovered_some = done.iter().any(|d| d.source != Source::Lost);
    if recovered_some && holds_other_changes(&**fs, dir, &backup) {
        notes.push(tr("The backup holds changes that the history of this folder does not have, for example of another git branch: check the repaired files for them").to_string());
    }
    if done.iter().any(|d| d.as_saved != Some(true)) {
        notes.extend(not_recovered(&**fs, dir, &date, lines.len(), current, &report));
    }
    Ok(Plan { backup: date, files: done, notes, fs: fs.clone(), manifest: manifest.to_path_buf(), writes, removes, before })
}

/// What to know of the changes after the backup of `date` that the repair could not bring back: `changes` of the history came after it.
fn not_recovered(fs: &dyn FileSystem, dir: &Path, date: &str, changes: usize, current: bool, report: &Report) -> Vec<String> {
    let mut notes = Vec::new();
    let broken = journal_history::check(fs, dir).len();
    if broken > 0 {
        notes.push(tr_fmt!("Parts of the history are missing or damaged ({}): changes only they hold are not recovered", broken));
    }
    notes.extend(cleaned_since(fs, dir, date));
    if changes == 0 {
        notes.push(tr_fmt!("The history holds no change after the backup of {}: later changes of the damaged files are not recovered", date));
    } else if !current {
        notes.push(tr_fmt!("The project folder has the file layout of an older version: {} changes of the history after the backup of {} are not recovered", changes, date));
    }
    let missed = report.lost + report.conflicts.len();
    if missed > 0 {
        notes.push(tr_fmt!("{} changes of the history do not fit the backup of {} and are not recovered in the damaged files", missed, date));
    }
    notes
}

impl Plan {
    /// Repairs the folder as planned: copies the files that change beside the folder, writes the
    /// repaired ones as one step and opens the project once to check it. Returns the folder of
    /// the copies. Nothing is written when one of the files changed since the plan.
    pub fn apply(&self) -> Result<PathBuf, String> {
        let (fs, dir) = (&*self.fs, folder_of(&self.manifest));
        refuse_open_elsewhere(fs, dir)?;
        let turn = fold::turn(fs, dir)?;
        for (rel, before) in &self.before {
            let now = match fs.read(&dir.join(rel)) {
                Ok(content) => Some(stamps::hash(&content)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => return Err(cannot_read(&dir.join(rel), &e)),
            };
            if now != *before {
                return Err(tr_fmt!("{} changed since the repair was planned: plan it again", rel));
            }
        }
        let kept = self.keep_aside()?;
        let mut writes = self.writes.clone();
        // The record knows the repaired files as written by this app; the others keep their hashes.
        if let Some(mut recorded) = integrity::read_hashes(fs, dir) {
            for (rel, content) in self.writes.iter().filter(|(rel, _)| hashed(rel)) {
                recorded.hashes.insert(rel.clone(), storage::sha256(content));
                if !recorded.blake3.is_empty() {
                    recorded.blake3.insert(rel.clone(), stamps::hash(content));
                }
            }
            for rel in &self.removes {
                recorded.hashes.remove(rel);
                recorded.blake3.remove(rel);
            }
            let [hashes, blake3] = [&recorded.hashes, &recorded.blake3].map(|by_path| by_path.iter().map(|(rel, hash)| (rel.as_str(), hash.as_str())).collect());
            writes.push((integrity::HASHES.to_string(), integrity::hashes_json(hashes, blake3).into_bytes()));
        }
        fold::apply(fs, dir, &writes, &self.removes, &fold::Retry::default()).map_err(|stopped| with_copies(stopped.error, &kept))?;
        drop(turn);
        layout::forget_record(&self.fs, &self.manifest);
        ProjectFolder::open_in(&self.fs, &self.manifest).and_then(|folder| folder.peek()).map_err(|e| with_copies(e, &kept))?;
        Ok(kept)
    }

    /// Copies the files the repair changes into `<folder>.damaged-<date>.bak` beside the folder
    /// (`-2`, `-3`, … when that holds others: a repair stopped after this step takes it again).
    fn keep_aside(&self) -> Result<PathBuf, String> {
        let fs = &*self.fs;
        let dir = fs.canonicalize(folder_of(&self.manifest)).map_err(|e| cannot_read(&self.manifest, &e))?;
        let Some(name) = dir.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            return Err(tr_fmt!("{} is at the root of a drive: no copy of the original can be kept beside it; move the project into a folder of its own first", self.manifest.display()));
        };
        let mut damaged = Vec::new();
        for (rel, _) in self.before.iter().filter(|(_, before)| before.is_some()) {
            damaged.push((rel, fs.read(&dir.join(rel)).map_err(|e| cannot_read(&dir.join(rel), &e))?));
        }
        let today = openecraft_parts::date_from_unix(layout::now(fs));
        let kept = (1..)
            .map(|n| dir.with_file_name(if n == 1 { format!("{name}.damaged-{today}.bak") } else { format!("{name}.damaged-{today}-{n}.bak") }))
            .find(|kept| damaged.iter().all(|(rel, content)| !fs.exists(&kept.join(rel)) || fs.read(&kept.join(rel)).is_ok_and(|old| old == *content)))
            .expect("a free name");
        fs.create_dir_all(&kept).map_err(|e| cannot_write(&kept, &e))?;
        for (rel, content) in &damaged {
            let path = kept.join(rel);
            let written = path.parent().map_or(Ok(()), |folder| fs.create_dir_all(folder)).and_then(|()| fs.write_atomic(&path, content)).and_then(|()| fs.flush(&path));
            written.map_err(|e| cannot_write(&path, &e))?;
        }
        Ok(kept)
    }
}

/// The error `e` of a repair that had kept the files as they were in `kept`: files of the folder may have changed.
fn with_copies(e: String, kept: &Path) -> String {
    coded(kind_of(&e), tr_fmt!("{} (the files as they were: {})", e, fsys::display_path(kept)))
}

/// The folder of the backup in memory; what the process knows of it goes with it.
struct Backup(ProjectFolder);

impl Backup {
    fn files(&self) -> Result<Files, String> {
        let (fs, manifest) = self.0.place();
        layout::project_files(&**fs, manifest)
    }

    /// The name of its manifest.
    fn name(&self) -> String {
        self.0.place().1.file_name().unwrap_or_default().to_string_lossy().into_owned()
    }
}

impl Drop for Backup {
    fn drop(&mut self) {
        let (fs, manifest) = self.0.place();
        layout::forget(fs, manifest);
    }
}

/// A folder a running program has open is not repaired: that program would write over it.
fn refuse_open_elsewhere(fs: &dyn FileSystem, dir: &Path) -> Result<(), String> {
    let running = fs.list(&dir.join(journal::DIR)).unwrap_or_default().iter().any(|e| e.name.ends_with(&format!(".{}", journal::LIVE_EXT)) && fs.is_held(&e.path));
    // The host on a share holds a lease, not the lock of the operating system.
    if running || local::is_hosted(fs, dir) || local::is_leased(fs, dir) {
        return Err(coded(ErrorKind::Locked, tr("Another program has the project open: close it there, then repair the project").to_string()));
    }
    Ok(())
}

/// The files of `files` that cannot be read, with what is wrong, and the pages the index names
/// that are missing. `name`: the manifest, `refused`: why it does not open though it parses.
fn damaged_files(name: &str, files: &Files, refused: Option<&String>) -> BTreeMap<String, String> {
    let text = |found: &file_check::Finding| format!("{}: {}", found.line, found.message);
    let mut damaged = BTreeMap::new();
    let manifest = files.get(name).and_then(|content| file_check::parse_problem(name, content)).map(|found| text(&found));
    if let Some(damage) = manifest.or_else(|| refused.cloned()) {
        damaged.insert(name.to_string(), damage);
    }
    let checked: Files = files.iter().map(|(rel, content)| (if rel == INDEX_FILE { INDEX.to_string() } else { rel.clone() }, content.clone())).collect();
    for found in file_check::check(&checked, || None).iter().filter(|f| f.problem == file_check::Problem::Parse) {
        damaged.entry(disk_name(&found.file)).or_insert_with(|| text(found));
    }
    match files.get(INDEX_FILE) {
        None => {
            damaged.insert(INDEX_FILE.to_string(), storage::missing_file(INDEX_FILE));
        }
        Some(index) if !damaged.contains_key(INDEX_FILE) => {
            let missing = storage::index_pages(index).unwrap_or_default().into_iter().filter(|page| !files.contains_key(page));
            damaged.extend(missing.map(|page| (page.clone(), storage::missing_file(&page))));
        }
        Some(_) => {}
    }
    damaged
}

/// The ID of the project of the index `index`; empty when it names none.
fn project_id(index: &[u8]) -> Result<String, String> {
    let fields = storage::index_fields(index)?;
    let info = fields.get("info").and_then(|info| serde_json::from_str::<serde_json::Value>(info.get()).ok());
    Ok(info.and_then(|info| info["id"].as_str().map(str::to_string)).unwrap_or_default())
}

/// The note on a clean-up of the history of `dir` that reached past the backup of `date`: no damage to the check of
/// the history, but the changes between them are gone.
fn cleaned_since(fs: &dyn FileSystem, dir: &Path, date: &str) -> Option<String> {
    let clients = fs.list(&dir.join(journal_history::DIR)).unwrap_or_default().into_iter().filter_map(|e| e.name.parse().ok());
    let day = clients.filter_map(|client| journal_history::cleaned(fs, dir, client)).max().filter(|day| day.as_str() > date)?;
    Some(tr_fmt!("The history was cleaned up to {}, after the backup of {}: changes between them are not recovered", day, date))
}

/// The lines of the history of `dir` that the history in `backup` lacks, in their order, then
/// those of the operation journal that are folded into the files but not in the history yet.
/// The lines of conflicts nobody decided are no change of the project.
fn lines_after(fs: &dyn FileSystem, dir: &Path, backup: &Backup) -> Vec<Line> {
    let key = |l: &Line| (l.client.clone(), l.session.clone(), l.seq);
    let (memory, manifest) = backup.0.place();
    let mut known: HashSet<_> = journal_history::read(&**memory, folder_of(manifest)).iter().flat_map(|s| s.lines.iter().map(key)).collect();
    let segments = journal_history::read(fs, dir);
    let mut lines: Vec<Line> = journal_history::ordered(&segments).into_iter().filter(|l| known.insert(key(l))).cloned().collect();
    if let (Ok(folded), Ok(read)) = (journal::folded_seq(fs, dir), journal::segments(fs, dir)) {
        let mut waiting: Vec<Line> = read.segments.into_iter().flat_map(|s| s.lines).filter(|l| l.seq <= folded && known.insert(key(l))).collect();
        waiting.sort_by_key(|l| l.seq);
        lines.extend(waiting);
    }
    lines.retain(|l| l.command != open_replay::UNDECIDED);
    lines
}

/// Whether the history in `backup` has lines the folder `dir` has nowhere, as after git switched to a branch without
/// them. Not told where lines are missing for another reason: a clean-up, or a damaged history.
fn holds_other_changes(fs: &dyn FileSystem, dir: &Path, backup: &Backup) -> bool {
    let mut clients = fs.list(&dir.join(journal_history::DIR)).unwrap_or_default().into_iter().filter_map(|e| e.name.parse().ok());
    if clients.any(|client| journal_history::cleaned(fs, dir, client).is_some()) || !journal_history::check(fs, dir).is_empty() {
        return false;
    }
    let key = |l: &Line| (l.client.clone(), l.session.clone(), l.seq);
    let mut known: HashSet<_> = journal_history::read(fs, dir).iter().flat_map(|s| s.lines.iter().map(key)).collect();
    if let Ok(read) = journal::segments(fs, dir) {
        known.extend(read.segments.iter().flat_map(|s| s.lines.iter().map(key)));
    }
    let (memory, manifest) = backup.0.place();
    journal_history::read(&**memory, folder_of(manifest)).iter().any(|s| s.lines.iter().any(|l| !known.contains(&key(l))))
}

/// The record of the hashes holds a hash of the file `rel`.
fn hashed(rel: &str) -> bool {
    rel == INDEX_FILE || ["pages/", "data/"].iter().any(|top| rel.starts_with(top)) || storage::library::standard_of(rel).is_some()
}

/// Whether `content` is what the record `recorded` holds for the file `rel`; none when it does not say.
fn as_recorded(recorded: Option<&integrity::Folded>, rel: &str, content: &[u8]) -> Option<bool> {
    let recorded = recorded?;
    let blake3 = recorded.blake3.get(rel).map(|hash| *hash == stamps::hash(content));
    blake3.or_else(|| recorded.hashes.get(rel).map(|hash| *hash == storage::sha256(content)))
}

#[cfg(test)]
mod tests;
