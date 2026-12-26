//! The git calls for the repository around a folder: the project at a revision, and what is under way in the work tree.

use openecraft_core::fsys::{self, FileSystem};
use openecraft_core::model::Project;
use openecraft_core::storage::{is_embedded_name, sha256, snapshots, Files, EMBEDDED};
use openecraft_core::store::{journal_history, layout};
use openecraft_i18n::tr_fmt;
use std::cell::{Cell, OnceCell};
use std::ffi::OsStr;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

thread_local! {
    /// Whether this thread is in [`offline`].
    static OFFLINE: Cell<bool> = const { Cell::new(false) };
}

/// Runs `read` with the git calls of this thread kept from fetching: in a partial clone git gets a missing object when
/// it is read, with the programs the settings of the repository name for it.
pub(crate) fn offline<T>(read: impl FnOnce() -> T) -> T {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            OFFLINE.set(self.0);
        }
    }
    let _back = Back(OFFLINE.replace(true));
    read()
}

/// git for the repository `dir` lies in, also when the environment names another one or its index (a call from a git
/// hook). The file system monitor stays off: the settings of a repository can name any program for it.
pub(crate) fn git_command(dir: &Path, args: &[&str]) -> std::process::Command {
    let mut git = std::process::Command::new("git");
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR", "GIT_INDEX_FILE", "GIT_CONFIG"] {
        git.env_remove(name);
    }
    if OFFLINE.get() {
        // The second is for git before 2.45.
        git.env("GIT_NO_LAZY_FETCH", "1").env("GIT_ALLOW_PROTOCOL", "");
    }
    without_window(&mut git);
    git.arg("-C").arg(dir).args(["-c", "core.fsmonitor=false"]).args(args);
    git
}

/// No console window beside the editor.
pub(crate) fn without_window(program: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        program.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = program;
}

/// Whether git is on this computer.
pub fn installed() -> bool {
    if cfg!(target_os = "macos") {
        let developer_tools = || std::process::Command::new("/usr/bin/xcode-select").arg("-p").output().is_ok_and(|out| out.status.success());
        if is_stand_in(&std::env::var_os("PATH").unwrap_or_default(), |file| file.is_file(), developer_tools) {
            return false;
        }
    }
    git_status(Path::new("."), &["--version"]).is_ok_and(|(code, ..)| code == 0)
}

/// Whether the git of the search path `path` is only the program macOS has in its place without the developer tools:
/// started, it opens a dialog of the system that offers to install them.
fn is_stand_in(path: &OsStr, is_file: impl Fn(&Path) -> bool, developer_tools: impl FnOnce() -> bool) -> bool {
    let first = std::env::split_paths(path).map(|folder| folder.join("git")).find(|git| is_file(git));
    first.is_some_and(|git| git == Path::new("/usr/bin/git")) && !developer_tools()
}

/// Runs git in `dir`: whether it succeeded, and its output or what it said.
pub fn repository_git(dir: &Path, args: &[&str]) -> Result<(bool, String), String> {
    let (code, out, err) = git_status(dir, args)?;
    Ok((code == 0, String::from_utf8_lossy(if code == 0 { &out } else { &err }).trim().to_string()))
}

/// An error when `dir` is in no git work tree.
pub fn in_work_tree(dir: &Path) -> Result<(), String> {
    match has_work_tree(dir)? {
        true => Ok(()),
        false => Err(tr_fmt!("{} is not in a git work tree: run git init first", dir.display())),
    }
}

/// Whether `dir` is in a git work tree; an error when git cannot tell.
pub fn has_work_tree(dir: &Path) -> Result<bool, String> {
    match repository_git(dir, &["rev-parse", "--is-inside-work-tree"])? {
        (true, inside) if inside == "true" => Ok(true),
        // A repository git refuses (of another user, damaged, of a newer format), or no folder at all. Not told by the
        // message, which git translates.
        (false, said) if !dir.is_dir() || std::path::absolute(dir).is_ok_and(|dir| dir.ancestors().any(|d| d.join(".git").symlink_metadata().is_ok())) => Err(tr_fmt!("git {} failed: {}", "rev-parse", said)),
        _ => Ok(false),
    }
}

