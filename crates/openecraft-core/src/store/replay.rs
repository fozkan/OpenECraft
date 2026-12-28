//! The replay of the operation journal on open (plan 3.26 PR 3): the lines of `journal/`
//! after the last folded number (`journal/seq.json`) are transactions the files of the
//! project folder do not hold yet (the program was ended before their fold). Opening the
//! folder applies them again ([`Pending::replay`], through `engine::replay`): an op whose
//! target holds its new value counts as applied, one that holds its old value is applied, a
//! stale one is merged where it and the files changed different properties and is a
//! conflict otherwise. The hash check ([`ProjectFolder::changed_since_fold`]) tells whether
//! the files changed since the last fold (a `git pull`, a branch switch, another program):
//! the replay is then one over foreign changes. The session folds the replayed project and
//! then drops the segments it replayed ([`drop_replayed`]); until then a crash replays them
//! again, which changes nothing that is applied already.
//!
//! [`ProjectFolder::changed_since_fold`]: crate::store::ProjectFolder::changed_since_fold

use super::journal::{self, segments};
use crate::engine::journal::{Line, LineOp};
use crate::engine::replay::{self, Report};
use crate::engine::{self, ClientId, Origin, Txn, TypedOp};
use crate::fsys::FileSystem;
use crate::model::Project;
use openecraft_i18n::{io_error, tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

/// The lines of a journal that are not folded, in the order of their numbers.
#[derive(Debug, Default)]
pub struct Pending {
    lines: Vec<Line>,
    /// The segments read whole: all their lines are replayed or folded, so they go after the next fold.
    segments: Vec<String>,
    /// Segments, or lines of them, that cannot be read: they stay.
    errors: Vec<String>,
    /// The first segment that could not be read at all, as an error for the user.
    unread: Option<io::Error>,
    /// The highest number of the lines of each host taken over ([`pending_taken_over`]): how
    /// far the new host read them ([`journal::write_cut`]).
    taken_over: BTreeMap<(u16, String), u64>,
    /// The lowest number not folded of the segments of sessions that run now
    /// ([`journal::is_live`]): left to their program, neither replayed nor dropped.
    live: Option<u64>,
}

/// The command of a line that holds the conflicts the user had not decided when the project was
/// closed: no step of the history ([`crate::store::journal_history::past`]).
pub const UNDECIDED: &str = "undecided_conflicts";

/// What [`Pending::replay`] did.
#[derive(Clone, Debug, Default)]
pub struct Replayed {
    pub report: Report,
    /// The highest number replayed: a fold that records it or a higher one holds the lines.
    pub seq: u64,
    /// The segments read whole ([`drop_replayed`] after the fold).
    pub segments: Vec<String>,
    pub errors: Vec<String>,
    /// The files changed since the last fold (the hash check failed): the lines were replayed over foreign changes.
    pub foreign: bool,
    /// Lines of a session that runs now were left to its program ([`Pending::has_live`]).
    pub live: bool,
}

/// The lines of the journal of the project folder `project_dir` after the folded number; none without a journal.
pub fn pending(fs: &dyn FileSystem, project_dir: &Path) -> io::Result<Pending> {
    pending_taken_over(fs, project_dir, &[])
}

/// [`pending`] for the new host of a share that took over from the hosts of `from` (client
/// and session of their journals): their lines are replayed though their program still holds
/// them as live (a host stalled or asleep on another computer; the lease, not the lock, says
/// who writes), up to the last complete line.
pub fn pending_taken_over(fs: &dyn FileSystem, project_dir: &Path, from: &[(u16, &str)]) -> io::Result<Pending> {
    let folded = journal::folded_seq(fs, project_dir)?;
    let read = segments(fs, project_dir)?;
    let mut pending = Pending { errors: read.unreadable.iter().map(|(name, e)| format!("{name}: {}", io_error(e))).collect(), unread: read.unreadable.first().map(|(name, e)| journal::unread(name, e)), ..Pending::default() };
    let taken_over = |name: &str| {
        let (other, client, _, session, _, _) = journal::segment_key(name);
        (!other && from.contains(&(client, session.as_str()))).then_some((client, session))
    };
    for segment in read.segments {
        let host = taken_over(&segment.name);
        if host.is_none() && journal::is_left(fs, project_dir, &segment.name) {
            // Another program has the folder open: its lines are not in the files yet, and its fold puts them there.
            let first = segment.lines.iter().map(|l| l.seq).filter(|&seq| seq > folded).min();
            pending.live = pending.live.into_iter().chain(first).min();
            continue;
        }
        if let Some(host) = host {
            let read = pending.taken_over.entry(host).or_default();
            *read = segment.lines.iter().map(|l| l.seq).fold(*read, u64::max);
        }
        match &segment.error {
            Some(e) => pending.errors.push(format!("{} ({}): {}", segment.name, e.line, e.message)),
            None => pending.segments.push(segment.name.clone()),
        }
        pending.lines.extend(segment.lines.into_iter().filter(|l| l.seq > folded));
    }
    // In the order of their numbers; lines of one number from two sessions in the order of their segments.
    pending.lines.sort_by_key(|l| l.seq);
    Ok(pending)
}

impl Pending {
    /// No line to replay.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The segments to drop after the next fold, though no line is replayed (all are folded).
    pub fn segments(&self) -> &[String] {
        &self.segments
    }

    /// The journal holds lines of a session that runs now, not in the files yet: another
    /// program has the folder open ([`journal::is_live`]).
    pub fn has_live(&self) -> bool {
        self.live.is_some()
    }

    /// Part of the journal cannot be read: the edits in it are not known.
    pub fn has_unreadable(&self) -> bool {
        !self.errors.is_empty()
    }

    /// Why the files do not hold the whole project; none when nothing waits for a fold.
    pub fn waiting(&self) -> Option<&'static str> {
        if self.has_live() {
            Some(tr("Another program that has the project open has changes that are not in the files yet"))
        } else {
            (!self.is_empty()).then(|| tr("The operation journal holds changes of a program that ended before they reached the files"))
        }
    }

    /// The highest number of the lines of `session` of `client`, a host taken over, that were
    /// read ([`pending_taken_over`]); 0 without one.
    pub fn taken_over_seq(&self, client: u16, session: &str) -> u64 {
        self.taken_over.get(&(client, session.to_string())).copied().unwrap_or(0)
    }

    /// The error of a segment that could not be read, its lines not among those to replay.
    pub(crate) fn take_unread(&mut self) -> Option<io::Error> {
        self.unread.take()
    }

    /// The highest number of the lines to replay; 0 without one.
    pub fn max_seq(&self) -> u64 {
        self.lines.iter().map(|l| l.seq).max().unwrap_or(0)
    }

    /// The lines to replay, by number.
    pub fn lines(&self) -> &[Line] {
        &self.lines
    }

    /// The numbers of the lines to replay.
    pub fn seqs(&self) -> impl Iterator<Item = u64> + '_ {
        self.lines.iter().map(|l| l.seq)
    }

    /// Replays the lines over `prj` and keeps them: for every state of an undo history (a
    /// takeover, `History::rebase`), [`Pending::replay`] for the report.
    pub fn replay_over(&self, prj: &mut Project) -> Report {
        let mut report = Report::default();
        for line in &self.lines {
            replay::replay(prj, line, &mut report);
        }
        report
    }

    /// Replays the lines over `prj`, the project of the files; `foreign`: the files changed
    /// since the last fold.
    pub fn replay(self, prj: &mut Project, foreign: bool) -> Replayed {
        let mut report = self.replay_over(prj);
        report.settle(prj);
        // Never a number at or above a line of a running session: a fold that records it would count that line as folded.
        let seq = self.lines.iter().map(|l| l.seq).max().unwrap_or(0).min(self.live.map_or(u64::MAX, |first| first - 1));
        Replayed { report, seq, segments: self.segments, errors: self.errors, foreign, live: self.live.is_some() }
    }
}

