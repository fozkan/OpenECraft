//! Fetch, pull and push of the branch checked out. A pull merges and never rebases, and goes in two steps: [`prepare`]
//! fetches and checks what a merge would find, [`merge`] changes the files. Nothing is ever forced, no text of a repository
//! is read as an option, only the transports of [`TRANSPORTS`] are used, and nothing waits for an answer in a terminal.

use crate::clone::Address;
use crate::commit::has_author;
use crate::foreign::{foreign, hooks_can_change, keeps_settings, Answers, Question};
use crate::merge_check;
use crate::repo::{commit_of, git, git_command, git_path, git_status, merge_bases, no_hooks, offline, repository_git, rev_parse};
use crate::run::{cannot_write, remove_lock, Ended, Scratch};
use crate::setup::{has_driver, Program};
use crate::status::{of_project, save_under_way, status, FileChange, Status, UnderWay};
use openecraft_core::fsys::{display_path, resolved_path};
use openecraft_i18n::{io_error, tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The transports git may use, whatever its settings allow: `ext::` and other helpers run a command an address names.
const TRANSPORTS: &str = "file:git:http:https:ssh";

/// The project, and what git may run for it.
pub struct Order<'a> {
    /// The manifest or index in the folder.
    pub dir: &'a Path,
    pub entry: &'a str,
    pub program: Option<&'a Program>,
    pub answers: &'a Answers,
}

/// What became of a step.
pub enum Asked<T> {
    /// Nothing was changed or sent: the repository names programs the user has not allowed.
    Asks(Question),
    Done(T),
}

/// The remotes of a repository, and where a branch of it belongs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Remotes {
    pub names: Vec<String>,
    /// The remote and the full name of the upstream branch there; the remote `.` is this repository.
    pub upstream: Option<(String, String)>,
    /// The remote the settings send the branch to, where that is another one.
    push: Option<String>,
    /// `origin` is the only one, and nothing was fetched from it or pushed to it.
    pub unused: bool,
}

/// The remotes of the repository of `dir`, for its branch `branch`.
pub fn remotes(dir: &Path, branch: Option<&str>) -> Result<Remotes, String> {
    let setting = |key: &str| repository_git(dir, &["config", "--get", key]).map(|(set, value)| set.then_some(value).filter(|value| !value.is_empty()));
    let names = git(dir, &["remote"], None)?;
    let mut found = Remotes { names: String::from_utf8_lossy(&names).lines().map(str::to_string).collect(), ..Default::default() };
    found.unused = found.names == ["origin"] && git(dir, &["for-each-ref", "--count=1", "refs/remotes/origin/"], None)?.is_empty();
    let Some(branch) = branch else { return Ok(found) };
    found.upstream = setting(&format!("branch.{branch}.remote"))?.zip(setting(&format!("branch.{branch}.merge"))?);
    found.push = match setting(&format!("branch.{branch}.pushRemote"))? {
        None => setting("remote.pushDefault")?,
        own => own,
    };
    Ok(found)
}

impl Remotes {
    /// The remote for a branch without an upstream branch: the only one, or the one the user chose.
    fn chosen(&self, chosen: Option<&str>) -> Result<String, String> {
        match (&self.names[..], chosen.filter(|name| self.names.iter().any(|n| n == name))) {
            ([], _) => Err(tr("The repository has no remote, which is the place its commits are shared at: add one first").into()),
            (_, Some(name)) => Ok(name.to_string()),
            ([only], None) => Ok(only.clone()),
            _ => Err(tr("The repository has several remotes: choose one").into()),
        }
    }

    /// The remote a push of `branch` goes to, where it gets the same name, and whether that becomes its upstream branch.
    pub fn target(&self, branch: &str, chosen: Option<&str>) -> Result<(String, bool), String> {
        if let Some(remote) = &self.push {
            return Ok((remote.clone(), false));
        }
        match &self.upstream {
            None => Ok((self.chosen(chosen)?, true)),
            Some((remote, name)) if remote == "." => Err(tr_fmt!("The upstream branch {} is on this computer too: there is no place to push to", name.trim_start_matches("refs/heads/"))),
            // As git itself refuses it: a branch made from another one would change that one there.
            Some((_, name)) if name.strip_prefix("refs/heads/") != Some(branch) => Err(tr_fmt!("The upstream branch has another name ({}): push with git, which asks which one is meant", name.trim_start_matches("refs/heads/"))),
            Some((remote, _)) => Ok((remote.clone(), false)),
        }
    }
}

