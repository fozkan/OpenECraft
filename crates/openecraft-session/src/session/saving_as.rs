//! Save as beside the window (roadmap 3.14): a new project folder, over the folder of another project, or a file (a
//! single one or a split project), and Save of a project in such a file.
//!
//! A job of the runner writes the project as it is now into the new place; the session stays on
//! its place of before until that is whole ([`Session::save_as_beside`], [`Session::save_file_beside`]). Then it moves there
//! ([`Session::move_to`]).
//!
//! - What the folder of before lacks is folded into it first, as for a Save as on the window's thread.
//! - The edits made meanwhile go into the journal of the folder of before, so that a crash loses none.
//!   At the move they become lines of the journal of the new folder too, and the next fold writes them.
//! - A second job gives the manifest its name ([`NewFolder::finish_within`]) once the project may move: until then the
//!   folder is no project and no other program opens it. Of one that could not be written whole, or named within a
//!   minute, the files of the job are removed, no others, and the session stays where it was.
//! - A folder that holds a project is saved over as one step (`store::fold`): a crash leaves the one or the other project.
//!   The journal lines of the replaced project that no fold wrote end with that step (`ProjectFolder::save_over`).
//!   What another program changes there before the project moved is read first ([`Seen`]).
//! - The front end writes a file (it keeps the backup); its edits since stay unsaved. The job looks whether another program
//!   changed the file since ([`Known`]) and then writes nothing: the front end asks ([`Session::take_file_changed`]).
//! - A branch shown is written on as ever, and left once the project moves.
//! - A session that follows a host stays its guest until the move. A host that goes meanwhile is followed or replaced
//!   after it ([`Session::leave_guest`]).
//! - Files another program changed in the folder of before are read first ([`Session::settle_foreign`]), so that the
//!   new folder has them.
//! - The session does not move while an edit is open, a job changes the files of its folder, or it
//!   answers other programs. What replaces or leaves the project waits ([`Session::finish_save_as`]).

mod new_folder;

use super::folding::{open_folder, Folded, Folding};
use super::*;
use new_folder::NewFolder;
use openecraft_core::engine::{Origin, Txn};
use openecraft_core::fsys::{FileSystem, Stat};
use openecraft_core::error_kind::{kind_of, ErrorKind};
use openecraft_core::seen_file::SeenFile;
use openecraft_core::store::integrity;
use openecraft_jobs::Handle;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long the job tries to give the manifest its name while another program holds it (a sync client, a virus scanner)
/// or the share does not answer.
const PATIENCE: Duration = Duration::from_secs(60);
/// How long the window waits for that: once where the project stays ([`Session::finish_fold`]), and where it is left
/// ([`Session::finish_save_as`]).
pub(super) const STAYING: Duration = Duration::from_millis(500);
const LEAVING: Duration = Duration::from_secs(5);

/// What this program knows of the file it writes, which another program may have changed since.
#[derive(Default)]
pub struct Known {
    /// The files of a split project.
    pub tracked: Option<Tracked>,
    /// A single file ([`Session::seen_file`]).
    pub seen: Option<SeenFile>,
}

/// Writes a project to a file for [`Session::save_file_beside`], with what is known of it, and leaves there what is known
/// after it. How many files of a split project another program changed and were kept, and what the user has to know.
pub type WriteFile = Box<dyn FnOnce(&Path, &Project, &mut Known) -> Result<(usize, Option<String>), String> + Send>;

pub use openecraft_core::store::layout::LastLook;

/// What the job of a Save as does.
type Work = Box<dyn FnOnce(&mut Writer) -> (Result<(), String>, Written) + Send>;

/// What a Save as writes.
enum Kind {
    /// A folder without a project.
    New(Arc<NewFolder>),
    /// The folder of another project, written over once the look at it says so.
    Over(Option<LastLook>),
    /// A file, written by the front end; `own`: that of the project, which stays there (Save).
    File { write: Option<WriteFile>, own: bool },
}

/// What came of the job of a Save as.
#[derive(Default)]
pub(super) struct Written {
    /// Files another program changed meanwhile, which were kept.
    foreign: usize,
    /// The file as written.
    known: Known,
    /// What the user has to know of it.
    note: Option<String>,
    /// Of what kind the error is: the job's thread knows it ([`openecraft_core::error_kind`]).
    kind: Option<ErrorKind>,
    /// The folder saved over as the job left it.
    seen: Option<Seen>,
}

