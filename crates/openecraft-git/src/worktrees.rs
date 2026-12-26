//! The linked work trees of the repository: a folder of its own with a branch of its own for the task of an agent, beside
//! the repository, so that the project open in the editor stays as it is. Its objects get a client number of their own
//! (`openecraft_core::working_copy`). One is removed only when nothing in it would be lost, and never forced.

use crate::branches::{check_free, check_name, late_hook};
use crate::foreign::hooks_can_change;
use crate::repo::{git, no_hooks, rev_parse};
use crate::status::{save_under_way, status};
use crate::sync::{asks, cancelled_text, run, succeed, Asked, Order};
use openecraft_core::fsys::{display_path, resolved_path, Native};
use openecraft_core::store::local::{Client, Join};
use openecraft_core::store::{layout, replay};
use openecraft_i18n::{io_error, tr, tr_fmt};
use std::path::{Path, PathBuf};

/// A work tree beside the one of the project.
#[derive(Clone, Debug, PartialEq)]
pub struct Tree {
    /// Its top folder.
    pub top: PathBuf,
    /// The folder of the project in it, for `OPENECRAFT_MCP_ROOT`.
    pub folder: PathBuf,
    /// None: a commit is checked out.
    pub branch: Option<String>,
    /// The work tree of the repository itself, which is not removed.
    pub main: bool,
}

/// A work tree of the repository as `git worktree list` tells it.
struct Listed {
    top: PathBuf,
    commit: String,
    branch: Option<String>,
    bare: bool,
    locked: bool,
    /// Its folder is gone, or git does not tell where it is.
    gone: bool,
}

/// What became of [`create`].
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    /// The folder of the project in the new work tree.
    pub folder: PathBuf,
    /// What went wrong after it was made, as in a hook.
    pub note: Option<String>,
}

/// The work trees of the repository of `dir`, the main one first.
fn listed(dir: &Path) -> Result<Vec<Listed>, String> {
    let said = git(dir, &["worktree", "list", "--porcelain"], None)?;
    let said = String::from_utf8_lossy(&said);
    let mut found: Vec<Listed> = Vec::new();
    for line in said.lines() {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if key == "worktree" {
            found.push(Listed { top: PathBuf::from(value), commit: String::new(), branch: None, bare: false, locked: false, gone: false });
        }
        let Some(tree) = found.last_mut() else { continue };
        match key {
            "HEAD" => tree.commit = value.to_string(),
            "branch" => tree.branch = value.strip_prefix("refs/heads/").map(str::to_string),
            "bare" => tree.bare = true,
            "locked" => tree.locked = true,
            "prunable" => tree.gone = true,
            _ => {}
        }
    }
    let common = dir.join(rev_parse(dir, "--git-common-dir")?);
    if let Some(main) = found.first_mut().filter(|main| !main.bare && resolved_path(&main.top) == resolved_path(&common)) {
        // The git folder lies elsewhere, as that of a submodule, and git names it in place of the work tree.
        let here = resolved_path(&dir.join(rev_parse(dir, "--git-dir")?)) == resolved_path(&common);
        match rev_parse(if here { dir } else { &common }, "--show-toplevel") {
            Ok(top) => main.top = PathBuf::from(top),
            Err(_) => main.gone = true,
        }
    }
    Ok(found)
}

/// The work trees of the repository but that of `dir`, those left out whose folder is gone.
pub fn trees(dir: &Path) -> Result<Vec<Tree>, String> {
    let (here, prefix) = (resolved_path(&PathBuf::from(rev_parse(dir, "--show-toplevel")?)), rev_parse(dir, "--show-prefix")?);
    let all = listed(dir)?.into_iter().enumerate().filter(|(_, tree)| !tree.bare && !tree.gone && resolved_path(&tree.top) != here);
    Ok(all.map(|(at, tree)| Tree { folder: tree.top.join(prefix.trim_end_matches('/')), top: tree.top, branch: tree.branch, main: at == 0 }).collect())
}

/// The folder of the work tree for the branch `name`: beside the repository, by the names of both. Where nobody knows the
/// main work tree, beside that of `dir`.
fn beside(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let main = listed(dir)?.into_iter().next().ok_or_else(|| tr("The repository has no folder of its own").to_string())?;
    let main = if main.gone { PathBuf::from(rev_parse(dir, "--show-toplevel")?) } else { main.top };
    let (Some(parent), Some(repository)) = (main.parent(), main.file_name()) else {
        return Err(tr_fmt!("There is no folder beside {}", display_path(&main)));
    };
    let name: String = name.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '-' }).collect();
    Ok(parent.join(format!("{}-{}", repository.to_string_lossy(), name.trim_end_matches('.'))))
}

