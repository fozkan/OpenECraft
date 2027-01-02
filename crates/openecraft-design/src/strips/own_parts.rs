//! The parts of single terminals of a strip (#2413). A terminal takes the part of its strip
//! ([`super::terminal_part`]) unless its function names one of its own among the parts of the strip, by the value
//! `function.part_number`. The parts are those of the blocks on the rail: a terminal on an upper level has the part
//! of the block it stands on. An area with a part ([`super::areas`]) comes before both: its terminals keep that part.

use super::{all_terminals, base_of, own_part, symbol_of, symbol_of_mut, terminal_blocks, uses, Element, ElementKind};
use crate::model::Project;
use crate::parts::{self, PartRole, PartsDb};
use openecraft_i18n::tr_fmt;
use std::collections::BTreeSet;

/// The value of a function that names its part among those of its device.
pub(super) const PART_NUMBER: &str = "function.part_number";

/// A block of a strip with the part it has on the rail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockPart {
    /// The symbol of the terminal at the bottom of the block.
    pub id: u64,
    /// The designation of the block.
    pub name: String,
    /// Empty: neither the terminal nor the strip has a part.
    pub part: String,
    /// The part is the terminal's own, not that of the strip.
    pub own: bool,
    /// The part is that of the area the block stands in ([`super::areas`]).
    pub area: bool,
}

/// The blocks of `strip` in strip order, without the spare terminals: those take the part of the strip.
pub fn blocks(prj: &Project, strip: &str) -> Vec<BlockPart> {
    let list = all_terminals(prj, strip);
    let own = |id: u64| list.iter().find(|t| t.id == id).is_some_and(|t| own_part(prj, symbol_of(prj, t)).is_some());
    let (elements, ids) = terminal_blocks(prj, strip);
    elements.into_iter().zip(ids).map(|(e, id)| BlockPart { id, name: name(&e).to_string(), own: e.area.is_none() && own(id), area: e.area.is_some(), part: e.part }).collect()
}

/// The blocks the terminal symbols `ids` of `strip` (or further placements of them) stand on.
pub fn blocks_of(prj: &Project, strip: &str, ids: &[u64]) -> Result<BTreeSet<u64>, String> {
    let list = all_terminals(prj, strip);
    let block = |&id: &u64| {
        let function = prj.function_id(id)?;
        let i = list.iter().position(|t| t.id == function).ok_or_else(|| tr_fmt!("No terminal {} on strip {}", id, strip))?;
        Ok(base_of(prj, &list, i).unwrap_or(function))
    };
    ids.iter().map(block).collect()
}

/// Gives the terminals `ids` of `strip`, or without them the whole strip, the part `number`; without a number they
/// take the part of the strip again. The other terminals keep the part they have; a part no terminal has any more
/// leaves the strip, its other parts and accessories stay. The front ends go through
/// `panel::set_terminal_part`, which also fits the placed strip. Gives the designations of the other terminals that
/// had no part and take the new one as that of the strip, and of the spare terminals whose part changed: neither can
/// have a part, or none, of their own. Terminals in an area with a part keep that one: refused where they are named,
/// left out where the whole strip is meant.
pub fn set_part(prj: &mut Project, db: &PartsDb, strip: &str, ids: Option<&[u64]>, number: Option<&str>) -> Result<Vec<String>, String> {
    let (in_areas, free): (Vec<_>, Vec<_>) = blocks(prj, strip).into_iter().partition(|b| b.area);
    let chosen = match ids {
        Some(ids) => blocks_of(prj, strip, ids)?,
        None => free.iter().map(|b| b.id).collect(),
    };
    if let Some(b) = in_areas.iter().find(|b| chosen.contains(&b.id) || free.is_empty()) {
        return Err(tr_fmt!("Terminal {} of strip {} has the part {} of its area: change the part of the area at its main terminal", b.name, strip, b.part));
    }
    if chosen.is_empty() {
        return Err(tr_fmt!("No terminals on strip {}", strip));
    }
    let number = number.map(|n| checked(prj, db, strip, n)).transpose()?;
    let (before, blocks) = terminal_blocks(prj, strip);
    prj.settle_part_refs();
    match &number {
        Some(n) if ids.is_none() => give_strip(prj, db, strip, n, &chosen, &before)?,
        Some(n) => give(prj, db, strip, n, &chosen, &before, &blocks)?,
        None => bind(prj, strip, &chosen, None),
    }
    // Without a part of the strip to fall back to, the one taken off the terminals stays in its list.
    let (after, blocks) = terminal_blocks(prj, strip);
    if after.iter().zip(blocks).all(|(e, id)| !chosen.contains(&id) || !e.part.is_empty()) {
        for n in used(&before) {
            if uses(prj, strip, n, &after) == 0 {
                drop_rows(prj, db, strip, n);
            }
        }
    }
    prj.settle_part_refs();
    let (after, blocks) = terminal_blocks(prj, strip);
    let ids_of = blocks.into_iter().map(Some).chain(std::iter::repeat(None));
    let followed = before.iter().zip(&after).zip(ids_of).filter(|((b, a), id)| b.part != a.part && !id.is_some_and(|id| chosen.contains(&id)));
    Ok(if ids.is_none() { Vec::new() } else { followed.map(|((_, a), _)| name(a).to_string()).collect() })
}

