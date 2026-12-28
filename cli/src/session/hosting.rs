//! A run of the MCP server as the host of its project folder (plan 3.26 PR 5c,
//! `docs/architecture/collaboration.md`, "Several programs on one computer"): an MCP server
//! that opens a folder no other program hosts holds it as the editor does
//! (`openecraft_core::store::local::Host`). Every step of the run is a line of a journal of
//! its own at once, and the files follow in a fold: after a while without a step, after a
//! longer while of steps that keep coming, when another program asks for it, on a save and
//! when the run ends. The requests of the other programs (a command line run or a second MCP
//! server that joins it, an editor that follows it as a guest, the pre-commit hook of git)
//! are answered between the tool calls ([`Session::serve_clients`], `mcp::serve`); one that
//! arrives during a tool call is answered after it. When the run ends it answers the guests
//! of this program, folds and lets go of the folder, which a guest then takes over; a run
//! that is killed leaves its journal, which the next host replays.
//!
//! A one-shot command line run never hosts: it writes the folder before it ends, so a host
//! would only make the next program wait for it ([`Session::hosts`]).

use super::{join_host, let_in_wait, step_txn, with_origin, Session};
use openecraft_core::engine::{self, Op, Txn, TypedOp};
use openecraft_core::fsys::{self, Native};
use openecraft_core::model::Project;
use openecraft_core::store::journal::{self, Journal};
use openecraft_core::store::share::{self, peer::{JoinRequest, Role}};
use openecraft_core::store::{fold, layout, local, replay, FolderStore, ProjectFolderStore, ProjectStore};
use openecraft_i18n::{tr, tr_fmt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The fold times of decision 2 of plan 3.26: after 2 s without a step, after at most 10 s of steps that keep coming.
pub(super) const FOLD_TIMES: (Duration, Duration) = (Duration::from_secs(2), Duration::from_secs(10));
/// The wait before a failed fold is tried again, doubled after each failure up to the most.
const RETRY: Duration = Duration::from_secs(1);
const RETRY_MAX: Duration = Duration::from_secs(30);
/// How often a fold is repeated for files another program keeps changing ([`Session::fold_now`]).
const FOREIGN_TRIES: usize = 3;
/// How long a host that ends answers the guests of this program at most.
const LAST_ANSWERS: Duration = Duration::from_secs(10);

/// The folder of the manifest `manifest` as a full path: a manifest named without its folder
/// (opened from inside the project folder) is in the current one.
fn folder_of(manifest: &Path) -> Option<PathBuf> {
    let dir = manifest.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    Some(crate::mcp::resolve(dir))
}

/// The folder this run hosts: its journal and the listener for the other programs.
pub(crate) struct Hosting {
    journal: Journal,
    host: local::Host,
    dir: PathBuf,
    /// The number of the last step of the log of the history handed to the journal.
    journaled: u64,
    /// When the first step the files lack and the last step were journaled.
    unfolded_since: Option<Instant>,
    last_edit: Instant,
    /// After a failed fold: when it is tried again and how many failed in a row.
    retry: Option<(Instant, u32)>,
    /// A step the journal refused: the files take it at the next chance.
    urgent: bool,
    /// The fold would raise the folder to the newest file format without consent
    /// ([`Session::not_written`]): not tried until another step, a save or a request.
    held: bool,
    /// The original is beside the folder already: the fold that raises it failed after the copy.
    kept: bool,
    /// The requests to join the agent was told of: it answers these, no others.
    told: Vec<JoinRequest>,
}

impl Session {
    /// Hosts the project folder of the open project when this run may host
    /// ([`Session::hosts`]) and no other program does; `journaled` is the last step of the
    /// history the folder or a host before has. A folder of an older format, which is not
    /// written without consent, is not hosted, nor one while the run works on a branch of it. When another program took the folder
    /// meanwhile, the run joins it as on opening.
    pub(super) fn host_folder(&mut self, journaled: u64) {
        if !self.hosts || self.branch.is_some() || self.hosting.is_some() || self.host.is_some() || self.older.is_some() {
            return;
        }
        let Some(manifest) = self.path.clone().filter(|p| layout::is_manifest(p) && p.is_file()) else { return };
        let (Some(dir), Some(prj)) = (folder_of(&manifest), &self.project) else { return };
        let Ok(mut journal) = Journal::open(fsys::native(), &dir, prj.client) else { return };
        journal.set_author(&self.writer.author);
        let wake = self.wake.clone().unwrap_or_else(|| Arc::new(|| {}));
        match local::Host::start(fsys::native(), &dir, journal.client(), journal.session(), journal.seq(), "mcp", wake) {
            Ok(Some(host)) => {
                if let Some((_, before)) = self.approvals_before.take().filter(|(of, _)| *of == dir) {
                    host.approvals().take_editors(&before);
                }
                // The files lack what was replayed or registered on reading: the first fold writes it.
                let unfolded = self.project != self.saved;
                let now = Instant::now();
                self.hosting = Some(Hosting { journal, host, dir, journaled, unfolded_since: unfolded.then_some(now), last_edit: now, retry: None, urgent: false, held: false, kept: false, told: Vec::new() });
                if unfolded {
                    self.hold_fold();
                }
            }
            Ok(None) => {
                drop(journal);
                if let Ok(Some(host)) = join_host(&manifest, let_in_wait(self.origin)) {
                    if let Err(why) = &host {
                        self.warnings.push(why.clone());
                    }
                    self.host = Some(host);
                    self.sent = journaled;
                }
            }
            Err(_) => {}
        }
    }

    /// Hosts the folder again after the run worked on a branch of it ([`Session::leave_branch`]). Another
    /// program may have opened and changed the folder meanwhile: it is asked to fold first, as on
    /// opening, and when the files are not those the run left, or lack lines of a journal, the project is read
    /// again. Files that cannot be read leave the folder without a host.
    pub(super) fn host_again(&mut self) {
        if !self.hosts || self.host.is_some() {
            return;
        }
        let Some(path) = self.path.clone().filter(|p| layout::is_manifest(p)) else { return };
        let host = match join_host(&path, let_in_wait(self.origin)) {
            Ok(host) => host,
            // Hosted by a program whose session file cannot be read: nothing is written beside it.
            Err(why) => {
                self.warnings.push(why.clone());
                self.host = Some(Err(why));
                return;
            }
        };
        match self.files_as_left(&path, host.is_none()) {
            Ok(true) => {
                if let Some(host) = host {
                    if let Err(why) = &host {
                        self.warnings.push(why.clone());
                    }
                    self.host = Some(host);
                    self.sent = self.last_step();
                }
                self.host_folder(self.last_step());
            }
            Ok(false) => {
                let raise = self.raise;
                // The conflicts of the replay the user has not decided are not in the files.
                let (waiting, before) = (std::mem::take(&mut self.replay_conflicts), self.project.clone());
                match self.open_read(&path.to_string_lossy(), raise.unwrap_or(super::Upgrade::Ask)) {
                    Ok(_) => {
                        if let (Some(before), Some(now)) = (&before, &self.project) {
                            let found = std::mem::take(&mut self.replay_conflicts);
                            self.replay_conflicts = openecraft_session::conflicts::join(waiting, found, before, now);
                        }
                        // The consent to the newest file format is for the folder.
                        self.raise = raise;
                        self.hold_fold();
                        self.warnings.push(tr("Another program changed the project while the tools worked on a branch: it was read again").to_string());
                    }
                    Err(why) => {
                        // The project stays as it was left, beside a host as one that does not answer.
                        self.replay_conflicts = waiting;
                        self.host = host.map(|_| Err(why.clone()));
                        self.warnings.push(why);
                    }
                }
            }
            Err(why) => {
                self.host = host.map(|_| Err(why.clone()));
                self.warnings.push(why);
            }
        }
    }

    /// Whether the files of the folder of `path` hold the project as it was last written here and,
    /// when no program hosts it (`alone`), no journal lines wait for a replay but those this run
    /// replayed on opening. What a working copy only counts for itself is no difference. `path` may be a split project too.
    pub fn files_as_left(&self, path: &Path, alone: bool) -> Result<bool, String> {
        let mut disk = if layout::is_manifest(path) { ProjectFolderStore::open(path)?.load()? } else { FolderStore::open(path)?.load()? }.project;
        if alone && super::replay_journal(path, &mut disk).is_some_and(|(_, r)| self.replayed.as_ref().is_none_or(|(segments, _)| *segments != r.segments)) {
            return Ok(false);
        }
        disk.normalize();
        openecraft_core::line::migrate(&mut disk);
        let Some(saved) = &self.saved else { return Ok(false) };
        disk.go_on_as(&saved.working_copy());
        let own = |op: &TypedOp| matches!(op, TypedOp::SetField { after, .. } if matches!(after.name(), "client" | "clients" | "next_id" | "format"));
        Ok(engine::diff(saved, &disk).iter().all(own))
    }

    /// Whether this run hosts its project folder for the other programs on this computer.
    #[cfg(test)]
    pub fn is_host(&self) -> bool {
        self.hosting.is_some()
    }

    /// Wakes the loop of the MCP server when another program asks something, so that it
    /// answers between the tool calls ([`Session::serve_clients`]). Set before a folder is hosted.
    pub fn set_wake(&mut self, wake: local::Wake) {
        self.wake = Some(wake);
    }

    /// Hands the steps of the history not journaled yet to the journal and the guests: on
    /// the disk first, since a guest acts on them and the agent is told they are done before
    /// a fold (once per tool call, unlike the editor, which does not wait per edit). A line the
    /// journal refuses, or a flush that failed, makes the guests read the files again.
    pub(super) fn journal_steps(&mut self) {
        let (Some(hosting), Some(h)) = (&mut self.hosting, &self.history) else { return };
        let entries = h.log().entries();
        let last = entries.last().map_or(0, |e| e.seq);
        // The log starts anew with a replacement.
        if last < hosting.journaled {
            hosting.journaled = 0;
        }
        let fresh: Vec<Txn> = entries.iter().filter(|e| e.seq > hosting.journaled).map(step_txn).collect();
        if fresh.is_empty() {
            return;
        }
        hosting.journaled = last;
        let (mut recorded, mut refused) = (Vec::new(), false);
        for txn in fresh {
            // A line of whole fields holds their names only: the files take their values at once.
            refused |= txn.ops.iter().any(|op| !matches!(op, Op::Typed(t) if !t.is_whole_objects()));
            match hosting.journal.record(&txn) {
                Ok(seq) => recorded.push((seq, hosting.journal.told(txn))),
                // Kept by a fold at once.
                Err(_) => refused = true,
            }
        }
        if refused || hosting.journal.flush().is_err() {
            hosting.host.reset(hosting.journal.seq());
        } else {
            for (seq, txn) in &recorded {
                hosting.host.publish(*seq, txn);
            }
        }
        let now = Instant::now();
        hosting.unfolded_since.get_or_insert(now);
        hosting.last_edit = now;
        hosting.urgent |= refused;
        // A new step tries a failed fold again at once.
        if let Some((at, _)) = &mut hosting.retry {
            *at = now;
        }
        self.hold_fold();
    }

    /// Whether the next fold waits for the consent to the newest file format.
    fn hold_fold(&mut self) {
        let held = self.not_written().is_some();
        if let Some(h) = &mut self.hosting {
            h.held = held;
        }
    }

    /// How long until the next fold is due; none when the files lack nothing or the fold
    /// waits for consent. At once while the journal cannot write its lines or refused one.
    pub fn fold_due_in(&self) -> Option<Duration> {
        let h = self.hosting.as_ref()?;
        let since = h.unfolded_since.filter(|_| !h.held)?;
        let now = Instant::now();
        if let Some((at, _)) = h.retry {
            return Some(at.saturating_duration_since(now));
        }
        if h.urgent || h.journal.is_read_only() {
            return Some(Duration::ZERO);
        }
        let at = (h.last_edit + self.fold_times.0).min(since + self.fold_times.1);
        Some(at.saturating_duration_since(now))
    }

    /// Between two tool calls and while the agent thinks: answers the other programs and
    /// folds when it is time. What the user is to hear of it: why a fold failed (it is tried
    /// again later), files another program changed meanwhile.
    pub fn between_calls(&mut self) -> Vec<String> {
        let before = self.warnings.len();
        self.serve_clients();
        // A computer of another user waits for the agent's user: told once.
        if let Some(h) = &mut self.hosting {
            let pending = h.host.approvals().pending(openecraft_core::uuid::now_ms());
            // One answered and asked again, or as an editor after a reader, is told again.
            h.told.retain(|told| pending.iter().any(|r| r.is(told)));
            for request in pending {
                if h.told.iter().any(|told| request.is(told)) {
                    continue;
                }
                self.warnings.push(join_notice(&request));
                h.told.push(request);
            }
        }
        if self.fold_due_in() == Some(Duration::ZERO) {
            if let Err(why) = self.fold() {
                self.warnings.push(tr_fmt!("The changes are kept in the operation journal and written to the files of the project later: {}", why));
            }
        }
        self.warnings.drain(before..).collect()
    }

    /// The requests to join the folder this run hosts that wait for the user
    /// ([`share::peer::Approvals`]), or the one another program of this user hosts (an MCP server,
    /// which has no window: its user answers here). The agent is told of them with it.
    pub fn join_requests(&mut self) -> Result<Vec<JoinRequest>, String> {
        if let Some(h) = &mut self.hosting {
            h.told = h.host.approvals().pending(openecraft_core::uuid::now_ms());
            return Ok(h.told.clone());
        }
        match &self.host {
            Some(Ok(client)) => client.join_requests().map_err(|e| e.to_string()),
            Some(Err(why)) => Err(why.clone()),
            None => Ok(Vec::new()),
        }
    }

    /// Lets in (`approve`) or keeps out the computer whose request shows `code`; false when none
    /// waits with it. The code only finds the request, which is answered itself: never one that
    /// came after the agent was told.
    pub fn answer_join(&mut self, code: &str, approve: bool) -> Result<bool, String> {
        let found = |requests: &[JoinRequest]| requests.iter().find(|r| share::peer::same_code(&r.code, code)).cloned();
        let now = openecraft_core::uuid::now_ms();
        if let Some(h) = &self.hosting {
            let approvals = h.host.approvals();
            return Ok(found(&h.told).is_some_and(|shown| if approve { approvals.approve(&shown, now) } else { approvals.deny(&shown, now) }));
        }
        let Some(shown) = found(&self.join_requests()?) else { return Ok(false) };
        let Some(Ok(client)) = &self.host else { return Ok(false) };
        client.answer_join(shown, approve).map_err(|e| e.to_string())
    }

    /// Folds what the files lack now; the last folded number. Nothing to fold writes nothing. A
    /// fold that met files another program changed makes the changes of the run on them again
    /// ([`Session::read_foreign`]): folded too before the files count as current.
    pub fn fold_now(&mut self) -> Result<u64, String> {
        self.journal_steps();
        let Some(h) = &self.hosting else { return Ok(0) };
        if h.unfolded_since.is_none() {
            return journal::folded_seq(&Native, &h.dir).map_err(|e| openecraft_i18n::io_error(&e));
        }
        for _ in 0..FOREIGN_TRIES {
            let seq = self.fold()?;
            if self.hosting.as_ref().is_none_or(|h| h.unfolded_since.is_none()) {
                return Ok(seq);
            }
        }
        Err(tr("The changes could not be written to the files of the project").to_string())
    }

    /// Writes the files of what changed since the last fold with the last folded number of
    /// the journal, then drops the folded segments (their lines go to the history of the
    /// folder) and those replayed on opening. A failure is tried again after a wait.
    pub(super) fn fold(&mut self) -> Result<u64, String> {
        self.journal_steps();
        let Some(h) = &mut self.hosting else { return Ok(0) };
        // Every line of the steps folded is in the journal before its number is.
        h.journal.new_segment();
        _ = h.journal.flush();
        let (client, session, dir) = (h.journal.client(), h.journal.session().to_string(), h.dir.clone());
        // Below the lines of another program that has the folder open: they are not in these files.
        let floor = journal::live_floor(&Native, &dir, Some((client, &session)));
        let seq = floor.map_or(h.journal.seq(), |first| h.journal.seq().min(first - 1));
        let before = self.saved.clone();
        let done = self.write_folded(seq);
        let Some(h) = &mut self.hosting else { return done.map(|_| seq) };
        match done {
            // The folded number stayed and no line goes: a kill, or files that cannot be read, lose nothing.
            Ok(foreign) if foreign > 0 => match self.read_foreign(foreign, before.as_ref()) {
                Ok(()) => Ok(seq),
                Err(e) => {
                    self.saved = before;
                    self.retry_fold();
                    Err(e)
                }
            },
            Ok(_) => {
                h.unfolded_since = None;
                h.retry = None;
                h.urgent = false;
                (h.held, h.kept) = (false, false);
                journal::drop_folded(&Native, &dir, client, &session, seq);
                if let Some((segments, _)) = self.replayed.take() {
                    replay::drop_replayed(&Native, &dir, &segments, seq);
                }
                // The folded lines are the history of the folder: the run keeps none of its own for them.
                self.historied = self.last_step();
                self.forget_parts_index();
                Ok(seq)
            }
            Err(e) => {
                self.retry_fold();
                Err(e)
            }
        }
    }

    /// The next try of a fold that failed waits longer every time.
    fn retry_fold(&mut self) {
        if let Some(h) = &mut self.hosting {
            let failed = h.retry.map_or(0, |(_, n)| n);
            let wait = RETRY.saturating_mul(1 << failed.min(5)).min(RETRY_MAX);
            h.retry = Some((Instant::now() + wait, failed + 1));
        }
        self.hold_fold();
    }

    /// Files another program changed meanwhile (a hand edit, `fmt`, a checkout of git) were
    /// kept by the fold, without the changes made here to them: the project is read again
    /// from the files, and what was changed here since `before` (the project of the last fold) is
    /// made again on it as one step, which the next fold writes; where both changed one value the
    /// files keep theirs. The guests read the files again too. Files that cannot be read change
    /// nothing here and are an error: the fold is tried again.
    fn read_foreign(&mut self, foreign: usize, before: Option<&Project>) -> Result<(), String> {
        let path = self.path.clone().ok_or_else(super::no_project)?;
        let loaded = ProjectFolderStore::open(&path)?.load()?;
        let mine = before.cloned().zip(self.project.clone());
        // The conflicts `take_replayed` has not decided yet wait on.
        let waiting = std::mem::take(&mut self.replay_conflicts);
        // The folder stays hosted: the project is replaced under it.
        let (hosting, replayed, raise) = (self.hosting.take(), self.replayed.take(), self.raise);
        // The lines in the journal are the history of the steps so far.
        self.historied = self.last_step();
        self.replace_tracked(loaded.project, Some(path), None);
        self.changed = loaded.changed;
        // The consent to the newest file format is for the folder, not for this reading of it.
        (self.hosting, self.replayed, self.raise) = (hosting, replayed, raise);
        let last = self.last_step();
        if let Some(h) = &mut self.hosting {
            // The project read is no step of the journal: the files hold it.
            h.journaled = last;
            h.host.reset(h.journal.seq());
            (h.retry, h.urgent) = (None, false);
        }
        let seq = self.hosting.as_ref().map_or(0, |h| h.journal.seq());
        let mut found = 0;
        if let (Some(h), Some(prj), Some((before, now))) = (&mut self.history, &mut self.project, mine) {
            let (next, report) = replay::redo(prj, &before, &now, seq);
            let changed = report.changed();
            found = report.conflicts.len();
            self.replay_conflicts = openecraft_session::conflicts::join(waiting, report.conflicts, &now, &next);
            h.told_only = true;
            let tracked = changed && with_origin(h, self.origin, |h| h.track_ops(&next, engine::diff(prj, &next).into_iter().map(Op::Typed).collect(), "foreign_files"));
            h.told_only = false;
            if tracked {
                *prj = next;
            }
        } else {
            self.replay_conflicts = waiting;
        }
        self.journal_steps();
        self.warnings.push(replay::redone_note(foreign));
        if found > 0 {
            self.warnings.push(tr_fmt!("{} changes made here were left out: the other program changed the same values", found));
        }
        Ok(())
    }

    /// Writes what the project has and the files lack, with `seq` as the last folded number;
    /// the number of files another program changed, which were kept as they are. A folder the
    /// project raises to the newest file format is written with consent only, its original kept
    /// beside it once, however often the write after it fails.
    fn write_folded(&mut self, seq: u64) -> Result<usize, String> {
        let path = self.path.clone().ok_or_else(super::no_project)?;
        if self.hosting.as_ref().is_some_and(|h| !h.kept) && self.raised_from(&path).is_some() {
            self.keep_original(&path)?;
            if let Some(h) = &mut self.hosting {
                h.kept = true;
            }
        }
        let (Some(prj), Some(saved)) = (&self.project, &self.saved) else { return Err(super::no_project()) };
        // The record of the counter before the files that hold the new ids.
        self.keep_counter_of(prj)?;
        // The client number registered on reading is not in the folder yet.
        let mut base = saved.clone();
        if let Some((_, true)) = self.working {
            base.clients.0.retain(|c| c.number != prj.client);
        }
        let checked = self.rows_checked;
        let mut store = ProjectFolderStore::open(&path)?;
        let stale = !checked && store.pages_stale(&base)?;
        let changes = store.changes(Some(&base), prj, stale)?;
        // The line names the last step that changed library items.
        if let Some(history) = &self.history {
            self.writer.follow(history.log(), self.origin);
        }
        self.writer.client = prj.client;
        let saved = store.commit_folded(&changes, Some(seq), &fold::Retry::default(), Some(&mut self.writer)).map_err(|stopped| stopped.error)?;
        self.saved = self.project.clone();
        self.rows_checked = true;
        if let Some((_, registered)) = &mut self.working {
            *registered = false;
        }
        Ok(saved.foreign)
    }

    /// Answers the requests of the other programs that joined the folder: a fold now, or a
    /// transaction of theirs applied as a step of the history (from their origin), journaled
    /// and on the disk before the answer. One that waited too long was withdrawn and is not
    /// done. Returns whether the project changed.
    pub fn serve_clients(&mut self) -> bool {
        let Some(h) = &self.hosting else { return false };
        let mut changed = false;
        for local::Incoming { request, author, reply } in h.host.poll() {
            if !reply.take() {
                continue;
            }
            let answer = match request {
                local::Request::Fold => match self.fold_now() {
                    Ok(seq) => local::Answer::Folded { seq },
                    Err(why) => local::Answer::Refused(why),
                },
                local::Request::Apply(txn) => self.apply_for_client(txn, &author),
                // Answered by the listener.
                _ => local::Answer::Refused(String::new()),
            };
            changed |= matches!(answer, local::Answer::Applied { .. });
            reply.answer(answer);
        }
        changed
    }

    /// Applies a transaction of another program as one step of the history, refused whole
    /// when an op does not fit (a value this run changed meanwhile) or changes something protected; its
    /// line names `author`.
    fn apply_for_client(&mut self, txn: Txn, author: &str) -> local::Answer {
        let command = if txn.command.is_empty() { "client" } else { txn.command.as_str() };
        // Sent again because no answer came: it is in the project.
        if let Some(seq) = self.hosting.as_ref().and_then(|h| h.journal.number_of(&txn.sent)) {
            return local::Answer::AppliedBefore { seq };
        }
        let (Some(h), Some(prj)) = (&mut self.history, &mut self.project) else { return local::Answer::Refused(super::no_project()) };
        let mut next = h.committed().clone();
        if let Err(e) = next.apply_step(&txn.ops) {
            return local::Answer::Refused(e.to_string());
        }
        if let Some(reason) = openecraft_core::model::protection::refused(h.committed(), &next, command).or_else(|| openecraft_core::collab::held::refused(h.committed(), &next, command)) {
            return local::Answer::Refused(reason);
        }
        // The handlers of the program that made it answer it.
        (h.told_only, h.cause, h.operation, h.sent) = (true, txn.cause.clone(), txn.operation.clone(), txn.sent.clone());
        let done = with_origin(h, txn.origin, |h| {
            h.set_known(true);
            h.track_told(&next, txn.ops.clone(), command)
        });
        (h.told_only, h.cause, h.operation, h.sent) = (false, None, None, String::new());
        if let Err(e) = done {
            return local::Answer::Refused(e);
        }
        *prj = next;
        self.forget_parts_index();
        if let Some(h) = self.hosting.as_mut().filter(|_| !author.is_empty()) {
            h.journal.set_author(author);
        }
        self.journal_steps();
        if let Some(h) = &mut self.hosting {
            h.journal.set_author(&self.writer.author);
        }
        let Some(h) = &mut self.hosting else { return local::Answer::Applied { seq: 0 } };
        let seq = h.journal.seq();
        // A line the journal could not take or write reaches the disk with the files at once.
        let unsafe_line = h.urgent || h.journal.flush().is_err();
        if unsafe_line {
            if let Err(e) = self.fold_now() {
                // Applied all the same, kept in memory until a fold succeeds (`unsaved` says so).
                self.warnings.push(e);
            }
        }
        local::Answer::Applied { seq }
    }

    /// `path` is the folder this run hosts, its manifest or a file in it: folds it now, so that a
    /// tool that reads or writes its files on the disk finds every step of the run in them
    /// (`fold_journal` of the run itself, which must not ask its own listener); none for
    /// another folder.
    pub fn fold_hosted(&mut self, path: &Path) -> Option<Result<u64, String>> {
        self.hosts_path(path).then(|| self.fold_now())
    }

    /// Whether `path` is the folder this run hosts, its manifest or a file in it.
    pub(crate) fn hosts_path(&self, path: &Path) -> bool {
        let Some(h) = &self.hosting else { return false };
        crate::mcp::resolve(path).starts_with(&h.dir) || super::same_file(&h.dir, path)
    }

    /// Whether `path` is the manifest of another project folder than the open one that a
    /// program has open now: its files are written by that program alone.
    pub(super) fn hosted_by_another(&self, path: &Path) -> bool {
        if !layout::is_manifest(path) || !path.is_file() || self.path.as_deref().is_some_and(|own| super::same_file(own, path)) {
            return false;
        }
        folder_of(path).is_some_and(|dir| local::is_hosted(&Native, &dir) || local::is_leased(&Native, &dir))
    }

    /// Whether another program has the project folder of the manifest `path` open now, also when this run works in it
    /// through that program: nobody else may write its files.
    pub(crate) fn hosted_elsewhere(&self, path: &Path) -> bool {
        let dir = folder_of(path).filter(|_| layout::is_manifest(path) && path.is_file() && !self.hosts_path(path));
        dir.is_some_and(|dir| local::is_hosted(&Native, &dir) || local::is_leased(&Native, &dir))
    }

    /// The next lines of the journal name the author the revision lines name now ([`Session::follow_author`]).
    pub(super) fn follow_journal_author(&mut self) {
        if let Some(h) = &mut self.hosting {
            h.journal.set_author(&self.writer.author);
        }
    }

    /// [`Session::fold_hosted`] for a tool that works on the files of `path`: an error when the
    /// folder this run hosts cannot get what it lacks.
    pub fn files_current(&mut self, path: &Path) -> Result<(), String> {
        self.fold_hosted(path).transpose().map(|_| ())
    }

    /// Lets go of the folder (the run ends, opens another project, works on a branch or saves elsewhere):
    /// answers what guests of this program sent first, folds, then drops the journal and
    /// the lock, so that a guest takes over. A fold that fails leaves the lines in the
    /// journal for the next program, which replays them.
    pub(super) fn leave_hosting(&mut self) {
        if self.hosting.is_none() {
            return;
        }
        let deadline = Instant::now() + LAST_ANSWERS;
        while self.hosting.as_ref().is_some_and(|h| h.host.awaited() > 0) && Instant::now() < deadline {
            self.serve_clients();
            std::thread::sleep(Duration::from_millis(2));
        }
        self.serve_clients();
        if let Err(e) = self.fold_now() {
            self.warnings.push(e);
        }
        // The journal before the lock: a program that takes over sees its lines as left.
        if let Some(Hosting { journal, host, dir, .. }) = self.hosting.take() {
            self.approvals_before = Some((dir, Arc::clone(host.approvals())));
            drop(journal);
            drop(host);
        }
        self.historied = self.last_step();
    }

    /// The MCP server ends: the folder it hosts gets what it lacks and is let go
    /// ([`Session::leave_hosting`]); why a fold failed goes to stderr.
    pub fn close_folder(&mut self) {
        let before = self.warnings.len();
        self.leave_hosting();
        for why in self.warnings.drain(before..) {
            eprintln!("{why}");
        }
    }

    /// Whether steps are not safe yet while hosting: not journaled, a line the journal refused
    /// or holds without its values (until a fold), or the journal cannot write them; or they
    /// wait for the consent to the newest file format.
    pub(super) fn hosting_unsafe(&self) -> Option<bool> {
        let h = self.hosting.as_ref()?;
        Some(h.urgent || h.held || h.journal.is_read_only() || h.journaled < self.last_step())
    }

    /// Sets the fold times (the tests).
    #[cfg(test)]
    pub fn set_fold_times(&mut self, idle: Duration, longest: Duration) {
        self.fold_times = (idle, longest);
    }

    /// Ends the hosting as a kill would: no fold, no line written that waits for the writer of
    /// the journal, the locks of the journal and the folder let go and the socket closed (as the
    /// system does for a program that was killed), the session file left behind.
    #[cfg(test)]
    pub fn kill_host(&mut self) {
        if let Some(Hosting { mut journal, host, dir, .. }) = self.hosting.take() {
            journal.release_live();
            // Never dropped: the drop writes and flushes what waits.
            std::mem::forget(journal);
            let file = dir.join(local::SESSION_DIR).join(local::LOCAL_FILE);
            let announced = std::fs::read(&file);
            drop(host);
            if let Ok(bytes) = announced {
                std::fs::write(&file, bytes).unwrap();
            }
        }
        self.project = None;
        self.path = None;
    }
}

/// What the agent is told of `request`, with what the keys met before warn of.
fn join_notice(request: &JoinRequest) -> String {
    let (user, computer, code) = (&request.peer.user, &request.peer.computer, &request.code);
    let asks = match request.role {
        Role::Editor => tr_fmt!("A computer that calls itself \"{}\" (\"{}\") asks to change the project, with the code {}. Ask your user before share_approve; share_deny keeps it out.", user, computer, code),
        Role::Reader => tr_fmt!("A computer that calls itself \"{}\" (\"{}\") asks to follow the project, with the code {}. Ask your user before share_approve; share_deny keeps it out.", user, computer, code),
    };
    [Some(asks), request.recognition.request_warning()].into_iter().flatten().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests;
