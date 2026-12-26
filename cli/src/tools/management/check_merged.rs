//! The check after a git merge (`check_merged`, roadmap 3.31 PR 4): `merge_check` between the two sides of the last
//! merge, as text for a terminal and for the messages of the editor, and the git hook `setup_git` registers to run it.

use super::{merge_check, quoted};
use openecraft_git::{commit_of, entry_in, git, git_path, git_status, in_work_tree, merge_bases, names_at, repository_git};
use crate::mcp::resolve;
use crate::session::Session;
use crate::tools::{optional, Args, Kind, Tool};
use openecraft_core::fsys::{self, FileSystem};
use openecraft_core::store::{is_split_index, layout};
use openecraft_i18n::{io_error, tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub const TOOL: Tool = Tool {
    name: "check_merged",
    help: tr_const!("Lists after a git merge, as text, what both sides of it touched in the project folders and split projects of a folder, as merge_check does before one: the parents of the last commit when that is a merge, or the last commit and the branch of a squash merge not committed yet. Empty when the last commit is no merge or nothing was touched on both sides. Only reads"),
    params: &[optional("path", Kind::Str, tr_const!("Project folder, its .oecproj file, the index of a split project (.oecp) or a folder with several of them in the git work tree; default: the open project, on the command line the current folder"))],
    needs_project: false,
    run,
};

/// The findings of one project that are listed; the rest is counted.
const LISTED: usize = 20;

fn run(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = match a.str("path").map(str::trim).filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| s.path.clone()) {
        Some(path) => resolve(&path),
        None if s.origin == openecraft_core::engine::Origin::Mcp => return Err(tr("Name the folder: no project folder is open").into()),
        None => std::env::current_dir().map_err(|e| io_error(&e))?,
    };
    let named = layout::is_manifest(&path) || is_split_index(&path);
    let dir = if named { path.parent().unwrap_or(&path) } else { &path };
    in_work_tree(dir)?;
    let sides = sides(dir)?;
    if sides.len() < 2 {
        return Ok("".into());
    }
    let projects = if named { vec![path.clone()] } else { projects(dir)? };
    let mut out = Vec::new();
    let mut again = Vec::new();
    // A merge of several branches at once has more than two sides: each is compared with each.
    for (i, ours) in sides.iter().enumerate() {
        for (j, theirs) in sides.iter().enumerate().skip(i + 1) {
            let base = merge_bases(dir, ours, theirs)?.into_iter().next();
            for project in &projects {
                if !on_both(project, ours, theirs, base.as_deref())? {
                    continue;
                }
                let mut shown = fsys::display_path(project.strip_prefix(dir).unwrap_or(project));
                if sides.len() > 2 {
                    shown.push_str(&format!(" ({}/{})", i + 1, j + 1));
                }
                let args = json!({ "path": project.display().to_string(), "ours": ours, "theirs": theirs });
                match (merge_check::TOOL.run)(s, &Args(args.as_object().unwrap_or(&serde_json::Map::new()))) {
                    Ok(found) => {
                        if gives_again(&found) {
                            again.push(format!("openecraft-cli merge_renumber --project \"{}\"", fsys::display_path(project)));
                        }
                        out.extend(listed(&shown, &found, ours, theirs));
                    }
                    // The others are checked all the same.
                    Err(e) => out.push(tr_fmt!("{} could not be checked after the merge: {}", shown, e)),
                }
            }
        }
    }
    // It reads the two parents of a merge commit: a squash merge, whose first side is the last commit, has none.
    if !again.is_empty() && sides.len() == 2 && commit_of(dir, "HEAD")? != sides[0] {
        out.push(tr_fmt!("New tags and wire numbers for the incoming side, where they were given automatically: {}", again.join("; ")));
    }
    Ok(out.join("\n").into())
}

/// Whether the answer `found` of `merge_check` has a tag or wire number that `merge_renumber` can give again: the incoming
/// side did not type it.
fn gives_again(found: &Value) -> bool {
    found["findings"].as_array().into_iter().flatten().any(|f| (f["kind"] == "tag" || f["kind"] == "wire_number") && f["theirs"]["automatic"] == true)
}

