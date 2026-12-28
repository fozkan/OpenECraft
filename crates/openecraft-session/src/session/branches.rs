//! Branches of the open project folder (roadmap 3.12, `openecraft_core::branch`). On a branch the session shows the
//! branch's project, unattached to the folder, and writes the branch's operations after every committed step, as a job
//! beside the window where the session has a runner (roadmap 3.14): the newest state once the write before is over; the
//! project stays in its folder and is read from it again when the branch is left. Merging is one undo step of the
//! project, and taking what the project changed since into the branch shown is one of the branch.

use super::*;
use openecraft_core::branch::{Branch, Branches, Conflict, Side, Stored};
use openecraft_core::collab::{held, Right as _};
use openecraft_core::compare::changes::ObjectChange;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_jobs::Handle;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The branch the session shows, with where the project it left is.
pub struct OnBranch {
    branch: Arc<Stored>,
    manifest: PathBuf,
    pub(super) fs: Option<Fs>,
    /// The state of the history the branch was last written at; none after a write that failed: what the disk holds is
    /// not known then.
    pub(super) written: Option<u64>,
    /// The state that could not be written: tried again with the next step or when the branch is left.
    failed: Option<u64>,
    /// The last entry of the history's log when the user discarded the changes in the question about them: they are not
    /// written when the branch is left for that. A step, an undo or a redo since ends it.
    pub(super) discarded: Option<u64>,
    /// The write beside the window ([`Session::flush_branch`]).
    pub(super) writing: Option<Writing>,
    /// The conflicts of the project that waits, if the user has some to decide.
    undecided: Option<Undecided>,
}

/// A write of the branch beside the window.
pub(super) struct Writing {
    /// The state of the history it writes.
    state: u64,
    /// Gives the branch as it is after the write.
    pub(super) job: Handle<(Stored, Result<(), String>)>,
}

/// The conflicts of the replay of the journal ([`Session::replay_conflicts`]) of the project a branch left: they are not
/// in its files.
struct Undecided {
    conflicts: Vec<openecraft_core::engine::replay::Conflict>,
    /// The number of their list ([`Session::replay_list`]).
    list: u64,
    /// The project they were left with.
    project: Project,
    /// They go into the journal as the session ends ([`Session::keep_undecided`]), and went there with the switch: a
    /// session that ends on the branch leaves them to the next open.
    keep: bool,
}

impl OnBranch {
    /// The project the branch left, read from its folder.
    fn left(&self) -> Result<Project, String> {
        let fs = self.fs.clone().unwrap_or_else(openecraft_core::fsys::native);
        Ok(ProjectFolderStore::open_in(&fs, &self.manifest)?.load()?.project)
    }
}

impl Session {
    /// The manifest of the project folder, also while a branch of it is shown; none for a project that is not saved
    /// to a folder.
    pub fn branches_manifest(&self) -> Option<PathBuf> {
        match &self.on_branch {
            Some(on) => Some(on.manifest.clone()),
            None => self.stored.as_ref().and_then(|_| self.stored_at.clone()),
        }
    }

    /// The branches of the project folder (of the project a branch left); an error without one.
    fn branches(&self) -> Result<Branches, String> {
        let fs = self.on_branch.as_ref().map_or(&self.fs, |on| &on.fs).clone().unwrap_or_else(openecraft_core::fsys::native);
        let manifest = self.branches_manifest().ok_or_else(|| tr("Branches need a project folder").to_string())?;
        Ok(Branches::new(fs, manifest.parent().unwrap_or(std::path::Path::new(""))))
    }

    /// Whether the open project can have branches.
    pub fn has_branches(&self) -> bool {
        self.branches_manifest().is_some()
    }

    /// The name of the branch shown, if any.
    pub fn branch_name(&self) -> Option<&str> {
        self.on_branch.as_ref().map(|on| on.branch.branch.name.as_str())
    }

    /// The branches stored in the project folder, by name.
    pub fn branch_names(&self) -> Vec<String> {
        self.branches().map(|b| b.names()).unwrap_or_default()
    }

