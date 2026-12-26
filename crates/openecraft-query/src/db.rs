use crate::key::{Key, StableKey};
use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

type Value = Arc<dyn Any + Send + Sync>;
type Run = Arc<dyn Fn(&Db) -> Result<Value, Error> + Send + Sync>;
type Same = fn(&Value, &Value) -> bool;

/// The counter of changes of the inputs; every real change of an input raises it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Revision(pub u64);

/// How often an input changes. A result depends on the least durable input it read.
/// After an edit of a `Low` input (a page) results that read only `High` inputs
/// (library, settings) are valid without looking at their reads.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Durability {
    Low,
    High,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Error {
    /// The [`Cancel`] token was triggered; nothing half-computed is kept.
    Cancelled,
    /// A query reads itself, directly or through others: the names on the cycle.
    Cycle(Vec<&'static str>),
    /// An input was read before it was set.
    MissingInput(&'static str),
}

/// Ends a running evaluation from another thread or from a query: the next query
/// asked for fails with [`Error::Cancelled`].
#[derive(Clone, Default, Debug)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// The turns a project's databases keep a result nobody asks for ([`Db::turn`]): edits, so a page or pane looked
/// at again soon finds its results.
pub const KEEP_TURNS: usize = 200;

/// What a database holds under one name; see [`Db::sizes`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Size {
    pub name: &'static str,
    pub inputs: usize,
    pub results: usize,
    /// The reads recorded with the results.
    pub reads: usize,
}

/// A derived value: a name (snake_case, unique) and the function that computes it.
pub struct Query<A, V> {
    pub name: &'static str,
    pub run: fn(&Db, A) -> Result<V, Error>,
}

#[derive(Clone)]
struct InputSlot {
    name: &'static str,
    value: Value,
    changed_at: Revision,
    durability: Durability,
}

#[derive(Clone)]
struct Memo {
    name: &'static str,
    value: Value,
    same: Same,
    run: Run,
    deps: Vec<Key>,
    verified_at: Revision,
    changed_at: Revision,
    durability: Durability,
}

struct Frame {
    key: Key,
    name: &'static str,
    deps: Vec<Key>,
    durability: Durability,
}

struct State {
    rev: Revision,
    last_high: Revision,
    inputs: HashMap<Key, InputSlot>,
    memos: HashMap<Key, Memo>,
    frames: Vec<Frame>,
    counts: BTreeMap<&'static str, usize>,
    checks: usize,
    /// The revision when the running count of [`Db::turn`] began, and the turns since.
    turns: (Revision, usize),
    cancel: Cancel,
}

/// The database: inputs, memoised queries and the reads between them.
/// One thread evaluates at a time (`&Db` inside a query, `&mut Db` to set inputs).
pub struct Db(RefCell<State>);

/// A copy keeps the inputs and the memoised results (shared `Arc` values) and goes on on
/// its own; it gets a token of its own.
impl Clone for Db {
    fn clone(&self) -> Self {
        let s = self.0.borrow();
        Db(RefCell::new(State {
            rev: s.rev,
            last_high: s.last_high,
            inputs: s.inputs.clone(),
            memos: s.memos.clone(),
            frames: Vec::new(),
            counts: s.counts.clone(),
            checks: s.checks,
            turns: s.turns,
            cancel: Cancel::new(),
        }))
    }
}

impl Default for Db {
    fn default() -> Self {
        Self::new()
    }
}

fn same<V: PartialEq + 'static>(a: &Value, b: &Value) -> bool {
    matches!((a.downcast_ref::<V>(), b.downcast_ref::<V>()), (Some(a), Some(b)) if a == b)
}

impl Db {
    pub fn new() -> Self {
        Db(RefCell::new(State {
            rev: Revision(0),
            last_high: Revision(0),
            inputs: HashMap::new(),
            memos: HashMap::new(),
            frames: Vec::new(),
            counts: BTreeMap::new(),
            checks: 0,
            turns: (Revision(0), 0),
            cancel: Cancel::new(),
        }))
    }

    pub fn revision(&self) -> Revision {
        self.0.borrow().rev
    }