/// Whether a merge, rebase or cherry-pick is under way in the work tree of `dir`.
pub fn merging(dir: &Path) -> Result<bool, String> {
    for head in ["MERGE_HEAD", "REBASE_HEAD", "CHERRY_PICK_HEAD"] {
        if git_status(dir, &["rev-parse", "-q", "--verify", head])?.0 == 0 {
            return Ok(true);
        }
    }
    Ok(git_path(dir, "rebase-merge")?.exists() || git_path(dir, "rebase-apply")?.exists())
}

/// Whether a squash merge or a revert that stopped, or a stash popped with conflicts, is in the work tree of `dir`:
/// they leave no MERGE_HEAD.
pub fn half_merged(dir: &Path) -> Result<bool, String> {
    let reverting = git_status(dir, &["rev-parse", "-q", "--verify", "REVERT_HEAD"])?.0 == 0;
    Ok(reverting || git_path(dir, "SQUASH_MSG")?.exists() || !git(dir, &["ls-files", "-u", "--", "."], None)?.is_empty())
}

/// The file or folder `name` of the git folder of `dir`.
pub fn git_path(dir: &Path, name: &str) -> Result<PathBuf, String> {
    Ok(dir.join(String::from_utf8_lossy(&git(dir, &["rev-parse", "--git-path", name], None)?).trim()))
}

/// What `git rev-parse` says in `dir` to `what`.
pub(crate) fn rev_parse(dir: &Path, what: &str) -> Result<String, String> {
    match repository_git(dir, &["rev-parse", what])? {
        (true, said) => Ok(said),
        (false, said) => Err(tr_fmt!("git {} failed: {}", "rev-parse", said)),
    }
}

/// The folder git takes the hooks of the repository of `dir` from, links resolved; linked worktrees share it.
pub(crate) fn hooks_folder(dir: &Path) -> Result<PathBuf, String> {
    // A relative core.hooksPath starts at the top of the work tree.
    Ok(fsys::resolved_path(&git_path(&PathBuf::from(rev_parse(dir, "--show-toplevel")?), "hooks")?))
}

/// The setting for one call of git in `dir` that keeps it from the files of hooks: a folder that cannot be there, below a file.
pub(crate) fn no_hooks(dir: &Path) -> Result<String, String> {
    let file = git_path(dir, "HEAD")?;
    Ok(format!("core.hooksPath={}", std::path::absolute(&file).unwrap_or(file).display()))
}

/// The commit the revision `rev` names; a revision is never read as an option of git.
pub fn commit_of(dir: &Path, rev: &str) -> Result<String, String> {
    if !rev.starts_with('-') {
        if let (0, out, _) = git_status(dir, &["rev-parse", "-q", "--verify", &format!("{rev}^{{commit}}")])? {
            return Ok(String::from_utf8_lossy(&out).trim().to_string());
        }
    }
    Err(tr_fmt!("Not a git revision: {}", rev))
}

/// The merge bases of two commits, several after merges in both directions; none when they share no ancestor.
pub fn merge_bases(dir: &Path, ours: &str, theirs: &str) -> Result<Vec<String>, String> {
    match git_status(dir, &["merge-base", "--all", ours, theirs])? {
        (0, out, _) => Ok(String::from_utf8_lossy(&out).lines().map(str::to_string).collect()),
        (1, out, err) if out.is_empty() && err.is_empty() => Ok(Vec::new()),
        (_, _, err) => Err(tr_fmt!("git {} failed: {}", "merge-base", String::from_utf8_lossy(&err).trim())),
    }
}

/// The names of what the folder `dir` holds at the revision `rev`.
pub fn names_at(dir: &Path, rev: &str) -> Result<Vec<String>, String> {
    Ok(String::from_utf8_lossy(&git(dir, &["ls-tree", "-z", "--name-only", rev, "--", "."], None)?).split('\0').map(str::to_string).collect())
}

/// The files of the project of the manifest or index `name` in `dir` as the revision `rev` holds them, its own files
/// only and those of the folders `more`, the entry under `name` however git keeps its case; none when it has no such project.
/// Its documents and models are listed empty but for those `whole` names.
pub fn files_at(dir: &Path, rev: &str, name: &str, more: &[&str], whole: &dyn Fn(&str) -> bool) -> Result<Option<Files>, String> {
    let names = names_at(dir, rev)?;
    let entry = entry_in(&names, name);
    if !names.contains(&entry) {
        return Ok(None);
    }
    let paths: Vec<String> = project_paths(&entry).into_iter().chain(more.iter().map(|m| m.to_string())).collect();
    let mut files = git_files(dir, rev, &paths, &|path| whole(path) || reads_content(&entry, path))?;
    if let Some(content) = files.remove(&entry) {
        files.insert(name.to_string(), content);
    }
    Ok(Some(files))
}

