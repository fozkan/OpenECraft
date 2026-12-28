//! The engine owns a project and changes it only by applying transactions
//! of typed operations (`docs/roadmap/plans/2-3-operations.md`). `Op::Typed` (`object.rs`)
//! creates, deletes, sets, moves and reorders the pages and what they hold, addressed by
//! hidden id, and sets the other fields of the project; [`diff`] finds the ops between two
//! states. `Ctx` is what a command works on: its methods make typed ops.

pub mod cow;
pub mod ctx;
pub mod journal;
pub mod log;
pub mod object;
pub mod op;
mod overwrite;
pub mod page_ids;
pub mod replay;
pub mod resume;
pub mod stats;
pub mod tables;
pub mod txn;
pub mod writes;

use std::collections::BTreeMap;

use crate::model::Project;

pub use cow::CopyOnWrite;
pub use ctx::{diff, diff_pages, project_ops, Ctx};
pub use tables::table_ops;
pub use object::{copy_objects, find, id_count, kind_on, objects_on, page_ops, page_props, ObjectKind, Object, Place, PropRef, TypedOp, Value, PROJECT};
pub use log::{Entry, Kind, Log};
pub use op::{Change, EngineError, FieldValue, Op, Patch};
pub use page_ids::PageIds;
pub use txn::{Cause, ClientId, Operation, Origin, Txn};
pub use overwrite::{meet, property_rows, Others};
pub use resume::{Past, Who, UNKNOWN};
pub use writes::{Conflict, Writers};

/// The undo steps kept when the settings name no number.
pub const MAX_STEPS: usize = 200;

pub struct Engine {
    prj: Project,
    log: Log,
    /// Applied transactions of each client, newest last; undo applies their inverse.
    undo: BTreeMap<ClientId, Vec<Txn>>,
    redo: BTreeMap<ClientId, Vec<Txn>>,
    /// The mark of the writers ([`Writers::mark`]) at the undo of each redo step, parallel to `redo`.
    redo_since: BTreeMap<ClientId, Vec<u64>>,
    /// Most steps kept in an undo stack, and twice that in the log.
    limit: usize,
    /// Commands that must not set the pages, device rows or parts whole (debug and test builds).
    typed: &'static [&'static str],
    /// The writes of every client not undone: what keeps a step of one from being undone.
    writers: Writers,
}

impl Engine {
    pub fn new(prj: Project) -> Engine {
        Engine { prj, log: Log::default(), undo: BTreeMap::new(), redo: BTreeMap::new(), redo_since: BTreeMap::new(), limit: usize::MAX, typed: &[], writers: Writers::default() }
    }

    /// Keeps at most `steps` undo steps per client (the oldest are dropped).
    pub fn with_limit(mut self, steps: usize) -> Engine {
        self.set_limit(steps);
        self
    }

    /// Changes the most undo steps kept per client from the next recorded step on; the
    /// steps there are now stay until then ([`Engine::trim`]).
    pub fn set_limit(&mut self, steps: usize) {
        self.limit = steps;
        self.log.limit = steps.saturating_mul(2);
    }

    /// Keeps at most `steps` undo steps of `client`, the oldest dropped; its redo steps
    /// stay (`History` keeps one step beyond its own limit in the engine until it knows
    /// whether the next change joins the last step).
    pub fn trim(&mut self, client: ClientId, steps: usize) {
        if let Some(stack) = self.undo.get_mut(&client) {
            cap(stack, steps);
        }
    }

