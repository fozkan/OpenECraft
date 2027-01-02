//! The open project and what the editor derives from it: undo history, analysis,
//! device index, saved state and file name. No UI code, so the rules (dirty, first
//! page, when the analysis is rebuilt) are unit tested; `App` adds the windows.

use openecraft_core::store::Tracked;
use openecraft_core::store::journal::{self, Journal};
use openecraft_core::store::parts_index::{Narrowing, PartsIndex};
use openecraft_core::fsys::Fs;
use openecraft_core::store::history::Writer;
use openecraft_core::store::{cache, fold, layout, replay, ProjectFolderStore, ProjectStore};
use openecraft_core::engine::replay::Conflict;
use openecraft_api::{Answer, Check, Heard, Plugins, Report, ReportList, Told};
use openecraft_core::analysis::{self, Analysis, QueryDb, Issue, Progress, Step};
use openecraft_core::engine::{EngineError, FieldValue, Object, Op, Others, TypedOp};
use openecraft_core::id_use::IdUse;
use openecraft_core::history::History;
use openecraft_core::model::page_graphics::GraphicsSource;
use openecraft_core::phases;
use openecraft_core::index::Index;
use openecraft_core::report_queries::Area;
use openecraft_core::ext::CheckQueries;
use openecraft_core::model::{Page, PageGraphics, PageKind, Project, ReportId};
use openecraft_core::report_blocks::ReportBlock;
use openecraft_core::table::Table;
use openecraft_core::working_copy;
use crate::copies::{self, CopyNotice};
use std::collections::{BTreeSet, HashMap, HashSet};
use crate::shape;
use openecraft_jobs::{Ctx, Outcome, Runner, Slots};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Whether the project folder may be written in the newest file format when it is in an older one
/// on the disk ([`Session::raised_from`]).
#[derive(Default)]
struct Raise {
    agreed: bool,
    /// The folds wait for the answer; a new transaction looks again.
    held: bool,
    /// The question is to be asked ([`Session::take_raise`]).
    ask: bool,
    /// It was asked: not again for every edit after Cancel.
    told: bool,
}

/// The open project: readable through `Deref`, written only by typed ops ([`Session::apply_ops`],
/// a command, the history). A field of its own, so that a borrow of it leaves the rest of the
/// session (page, analysis, probe) free. It counts the writes, so that a frame without
/// one compares nothing (roadmap 1.2).
pub struct Prj {
    project: Project,
    writes: u64,
    /// Typed ops applied to the project since the last commit: one transaction, whatever
    /// number of frames a drag took ([`Session::apply_ops`]).
    open: Vec<Op>,
    generation: u64,
}

/// So many graphics files read let go the drawings of the pages not shown last, not sooner
/// than [`DRAWINGS_PAUSE_MS`] after the last time: what reads every page again and again does not
/// read the files each time.
const DRAWINGS_READ: usize = 100;
const DRAWINGS_PAUSE_MS: u64 = 60_000;

/// The last [`Prj::generation`] given out: every state of every open project has its own.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// The next number of a project or branch shown ([`Session::shown_number`]).
fn next_shown() -> u64 {
    static SHOWN: AtomicU64 = AtomicU64::new(1);
    SHOWN.fetch_add(1, Ordering::Relaxed)
}

/// The next number of a list of replay conflicts ([`Session::replay_list`]).
fn next_list() -> u64 {
    static LISTS: AtomicU64 = AtomicU64::new(1);
    LISTS.fetch_add(1, Ordering::Relaxed)
}

/// The report whose table page `page` is drawn from; none for a frozen one, which keeps its rows.
fn report_on(prj: &Project, page: usize) -> Option<ReportId> {
    let p = prj.pages.get(page).filter(|p| p.report.as_ref().is_none_or(|r| r.frozen.is_none()))?;
    match p.kind {
        PageKind::Report(kind) => Some(kind),
        _ => None,
    }
}

/// The reports the window asks for by itself once an analysis is shown: those of the report blocks that follow the project, of the page shown and the `wanted` ones.
fn reports_drawn(prj: &Project, page: usize, wanted: &[ReportId]) -> Vec<ReportId> {
    let following = prj.report_blocks.iter().filter(|b| b.auto).map(|b| b.kind);
    following.chain(report_on(prj, page)).chain(wanted.iter().copied()).collect()
}

fn next_generation() -> u64 {
    GENERATION.fetch_add(1, Ordering::Relaxed) + 1
}

impl std::ops::Deref for Prj {
    type Target = Project;
    fn deref(&self) -> &Project {
        &self.project
    }
}

impl std::fmt::Debug for Prj {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.project.fmt(f)
    }
}

impl PartialEq<Project> for Prj {
    fn eq(&self, other: &Project) -> bool {
        self.project == *other
    }
}

impl Prj {
    fn new(project: Project, writes: u64) -> Prj {
        Prj { project, writes, open: Vec::new(), generation: next_generation() }
    }

    /// A number that changes with every change of the project, by any route (edits, undo, redo, the
    /// states of a server, another project): a view that keeps a copy of the project between frames
    /// knows by it that the copy is still the project.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    fn changed(&mut self) {
        self.generation = next_generation();
    }

    /// How many times the project was written (typed ops).
    pub fn writes(&self) -> u64 {
        self.writes
    }

    /// Drops the loaded drawings of the pages on disk for which `keep` is false
    /// (`Project::unload_graphics`): no change of the project, which stays equal.
    pub fn unload_graphics(&mut self, of: &Arc<dyn GraphicsSource>, keep: impl Fn(u64) -> bool) -> usize {
        self.project.unload_graphics(of, keep)
    }

    /// Puts the drawings held in memory on disk where `binder` names a file that holds them
    /// (`Project::bind_graphics`): no change of the project, which stays equal.
    pub fn bind_graphics(&mut self, binder: &openecraft_core::model::page_graphics::Binder<'_>) -> usize {
        self.project.bind_graphics(binder)
    }

    /// Tries the graphics file of a page that could not be read again (`Page::retry_graphics`): no
    /// change of the project, but a copy a view keeps holds the error.
    fn retry_graphics(&mut self, page: u64) -> bool {
        let retried = self.project.retry_graphics(page);
        if retried {
            self.changed();
        }
        retried
    }

    /// Adds `op`, applied to the project already, to the open ones; setting a property or a field or replacing an
    /// object twice (every frame of a drag, every keystroke) leaves one op.
    fn open_op(&mut self, op: Op) {
        let open = &mut self.open;
        if let Op::Typed(TypedOp::SetField { before: field, after }) = &op {
            let found = open.iter().rposition(|o| !matches!(o, Op::Typed(TypedOp::SetField { .. }))).map_or(0, |i| i + 1);
            let same = open[found..].iter().rposition(|o| matches!(o, Op::Typed(TypedOp::SetField { before: x, .. }) if x.name() == field.name()));
            if let Some(i) = same {
                let Op::Typed(TypedOp::SetField { before, after: now }) = &mut open[found + i] else { return };
                *now = after.clone();
                if before.same(now) {
                    open.remove(found + i);
                }
                return;
            }
        }
        // An object replaced whole every frame (typing into a field with no property): one op per object.
        // Not a page: its update holds its objects, so neither moves past an update of the other.
        let replaced = |o: &Op| match o {
            Op::Typed(TypedOp::Update { object, page, after, .. }) if !matches!(after, Object::Page(_)) => Some((*object, *page)),
            _ => None,
        };
        if let (Some(key), Op::Typed(TypedOp::Update { after, .. })) = (replaced(&op), &op) {
            let found = open.iter().rposition(|o| replaced(o).is_none()).map_or(0, |i| i + 1);
            let same = open[found..].iter().position(|o| replaced(o) == Some(key));
            if let Some(i) = same {
                let Op::Typed(TypedOp::Update { before, after: now, .. }) = &mut open[found + i] else { return };
                *now = after.clone();
                if before == now {
                    open.remove(found + i);
                }
                return;
            }
        }
        // shortcut: scans back over the open property ops, upgrade to an index when a drag of thousands of objects shows in a profile.
        if let Op::Typed(TypedOp::SetProp { object, prop, after, .. }) = &op {
            let found = open.iter().rposition(|o| !matches!(o, Op::Typed(TypedOp::SetProp { .. }))).map_or(0, |i| i + 1);
            let same = open[found..].iter().position(|o| matches!(o, Op::Typed(TypedOp::SetProp { object: x, prop: y, .. }) if x == object && y == prop));
            if let Some(i) = same {
                let Op::Typed(TypedOp::SetProp { before, after: now, .. }) = &mut open[found + i] else { return };
                *now = after.clone();
                if before == now {
                    open.remove(found + i);
                }
                return;
            }
        }
        open.push(op);
    }
}

/// The copy of the project a view drawn every frame keeps while a gesture goes on
/// (`engine::CopyOnWrite::with_copy`), so that a frame of a drag copies nothing: it is given back only
/// while the project has not changed since ([`Prj::generation`]).
#[derive(Default)]
pub struct HeldCopy(Option<(u64, Box<Project>)>);

impl HeldCopy {
    /// The copy kept, if `prj` is still the project it is a copy of.
    pub fn take(&mut self, prj: &Prj) -> Option<Box<Project>> {
        self.0.take().filter(|(generation, _)| *generation == prj.generation()).map(|(_, copy)| copy)
    }

    /// Keeps `copy`, equal to `prj` now (its ops applied), for the next frame.
    pub fn keep(&mut self, prj: &Prj, copy: Option<Box<Project>>) {
        self.0 = copy.map(|copy| (prj.generation(), copy));
    }
}

/// The ids in use, counted ([`IdUse`]), for the history's revision `rev`.
struct CountedIds {
    rev: u64,
    /// The history state they were first counted on: its ids were synced; those of an earlier one an undo brings back may not be.
    from: u64,
    used: IdUse,
}

/// What is read only, of a committed state in a language.
type ReadOnlyOf = ((u64, openecraft_i18n::Lang), Arc<openecraft_core::collab::ReadOnly>);

pub struct Session {
    pub prj: Prj,
    /// Index of the page shown.
    pub page: usize,
    /// The pages shown last, whose drawings stay loaded ([`Session::refresh`]).
    shown_pages: openecraft_core::model::RecentPages,
    /// The pages shown beside the page worked in ([`Session::show_also`]).
    shown_also: Vec<u64>,
    pub history: History,
    /// The ids on the pages of `prj`, for the steps that change few pages ([`Session::apply_ops`]).
    page_ids: openecraft_core::engine::PageIds,
    pub analysis: Analysis,
    /// Page scans of the last analysis: only changed pages are scanned again.
    cache: QueryDb,
    /// The history revision whose change sets the analysis has taken
    /// ([`Session::analysis_outdated`]).
    analysis_rev: u64,
    /// The history revision the queries of `cache` hold the project of; none: they hold
    /// another project or none (the next build compares everything).
    cache_rev: Option<u64>,
    /// The next `refresh` builds the analysis whatever changed ([`Session::invalidate`]).
    stale: bool,
    analysis_lang: openecraft_i18n::Lang,
    /// Device index; while an edit is in progress it follows every frame.
    pub index: Index,
    /// The query database the index is built by: only pages that changed are read again.
    index_db: openecraft_core::index::IndexDb,
    /// The revision and the count of writes the index was built at.
    index_rev: u64,
    /// The values of the block properties kept between edits.
    block_values: std::cell::RefCell<openecraft_core::block_format::queries::BlockValues>,
    /// The generation of the project and the stamp of the settings of this computer the block
    /// values were synced at.
    block_values_gen: std::cell::Cell<Option<(u64, u64)>>,
    /// [`Session::read_only`] of the committed state and the language it was made for.
    read_only: std::cell::RefCell<Option<ReadOnlyOf>>,
    /// The views asked for, kept to be updated when asked again ([`Session::view`]).
    views: crate::views::Views,
    /// What the event handlers of the plugins were last told of.
    told: Told,
    /// The event handlers running beside the window, one round at a time under the one key `()`, with the count of
    /// projects opened (`openings`) they were started at.
    telling: Slots<(), (u64, Heard)>,
    openings: u64,
    /// The edits the event handlers ask for, run by the next refresh without an edit under way.
    answers: Vec<Answer>,
    index_writes: Option<u64>,
    /// The count of writes at the last commit: a commit without a write since compares nothing.
    committed_writes: u64,
    /// The revision a commit left with the ids of the devices synced: a move of symbols after it syncs nothing.
    ids_synced_rev: Option<u64>,
    /// The first history state of that run: what an undo brings back from before it may not be synced.
    ids_synced_from: u64,
    /// What uses the ids of the committed project: an edit of what pages hold syncs only what it changed.
    id_use: Option<CountedIds>,
    /// The revision whose project has no structure boxes and no regions that give identifiers.
    boxless_rev: Option<u64>,
    /// History state of the last save; none: the project differs from every file.
    saved: Option<u64>,
    /// File the project was opened from or saved to.
    pub file_name: Option<String>,
    /// The files of a split project as they were when it was opened or last saved:
    /// a save writes what differs from them and leaves what another program changed.
    pub tracked: Option<Tracked>,
    /// The project file (`.oec`) as it was read or last saved: a save does not write over what another program changed.
    pub seen_file: Option<openecraft_core::seen_file::SeenFile>,
    /// A working copy of a project folder or split project: what the computer's record
    /// keys it by, and whether its client number was registered when it was opened, so
    /// that the first write of the folder holds the client file
    /// ([`openecraft_core::working_copy`]).
    working: Option<(String, bool)>,
    /// Whether the project folder looks like a copy made by hand: the editor offers a new
    /// project ID.
    copies: CopyNotice,
    /// A project folder (`.oecproj`) is saved per operation: the project as the folder
    /// holds it, which every committed change is written against ([`Session::commit`]).
    /// None: the project has no folder (Save writes it).
    stored: Option<Arc<Project>>,
    /// The file system of the project file (`file_name`); none: the computer's disk. A project
    /// folder on the browser's private file system is opened, saved and journaled on its mirror.
    fs: Option<Fs>,
    /// The history state of the last fold into the folder and the mark of its changes
    /// (`FileSystem::barrier`) while the file system has not confirmed them: the project counts as
    /// saved once it did ([`Session::poll_disk`]).
    unconfirmed: Option<(u64, u64)>,
    /// The file system could not make a change of the folder and takes no more: nothing is
    /// folded, and the project stays unsaved until it is saved elsewhere.
    lost: bool,
    /// The drawings of the pages of the folder of `stored` (plan 3.27, section 6): the only ones
    /// the pages shown last let go ([`Session::refresh`]); its files another program changed
    /// are noted once ([`Session::take_notes`]).
    drawings: Option<Arc<layout::FolderGraphics>>,
    drawings_changed: Vec<String>,
    /// The graphics files read and the time (`clock`) when drawings were last let go.
    drawings_dropped: (usize, u64),
    /// How many writes to the folder had succeeded when the drawings in memory were last
    /// compared with its files ([`Session::bind_drawings`]): only a write makes another match.
    bound_writes: Option<u64>,
    /// The folder whose merges are to be noted before the first line this session writes to its journal
    /// (`journal_history::arrivals`): a folder only shown is not written.
    arrivals_due: Option<std::path::PathBuf>,
    /// The files of the folder were compared with `stored` since it was attached: they are of this
    /// layout and format and name the rows it has (`ProjectStore::pages_stale`; otherwise the first
    /// write writes every file); until then the first write checks.
    stored_checked: bool,
    /// The manifest of the folder `stored` is the project of.
    stored_at: Option<std::path::PathBuf>,
    /// The history revision `stored` holds: the next fold writes the files of what changed
    /// since ([`History::changes_since`]); none: it compares the whole project.
    folded_rev: Option<u64>,
    /// The operation journal of the folder (plan 3.26): every committed transaction is a line
    /// of it at once, and the files follow in a fold ([`Session::fold_now`]). None: no folder,
    /// or a journal that could not be opened (then every commit folds at once).
    journal: Option<Journal>,
    /// Why the journal of the folder could not be opened ([`Session::journal_error`]).
    journal_unopened: Option<std::io::Error>,
    /// The error of the journal that lasts was told ([`Session::take_journal_error`]).
    journal_told: bool,
    /// It was told while the files took the changes: told again once they wait ([`Session::folds_wait`]).
    journal_told_kept: bool,
    /// The number of the last entry of the history's log handed to the journal.
    journaled: u64,
    /// The segments of the journal of other sessions replayed on opening the folder: they go
    /// once a fold holds their lines ([`replay::drop_replayed`]).
    replayed: Vec<String>,
    /// The number of the journal at the last fold: its later lines are not in the files.
    folded_line: u64,
    /// The numbers of the steps of other programs this host confirmed, and of those a host it
    /// took over from left: never discarded.
    confirmed: BTreeSet<u64>,
    /// The user discards what the folder lacks ([`Session::discard_unfolded`]).
    discarded: bool,
    /// The changes of the replay the project kept its own values for, with the ops that take
    /// the journal's ([`Session::take_replayed`]).
    replay_conflicts: Vec<Conflict>,
    /// The number of the list in `replay_conflicts` ([`Session::replay_list`]).
    replay_list: u64,
    /// What the replay did, to show once ([`Session::take_notes`]).
    replay_notes: Vec<String>,
    /// When the first transaction the files lack and the last transaction were committed
    /// (milliseconds of `clock`).
    unfolded_since: Option<u64>,
    last_edit: u64,
    fold_times: FoldTimes,
    /// After a failed fold: when it is tried again (0: at the next commit, a new transaction
    /// came) and how many failed in a row. The error is shown once per transaction.
    fold_retry: Option<(u64, u32)>,
    /// Why the last fold that failed did, while it is to be tried again ([`Session::not_saved`]).
    fold_reason: String,
    /// The host of the folder for the other programs on this computer that open it
    /// ([`local`]): their requests are answered by [`Session::serve_clients`].
    host: Option<openecraft_core::store::local::Host>,
    /// What the guests of the host are still to hear, told beside the window.
    to_guests: telling::Telling,
    /// Requests of other programs waiting for the end of an edit.
    requests: Vec<openecraft_core::store::local::Incoming>,
    /// Folds they asked for, being written beside the window.
    folds_asked: Vec<local::FoldAsked>,
    /// The steps of this session a host on a share journaled lately (number of the line, of the
    /// step, transaction): those after the point the program that took the folder over read
    /// its journal to go to that program ([`Session::serve_clients`]).
    own_lines: std::collections::VecDeque<(u64, u64, openecraft_core::engine::Txn)>,
    /// The host this session follows when another program hosts its folder ([`local`]): it
    /// sends its transactions there instead of journaling them.
    guest: Option<local::Joined>,
    /// This session is a guest of its folder, or was before it hosted it, until it leaves the
    /// folder: the next time it joins to edit, the host's user is asked again.
    stay: Option<openecraft_core::store::share::Stay>,
    /// The folder this session hosted before, until it leaves it, and the computers its user let
    /// in ([`Session::host_with`]).
    approvals_before: Option<(std::path::PathBuf, Arc<openecraft_core::store::share::peer::Approvals>)>,
    /// The folder lies on a share, and this session could neither host it under the lease nor
    /// join its host: it writes nothing to the folder and tries again ([`local::Unhosted`]).
    unhosted: Option<local::Unhosted>,
    /// The folder is claimed and read beside the window ([`Session::take_over_beside`]).
    taking: Option<taking::Taking>,
    /// When a guest without a host asks for the folder again (milliseconds of the clock).
    retake_at: Option<u64>,
    /// Wakes the front end for a request of another program ([`Session::set_wake`]).
    wake: Arc<Mutex<Option<openecraft_core::store::local::Wake>>>,
    /// The window had the focus in the last frame ([`Session::window_focused`]).
    focused: bool,
    /// Milliseconds since 1970 (`openecraft_core::uuid::now_ms`; tests set their own).
    clock: Arc<dyn Fn() -> u64 + Send + Sync>,
    /// How many times the project was written to its folder ([`Session::store_writes`]).
    store_writes: u64,
    /// Whether the folder may be written in the newest file format.
    raise: Raise,
    /// The number of the project or branch shown ([`Session::shown_number`]).
    shown_number: u64,
    save_error: Option<String>,
    /// Why the last fold failed, until one is written.
    fold_error: Option<String>,
    /// The fold being written beside the window ([`folding`]): at most one.
    folding: Option<folding::Folding>,
    /// A save beside the window was asked for and waits for the fold being written
    /// ([`Session::save_beside`]).
    save_due: bool,
    /// What came of the last one ([`Session::take_saved`]).
    saved_beside: Option<bool>,
    /// Why it was not made ([`Session::take_save_refused`]).
    save_refused: Option<String>,
    /// How often it was started again.
    save_tries: u32,
    /// A Save as was asked for and has yet to start ([`Session::save_as_beside`]).
    save_as_due: Option<saving_as::Due>,
    /// What came of the last one ([`Session::take_saved_as`]).
    saved_as: Option<Result<String, String>>,
    /// [`Session::saved_as_kept`].
    saved_as_kept: usize,
    /// [`Session::take_saved_note`].
    saved_note: Option<String>,
    /// [`Session::take_file_changed`].
    file_changed: bool,
    naming: Option<saving_as::Naming>,
    /// How long a manifest another program holds is tried; none: as long as usual.
    save_as_patience: Option<std::time::Duration>,
    /// Requests of other programs are being answered ([`Session::serve_clients`]).
    serving: bool,
    /// The lease of a share this session hosts its folder under ([`Session::host_under_lease`]).
    lease: Option<openecraft_core::store::lease::Held>,
    /// The last folded sequence number of the folder of `lease`, for its heartbeat.
    lease_folded: u64,
    /// How the folder is hosted when it lies on a network share ([`Session::set_share`]):
    /// none to tell it by its path, with the times of a share.
    share: Option<openecraft_core::store::share::Options>,
    /// Files of the folder another program changed that a fold kept: they are read again.
    foreign: Option<Foreign>,
    /// Lives while a job writes the files of the folder ([`Session::hold_files`]).
    held: std::sync::Weak<()>,
    /// A merge of git changes the files, or has changed them since they were read ([`Session::hold_for_merge`]).
    merging: Option<Merging>,
    /// The conflicts the file of the folder has as far as this session knows ([`Session::keep_undecided`]).
    known: Vec<Conflict>,
    /// Set for a fold beside files another program changed that cannot be read.
    unreadable: bool,
    /// How many folds in a row met files another program changed.
    met: u32,
    /// The files another program changed are being read beside the window ([`reading`]).
    reading: Option<reading::Reading>,
    /// The files lack no change but those with a line in the journal, although they hold no state of the project
    /// (`saved`): a fold kept files of others.
    lined: bool,
    /// What a Save of a split project has yet to read or tell.
    kept: Option<reading::Kept>,
    /// The lease of a share is being checked for steps of guests ([`Session::lease_read`]): whether it is held, and when that was.
    leased: Option<openecraft_jobs::Handle<(bool, u64)>>,
    /// The project is about to be left ([`Session::settle`]).
    settling: Option<settling::Settling>,
    /// When the open cache of the folder was last handed over (milliseconds of
    /// `uuid::now_ms`): after a commit at most once a minute.
    cache_written: Option<u64>,
    /// The folder a commit wrote since its open cache was last handed over: its write is
    /// handed over by a later commit, when the project goes to another file or is closed,
    /// or at the close; with the file name of the folder.
    cache_due: Option<(String, layout::CacheRefresh)>,
    /// What the results cache of the folder gets when the project leaves it (roadmap 2.11).
    results: crate::results::Later,
    /// Who writes the open cache of the folder: none, the writer of the process (tests: a
    /// held one).
    pub cache_writer: Option<cache::Writer>,
    /// The revision lines of the library items this session's writes of the project folder
    /// make (`store::history`): one writer per open project.
    pub writer: Writer,
    /// The project is new to the session (at its start or replaced) and has no analysis
    /// yet: the next one is built in the background (`opening`).
    replaced: bool,
    /// The analysis of the opened project being built on another thread.
    opening: Option<Opening>,
    /// Without threads: the build of `opening`, run by the first `refresh` after the
    /// loading screen was shown ([`Session::opening_shown`]).
    waiting: Option<Box<dyn FnOnce() + Send>>,
    /// The loading screen of `opening` was on screen: the build that stops the window
    /// (`waiting`) may run.
    shown: bool,
    /// The analysis of an opened project may be built on another thread.
    threaded: bool,
    /// Where the checks of an analysis run (the editor gives the runner of its threads,
    /// [`Session::set_runner`]); none: here, at once, as the command line and the tests
    /// have them.
    runner: Option<Runner>,
    /// The checks of the analysis shown, running beside the window under the one key `()`:
    /// the checks of a newer analysis cancel them.
    checking: Slots<(), Checked>,
    /// The checks of the analysis shown that wait for its tables ([`Session::start_checks`]).
    checks_waiting: Option<Box<tables::ToCheck>>,
    /// The checks of the analysis shown were stopped for a build, and no analysis was adopted since ([`Session::stop_checks`]).
    checks_owed: bool,
    /// The structure of the project (netlists, wiring, index, panels) being built beside the window
    /// under the one key `()`: a newer revision cancels the build before.
    rebuilding: Slots<(), Option<Rebuilt>>,
    /// The revision and language `rebuilding` builds the analysis of.
    rebuilding_for: Option<(u64, openecraft_i18n::Lang)>,
    /// The routing of the analysis emptied because the shape of the project changed: the interim routing of the next build.
    kept_routing: Option<openecraft_core::routing3d::Routing>,
    /// The shape of the project the analysis shown was built for ([`shape::of`]); none: it is
    /// empty or not known, so that it is replaced by an empty one when the project changes.
    shown_shape: Option<u64>,
    /// The build beside the window failed: the next one runs here, where a failure shows.
    build_here: bool,
    /// The report tables computed beside the window ([`Session::report`]).
    reports: Mutex<Reports>,
    /// The tables of the analysis shown being made after it.
    making: tables::Making,
    /// The state of the project ([`Prj::generation`]) whose 3D routing is searched elsewhere ([`Session::await_routing`]).
    awaiting: Option<u64>,
    /// The routing found elsewhere with the state of the project it is of, until the next analysis takes it.
    found: Option<(u64, String)>,
    /// The search elsewhere for the project opened ended: its analysis is built here.
    searched: bool,
    /// The 3D routing of an edited project being searched on another thread: the
    /// analysis after an edit takes it from the cache once it is there.
    routing: Option<Routed>,
    /// The search in the background failed: the next analysis searches here, where a
    /// failure shows. Also after a routing searched elsewhere was adopted: the next
    /// analysis takes it from the cache instead of searching.
    route_here: bool,
    /// Without threads the front end has the 3D routing after an edit searched
    /// elsewhere ([`Session::search_routing_elsewhere`]).
    elsewhere: bool,
    /// The state of the project ([`Prj::generation`]) and language whose 3D routing is being searched
    /// elsewhere ([`Session::routing_asked`]).
    asked: Option<(u64, openecraft_i18n::Lang)>,
    /// Without threads the front end has the checks run in a worker
    /// ([`Session::check_elsewhere`]); false once the worker refused a job of this project.
    checks_elsewhere: bool,
    /// What the front end asked for last with [`Session::check_elsewhere`].
    checks_offered: bool,
    /// The worker refused a job of this project (it has other checks): its checks run here.
    checks_refused: bool,
    /// The checks of the plugins with a kind of message set to prevent errors (F15.2), taken at the last refresh: a commit
    /// that makes a new message of such a kind is refused ([`openecraft_api::prevent::prevented`]).
    prevent_checks: Vec<Check>,
    /// The checks of the plugins asked before objects are deleted (roadmap 2.47), taken with them.
    removal_checks: Vec<openecraft_api::RemovalCheck>,
    /// The history revision and language whose checks are to be sent to the worker
    /// ([`Session::check_request`]).
    checks_wanted: Option<(u64, openecraft_i18n::Lang)>,
    /// The job of the worker checking: its number, the history revision and the language.
    checks_asked: Option<(u64, u64, openecraft_i18n::Lang)>,
    /// The history revision and language whose checks were cancelled ([`Session::cancel_checks`]):
    /// a build of the same state (the routing came) does not send them again.
    checks_cancelled: Option<(u64, openecraft_i18n::Lang)>,
    /// The project was replaced since the last job for the worker ([`Session::checks_of_another_project`]).
    checks_replaced: bool,
    /// The history revision and language the issues shown were found for ([`Session::issues_current`]).
    issues_of: Option<(u64, openecraft_i18n::Lang)>,
    /// The issues ([`Session::issues_of`]) whose former keys were followed: each set is read once, not in every frame.
    keys_followed: Option<(u64, openecraft_i18n::Lang)>,
    /// What a batch that ended leaves to do.
    batch_end: BatchEnd,
    /// Why report blocks got no pages the last time, by the step that would have made them: a reason is told once, not
    /// after every edit or batch.
    pages_refused: HashMap<&'static str, Vec<String>>,
    /// The search index of the parts of the folder ([`Session::parts_index`]) at a history
    /// state of the project of a file; none inside without a folder or index.
    parts_index: Option<(u64, Option<String>, Option<Arc<PartsIndex>>)>,
    /// The narrowing of the parts by it ([`Session::parts_narrowing`]) at a history state.
    parts_narrowing: Option<(u64, Option<String>, Arc<Narrowing>)>,
    /// Devices that could not follow the structure box they were moved into (see
    /// `openecraft_core::structure_boxes::follow`), to be shown once.
    pub structure_kept: Vec<String>,
    /// Edits taken back, with their reason, to be shown once: they changed a protected object or device (roadmap 2.36),
    /// or their ops did not fit the committed project.
    pub refused: Vec<String>,
    /// The branch shown (roadmap 3.12), with the project that waits beside it.
    pub on_branch: Option<branches::OnBranch>,
    /// The rights of the user on the project (roadmap 4.11): direct edits are checked against them when committed, as
    /// the commands of `Plugins` (which hold the same rights) are; the default allows everything.
    pub rights: openecraft_core::collab::Rights,
    /// The device probed in the views (schematic, layout, 3D, bill of materials, PLC).
    pub probe: openecraft_core::cross_select::probe::Probe,
    /// What the last look at the library folder saw ([`Session::poll_library`]).
    library_watch: openecraft_core::store::library_watch::Watch,
}

