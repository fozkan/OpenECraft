//! Automatic values of the incoming side given again after a git merge (roadmap 3.31 PR 3): the tags and the wire
//! numbers that the merge brought onto objects of both sides. Reading the merged files joins two devices of one tag
//! ([`Project::resolve_names`]), so the files are read a second time with a stand-in tag on the incoming object: what
//! names it by its id follows it, what names it by its text gets the stand-in too ([`mark_texts`]), and the difference of
//! the two readings is what changes.

use super::wires;
use crate::engine::{self, Op};
use crate::model::names::Kind;
use crate::model::options::Item;
use crate::model::released::Refusal;
use crate::model::{protection, Project, SymbolInst};
use crate::netlist::Netlist;
use crate::placements::main_candidates;
use crate::storage::merge::analysis::{is_index, tags_of};
use crate::storage::Files;
use crate::store::layout;
use crate::structure::{letters_of, Dt};
use crate::{ops, wirenum};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// An object of the incoming side with a tag that the merge gave twice.
#[derive(Clone, Debug, PartialEq)]
pub struct Incoming {
    pub kind: Kind,
    pub id: u64,
    pub tag: String,
}

/// A value given again.
#[derive(Clone, Debug, PartialEq)]
pub struct Again {
    /// The object: a device, cable or harness, or the first wire of a connection.
    pub id: u64,
    pub from: String,
    pub to: String,
}

/// How a clash of tags of the analysis stands in the merged files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The objects of both sides have the tag.
    Open,
    /// One side has another tag now.
    Settled,
    /// Only one of the objects is left: the project was saved since, which joined them, or one was deleted.
    Joined,
}

/// The [`State`] of the clash of `tag` between `ours` and `theirs` in the merged `files`.
pub fn state(files: &Files, kind: Kind, tag: &str, ours: &[u64], theirs: &[u64]) -> State {
    let Some(index) = files.keys().find(|name| is_index(name)) else { return State::Joined };
    let tags = tags_of(index, files, false);
    // Whether a side still has the tag; none when none of its objects is left.
    let on = |ids: &[u64]| ids.iter().filter_map(|id| tags.get(&(kind, *id))).map(|t| t == tag).reduce(|a, b| a || b);
    match (on(ours), on(theirs)) {
        // The same id on both sides: one row, nothing tells the two objects apart.
        _ if ours == theirs => State::Joined,
        (Some(true), Some(true)) => State::Open,
        (Some(false), _) | (_, Some(false)) => State::Settled,
        _ => State::Joined,
    }
}

fn stand_in(i: usize) -> String {
    format!("\u{1}{i}")
}

/// The row among the devices that a cable symbol of `theirs` gives the tag of the incoming cable `object`.
fn device_row(theirs: &Project, object: &Incoming) -> Option<u64> {
    let own = object.kind == Kind::Cable && ops::sole_cable_id(theirs, &object.tag) == Some(object.id);
    own.then(|| theirs.device_id(&object.tag)).flatten()
}

/// The merged `files` with the stand-in tag of each of `incoming` on its object.
fn marked(files: &Files, theirs: &Project, incoming: &[&Incoming]) -> Result<Files, String> {
    let mut files = files.clone();
    let error = |e: serde_json::Error| e.to_string();
    for (name, bytes) in &mut files {
        let index = is_index(name);
        if !index && !name.starts_with("data/cables") {
            continue;
        }
        let mut value: Value = serde_json::from_slice(bytes).map_err(error)?;
        for (i, object) in incoming.iter().enumerate() {
            if index {
                let device = device_row(theirs, object);
                let rows = value.pointer_mut("/project/names").and_then(Value::as_array_mut).into_iter().flatten();
                for row in rows {
                    let kind = row.get("kind").map_or(Ok(Kind::Device), |k| serde_json::from_value(k.clone()));
                    let is = |of: Kind, id: u64| row["id"] == id && kind.as_ref().is_ok_and(|k| *k == of);
                    if is(object.kind, object.id) || device.is_some_and(|id| is(Kind::Device, id)) {
                        row["verbatim"] = stand_in(i).into();
                    }
                }
            } else if object.kind == Kind::Cable {
                mark_cable(&mut value, object.id, &stand_in(i));
            }
        }
        *bytes = serde_json::to_vec(&value).map_err(error)?;
    }
    Ok(files)
}

/// Puts `tag` on the cable `id` of a file of cables: the cable itself, or a record of a group.
fn mark_cable(value: &mut Value, id: u64, tag: &str) {
    match value {
        Value::Object(map) if map.get("id").is_some_and(|v| *v == id) => {
            map.insert("tag".into(), tag.into());
        }
        Value::Object(map) => map.values_mut().for_each(|v| mark_cable(v, id, tag)),
        Value::Array(list) => list.iter_mut().for_each(|v| mark_cable(v, id, tag)),
        _ => {}
    }
}

/// The cable each symbol of `prj` names by its text.
fn cable_texts(prj: &Project) -> HashMap<u64, String> {
    let symbols = prj.pages.iter().flat_map(|pg| &pg.symbols).chain(prj.switched_off().flat_map(|item| item.symbols()));
    symbols.filter(|s| !s.values.cable().is_empty()).map(|s| (s.id, s.values.cable().to_string())).collect()
}

