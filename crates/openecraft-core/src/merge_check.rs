//! What the check of a git merge adds to the analysis of the files (roadmap 3.31 PR 2,
//! [`crate::storage::merge::analysis`]): the numbers of connections and pages the merge gives twice,
//! read from the merged project, and the tags a side gave automatically, read from its history.

use crate::allocation::DEVICE;
use crate::engine::journal::{Line, LineOp};
use crate::engine::{FieldValue, TypedOp};
use crate::model::connection::Index;
use crate::model::{NumberScheme, Project};
use crate::netlist::{Net, Netlist};
use crate::store::journal_history::{ordered, Segment};
use crate::wirenum;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub mod values;

/// A number the merge brings onto different objects of the two sides.
#[derive(Clone, Debug, PartialEq)]
pub struct Clash {
    pub number: String,
    /// The objects of each side: the first wire of each connection, or the pages.
    pub ours: Vec<u64>,
    pub theirs: Vec<u64>,
}

/// A [`Clash`] of wire numbers, with whether each side gave the number automatically.
#[derive(Clone, Debug, PartialEq)]
pub struct WireClash {
    pub clash: Clash,
    pub automatic: [bool; 2],
}

/// The objects under one number that only one side has under it; none when one side has none of its own, or when
/// both have an object under it: then the number was on several objects of one side before the merge.
fn apart(objects: impl Iterator<Item = (u64, [bool; 2])>) -> Option<[Vec<u64>; 2]> {
    let mut sides = [Vec::new(), Vec::new()];
    for (id, on) in objects {
        match on {
            [true, true] => return None,
            [true, false] => sides[0].push(id),
            [false, true] => sides[1].push(id),
            [false, false] => {}
        }
    }
    sides.iter().all(|side| !side.is_empty()).then_some(sides)
}

/// The page numbers (with their structure) that the two sides give to different pages of `merged`.
pub fn pages(merged: &Project, ours: &Project, theirs: &Project) -> Vec<Clash> {
    let names = |prj: &Project| prj.pages.iter().map(|pg| (pg.id, prj.page_full_name(pg))).collect::<HashMap<u64, String>>();
    let sides = [names(ours), names(theirs)];
    let mut by_number: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for pg in merged.pages.iter().filter(|pg| !pg.name.is_empty()) {
        by_number.entry(merged.page_full_name(pg)).or_default().push(pg.id);
    }
    let clash = |(number, ids): (String, Vec<u64>)| {
        let named = |id: &u64| sides.each_ref().map(|side| side.get(id) == Some(&number));
        let in_ours = ids.iter().any(|id| named(id)[0]);
        // A level that one side renamed gives the number to a page of the other side only in the merge.
        let on = |id: &u64| match (named(id), sides.each_ref().map(|side| side.contains_key(id))) {
            ([false, false], [true, true]) => [!in_ours, in_ours],
            ([false, false], has) => has,
            (named, _) => named,
        };
        let [ours, theirs] = apart(ids.iter().map(|id| (*id, on(id))))?;
        Some(Clash { number, ours, theirs })
    };
    by_number.into_iter().filter_map(clash).collect()
}

/// The connections with one number by their first unit: whether each side has the number there, and their units.
type Connections = BTreeMap<usize, ([bool; 2], Vec<usize>)>;

