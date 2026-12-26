//! The fold of the journal into the files of the project folder (plan 3.26), written beside the
//! window (roadmap 3.14).
//!
//! A fold starts on the thread of the session, which takes what it is of ([`Fold`]): the project as
//! committed, the project the folder holds, what changed between them and the last number of the
//! journal. The write is a job of the runner of the session ([`Session::set_runner`]); without one it
//! runs at once (the browser, the tests). What came of it is taken by the session
//! at its next look ([`Session::take_folded`]).
//!
//! - One fold at a time: none starts while another is written.
//! - The transactions committed meanwhile go into the next segment of the journal, above the number
//!   the fold writes: the next fold has them, and so has a replay after a crash.
//! - What replaces, closes or reads the folder waits for the fold first ([`Session::finish_fold`],
//!   [`Session::wait_folded`]).
//! - No drawing is dropped meanwhile (`FolderGraphics::set_folding`).
//! - A fold that fails, or whose job panics, leaves the journal as it was and is tried again.
//! - An explicit Save is such a job too ([`Session::save_beside`]): the fold, then a save of the whole
//!   project it was of.

use super::*;
use openecraft_core::changes::ChangeSet;
use openecraft_core::store::Saved;
use openecraft_jobs::Handle;
use std::path::PathBuf;

/// What a fold writes and how, taken from the session as it starts.
struct Fold {
    fs: Fs,
    manifest: PathBuf,
    /// The folder is on a file system of its own (the browser's): see [`Session::folder`].
    own_fs: bool,
    /// The project the folder holds, compared with its files since it was attached (`checked`).
    base: Arc<Project>,
    checked: bool,
    committed: Arc<Project>,
    /// What changed between both; none: the whole project is compared.
    touched: Option<ChangeSet>,
    /// The counter of the working copy, on a project without anything else, and the key of its record.
    counter: Option<(Project, String)>,
    journal: Option<Lines>,
    /// Files kept as another program's lack changes: their lines stay until those are made again.
    foreign: bool,
    /// The segments of other sessions replayed on opening.
    replayed: Vec<String>,
    lease: Option<(openecraft_core::store::lease::Held, u64)>,
    writer: Writer,
    /// The folder lacks something; else only the save is written.
    due: bool,
    /// An explicit Save: every file is compared with the project after the fold.
    save: bool,
}

/// The lines of the journal a fold holds.
struct Lines {
    client: u16,
    session: String,
    /// The number of the last one.
    seq: u64,
    /// Their flush, asked for.
    flush: journal::Flushing,
}

/// What came of a fold.
struct Folded {
    /// The folder as written, with the mark of its changes (`FileSystem::barrier`).
    result: Result<(ProjectFolderStore, Saved, u64), fold::Stopped>,
    /// The folded number, if it was to be written.
    seq: Option<u64>,
    writer: Writer,
    /// The save of the whole project after it wrote everything and kept no file of another program.
    saved: bool,
}

/// A fold being written, with the state of the session it is of.
pub(super) struct Folding {
    job: Handle<Folded>,
    committed: Arc<Project>,
    rev: u64,
    state: u64,
    /// The last number of the journal.
    line: u64,
    /// `Session::unfolded_since` of the transactions it holds.
    since: Option<u64>,
    /// [`Fold::due`] and [`Fold::save`].
    due: bool,
    save: bool,
}

impl Folding {
    /// It writes changes the journal does not have.
    pub(super) fn without_lines(&self) -> bool {
        self.since == Some(0)
    }

    /// It is an explicit Save.
    pub(super) fn is_save(&self) -> bool {
        self.save
    }

    /// `Project::retry_graphics` of the project the folder holds once the fold is over.
    pub(super) fn retry_graphics(&mut self, page: u64) {
        Arc::make_mut(&mut self.committed).retry_graphics(page);
    }
}

