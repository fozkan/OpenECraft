//! A commit of the project of a manifest or index with the files ticked beside it. It is staged in an index of its own,
//! so that what is staged elsewhere stays out of it and stays staged, and checked from there: what was checked is what is
//! committed, whatever the editor writes meanwhile. git writes no pipe here and is stopped with all it started on request:
//! a hook or a signature that waits for ever holds up nothing but the commit.

use crate::foreign::{foreign, Answers, Question};
use crate::repo::{commit_of, files_at, git, git_command, git_path, git_status, project_paths, rev_parse};
use crate::setup::Program;
use crate::status::{at_head, of_project, read, save_under_way, status_with_workflow, FileChange, Status};
use openecraft_core::fsys::display_path;
use openecraft_core::storage::{self, file_check, snapshots, INDEX};
use openecraft_core::store::{journal_history, layout, ProjectFolderStore};
use openecraft_i18n::{io_error, tr, tr_fmt};
use std::collections::BTreeSet;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// How often staging starts again while the files are being written, or git holds its index, and the wait between.
const TRIES: usize = 10;
const WAIT: Duration = Duration::from_millis(300);

/// The findings of the check an error lists.
const LISTED: usize = 20;

/// What to commit.
pub struct Order<'a> {
    /// The manifest or index in the folder.
    pub dir: &'a Path,
    pub entry: &'a str,
    pub program: Option<&'a Program>,
    pub answers: &'a Answers,
    pub message: &'a str,
    /// The files beside the project to commit too, by their paths from the folder ([`others`]).
    pub others: &'a [String],
    /// The name and the email of the author, written into the settings of the repository first.
    pub author: Option<(&'a str, &'a str)>,
}

/// What became of [`commit`].
pub enum Committed {
    /// Nothing was changed: the repository names programs the user has not allowed.
    Asks(Question),
    /// Nothing was changed: the settings of git have no name or email of the author.
    NoAuthor,
    Done(Done),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Done {
    /// The commit made, shortened.
    pub commit: String,
    /// What went wrong after it was made.
    pub note: Option<String>,
}

/// Why nothing can be committed in this state; none: it can.
pub fn refusal(status: &Status) -> Option<&'static str> {
    if status.under_way.is_some() {
        return Some(tr("Finish or abort with git what is under way, then commit here"));
    }
    if status.files.values().any(|change| *change == FileChange::Conflict) {
        return Some(tr("Git left files unmerged: resolve them with git, then commit here"));
    }
    status.branch.is_none().then(|| tr("Without a branch a commit would belong to none and get lost: switch to a branch with git, then commit here"))
}

/// The files of `status` (`status_with_workflow`) that are not of the project, by their paths from `dir`: those a commit
/// takes only when asked to.
/// `moved_from`: `States::moved_from`; what is gone of the project there goes with it.
pub fn others(dir: &Path, entry: &str, status: &Status, moved_from: Option<&str>) -> Result<Vec<String>, String> {
    let prefix = rev_parse(dir, "--show-prefix")?;
    let moved = |path: &str, change| change == FileChange::Removed && moved_from.is_some_and(|old| of_old_place(old, &format!("{prefix}{path}")));
    // A folder with a repository of its own ends with a slash: it would be committed as a mere link to that.
    let other = status.files.iter().filter(|(path, change)| !of_project(entry, path) && !path.ends_with('/') && !moved(path, **change));
    Ok(other.map(|(path, _)| path.clone()).collect())
}

/// Whether `path` was of the project of the manifest or index `old`, both from the top of the repository.
fn of_old_place(old: &str, path: &str) -> bool {
    let (folder, name) = old.rsplit_once('/').map_or(("", old), |(folder, name)| (folder, name));
    let inside = if folder.is_empty() { Some(path) } else { path.strip_prefix(folder).and_then(|rest| rest.strip_prefix('/')) };
    inside.is_some_and(|path| of_project(name, path))
}

