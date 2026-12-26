//! Undo across sessions (roadmap 3.15, D-R4 in `docs/roadmap/decisions.md`,
//! `docs/architecture/operations.md#undo-across-sessions`): after a reopen or a takeover, the undo
//! stack of a client is rebuilt from its own steps in the history of the folder, and the writes
//! of every client from all of them, so that an undo over another client's later write is refused
//! as in the session ([`super::writes`]). [`Engine::resume`] reads the steps as [`Past`], which
//! `openecraft_core::store::journal_history::past` makes of the lines.

use std::collections::BTreeMap;
use std::ops::Range;

use super::txn::{ClientId, Origin, Txn};
use super::{cap, Engine, Op};

/// Added to the number of another client of the history whose number is the session's own
/// client id, and to the session's own number for the lines of a session of it that runs now
/// (another window), so that they stay apart; the notice takes it off again.
pub const ELSEWHERE: u64 = 1 << 32;

/// The client of a change of others a sync did not tell whose it is.
pub const UNKNOWN: ClientId = ClientId(u64::MAX);

/// Who made a step of an earlier session and when (UTC, as the journal writes it).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Who {
    pub author: String,
    pub time: String,
}

/// A step of an earlier session, in the order of the history.
#[derive(Clone, Debug, PartialEq)]
pub enum Past {
    /// A change of a client.
    Do(Txn, Who),
    /// An undo of a client, with the ops that took its step back: one step, or steps joined into
    /// one (`History::join_last`), taken back together. Not always the newest: the programs of one
    /// client that share a host each take back their own.
    Undo(ClientId, Vec<Op>),
    /// A redo of a client, with the ops it applied again.
    Redo(ClientId, Vec<Op>, Who),
    /// A change no undo can cross (the project replaced, fields set whole, a sync): the steps
    /// before it stay done.
    Barrier,
}

impl Engine {
    /// Seeds the undo stack of `client` and the writes of all clients with the steps of earlier
    /// sessions, oldest first: a project just opened ([`Engine::replace`]), which holds them all.
    /// The steps undone are left out, the newest of `client` within the limit stay. The project
    /// is not changed; an undo of a step that no longer fits it is refused (`Stale`).
    pub fn resume(&mut self, client: ClientId, past: impl IntoIterator<Item = Past>) {
        let mut done: BTreeMap<ClientId, Vec<Txn>> = BTreeMap::new();
        let mut undone: BTreeMap<ClientId, Vec<Txn>> = BTreeMap::new();
        for step in past {
            match step {
                Past::Do(txn, who) => {
                    self.writers.record_by(&txn, Some(who));
                    undone.remove(&txn.client);
                    let stack = done.entry(txn.client).or_default();
                    stack.push(txn);
                    cap(stack, self.limit);
                }
                Past::Undo(by, ops) => {
                    let stack = done.entry(by).or_default();
                    let taken = undone_by(stack, &ops);
                    for txn in stack.drain(taken).rev() {
                        self.writers.take_back(&txn);
                        undone.entry(by).or_default().push(txn);
                    }
                }
                Past::Redo(by, ops, who) => {
                    let stack = undone.entry(by).or_default();
                    let steps: Vec<Txn> = match fitting(stack, &ops, |t| t.ops.clone()) {
                        Some(found) => stack.drain(found).rev().collect(),
                        // Another program of the client made a step since the undo.
                        None => vec![Txn::new(by, Origin::Editor, "redo", 0, ops)],
                    };
                    for txn in steps {
                        self.writers.record_by(&txn, Some(who.clone()));
                        done.entry(by).or_default().push(txn);
                    }
                }
                Past::Barrier => {
                    done.clear();
                    undone.clear();
                    self.writers.clear(Some(client));
                }
            }
        }
        if let Some(stack) = done.remove(&client).filter(|s| !s.is_empty()) {
            self.undo.insert(client, stack);
        }
    }
}

/// The newest steps next to each other in `stack` whose ops (`of`), newest step first, are `ops`.
fn fitting(stack: &[Txn], ops: &[Op], of: impl Fn(&Txn) -> Vec<Op>) -> Option<Range<usize>> {
    (1..=stack.len()).rev().find_map(|end| {
        let mut rest = ops;
        let mut start = end;
        while !rest.is_empty() && start > 0 {
            rest = rest.strip_prefix(of(&stack[start - 1]).as_slice())?;
            start -= 1;
        }
        (rest.is_empty() && start < end).then_some(start..end)
    })
}

/// The steps of `stack` an undo with `ops` took back: those they are the inverse of, else the
/// newest one they take back a part of (the rest of a step others changed, a step of another
/// program its host completed), else as many of the newest as hold as many ops.
fn undone_by(stack: &[Txn], ops: &[Op]) -> Range<usize> {
    if let Some(found) = fitting(stack, ops, |t| t.inverse().ops) {
        return found;
    }
    let part = |t: &Txn| {
        let inverse = t.inverse().ops;
        ops.iter().all(|op| inverse.contains(op))
    };
    if let Some(i) = stack.iter().rposition(part).filter(|_| !ops.is_empty()) {
        return i..i + 1;
    }
    let mut n = 0;
    let newest = stack.iter().rev().take_while(|t| {
        let more = n < ops.len().max(1);
        n += t.ops.len();
        more
    });
    stack.len() - newest.count()..stack.len()
}

#[cfg(test)]
mod tests;
