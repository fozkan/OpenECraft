//! Branches of a project folder (roadmap 3.12): `branches/<name>/` holds the project when the branch started and the
//! branch's operations (`openecraft_core::branch`). The tools make, list, switch to, review, merge and discard them;
//! an agent can be kept on one branch (`OPENECRAFT_MCP_BRANCH`), where it cannot merge.

use super::{optional, param, Args, Kind, Tool};
use crate::session::Session;
use openecraft_core::branch::{Branch, Branches, Conflict, Side};
use openecraft_core::collab::{ProjectRight, Right};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const NAME: &str = tr_const!("Name of the branch (letters, digits, - and _)");

pub static TOOLS: &[Tool] = &[
    Tool {
        name: "branch_create",
        help: tr_const!("Makes a branch of the open project folder: a copy whose changes stay apart until they are merged (branch_switch works on it)"),
        params: &[param("name", Kind::Str, NAME)],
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
        name: "branch_discard",
        help: tr_const!("Removes a branch with its changes"),
        params: &[param("name", Kind::Str, NAME)],
        needs_project: true,
        run: branch_discard,
    },
];

/// The tools an agent kept on a branch does not get: those that leave it, those that write the files of projects on
/// disk past it or set up their repository, and the one that decides the conflicts of the project.
pub const LEAVE: [&str; 14] = [
    "branch_switch", "branch_merge", "branch_discard", "run_script", "batch_project_properties", "copy_project", "convert_project", "reorganize_project", "merge_project_file", "resolve_client_clash",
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
        let mut b = on.branch.branch.clone();
        b.record(s.project()?);
        return Ok(b);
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

/// Makes the branch `name` of the open project and writes it.
pub fn create(s: &mut Session, name: &str) -> Result<(), String> {
    on_project(s)?;
    may_write(s)?;
    let branches = branches(s)?;
    s.make_branch(&branches, name)
}

/// Works on the branch `name`, made first when `make` and it does not exist.
pub fn switch(s: &mut Session, name: &str, make: bool) -> Result<(), String> {
    if current(s).as_deref() == Some(name) {
        return Ok(());
    }
    let branches = branches(s)?;
    if make && !branches.exists(name) {
        create(s, name)?;
    }
    s.enter_branch(branches.open(name)?)
}

fn branch_create(s: &mut Session, a: &Args) -> Result<Value, String> {
    let name = a.str("name").unwrap_or_default();
    create(s, name)?;
    Ok(json!({ "branch": name }))
}

fn branch_list(s: &mut Session, _: &Args) -> Result<Value, String> {
    Ok(json!({ "branches": branches(s)?.names(), "current": current(s) }))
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

fn branch_merge(s: &mut Session, a: &Args) -> Result<Value, String> {
    on_project(s)?;
    let name = a.str("name").unwrap_or_default();
    let b = read(s, name)?;
    if !a.flag("dry_run") && !a.flag("again") {
        b.first_merge()?;
    }
    let take = sides(a.str("take").unwrap_or_default())?;
    let conflicts = |list: &[Conflict]| list.iter().map(|c| json!({ "file": c.file, "place": c.place })).collect::<Vec<_>>();
    match b.merge(s.project()?, &take) {
        Ok(_) if a.flag("dry_run") => Ok(json!({ "branch": name, "conflicts": [], "merged_before": b.merged })),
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
        // Without a file it is no conflict but why the two cannot be merged.
        Err(list) if list.iter().any(|c| c.file.is_empty()) => Err(list.into_iter().map(|c| c.place).collect::<Vec<_>>().join(", ")),
        Err(list) if a.flag("dry_run") => Ok(json!({ "branch": name, "conflicts": conflicts(&list), "merged_before": b.merged })),
        Err(list) => {
            let places: Vec<String> = list.iter().map(|c| format!("{}: {}", c.file, c.place)).collect();
            Err(tr_fmt!("The branch {} has {} conflicts; take a side per file with --take: {}", name, list.len(), places.join(", ")))
        }
    }
}

fn branch_discard(s: &mut Session, a: &Args) -> Result<Value, String> {
    let name = a.str("name").unwrap_or_default();
    if current(s).as_deref() == Some(name) {
        return Err(tr_fmt!("The tools work on the branch {}; switch back to the project first", name));
    }
    may_write(s)?;
    branches(s)?.discard(name)?;
    Ok(json!({ "discarded": name }))
}

#[cfg(test)]
mod tests;
