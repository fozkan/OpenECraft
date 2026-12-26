//! A switch of the git branch in the folder of the session (roadmap 3.29). The files hold another state of the project
//! afterwards and nothing is merged: the session starts on them as if the project was opened again, with the undo steps,
//! the analysis and the drawings of that state. The files get what the project lacks before the switch and nothing while
//! it runs; the edits made meanwhile are made again on the other branch, where they are changes not committed.

use super::*;
use openecraft_i18n::tr;
use std::path::Path;

impl Session {
    /// [`Session::hold_for_merge`] for a job in which git switches the branch and tells it with [`MergeHold::switched`];
    /// without that the files are read again as after a merge. An error too while another program follows this session,
    /// as its steps are of the branch before, and while conflicts of this one wait for the user.
    pub fn hold_for_switch(&mut self) -> Result<MergeHold, String> {
        if self.files_held() {
            return Err(self.held_text().into());
        }
        if self.guest.is_some() || self.unhosted.is_some() {
            return Err(tr("Another program has the project folder open and writes its files: switch the branch there").into());
        }
        if self.host.as_ref().is_some_and(openecraft_core::store::local::Host::has_guests) {
            return Err(tr("Another program works on this project together with this window: close the project there, then switch the branch").into());
        }
        if !self.replay_conflicts.is_empty() {
            return Err(tr("Changes that conflict with the files wait for your answer: decide them first, then switch the branch").into());
        }
        let hold = self.hold_for_merge()?;
        if let Some(merging) = &mut self.merging {
            merging.switch = true;
        }
        Ok(hold)
    }

    /// The files are of the branch git switched to, and the session does not show them yet ([`Session::take_switched`]).
    pub fn has_switched(&self) -> bool {
        self.merging.as_ref().is_some_and(|merging| merging.signals.switched.load(std::sync::atomic::Ordering::Acquire))
    }

    /// Shows the project of the branch git switched to, once the job is over; call it where the project may be replaced.
    /// Returns whether it was. Files that cannot be read are tried again after a wait, and nothing is written until then.
    pub fn take_switched(&mut self) -> bool {
        let waits = self.fold_retry.is_some_and(|_| !self.fold_due((self.clock)()));
        if !self.has_switched() || self.held.strong_count() > 0 || waits {
            return false;
        }
        let Some(file) = self.file_name.clone() else { return false };
        // An edit still open is one of those made meanwhile.
        self.commit(true);
        let page = self.prj.pages.get(self.page).map(|pg| pg.id);
        let shown = if self.stored.is_some() { self.show_folder(&file) } else { self.show_split(&file) };
        if let Err(e) = shown {
            self.retry_fold(e);
            return false;
        }
        if let Some(at) = self.prj.pages.iter().position(|pg| Some(pg.id) == page) {
            self.page = at;
        }
        true
    }

    fn show_folder(&mut self, file: &str) -> Result<(), String> {
        let project = self.folder(Path::new(file))?.load()?.project;
        // Read just now and not written by this session since: not once more.
        self.stored_at = None;
        // The journal has the edits made meanwhile, which its replay makes again.
        self.replace_in(self.fs.clone(), project, Some(file.to_string()), None);
        Ok(())
    }

    /// A split project has no journal: the edits made meanwhile are taken from the project, for the next Save.
    fn show_split(&mut self, file: &str) -> Result<(), String> {
        let Some(base) = self.merging.as_ref().map(|merging| merging.base.clone()) else { return Ok(()) };
        let (mut files, tracked) = open_split(Path::new(file))?;
        files.normalize();
        openecraft_core::line::migrate(&mut files);
        let (project, report) = replay::redo(&files, &base, self.history.committed(), 0);
        let same = *base == *self.history.committed();
        self.replace_in(None, if same { files } else { project }, Some(file.to_string()), Some(tracked));
        if !same {
            self.mark_unsaved();
        }
        if !report.conflicts.is_empty() {
            self.replay_notes.push(replay::conflicts_note(report.conflicts.len()));
            self.replay_conflicts = report.conflicts;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
