//! The library folder of an open project folder watched (roadmap 3.5 PR 1,
//! `docs/roadmap/plans/3-5-library-watcher.md`): a library file another program changed, added
//! or removed (a text editor, a copy, a pull) is read back into the project, which the front end
//! makes one undo step.
//!
//! [`Watch::scan`] lists `library/` through the file system layer and compares every library
//! file whose size or time changed since the last look with the hash the process last read or
//! wrote it with (the files the folder's saves track): a file this process wrote is never a
//! change. A file whose stamp of that read still holds is not read: the first look after an
//! open reads no file again. [`apply`] gives the project with the changes, read as an open reads them
//! (`storage::library::with_files`); a file that is no library item, or one the project cannot
//! read, is named in [`Applied::invalid`] and not applied. [`see`] marks the files applied as
//! the project's, so that the next save neither keeps them as another program's nor reports
//! them again.
//!
//! The files of a standard other than General are looked at alike when the manifest names it (roadmap 3.6 PR 3). A folder
//! of a standard it does not name is told once and not read; the look on request ([`Watch::scan_all`]) takes its files.

use crate::fsys::{Fs, Stat};
use crate::model::Project;
use crate::storage::{self, library, library::Named};
use crate::storage::stamps::{self, Stamp};
use crate::storage::Files;
use openecraft_i18n::tr_fmt;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The library files another program changed: their content now, and those removed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub changed: Files,
    pub removed: BTreeSet<String>,
    /// A message for every link that leads out of the project folder: its file was not read.
    pub refused: Vec<String>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.removed.is_empty() && self.refused.is_empty()
    }
}

/// What the watch saw of the library files of one folder at its last look.
#[derive(Clone, Debug, Default)]
pub struct Watch {
    /// The file system and manifest looked at: another one starts anew.
    at: Option<(u64, PathBuf)>,
    /// The size and times of every library file at the last look.
    stats: BTreeMap<String, Stat>,
}

impl Watch {
    /// The library files of the folder of `manifest` on `fs` that differ from what this process
    /// last read or wrote: changed or added since the last look (a file that kept its size and
    /// times is not read), and removed. Nothing before the folder was read.
    pub fn scan(&mut self, fs: &Fs, manifest: &Path) -> Changes {
        self.look(fs, manifest, false)
    }

    /// [`Watch::scan`] that reads and hashes every library file, also one whose size and times
    /// are as before: the check on request (roadmap 3.5 PR 3), which a stat-equal edit does not escape.
    pub fn scan_all(&mut self, fs: &Fs, manifest: &Path) -> Changes {
        self.look(fs, manifest, true)
    }

    fn look(&mut self, fs: &Fs, manifest: &Path, all: bool) -> Changes {
        let at = (fs.id(), manifest.to_path_buf());
        let first = self.at.as_ref() != Some(&at);
        if first {
            *self = Watch { at: Some(at), stats: BTreeMap::new() };
        }
        let mut changes = Changes::default();
        let Some(seen) = super::layout::seen_library(fs, manifest) else { return changes };
        let dir = manifest.parent().unwrap_or(Path::new(""));
        // The links that lead out in the place of `library/` or a folder of it, which a listing does not go into.
        let mut refused: Vec<(String, Stat, String)> = Vec::new();
        let mut listed: Vec<(String, PathBuf, Stat)> = Vec::new();
        // The standards whose folders are the project's: read when there is a file of another than General. Those of the
        // files known count too, which a look on request took and no save has named yet.
        let names = std::cell::OnceCell::new();
        let named = || -> &Named { names.get_or_init(|| super::layout::named_by(&**fs, manifest).with(seen.keys().filter_map(|rel| library::standard_of(rel)))) };
        let mut unnamed: BTreeSet<String> = BTreeSet::new();
        match storage::refuse_links(&**fs, dir, [library::DIR]) {
            Err(e) => refused.push((library::DIR.into(), Stat::default(), e)),
            Ok(()) => {
                for (path, stat) in super::layout::walk_listed(&**fs, &dir.join(library::DIR)) {
                    let rel = super::layout::rel_path(dir, &path);
                    if let Some(standard) = library::standard_of(&rel) {
                        if all || standard == library::STANDARD || named().has(standard) {
                            listed.push((rel, path, stat));
                        } else {
                            unnamed.insert(format!("{}/{standard}", library::DIR));
                        }
                    } else if stat.is_link {
                        if let Err(e) = super::layout::refuse_library_link(&**fs, dir, &rel, named()) {
                            refused.push((rel, stat, e));
                        }
                    }
                }
            }
        }
        let resolution = stamps::resolution(listed.iter().map(|(_, _, stat)| stat));
        let mut stats = BTreeMap::new();
        for (folder, stat, message) in refused {
            // Told once, as a changed file is; the files below it stay known and are not taken for removed.
            if all || self.stats.get(&folder) != Some(&stat) {
                changes.refused.push(message);
            }
            let below = format!("{folder}/");
            stats.extend(seen.keys().filter(|rel| rel.starts_with(&below)).map(|rel| (rel.clone(), self.stats.get(rel).copied().unwrap_or_default())));
            stats.insert(folder, stat);
        }
        for folder in unnamed {
            if !self.stats.contains_key(&folder) {
                changes.refused.push(super::layout::unnamed_text(&folder));
            }
            stats.insert(folder, Stat::default());
        }
        for (rel, path, stat) in listed {
            let same = !all && unchanged(self.stats.get(&rel), seen.get(&rel), &stat, resolution);
            stats.insert(rel.clone(), stat);
            if same {
                continue;
            }
            if stat.is_link {
                if let Err(refused) = storage::refuse_link(&**fs, dir, &path) {
                    changes.refused.push(refused);
                    continue;
                }
            }
            // shortcut: a change that keeps size and times within their step (one write in the same tick) waits for the next one, a hash of every file each look would see it.
            let Ok(content) = fs.read(&path) else { continue };
            if seen.get(&rel).map(|s| &s.hash) != Some(&stamps::hash(&content)) {
                changes.changed.insert(rel, content);
            }
        }
        // A file gone since the last look (at the first: any the process knows) is removed.
        changes.removed = seen.keys().filter(|rel| !stats.contains_key(*rel) && (first || self.stats.contains_key(*rel))).cloned().collect();
        self.stats = stats;
        changes
    }
}