    /// Refuses what is for the project only while a branch of it is shown.
    pub fn not_shown(&self) -> Result<(), String> {
        match self.branch_name() {
            Some(name) => Err(tr_fmt!("The branch {} is shown; go back to the project first", name)),
            None => Ok(()),
        }
    }

    /// Making and discarding a branch needs the right to edit the project, as on the command line.
    fn may_edit(&self) -> Result<(), String> {
        let right = openecraft_core::collab::ProjectRight::EditProject;
        if self.rights.may(right) { Ok(()) } else { Err(openecraft_core::collab::refusal(right.title())) }
    }

    /// The folder has the project as it is shown: a branch starts from it, and it is read from there again.
    fn folder_written(&mut self) -> Result<(), String> {
        self.commit(true);
        self.fold_now();
        if self.lost || self.in_folder() != Some(self.history.state()) {
            return Err(tr("Save the project first: its folder does not have the last changes").into());
        }
        Ok(())
    }

    /// Makes the branch `name` of the project shown (not of a branch) and stores it.
    pub fn create_branch(&mut self, name: &str) -> Result<(), String> {
        self.make_branch(name, None)
    }

    /// Makes the branch `name` limited to the working section `section` (a subproject, roadmap 2.39), which the project
    /// holds for it from then on, as an undo step.
    pub fn create_subproject(&mut self, name: &str, section: &str) -> Result<(), String> {
        self.make_branch(name, Some(section))
    }

    fn make_branch(&mut self, name: &str, section: Option<&str>) -> Result<(), String> {
        self.not_shown()?;
        self.may_edit()?;
        // A Save as moves the project to another folder.
        self.finish_fold();
        self.not_moving()?;
        let branches = self.branches()?;
        self.folder_written()?;
        // Only the floor of the ids changes, which is never compared.
        let limit = section.map(|section| held::take(&self.prj, name, section)).transpose()?;
        branches.create(name, &mut self.prj.project, limit.clone())?;
        // Without the record of the counter the next session would give the ids of the branch again.
        let made = self.keep_counter().and_then(|()| limit.map_or(Ok(()), |limit| self.edit_held("branch_create", |held| held::hold(held, limit))));
        made.inspect_err(|_| _ = branches.discard(name))
    }

    /// Changes which working sections branches hold, as an undo step.
    fn edit_held(&mut self, command: &str, edit: impl FnOnce(&mut openecraft_core::subproject::Subprojects)) -> Result<(), String> {
        self.edit_typed(openecraft_core::engine::Origin::Editor, command, |prj| {
            let mut next = prj.clone();
            edit(&mut next.subprojects);
            Ok(openecraft_core::engine::diff(prj, &next))
        })
    }

    /// Gives back the working section the branch `branch` holds, as an undo step: the project may change it again.
    pub fn release_section(&mut self, branch: &str) -> Result<(), String> {
        self.not_shown()?;
        self.edit_held(held::RELEASE, |held| held::release(held, branch))
    }

    /// The branch `name` as stored, or the one shown with its latest changes.
    pub fn read_branch(&self, name: &str) -> Result<Branch, String> {
        if let Some(on) = self.on_branch.as_ref().filter(|on| on.branch.branch.name == name) {
            return on.branch.at(&self.prj.project);
        }
        Ok(self.branches()?.open(name)?.branch)
    }

    /// What the branch `name` changed since it started, for a review.
    pub fn branch_changes(&self, name: &str) -> Result<Vec<ObjectChange>, String> {
        self.read_branch(name)?.changes()
    }

