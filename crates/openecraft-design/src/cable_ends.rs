//! Source and target of a cable (roadmap F09.6): the rules of the project
//! ([`WireSettings::cable_ends`]) applied to the first connection of the cable, turned round
//! where the cable asks for it ([`Cable::exchange_ends`]). The connections keep their own
//! source ([`crate::netlist::ends`]); lists of a cable show them from its source to its target.

use crate::model::cable_ends::{EndBy, EndRule};
use crate::model::structure::Aspect;
use crate::model::*;
use crate::netlist::{Connection, PinRef};
use crate::structure::{letters_of, Dt};
use crate::symbols::Func;
use std::cmp::Ordering;

fn symbol(prj: &Project, at: PinRef) -> &SymbolInst {
    &prj.pages[at.page].symbols[at.sym]
}

/// The end of `[a, b]` the rule finds, 0 or 1.
fn found(prj: &Project, rule: &EndRule, [a, b]: [PinRef; 2]) -> Option<usize> {
    let one = |f: &dyn Fn(PinRef) -> bool| match (f(a), f(b)) {
        (true, false) => Some(0),
        (false, true) => Some(1),
        _ => None,
    };
    let first = |o: Ordering| match o {
        Ordering::Less => Some(0),
        Ordering::Equal => None,
        Ordering::Greater => Some(1),
    };
    let tag = |at: PinRef| symbol(prj, at).tag.as_str();
    match rule.by {
        EndBy::Terminal => one(&|at| {
            let s = symbol(prj, at);
            prj.symbol(&s.sym).is_some_and(|d| matches!(s.func(&d), Func::Terminal | Func::Plug(_)))
        }),
        EndBy::Letters => one(&|at| letters_of(&Dt::parse(tag(at)).name).is_some_and(|l| rule.letters.split_whitespace().any(|r| r.eq_ignore_ascii_case(&l)))),
        // A device without a tag has no place among the others.
        EndBy::Structure | EndBy::Tag if tag(a).is_empty() || tag(b).is_empty() => None,
        EndBy::Structure => {
            let (x, y) = (Dt::parse(tag(a)), Dt::parse(tag(b)));
            let order = prj.structures.identifier_order();
            // An identifier only one of them has says nothing about their order.
            let both = Aspect::ALL.into_iter().filter(|k| !x.get(*k).is_empty() && !y.get(*k).is_empty());
            first(both.map(|k| order.cmp(k, x.get(k), y.get(k))).find(|o| o.is_ne()).unwrap_or(Ordering::Equal))
        }
        EndBy::Tag => first(natural_cmp(tag(a), tag(b))),
    }
}

/// `pair` with the end first that the rules make the source; as it is where no rule decides.
pub fn by_rules(prj: &Project, pair: [PinRef; 2]) -> [PinRef; 2] {
    let decided = prj.wire_settings.cable_ends.0.iter().find_map(|r| Some((found(prj, r, pair)?, r.end)));
    match decided {
        Some((0, ConnectionEnd::Target) | (1, ConnectionEnd::Source)) => [pair[1], pair[0]],
        _ => pair,
    }
}

/// The ends of the connection `c` of `cable`, the source first: by the rules, exchanged where the cable says so.
pub fn of_connection(prj: &Project, cable: Option<&Cable>, c: &Connection) -> [PinRef; 2] {
    let [a, b] = by_rules(prj, [c.a, c.b]);
    if cable.is_some_and(|c| c.exchange_ends) { [b, a] } else { [a, b] }
}

/// The connections of the cable `tag` out of `conns`, each from the source of the cable to its
/// target: `a` is the end at the source. A connection between other devices follows the rules by itself.
pub fn connections_of<'a>(prj: &Project, conns: impl IntoIterator<Item = &'a Connection>, tag: &str) -> Vec<Connection> {
    let mut list: Vec<Connection> = conns.into_iter().filter(|c| c.cable == tag).cloned().collect();
    let Some(first) = list.first() else { return list };
    let cable = prj.cable(tag);
    let device = |at: PinRef| symbol(prj, at).tag.as_str();
    let [source, target] = of_connection(prj, cable, first).map(device);
    for c in &mut list {
        let (a, b) = (device(c.a), device(c.b));
        let [from, to] = if b == source || a == target {
            [c.b, c.a]
        } else if a == source || b == target {
            [c.a, c.b]
        } else {
            of_connection(prj, cable, c)
        };
        (c.a, c.b) = (from, to);
    }
    list
}

/// The devices at the source and at the target of the cable `tag`, each once in the order of its
/// connections ([`connections_of`]).
pub fn devices(prj: &Project, oriented: &[Connection]) -> [Vec<String>; 2] {
    let list = |end: fn(&Connection) -> PinRef| {
        let mut v: Vec<String> = Vec::new();
        for t in oriented.iter().map(|c| &symbol(prj, end(c)).tag) {
            if !v.contains(t) {
                v.push(t.clone());
            }
        }
        v
    };
    [list(|c| c.a), list(|c| c.b)]
}
