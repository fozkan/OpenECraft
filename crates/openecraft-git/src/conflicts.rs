//! The conflicts of a merge that waits in the work tree (roadmap 3.29 PR 7): [`read`] merges the files git left unmerged again
//! from their three sides in the index and names each value both sides changed; [`finish`] merges them with the side the
//! user took for each, checks the project as it will be committed and commits the merge. The files of the folder change
//! last, and are put back when the commit fails, so that the merge can still be taken back ([`crate::sync::take_back`]).

use crate::commit::{check, has_author, Done, Work};
use crate::merge_check::{give_again, names, object_at, Names, Sides};
use crate::repo::{commit_of, files_at, git, git_path, git_status, merge_bases, offline, rev_parse};
use crate::run::Scratch;
use crate::status::{of_project, save_under_way, status, UnderWay};
use crate::sync::{asks, differing, Asked, Order};
use openecraft_core::fsys::{self, display_path, FileSystem};
use openecraft_core::model::Project;
use openecraft_core::storage::merge::{bring_back, resolve, Change, Choices, Conflict, Resolved};
use openecraft_core::storage::{snapshots, Files};
use openecraft_core::store::{fold, journal_history, layout};
use openecraft_i18n::{io_error, tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The new content of files by their paths in the folder; none: the file goes.
type Changed = BTreeMap<String, Option<Vec<u8>>>;

/// What git left unmerged.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Conflicts {
    pub items: Vec<Item>,
    /// The files, from the top of the repository, that are not merged here: resolved with git, before the merge is finished.
    pub left: Vec<String>,
    /// The commits and the unmerged files it was read from.
    state: String,
}

/// A conflict in a file of the project.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub conflict: Conflict,
    /// The name of the object it is of, where the files tell it.
    pub object: Option<String>,
}

impl Item {
    /// The key of the side taken.
    pub fn key(&self) -> (String, String) {
        (self.conflict.file.clone(), self.conflict.place.clone())
    }

    /// Why the file cannot be merged here at all.
    pub fn refused(&self) -> Option<&str> {
        match &self.conflict.change {
            Change::Refused(why) => Some(why),
            _ => None,
        }
    }
}

impl Conflicts {
    /// The conflicts without a side in `choices`.
    pub fn undecided(&self, choices: &Choices) -> usize {
        self.items.iter().filter(|item| !choices.contains_key(&item.key())).count()
    }

    /// The sides of `choices`, made for `before`, that are still of what is shown: the same conflict of the same two commits.
    pub fn still_chosen(&self, before: &Conflicts, mut choices: Choices) -> Choices {
        let commits = |of: &Conflicts| of.state.split(' ').take(2).map(str::to_string).collect::<Vec<_>>();
        let same = commits(self) == commits(before);
        choices.retain(|key, _| same && self.items.iter().any(|item| item.key() == *key && before.items.contains(item)));
        choices
    }

    /// Whether something has to be resolved with git first.
    pub fn is_blocked(&self) -> bool {
        !self.left.is_empty() || self.items.iter().any(|item| item.refused().is_some())
    }
}

/// A tag or number both sides gave to different objects.
#[derive(Clone, Debug, PartialEq)]
pub struct Number {
    /// What it becomes, or that it stays.
    pub text: String,
    /// Why it stays.
    pub why: Option<String>,
}

/// What became of [`finish`].
#[derive(Debug, PartialEq)]
pub enum Finished {
    /// Nothing was changed: these numbers are given again with the merge, or stay twice. They have to be agreed to.
    Numbers(Vec<Number>),
    Done(Done),
}

/// The three sides of a merge.
struct Merge {
    /// The folder of the project from the top of the repository, with a slash at its end.
    prefix: String,
    sides: Sides,
    unmerged: BTreeSet<String>,
    left: Vec<String>,
    state: String,
}

/// The conflicts of the merge under way in `dir`; none without one, also during a rebase or cherry-pick.
pub fn read(dir: &Path, entry: &str) -> Result<Option<Conflicts>, String> {
    if status(dir)?.under_way != Some(UnderWay::Merge) {
        return Ok(None);
    }
    offline(|| {
        let merge = sides(dir, entry)?;
        let found = resolved(&merge, &Choices::new());
        // A side that cannot be read as a project gives no names.
        let maps: Vec<Names> = if found.conflicts.is_empty() { Vec::new() } else { [&merge.sides.ours, &merge.sides.theirs].map(|files| layout::read_files(entry, files).map(|prj| names(&prj)).unwrap_or_default()).into() };
        let items = found.conflicts.into_iter().map(|conflict| Item { object: object_at(&conflict.file, &conflict.place, &maps), conflict }).collect();
        Ok(Some(Conflicts { items, left: merge.left, state: merge.state }))
    })
}