/// What a pull would do.
pub enum Pull {
    UpToDate,
    Ready(Ready),
}

/// A pull that waits for [`merge`].
#[derive(Clone, Debug)]
pub struct Ready {
    /// The upstream branch, and its commit that was checked.
    pub upstream: String,
    pub theirs: String,
    /// The commit of HEAD it was checked against.
    head: String,
    /// Both sides have commits: what the merge finds, or why the check could not tell. None: the branch only moves on.
    pub check: Option<Result<Vec<Finding>, String>>,
}

impl Ready {
    /// [`free_of`] for the merge of this pull.
    pub fn free_of(&self, dir: &Path, open: &[PathBuf]) -> Result<(), String> {
        free_of(dir, &self.head, &self.theirs, open)
    }
}

/// An error when the files of one of the projects `open` (manifests and indexes) in the repository of `dir` differ between
/// the commits `from` and `to`: git changes them, or puts them back, while a session writes them that nothing holds.
pub fn free_of(dir: &Path, from: &str, to: &str, open: &[PathBuf]) -> Result<(), String> {
    let top = resolved_path(&PathBuf::from(rev_parse(dir, "--show-toplevel")?));
    // The folder of each below the top as git writes it, and its manifest or index.
    let mut inside: Vec<(String, String, &PathBuf)> = Vec::new();
    for file in open {
        let at = resolved_path(file);
        let Some(folder) = at.parent().and_then(|folder| folder.strip_prefix(&top).ok()) else { continue };
        let folder: String = folder.components().map(|c| format!("{}/", c.as_os_str().to_string_lossy())).collect();
        inside.push((folder, at.file_name().unwrap_or_default().to_string_lossy().into_owned(), file));
    }
    if inside.is_empty() {
        return Ok(());
    }
    let listed = git(&top, &["diff-tree", "-r", "-z", "--name-only", "--no-renames", from, to], None)?;
    let listed = String::from_utf8_lossy(&listed);
    let changed = |folder: &str, entry: &str| listed.split('\0').filter_map(|name| name.strip_prefix(folder)).any(|name| of_project(entry, name));
    match inside.iter().find(|(folder, entry, _)| changed(folder, entry)) {
        Some((_, _, file)) => Err(tr_fmt!("Git would change files of {}, which is open here too: close that project first", display_path(file))),
        None => Ok(()),
    }
}

/// A finding of the check before a merge, as text.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub text: String,
    pub conflict: bool,
    /// Two working copies took one client number: this one has to take another before the merge.
    pub client: bool,
}

/// What became of [`merge`].
#[derive(Debug, PartialEq)]
pub enum Merged {
    Done {
        /// The commit of HEAD now, shortened.
        commit: String,
        /// What went wrong after it was made.
        note: Option<String>,
    },
    /// The merge is under way in the folder: conflicts, or a hook that refused its commit.
    Stopped {
        /// The files with conflicts, from the folder.
        files: Vec<String>,
        said: String,
        /// The file of git that is there until the merge is finished or taken back.
        until: PathBuf,
    },
}

/// What became of [`push`].
#[derive(Debug, PartialEq)]
pub enum Pushed {
    /// The remote it was sent to.
    Done(String),
    /// The remote has commits this branch lacks.
    Refused(String),
}

pub(crate) fn asks(order: &Order) -> Result<Option<Question>, String> {
    Ok(Some(foreign(order.dir, order.program)?).filter(|question| !question.allowed(order.answers)))
}

pub(crate) fn cancelled_text() -> String {
    tr("Cancelled").to_string()
}