/// Whether the settings of git (or the environment) name the author of a commit; a name git makes up from the computer
/// does not count.
fn has_author(dir: &Path) -> Result<bool, String> {
    for who in ["GIT_AUTHOR_IDENT", "GIT_COMMITTER_IDENT"] {
        if git_status(dir, &["-c", "user.useConfigOnly=true", "var", who])?.0 != 0 {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Commits the changed files of the project and those of `order`. An error: nothing was committed, and what was staged
/// is staged still. `cancelled` is asked while git runs.
pub fn commit(order: &Order, cancelled: &dyn Fn() -> bool) -> Result<Committed, String> {
    let dir = order.dir;
    if order.message.trim().is_empty() {
        return Err(tr("A commit needs a message").into());
    }
    let question = foreign(dir, order.program)?;
    if !question.allowed(order.answers) {
        return Ok(Committed::Asks(question));
    }
    if let Some((name, email)) = order.author {
        for (key, value) in [("user.name", name), ("user.email", email)] {
            git(dir, &["config", "--local", "--", key, value], None)?;
        }
    }
    if !has_author(dir)? {
        return Ok(Committed::NoAuthor);
    }
    let lock = git_path(dir, "index.lock")?;
    if lock.exists() {
        return Err(tr_fmt!("Another git command works in this repository, or one that was stopped left the file {}", display_path(&lock)));
    }
    let top = PathBuf::from(rev_parse(dir, "--show-toplevel")?);
    let work = Work { dir, top: &top, base: scratch(dir)?, cancelled };
    let staged = work.stage(order)?;
    check(dir, order.entry, &staged.tree)?;
    if commit_of(dir, "HEAD").ok() != staged.head {
        return Err(tr("The branch got another commit meanwhile: commit again").into());
    }
    let ran = work.run(&top, true, &["-c", "i18n.commitEncoding=UTF-8", "commit", "-q", "--cleanup=whitespace", "-F", "-"], order.message.as_bytes());
    let mut note = None;
    if let Err(e) = ran {
        // Also an error can come after the commit, as when a hook that runs after it is stopped.
        let made = commit_of(dir, "HEAD").ok() != staged.head && work.is_committed();
        if !made {
            return Err(e);
        }
        note = Some(e);
    }
    let commit = rev_parse(dir, "HEAD")?;
    let commit = commit.get(..8).unwrap_or(&commit).to_string();
    // The index of the repository takes what was committed; the rest of it stays.
    if let Err(e) = work.settle(&staged.paths) {
        note = Some(tr_fmt!("The commit was made, but git still lists its files as staged: {}", e));
    }
    Ok(Committed::Done(Done { commit, note }))
}

/// Refuses the project of `entry` in `dir` as the git tree `tree` has it, where a file of it is broken.
fn check(dir: &Path, entry: &str, tree: &str) -> Result<(), String> {
    let Some(mut files) = files_at(dir, tree, entry, &[snapshots::DIR], &|_| false)? else {
        return Err(tr_fmt!("Git ignores {}: the commit would lack the project", entry));
    };
    let opened = read(entry, files.clone());
    let manifest = if layout::is_manifest(Path::new(entry)) { files.remove(entry) } else { None };
    let index = if manifest.is_some() { "project.json" } else { entry };
    if let Some(content) = files.remove(index) {
        files.insert(INDEX.to_string(), content);
    }
    let current = || {
        let newest = manifest.is_none() || ProjectFolderStore::open(&dir.join(entry))?.is_current();
        Ok(storage::is_current(files.get(INDEX).map_or(&[], Vec::as_slice))? && newest)
    };
    // Without samples a broken record is named by the check itself, or by the error of opening the project.
    let (found, _) = file_check::check_project(&files, manifest.as_deref().map(|content| (entry, content)), current, || opened, || Ok(&[]))?;
    if found.is_empty() {
        return Ok(());
    }
    let name = |file: &str| if file == INDEX { index.to_string() } else { file_check::one_line(file) };
    let mut lines: Vec<String> = found.iter().take(LISTED).map(|f| format!("{}:{}: {}", name(&f.file), f.line, f.message)).collect();
    if found.len() > LISTED {
        lines.push("…".to_string());
    }
    Err(tr_fmt!("Problems in the files of the project ({}):\n{}", found.len(), lines.join("\n")))
}

/// What [`Work::stage`] staged.
struct Staged {
    /// The commit it was staged on; none before the first one.
    head: Option<String>,
    tree: String,
    paths: BTreeSet<String>,
}

/// The files of a commit, from the top of the repository.
struct Paths {
    /// Those to commit as they are in the folder.
    there: BTreeSet<String>,
    /// Those to remove: git can have them no longer although they are in the folder still, ignored.
    gone: BTreeSet<String>,
}

/// The git commands of one commit, with an index of its own.
struct Work<'a> {
    dir: &'a Path,
    top: &'a Path,
    /// The index, in the folder of git; its input and output lie beside it.
    base: PathBuf,
    cancelled: &'a dyn Fn() -> bool,
}

/// A name for the index of a commit that no other window uses.
fn scratch(dir: &Path) -> Result<PathBuf, String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let name = format!("openecraft-commit-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
    let file = git_path(dir, &name)?;
    std::path::absolute(&file).map_err(|e| cannot_write(&file, &e))
}

fn cannot_write(file: &Path, e: &std::io::Error) -> String {
    tr_fmt!("Cannot write {}: {}", display_path(file), io_error(e))
}

impl Drop for Work<'_> {
    fn drop(&mut self) {
        for end in ["", ".lock", ".in", ".out", ".err"] {
            let _ = std::fs::remove_file(self.beside(end));
        }
    }
}

impl Work<'_> {
    fn beside(&self, end: &str) -> PathBuf {
        let mut name = self.base.clone().into_os_string();
        name.push(end);
        name.into()
    }

    /// Stages the files in the index of the commit, all of one save: again when one was under way.
    fn stage(&self, order: &Order) -> Result<Staged, String> {
        for attempt in 0..TRIES {
            if attempt > 0 {
                std::thread::sleep(WAIT);
            }
            if save_under_way(self.dir, order.entry) {
                continue;
            }
            let status = status_with_workflow(self.dir)?;
            if let Some(why) = refusal(&status) {
                return Err(why.into());
            }
            let Paths { there, mut gone } = self.paths(order, &status)?;
            // From the index of the repository, which knows the files that did not change without reading them.
            let _ = std::fs::remove_file(&self.base);
            if let Some(head) = &status.commit {
                let index = git_path(self.dir, "index")?;
                if index.exists() {
                    std::fs::copy(&index, &self.base).map_err(|e| cannot_write(&self.base, &e))?;
                }
                self.run(self.top, true, &["read-tree", "-i", "-m", head], b"")?;
            }
            // Paths, not patterns.
            self.run(self.top, true, &["update-index", "--force-remove", "-z", "--stdin"], &listed(&gone))?;
            self.run(self.top, true, &["update-index", "--add", "--remove", "--replace", "-z", "--stdin"], &listed(&there))?;
            gone.extend(there);
            let paths = gone;
            if save_under_way(self.dir, order.entry) || !self.is_as_staged(order.entry)? {
                continue;
            }
            let tree = self.run(self.top, true, &["write-tree"], b"")?.trim().to_string();
            let unchanged = match &status.commit {
                Some(_) => rev_parse(self.dir, "HEAD^{tree}")? == tree,
                None => paths.is_empty(),
            };
            if unchanged {
                return Err(tr("Nothing changed since the last commit").into());
            }
            return Ok(Staged { head: status.commit, tree, paths });
        }
        Err(if save_under_way(self.dir, order.entry) { tr("A save of the project was stopped: open the project once, which finishes it") } else { tr("The files of the project are being written: commit again in a moment") }.into())
    }

    fn paths(&self, order: &Order, status: &Status) -> Result<Paths, String> {
        let prefix = rev_parse(self.dir, "--show-prefix")?;
        let mut paths = Paths { there: BTreeSet::new(), gone: BTreeSet::new() };
        for (path, change) in status.files.iter().filter(|(path, _)| of_project(order.entry, path) || order.others.contains(path)) {
            let of = if *change == FileChange::Removed { &mut paths.gone } else { &mut paths.there };
            // The workflow at the top is the one file outside the folder.
            of.insert(if path.starts_with("../") { path.trim_start_matches("../").to_string() } else { format!("{prefix}{path}") });
        }
        let Some(head) = &status.commit else { return Ok(paths) };
        // What is left of the project at its old place, which can lie outside the folder.
        if let Some(old) = at_head(self.dir, order.entry, status, &[], &|_| false)?.and_then(|found| found.moved_from) {
            let listing = git(self.top, &["ls-tree", "-r", "-z", "--name-only", head], None)?;
            let listing = String::from_utf8_lossy(&listing);
            paths.gone.extend(listing.split('\0').filter(|path| of_old_place(&old, path) && self.top.join(path).symlink_metadata().is_err()).map(str::to_string));
        }
        Ok(paths)
    }

    /// Whether HEAD is the index of the commit, with what a hook added to it.
    fn is_committed(&self) -> bool {
        let mut git = git_command(self.top, &["diff-index", "--cached", "--quiet", "--no-ext-diff", "HEAD"]);
        git.env("GIT_INDEX_FILE", &self.base).output().is_ok_and(|out| out.status.success())
    }

    /// Whether the files of the project are as the index of the commit has them. With no save under way before the
    /// question they were so when they were staged, too: not some of them before a save and some after it.
    fn is_as_staged(&self, entry: &str) -> Result<bool, String> {
        let paths: Vec<String> = project_paths(entry).into_iter().chain([journal_history::DIR, snapshots::DIR].map(str::to_string)).collect();
        let mut args = vec!["--no-optional-locks", "--literal-pathspecs", "status", "--porcelain", "-z", "--untracked-files=all", "--no-renames", "--"];
        args.extend(paths.iter().map(String::as_str));
        let said = self.run(self.dir, true, &args, b"")?;
        // The second letter is the work tree against the index.
        Ok(said.split('\0').filter(|line| !line.is_empty()).all(|line| line.as_bytes().get(1) == Some(&b' ')))
    }

    /// Brings the index of the repository to the commit for `paths`, also when another git holds it for a moment.
    fn settle(&self, paths: &BTreeSet<String>) -> Result<(), String> {
        // Cancel stopped the commit, not this; it has an end all the same.
        let start = Instant::now();
        let work = Work { dir: self.dir, top: self.top, base: scratch(self.dir)?, cancelled: &|| start.elapsed() > Duration::from_secs(60) };
        let mut last = Ok(());
        for attempt in 0..TRIES {
            if attempt > 0 {
                std::thread::sleep(WAIT);
            }
            last = work.run(self.top, false, &["--literal-pathspecs", "reset", "-q", "--pathspec-from-file=-", "--pathspec-file-nul"], &listed(paths)).map(|_| ());
            if last.is_ok() {
                break;
            }
        }
        last
    }

    /// Runs git in `dir`, with the index of the commit where `own`; its output, or what it said. It writes into files: a
    /// program a hook leaves behind keeps a pipe open for ever.
    fn run(&self, dir: &Path, own: bool, args: &[&str], input: &[u8]) -> Result<String, String> {
        let [given, out, err] = [".in", ".out", ".err"].map(|end| self.beside(end));
        std::fs::write(&given, input).map_err(|e| cannot_write(&given, &e))?;
        let create = |file: &Path| File::create(file).map_err(|e| cannot_write(file, &e));
        let mut git = git_command(dir, args);
        git.env("GIT_TERMINAL_PROMPT", "0").stdin(File::open(&given).map_err(|e| cannot_write(&given, &e))?).stdout(create(&out)?).stderr(create(&err)?);
        if own {
            git.env("GIT_INDEX_FILE", &self.base);
        }
        // To stop it with all it starts.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut git, 0);
        let cannot = |e: std::io::Error| tr_fmt!("Cannot run git: {}", io_error(&e));
        let mut child = git.spawn().map_err(cannot)?;
        let status = loop {
            if let Some(status) = child.try_wait().map_err(cannot)? {
                break status;
            }
            if (self.cancelled)() {
                stop(&mut child);
                return Err(tr("The commit was cancelled").into());
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        let read = |file: &Path| std::fs::read(file).map(|content| String::from_utf8_lossy(&content).into_owned()).unwrap_or_default();
        if status.success() {
            return Ok(read(&out));
        }
        let said = [read(&err), read(&out)].map(|text| shown(&text)).into_iter().find(|text| !text.is_empty());
        let command = args.iter().find(|arg| !arg.starts_with('-') && !arg.contains('=')).unwrap_or(&"");
        Err(tr_fmt!("git {} failed: {}", command, said.unwrap_or_else(|| status.to_string())))
    }
}

/// The input of git for `paths`.
fn listed(paths: &BTreeSet<String>) -> Vec<u8> {
    paths.iter().flat_map(|path| path.bytes().chain([0])).collect()
}

/// The end of what git or a hook said, as plain text.
fn shown(text: &str) -> String {
    const MOST: usize = 4000;
    let text = text.trim();
    let start = text.char_indices().rev().nth(MOST - 1).map_or(0, |(at, _)| at);
    text[start..].chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
}

/// Stops git with the hooks and programs it started.
fn stop(child: &mut Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).creation_flags(CREATE_NO_WINDOW).output();
    }
    #[cfg(unix)]
    {
        let signal = |name: &str| std::process::Command::new("kill").args([name, "--", &format!("-{}", child.id())]).output();
        // git removes its lock files on the first.
        let _ = signal("-TERM");
        std::thread::sleep(Duration::from_millis(500));
        let _ = signal("-KILL");
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests;
