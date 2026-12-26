//! The state of the repository of a project folder or split project: its branch against the upstream branch, what is
//! under way in it, and the changes not committed, as files and as the two projects to compare. Only reads: neither
//! the index nor the network is touched, so ahead and behind count against the last fetch. The one kind of program the
//! settings of a repository can have run here is a filter; [`programs`] names them first.

use crate::foreign::own_settings;
use crate::repo::{commit_of, entry_in, files_at, filtered, folder_files, git, git_path, git_status, in_work_tree, names_at, offline, project_paths, rev_parse};
use crate::setup::WORKFLOW_FILE;
use openecraft_core::fsys::{self, FileSystem};
use openecraft_core::model::Project;
use openecraft_core::storage::{snapshots, Files, EMBEDDED};
use openecraft_core::store::{fold, is_split_index, journal_history, layout, split_stopped_save};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    /// None while HEAD is no branch (a commit checked out, a rebase).
    pub branch: Option<String>,
    /// The commit of HEAD; none before the first one.
    pub commit: Option<String>,
    pub upstream: Option<String>,
    /// Commits HEAD has and the upstream branch lacks, and the other way round; none without an upstream branch.
    pub ahead_behind: Option<(u64, u64)>,
    pub under_way: Option<UnderWay>,
    /// The files below the folder that differ from HEAD, by their paths in it; ignored ones are left out.
    pub files: BTreeMap<String, FileChange>,
}

/// What git stopped in, or waits to be finished with a commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnderWay {
    Merge,
    SquashMerge,
    Rebase,
    CherryPick,
    Revert,
}