/// The number of the part to take for `number` (a variant chosen by rule), when terminals can have it.
fn checked(prj: &Project, db: &PartsDb, strip: &str, number: &str) -> Result<String, String> {
    let number = openecraft_model::variant_rules::by_rule(prj, Some(db), strip, number)?;
    let part = parts::find_part(prj, Some(db), &number).ok_or_else(|| tr_fmt!("Unknown part: {}", number))?;
    parts::refuse_list(&part)?;
    parts::refuse_no_terminal(prj, &part)?;
    Ok(number)
}

/// Gives the blocks `chosen` the part `number` of their own. A block the new row of the strip would give another part
/// (a PE terminal without its own takes the first PE part) is kept on the part it had.
fn give(prj: &mut Project, db: &PartsDb, strip: &str, number: &str, chosen: &BTreeSet<u64>, before: &[Element], blocks: &[u64]) -> Result<(), String> {
    if parts::main_row(prj, strip, number).is_none() {
        parts::assign_part(prj, db, strip, number, 1)?;
    }
    bind(prj, strip, chosen, Some(number));
    let (after, _) = terminal_blocks(prj, strip);
    for ((b, a), id) in before.iter().zip(&after).zip(blocks) {
        if !chosen.contains(id) && !b.part.is_empty() && b.part != a.part {
            bind(prj, strip, &[*id].into(), Some(&b.part));
        }
    }
    Ok(())
}

/// Makes `number` the part of the whole strip: in place of the part its first terminal had, whose row and accessories
/// stay; no terminal keeps one of its own.
fn give_strip(prj: &mut Project, db: &PartsDb, strip: &str, number: &str, all: &BTreeSet<u64>, before: &[Element]) -> Result<(), String> {
    let first = used(before).into_iter().find_map(|n| parts::main_row(prj, strip, n));
    match first.filter(|_| parts::main_row(prj, strip, number).is_none()) {
        Some(row) => {
            let required = parts::adds_required_accessories(prj);
            parts::replace_row(prj, db, strip, row, number, required)?;
        }
        None if parts::main_row(prj, strip, number).is_none() => parts::assign_part(prj, db, strip, number, 1)?,
        None => {}
    }
    for n in used(before).into_iter().filter(|n| *n != number) {
        drop_rows(prj, db, strip, n);
    }
    bind(prj, strip, all, None);
    // The parts list may hold another terminal part first, or this one may have no function template.
    if terminal_blocks(prj, strip).0.iter().any(|e| e.area.is_none() && e.part != number) {
        bind(prj, strip, all, Some(number));
    }
    Ok(())
}

/// Names `number` as the part of the terminals `ids`, or takes the part of their own off them.
fn bind(prj: &mut Project, strip: &str, ids: &BTreeSet<u64>, number: Option<&str>) {
    for t in all_terminals(prj, strip).into_iter().filter(|t| ids.contains(&t.id)) {
        if symbol_of(prj, &t).values.get(PART_NUMBER).map(|n| n.as_str()) == number {
            continue;
        }
        let values = &mut symbol_of_mut(prj, &t).values;
        match number {
            Some(n) => _ = values.insert(PART_NUMBER.into(), n.into()),
            None => _ = values.remove(PART_NUMBER),
        }
    }
}

/// Takes the rows of the terminal part `number` off the strip with the accessories the part requires; its other
/// accessories stay and go to another part of the strip.
fn drop_rows(prj: &mut Project, db: &PartsDb, strip: &str, number: &str) {
    let required: BTreeSet<String> = parts::find_part(prj, Some(db), number).map_or_else(BTreeSet::new, |p| {
        let of_list = |n: &String| parts::find_part(prj, Some(db), n).filter(|l| l.is_accessory_list()).map(|l| l.components.iter().map(|c| c.number.clone()).collect::<Vec<_>>());
        p.required_accessories.iter().flat_map(|n| of_list(n).unwrap_or_else(|| vec![n.clone()])).collect()
    });
    let Some(device) = prj.devices.get_mut(strip) else { return };
    let gone: BTreeSet<u64> = device.parts.iter().filter(|r| r.number == number && !r.total && r.role != PartRole::Accessory).map(|r| r.id).collect();
    device.parts.retain(|r| !gone.contains(&r.id) && !(gone.contains(&r.accessory_of) && required.contains(&r.number)));
}

/// The parts the blocks have of their own or of the strip, each once in strip order.
fn used(blocks: &[Element]) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for e in blocks.iter().filter(|e| e.area.is_none()) {
        if !e.part.is_empty() && !out.contains(&e.part.as_str()) {
            out.push(&e.part);
        }
    }
    out
}

fn name(e: &Element) -> &str {
    match &e.kind {
        ElementKind::Terminal(l) | ElementKind::Spare(l) => l,
        ElementKind::EndBracket | ElementKind::EndPlate => "",
    }
}

#[cfg(test)]
mod tests;