    /// Replaces the list of typed commands: in debug and test builds a transaction of one
    /// of them that sets the pages, device rows or parts whole panics (the commands of
    /// `openecraft_api::builtin::TYPED`).
    pub fn with_typed(mut self, typed: &'static [&'static str]) -> Engine {
        self.typed = typed;
        self
    }

    pub fn set_typed(&mut self, typed: &'static [&'static str]) {
        self.typed = typed;
    }

    pub fn project(&self) -> &Project {
        &self.prj
    }

    /// [`Project::unload_graphics`] of the committed project.
    pub fn unload_graphics(&mut self, of: &std::sync::Arc<dyn crate::model::page_graphics::GraphicsSource>, keep: impl Fn(u64) -> bool) -> usize {
        self.prj.unload_graphics(of, keep)
    }

    /// [`Project::bind_graphics`] of the committed project.
    pub fn bind_graphics(&mut self, binder: &crate::model::page_graphics::Binder<'_>) -> usize {
        self.prj.bind_graphics(binder)
    }

    /// [`Project::retry_graphics`] of the committed project.
    pub fn retry_graphics(&mut self, page: u64) -> bool {
        self.prj.retry_graphics(page)
    }

    pub fn log(&self) -> &Log {
        &self.log
    }

    /// Applies all ops or none. Returns the sequence number of the log entry, or
    /// `None` for an empty transaction (not logged, redo stays).
    pub fn apply(&mut self, txn: Txn) -> Result<Option<u64>, EngineError> {
        if txn.ops.is_empty() {
            return Ok(None);
        }
        self.check_typed(&txn);
        refuse_not_finite(&txn.ops, &self.prj.pages)?;
        self.run(&txn)?;
        Ok(Some(self.record(txn)))
    }

    /// Like [`Engine::apply`] for ops that were applied to a working copy of the project,
    /// `working`, as well: what the working copy holds beyond the ops (the fixups that
    /// follow a change, such as the ids of new devices) joins the transaction as typed ops
    /// ([`diff`]), so that the step undoes it too. `None` when nothing changed.
    pub fn apply_over(&mut self, txn: Txn, working: &Project) -> Result<Option<u64>, EngineError> {
        self.apply_over_in(txn, working, None)
    }

    /// [`Engine::apply_over`] where `working` is known to differ from the engine's project beyond
    /// the ops only in the pages `pages`, the fields beside the pages, device rows and
    /// parts: only those are compared (a cost in proportion to them, [`diff_pages`]). `None`
    /// compares the whole project.
    pub fn apply_over_in(&mut self, mut txn: Txn, working: &Project, pages: Option<&[u64]>) -> Result<Option<u64>, EngineError> {
        self.check_typed(&txn);
        refuse_not_finite(&txn.ops, &working.pages)?;
        // Ops on what pages hold change the devices of those pages only: their tags before the ops (a tag an op took away
        // may lose its id in `working`) and after them are the rows compared. Other ops compare the device tables whole.
        let held = pages.filter(|_| txn.ops.iter().all(op::on_page));
        let tags = held.map(|pages| ctx::page_tags(&self.prj, pages));
        // A comparison of the whole project costs as much as a copy; the pages-only one must not.
        let snapshot = pages.is_none().then(|| self.prj.clone());
        self.run(&txn)?;
        // The pages that are as in `working` now are shared with it: this comparison and those of later steps skip them.
        let named = pages.map(|pages| pages.iter().copied().collect::<std::collections::HashSet<u64>>());
        let share = |prj: &mut Project| stats::read(prj.pages.share_same(&working.pages, |id| named.as_ref().is_none_or(|n| n.contains(&id))));
        share(&mut self.prj);
        let beyond = match pages {
            Some(pages) => ctx::diff_pages_with(&self.prj, working, pages, tags),
            None => diff(&self.prj, working),
        };
        let beyond: Vec<Op> = beyond.into_iter().map(Op::Typed).collect();
        // `diff` checked its ops against the engine's own project, so they fit. Should they not, the step is refused and the
        // ops that ran are taken back.
        let done = refuse_not_finite(&beyond, &working.pages).and_then(|()| match held {
            Some(pages) => self.prj.apply_step_to(&beyond, working, pages),
            None => self.prj.apply_step(&beyond),
        });
        if let Err(e) = done {
            match snapshot {
                Some(before) => self.prj = before,
                None => _ = self.prj.apply_step(&txn.ops.iter().rev().map(Op::inverse).collect::<Vec<_>>()),
            }
            return Err(e);
        }
        if !beyond.is_empty() {
            share(&mut self.prj);
        }
        txn.ops.extend(beyond);
        Ok((!txn.ops.is_empty()).then(|| self.record(txn)))
    }

    /// Debug and test builds: a typed command must not set the pages, device rows or parts whole.
    fn check_typed(&self, txn: &Txn) {
        debug_assert!(
            !(self.typed.contains(&txn.command.as_str()) && txn.ops.iter().any(|o| matches!(o, Op::Typed(t) if t.is_whole_objects()))),
            "command {} is typed but set the pages, devices or parts whole",
            txn.command
        );
    }

    /// Logs an applied transaction and makes it the newest undo step of its client.
    fn record(&mut self, txn: Txn) -> u64 {
        self.redo.remove(&txn.client);
        self.redo_since.remove(&txn.client);
        self.writers.record(&txn);
        let seq = self.log.push(Kind::Do, txn.clone());
        let stack = self.undo.entry(txn.client).or_default();
        stack.push(txn);
        cap(stack, self.limit);
        seq
    }

    /// Joins the newest undo step of `client` into the one before it, so that undo takes
    /// both back at once (a change that follows from the last one, `History::join_last`).
    pub fn join_last(&mut self, client: ClientId) {
        if let Some(stack) = self.undo.get_mut(&client).filter(|s| s.len() > 1) {
            let last = stack.pop().expect("two steps");
            let into = stack.last_mut().expect("one step");
            into.ops.extend(last.ops);
            into.overwritten.extend(last.overwritten);
        }
    }

    /// Names the newest undo step of `client` `command` (a batch of steps joined into one).
    pub fn name_last(&mut self, client: ClientId, command: &str) {
        if let Some(t) = self.undo.get_mut(&client).and_then(|s| s.last_mut()) {
            t.command = command.into();
            t.operation = None;
        }
    }

    /// The redo steps of `client`, oldest first.
    pub fn redo_stack(&self, client: ClientId) -> &[Txn] {
        self.redo.get(&client).map_or(&[], Vec::as_slice)
    }

    /// Sets the redo steps of `client` (those [`Engine::redo_stack`] gave before a change that was taken back).
    pub fn set_redo(&mut self, client: ClientId, steps: Vec<Txn>) {
        self.redo_since.insert(client, vec![self.writers.mark(); steps.len()]);
        self.redo.insert(client, steps);
    }

    pub fn undo_steps(&self, client: ClientId) -> usize {
        self.undo.get(&client).map_or(0, Vec::len)
    }

    pub fn redo_steps(&self, client: ClientId) -> usize {
        self.redo.get(&client).map_or(0, Vec::len)
    }

    pub fn can_undo(&self, client: ClientId) -> bool {
        self.undo.get(&client).is_some_and(|s| !s.is_empty())
    }

    pub fn can_redo(&self, client: ClientId) -> bool {
        self.redo.get(&client).is_some_and(|s| !s.is_empty())
    }

    /// The step [`Engine::undo`] of `client` takes back next.
    pub fn next_undo(&self, client: ClientId) -> Option<&Txn> {
        self.undo.get(&client).and_then(|s| s.last())
    }

    /// The step [`Engine::redo`] of `client` applies next.
    pub fn next_redo(&self, client: ClientId) -> Option<&Txn> {
        self.redo.get(&client).and_then(|s| s.last())
    }

    /// The writes of other clients that keep the last step of `client` from being undone: they
    /// came after it and wrote what it wrote ([`Writers::conflicts`]), or a sync brought them
    /// ([`Txn::overwritten`]). Empty when it can be undone.
    pub fn undo_conflicts(&self, client: ClientId) -> Vec<Conflict> {
        self.next_undo(client).map_or_else(Vec::new, |t| self.conflicts(t))
    }

    fn conflicts(&self, txn: &Txn) -> Vec<Conflict> {
        let mut out = txn.overwritten.clone();
        self.writers.conflicts(txn).into_iter().for_each(|c| writes::note(&mut out, c));
        out
    }

    /// Takes back the last transaction of `client`; `Ok(None)` when there is none.
    /// Fails, leaving everything as it was, when another client changed what it touched
    /// later ([`Engine::undo_conflicts`]) or it is not what the step left (`Stale`).
    /// The step then stays on top of the stack (and so blocks the older ones of this
    /// client) until the other change is undone: the barrier a later rebase may replace.
    pub fn undo(&mut self, client: ClientId, time_ms: u64) -> Result<Option<u64>, EngineError> {
        let Some(txn) = self.undo.get(&client).and_then(|s| s.last()).cloned() else { return Ok(None) };
        let conflicts = self.conflicts(&txn);
        if !conflicts.is_empty() {
            return Err(stale(&conflicts));
        }
        self.take_back(txn.clone(), txn, time_ms)
    }

    /// Whether other clients changed a part of the last step of `client` and left another, which
    /// [`Engine::undo_rest`] takes back.
    pub fn can_undo_rest(&self, client: ClientId) -> bool {
        let Some(txn) = self.next_undo(client).filter(|t| self.writers.shared() || !t.overwritten.is_empty()) else { return false };
        let free = |op: &Op| self.writers.op_conflicts(client, op).is_empty();
        txn.ops.iter().any(|op| free(op) && !is_mark(op)) && !(txn.overwritten.is_empty() && txn.ops.iter().all(free))
    }

    /// Undo the rest (AG-23 step 4): takes back the ops of the last step of `client` that no
    /// other client changed since, as one step; the redo step holds them alone. Like
    /// [`Engine::undo`] when no op was changed; fails, leaving everything as it was, when all were.
    pub fn undo_rest(&mut self, client: ClientId, time_ms: u64) -> Result<Option<u64>, EngineError> {
        let Some(txn) = self.undo.get(&client).and_then(|s| s.last()).cloned() else { return Ok(None) };
        let rest: Vec<Op> = txn.ops.iter().filter(|op| self.writers.op_conflicts(client, op).is_empty()).cloned().collect();
        if rest.iter().all(is_mark) {
            return Err(stale(&self.conflicts(&txn)));
        }
        let part = Txn { ops: rest, overwritten: Vec::new(), ..txn.clone() };
        self.take_back(txn, part, time_ms)
    }

    /// Applies the inverse of `part` (of the last step `txn` of its client, or all of it) and makes
    /// `part` the next redo step; the writes of `txn` are taken back.
    fn take_back(&mut self, txn: Txn, part: Txn, time_ms: u64) -> Result<Option<u64>, EngineError> {
        let client = txn.client;
        let mut inv = part.inverse();
        inv.time_ms = time_ms;
        self.run(&inv)?;
        self.writers.take_back(&txn);
        self.undo.get_mut(&client).and_then(Vec::pop);
        self.redo.entry(client).or_default().push(part);
        self.redo_since.entry(client).or_default().push(self.writers.mark());
        Ok(Some(self.log.push(Kind::Undo, inv)))
    }

    /// The writes of other clients since the undo of the next redo step of `client` that it
    /// would overwrite. Empty when it can be redone.
    pub fn redo_conflicts(&self, client: ClientId) -> Vec<Conflict> {
        let since = self.redo_since.get(&client).and_then(|s| s.last()).copied().unwrap_or(0);
        self.next_redo(client).map_or_else(Vec::new, |t| {
            let mut out = t.overwritten.clone();
            self.writers.redo_conflicts(t, since).into_iter().for_each(|c| writes::note(&mut out, c));
            out
        })
    }

    /// Applies the last undone transaction of `client` again; `Ok(None)` when there is none.
    /// Fails, leaving everything as it was, when another client wrote what it writes since the
    /// undo ([`Engine::redo_conflicts`]) or it does not fit the project (`Stale`).
    pub fn redo(&mut self, client: ClientId, time_ms: u64) -> Result<Option<u64>, EngineError> {
        let Some(txn) = self.redo.get(&client).and_then(|s| s.last()).cloned() else { return Ok(None) };
        let conflicts = self.redo_conflicts(client);
        if !conflicts.is_empty() {
            return Err(stale(&conflicts));
        }
        let mut again = txn.clone();
        again.time_ms = time_ms;
        self.run(&again)?;
        self.writers.record(&txn);
        self.redo.get_mut(&client).and_then(Vec::pop);
        self.redo_since.get_mut(&client).and_then(Vec::pop);
        self.undo.entry(client).or_default().push(txn);
        Ok(Some(self.log.push(Kind::Redo, again)))
    }

    /// Changes the project by `f` and rewrites the steps of `client` the same way, so that
    /// undo and redo keep what `f` did (changes of other users of a shared project). The
    /// other clients' steps are dropped: they cannot be undone across it, and so are the steps
    /// `f` leaves without a change (an edit the server refused). Logged as one `Op::Rebase`.
    /// Gives which undo and which redo steps of `client` stay, in the order of the stacks.
    pub fn rebase(&mut self, client: ClientId, origin: Origin, time_ms: u64, f: impl Fn(&Project) -> Project) -> (Vec<bool>, Vec<bool>) {
        self.rebase_over(client, origin, time_ms, &f, &f, None)
    }

    /// [`Engine::rebase`] over changes of others: `now` makes the project, `then` the states before and after the
    /// steps. `others` tells who made an op of what the project changed by (none: no change of another client, such as an
    /// edit the server refused). What they overwrote of a step is noted in it ([`Txn::overwritten`]), so that its undo is
    /// refused and names them, as are the writes of others in the session, which the rebase forgets
    /// ([`Writers::clear`]); a step of which nothing else is left stays for that notice ([`Engine::drop_overwritten`]).
    pub fn rebase_over(&mut self, client: ClientId, origin: Origin, time_ms: u64, now: &dyn Fn(&Project) -> Project, then: &dyn Fn(&Project) -> Project, others: Option<Others>) -> (Vec<bool>, Vec<bool>) {
        self.note_overwritten(client);
        // The states before each undo step and after each redo step, newest first.
        let mut backwards = vec![self.prj.clone()];
        for t in self.undo.get(&client).into_iter().flatten().rev() {
            let mut p = backwards.last().cloned().unwrap_or_default();
            // Steps were applied to exactly these states, so the checks hold.
            _ = p.apply_step(&t.inverse().ops);
            backwards.push(p);
        }
        let mut forwards = vec![self.prj.clone()];
        for t in self.redo.get(&client).into_iter().flatten().rev() {
            let mut p = forwards.last().cloned().unwrap_or_default();
            _ = p.apply_step(&t.ops);
            forwards.push(p);
        }
        let after = now(&self.prj);
        let rebased = |old: &[Project]| std::iter::once(after.clone()).chain(old[1..].iter().map(then)).collect::<Vec<_>>();
        let (old, (backwards, forwards)) = ((&backwards, &forwards), (rebased(&backwards), rebased(&forwards)));
        let theirs = others.map(|who| overwrite::Theirs::new(diff(&self.prj, &after), who));
        let steps = |txns: Option<&mut Vec<Txn>>, was: &[Project], states: &[Project], newest_first: bool| {
            let Some(txns) = txns else { return };
            let n = txns.len();
            for (i, t) in txns.iter_mut().enumerate() {
                // `states` run away from the current project: step i of n lies between entries n-i-1 and n-i.
                let (from, to) = if newest_first { (n - i, n - i - 1) } else { (n - i - 1, n - i) };
                let ops = diff(&states[from], &states[to]).into_iter().map(Op::Typed).collect();
                let before = std::mem::replace(&mut t.ops, ops);
                if let Some(theirs) = &theirs {
                    theirs.note(t, &before, [&was[from], &was[to]], [&states[from], &states[to]]);
                }
            }
        };
        steps(self.undo.get_mut(&client), old.0, &backwards, true);
        steps(self.redo.get_mut(&client), old.1, &forwards, false);
        self.undo.retain(|c, _| *c == client);
        self.redo.retain(|c, _| *c == client);
        self.writers.clear(Some(client));
        let kept = |txns: Option<&mut Vec<Txn>>| {
            let Some(txns) = txns else { return Vec::new() };
            let stays = |t: &Txn| !t.ops.is_empty() || !t.overwritten.is_empty();
            let stay: Vec<bool> = txns.iter().map(stays).collect();
            txns.retain(stays);
            stay
        };
        let stays = (kept(self.undo.get_mut(&client)), kept(self.redo.get_mut(&client)));
        let since = self.redo_since.remove(&client).unwrap_or_default();
        self.redo_since.clear();
        self.redo_since.insert(client, since.into_iter().zip(&stays.1).filter(|(_, stay)| **stay).map(|(s, _)| s).collect());
        let patch = Patch::between(&self.prj, &after).unwrap_or_default();
        self.prj = after;
        self.log.push(Kind::Do, Txn::new(client, origin, "rebase", time_ms, vec![Op::Rebase(Box::new(patch))]));
        stays
    }

    /// Notes the writes of others in the steps of `client` they keep from being undone or redone, and takes the
    /// ops they changed out of them: the writes are forgotten next.
    fn note_overwritten(&mut self, client: ClientId) {
        if !self.writers.shared() {
            return;
        }
        let part = |t: &mut Txn, found: &dyn Fn(&Op) -> Vec<Conflict>| {
            t.ops.retain(|op| {
                let conflicts = found(op);
                let free = conflicts.is_empty();
                conflicts.into_iter().for_each(|c| writes::note(&mut t.overwritten, c));
                free
            });
            // A mark alone is nothing to take back: the step is gone, so that it does not hold up those before it.
            if !t.overwritten.is_empty() && t.ops.iter().all(is_mark) {
                t.ops.clear();
            }
        };
        let since = self.redo_since.get(&client).cloned().unwrap_or_default();
        for (i, t) in self.redo.get_mut(&client).into_iter().flatten().enumerate() {
            let since = since.get(i).copied().unwrap_or(0);
            part(t, &|op| self.writers.op_redo_conflicts(client, op, since));
        }
        // Newest first: the write of a step under a newer one of the client is the last one again without that.
        for t in self.undo.get_mut(&client).into_iter().flatten().rev() {
            let whole = t.clone();
            part(t, &|op| self.writers.op_conflicts(client, op));
            self.writers.take_back(&whole);
        }
    }

    /// Drops the last undo step of `client` (`redo`: its next redo step) of which others left nothing
    /// ([`Txn::overwritten`]); whether there was one. What is left of a redo step can be redone from now on: others changed
    /// nothing of that, and there is no choice of the rest as for an undo ([`Engine::undo_rest`]).
    pub fn drop_overwritten(&mut self, client: ClientId, redo: bool) -> bool {
        let stack = if redo { self.redo.get_mut(&client) } else { self.undo.get_mut(&client) };
        let gone = stack.and_then(|s| s.pop_if(|t| t.ops.is_empty())).is_some();
        if gone && redo {
            self.redo_since.get_mut(&client).and_then(Vec::pop);
        } else if let Some(left) = self.redo.get_mut(&client).and_then(|s| s.last_mut()).filter(|_| redo) {
            left.overwritten.clear();
        }
        gone
    }

    /// Replaces the project. No step can be undone across it: the stacks and the log start
    /// anew, with this one entry (`Op::ReplaceProject`).
    pub fn replace(&mut self, client: ClientId, origin: Origin, command: &str, time_ms: u64, prj: Project) {
        self.prj = prj;
        self.undo.clear();
        self.redo.clear();
        self.redo_since.clear();
        self.writers.clear(None);
        self.log.clear();
        self.log.push(Kind::Do, Txn::new(client, origin, command, time_ms, vec![Op::ReplaceProject]));
    }

    /// Applies the ops of `txn` as one step ([`Project::apply_step`]): all or none.
    fn run(&mut self, txn: &Txn) -> Result<(), EngineError> {
        self.prj.apply_step(&txn.ops)
    }
}

/// Whether `op` only marks a value as given automatically ([`TypedOp::is_mark`]): nothing to take back alone.
fn is_mark(op: &Op) -> bool {
    matches!(op, Op::Typed(t) if t.is_mark())
}

/// The error of an undo or redo refused for writes of other clients.
fn stale(conflicts: &[Conflict]) -> EngineError {
    EngineError::Stale(conflicts.iter().map(ToString::to_string).collect::<Vec<_>>().join(", "))
}

/// Drops the oldest entries of an undo stack beyond `steps`.
fn cap<T>(stack: &mut Vec<T>, steps: usize) {
    let over = stack.len().saturating_sub(steps);
    stack.drain(..over);
}

/// No file holds a number that is not finite: a step may keep or remove one, not bring one.
fn refuse_not_finite(ops: &[Op], pages: &crate::model::PageList) -> Result<(), EngineError> {
    let typed = ops.iter().filter_map(|op| if let Op::Typed(t) = op { Some(t) } else { None });
    ctx::not_finite(typed).map_or(Ok(()), |odd| Err(EngineError::NotFinite(ctx::not_finite_message(pages, &odd))))
}
