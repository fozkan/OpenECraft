//! The branches of the repository: listed, created, switched to and deleted. A switch changes the files of the project, so
//! it needs the project committed, looks first whether the other branch has the project where it is and can be read there,
//! and puts the files back when git stops halfway. Nothing is forced, and no name is read as an option.

use crate::foreign::{foreign, has_hook, hooks_can_change, keeps_settings};
use crate::repo::{commit_of, git, git_path, git_status, no_hooks, offline, repository_git, rev_parse};
use crate::run::remove_lock;
use crate::status::{at_head, of_project, read, save_under_way, status, FileChange, Status};
use crate::sync::{asks, cancelled_text, free_of, restore, run, succeed, Asked, Order};
use openecraft_core::fsys::display_path;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// A branch of this computer, or one that only a remote has, as of the last fetch.
#[derive(Clone, Debug, PartialEq)]
pub struct Branch {
    pub name: String,
    /// The remote of a branch that is not on this computer yet.
    pub remote: Option<String>,
    /// It is checked out in the work tree of the project.
    pub here: bool,
    /// The other work tree it is checked out in: git keeps it there.
    pub elsewhere: Option<String>,
}

impl Branch {
    fn full_name(&self) -> String {
        match &self.remote {
            Some(remote) => format!("refs/remotes/{remote}/{}", self.name),
            None => format!("refs/heads/{}", self.name),
        }
    }

    /// [`free_of`] for a switch to this branch.
    pub fn free_of(&self, dir: &Path, open: &[PathBuf]) -> Result<(), String> {
        free_of(dir, "HEAD", &commit_of(dir, &self.full_name())?, open)
    }
}

/// What became of [`switch`].
#[derive(Clone, Debug, PartialEq)]
pub enum Switched {
    /// Nothing was changed: the project has changes that are not committed.
    NotCommitted,
    /// The branch is checked out. `note`: what went wrong after that, as in a hook.
    Done { note: Option<String> },
}

/// The branches of this computer by name, then those only a remote has. `remotes`: the names of the remotes.
pub fn branches(dir: &Path, remotes: &[String]) -> Result<Vec<Branch>, String> {
    let listed = git(dir, &["for-each-ref", "--format=%(refname)%00%(HEAD)%00%(worktreepath)%00%(symref)", "refs/heads", "refs/remotes"], None)?;
    let listed = String::from_utf8_lossy(&listed);
    let rows: Vec<Vec<&str>> = listed.lines().map(|line| line.split('\0').collect()).collect();
    let mut found: Vec<Branch> = Vec::new();
    for row in &rows {
        let &[name, head, tree, _] = &row[..] else { continue };
        let Some(name) = name.strip_prefix("refs/heads/") else { continue };
        let here = head == "*";
        found.push(Branch { name: name.to_string(), remote: None, here, elsewhere: (!here && !tree.is_empty()).then(|| tree.to_string()) });
    }
    let local: BTreeSet<String> = found.iter().map(|branch| branch.name.clone()).collect();
    for row in &rows {
        // `origin/HEAD` only names another one.
        let &[name, _, _, ""] = &row[..] else { continue };
        let Some(name) = name.strip_prefix("refs/remotes/") else { continue };
        // The name of a remote can hold a slash itself.
        let of = remotes.iter().filter_map(|remote| Some((remote, name.strip_prefix(remote.as_str())?.strip_prefix('/')?))).max_by_key(|(remote, _)| remote.len());
        if let Some((remote, name)) = of.filter(|(_, name)| !local.contains(*name)) {
            found.push(Branch { name: name.to_string(), remote: Some(remote.clone()), here: false, elsewhere: None });
        }
    }
    Ok(found)
}

/// Refuses a name git does not take for a branch, and one it reads as something else (`-f`, `@`, `@{-1}`).
pub(crate) fn check_name(dir: &Path, name: &str) -> Result<(), String> {
    let refused = || tr_fmt!("{} cannot be the name of a branch: no spaces, no ~ ^ : ? * [ \\, no .. and no - at the start", name);
    if name.is_empty() || name.starts_with('-') || ["HEAD", "@"].contains(&name) {
        return Err(refused());
    }
    match repository_git(dir, &["check-ref-format", "--branch", name])? {
        (true, said) if said == name => Ok(()),
        _ => Err(refused()),
    }
}