/// When the transactions of the journal are folded into the files of the project folder
/// (plan 3.26, decision 2): after `idle` without a commit, and after `longest` of commits
/// that keep coming; at once on Save, close and replacement ([`Session::fold_now`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoldTimes {
    pub idle: std::time::Duration,
    pub longest: std::time::Duration,
}

impl Default for FoldTimes {
    fn default() -> FoldTimes {
        FoldTimes { idle: std::time::Duration::from_secs(2), longest: std::time::Duration::from_secs(10) }
    }
}

/// The wait before a failed fold is tried again, doubled after each failure up to the most.
const FOLD_RETRY_MS: u64 = 1_000;
const FOLD_RETRY_MAX_MS: u64 = 30_000;

fn ms(time: std::time::Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

/// Files another program changed that the folds since kept ([`Session::settle_foreign`]).
struct Foreign {
    /// What the folds of this session last wrote into each file (`store::replay::as_written`): what differs from it is made
    /// again on the files.
    held: Arc<Project>,
    files: usize,
    /// git changed the files ([`Session::take_merged`]), a fold met files another program changed, or they are being read
    /// ([`reading`]): nothing is folded into them before the project has them.
    unread: bool,
    /// A fold met them. Where they cannot be read (a file is gone), a step still goes in that touches none of them.
    met: bool,
}

/// A merge of git in the folder of the session ([`Session::hold_for_merge`]), or a `switch` of its branch
/// ([`Session::hold_for_switch`]).
struct Merging {
    /// The project the files held before it.
    base: Arc<Project>,
    switch: bool,
    signals: Arc<Signals>,
}

/// What the session and the job of a merge tell each other.
#[derive(Default)]
struct Signals {
    /// The merge waits for the user as long as this file is there.
    until: Mutex<Option<std::path::PathBuf>>,
    /// The session waits for the job to leave its folder.
    leaving: std::sync::atomic::AtomicBool,
    /// git switched the branch: the files hold another state of the project.
    switched: std::sync::atomic::AtomicBool,
}

/// How long a session that leaves its folder waits for a merge before it asks it to stop.
const MERGE_ENDS: std::time::Duration = std::time::Duration::from_millis(if cfg!(test) { 50 } else { 10_000 });

/// The pause between two looks at whether the job has ended.
const JOB_ASKED: std::time::Duration = std::time::Duration::from_millis(5);

/// The files of a session's folder or split project while git merges into them ([`Session::hold_for_merge`]): the session
/// reads them again once this is dropped, whatever became of the merge.
pub struct MergeHold {
    signals: Arc<Signals>,
    _alive: Arc<()>,
}

impl MergeHold {
    /// The merge was left under way: nothing is written into the files as long as `file` of git is there.
    pub fn wait_until_gone(&self, file: std::path::PathBuf) {
        *self.signals.until.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(file);
    }

    /// git switched the branch: nothing is written into the files until the session shows them ([`Session::take_switched`]).
    pub fn switched(&self) {
        self.signals.switched.store(true, std::sync::atomic::Ordering::Release);
    }

    /// Whether the session waits to leave the folder: the merge is to be cancelled.
    pub fn leaving(&self) -> bool {
        self.signals.leaving.load(std::sync::atomic::Ordering::Acquire)
    }
}

/// The files of a session's folder, not written by it while this lives ([`Session::hold_files`]).
pub struct FilesHold {
    manifest: std::path::PathBuf,
    lease: Option<openecraft_core::store::lease::Held>,
    _alive: Arc<()>,
}

impl FilesHold {
    /// Rewrites every file of the folder in the current layout after a copy of it (`layout::reorganize`), then lets
    /// the session write again.
    pub fn reorganize(self) -> Result<(std::path::PathBuf, openecraft_core::store::Saved, openecraft_core::store::Loaded), String> {
        layout::reorganize_open(&self.manifest, self.lease.clone())
    }
}

impl Drop for Session {
    /// Closing the project folds what its folder lacks, after the transactions guests of
    /// this program sent that it has not taken yet.
    fn drop(&mut self) {
        self.leave_host();
        self.leave_folder();
    }
}

/// An analysis built in the background for the history revision `rev` in the language
/// `lang`.
struct Opening {
    rev: u64,
    lang: openecraft_i18n::Lang,
    /// Built without the checks: the worker of the front end runs them
    /// ([`Session::check_elsewhere`]).
    checks_elsewhere: bool,
    /// Built without the checks: they run beside the window once the project is shown ([`Session::check_beside`]).
    checks_after: bool,
    /// Where the build is and, once it is done, its result.
    shared: Arc<Mutex<Built>>,
}

/// What the checks after an open start from: the project the analysis was built from and what its folder kept.
struct AfterOpen {
    prj: Project,
    kept: Option<KeptResults>,
}

/// The results a project folder kept, with the pages the build of the open scanned and who writes them.
struct KeptResults {
    adopted: crate::results::Adopted,
    scanned: usize,
    writer: Option<cache::Writer>,
}

/// What the checks of an analysis found on another thread, for the history revision `rev`
/// in the language `lang`, with the results of the checks that declare what they read.
struct Checked {
    issues: Vec<Issue>,
    queries: CheckQueries,
    rev: u64,
    lang: openecraft_i18n::Lang,
    /// For the results cache; none for a run that was cancelled.
    noted: Option<crate::results::Noted>,
}

/// The analysis a worker built beside the window for the history revision `rev` in the language
/// `lang`, with the queries it ran on and what the checks of it start from.
struct Rebuilt {
    analysis: Analysis,
    cache: QueryDb,
    rev: u64,
    lang: openecraft_i18n::Lang,
    /// The shape of the project it was built from ([`shape::of`]).
    shape: u64,
    /// The project, the queries and the routing of the state it was built from, for the checks.
    snapshot: Snapshot3,
    /// The project was the committed one ([`Session::all_committed`]).
    committed: bool,
    /// The tables of the reports the window asks for, or what they are made from once it is shown; none when it asks for none.
    drawn: Option<tables::Drawn>,
}

/// What the checks of an analysis run on: the project, the queries as built and the routing.
type Snapshot3 = (Project, QueryDb, Option<openecraft_core::routing3d::Routing>);

/// The report tables a front end asked for: each with the analysis (its `id`) it was made for, the
/// reports it wants again with every analysis, the jobs making them and the ones that failed there.
#[derive(Default)]
struct Reports {
    tables: HashMap<ReportId, (u64, Arc<Table>)>,
    wanted: BTreeSet<ReportId>,
    /// Those of `wanted` only a command waits for ([`Session::reports_ready`]): no longer wanted once it has them.
    once: BTreeSet<ReportId>,
    jobs: Slots<ReportId, Option<Arc<Table>>>,
    /// The analysis (its `id`) each job runs for.
    running: HashMap<ReportId, u64>,
    failed: HashSet<(ReportId, u64)>,
    /// The reports a job found nothing to make for (the registry does not have them): not asked again for that analysis.
    absent: HashSet<(ReportId, u64)>,
    outdated: OutdatedBlocks,
}

/// Which report blocks were out of date ([`Session::outdated_blocks`]).
#[derive(Default)]
struct OutdatedBlocks {
    /// The analysis (its `id`) the states are of, or are being made for.
    of: u64,
    states: Vec<(ReportBlock, Option<bool>)>,
    jobs: Slots<(), Vec<(ReportBlock, Option<bool>)>>,
}

/// The report blocks to generate again after a batch ([`Session::regenerate_after_batch`]).
#[derive(Default)]
struct BatchEnd {
    /// The history state the last batch left; none: nothing waits.
    state: Option<u64>,
    /// The job generating them, by that state: the ops that make the pages and why blocks were left out.
    jobs: Slots<u64, (Vec<Op>, openecraft_core::report_blocks::Regenerated)>,
}

/// Stops the build of the analysis at its next step (a panic that is not one: it carries no message).
struct Stopped;

/// The cache of a 3D routing searched in the background, once it is done (an error if
/// the search failed).
type Routed = Arc<Mutex<Option<Result<QueryDb, ()>>>>;

/// Where a build in the background starts.
const STARTED: Progress = Progress { step: Step::Netlists, done: 0, total: 0 };

/// Milliseconds between two writes of the open cache of a project folder after commits.
const CACHE_EVERY: u64 = 60_000;

/// A finished analysis with its queries, and what the checks read besides the project
/// (`results::around`; none when it changed meanwhile).
type Analysed = (Analysis, QueryDb, Option<String>, Option<AfterOpen>);

impl KeptResults {
    /// Writes the results of the analysis in `cache` and of its checks, when they are not those kept.
    fn write(self, cache: &mut QueryDb) {
        if let Some(write) = self.adopted.keep(cache, self.scanned) {
            cache::submit_to(self.writer.as_ref(), write);
        }
    }
}

struct Built {
    progress: Progress,
    result: Option<Result<Analysed, ()>>,
}

/// The split project of `index` as its files hold it now, with what they are.
fn open_split(index: &std::path::Path) -> Result<(Project, Tracked), String> {
    openecraft_core::store::FolderStore::read(index).map(|(files, tracked)| (files.project, tracked))
}

/// For a split project: its files as they are now. (A project folder keeps what it
/// read itself, `ProjectFolder`.)
fn track(file_name: Option<&str>) -> Option<Tracked> {
    let index = std::path::Path::new(file_name.filter(|f| openecraft_core::store::is_split_index(std::path::Path::new(f)))?);
    // The project was not read from the folder just now (it is restored, or came
    // from elsewhere): nothing is known of the files, so a save replaces none that
    // differs from the project. The app puts the stamps of the last run in place.
    Some(Tracked::unknown(index))
}

/// For a project folder or split project: its new objects get ids of this computer's
/// client number, apart from those of other copies of the folder.
/// `fs`: the file system of the folder, none for the computer's disk.
fn work(prj: &mut Project, file_name: Option<&str>, fs: Option<&Fs>) -> Option<(String, bool)> {
    let path = std::path::Path::new(file_name?);
    let key = match fs {
        Some(fs) => layout::working_key_in(fs, path),
        None => layout::working_key(path),
    }?;
    let registered = prj.work_here(&key);
    Some((key, registered))
}

/// For a project folder: replays the lines of its journal that its files lack over `prj`,
/// the project of the files (plan 3.26 PR 3), but those of a program that has the folder
/// open now ([`journal::is_live`]), which folds them itself. Gives the project of the files (normalised)
/// when the replay changed `prj`, and what it did; none when the journal holds nothing of
/// other sessions. A journal that cannot be read is left for the writer, which refuses it too.
fn replay_journal(fs: &Fs, file_name: Option<&str>, prj: &mut Project) -> Option<(Option<Project>, replay::Replayed)> {
    let manifest = std::path::Path::new(file_name?);
    let dir = manifest.parent().filter(|_| layout::is_manifest(manifest) && fs.is_file(manifest))?;
    let mut pending = replay::pending(&**fs, dir).ok()?;
    if pending.is_empty() {
        // Segments a fold held already, left by a program ended before it dropped them.
        return (!pending.segments().is_empty() || pending.has_live()).then(|| (None, pending.replay(prj, false)));
    }
    // The hash check: files changed since the last fold (a pull, another program) make it a replay over foreign changes.
    let foreign = changed_elsewhere(fs, manifest);
    prj.normalize();
    if foreign {
        pending.judge(prj, &|before, after, line| gate(&Default::default(), before, after, line));
    }
    let base = prj.clone();
    let replayed = pending.replay(prj, foreign);
    if !replayed.report.other.is_empty() {
        log::warn!("the operation journal of {} creates objects under ids the files have for others or elsewhere: {:?}", dir.display(), replayed.report.other);
    }
    Some((replayed.report.changed().then_some(base), replayed))
}

/// Whether another program changed files of the folder of `manifest` since the last fold, or that is not known.
fn changed_elsewhere(fs: &Fs, manifest: &std::path::Path) -> bool {
    ProjectFolderStore::open_in(fs, manifest).ok().and_then(|store| store.changed_since_fold()).is_none_or(|changed| !changed.is_empty())
}

/// Why `rights` do not allow the step from `before` to `after`, made by `command`.
fn rights_refuse(rights: &openecraft_core::collab::Rights, before: &Project, after: &Project, command: &str) -> Option<String> {
    openecraft_api::builtin::right(command).and_then(|r| rights.function(r).err()).or_else(|| rights.refused(before, after))
}

/// Why the step of `line`, made again on files another program changed, may not go in for a user with `rights`.
fn gate(rights: &openecraft_core::collab::Rights, before: &Project, after: &mut Project, line: &openecraft_core::engine::journal::Line) -> Option<String> {
    openecraft_core::signoff::gate(before, after, line, &|before, after, command| rights_refuse(rights, before, after, command))
}

impl Session {
    /// Opens `prj` (normalised) on its first schematic page; it counts as saved. Its
    /// analysis is built in the background like that of a project opened later (the
    /// project at the start of the app, restored from the last session). The normalisation
    /// and the working copy are written before the history starts: no step undoes them.
    pub fn new(mut prj: Project, file_name: Option<String>) -> Session {
        prj.normalize();
        openecraft_core::line::migrate(&mut prj);
        let tracked = track(file_name.as_deref());
        let working = work(&mut prj, file_name.as_deref(), None);
        let mut copies = CopyNotice::default();
        copies.check(file_name.as_deref().map(std::path::Path::new));
        let mut history = History::new(&prj);
        history.origin = openecraft_core::engine::Origin::Editor;
        history.limit_by(openecraft_core::settings::undo_steps);
        let saved = Some(history.state());
        let page = first_schematic(&prj);
        let told = Told::at(&history);
        Session {
            shown_pages: Default::default(),
            shown_also: Vec::new(),
            prj: Prj::new(prj, 0),
            page,
            history,
            page_ids: Default::default(),
            analysis: Analysis::default(),
            cache: QueryDb::default(),
            analysis_rev: 0,
            cache_rev: None,
            stale: false,
            analysis_lang: openecraft_i18n::lang(),
            index: Index::default(),
            index_db: Default::default(),
            index_rev: 0,
            block_values: Default::default(),
            block_values_gen: Default::default(),
            read_only: Default::default(),
            views: Default::default(),
            told,
            telling: Slots::default(),
            openings: 0,
            answers: Vec::new(),
            index_writes: None,
            committed_writes: 0,
            ids_synced_rev: None,
            ids_synced_from: 0,
            id_use: None,
            boxless_rev: None,
            saved,
            file_name,
            tracked,
            seen_file: None,
            working,
            copies,
            stored: None,
            fs: None,
            unconfirmed: None,
            lost: false,
            drawings: None,
            drawings_changed: Vec::new(),
            drawings_dropped: (0, 0),
            stored_at: None,
            folded_rev: None,
            journal: None,
            journal_unopened: None,
            journal_told: false,
            journal_told_kept: false,
            journaled: 0,
            replayed: Vec::new(),
            folded_line: 0,
            confirmed: BTreeSet::new(),
            discarded: false,
            replay_conflicts: Vec::new(),
            replay_list: next_list(),
            replay_notes: Vec::new(),
            unfolded_since: None,
            last_edit: 0,
            fold_times: FoldTimes::default(),
            fold_retry: None,
            fold_reason: String::new(),
            host: None,
            to_guests: telling::Telling::default(),
            requests: Vec::new(),
            folds_asked: Vec::new(),
            own_lines: std::collections::VecDeque::new(),
            guest: None,
            stay: None,
            approvals_before: None,
            unhosted: None,
            taking: None,
            retake_at: None,
            wake: Arc::default(),
            focused: false,
            clock: Arc::new(openecraft_core::uuid::now_ms),
            store_writes: 0,
            bound_writes: None,
            raise: Raise::default(),
            arrivals_due: None,
            stored_checked: false,
            shown_number: next_shown(),
            save_error: None,
            fold_error: None,
            folding: None,
            save_due: false,
            saved_beside: None,
            save_refused: None,
            save_tries: 0,
            save_as_due: None,
            saved_as: None,
            saved_as_kept: 0,
            saved_note: None,
            file_changed: false,
            naming: None,
            save_as_patience: None,
            serving: false,
            lease: None,
            lease_folded: 0,
            held: std::sync::Weak::new(),
            share: None,
            foreign: None,
            merging: None,
            known: Vec::new(),
            unreadable: false,
            met: 0,
            reading: None,
            lined: false,
            kept: None,
            leased: None,
            settling: None,
            cache_written: None,
            cache_due: None,
            results: Default::default(),
            cache_writer: None,
            writer: editor_writer(),
            replaced: true,
            opening: None,
            waiting: None,
            shown: false,
            threaded: analysis::threads() >= 2,
            runner: None,
            checking: Slots::default(),
            checks_waiting: None,
            checks_owed: false,
            rebuilding: Slots::default(),
            rebuilding_for: None,
            kept_routing: None,
            shown_shape: None,
            build_here: false,
            reports: Mutex::default(),
            making: tables::Making::default(),
            awaiting: None,
            found: None,
            searched: false,
            routing: None,
            route_here: false,
            elsewhere: false,
            asked: None,
            checks_elsewhere: false,
            checks_offered: false,
            checks_refused: false,
            prevent_checks: Vec::new(),
            removal_checks: Vec::new(),
            checks_wanted: None,
            checks_asked: None,
            checks_cancelled: None,
            checks_replaced: false,
            issues_of: None,
            keys_followed: None,
            batch_end: BatchEnd::default(),
            pages_refused: HashMap::new(),
            parts_index: None,
            parts_narrowing: None,
            structure_kept: Vec::new(),
            refused: Vec::new(),
            on_branch: None,
            rights: Default::default(),
            probe: Default::default(),
            library_watch: Default::default(),
        }
    }

    /// Replaces the project; the replacement counts as saved. Its history starts
    /// anew: undo must not bring back the project before (whose changes may have been
    /// discarded) under the file name of this one.
    /// `tracked`: the files of a split project as it was read (none: they are looked
    /// at now). As in [`Session::new`], the normalisation and the working copy are written
    /// before the history starts again.
    pub fn replace(&mut self, prj: Project, file_name: Option<String>, tracked: Option<Tracked>) {
        self.replace_in(None, prj, file_name, tracked);
    }

    /// [`Session::replace`] with a project file on the file system `fs` (none: the computer's
    /// disk): a project folder there is saved per operation on it ([`Session::attach_store`]).
    /// A file system of its own (the browser's private one) has no record of the computer's
    /// folders, so its folder is never told as a copy. The project before is folded into its
    /// folder first. A project folder replays the transactions of its journal that its files
    /// lack ([`replay`]): the next fold writes them.
    pub fn replace_in(&mut self, fs: Option<Fs>, mut prj: Project, file_name: Option<String>, tracked: Option<Tracked>) {
        // Another project opened over a branch: the branch keeps its last steps, the project waited in its folder.
        self.close_branch();
        self.on_branch = None;
        // What the folder of the project before lacks goes there first, with the last steps of its
        // guests. The same folder opened again is read once more: it was read beside the window,
        // while this session still took steps of other programs and folded them.
        self.leave_host();
        (self.stay, self.approvals_before) = (None, None);
        let here = |fs: &Option<Fs>| fs.as_ref().map(|fs| fs.id());
        let same = file_name.is_some() && here(&self.fs) == here(&fs) && self.stored_at.as_deref() == file_name.as_deref().map(std::path::Path::new);
        self.leave_folder();
        // Ended, so that lines no fold could take are replayed below.
        self.journal = None;
        if same {
            if let Some(loaded) = self.stored_at.as_deref().and_then(|m| self.folder(m).and_then(|f| f.load()).ok()) {
                prj = loaded.project;
            }
        }
        self.hand_over_results();
        let replayed = replay_journal(&fs.clone().unwrap_or_else(openecraft_core::fsys::native), file_name.as_deref(), &mut prj);
        prj.normalize();
        openecraft_core::line::migrate(&mut prj);
        self.fs = fs;
        let read = tracked.filter(|t| file_name.as_deref().is_some_and(|f| openecraft_core::store::is_split_index(std::path::Path::new(f)) && t.is_for(std::path::Path::new(f))));
        self.tracked = read.or_else(|| track(file_name.as_deref()));
        self.seen_file = None;
        self.working = work(&mut prj, file_name.as_deref(), self.fs.as_ref());
        // A write: the new project has a generation of its own, and the views that kept a copy drop it.
        self.prj = Prj::new(prj, self.prj.writes + 1);
        self.copies.check(file_name.as_deref().filter(|_| self.fs.is_none()).map(std::path::Path::new));
        self.file_name = file_name;
        self.shown_number = next_shown();
        // Another project: a writer of its own (the lines of the one before are written as it goes).
        let mut writer = editor_writer();
        if self.fs.is_some() {
            // Nothing may wait in the browser (`thread::sleep` panics there): a lock held is tried
            // again at the next fold.
            writer.wait = std::time::Duration::ZERO;
        }
        self.writer.replace(writer);
        // Agreed for the project before.
        self.raise = Raise::default();
        self.cache.forget_last_tables();
        // A new project: no drawings of a folder before.
        self.attach(None, None, Vec::new());
        self.page = first_schematic(&self.prj);
        // A new revision, so that the analysis and the index are built again.
        self.restart_history("replace_project");
        self.resume_history();
        // The folder holds the replacement: no line of the journal.
        self.journaled = self.history.log().entries().last().map_or(0, |e| e.seq);
        self.committed_writes = self.prj.writes();
        self.mark_saved();
        self.replay_conflicts.clear();
        self.known.clear();
        self.replay_list = next_list();
        if let Some((base, replayed)) = replayed.filter(|_| self.stored.is_some()) {
            // The files lack the replayed changes: the next fold writes them and drops the segments.
            if let Some(base) = base {
                self.stored = Some(Arc::new(base));
            }
            self.unfolded_since = Some(0);
            self.last_edit = 0;
            self.replay_notes.extend(replayed.notes());
            self.replay_conflicts = replayed.report.conflicts;
            // Beside those of a host on a share it took over ([`Session::replay_taken_over`]).
            self.replayed.retain(|name| !replayed.segments.contains(name));
            self.replayed.extend(replayed.segments);
        }
        self.read_undecided();
        self.hold_for_open_merge();
        self.replaced = true;
        self.cache_rev = None;
        self.results = Default::default();
        self.opening = None;
        self.cancel_checking();
        self.checks_wanted = None;
        self.checks_asked = None;
        self.checks_cancelled = None;
        self.checks_replaced = true;
        // A refusal of the worker was of the project before.
        self.checks_refused = false;
        self.checks_elsewhere = self.checks_offered;
        self.rebuilding.cancel(&());
        self.rebuilding_for = None;
        self.build_here = false;
        self.reports = Mutex::default();
        self.making.cancel();
        self.batch_end = BatchEnd::default();
        self.pages_refused.clear();
        self.waiting = None;
        self.awaiting = None;
        self.found = None;
        self.searched = false;
        self.routing = None;
        self.asked = None;
        self.probe = Default::default();
    }

    /// Starts the history over with the project as it is (it was opened). An opened project is no change of it: the
    /// plugins are told of what changes from here.
    pub fn restart_history(&mut self, command: &str) {
        self.history.replace(&self.prj, command);
        self.writer.log_restarted();
        self.told = Told::at(&self.history);
        self.openings += 1;
        self.answers.clear();
    }

    /// The undo steps of this client in earlier sessions of its project folder, from the history and
    /// the journal there (roadmap 3.15, D-R4): undo goes on across a reopen or a takeover.
    fn resume_history(&mut self) {
        let Some(dir) = self.stored.as_ref().and(self.stored_at.as_deref()).and_then(std::path::Path::parent) else { return };
        let past = openecraft_core::store::journal_history::past(&*self.file_system(), dir, self.prj.client, self.history.client);
        self.history.resume(past);
        self.history.set_cleaned(openecraft_core::store::journal_history::cleaned(&*self.file_system(), dir, self.prj.client));
    }

    /// The 3D routing of the project as it is now is searched elsewhere (the worker
    /// of a web page, where the session has no threads and a search would stop the
    /// page): the analysis is not built until [`Session::routing_found`], and the
    /// project counts as being opened meanwhile ([`Session::opening`]).
    pub fn await_routing(&mut self) {
        self.awaiting = Some(self.prj.generation());
        self.replaced = true;
        self.opening = None;
        self.waiting = None;
    }

    /// The search of [`Session::await_routing`] ended: with the routing it found
    /// ([`QueryDb::routing_searched`]), which the analysis takes, or with none, and the
    /// analysis searches it here.
    /// It is taken only if the project is still as it was, also by an edit not committed yet (a
    /// drag in the panel layout), and for a search asked for after an edit
    /// ([`Session::routing_asked`]) the language too: the next analysis builds with it;
    /// otherwise [`Session::routes_here`] or [`Session::routing_wanted`] asks for the project as
    /// it is now. An edit between this call and that analysis drops it as well.
    pub fn routing_found(&mut self, searched: Option<&str>) {
        let now = self.prj.generation();
        let Some(of) = self.awaiting.take() else {
            if self.asked.take() == Some((now, openecraft_i18n::lang())) {
                self.found = searched.map(|s| (now, s.to_string()));
                // Without one (the search failed) the next analysis searches here, where a failure shows.
                self.route_here = searched.is_none();
                self.invalidate();
            }
            return;
        };
        if searched.is_some() && of != now {
            return;
        }
        self.searched = true;
        self.found = searched.map(|s| (now, s.to_string()));
    }

    /// Hands the routing found elsewhere to the queries for the analysis built now, if the project is still the one it was
    /// searched for: they compare only the wiring, and would keep it as the routing of the project as it is now.
    fn take_found(&mut self) {
        let Some((of, searched)) = self.found.take() else { return };
        if of == self.prj.generation() {
            // One that cannot be read is searched here.
            let _ = self.cache.adopt_routing(&searched);
            // That of a project just opened is taken without it.
            self.route_here |= !self.replaced;
        }
    }

    /// Without threads, the front end searches the 3D routing after an edit or a
    /// change of the language elsewhere (the worker of a web page), where a search
    /// would stop the window: the analysis is built without it, keeping what still
    /// fits of the routing before, until the routing asked for
    /// ([`Session::routing_wanted`]) is found.
    pub fn search_routing_elsewhere(&mut self, on: bool) {
        self.elsewhere = on;
        if !on && self.asked.take().is_some() {
            self.route_here = true;
            self.invalidate();
        }
    }

    /// The analysis has a routing standing in for one not searched yet
    /// ([`Analysis::routes_pending`]) and the front end searches routings elsewhere:
    /// it is to search the routing of the project as it is now, then call
    /// [`Session::routing_asked`] and, once it is found, [`Session::routing_found`].
    /// Not during an edit: its next step would make the routing useless. Nor while the next analysis
    /// takes the one found, or searches here.
    pub fn routing_wanted(&self) -> bool {
        let under_way = self.asked.is_some() || self.awaiting.is_some() || self.opening.is_some() || self.found.is_some() || self.route_here;
        self.elsewhere && !under_way && self.analysis.routes_pending && !self.has_open_ops()
    }

    /// The routing of the project as it is now is being searched elsewhere.
    pub fn routing_asked(&mut self) {
        self.asked = Some((self.prj.generation(), openecraft_i18n::lang()));
    }

    /// The analysis waits for a routing searched elsewhere.
    pub fn awaits_routing(&self) -> bool {
        self.awaiting.is_some()
    }

    /// The next `refresh` would build the analysis of the project just opened here,
    /// without threads, searching its 3D routing (a project with a panel layout),
    /// which stops the window for seconds: a front end with a worker has the routing
    /// searched there instead ([`Session::await_routing`]).
    pub fn routes_here(&self) -> bool {
        !self.threaded
            && self.replaced
            && self.awaiting.is_none()
            && !self.searched
            && self.opening.is_none()
            && !self.prj.layout.enclosures.is_empty()
            && self.analysis_outdated(openecraft_i18n::lang())
    }

    /// Puts the files of the split project in place as an earlier run of the app
    /// read them (stored with the project that is restored at the start).
    pub fn restore_tracked(&mut self, tracked: Option<Tracked>) {
        let index = self.file_name.as_deref().filter(|f| openecraft_core::store::is_split_index(std::path::Path::new(f))).map(std::path::Path::new);
        if let Some(tracked) = tracked.filter(|t| index.is_some_and(|index| t.is_for(index))) {
            self.tracked = Some(tracked);
        }
    }

    /// Changes the project by `f` as a change the user did not make (the server of a shared project refused
    /// edits, or gave the id counter): into the project and its undo and redo steps (`History::rebase`,
    /// logged as one `Op::Rebase`), the route the server's newer states take. It is no undo step of its
    /// own, so undo never brings back an edit the server refused. An edit still open stays open.
    pub fn sync(&mut self, f: impl Fn(&Project) -> Project) {
        self.rebase(f);
        self.clamp_page();
    }

    /// [`Session::sync`] for changes of others, `now` for the project and `then` for the states of the undo and redo
    /// steps: the undo of a step is refused where they overwrote it, naming whom `others` tells (roadmap 2.40).
    pub fn sync_others(&mut self, now: impl Fn(&Project) -> Project, then: impl Fn(&Project) -> Project, others: Others) {
        self.rebase_over(&now, &then, Some(others));
        self.clamp_page();
    }

    /// Changes the project and its undo and redo steps by `f` (`History::rebase`). An edit still open
    /// is made again of the typed ops between the new committed project and the project, so that it
    /// fits the committed project it is committed onto.
    fn rebase(&mut self, f: impl Fn(&Project) -> Project) {
        self.rebase_over(&f, &f, None);
    }

    fn rebase_over(&mut self, now: &dyn Fn(&Project) -> Project, then: &dyn Fn(&Project) -> Project, others: Option<Others>) {
        self.prj.changed();
        self.history.rebase_over(&mut self.prj.project, now, then, others);
        if !self.prj.open.is_empty() {
            self.prj.open = openecraft_core::engine::diff(self.history.committed(), &self.prj).into_iter().map(Op::Typed).collect();
        }
    }

    /// The project was just read from, or saved to, its folder (`.oecproj`): from now on
    /// every committed change is written to it ([`Session::commit`]). Without a folder
    /// the project is saved only by Save.
    /// The journal of the folder starts a new editing session; what the folder before lacked
    /// is not written to it (fold first, as Save and [`Session::replace`] do).
    pub fn attach_store(&mut self) {
        // A branch saved as a project of its own is that project from now on; the branch keeps its steps too.
        self.keep_discarded();
        self.close_branch();
        self.on_branch = None;
        let from = self.drawings.take();
        let away = self.stored.is_none();
        self.attach(from, None, Vec::new());
        self.known.clear();
        if let Err(e) = self.keep_undecided() {
            self.replay_notes.push(e);
        }
        if away {
            self.replay_left();
        }
    }

    /// [`Session::attach_store`]; `from`: the folder the project was saved to before (none for a
    /// new project), whose drawings its undo steps may hold; `written`: the project the folder holds,
    /// if that is not the one of now; `resend`: the steps it lacks then, for a program that hosts it.
    fn attach(&mut self, from: Option<Arc<layout::FolderGraphics>>, written: Option<Project>, resend: Vec<(u64, openecraft_core::engine::Txn)>) {
        self.finish_fold();
        // Saved to another place meanwhile.
        self.leave_naming();
        let fs = self.file_system();
        let folder = self.file_name.as_deref().map(std::path::Path::new).filter(|f| layout::is_manifest(f) && fs.is_file(f)).map(std::path::Path::to_path_buf);
        self.drawings = self.folder_drawings(folder.as_deref());
        // The folder holds the project as it is now, without the last steps of the guests
        // of the host before: the next fold writes them.
        let mut base = folder.as_ref().map(|_| written.unwrap_or_else(|| self.prj.project.clone()));
        let rev = self.history.rev;
        self.leave_host();
        if let (Some(base), Some((_, true))) = (&mut base, &self.working) {
            // The client number registered on opening is not in the folder yet.
            base.clients.0.retain(|c| c.number != base.client);
        }
        self.stored = base.map(Arc::new);
        // After the host folded the last steps into the folder before, with its drawings.
        self.take_drawings(from.as_ref());
        if folder.is_none() {
            // Saved elsewhere (a download in the browser): the folder takes no more steps.
            self.fs = None;
        }
        self.attach_journal(folder, resend);
        if self.stored.is_some() && self.history.rev != rev {
            self.unfolded_since = Some(0);
        }
    }

    /// The drawings of the folder of `manifest` on the session's file system. On one of its own
    /// (the browser's) the pages shown load between frames, never in the frame that draws them
    /// ([`Session::drawings_wanted`], plan 3.27 PR 12).
    fn folder_drawings(&self, manifest: Option<&std::path::Path>) -> Option<Arc<layout::FolderGraphics>> {
        let drawings = manifest.and_then(|f| self.folder(f).ok()).map(|f| f.graphics());
        if let Some(drawings) = &drawings {
            drawings.defer_loads(self.fs.is_some());
        }
        drawings
    }

    /// Drawings of pages shown wait for their load ([`Session::refresh`] loads them): the
    /// front end draws again.
    pub fn drawings_wanted(&self) -> bool {
        openecraft_core::model::page_graphics::loads_requested()
    }

    /// The folder is not written (another tab of the browser edits it): the project is shown
    /// and its changes stay unsaved. Call it before any edit: what waits for a fold is dropped.
    pub fn detach_store(&mut self) {
        self.finish_fold();
        self.stored = None;
        self.attach_journal(None, Vec::new());
    }

    /// The file system of the project file: the one given to [`Session::replace_in`], else the
    /// computer's disk.
    pub fn file_system(&self) -> Fs {
        self.fs.clone().unwrap_or_else(openecraft_core::fsys::native)
    }

    /// The project file is on a file system of its own (the browser's private one), not on the
    /// computer's disk.
    pub fn on_own_file_system(&self) -> bool {
        self.fs.is_some()
    }

    /// Why the changes are not in the files of the folder, for as long as that lasts.
    pub fn not_saved(&self) -> Option<&str> {
        self.fold_retry.map(|_| self.fold_reason.as_str())
    }

    /// The folder could not be written: the last fold failed, or its file system lost a change.
    pub fn folder_failed(&self) -> bool {
        self.lost || self.fold_retry.is_some()
    }

    /// The file system of the folder lost a change (the worker of the browser): nothing is written there any more, and
    /// nothing is tried again.
    pub fn folder_lost(&self) -> bool {
        self.lost
    }

    /// The project folder of `manifest` on the file system of the project file. One of its own has
    /// no daily backup, which nobody could reach there, and no open cache until the times of its
    /// files are checked in browsers (plan 3.30).
    fn folder(&self, manifest: &std::path::Path) -> Result<ProjectFolderStore, String> {
        folding::open_folder(&self.file_system(), manifest, self.fs.is_some())
    }

    /// What the journal of the folder has written, flushed and has on the disk for sure; none
    /// without one.
    pub fn journal_status(&self) -> Option<journal::Status> {
        self.journal.as_ref().map(Journal::status)
    }

    /// The folder of `manifest` (none: no folder) takes the committed changes from now on,
    /// through a journal of its own: written by a thread on the computer's disk, on this one on
    /// a file system of its own (the browser has no threads).
    fn attach_journal(&mut self, manifest: Option<std::path::PathBuf>, resend: Vec<(u64, openecraft_core::engine::Txn)>) {
        // The journal before writes what waits before the new one counts on.
        self.leave_host();
        // Saved to the same folder it stays in it.
        let dir = manifest.as_deref().and_then(std::path::Path::parent);
        self.stay.take_if(|stay| dir.is_none_or(|dir| !stay.is_in(dir)));
        self.approvals_before.take_if(|(of, _)| dir != Some(of.as_path()));
        (self.unhosted, self.retake_at) = (None, None);
        self.journal = None;
        self.journal_told = false;
        let open = if self.fs.is_some() { Journal::open_inline } else { Journal::open };
        let opened = manifest.as_deref().and_then(|m| m.parent()).map(|dir| open(self.file_system(), dir, self.prj.client));
        self.journal_opened(opened);
        if let Some(j) = &mut self.journal {
            j.set_author(&self.writer.author);
        }
        if self.stored_at != manifest {
            // The lease is of the folder before: this one is hosted under one of its own, or none.
            self.lease = None;
            self.lease_folded = 0;
        }
        // Another program hosts the folder: this session follows it instead of journaling beside it.
        // The programs of the computer join a folder on its disk, not one of the browser.
        if let Some(local::Found::Joined(joined)) = manifest.as_deref().filter(|_| self.fs.is_none()).map(|m| self.host_or_join(m, resend, local::ANNOUNCE_TRIES)) {
            self.guest = Some(*joined);
            self.journal = None;
        }
        self.arrivals_due = manifest.as_deref().and_then(|m| m.parent()).filter(|_| self.journal.is_some()).map(Into::into);
        self.stored_at = manifest;
        self.journaled = self.history.log().entries().last().map_or(0, |e| e.seq);
        self.folded_rev = None;
        self.stored_checked = false;
        self.fold_retry = None;
        self.unfolded_since = None;
        self.leave_reading();
        (self.foreign, self.merging) = (None, None);
        (self.lined, self.kept, self.settling) = (false, None, None);
        self.replayed.clear();
        self.folded_line = 0;
        self.confirmed.clear();
        self.discarded = false;
        // A save beside the window was of the folder before.
        (self.save_due, self.saved_beside, self.save_refused) = (false, None, None);
        self.fold_error = None;
        self.own_lines.clear();
        self.replay_taken_over();
        self.unconfirmed = None;
        self.lost = false;
        self.settle_cache();
        self.raise = Raise { agreed: self.raise.agreed, ..Raise::default() };
    }

    /// The format the project's file or folder has on the disk when saving raises it to the newest
    /// file format, which the user has not agreed to yet ([`openecraft_core::store::raised_from`]).
    pub fn raised_from(&self) -> Option<openecraft_core::model::FileFormat> {
        let path = self.file_name.as_deref().filter(|_| !self.raise.agreed)?;
        openecraft_core::store::raised_from(&*self.file_system(), std::path::Path::new(path), &self.prj)
    }

    /// The user agreed to the newest file format, or the file is one this session wrote first.
    pub fn agree_raise(&mut self) {
        self.raise = Raise { agreed: true, ..Raise::default() };
    }

    /// The user agreed to the newest file format ([`Session::agree_raise`]).
    pub fn raise_agreed(&self) -> bool {
        self.raise.agreed
    }

    /// Whether the folder waits for an answer about the newest file format, once for each time
    /// the project comes to need it and each Save.
    pub fn take_raise(&mut self) -> bool {
        std::mem::take(&mut self.raise.ask)
    }

    /// Whether the fold waits: it would raise the folder to the newest file format without the
    /// user's consent. The changes stay unsaved meanwhile.
    fn hold_raise(&mut self) -> bool {
        if self.raise.agreed {
            return false;
        }
        let from = self.stored_at.as_deref().and_then(|m| openecraft_core::store::raised_from(&*self.file_system(), m, self.history.committed()));
        if from.is_none() {
            self.raise = Raise::default();
            return false;
        }
        self.raise.held = true;
        if !std::mem::replace(&mut self.raise.told, true) {
            self.raise.ask = true;
        }
        true
    }

    /// The drawings of the pages after the project was read from or saved to its file (plan 3.27,
    /// PR 9): saved into a folder from another (Save as), those on disk are read from the new
    /// folder's files from now on (`FolderGraphics::adopt`) and those held in memory that its files
    /// hold go on disk; saved as a file that holds them all (`.oec`, `.oecp`), those on disk are
    /// loaded, so that the folder they came from may go. Detached from its file, or with a folder
    /// that cannot be opened, they stay as they are: nothing was saved elsewhere.
    fn take_drawings(&mut self, from: Option<&Arc<layout::FolderGraphics>>) {
        match self.drawings.clone() {
            Some(folder) => {
                let adopted = folder.adopt(&self.prj, from);
                self.bind_drawings(&folder);
                self.note_unread(adopted.failed);
            }
            None if self.file_name.as_deref().is_some_and(|f| !layout::is_manifest(std::path::Path::new(f))) => {
                let held = layout::hold_drawings(&self.prj, from);
                self.note_unread(held.failed);
            }
            None => {}
        }
    }

    /// Drawings of undo steps the folder saved to before could not give (Save as): it is still needed.
    fn note_unread(&mut self, failed: usize) {
        if failed > 0 {
            self.drawings_changed.push(openecraft_i18n::tr_fmt!("{} drawings kept for undo could not be read from the folder the project was saved to before: keep that folder", failed));
        }
    }

    /// Puts the drawings held in memory that the files of `folder` hold on disk, in the project,
    /// its history and the copy of the folder alike (so that their pages stay equal without
    /// loading); those of the pages shown last stay loaded.
    fn bind_drawings(&mut self, folder: &Arc<layout::FolderGraphics>) {
        self.bound_writes = Some(self.store_writes);
        let shown = self.shown_pages.clone();
        let current = self.prj.pages.get(self.page).map(|pg| pg.id);
        let also = self.shown_also.clone();
        let keep = move |page: u64| shown.holds(page) || current == Some(page) || also.contains(&page);
        let binder = folder.binder(&keep);
        self.prj.bind_graphics(&binder);
        self.history.bind_graphics(&binder);
        if let Some(stored) = self.stored.as_mut().and_then(Arc::get_mut) {
            stored.bind_graphics(&binder);
        }
    }

    /// Like [`Session::attach_store`] for a project restored with unsaved changes: `base`
    /// is the folder as it is on disk; the project and its unsaved state stay, so that the
    /// next commit writes the recovered changes.
    pub fn attach_store_to(&mut self, base: Project) {
        self.finish_fold();
        self.leave_host();
        self.drawings = self.folder_drawings(self.file_name.as_deref().map(std::path::Path::new));
        if let Some(drawings) = &self.drawings {
            drawings.share_ids(&self.prj);
        }
        self.stored = Some(Arc::new(base));
        let folder = self.file_name.as_deref().map(std::path::PathBuf::from).filter(|f| layout::is_manifest(f));
        self.attach_journal(folder, Vec::new());
        self.hold_for_open_merge();
    }

    /// The project was attached to its file anew: the commits of another folder before
    /// (replaced, File › Save as) still reach its cache; those of the same folder, read or
    /// saved again, are in the cache that read or save writes.
    fn settle_cache(&mut self) {
        if self.cache_due.as_ref().is_some_and(|(of, _)| self.file_name.as_deref() != Some(of.as_str())) {
            self.hand_over_cache();
        }
        self.cache_written = None;
        self.cache_due = None;
    }

    /// Hands the write of the open cache of the folder (`store::cache`) to the writer of the
    /// process: the folder as the commits left it, never an edit not written
    /// (`ProjectFolder::refresh_cache`), at most once a minute ([`CACHE_EVERY`]; a clock set
    /// back since the last does not hold it back); a commit within the minute is written by
    /// a later one, when the project goes to another file or is closed
    /// ([`Session::close_cache`]), or at the close ([`Session::closing_cache_write`]).
    fn write_open_cache(&mut self, store: &ProjectFolderStore) {
        let now = openecraft_core::uuid::now_ms();
        let Some(file) = self.file_name.clone() else { return };
        self.cache_due = Some((file, store.cache_refresh()));
        if self.cache_written.is_some_and(|at| now.checked_sub(at).is_some_and(|since| since < CACHE_EVERY)) {
            return;
        }
        self.hand_over_cache();
        self.cache_written = Some(now);
    }

    /// The project is closed (its window, the session dropped): the write of the open cache
    /// its commits left due is handed to the writer, and that of the results cache.
    pub fn close_cache(&mut self) {
        self.finish_fold();
        self.hand_over_cache();
        self.hand_over_results();
    }

    /// Hands the write of the results of the project as its folder holds it to the writer.
    fn hand_over_results(&mut self) {
        if let Some(write) = self.results_write() {
            cache::submit_to(self.cache_writer.as_ref(), write);
        }
        self.results.rebuilt();
    }

    /// The write of the results of the edited project (roadmap 2.11), when its checks are done
    /// and its folder holds it: the next open then takes them. None after an open without an
    /// edit, which wrote its own.
    fn results_write(&self) -> Option<cache::Write> {
        let rev = self.history.rev;
        if !self.results.holds(rev) || self.cache_rev != Some(rev) || self.unfolded() || self.in_folder() != Some(self.history.state()) {
            return None;
        }
        let place = self.folder(self.stored_at.as_deref()?).ok()?.results()?;
        self.results.write(place, self.history.committed().clone(), self.cache.clone(), self.drawings.clone()?)
    }

    /// The project is the committed one: no edit is open.
    fn all_committed(&self) -> bool {
        self.prj.open.is_empty() && self.prj.writes() == self.committed_writes
    }

    /// Hands the write of the open cache a commit left due to the writer.
    fn hand_over_cache(&mut self) {
        if let Some(write) = self.cache_due.take().and_then(|(_, due)| due.write()) {
            cache::submit_to(self.cache_writer.as_ref(), write);
        }
    }

    /// The write of the open cache of the folder at the close of the project, when a commit
    /// wrote the folder since its cache was last handed over, and that of its results cache
    /// when the project was checked since an edit; none without a folder. Run it beside the window
    /// ([`cache::Write::run`]): it is the last, and stops the writes before it.
    pub fn closing_cache_write(&self) -> Option<cache::Write> {
        let open = self.cache_due.as_ref().and_then(|(_, due)| due.write());
        match (open, self.results_write()) {
            (Some(open), Some(results)) => Some(open.and(results)),
            (open, results) => open.or(results),
        }
    }

    /// The project is saved per operation: it has a folder.
    pub fn saves_per_operation(&self) -> bool {
        self.stored.is_some()
    }

    /// The error of the last write to the folder, once. The project stays unsaved.
    pub fn take_save_error(&mut self) -> Option<String> {
        self.save_error.take()
    }

    /// Hosts the folder under the lease `lease` of a share (ADR 0008; none: under the lock
    /// of the operating system): the folds renew it when its heartbeat is due and are staged
    /// in its fence; once another program took over, they write nothing more and fail with
    /// the reason ([`Session::take_save_error`]). A folder opened on a share is hosted so by
    /// itself ([`Session::set_share`]), with a heartbeat of its own.
    pub fn host_under_lease(&mut self, lease: Option<openecraft_core::store::lease::Held>) {
        self.lease = lease;
    }

    /// Hosts or joins the folders this session opens from now on as on a network share, with
    /// `options` (none: only a folder whose path says it lies on a share, with the times of a
    /// share): under the lease instead of the lock, the guests over the network
    /// (`openecraft_core::store::share`).
    pub fn set_share(&mut self, options: Option<openecraft_core::store::share::Options>) {
        self.share = options;
    }

    /// Whether another program took over the folder this session hosted under a lease.
    pub fn lease_lost(&self) -> bool {
        self.lease.as_ref().is_some_and(|lease| matches!(lease.check(), Err(openecraft_core::store::lease::LeaseError::Lost { .. })))
    }

    /// The last write to the folder is written, but its file system has not confirmed it on
    /// the disk yet (the worker of the browser's private file system): the project shows as not
    /// yet saved.
    pub fn awaiting_disk(&self) -> bool {
        self.unconfirmed.is_some()
    }

    /// The folder was written on its file system up to `mark` (`FileSystem::barrier`) apart from
    /// the session (a folder copied into the browser's private file system): the project counts
    /// as saved once the file system confirmed it ([`Session::poll_disk`]).
    pub fn await_disk(&mut self, mark: u64) {
        self.finish_fold();
        // The state the folder holds, not that of steps made since (they wait for a fold).
        if let (true, Some(state)) = (self.stored.is_some(), self.in_folder()) {
            // A write of the session after the mark (the links made on opening) is waited for too.
            let mark = self.unconfirmed.map_or(mark, |(_, written)| written.max(mark));
            self.unconfirmed = Some((state, mark));
            self.poll_disk();
        }
    }

    /// Takes what the file system confirmed since (never waits; every frame): the project is
    /// saved as of the write the disk now has; a write that never reaches the disk is a save
    /// error, and the project stays unsaved. Returns whether anything changed.
    pub fn poll_disk(&mut self) -> bool {
        let Some((state, mark)) = self.unconfirmed else { return false };
        match self.file_system().durable(mark) {
            Ok(false) => false,
            Ok(true) => {
                self.unconfirmed = None;
                self.mark_saved_at(state);
                true
            }
            Err(e) => {
                self.unconfirmed = None;
                // The folder lacks a write marked saved before it (a copy, a folder opened again): unsaved at any state.
                (self.saved, self.lined) = (None, false);
                self.lost = true;
                self.save_error = Some(openecraft_i18n::tr_fmt!("The project folder could not be written: {}", openecraft_i18n::io_error(&e)));
                true
            }
        }
    }

    /// Hands the committed transactions (an edit, undo or redo) to the journal and folds them
    /// into the files when it is time ([`FoldTimes`]).
    fn flush_store(&mut self) {
        self.note_steps();
        self.flush_branch();
        if self.stored.is_none() {
            // A project without a folder may be saved to its first one.
            self.take_folded();
            self.start_save_as();
            return self.take_named();
        }
        self.feed_journal();
        self.take_folded();
        self.start_save();
        self.start_save_as();
        self.take_named();
        // Files another program changed are read first, where the project may change ([`Session::serve_clients`]).
        if self.folding.is_none() && self.foreign.is_none() && self.unfolded() && self.fold_due((self.clock)()) && !self.folder_has_mark() {
            self.fold_beside();
        }
    }

    /// Folds the committed transactions when it is time, for a project whose window is not
    /// drawn (a drawn one commits: [`Session::commit`]).
    pub fn fold_when_due(&mut self) {
        self.flush_store();
    }

    /// Hands the entries of the history's log not handed yet to the journal: one line per
    /// transaction, an undo or redo with the command `undo` or `redo`.
    fn feed_journal(&mut self) {
        let entries = self.history.log().entries();
        let last = entries.last().map_or(0, |e| e.seq);
        // The log starts anew with a replacement.
        if last < self.journaled {
            self.journaled = 0;
        }
        let fresh: Vec<(u64, openecraft_core::engine::Txn)> = entries.iter().filter(|e| e.seq > self.journaled).map(|e| (e.seq, local::step_txn(e))).collect();
        if fresh.is_empty() {
            return;
        }
        // The log keeps few entries (twice the undo steps): those it dropped since the last time
        // have no line, so a fold keeps them at once.
        let dropped = fresh[0].0 > self.journaled + 1;
        self.journaled = last;
        self.record_steps(fresh, dropped);
    }

    /// Writes the steps `fresh` of the log into the journal, or sends them to the host this session
    /// follows; `dropped`: some before them have no line.
    fn record_steps(&mut self, fresh: Vec<(u64, openecraft_core::engine::Txn)>, dropped: bool) {
        // An undo may have taken back what needs the newest file format.
        self.raise.held = false;
        // The user went on with the project after all.
        self.discarded = false;
        // A session that follows a host sends them there: one journal per folder.
        if self.guest.is_some() {
            return self.send_to_host(&fresh);
        }
        if dropped {
            self.unfolded_since = Some(0);
        }
        let (mut recorded, mut refused) = (Vec::new(), false);
        let on_share = self.host.as_ref().is_some_and(openecraft_core::store::local::Host::on_share);
        if let Some(dir) = self.arrivals_due.take().filter(|_| self.journal.is_some()) {
            openecraft_core::store::journal_history::arrivals::note(&*self.file_system(), &dir);
        }
        if let Some(journal) = &mut self.journal {
            for (step, txn) in fresh {
                let txn = if on_share { local::named(txn) } else { txn };
                match journal.record(&txn) {
                    Ok(seq) => {
                        if on_share {
                            local::keep_own_line(&mut self.own_lines, seq, step, &txn);
                        }
                        recorded.push((seq, journal.told(txn)));
                    }
                    // A line the journal refuses (a number that is no finite number) is kept by a fold at once.
                    Err(_) => {
                        self.unfolded_since = Some(0);
                        refused = true;
                    }
                }
            }
        }
        self.publish(recorded, refused);
        let now = (self.clock)();
        self.unfolded_since.get_or_insert(now);
        self.last_edit = now;
        // A new transaction tries a failed fold again at once.
        if let Some((at, _)) = &mut self.fold_retry {
            *at = 0;
        }
    }

    /// Whether the folder lacks something of the project: changes not folded, or changes the
    /// journal does not have (a project restored with unsaved changes, a client number registered).
    /// Never while the session follows a host, which folds.
    fn unfolded(&self) -> bool {
        self.stored.is_some() && !self.files_held() && self.guest.is_none() && !self.lost && !self.raise.held && !self.discarded && self.files_lack()
    }

    /// The files of the folder lack something of the project, or the journal does.
    fn files_lack(&self) -> bool {
        self.in_folder() != Some(self.history.state()) || self.unfolded_since.is_some()
    }

    /// The history state the folder holds (or the file of the last Save), confirmed by its file system or not yet.
    pub fn in_folder(&self) -> Option<u64> {
        self.unconfirmed.map(|(at, _)| at).or(self.saved)
    }

    /// Whether a fold is due at `now`: after the idle time or the longest time of
    /// [`FoldTimes`], at once without a journal that writes (none, or one that cannot write
    /// its lines) or for changes the journal does not have, and when a failed fold is to be
    /// tried again. A clock set back never holds a fold up: a time still to come counts as over.
    fn fold_due(&self, now: u64) -> bool {
        if let Some((at, _)) = self.fold_retry {
            return now >= at || at > now.saturating_add(FOLD_RETRY_MAX_MS);
        }
        if self.journal.as_ref().is_none_or(Journal::is_read_only) {
            return true;
        }
        match self.unfolded_since {
            None => true,
            Some(_) if now < self.last_edit => true,
            Some(since) => now.saturating_sub(self.last_edit) >= ms(self.fold_times.idle) || now.saturating_sub(since) >= ms(self.fold_times.longest),
        }
    }

    /// How long until the next fold is due, for a front end that sleeps between events: none
    /// when the folder lacks nothing, or while a fold is written, which wakes the front end once it is over.
    /// A session that could neither host nor join its folder on a share tries again then too
    /// ([`Session::serve_clients`]).
    pub fn fold_due_in(&self) -> Option<std::time::Duration> {
        let now = (self.clock)();
        // The job of a retry wakes the front end. One that is due waits for the end of an edit or a Save: no frame after frame.
        let retry = self.unhosted.as_ref().filter(|_| self.taking.is_none()).map(|unhosted| unhosted.retry_at(now)).or(self.retake_at(now));
        let retry = retry.map(|at| if self.runner.is_some() { at.max(now + 100) } else { at });
        if self.folding.is_some() || !self.unfolded() {
            return retry.map(|at| std::time::Duration::from_millis(at.saturating_sub(now)));
        }
        if self.fold_due(now) {
            // Files another program changed are read once no edit is open: no frame after frame until then.
            return Some(std::time::Duration::from_millis(if self.foreign.is_some() { 100 } else { 0 }));
        }
        let at = match (self.fold_retry, self.unfolded_since) {
            (Some((at, _)), _) => at,
            (None, Some(since)) if self.journal.as_ref().is_some_and(|j| !j.is_read_only()) => self.last_edit.saturating_add(ms(self.fold_times.idle)).min(since.saturating_add(ms(self.fold_times.longest))),
            _ => now,
        };
        let at = retry.map_or(at, |retry| retry.min(at));
        Some(std::time::Duration::from_millis(at.saturating_sub(now)))
    }

    /// Folds the transactions of this session the files lack: when it closes, before its project
    /// is replaced, a question about unsaved changes or the state of the app is stored; returns whether the files got them. A project that only counts as unsaved is
    /// not written: the one the editor starts with is attached to the folder of the last session
    /// ([`Session::attach_store_to`]) before the stored copy takes its place.
    pub fn fold_committed(&mut self) -> bool {
        self.finish_fold();
        if self.stored.is_none() || self.lost {
            return false;
        }
        self.feed_journal();
        if self.files_held() || self.failed_just_now() {
            return false;
        }
        self.fold_left()
    }

    /// [`Session::fold_committed`] for the last time, also where it failed a moment ago.
    fn fold_left(&mut self) -> bool {
        self.finish_fold();
        if self.stored.is_none() || self.lost {
            return false;
        }
        self.feed_journal();
        if self.files_held() {
            return false;
        }
        // A host folds, not the session that follows it: one that lost the folder of a share follows the new one too.
        // Files of others that only a whole save found: the project counts as unsaved until it has them.
        let found = self.foreign.is_some() && self.in_folder().is_none();
        if self.unfolded_since.is_none() && !found || self.discarded || self.guest.is_some() {
            return false;
        }
        self.fold();
        self.settle_foreign();
        self.unfolded_since.is_none()
    }

    /// The user discards the changes the folder lacks (they wait for the newest file format, or
    /// a fold failed): nothing folds them, and closing or replacing the project takes their lines
    /// out of the journal, so that the next open does not replay them. Another edit or Save keeps them after all.
    /// Nothing for a session that follows a host: the host has its steps and writes them. On a branch: what could not
    /// be written is not tried again when it is left for what the user was asked about ([`Session::keep_discarded`]);
    /// an edit still open that is committed before that is another edit.
    pub fn discard_unfolded(&mut self) {
        self.finish_fold();
        self.discard_shown();
        if self.stored.is_some() && self.guest.is_none() {
            self.feed_journal();
            self.discarded = true;
        }
    }

    /// The project leaves its folder: folds what the folder lacks ([`Session::fold_committed`]),
    /// or drops it once discarded.
    fn leave_folder(&mut self) {
        self.wait_for_files();
        self.close_branch();
        if !self.finish_save_as() {
            self.leave_naming();
        }
        self.fold_left();
        // One decided before a fold that failed is asked again: the journal has the change.
        if let Err(e) = if self.unfolded_since.is_some() { self.keep_undecided() } else { self.settle_undecided() } {
            log::warn!("{e}");
        }
        self.leave_reading();
        if self.discarded {
            self.drop_discarded();
        }
    }

    /// Removes the lines not in the files from the journal: those of this session, and those of
    /// this client replayed on opening. The lines of other clients and the steps of other programs
    /// this host confirmed stay, and those of a fold that stopped half-way, which the next open finishes.
    fn drop_discarded(&mut self) {
        self.discarded = false;
        let Some(dir) = self.stored_at.as_deref().and_then(|m| m.parent()).map(std::path::Path::to_path_buf) else { return };
        let fs = self.file_system();
        if let Some(journal) = self.journal.take() {
            let (client, session) = (journal.client(), journal.session().to_string());
            // Writes what waits, before its segments go.
            drop(journal);
            let own = |name: &str| {
                let (other, number, _, named, _, _) = journal::segment_key(name);
                !other && number == client && named == session
            };
            journal::discard(&*fs, &dir, self.folded_line, own, |l| self.confirmed.contains(&l.seq));
        }
        replay::discard_replayed(&*fs, &dir, &std::mem::take(&mut self.replayed), self.prj.client, &self.confirmed);
        self.unfolded_since = None;
    }

    /// Folds what the folder lacks into its files now (Save), also changes that are no
    /// transaction of this session (a project restored with unsaved changes).
    pub fn fold_now(&mut self) {
        // Save asks again about the newest file format.
        (self.raise.held, self.raise.told) = (false, false);
        self.discarded = false;
        self.fold_rest();
        if self.foreign.is_some() && self.has_open_ops() {
            // Files of another program are only read in with nothing open, and a whole save over them
            // would count the changes made here as written: the open edit ends here.
            self.commit(true);
        }
        self.settle_foreign();
    }

    /// [`Session::fold_now`] without the user's Save: a fold that waits for the answer about the
    /// newest file format waits on, and nothing is asked again.
    fn fold_rest(&mut self) {
        self.finish_fold();
        if self.stored.is_none() {
            return;
        }
        self.feed_journal();
        if self.unfolded() {
            self.fold();
        }
    }

    /// Keeps this session from writing the files of its folder for as long as the hold lives, so that a job may
    /// rewrite them beside the window: what is committed meanwhile goes to the journal and reaches the files after
    /// it. The files hold the project as it is now. An error, holding nothing, when they cannot: no folder on this
    /// computer, a branch shown, another program that writes the folder, or changes that could not be saved.
    pub fn hold_files(&mut self) -> Result<FilesHold, String> {
        self.not_shown()?;
        self.not_moving()?;
        let right = openecraft_core::collab::ProjectRight::EditProject;
        if !self.rights.may(right) {
            return Err(openecraft_core::collab::refusal(openecraft_core::collab::Right::title(right)));
        }
        let Some(manifest) = self.stored_at.clone().filter(|_| self.stored.is_some() && self.fs.is_none()) else {
            return Err(openecraft_i18n::tr("Only a project saved in a project folder on this computer can be reorganised").into());
        };
        if self.files_held() {
            return Err(self.held_text().into());
        }
        if self.guest.is_some() || self.unhosted.is_some() {
            return Err(openecraft_i18n::tr("Another program has the project folder open and writes its files: reorganise it there").into());
        }
        self.commit(true);
        if self.failed_just_now() {
            self.save_error = None;
            return Err(self.fold_error.clone().unwrap_or_else(|| openecraft_i18n::tr("Save the open project first").into()));
        }
        self.fold_now();
        if self.dirty() || self.unfolded_since.is_some() || self.foreign.is_some() {
            return Err(self.why_unsaved());
        }
        let alive = Arc::new(());
        self.held = Arc::downgrade(&alive);
        // The first fold after it compares the files with what they are then.
        self.stored_checked = false;
        Ok(FilesHold { manifest, lease: self.lease.clone(), _alive: alive })
    }

    /// Why the files still lack changes after [`Session::fold_now`], also when that was told before.
    fn why_unsaved(&mut self) -> String {
        self.save_error.take().or_else(|| self.fold_error.clone()).unwrap_or_else(|| openecraft_i18n::tr("Save the open project first").into())
    }

    /// [`Session::hold_files`] for a job in which git merges into the files, also those of a split project. The session
    /// reads them again after it and makes the edits since on them; until then, and as long as the merge waits for the
    /// user ([`MergeHold::wait_until_gone`]), nothing of it is written. A second hold is given while it waits, to take the
    /// merge back.
    pub fn hold_for_merge(&mut self) -> Result<MergeHold, String> {
        self.not_shown()?;
        self.not_moving()?;
        let right = openecraft_core::collab::ProjectRight::EditProject;
        if !self.rights.may(right) {
            return Err(openecraft_core::collab::refusal(openecraft_core::collab::Right::title(right)));
        }
        if self.held.strong_count() > 0 {
            return Err(self.held_text().into());
        }
        if self.guest.is_some() || self.unhosted.is_some() {
            return Err(openecraft_i18n::tr("Another program has the project folder open and writes its files: pull there").into());
        }
        if !self.files_held() {
            self.commit(true);
            self.fold_settled();
            if self.file_name.is_none() || self.dirty() || self.unfolded_since.is_some() || self.foreign.is_some() {
                return Err(self.why_unsaved());
            }
            self.merging = Some(Merging { base: Arc::new(self.history.committed().clone()), switch: false, signals: Arc::default() });
        }
        let alive = Arc::new(());
        self.held = Arc::downgrade(&alive);
        let signals = self.merging.as_ref().map(|merging| merging.signals.clone()).unwrap_or_default();
        Ok(MergeHold { signals, _alive: alive })
    }

    /// A project opened while a merge of git waits in its folder: nothing is written into the files until it is finished
    /// or taken back, as when the session was there when it stopped ([`Session::hold_for_merge`]).
    fn hold_for_open_merge(&mut self) {
        if self.fs.is_some() || self.guest.is_some() || self.unhosted.is_some() {
            return;
        }
        // Only what the Git pane works on: a single file keeps no journal, and is saved as ever.
        let file = self.file_name.as_deref().map(std::path::Path::new).filter(|file| layout::is_manifest(file) || openecraft_core::store::is_split_index(file));
        let Some(head) = file.and_then(openecraft_core::store::merge_under_way) else { return };
        // Without what a journal replayed: the files lack that.
        let base = self.stored.clone().unwrap_or_else(|| Arc::new(self.history.committed().clone()));
        let signals = Signals { until: Mutex::new(Some(head)), ..Signals::default() };
        self.merging = Some(Merging { base, switch: false, signals: Arc::new(signals) });
        self.replay_notes.push(openecraft_i18n::tr("A merge of git waits in the folder of the project: finish it or take it back in the Git pane. Your changes are kept and written afterwards").into());
    }

    /// Whether a job writes the files of the folder ([`Session::hold_files`]), a merge of git waits in them, or they are
    /// of a branch this session does not show yet.
    pub fn files_held(&self) -> bool {
        self.held.strong_count() > 0 || self.has_switched() || self.merging.as_ref().is_some_and(|merging| merging.signals.until.lock().is_ok_and(|until| until.as_ref().is_some_and(|file| openecraft_core::fsys::native().exists(file))))
    }

    /// Why nothing is written while [`Session::files_held`].
    pub fn held_text(&self) -> &'static str {
        match &self.merging {
            Some(merging) if merging.switch => openecraft_i18n::tr("Git switches the branch: your changes are kept and made again on the project of the new branch"),
            Some(_) => openecraft_i18n::tr("Git merges into the files of the project: your changes are kept and written when the merge is finished or taken back"),
            None => openecraft_i18n::tr("The project folder is being reorganised: your changes are kept and written when that is done"),
        }
    }

    /// Once a merge has ended, the files are to be read again, with the changes made here since on them.
    fn take_merged(&mut self) {
        if self.merging.is_some() && !self.files_held() {
            self.foreign = self.merging.take().map(|merging| Foreign { held: merging.base, files: 0, unread: true, met: false });
        }
    }

    /// The session is about to give up its folder: the job that writes the files ends first. A merge that takes long is
    /// asked to stop; one that waits for the user stays as it is, and the journal keeps the changes for the next open.
    fn wait_for_files(&self) {
        let mut waited = std::time::Duration::ZERO;
        while self.held.strong_count() > 0 {
            if let Some(merging) = self.merging.as_ref().filter(|_| waited > MERGE_ENDS) {
                merging.signals.leaving.store(true, std::sync::atomic::Ordering::Release);
            }
            std::thread::sleep(JOB_ASKED);
            waited += JOB_ASKED;
        }
    }

    /// The times of the folds.
    pub fn set_fold_times(&mut self, times: FoldTimes) {
        self.fold_times = times;
    }

    /// Takes the time of the folds from `clock` (milliseconds) instead of the system's.
    pub fn set_clock(&mut self, clock: impl Fn() -> u64 + Send + Sync + 'static) {
        self.clock = Arc::new(clock);
    }

    /// Why the journal cannot write its lines or could not be opened, in the language of the moment: the
    /// folds keep the changes then, at every commit. None for a session that follows a host or writes nothing.
    pub fn journal_error(&self) -> Option<String> {
        match (&self.journal, &self.journal_unopened) {
            (Some(j), _) => j.error().map(|e| e.message()),
            (None, Some(e)) if self.stored.is_some() && self.guest.is_none() && self.unhosted.is_none() => Some(openecraft_i18n::tr_fmt!("The operation journal cannot be opened: {}", openecraft_i18n::io_error(e))),
            _ => None,
        }
    }

    /// Changes wait to be written to the files of the folder, and no fold is due: the newest file format waits for the user's
    /// answer, or a job or a merge of git holds the files.
    pub fn folds_wait(&self) -> bool {
        self.files_wait() && self.files_lack()
    }

    /// [`Session::folds_wait`], also without a change that waits.
    fn files_wait(&self) -> bool {
        self.stored.is_some() && self.guest.is_none() && !self.lost && (self.raise.held || self.files_held())
    }

    /// The journal cannot be written, and whether the files take the changes is not known yet: a fold is due or being
    /// written, or the files wait and lack nothing so far. What it means for the user depends on that.
    pub fn journal_in_doubt(&self) -> bool {
        !self.journal_told && self.journal_error().is_some() && !self.folder_failed() && (self.folding.is_some() || self.unfolded() || (self.files_wait() && !self.files_lack()))
    }

    /// [`Session::journal_error`] when it was not told since the journal last wrote: once per outage, and not while it is
    /// [in doubt](Session::journal_in_doubt); once more when the files, which took the changes, [wait](Session::folds_wait) now.
    pub fn take_journal_error(&mut self) -> Option<String> {
        if self.journal_in_doubt() {
            return None;
        }
        let error = self.journal_error();
        let waits = self.folds_wait();
        let told = self.journal_told && !(waits && self.journal_told_kept);
        if error.is_none() || !told {
            self.journal_told_kept = error.is_some() && !waits && !self.folder_failed();
        }
        self.journal_told = error.is_some();
        error.filter(|_| !told)
    }

    /// Keeps the journal opened, or why there is none.
    fn journal_opened(&mut self, opened: Option<std::io::Result<Journal>>) {
        (self.journal, self.journal_unopened) = match opened {
            Some(Ok(j)) => (Some(j), None),
            Some(Err(e)) => (None, Some(e)),
            None => (None, None),
        };
    }

    /// The changes of the journal replayed on opening that conflict with changes made to the
    /// files meanwhile: the project kept the files' values.
    pub fn replay_conflicts(&self) -> &[Conflict] {
        &self.replay_conflicts
    }

    /// A number that changes whenever [`Session::replay_conflicts`] is set or emptied; no two
    /// sessions of the program share one (the projects in windows of their own).
    pub fn replay_list(&self) -> u64 {
        self.replay_list
    }

    /// Takes the journal's values of the replay conflicts `picked` (indices of
    /// [`Session::replay_conflicts`]) as one undo step ([`crate::conflicts::take_ops`]); the
    /// other conflicts keep the files' values. The list is empty afterwards. An error, changing
    /// nothing and keeping the list, for an index that is not there or a conflict that no
    /// longer fits the project (it was edited since), and while a branch is shown: the conflicts
    /// are the project's and wait with it.
    pub fn take_replayed(&mut self, picked: &[usize]) -> Result<(), String> {
        self.not_shown()?;
        let ops = crate::conflicts::take_ops(&self.prj, &self.replay_conflicts, picked)?;
        let left = crate::conflicts::left_after(&self.prj, &self.replay_conflicts, picked);
        if !ops.is_empty() {
            self.edit_ops(openecraft_core::engine::Origin::Editor, "replay_conflicts", ops.into_iter().map(Op::Typed).collect()).map_err(|e| e.to_string())?;
        }
        self.replay_conflicts = left;
        self.replay_list = next_list();
        // With a change to write the file follows the fold that writes it.
        if picked.is_empty() {
            if let Err(e) = self.settle_undecided() {
                self.replay_notes.push(e);
            }
        }
        Ok(())
    }

    /// A fold failed with `error`: the next try waits longer every time.
    fn retry_fold(&mut self, error: String) {
        self.fold_error = Some(error.clone());
        let (at, failed) = self.fold_retry.unwrap_or((0, 0));
        self.fold_reason.clone_from(&error);
        // Shown once per transaction, not at every try; once per outage where the journal takes nothing either: every
        // edit would tell the same again.
        if at == 0 && (failed == 0 || self.journal_error().is_none()) {
            self.save_error = Some(error);
        }
        let wait = FOLD_RETRY_MS.saturating_mul(1 << failed.min(5)).min(FOLD_RETRY_MAX_MS);
        self.fold_retry = Some(((self.clock)().saturating_add(wait).max(1), failed + 1));
    }

    /// The project became a working copy of the folder it was saved to or opened from
    /// (`file_name`): it creates its objects as this computer's client number. The number
    /// is no change of the project but derived state of the computer: written in place, then
    /// the committed project and the undo steps take it too (`History::rebase`), so that
    /// undo never takes it back. What else it sets (`id_floor`) is never compared.
    pub fn work_on_copy(&mut self) {
        self.prj.changed();
        self.working = work(&mut self.prj.project, self.file_name.as_deref(), self.fs.as_ref());
        self.copies.check(self.file_name.as_deref().filter(|_| self.fs.is_none()).map(std::path::Path::new));
        let committed = self.history.committed();
        if (committed.client, &committed.clients) != (self.prj.client, &self.prj.clients) {
            let copy = self.prj.working_copy();
            self.rebase(|p| {
                let mut p = p.clone();
                p.go_on_as(&copy);
                p
            });
        }
    }

    /// The folder this project folder looks like a copy of, as people write paths.
    pub fn copy_of(&self) -> Option<String> {
        self.copies.shown()
    }

    /// The notice of the copy was closed: not told again for this folder in this session.
    pub fn dismiss_copy(&mut self) {
        self.copies.dismiss();
    }

    /// The copy keeps the project ID of its original: it is no longer told as a copy.
    /// Returns whether the folder was told as a copy and is kept.
    pub fn keep_project_id(&mut self) -> bool {
        self.copies.keep()
    }

    /// Gives the project folder a new project ID: a project of its own, which creates its
    /// objects under a client number registered with the new ID ([`copies::renew`]).
    pub fn new_project_id(&mut self) -> Result<String, String> {
        if self.files_held() {
            return Err(self.held_text().into());
        }
        // A fold may write the manifest too, from the one it read.
        self.finish_fold();
        let id = copies::renew(self.file_name.as_deref().map(std::path::Path::new), || self.keep_counter())?;
        self.take_project_id(id.clone());
        // The number taken is no change: it is written with the next one.
        let saved = !self.dirty();
        self.work_on_copy();
        if saved {
            self.mark_saved();
        }
        Ok(id)
    }

    /// The project takes the project ID `id`, the base of the GUIDs of its objects in
    /// exchange files: no step of its own, nor a change to save.
    pub fn take_project_id(&mut self, id: String) {
        if self.prj.info.id == id {
            return;
        }
        let saved = !self.dirty();
        self.rebase(|p| {
            let mut p = p.clone();
            p.set_id(id.clone());
            p
        });
        if saved {
            self.mark_saved();
        }
    }

    /// The project is to be saved as `path`: saved as another file than its own, it becomes
    /// a project of its own with a new project ID (that of a project folder saved over); a
    /// project without an ID gets one with its first file. Returns the ID before, to take back
    /// when the write fails.
    pub fn id_for_save(&mut self, path: &str) -> String {
        let before = self.prj.info.id.clone();
        let renew = match self.file_name.as_deref() {
            Some(file) => file != path,
            // A branch has no file, but the ID of its project.
            None => before.is_empty() || self.on_branch.is_some(),
        };
        if renew {
            self.take_project_id(layout::id_at(std::path::Path::new(path)));
        }
        before
    }

    /// Keeps the counter of a working copy in the computer's record; done before every
    /// write of the files, which must not be written after an error
    /// ([`openecraft_core::working_copy`]).
    pub fn keep_counter(&self) -> Result<(), String> {
        match &self.working {
            Some((key, _)) => working_copy::keep_here(&self.prj, key),
            None => Ok(()),
        }
    }

    /// The search index of the parts of the project folder (`.cache/parts-index.json`, roadmap
    /// 3.10), brought up to date with the part files once per history state. A search narrows by
    /// [`PartsIndex::narrowing`] of the parts as they are when it runs, so a part edited since
    /// (also before a commit) or changed by another program is always searched. None without a
    /// folder, or when the folder cannot hold the index. Reads the folder: call it only for a
    /// search.
    pub fn parts_index(&mut self) -> Option<Arc<PartsIndex>> {
        let state = self.history.state();
        if !self.parts_index.as_ref().is_some_and(|(at, file, _)| *at == state && *file == self.file_name) {
            let folder = self.file_name.as_deref().filter(|_| self.stored.is_some()).and_then(|f| self.folder(std::path::Path::new(f)).ok());
            let index = folder.and_then(|store| store.parts_index()).map(|(index, _)| Arc::new(index));
            self.parts_index = Some((state, self.file_name.clone(), index));
        }
        self.parts_index.as_ref().and_then(|(_, _, index)| index.clone())
    }

    /// [`PartsIndex::narrowing`] of the parts of the project by [`Session::parts_index`], kept
    /// per history state and built again when an edit not committed yet (the parts pane edits
    /// between commits) changed the searched text of a part ([`Narrowing::fits`]). None as
    /// for the index.
    pub fn parts_narrowing(&mut self) -> Option<Arc<Narrowing>> {
        let index = self.parts_index()?;
        let state = self.history.state();
        let keep = self.parts_narrowing.as_ref().is_some_and(|(at, file, narrowing)| *at == state && *file == self.file_name && narrowing.fits(&self.prj.parts));
        if !keep {
            self.parts_narrowing = Some((state, self.file_name.clone(), Arc::new(index.narrowing(&self.prj.parts))));
        }
        self.parts_narrowing.as_ref().map(|(_, _, narrowing)| narrowing.clone())
    }

    /// Changes since the last save (undo back to the saved state leaves none), or a write that is
    /// not over ([`Session::is_folding`]) or its file system has not confirmed yet ([`Session::awaiting_disk`]).
    pub fn dirty(&self) -> bool {
        // A branch shown writes its operations after every step: only what is not written yet, or could not be, is
        // unsaved. After an undo to the state written before, the file is about to get the step undone.
        if let Some(on) = &self.on_branch {
            return on.written != Some(self.history.state()) || on.writing.is_some();
        }
        self.saved != Some(self.history.state()) || self.unconfirmed.is_some() || self.is_folding()
    }

    /// Whether a copy of the project kept elsewhere has changes the next open of its file lacks: unsaved
    /// changes, unless the journal of the project folder has all of them (that open replays it). A line handed to the writer
    /// counts unless the journal has an error: the next start writes a copy over the folder, with all that is changed there
    /// until then.
    pub fn needs_copy(&self) -> bool {
        self.dirty() && !(self.in_journal() && self.journal_status().is_some_and(|status| status.error.is_none())) && !self.is_writing_branch()
    }

    /// Another one when another project or branch takes the place of the one shown, not when that is saved as another file.
    /// No two sessions of the program have the same.
    pub fn shown_number(&self) -> u64 {
        self.shown_number
    }

    /// Whether leaving the project loses changes unless they are saved or discarded first: not while a merge of git waits
    /// for the user, when nothing can be saved and the journal keeps the changes for the next open.
    pub fn leaves_unsaved(&self) -> bool {
        let waits = self.merging.is_some() && self.held.strong_count() == 0 && self.files_held();
        self.dirty() && !(waits && self.in_journal())
    }

    /// Whether the journal has every change the files of the folder lack, while folds are written
    /// beside the window: not for changes without a line, nor where the folds wait or fail.
    fn in_journal(&self) -> bool {
        let fed = self.journaled == self.history.log().entries().last().map_or(0, |e| e.seq);
        let writes = self.journal.as_ref().is_some_and(|j| !j.is_read_only());
        let lines = (self.in_folder().is_some() || self.lined) && self.unfolded_since != Some(0) && !self.folding.as_ref().is_some_and(folding::Folding::without_lines);
        let held = self.lost || self.raise.held || self.discarded || self.fold_retry.is_some();
        self.runner.is_some() && self.stored.is_some() && self.on_branch.is_none() && fed && writes && lines && !held
    }

    /// Before the state of the app is stored: the folder has every committed change, in its journal
    /// where that is enough (their flush is asked for, nothing waits for it), else in its files. Where the folds or the read
    /// of files another program changed fail, the copy stored has them, and the next try is made beside the window.
    pub fn keep_committed(&mut self) {
        self.flush_store();
        if self.stored.is_none() {
            // Nothing to fold; its first folder may be being written.
            return;
        }
        if self.taking.is_some() {
            // Nothing is folded before the folder is taken over: the copy stored has the steps ([`Session::needs_copy`]).
            return;
        }
        if !self.in_journal() {
            if self.runner.is_none() || self.fold_retry.is_none() {
                self.fold_committed();
            }
        } else if let Some(journal) = &mut self.journal {
            // Asked for: nothing waits for it.
            drop(journal.flush_beside());
        }
    }

    pub fn mark_saved(&mut self) {
        self.saved = Some(self.history.state());
    }

    /// A save that finished later (the browser writes in the background) saved the
    /// project as it was at `state` ([`History::state`]); changes since stay unsaved.
    pub fn mark_saved_at(&mut self, state: u64) {
        self.saved = Some(state);
    }

    /// The project has changes no file holds (e.g. restored after the app was closed
    /// with unsaved changes).
    pub fn mark_unsaved(&mut self) {
        (self.saved, self.lined) = (None, false);
    }

    /// Nothing happened since the session started: no edit, undo or replacement.
    pub fn untouched(&self) -> bool {
        self.history.rev == 1
    }

    /// Keeps the page index inside the project.
    pub fn clamp_page(&mut self) {
        self.page = self.page.min(self.prj.pages.len().saturating_sub(1));
    }

    /// Applies typed ops to the project and keeps them open: they become one undo step at
    /// the next [`Session::commit`] that may commit, however many calls came before (the
    /// frames of a drag). A failing op changes nothing, the earlier ones of the call are
    /// taken back.
    pub fn apply_ops(&mut self, ops: Vec<Op>) -> Result<(), EngineError> {
        self.prj.writes += ops.len() as u64;
        self.prj.changed();
        self.prj.project.apply_step_on(&ops, &mut self.page_ids)?;
        ops.into_iter().for_each(|op| self.prj.open_op(op));
        Ok(())
    }

    /// [`Session::apply_ops`] for typed ops, such as what a view drawn in a frame wrote
    /// (`engine::CopyOnWrite::ops`); no ops write nothing.
    pub fn apply_typed(&mut self, ops: Vec<TypedOp>) -> Result<(), EngineError> {
        if ops.is_empty() {
            return Ok(());
        }
        self.apply_ops(ops.into_iter().map(Op::Typed).collect())
    }

    /// Like [`Session::apply_ops`], committed at once as one undo step named `command`.
    pub fn edit_ops(&mut self, origin: openecraft_core::engine::Origin, command: &str, ops: Vec<Op>) -> Result<(), EngineError> {
        self.apply_ops(ops)?;
        let before = std::mem::replace(&mut self.history.origin, origin);
        let committed = self.commit_checked(true, command);
        self.history.origin = before;
        committed.map(|_| ()).map_err(EngineError::Invalid)
    }

    /// Whether [`Session::undo`] has something to take back: a step, or an edit still open.
    pub fn can_undo(&self) -> bool {
        self.history.undo_answers() || self.has_open_ops()
    }

    /// Commits an edit still open, then applies the ops `build` makes from the committed project as one undo step named
    /// `command`, recorded as coming from `origin`. The ops are built after the commit, whose fixups (ids of new devices,
    /// structure boxes, cable glands) may change the fields they start from. The open edit is committed in any case; when
    /// `build` fails or an op does not fit, the typed step changes nothing and the error is given. No ops make no step.
    pub fn edit_typed(&mut self, origin: openecraft_core::engine::Origin, command: &str, build: impl FnOnce(&Project) -> Result<Vec<TypedOp>, String>) -> Result<(), String> {
        if self.has_open_ops() {
            self.commit(true);
        }
        let ops = build(&self.prj)?;
        if ops.is_empty() {
            return Ok(());
        }
        self.edit_ops(origin, command, ops.into_iter().map(Op::Typed).collect()).map_err(|e| e.to_string())
    }

    /// Whether ops wait for the end of the gesture.
    pub fn has_open_ops(&self) -> bool {
        !self.prj.open.is_empty()
    }

    /// Takes the ops of a gesture back that was given up: the project as before the gesture.
    pub fn give_up_gesture(&mut self) {
        if self.has_open_ops() {
            self.drop_open();
        }
    }

    /// Has a command that only reads the project take the weights of the analysis while the result lives, so that the
    /// window does not wait for another routing; none while the analysis or its routes are not of the project as it is.
    pub fn give_weights(&self) -> Option<openecraft_core::analysis::given::GivenWeights> {
        let current = self.analysis_current() && !self.analysis.routes_pending && self.prj.open.is_empty() && self.analysis.id != 0;
        current.then(|| openecraft_core::analysis::given::give_weights(self.analysis.weights.clone()))
    }

    /// Runs a command of `plugins` as one transaction (see `Plugins::run_txn`): when it fails
    /// the project is as it was; the fixups of structure boxes and cable glands are part of
    /// its undo step. An edit still open or written but not committed is committed first, as a step of its own, so that
    /// the command's ops fit the committed project. Gives its answer with what the fixups did added.
    pub fn run_command(&mut self, plugins: &Plugins, command: &openecraft_api::Command, origin: openecraft_core::engine::Origin, args: &serde_json::Map<String, serde_json::Value>) -> Result<serde_json::Value, String> {
        // Nothing written since the last commit compares nothing.
        self.commit(true);
        // Nothing written beyond the last commit: the step compares the pages its ops name, not the project.
        self.history.set_known(self.prj.open.is_empty());
        self.prj.changed();
        let before = self.history.state();
        // A command that changes the project changes its weights.
        let given = if command.effect == openecraft_api::Effect::Read { self.give_weights() } else { None };
        let ran = plugins.run_txn(command, &mut self.history, &mut self.prj.project, origin, true, args);
        drop(given);
        self.history.set_known(false);
        let (value, kept) = ran?;
        // A stored script is a batch of its commands.
        if command.script.is_some() {
            self.batch_ended(before);
        }
        self.structure_kept.extend(kept);
        self.structure_kept.extend(value["signature_cleared"].as_str().map(str::to_string));
        self.flush_store();
        Ok(value)
    }

    /// Runs the commands of `batch` as one transaction (see `Plugins::run_batch`): one undo step, written to the
    /// project's store once and analysed once, at the next refresh. When a command fails the project is as it was and
    /// the error names the step. Gives the answer of every command.
    pub fn run_batch(&mut self, plugins: &Plugins, batch: &openecraft_api::Batch, origin: openecraft_core::engine::Origin) -> Result<Vec<serde_json::Value>, String> {
        self.commit(true);
        let known = self.prj.open.is_empty();
        self.prj.changed();
        let before = self.history.state();
        let (values, kept) = plugins.run_batch(batch, &mut self.history, &mut self.prj.project, origin, true, known)?;
        self.batch_ended(before);
        self.structure_kept.extend(kept);
        self.flush_store();
        Ok(values)
    }

    /// Runs an imperative dynamic batch (e.g. `run_code`): commits and flushes to disk only when
    /// the callback returns `Ok((value, true))`; rolls back cleanly without flushing on `false`
    /// (`dry_run`) or `Err`.
    pub fn with_dynamic_batch<T>(
        &mut self,
        origin: openecraft_core::engine::Origin,
        step_name: &str,
        f: impl FnOnce(&mut openecraft_api::DynamicBatch<'_>) -> Result<(T, bool), String>,
    ) -> Result<T, String> {
        self.commit(true);
        let known = self.prj.open.is_empty();
        let before = self.history.state();
        let mut batch = openecraft_api::DynamicBatch::begin(&mut self.history, &mut self.prj.project, origin, true, known);
        match f(&mut batch) {
            Ok((value, true)) => {
                let made = batch.made();
                let kept = batch.commit(step_name);
                if made {
                    self.prj.changed();
                    self.structure_kept.extend(kept);
                    self.batch_ended(before);
                    self.flush_store();
                }
                Ok(value)
            }
            Ok((value, false)) => {
                batch.rollback();
                Ok(value)
            }
            Err(e) => {
                batch.rollback();
                Err(e)
            }
        }
    }

    /// A batch that began at the history state `before` is over: the refreshes that follow generate the report blocks that
    /// are out of date again ([`Session::regenerate_after_batch`]). One that changed nothing leaves those of a batch before
    /// it to do.
    fn batch_ended(&mut self, before: u64) {
        let state = self.history.state();
        if state != before {
            self.batch_end.state = Some(state);
        }
    }

    /// How many times the project was written to its project folder since the session began: once per change, once
    /// per batch.
    pub fn store_writes(&self) -> u64 {
        self.store_writes
    }

    /// The warnings to show once: devices kept out of structure boxes, edits taken back ([`Session::refused`]), what the
    /// writer of the revision lines has to tell (a lock taken over, lines given up).
    pub fn take_notes(&mut self) -> Vec<String> {
        let mut notes = std::mem::take(&mut self.replay_notes);
        notes.append(&mut self.structure_kept);
        notes.append(&mut self.refused);
        notes.append(&mut self.drawings_changed);
        notes.extend(self.writer.take_notes().iter().map(|n| n.message()));
        notes
    }

    /// Makes the finished edits one undo step (`can_commit` is false while the user
    /// is still dragging or typing).
    /// Returns whether a change was committed (the shell shows it at once). Devices
    /// moved into or out of structure boxes take their structure in the same undo step.
    pub fn commit(&mut self, can_commit: bool) -> bool {
        self.commit_as(can_commit, "")
    }

    /// [`Session::commit_checked`] where a refusal is kept to be shown ([`Session::take_notes`]).
    fn commit_as(&mut self, can_commit: bool, command: &str) -> bool {
        self.commit_checked(can_commit, command).unwrap_or_else(|reason| {
            self.refused.push(reason);
            true
        })
    }

    /// Commits as [`Session::commit`]; an edit of a protected object or device (roadmap 2.36), or one whose ops do
    /// not fit the committed project, is taken back with its fixups and its reason given.
    fn commit_checked(&mut self, can_commit: bool, command: &str) -> Result<bool, String> {
        // Nothing written since the last commit: no comparison of the project (an idle frame).
        if !can_commit {
            return Ok(false);
        }
        // Every write is an open op: without one nothing changed (ops that took each other back).
        if self.prj.open.is_empty() {
            self.committed_writes = self.prj.writes();
            // An undo, or a project still unsaved in its folder, goes to the files.
            self.flush_store();
            return Ok(false);
        }
        let boxed = self.has_boxes();
        // An update of a branch brings the project with what followed there: what followed again here would be a change of
        // the branch, also of what it may not change.
        let update = command == openecraft_core::collab::held::BRANCH_UPDATE;
        // It leaves the ids as they came: none are counted for it, and none kept after it.
        let mut used = if boxed || update { None } else { self.take_id_use() };
        // Further placements follow their function: its new device tag, or its data when it was deleted. Their changes
        // are ops of this step too, on pages it may not have named.
        let touched = !update && openecraft_core::placements::touched(&self.prj.open) && used.as_ref().is_none_or(|u| u.used.placements_concerned(&self.prj));
        if touched {
            let committed = self.history.committed();
            let follow = openecraft_core::placements::changes(&self.prj, committed);
            if !follow.is_empty() {
                let mut next = self.prj.project.clone();
                follow.apply(&mut next, committed);
                let ops = openecraft_core::engine::diff(&self.prj, &next);
                if let Err(e) = self.apply_typed(ops) {
                    self.drop_open();
                    return Err(e.to_string());
                }
            }
        }
        // Placed symbols follow a library symbol whose pins changed: their designations and connection points (roadmap
        // 2.43), as ops of this step on the pages, so a pin added again later gets a new point.
        let symbols = |op: &Op| matches!(op, Op::Typed(TypedOp::SetField { after, .. }) if after.name() == "symbols");
        if !update && self.prj.open.iter().any(symbols) {
            let mut next = self.prj.project.clone();
            next.fit_symbol_points();
            if let Err(e) = self.apply_typed(openecraft_core::engine::diff(&self.prj, &next)) {
                self.drop_open();
                return Err(e.to_string());
            }
        }
        // The ops name the pages they changed, so the commit compares those and the fields beside the pages, not the
        // project (roadmap 1.2). Structure boxes and regions that give identifiers rename devices on other pages: with
        // them the whole project is compared for what the fixups did.
        let named = (!boxed)
            .then(|| openecraft_core::changes::ChangeSet::of_ops_in(&self.prj.open, &self.prj).only_pages())
            .flatten();
        // The fixups: derived state that joins the step of the ops it follows (`History::track_ops`), so that undo takes
        // it back with them.
        // Ops beside the pages (a layer, a part) may add, remove or rename library items.
        let beside = !self.prj.open.iter().all(openecraft_core::engine::op::on_page);
        // Symbols moved, turned or mirrored, also with their wires, on a project whose ids are synced give no device, name or level: the walk of the
        // whole project that syncs the ids is left out (roadmap 1.2). Undo, redo and a rebase change the revision. Named
        // pages mean no structure boxes or regions that give identifiers, which would rename devices by their place.
        let ids_kept = named.is_some() && self.ids_synced_rev == Some(self.history.rev) && self.prj.open.iter().all(only_moves);
        // What else changes the pages only syncs the ids of what it changed.
        used = used.filter(|_| named.is_some() && !beside);
        let kept = if update {
            Vec::new()
        } else {
            // Devices placed in any way get their hidden id now, so it stays the same in every save.
            let committed = self.history.committed();
            self.prj.writes += 1;
            self.prj.changed();
            let (prj, pages) = (&mut self.prj.project, named.as_deref());
            // Read only, by what the sync writes: a comparison of the project would fail on a value that is no number.
            debug_assert!(!ids_kept || prj.device_ids_current(), "a move of symbols left device ids to sync");
            if !ids_kept {
                sync_ids(prj, &mut used);
            }
            // Library items added, removed or renamed get and keep their ids; ops on what pages hold touch none.
            if pages.is_none() || beside {
                prj.follow_library_ids(committed);
            }
            let kept = if boxed { openecraft_core::structure_boxes::follow(prj, committed) } else { Vec::new() };
            // Definition points follow their wires.
            openecraft_core::conndef::follow(prj, committed, pages);
            // The core rows of the cables follow the cores of the wires (plan 2.29, PR 2).
            openecraft_core::line::follow(prj, committed, pages);
            // The accepted messages of what the step deleted go with it.
            openecraft_core::checks::follow(prj, committed, pages);
            // A deleted terminal leaves the jumpers of its strip in the same step (plan 2.21, decision B).
            openecraft_core::model::jumper_links::follow(prj, committed, pages);
            // New cables leaving an enclosure get their cable glands.
            let glands = openecraft_core::routing3d::glands::follow(prj, committed, pages);
            // The routes laid by hand stay where they lie. (Where the layout may be closed to the user, only with a change of it.)
            let free = self.rights.project.is_none() && prj.branch_limit().is_none() && prj.held_sections().next().is_none();
            if free || self.prj.open.iter().any(|op| matches!(op, Op::Typed(TypedOp::SetField { after, .. }) if after.name() == "layout")) {
                openecraft_core::routing3d::manual::remember_new(prj, &self.analysis.routing);
            }
            // The fixups renamed devices: an identifier they no longer use is dropped in this step, not in the next one.
            if !glands.added.is_empty() {
                (used, self.id_use) = (None, None);
            }
            if !ids_kept || !glands.added.is_empty() {
                sync_ids(prj, &mut used);
            }
            kept
        };
        let unlocks = |op: &Op| match op {
            Op::Typed(TypedOp::SetProp { object, prop: openecraft_core::engine::PropRef::PageLocked, after: openecraft_core::engine::Value::Flag(false), .. }) => Some(*object),
            _ => None,
        };
        let released = || openecraft_core::release_guard::refused(self.history.committed(), &self.prj, command, &self.prj.open.iter().filter_map(unlocks).collect::<Vec<_>>());
        let placed = || touched.then(|| openecraft_core::placements::refused(self.history.committed(), &self.prj)).flatten();
        let held = || openecraft_core::collab::held::refused(self.history.committed(), &self.prj, command);
        let rights = || rights_refuse(&self.rights, self.history.committed(), &self.prj, command);
        // An error an update brings is one of the project already; one of both together is refused by the merge.
        let prevented = || if update { None } else { openecraft_api::prevent::prevented(&self.prevent_checks, self.history.committed(), &self.prj) };
        if let Some(reason) = openecraft_core::model::protection::refused(self.history.committed(), &self.prj, command).or_else(released).or_else(placed).or_else(held).or_else(rights).or_else(prevented) {
            self.drop_open();
            return Err(reason);
        }
        let asked = openecraft_api::removal::ask(&self.removal_checks, self.history.committed(), &self.prj);
        if let Some(reason) = asked.refused {
            self.drop_open();
            return Err(reason);
        }
        let mut ops = std::mem::take(&mut self.prj.open);
        // A step of an agent or another program ([`Session::edit_ops`]) completes no sign-off, and what it changed of the
        // check settings is recorded in it. A branch takes the project over with what was signed there.
        if !update {
            use openecraft_core::signoff::Way;
            let way = match (command, self.history.origin) {
                // Files of others, read by itself.
                (LIBRARY_FILES | "sync_library", openecraft_core::engine::Origin::Import) => Way::Files,
                ("branch_merge" | "replay_conflicts", _) => Way::TakeOver,
                _ => Way::Step,
            };
            if let Err(reason) = openecraft_core::signoff::settle_step(&self.history, &mut self.prj.project, &mut ops, self.history.origin, None, None, way) {
                self.drop_open();
                return Err(reason);
            }
            if way == Way::TakeOver {
                let brought = openecraft_core::signoff::brought(self.history.committed(), &self.prj, &ops);
                if !brought.is_empty() {
                    self.structure_kept.push(openecraft_i18n::tr_fmt!("Releases or sign-offs were taken over, check who made them: {}", brought.join("; ")));
                }
            }
            self.structure_kept.extend(openecraft_core::signoff::signature_cleared(self.history.committed(), &self.prj, &ops));
        }
        let rev = self.history.rev;
        self.history.set_known(named.is_some());
        let changed = match self.history.try_track_ops(&self.prj, ops, command) {
            Ok(changed) => changed,
            // The ops do not fit the committed project or bring a number that is not finite (named in the message): an edit
            // kept without a step would be lost by the next undo and never saved, so it is taken back.
            Err(e) => {
                self.drop_open();
                return Err(match e {
                    openecraft_core::engine::EngineError::NotFinite(message) => message,
                    _ => openecraft_i18n::tr("The change could not be made an undo step and was not made").to_string(),
                });
            }
        };
        self.synced_ids(rev, update);
        self.boxless_rev = (!boxed).then_some(self.history.rev);
        let counted = used.or_else(|| self.id_use.take().filter(|u| ids_kept && u.rev == rev));
        self.id_use = counted.filter(|_| !update).map(|u| CountedIds { rev: self.history.rev, ..u });
        // A check that failed refuses nothing and is named (`Session::take_notes`).
        self.refused.extend(asked.failed);
        // Devices kept out of their structure box are shown for a step that stands only.
        self.structure_kept.extend(kept);
        self.committed_writes = self.prj.writes();
        self.flush_store();
        Ok(changed)
    }

    /// Whether structure boxes or regions that give identifiers are on a page, of the project or of the committed one: where
    /// that had none at the last commit only the pages changed since are looked at.
    fn has_boxes(&self) -> bool {
        use openecraft_core::structure::has_givers;
        let (now, was) = (self.prj.pages.as_arcs(), self.history.committed().pages.as_arcs());
        if self.boxless_rev == Some(self.history.rev) {
            return now.iter().enumerate().any(|(i, pg)| !was.get(i).is_some_and(|old| Arc::ptr_eq(old, pg)) && has_givers(pg));
        }
        now.iter().chain(was).any(|pg| has_givers(pg))
    }

    /// The ids in use for the edit still open, when it changes what pages hold only: counted anew on the committed project
    /// where its ids are synced. `None`: the whole project is synced, or nothing (a move, [`only_moves`]).
    fn take_id_use(&mut self) -> Option<CountedIds> {
        let synced = self.ids_synced_rev == Some(self.history.rev);
        if !self.prj.open.iter().all(openecraft_core::engine::op::on_page) || synced && self.prj.open.iter().all(only_moves) {
            return None;
        }
        let rev = self.history.rev;
        self.id_use.take().filter(|u| u.rev == rev).or_else(|| {
            synced.then(|| {
                openecraft_core::engine::stats::counted_ids();
                CountedIds { rev, from: self.history.state(), used: IdUse::of(&mut self.prj.project, &self.history.committed().pages) }
            })
        })
    }

    /// The ids are synced after a commit from the revision `rev`, but not after an `update` of a branch.
    fn synced_ids(&mut self, rev: u64, update: bool) {
        if self.ids_synced_rev != Some(rev) {
            self.ids_synced_from = self.history.state();
        }
        self.ids_synced_rev = (!update).then_some(self.history.rev);
    }

    /// After an undo or redo from the revision `rev`: the ids counted stay when the step changed the pages and what follows
    /// from them only, and the project it brought back had its ids synced. They stay synced when the step only moved things.
    fn keep_id_use(&mut self, rev: u64) {
        let state = self.history.state();
        let moved = self.history.log().entries().last().is_some_and(|e| e.txn.ops.iter().all(only_moves));
        if moved && self.ids_synced_rev == Some(rev) && self.history.rev == rev + 1 && self.ids_synced_from <= state {
            self.ids_synced_rev = Some(self.history.rev);
        }
        let follows = self.history.log().entries().last().is_some_and(|e| e.txn.ops.iter().all(follows_pages));
        if let Some(u) = self.id_use.as_mut().filter(|u| u.rev == rev && follows && self.history.rev == rev + 1 && u.from <= state) {
            u.rev = self.history.rev;
        }
    }

    /// Keeps as many undo steps as the setting asks for now (`settings::UNDO_STEPS`, at
    /// any level): after the settings of this computer changed. A new step, a project put
    /// in place and a rebase read it by themselves (`History::limit_by`); undo and redo
    /// never drop a step.
    pub fn follow_undo_steps(&mut self) {
        self.history.follow_limit();
    }

    /// The next revision lines and journal lines name the identity set now ([`default_author`]):
    /// after the settings of this computer changed.
    pub fn follow_author(&mut self) {
        self.writer.author = default_author();
        if let Some(j) = &mut self.journal {
            j.set_author(&self.writer.author);
        }
    }

    /// Takes the edit still open back: the project as last committed.
    fn drop_open(&mut self) {
        self.prj.open.clear();
        self.prj.changed();
        self.history.drop_uncommitted(&mut self.prj.project);
        self.committed_writes = self.prj.writes();
    }

    /// Rebuilds the analysis after a committed change or a change of the language
    /// (reports and checks of `plugins`), and the device index after a committed
    /// change or, while `editing`, a write (by the index query: pages that did not change
    /// are not read again; a frame without either builds nothing). The analysis of a project just opened
    /// is built in the background ([`Session::opening`]); after an edit, where threads
    /// are, only the 3D routing is searched in the background, without them where the
    /// front end searches it elsewhere ([`Session::search_routing_elsewhere`])
    /// ([`Analysis::routes_pending`] until it is ready, then the analysis is built
    /// again with it).
    pub fn refresh(&mut self, plugins: &Plugins, editing: bool) {
        self.keep_shown_drawings();
        self.hear_plugins();
        self.run_answers(plugins, editing);
        self.refresh_analysis(plugins);
        self.tell_plugins(plugins);
        // Without a runner the handlers have answered already, and no frame comes for it (at most `MAX_CHAIN` rounds).
        while self.runner.is_none() && self.run_answers(plugins, editing) {
            self.refresh_analysis(plugins);
            self.tell_plugins(plugins);
        }
        // After the handlers were told, so that it waits for their answers.
        if self.regenerate_after_batch(plugins, editing) {
            self.refresh_analysis(plugins);
        }
        self.refresh_index(editing);
    }

    /// Numbers of the project and of the device index a page is drawn from: one of them is another
    /// after every change, so that the page editor keeps the picture of a page that did not
    /// (`Editor::shown_state`).
    pub fn shown_state(&self) -> (u64, u64) {
        (self.prj.generation(), self.index_db.builds() as u64)
    }

    /// The device index of [`Session::refresh`]; the views kept learn the tags it changed.
    pub(crate) fn refresh_index(&mut self, editing: bool) {
        let writes = self.prj.writes();
        // Writes not committed yet reach the index while `editing` only (a drag shows its devices as it goes).
        if self.index_rev == self.history.rev && (!editing || self.index_writes == Some(writes)) {
            return;
        }
        // Committed changes are known by the history; writes not yet committed (a drag) are not: their pages are compared.
        let changes = (self.index_writes.is_some() && writes == self.committed_writes && self.prj.open.is_empty()).then(|| self.history.changes_since(self.index_rev));
        // Given up first: what changed is written into the index kept, not into a copy of it (every frame of a drag).
        self.index = Default::default();
        self.index = phases::time("device index", || self.index_db.build_changed(&self.prj, changes.as_ref()));
        self.views.index_changed(self.index_db.changed_tags());
        self.index_rev = self.history.rev;
        self.index_writes = Some(writes);
    }

    /// The view `name` of the plugins or the project ([`Plugins::view_of`]) with what the user
    /// chose: the groups it shows and the rows they index. Its rows are kept and brought up to date
    /// here, not when the project changes: a view no pane shows costs nothing. The index is built
    /// first if a committed change has not reached it ([`Session::refresh`]); a view of the analysis
    /// (the numbering units) reads the analysis of the moment and is built again once per analysis;
    /// a view of the messages when they changed.
    pub fn view(&mut self, plugins: &Plugins, name: &str, params: &openecraft_view::ViewParams) -> Result<(openecraft_view::TreeNode, &openecraft_view::ViewRows), String> {
        self.refresh_index(false);
        let def = plugins.view_of(&self.prj, name).ok_or_else(|| openecraft_i18n::tr_fmt!("Unknown view: {}", name).to_string())?;
        let open = openecraft_core::changes::ChangeSet::of_ops(&self.prj.open);
        let history = &self.history;
        let checks = || plugins.checks().map(|c| (c.name.clone(), openecraft_api::params::text(&c.title).to_string())).collect();
        let rows = self.views.rows(&self.prj, &self.index, &self.analysis, checks, def.clone(), params.parts, history.rev, |rev| history.changes_since(rev), open)?;
        let tree = openecraft_view::tree(&self.prj, &def, rows, params)?;
        Ok((tree, rows))
    }

    /// The parts database the rows of the view `name` were last made with ([`Session::view`]).
    pub fn view_parts(&self, name: &str) -> Option<&openecraft_core::parts::PartsDb> {
        self.views.parts(name)
    }

    /// How many rows the views of [`Session::view`] have evaluated, for tests and benchmarks.
    pub fn views_evaluated(&self) -> usize {
        self.views.evaluated()
    }

    /// Lets the drawing of `page` be read again if it could not be, in the project, its history and the copy of the folder.
    fn retry_drawing(&mut self, page: u64) {
        if !self.prj.retry_graphics(page) {
            return;
        }
        self.history.retry_graphics(page);
        if let Some(stored) = &mut self.stored {
            Arc::make_mut(stored).retry_graphics(page);
        }
        if let Some(folding) = &mut self.folding {
            folding.retry_graphics(page);
        }
    }

    /// Before a save: the drawings that could not be read are tried again, as the folder may be back.
    pub fn retry_drawings(&mut self) {
        for page in self.prj.pages.iter().map(|pg| pg.id).collect::<Vec<_>>() {
            self.retry_drawing(page);
        }
    }

    /// Keeps the drawings of the pages shown last loaded and drops those of the others that
    /// are on disk and unchanged (plan 3.27, section 6: the 32 most recent), in the project, its
    /// history and the copy of the folder (`stored`, which shares the pages' cells). A page shown
    /// anew whose drawing could not be read is tried again in all three.
    fn keep_shown_drawings(&mut self) {
        // The drawings the last frame asked for (the browser): drawn in this one.
        openecraft_core::model::page_graphics::load_requested();
        let Some(id) = self.prj.pages.get(self.page).map(|pg| pg.id) else { return };
        let Some(drawings) = self.drawings.clone() else { return };
        if self.shown_pages.last() != Some(id) {
            self.retry_drawing(id);
        }
        let mut dropped = false;
        for page in self.shown_also.iter().copied().chain([id]) {
            dropped |= self.shown_pages.show(page);
        }
        // An export or a check that read many pages loaded them all without showing one.
        let read = drawings.loaded();
        if !dropped && read.abs_diff(self.drawings_dropped.0) > DRAWINGS_READ {
            dropped = (self.clock)() >= self.drawings_dropped.1 + DRAWINGS_PAUSE_MS;
        }
        if dropped {
            self.drawings_dropped = (read, (self.clock)());
            // Edited drawings the folder's files hold now (saved) go on disk too: compared again only
            // after a write, not at every page that leaves the list.
            if self.bound_writes != Some(self.store_writes) {
                self.bind_drawings(&drawings);
            }
            // Only drawings of the folder saved to go: one of another folder (the project was
            // saved as, or the page copied) is not read there again.
            let (shown, of): (_, Arc<dyn GraphicsSource>) = (&self.shown_pages, drawings.clone());
            self.prj.unload_graphics(&of, |page| shown.holds(page));
            self.history.unload_graphics(&of, |page| shown.holds(page));
            // Shared only with a fold being written, which keeps every drawing.
            if let Some(stored) = self.stored.as_mut().and_then(Arc::get_mut) {
                stored.unload_graphics(&of, |page| shown.holds(page));
            }
        }
        let changed = drawings.take_changed().len();
        if changed > 0 {
            // The checks may have read the drawings before.
            self.results = Default::default();
            self.drawings_changed.push(openecraft_i18n::tr_fmt!("Another program changed the drawings of {} pages since the project was opened: they are shown as their files are now", changed));
        }
    }

    /// The pages the front end shows beside the page worked in (second pages, a frozen page,
    /// a page in a window of its own): their drawings stay loaded like those of the pages shown
    /// last ([`Session::refresh`]).
    pub fn show_also(&mut self, pages: Vec<u64>) {
        self.shown_also = pages;
    }

    /// Tells the event handlers of `plugins` what was committed since they were last told: beside the window where there
    /// is a runner ([`Session::set_runner`]), since a plugin program may take long. While they run the next event
    /// waits and gathers what changes, so that events keep their order and none is lost.
    fn tell_plugins(&mut self, plugins: &Plugins) {
        self.hear_plugins();
        // An edit that waits comes first: the next event tells of it too.
        if !self.telling.is_empty() || !self.answers.is_empty() {
            return;
        }
        let event = plugins.change_event(&self.history, self.told);
        self.told = Told::at(&self.history);
        let Some(event) = event else { return };
        let handlers = plugins.event_handlers(self.history.committed());
        // The committed project: the open one may hold a drag.
        let Some(runner) = self.runner.clone() else {
            let heard = openecraft_api::tell(&handlers, self.history.committed(), &event);
            self.take_heard(heard);
            return;
        };
        let opening = self.openings;
        let (prj, lang) = (self.history.committed().clone(), openecraft_i18n::lang());
        let job = move |_: &Ctx| openecraft_i18n::with_lang(lang, || (opening, openecraft_api::tell(&handlers, &prj, &event)));
        self.telling.start(&runner, (), openecraft_i18n::tr("Plugins"), job);
    }

    /// Takes what the event handlers that finished beside the window gave; the edits only for the project they were told of.
    fn hear_plugins(&mut self) {
        for (_, outcome) in self.telling.finished() {
            match outcome {
                Outcome::Done((opening, heard)) if opening == self.openings => self.take_heard(heard),
                Outcome::Done((_, heard)) => self.refused.extend(heard.errors),
                Outcome::Failed(e) => self.refused.push(e),
                Outcome::Cancelled => {}
            }
        }
    }

    fn take_heard(&mut self, heard: Heard) {
        self.refused.extend(heard.errors);
        self.answers.extend(heard.answers);
    }

    /// Runs the edits the event handlers asked for, each as one undo step on the project as it is now. While the user is
    /// `editing` they wait. Gives whether there were any.
    fn run_answers(&mut self, plugins: &Plugins, editing: bool) -> bool {
        if self.answers.is_empty() || editing || self.has_open_ops() {
            return false;
        }
        // What is written but not committed yet is the user's.
        self.commit(true);
        for answer in std::mem::take(&mut self.answers) {
            let before = self.history.state();
            let ran = plugins.answered(&answer, &self.history, &self.prj).and_then(|batch| {
                let Some(batch) = batch else { return Ok(()) };
                self.history.cause = Some(answer.cause.clone());
                let origin = openecraft_core::engine::Origin::Plugin;
                let ran = match batch.as_slice() {
                    [(command, args)] => self.run_command(plugins, command, origin, args).map(|_| ()),
                    _ => self.run_batch(plugins, &batch, origin).map(|_| ()),
                };
                self.history.cause = None;
                ran.map_err(|e| openecraft_api::handler_error(&answer.cause.plugin, e))
            });
            self.refused.extend(ran.err());
            // The report blocks of the batch it answers are generated after it, in its step.
            if self.batch_end.state == Some(before) {
                self.batch_end.state = Some(self.history.state());
            }
        }
        true
    }

    /// Rebuilds the analysis like [`Session::refresh`], but not the device index: a
    /// front end that holds the index while it draws (and puts it back afterwards)
    /// has the next `refresh` build it.
    pub fn refresh_analysis(&mut self, plugins: &Plugins) {
        self.removal_checks = plugins.removal_checks().cloned().collect();
        self.prevent_checks = openecraft_api::prevent::guarding(plugins.checks(), &self.prj).into_iter().cloned().collect();
        self.take_opened(plugins);
        self.take_routed();
        phases::time("hand-over", || self.take_rebuilt(plugins));
        self.take_checked(plugins);
        self.take_reports();
        self.follow_former_keys();
        let lang = openecraft_i18n::lang();
        if self.opening.is_none() && self.awaiting.is_none() && self.analysis_outdated(lang) {
            self.take_found();
            if self.replaced {
                self.open_in_background(plugins.checks().cloned().collect(), plugins.report_list());
            } else {
                match self.runner.clone() {
                    Some(runner) if !std::mem::take(&mut self.build_here) => self.rebuild_beside(&runner, plugins, lang),
                    runner => self.rebuild_here(plugins, lang, runner.as_ref()),
                }
            }
        }
    }

    /// The report blocks that are out of date after a batch are generated again where the setting asks for it
    /// ([`Plugins::regenerates_after_batch`]), beside the window where there is a runner, once the analysis of the project
    /// with its 3D routing is there and the event handlers have answered. The pages join the undo step of the batch, or that
    /// of the last answer to it. A change or an undo that came first ends it: pages made then would be a step the user did
    /// not ask for, so the blocks stay marked as out of date. Gives whether the project got pages.
    fn regenerate_after_batch(&mut self, plugins: &Plugins, editing: bool) -> bool {
        use openecraft_core::report_blocks::{stays_out_of_date, Regenerated};
        const COMMAND: &str = "generate_report_blocks";
        let Some(state) = self.batch_end.state else { return false };
        if state != self.history.state() || !plugins.regenerates_after_batch(&self.prj) {
            self.batch_end = BatchEnd::default();
            return false;
        }
        if !self.telling.is_empty() || !self.answers.is_empty() {
            return false;
        }
        // An edit still open waits: given up, the batch is the last step again. So does one that writes at its end only.
        if editing || self.analysis.id == 0 || !self.analysis_current() || !self.rebuilding.is_empty() || !self.making.is_over() || self.analysis.routes_pending || !self.all_committed() {
            return false;
        }
        let made = match self.batch_end.jobs.finished().into_iter().find(|(of, _)| *of == state) {
            Some((_, Outcome::Done(made))) => made,
            // The blocks stay out of date.
            Some(_) => Default::default(),
            None if self.batch_end.jobs.get(&state).is_some() => return false,
            None => {
                openecraft_core::engine::stats::cloned_project();
                let (prj, mut queries, list, lang) = (self.prj.clone(), self.cache.clone(), plugins.report_list(), openecraft_i18n::lang());
                queries.set_changes(openecraft_core::changes::ChangeSet::default());
                let mut make = move || {
                    openecraft_i18n::with_lang(lang, || {
                        let mut next = prj.clone();
                        let done = openecraft_core::report_blocks::regenerate_outdated(&mut next, |p| analyse(p, &mut queries, None, list.of(p), |_, _, _| Vec::new(), &|_| {}));
                        (openecraft_core::engine::diff(&prj, &next).into_iter().map(Op::Typed).collect::<Vec<Op>>(), done)
                    })
                };
                match self.runner.clone() {
                    Some(runner) => {
                        self.batch_end.jobs.start(&runner, state, openecraft_i18n::tr("Report blocks"), move |_: &Ctx| make());
                        return false;
                    }
                    None => make(),
                }
            }
        };
        self.batch_end.state = None;
        let (ops, Regenerated { blocks, mut refused }) = made;
        let mut reason = None;
        if !ops.is_empty() {
            openecraft_core::engine::stats::cloned_project();
            let mut next = Project::clone(&self.prj);
            if next.apply_step(&ops).is_err() {
                return false;
            }
            reason = self.following_refused(&next, COMMAND);
        }
        refused.extend(reason.iter().flat_map(|why| blocks.iter().map(move |b| stays_out_of_date(b, why))));
        self.tell_pages_refused(COMMAND, refused);
        if ops.is_empty() || reason.is_some() {
            return false;
        }
        self.join_following(ops, COMMAND);
        true
    }

    /// Why `next`, the committed project with the pages that follow its last step, may not become the project: the rights of
    /// the user, and what a branch holds, count for them as for an edit ([`Session::commit`]).
    fn following_refused(&self, next: &Project, command: &str) -> Option<String> {
        let committed = self.history.committed();
        openecraft_core::collab::held::refused(committed, next, command).or_else(|| self.rights.refused(committed, next))
    }

    /// Shows the reasons why the step `command` made no pages, those of the last time not again.
    fn tell_pages_refused(&mut self, command: &'static str, reasons: Vec<String>) {
        let told = self.pages_refused.insert(command, reasons.clone()).unwrap_or_default();
        self.refused.extend(reasons.into_iter().filter(|r| !told.contains(r)));
    }

    /// Writes the pages that follow the last step, in its undo step.
    fn join_following(&mut self, ops: Vec<Op>, command: &str) {
        self.prj.changed();
        if self.prj.project.apply_step(&ops).is_err() {
            return;
        }
        match self.track_following(ops, command) {
            Ok(true) => self.history.join_last(),
            Ok(false) => {}
            // No step holds the pages: they are taken back, the project stays as committed.
            Err(_) => self.history.drop_uncommitted(&mut self.prj.project),
        }
    }

    /// The analysis of the project as it is now, built here at once (the structure; the checks beside the
    /// window where there is a runner) when it is not there yet: it holds up the window, so the front ends wait for
    /// [`Session::reports_ready`] first. A command that writes to the project from the
    /// netlists or the wiring calls it first: the analysis shown may be of an earlier state.
    pub fn analysis_now(&mut self, plugins: &Plugins) {
        let lang = openecraft_i18n::lang();
        if self.opening.is_none() && self.awaiting.is_none() && !self.replaced && self.analysis_outdated(lang) {
            self.take_found();
            self.rebuild_here(plugins, lang, self.runner.clone().as_ref());
        } else if !self.making.is_over() {
            // A build here ends with the pages of the report blocks: made from tables computed here.
            self.stop_tables();
            if self.analysis_current() {
                self.follow_report_blocks();
            }
            self.start_checks();
        }
    }

    /// The table of report `id` for the analysis shown. Where the checks run beside the window
    /// ([`Session::set_runner`]) it is made there too: `None` until it is ready (the window repaints then),
    /// and the table of an earlier analysis is given meanwhile. Without a runner it is made at once.
    /// A command that writes or exports from the table waits for [`Session::reports_ready`] and asks
    /// [`Analysis::report`] itself.
    pub fn report(&self, id: impl Into<ReportId>) -> Option<Arc<Table>> {
        let id = id.into();
        if self.runner.is_some() {
            if let Ok(mut st) = self.reports.lock() {
                st.wanted.insert(id);
            }
        }
        self.table_beside(id)
    }

    /// [`Session::report`] without asking for the table again with every later analysis.
    fn table_beside(&self, id: ReportId) -> Option<Arc<Table>> {
        let Some(runner) = &self.runner else { return self.analysis.report(&self.prj, id) };
        let Ok(mut st) = self.reports.lock() else { return self.analysis.report(&self.prj, id) };
        let earlier = st.tables.get(&id).cloned();
        let an = self.analysis.id;
        let of_issues = self.reads_issues(id);
        if let Some((made_for, table)) = &earlier {
            if *made_for == an && !of_issues {
                return Some(table.clone());
            }
        }
        // While the analysis is being built, or empty, the build brings the table.
        if !self.rebuilding.is_empty() || !self.analysis_current() || an == 0 {
            return earlier.map(|(_, t)| t);
        }
        // Made after the analysis, the table is on its way.
        if self.making.waits_for(id) {
            return earlier.map(|(_, t)| t);
        }
        // The checks end after the build: only the analysis shown has their issues. The queries keep the table until
        // they change.
        if of_issues {
            let table = self.analysis.report(&self.prj, id)?;
            st.tables.insert(id, (an, table.clone()));
            return Some(table);
        }
        if st.absent.contains(&(id, an)) {
            return None;
        }
        if st.failed.contains(&(id, an)) {
            return self.analysis.report(&self.prj, id);
        }
        if st.running.get(&id) != Some(&an) {
            let (prj, mut queries, before, reports, lang) = (self.prj.clone(), self.cache.clone(), self.analysis.routing.clone(), self.analysis.reports().to_vec(), openecraft_i18n::lang());
            queries.set_changes(openecraft_core::changes::ChangeSet::default());
            let job = move |ctx: &Ctx| -> Option<Arc<Table>> {
                openecraft_i18n::with_lang(lang, || {
                    if ctx.cancelled() {
                        return None;
                    }
                    let mut analysis = analyse(&prj, &mut queries, Some(&before), reports, |_, _, _| Vec::new(), &|_| {});
                    if ctx.cancelled() {
                        return None;
                    }
                    analysis.make_report(&prj, id);
                    analysis.report(&prj, id)
                })
            };
            st.jobs.start(runner, id, openecraft_i18n::tr("Generating the report"), job);
            st.running.insert(id, an);
        }
        earlier.map(|(_, t)| t)
    }

    /// Whether each report block is out of date (`report_blocks::out_of_date_blocks`), derived once for each analysis
    /// shown, beside the window where there is a runner: a block changed since, or not looked at yet, is not.
    pub fn outdated_blocks(&self, plugins: &Plugins) -> Vec<bool> {
        let blocks = &self.prj.report_blocks;
        let Ok(mut st) = self.reports.lock() else { return Vec::new() };
        let st = &mut st.outdated;
        for (_, outcome) in st.jobs.finished() {
            if let Outcome::Done(states) = outcome {
                st.states = states;
            }
        }
        let an = self.analysis.id;
        // An interim 3D routing gives lengths no report was generated with.
        let ready = an != 0 && st.of != an && self.analysis_current() && self.rebuilding.is_empty() && self.making.is_over() && !self.analysis.routes_pending;
        if ready && blocks.iter().any(|b| !b.frozen) {
            st.of = an;
            let (prj, mut queries, list) = (self.prj.clone(), self.cache.clone(), plugins.report_list());
            queries.set_changes(openecraft_core::changes::ChangeSet::default());
            let lang = openecraft_i18n::lang();
            let mut find = move || {
                let states = openecraft_i18n::with_lang(lang, || openecraft_core::report_blocks::out_of_date_blocks(&prj, || analyse(&prj, &mut queries, None, list.of(&prj), |_, _, _| Vec::new(), &|_| {})));
                prj.report_blocks.iter().cloned().zip(states).collect::<Vec<_>>()
            };
            match &self.runner {
                Some(runner) => st.jobs.start(runner, (), openecraft_i18n::tr("Report blocks"), move |_: &Ctx| find()),
                None => st.states = find(),
            }
        }
        blocks.iter().map(|b| st.states.iter().any(|(of, stale)| of == b && *stale == Some(true))).collect()
    }

    fn reads_issues(&self, id: ReportId) -> bool {
        self.analysis.reports().iter().any(|r| r.name == id.as_str() && r.areas.contains(&Area::Issues))
    }

    /// Whether a command that prints, exports or generates from the tables of `ids` can run now without holding up
    /// the window: the analysis is of the project as it is now and has the tables ([`Analysis::report`] gives them at
    /// once). What is missing is asked for beside the window; the front end asks again after a later
    /// [`Session::refresh`]. Always true without a runner, where [`Session::analysis_now`] builds here, and for a
    /// report that is not there or failed beside the window (the command then shows why).
    pub fn reports_ready(&mut self, ids: &[ReportId]) -> bool {
        if self.runner.is_none() {
            return true;
        }
        // The pages of the report blocks that follow the project come after the last table made with the analysis.
        if self.opening.is_some() || self.awaiting.is_some() || !self.analysis_current() || !self.rebuilding.is_empty() || !self.making.is_over() {
            return false;
        }
        let an = self.analysis.id;
        let mut ready = true;
        for id in ids {
            if let Ok(mut st) = self.reports.lock() {
                if !st.wanted.contains(id) {
                    st.once.insert(*id);
                }
                if st.absent.contains(&(*id, an)) || st.failed.contains(&(*id, an)) {
                    continue;
                }
            }
            match self.report(*id) {
                // Not one that reads the issues: those of the checks still running would never reach a table held.
                Some(_) if self.reads_issues(*id) => {}
                Some(table) if self.report_current(*id) => self.analysis.hold_report(*id, table, openecraft_core::settings::stamp),
                _ => ready = false,
            }
        }
        if ready {
            if let Ok(mut st) = self.reports.lock() {
                for id in ids {
                    if st.once.remove(id) {
                        st.wanted.remove(id);
                    }
                }
            }
        }
        ready
    }

    /// [`Session::report`] gave `None` because the table is still being made (not because there is none).
    pub fn report_pending(&self, id: impl Into<ReportId>) -> bool {
        let id = id.into();
        self.runner.is_some() && self.reports.lock().is_ok_and(|st| !st.absent.contains(&(id, self.analysis.id)))
    }

    /// The table [`Session::report`] gives for `id` is of the analysis shown, which is of the project as it is now:
    /// what a click on a row may look up in the analysis.
    pub fn report_current(&self, id: impl Into<ReportId>) -> bool {
        let id = id.into();
        if self.runner.is_none() {
            return true;
        }
        self.analysis_current() && self.rebuilding.is_empty() && self.reports.lock().is_ok_and(|st| st.tables.get(&id).is_some_and(|(an, _)| *an == self.analysis.id))
    }

    /// Takes the report tables made beside the window; one that cannot be made there is made here the next time it is asked for.
    fn take_reports(&mut self) {
        let an = self.analysis.id;
        // Read with the page shown (`draw_analysis`): it is drawn from the analysis, which would compute the table here.
        let drawn = report_on(&self.prj, self.page);
        let Ok(st) = self.reports.get_mut() else { return };
        for (id, outcome) in st.jobs.finished() {
            let made_for = st.running.remove(&id).unwrap_or(0);
            match outcome {
                Outcome::Done(Some(table)) if made_for == an => {
                    st.tables.insert(id, (made_for, table.clone()));
                    if drawn == Some(id) {
                        tables::hold(&mut self.analysis, id, table);
                    }
                }
                Outcome::Done(None) => {
                    st.absent.insert((id, made_for));
                }
                Outcome::Done(_) | Outcome::Cancelled => {}
                Outcome::Failed(_) => {
                    st.failed.insert((id, made_for));
                }
            }
        }
    }

    /// Builds the analysis on this thread; with a `runner` only the structure (the views read its
    /// netlists), the checks, which read everything, find their issues on a copy beside the window and the
    /// issues of before stay until then.
    fn rebuild_here(&mut self, plugins: &Plugins, lang: openecraft_i18n::Lang, runner: Option<&Runner>) {
        self.rebuilding.cancel(&());
        self.rebuilding_for = None;
        self.drop_waiting_checks();
        self.results.rebuilt();
        let committed = self.all_committed();
        // The queries take what the edits since their last build changed, not the whole project.
        if let Some(rev) = self.cache_rev {
            self.cache.set_changes(self.history.changes_since(rev));
        }
        let before = ((self.threaded || self.elsewhere) && !std::mem::take(&mut self.route_here)).then(|| self.earlier_routing(false));
        // A cancel holds until the next change: a state seen again later (a language switched back) is checked.
        if self.checks_cancelled.is_some_and(|c| c != (self.history.rev, lang)) {
            self.checks_cancelled = None;
        }
        match runner {
            // The worker of the front end checks the project as it is now, unless its checks were cancelled.
            None if self.checks_elsewhere => {
                self.build_keeping_issues(plugins, before);
                if self.checks_cancelled.is_none() {
                    self.checks_wanted = Some((self.history.rev, lang));
                }
            }
            None => {
                let watch = crate::results::watch(&mut self.cache);
                self.analysis = analyse(&self.prj, &mut self.cache, before.as_ref(), plugins.reports_of(&self.prj), |p, a, q| plugins.check_in(q, p, a), &|_| {});
                self.results.checked(self.history.rev, watch.end(&mut self.cache, committed && !self.analysis.routes_pending));
                self.issues_of = Some((self.history.rev, lang));
            }
            Some(runner) => {
                self.build_keeping_issues(plugins, before);
                // The copy is taken after the build: the project has not changed since, so the build of the job
                // takes everything from the queries (no change to compute) and is quick.
                let mut queries = self.cache.clone();
                queries.set_changes(openecraft_core::changes::ChangeSet::default());
                let snapshot = (self.prj.clone(), queries, Some(self.analysis.routing.clone()));
                // No table is made beside the window for a build here.
                self.analysis_rev = self.history.rev;
                let checks = self.to_check(plugins, snapshot, committed, lang);
                self.check_beside(runner, checks, None);
            }
        }
        self.analysis_rev = self.history.rev;
        self.cache_rev = Some(self.history.rev);
        self.stale = false;
        self.analysis_lang = lang;
        self.shown_shape = Some(shape::of(&self.prj));
        self.adopt_tables(None);
        self.follow_report_blocks();
        if self.analysis.routes_pending && self.routing.is_none() && self.threaded {
            self.route_in_background();
        }
        // A runner that runs at once (no threads) has the issues ready now.
        self.take_checked(plugins);
    }

    /// Builds the analysis without its checks: the issues of before stay until the checks end,
    /// those that point at a place only while the places of the project are the same.
    fn build_keeping_issues(&mut self, plugins: &Plugins, before: Option<openecraft_core::routing3d::Routing>) {
        let shape = self.shown_shape;
        let issues = std::mem::take(&mut self.analysis.issues);
        self.analysis = analyse(&self.prj, &mut self.cache, before.as_ref(), plugins.reports_of(&self.prj), |_, _, _| Vec::new(), &|_| {});
        self.analysis.issues = issues;
        self.drop_misplaced(shape);
    }

    /// Builds the structure of the analysis on a worker of `runner` ([`Session::set_runner`]), for the
    /// revision and language of now, on a copy of the project and of the queries (with the change set since
    /// their last build). The frame shows the analysis it has until the build is adopted
    /// ([`Session::take_rebuilt`]), and only while the places the analysis names still hold the same
    /// objects ([`shape::of`]): after pages, devices or wires were added, deleted or reordered it shows an
    /// empty analysis, so that no reader looks up a place that is not there. A newer revision cancels the
    /// build before at its next step.
    fn rebuild_beside(&mut self, runner: &Runner, plugins: &Plugins, lang: openecraft_i18n::Lang) {
        let rev = self.history.rev;
        if self.rebuilding_for == Some((rev, lang)) && !self.stale {
            return;
        }
        // Taken before the shown analysis is emptied below: the interim routing of the build.
        let before = ((self.threaded || self.elsewhere) && !std::mem::take(&mut self.route_here)).then(|| self.earlier_routing(true));
        if self.analysis.id != 0 && self.shown_shape != Some(shape::of(&self.prj)) {
            self.kept_routing = Some(self.analysis.routing.clone());
            let mut empty = Analysis::default();
            // Those listed so far: the build asks for the reports of the project as it is now.
            empty.set_reports(self.analysis.reports().to_vec());
            let old = std::mem::replace(&mut self.analysis, empty);
            self.discard(old);
            self.shown_shape = None;
            self.issues_of = None;
        }
        self.stale = false;
        self.results.rebuilt();
        let committed = self.all_committed();
        // The checks and the reports of the analysis before read a state that is gone.
        self.stop_checks();
        self.stop_tables();
        let mut queries = phases::time("copy of the queries", || self.cache.clone());
        if let Some(from) = self.cache_rev {
            queries.set_changes(self.history.changes_since(from));
        }
        let (prj, reports) = (phases::time("copy of the project", || self.prj.clone()), plugins.report_list());
        let wanted: Vec<ReportId> = self.reports.lock().map(|r| r.wanted.iter().copied().collect()).unwrap_or_default();
        let drawn = reports_drawn(&self.prj, self.page, &wanted);
        // The issues shown until the checks of this build end: the tables that read them are made with them.
        let issues = if drawn.is_empty() { Vec::new() } else { self.analysis.issues.clone() };
        let job = move |ctx: &Ctx| -> Option<Rebuilt> {
            // Stops the build at its next step: the unwinding is caught below and is not a failure.
            let progress = |p: Progress| {
                if ctx.cancelled() {
                    std::panic::resume_unwind(Box::new(Stopped));
                }
                if p.done == 0 {
                    let at = Step::ALL.iter().position(|s| *s == p.step).unwrap_or(0);
                    ctx.progress(at as f32 / Step::ALL.len() as f32, p.step.title());
                }
            };
            let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                openecraft_i18n::with_lang(lang, || {
                    if ctx.cancelled() {
                        return None;
                    }
                    let mut analysis = phases::time("analysis", || analyse(&prj, &mut queries, before.as_ref(), reports.of(&prj), |_, _, _| Vec::new(), &progress));
                    let drawn = tables::Drawn::of(&prj, &mut analysis, issues, &drawn, lang);
                    let shape = phases::time("shape of the project", || shape::of(&prj));
                    // For the checks, which start from the queries as built.
                    let mut for_checks = phases::time("copy of the queries for the checks", || queries.clone());
                    for_checks.set_changes(openecraft_core::changes::ChangeSet::default());
                    let routing = phases::time("copy of the routing", || Some(analysis.routing.clone()));
                    Some(Rebuilt { analysis, cache: queries, rev, lang, shape, snapshot: (prj, for_checks, routing), committed, drawn })
                })
            }));
            match built {
                Ok(r) => r,
                Err(_) if ctx.cancelled() => None,
                Err(e) => std::panic::resume_unwind(e),
            }
        };
        self.rebuilding.start(runner, (), openecraft_i18n::tr("Analysing the project"), job);
        self.rebuilding_for = Some((rev, lang));
        // A runner that runs at once (no threads) has the analysis ready now.
        self.take_rebuilt(plugins);
    }

    /// Drops what the frame no longer needs (an analysis or the queries of a project of a thousand pages take
    /// longer to free than a frame may take) on a thread of its own where there is a runner, which is where
    /// there are threads; a thread that cannot be started drops it here.
    fn discard<T: Send + 'static>(&self, old: T) {
        if self.runner.is_none() {
            return drop(old);
        }
        let slot = Arc::new(Mutex::new(Some(old)));
        let handed = slot.clone();
        if std::thread::Builder::new().spawn(move || drop(handed.lock().ok().and_then(|mut o| o.take()))).is_err() {
            drop(slot.lock().ok().and_then(|mut o| o.take()));
        }
    }

    /// Takes the analysis built beside the window once it is ready: it is shown when it is of the revision
    /// and language of now (and the plugins did not change since), and its checks start once its tables are over
    /// ([`Session::start_checks`]). Its queries are kept either way, so that the next build compares only what changed after it.
    fn take_rebuilt(&mut self, plugins: &Plugins) {
        for (_, outcome) in self.rebuilding.finished() {
            match outcome {
                Outcome::Done(Some(mut r)) if !self.stale => {
                    // A build runs no checks: the results the checks kept since it started (a check job that ended
                    // meanwhile) are newer than those of its copy, so they stay, and its checks start from them.
                    *r.cache.checks_mut() = std::mem::take(self.cache.checks_mut());
                    *r.snapshot.1.checks_mut() = r.cache.checks_mut().clone();
                    let old = std::mem::replace(&mut self.cache, r.cache);
                    self.discard(old);
                    self.cache_rev = Some(r.rev);
                    if r.rev == self.history.rev && r.lang == openecraft_i18n::lang() {
                        let mut analysis = r.analysis;
                        analysis.issues = if self.shown_shape == Some(r.shape) {
                            std::mem::take(&mut self.analysis.issues)
                        } else {
                            // The last tables name places that may hold other objects now.
                            self.cache.forget_last_tables();
                            Vec::new()
                        };
                        let old = std::mem::replace(&mut self.analysis, analysis);
                        self.discard(old);
                        self.analysis_rev = r.rev;
                        self.analysis_lang = r.lang;
                        self.drop_waiting_checks();
                        self.checks_waiting = Some(Box::new(self.to_check(plugins, r.snapshot, r.committed, r.lang)));
                        self.adopt_tables(r.drawn);
                        self.shown_shape = Some(r.shape);
                        self.kept_routing = None;
                        phases::time("report blocks", || self.follow_report_blocks());
                        if self.analysis.routes_pending && self.routing.is_none() && self.threaded {
                            self.route_in_background();
                        }
                    }
                }
                // Cancelled, or invalidated since (the plugins changed, the 3D routing came): the next build does it.
                Outcome::Done(_) | Outcome::Cancelled => {}
                // Built here, where a failure shows.
                Outcome::Failed(_) => self.build_here = true,
            }
        }
        if self.rebuilding.is_empty() {
            self.rebuilding_for = None;
            // The build was not adopted and the analysis shown is current again (the language was switched there and back):
            // it lacks the tables, the pages of the report blocks and the checks that were stopped for the build.
            if (self.making.is_owed() || self.checks_owed) && self.analysis_current() {
                self.invalidate();
            }
        }
        self.take_tables();
        self.start_checks();
        self.take_checked(plugins);
    }

    /// Report blocks that follow the project get pages for the rows added or removed, in the undo step of
    /// the change (or the undo) that moved the rows: a step of their own would come back after every undo.
    /// The pages are typed ops (the ops of what `report_blocks::follow` did to a copy): joined to the last step when no
    /// edit is pending, otherwise kept open for the commit of that edit.
    /// Without the right to them the blocks stay out of date, and the reason is told. While the tables of the analysis are
    /// made they wait for the last one ([`Session::take_tables`]).
    fn follow_report_blocks(&mut self) {
        use openecraft_core::report_blocks::{report_pages, stays_out_of_date};
        if self.making.holds_back_blocks() {
            return;
        }
        const COMMAND: &str = "follow_report_blocks";
        // Read first: the project is copied only when a block gets pages, not after every edit (roadmap 1.2).
        let open = !self.prj.open.is_empty() || self.prj.writes() != self.committed_writes;
        if !openecraft_core::report_blocks::outdated_beside(&self.prj, &self.analysis, open) {
            // While an edit is open the groups of a page are not judged: the block may still stay out of date.
            if !open {
                self.pages_refused.remove(COMMAND);
            }
            return;
        }
        openecraft_core::engine::stats::cloned_project();
        let mut next = Project::clone(&self.prj);
        // A write is counted only for pages added or removed: one that changes nothing would hold back
        // the checks in a worker until a commit ([`Session::check_request`]).
        if openecraft_core::report_blocks::follow_beside(&mut next, &self.analysis, open) == 0 {
            return;
        }
        let ops: Vec<Op> = openecraft_core::engine::diff(&self.prj, &next).into_iter().map(Op::Typed).collect();
        if ops.is_empty() {
            return;
        }
        // Asked before they are written: taken back afterwards they would come again with the next analysis, and with an edit
        // still open its commit would take the edit back with them.
        if let Some(why) = self.following_refused(&next, COMMAND) {
            let pages = |p: &Project, block: &str| report_pages(p, Some(block)).into_iter().map(|i| (p.pages[i].id, p.pages[i].report.as_ref().map(|r| (r.group.clone(), r.first, r.rows, r.groups.clone())))).collect::<Vec<_>>();
            let reasons = next.report_blocks.iter().filter(|b| b.auto && pages(&self.prj, &b.name) != pages(&next, &b.name)).map(|b| stays_out_of_date(&b.name, &why)).collect();
            self.tell_pages_refused(COMMAND, reasons);
            return;
        }
        if open {
            _ = self.apply_ops(ops);
            return;
        }
        self.join_following(ops, COMMAND);
    }

    /// A step that follows from the one before and joins it: the event handlers answer that one only.
    fn track_following(&mut self, ops: Vec<Op>, command: &str) -> Result<bool, openecraft_core::engine::EngineError> {
        let before = self.history.state();
        self.history.told_only = true;
        let done = self.history.try_track_ops(&self.prj, ops, command);
        self.history.told_only = false;
        // What follows a batch is part of it.
        if self.batch_end.state == Some(before) {
            self.batch_end.state = Some(self.history.state());
        }
        done
    }

    /// Accepted messages stored by the key their finding had before its check named its objects
    /// ([`openecraft_core::issue::Issue::former_key`], roadmap 2.34) get the key it has now, and those
    /// stored by it are marked for file format 11 (`checks::follow_former_keys`), once the
    /// issues of the project as it is are known, in the undo step before (as the pages of report blocks
    /// do): a step of their own would come back after every undo.
    fn follow_former_keys(&mut self) {
        if self.prj.check_settings.accepted.is_empty() || !self.issues_current() || self.analysis_rev != self.history.rev {
            return;
        }
        // Called in every frame: the issues are read once.
        if self.keys_followed == self.issues_of {
            return;
        }
        self.keys_followed = self.issues_of;
        if !openecraft_core::checks::former_keys_to_follow(&self.prj, &self.analysis.issues) {
            return;
        }
        openecraft_core::engine::stats::cloned_project();
        let mut next = Project::clone(&self.prj);
        if openecraft_core::checks::follow_former_keys(&mut next, &self.analysis.issues) == 0 {
            return;
        }
        let ops: Vec<Op> = openecraft_core::engine::diff(&self.prj, &next).into_iter().map(Op::Typed).collect();
        // An edit still open takes them in its step.
        if ops.is_empty() || !self.prj.open.is_empty() || self.prj.writes() != self.committed_writes {
            if !ops.is_empty() {
                _ = self.apply_ops(ops);
            }
            return;
        }
        self.prj.changed();
        if self.prj.project.apply_step(&ops).is_err() {
            return;
        }
        match self.track_following(ops, "follow_former_keys") {
            Ok(true) => self.history.join_last(),
            Ok(false) => {}
            Err(_) => self.history.drop_uncommitted(&mut self.prj.project),
        }
    }

    /// The checks run beside the window ([`Session::set_runner`]): the front end tells it
    /// by `runner`; without one they run in `refresh`.
    pub fn set_runner(&mut self, runner: Option<Runner>) {
        self.runner = runner;
    }

    /// There is a runner for the checks ([`Session::set_runner`]).
    pub fn has_runner(&self) -> bool {
        self.runner.is_some()
    }

    /// The checks of the analysis shown are running beside the window: its issues are
    /// those of an earlier state until they end. Also while its report tables are made, for which the checks wait.
    pub fn checking(&self) -> bool {
        !self.checking.is_empty() || self.checks_waiting.is_some() || !self.rebuilding.is_empty() || !self.making.is_over() || self.checks_in_worker()
    }

    /// Without threads (the browser) the front end runs the checks in a worker, where they
    /// do not stop the window and are cancelled by stopping it: after an edit the analysis
    /// is built here without them, the issues before stay, and the front end sends
    /// [`Session::check_request`] to the worker and hands its answer to
    /// [`Session::checks_found`]. Switched off (the worker failed), a job not answered yet
    /// runs here. Ignored after the worker refused a job of this project
    /// ([`crate::worker::refused`]).
    pub fn check_elsewhere(&mut self, on: bool) {
        self.checks_offered = on;
        let on = on && !self.checks_refused;
        if self.checks_elsewhere == on {
            return;
        }
        self.checks_elsewhere = on;
        if !on && (self.checks_wanted.take().is_some() | self.checks_asked.take().is_some()) {
            self.invalidate();
        }
    }

    /// The checks of the analysis shown are to run in the worker or run there
    /// ([`Session::check_elsewhere`]): they are cancelled by stopping it.
    pub fn checks_in_worker(&self) -> bool {
        self.checks_wanted.is_some() || self.checks_asked.is_some()
    }

    /// The checks of the analysis shown are to run in the worker: the number of the job
    /// and its input ([`crate::worker::check_input`]) to send there, for the plugins and the
    /// language of now. A job sent before is of an earlier state: its answer is ignored.
    /// While the 3D routing is searched elsewhere the checks wait for the analysis built
    /// with it ([`Session::routing_found`]), so that the worker does not search it too, and
    /// while the project has writes not committed yet (a drag, a field being typed in), so
    /// that the worker checks the project the analysis was built of.
    pub fn check_request(&mut self, plugins: &Plugins) -> Option<(u64, String)> {
        let (rev, lang) = self.checks_wanted?;
        if !self.checks_elsewhere || self.awaiting.is_some() || (self.elsewhere && (self.analysis.routes_pending || self.asked.is_some())) {
            return None;
        }
        if self.prj.writes() != self.committed_writes || !self.prj.open.is_empty() {
            return None;
        }
        self.checks_wanted = None;
        if rev != self.history.rev || rev != self.analysis_rev || lang != self.analysis_lang || lang != openecraft_i18n::lang() {
            return None;
        }
        let Ok(input) = crate::worker::check_input(&self.prj, plugins, &self.cache, lang) else {
            self.check_here(plugins);
            return None;
        };
        static JOBS: AtomicU64 = AtomicU64::new(0);
        let job = JOBS.fetch_add(1, Ordering::Relaxed) + 1;
        self.checks_asked = Some((job, rev, lang));
        Some((job, input))
    }

    /// The job of [`Session::check_request`] is of another project than the one before
    /// (opened since): the worker stops the one it runs at once. Once per project.
    pub fn checks_of_another_project(&mut self) -> bool {
        std::mem::take(&mut self.checks_replaced)
    }

    /// The number of the job checking in the worker ([`Session::check_request`]).
    pub fn checks_asked(&self) -> Option<u64> {
        self.checks_asked.map(|(job, _, _)| job)
    }

    /// The answer of the worker to job `job` ([`Session::check_request`]): the issues it
    /// found ([`crate::worker::read_issues`]) replace those shown when they are of the analysis
    /// shown. A job that failed there runs here; one the worker refused
    /// ([`crate::worker::refused`]) too, and so do the checks of this project from then on.
    pub fn checks_found(&mut self, job: u64, answer: Result<String, String>, plugins: &Plugins) {
        let Some((asked, rev, lang)) = self.checks_asked else { return };
        if asked != job {
            return;
        }
        self.checks_asked = None;
        let shown = rev == self.analysis_rev && lang == self.analysis_lang;
        match answer.and_then(|text| crate::worker::read_issues(&text)) {
            Ok(mut issues) if shown => {
                issues.sort_by_key(|i| i.severity);
                self.analysis.issues = issues;
                self.issues_of = Some((rev, lang));
                self.follow_former_keys();
            }
            Ok(_) => self.drop_misplaced(self.shown_shape),
            Err(error) => {
                let now = (self.analysis_rev, self.analysis_lang);
                let wanted_now = self.checks_wanted == Some(now);
                if crate::worker::refused(&error) {
                    self.checks_refused = true;
                    self.checks_elsewhere = false;
                    self.checks_wanted = None;
                } else if wanted_now {
                    // The analysis shown was built again since: the worker checks it.
                    return;
                }
                if (shown || wanted_now) && self.analysis_current() {
                    self.checks_wanted = None;
                    self.check_here(plugins);
                }
            }
        }
    }

    /// The worker lost the job checking (it was stopped or started again): it is sent
    /// again if it is still of the analysis shown.
    pub fn checks_lost(&mut self) {
        if let Some((_, rev, lang)) = self.checks_asked.take() {
            if rev == self.analysis_rev && lang == self.analysis_lang {
                self.checks_wanted = Some((rev, lang));
            }
        }
    }

    /// Cancels the checks in the worker ([`Session::checks_in_worker`]; the front end stops
    /// it): the issues shown stay those of an earlier state until the next change checks
    /// the project again.
    pub fn cancel_checks(&mut self) {
        if self.checks_wanted.take().is_some() | self.checks_asked.take().is_some() {
            self.checks_cancelled = Some((self.analysis_rev, self.analysis_lang));
        }
        self.drop_misplaced(self.shown_shape);
    }

    /// Drops the issues that point at a place when they were found in a project of another
    /// shape than now (`shape`, [`shape::of`]): pages, devices or wires were added, deleted or
    /// reordered since, so their places may hold other objects.
    fn drop_misplaced(&mut self, shape: Option<u64>) {
        if shape != Some(shape::of(&self.prj)) {
            self.analysis.issues.retain(|i| i.target.is_none());
        }
    }

    /// A check run of a part of the project can bring the messages of that part up to date: the
    /// messages shown are of an earlier state (the checks were cancelled or still run) while the
    /// analysis shown is that of the project as it is now, no build runs and no edit is open.
    pub fn can_check_scoped(&self) -> bool {
        !self.issues_current()
            && self.analysis.id != 0
            && self.analysis_rev == self.history.rev
            && self.analysis_lang == openecraft_i18n::lang()
            && !self.stale
            && self.rebuilding_for.is_none()
            && !self.has_open_ops()
            && self.shown_shape == Some(shape::of(&self.prj))
    }

    /// A check run of a scope on the analysis shown (roadmap F15.3, `Plugins::check_run`): the
    /// messages of the scope are found again in the project as it is now, the others stay as the
    /// earlier state gave them (those pointing at a place only while the places are the same,
    /// [`Session::drop_misplaced`]). The messages stay marked as of an earlier state
    /// ([`Session::issues_current`]); the next check of the whole project replaces them all.
    /// False, changing nothing, when [`Session::can_check_scoped`] says no.
    pub fn check_scoped(&mut self, plugins: &Plugins, run: &openecraft_api::CheckRun) -> bool {
        if !self.can_check_scoped() {
            return false;
        }
        self.drop_misplaced(self.shown_shape);
        self.analysis.issues = plugins.check_run(&self.prj, &self.analysis, run, &self.analysis.issues);
        true
    }

    /// Runs the checks of the analysis shown here.
    fn check_here(&mut self, plugins: &Plugins) {
        // A way out after a failure: nothing of it is kept.
        self.results = Default::default();
        let mut issues = plugins.check_in(self.cache.checks_mut(), &self.prj, &self.analysis);
        issues.sort_by_key(|i| i.severity);
        self.analysis.issues = issues;
        self.issues_of = Some((self.analysis_rev, self.analysis_lang));
    }

    /// The issues shown were found in the analysis shown: false while its checks run or
    /// after they were cancelled, when they are those of an earlier state (or fewer), so
    /// that an accepted issue missing from them may still hold.
    pub fn issues_current(&self) -> bool {
        self.issues_of == Some((self.analysis_rev, self.analysis_lang))
    }

    /// The issues shown are of an earlier state and no check runs that brings the current
    /// ones (its checks were cancelled): the front ends mark them and offer to check again
    /// ([`Session::plugins_changed`]).
    pub fn issues_outdated(&self) -> bool {
        !self.issues_current() && !self.checking()
    }

    /// The ids of the accepted issues the checks no longer report; `None` while the issues
    /// shown are not those of the analysis shown ([`Session::issues_current`]): then it is not
    /// known whether an accepted issue is still reported.
    pub fn stale_accepted(&self) -> Option<Vec<String>> {
        self.issues_current().then(|| openecraft_core::checks::stale_accepted(&self.prj, &self.analysis.issues).into_iter().map(|a| a.id.clone()).collect())
    }

    /// Starts the checks of the analysis shown ([`Session::to_check`]). They cancel the checks of the analysis
    /// before and stop at their own next check once cancelled (a newer revision). `kept`: the project was just opened, with
    /// these results of its folder in the queries; what the checks find is written there.
    fn check_beside(&mut self, runner: &Runner, of: tables::ToCheck, kept: Option<KeptResults>) {
        let tables::ToCheck { snapshot: (prj, mut cache, before), checks, reports, rev, lang, committed, .. } = of;
        let job = move |ctx: &Ctx| {
            let mut checked = Checked { issues: Vec::new(), queries: CheckQueries::default(), rev, lang, noted: None };
            openecraft_i18n::with_lang(lang, || {
                if ctx.cancelled() {
                    return;
                }
                let an = analyse(&prj, &mut cache, before.as_ref(), reports, |_, _, _| Vec::new(), &|_| {});
                if ctx.cancelled() {
                    return;
                }
                let cancelled = || ctx.cancelled();
                let watch = kept.is_none().then(|| crate::results::watch(&mut cache));
                let Some(mut issues) = openecraft_api::run_checks_until(cache.checks_mut(), &checks, &prj, &an, &cancelled) else { return };
                issues.sort_by_key(|i| i.severity);
                checked.issues = issues;
                checked.noted = watch.map(|watch| watch.end(&mut cache, committed && !an.routes_pending));
                if let Some(kept) = kept {
                    kept.write(&mut cache);
                }
                checked.queries = std::mem::take(cache.checks_mut());
            });
            checked
        };
        self.checking.start(runner, (), openecraft_i18n::tr("Checking the project"), job);
    }

    /// Takes the issues the checks found beside the window once they are ready: they replace
    /// those of the analysis shown when they are of its revision and language (otherwise
    /// the analysis after is being checked). A check that failed beside the window runs here.
    fn take_checked(&mut self, plugins: &Plugins) {
        for (_, outcome) in self.checking.finished() {
            match outcome {
                Outcome::Done(c) => {
                    *self.cache.checks_mut() = c.queries;
                    if let Some(noted) = c.noted {
                        self.results.checked(c.rev, noted);
                    }
                    if c.rev == self.analysis_rev && c.lang == self.analysis_lang {
                        self.analysis.issues = c.issues;
                        self.issues_of = Some((c.rev, c.lang));
                    }
                }
                Outcome::Cancelled => {}
                // Run here, where a failure shows.
                // Only for the state shown; otherwise the next job does it.
                Outcome::Failed(_) if self.analysis_rev == self.history.rev && self.analysis_lang == openecraft_i18n::lang() => self.check_here(plugins),
                Outcome::Failed(_) => {}
            }
        }
    }

    /// The analysis needs a build: the language, the plugins or the project (revision)
    /// changed. The queries of the cache then take from the build what they have to
    /// compute again (an edit that is undone before the frame computes nothing).
    fn analysis_outdated(&self, lang: openecraft_i18n::Lang) -> bool {
        // A build beside the window that started for a stale analysis (plugins, routing) is not adopted yet.
        self.stale || self.analysis_lang != lang || self.analysis_rev != self.history.rev || self.rebuilding_for.is_some()
    }

    /// The routing the next build starts from: that of the analysis shown, or of the one that was emptied
    /// for a changed shape of the project (`keep`: a copy, the build beside the window is not adopted yet).
    fn earlier_routing(&mut self, keep: bool) -> openecraft_core::routing3d::Routing {
        if self.analysis.id == 0 {
            let kept = if keep { self.kept_routing.clone() } else { self.kept_routing.take() };
            return kept.unwrap_or_default();
        }
        if keep {
            self.analysis.routing.clone()
        } else {
            std::mem::take(&mut self.analysis.routing)
        }
    }

    /// The analysis is of the project and the language as they are now.
    pub fn analysis_current(&self) -> bool {
        !self.analysis_outdated(openecraft_i18n::lang())
    }

    /// The query databases of the analysis, for counters.
    pub fn queries(&self) -> &QueryDb {
        &self.cache
    }

    /// The value of a property as `properties::get` gives it; a block property is computed again
    /// only when something its format read changed since it was last asked for (roadmap 2.7 PR 7).
    pub fn block_value(&self, obj: &openecraft_core::properties::Object, key: &str) -> String {
        self.values().get(obj, key)
    }

    /// The values of the project as the front ends read them: block properties kept between
    /// edits ([`Session::block_value`]), synced with the project first and when a setting of this
    /// computer changed, which a format may show (`settings::stamp`, as the reports).
    /// A changed language is seen by `BlockValues::get` itself.
    pub fn values(&self) -> openecraft_core::block_format::queries::Reader<'_> {
        let generation = (self.prj.generation(), openecraft_core::settings::stamp());
        if self.block_values_gen.get() != Some(generation) {
            if let Ok(mut values) = self.block_values.try_borrow_mut() {
                values.sync(&self.prj);
                self.block_values_gen.set(Some(generation));
            }
        }
        openecraft_core::block_format::queries::Reader::kept(&self.prj, &self.block_values)
    }

    /// The block properties computed by [`Session::block_value`] since the project was opened.
    pub fn block_values_computed(&self) -> usize {
        self.block_values.borrow().computed()
    }

    /// Where the analysis of the project just opened is while it is built in the
    /// background: the editor shows it instead of the project.
    pub fn opening(&self) -> Option<Progress> {
        if self.awaiting.is_some() {
            return Some(Progress { step: Step::Routing, done: 0, total: 0 });
        }
        let o = self.opening.as_ref()?;
        Some(o.shared.lock().ok().map(|b| b.progress).unwrap_or(STARTED))
    }

    /// The front end shows the loading screen of [`Session::opening`] (fully drawn,
    /// not only laid out): without threads the build, which stops the window until it
    /// is done, runs at the next `refresh`, so that the screen stays meanwhile.
    pub fn opening_shown(&mut self) {
        self.shown = self.waiting.is_some();
    }

    /// Refreshes until the project just opened is analysed, as the window does while it
    /// shows the loading screen (benchmarks and tests that start from an open project).
    pub fn wait_opened(&mut self, plugins: &Plugins) {
        self.refresh(plugins, false);
        while self.opening().is_some() {
            self.opening_shown();
            std::thread::sleep(std::time::Duration::from_millis(10));
            self.refresh(plugins, false);
        }
    }

    /// Starts building the analysis of the project on another thread, or (without
    /// threads) has the next `refresh` build it once the loading screen was shown
    /// ([`Session::opening_shown`]).
    fn open_in_background(&mut self, checks: Vec<Check>, reports: ReportList) {
        // Without threads the build waits for the loading screen; the worker of the front end runs the checks.
        let checks_elsewhere = self.checks_elsewhere && !self.threaded;
        // With threads they run beside the window: the pages do not wait for them.
        let checks_after = self.threaded && self.runner.is_some();
        let checks = if checks_elsewhere || checks_after { Vec::new() } else { checks };
        let shared = Arc::new(Mutex::new(Built { progress: STARTED, result: None }));
        let (rev, lang) = (self.history.rev, openecraft_i18n::lang());
        let prj = self.prj.clone();
        let mut drawn = reports_drawn(&self.prj, self.page, &[]);
        let mut cache = std::mem::take(&mut self.cache);
        // The results kept in the project folder (roadmap 2.11), read and written by the job; those
        // of the project after its edits are written when it leaves the folder (`results_write`). A
        // folder of the browser has none, and is not read for it.
        let place = self.stored_at.as_deref().filter(|_| self.fs.is_none()).and_then(|m| self.folder(m).ok()).and_then(|folder| folder.results());
        let writer = self.cache_writer.clone();
        self.cache_rev = None;
        self.cancel_checking();
        self.rebuilding.cancel(&());
        self.rebuilding_for = None;
        let job = {
            let shared = shared.clone();
            move || {
                let progress = |p| {
                    if let Ok(mut b) = shared.lock() {
                        b.progress = p;
                    }
                };
                let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    openecraft_i18n::with_lang(lang, || {
                        let around = crate::results::around();
                        let kept = place.and_then(|place| crate::results::adopt(place, &prj, &mut cache));
                        let mut an = analyse(&prj, &mut cache, None, reports.of(&prj), |p, a, q| openecraft_api::run_checks_in(q, &checks, p, a), &progress);
                        let scanned = cache.scanned();
                        let mut kept = kept.map(|adopted| KeptResults { adopted, scanned, writer });
                        if checks_after {
                            // The tables of the issues wait for the checks.
                            drawn.retain(|id| !an.reports().iter().any(|r| r.name == id.as_str() && r.areas.contains(&Area::Issues)));
                        } else if let Some(kept) = kept.take() {
                            kept.write(&mut cache);
                        }
                        make_tables(&mut an, &prj, &drawn, || false);
                        let around = (around == crate::results::around()).then_some(around);
                        let after = checks_after.then_some(AfterOpen { prj, kept });
                        (an, cache, around, after)
                    })
                }));
                if let Ok(mut b) = shared.lock() {
                    b.result = Some(built.map_err(|_| ()));
                }
            }
        };
        if self.threaded {
            std::thread::spawn(job);
        } else {
            self.waiting = Some(Box::new(job));
            self.shown = false;
        }
        self.opening = Some(Opening { rev, lang, checks_elsewhere, checks_after, shared });
    }

    /// Takes the analysis built in the background once it is ready (or builds it,
    /// without threads, once the loading screen was shown). One built for an earlier
    /// state or language is dropped and the next `refresh` builds it again.
    fn take_opened(&mut self, plugins: &Plugins) {
        if std::mem::take(&mut self.shown) {
            if let Some(job) = self.waiting.take() {
                job();
            }
        }
        let Some(o) = &self.opening else { return };
        let Some(result) = o.shared.lock().ok().and_then(|mut b| b.result.take()) else { return };
        let (rev, lang, checks_elsewhere, checks_after) = (o.rev, o.lang, o.checks_elsewhere, o.checks_after);
        self.opening = None;
        match result {
            Ok((analysis, mut cache, around, after)) => {
                let queries = after.is_some().then(|| cache.clone());
                if checks_after {
                    // The findings the folder kept are those of the project as it was opened: only its own checks take them.
                    cache.checks_mut().take_found();
                }
                self.cache = cache;
                self.results = crate::results::Later::opened(around);
                self.cache_rev = Some(rev);
                if rev == self.history.rev && lang == openecraft_i18n::lang() {
                    self.analysis = analysis;
                    self.analysis_rev = rev;
                    self.stale = false;
                    self.analysis_lang = lang;
                    self.shown_shape = Some(shape::of(&self.prj));
                    self.replaced = false;
                    if let (Some(AfterOpen { prj, kept }), Some(mut queries), Some(runner)) = (after, queries, self.runner.clone()) {
                        queries.set_changes(openecraft_core::changes::ChangeSet::default());
                        let snapshot = (prj, queries, Some(self.analysis.routing.clone()));
                        let checks = self.to_check(plugins, snapshot, false, lang);
                        self.check_beside(&runner, checks, kept);
                    } else if checks_after {
                        // The runner went while the project was opened.
                        self.check_here(plugins);
                    } else if !checks_elsewhere {
                        self.issues_of = Some((rev, lang));
                    } else if self.checks_elsewhere {
                        self.checks_wanted = Some((rev, lang));
                    } else {
                        // The worker stopped meanwhile: the next build checks here.
                        self.invalidate();
                    }
                } else {
                    // Of another state or language: its routing is searched anew.
                    self.searched = false;
                }
            }
            // Built again here, where a failure shows.
            Err(_) => self.replaced = false,
        }
    }

    /// Searches the 3D routing of the project as it is now on another thread (see
    /// [`Session::refresh`]).
    fn route_in_background(&mut self) {
        let shared = Arc::new(Mutex::new(None));
        let (prj, mut cache, lang) = (self.prj.clone(), self.cache.clone(), openecraft_i18n::lang());
        let out = shared.clone();
        std::thread::spawn(move || {
            let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                openecraft_i18n::with_lang(lang, || cache.analyse(&prj));
                cache
            }));
            if let Ok(mut o) = out.lock() {
                *o = Some(built.map_err(|_| ()));
            }
        });
        self.routing = Some(shared);
    }

    /// Takes the 3D routing searched in the background once it is ready; the next
    /// `refresh` builds the analysis again with it (or, if the project changed in the
    /// meantime, searches again).
    fn take_routed(&mut self) {
        let Some(shared) = &self.routing else { return };
        let Some(result) = shared.lock().ok().and_then(|mut r| r.take()) else { return };
        self.routing = None;
        match result {
            Ok(cache) => self.cache.keep_routing(cache),
            Err(()) => self.route_here = true,
        }
        self.invalidate();
    }

    /// The 3D routing is being searched in the background or elsewhere.
    pub fn routing(&self) -> bool {
        self.routing.is_some() || self.asked.is_some()
    }

    /// What an analysis of the project as it is now needs on another thread (an
    /// export): the project, the cache and the reports and checks of `plugins`.
    pub fn snapshot(&self, plugins: &Plugins) -> Snapshot {
        Snapshot {
            prj: self.prj.clone(),
            cache: self.cache.clone(),
            checks: plugins.checks().cloned().collect(),
            reports: plugins.report_list(),
            lang: openecraft_i18n::lang(),
        }
    }

    /// The next `refresh` rebuilds the analysis (plugins changed).
    pub fn invalidate(&mut self) {
        self.stale = true;
    }

    /// The plugins were switched on or off, or the user asks to check again: the next
    /// `refresh` builds and checks the project, also after its checks were cancelled
    /// ([`Session::cancel_checks`]).
    pub fn plugins_changed(&mut self) {
        self.checks_cancelled = None;
        self.invalidate();
    }

    /// Takes back the last step and drops the edit still open. With no step to take back the open
    /// edit alone is dropped: the project goes back to the committed one. The current page stays
    /// inside the project: the panes drawn later in the frame read it (a page added by the step is gone).
    pub fn undo(&mut self) {
        if !self.prj.open.is_empty() && !self.history.can_undo() {
            self.drop_open();
        } else {
            self.prj.open.clear();
            // The history applies the step: not a write to compare at the next commit.
            self.prj.changed();
            let rev = self.history.rev;
            self.refused.extend(self.history.undo(&mut self.prj.project));
            self.keep_id_use(rev);
        }
        self.clamp_page();
    }

    /// Takes back what of the last step no other client changed since ([`History::undo_rest`], roadmap 3.15): the choice after
    /// an undo refused for their changes.
    pub fn undo_rest(&mut self) {
        if !self.can_undo_rest() {
            return;
        }
        self.prj.changed();
        self.refused.extend(self.history.undo_rest(&mut self.prj.project));
        self.clamp_page();
    }

    /// Whether [`Self::undo_rest`] has something to take back: no edit is open and others changed a part of the last step.
    pub fn can_undo_rest(&self) -> bool {
        !self.has_open_ops() && self.history.can_undo_rest()
    }

    /// Takes the newest step back for good, the redo steps as they were at `mark` ([`History::take_back_batch`]):
    /// a step made on trial that turned out not to be wanted (the symbols of a part put into the project to place it,
    /// then nothing placed). Gives whether there was one.
    pub fn take_back(&mut self, mark: openecraft_core::history::BatchMark) -> bool {
        self.prj.open.clear();
        self.prj.changed();
        let taken = self.history.take_back_batch(&mut self.prj.project, mark);
        self.clamp_page();
        taken
    }

    /// Applies the step taken back last again; the current page stays inside the project as in [`Self::undo`].
    pub fn redo(&mut self) {
        self.prj.open.clear();
        self.prj.changed();
        let rev = self.history.rev;
        self.refused.extend(self.history.redo(&mut self.prj.project));
        self.keep_id_use(rev);
        self.clamp_page();
    }

    /// What a commit would refuse because of working sections held by branches: made once per committed state.
    pub fn read_only(&self) -> Arc<openecraft_core::collab::ReadOnly> {
        let key = (self.history.state(), openecraft_i18n::lang());
        let mut kept = self.read_only.borrow_mut();
        match &*kept {
            Some((of, found)) if *of == key => found.clone(),
            _ => kept.insert((key, Arc::new(openecraft_core::collab::held::read_only(self.history.committed())))).1.clone(),
        }
    }

    /// Whether the items of page `page` may be changed: not released, not generated
    /// (reports, mounting layouts), not read only for this user (locked by another user
    /// of a shared project, a viewer).
    pub fn may_edit_page(&self, page: usize, read_only: bool) -> bool {
        self.prj.pages.get(page).is_some_and(|p| self.prj.page_editable(p)) && !read_only
    }

    /// Whether page `page` may be deleted: not the last one, not released, not locked
    /// by another user of a shared project.
    pub fn may_delete_page(&self, page: usize, locked_by_other: bool) -> bool {
        self.prj.pages.len() > 1 && self.prj.pages.get(page).is_some_and(|p| !p.locked) && !locked_by_other
    }

    /// What deleting page `page` loses: its items (a document page counts its file);
    /// an empty page is deleted without asking. For the delete command: it takes the drawn
    /// fields of the page.
    pub fn page_items(&self, page: usize) -> usize {
        self.page_items_with(page, |p| Some(p.graphics())).unwrap_or(0)
    }

    /// [`Self::page_items`] for painting (the confirmation of the delete): none while the drawn
    /// fields of the page are not loaded, so that it never waits.
    pub fn page_items_ready(&self, page: usize) -> Option<usize> {
        self.page_items_with(page, Page::graphics_ready)
    }

    fn page_items_with<'a>(&'a self, page: usize, drawn: impl FnOnce(&'a Page) -> Option<PageGraphics<'a>>) -> Option<usize> {
        let p = self.prj.pages.get(page)?;
        // Every drawn field, from the one list of them, so that a new one is counted too.
        let (document, shapes, dimensions, images, ref_drawings) = drawn(p)?.parts();
        let drawn = usize::from(document.is_some()) + shapes.len() + dimensions.len() + images.len() + ref_drawings.len();
        Some(drawn + p.symbols.len() + p.wires.len() + p.texts.len() + p.conn_defs.len() + p.cable_defs.len() + p.junctions.len() + p.macro_boxes.len() + p.structure_boxes.len() + p.regions.len())
    }
}