/// Runs git in `dir` with nothing that asks in a terminal: a password is for the credential helper or a dialog of the user.
pub(crate) fn run(dir: &Path, args: &[&str], cancelled: &dyn Fn() -> bool) -> Result<Option<Ended>, String> {
    let mut git = git_command(dir, args);
    // ssh asks for a passphrase or a new host in a dialog the user set up, or fails.
    git.env("GIT_ALLOW_PROTOCOL", TRANSPORTS).env("SSH_ASKPASS_REQUIRE", "force");
    Scratch::new(dir)?.run(git, b"", cancelled)
}

/// [`run`], an error unless it succeeded.
pub(crate) fn succeed(dir: &Path, args: &[&str], cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    match run(dir, args, cancelled)? {
        None => Err(cancelled_text()),
        Some(ended) if ended.ok => Ok(()),
        Some(ended) => Err(ended.failed(args)),
    }
}

/// Has git take the merge under way back, without hooks that the merge can have brought. No Cancel reaches it: stopped
/// halfway it leaves files of both states. The limit is for a program that never ends.
fn abort(dir: &Path) -> Result<(), String> {
    let start = Instant::now();
    let off = no_hooks(dir)?;
    let mut args = if hooks_can_change(&PathBuf::from(rev_parse(dir, "--show-toplevel")?))? { vec!["-c", &off] } else { Vec::new() };
    args.extend(["merge", "--abort"]);
    match run(dir, &args, &|| start.elapsed() > Duration::from_secs(600))? {
        Some(ended) if ended.ok => Ok(()),
        Some(ended) => Err(ended.failed(&args)),
        None => {
            remove_lock(&git_path(dir, "index.lock")?);
            Err(tr("Git did not end within ten minutes and was stopped while it took the merge back: some files can still be as merged").into())
        }
    }
}

fn fetch_from(dir: &Path, remote: &str, cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    succeed(dir, &["fetch", "-q", "--no-recurse-submodules", "--", remote], cancelled)
}

/// Adds the remote `origin` at `address` to a repository, or gives the one there (`change`) this address, unless
/// something was sent to it or fetched from it. Nothing is fetched or sent.
pub fn set_remote(order: &Order, address: &Address, change: bool) -> Result<Asked<()>, String> {
    if let Some(question) = asks(order)? {
        return Ok(Asked::Asks(question));
    }
    // The pane can show a state from before a push.
    if change && !remotes(order.dir, None)?.unused {
        return Err(tr("Something was pushed to the remote or fetched from it meanwhile: change its address with git").into());
    }
    match repository_git(order.dir, &["remote", if change { "set-url" } else { "add" }, "origin", &address.text])? {
        (true, _) => Ok(Asked::Done(())),
        (false, said) => Err(tr_fmt!("git {} failed: {}", "remote", said)),
    }
}

/// Fetches from the remote of the upstream branch, else from the only one or the one `chosen`.
pub fn fetch(order: &Order, chosen: Option<&str>, cancelled: &dyn Fn() -> bool) -> Result<Asked<()>, String> {
    if let Some(question) = asks(order)? {
        return Ok(Asked::Asks(question));
    }
    let found = remotes(order.dir, status(order.dir)?.branch.as_deref())?;
    let remote = match &found.upstream {
        Some((remote, _)) if remote != "." => remote.clone(),
        _ => found.chosen(chosen)?,
    };
    fetch_from(order.dir, &remote, cancelled).map(Asked::Done)
}

/// Why nothing can be pulled in this state; none: it can.
pub fn refusal(entry: &str, status: &Status) -> Option<&'static str> {
    if status.under_way.is_some() || status.files.values().any(|change| *change == FileChange::Conflict) {
        return Some(tr("Finish or abort what is under way first, then pull"));
    }
    if status.branch.is_none() {
        return Some(tr("Without a branch there is nothing to pull into or push: switch to a branch with git first"));
    }
    status.files.keys().any(|path| of_project(entry, path)).then(|| tr("The project has changes that are not committed: commit them first, then pull"))
}