fn under_way(status: &Status) -> Result<(), String> {
    match status.under_way.is_some() || status.files.values().any(|change| *change == FileChange::Conflict) {
        true => Err(tr("Finish or abort what is under way first, then change the branch").into()),
        false => Ok(()),
    }
}

/// Refuses the name of a new branch that another one of this computer has, also in another case: where the case of file
/// names does not count, git would mix both up.
pub(crate) fn check_free(dir: &Path, name: &str) -> Result<(), String> {
    match branches(dir, &[])?.into_iter().find(|branch| branch.name.to_lowercase() == name.to_lowercase()) {
        Some(there) => Err(tr_fmt!("There is a branch {} already", there.name)),
        None => Ok(()),
    }
}

fn is_checked_out(dir: &Path, name: &str) -> Result<bool, String> {
    Ok(repository_git(dir, &["symbolic-ref", "-q", "HEAD"])? == (true, format!("refs/heads/{name}")))
}

/// Makes the branch `name` of the commit checked out and checks it out. No file changes, so changes that are not committed
/// stay and belong to the new branch; so does a commit that was on no branch.
pub fn create(order: &Order, name: &str, cancelled: &dyn Fn() -> bool) -> Result<Asked<Switched>, String> {
    let dir = order.dir;
    if let Some(question) = asks(order)? {
        return Ok(Asked::Asks(question));
    }
    check_name(dir, name)?;
    under_way(&status(dir)?)?;
    check_free(dir, name)?;
    let done = succeed(dir, &["switch", "-q", "--no-track", "-c", name], cancelled);
    match done {
        Err(e) if !is_checked_out(dir, name)? => Err(e),
        done => Ok(Asked::Done(Switched::Done { note: done.err() })),
    }
}

/// Switches to `branch`; one that only a remote has is made on this computer, with that one as its upstream branch. An
/// error: the files and the branch are as they were, unless it says so.
pub fn switch(order: &Order, branch: &Branch, cancelled: &dyn Fn() -> bool) -> Result<Asked<Switched>, String> {
    let (dir, name) = (order.dir, branch.name.as_str());
    if let Some(question) = asks(order)? {
        return Ok(Asked::Asks(question));
    }
    check_name(dir, name)?;
    if branch.remote.is_some() {
        check_free(dir, name)?;
    }
    if save_under_way(dir, order.entry) {
        return Err(tr("A save of the project was stopped: open the project once, which finishes it").into());
    }
    let before = status(dir)?;
    under_way(&before)?;
    if before.files.keys().any(|path| of_project(order.entry, path)) {
        return Ok(Asked::Done(Switched::NotCommitted));
    }
    let Some(head) = &before.commit else { return Ok(Asked::Done(Switched::NotCommitted)) };
    if before.branch.is_none() && git(dir, &["for-each-ref", "--count=1", "--contains", head, "refs/heads", "refs/remotes", "refs/tags"], None)?.is_empty() {
        return Err(tr("The commit checked out is on no branch and would get lost: create a branch first, which keeps it").into());
    }
    let full = branch.full_name();
    let target = commit_of(dir, &full)?;
    offline(|| has_project(order, name, &target))?;
    let lock = git_path(dir, "index.lock")?;
    if lock.exists() {
        return Err(tr_fmt!("Another git command works in this repository, or one that was stopped left the file {}", display_path(&lock)));
    }
    let top = PathBuf::from(rev_parse(dir, "--show-toplevel")?);
    let listed = git(&top, &["diff-tree", "-r", "-z", "--name-only", "--no-renames", head, &target], None)?;
    let names: BTreeSet<String> = String::from_utf8_lossy(&listed).split('\0').filter(|name| !name.is_empty()).map(str::to_string).collect();
    keeps_settings(&top, &names)?;
    let others = status(&top)?.files;
    if cancelled() {
        return Err(cancelled_text());
    }
    let late = hooks_can_change(&top)?;
    let off = no_hooks(&top)?;
    let mut args = if late { vec!["-c", &off] } else { Vec::new() };
    // An ignored file is one of the user too.
    args.extend(["switch", "-q", "--no-guess", "--no-overwrite-ignore", "--no-recurse-submodules"]);
    match branch.remote {
        Some(_) => args.extend(["--track", "-c", name, &full]),
        None => args.push(name),
    }
    let ended = run(&top, &args, cancelled)?;
    if ended.is_none() {
        remove_lock(&lock);
    }
    let said = match ended {
        Some(ended) if ended.ok => {
            let note = if late { late_hook(order, &top, head, &target, cancelled).err() } else { None };
            return Ok(Asked::Done(Switched::Done { note }));
        }
        Some(ended) => ended.failed(&args),
        None => cancelled_text(),
    };
    // git changes the files, then the branch, then it runs the hook.
    if is_checked_out(dir, name)? {
        return Ok(Asked::Done(Switched::Done { note: Some(said) }));
    }
    restore(&top, &names, &others).map_err(|e| tr_fmt!("The branch was not switched, and not every file could be put back: {}", [e, said.clone()].join("\n")))?;
    Err(said)
}