/// The project and what its analysis needs, taken to another thread
/// ([`Session::snapshot`]).
pub struct Snapshot {
    pub prj: Project,
    cache: QueryDb,
    checks: Vec<Check>,
    pub reports: ReportList,
    lang: openecraft_i18n::Lang,
}

impl Snapshot {
    /// The query databases the analysis of the snapshot runs on.
    pub fn queries(&self) -> &QueryDb {
        &self.cache
    }

    /// The analysis of the project with the reports and the issues of the checks, in
    /// the language of the editor when the snapshot was taken.
    pub fn analyse(&mut self) -> Analysis {
        let Snapshot { prj, cache, checks, reports, lang } = self;
        openecraft_i18n::with_lang(*lang, || analyse(prj, cache, None, reports.of(prj), |p, a, q| openecraft_api::run_checks_in(q, checks.iter(), p, a), &|_| {}))
    }
}

/// The 3D routing of a project (as JSON) in a language, for the analysis of the same
/// project elsewhere ([`Session::await_routing`], [`Session::routing_found`]): the
/// worker of a web page runs it, where a search would stop the page.
/// `prebuilt`: a routing of the project from the build of the page (none: empty); it
/// is taken instead of a search if it is of the wiring of the project.
pub fn search_routing(project: &str, lang: &str, prebuilt: &str) -> Result<String, String> {
    let prj = Project::read_json(project)?;
    let lang = openecraft_i18n::Lang::from_code(lang).ok_or_else(|| openecraft_i18n::tr_fmt!("Unknown language: {}", lang))?;
    let mut cache = QueryDb::default();
    if !prebuilt.is_empty() {
        // One that cannot be read is searched.
        let _ = cache.adopt_routing(prebuilt);
    }
    openecraft_i18n::with_lang(lang, || cache.analyse(&prj));
    cache.routing_searched().ok_or_else(|| openecraft_i18n::tr("Loading…").to_string())
}