    /// Shows the branch `name`: the project is folded into its folder and waits there; the branch's project is not
    /// attached to the folder, its steps are written as the branch's operations. A failure changes nothing.
    pub fn enter_branch(&mut self, name: &str) -> Result<(), String> {
        if self.branch_name() == Some(name) {
            return Ok(());
        }
        self.keep_discarded();
        self.finish_fold();
        self.not_moving()?;
        let branch = self.branches()?.open(name)?;
        // The branch shown before creates its objects as the same working copy.
        let head = branch.branch.head(&self.prj.project)?;
        let (manifest, fs) = match &self.on_branch {
            Some(on) => (on.manifest.clone(), on.fs.clone()),
            None => (self.branches_manifest().unwrap_or_default(), self.fs.clone()),
        };
        match self.on_branch {
            Some(_) => self.write_branch()?,
            None => self.folder_written()?,
        }
        let undecided = match &mut self.on_branch {
            Some(on) => on.undecided.take(),
            None if self.replay_conflicts.is_empty() => None,
            None => Some(Undecided { conflicts: self.replay_conflicts.clone(), list: self.replay_list, project: self.prj.project.clone(), keep: self.undecided }),
        };
        self.replace_in(None, head, None, None);
        self.on_branch = Some(OnBranch { branch: Arc::new(branch), manifest, fs, written: Some(self.history.state()), failed: None, discarded: None, writing: None, undecided });
        Ok(())
    }

    /// Back on the project the branch left, read from its folder; the branch is written once more. Stays on a branch
    /// that cannot be written (its last changes would be lost) or whose project cannot be read. Gives the branch's name.
    pub fn leave_branch(&mut self) -> Result<Option<String>, String> {
        if self.saving_to().is_some() {
            // The branch is saved as a project: shown from then on.
            self.finish_fold();
            self.not_moving()?;
        }
        self.write_branch()?;
        let Some(on) = &self.on_branch else { return Ok(None) };
        let (name, manifest, fs) = (on.branch.branch.name.clone(), on.manifest.clone(), on.fs.clone());
        let project = on.left()?;
        let undecided = self.on_branch.as_mut().and_then(|on| on.undecided.take());
        self.replace_in(fs, project, Some(manifest.display().to_string()), None);
        if let Some(undecided) = undecided {
            self.wait_again(undecided);
        }
        Ok(Some(name))
    }

    /// The conflicts that waited with the project wait for the user again, joined with those its reading replayed. The
    /// list keeps its number when nothing changed meanwhile, so that the dialog does not open again.
    fn wait_again(&mut self, left: Undecided) {
        let found = std::mem::take(&mut self.replay_conflicts);
        self.undecided = left.keep;
        // Read back from the journal they have other numbers.
        let known = |f: &openecraft_core::engine::replay::Conflict| left.conflicts.iter().any(|c| (&c.target, &c.property, &c.line) == (&f.target, &f.property, &f.line));
        if found.iter().all(known) && left.project == self.prj.project {
            (self.replay_conflicts, self.replay_list) = (left.conflicts, left.list);
        } else {
            self.replay_conflicts = crate::conflicts::join(left.conflicts, found, &left.project, &self.prj.project);
            self.replay_list = next_list();
        }
    }

    /// Writes the committed steps of the branch shown, if any; an error leaves them unsaved ([`Session::dirty`]).
    fn write_branch(&mut self) -> Result<(), String> {
        // Before an edit still open is committed: it is discarded too.
        let last = self.last_entry();
        if self.on_branch.as_ref().is_some_and(|on| on.discarded == Some(last)) {
            return Ok(());
        }
        if self.on_branch.is_some() && self.has_open_ops() {
            // Comes back here, with nothing open.
            self.commit(true);
        }
        // An error of the job is of a state written again here.
        _ = self.take_written(true);
        let state = self.history.state();
        let Some(on) = self.on_branch.as_mut().filter(|on| on.written != Some(state)) else { return Ok(()) };
        (on.written, on.failed) = (None, Some(state));
        if let Err(e) = Arc::make_mut(&mut on.branch).write(self.history.committed()) {
            // Told by the caller.
            self.refused.retain(|told| *told != e);
            return Err(e);
        }
        (on.written, on.failed) = (Some(state), None);
        Ok(())
    }