/// What every program changes that writes a project folder or opens it to edit: the hashes of its files and its journal.
#[derive(PartialEq)]
struct Seen {
    files: Vec<Option<Stat>>,
    journal: Vec<PathBuf>,
}

impl Seen {
    fn of(fs: &dyn FileSystem, manifest: &Path) -> Seen {
        let dir = manifest.parent().unwrap_or(Path::new(""));
        let files = [manifest.to_path_buf(), dir.join(openecraft_core::storage::INDEX), dir.join(integrity::HASHES)];
        let mut journal: Vec<PathBuf> = fs.list(&dir.join(journal::DIR)).unwrap_or_default().into_iter().map(|e| e.path).collect();
        journal.sort();
        Seen { files: files.iter().map(|file| fs.stat(file).ok()).collect(), journal }
    }
}

/// The place of a Save as.
pub(super) struct Place {
    /// The manifest of the folder, or the file.
    manifest: PathBuf,
    kind: Kind,
    /// The state of the history the job writes.
    state: u64,
    /// The project ID it gets.
    id: String,
    /// The last step of the history the job writes, then the last one in `steps`.
    step: u64,
    /// The steps made since, which the new folder lacks: the log of the history keeps few.
    steps: Vec<(u64, Txn)>,
    /// Some of them are missing here.
    gap: bool,
}

/// A Save as whose files are written: a job gives the manifest its name, then the project moves. Meanwhile the folder of
/// before is written as ever.
pub(super) struct Naming {
    place: Place,
    written: Arc<Project>,
    wrote: Written,
    /// The revision of `written`.
    rev: u64,
    job: Handle<Result<(), String>>,
    /// The window waited for it already ([`STAYING`]).
    waited: bool,
}

impl Place {
    /// Takes the steps of `history` made since the last time.
    pub(super) fn note(&mut self, history: &History) {
        let entries = history.log().entries();
        let last = entries.last().map_or(0, |e| e.seq);
        let fresh = &entries[entries.partition_point(|e| e.seq <= self.step)..];
        // The log starts anew with a replacement.
        self.gap |= last < self.step || fresh.first().is_some_and(|e| e.seq > self.step + 1);
        // What other programs changed has no line with its values.
        self.gap |= fresh.iter().any(|e| !local::sent(&e.txn));
        self.steps.extend(fresh.iter().map(|e| (e.seq, local::step_txn(e))));
        self.step = last;
    }
}

/// A Save as asked for.
pub(super) struct Due {
    place: Place,
    /// The fold into the folder of before was started, or was not needed.
    folded: bool,
}

/// Writes `prj` into `folder`, all but the name of its manifest. After an error nothing of it is left.
fn write_new(folder: &Arc<NewFolder>, manifest: &Path, prj: &Project) -> Result<ProjectFolderStore, String> {
    let fs: Fs = folder.clone();
    let dir = manifest.parent().unwrap_or(Path::new(""));
    let free = is_free(&*fs, dir).map_err(|e| openecraft_i18n::tr_fmt!("Cannot read {}: {}", dir.display(), openecraft_i18n::io_error(&e)));
    let free = free.and_then(|free| if free { Ok(()) } else { Err(folder.not_empty()) });
    free.and_then(|_| ProjectFolderStore::create_in(&fs, manifest, prj)).inspect_err(|_| folder.clear())
}

/// Whether the folder `dir` is empty or missing; an error when it cannot be read.
fn is_free(fs: &dyn FileSystem, dir: &Path) -> std::io::Result<bool> {
    match fs.list(dir) {
        Ok(entries) => Ok(entries.is_empty()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e),
    }
}

impl Session {
    /// Saves the project as the project folder of the manifest `path` beside the window; the project
    /// moves there once the folder is written, and [`Session::take_saved_as`] tells what came of it.
    /// An edit still open is committed first, as for a Save. A folder that holds a project is saved over.
    /// False, with nothing done, where the caller has to save itself: without a runner, for another kind of
    /// file or the project's own folder, and where files of the folder have to be read or written first.
    /// A session that follows a host stays its guest until then: the host gets the edits made meanwhile as ever.
    pub fn save_as_beside(&mut self, path: &str) -> bool {
        self.save_as_beside_if(path, None)
    }

