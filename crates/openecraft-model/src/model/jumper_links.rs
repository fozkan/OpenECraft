//! The jumpers of a strip as links between connection points (roadmap 2.21 PR 4,
//! `docs/roadmap/plans/2-21-compound-devices.md`, decision 3): each link joins two points of
//! terminals of the strip ([`JumperEnd`]: the symbol ID and its point number, 0 for the terminal
//! as a whole), so that a move, a renumbering or a new designation leaves it where it is. A jumper
//! over n terminals is a chain of n-1 links; its number is derived from the chains in strip order
//! (`strips::chains`). Older files and clips held jumpers as numbers by terminal key
//! (`StripData::jumpers`, `StripData::jumper_kinds`): [`upgrade`] turns them into links.
//! Deleting a terminal deletes its links in the same step and joins its neighbours in the chain
//! ([`follow`], decision B).

use crate::model::{is_zero, natural_cmp, JumperKind, PageList, Project, StripData, SymbolInst};
use crate::model::terminal_order;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};

/// One end of a jumper: a connection point of a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct JumperEnd {
    /// The hidden ID of the terminal's symbol.
    pub symbol: u64,
    /// The number of the connection point ([`SymbolInst::point_id`]); 0: the terminal as a whole.
    #[serde(skip_serializing_if = "is_zero")]
    pub point: u32,
}

/// A link of a jumper between two terminals of a strip.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct JumperLink {
    pub a: JumperEnd,
    pub b: JumperEnd,
    #[serde(skip_serializing_if = "is_zero")]
    pub kind: JumperKind,
    /// A jumper begun on one terminal (`a` and `b` the same terminal) keeps the number it was given,
    /// so that the next terminal set to that number joins it; 0 on every other link.
    #[serde(skip_serializing_if = "is_zero")]
    pub number: u32,
}

impl JumperLink {
    /// A link between the terminals (symbol IDs) `a` and `b` as a whole.
    pub fn new(a: u64, b: u64, kind: JumperKind) -> JumperLink {
        JumperLink { a: JumperEnd { symbol: a, point: 0 }, b: JumperEnd { symbol: b, point: 0 }, kind, number: 0 }
    }

    /// A jumper begun on terminal `id` alone, given number `number`.
    pub fn lone(id: u64, kind: JumperKind, number: u32) -> JumperLink {
        JumperLink { number, ..JumperLink::new(id, id, kind) }
    }

    /// Whether it is a jumper begun on one terminal.
    pub fn is_lone(&self) -> bool {
        self.a.symbol == self.b.symbol
    }

    /// Whether one of its ends is on terminal `id`.
    pub fn touches(&self, id: u64) -> bool {
        self.a.symbol == id || self.b.symbol == id
    }

    /// The terminal at its other end from `id`.
    pub fn other(&self, id: u64) -> u64 {
        if self.a.symbol == id { self.b.symbol } else { self.a.symbol }
    }

    /// Whether it joins the terminals `x` and `y`, either way round.
    pub fn joins(&self, x: u64, y: u64) -> bool {
        (self.a.symbol, self.b.symbol) == (x, y) || (self.a.symbol, self.b.symbol) == (y, x)
    }
}

/// Takes the terminals `gone` out of the jumpers `links`: their links go, and the terminals each
/// was linked with are linked with each other in the order `rank` gives (strip order), with the
/// kind of the first link that went, so that deleting `b` of a chain `a-b`, `b-c` leaves `a-c`.
/// Gives whether a link changed.
pub fn bridge(links: &mut Vec<JumperLink>, gone: &BTreeSet<u64>, rank: impl Fn(u64) -> usize) -> bool {
    let mut changed = false;
    for &g in gone {
        let (touching, rest): (Vec<JumperLink>, Vec<JumperLink>) = std::mem::take(links).into_iter().partition(|l| l.touches(g));
        *links = rest;
        if touching.is_empty() {
            continue;
        }
        changed = true;
        let mut ends: Vec<(u64, JumperKind)> = touching.iter().filter(|l| !l.is_lone()).map(|l| (l.other(g), l.kind)).collect();
        ends.sort_by_key(|e| (rank(e.0), e.0));
        ends.dedup_by_key(|e| e.0);
        let kind = ends.first().map(|e| e.1).unwrap_or_default();
        for w in ends.windows(2) {
            if !links.iter().any(|l| l.joins(w[0].0, w[1].0)) {
                links.push(JumperLink::new(w[0].0, w[1].0, kind));
            }
        }
    }
    changed
}