    /// Replaces the token; a cancelled one must be replaced before the next evaluation.
    pub fn set_cancel(&mut self, cancel: Cancel) {
        self.0.get_mut().cancel = cancel;
    }

    pub fn cancel_token(&self) -> Cancel {
        self.0.borrow().cancel.clone()
    }

    /// Sets an input. An equal value changes nothing (no revision, no recompute).
    pub fn set_input<A: StableKey + ?Sized, V: PartialEq + Send + Sync + 'static>(&mut self, name: &'static str, arg: &A, value: V, durability: Durability) {
        let s = self.0.get_mut();
        let key = Key::new(name, arg);
        if let Some(old) = s.inputs.get(&key) {
            if old.value.downcast_ref::<V>() == Some(&value) {
                return;
            }
        }
        let was_high = s.inputs.get(&key).is_some_and(|o| o.durability == Durability::High);
        s.rev.0 += 1;
        if durability == Durability::High || was_high {
            s.last_high = s.rev;
        }
        s.inputs.insert(key, InputSlot { name, value: Arc::new(value), changed_at: s.rev, durability });
    }

    /// Removes an input and every result that read it; see [`Db::remove_inputs`].
    pub fn remove_input<A: StableKey + ?Sized>(&mut self, name: &'static str, arg: &A) {
        self.remove_inputs(name, std::iter::once(arg));
    }

    /// Removes the inputs of these arguments and every result that read one of them,
    /// directly or through other results: none of them could be used again without
    /// running it, and the ones keyed by a removed argument would never be asked for.
    /// A result that only read the inputs that stay is kept, with its revisions. Like
    /// every change of an input, removing one raises the revision (an absent one changes
    /// nothing); a key set again later is a new input that no kept result has read.
    pub fn remove_inputs<'a, A: StableKey + ?Sized + 'a>(&mut self, name: &'static str, args: impl IntoIterator<Item = &'a A>) {
        let s = self.0.get_mut();
        let mut gone: Vec<Key> = Vec::new();
        let mut high = false;
        for arg in args {
            let key = Key::new(name, arg);
            if let Some(slot) = s.inputs.remove(&key) {
                high |= slot.durability == Durability::High;
                gone.push(key);
            }
        }
        if gone.is_empty() {
            return;
        }
        s.rev.0 += 1;
        if high {
            s.last_high = s.rev;
        }
        let mut readers: HashMap<Key, Vec<Key>> = HashMap::new();
        for (key, m) in &s.memos {
            for dep in &m.deps {
                readers.entry(*dep).or_default().push(*key);
            }
        }
        while let Some(key) = gone.pop() {
            for reader in readers.remove(&key).unwrap_or_default() {
                if s.memos.remove(&reader).is_some() {
                    gone.push(reader);
                }
            }
        }
    }

    /// Begins a turn: an edit and what is read after it. Every `keep` turns the results nobody asked for
    /// during the last `keep` of them are dropped, so one goes after `keep` to twice `keep` turns; asked for again
    /// it is computed again. A result that one still in use read stays, so nothing in use is computed again.
    /// Returns how many went. For databases whose results are asked for by what is shown or by keys that come and
    /// go; not for one whose owner keeps the values and asks only for the changed ones.
    pub fn turn(&mut self, keep: usize) -> usize {
        let s = self.0.get_mut();
        let (since, turns) = s.turns;
        if turns + 1 < keep {
            s.turns.1 += 1;
            return 0;
        }
        s.turns = (s.rev, 0);
        let mut used: Vec<Key> = s.memos.iter().filter(|(_, m)| m.verified_at >= since).map(|(key, _)| *key).collect();
        // Results that read only durable inputs are not looked at again with their reader: found by its reads.
        let mut stay: HashSet<Key> = used.iter().copied().collect();
        while let Some(key) = used.pop() {
            for dep in s.memos.get(&key).map_or(&[][..], |m| &m.deps) {
                if s.memos.contains_key(dep) && stay.insert(*dep) {
                    used.push(*dep);
                }
            }
        }
        let before = s.memos.len();
        s.memos.retain(|key, _| stay.contains(key));
        before - s.memos.len()
    }

    /// How much is held under each name, by name.
    pub fn sizes(&self) -> Vec<Size> {
        let s = self.0.borrow();
        let mut out: BTreeMap<&'static str, Size> = BTreeMap::new();
        for slot in s.inputs.values() {
            out.entry(slot.name).or_insert(Size { name: slot.name, ..Size::default() }).inputs += 1;
        }
        for m in s.memos.values() {
            let size = out.entry(m.name).or_insert(Size { name: m.name, ..Size::default() });
            size.results += 1;
            size.reads += m.deps.len();
        }
        out.into_values().collect()
    }

    /// The inputs held.
    pub fn inputs(&self) -> usize {
        self.0.borrow().inputs.len()
    }

    /// The results held.
    pub fn memos(&self) -> usize {
        self.0.borrow().memos.len()
    }

    /// Reads an input inside a query and records the read.
    pub fn input<A: StableKey + ?Sized, V: Send + Sync + 'static>(&self, name: &'static str, arg: &A) -> Result<Arc<V>, Error> {
        let key = Key::new(name, arg);
        let mut s = self.0.borrow_mut();
        let Some(slot) = s.inputs.get(&key) else {
            // A failed read is a dependency too: setting the input later must invalidate the reader.
            s.record(key, Durability::Low);
            return Err(Error::MissingInput(name));
        };
        let (value, durability) = (slot.value.clone(), slot.durability);
        s.record(key, durability);
        Ok(value.downcast::<V>().expect("input read with another type than it was set"))
    }

    /// The value of a query, computed or brought up to date first. Inside a query the
    /// read is recorded as a dependency of the caller.
    pub fn get<A: StableKey + Clone + Send + Sync + 'static, V: PartialEq + Send + Sync + 'static>(&self, q: &Query<A, V>, arg: A) -> Result<Arc<V>, Error> {
        let key = Key::new(q.name, &arg);
        let exists = self.0.borrow().memos.contains_key(&key);
        let done = if exists {
            self.refresh(key)
        } else {
            let run_fn = q.run;
            let run: Run = Arc::new(move |db| run_fn(db, arg.clone()).map(|v| Arc::new(v) as Value));
            self.compute(key, q.name, run, same::<V>)
        };
        if let Err(e) = done {
            // Recorded so a caller that swallows the error is still rerun when this changes.
            self.0.borrow_mut().record(key, Durability::Low);
            return Err(e);
        }
        let mut s = self.0.borrow_mut();
        let m = &s.memos[&key];
        let (value, durability) = (m.value.clone(), m.durability);
        s.record(key, durability);
        Ok(value.downcast::<V>().expect("two queries of one name with different types"))
    }

    /// Takes `value` as the result of `q` for `arg` without running it: one kept from an earlier
    /// run of the program whose inputs were the same (the caller knows). It counts as read from
    /// `reads`, which must name everything the function reads, and is computed again once one of
    /// them changes. Refused (`false`) when the query has a result already or when one of `reads`
    /// is no input and no result up to date.
    pub fn seed<A: StableKey + Clone + Send + Sync + 'static, V: PartialEq + Send + Sync + 'static>(&mut self, q: &Query<A, V>, arg: A, value: V, reads: &[Key]) -> bool {
        let s = self.0.get_mut();
        let key = Key::new(q.name, &arg);
        if s.memos.contains_key(&key) {
            return false;
        }
        let mut durability = Durability::High;
        for read in reads {
            let of = match s.inputs.get(read) {
                Some(input) => Some(input.durability),
                None => s.memos.get(read).filter(|m| m.verified_at == s.rev).map(|m| m.durability),
            };
            let Some(of) = of else { return false };
            durability = durability.min(of);
        }
        let run_fn = q.run;
        let run: Run = Arc::new(move |db| run_fn(db, arg.clone()).map(|v| Arc::new(v) as Value));
        s.memos.insert(key, Memo { name: q.name, value: Arc::new(value), same: same::<V>, run, deps: reads.to_vec(), verified_at: s.rev, changed_at: s.rev, durability });
        true
    }

    /// How often the query of this name ran its function (not counting cache hits).
    pub fn recomputed(&self, name: &str) -> usize {
        self.0.borrow().counts.get(name).copied().unwrap_or(0)
    }

    /// How many reads of earlier results were compared with the revision of an
    /// edit; stays the same where durability spared the check.
    pub fn checked(&self) -> usize {
        self.0.borrow().checks
    }

    fn cancelled(&self) -> Result<(), Error> {
        if self.0.borrow().cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    fn cycle(&self, key: Key) -> Result<(), Error> {
        let s = self.0.borrow();
        match s.frames.iter().position(|f| f.key == key) {
            Some(at) => Err(Error::Cycle(s.frames[at..].iter().map(|f| f.name).collect())),
            None => Ok(()),
        }
    }

    /// Brings the memo of `key` up to date: checks the reads it recorded, oldest
    /// first, and runs it again only when one of them changed.
    fn refresh(&self, key: Key) -> Result<(), Error> {
        self.cancelled()?;
        self.cycle(key)?;
        let (deps, verified_at, name, run, same) = {
            let mut s = self.0.borrow_mut();
            let rev = s.rev;
            let last_high = s.last_high;
            let m = s.memos.get_mut(&key).expect("memo of a recorded read");
            if m.verified_at == rev {
                return Ok(());
            }
            if m.durability == Durability::High && last_high <= m.verified_at {
                m.verified_at = rev;
                return Ok(());
            }
            (m.deps.clone(), m.verified_at, m.name, m.run.clone(), m.same)
        };
        // Frame while the reads are checked: a read that leads back here is a cycle.
        self.0.borrow_mut().frames.push(Frame { key, name, deps: Vec::new(), durability: Durability::High });
        let stale = self.any_changed(&deps, verified_at);
        self.0.borrow_mut().frames.pop();
        if stale? {
            self.compute(key, name, run, same)?;
        } else {
            let mut s = self.0.borrow_mut();
            let rev = s.rev;
            s.memos.get_mut(&key).expect("memo").verified_at = rev;
        }
        Ok(())
    }

    fn any_changed(&self, deps: &[Key], since: Revision) -> Result<bool, Error> {
        for dep in deps {
            let is_input = {
                let mut s = self.0.borrow_mut();
                s.checks += 1;
                s.inputs.get(dep).map(|i| i.changed_at)
            };
            let changed_at = match is_input {
                Some(at) => at,
                None => {
                    if !self.0.borrow().memos.contains_key(dep) {
                        return Ok(true);
                    }
                    self.refresh(*dep)?;
                    self.0.borrow().memos[dep].changed_at
                }
            };
            if changed_at > since {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Runs the function, records its reads and keeps the old value when the new one
    /// is equal (early cut-off: `changed_at` stays, so readers are not recomputed).
    fn compute(&self, key: Key, name: &'static str, run: Run, same: Same) -> Result<(), Error> {
        self.cancelled()?;
        self.cycle(key)?;
        {
            let mut s = self.0.borrow_mut();
            *s.counts.entry(name).or_insert(0) += 1;
            s.frames.push(Frame { key, name, deps: Vec::new(), durability: Durability::High });
        }
        let result = run(self);
        let mut s = self.0.borrow_mut();
        let frame = s.frames.pop().expect("frame");
        let value = result?;
        drop(s);
        // A query that swallowed a cancelled child must not leave a partial result.
        self.cancelled()?;
        let mut s = self.0.borrow_mut();
        let rev = s.rev;
        let mut deps = frame.deps;
        let mut seen = HashSet::new();
        deps.retain(|d| seen.insert(*d));
        let old = s.memos.get(&key);
        let (value, changed_at) = match old {
            Some(o) if (o.same)(&o.value, &value) => (o.value.clone(), o.changed_at),
            _ => (value, rev),
        };
        s.memos.insert(key, Memo { name, value, same, run, deps, verified_at: rev, changed_at, durability: frame.durability });
        Ok(())
    }
}

impl State {
    fn record(&mut self, key: Key, durability: Durability) {
        if let Some(f) = self.frames.last_mut() {
            f.deps.push(key);
            f.durability = f.durability.min(durability);
        }
    }
}

#[cfg(test)]
mod tests;