/// The state of a repository that can pull.
fn clean(order: &Order) -> Result<Status, String> {
    if save_under_way(order.dir, order.entry) {
        return Err(tr("A save of the project was stopped: open the project once, which finishes it").into());
    }
    let status = status(order.dir)?;
    match refusal(order.entry, &status) {
        Some(why) => Err(why.into()),
        None => Ok(status),
    }
}

/// Fetches, and checks what a merge of the upstream branch finds. No file of the folder changes.
pub fn prepare(order: &Order, cancelled: &dyn Fn() -> bool) -> Result<Asked<Pull>, String> {
    if let Some(question) = asks(order)? {
        return Ok(Asked::Asks(question));
    }
    let dir = order.dir;
    let before = clean(order)?;
    let Some((remote, _)) = remotes(dir, before.branch.as_deref())?.upstream else {
        return Err(tr("The branch has no upstream branch yet: push it first").into());
    };
    if remote != "." {
        fetch_from(dir, &remote, cancelled)?;
    }
    let status = status(dir)?;
    let (Some(upstream), Some(head)) = (status.upstream, status.commit) else { return Err(tr("The branch has no upstream branch yet: push it first").into()) };
    let Some((ahead, behind)) = status.ahead_behind else { return Err(tr_fmt!("The upstream branch {} is gone", upstream)) };
    if behind == 0 {
        return Ok(Asked::Done(Pull::UpToDate));
    }
    let theirs = commit_of(dir, "@{upstream}")?;
    let check = if ahead > 0 {
        if !order.program.map_or(Ok(false), |program| has_driver(dir, program))? {
            return Err(tr("Both sides have commits of their own, and without the merge driver git would merge the files line by line: set up the repository first, then pull").into());
        }
        if !has_author(dir)? {
            return Err(tr("Git does not know who you are, and the merge needs an author: set user.name and user.email with git config, then pull").into());
        }
        Some(offline(|| merge_check::check(dir, order.entry, Some(&head), &theirs)).map(|found| findings(&found)))
    } else {
        None
    };
    if cancelled() {
        return Err(cancelled_text());
    }
    Ok(Asked::Done(Pull::Ready(Ready { upstream, theirs, head, check })))
}

