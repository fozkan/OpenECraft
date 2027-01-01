//! Branches of a project folder (roadmap 3.12): `branches/<name>/` holds the project when the branch started and the
//! branch's operations (`openecraft_core::branch`). The tools make, list, switch to, review, update, merge and discard them;
//! an agent can be kept on one branch (`OPENECRAFT_MCP_BRANCH`), where it cannot merge.

use super::{optional, param, Args, Kind, Tool};
use crate::session::Session;
use openecraft_core::branch::{Branch, Branches, Conflict, Side};
use openecraft_core::collab::{held, ProjectRight, Right};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const NAME: &str = tr_const!("Name of the branch (letters, digits, - and _)");

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "branch_create",
        help: tr_const!("Makes a branch of the open project folder: a copy whose changes stay apart until they are merged (branch_switch works on it)"),
        params: &[param("name", Kind::Str, NAME), optional("section", Kind::Str, tr_const!("Working section the branch is limited to: it changes nothing else, and the project leaves the section as it is until the branch is merged or the section released"))],
        needs_project: true,
        run: branch_create,
    },
    Tool {
        name: "branch_list",
        help: tr_const!("Lists the branches of the open project folder and the one the tools work on"),
        params: &[],
        needs_project: true,
        run: branch_list,
    },
    Tool {
        name: "branch_switch",
        help: tr_const!("Works on a branch from now on, or without a name on the project again; the branch keeps its changes"),
        params: &[optional("name", Kind::Str, NAME)],
        needs_project: true,
        run: branch_switch,
    },
    Tool {
        name: "branch_changes",
        help: tr_const!("Lists what a branch changed since it started, object by object, for a review"),
        params: &[optional("name", Kind::Str, tr_const!("Name of the branch (default: the one the tools work on)"))],
        needs_project: true,
        run: branch_changes,
    },
    Tool {
        name: "branch_merge",
        help: tr_const!("Merges a branch into the project as one undo step; a value both changed differently is a conflict, which needs a side taken for its file"),
        params: &[
            param("name", Kind::Str, NAME),
            optional("take", Kind::Str, tr_const!("Side per file with conflicts: <file>=ours|theirs, comma separated")).no_file(),
            optional("dry_run", Kind::Bool, tr_const!("Only lists the conflicts, changes nothing")),
            optional("again", Kind::Bool, tr_const!("Merges a branch that was merged before: it brings back what the project changed or removed since")),
        ],
        needs_project: true,
        run: branch_merge,
    },
    Tool {
        name: held::BRANCH_UPDATE,
        help: tr_const!("Takes what the project changed since a branch was made or last updated into the branch, as one undo step of the branch; a value both changed differently is a conflict, which needs a side taken for its file"),
        params: &[
            optional("name", Kind::Str, tr_const!("Name of the branch (default: the one the tools work on)")),
            optional("take", Kind::Str, tr_const!("Side per file with conflicts: <file>=ours|theirs, comma separated")).no_file(),
            optional("dry_run", Kind::Bool, tr_const!("Only lists the conflicts, changes nothing")),
        ],
        needs_project: true,
        run: branch_update,
    },
    Tool {
        name: "branch_discard",
        help: tr_const!("Removes a branch with its changes"),
        params: &[param("name", Kind::Str, NAME)],
        needs_project: true,
        run: branch_discard,
    },
];

/// The tools an agent kept on a branch does not get: those that leave it, those that write the files of projects on
/// disk past it or set up their repository, and the one that decides the conflicts of the project.
pub const LEAVE: [&str; 17] = [
    "branch_switch", "branch_merge", "branch_discard", "run_script", "batch_project_properties", "copy_project", "rescue_project", "restore_archive", "convert_project", "reorganize_project", "merge_project_file", "resolve_client_clash", "merge_renumber",
    "new_project_id", "fmt", "setup_git", "take_replayed",
];

/// The branches of the open project folder.
fn branches(s: &Session) -> Result<Branches, String> {
    let manifest = s.branch_manifest().ok_or_else(|| tr("Branches need a project folder").to_string())?;
    Ok(Branches::new(openecraft_core::fsys::native(), manifest.parent().unwrap_or(std::path::Path::new(""))))
}