impl Fold {
    /// Writes the files of the transactions since the last fold, with the last folded
    /// sequence number, as one step (`fold`); then the folded segments of the journal go.
    fn write(mut self) -> Folded {
        // Every line of the transactions folded is in the journal before its number is.
        let lines = self.journal.take().map(|l| (l.client, l.session, l.seq, l.flush.wait()));
        let dir = self.manifest.parent().unwrap_or(std::path::Path::new("")).to_path_buf();
        // Below the lines of another program that has the folder open: they are not in these files.
        let seq = lines.as_ref().filter(|_| !self.foreign).map(|(client, session, seq, _)| {
            let floor = journal::live_floor(&*self.fs, &dir, Some((*client, session.as_str())));
            floor.map_or(*seq, |first| (*seq).min(first - 1))
        });
        let mut result = self.commit(seq).map(|(store, saved)| {
            let mark = self.fs.barrier();
            if let (Some((client, session, _, flushed)), Some(seq), 0) = (&lines, seq, saved.foreign) {
                // Lines not flushed may still be written into a segment: a later fold drops it.
                if *flushed {
                    journal::drop_folded(&*self.fs, &dir, *client, session, seq);
                }
                replay::drop_replayed(&*self.fs, &dir, &self.replayed, seq);
            }
            (store, saved, mark)
        });
        let saved = match &mut result {
            Ok((store, folded, mark)) if self.save && folded.foreign == 0 => {
                // The user's, whatever the last step was.
                self.writer.set_origin(openecraft_core::engine::Origin::Editor);
                self.writer.command = "save".into();
                let saved = store.save_with(&self.committed, Some(&mut self.writer));
                *mark = self.fs.barrier();
                saved.is_ok_and(|saved| saved.foreign == 0)
            }
            _ => false,
        };
        Folded { result, seq, writer: self.writer, saved }
    }

    fn commit(&mut self, seq: Option<u64>) -> Result<(ProjectFolderStore, Saved), fold::Stopped> {
        // The record of the counter before the files that hold the new ids: without it they are not written.
        if let Some((prj, key)) = &self.counter {
            working_copy::keep_here(prj, key)?;
        }
        let mut store = open_folder(&self.fs, &self.manifest, self.own_fs)?;
        if let Some((lease, folded)) = self.lease.take() {
            // Before a save, and when it is due: the renewal checks the lease too.
            lease.renew_if_due(folded).map_err(|e| e.to_string())?;
            store.stage_under(lease);
        }
        if !self.due {
            return Ok((store, Saved::default()));
        }
        // No wait in the browser, see `replace_in`.
        let retry = if self.own_fs { fold::Retry { tries: 1, ..Default::default() } } else { fold::Retry::default() };
        // The folder as read may name other rows than the project has (an older format, rows that loading joined): the first write puts them right.
        let stale = !self.checked && store.pages_stale(&self.base)?;
        let changes = match &self.touched {
            Some(set) if !stale => store.touched(&self.base, &self.committed, set)?,
            _ => store.changes(Some(&self.base), &self.committed, stale)?,
        };
        store.commit_folded(&changes, seq, &retry, Some(&mut self.writer)).map(|saved| (store, saved))
    }
}

/// See [`Session::folder`].
pub(super) fn open_folder(fs: &Fs, manifest: &std::path::Path, own_fs: bool) -> Result<ProjectFolderStore, String> {
    let store = ProjectFolderStore::open_in(fs, manifest)?;
    Ok(if own_fs { store.without_copies() } else { store })
}

impl Session {
    /// Folds what the folder lacks and waits for it.
    pub(super) fn fold(&mut self) {
        self.finish_fold();
        self.start_fold(&Runner::inline(), false);
        self.finish_fold();
    }

    /// Folds what the folder lacks beside the window, unless a fold is written already.
    pub(super) fn fold_beside(&mut self) {
        if self.folding.is_none() {
            let runner = self.runner.clone().unwrap_or_else(Runner::inline);
            self.start_fold(&runner, false);
            self.take_folded();
        }
    }