impl UnderWay {
    /// The name in machine readable answers.
    pub fn key(self) -> &'static str {
        match self {
            UnderWay::Merge => "merge",
            UnderWay::SquashMerge => "squash_merge",
            UnderWay::Rebase => "rebase",
            UnderWay::CherryPick => "cherry_pick",
            UnderWay::Revert => "revert",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileChange {
    Added,
    Removed,
    Changed,
    /// Left unmerged by a merge that stopped.
    Conflict,
}

impl FileChange {
    /// The name in machine readable answers.
    pub fn key(self) -> &'static str {
        match self {
            FileChange::Added => "added",
            FileChange::Removed => "removed",
            FileChange::Changed => "changed",
            FileChange::Conflict => "conflict",
        }
    }
}

/// The settings of the repository around `dir` itself, not of the user, that name programs [`status`] would run: git
/// filters a changed file before it compares it. A folder from someone else can bring them with its `.git`. An error
/// with git before 2.26, which cannot tell whose a setting is.
pub fn programs(dir: &Path) -> Result<Vec<String>, String> {
    // The extensions of git LFS are run by its filter, also by the one of the user.
    let filters = |key: &str| key.starts_with("filter.") && (key.ends_with(".clean") || key.ends_with(".process")) || key.starts_with("lfs.extension.") && key.ends_with(".clean");
    let mut names: Vec<String> = own_settings(dir)?.into_iter().map(|(key, _)| key).filter(|key| filters(key)).collect();
    names.sort();
    names.dedup();
    Ok(names)
}

/// The state of the repository around the folder `dir`, the changes of that folder only.
pub fn status(dir: &Path) -> Result<Status, String> {
    offline(|| status_of(dir))
}

fn status_of(dir: &Path) -> Result<Status, String> {
    in_work_tree(dir)?;
    // The paths of `git status` start at the top of the work tree.
    let prefix = git(dir, &["rev-parse", "--show-prefix"], None)?.trim_ascii_end().len();
    // Without the locks git writes no index, and with that runs no hook; a submodule's own settings are not used.
    let mut found = parse(&git(dir, &status_args("."), None)?, prefix);
    found.under_way = under_way(dir)?;
    Ok(found)
}

fn status_args(path: &str) -> [&str; 10] {
    ["--no-optional-locks", "status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all", "--ignore-submodules=dirty", "--no-renames", "--", path]
}

/// [`status`] with the workflow of the set-up, which lies at the top of the repository: a project below the top has it
/// under a path that starts with `../`.
pub fn status_with_workflow(dir: &Path) -> Result<Status, String> {
    let mut found = status(dir)?;
    let up = "../".repeat(rev_parse(dir, "--show-prefix")?.matches('/').count());
    if !up.is_empty() {
        let top = PathBuf::from(rev_parse(dir, "--show-toplevel")?);
        let workflow = parse(&offline(|| git(&top, &status_args(WORKFLOW_FILE), None))?, 0);
        found.files.extend(workflow.files.into_iter().map(|(path, change)| (format!("{up}{path}"), change)));
    }
    Ok(found)
}

/// The output of `git status --porcelain=v2 --branch -z`; `prefix` bytes of each path lead to the folder.
fn parse(out: &[u8], prefix: usize) -> Status {
    let mut found = Status::default();
    for line in out.split(|b| *b == 0) {
        let line = String::from_utf8_lossy(line);
        if let Some(header) = line.strip_prefix("# ") {
            match header.split_once(' ') {
                Some(("branch.oid", oid)) => found.commit = (oid != "(initial)").then(|| oid.to_string()),
                Some(("branch.head", name)) => found.branch = (name != "(detached)").then(|| name.to_string()),
                Some(("branch.upstream", name)) => found.upstream = Some(name.to_string()),
                Some(("branch.ab", counts)) => found.ahead_behind = counts.split_once(' ').and_then(|(a, b)| Some((a.strip_prefix('+')?.parse().ok()?, b.strip_prefix('-')?.parse().ok()?))),
                _ => {}
            }
            continue;
        }
        // The path is the last field and may hold spaces.
        let (path, change) = match line.split_once(' ') {
            Some(("1", rest)) => {
                let fields: Vec<&str> = rest.splitn(8, ' ').collect();
                let &[_, _, in_head, _, in_folder, _, _, path] = &fields[..] else { continue };
                let there = |mode: &str| mode != "000000";
                match (there(in_head), there(in_folder)) {
                    (true, true) => (path.to_string(), FileChange::Changed),
                    (true, false) => (path.to_string(), FileChange::Removed),
                    (false, true) => (path.to_string(), FileChange::Added),
                    (false, false) => continue,
                }
            }
            Some(("u", rest)) => match rest.splitn(10, ' ').nth(9) {
                Some(path) => (path.to_string(), FileChange::Conflict),
                None => continue,
            },
            Some(("?", path)) => (path.to_string(), FileChange::Added),
            _ => continue,
        };
        let Some(path) = path.get(prefix..).filter(|p| !p.is_empty()) else { continue };
        // A file taken out of the index and still in the folder comes twice, as removed and as not tracked.
        let twice = found.files.insert(path.to_string(), change).is_some();
        if twice {
            found.files.insert(path.to_string(), FileChange::Changed);
        }
    }
    found
}

fn under_way(dir: &Path) -> Result<Option<UnderWay>, String> {
    // A rebase that stopped has a CHERRY_PICK_HEAD too.
    if git_path(dir, "rebase-merge")?.exists() || git_path(dir, "rebase-apply")?.exists() {
        return Ok(Some(UnderWay::Rebase));
    }
    for (head, what) in [("MERGE_HEAD", UnderWay::Merge), ("CHERRY_PICK_HEAD", UnderWay::CherryPick), ("REVERT_HEAD", UnderWay::Revert)] {
        if git_status(dir, &["rev-parse", "-q", "--verify", head])?.0 == 0 {
            return Ok(Some(what));
        }
    }
    // Between two commits of a cherry-pick or revert of several only the list of those to do is left.
    let to_do = std::fs::read_to_string(git_path(dir, "sequencer/todo")?).unwrap_or_default();
    match to_do.split_whitespace().next() {
        Some("pick" | "p") => return Ok(Some(UnderWay::CherryPick)),
        Some("revert") => return Ok(Some(UnderWay::Revert)),
        _ => {}
    }
    Ok(git_path(dir, "SQUASH_MSG")?.exists().then_some(UnderWay::SquashMerge))
}

/// Whether `path` is a file of the project of the manifest or index `entry`, its history and snapshots included.
pub fn of_project(entry: &str, path: &str) -> bool {
    let below = |folder: &str| path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    path.eq_ignore_ascii_case(entry) || project_paths(entry).iter().any(|p| below(p)) || below(journal_history::DIR) || below(snapshots::DIR)
}

/// The files of `status` that the changes of the project of the manifest or index `entry` do not name: those that are
/// not of it, those git left unmerged and, where no change is `named`, all of them.
pub fn unnamed<'a>(entry: &'a str, status: &'a Status, named: bool) -> impl Iterator<Item = (&'a str, FileChange)> {
    status.files.iter().map(|(path, change)| (path.as_str(), *change)).filter(move |(path, change)| !named || *change == FileChange::Conflict || !of_project(entry, path))
}