/// Puts the stand-in tags of `incoming` in the open `merged` project on what names the objects by their text: the symbols
/// of a cable, the source and target of a cable, the owner and the drive of a device, a place of the field. Only where the
/// incoming side wrote the tag: a text that our side has too names our object.
fn mark_texts(merged: &mut Project, [ours, theirs]: [&Project; 2], incoming: &[&Incoming]) {
    let moved = |kinds: &[Kind], now: &str, sides: [Option<&str>; 2]| {
        let theirs_alone = sides[1] == Some(now) && sides[0] != Some(now);
        theirs_alone.then(|| incoming.iter().position(|o| kinds.contains(&o.kind) && o.tag == now)).flatten().map(stand_in)
    };
    let mut values: Vec<(bool, String, &str, String)> = Vec::new();
    for cable in &merged.cables {
        for key in ["cable.source", "cable.target"] {
            let Some(now) = cable.own(merged, key) else { continue };
            let sides = [ours, theirs].map(|prj| prj.cables.iter().find(|c| c.id == cable.id).and_then(|c| c.own(prj, key)));
            if let Some(to) = moved(&[Kind::Device], &now, [sides[0].as_deref(), sides[1].as_deref()]) {
                values.push((true, cable.tag.clone(), key, to));
            }
        }
    }
    let owners: [(&str, &[Kind]); 2] = [("device.material_owner", &[Kind::Device, Kind::Cable]), ("device.driven_by", &[Kind::Device])];
    for (tag, id) in merged.names.iter() {
        for (key, kinds) in owners {
            let Some(now) = merged.device_own(tag, key) else { continue };
            let sides = [ours, theirs].map(|prj| prj.names.tag_of(*id).and_then(|tag| prj.device_own(tag, key)));
            if let Some(to) = moved(kinds, &now, [sides[0].as_deref(), sides[1].as_deref()]) {
                values.push((false, tag.clone(), key, to));
            }
        }
    }
    for (cable, tag, key, to) in values {
        if cable {
            merged.put_cable_value(&tag, key, &to);
        } else {
            merged.put_device_value(&tag, key, &to);
        }
    }
    for place in &mut merged.field.places {
        let has = |prj: &Project| prj.field.places.iter().any(|p| p.node == place.node && p.tag == place.tag);
        let sides = [has(ours), has(theirs)].map(|has| has.then_some(place.tag.as_str()));
        if let Some(to) = moved(&[Kind::Device], &place.tag, sides) {
            place.tag = to;
        }
    }
    let texts = [cable_texts(ours), cable_texts(theirs)];
    let mark = |s: &mut SymbolInst| {
        let sides = [texts[0].get(&s.id).map(String::as_str), texts[1].get(&s.id).map(String::as_str)];
        let Some(to) = moved(&[Kind::Cable], s.values.cable(), sides) else { return };
        if s.is_cable_symbol() {
            s.set_tag(to.clone());
        }
        s.values.set_cable(&to);
    };
    merged.pages.update(|pg| pg.symbols.iter_mut().for_each(&mark));
    merged.each_switched_off_mut(&mut |item| match item {
        Item::Page(pg) => pg.symbols.iter_mut().for_each(&mark),
        Item::Symbol(s) => mark(s),
        _ => {}
    });
    for (i, object) in incoming.iter().enumerate() {
        if let Some(id) = device_row(theirs, object).filter(|id| merged.names.tag_of(*id).is_none()) {
            merged.names.insert(stand_in(i), id);
        }
    }
    merged.bind_devices();
}

/// Gives values to `all` with `give` in `prj`; where a protection refuses the change, to those alone that it leaves free.
fn give_free<T: Clone>(prj: &mut Project, all: &[T], give: impl Fn(&mut Project, &[T]) -> Result<Vec<Again>, String>) -> Result<Vec<Again>, String> {
    let attempt = |some: &[T]| -> Result<_, String> {
        let mut next = prj.clone();
        let again = give(&mut next, some)?;
        Ok(protection::refused(prj, &next, "merge_renumber").is_none().then_some((next, again)))
    };
    let mut made = attempt(all)?;
    if made.is_none() {
        let mut free = Vec::new();
        for one in all {
            if attempt(std::slice::from_ref(one))?.is_some() {
                free.push(one.clone());
            }
        }
        made = attempt(&free)?;
    }
    let Some((next, again)) = made else { return Ok(Vec::new()) };
    *prj = next;
    Ok(again)
}

/// Gives each of `incoming` the next free tag of its letters and structure in the open project `prj`, which was read
/// from the merged `files` of the manifest or index `entry`. `sides` are our and the incoming side, whose counters count too.
/// Those on released pages and those a protection keeps as they are keep their tag and are not in the answer.
pub fn tags_again(prj: &mut Project, entry: &str, files: &Files, sides: [&Project; 2], incoming: &[Incoming]) -> Result<Vec<Again>, String> {
    give_free(prj, incoming, |prj, some| give_tags(prj, entry, files, sides, some))
}