    /// [`Session::save_as_beside`] with a last `look` at a project that is there already.
    pub fn save_as_beside_if(&mut self, path: &str, look: Option<LastLook>) -> bool {
        let manifest = PathBuf::from(path);
        if self.is_own_folder(&manifest) || !layout::is_manifest(&manifest) || !self.may_save_as() {
            return false;
        }
        let fs = self.place_files();
        let (kind, id) = if fs.is_file(&manifest) {
            (Kind::Over(look), layout::project_id_in(&fs, &manifest))
        } else {
            (Kind::New(Arc::new(NewFolder::new(fs, &manifest))), None)
        };
        self.save_to_place(manifest, kind, id);
        true
    }

    /// Saves the project as the file `path` beside the window with `write`: as [`Session::save_as_beside`], and Save where
    /// it is the file of the project.
    pub fn save_file_beside(&mut self, path: &str, write: WriteFile) -> bool {
        let file = PathBuf::from(path);
        if layout::is_manifest(&file) || !self.may_save_as() {
            return false;
        }
        let own = self.on_branch.is_none() && self.file_name.as_deref() == Some(path);
        let id = own.then(|| self.prj.info.id.clone());
        self.save_to_place(file, Kind::File { write: Some(write), own }, id);
        true
    }

    /// The file system of its own the project is on: that of the folder of a branch shown.
    fn place_fs(&self) -> Option<Fs> {
        self.on_branch.as_ref().map_or_else(|| self.fs.clone(), |on| on.fs.clone())
    }

    /// The file system the project is saved to: [`Session::place_fs`], or the computer's.
    fn place_files(&self) -> Fs {
        self.place_fs().unwrap_or_else(openecraft_core::fsys::native)
    }

    fn may_save_as(&mut self) -> bool {
        self.take_merged();
        let here = self.runner.is_some() && self.unhosted.is_none();
        here && !self.files_held() && !self.lost && self.foreign.is_none() && !self.saves_here()
    }

    /// `id`: the project ID of the place, if it has one.
    fn save_to_place(&mut self, manifest: PathBuf, kind: Kind, id: Option<String>) {
        self.commit(true);
        // The user goes on with the branch.
        self.keep_discarded();
        // A project of its own, as `Session::id_for_save` has it.
        let before = &self.prj.info.id;
        let keeps = self.file_name.is_none() && self.on_branch.is_none() && !before.is_empty();
        let id = id.unwrap_or_else(|| if keeps { before.clone() } else { openecraft_core::uuid::v7() });
        (self.saved_as, self.saved_as_kept, self.saved_note, self.file_changed) = (None, 0, None, false);
        self.save_as_due = Some(Due { place: Place { manifest, kind, state: 0, id, step: 0, steps: Vec::new(), gap: false }, folded: false });
        self.start_save_as();
    }