/// The ranks of the terminals of strip `tag` among `symbols` in strip order (by their keys, then
/// designation and the order given), by symbol ID; `member` tells which are terminals.
fn ranks<'a>(symbols: impl IntoIterator<Item = &'a SymbolInst>, tag: &str, member: impl Fn(&SymbolInst) -> bool) -> HashMap<u64, usize> {
    let mut list: Vec<(usize, &SymbolInst)> = symbols.into_iter().filter(|s| s.tag == tag && member(s)).enumerate().collect();
    terminal_order::sort(&mut list, |m| m.1.sort_key.as_str(), |m| &m.1.label, |a, b| natural_cmp(&a.1.label, &b.1.label).then(a.0.cmp(&b.0)));
    list.iter().enumerate().map(|(rank, m)| (m.1.id, rank)).collect()
}

/// Whether `data` holds jumpers by number of an older file or clip.
pub fn is_legacy(data: &StripData) -> bool {
    !data.jumpers.is_empty() || !data.jumper_kinds.is_empty()
}

/// Turns the jumpers by number of `strips` into links between their terminals among `symbols` (in
/// schematic order; `member` tells which are terminals, `key` names a terminal as the jumpers do) and
/// empties them. A number becomes a chain
/// of its terminals in strip order with the kind it had; a key several symbols share takes the
/// first in schematic order, a key no terminal has is left out, and a number on one terminal
/// alone stays a jumper begun on it. Every computer opening the file gives the same links.
pub fn upgrade<'a>(symbols: &[&SymbolInst], strips: impl IntoIterator<Item = (&'a String, &'a mut StripData)>, member: impl Fn(&SymbolInst) -> bool, key: impl Fn(&SymbolInst) -> String) {
    for (tag, data) in strips.into_iter().filter(|(_, d)| is_legacy(d)) {
        let jumpers = std::mem::take(&mut data.jumpers);
        let kinds = std::mem::take(&mut data.jumper_kinds);
        let terminals: Vec<&SymbolInst> = symbols.iter().copied().filter(|s| s.tag == *tag && member(s)).collect();
        let rank = ranks(terminals.iter().copied(), tag, |_| true);
        let numbers: BTreeSet<u32> = jumpers.values().copied().filter(|n| *n > 0).collect();
        for n in numbers {
            let kind = kinds.get(&n).copied().unwrap_or_default();
            let mut ids: Vec<u64> = jumpers.iter().filter(|(_, j)| **j == n).filter_map(|(k, _)| terminals.iter().find(|s| key(s) == *k).map(|s| s.id)).collect();
            ids.sort_by_key(|id| (rank.get(id).copied().unwrap_or(usize::MAX), *id));
            ids.dedup();
            match ids.as_slice() {
                [] => {}
                [one] => data.links.push(JumperLink::lone(*one, kind, n)),
                _ => data.links.extend(ids.windows(2).map(|w| JumperLink::new(w[0], w[1], kind))),
            }
        }
    }
}

/// The IDs of the symbols on `pages` (those of `only`, `None` for all).
fn ids_on(pages: &PageList, only: Option<&[u64]>) -> HashSet<u64> {
    pages.iter().filter(|pg| only.is_none_or(|ids| ids.contains(&pg.id))).flat_map(|pg| pg.symbols.iter().map(|s| s.id)).collect()
}

