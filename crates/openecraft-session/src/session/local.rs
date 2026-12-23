//! The session as the host of its project folder for the other programs on this computer
//! that open it (plan 3.26 PR 5, `openecraft_core::store::local`): a command line run or an
//! agent asks it to fold before it reads the files and sends it its transactions, which
//! become steps of this session's history and lines of its journal. Also the flush and
//! fold when the window goes to the background ([`Session::window_focused`]).
//!
//! A session that opens a folder another program hosts (a second editor) follows it as a
//! guest ([`Joined`]) instead of journaling beside it: its transactions go to the host, and
//! the host's come back as changes no undo takes back. When the host goes, the session
//! takes over ([`Session::take_over_host`]): it hosts the folder, replays what the old
//! host's journal holds that it lacks, numbers its lines after every number it saw and
//! journals what the old host never confirmed; or it follows the program that took over first.

use super::Session;
use openecraft_core::engine::journal::Line;
use openecraft_core::engine::{self, log, replay as engine_replay, Txn};
use openecraft_core::model::Project;
use openecraft_core::store::local::guest::{Event, Guest};
use openecraft_core::store::{journal, journal_history, layout, local, replay, ProjectFolderStore, ProjectStore};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::Arc;

/// The host a session follows ([`Session::follows_host`]).
pub(crate) struct Joined {
    guest: Guest,
    /// The transactions sent that the host did not confirm yet, by the number of their step in the log.
    unconfirmed: Vec<(u64, Txn)>,
    /// The highest number of the host's journal this session holds: the files read and the transactions after them, its own too.
    received: u64,
    /// The highest number of the host's journal this session heard of (also of its own transactions).
    seen: u64,
    /// The lines of the unconfirmed transactions, if the host journaled them, are numbered above it.
    after: u64,
    /// The number the host gave the last of this session's transactions it confirmed: the
    /// host confirms them in order, so a transaction it published up to this number that is
    /// not this session's own is another program's.
    own: u64,
    /// This session's transactions the host confirmed and has not published yet (nor do the
    /// files read last hold them), by the number it gave them: steps of its history already.
    mine: BTreeMap<u64, Txn>,
    /// Transactions the host published, oldest first, not sorted yet into this session's own
    /// (a step of its history already) and those of the others: one after [`Joined::own`]
    /// while a sent one is not confirmed may be its own ([`Joined::sort_published`]).
    held: VecDeque<(u64, Txn)>,
    /// The transactions the host published, for files read again that do not hold them yet (read before they came).
    recent: VecDeque<Line>,
    /// Events kept for the end of an edit.
    waiting: Vec<Event>,
}

impl Joined {
    /// Ends the guest once its sender is through (at once when the host is of this program) and
    /// takes the answers it still got, so that no transaction the host did counts as unconfirmed.
    fn settle(&mut self) {
        self.guest.end();
        self.waiting.extend(self.guest.events());
        for event in std::mem::take(&mut self.waiting) {
            match event {
                Event::Applied { id, seq } => {
                    if let Some(i) = self.unconfirmed.iter().position(|(step, _)| *step == id) {
                        self.mine.insert(seq, self.unconfirmed.remove(i).1);
                    }
                    (self.own, self.seen) = (self.own.max(seq), self.seen.max(seq));
                }
                Event::Refused { ids, .. } => self.unconfirmed.retain(|(step, _)| !ids.contains(step)),
                Event::Txn { seq, txn } => {
                    self.seen = self.seen.max(seq);
                    self.held.push_back((seq, txn));
                }
                Event::Reload { seq, .. } => self.seen = self.seen.max(seq),
                Event::Gone(_) => {}
            }
        }
    }

    /// Drops the unconfirmed transactions the host journaled before it went: `lines` are the
    /// lines it left in the journal or the history.
    fn confirm_journaled(&mut self, mut lines: Vec<Line>) {
        let after = self.after.max(self.own);
        lines.retain(|l| l.seq > after);
        lines.sort_by_key(|l| l.seq);
        lines.dedup_by_key(|l| l.seq);
        self.unconfirmed.retain(|(_, txn)| match lines.iter().position(|l| is_line_of(l, txn)) {
            Some(at) => {
                lines.drain(..=at);
                false
            }
            None => true,
        });
    }

