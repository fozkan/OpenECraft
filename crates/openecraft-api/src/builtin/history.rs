//! The history of a project folder (roadmap 3.15): the tool `project_history`, which the
//! command line, the MCP server and the editor's host offer for a project in a folder and
//! answer alike (`openecraft_core::store::journal_history::query`); and `list_deletions`
//! (roadmap 2.25), the objects a comparison misses with who deleted them and when.

use super::library::FolderTool;
use super::management;
use crate::params::{optional, optional_values, Args, Kind};
use openecraft_core::compare::changes::{changes, Kind as ChangeKind};
use openecraft_core::compare::kept_project;
use openecraft_core::fsys::FileSystem;
use openecraft_core::model::Project;
use openecraft_core::object_history;
use openecraft_core::revision::by_name;
use openecraft_core::store::journal_history::{self, Query};
use openecraft_i18n::{tr_const, tr_fmt};
use serde_json::{json, Value};
use std::path::Path;

/// The lines a query answers when it names no limit.
pub const DEFAULT_LIMIT: usize = 200;

/// The query of the operations kept in the history of the project folder (3.15).
pub const QUERY: FolderTool = FolderTool {
    name: "project_history",
    help: tr_const!("Shows the operations kept in the history of a project folder in the order they were made: the time, client, session, front end, author and command of each change with its operations, filtered by object, client, session, author, front end, command and time; segments that are missing or were changed are named in broken"),
    params: &[
        optional("object", Kind::Int, tr_const!("Only the changes that touch the object of this ID")),
        optional("client", Kind::Str, tr_const!("Only the changes of this client number")),
        optional("session", Kind::Str, tr_const!("Only the changes of this editing session")),
        optional("author", Kind::Str, tr_const!("Only the changes of this author (the identity set in the editor or --author of the command line)")),
        optional_values("front_end", tr_const!("Only the changes made with this front end"), &["editor", "cli", "mcp", "plugin", "import"]),
        optional("command", Kind::Str, tr_const!("Only the changes of this command")),
        optional("since", Kind::Str, tr_const!("Only the changes from this time on (UTC, e.g. 2026-12-03 or 2026-12-03T14:05)")),
        optional("until", Kind::Str, tr_const!("Only the changes up to this time, its end included (UTC, as since)")),
        optional("limit", Kind::Int, tr_const!("The latest changes that match, at most this many (200 when left out, 0 for all)")),
    ],
};

/// The answer of [`QUERY`] on the history of the project folder `dir` on the file system `fs`.
pub fn query(fs: &dyn FileSystem, dir: &Path, a: &Args) -> Result<Value, String> {
    let text = |name: &str| a.str(name).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let front_end = text("front_end").map(|f| serde_json::from_value(Value::String(f.clone())).map_err(|_| tr_fmt!("Unknown front end: {}", f))).transpose()?;
    let q = Query {
        object: a.int("object").map(|id| id.max(0) as u64),
        client: text("client"),
        session: text("session"),
        author: text("author"),
        front_end,
        command: text("command"),
        since: text("since"),
        until: text("until"),
        limit: a.int("limit").map_or(DEFAULT_LIMIT, |n| n.max(0) as usize),
    };
    Ok(journal_history::query(fs, dir, &q))
}

/// The objects deleted since another state of the project, with who deleted them and when (2.25 PR 3).
pub const DELETIONS: FolderTool = FolderTool {
    name: "list_deletions",
    help: tr_const!("Lists the objects deleted since another state of the project in a project folder, by id: each with its page, and the time, author, client, session, front end and command of its deletion from the history of the folder (null when the history does not tell); compares with a revision or checkpoint by name, the last released revision when nothing is named, or with an earlier copy of the project given as JSON. A revision that keeps only its pages gives pages_only true: deleted devices, cables, harnesses and enclosures are then not listed. A deleted page stands for what was on it; parts, potentials and connection classes have no id and are left out"),
    params: &[
        optional("revision", Kind::Str, tr_const!("Name of the revision; the last released one when left out")),
        optional("other", Kind::Object, tr_const!("The project compared with, as the JSON of a project file")),
    ],
};

/// The answer of [`DELETIONS`] for `prj`, the project of the folder `dir` on the file system `fs`.
pub fn deletions(fs: &dyn FileSystem, dir: &Path, prj: &Project, a: &Args) -> Result<Value, String> {
    let (revision, other) = management::earlier_state(prj, a)?;
    let removed: Vec<_> = changes(&other, prj).into_iter().filter(|c| c.kind == ChangeKind::Removed && c.id.is_some()).collect();
    let told = object_history::deletions(fs, dir, removed.iter().filter_map(|c| Some((c.id?, c.object))), &|| false);
    let page = |id: Option<u64>| id.and_then(|id| prj.pages.iter().chain(&other.pages).find(|p| p.id == id)).map(|p| p.name.clone());
    let list: Vec<Value> = removed
        .iter()
        .map(|c| {
            let by = c.id.and_then(|id| told.found.get(&id));
            let text = |of: fn(&object_history::Deletion) -> &String| by.map(of).filter(|t| !t.is_empty());
            json!({
                "object": c.object, "id": c.id, "name": c.name, "page": page(c.page),
                "time": text(|d| &d.time), "author": text(|d| &d.author), "client": text(|d| &d.client), "session": text(|d| &d.session),
                "front_end": by.map(|d| d.front_end), "command": text(|d| &d.command),
            })
        })
        .collect();
    let revision = Some(revision).filter(|r| !r.is_empty());
    // Such a revision is compared with the devices, cables, harnesses and enclosures of now.
    let pages_only = revision.as_deref().and_then(|name| by_name(prj, name)).is_some_and(|i| kept_project(prj, i).is_none());
    Ok(json!({ "revision": revision, "pages_only": pages_only, "deleted": list, "cleaned_before": told.cleaned, "incomplete": told.incomplete }))
}

#[cfg(test)]
mod tests;
