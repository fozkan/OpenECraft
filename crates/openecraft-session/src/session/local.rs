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

use super::telling::Word;
use super::Session;
use openecraft_core::engine::journal::{Line, LineOp};
use openecraft_core::engine::{self, log, replay as engine_replay, Op, Txn};
use openecraft_core::model::Project;
use openecraft_core::store::local::guest::{Event, Guest};
use openecraft_core::store::{journal, journal_history, layout, local, replay, share, ProjectFolderStore, ProjectStore};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_jobs::Runner;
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
    /// Whether the session was told that the host does not take its changes ([`Event::NotAdmitted`]): told once.
    not_admitted: bool,
    /// The transactions the host refused, until the files read again take them back.
    refused: Vec<Txn>,
}

impl Joined {
    /// The project as the files hold it up to the number `seq`, taken with what the host tells next.
    pub(super) fn reload(&mut self, seq: u64, project: Project) {
        self.waiting.push(Event::Reload { seq, project: Box::new(project) });
    }

    /// Whether a change of others that writes what `op` writes is to be told at the undo of a step it overwrote: not
    /// one made before a step of this session the host has not taken, which is told when the host refuses it.
    fn later(&self, op: &engine::TypedOp) -> bool {
        let open = self.unconfirmed.iter().map(|(_, txn)| txn).chain(&self.refused);
        !open.flat_map(|txn| &txn.ops).any(|o| matches!(o, Op::Typed(o) if engine::meet(o, op)))
    }

    /// Takes the transactions `ids`, which the host refused, out of those it has to confirm.
    fn refuse(&mut self, ids: &[u64]) {
        let (refused, open) = std::mem::take(&mut self.unconfirmed).into_iter().partition::<Vec<_>, _>(|(step, _)| ids.contains(step));
        self.unconfirmed = open;
        self.refused.extend(refused.into_iter().map(|(_, txn)| txn));
    }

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
                Event::Refused { ids, .. } | Event::NotAdmitted { ids, .. } => self.unconfirmed.retain(|(step, _)| !ids.contains(step)),
                Event::Txn { seq, txn } => {
                    self.seen = self.seen.max(seq);
                    self.held.push_back((seq, txn));
                }
                Event::Reload { seq, .. } => self.seen = self.seen.max(seq),
                Event::Gone(_) | Event::Waiting { .. } | Event::HostKey(_) | Event::Denied(_) => {}
            }
        }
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
                let line = Line::at(seq, u16::try_from(txn.client.0).unwrap_or(0), "", txn, txn.time_ms).by(&txn.author);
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
    /// It lies on a share this one can neither host nor join now ([`Unhosted`]).
    Unhosted,
}

/// What a session that takes a folder over holds of the host before ([`Session::take_over_files`]).
struct Left {
    /// The transactions no host confirmed, by step.
    unconfirmed: Vec<(u64, Txn)>,
    /// The highest number of a host's journal the session saw.
    seen: u64,
    /// What the host told of its journal, by number.
    told: BTreeMap<u64, Line>,
    /// Lines of the unconfirmed transactions without a name, if the host journaled them, are numbered above it.
    after: u64,
}

impl Left {
    /// The transactions `unconfirmed` after the number `seen`, of a session that follows no host.
    fn own(unconfirmed: Vec<(u64, Txn)>, seen: u64) -> Left {
        Left { unconfirmed, seen, told: BTreeMap::new(), after: u64::MAX }
    }
}

/// A session whose folder lies on a share that could neither host it under the lease nor join
/// its host ([`Session::host_or_join_share`]: the share failed for a moment, the old host's
/// journal could not be read at a takeover): without a lease nothing fences a write, so it
/// writes nothing to the folder, neither journal nor fold, and tries again
/// ([`Session::retry_hosting`]), sending or journaling what it holds then.
pub(crate) struct Unhosted {
    /// The transactions no host confirmed, by step.
    resend: Vec<(u64, Txn)>,
    /// The highest number of a host's journal the session saw.
    seen: u64,
    /// The last step of the log then: those after it go along.
    step: u64,
    /// When it tries again (milliseconds of the session's clock).
    at: u64,
    /// Why, in the language of the moment.
    why: String,
}

impl Unhosted {
    pub(crate) fn retry_at(&self) -> u64 {
        self.at
    }

    /// Why no fold writes the folder.
    pub(crate) fn why(&self) -> String {
        self.why.clone()
    }
}

/// How long a session waits before it tries a folder on a share again that it could neither host nor join (milliseconds).
const UNHOSTED_RETRY: u64 = 2_000;

/// The host's transactions a guest keeps for files read again ([`Joined::recent`]).
const RECENT: usize = 4096;

/// How often a session asks for the host that holds the lock of the folder but has not
/// written its session file yet ([`Session::host_or_join`]), and how long it waits between.
pub(super) const ANNOUNCE_TRIES: usize = 250;
const ANNOUNCE_WAIT: std::time::Duration = std::time::Duration::from_millis(20);

/// How often a guest that closes looks for a program that takes what its host never took.
const LEAVE_TRIES: usize = 3;

/// How often a fold is repeated for files another program keeps changing ([`Session::settle_foreign`]).
const FOREIGN_TRIES: usize = 3;

/// How far above the numbers a guest saw it numbers the steps it leaves in a journal of its own:
/// the folds of the program that holds the folder record numbers below them, so they stay unfolded.
const LEFT_GAP: u64 = 1_000_000;

/// How long a host that closes answers the guests of this program at most ([`Session::answer_last_requests`]).
const LAST_ANSWERS: std::time::Duration = std::time::Duration::from_secs(10);

/// The transaction of a step of the log to send or journal: an undo or redo with the command
/// `undo` or `redo`, and not the name of the transaction it takes back.
pub(super) fn step_txn(entry: &log::Entry) -> Txn {
    match entry.kind {
        log::Kind::Do => entry.txn.clone(),
        log::Kind::Undo => Txn { command: "undo".into(), sent: String::new(), ..entry.txn.clone() },
        log::Kind::Redo => Txn { command: "redo".into(), sent: String::new(), ..entry.txn.clone() },
    }
}

/// `txn` with a name of its own, by which a host knows it when it is sent again ([`Txn::sent`]).
pub(super) fn named(txn: Txn) -> Txn {
    let sent = if txn.sent.is_empty() { format!("{:016x}", openecraft_core::uuid::random()) } else { txn.sent };
    Txn { sent, ..txn }
}