/// The analysis of `prj` with the reports and the issues `check` finds, telling
/// `progress` each step; with `before`, the 3D routing is not searched
/// ([`QueryDb::analyse_kept`]).
pub fn analyse(prj: &Project, cache: &mut QueryDb, before: Option<&openecraft_core::routing3d::Routing>, reports: impl IntoIterator<Item = Report>, check: impl Fn(&Project, &Analysis, &mut openecraft_core::ext::CheckQueries) -> Vec<Issue>, progress: &(dyn Fn(Progress) + Sync)) -> Analysis {
    let mut an = match before {
        Some(before) => cache.analyse_kept_progress(prj, before, progress),
        None => cache.analyse_progress(prj, progress),
    };
    an.set_reports(reports);
    progress(Progress { step: Step::Checks, done: 0, total: 0 });
    an.issues = check(prj, &an, cache.checks_mut());
    an.issues.sort_by_key(|i| i.severity);
    an
}

/// The question before an action drops unsaved changes (a new or opened project,
/// closing the window): the action waits for the answer, after Save until the save
/// has finished.
#[derive(Debug)]
pub struct Guard<A> {
    pending: Option<A>,
    saving: bool,
    /// The last save of the question ended with changes left (cancelled or failed).
    pub not_saved: bool,
}

impl<A> Default for Guard<A> {
    fn default() -> Self {
        Guard { pending: None, saving: false, not_saved: false }
    }
}