/// The two projects whose difference (`openecraft_core::compare::changes`) names what is not committed.
pub struct States {
    /// The project as HEAD has it; none when it is in no commit yet.
    pub before: Option<Project>,
    /// The project as its files are now.
    pub after: Project,
    /// The manifest or index of `before` in the repository, where the project was renamed or moved since HEAD.
    pub moved_from: Option<String>,
}

/// The project of the manifest or index `entry` in `dir` as the commit of `status` has it, with all its content; none
/// when it is in no commit yet. An error where some of the content is not on this computer (git LFS): differences are
/// taken over from this project.
pub fn committed(dir: &Path, entry: &str, status: &Status) -> Result<Option<Project>, String> {
    let Some(found) = offline(|| at_head(dir, entry, status, &[snapshots::DIR], &|_| true))? else { return Ok(None) };
    if let Some((path, _)) = found.files.iter().find(|(path, content)| filtered(path, content).is_some()) {
        return Err(tr_fmt!("The last commit has {} only in the form of a git filter (such as large file storage), and its content is not on this computer", path));
    }
    layout::read_files(&found.name, &found.files).map(Some)
}

/// The project of the manifest or index `entry` in `dir` as the revision `rev` has it, to draw it: also from its old
/// place there; none where the revision does not have it. Nothing is fetched and no filter is run, so a document whose
/// content is not on this computer is as the commit has it.
pub fn at_revision(dir: &Path, entry: &str, rev: &str) -> Result<Option<Project>, String> {
    let read = || at_head(dir, entry, &Status { commit: Some(commit_of(dir, rev)?), ..Default::default() }, &[snapshots::DIR], &|_| true);
    offline(read)?.map(|found| layout::read_files(&found.name, &found.files)).transpose()
}

/// The files of a project as the commit of HEAD has them.
pub(crate) struct AtHead {
    /// Its manifest or index in `files`.
    name: String,
    pub(crate) files: Files,
    pub(crate) moved_from: Option<String>,
}

/// The project of `entry` in the commit of `status`, also at its old place there.
pub(crate) fn at_head(dir: &Path, entry: &str, status: &Status, more: &[&str], whole: &dyn Fn(&str) -> bool) -> Result<Option<AtHead>, String> {
    let Some(head) = &status.commit else { return Ok(None) };
    if let Some(files) = files_at(dir, head, entry, more, whole)? {
        return Ok(Some(AtHead { name: entry.to_string(), files, moved_from: None }));
    }
    let old = at_old_place(dir, head, entry, more, whole)?;
    Ok(old.map(|(path, files)| AtHead { name: path.rsplit('/').next().unwrap_or(&path).to_string(), files, moved_from: Some(path) }))
}

/// The [`States`] of the project of the manifest or index `entry` in `dir`. `status`: that of `dir`. Documents and
/// models that did not change have no content in them: they are for their difference only ([`committed`]).
pub fn states(dir: &Path, entry: &str, status: &Status) -> Result<States, String> {
    offline(|| states_of(dir, entry, status))
}