    /// Starts the Save as asked for once no fold is written and no edit is open.
    pub(super) fn start_save_as(&mut self) {
        // The project leaves the folder once it is taken over.
        if self.folding.is_some() || self.taking.is_some() || self.has_open_ops() {
            return;
        }
        let Some(mut due) = self.save_as_due.take() else { return };
        self.feed_journal();
        if !due.folded {
            due.folded = true;
            if self.unfolded() && self.foreign.is_none() {
                self.save_as_due = Some(due);
                self.fold_beside();
                // Written already (a runner without threads), or not started: go on.
                if self.folding.is_none() {
                    self.start_save_as();
                }
                return;
            }
        }
        if self.foreign.is_some() {
            // Where the project may change: [`Session::serve_clients`], [`Session::finish_fold`].
            self.save_as_due = Some(due);
            return;
        }
        let mut place = due.place;
        place.step = self.history.log().entries().last().map_or(0, |e| e.seq);
        place.state = self.history.state();
        let mut prj = self.history.committed().clone();
        prj.set_id(place.id.clone());
        let committed = Arc::new(prj);
        let runner = self.runner.clone().unwrap_or_else(Runner::inline);
        if let Some(drawings) = &self.drawings {
            // The job reads those of the pages not loaded from the folder of before.
            drawings.set_folding(true);
        }
        let (manifest, project) = (place.manifest.clone(), committed.clone());
        let (fs, own_fs) = (self.place_files(), self.place_fs().is_some());
        let mut writer = self.writer.lend();
        let work: Work = match &mut place.kind {
            Kind::New(folder) => {
                let folder = folder.clone();
                Box::new(move |_| (write_new(&folder, &manifest, &project).map(|_| ()), Written::default()))
            }
            Kind::Over(look) => {
                let look = look.take().unwrap_or_else(|| Box::new(|| Ok(())));
                Box::new(move |writer| {
                    writer.set_origin(Origin::Editor);
                    writer.command = "save".into();
                    match open_folder(&fs, &manifest, own_fs).and_then(|mut folder| folder.save_over_if(&project, Some(writer), look)) {
                        Ok(saved) => (Ok(()), Written { foreign: saved.foreign, seen: Some(Seen::of(&*fs, &manifest)), ..Written::default() }),
                        Err(why) => (Err(why), Written::default()),
                    }
                })
            }
            Kind::File { write, own } => {
                // The files of a split project are known to the session that read them.
                let mut known = Known { tracked: if *own { self.tracked.clone() } else { None }, seen: self.seen_file.clone() };
                // The record of the counter before the file that holds the new ids, as for a fold.
                let counter = self.working.as_ref().filter(|_| *own).map(|(key, _)| {
                    let mut counted = Project::default();
                    counted.go_on_as(&self.prj.working_copy());
                    (counted, key.clone())
                });
                let write = write.take();
                Box::new(move |_| {
                    let kept = counter.map_or(Ok(()), |(counted, key)| working_copy::keep_here(&counted, &key));
                    let wrote = kept.and_then(|_| write.map_or(Ok((0, None)), |write| write(&manifest, &project, &mut known)));
                    // After an error too: a save that is recorded and not finished has its stamps already, and the next
                    // access finishes it.
                    let result = wrote.as_ref().map(|_| ()).map_err(String::clone);
                    let (foreign, note) = wrote.unwrap_or_default();
                    (result, Written { foreign, known, note, ..Written::default() })
                })
            }
        };
        let lang = openecraft_i18n::lang();
        let job = runner.start("", move |_| {
            let (result, mut placed) = openecraft_i18n::with_lang(lang, || work(&mut writer));
            placed.kind = result.as_ref().err().map(|why| kind_of(why));
            Folded { result: result.map(|_| None).map_err(Into::into), seq: None, writer, saved: false, kept: 0, held: None, failed: None, placed, stopped: false }
        });
        self.folding = Some(Folding::of_place(job, committed, self.history.rev, place));
        self.take_folded();
    }

    /// The Save as that waits for the files another program changed, once the fold before it kept them.
    pub(super) fn save_as_for_foreign(&mut self) -> Option<Due> {
        self.save_as_due.take_if(|due| due.folded && self.foreign.is_some())
    }

    /// The Save as `due` goes on after [`Session::settle_foreign`]; it fails when the files could not be read.
    pub(super) fn save_as_settled(&mut self, due: Due) {
        if self.foreign.is_none() || self.has_open_ops() {
            self.save_as_due = Some(due);
            return;
        }
        let why = self.foreign_unread();
        self.not_saved_as(why);
    }

    /// Why the files another program changed could not be read.
    fn foreign_unread(&self) -> String {
        let file = self.stored_at.as_ref().map(|at| at.display().to_string()).or_else(|| self.file_name.clone()).unwrap_or_default();
        // The first is told and gone once a frame has shown it.
        self.save_error.clone().or_else(|| self.fold_error.clone()).unwrap_or_else(|| openecraft_i18n::tr_fmt!("Cannot write {}: {}", file, openecraft_i18n::tr("another program changed it")))
    }

    /// The manifest a Save as beside the window writes, until the project moved there.
    pub fn saving_to(&self) -> Option<&Path> {
        let place = self.save_as_due.as_ref().map(|due| &due.place).or_else(|| self.folding.as_ref()?.place()).or_else(|| Some(&self.naming.as_ref()?.place));
        place.map(|place| place.manifest.as_path())
    }

    /// Refuses what needs the folder of the project while it is saved to another.
    pub(super) fn not_moving(&self) -> Result<(), String> {
        if self.saving_to().is_some() { Err(openecraft_i18n::tr("The project is being saved.").into()) } else { Ok(()) }
    }