impl<A> Guard<A> {
    /// The action runs now (returned) unless it would drop unsaved changes: then it
    /// waits for the answer.
    pub fn request(&mut self, dirty: bool, action: A) -> Option<A> {
        if !dirty {
            return Some(action);
        }
        self.pending = Some(action);
        self.saving = false;
        self.not_saved = false;
        None
    }

    /// The action waiting for the answer.
    pub fn pending(&self) -> Option<&A> {
        self.pending.as_ref()
    }

    /// Discard: the waiting action runs.
    pub fn discard(&mut self) -> Option<A> {
        self.saving = false;
        self.pending.take()
    }

    pub fn cancel(&mut self) {
        self.pending = None;
        self.saving = false;
    }

    /// Save was chosen: the action waits for the save.
    pub fn save(&mut self) {
        self.saving = self.pending.is_some();
        self.not_saved = false;
    }

    /// A save is running for the question.
    pub fn saving(&self) -> bool {
        self.saving
    }

    /// Call after a save attempt and every frame while saving (`busy`: a save on a
    /// server is still running). Returns the action once the project is clean; a save
    /// that ended with changes left keeps the question open.
    pub fn after_save(&mut self, dirty: bool, busy: bool) -> Option<A> {
        if !self.saving {
            return None;
        }
        if !dirty {
            self.saving = false;
            return self.pending.take();
        }
        if !busy {
            self.saving = false;
            self.not_saved = true;
        }
        None
    }
}