    /// Saves the project folder beside the window (Save): what the folder lacks is folded, then every
    /// file is compared with the project, as [`Session::fold_now`] and a whole save do. It starts once
    /// the fold being written is over; [`Session::take_saved`] tells what came of it. False, with
    /// nothing done, where the caller has to save itself: without a runner or a folder this session
    /// writes, with an edit still open, and where the project or the user's answer is needed first
    /// (files another program changed, a newer file format), and while a job or a merge of git
    /// changes the folder.
    pub fn save_beside(&mut self) -> bool {
        self.take_merged();
        let here = self.runner.is_some() && self.stored.is_some() && self.on_branch.is_none() && self.guest.is_none();
        let own = self.stored_at.as_deref() == self.file_name.as_deref().map(std::path::Path::new);
        if !here || !own || self.files_held() || self.lost || self.foreign.is_some() || self.has_open_ops() || self.raised_from().is_some() {
            return false;
        }
        (self.raise.held, self.raise.told, self.discarded) = (false, false, false);
        self.save_due = true;
        self.start_save();
        true
    }

    /// Starts the save asked for ([`Session::save_beside`]) unless a fold is written already.
    pub(super) fn start_save(&mut self) {
        if !self.save_due || self.folding.is_some() {
            return;
        }
        self.save_due = false;
        self.feed_journal();
        if self.foreign.is_none() && !self.lost {
            let runner = self.runner.clone().unwrap_or_else(Runner::inline);
            self.start_fold(&runner, true);
        }
        if self.folding.is_none() {
            self.saved_beside = Some(false);
        }
        self.take_folded();
    }

    /// A save asked for with [`Session::save_beside`] is not over, or the caller has yet to make it again.
    pub fn is_saving(&self) -> bool {
        self.save_due || self.save_unmade() || self.folding.as_ref().is_some_and(Folding::is_save)
    }

    /// [`Session::take_saved`] has a false to give: the caller saves again itself, best with no edit open.
    pub fn save_unmade(&self) -> bool {
        self.saved_beside == Some(false)
    }

    /// What came of [`Session::save_beside`], once: true when the files have the project as it was
    /// then; false when it failed or kept files another program changed: the caller saves again
    /// itself, which settles such files and tells the error.
    pub fn take_saved(&mut self) -> Option<bool> {
        self.saved_beside.take()
    }

    fn start_fold(&mut self, runner: &Runner, save: bool) {
        // A job or a merge of git changes the files of the folder: the next fold after it has the changes, once the files
        // git merged are read.
        self.take_merged();
        if self.files_held() || self.foreign.as_ref().is_some_and(|foreign| foreign.unread) || self.hold_raise() {
            return;
        }
        let (Some(base), Some(manifest)) = (self.stored.clone(), self.stored_at.clone()) else { return };
        // Neither host nor guest of a folder on a share: no lease fences a write.
        if let Some(why) = self.unhosted.as_ref().map(local::Unhosted::why) {
            return self.retry_fold(why);
        }
        let due = !save || self.unfolded();
        let journal = self.journal.as_mut().filter(|_| due).map(|j| {
            j.new_segment();
            Lines { client: j.client(), session: j.session().to_string(), seq: j.seq(), flush: j.flush_beside() }
        });
        // The revision line names the last step of the fold that changed library items.
        self.writer.follow(self.history.log(), openecraft_core::engine::Origin::Editor);
        self.writer.client = self.prj.client;
        // The only copy of the project a fold makes: the files are written from it, then it is `stored`.
        let committed = Arc::new(self.history.committed().clone());
        let fold = Fold {
            fs: self.file_system(),
            manifest,
            own_fs: self.fs.is_some(),
            base,
            checked: self.stored_checked,
            committed: committed.clone(),
            touched: self.folded_rev.map(|rev| self.history.changes_since(rev)),
            counter: self.working.as_ref().map(|(key, _)| {
                let mut counted = Project::default();
                counted.go_on_as(&self.prj.working_copy());
                (counted, key.clone())
            }),
            journal,
            foreign: self.foreign.is_some(),
            replayed: self.replayed.clone(),
            lease: self.lease.clone().map(|lease| (lease, self.lease_folded)),
            writer: self.writer.lend(),
            due,
            save,
        };
        if let Some(drawings) = &self.drawings {
            drawings.set_folding(true);
        }
        let (rev, state, line) = (self.history.rev, self.history.state(), self.journal.as_ref().map_or(0, Journal::seq));
        let since = self.unfolded_since.take();
        let lang = openecraft_i18n::lang();
        let job = runner.start("", move |_| openecraft_i18n::with_lang(lang, || fold.write()));
        self.folding = Some(Folding { job, committed, rev, state, line, since, due, save });
    }