/// The file listed as `stat` is as it was without reading it: as at the last look (`last`), or as
/// the process last read or wrote it (`seen`: a stamp that holds, never a racy one).
fn unchanged(last: Option<&Stat>, seen: Option<&Stamp>, stat: &Stat, resolution: Duration) -> bool {
    last == Some(stat) || seen.is_some_and(|stamp| stamp.holds(stat, resolution))
}

/// The command of the undo step that reads changed library files back.
pub const LIBRARY_FILES: &str = "library_files";

/// What a look at the library files applied and refused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LibraryFiles {
    /// The items changed, added or removed (`<kind>:<key>`, `library::Item::title`) in one undo step.
    pub applied: Vec<String>,
    /// A message for every item applied that takes the place of one the project had from another standard.
    pub notes: Vec<String>,
    /// A message for every file not applied.
    pub invalid: Vec<String>,
}

impl LibraryFiles {
    pub fn is_empty(&self) -> bool {
        self.applied.is_empty() && self.invalid.is_empty()
    }
}

/// The `changes` of the folder of `manifest` on `fs` read into `prj` ([`apply`]) and made one
/// undo step by `step`, which gets the project with them and tells whether it changed anything.
/// The files taken are marked seen before the step, so that the fold it makes writes over them,
/// and forgotten again when it fails, so that the next save keeps them.
pub fn take_changes(fs: &Fs, manifest: &Path, prj: &Project, changes: &Changes, step: impl FnOnce(Project) -> Result<bool, String>) -> LibraryFiles {
    let applied = apply(prj, changes);
    let mut out = LibraryFiles { invalid: applied.invalid, ..LibraryFiles::default() };
    if let Some(next) = applied.project {
        see(fs, manifest, &applied.taken, false);
        match step(next) {
            Ok(true) => (out.applied, out.notes) = (applied.items, applied.notes),
            Ok(false) => {}
            Err(e) => {
                see(fs, manifest, &applied.taken, true);
                out.invalid.push(e);
            }
        }
    }
    out
}

/// What [`apply`] made of the changes.
#[derive(Clone, Debug, Default)]
pub struct Applied {
    /// The project with the valid changes; none when none is valid.
    pub project: Option<Project>,
    /// The items changed, added or removed, as `<kind>:<key>` (`library::Item::title`).
    pub items: Vec<String>,
    /// A message for every item that takes the place of one the project had from another standard.
    pub notes: Vec<String>,
    /// The changes taken: [`see`] marks them as the project's once applied.
    pub taken: Changes,
    /// A message for every file not applied.
    pub invalid: Vec<String>,
}