    /// Whether the project may not move to the folder of its Save as now.
    pub(super) fn stays_for_now(&self) -> bool {
        self.serving || self.has_open_ops() || self.files_held()
    }

    /// What came of [`Session::save_as_beside`], once: the file the project is in now, or why it is
    /// still where it was.
    pub fn take_saved_as(&mut self) -> Option<Result<String, String>> {
        self.saved_as.take()
    }

    /// Whether the last one failed because another program changed the file of the project since it was read or saved
    /// here ([`Session::seen_file`]), once: nothing was written, and the user is asked.
    pub fn take_file_changed(&mut self) -> bool {
        std::mem::take(&mut self.file_changed)
    }

    /// What the user has to know of the file the last one wrote, once.
    pub fn take_saved_note(&mut self) -> Option<String> {
        self.saved_note.take()
    }

    /// How many files of a split project another program changed before the last one wrote them: they were kept, and
    /// [`Session::take_in_kept`] reads them.
    pub fn saved_as_kept(&self) -> usize {
        self.saved_as_kept
    }

    /// The files of the Save as are written, or could not be: a job gives the manifest its name, or removes what a job
    /// that ended with a panic left.
    pub(super) fn placed(&mut self, place: Place, written: Arc<Project>, rev: u64, wrote: Written, result: Result<(), String>) {
        let runner = self.runner.clone().unwrap_or_else(Runner::inline);
        let folder = if let Kind::New(folder) = &place.kind { Some(folder.clone()) } else { None };
        if let Err(why) = result {
            if let Some(folder) = folder {
                runner.start::<_, ()>("", move |_| folder.clear());
            }
            if let (Kind::File { own: true, .. }, Some(tracked)) = (&place.kind, wrote.known.tracked) {
                self.tracked = Some(tracked);
            }
            let changed = wrote.kind == Some(ErrorKind::ChangedElsewhere) && matches!(place.kind, Kind::File { .. });
            self.file_changed = changed && self.seen_file.as_ref().is_some_and(|seen| seen.is_for(&place.manifest));
            return self.not_saved_as(why);
        }
        let Some(folder) = folder else {
            // Whole and under its name already.
            let job = Runner::inline().start("", |_| Ok(()));
            self.naming = Some(Naming { place, written, wrote, rev, job, waited: false });
            return;
        };
        // No wait in the browser, see `replace_in`.
        let patience = self.save_as_patience.unwrap_or(if self.place_fs().is_some() { Duration::ZERO } else { PATIENCE });
        let lang = openecraft_i18n::lang();
        let cleaner = runner.clone();
        let job = runner.start("", move |_| {
            let named = openecraft_i18n::with_lang(lang, || folder.finish_within(patience));
            if named.is_err() {
                // Nobody waits for it: a share that does not answer may take long for every file.
                cleaner.start::<_, ()>("", move |_| folder.clear());
            }
            named
        });
        self.naming = Some(Naming { place, written, wrote, rev, job, waited: false });
    }

    fn not_saved_as(&mut self, why: String) {
        self.saved_as = Some(Err(if why.is_empty() { openecraft_i18n::tr("Cancelled").into() } else { why }));
    }

    /// Notes the steps made since a Save as started ([`Place::note`]).
    pub(super) fn note_steps(&mut self) {
        let place = self.folding.as_mut().and_then(Folding::place_mut).or_else(|| Some(&mut self.naming.as_mut()?.place));
        if let Some(place) = place {
            place.note(&self.history);
        }
    }

    /// Moves the project once the manifest has its name and nothing keeps the project where it is.
    pub(super) fn take_named(&mut self) {
        if self.naming.as_ref().is_some_and(|naming| naming.job.is_over()) && self.folding.is_none() && self.foreign.is_none() && !self.stays_for_now() && !self.is_writing_branch() {
            self.move_named();
        }
    }