fn first_schematic(prj: &Project) -> usize {
    prj.pages.iter().position(|p| p.kind == PageKind::Schematic).unwrap_or(0)
}

mod folding;
mod reading;
mod saving_as;
mod settling;
mod tables;
use tables::make_tables;
mod taking;
mod telling;
mod local;

/// The author the revision lines of library items name: the identity the user set
/// (`settings::IDENTITY`, Settings › General), else the login name.
pub fn default_author() -> String {
    openecraft_core::settings::identity_or(&openecraft_core::store::history::login_name())
}

/// The writer of the revision lines of the editor's project, naming [`default_author`].
fn editor_writer() -> Writer {
    let mut w = Writer::editor();
    w.author = default_author();
    w
}

/// Syncs the ids of the devices: of what the edit changed where the ids in use were counted before it, else of the whole
/// project ([`Project::sync_device_ids`]), counted.
fn sync_ids(prj: &mut Project, used: &mut Option<CountedIds>) {
    if used.as_mut().is_some_and(|u| prj.sync_ids_of(&mut u.used)) {
        debug_assert!(prj.device_ids_current(), "an edit left device ids to sync");
        return;
    }
    *used = None;
    openecraft_core::engine::stats::synced_ids();
    prj.sync_device_ids();
}

/// `op` changes what pages hold or what the sync of the ids makes of them (the ids of devices, undefined structure levels, the counter of ids).
fn follows_pages(op: &Op) -> bool {
    match op {
        Op::Typed(TypedOp::DeviceId { .. }) => true,
        Op::Typed(TypedOp::SetField { before, after }) => matches!((&**before, &**after), (FieldValue::next_id(_), _)) || matches!((&**before, &**after), (FieldValue::structures(a), FieldValue::structures(b)) if a.same_content(b)),
        op => openecraft_core::engine::op::on_page(op),
    }
}

