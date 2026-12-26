//! The check before a git merge (`merge_check`, roadmap 3.31 PR 2), which `openecraft_git::merge_check` makes; the Git pane
//! of the editor runs it before a pull.

use crate::session::{same_file, Session};
use crate::tools::files::OnDisk;
use crate::tools::{optional, Args, Kind, Tool};
use openecraft_core::fsys::{self, FileSystem};
use openecraft_core::store::{fold, split_stopped_save};
use openecraft_git::{commit_of, half_merged, in_work_tree, merging};
use openecraft_i18n::{tr, tr_const};
use serde_json::Value;

pub const TOOL: Tool = Tool {
    name: "merge_check",
    help: tr_const!("Lists before a git merge of a project folder or split project what both sides touched since their merge base: properties and objects edited on both sides, objects one side deleted and the other changed, IDs, tags, wire numbers and page numbers given to different objects (a tag or wire number with whether each side gave it automatically or typed it), clashes of client numbers and different file formats. Only reads: the folder, the index and the branches stay as they are"),
    params: &[
        optional("theirs", Kind::Str, tr_const!("Git revision of the other side (default: the upstream branch of the current one)")).no_file(),
        optional("ours", Kind::Str, tr_const!("Git revision of our side (default: the files in the folder, changes not committed included)")).no_file(),
        optional("path", Kind::Str, tr_const!("Project folder, its .oecproj file or the index of a split project (.oecp); default: the open project, on the command line the current folder")),
    ],
    needs_project: false,
    run,
};

fn run(s: &mut Session, a: &Args) -> Result<Value, String> {
    let given = |name: &str| a.str(name).map(str::trim).filter(|v| !v.is_empty());
    let on = OnDisk::asked(s, a)?;
    let dir = on.dir.as_path();
    let entry = on.opener.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    in_work_tree(dir)?;
    let theirs_at = commit_of(dir, given("theirs").unwrap_or("@{upstream}"))?;
    let ours_at = given("ours").map(|rev| commit_of(dir, rev)).transpose()?;
    if ours_at.is_none() {
        if s.unsaved() && s.path.as_deref().is_some_and(|open| same_file(open, &on.opener)) {
            return Err(tr("Save the open project first").into());
        }
        // Some files are of the state before that save, some of the one after it.
        if split_stopped_save(&on.opener).is_some() || fsys::Native.exists(&dir.join(fold::JOURNAL)) {
            return Err(tr("A save of the project was stopped, so the folder holds parts of two states: open the project once, which finishes the save, or name the revision of our side with ours").into());
        }
        // The files of the folder would hold what the merge already brought in.
        if merging(dir)? || half_merged(dir)? {
            return Err(tr("A merge, rebase, cherry-pick or revert is under way, so the folder holds parts of both sides: finish or abort it first, or name the revision of our side with ours").into());
        }
    }
    openecraft_git::merge_check::check(dir, &entry, ours_at.as_deref(), &theirs_at)
}

#[cfg(test)]
mod tests;