/// The findings of the answer of `merge_check`, conflicts first.
fn findings(answer: &serde_json::Value) -> Vec<Finding> {
    let list = answer["findings"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut found: Vec<Finding> = list.iter().map(|f| Finding { text: f["text"].as_str().unwrap_or_default().into(), conflict: f["conflict"] == true, client: f["kind"] == "client_number" }).collect();
    found.sort_by_key(|f| (!f.client, !f.conflict));
    found
}

/// Merges what [`prepare`] checked. An error: the files and the branch are as they were, unless it says so.
pub fn merge(order: &Order, ready: &Ready, cancelled: &dyn Fn() -> bool) -> Result<Asked<Merged>, String> {
    if let Some(question) = asks(order)? {
        return Ok(Asked::Asks(question));
    }
    let dir = order.dir;
    if clean(order)?.commit.as_ref() != Some(&ready.head) {
        return Err(tr("The branch got another commit meanwhile: pull again").into());
    }
    let lock = git_path(dir, "index.lock")?;
    if lock.exists() {
        return Err(tr_fmt!("Another git command works in this repository, or one that was stopped left the file {}", display_path(&lock)));
    }
    let top = PathBuf::from(rev_parse(dir, "--show-toplevel")?);
    let names = listed(&top, &["diff-tree", "-r", "-z", "--name-only", "--no-renames", &ready.head, &ready.theirs])?;
    let brought = brought(&top, ready)?.unwrap_or_else(|| names.clone());
    keeps_settings(&top, &brought)?;
    let others = status(&top)?.files;
    not_in_the_way(&top, ready, &brought)?;
    if hooks_can_change(&top)? {
        if let Some(ended) = rehearse(order, &top, ready, (&names, &others), cancelled)? {
            return Ok(ended);
        }
    }
    let message = format!("Merge remote-tracking branch '{}'", ready.upstream);
    // Whatever the settings say: no stash of files of the user, and a commit. An ignored file is one of the user too.
    let mut args = vec!["-c", "merge.autoStash=false", "merge", "-q", "--no-edit", "--commit", "--no-squash", "--no-overwrite-ignore"];
    if ready.check.is_some() {
        args.extend(["--ff", "-m", &message]);
    } else {
        args.push("--ff-only");
    }
    args.push(&ready.theirs);
    let ended = run(&top, &args, cancelled)?;
    let said = match &ended {
        Some(ended) if ended.ok => None,
        Some(ended) => Some(ended.failed(&args)),
        None => Some(cancelled_text()),
    };
    let commit = commit_of(dir, "HEAD")?;
    if said.is_none() || commit != ready.head {
        if ended.is_none() {
            // Stopped in a hook that runs after the merge.
            remove_lock(&lock);
        }
        return Ok(Asked::Done(Merged::Done { commit: commit.get(..8).unwrap_or(&commit).to_string(), note: said }));
    }
    not_merged(dir, &top, (&names, &others), ended.is_none(), said.unwrap_or_default())
}

/// What became of a merge that made no commit: cancelled it is taken back, else git refused it or it is under way.
fn not_merged(dir: &Path, top: &Path, (names, others): (&BTreeSet<String>, &BTreeMap<String, FileChange>), cancelled: bool, said: String) -> Result<Asked<Merged>, String> {
    if cancelled {
        remove_lock(&git_path(dir, "index.lock")?);
        restore(top, names, others).map_err(|e| tr_fmt!("The pull was cancelled, but not every file could be put back: {}", e))?;
        return Err(said);
    }
    let now = status(dir)?;
    if now.under_way != Some(UnderWay::Merge) {
        return Err(said);
    }
    let until = git_path(dir, "MERGE_HEAD").map(|file| std::path::absolute(&file).unwrap_or(file))?;
    let files = now.files.into_iter().filter(|(_, change)| *change == FileChange::Conflict).map(|(path, _)| path).collect();
    Ok(Asked::Done(Merged::Stopped { files, said, until }))
}

/// Merges without a commit and without hooks, looks at the hooks the merged files hold, and takes it back: git runs the
/// hooks of the merge from those files, which the user may not have been asked about. None: they are allowed, and the merge
/// can run with all of its hooks. A merge with conflicts stays, as git runs none for it.
fn rehearse(order: &Order, top: &Path, ready: &Ready, files: (&BTreeSet<String>, &BTreeMap<String, FileChange>), cancelled: &dyn Fn() -> bool) -> Result<Option<Asked<Merged>>, String> {
    let off = no_hooks(top)?;
    let mut args = vec!["-c", &off, "-c", "merge.autoStash=false"];
    if ready.check.is_none() {
        // git wants an author also where no commit is made; moving on needs none.
        args.extend(["-c", "user.name=OpenECraft", "-c", "user.email=none@localhost"]);
    }
    // `--no-ff`: the branch does not move, also where it is only behind.
    args.extend(["merge", "-q", "--no-commit", "--no-ff", "--no-squash", &ready.theirs]);
    match run(top, &args, cancelled)? {
        None => return not_merged(order.dir, top, files, true, cancelled_text()).map(Some),
        Some(ended) if !ended.ok => return not_merged(order.dir, top, files, false, ended.failed(&args)).map(Some),
        Some(_) => {}
    }
    let question = foreign(order.dir, order.program);
    abort(top).map_err(|e| tr_fmt!("Nothing was pulled, but not every file could be put back: {}", e))?;
    let question = question?;
    Ok((!question.allowed(order.answers)).then(|| Asked::Asks(question.brought(order.answers, &ready.theirs))))
}

/// The files git lists in `dir` with a zero after each.
fn listed(dir: &Path, args: &[&str]) -> Result<BTreeSet<String>, String> {
    Ok(String::from_utf8_lossy(&git(dir, args, None)?).split('\0').filter(|name| !name.is_empty()).map(str::to_string).collect())
}

/// The files the other side changed since the two parted, which are all a merge can change here; none: they never met.
fn brought(top: &Path, ready: &Ready) -> Result<Option<BTreeSet<String>>, String> {
    let bases = merge_bases(top, &ready.head, &ready.theirs)?;
    let mut names = BTreeSet::new();
    for base in &bases {
        names.extend(listed(top, &["diff-tree", "-r", "-z", "--name-only", "--no-renames", base, &ready.theirs])?);
    }
    Ok((!bases.is_empty()).then_some(names))
}

/// Refuses to write over a file of the user that git does not know: a merge keeps none that git ignores.
fn not_in_the_way(top: &Path, ready: &Ready, brought: &BTreeSet<String>) -> Result<(), String> {
    let added = listed(top, &["diff-tree", "-r", "-z", "--name-only", "--no-renames", "--diff-filter=A", &ready.head, &ready.theirs])?;
    if added.is_empty() {
        return Ok(());
    }
    // In small letters: the case of file names does not count everywhere.
    let mine: BTreeSet<String> = listed(top, &["ls-files", "-z", "--others"])?.iter().map(|name| name.trim_end_matches('/').to_lowercase()).collect();
    for name in added.intersection(brought) {
        let low = name.to_lowercase();
        let below = format!("{low}/");
        let above = low.match_indices('/').any(|(at, _)| mine.contains(&low[..at]));
        if above || mine.contains(&low) || mine.range(below.clone()..).next().is_some_and(|file| file.starts_with(&below)) {
            return Err(tr_fmt!("The pull brings {}, and a file of yours that is in no commit is in its place: move that away, then pull again", name));
        }
    }
    Ok(())
}

/// Takes back what a merge or switch that was stopped left in the work tree `top`: `names` are the files it changes, `before` those
/// that were not as committed before it, which git leaves alone.
pub(crate) fn restore(top: &Path, names: &BTreeSet<String>, before: &BTreeMap<String, FileChange>) -> Result<(), String> {
    if git_status(top, &["rev-parse", "-q", "--verify", "MERGE_HEAD"])?.0 == 0 {
        return abort(top);
    }
    let left: Vec<(String, FileChange)> = status(top)?.files.into_iter().filter(|(path, _)| names.contains(path) && !before.contains_key(path)).collect();
    if left.is_empty() {
        return Ok(());
    }
    let listed = |all: bool| left.iter().filter(|(_, change)| all || *change != FileChange::Added).flat_map(|(path, _)| path.bytes().chain([0])).collect::<Vec<u8>>();
    // The hooks can be among the files that are not back yet.
    let off = no_hooks(top)?;
    git(top, &["-c", &off, "--literal-pathspecs", "reset", "-q", "--pathspec-from-file=-", "--pathspec-file-nul"], Some(listed(true)))?;
    let there = listed(false);
    if !there.is_empty() {
        git(top, &["-c", &off, "--literal-pathspecs", "checkout", "-q", "--pathspec-from-file=-", "--pathspec-file-nul"], Some(there))?;
    }
    for (path, _) in left.iter().filter(|(_, change)| *change == FileChange::Added) {
        let _ = std::fs::remove_file(top.join(path));
    }
    Ok(())
}

/// Whether the merge under way in the work tree of `dir` can be taken back without losing work: every file git would put
/// back is as git left it. One that was changed before the merge and is not of it stays. git before 2.33 does not note
/// what it left: no.
pub fn can_take_back(dir: &Path) -> Result<bool, String> {
    offline(|| {
        if git_status(dir, &["rev-parse", "-q", "--verify", "AUTO_MERGE^{tree}"])?.0 != 0 {
            return Ok(false);
        }
        Ok(differing(dir, &["AUTO_MERGE"])?.is_disjoint(&differing(dir, &["--cached", "HEAD"])?))
    })
}

/// The files, from the top of the repository, that `git diff` lists for `of`.
pub(crate) fn differing(dir: &Path, of: &[&str]) -> Result<BTreeSet<String>, String> {
    // git writes the index after such a comparison, whatever it is told, and runs a hook for it that the merge can have
    // brought: it gets a copy that is locked.
    let scratch = Scratch::new(dir)?;
    let index = scratch.file("");
    std::fs::copy(git_path(dir, "index")?, &index).and_then(|_| std::fs::write(scratch.file(".lock"), "")).map_err(|e| cannot_write(&index, &e))?;
    let args = [&["--no-optional-locks", "diff", "--name-only", "-z", "--no-renames", "--no-relative", "--no-ext-diff", "--no-textconv"][..], of, &["--"]].concat();
    let said = git_command(dir, &args).env("GIT_INDEX_FILE", &index).output().map_err(|e| tr_fmt!("Cannot run git: {}", io_error(&e)))?;
    if !said.status.success() {
        return Err(tr_fmt!("git {} failed: {}", "diff", String::from_utf8_lossy(&said.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&said.stdout).split('\0').filter(|name| !name.is_empty()).map(str::to_string).collect())
}

/// Takes the merge under way back: the files and the branch are as before it.
pub fn take_back(order: &Order) -> Result<Asked<()>, String> {
    let mut question = foreign(order.dir, order.program)?;
    if hooks_can_change(&PathBuf::from(rev_parse(order.dir, "--show-toplevel")?))? {
        // [`abort`] runs none of them: no reason to allow what the merge brought.
        question.items.retain(|item| !item.hook);
    }
    if !question.allowed(order.answers) {
        return Ok(Asked::Asks(question));
    }
    if status(order.dir)?.under_way != Some(UnderWay::Merge) {
        return Err(tr("No merge is under way").into());
    }
    if !can_take_back(order.dir)? {
        return Err(changed_since().into());
    }
    abort(order.dir).map(Asked::Done)
}

/// Why a merge under way is not taken back.
pub fn changed_since() -> &'static str {
    tr("Files changed since the merge stopped, and taking it back would lose that: finish the merge with git, or take it back with git merge --abort")
}

/// Sends the branch to its remote, never forced; without an upstream branch to the only remote or the one `chosen`, where
/// it becomes the upstream branch.
pub fn push(order: &Order, chosen: Option<&str>, cancelled: &dyn Fn() -> bool) -> Result<Asked<Pushed>, String> {
    if let Some(question) = asks(order)? {
        return Ok(Asked::Asks(question));
    }
    let (dir, status) = (order.dir, status(order.dir)?);
    let Some(branch) = status.branch else {
        return Err(tr("Without a branch there is nothing to pull into or push: switch to a branch with git first").into());
    };
    if status.commit.is_none() {
        return Err(tr("The branch has no commit yet: commit first, then push").into());
    }
    let (remote, new) = remotes(dir, Some(&branch))?.target(&branch, chosen)?;
    let refs = format!("refs/heads/{branch}:refs/heads/{branch}");
    let mut args = vec!["push", "--porcelain", "--recurse-submodules=no"];
    if new {
        args.push("--set-upstream");
    }
    args.extend(["--", &remote, &refs]);
    let Some(ended) = run(dir, &args, cancelled)? else { return Err(cancelled_text()) };
    if ended.ok {
        return Ok(Asked::Done(Pushed::Done(remote)));
    }
    if !is_refused(&ended.out) {
        return Err(ended.failed(&args));
    }
    if new && fetch_from(dir, &remote, cancelled).is_ok() {
        // The remote has a branch of this name: the pull that is offered needs to know it.
        let _ = git(dir, &["branch", &format!("--set-upstream-to=refs/remotes/{remote}/{branch}")], None);
    }
    Ok(Asked::Done(Pushed::Refused(ended.failed(&args))))
}

/// Whether `git push --porcelain` was refused for commits of the remote that the branch lacks; what the remote itself
/// refuses (a hook, a protected branch) reads `[remote rejected]`.
fn is_refused(out: &str) -> bool {
    out.lines().any(|line| line.starts_with('!') && line.contains("\t[rejected]"))
}

#[cfg(test)]
mod tests;