fn current(s: &Session) -> Option<String> {
    s.branch.as_ref().map(|on| on.branch.branch.name.clone())
}

/// The branch `name` as stored, or the one the tools work on with its latest changes.
fn read(s: &Session, name: &str) -> Result<Branch, String> {
    if let Some(on) = s.branch.as_ref().filter(|on| on.branch.branch.name == name) {
        return on.branch.at(s.project()?);
    }
    Ok(branches(s)?.open(name)?.branch)
}

pub(super) fn on_project(s: &Session) -> Result<(), String> {
    match current(s) {
        Some(name) => Err(tr_fmt!("The tools work on the branch {}; switch back to the project first", name)),
        None => Ok(()),
    }
}

/// The folder of the branches may be written: not in a dry run, nor by who may not edit the project.
fn may_write(s: &Session) -> Result<(), String> {
    if s.dry_run {
        return Err(tr("A dry run writes no project").into());
    }
    match s.plugins.rights().may(ProjectRight::EditProject) {
        true => Ok(()),
        false => Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, openecraft_core::collab::needs(ProjectRight::EditProject.title()))),
    }
}

/// Makes the branch `name` of the open project, limited to the working section `section` if any, and writes it.
pub fn create(s: &mut Session, name: &str, section: Option<&str>) -> Result<(), String> {
    on_project(s)?;
    may_write(s)?;
    let branches = branches(s)?;
    let limit = section.map(|section| held::take(s.project()?, name, section)).transpose()?;
    s.make_branch(&branches, name, limit)
}

/// Works on the branch `name`, made first when `make` and it does not exist.
pub fn switch(s: &mut Session, name: &str, make: bool) -> Result<(), String> {
    if current(s).as_deref() == Some(name) {
        return Ok(());
    }
    let branches = branches(s)?;
    if make && !branches.exists(name) {
        create(s, name, None)?;
    }
    s.enter_branch(branches.open(name)?)
}

fn branch_create(s: &mut Session, a: &Args) -> Result<Value, String> {
    let name = a.str("name").unwrap_or_default();
    let section = a.str("section").filter(|s| !s.is_empty());
    create(s, name, section)?;
    Ok(json!({ "branch": name, "section": section }))
}

fn branch_list(s: &mut Session, _: &Args) -> Result<Value, String> {
    let held: Vec<Value> = s.main()?.held_sections().map(|h| json!({ "branch": h.branch, "section": h.section })).collect();
    Ok(json!({ "branches": branches(s)?.names(), "current": current(s), "held": held }))
}

fn branch_switch(s: &mut Session, a: &Args) -> Result<Value, String> {
    match a.str("name").filter(|n| !n.is_empty()) {
        Some(name) => switch(s, name, false)?,
        None => _ = s.leave_branch()?,
    }
    Ok(json!({ "current": current(s) }))
}

fn branch_changes(s: &mut Session, a: &Args) -> Result<Value, String> {
    let name = match a.str("name") {
        Some(n) => n.to_string(),
        None => current(s).ok_or_else(|| tr("Name the branch").to_string())?,
    };
    let changes = read(s, &name)?.changes()?;
    let rows: Vec<Value> = changes.iter().map(|c| json!({ "kind": format!("{:?}", c.kind).to_lowercase(), "object": c.object, "id": c.id, "name": c.name, "page": c.page, "property": c.property, "old": c.old, "new": c.new })).collect();
    Ok(json!({ "branch": name, "changes": rows }))
}

/// `<file>=ours|theirs,…`.
fn sides(take: &str) -> Result<BTreeMap<String, Side>, String> {
    take.split(',').map(str::trim).filter(|t| !t.is_empty()).map(|t| {
        let (file, side) = t.rsplit_once('=').ok_or_else(|| tr_fmt!("Not a side taken: {}", t))?;
        let side = match side {
            "ours" => Side::Ours,
            "theirs" => Side::Theirs,
            _ => return Err(tr_fmt!("Not a side taken: {}", t)),
        };
        Ok((file.to_string(), side))
    }).collect()
}

fn listed(conflicts: &[Conflict]) -> Vec<Value> {
    conflicts.iter().map(|c| json!({ "file": c.file, "place": c.place })).collect()
}