/// `op` moves, turns or mirrors a symbol, or moves a wire, a definition point or a junction as the wires at a moved symbol
/// do: it gives no device, name or structure level and takes none away.
fn only_moves(op: &Op) -> bool {
    use openecraft_core::engine::{Object, PropRef};
    use openecraft_core::model::{ConnDef, Junction, Wire};
    // A cable named by its text alone (an op of another program) is bound by the sync.
    let bound = |cable: &str, id: Option<u64>| cable.is_empty() || id.is_some();
    match op {
        Op::Typed(TypedOp::SetProp { prop, .. }) => matches!(prop, PropRef::SymbolPos | PropRef::SymbolRot | PropRef::SymbolMirror),
        Op::Typed(TypedOp::Update { before, after, .. }) => match (before, after) {
            (Object::Wire(a), Object::Wire(b)) => bound(&b.cable, b.cable_ref.id()) && Wire { a: b.a, b: b.b, bend: b.bend, ..(**a).clone() } == **b,
            (Object::ConnDef(a), Object::ConnDef(b)) => bound(&b.cable, b.cable_ref.id()) && ConnDef { pos: b.pos, t: b.t, ..(**a).clone() } == **b,
            (Object::Junction(a), Object::Junction(b)) => Junction { pos: b.pos, ..(**a).clone() } == **b,
            _ => false,
        },
        _ => false,
    }
}

pub mod branches;
mod library_files;
mod switching;
pub use library_files::{LibraryFiles, LIBRARY_FILES};
pub use reading::KeptRead;
pub use saving_as::{Known, LastLook, WriteFile};

#[cfg(any(test, feature = "test-support"))]
mod test_support;
#[cfg(any(test, feature = "test-support"))]
pub use test_support::TestEdit;

#[cfg(test)]
mod tests;