/// Whether a save of the project is under way or was stopped: some files are of the state before it, some of the one after it.
pub(crate) fn save_under_way(dir: &Path, entry: &str) -> bool {
    split_stopped_save(&dir.join(entry)).is_some() || [fold::JOURNAL, fold::STAGED].iter().any(|journal| fsys::Native.exists(&dir.join(journal)))
}

fn states_of(dir: &Path, entry: &str, status: &Status) -> Result<States, String> {
    if save_under_way(dir, entry) {
        return Err(tr("A save of the project was stopped: open the project once, which finishes it").into());
    }
    // The content of a document or model counts only where git found it changed.
    let changed = |path: &str| status.files.contains_key(path);
    let (before, moved_from) = match at_head(dir, entry, status, &[], &changed)? {
        Some(found) => (Some(read(&found.name, found.files)?), found.moved_from),
        None => (None, None),
    };
    let mut files = folder_files(dir, entry, &changed)?;
    files.retain(|path, _| !path.starts_with(&format!("{}/", journal_history::DIR)));
    Ok(States { before, after: read(entry, files)?, moved_from })
}

/// The project of `files`. An embedded file that was not read holds its path, which names its content: a page that
/// shows another one of the project differs.
pub(crate) fn read(entry: &str, mut files: Files) -> Result<Project, String> {
    for (path, content) in &mut files {
        if content.is_empty() && (path.starts_with("documents/") || path.starts_with(EMBEDDED)) {
            *content = path.clone().into_bytes();
        }
    }
    layout::read_files(entry, &files)
}

/// The project of `entry` in `dir` where the commit `head` has it under another name or in another folder ([`old_entry`]):
/// its manifest or index there and its files.
fn at_old_place(dir: &Path, head: &str, entry: &str, more: &[&str], whole: &dyn Fn(&str) -> bool) -> Result<Option<(String, Files)>, String> {
    let Some((top, path)) = old_entry(dir, head, entry)? else { return Ok(None) };
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
    let files = files_at(&top, &format!("{head}:{folder}"), name, more, whole)?;
    Ok(files.map(|files| (path, files)))
}

/// The folder the commit `head` has the project of `entry` in, as `git rev-parse --show-prefix` gives it, where that is not
/// `dir`: the project was moved and that is in no commit yet.
pub(crate) fn old_folder(dir: &Path, head: &str, entry: &str) -> Result<Option<String>, String> {
    let names = names_at(dir, head)?;
    if names.contains(&entry_in(&names, entry)) {
        return Ok(None);
    }
    Ok(old_entry(dir, head, entry)?.map(|(_, path)| path.rfind('/').map_or(String::new(), |end| path[..=end].to_string())))
}

/// The top of the work tree, and the manifest or index of `entry` where the commit `head` has it elsewhere, by its path in
/// the repository. That file is gone from the work tree and has the same project ID; the index of a split project, which
/// has none, is looked for in `dir` only.
fn old_entry(dir: &Path, head: &str, entry: &str) -> Result<Option<(PathBuf, String)>, String> {
    let line = |what| git(dir, &["rev-parse", what], None).map(|out| String::from_utf8_lossy(&out).trim_end_matches(['\r', '\n']).to_string());
    let (top, prefix) = (PathBuf::from(line("--show-toplevel")?), line("--show-prefix")?);
    let manifest = layout::is_manifest(Path::new(entry));
    let id = fsys::Native.read(&dir.join(entry)).ok().and_then(|content| layout::id_in(&content));
    let listing = git(&top, &["ls-tree", "-r", "-z", "--name-only", head], None)?;
    for path in String::from_utf8_lossy(&listing).split('\0') {
        let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
        let candidate = if manifest { id.is_some() && layout::is_manifest(Path::new(name)) } else { folder == prefix.trim_end_matches('/') && is_split_index(Path::new(name)) };
        if !candidate || top.join(path).exists() || manifest && layout::id_in(&git(&top, &["cat-file", "blob", &format!("{head}:{path}")], None)?) != id {
            continue;
        }
        return Ok(Some((top, path.to_string())));
    }
    Ok(None)
}

#[cfg(test)]
mod tests;