impl Replayed {
    /// The notes for the user, in the language of the moment.
    pub fn notes(&self) -> Vec<String> {
        let r = &self.report;
        let mut notes = Vec::new();
        if r.changed() {
            notes.push(match self.foreign {
                true => tr_fmt!("{} changes of the operation journal were not in the files yet: they were replayed over the files another program changed since", r.applied + r.merged),
                false => tr_fmt!("{} changes of the operation journal were not in the files yet: they were replayed", r.applied + r.merged),
            });
        }
        if !r.conflicts.is_empty() {
            notes.push(conflicts_note(r.conflicts.len()));
        }
        if r.lost > 0 {
            notes.push(tr_fmt!("{} changes of whole fields in the operation journal cannot be replayed: the journal does not hold their values", r.lost));
        }
        if self.live {
            notes.push(tr("Another program that has the project open has changes in the operation journal that are not in the files yet: they are left to it").to_string());
        }
        notes.extend(self.errors.iter().map(|e| tr_fmt!("A segment of the operation journal cannot be read and stays: {}", e)));
        notes
    }
}

/// What was changed between `before` and `now` made again over `files`: a host whose fold met
/// files another program changed reads the project again from them (`files`), and `before` is its
/// project at the last fold that kept no such file. Gives the project with both changes and what
/// the replay did; where both changed one value the files keep theirs, a conflict of the line
/// `seq`. The counter of the ids and the client number are of the working copy: they go on from
/// `now` and conflict with nothing.
pub fn redo(files: &Project, before: &Project, now: &Project, seq: u64) -> (Project, Report) {
    let counts = |op: &TypedOp| matches!(op, TypedOp::SetField { after, .. } if matches!(after.name(), "next_id" | "client"));
    // The ops themselves, also those of whole fields, which a line of the journal only names.
    let ops = engine::diff(before, now).into_iter().filter(|op| !counts(op)).map(LineOp::Typed).collect();
    let line = Line { ops, ..Line::at(seq, 0, "", &Txn::new(ClientId(0), Origin::Editor, "foreign_files", 0, Vec::new()), 0) };
    let mut next = files.clone();
    next.next_id = if next.client == now.client { next.next_id.max(now.next_id) } else { now.next_id };
    next.client = now.client;
    next.id_floor.0 = next.id_floor.0.max(now.id_floor.0);
    if let Some(own) = now.clients.get(now.client).filter(|_| next.clients.get(now.client).is_none()) {
        next.clients.add(own.clone());
    }
    // A new object under an id the files have for another one: never taken for the same, as a line replayed twice is.
    let taken = |op: &LineOp| match op {
        LineOp::Typed(create @ TypedOp::Create { object, .. }) if engine::object::find(files, object.id()).is_some_and(|(_, theirs)| theirs != *object) => {
            Some(replay::Conflict { seq, target: object.id().to_string(), property: "id".into(), ours: None, line: create.clone() })
        }
        _ => None,
    };
    let taken: Vec<replay::Conflict> = line.ops.iter().filter_map(taken).collect();
    let mut report = Report::default();
    replay::replay(&mut next, &line, &mut report);
    report.settle(&next);
    report.conflicts.extend(taken);
    (next, report)
}