    /// Sorts the transactions the host published, oldest first, as far as it can: one in
    /// the files read again is dropped; this session's own is a step of its history
    /// already, which a replay over its undo states would empty, and is kept for files read
    /// again only; another program's goes to `lines` too. It stops at one that may still be
    /// this session's own.
    fn sort_published(&mut self, lines: &mut Vec<Line>) {
        while let Some((seq, txn)) = self.held.front() {
            let seq = *seq;
            if seq > self.received {
                let own = self.mine.remove(&seq).is_some();
                if !own && seq > self.own && !self.unconfirmed.is_empty() {
                    return;
                }
                let line = Line::at(seq, 0, "", txn, txn.time_ms);
                self.recent.push_back(line.clone());
                if self.recent.len() > RECENT {
                    self.recent.pop_front();
                }
                if !own {
                    lines.push(line);
                }
            }
            self.received = self.received.max(seq);
            self.held.pop_front();
        }
    }
}

/// What a session finds that opens a project folder ([`Session::host_or_join`]).
pub(super) enum Found {
    /// It hosts the folder.
    Host,
    /// Another program does, which it follows.
    Joined(Box<Joined>),
    /// Another program holds the folder but does not say where it listens.
    Silent,
    /// No program hosts it and this one cannot (no sockets, no journal).
    Alone,
}

/// The host's transactions a guest keeps for files read again ([`Joined::recent`]).
const RECENT: usize = 4096;

/// How often a session asks for the host that holds the lock of the folder but has not
/// written its session file yet ([`Session::host_or_join`]), and how long it waits between.
pub(super) const ANNOUNCE_TRIES: usize = 250;
const ANNOUNCE_WAIT: std::time::Duration = std::time::Duration::from_millis(20);

/// How often a guest that closes looks for a program that takes what its host never took.
const LEAVE_TRIES: usize = 3;

/// How far above the numbers a guest saw it numbers the steps it leaves in a journal of its own:
/// the folds of the program that holds the folder record numbers below them, so they stay unfolded.
const LEFT_GAP: u64 = 1_000_000;

/// How long a host that closes answers the guests of this program at most ([`Session::answer_last_requests`]).
const LAST_ANSWERS: std::time::Duration = std::time::Duration::from_secs(10);

/// The transaction of a step of the log to send or journal: an undo or redo with the command
/// `undo` or `redo`.
pub(super) fn step_txn(entry: &log::Entry) -> Txn {
    match entry.kind {
        log::Kind::Do => entry.txn.clone(),
        log::Kind::Undo => Txn { command: "undo".into(), ..entry.txn.clone() },
        log::Kind::Redo => Txn { command: "redo".into(), ..entry.txn.clone() },
    }
}

/// Whether a guest sends the step: not a change of others or a replacement.
fn sent(txn: &Txn) -> bool {
    txn.ops.iter().all(|op| matches!(op, openecraft_core::engine::Op::Typed(_)))
}

impl Session {
    /// Hosts the project folder of `manifest` for the journal of this session ([`Session::is_host`]),
    /// or follows the program that hosts it, sending it `resend` first. A program that took the
    /// lock writes its session file a moment later: asked `tries` times.
    pub(super) fn host_or_join(&mut self, manifest: &Path, resend: Vec<(u64, Txn)>, tries: usize) -> Found {
        self.leave_host();
        let Some(dir) = manifest.parent() else { return Found::Alone };
        for left in (0..tries).rev() {
            let Some(journal) = &self.journal else {
                return if local::is_hosted(&openecraft_core::fsys::Native, dir) { Found::Silent } else { Found::Alone };
            };
            match local::Host::start(openecraft_core::fsys::native(), dir, journal.client(), journal.session(), journal.seq(), "editor", self.wake_fn()) {
                Ok(Some(host)) => {
                    self.host = Some(host);
                    return Found::Host;
                }
                Ok(None) => {}
                Err(_) => return Found::Alone,
            }
            match local::Client::join(&openecraft_core::fsys::Native, dir) {
                Ok(local::Join::Joined(mut client)) => {
                    client.author.clone_from(&self.writer.author);
                    let after = journal::folded_seq(&openecraft_core::fsys::Native, dir).unwrap_or(0);
                    let Ok(guest) = Guest::start(client, manifest, resend.clone(), self.wake_fn()) else { return Found::Silent };
                    return Found::Joined(Box::new(Joined { guest, unconfirmed: resend, received: 0, seen: 0, after, own: 0, mine: BTreeMap::new(), held: VecDeque::new(), recent: VecDeque::new(), waiting: Vec::new() }));
                }
                // The host closed meanwhile: this session may host now.
                Ok(local::Join::Alone) => {}
                // Its session file is not written yet.
                Err(_) if left > 0 => std::thread::sleep(ANNOUNCE_WAIT),
                Err(_) => {}
            }
        }
        Found::Silent
    }