/// Makes the branch `name` of the commit checked out in a new work tree beside the repository. The work tree of the project
/// stays as it is, and changes not committed stay in it. An error: nothing was made.
pub fn create(order: &Order, name: &str, cancelled: &dyn Fn() -> bool) -> Result<Asked<Made>, String> {
    let dir = order.dir;
    if let Some(question) = asks(order)? {
        return Ok(Asked::Asks(question));
    }
    check_name(dir, name)?;
    check_free(dir, name)?;
    let head = status(dir)?.commit.ok_or_else(|| tr("The branch has no commit yet: commit first").to_string())?;
    let prefix = rev_parse(dir, "--show-prefix")?;
    if !crate::repo::names_at(dir, &head)?.iter().any(|there| there == order.entry) {
        return Err(tr("The project is in no commit yet: commit it first").into());
    }
    let top = beside(dir, name)?;
    if top.symlink_metadata().is_ok() {
        return Err(tr_fmt!("{} is there already: choose another name", display_path(&top)));
    }
    let at = top.to_string_lossy();
    let late = hooks_can_change(&PathBuf::from(rev_parse(dir, "--show-toplevel")?))?;
    let off = no_hooks(dir)?;
    // The commit can have other hooks than the folder.
    let mut args = if late { vec!["-c", &off] } else { Vec::new() };
    args.extend(["worktree", "add", "-q", "--no-track", "-b", name, "--", &at, &head]);
    let ended = run(dir, &args, cancelled);
    let made = listed(dir)?.into_iter().any(|tree| resolved_path(&tree.top) == resolved_path(&top) && !tree.locked && tree.branch.as_deref() == Some(name));
    let said = match ended {
        Ok(Some(ended)) if ended.ok => None,
        Ok(Some(ended)) => Some(ended.failed(&args)),
        Ok(None) => Some(cancelled_text()),
        Err(e) => Some(e),
    };
    if !made {
        // It was not there before: all of it is what git wrote. The lock is the one of git while it writes.
        if listed(dir)?.iter().any(|tree| resolved_path(&tree.top) == resolved_path(&top)) {
            let _ = git(dir, &["-c", &off, "worktree", "remove", "--force", "--force", "--", &at], None);
            let _ = std::fs::remove_dir_all(&top);
        }
        // Only where it is still at the commit it was made of.
        let _ = git(dir, &["-c", &off, "update-ref", "-d", &format!("refs/heads/{name}"), &head], None);
        return Err(said.unwrap_or_else(cancelled_text));
    }
    let folder = top.join(prefix.trim_end_matches('/'));
    let note = match said {
        None if late => {
            let there = Order { dir: &folder, ..*order };
            late_hook(&there, &top, &"0".repeat(head.len()), &head, cancelled).err()
        }
        said => said,
    };
    Ok(Asked::Done(Made { folder, note }))
}

/// Removes the linked work tree `tree`; its branch stays. An error, and nothing is removed, where that would lose something:
/// changes not committed, edits still in a journal, files git ignores, a commit on no branch, or a program at work there.
pub fn remove(order: &Order, tree: &Path, cancelled: &dyn Fn() -> bool) -> Result<Asked<()>, String> {
    let here = resolved_path(&PathBuf::from(rev_parse(order.dir, "--show-toplevel")?));
    let all = listed(order.dir)?;
    let Some(found) = all.iter().skip(1).find(|found| found.top == tree && !found.gone && resolved_path(tree) != here) else {
        return Err(tr_fmt!("{} is no other work tree of this repository", display_path(tree)));
    };
    // Its files can bring programs of their own.
    if let Some(question) = asks(&Order { dir: tree, ..*order })? {
        return Ok(Asked::Asks(question));
    }
    keeps_all(tree, found)?;
    if cancelled() {
        return Err(cancelled_text());
    }
    // git looks for changes once more. Not stopped halfway, which would leave some of the files.
    succeed(order.dir, &["worktree", "remove", "--", &tree.to_string_lossy()], &|| false).map(Asked::Done)
}

/// An error where removing the work tree `found` at `top` would lose something.
fn keeps_all(top: &Path, found: &Listed) -> Result<(), String> {
    if found.locked {
        return Err(tr("The work tree is locked: git worktree unlock allows to remove it").into());
    }
    let state = status(top)?;
    if state.under_way.is_some() {
        return Err(tr("Finish or abort what is under way in the work tree first").into());
    }
    if let Some(path) = state.files.keys().next() {
        return Err(tr_fmt!("The work tree has changes that are not committed ({}): commit them there first", path));
    }
    let of_a_branch = || git(top, &["for-each-ref", "--count=1", "--contains", &found.commit, "refs/heads", "refs/remotes", "refs/tags"], None);
    if state.branch.is_none() && of_a_branch()?.is_empty() {
        return Err(tr("The commit checked out in the work tree is on no branch and would get lost: create a branch there first").into());
    }
    let names = |args: &[&str]| -> Result<Vec<String>, String> { Ok(String::from_utf8_lossy(&git(top, args, None)?).split('\0').filter(|name| !name.is_empty()).map(str::to_string).collect()) };
    let mut own = Vec::new();
    for name in names(&["ls-files", "-z"])?.iter().filter(|name| layout::is_manifest(Path::new(name))) {
        let (folder, entry) = name.rsplit_once('/').unwrap_or(("", name));
        let dir = top.join(folder);
        if !matches!(Client::join_to_read(&Native, &dir), Ok(Join::Alone)) {
            return Err(tr_fmt!("A program has {} open: close it there first", display_path(&dir.join(entry))));
        }
        if save_under_way(&dir, entry) {
            return Err(tr("A save of the project was stopped: open the project once, which finishes it").into());
        }
        let pending = replay::pending(&Native, &dir).map_err(|e| tr_fmt!("The operation journal cannot be read: {}", io_error(&e)))?;
        if !pending.is_empty() || pending.has_live() || pending.has_unreadable() {
            return Err(tr_fmt!("Edits of {} are in its journal only: open it, which writes them into the files, and commit them", display_path(&dir.join(entry))));
        }
        // What the programs of OpenECraft keep beside a project and make again.
        let below = if folder.is_empty() { String::new() } else { format!("{folder}/") };
        own.extend(["journal/", ".cache/", ".session/", ".save/", ".lock", "backup.oecz"].map(|kept| format!("{below}{kept}")));
    }
    // git removes those it ignores without a word: project branches, exports, files of the user.
    let kept = |name: &str| own.iter().any(|own| if own.ends_with('/') { name.starts_with(own) } else { name == own });
    match names(&["ls-files", "-z", "--others", "--ignored", "--exclude-standard"])?.into_iter().find(|name| !kept(name)) {
        Some(name) => Err(tr_fmt!("The work tree has a file that is in no commit, as git ignores it ({}): move or delete it first", name)),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