/// The note that the project was read again with `files` files of another program ([`redo`]).
pub fn redone_note(files: usize) -> String {
    tr_fmt!("Another program changed files of the project meanwhile ({}): the project was read again with them and the changes made here were made on it again", files)
}

/// The note of `n` conflicts the files' values won.
pub fn conflicts_note(n: usize) -> String {
    tr_fmt!("{} changes of the operation journal conflict with changes made to the files meanwhile: the files keep their values", n)
}

/// Removes the segments `names` of the journal of `project_dir` once a fold recorded `seq`
/// or a higher number: those whose lines all have such a number. Their lines go to the
/// history first ([`crate::store::journal_history::keep`]). Returns how many went.
pub fn drop_replayed(fs: &dyn FileSystem, project_dir: &Path, names: &[String], seq: u64) -> usize {
    let dir = project_dir.join(journal::DIR);
    let read = |name: &String| {
        let path = dir.join(name);
        // A named pipe put in its place since: reading it would not end.
        fs.stat(&path).ok().filter(|s| !s.is_special)?;
        Some((name.clone(), fs.read(&path).ok()?))
    };
    // A segment's lines after its cut are never read (a host that lost the folder of a share wrote them).
    let folded: Vec<(String, Vec<u8>)> = names.iter().filter_map(read).filter(|(name, bytes)| journal::counted_max_seq(fs, project_dir, name, bytes) <= seq).collect();
    if journal::remove_kept(fs, project_dir, &folded) == 0 {
        return 0;
    }
    let gone: Vec<&String> = folded.iter().map(|(name, _)| name).filter(|name| !fs.exists(&dir.join(name))).collect();
    for name in &gone {
        drop_lock(fs, &dir, name);
    }
    gone.len()
}

/// Removes the lock file a killed program left with the segment `name`: no other holder has it.
/// The cut of its session (a host that lost the folder of a share) stays: a share is not trusted to
/// show the lock of a program asleep on another computer, which may still write.
fn drop_lock(fs: &dyn FileSystem, dir: &Path, name: &str) {
    let (other, client, _, session, _, _) = journal::segment_key(name);
    let live = dir.join(journal::live_name(client, &session));
    if !other && !fs.is_held(&live) {
        _ = fs.remove_file(&live);
    }
}

/// Removes those of the replayed segments `names` that `client` wrote and no fold holds: the
/// user discarded what they brought ([`journal::discard`]). The segments of other clients, the
/// lines of command line runs and agents the session had taken and those numbered `kept` (of a
/// host it took over from) stay and are replayed again. Returns how many segments went.
pub fn discard_replayed(fs: &dyn FileSystem, project_dir: &Path, names: &[String], client: u16, kept: &BTreeSet<u64>) -> usize {
    let Ok(folded) = journal::folded_seq(fs, project_dir) else { return 0 };
    let own = |name: &str| {
        let (other, number, ..) = journal::segment_key(name);
        !other && number == client
    };
    let gone = journal::discard(fs, project_dir, folded, |name| own(name) && names.iter().any(|n| n == name), |l| matches!(l.front_end, Origin::Cli | Origin::Mcp) || kept.contains(&l.seq));
    for name in &gone {
        drop_lock(fs, &project_dir.join(journal::DIR), name);
    }
    gone.len()
}

#[cfg(test)]
mod tests;