/// The project `prj` with the library files `changes` read into it as an open reads them; a file
/// that is no library item of its kind folder, or that the project cannot read, is reported and
/// left out.
pub fn apply(prj: &Project, changes: &Changes) -> Applied {
    let mut out = Applied { invalid: changes.refused.clone(), ..Applied::default() };
    let mut valid = Changes { removed: changes.removed.clone(), ..Changes::default() };
    for (rel, content) in &changes.changed {
        match check(rel, content) {
            Ok(()) => {
                valid.changed.insert(rel.clone(), content.clone());
            }
            Err(e) => out.invalid.push(e),
        }
    }
    if valid.is_empty() {
        return out;
    }
    let taken = match take(prj, &valid) {
        Ok(taken) => Some((taken, valid)),
        // One file the project cannot read: each alone, the others taken.
        Err(_) => {
            let mut fine = Changes::default();
            let singles = valid.changed.iter().map(|(rel, c)| (rel, Changes { changed: Files::from([(rel.clone(), c.clone())]), ..Changes::default() }));
            let singles = singles.chain(valid.removed.iter().map(|rel| (rel, Changes { removed: BTreeSet::from([rel.clone()]), ..Changes::default() })));
            for (rel, single) in singles {
                match take(prj, &single) {
                    Ok(_) => {
                        fine.changed.extend(single.changed);
                        fine.removed.extend(single.removed);
                    }
                    Err(e) => out.invalid.push(tr_fmt!("{} was not applied: {}", rel, e)),
                }
            }
            match take(prj, &fine) {
                Ok(taken) if !fine.is_empty() => Some((taken, fine)),
                Ok(_) => None,
                Err(e) => {
                    out.invalid.push(e);
                    None
                }
            }
        }
    };
    if let Some(((project, items), taken)) = taken {
        out.notes = replaced(prj, &project, &taken);
        (out.project, out.items, out.taken) = (Some(project), items, taken);
    }
    out
}

/// Marks the files `changes` of the folder of `manifest` on `fs` as the project's (applied), or
/// with `forget` as unknown again (an apply refused), so that a save keeps them.
pub fn see(fs: &Fs, manifest: &Path, changes: &Changes, forget: bool) {
    super::layout::see_library(fs, manifest, &changes.changed, &changes.removed, forget);
}

/// The messages about the items of `changes` that `after` finds in a standard other than General where `before` found
/// that key in another: from now on they are the ones used.
fn replaced(before: &Project, after: &Project, changes: &Changes) -> Vec<String> {
    let items = changes.changed.iter().filter_map(|(rel, content)| library::item_of_file(rel, content)).filter(|item| item.standard != library::STANDARD);
    items
        .filter(|item| after.shadowed(&item.kind, &item.key) == Some(item.standard.as_str()))
        .filter_map(|item| {
            let was = before.resolve(&item.kind, &item.key).filter(|was| was.standard != item.standard)?;
            Some(tr_fmt!("{} is now taken from the standard {}, before from {}", format!("{}:{}", item.kind, item.key), item.standard, was.standard))
        })
        .collect()
}

/// An item file holds an envelope of its folder's kind with a key; an order file is JSON.
fn check(rel: &str, content: &[u8]) -> Result<(), String> {
    let kind = library::kind_of(rel).unwrap_or_default();
    let ok = if rel.ends_with(".order.json") && rel.matches('/').count() == 2 {
        serde_json::from_slice::<serde_json::Value>(content).is_ok()
    } else {
        library::item_of_file(rel, content).is_some_and(|item| item.kind == kind)
    };
    if ok { Ok(()) } else { Err(tr_fmt!("{} is no valid library item of the kind {}: it was not applied", rel, kind)) }
}

/// The name of the item a file holds (`library::Item::title`), else its path.
fn name_of(rel: &str, content: &[u8]) -> String {
    library::item_of_file(rel, content).map_or_else(|| rel.to_string(), |item| item.title())
}

/// The project with `changes` taken, and the names of the items.
fn take(prj: &Project, changes: &Changes) -> Result<(Project, Vec<String>), String> {
    let kinds: BTreeSet<String> = changes.changed.keys().chain(&changes.removed).filter_map(|rel| Some(library::kind_in(library::standard_of(rel)?, library::kind_of(rel)?))).collect();
    let mut names = Vec::new();
    let next = library::with_files(prj, &kinds, |files| {
        for rel in &changes.removed {
            if let Some(old) = files.remove(rel) {
                names.push(name_of(rel, &old));
            }
        }
        for (rel, content) in &changes.changed {
            names.push(name_of(rel, content));
            files.insert(rel.clone(), content.clone());
        }
        Ok(())
    })
    .map_err(|e| tr_fmt!("The library files could not be applied: {}", e))?;
    names.retain(|n| !n.ends_with(".order.json"));
    Ok((next, names))
}

#[cfg(test)]
mod tests;