fn resolved(merge: &Merge, choices: &Choices) -> Resolved {
    resolve(&merge.sides.base, &merge.sides.ours, &merge.sides.theirs, &merge.unmerged, choices)
}

/// Reads the sides of the merge under way: the commits, and over them what the index holds of the unmerged files.
fn sides(dir: &Path, entry: &str) -> Result<Merge, String> {
    let heads = git_path(dir, "MERGE_HEAD")?;
    let heads = fsys::Native.read(&heads).map_err(|e| tr_fmt!("Cannot read {}: {}", display_path(&heads), io_error(&e)))?;
    if String::from_utf8_lossy(&heads).lines().count() != 1 {
        return Err(tr("More than two commits are merged at once: finish the merge with git, or take it back").into());
    }
    let (ours, theirs) = (commit_of(dir, "HEAD")?, commit_of(dir, "MERGE_HEAD")?);
    let at = |rev: &str| files_at(dir, rev, entry, &[journal_history::DIR], &|_| false);
    let base = merge_bases(dir, &ours, &theirs)?.first().map(|base| at(base)).transpose()?.flatten();
    let missing = || tr_fmt!("{} is missing at this revision", entry);
    let mut sides = Sides::of(base.unwrap_or_default(), at(&ours)?.ok_or_else(missing)?, at(&theirs)?.ok_or_else(missing)?)?;

    let top = PathBuf::from(rev_parse(dir, "--show-toplevel")?);
    let prefix = rev_parse(dir, "--show-prefix")?;
    let listed = String::from_utf8_lossy(&git(&top, &["ls-files", "-u", "-z"], None)?).into_owned();
    // By path: the stage, and the blob where it is a plain file.
    let mut stages: BTreeMap<&str, Vec<(usize, Option<&str>)>> = BTreeMap::new();
    for line in listed.split('\0') {
        let Some((meta, path)) = line.split_once('\t') else { continue };
        if let [mode, blob, stage] = meta.split(' ').collect::<Vec<_>>()[..] {
            stages.entry(path).or_default().push((stage.parse().unwrap_or(0), mode.starts_with("100").then_some(blob)));
        }
    }
    let (mut unmerged, mut left) = (BTreeSet::new(), Vec::new());
    for (path, stages) in stages {
        let inside = path.strip_prefix(&prefix).filter(|name| is_merged_here(entry, name) && stages.iter().all(|(_, blob)| blob.is_some()));
        let Some(name) = inside else {
            left.push(path.to_string());
            continue;
        };
        for (stage, files) in [&mut sides.base, &mut sides.ours, &mut sides.theirs].into_iter().enumerate() {
            match stages.iter().find(|(at, _)| *at == stage + 1) {
                Some((_, Some(blob))) => _ = files.insert(name.to_string(), git(dir, &["cat-file", "blob", blob], None)?),
                _ => _ = files.remove(name),
            }
        }
        unmerged.insert(name.to_string());
    }
    Ok(Merge { prefix, sides, unmerged, left, state: format!("{ours} {theirs} {listed}") })
}

/// Whether `name` is a file of the project that is merged by its records: not its history and snapshots, nor what is embedded.
fn is_merged_here(entry: &str, name: &str) -> bool {
    let below = |folder: &str| name.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'));
    of_project(entry, name) && (name.eq_ignore_ascii_case(entry) || name.ends_with(".json")) && ![journal_history::DIR, snapshots::DIR, "documents", "models", "files"].into_iter().any(below)
}