/// Keeps the line `seq` of the step `step` a host on a share journaled ([`Session::leave_lost_host`]), at most [`RECENT`].
pub(super) fn keep_own_line(lines: &mut VecDeque<(u64, u64, Txn)>, seq: u64, step: u64, txn: &Txn) {
    lines.push_back((seq, step, txn.clone()));
    if lines.len() > RECENT {
        lines.pop_front();
    }
}

/// Whether a guest sends the step: not a change of others or a replacement.
pub(super) fn sent(txn: &Txn) -> bool {
    txn.ops.iter().all(|op| matches!(op, openecraft_core::engine::Op::Typed(_)))
}

impl Session {
    /// Hosts the project folder of `manifest` for the journal of this session ([`Session::is_host`]),
    /// or follows the program that hosts it, sending it `resend` first. A program that took the
    /// lock writes its session file a moment later: asked `tries` times.
    pub(super) fn host_or_join(&mut self, manifest: &Path, resend: Vec<(u64, Txn)>, tries: usize) -> Found {
        self.leave_host();
        let Some(dir) = manifest.parent() else { return Found::Alone };
        let options = self.share.clone().or_else(|| share::on_share(&openecraft_core::fsys::Native, dir).then(share::Options::default));
        if let Some(options) = options {
            return self.host_or_join_share(manifest, dir, resend, &options, tries);
        }
        for left in (0..tries).rev() {
            let Some(journal) = &self.journal else {
                return if local::is_hosted(&openecraft_core::fsys::Native, dir) { Found::Silent } else { Found::Alone };
            };
            match local::Host::start(openecraft_core::fsys::native(), dir, journal.client(), journal.session(), journal.seq(), "editor", self.wake_fn()) {
                Ok(Some(host)) => {
                    self.host_with(host, dir);
                    return Found::Host;
                }
                Ok(None) => {}
                Err(_) => return Found::Alone,
            }
            match local::Client::join(&openecraft_core::fsys::Native, dir) {
                Ok(local::Join::Joined(client)) => {
                    return match self.follow_client(client, manifest, dir, resend) {
                        Ok(joined) => Found::Joined(joined),
                        Err(_) => Found::Silent,
                    };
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

    /// [`Session::host_or_join`] of a folder on a network share: hosts it under the lease, whose
    /// folds are staged in its fence ([`Session::host_under_lease`]), or follows its host over the network.
    /// Only a host that has not written where it is reached yet is asked again, `tries` times; a
    /// share that cannot be read is not (each try waits for the share).
    /// shortcut: a guest whose host went without handing over asks again at every frame until
    /// the lease runs out (2 minutes), then takes over
    /// shortcut: the claim and the connection run on the thread of the session (a job of `openecraft-jobs` is to come)
    fn host_or_join_share(&mut self, manifest: &Path, dir: &Path, resend: Vec<(u64, Txn)>, options: &share::Options, tries: usize) -> Found {
        if self.journal.is_none() {
            match journal::Journal::open(openecraft_core::fsys::native(), dir, self.prj.client) {
                Ok(mut journal) => {
                    journal.set_author(&self.writer.author);
                    self.journal = Some(journal);
                }
                Err(e) => return self.unhost(resend, openecraft_i18n::io_error(&e)),
            }
        }
        let mut why = String::new();
        for left in (0..tries).rev() {
            let Some(journal) = &self.journal else { return Found::Alone };
            let me = share::Me { client: journal.client(), session: journal.session(), seq: journal.seq(), app: "editor" };
            let clock = Arc::clone(&self.clock);
            match share::open(openecraft_core::fsys::native(), dir, &me, options, Arc::new(move || clock()), self.wake_fn()) {
                Ok(share::Opened::Host(host)) => {
                    self.lease = host.lease().cloned();
                    self.host_with(*host, dir);
                    return Found::Host;
                }
                Ok(share::Opened::Guest(client)) => match self.follow_client(client, manifest, dir, resend.clone()) {
                    Ok(joined) => {
                        self.unhosted = None;
                        return Found::Joined(joined);
                    }
                    Err(e) => return self.unhost(resend, openecraft_i18n::io_error(&e)),
                },
                // The host has not written where it is reached yet.
                Err(share::Unopened::NotAnnounced(not)) => {
                    why = not;
                    if left > 0 {
                        std::thread::sleep(ANNOUNCE_WAIT);
                    }
                }
                Err(share::Unopened::Failed(failed)) => return self.unhost(resend, failed),
            }
        }
        self.unhost(resend, why)
    }

    /// Hosts the folder `dir` as `host`: the editors its user let in while this session hosted the
    /// folder before are not asked for again.
    fn host_with(&mut self, host: local::Host, dir: &Path) {
        if let Some((_, before)) = self.approvals_before.take().filter(|(of, _)| of == dir) {
            host.approvals().take_editors(&before);
        }
        self.host = Some(host);
    }

    /// Follows the host `client` joined, sending it `resend` first.
    fn follow_client(&mut self, mut client: local::Client, manifest: &Path, dir: &Path, resend: Vec<(u64, Txn)>) -> std::io::Result<Box<Joined>> {
        client.author.clone_from(&self.writer.author);
        let after = journal::folded_seq(&openecraft_core::fsys::Native, dir).unwrap_or(0);
        let guest = Guest::start(client.asking_to_confirm(), manifest, resend.clone(), self.wake_fn())?;
        // The same stay while the hosts of the folder change: this program is asked for once.
        self.stay.take_if(|stay| !stay.is_in(dir));
        self.stay.get_or_insert_with(|| share::Stay::new(dir)).keep_file = guest.is_in_process();
        Ok(Box::new(Joined { guest, unconfirmed: resend, received: 0, seen: 0, after, own: 0, mine: BTreeMap::new(), held: VecDeque::new(), recent: VecDeque::new(), waiting: Vec::new(), not_admitted: false, refused: Vec::new() }))
    }

    /// This session could neither host its folder on a share nor join its host, for `why`: it
    /// drops its journal and writes nothing to the folder until it tries again ([`Unhosted`]),
    /// told once, not at every try.
    fn unhost(&mut self, resend: Vec<(u64, Txn)>, why: String) -> Found {
        let why = tr_fmt!("This window can neither host the project on the share nor reach the program that hosts it ({}): it writes nothing to the project folder and tries again", why);
        if self.unhosted.is_none() {
            self.replay_notes.push(why.clone());
        }
        let seen = self.unhosted.as_ref().map_or(0, |u| u.seen);
        let step = self.history.log().entries().last().map_or(0, |e| e.seq);
        self.journal = None;
        self.unhosted = Some(Unhosted { resend, seen, step, at: (self.clock)().saturating_add(UNHOSTED_RETRY), why });
        Found::Unhosted
    }

    /// A session that could neither host nor join its folder on a share tries again when it is
    /// time ([`Unhosted`]): it hosts and journals what no host confirmed and the steps made
    /// meanwhile (the next fold writes them), or follows the host and sends them. It stays
    /// unhosted until either is done.
    fn retry_hosting(&mut self) -> bool {
        let now = (self.clock)();
        let Some(u) = self.unhosted.as_mut().filter(|u| now >= u.at) else { return false };
        u.at = u64::MAX;
        let (mut resend, seen, step) = (u.resend.clone(), u.seen, u.step);
        let entries = self.history.log().entries();
        // The log starts anew with a replacement: all of it is after.
        let restarted = entries.last().is_some_and(|last| last.seq < step);
        resend.extend(entries.iter().filter(|e| restarted || e.seq > step).map(|e| (e.seq, step_txn(e))).filter(|(_, txn)| sent(txn)).map(|(step, txn)| (step, named(txn))));
        self.host_or_follow_after(Left::own(resend, seen), 1);
        true
    }

    /// A new host on a share that could not read the journal of the host before or record how
    /// far it read it ([`share::taken_over_lines`]): it does not host (its next fold would count
    /// the old host's lines it did not read as folded) and hands the lease back.
    fn give_up_share(&mut self, resend: Vec<(u64, Txn)>, seen: u64, why: String) {
        self.requests.clear();
        self.to_guests.finish();
        self.host = None;
        self.lease = None;
        self.replayed.clear();
        self.unhost(resend, why);
        self.unhosted_after(seen);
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
    /// a guest, saves the project to it ([`Session::saving_to`]), or shows a branch of it (it goes back to the folder then). A front end opens such a folder in this session's window instead of in a
    /// second session of the same program, which would follow this one as a guest.
    pub fn has_folder_of(&self, file: &Path) -> bool {
        let folder = |manifest: &Path| manifest.parent().map(|dir| std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf()));
        let own = [self.branches_manifest(), self.saving_to().map(Path::to_path_buf)];
        layout::is_manifest(file) && own.iter().flatten().any(|own| folder(own) == folder(file))
    }

    /// Whether this session follows another program that hosts its folder.
    pub fn follows_host(&self) -> bool {
        self.guest.is_some()
    }

    /// The state the files of the folder are in, which is another one after they were written, and whether they lack
    /// changes. For a session that follows a host, which folds, it is the last number the host folded, read from the disk.
    pub fn written(&self) -> (Option<u64>, bool) {
        let Some(joined) = &self.guest else { return (self.in_folder(), self.in_folder() != Some(self.history.state())) };
        let folded = self.stored_at.as_deref().and_then(Path::parent).and_then(|dir| journal::folded_seq(&openecraft_core::fsys::Native, dir).ok());
        (folded, !joined.unconfirmed.is_empty() || folded.is_none_or(|folded| folded < joined.seen))
    }

    /// Sends the steps of the log after `journaled` to the host this session follows.
    pub(super) fn send_to_host(&mut self, fresh: &[(u64, Txn)]) {
        let Some(joined) = &mut self.guest else { return };
        for (step, txn) in fresh.iter().filter(|(_, t)| sent(t)) {
            if joined.unconfirmed.is_empty() {
                joined.after = joined.after.max(joined.received);
            }
            let txn = named(txn.clone());
            joined.guest.send(*step, txn.clone());
            joined.unconfirmed.push((*step, txn));
        }
    }

    /// Hands the lines the journal took to the guests of this host, on the disk first when
    /// a guest follows; a line the journal refused, or a flush that failed, makes the guests
    /// read the files again. On a share the host also checks its lease after the flush: one
    /// that lost it publishes nothing (the new host does not replay what it wrote then), and a
    /// check that failed for a moment (the share) makes the guests read the files again, as a
    /// line not published would leave a gap in what they follow. The window waits for neither: they hear it once both are done
    /// ([`super::telling`]).
    pub(super) fn publish(&mut self, recorded: Vec<(u64, Txn)>, refused: bool) {
        let (Some(host), Some(journal)) = (&self.host, &mut self.journal) else { return };
        if refused {
            let seq = journal.seq();
            return self.tell(Word::Reset(seq));
        }
        // Nobody follows and nobody waits for an answer: the next guest reads them from the disk.
        if !host.has_guests() && self.to_guests.is_over() {
            for (seq, txn) in &recorded {
                host.publish(*seq, txn);
            }
            return;
        }
        let (flush, seq) = (journal.flush_beside(), journal.seq());
        self.tell(Word::Lines { lines: recorded, flush, seq });
    }

    /// Tells the guests `word` after what they are still to hear, beside the window where the session has a runner.
    fn tell(&self, word: Word) {
        if let Some(host) = &self.host {
            self.to_guests.tell(&self.runner.clone().unwrap_or_else(Runner::inline), host.teller(), word);
        }
    }

    /// The answer to a request, after the lines the guests are still to hear.
    fn tell_answer(&mut self, reply: local::Reply, answer: local::Answer) {
        let applied = matches!(answer, local::Answer::Applied { .. } | local::Answer::AppliedBefore { .. });
        let flush = self.journal.as_mut().filter(|_| applied).map(journal::Journal::flush_beside);
        self.tell(Word::Answer { reply, answer, flush });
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
                    joined.refuse(&ids);
                    self.refused.push(tr_fmt!("{}: the project was read again from the program that has it open", why));
                    joined.sort_published(&mut lines);
                }
                // This program cannot write to the folder: its changes are taken back by the
                // files read again (which follow), told once, not at every edit.
                Event::NotAdmitted { ids, why } => {
                    joined.refuse(&ids);
                    if !std::mem::replace(&mut joined.not_admitted, true) {
                        self.refused.push(tr_fmt!("{}: the project was read again from the program that has it open", why));
                    }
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
                    changed |= self.replay_lines(&std::mem::take(&mut lines), &|op| joined.later(op)).changed();
                    joined.refused.clear();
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
                    // Not told as a change of others: it also takes back what the host refused.
                    changed |= self.rebase_onto(project, false);
                    joined.sort_published(&mut lines);
                    changed |= self.replay_lines(&std::mem::take(&mut lines), &|op| joined.later(op)).changed();
                }
                // The host's user has not let this computer in yet: told once per code, with what
                // the keys met before say of the host.
                Event::Waiting { code: _, host, why } => self.refused.push(waiting_note(host.as_ref(), why)),
                Event::HostKey(seen) => self.refused.push(waiting_note(Some(&seen), String::new())),
                Event::Denied(why) => self.refused.push(why),
                Event::Gone(_) => {
                    self.replay_lines(&lines, &|op| joined.later(op));
                    joined.waiting.extend(events);
                    self.take_over_host(joined, 1);
                    return true;
                }
            }
        }
        changed |= self.replay_lines(&lines, &|op| joined.later(op)).changed();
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
    /// `others`: what it changes of a step is told at its undo.
    /// Returns whether the project changed.
    fn rebase_onto(&mut self, project: Project, others: bool) -> bool {
        if project == self.prj.project {
            return false;
        }
        self.replay_lines(&[diff_line(&self.prj.project, &project)], &|_| others);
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
    /// undo takes the change back; its undo is refused naming the
    /// author of the line, where `others` tells the op as a change of others.
    fn replay_lines(&mut self, lines: &[Line], others: &dyn Fn(&engine::TypedOp) -> bool) -> engine_replay::Report {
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
            let after = |p: &Project| replay(p, &mut engine_replay::Report::default());
            // The last line that wrote what the op writes.
            let who = |op: &engine::TypedOp| {
                if !others(op) {
                    return None;
                }
                let wrote = |l: &&Line| l.ops.iter().any(|o| matches!(o, LineOp::Typed(o) if engine::meet(o, op)));
                let line = lines.iter().rev().find(wrote).or(lines.last())?;
                // The files read again have no line of the journal, nor its time.
                let time = if line.seq == 0 { String::new() } else { line.time.clone() };
                let by = line.client.parse().ok().filter(|n| *n > 0).map_or(engine::UNKNOWN, engine::ClientId);
                Some((by, engine::Who { author: line.author.clone(), time }))
            };
            self.sync_others(after, after, &who);
        }
        report
    }

    /// The host this session followed is gone: it hosts the folder now, or follows the
    /// program that took it over first ([`Session::take_over_files`]). While a program holds the
    /// folder that does not say where it listens, the session writes nothing, keeps its
    /// transactions and tries again with the next [`Session::serve_clients`] (`tries`: how often it
    /// asks now); so it does on a share that fails ([`Unhosted`]).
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
        if local::Client::join_to_read(&fs, &dir).is_err() && tries == 1 {
            return wait(self, joined);
        }
        let after = joined.after.max(joined.own);
        self.confirm_folded(&dir, &mut joined.unconfirmed, after);
        self.open_journal(&dir);
        match self.host_or_join(&manifest, joined.unconfirmed.clone(), tries) {
            Found::Joined(next) => {
                self.journal = None;
                self.guest = Some(*next);
                return;
            }
            Found::Silent => return wait(self, joined),
            Found::Unhosted => return self.unhosted_after(joined.seen),
            Found::Host | Found::Alone => {}
        }
        let mut told: BTreeMap<u64, Line> = joined.recent.iter().map(|l| (l.seq, l.clone())).collect();
        told.extend(joined.held.iter().map(|(seq, txn)| (seq, txn)).chain(&joined.mine).map(|(seq, txn)| (*seq, Line::at(*seq, 0, "", txn, txn.time_ms))));
        if self.take_over_files(&manifest, &dir, Left { unconfirmed: joined.unconfirmed, seen: joined.seen, told, after }) {
            self.replay_notes.push(tr("The program that had the project open closed: this window writes the project folder now").to_string());
        }
    }

    /// Drops the transactions of `unconfirmed` the files hold: a host folded their lines, which are in
    /// the history then. Those still in the journal are not looked for: the next host knows
    /// them by their names, and only it knows how far it read there.
    fn confirm_folded(&self, dir: &Path, unconfirmed: &mut Vec<(u64, Txn)>, after: u64) {
        if !unconfirmed.is_empty() {
            confirm_journaled(unconfirmed, journal_history::kept_after(&openecraft_core::fsys::Native, dir, self.prj.client, 0), after);
        }
    }

    /// The journal of this session in the folder `dir`, naming its author.
    fn open_journal(&mut self, dir: &Path) {
        let opened = journal::Journal::open(openecraft_core::fsys::native(), dir, self.prj.client);
        self.journal_opened(Some(opened));
        if let Some(j) = &mut self.journal {
            j.set_author(&self.writer.author);
        }
    }

    /// A session without a host on a share ([`Unhosted`]) saw the number `seen` of its journal.
    fn unhosted_after(&mut self, seen: u64) {
        if let Some(u) = &mut self.unhosted {
            u.seen = u.seen.max(seen);
        }
    }

    /// A session that follows no host and hosts no more hosts its folder again with what `left`
    /// holds, or follows the program that hosts it now, sending it that; on a share neither when
    /// the share fails ([`Unhosted`]). Asks `tries` times for a host that has not said where it is.
    fn host_or_follow_after(&mut self, mut left: Left, tries: usize) {
        let Some(manifest) = self.stored_at.clone() else { return };
        let Some(dir) = manifest.parent().map(Path::to_path_buf) else { return };
        self.confirm_folded(&dir, &mut left.unconfirmed, left.after);
        self.open_journal(&dir);
        match self.host_or_join(&manifest, left.unconfirmed.clone(), tries) {
            Found::Joined(joined) => {
                self.journal = None;
                self.guest = Some(*joined);
            }
            Found::Unhosted => self.unhosted_after(left.seen),
            // A folder no longer told to lie on a share, held by a program that does not say where it listens.
            Found::Silent => {
                _ = self.unhost(left.unconfirmed, String::new());
                self.unhosted_after(left.seen);
            }
            Found::Host | Found::Alone => {
                self.take_over_files(&manifest, &dir, left);
            }
        }
    }

    /// The session hosts the folder `dir` of `manifest` now. It reads the files as the base of its
    /// next fold and of its project: the files, the lines the old host left in the journal, what the old
    /// host told and has no line of, and the transactions it never took, which are journaled. Its
    /// lines are numbered after every number it saw, so that no number is given twice. False when
    /// it does not host after all: a new host on a share that cannot read the lines of the old one,
    /// or record how far it did.
    fn take_over_files(&mut self, manifest: &Path, dir: &Path, mut left: Left) -> bool {
        self.finish_fold();
        let fs = openecraft_core::fsys::Native;
        // Read as the host: nobody writes them now. The load finishes a fold the old host was
        // ended in. The files as they are: the base of the next fold, which compares the whole project.
        let disk = ProjectFolderStore::open(manifest).and_then(|f| f.load()).ok().map(|loaded| {
            let mut disk = loaded.project;
            disk.normalize();
            disk
        });
        let pending = match &self.host {
            // On a share also those of a host asleep that still holds them.
            Some(host) if host.on_share() => match share::taken_over_lines(&fs, dir, host) {
                Ok(pending) => Some(pending),
                Err(e) => {
                    self.give_up_share(left.unconfirmed, left.seen, openecraft_i18n::io_error(&e));
                    return false;
                }
            },
            _ => replay::pending(&fs, dir).ok(),
        };
        self.unhosted = None;
        // The journal before the history: a fold of a host between moved the lines from one to the other.
        if let Some(pending) = &pending {
            // Not by a line without its values: the project does not get them by its replay.
            confirm_journaled(&mut left.unconfirmed, pending.lines().iter().filter(|l| !l.lacks_values()).cloned().collect(), left.after);
        }
        self.confirm_folded(dir, &mut left.unconfirmed, left.after);
        let mut project = disk.clone().unwrap_or_else(|| self.prj.project.clone());
        if disk.is_some() {
            self.stored = disk.map(Arc::new);
        }
        // The lines the files lack by number: what this session heard, and the journal's own over it.
        let folded = journal::folded_seq(&fs, dir).unwrap_or(0);
        let mut lines = left.told;
        lines.retain(|seq, _| *seq > folded);
        lines.extend(pending.iter().flat_map(replay::Pending::lines).map(|l| (l.seq, l.clone())));
        if let Some(journal) = &mut self.journal {
            journal.know(lines.values());
        }
        // With the values of what they set whole, which a line only names.
        let whole = |txn: &Txn| txn.ops.iter().map(|op| if let Op::Typed(op) = op { LineOp::Typed(op.clone()) } else { LineOp::of(op) }).collect();
        let own = left.unconfirmed.iter().map(|(_, txn)| Line { ops: whole(txn), ..Line::at(0, 0, "", txn, txn.time_ms) });
        for line in lines.into_values().chain(own) {
            engine_replay::replay(&mut project, &line, &mut engine_replay::Report::default());
        }
        let mut report = engine_replay::Report::default();
        if let Some(pending) = &pending {
            report = pending.replay_over(&mut self.prj.project.clone());
            self.replayed = pending.segments().to_vec();
            self.confirmed.extend(pending.seqs());
        }
        self.rebase_onto(project, false);
        let on_share = self.host.as_ref().is_some_and(local::Host::on_share);
        if let Some(journal) = &mut self.journal {
            journal.go_on_after(left.seen.max(pending.as_ref().map_or(0, replay::Pending::max_seq)));
            // Those of a journal before this one: its lines are replayed by the next host.
            self.own_lines.clear();
            for (step, txn) in &left.unconfirmed {
                if let (Ok(seq), true) = (journal.record(txn), on_share) {
                    keep_own_line(&mut self.own_lines, seq, *step, txn);
                }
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
        true
    }

    /// Replays the lines of `pending` over the project and every undo state; their segments go
    /// after the next fold. What the replay did to the project.
    fn replay_pending(&mut self, pending: &replay::Pending) -> engine_replay::Report {
        let all = |p: &Project| {
            let mut p = p.clone();
            pending.replay_over(&mut p);
            p
        };
        let mut probe = self.prj.project.clone();
        let report = pending.replay_over(&mut probe);
        if report.changed() {
            self.sync(all);
        }
        self.replayed = pending.segments().to_vec();
        self.confirmed.extend(pending.seqs());
        report
    }

    /// A session that opened a folder on a share and took it over from a host whose lease ran
    /// out (asleep on another computer, its program still holds its journal) replays that host's
    /// lines, which the replay on opening left to it, and records how far it read them
    /// ([`share::taken_over_lines`]): the old host sends what it writes later to this one. One
    /// that cannot read them, or record how far it did, does not host ([`Unhosted`]).
    pub(super) fn replay_taken_over(&mut self) {
        let Some(dir) = self.stored_at.as_deref().and_then(Path::parent).map(Path::to_path_buf) else { return };
        let Some(host) = self.host.as_ref().filter(|h| h.on_share() && !h.taken_over().is_empty()) else { return };
        let pending = match share::taken_over_lines(&openecraft_core::fsys::Native, &dir, host) {
            Ok(pending) => pending,
            Err(e) => return self.give_up_share(Vec::new(), 0, openecraft_i18n::io_error(&e)),
        };
        let report = self.replay_pending(&pending);
        if let Some(journal) = &mut self.journal {
            journal.go_on_after(pending.max_seq());
            journal.know(pending.lines());
        }
        // The folder lacks what was replayed: the next fold writes it.
        self.unfolded_since = Some(0);
        if report.changed() {
            self.replay_notes.push(tr_fmt!("{} changes of the operation journal were not in the files yet: they were replayed", report.applied + report.merged));
        }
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

    /// The requests to join that wait for this program's user ([`share::peer::Approvals`]);
    /// none when it hosts nothing.
    pub fn join_requests(&self) -> Vec<share::peer::JoinRequest> {
        self.host.as_ref().map(|host| host.approvals().pending(openecraft_core::uuid::now_ms())).unwrap_or_default()
    }

    /// Lets in the computer of exactly the request `shown` ([`Session::join_requests`]); false when it waits no more.
    pub fn approve_join(&self, shown: &share::peer::JoinRequest) -> bool {
        self.host.as_ref().is_some_and(|host| host.approvals().approve(shown, openecraft_core::uuid::now_ms()))
    }

    /// Keeps out the computer of exactly the request `shown`; false when it waits no more.
    pub fn deny_join(&self, shown: &share::peer::JoinRequest) -> bool {
        self.host.as_ref().is_some_and(|host| host.approvals().deny(shown, openecraft_core::uuid::now_ms()))
    }

    /// The editors of other users the host's user let in; none when it hosts nothing.
    pub fn editors(&self) -> Vec<share::peer::Editor> {
        self.host.as_ref().map(|host| host.approvals().editors(openecraft_core::uuid::now_ms())).unwrap_or_default()
    }

    /// Ends the stay of `editor`: it changes the project no more until it is let in again.
    pub fn end_editor(&self, editor: &share::peer::Editor) {
        if let Some(host) = &self.host {
            host.approvals().end_editor(editor, openecraft_core::uuid::now_ms());
        }
    }

    /// The host this session joined whose key the keys met warn of, which gets nothing until this
    /// program's user confirms it, and whether the session joined to edit.
    pub fn host_to_confirm(&self) -> Option<(local::Seen, bool)> {
        self.guest.as_ref().and_then(|joined| joined.guest.client().host_to_confirm())
    }

    /// The user confirmed the host of the device key `key` ([`Session::host_to_confirm`]).
    pub fn confirm_host(&self, key: &str) {
        if let Some(joined) = &self.guest {
            joined.guest.client().confirm_host(key);
        }
    }

    /// The readers the host remembers for the project; none when it hosts nothing.
    pub fn remembered_readers(&self) -> Vec<share::peer::Peer> {
        self.host.as_ref().map(|host| host.approvals().remembered_readers()).unwrap_or_default()
    }

    /// Forgets the reader of the device key `key`: it asks again. An error when that cannot be kept.
    pub fn forget_reader(&self, key: &str) -> std::io::Result<()> {
        self.host.as_ref().map_or(Ok(()), |host| host.approvals().forget_reader(key))
    }

    /// Whether this session hosts its folder for other programs.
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
        let retried = self.retry_hosting();
        let mut followed = self.follow(can_commit) || retried;
        self.take_merged();
        if can_commit && self.foreign_due() {
            let due = self.save_as_for_foreign();
            followed |= self.settle_foreign();
            if let Some(due) = due {
                self.save_as_settled(due);
                self.start_save_as();
            }
        }
        if followed {
            self.clamp_page();
        }
        // Another program took the folder of the share over (this computer slept past the lease).
        if self.host.as_ref().is_some_and(local::Host::lost) {
            self.leave_lost_host(1);
            return true;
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
        self.serving = true;
        for local::Incoming { request, author, reply } in std::mem::take(&mut self.requests) {
            if !reply.take() {
                continue;
            }
            let rev = self.history.rev;
            let answer = match request {
                // A host that lost the lease answers nothing: the guest asks the new host.
                _ if self.host.as_ref().is_some_and(local::Host::lost) => None,
                // Folded once the project has moved to its new folder.
                local::Request::Fold if self.saving_to().is_some() => Some(local::Answer::Refused(tr("The project is being saved.").to_string())),
                local::Request::Fold => Some(self.fold_for_client()),
                local::Request::Apply(txn) => self.apply_for_client(txn, &author),
                // Answered by the listener.
                _ => Some(local::Answer::Refused(String::new())),
            };
            changed |= matches!(answer, Some(local::Answer::Applied { .. })) || self.history.rev != rev;
            // Without an answer the connection closes: the guest hears none ([`local::Failed::Unanswered`]).
            if let Some(answer) = answer {
                self.tell_answer(reply, answer);
            }
        }
        self.serving = false;
        if self.host.as_ref().is_some_and(local::Host::lost) {
            self.leave_lost_host(1);
            return true;
        }
        if changed {
            self.clamp_page();
        }
        changed
    }

    /// This session hosted its folder on a share, and another program took it over (this
    /// computer slept past the lease): it writes and confirms nothing more. The requests it
    /// holds go unanswered and its listener closes, so that its guests take their transactions
    /// to the new host. It follows the new host too ([`Session::host_or_follow_after`]) and sends it its
    /// own steps that host did not read from its journal: those after the point it recorded
    /// ([`journal::write_cut`]). Without that point it sends all those the files lack: the new
    /// host has not read the journal yet (it reads them too, and knows those sent again by their
    /// names), or took over without the session file of this one, whose lines it leaves to
    /// this program. Its journal goes: its lines after that point are never read. Asks `tries`
    /// times for a new host that has not said where it is.
    fn leave_lost_host(&mut self, tries: usize) {
        self.requests.clear();
        // Written or refused by the fence of the lease: what the files lack is known then.
        let at = self.stored_at.clone();
        self.finish_fold();
        if self.stored_at != at {
            // A Save as ended with it: the project left this host with its folder.
            return;
        }
        self.to_guests.finish();
        let Some(host) = self.host.take() else { return };
        self.keep_approvals(&host);
        drop(host);
        self.lease = None;
        // The new host has the steps or gets them: none is discarded.
        self.discarded = false;
        let dir = self.stored_at.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        let (mut own, mut seen) = (Vec::new(), 0);
        if let (Some(mut journal), Some(dir)) = (self.journal.take(), dir) {
            _ = journal.flush();
            seen = journal.seq();
            let fs = openecraft_core::fsys::Native;
            // A folded number that cannot be read sends all it kept.
            let after = journal::cut(&fs, &dir, journal.client(), journal.session()).unwrap_or_else(|| journal::folded_seq(&fs, &dir).unwrap_or(0));
            own = self.own_lines.iter().filter(|(seq, _, txn)| *seq > after && sent(txn)).map(|(_, step, txn)| (*step, txn.clone())).collect();
        }
        self.own_lines.clear();
        self.replay_notes.push(tr("Another program took over the project on the share while this one did not renew its session: this window follows it now").to_string());
        self.host_or_follow_after(Left::own(own, seen), tries);
    }

    /// Keeps whom the user let in for the next time this session hosts the folder ([`Session::host_with`]).
    fn keep_approvals(&mut self, host: &local::Host) {
        if let Some(dir) = self.stored_at.as_deref().and_then(Path::parent) {
            self.approvals_before = Some((dir.to_path_buf(), Arc::clone(host.approvals())));
        }
    }

    /// Every way a session gives up its host (close, another project, another folder) goes
    /// through here: it answers the guests of this program first ([`Session::answer_last_requests`])
    /// and folds what they sent into the folder they edit, then drops the host and the requests
    /// it holds (a guest of another program asks its next host again). A host that lost the
    /// lease of a share leaves through [`Session::leave_lost_host`]. It folds only steps, as
    /// [`Session::fold_committed`] (the project of the start stays out).
    pub(super) fn leave_host(&mut self) {
        self.wait_for_files();
        self.leave_guest();
        if self.host.is_some() {
            self.answer_last_requests();
            self.fold_committed();
            // Another program took the share over and nobody noticed yet: what it did not read goes
            // to it, unless the user discards it; the steps it read are its own.
            let lost = self.host.as_ref().is_some_and(local::Host::on_share) && self.lease_lost();
            if lost && !std::mem::take(&mut self.discarded) && self.unfolded_since.is_some() {
                self.leave_lost_host(ANNOUNCE_TRIES);
                self.leave_guest();
                self.fold_committed();
            }
        }
        self.requests.clear();
        self.to_guests.finish();
        // The lease of a share went with the host (handed over, unless lost): nothing fences a
        // write from here, and what that fold left stays in the journal.
        if let Some(host) = self.host.take() {
            self.keep_approvals(&host);
            if host.on_share() {
                self.lease = None;
                self.unfolded_since = None;
            }
        }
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

    /// Whether the files another program changed are to be read now ([`Session::settle_foreign`]):
    /// at once, or after the wait once they could not be read.
    fn foreign_due(&self) -> bool {
        self.folding.is_none() && self.foreign.is_some() && self.fold_retry.is_none_or(|_| self.fold_due((self.clock)()))
    }

    /// After a fold that kept files another program changed meanwhile ([`super::Foreign`]): reads the
    /// project again from the files, makes the changes made here on it again ([`replay::redo`])
    /// and folds them. Not while an edit is open. Call it only where the project may change under
    /// the front end. Returns whether the project changed.
    pub(super) fn settle_foreign(&mut self) -> bool {
        self.finish_fold();
        let rev = self.history.rev;
        self.take_merged();
        if self.foreign.is_some() && !self.has_open_ops() {
            // An undo since the last commit has no line yet.
            self.feed_journal();
        }
        for _ in 0..FOREIGN_TRIES {
            if self.foreign.is_none() || self.has_open_ops() || self.discarded || self.lost {
                break;
            }
            // The edits since go to the files they fit first, but not into files git changed.
            if self.foreign.as_ref().is_some_and(|foreign| !foreign.unread) && self.folded_rev != Some(self.history.rev) {
                self.fold();
                if self.fold_retry.is_some() {
                    break;
                }
            }
            if !self.read_foreign() {
                break;
            }
            self.fold();
        }
        self.history.rev != rev
    }

    /// Puts the project of the files with the changes made here in place: the steps of this
    /// session stay undoable, the other program's changes are no step. Where both changed one
    /// value the files' stays and the conflict joins those of the replay. Files that cannot be read
    /// change nothing: the lines stay in the journal and the read is tried again after a wait.
    fn read_foreign(&mut self) -> bool {
        if self.stored.is_none() {
            return self.read_split();
        }
        let (Some(foreign), Some(manifest)) = (&self.foreign, self.stored_at.clone()) else { return false };
        let mut files = match self.folder(&manifest).and_then(|f| f.load()) {
            Ok(loaded) => loaded.project,
            Err(e) => {
                self.retry_fold(e);
                return false;
            }
        };
        files.normalize();
        openecraft_core::line::migrate(&mut files);
        let seq = self.journal.as_ref().map_or(0, |j| j.seq());
        let (project, report) = replay::redo(&files, &foreign.base, self.history.committed(), seq);
        if foreign.files > 0 {
            self.replay_notes.push(replay::redone_note(foreign.files));
        }
        let (found, waiting) = (report.conflicts.len(), std::mem::take(&mut self.replay_conflicts));
        let listed = waiting.len();
        let list = crate::conflicts::join(waiting, report.conflicts, &self.prj.project, &project);
        self.foreign = None;
        self.stored = Some(Arc::new(files));
        (self.folded_rev, self.stored_checked, self.fold_retry) = (None, false, None);
        self.rebase_onto(project, true);
        // No step of this session: the files and the lines in the journal hold it.
        self.journaled = self.history.log().entries().last().map_or(0, |e| e.seq);
        let now = (self.clock)();
        (self.unfolded_since, self.last_edit) = (Some(now), now);
        if let Some(seq) = self.journal.as_ref().map(journal::Journal::seq) {
            self.tell(Word::Reset(seq));
        }
        if found > 0 || list.len() != listed {
            self.replay_list = super::next_list();
        }
        self.replay_conflicts = list;
        if found > 0 {
            self.replay_notes.push(replay::conflicts_note(found));
            self.undecided = true;
        }
        true
    }

    /// [`Session::read_foreign`] of a split project after a merge of git: a Save writes the changes made here.
    fn read_split(&mut self) -> bool {
        let (Some(foreign), Some(index)) = (&self.foreign, self.file_name.as_deref().map(Path::new)) else { return false };
        let (mut files, tracked) = match super::open_split(index) {
            Ok(read) => read,
            Err(e) => {
                self.retry_fold(e);
                return false;
            }
        };
        files.normalize();
        openecraft_core::line::migrate(&mut files);
        let (project, report) = replay::redo(&files, &foreign.base, self.history.committed(), 0);
        let same = project == files;
        (self.foreign, self.fold_retry, self.tracked) = (None, None, Some(tracked));
        if !report.conflicts.is_empty() {
            self.replay_notes.push(replay::conflicts_note(report.conflicts.len()));
            self.replay_conflicts = crate::conflicts::join(std::mem::take(&mut self.replay_conflicts), report.conflicts, &self.prj.project, &project);
            self.replay_list = super::next_list();
        }
        self.rebase_onto(project, true);
        self.saved = same.then(|| self.history.state());
        true
    }

    /// Before the session leaves its folder: the conflicts with files another program changed
    /// while it was open that the user has not decided go into the journal as lines no fold
    /// holds, so that the next open asks for them. A line each: one the journal refuses loses no other.
    pub(super) fn keep_undecided(&mut self) {
        if !std::mem::take(&mut self.undecided) || self.discarded || self.unfolded_since.is_some() {
            return;
        }
        if let Some(journal) = &mut self.journal {
            for c in &self.replay_conflicts {
                _ = journal.record(&Txn::new(self.history.client, engine::Origin::Editor, replay::UNDECIDED, 0, vec![engine::Op::Typed(c.line.clone())]));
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
        self.settle_foreign();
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

    /// Applies a transaction of another program as one step, journaled, and flushed before
    /// it is confirmed (others act on it: [`Session::tell_answer`]), its line naming `author`. An op whose value changed here meanwhile refuses it
    /// whole. On a share only while this session holds the lease: one that
    /// lost it, or cannot check it for a moment (the share), answers nothing (none), and the
    /// guest sends it again, to this host or the new one. A check of the lease that fails after
    /// the line is written answers nothing either: whether the new host read the line is not
    /// known. A transaction sent again that is in the project already is known by its name and
    /// not applied a second time ([`journal::Journal::number_of`]).
    fn apply_for_client(&mut self, txn: openecraft_core::engine::Txn, author: &str) -> Option<local::Answer> {
        if self.host.as_ref().is_some_and(|host| host.confirm().is_err()) {
            return None;
        }
        let mut before_now = false;
        let apply = |s: &mut Self| -> Result<u64, String> {
            if let Some(seq) = s.journal.as_ref().and_then(|j| j.number_of(&txn.sent)) {
                before_now = true;
                return Ok(seq);
            }
            let last = |s: &Self| s.history.log().entries().last().map_or(0, |e| e.seq);
            let made = last(s);
            let command = if txn.command.is_empty() { "client" } else { txn.command.as_str() };
            let before = s.journal.as_ref().map_or(0, |j| j.seq());
            if let Some(j) = s.journal.as_mut().filter(|_| !author.is_empty()) {
                j.set_author(author);
            }
            // The handlers of the program that made it answer it.
            (s.history.told_only, s.history.cause, s.history.operation, s.history.sent) = (true, txn.cause, txn.operation, txn.sent);
            let applied = s.edit_ops(txn.origin, command, txn.ops);
            (s.history.told_only, s.history.cause, s.history.operation, s.history.sent) = (false, None, None, String::new());
            if let Some(j) = &mut s.journal {
                j.set_author(&s.writer.author);
            }
            applied.map_err(|e| e.to_string())?;
            // The guest's step, not this session's own ([`Session::leave_lost_host`]).
            s.own_lines.retain(|(seq, own, _)| *seq <= before || *own <= made);
            let seq = s.journal.as_ref().map_or(0, journal::Journal::seq);
            s.confirmed.extend(before + 1..=seq);
            Ok(seq)
        };
        Some(match apply(self) {
            Ok(seq) if before_now => local::Answer::AppliedBefore { seq },
            Ok(seq) => local::Answer::Applied { seq },
            Err(why) => local::Answer::Refused(why),
        })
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

    /// Flushes the journal to the disk and folds what the folder lacks (the app goes to the
    /// background), both beside the window where there is a runner.
    pub fn suspend(&mut self) {
        if let Some(journal) = &mut self.journal {
            // Asked for: nothing waits for it.
            drop(journal.flush_beside());
        }
        if self.stored.is_none() {
            return;
        }
        self.feed_journal();
        if self.unfolded() {
            self.fold_beside();
        }
    }
}

/// Drops the transactions of `unconfirmed` (by step) the host journaled before it went: `lines` are the
/// lines it left in the journal or the history. A line of a program that kept no name of the
/// transaction ([`Txn::sent`]) is compared by its ops, when it is numbered above `after`.
fn confirm_journaled(unconfirmed: &mut Vec<(u64, Txn)>, mut lines: Vec<Line>, after: u64) {
    unconfirmed.retain(|(_, txn)| txn.sent.is_empty() || lines.iter().all(|l| l.sent != txn.sent));
    lines.retain(|l| l.sent.is_empty() && l.seq > after);
    lines.sort_by_key(|l| l.seq);
    lines.dedup_by_key(|l| l.seq);
    unconfirmed.retain(|(_, txn)| match lines.iter().position(|l| is_line_of(l, txn)) {
        Some(at) => {
            lines.drain(..=at);
            false
        }
        None => true,
    });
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

/// What a guest shows while the host's user has not let its computer in, or when it let it in
/// with a key the keys met warn of: the code to compare, and what the keys met before say of
/// who answered as the host ([`share::peer::Recognition`]). Without a code (the host asked nothing) its key is what can be compared.
fn waiting_note(seen: Option<&local::Seen>, why: String) -> String {
    use share::peer::Recognition;
    let Some((host, recognition, code)) = seen else { return why };
    match recognition {
        Recognition::Renamed { .. } | Recognition::Unread => {
            let compare = if code.is_empty() { tr_fmt!("Compare its key with the one its program shows: {}", host.key) } else { tr_fmt!("Double-check the code {}.", code) };
            [recognition.host_warning().unwrap_or_default(), compare].join(" ")
        }
        Recognition::DoubleCheck { .. } if code.is_empty() => tr_fmt!("The host {} ({}) has a different key than last time. Compare the key with the one its program shows: {}", host.user, host.computer, host.key),
        Recognition::NewComputer if code.is_empty() => tr_fmt!("New computer for {}: {}. Compare its key if unsure: {}", host.user, host.computer, host.key),
        _ if code.is_empty() => why,
        Recognition::DoubleCheck { .. } => tr_fmt!("The host {} ({}) has a different key than last time. Double-check the code {}.", host.user, host.computer, code),
        Recognition::NewComputer => tr_fmt!("New computer for {}: {}. Compare the code {} if unsure.", host.user, host.computer, code),
        Recognition::Known { .. } => tr_fmt!("Connected with {} ({}). Waiting for it to let this computer in; the code is {}.", host.user, host.computer, code),
        Recognition::New => tr_fmt!("Waiting for {} ({}) to let this computer in; the code is {}.", host.user, host.computer, code),
    }
}

#[cfg(test)]
mod tests;