    /// Takes what came of the write beside the window once it is over, or waits for it (`wait`).
    fn take_written(&mut self, wait: bool) -> Result<(), String> {
        let Some(on) = &mut self.on_branch else { return Ok(()) };
        let Some(Writing { state, job }) = &on.writing else { return Ok(()) };
        if wait {
            job.wait();
        }
        let Some(outcome) = job.take() else { return Ok(()) };
        let state = *state;
        on.writing = None;
        let result = match outcome {
            Outcome::Done((branch, result)) => {
                on.branch = Arc::new(branch);
                result
            }
            Outcome::Cancelled => Err(tr("Cancelled").into()),
            Outcome::Failed(why) => Err(why),
        };
        if let Err(e) = result {
            (on.written, on.failed) = (None, Some(state));
            return Err(e);
        }
        (on.written, on.failed) = (Some(state), None);
        Ok(())
    }

    /// Writes the branch after a step, beside the window where there is a runner: one write at a time, of the newest
    /// state. An error is shown once ([`Session::take_notes`]).
    pub(super) fn flush_branch(&mut self) {
        if let Err(e) = self.take_written(false) {
            self.refused.push(e);
        }
        let (state, open) = (self.history.state(), self.has_open_ops());
        let Some(on) = self.on_branch.as_mut().filter(|on| !open && on.writing.is_none() && on.failed != Some(state) && on.written != Some(state)) else { return };
        let Some(runner) = &self.runner else {
            if let Err(e) = self.write_branch() {
                self.refused.push(e);
            }
            return;
        };
        let (branch, head, lang) = (on.branch.clone(), self.history.committed().clone(), openecraft_i18n::lang());
        let job = runner.start("", move |_| {
            openecraft_i18n::with_lang(lang, || {
                let mut branch = Arc::unwrap_or_clone(branch);
                let result = branch.write(&head);
                (branch, result)
            })
        });
        on.writing = Some(Writing { state, job });
        // Over already with a runner without threads.
        if let Err(e) = self.take_written(false) {
            self.refused.push(e);
        }
    }

    /// Waits until the branch shown has every committed step: before it is left, replaced or closed. An error is shown
    /// once, and the steps stay unsaved. Without a limit, as for every fold: a share that stops answering during the
    /// write holds the window that long.
    pub(super) fn finish_branch(&mut self) {
        while self.on_branch.is_some() {
            if let Err(e) = self.take_written(true) {
                self.refused.push(e);
            }
            self.flush_branch();
            if !self.is_writing_branch() {
                return;
            }
        }
    }

    fn last_entry(&self) -> u64 {
        self.history.log().entries().last().map_or(0, |e| e.seq)
    }

    /// The user discarded the changes of the branch ([`Session::discard_unfolded`]).
    pub(super) fn discard_shown(&mut self) {
        let last = self.last_entry();
        if let Some(on) = &mut self.on_branch {
            on.discarded = Some(last);
        }
    }

    /// The user goes on with the branch after all, as the project it was discarded for did not open: its changes are
    /// written when it is left.
    pub fn keep_discarded(&mut self) {
        if let Some(on) = &mut self.on_branch {
            on.discarded = None;
        }
    }

    /// The branch is left for good: waits for it, and tries once more what could not be written,
    /// unless the user discarded it.
    pub(super) fn close_branch(&mut self) {
        self.finish_branch();
        let state = self.history.state();
        if self.on_branch.as_ref().is_some_and(|on| on.failed == Some(state)) {
            if let Err(e) = self.write_branch() {
                self.refused.push(e);
            }
        }
    }

    /// The steps of the branch shown are being written beside the window.
    pub(super) fn is_writing_branch(&self) -> bool {
        self.on_branch.as_ref().is_some_and(|on| on.writing.is_some())
    }