/// The project of the manifest or index `name` in `dir` as the revision `rev` holds it ([`files_at`]);
/// `whole` with its snapshots and the content of its documents and models, to draw it.
pub fn project_at(dir: &Path, name: &str, rev: &str, whole: bool) -> Result<Option<Project>, String> {
    let more: &[&str] = if whole { &[snapshots::DIR] } else { &[] };
    files_at(dir, rev, name, more, &|_| whole)?.map(|files| layout::read_files(name, &files)).transpose()
}

/// The name of the manifest or index `name` among the names of a revision's folder: as git
/// keeps it, also when the project was opened under another case of it.
pub fn entry_in(names: &[String], name: &str) -> String {
    if names.iter().any(|n| n == name) {
        return name.to_string();
    }
    names.iter().find(|n| n.eq_ignore_ascii_case(name)).cloned().unwrap_or_else(|| name.to_string())
}

/// Runs git in `dir`: its exit code, output and error output.
pub fn git_status(dir: &Path, args: &[&str]) -> Result<(i32, Vec<u8>, Vec<u8>), String> {
    let out = git_command(dir, args).stdin(std::process::Stdio::null()).output().map_err(|e| tr_fmt!("Cannot run git: {}", openecraft_i18n::io_error(&e)))?;
    Ok((out.status.code().unwrap_or(-1), out.stdout, out.stderr))
}