/// Whether both sides have the project of the manifest or index `project` and changed its folder since `base`: a project
/// that one side alone has or changed is as that side left it.
fn on_both(project: &Path, ours: &str, theirs: &str, base: Option<&str>) -> Result<bool, String> {
    let Some(folder) = project.parent().filter(|folder| folder.is_dir()) else { return Ok(false) };
    let tree = |rev: &str| commit_tree(folder, rev);
    let (our_tree, their_tree) = (tree(ours)?, tree(theirs)?);
    let base_tree = base.map(tree).transpose()?.flatten();
    if our_tree.is_none() || their_tree.is_none() || our_tree == their_tree || base_tree == our_tree || base_tree == their_tree {
        return Ok(false);
    }
    // The folder can be there without the project, as the top of the repository is.
    let name = project.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (our_names, their_names) = (names_at(folder, ours)?, names_at(folder, theirs)?);
    let has = |names: &[String]| names.contains(&entry_in(names, &name));
    let (lacking, having) = match (has(&our_names), has(&their_names)) {
        (true, true) => return Ok(true),
        (false, _) => (our_names, their_names),
        (true, false) => (their_names, our_names),
    };
    // Unless the project was there under this name, or is there under another one: then merge_check says that it is missing.
    let there_before = base.map(|base| names_at(folder, base)).transpose()?.is_some_and(|names| has(&names));
    let is_project = |file: &str| layout::is_manifest(Path::new(file)) || is_split_index(Path::new(file));
    Ok(there_before || lacking.iter().any(|other| is_project(other) && !having.contains(other)))
}

/// The commits the last merge in the work tree of `dir` joined, ours first. Fewer than two when the last commit is no
/// merge (a fast-forward to one that is none too), or when another merge is under way.
fn sides(dir: &Path) -> Result<Vec<String>, String> {
    let lines = |out: &[u8]| String::from_utf8_lossy(out).lines().map(str::to_string).collect::<Vec<_>>();
    // A squash merge makes no commit: git keeps the ones it took for the message of the next.
    if let Ok(message) = std::fs::read_to_string(git_path(dir, "SQUASH_MSG")?) {
        let taken: Vec<&str> = message.lines().filter_map(|line| line.strip_prefix("commit ")).collect();
        let (Ok(head), false) = (commit_of(dir, "HEAD"), taken.is_empty()) else { return Ok(Vec::new()) };
        // The last one of each branch is the parent of no other.
        let listed = lines(&git(dir, &["rev-list", "--no-walk", "--parents", "--stdin"], Some((taken.join("\n") + "\n").into_bytes()))?);
        let parents: BTreeSet<&str> = listed.iter().flat_map(|line| line.split(' ').skip(1)).collect();
        let tips = listed.iter().filter_map(|line| line.split(' ').next()).filter(|commit| !parents.contains(commit));
        return Ok(std::iter::once(head).chain(tips.map(str::to_string)).collect());
    }
    let (0, out, _) = git_status(dir, &["rev-parse", "HEAD^@"])? else { return Ok(Vec::new()) };
    let parents = lines(&out);
    // git removes MERGE_HEAD only after the hook ran.
    if commit_of(dir, "MERGE_HEAD").is_ok_and(|merging| !parents.contains(&merging)) {
        return Ok(Vec::new());
    }
    Ok(parents)
}

/// The manifests and indexes of the projects git keeps in `dir` and below.
fn projects(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let listed = git(dir, &["ls-files", "-z", "--", "."], None)?;
    // A file with conflicts is listed once per side.
    let files: BTreeSet<PathBuf> = String::from_utf8_lossy(&listed).split('\0').filter(|name| !name.is_empty()).map(|name| dir.join(name)).collect();
    Ok(files.into_iter().filter(|file| layout::is_manifest(file) || is_split_index(file)).collect())
}