    /// A fold or a save is being written beside the window, or waits for its turn.
    pub fn is_folding(&self) -> bool {
        self.save_due || self.folding.is_some()
    }

    /// Waits until the files of the folder are those of the last fold: before they are read
    /// where the session cannot take what came of it ([`Session::finish_fold`]).
    pub fn wait_folded(&self) {
        if let Some(folding) = &self.folding {
            folding.job.wait();
        }
    }

    /// Waits for the fold being written, if any, and for a save asked for, and takes what came of
    /// them: before the folder is read, written by something else or left.
    pub fn finish_fold(&mut self) {
        loop {
            self.wait_folded();
            self.take_folded();
            if !self.save_due {
                return;
            }
            self.start_save();
        }
    }

    /// Leaves what a library sync takes for the fold that writes it (`Writer::note_sync`), not for
    /// one being written.
    pub fn note_sync(&mut self, notes: Vec<openecraft_core::store::history::Synced>) {
        self.finish_fold();
        self.writer.note_sync(notes);
    }

    /// Takes what came of the fold beside the window once it is over.
    pub(super) fn take_folded(&mut self) {
        let Some(outcome) = self.folding.as_ref().and_then(|f| f.job.take()) else { return };
        let Some(Folding { committed, rev, state, line, since, due, save, .. }) = self.folding.take() else { return };
        if let Some(drawings) = &self.drawings {
            drawings.set_folding(false);
        }
        let Folded { result, seq, writer, saved: written } = match outcome {
            Outcome::Done(folded) => folded,
            Outcome::Cancelled => Folded { result: Err(String::new().into()), seq: None, writer: self.writer.lend(), saved: false },
            Outcome::Failed(why) => {
                // How far it came is not known: the next one compares the whole project.
                (self.folded_rev, self.stored_checked) = (None, false);
                Folded { result: Err(why.into()), seq: None, writer: self.writer.lend(), saved: false }
            }
        };
        self.writer.take_back(writer);
        if save {
            self.saved_beside = Some(written);
            if !due && !written {
                // Nothing was to fold: the folder is no more compared with the project than before.
                self.unfolded_since = since.or(self.unfolded_since);
                return;
            }
        }
        let (store, saved, mark) = match result {
            Ok(written) => written,
            Err(fold::Stopped { error, journaled }) => {
                // The next fold finishes this step first: its changes count from here, also when
                // an undo takes these back meanwhile.
                if journaled {
                    self.stored = Some(committed);
                    (self.folded_rev, self.stored_checked, self.folded_line) = (Some(rev), true, line);
                }
                self.unfolded_since = since.or(self.unfolded_since);
                self.retry_fold(error);
                return;
            }
        };
        self.store_writes += 1;
        let base = self.stored.replace(committed);
        (self.folded_rev, self.stored_checked) = (Some(rev), true);
        if let Some((_, registered)) = &mut self.working {
            *registered = false;
        }
        self.fold_retry = None;
        if saved.foreign > 0 || self.foreign.is_some() {
            let kept = self.foreign.take().unwrap_or_else(|| Foreign { base: base.unwrap_or_default(), files: 0, unread: false });
            self.foreign = Some(Foreign { files: kept.files.max(saved.foreign), ..kept });
            // Unsaved at any state until the files have the changes.
            (self.saved, self.unconfirmed) = (None, None);
            self.unfolded_since = since.or(self.unfolded_since).or(Some(0));
            return;
        }
        // Letting a large project go takes a while: beside the window too.
        if let Some(runner) = &self.runner {
            runner.start::<_, ()>("", move |_| drop(base));
        }
        if let Some(seq) = seq {
            self.lease_folded = seq;
            if let Some(host) = &self.host {
                host.set_folded(seq);
            }
            self.replayed.clear();
        }
        self.folded_line = line;
        // On a file system that confirms later (the browser's) the folder is saved once it did.
        self.unconfirmed = Some((state, mark));
        self.poll_disk();
        self.write_open_cache(&store);
    }
}

#[cfg(test)]
mod tests;