/// Merges the files with the sides `choices` of what `seen` lists, checks the project and commits the merge. `agreed`: the
/// numbers of an earlier answer the user has seen. An error: the files and the merge are as they were, unless it says so.
pub fn finish(order: &Order, seen: &Conflicts, choices: &Choices, agreed: &[Number], cancelled: &dyn Fn() -> bool) -> Result<Asked<Finished>, String> {
    if let Some(question) = asks(order)? {
        return Ok(Asked::Asks(question));
    }
    let (dir, entry) = (order.dir, order.entry);
    let now = status(dir)?;
    if now.under_way != Some(UnderWay::Merge) {
        return Err(tr("No merge is under way").into());
    }
    if now.branch.is_none() {
        return Err(tr("Without a branch a commit would belong to none and get lost: switch to a branch with git, then commit here").into());
    }
    if save_under_way(dir, entry) {
        return Err(tr("A save of the project was stopped: open the project once, which finishes it").into());
    }
    if !has_author(dir)? {
        return Err(tr("Git does not know who you are, and the merge needs an author: set user.name and user.email with git config, then finish it").into());
    }
    let lock = git_path(dir, "index.lock")?;
    if lock.exists() {
        return Err(tr_fmt!("Another git command works in this repository, or one that was stopped left the file {}", display_path(&lock)));
    }
    let merge = offline(|| sides(dir, entry))?;
    if merge.state != seen.state {
        return Err(tr("The conflicts changed meanwhile: look at them again").into());
    }
    if seen.is_blocked() {
        return Err(tr("Files are left that are not merged here: resolve them with git first").into());
    }
    if seen.undecided(choices) > 0 {
        return Err(tr("Not every conflict is decided").into());
    }
    let Resolved { mut files, conflicts } = resolved(&merge, choices);

    let top = PathBuf::from(rev_parse(dir, "--show-toplevel")?);
    let work = Work { dir, top: &top, scratch: Scratch::new(dir)?, cancelled };
    let own = work.scratch.file("");
    std::fs::copy(git_path(dir, "index")?, &own).map_err(|e| crate::run::cannot_write(&own, &e))?;
    let mut tree = staged(&work, &merge.prefix, &files)?;
    if conflicts.iter().any(|c| matches!(c.change, Change::Deleted(_))) {
        let merged = offline(|| files_at(dir, &tree, entry, &[], &|_| false))?.ok_or_else(|| tr_fmt!("{} is missing at this revision", entry))?;
        let back = bring_back(&merged, [&merge.sides.base, &merge.sides.ours, &merge.sides.theirs], &conflicts, choices);
        if !back.is_empty() {
            let back: Changed = back.into_iter().map(|(name, content)| (name, Some(content))).collect();
            tree = staged(&work, &merge.prefix, &back)?;
            files.extend(back);
        }
    }
    let (given, again) = offline(|| numbers(dir, entry, &tree, &merge.sides))?;
    if given != agreed {
        return Ok(Asked::Done(Finished::Numbers(given)));
    }
    if !again.is_empty() {
        tree = staged(&work, &merge.prefix, &again)?;
        files.extend(again);
    }
    check(dir, entry, &tree)?;
    if cancelled() {
        return Err(crate::sync::cancelled_text());
    }
    // Until the files are written, not longer: a hook of the commit may write the folder too.
    let turn = turn(dir, entry)?;
    as_git_left_them(dir, &merge.prefix, &files)?;
    commit(&work, &merge.prefix, &files, turn, entry).map(|done| Asked::Done(Finished::Done(done)))
}

/// Puts `files` into the index of `work`; the tree of it.
fn staged(work: &Work, prefix: &str, files: &Changed) -> Result<String, String> {
    let mut lines = Vec::new();
    for (name, content) in files {
        let line = match content {
            Some(content) => {
                let blob = String::from_utf8_lossy(&git(work.top, &["hash-object", "-w", "--stdin"], Some(content.clone()))?).trim().to_string();
                format!("100644 {blob} 0\t{prefix}{name}\0")
            }
            // Without a mode the path goes, whatever its length says of the hash.
            None => format!("0 {} 0\t{prefix}{name}\0", "0".repeat(rev_parse(work.dir, "HEAD")?.len())),
        };
        lines.extend(line.into_bytes());
    }
    work.run(work.top, true, &["update-index", "-z", "--index-info"], &lines)?;
    Ok(work.run(work.top, true, &["write-tree"], b"")?.trim().to_string())
}

/// The tags and numbers both sides gave to different objects of the project as `tree` has it: what becomes of them, and the
/// files that change with it.
fn numbers(dir: &Path, entry: &str, tree: &str, sides: &Sides) -> Result<(Vec<Number>, Changed), String> {
    let missing = || tr_fmt!("{} is missing at this revision", entry);
    let projects = [layout::read_files(entry, &sides.ours)?, layout::read_files(entry, &sides.theirs)?];
    let given_again = |files: &Files| -> Result<_, String> {
        let mut next = layout::read_files(entry, files)?;
        let given = give_again(&mut next, entry, files, sides, projects.each_ref())?;
        Ok((next, given))
    };
    let (_, given) = given_again(&files_at(dir, tree, entry, &[], &|_| false)?.ok_or_else(missing)?)?;
    let theirs: &Project = &projects[1];
    let of = names(theirs);
    let mut out: Vec<Number> = given.tags.iter().map(|again| (again, false)).chain(given.wires.iter().map(|again| (again, true))).map(|(again, wire)| {
        let place = of.get(&again.id).cloned().unwrap_or_default();
        let text = if wire { tr_fmt!("Wire number {} of the other branch becomes {}: {}", again.from, again.to, place) } else { tr_fmt!("Tag {} of the other branch becomes {}: {}", again.from, again.to, place) };
        Number { text, why: None }
    }).collect();
    let text = |value: &serde_json::Value| value.as_str().unwrap_or_default().to_string();
    out.extend(given.left.iter().map(|finding| Number { text: text(&finding["text"]), why: Some(text(&finding["reason"])) }));
    if given.tags.is_empty() && given.wires.is_empty() {
        return Ok((out, BTreeMap::new()));
    }
    // To save it, with its documents and models: a file is named by what it holds.
    let files = files_at(dir, tree, entry, &[snapshots::DIR], &|_| true)?.ok_or_else(missing)?;
    let mut changed = layout::saved_over(entry, &files, &given_again(&files)?.0)?;
    changed.retain(|name, _| is_merged_here(entry, name));
    Ok((out, changed))
}