fn give_tags(prj: &mut Project, entry: &str, files: &Files, sides: [&Project; 2], incoming: &[Incoming]) -> Result<Vec<Again>, String> {
    let theirs = sides[1];
    // The row a cable symbol gives the tag of its cable among the devices goes with the cable.
    let cable_of = |o: &Incoming| (o.kind == Kind::Device).then(|| ops::sole_cable_id(theirs, &o.tag)).flatten();
    let (carried, mut incoming): (Vec<&Incoming>, Vec<&Incoming>) = incoming.iter().partition(|o| cable_of(o).is_some());
    let merged = loop {
        if incoming.is_empty() {
            return Ok(Vec::new());
        }
        let mut merged = layout::read_files(entry, &marked(files, theirs, &incoming)?)?;
        mark_texts(&mut merged, sides, &incoming);
        let released = |i: usize, object: &Incoming| match object.kind {
            Kind::Cable => ops::cable_released(&merged, object.id),
            _ => ops::rename_released(&merged, &stand_in(i)),
        };
        let free: Vec<&Incoming> = incoming.iter().enumerate().filter(|(i, object)| released(*i, object).is_empty()).map(|(_, object)| *object).collect();
        if free.len() == incoming.len() {
            break merged;
        }
        incoming = free;
    };
    let joined = layout::read_files(entry, files)?;
    let mut apart = merged;
    apart.numbering.merge(&theirs.numbering);
    let mut again = Vec::new();
    for (i, object) in incoming.iter().enumerate() {
        let (old, dt) = (stand_in(i), Dt::parse(&object.tag));
        let letter = letters_of(&dt.name).unwrap_or_default();
        let to = if object.kind == Kind::Device {
            // By the place of its main function, which the tag format may name.
            let symbols = || apart.pages.iter().enumerate().flat_map(|(page, pg)| pg.symbols.iter().map(move |s| (page, s)));
            let main = main_candidates(&apart, &old).first().copied();
            let at = symbols().find(|(_, s)| main.map_or(s.tag == old, |id| s.id == id)).map(|(page, s)| (page, s.pos));
            apart.allocate_device_tag(at, &dt.structure(), &letter)
        } else {
            apart.allocate_tag(&dt.structure(), &letter)
        };
        match object.kind {
            Kind::Device => ops::rename_device(&mut apart, &old, &to),
            Kind::Cable => _ = ops::rename_project_cable(&mut apart, object.id, &to)?,
            Kind::Harness => apart.harnesses.iter_mut().filter(|h| h.id == object.id).for_each(|h| h.tag.clone_from(&to)),
        }
        again.push(Again { id: object.id, from: object.tag.clone(), to });
    }
    for object in carried {
        let cable = cable_of(object);
        if let Some(to) = again.iter().find(|a| Some(a.id) == cable).map(|a| a.to.clone()) {
            again.push(Again { id: object.id, from: object.tag.clone(), to });
        }
    }
    let changes: Vec<Op> = engine::diff(&joined, &apart).into_iter().map(Op::Typed).collect();
    prj.apply_step(&changes).map_err(|e| e.to_string())?;
    // The marks of the values given: the step of the caller makes them its ops.
    prj.numbering.given.extend(apart.numbering.given);
    Ok(again)
}

/// Gives the connections of the incoming side `theirs` whose automatic number is also on a connection of `ours` the next
/// free number of the settings; those with a wire on a released page, also behind a feed-through terminal that passes
/// the number on, and those a protection keeps as they are keep theirs.
pub fn wires_again(prj: &mut Project, ours: &Project, theirs: &Project) -> Result<Vec<Again>, String> {
    let (open, bridged) = (Netlist::build(prj, false), Netlist::build(prj, true));
    let units = wirenum::units(prj, &open);
    let joined = wirenum::through(prj, &units);
    let released = |wire: u64| {
        units.iter().position(|unit| unit.wires.iter().any(|w| w.1 == wire)).is_none_or(|unit| {
            let group = joined.iter().find(|t| t.units.contains(&unit)).map_or_else(|| vec![unit], |t| t.units.clone());
            !Refusal::of(prj, group.iter().flat_map(|u| &units[*u].wires).map(|w| prj.pages[w.0].id)).is_empty()
        })
    };
    let clashes = wires(prj, ours, theirs);
    let found: Vec<(u64, String)> = clashes.iter().filter(|c| c.automatic[1]).flat_map(|c| c.clash.theirs.iter().map(|id| (*id, c.clash.number.clone()))).filter(|(id, _)| !released(*id)).collect();
    give_free(prj, &found, |prj, some| {
        if some.is_empty() {
            return Ok(Vec::new());
        }
        wirenum::renumber_only(prj, &open, &bridged, &some.iter().map(|(id, _)| *id).collect::<HashSet<u64>>());
        let numbers = wirenum::wire_numbers(prj, &open, None);
        Ok(some.iter().filter_map(|(id, from)| Some(Again { id: *id, to: numbers.get(id).filter(|to| *to != from)?.clone(), from: from.clone() })).collect())
    })
}

#[cfg(test)]
mod tests;