    /// Takes what the project changed since the start of the branch shown into it, as one undo step of the branch
    /// (`Branch::update`): the project as its folder has it is the start of the branch from then on. Conflicts refuse it
    /// unless `take` names a side for every file with conflicts. Gives whether there was something new.
    pub fn update_branch(&mut self, take: &BTreeMap<String, Side>) -> Result<bool, Vec<Conflict>> {
        let one = |place: String| vec![Conflict { file: String::new(), place }];
        self.keep_discarded();
        // What is still open is a step of its own, not lost.
        self.write_branch().map_err(one)?;
        let above = self.branches().and_then(|b| b.ids_end()).map_err(one)?;
        let Some(on) = &mut self.on_branch else { return Err(one(tr("Show a branch first").into())) };
        let mut main = on.left().map_err(one)?;
        main.normalize();
        openecraft_core::line::migrate(&mut main);
        main.go_on_as(&self.prj.working_copy());
        let Some(head) = Arc::make_mut(&mut on.branch).update(&self.prj, &mut main, take, above)? else { return Ok(false) };
        let fs = on.fs.clone().unwrap_or_else(openecraft_core::fsys::native);
        if let Some(key) = layout::project_key_in(&fs, &on.manifest) {
            working_copy::keep_here(&main, &key).map_err(one)?;
        }
        // Only the floor of the ids changes, which is never compared.
        self.prj.project.go_on_as(&head.working_copy());
        self.edit_typed(openecraft_core::engine::Origin::Editor, held::BRANCH_UPDATE, |prj| Ok(openecraft_core::engine::diff(prj, &head))).map_err(one)?;
        self.clamp_page();
        Ok(true)
    }

    /// The releases and sign-offs a merge of the branch `name` would bring, with who made them; none when it stops on
    /// conflicts, which come first.
    pub fn merge_brings(&self, name: &str, take: &BTreeMap<String, Side>) -> Vec<String> {
        let Ok(merged) = self.read_branch(name).map_err(|_| ()).and_then(|b| b.merge(&self.prj.project, take).map_err(|_| ())) else { return Vec::new() };
        let ops: Vec<_> = openecraft_core::engine::diff(&self.prj, &merged).into_iter().map(openecraft_core::engine::Op::Typed).collect();
        openecraft_core::signoff::brought(&self.prj, &merged, &ops)
    }

    /// Merges the branch `name` into the project as one undo step. Conflicts refuse it unless `take` names a side for
    /// every file with conflicts; a branch merged before is refused unless `again` (also after an undo of the merge).
    pub fn merge_branch(&mut self, name: &str, take: &BTreeMap<String, Side>, again: bool) -> Result<(), Vec<Conflict>> {
        let one = |place: String| vec![Conflict { file: String::new(), place }];
        self.not_shown().map_err(one)?;
        // What is still open is a step of its own, not lost.
        self.commit(true);
        self.finish_fold();
        self.not_moving().map_err(one)?;
        let branch = self.read_branch(name).map_err(one)?;
        if !again {
            branch.first_merge().map_err(one)?;
        }
        let merged = branch.merge(&self.prj.project, take)?;
        // Marked first: a merge that cannot be marked is not made, one that is refused takes the mark back. A branch
        // without changes brought nothing: what is done on it later is merged without a question.
        let branches = self.branches().map_err(one)?;
        if !branch.ops.is_empty() {
            branches.mark_merged(&branch, true).map_err(one)?;
        }
        self.edit_typed(openecraft_core::engine::Origin::Editor, "branch_merge", |prj| Ok(openecraft_core::engine::diff(prj, &merged)))
            .inspect_err(|_| _ = branches.mark_merged(&branch, branch.merged))
            .map_err(one)?;
        branch.leave_ids(&mut self.prj.project);
        Ok(())
    }

    /// Removes the branch `name` (not the one shown) and gives back the working section it holds, as an undo step.
    pub fn discard_branch(&mut self, name: &str) -> Result<(), String> {
        if self.branch_name() == Some(name) {
            return self.not_shown();
        }
        self.may_edit()?;
        self.finish_fold();
        // A branch shown does not tell what the project holds.
        let left = self.on_branch.as_ref().map(OnBranch::left).transpose()?;
        let holds = left.as_ref().unwrap_or(&self.prj.project).held_sections().any(|h| h.branch == name);
        if holds {
            self.not_shown()?;
        }
        self.branches()?.discard(name)?;
        if holds { self.edit_held("branch_discard", |held| held::release(held, name)) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests;
