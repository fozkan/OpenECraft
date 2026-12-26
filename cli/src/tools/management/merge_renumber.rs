//! The fix after a git merge (`merge_renumber`, roadmap 3.31 PR 3): the tags and wire numbers that both sides gave to
//! different objects are given again on the incoming side where that side gave them automatically, as one undo step.
//! Which objects are whose comes from the commits of the merge.

use openecraft_git::merge_check::{give_again, several_bases, take_history, GivenAgain, Sides};
use openecraft_git::{commit_of, files_at, folder_files, git, git_status, in_work_tree, merge_bases, project_paths};
use crate::session::Session;
use crate::tools::{optional, Args, Kind, Tool};
use openecraft_core::merge_check::values::Again;
use openecraft_core::store::{is_split_index, journal_history, layout};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::path::Path;

pub const TOOL: Tool = Tool {
    name: "merge_renumber",
    help: tr_const!("After a git merge of a project folder or split project gives the tags and wire numbers that both sides gave to different objects again on the incoming side, where that side gave them automatically: the next free value, all in one undo step. Values typed on the incoming side and page numbers are listed as left and stay. Run it before other changes are saved to the merged project: reading it joins two devices of one tag, and a save keeps them joined"),
    params: &[
        optional("merge", Kind::Str, tr_const!("Git revision of the merge commit (default: the merge under way, else the last merge of the current branch that changed the project)")),
        optional("dry_run", Kind::Bool, tr_const!("Only list the new values, change nothing")),
    ],
    needs_project: true,
    run,
};

/// The commits of our and the incoming side of the merge `given`, else of the one under way or the last one that changed
/// the project of the manifest or index `entry`.
fn sides_of(dir: &Path, entry: &str, given: Option<&str>) -> Result<[String; 2], String> {
    if given.is_none() && git_status(dir, &["rev-parse", "-q", "--verify", "MERGE_HEAD"])?.0 == 0 {
        if !git(dir, &["ls-files", "-u", "--", "."], None)?.is_empty() {
            return Err(tr("The merge has conflicts: resolve them first").into());
        }
        return Ok([commit_of(dir, "HEAD")?, commit_of(dir, "MERGE_HEAD")?]);
    }
    let merge = match given {
        Some(rev) => commit_of(dir, rev)?,
        None => {
            let paths = project_paths(entry);
            let mut args = vec!["rev-list", "--merges", "--first-parent", "-n", "1", "HEAD", "--"];
            args.extend(paths.iter().map(String::as_str));
            String::from_utf8_lossy(&git(dir, &args, None)?).trim().to_string()
        }
    };
    if merge.is_empty() {
        return Err(tr("The current branch has no merge that changed the project").into());
    }
    let line = String::from_utf8_lossy(&git(dir, &["rev-list", "--parents", "-n", "1", &merge], None)?).trim().to_string();
    match line.split(' ').skip(1).collect::<Vec<_>>()[..] {
        [ours, theirs] => Ok([ours.into(), theirs.into()]),
        _ => Err(tr_fmt!("{} is no merge of two commits", merge)),
    }
}

/// A value given again as the answer lists it.
fn changed(kind: &str, again: &Again) -> Value {
    json!({ "kind": kind, "id": again.id, "from": again.from, "to": again.to })
}

fn run(s: &mut Session, a: &Args) -> Result<Value, String> {
    let path = s.path.clone().filter(|p| layout::is_manifest(p) || is_split_index(p)).ok_or_else(|| tr("The project is not a project folder or split project"))?;
    s.files_current(&path)?;
    if s.unsaved() {
        return Err(tr("Save the open project first").into());
    }
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let entry = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    in_work_tree(dir)?;
    let [ours_at, theirs_at] = sides_of(dir, &entry, a.str("merge").map(str::trim).filter(|v| !v.is_empty()))?;
    // The open project has to be what its files hold: they tell apart what reading them joined.
    if !s.files_as_left(&path, false)? {
        return Err(tr("The files of the project changed since it was opened (a git merge, another program): open it again first").into());
    }
    let bases = merge_bases(dir, &ours_at, &theirs_at)?;
    let base_at = bases.first().ok_or_else(|| tr("The two sides have no common commit in this repository: fetch the whole history if it is shallow (git fetch --unshallow)"))?;
    let at = |rev: &str| files_at(dir, rev, &entry, &[journal_history::DIR], &|_| false);
    let missing = || tr_fmt!("{} is missing at this revision", entry);
    let sides = Sides::of(at(base_at)?.unwrap_or_default(), at(&ours_at)?.ok_or_else(missing)?, at(&theirs_at)?.ok_or_else(missing)?)?;
    let mut files = folder_files(dir, &entry, &|_| false)?;
    take_history(&mut files)?;
    let [ours_project, theirs_project] = [layout::read_files(&entry, &sides.ours)?, layout::read_files(&entry, &sides.theirs)?];
    let mut next = s.project()?.clone();
    let GivenAgain { tags, wires, left } = give_again(&mut next, &entry, &files, &sides, [&ours_project, &theirs_project])?;

    let dry_run = a.flag("dry_run");
    let given: Vec<Value> = tags.iter().map(|t| changed("tag", t)).chain(wires.iter().map(|w| changed("wire_number", w))).collect();
    if !dry_run && !given.is_empty() {
        s.edit_typed("merge_renumber", |_| Ok((next, ())))?;
    }
    let mut out = json!({ "base": base_at, "ours": ours_at, "theirs": theirs_at, "dry_run": dry_run, "changed": given, "left": left });
    if let Some(note) = several_bases(&bases) {
        out["note"] = note.into();
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