/// An error where a file that is to be written is neither as the merge left it nor as it will be: that would be lost.
fn as_git_left_them(dir: &Path, prefix: &str, files: &Changed) -> Result<(), String> {
    if git_status(dir, &["rev-parse", "-q", "--verify", "AUTO_MERGE^{tree}"])?.0 != 0 {
        return Err(tr("This git does not note what a merge left in the files, so changes in them could get lost: finish the merge with git, or install git 2.33 or newer").into());
    }
    let changed = offline(|| differing(dir, &["AUTO_MERGE"]))?;
    let other = files.iter().find(|(name, content)| changed.contains(&format!("{prefix}{name}")) && fsys::Native.read(&dir.join(name)).ok() != **content);
    match other {
        Some((name, _)) => Err(tr_fmt!("{} changed since the merge stopped, and finishing it here would lose that: finish the merge with git", name)),
        None => Ok(()),
    }
}

fn write(path: &Path, content: Option<&[u8]>) -> Result<(), String> {
    let fs = fsys::Native;
    let done = match content {
        Some(content) => path.parent().map_or(Ok(()), |dir| fs.create_dir_all(dir)).and_then(|()| fs.write_atomic(path, content)),
        None if !fs.exists(path) => Ok(()),
        None => fs.remove_file(path),
    };
    done.map_err(|e| crate::run::cannot_write(path, &e))
}

/// The right to write the project folder; none for a split project, which has no such lock.
fn turn(dir: &Path, entry: &str) -> Result<Option<fold::Turn>, String> {
    if layout::is_manifest(&dir.join(entry)) { fold::turn(&fsys::Native, dir).map(Some) } else { Ok(None) }
}

/// Writes `files` into the folder, which `held` is for until then, and commits the index of `work`, which has them, as the
/// merge; without a commit the files are put back.
fn commit(work: &Work, prefix: &str, files: &Changed, held: Option<fold::Turn>, entry: &str) -> Result<Done, String> {
    let head = commit_of(work.dir, "HEAD")?;
    let mut before = Vec::new();
    let mut written = Ok(());
    for (name, content) in files {
        let path = work.dir.join(name);
        let was = fsys::Native.read(&path).map(Some).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(None) } else { Err(e) });
        written = was.map_err(|e| tr_fmt!("Cannot read {}: {}", display_path(&path), io_error(&e))).and_then(|was| {
            before.push((path.clone(), was));
            write(&path, content.as_deref())
        });
        if written.is_err() {
            break;
        }
    }
    drop(held);
    let ran = written.and_then(|()| work.run(work.top, true, &["commit", "-q", "--no-edit", "--cleanup=strip"], b""));
    let mut note = None;
    if let Err(e) = ran {
        // Also an error can come after the commit, as when a hook that runs after it is stopped.
        if commit_of(work.dir, "HEAD")? == head {
            let _turn = turn(work.dir, entry);
            // One that fails keeps no other from being put back.
            let left: Vec<String> = before.iter().filter_map(|(path, was)| write(path, was.as_deref()).err()).collect();
            return Err(if left.is_empty() { e } else { tr_fmt!("The merge was not finished, and not every file could be put back: {}", left.join("; ")) });
        }
        note = Some(e);
    }
    let commit = rev_parse(work.dir, "HEAD")?;
    // The index of the repository still has the unmerged files.
    if let Err(e) = work.settle(&files.keys().map(|name| format!("{prefix}{name}")).collect()) {
        note = Some(tr_fmt!("The commit was made, but git still lists its files as staged: {}", e));
    }
    Ok(Done { commit: commit.get(..8).unwrap_or(&commit).to_string(), note })
}

#[cfg(test)]
mod tests;