    fn move_named(&mut self) {
        let Some(naming) = self.naming.take() else { return };
        match naming.job.take() {
            Some(Outcome::Done(Ok(()))) if self.foreign.is_some() => {
                // The copy is a project already.
                let (copy, why) = (naming.place.manifest.display().to_string(), self.foreign_unread());
                self.not_saved_as(openecraft_i18n::tr_fmt!("{} was written without what another program changed, and the project stays where it was: {}", copy, why));
            }
            Some(Outcome::Done(Ok(()))) => {
                let (path, mark) = (naming.place.manifest.display().to_string(), self.place_files().barrier());
                self.saved_as_kept = naming.wrote.foreign;
                self.saved_note.clone_from(&naming.wrote.note);
                if let Kind::File { own: true, .. } = naming.place.kind {
                    self.stay_in_file(naming.place.state, naming.written, naming.wrote);
                } else {
                    self.move_to(naming.place, naming.written, naming.wrote, naming.rev, mark);
                }
                self.saved_as = Some(Ok(path));
            }
            Some(Outcome::Done(Err(why)) | Outcome::Failed(why)) => self.not_saved_as(why),
            Some(Outcome::Cancelled) | None => self.not_saved_as(String::new()),
        }
    }

    /// Waits up to `limit` for the manifest to get its name and moves the project then, with an edit still open committed
    /// before. False where it is not over, or there is none.
    pub(super) fn finish_naming(&mut self, limit: Duration) -> bool {
        let Some(naming) = &mut self.naming else { return false };
        if !naming.job.is_over() {
            if std::mem::replace(&mut naming.waited, true) && limit <= STAYING {
                return false;
            }
            let start = std::time::Instant::now();
            while !naming.job.is_over() {
                if start.elapsed() >= limit {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        if self.has_open_ops() {
            self.commit(true);
        }
        if self.naming.is_none() || self.folding.is_some() {
            return true;
        }
        if self.foreign.is_some() {
            // The new folder gets what another program changed in the folder of before.
            let naming = self.naming.take();
            self.settle_foreign();
            self.naming = naming;
        }
        self.move_named();
        true
    }

    /// Before the project is left or replaced: waits for the files of a Save as beside the window, without a limit as for
    /// a fold, and up to [`LEAVING`] for the name of its manifest. False when it has none yet. Its job goes on; leaving now, the new folder lacks the edits made since it started, which the
    /// folder of before has.
    pub fn finish_save_as(&mut self) -> bool {
        self.finish_fold();
        if self.finish_naming(LEAVING) {
            self.finish_fold();
        }
        self.naming.is_none()
    }

    /// What came of a save beside the window waits to be told ([`Session::take_saved`], [`Session::take_saved_as`]).
    pub fn save_untold(&self) -> bool {
        self.saved_as.is_some() || self.saved_beside.is_some() || matches!(self.kept, Some(reading::Kept::Over(..)))
    }

    /// The last Save as beside the window failed, and nobody took that yet ([`Session::take_saved_as`]).
    pub fn save_as_failed(&self) -> bool {
        matches!(self.saved_as, Some(Err(_)))
    }

    /// The project is left: it does not move any more.
    pub(super) fn leave_naming(&mut self) {
        if self.naming.take().is_some() {
            self.not_saved_as(String::new());
        }
    }

    /// Files of a split project that another program changed, kept by the job that wrote `written`: the project is read
    /// again and the changes made here since are made on it, as after a merge of git ([`Session::take_in_kept`]).
    fn keep_foreign(&mut self, written: Arc<Project>, wrote: &Written) {
        if wrote.foreign > 0 {
            self.foreign = Some(Foreign { held: written, files: wrote.foreign, unread: true, met: false });
        }
    }

    /// A save on the window's thread wrote the project as it is now and kept `files` files of a split project another
    /// program changed: [`Session::take_in_kept`] reads them.
    pub fn saved_with_kept(&mut self, files: usize) {
        self.keep_foreign(Arc::new(self.prj.project.clone()), &Written { foreign: files, ..Written::default() });
    }

    /// Reads the files the last save kept ([`Session::saved_as_kept`]), if that is not done yet; an edit still open ends.
    /// Call it only where the project may change under the front end. An error when they cannot be read now, told here
    /// and not as one of a fold: they are tried again.
    pub fn take_in_kept(&mut self) -> Result<(), String> {
        if self.foreign.is_some() && self.has_open_ops() {
            self.commit(true);
        }
        self.settle_foreign();
        if self.foreign.is_none() {
            return Ok(());
        }
        let why = self.foreign_unread();
        self.save_error = None;
        Err(why)
    }

    /// The file of the project holds it as it was at `state`.
    fn stay_in_file(&mut self, state: u64, written: Arc<Project>, mut wrote: Written) {
        (self.tracked, self.seen_file) = (wrote.known.tracked.take(), wrote.known.seen.take());
        let same = self.history.state() == state;
        self.work_on_copy();
        self.saved = Some(if same { self.history.state() } else { state });
        let mut base = Arc::unwrap_or_clone(written);
        base.go_on_as(&self.prj.working_copy());
        self.keep_foreign(Arc::new(base), &wrote);
    }

    /// The project goes on in `place`, which holds `written`: the project of the revision
    /// `rev`. The steps made since are written into the journal of a folder and folded into its files; those a file
    /// lacks stay unsaved. A branch shown keeps its steps and is left.
    fn move_to(&mut self, mut place: Place, written: Arc<Project>, wrote: Written, rev: u64, mark: u64) {
        // After an edit it could not be written with: once more.
        self.close_branch();
        self.fs = self.place_fs();
        self.on_branch = None;
        self.feed_journal();
        if self.unfolded_since != Some(0) && !self.journal.as_ref().is_some_and(|j| j.is_read_only()) {
            // The journal of the folder of before has every step: nothing waits for its files. One that cannot be
            // written leaves them to the fold of its host.
            self.unfolded_since = None;
        }
        // With the last steps of its guests.
        self.leave_host();
        place.note(&self.history);
        let same = self.history.rev == rev;
        self.take_project_id(place.id.clone());
        self.file_name = Some(place.manifest.display().to_string());
        self.work_on_copy();
        let mut base = Arc::unwrap_or_clone(written);
        base.go_on_as(&self.prj.working_copy());
        let from = self.drawings.take();
        // Another program may host the folder of a share by now, or do so before this one can: it gets the steps.
        let resend = place.steps.iter().filter(|(_, txn)| local::sent(txn)).map(|(step, txn)| (*step, local::named(txn.clone()))).collect();
        // An edit open since the manifest has its name kept the project here, and another program was faster.
        let touched = match &place.kind {
            Kind::New(folder) => folder.is_touched(),
            Kind::Over(_) => wrote.foreign > 0 || wrote.seen != Some(Seen::of(&*self.file_system(), &place.manifest)),
            Kind::File { .. } => false,
        };
        if let Kind::File { .. } = place.kind {
            self.attach(from, None, Vec::new());
            self.agree_raise();
            self.keep_foreign(Arc::new(base), &wrote);
            (self.tracked, self.seen_file) = (wrote.known.tracked, wrote.known.seen);
            self.saved = Some(if same { self.history.state() } else { place.state });
            return;
        }
        self.seen_file = None;
        self.attach(from, Some(base), resend);
        // The conflicts that wait are asked for in the new folder too.
        self.known.clear();
        if let Err(e) = self.keep_undecided() {
            self.replay_notes.push(e);
        }
        // A folder this session wrote first is no older project.
        self.agree_raise();
        if touched && self.unhosted.is_none() {
            self.read_again(wrote.foreign);
        } else if same {
            // The state of the moment: the file system confirms the folder like every fold.
            self.unconfirmed = Some((self.history.state(), mark));
            self.poll_disk();
            return;
        }
        // No state of the project is in the files; the fold compares the whole project.
        (self.saved, self.lined) = (None, false);
        if self.guest.is_some() {
            return;
        }
        // Lines without those before them would be replayed over the files after a crash: the folder of before has them all.
        if !place.gap && !place.steps.is_empty() {
            self.record_steps(place.steps, false);
        }
        (self.unfolded_since, self.last_edit) = (Some(0), 0);
        if self.unfolded() && self.foreign.is_none() {
            self.fold_beside();
        }
    }

    /// The files of the folder the project moved to may have changes of another program: they are read before a fold, or
    /// now for a session that follows it.
    fn read_again(&mut self, files: usize) {
        let (Some(held), Some(manifest)) = (self.stored.clone(), self.stored_at.clone()) else { return };
        if self.guest.is_none() {
            self.foreign = Some(Foreign { held, files, unread: true, met: false });
            return;
        }
        let dir = manifest.parent().unwrap_or(Path::new(""));
        let seq = openecraft_core::store::journal::folded_seq(&*self.file_system(), dir).unwrap_or(0);
        match (self.folder(&manifest).and_then(|folder| folder.load()), &mut self.guest) {
            (Ok(loaded), Some(joined)) => joined.reload(seq, loaded.project),
            (Err(e), _) => self.refused.push(e),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