/// The numbers that the two sides give to different connections of `merged`. The sides of a feed-through terminal that
/// passes its number on, and what a group of the numbering gives one number, are one connection, and a number the settings
/// give several connections on purpose is no clash.
pub fn wires(merged: &Project, ours: &Project, theirs: &Project) -> Vec<WireClash> {
    let (open, bridged) = (Netlist::build(merged, false), Netlist::build(merged, true));
    let units = wirenum::units(merged, &open);
    let points = Index::all(merged);
    let sides = [ours, theirs].map(|side| wirenum::wire_numbers(side, &Netlist::build(side, false), None));
    let plan = wirenum::Plan::new(merged, &open, &bridged, &units);
    // A format without a counter gives all connections with the same text one number: the numbers it gives here.
    let by_format = (0..units.len()).any(|u| plan.group(u).same_text()).then(|| {
        let mut prj = merged.clone();
        wirenum::renumber(&mut prj, &open, &bridged, true);
        wirenum::wire_numbers(&prj, &open, None)
    });
    // Whether the settings give several connections the number on purpose; one typed by hand only when it is the same.
    let shared = |u: usize, unit: &Net, number: &String| match (&by_format, plan.group(u)) {
        _ if unit.fluid => false,
        // A subcounter tells them apart.
        (_, group) if group.sub.is_some() => false,
        (Some(given), group) if group.same_text() => !wirenum::fixed_in(merged, &points, unit) || unit.wires.iter().any(|w| given.get(&w.1) == Some(number)),
        (_, group) => group.scheme == NumberScheme::Potential && !unit.pins.is_empty() && wirenum::potential_of(merged, unit, &bridged).is_some_and(|p| p.named && p.name == *number),
    };
    // Connections with the same text or potential get the same numbers with a subcounter where it counts again.
    let scope = |u: usize, unit: &Net| {
        let group = plan.group(u);
        if unit.fluid || !group.same_text() && group.scheme != NumberScheme::Potential { 0 } else { plan.scope(u, unit) }
    };
    // The connections by number: the units of each with the sides that have the number on it.
    let mut by_number: BTreeMap<(String, usize), Connections> = BTreeMap::new();
    for (i, unit) in units.iter().enumerate() {
        let number = wirenum::number_in(merged, &points, unit);
        if number.is_empty() || shared(i, unit, &number) {
            continue;
        }
        let on = sides.each_ref().map(|side| unit.wires.iter().any(|w| side.get(&w.1) == Some(&number)));
        let (sides, of) = by_number.entry((number, scope(i, unit))).or_default().entry(plan.number(i)).or_default();
        *sides = [sides[0] || on[0], sides[1] || on[1]];
        of.push(i);
    }
    let first = |unit: usize| units[unit].wires.iter().map(|w| w.1).min().unwrap_or_default();
    let clash = |((number, _), connections): ((String, usize), Connections)| {
        let [ours, theirs] = apart(connections.values().map(|(on, of)| (first(of[0]), *on)))?;
        let automatic = [0, 1].map(|side| connections.values().filter(|(on, _)| on[side]).flat_map(|(_, of)| of).all(|&i| !wirenum::fixed_in(merged, &points, &units[i])));
        Some(WireClash { clash: Clash { number, ours, theirs }, automatic })
    };
    by_number.into_iter().filter_map(clash).collect()
}

/// The tags whose last holder in the history `side` got them automatically, by the lines `side` added to `base`
/// (`TypedOp::Allocate`). A tag that came to an object without that mark (typed, by an undo, by the rename of a level)
/// is none, nor is any tag from before a line that does not name what it changed.
pub fn automatic_tags(base: &[Segment], side: &[Segment]) -> BTreeSet<String> {
    fn key(line: &Line) -> (&str, &str, u64) {
        (&line.client, &line.session, line.seq)
    }
    let old: BTreeSet<(&str, &str, u64)> = base.iter().flat_map(|s| &s.lines).map(key).collect();
    let mut tags = BTreeSet::new();
    for line in ordered(side).into_iter().filter(|line| !old.contains(&key(line))) {
        let mut marked = BTreeSet::new();
        for op in &line.ops {
            match op {
                LineOp::Typed(TypedOp::Allocate { group, value, .. }) if group == DEVICE && !value.is_empty() && line.command != "undo" => {
                    marked.insert(value.clone());
                }
                LineOp::Typed(TypedOp::DeviceId { tag, before: None, .. } | TypedOp::DeviceId { tag, after: None, .. }) => {
                    tags.remove(tag);
                }
                LineOp::Typed(TypedOp::RenameDevice { before, after, .. }) => {
                    tags.remove(before);
                    tags.remove(after);
                }
                LineOp::Typed(TypedOp::SetField { before, after }) => {
                    let (before, after) = (tags_in(before), tags_in(after));
                    for tag in before.symmetric_difference(&after) {
                        tags.remove(*tag);
                    }
                }
                LineOp::Typed(_) => {}
                LineOp::ReplaceProject | LineOp::Fields(_) => tags.clear(),
            }
        }
        tags.extend(marked);
    }
    tags
}

/// The tags of the cables or harnesses a field holds.
fn tags_in(field: &FieldValue) -> BTreeSet<&str> {
    match field {
        FieldValue::cables(cables) => cables.iter().map(|c| c.tag.as_str()).collect(),
        FieldValue::harnesses(harnesses) => harnesses.iter().map(|h| h.tag.as_str()).collect(),
        _ => BTreeSet::new(),
    }
}

#[cfg(test)]
mod tests;
