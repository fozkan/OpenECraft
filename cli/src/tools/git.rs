//! The git repository of a project folder (`git_status`, roadmap 3.29): its state and the changes not committed, by
//! the names of pages and objects instead of files. Nothing is written.

use super::files::OnDisk;
use super::{optional, Args, Kind, Tool};
use crate::session::{same_file, Session};
use openecraft_api::output::{changes_json, PREVIEW_LIMIT};
use openecraft_core::compare::changes::unlisted;
use openecraft_core::fsys;
use openecraft_core::model::Project;
use openecraft_core::store::replay;
use openecraft_git::status::{of_project, programs, states, status, unnamed, States};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use serde_json::{json, Value};

pub static TOOLS: &[Tool] = &[Tool {
    name: "git_status",
    help: tr_const!("Shows the state of the git repository of a project folder or split project: the branch, how many commits it is ahead of and behind its upstream branch (as of the last fetch), a merge or rebase under way, and the changes not committed as pages and objects by name instead of files (added, removed, changed, moved). Only reads: the folder, the index and the branches stay as they are"),
    params: &[optional("path", Kind::Str, tr_const!("Project folder, its .oecproj file or the index of a split project (.oecp); default: the open project, on the command line the current folder"))],
    needs_project: false,
    run: git_status,
}];

fn git_status(s: &mut Session, a: &Args) -> Result<Value, String> {
    let on = OnDisk::asked(s, a)?;
    // The folder this MCP server hosts gets the steps of its journal first.
    s.files_current(&on.dir)?;
    if s.unsaved() && s.path.as_deref().is_some_and(|open| same_file(open, &on.opener)) {
        return Err(tr("Save the open project first").into());
    }
    let entry = on.opener.file_name().unwrap_or_default().to_string_lossy();
    // A folder from someone else can bring filters git runs to compare its files: an agent starts none of them unasked.
    if s.origin == openecraft_core::engine::Origin::Mcp {
        if let Some(name) = programs(&on.dir)?.first() {
            return Err(openecraft_api::coded(openecraft_api::ErrorKind::Refused, tr_fmt!("Git would run a program this repository names itself ({}) to read the changes: look at the state in a terminal or in the Git pane of the editor, which asks first", name)));
        }
    }
    let found = status(&on.dir)?;
    // Without a changed file of the project there is nothing to read.
    let compared = if found.files.keys().any(|path| of_project(&entry, path)) { states(&on.dir, &entry, &found) } else { Ok(States { before: Some(Project::default()), after: Project::default(), moved_from: None }) };
    let (ahead, behind) = found.ahead_behind.unzip();
    let mut out = json!({ "branch": found.branch, "commit": found.commit, "upstream": found.upstream, "ahead": ahead, "behind": behind, "under_way": found.under_way.map(|u| u.key()), "changed_files": found.files.len() });
    let mut notes = Vec::new();
    match replay::pending(&fsys::Native, &on.dir) {
        Ok(pending) => notes.extend(pending.waiting().map(str::to_string)),
        Err(e) => notes.push(tr_fmt!("The operation journal cannot be read: {}", openecraft_i18n::io_error(&e))),
    }
    // Whether the changes name what the files of the project hold.
    let mut named = false;
    match &compared {
        Ok(States { before, after, moved_from }) => {
            if before.is_none() {
                notes.push(tr("The project is in no commit yet").to_string());
            }
            if let Some(path) = moved_from {
                notes.push(tr_fmt!("The project was renamed or moved since the last commit, which has it as {}", path));
            }
            let blank = Project::default();
            let before = before.as_ref().unwrap_or(&blank);
            let mut changes = changes_json(before, after);
            let count = changes["changes"].as_array().map_or(0, Vec::len);
            let other = unlisted(before, after);
            named = count > 0 || !other.is_empty();
            if count > PREVIEW_LIMIT {
                changes["changes"] = json!([]);
            }
            out["changes"] = changes;
            out["changes_limited"] = (count > PREVIEW_LIMIT).into();
            out["other_data"] = json!(other);
        }
        Err(e) => {
            notes.push(tr_fmt!("The changes are listed as files only: {}", e));
            out["changes"] = Value::Null;
        }
    }
    // What nothing above names: other files, those git left unmerged and, where no change is named, all of them.
    out["files"] = unnamed(&entry, &found, named).take(PREVIEW_LIMIT).map(|(path, change)| json!({ "file": path, "change": change.key() })).collect();
    out["notes"] = json!(notes);
    Ok(out)
}

#[cfg(test)]
mod tests;
