//! The fix after a git merge (`merge_renumber`, roadmap 3.31 PR 3): the tags and wire numbers that both sides gave to
//! different objects are given again on the incoming side where that side gave them automatically, as one undo step.
//! Which objects are whose comes from the commits of the merge.

use super::merge_check::{finding, number, several_bases, take_history, Sides};
use openecraft_git::{commit_of, files_at, folder_files, git, git_status, in_work_tree, merge_bases, project_paths};
use crate::session::Session;
use crate::tools::files::names;
use crate::tools::{optional, Args, Kind, Tool};
use openecraft_core::merge_check::values::{self, Again, Incoming, State};
use openecraft_core::merge_check;
use openecraft_core::storage::merge::analysis::{analyse, Kind as Found};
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

fn left(mut finding: Value, reason: &str) -> Value {
    finding["reason"] = reason.into();
    finding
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
    let Sides { base, ours, theirs, marks } = Sides::of(at(base_at)?.unwrap_or_default(), at(&ours_at)?.ok_or_else(missing)?, at(&theirs_at)?.ok_or_else(missing)?)?;
    let mut files = folder_files(dir, &entry, &|_| false)?;
    take_history(&mut files)?;
    let [ours_project, theirs_project] = [layout::read_files(&entry, &ours)?, layout::read_files(&entry, &theirs)?];
    let maps = [names(&ours_project), names(&theirs_project)];

    let (mut incoming, mut open, mut kept) = (Vec::new(), Vec::new(), Vec::new());
    for found in analyse(&base, &ours, &theirs) {
        let Found::Tag { kind, tag, ours, theirs } = &found.kind else { continue };
        let listed = finding(&found, &maps, |tag| marks.each_ref().map(|side| side.contains(tag)));
        match values::state(&files, *kind, tag, ours, theirs) {
            State::Settled => {}
            State::Joined => kept.push(left(listed, tr("Only one of the objects is left: the project was saved after the merge, which joined them, or one was deleted"))),
            State::Open if !marks[1].contains(tag) => kept.push(left(listed, tr("The incoming side typed it"))),
            State::Open => {
                incoming.extend(theirs.iter().map(|id| Incoming { kind: *kind, id: *id, tag: tag.clone() }));
                open.push((theirs.clone(), listed));
            }
        }
    }
    let mut next = s.project()?.clone();
    let tags = values::tags_again(&mut next, &entry, &files, [&ours_project, &theirs_project], &incoming)?;
    let fixed = tr("It is on a released or protected page, or one of the two objects is protected");
    kept.extend(open.into_iter().filter(|(ids, _)| !ids.iter().all(|id| tags.iter().any(|t| t.id == *id))).map(|(_, listed)| left(listed, fixed)));
    let wires = values::wires_again(&mut next, &ours_project, &theirs_project)?;
    kept.extend(merge_check::wires(&next, &ours_project, &theirs_project).iter().map(|c| left(number("wire_number", &c.clash, Some(c.automatic), &maps), if c.automatic[1] { fixed } else { tr("The incoming side typed it") })));
    kept.extend(merge_check::pages(&next, &ours_project, &theirs_project).iter().map(|c| left(number("page_number", c, None, &maps), tr("Nothing tells whether a page number was given automatically: rename one of the pages"))));

    let dry_run = a.flag("dry_run");
    let given: Vec<Value> = tags.iter().map(|t| changed("tag", t)).chain(wires.iter().map(|w| changed("wire_number", w))).collect();
    if !dry_run && !given.is_empty() {
        s.edit_typed("merge_renumber", |_| Ok((next, ())))?;
    }
    let mut out = json!({ "base": base_at, "ours": ours_at, "theirs": theirs_at, "dry_run": dry_run, "changed": given, "left": kept });
    if let Some(note) = several_bases(&bases) {
        out["note"] = note.into();
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
