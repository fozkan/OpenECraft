//! What the changes of others a sync brought overwrote of the steps of a client (roadmap 2.40, #1131): the step no
//! longer holds it, so that no undo takes the others' change back, and its undo is refused naming them
//! ([`super::Engine::rebase_over`]).

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use super::object::{Object, TypedOp, PROJECT};
use super::op::{FieldValue, Op};
use super::replay::still_changes;
use super::resume::Who;
use super::txn::{ClientId, Txn};
use super::writes::{meets, note, writes, Conflict, Target, Write};
use crate::model::prop_rows::PropRows;
use crate::model::Project;

/// Who made an op of a sync; none for one that is no change of another client.
pub type Others<'a> = &'a dyn Fn(&TypedOp) -> Option<(ClientId, Who)>;

/// The ops of a sync by what they write.
pub(super) struct Theirs<'a> {
    ops: Vec<TypedOp>,
    /// The ops that write a target, in their order.
    of: HashMap<Target, Vec<(usize, Write)>>,
    /// The ops on the content of a page.
    on_page: HashMap<u64, Vec<usize>>,
    /// The ops that delete a page.
    gone: HashMap<u64, usize>,
    who: Others<'a>,
}

impl<'a> Theirs<'a> {
    pub fn new(ops: Vec<TypedOp>, who: Others<'a>) -> Theirs<'a> {
        let (mut of, mut on_page, mut gone): (HashMap<_, Vec<_>>, HashMap<_, Vec<_>>, HashMap<_, _>) = Default::default();
        for (i, op) in ops.iter().enumerate() {
            for w in writes(&Op::Typed(op.clone())) {
                of.entry(w.target.clone()).or_default().push((i, w));
            }
            if let TypedOp::Delete { object: Object::Page(page), .. } = op {
                gone.insert(page.id, i);
            }
            for page in pages_of(op) {
                on_page.entry(page).or_default().push(i);
            }
        }
        Theirs { ops, of, on_page, gone, who }
    }

    /// Notes in `txn`, which now holds what is left of its ops `before`, what the others overwrote: `was` and `is`
    /// are the states before and after the step, without and with their changes.
    pub fn note(&self, txn: &mut Txn, before: &[Op], was: [&Project; 2], is: [&Project; 2]) {
        for op in before {
            let Op::Typed(typed) = op else { continue };
            let found = self.meeting(op, typed);
            if found.is_empty() || still_changes(typed, was, is) {
                continue;
            }
            for c in found {
                note(&mut txn.overwritten, c);
            }
            // What is left of an object made or deleted is no part to take back.
            if let TypedOp::Create { object, .. } | TypedOp::Delete { object, .. } = typed {
                let gone = Target::Object(object.id());
                txn.ops.retain(|op| writes(op).iter().all(|w| w.target != gone));
            }
        }
    }

    /// The writes of the others that meet those of `op`, change the content of the page it makes or deletes, or
    /// delete the page it is on.
    fn meeting(&self, op: &Op, typed: &TypedOp) -> Vec<Conflict> {
        let mut out = Vec::new();
        // Counters only go on: giving the next number takes nothing back.
        let counts = |w: &Write| matches!(w.target, Target::Counter(..) | Target::Field("next_id"));
        for mine in writes(op).into_iter().filter(|w| !counts(w)) {
            for (i, theirs) in self.of.get(&mine.target).into_iter().flatten().filter(|(_, w)| meets(mine.prop, w.prop)) {
                if let Some((by, who)) = of_same_objects(typed, &self.ops[*i]).and_then(|op| (self.who)(&op)) {
                    note(&mut out, Conflict { target: mine.target.clone(), prop: mine.prop.or(theirs.prop), by, who: Some(who) });
                }
            }
        }
        let mut on = |page: u64, i: usize| {
            if let Some((by, who)) = (self.who)(&self.ops[i]) {
                note(&mut out, Conflict { target: Target::Object(page), prop: None, by, who: Some(who) });
            }
        };
        if let TypedOp::Create { object: Object::Page(page), .. } | TypedOp::Delete { object: Object::Page(page), .. } = typed {
            self.on_page.get(&page.id).into_iter().flatten().for_each(|i| on(page.id, *i));
        }
        for page in pages_of(typed) {
            self.gone.get(&page).into_iter().for_each(|i| on(page, *i));
        }
        out
    }
}

/// Whether `a` and `b` write the same.
pub fn meet(a: &TypedOp, b: &TypedOp) -> bool {
    let writes_of = |op: &TypedOp| writes(&Op::Typed(op.clone()));
    let (x, y) = (writes_of(a), writes_of(b));
    of_same_objects(a, b).is_some() && x.iter().any(|x| y.iter().any(|y| x.target == y.target && meets(x.prop, y.prop)))
}

/// The values of properties `op` sets, before and after: one field for the objects of all pages.
pub fn property_rows(op: &TypedOp) -> Option<(&PropRows, &PropRows)> {
    match op {
        TypedOp::SetField { before, after } => match (&**before, &**after) {
            (FieldValue::property_rows(before), FieldValue::property_rows(after)) => Some((before, after)),
            _ => None,
        },
        _ => None,
    }
}

/// `theirs`, of the values of properties only those of the objects whose values `mine` changes; none when it changes
/// none of them.
fn of_same_objects<'a>(mine: &TypedOp, theirs: &'a TypedOp) -> Option<Cow<'a, TypedOp>> {
    let (Some(m), Some(t)) = (property_rows(mine), property_rows(theirs)) else { return Some(Cow::Borrowed(theirs)) };
    let objects = m.0.changed_objects(m.1);
    let of = |rows: &PropRows| rows.extract(|o| objects.contains(&o));
    let (before, after) = (of(t.0), of(t.1));
    let set = |rows| Arc::new(FieldValue::property_rows(rows));
    (before != after).then(|| Cow::Owned(TypedOp::SetField { before: set(before), after: set(after) }))
}

/// The pages whose content `op` changes.
fn pages_of(op: &TypedOp) -> Vec<u64> {
    let mut pages = match op {
        TypedOp::Create { at, .. } | TypedOp::Delete { at, .. } => vec![at.parent],
        TypedOp::SetProp { page, .. } | TypedOp::Update { page, .. } => vec![*page],
        TypedOp::Move { from, to, .. } => vec![from.parent, to.parent],
        TypedOp::Reorder { parent, .. } => vec![*parent],
        _ => Vec::new(),
    };
    pages.retain(|p| *p != PROJECT);
    pages
}

#[cfg(test)]
mod tests;
