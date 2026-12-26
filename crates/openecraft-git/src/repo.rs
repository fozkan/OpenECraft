//! The git calls for the repository around a folder: the project at a revision, and what is under way in the work tree.

use openecraft_core::fsys::{self, FileSystem};
use openecraft_core::model::Project;
use openecraft_core::storage::{snapshots, Files};
use openecraft_core::store::{journal_history, layout};
use openecraft_i18n::tr_fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// git for the repository `dir` lies in, also when the environment names another one or its index (a call from a git
/// hook). The file system monitor stays off: the settings of a repository can name any program for it.
fn git_command(dir: &Path, args: &[&str]) -> std::process::Command {
    let mut git = std::process::Command::new("git");
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR", "GIT_INDEX_FILE", "GIT_CONFIG"] {
        git.env_remove(name);
    }
    git.arg("-C").arg(dir).args(["-c", "core.fsmonitor=false"]).args(args);
    git
}

/// Runs git in `dir`: whether it succeeded, and its output or what it said.
pub fn repository_git(dir: &Path, args: &[&str]) -> Result<(bool, String), String> {
    let (code, out, err) = git_status(dir, args)?;
    Ok((code == 0, String::from_utf8_lossy(if code == 0 { &out } else { &err }).trim().to_string()))
}

/// An error when `dir` is in no git work tree.
pub fn in_work_tree(dir: &Path) -> Result<(), String> {
    match repository_git(dir, &["rev-parse", "--is-inside-work-tree"])? {
        (true, inside) if inside == "true" => Ok(()),
        // A repository of another user, which git refuses until this setting names it, or no folder at all.
        (false, said) if said.contains("safe.directory") || !dir.is_dir() => Err(tr_fmt!("git {} failed: {}", "rev-parse", said)),
        _ => Err(tr_fmt!("{} is not in a git work tree: run git init first", dir.display())),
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
/// those of the pathspecs `paths`, empty unless `read` says their content is read.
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
    for (path, _) in blobs {
        let end = out[at..].iter().position(|b| *b == b'\n').map(|n| at + n).ok_or_else(|| tr_fmt!("git {} failed: {}", "cat-file", path))?;
        let header = String::from_utf8_lossy(&out[at..end]).to_string();
        let size: usize = header.rsplit(' ').next().and_then(|n| n.parse().ok()).ok_or_else(|| tr_fmt!("git {} failed: {}", "cat-file", header))?;
        let content = out.get(end + 1..end + 1 + size).ok_or_else(|| tr_fmt!("git {} failed: {}", "cat-file", header))?;
        files.insert(path, content.to_vec());
        at = end + 2 + size;
    }
    Ok(files)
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