/// Runs the hook `post-checkout` that a switch or a new work tree from `head` to `target` left out, as its file can be one of the other branch:
/// only when the user allowed the hooks as they are now.
pub(crate) fn late_hook(order: &Order, top: &Path, head: &str, target: &str, cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    const HOOK: &str = "post-checkout";
    if !has_hook(top, HOOK)? {
        return Ok(());
    }
    if !foreign(order.dir, order.program)?.allowed(order.answers) {
        return Err(tr("The hooks of this branch are not those you allowed, so post-checkout was not run. The next step here asks about them").into());
    }
    // Those the settings name ran with the switch.
    let (_, named) = repository_git(top, &["config", "--name-only", "--get-regexp", "^hook\\..*\\.command$"])?;
    let ran: Vec<String> = named.lines().filter_map(|key| Some(format!("{}enabled=false", key.strip_suffix("command")?))).collect();
    let mut args: Vec<&str> = ran.iter().flat_map(|setting| ["-c", setting]).collect();
    args.extend(["hook", "run", "--ignore-missing", HOOK, "--", head, target, "1"]);
    succeed(top, &args, cancelled)
}

/// An error unless the commit `target` of the branch `name` has the project where it is now, in a form that can be opened.
fn has_project(order: &Order, name: &str, target: &str) -> Result<(), String> {
    let at = Status { commit: Some(target.to_string()), ..Default::default() };
    let Some(found) = at_head(order.dir, order.entry, &at, &[], &|_| false)? else {
        return Err(tr_fmt!("The branch {} does not have this project: close the project and switch with git to work there", name));
    };
    if let Some(path) = &found.moved_from {
        return Err(tr_fmt!("The branch {} has this project at another place ({}): close the project, switch with git and open it there", name, path));
    }
    read(order.entry, found.files).map(|_| ()).map_err(|e| tr_fmt!("The project cannot be opened as the branch {} has it: {}", name, e))
}

/// Deletes the branch `name` of this computer, whose commits its upstream branch has, or the one checked out where it has
/// no upstream branch; the one at the remote stays. Gives its last commit, shortened.
pub fn delete(order: &Order, name: &str, cancelled: &dyn Fn() -> bool) -> Result<Asked<String>, String> {
    let dir = order.dir;
    if let Some(question) = asks(order)? {
        return Ok(Asked::Asks(question));
    }
    check_name(dir, name)?;
    let full = format!("refs/heads/{name}");
    let commit = commit_of(dir, &full)?;
    // As git itself looks, which tells it in the language of the user.
    let upstream = git(dir, &["for-each-ref", "--format=%(upstream)", &full], None)?;
    let upstream = commit_of(dir, String::from_utf8_lossy(&upstream).lines().next().unwrap_or_default());
    let into = upstream.or_else(|_| commit_of(dir, "HEAD"))?;
    if git_status(dir, &["merge-base", "--is-ancestor", &commit, &into])?.0 != 0 {
        return Err(tr_fmt!("The branch {} was not deleted: it has commits that are not merged yet", name));
    }
    succeed(dir, &["branch", "-q", "-d", "--", name], cancelled)?;
    Ok(Asked::Done(commit.get(..8).unwrap_or(&commit).to_string()))
}

#[cfg(test)]
mod tests;