/// Why the conflicts `list` of the branch `name` stop the tool. One without a file is no conflict but why the two cannot be
/// merged.
fn stopped(name: &str, list: Vec<Conflict>) -> String {
    if list.iter().any(|c| c.file.is_empty()) {
        return list.into_iter().map(|c| c.place).collect::<Vec<_>>().join(", ");
    }
    let places: Vec<String> = list.iter().map(|c| format!("{}: {}", c.file, c.place)).collect();
    tr_fmt!("The branch {} has {} conflicts; take a side per file with --take: {}", name, list.len(), places.join(", "))
}

fn branch_update(s: &mut Session, a: &Args) -> Result<Value, String> {
    let shown = current(s);
    let name = a.str("name").filter(|n| !n.is_empty()).map(String::from).or(shown.clone()).ok_or_else(|| tr("Name the branch").to_string())?;
    if shown.as_deref() == Some(name.as_str()) {
        return update(s, &name, a);
    }
    on_project(s)?;
    switch(s, &name, false)?;
    let updated = update(s, &name, a);
    // A branch that cannot be written is not left: a failure would take the project of the tool's start for its content.
    if let Err(e) = s.leave_branch() {
        s.warn(e);
    }
    updated
}

/// Updates the branch `name`, which the tools work on.
fn update(s: &mut Session, name: &str, a: &Args) -> Result<Value, String> {
    let take = sides(a.str("take").unwrap_or_default())?;
    let above = branches(s)?.ids_end()?;
    let head = match s.updated_branch(above, &take, a.flag("dry_run")) {
        Err(list) if a.flag("dry_run") && list.iter().all(|c| !c.file.is_empty()) => return Ok(json!({ "branch": name, "conflicts": listed(&list), "updated": false })),
        head => head.map_err(|list| stopped(name, list))?,
    };
    let new = head.is_some();
    if a.flag("dry_run") {
        return Ok(json!({ "branch": name, "conflicts": [], "updated": false, "new": new }));
    }
    if let Some(head) = head {
        s.edit_typed(held::BRANCH_UPDATE, |_| Ok((head, ())))?;
    }
    Ok(json!({ "branch": name, "updated": new }))
}

fn branch_merge(s: &mut Session, a: &Args) -> Result<Value, String> {
    on_project(s)?;
    let name = a.str("name").unwrap_or_default();
    let b = read(s, name)?;
    if !a.flag("dry_run") && !a.flag("again") {
        b.first_merge()?;
    }
    let take = sides(a.str("take").unwrap_or_default())?;
    match b.merge(s.project()?, &take) {
        // A section another branch holds refuses the merge as well.
        Ok(merged) if a.flag("dry_run") => match held::refused(s.project()?, &merged, "branch_merge") {
            Some(reason) => Err(reason),
            None => Ok(json!({ "branch": name, "conflicts": [], "merged_before": b.merged })),
        },
        Ok(merged) => {
            super::edit_copy(s, "branch_merge", |prj| {
                *prj = merged;
                Ok(())
            })?;
            // A mark that cannot be written fails the tool, which takes the step back (`tools::call`). A branch without
            // changes brought nothing: what is done on it later is merged without `again`.
            if !s.dry_run && !b.ops.is_empty() {
                branches(s)?.mark_merged(&b, true)?;
            }
            Ok(json!({ "branch": name, "merged": true }))
        }
        Err(list) if a.flag("dry_run") && list.iter().all(|c| !c.file.is_empty()) => Ok(json!({ "branch": name, "conflicts": listed(&list), "merged_before": b.merged })),
        Err(list) => Err(stopped(name, list)),
    }
}

fn branch_discard(s: &mut Session, a: &Args) -> Result<Value, String> {
    let name = a.str("name").unwrap_or_default();
    if current(s).as_deref() == Some(name) {
        return Err(tr_fmt!("The tools work on the branch {}; switch back to the project first", name));
    }
    may_write(s)?;
    let holds = s.main()?.held_sections().any(|h| h.branch == name);
    if holds {
        on_project(s)?;
    }
    branches(s)?.discard(name)?;
    if holds {
        super::edit_copy(s, "branch_discard", |prj| {
            held::release(&mut prj.subprojects, name);
            Ok(())
        })?;
    }
    Ok(json!({ "discarded": name }))
}

#[cfg(test)]
mod tests;