/// Runs git in `dir` with `input` on its standard input; its output, or what it said.
pub fn git(dir: &Path, args: &[&str], input: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
    use std::io::Write;
    use std::process::Stdio;
    let mut child = git_command(dir, args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| tr_fmt!("Cannot run git: {}", openecraft_i18n::io_error(&e)))?;
    let stdin = child.stdin.take();
    let feeder = std::thread::spawn(move || {
        if let (Some(mut stdin), Some(input)) = (stdin, input) {
            let _ = stdin.write_all(&input);
        }
    });
    let out = child.wait_with_output().map_err(|e| tr_fmt!("Cannot run git: {}", openecraft_i18n::io_error(&e)))?;
    let _ = feeder.join();
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(tr_fmt!("git {} failed: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()))
    }
}

/// The paths (git pathspecs, below the folder of the manifest or index `entry`, named as git
/// keeps it) that the project reader needs of a revision: the entry and the folders of the
/// project. Other files of the folder (other projects, exports) are not listed.
pub fn project_paths(entry: &str) -> Vec<String> {
    let folders: &[&str] = if layout::is_manifest(Path::new(entry)) { &["project.json", "pages", "data", "library", "documents", "models"] } else { &["pages", "data", "files"] };
    std::iter::once(entry.to_string()).chain(folders.iter().map(|f| f.to_string())).collect()
}

/// Whether the content of `path` is read: the entry, the JSON files and the history; documents, models and
/// embedded files are listed empty, so that their bytes are never loaded.
fn reads_content(entry: &str, path: &str) -> bool {
    path.eq_ignore_ascii_case(entry) || path.ends_with(".json") || path.ends_with(".jsonl")
}

/// The files below `dir` at the revision `rev` of its git repository, by their paths in `dir`:
/// those of the pathspecs `paths`, empty unless `read` says their content is read. One that a filter (git LFS) keeps
/// in another form in the commit has its own content where that is on this computer; else [`filtered`] tells it.
pub fn git_files(dir: &Path, rev: &str, paths: &[String], read: &dyn Fn(&str) -> bool) -> Result<Files, String> {
    let mut args = vec!["ls-tree", "-r", "-z", rev, "--"];
    args.extend(paths.iter().map(String::as_str));
    let listing = git(dir, &args, None)?;
    let (mut blobs, mut files) = (Vec::new(), Files::new());
    for entry in listing.split(|b| *b == 0).filter(|e| !e.is_empty()) {
        let entry = String::from_utf8_lossy(entry);
        let Some((meta, path)) = entry.split_once('\t') else { continue };
        if let [_, "blob", oid] = meta.split(' ').collect::<Vec<_>>()[..] {
            if read(path) {
                blobs.push((path.to_string(), oid.to_string()));
            } else {
                files.insert(path.to_string(), Vec::new());
            }
        }
    }
    let input: String = blobs.iter().map(|(_, oid)| format!("{oid}\n")).collect();
    let out = git(dir, &["cat-file", "--batch"], Some(input.into_bytes()))?;
    let mut at = 0;
    let store = OnceCell::new();
    for (path, _) in blobs {
        let end = out[at..].iter().position(|b| *b == b'\n').map(|n| at + n).ok_or_else(|| tr_fmt!("git {} failed: {}", "cat-file", path))?;
        let header = String::from_utf8_lossy(&out[at..end]).to_string();
        let size: usize = header.rsplit(' ').next().and_then(|n| n.parse().ok()).ok_or_else(|| tr_fmt!("git {} failed: {}", "cat-file", header))?;
        let content = out.get(end + 1..end + 1 + size).ok_or_else(|| tr_fmt!("git {} failed: {}", "cat-file", header))?;
        let own = filtered(&path, content).and_then(|hash| content_of(dir, &path, &hash, &store));
        files.insert(path, own.unwrap_or_else(|| content.to_vec()));
        at = end + 2 + size;
    }
    Ok(files)
}

/// The SHA-256 of the file `path` where `content`, as a commit has it, is not what the file holds: git LFS commits a
/// pointer to it, and an embedded file is named by its hash, whatever filter changed it. Empty: not known.
pub(crate) fn filtered(path: &str, content: &[u8]) -> Option<String> {
    let embedded = path.strip_prefix("documents/").or_else(|| path.strip_prefix(EMBEDDED)).filter(|name| is_embedded_name(name));
    if let Some((hash, _)) = embedded.and_then(|name| name.split_once('.')) {
        return (sha256(content) != hash).then(|| hash.to_string());
    }
    // The specification keeps a pointer below 1024 bytes.
    let pointer = std::str::from_utf8(content).ok().filter(|c| c.len() < 1024 && c.starts_with("version https://git-lfs.github.com/spec/"))?;
    // With an extension of git LFS the hash is that of what the extension made of the file.
    let hash = pointer.lines().find_map(|line| line.strip_prefix("oid sha256:")).filter(|_| !pointer.contains("\next-"));
    Some(hash.unwrap_or_default().to_string())
}

/// The content with the SHA-256 `hash` of the file `path` of `dir`, from the work tree or the `store` of git LFS (found
/// once): no filter is run, and nothing is fetched.
fn content_of(dir: &Path, path: &str, hash: &str, store: &OnceCell<Option<PathBuf>>) -> Option<Vec<u8>> {
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let read = |file: PathBuf| fsys::Native.read(&file).ok().filter(|content| sha256(content) == hash);
    read(dir.join(path)).or_else(|| {
        let common = |out: Vec<u8>| dir.join(String::from_utf8_lossy(&out).trim_end_matches(['\r', '\n'])).join("lfs/objects");
        let store = store.get_or_init(|| git(dir, &["rev-parse", "--git-common-dir"], None).ok().map(common)).as_ref()?;
        read(store.join(&hash[..2]).join(&hash[2..4]).join(hash))
    })
}

/// The files of the project of the manifest or index `entry` in the folder `dir`, those [`files_at`] gives of a
/// revision with the history, documents and models empty but for those `whole` names.
pub fn folder_files(dir: &Path, entry: &str, whole: &dyn Fn(&str) -> bool) -> Result<Files, String> {
    let fs = fsys::Native;
    let cannot = |path: &Path, e: &std::io::Error| tr_fmt!("Cannot read {}: {}", fsys::display_path(path), openecraft_i18n::io_error(e));
    let mut files = Files::new();
    let mut todo: Vec<String> = project_paths(entry).into_iter().chain([journal_history::DIR.to_string()]).collect();
    while let Some(rel) = todo.pop() {
        let path = dir.join(&rel);
        match fs.stat(&path) {
            Ok(stat) if stat.is_dir => {
                // Not through a link: it may lead out of the project.
                let listed = fs.list(&path).map_err(|e| cannot(&path, &e))?;
                todo.extend(listed.into_iter().filter(|e| !e.stat.is_link && !e.name.starts_with('.')).map(|e| format!("{rel}/{}", e.name)));
            }
            Ok(_) => {
                let content = if whole(&rel) || reads_content(entry, &rel) { fs.read(&path).map_err(|e| cannot(&path, &e))? } else { Vec::new() };
                files.insert(rel, content);
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(cannot(&path, &e)),
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests;