    /// Calls the wake of the front end, when it is set ([`Session::set_wake`]).
    fn wake_fn(&self) -> local::Wake {
        let slot = Arc::clone(&self.wake);
        Arc::new(move || {
            if let Some(wake) = slot.lock().ok().and_then(|w| w.clone()) {
                wake();
            }
        })
    }

    /// Whether this session writes the project folder of the manifest `file`, as its host or
    /// a guest, or shows a branch of it (it goes back to the folder then). A front end opens such a folder in this session's window instead of in a
    /// second session of the same program, which would follow this one as a guest.
    pub fn has_folder_of(&self, file: &Path) -> bool {
        let folder = |manifest: &Path| manifest.parent().map(|dir| std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf()));
        layout::is_manifest(file) && self.branches_manifest().is_some_and(|own| folder(&own) == folder(file))
    }

    /// Whether this session follows another program that hosts its folder.
    pub fn follows_host(&self) -> bool {
        self.guest.is_some()
    }

    /// Sends the steps of the log after `journaled` to the host this session follows.
    pub(super) fn send_to_host(&mut self, fresh: &[(u64, Txn)]) {
        let Some(joined) = &mut self.guest else { return };
        for (step, txn) in fresh.iter().filter(|(_, t)| sent(t)) {
            if joined.unconfirmed.is_empty() {
                joined.after = joined.after.max(joined.received);
            }
            joined.guest.send(*step, txn.clone());
            joined.unconfirmed.push((*step, txn.clone()));
        }
    }

    /// Hands the lines the journal took to the guests of this host, on the disk first when
    /// a guest follows; a line the journal refused, or a flush that failed, makes the guests
    /// read the files again.
    pub(super) fn publish(&mut self, recorded: Vec<(u64, Txn)>, refused: bool) {
        let (Some(host), Some(journal)) = (&self.host, &mut self.journal) else { return };
        if refused || (host.has_guests() && journal.flush().is_err()) {
            return host.reset(journal.seq());
        }
        for (seq, txn) in &recorded {
            host.publish(*seq, txn);
        }
    }

    /// Takes what the host this session follows answered and published: confirmations,
    /// refusals, the host's transactions (changes no undo takes back) and the files read
    /// again. While an edit is open they wait. When the host is gone the session takes over.
    /// Returns whether the project changed.
    fn follow(&mut self, can_commit: bool) -> bool {
        let Some(mut joined) = self.guest.take() else { return false };
        joined.waiting.extend(joined.guest.events());
        if joined.waiting.is_empty() || !can_commit || self.has_open_ops() {
            self.guest = Some(joined);
            return false;
        }
        // The edits of this program before them are sent first.
        self.guest = Some(joined);
        let mut changed = self.commit(true);
        let Some(mut joined) = self.guest.take() else { return changed };
        let mut lines: Vec<Line> = Vec::new();
        let mut events = std::mem::take(&mut joined.waiting).into_iter();
        while let Some(event) = events.next() {
            match event {
                Event::Applied { id, seq } => {
                    let txn = joined.unconfirmed.iter().position(|(step, _)| *step == id).map(|i| joined.unconfirmed.remove(i).1);
                    joined.seen = joined.seen.max(seq);
                    joined.own = joined.own.max(seq);
                    if seq > joined.received {
                        joined.mine.insert(seq, txn.unwrap_or_default());
                    }
                    joined.sort_published(&mut lines);
                }
                Event::Refused { ids, why } => {
                    joined.unconfirmed.retain(|(step, _)| !ids.contains(step));
                    self.refused.push(tr_fmt!("{}: the project was read again from the program that has it open", why));
                    joined.sort_published(&mut lines);
                }
                // In the files read again.
                Event::Txn { seq, .. } if seq <= joined.received => {}
                Event::Txn { seq, txn } => {
                    joined.seen = joined.seen.max(seq);
                    joined.held.push_back((seq, txn));
                    joined.sort_published(&mut lines);
                }
                Event::Reload { seq, project } => {
                    changed |= self.replay_lines(&std::mem::take(&mut lines)).changed();
                    let mut project = *project;
                    project.normalize();
                    (joined.received, joined.seen) = (joined.received.max(seq), joined.seen.max(seq));
                    let received = joined.received;
                    joined.recent.retain(|l| l.seq > seq);
                    joined.mine.retain(|own, _| *own > received);
                    // The files with what came after they were read and this session's own
                    // steps they lack (not published or not confirmed yet): its steps stay undoable.
                    let own = joined.mine.iter().map(|(seq, txn)| (*seq, txn)).chain(joined.unconfirmed.iter().map(|(_, txn)| (0, txn)));
                    let later: Vec<Line> = joined.recent.iter().cloned().chain(own.map(|(seq, txn)| Line::at(seq, 0, "", txn, txn.time_ms))).collect();
                    let mut report = engine_replay::Report::default();
                    for line in &later {
                        engine_replay::replay(&mut project, line, &mut report);
                    }
                    changed |= self.rebase_onto(project);
                    joined.sort_published(&mut lines);
                    changed |= self.replay_lines(&std::mem::take(&mut lines)).changed();
                }
                Event::Gone(_) => {
                    self.replay_lines(&lines);
                    joined.waiting.extend(events);
                    self.take_over_host(joined, 1);
                    return true;
                }
            }
        }
        changed |= self.replay_lines(&lines).changed();
        if joined.unconfirmed.is_empty() {
            self.mark_saved();
        }
        self.guest = Some(joined);
        changed
    }

    /// Makes `project` (the files read again, with what this session holds that they lack)
    /// the project, and what it changes a change of others for the undo and redo steps
    /// ([`Session::replay_lines`]): the steps of this session stay undoable. Where the
    /// replay cannot give `project` (fields set whole), every undo state becomes it.
    /// Returns whether the project changed.
    fn rebase_onto(&mut self, project: Project) -> bool {
        if project == self.prj.project {
            return false;
        }
        self.replay_lines(&[diff_line(&self.prj.project, &project)]);
        if project != self.prj.project {
            self.sync(|_| project.clone());
        }
        true
    }

    /// Applies `lines` (changes of others) to the project and its undo and redo steps by the
    /// rule of the final values ([`engine_replay`]); what they did to the project. A change
    /// that meets another value (a state before a step of this session that the change
    /// overwrote) puts its value there all the same, where the conflict has an op that puts
    /// it ([`engine_replay::Conflict::ours`]; not for a renamed device or structure level,
    /// nor for an object that is gone there): the step is left without that change, and no
    /// undo takes the change back.
    fn replay_lines(&mut self, lines: &[Line]) -> engine_replay::Report {
        let mut report = engine_replay::Report::default();
        if lines.is_empty() {
            return report;
        }
        let replay = |p: &Project, report: &mut engine_replay::Report| {
            let mut p = p.clone();
            for line in lines {
                engine_replay::replay_theirs(&mut p, line, report);
            }
            p
        };
        replay(&self.prj.project, &mut report);
        if report.changed() {
            self.sync(|p| replay(p, &mut engine_replay::Report::default()));
        }
        report
    }

    /// The host this session followed is gone: it hosts the folder now, or follows the
    /// program that took it over first. A new host reads the files as the base of its next fold
    /// and of its project: the files, the lines the old host left in the journal, what the old host
    /// told and has no line of, and the transactions it never took, which are journaled. Its
    /// lines are numbered after every number it saw, so that no number is given twice. While a
    /// program holds the folder that does not say where it listens, the session writes nothing,
    /// keeps its transactions and tries again with the next [`Session::serve_clients`] (`tries`:
    /// how often it asks now).
    pub(super) fn take_over_host(&mut self, mut joined: Joined, tries: usize) {
        joined.settle();
        let Some(manifest) = self.stored_at.clone() else { return };
        let Some(dir) = manifest.parent().map(Path::to_path_buf) else { return };
        let fs = openecraft_core::fsys::Native;
        let wait = |s: &mut Session, mut joined: Joined| {
            s.journal = None;
            joined.waiting.push(Event::Gone(String::new()));
            s.guest = Some(joined);
        };
        if local::Client::join(&fs, &dir).is_err() && tries == 1 {
            return wait(self, joined);
        }
        // The journal before the history: a fold moves the lines from one to the other.
        let mut left: Vec<Line> = replay::pending(&fs, &dir).map(|p| p.lines().to_vec()).unwrap_or_default();
        left.extend(journal_history::kept_after(&fs, &dir, self.prj.client, joined.after.max(joined.own)));
        joined.confirm_journaled(left);
        self.journal = journal::Journal::open(openecraft_core::fsys::native(), &dir, self.prj.client).ok();
        if let Some(j) = &mut self.journal {
            j.set_author(&self.writer.author);
        }
        match self.host_or_join(&manifest, joined.unconfirmed.clone(), tries) {
            Found::Joined(next) => {
                self.journal = None;
                self.guest = Some(*next);
                return;
            }
            Found::Silent => return wait(self, joined),
            Found::Host | Found::Alone => {}
        }
        // Read as the host: nobody writes them now. The load finishes a fold the old host was
        // ended in. The files as they are: the base of the next fold, which compares the whole project.
        let mut project = match ProjectFolderStore::open(&manifest).and_then(|f| f.load()) {
            Ok(loaded) => {
                let mut disk = loaded.project;
                disk.normalize();
                self.stored = Some(disk.clone());
                disk
            }
            Err(_) => self.prj.project.clone(),
        };
        let pending = replay::pending(&fs, &dir).ok();
        // The lines the files lack by number: what this session heard, and the journal's own over it.
        let folded = journal::folded_seq(&fs, &dir).unwrap_or(0);
        let mut lines: BTreeMap<u64, Line> = joined.recent.iter().map(|l| (l.seq, l.clone())).collect();
        lines.extend(joined.held.iter().map(|(seq, txn)| (seq, txn)).chain(&joined.mine).map(|(seq, txn)| (*seq, Line::at(*seq, 0, "", txn, txn.time_ms))));
        lines.retain(|seq, _| *seq > folded);
        lines.extend(pending.iter().flat_map(replay::Pending::lines).map(|l| (l.seq, l.clone())));
        let own = joined.unconfirmed.iter().map(|(_, txn)| Line::at(0, 0, "", txn, txn.time_ms));
        for line in lines.into_values().chain(own) {
            engine_replay::replay(&mut project, &line, &mut engine_replay::Report::default());
        }
        let mut report = engine_replay::Report::default();
        if let Some(pending) = &pending {
            report = pending.replay_over(&mut self.prj.project.clone());
            self.replayed = pending.segments().to_vec();
            self.confirmed.extend(pending.seqs());
        }
        self.rebase_onto(project);
        if let Some(journal) = &mut self.journal {
            journal.go_on_after(joined.seen.max(pending.as_ref().map_or(0, replay::Pending::max_seq)));
            for (_, txn) in &joined.unconfirmed {
                _ = journal.record(txn);
            }
        }
        self.journaled = self.history.log().entries().last().map_or(0, |e| e.seq);
        self.folded_rev = None;
        self.stored_checked = false;
        self.unfolded_since = Some(0);
        self.last_edit = 0;
        if report.changed() {
            self.replay_notes.push(tr_fmt!("{} changes of the operation journal were not in the files yet: they were replayed", report.applied + report.merged));
        }
        self.replay_notes.push(tr("The program that had the project open closed: this window writes the project folder now").to_string());
    }

    /// Wakes the front end when another program asks something (a repaint), so that
    /// [`Session::serve_clients`] answers it soon.
    pub fn set_wake(&mut self, wake: local::Wake) {
        if let Ok(mut slot) = self.wake.lock() {
            *slot = Some(wake);
        }
    }

    /// Whether a wake is set ([`Session::set_wake`]).
    pub fn has_wake(&self) -> bool {
        self.wake.lock().is_ok_and(|w| w.is_some())
    }

    /// Whether requests of other programs wait for the end of an edit ([`Session::serve_clients`]).
    pub fn has_requests(&self) -> bool {
        !self.requests.is_empty() || self.guest.as_ref().is_some_and(|j| !j.waiting.is_empty())
    }

    /// Whether this session hosts its folder for other programs on this computer.
    pub fn is_host(&self) -> bool {
        self.host.is_some()
    }

    /// Answers the requests of the other programs that joined this session's folder: a fold
    /// now, or a transaction applied as a step of the history (coming from the program's
    /// origin) and written to the journal before the answer. While an edit is open
    /// (`can_commit` false, or ops of a gesture) they wait; one that waits too long is
    /// withdrawn and not done. A session that follows a host takes what it answered and
    /// published ([`Session::follows_host`]). Returns whether the project changed.
    pub fn serve_clients(&mut self, can_commit: bool) -> bool {
        let followed = self.follow(can_commit);
        if followed {
            self.clamp_page();
        }
        if let Some(host) = &self.host {
            self.requests.extend(host.poll());
        }
        // The other program heard that a withdrawn request is not done.
        self.requests.retain(|r| !r.reply.withdrawn());
        if self.requests.is_empty() || !can_commit || self.has_open_ops() {
            return followed;
        }
        // Every edit of this program is committed (no op is open): this writes what the files lack before them.
        let mut changed = self.commit(true) | followed;
        for local::Incoming { request, author, reply } in std::mem::take(&mut self.requests) {
            if !reply.take() {
                continue;
            }
            let answer = match request {
                local::Request::Fold => self.fold_for_client(),
                local::Request::Apply(txn) => self.apply_for_client(txn, &author),
                // Answered by the listener.
                local::Request::Since { .. } => local::Answer::Refused(String::new()),
            };
            changed |= matches!(answer, local::Answer::Applied { .. });
            reply.answer(answer);
        }
        if changed {
            self.clamp_page();
        }
        changed
    }

    /// Every way a session gives up its host (close, another project, another folder) goes
    /// through here: it answers the guests of this program first ([`Session::answer_last_requests`])
    /// and folds what they sent into the folder they edit, then drops the host and the requests
    /// it holds (a guest of another program asks its next host again). It folds only steps, as
    /// [`Session::fold_committed`] (the project of the start stays out).
    pub(super) fn leave_host(&mut self) {
        self.leave_guest();
        if self.host.is_some() {
            self.answer_last_requests();
            self.fold_committed();
        }
        self.requests.clear();
        self.host = None;
    }

    /// A session that follows a host gives it up: what it sent is handed over first. What a host
    /// that went never took is this session's to keep: it takes over, or hands it to the program
    /// that did, before it leaves. Where neither works (a program holds the folder and does not
    /// say where it listens, or takes nothing), it leaves its steps in a journal of its own for
    /// the next open.
    fn leave_guest(&mut self) {
        if self.guest.is_some() {
            // What waited for a fold when this session opened the folder is the host's to fold;
            // a takeover below counts anew.
            self.unfolded_since = None;
        }
        for _ in 0..LEAVE_TRIES {
            if self.guest.is_some() {
                self.feed_journal();
            }
            let Some(mut joined) = self.guest.take() else { return };
            // A host of this program answers what was sent before it closes ([`local::Awaited`]).
            if joined.guest.is_in_process() {
                return;
            }
            joined.settle();
            if joined.unconfirmed.is_empty() {
                return;
            }
            self.take_over_host(joined, ANNOUNCE_TRIES);
            if self.guest.as_ref().is_some_and(|j| !j.waiting.is_empty()) {
                break;
            }
        }
        let Some(mut joined) = self.guest.take() else { return };
        joined.settle();
        let Some(dir) = self.stored_at.as_deref().and_then(Path::parent).filter(|_| !joined.unconfirmed.is_empty()) else { return };
        if let Ok(mut journal) = journal::Journal::open(openecraft_core::fsys::native(), dir, self.prj.client) {
            journal.set_author(&self.writer.author);
            journal.go_on_after(joined.seen + LEFT_GAP);
            for (_, txn) in &joined.unconfirmed {
                _ = journal.record(txn);
            }
            _ = journal.flush();
        }
    }

    /// Before a host closes: answers what guests of this program sent it that it has not
    /// answered yet ([`local::Awaited`]), up to [`LAST_ANSWERS`]. Such a guest does not wait
    /// for its host when it closes (the host answers on the same thread), so a window closed
    /// in the same frame as the host's, or just before, would lose its last steps.
    fn answer_last_requests(&mut self) {
        let deadline = std::time::Instant::now() + LAST_ANSWERS;
        while self.host.as_ref().is_some_and(|h| h.awaited() > 0) && std::time::Instant::now() < deadline {
            // An open gesture is the last step of this session.
            self.commit(true);
            self.serve_clients(true);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    fn fold_for_client(&mut self) -> local::Answer {
        self.fold_rest();
        // A fold that waits for the user's answer about the file format wrote nothing.
        if self.raise.held || self.discarded || self.unfolded() {
            let why = self.save_error.clone().unwrap_or_else(|| tr("The changes could not be written to the files of the project").to_string());
            return local::Answer::Refused(why);
        }
        let Some(dir) = self.stored_at.as_deref().and_then(Path::parent) else { return local::Answer::Folded { seq: 0 } };
        match journal::folded_seq(&openecraft_core::fsys::Native, dir) {
            Ok(seq) => local::Answer::Folded { seq },
            Err(e) => local::Answer::Refused(openecraft_i18n::io_error(&e)),
        }
    }

    /// Applies a transaction of another program as one step, journaled and flushed before
    /// it is confirmed (others act on it), its line naming `author`. An op whose value changed here meanwhile refuses it whole.
    fn apply_for_client(&mut self, txn: openecraft_core::engine::Txn, author: &str) -> local::Answer {
        let command = if txn.command.is_empty() { "client" } else { txn.command.as_str() };
        let before = self.journal.as_ref().map_or(0, |j| j.seq());
        if let Some(j) = self.journal.as_mut().filter(|_| !author.is_empty()) {
            j.set_author(author);
        }
        let applied = self.edit_ops(txn.origin, command, txn.ops);
        if let Some(j) = &mut self.journal {
            j.set_author(&self.writer.author);
        }
        if let Err(e) = applied {
            return local::Answer::Refused(e.to_string());
        }
        // A journal that cannot write keeps the line in memory and the folds write the change: applied all the same.
        let seq = self.journal.as_mut().map_or(0, |j| {
            _ = j.flush();
            j.seq()
        });
        self.confirmed.extend(before + 1..=seq);
        local::Answer::Applied { seq }
    }

    /// The window has the focus (`focused`) in this frame. When it loses it (another program
    /// comes to the front, the window is minimised, the page of the browser is hidden) the
    /// journal is flushed to the disk and folded, as on close: the system may end a program
    /// in the background without notice, and a program the user turns to may read the files.
    pub fn window_focused(&mut self, focused: bool) {
        if self.focused && !focused {
            self.suspend();
        }
        self.focused = focused;
    }

    /// Flushes the journal to the disk and folds what the folder lacks (the app goes to the background).
    pub fn suspend(&mut self) {
        if let Some(journal) = &mut self.journal {
            _ = journal.flush();
        }
        self.fold_rest();
    }
}

/// Whether `line`, read from the disk, is the line of the transaction `txn`: compared as it reads back.
fn is_line_of(line: &Line, txn: &Txn) -> bool {
    let sent = Line::at(line.seq, 0, "", txn, 0).encode().ok().and_then(|json| serde_json::from_str::<Line>(&json).ok());
    sent.is_some_and(|sent| sent.command == line.command && sent.ops == line.ops)
}

/// The ops that make `to` of `from`, as one line.
fn diff_line(from: &Project, to: &Project) -> Line {
    let ops = engine::diff(from, to).into_iter().map(engine::Op::Typed).collect();
    Line::at(0, 0, "", &Txn::new(engine::ClientId(0), engine::Origin::Editor, "reload", 0, ops), 0)
}

#[cfg(test)]
mod tests;