/// Takes the terminals the step from `before` deleted out of the jumpers of their strips in the
/// same step ([`bridge`], plan 2.21 decision B): a terminal in the middle of a chain leaves its
/// neighbours linked. An end gone before stays (the check reports it). `pages`: the pages the step
/// changed, `None` for all. Gives how many links went.
pub fn follow(prj: &mut Project, before: &Project, pages: Option<&[u64]>) -> usize {
    if prj.strips.values().all(|d| d.links.is_empty()) {
        return 0;
    }
    let ends: BTreeSet<u64> = prj.strips.values().flat_map(|d| &d.links).flat_map(|l| [l.a.symbol, l.b.symbol]).collect();
    let was = ids_on(&before.pages, pages);
    let candidates: BTreeSet<u64> = ends.iter().copied().filter(|id| was.contains(id)).collect();
    if candidates.is_empty() {
        return 0;
    }
    let is = ids_on(&prj.pages, pages);
    let mut gone: BTreeSet<u64> = candidates.into_iter().filter(|id| !is.contains(id)).collect();
    if gone.is_empty() {
        return 0;
    }
    // Moved to a page the step does not name, or into an option: still there.
    if pages.is_some() {
        let all = ids_on(&prj.pages, None);
        gone.retain(|id| !all.contains(id));
    }
    let off = switched_off_ids(prj);
    gone.retain(|id| !off.contains(id));
    if gone.is_empty() {
        return 0;
    }
    let symbols = prj.symbol_table();
    let is_terminal = |s: &SymbolInst| terminal_order::member(&symbols, s) == Some(true);
    let mut removed = 0;
    let tags: Vec<String> = prj.strips.iter().filter(|(_, d)| d.links.iter().any(|l| gone.contains(&l.a.symbol) || gone.contains(&l.b.symbol))).map(|(t, _)| t.clone()).collect();
    for tag in tags {
        // The order of the strip before the step, with the terminals that went.
        let rank = ranks(before.pages.iter().flat_map(|p| &p.symbols), &tag, is_terminal);
        let Some(data) = prj.strips.get_mut(&tag) else { continue };
        let n = data.links.len();
        let own: BTreeSet<u64> = gone.iter().copied().filter(|id| data.links.iter().any(|l| l.touches(*id))).collect();
        bridge(&mut data.links, &own, |id| rank.get(&id).copied().unwrap_or(usize::MAX));
        removed += n.saturating_sub(data.links.len());
    }
    removed
}

/// The jumpers of a copy of the terminals `copied` (symbol IDs) of a strip whose symbols are
/// `symbols`: the links between copied terminals, a chain through terminals not copied joined
/// over them ([`bridge`]).
pub fn copied(links: &[JumperLink], copied: &BTreeSet<u64>, symbols: &[&SymbolInst], tag: &str) -> Vec<JumperLink> {
    let mut out = links.to_vec();
    let gone: BTreeSet<u64> = out.iter().flat_map(|l| [l.a.symbol, l.b.symbol]).filter(|id| !copied.contains(id)).collect();
    if !gone.is_empty() {
        let rank = ranks(symbols.iter().copied(), tag, |_| true);
        bridge(&mut out, &gone, |id| rank.get(&id).copied().unwrap_or(usize::MAX));
    }
    out
}

/// The IDs of the symbols of inactive options (on switched-off pages or alone): a link to one
/// stays and is no loose end.
pub fn switched_off_ids(prj: &Project) -> HashSet<u64> {
    prj.switched_off().flat_map(|item| item.symbols()).map(|s| s.id).collect()
}

/// Drops each link that joins the same two ends as a link before it.
pub fn dedup(links: &mut Vec<JumperLink>) {
    let mut seen = HashSet::new();
    links.retain(|l| seen.insert(if l.a <= l.b { (l.a, l.b) } else { (l.b, l.a) }));
}

/// The links `links` with their ends on the new IDs `ids` gives for the old ones; a link with an
/// end it does not map is left out.
pub fn remapped(links: &[JumperLink], ids: impl Fn(u64) -> Option<u64>) -> Vec<JumperLink> {
    links
        .iter()
        .filter_map(|l| {
            let (a, b) = (ids(l.a.symbol)?, ids(l.b.symbol)?);
            Some(JumperLink { a: JumperEnd { symbol: a, ..l.a }, b: JumperEnd { symbol: b, ..l.b }, ..l.clone() })
        })
        .collect()
}

#[cfg(test)]
mod tests;
