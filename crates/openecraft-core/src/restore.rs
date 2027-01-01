//! Restoring an archive into a folder (roadmap F01.8): what it holds, what that does to the files
//! that are there, and the restore itself. The archive is unpacked in memory first, so that the
//! comparison is of the files as they would be written. Nothing is written over: a project in the
//! folder is moved aside as a whole and named in the messages.

use crate::archive::{self, Conversion, Manifest};
use crate::fsys::{self, FileSystem, Fs, MemoryFs};
use crate::project_copy::Scope;
use crate::store::{layout, local, ProjectFolderStore};
use openecraft_i18n::{io_error, tr, tr_fmt};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a restore does to a file of the folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    /// In both, with different content.
    Replaced,
    /// Only in the folder: afterwards it is only in the copy kept.
    Removed,
    /// Only in the archive.
    New,
    Same,
}

impl Change {
    pub const ALL: [Change; 4] = [Change::Replaced, Change::Removed, Change::New, Change::Same];

    /// Name in the command line and the MCP server.
    pub fn key(self) -> &'static str {
        match self {
            Change::Replaced => "replaced",
            Change::Removed => "removed",
            Change::New => "new",
            Change::Same => "same",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Change::Replaced => tr("Replaced"),
            Change::Removed => tr("Removed"),
            Change::New => tr("New"),
            Change::Same => tr("Unchanged"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The file below the folder, with `/`.
    pub name: String,
    pub bytes: u64,
    pub change: Change,
}

/// What restoring an archive into a folder would do.
#[derive(Clone, Debug)]
pub struct Plan {
    pub manifest: Manifest,
    /// The files, those that change something first.
    pub items: Vec<Item>,
    /// The manifest of the project that is in the folder now.
    pub there: Option<PathBuf>,
    /// Why the archive cannot be restored into the folder.
    pub refused: Option<String>,
    pub notes: Vec<String>,
}

impl Plan {
    pub fn count(&self, change: Change) -> usize {
        self.items.iter().filter(|i| i.change == change).count()
    }
}

#[derive(Clone, Debug)]
pub struct Restored {
    /// The manifest of the project folder written.
    pub path: PathBuf,
    /// Where the project that was in the folder is now.
    pub kept: Option<PathBuf>,
    pub messages: Vec<String>,
}

/// What restoring the archive `bytes` into the folder `dir` would do. An error for an archive that cannot be read.
pub fn plan(bytes: &[u8], dir: &Path) -> Result<Plan, String> {
    plan_in(&fsys::native(), bytes, dir)
}

/// [`plan`] on the file system `fs`.
pub fn plan_in(fs: &Fs, bytes: &[u8], dir: &Path) -> Result<Plan, String> {
    let (files, conv) = unpacked(bytes)?;
    let there = project_in(&**fs, dir);
    let mut old: BTreeMap<String, (PathBuf, u64)> = BTreeMap::new();
    if there.is_some() {
        for (path, stat) in layout::walk_listed(&**fs, dir) {
            let Ok(rel) = path.strip_prefix(dir) else { continue };
            let rel = rel.to_string_lossy().replace('\\', "/");
            if !layout::volatile(&rel) && !rel.starts_with(".git/") {
                old.insert(rel, (path, stat.len));
            }
        }
    }
    let mut items = Vec::new();
    for (name, content) in &files {
        let change = match old.remove(name) {
            None => Change::New,
            Some((path, len)) if len == content.len() as u64 && fs.read(&path).is_ok_and(|c| c == *content) => Change::Same,
            Some(_) => Change::Replaced,
        };
        items.push(Item { name: name.clone(), bytes: content.len() as u64, change });
    }
    items.extend(old.into_iter().map(|(name, (_, bytes))| Item { name, bytes, change: Change::Removed }));
    items.sort_by(|a, b| (a.change, &a.name).cmp(&(b.change, &b.name)));
    Ok(Plan { manifest: archive::manifest(bytes).unwrap_or_default(), items, refused: refusal(&**fs, dir, there.as_deref()), there, notes: notes(bytes, &conv) })
}

/// Restores the archive `bytes` into the folder `dir`, a new or empty one or, with `replace`, one with a project: that is
/// kept beside it as `<folder>.before-restore-<date>.bak`. A restore that fails puts it back.
pub fn restore(bytes: &[u8], dir: &Path, replace: bool) -> Result<Restored, String> {
    restore_in(&fsys::native(), bytes, dir, replace)
}

/// [`restore`] on the file system `fs`.
pub fn restore_in(fs: &Fs, bytes: &[u8], dir: &Path, replace: bool) -> Result<Restored, String> {
    // Unpacked before anything is moved: a damaged archive leaves the folder as it was.
    let plan = plan_in(fs, bytes, dir)?;
    if let Some(why) = &plan.refused {
        return Err(why.clone());
    }
    if let (Some(there), false) = (&plan.there, replace) {
        return Err(tr_fmt!("The folder {} holds the project {}: it is only replaced when that is asked for", dir.display(), file_name(there)));
    }
    let aside = plan.there.is_some().then(|| set_aside(&**fs, dir)).transpose()?;
    // Behind a link the project is written where the one before was, so that the link leads to it again.
    let to = aside.as_ref().map_or(dir, |(whole, _)| whole.as_path());
    ProjectFolderStore::unpack_in(fs, bytes, to).map_err(|e| match &aside {
        None => e,
        Some((whole, kept)) => match put_back(&**fs, kept, whole) {
            Ok(()) => e,
            Err(back) => tr_fmt!("{}. The project that was in the folder is kept as {}: {}", e, kept.display(), io_error(&back)),
        },
    })?;
    let kept = aside.map(|(_, kept)| kept);
    let count = |change: Change| plan.count(change);
    let path = project_in(&**fs, dir).unwrap_or_else(|| dir.to_path_buf());
    let mut messages = vec![tr_fmt!("{} files restored into {}", plan.items.len() - count(Change::Removed), dir.display())];
    if let Some(kept) = &kept {
        messages.push(tr_fmt!("{} files replaced, {} removed, {} new, {} unchanged", count(Change::Replaced), count(Change::Removed), count(Change::New), count(Change::Same)));
        messages.push(tr_fmt!("The project that was in the folder is kept as {}", kept.display()));
    }
    messages.extend(plan.notes.iter().cloned());
    Ok(Restored { path, kept, messages })
}

/// The files a restore writes, by their names below the folder.
fn unpacked(bytes: &[u8]) -> Result<(BTreeMap<String, Vec<u8>>, Conversion), String> {
    if !archive::is_archive(bytes) {
        return Err(tr("The file is no project archive").to_string());
    }
    let memory = Arc::new(MemoryFs::new());
    let fs: Fs = memory.clone();
    let dir = Path::new("/restored");
    let conv = ProjectFolderStore::unpack_in(&fs, bytes, dir)?;
    let mut files = BTreeMap::new();
    for path in memory.files() {
        let Ok(rel) = path.strip_prefix(dir) else { continue };
        let rel = rel.to_string_lossy().replace('\\', "/");
        if !layout::volatile(&rel) {
            files.insert(rel, fs.read(&path).map_err(|e| io_error(&e))?);
        }
    }
    Ok((files, conv))
}

/// What the user is to know of the archive besides its files.
fn notes(bytes: &[u8], conv: &Conversion) -> Vec<String> {
    let held = archive::manifest(bytes).unwrap_or_default();
    let mut notes: Vec<String> = conv.message().into_iter().collect();
    if let Some(scope) = Some(held.scope.as_str()).filter(|s| !s.is_empty()).and_then(|s| Scope::parse(s).ok()).filter(|s| *s != Scope::Full) {
        notes.push(tr_fmt!("The archive does not hold the whole project: {}", scope.title()));
    }
    if held.files.iter().any(|f| f == archive::PDF_FILE) {
        notes.push(tr("The PDF of the archive stays in the archive").to_string());
    }
    notes
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The manifest of the project folder `dir`.
fn project_in(fs: &dyn FileSystem, dir: &Path) -> Option<PathBuf> {
    fs.list(dir).ok()?.into_iter().find(|e| !e.stat.is_dir && layout::is_manifest(&e.path)).map(|e| e.path)
}

/// Why nothing is restored into `dir`, where the project `there` is.
fn refusal(fs: &dyn FileSystem, dir: &Path, there: Option<&Path>) -> Option<String> {
    let Some(there) = there else {
        let found = fs.list(dir).ok().filter(|found| !found.is_empty());
        return match found {
            Some(found) => Some(layout::not_empty(dir, &found)),
            None => fs.is_file(dir).then(|| tr_fmt!("{} is a file, not a folder", dir.display())),
        };
    };
    if fs.exists(&dir.join(".git")) {
        return Some(tr_fmt!("{} is a git repository: restore into another folder, or take the earlier state from git", dir.display()));
    }
    (local::is_hosted(fs, dir) || local::is_leased(fs, dir)).then(|| tr_fmt!("{} is open in another program: close it there or choose another place", there.display()))
}

/// Moves the folder `dir` beside itself. Returns where it was, behind links, and where it is now.
fn set_aside(fs: &dyn FileSystem, dir: &Path) -> Result<(PathBuf, PathBuf), String> {
    let cannot = |e: &std::io::Error| tr_fmt!("The project in {} cannot be moved aside: {}", dir.display(), io_error(e));
    let whole = PathBuf::from(fsys::display_path(&fs.canonicalize(dir).map_err(|e| cannot(&e))?));
    let Some(name) = whole.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return Err(tr_fmt!("{} is at the root of a drive: no copy of the original can be kept beside it; move the project into a folder of its own first", dir.display()));
    };
    let secs = fs.now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let today = openecraft_parts::date_from_unix(secs);
    let base = format!("{name}.before-restore-{today}");
    let kept = (1..).map(|n| whole.with_file_name(if n == 1 { format!("{base}.bak") } else { format!("{base}-{n}.bak") })).find(|k| !fs.exists(k)).unwrap_or_default();
    fs.rename(&whole, &kept).map_err(|e| cannot(&e))?;
    Ok((whole, kept))
}

/// Moves the folder `kept` back to `whole`, in place of what a restore that failed left there, if anything.
fn put_back(fs: &dyn FileSystem, kept: &Path, whole: &Path) -> std::io::Result<()> {
    if fs.exists(whole) {
        fsys::remove_tree(fs, whole)?;
    }
    fs.rename(kept, whole)
}

#[cfg(test)]
mod tests;