/// The ID of the content of `folder` at the commit `rev`; none when it has no such folder.
fn commit_tree(folder: &Path, rev: &str) -> Result<Option<String>, String> {
    let (found, id) = repository_git(folder, &["rev-parse", "-q", "--verify", &format!("{rev}:./")])?;
    Ok(found.then_some(id))
}

/// The answer `found` of `merge_check` for `project` as text; none without findings.
fn listed(project: &str, found: &Value, ours: &str, theirs: &str) -> Option<String> {
    let texts: Vec<&str> = found["findings"].as_array()?.iter().filter_map(|f| f["text"].as_str()).collect();
    if texts.is_empty() {
        return None;
    }
    let mut out = tr_fmt!("Both sides of the last merge touched the same in {}, check these places: {}", project, texts.len());
    for text in texts.iter().take(LISTED) {
        out.push_str(&format!("\n- {text}"));
    }
    if texts.len() > LISTED {
        out.push('\n');
        out.push_str(&tr_fmt!("{} more, listed by: {}", texts.len() - LISTED, format!("openecraft-cli merge_check --ours {ours} --theirs {theirs}")));
    }
    Some(out)
}

const HOOK_START: &str = "#!/bin/sh\n# Written by `openecraft-cli setup_git`: lists after a merge what both sides touched in the projects of this repository.\nfound=$(";
const HOOK_END: &str = ")\n[ -z \"$found\" ] || printf '%s\\n' \"$found\"\n";

/// Registers the hook `post-merge` in the repository of `dir`, which runs [`TOOL`] as `program` (with `word` before the
/// command): what became of it. A hook of the user is kept, and nothing is written into a folder of hooks outside the
/// repository's own (`core.hooksPath`), which other repositories or people may share.
pub(super) fn register(dir: &Path, program: &str, word: &str) -> Result<Value, String> {
    let call = format!("{} {word}check_merged", quoted(program));
    let ask = |what: &str| match repository_git(dir, &["rev-parse", what])? {
        (true, said) => Ok(said),
        (false, said) => Err(tr_fmt!("git {} failed: {}", "rev-parse", said)),
    };
    // Linked worktrees share the hooks. A relative core.hooksPath starts at the top of the work tree.
    let top = PathBuf::from(ask("--show-toplevel")?);
    let hooks = resolve(&git_path(&top, "hooks")?);
    let file = hooks.join("post-merge");
    let shown = fsys::display_path(&file);
    if !hooks.starts_with(resolve(&dir.join(ask("--git-common-dir")?))) {
        let note = tr("git takes the hooks of this repository from a folder outside it (core.hooksPath), where nothing is written: add the line in call to the hook post-merge there, so that every merge is checked");
        return Ok(json!({ "file": shown, "written": false, "call": call, "note": note }));
    }
    let failed = |e: std::io::Error| tr_fmt!("Cannot write {}: {}", shown, io_error(&e));
    let text = format!("{HOOK_START}{call}{HOOK_END}");
    fsys::Native.create_dir_all(&hooks).map_err(failed)?;
    match fsys::Native.create_new(&file, text.as_bytes()) {
        Ok(()) => {}
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            let old = std::fs::read(&file).map(|old| String::from_utf8_lossy(&old).into_owned()).unwrap_or_default();
            // Ours only as it was written, but for the program: a line added to it makes it the user's.
            if !old.strip_prefix(HOOK_START).and_then(|rest| rest.strip_suffix(HOOK_END)).is_some_and(|call| !call.contains('\n')) {
                let mut out = json!({ "file": shown, "written": false, "call": call });
                if !old.contains(TOOL.name) {
                    out["note"] = tr("The repository has a hook post-merge of its own, which was kept: add the line in call to it, so that every merge is checked").into();
                }
                return Ok(out);
            }
            if old != text {
                std::fs::write(&file, &text).map_err(failed)?;
            }
        }
        Err(e) => return Err(failed(e)),
    }
    // git runs no hook that is not executable; Windows has no such mark.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).map_err(failed)?;
    }
    Ok(json!({ "file": shown, "written": true }))
}

#[cfg(test)]
mod tests;
