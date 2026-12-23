//! The order of the terminals of a strip and the pins of a plug (roadmap 2.21 PR 1,
//! `docs/roadmap/plans/2-21-compound-devices.md`): a key of [`sort_key`] on each symbol
//! ([`SymbolInst::sort_key`]), so that a move changes the keys of the moved symbols alone and a
//! renumbering none. A symbol without a key ranks by its designation among the keyed ones, as
//! [`manual_rank`] ranks a designation an order does not list. Older files and clips held the
//! order as designations (`StripData::order`, `PlugData::order`): [`upgrade`] turns them into
//! keys.

use crate::model::plugs::PlugData;
use crate::model::{manual_rank, natural_cmp, sort_manually, Project, StripData, SymbolInst};
use crate::sort_key;
use crate::symbols::Func;
use crate::symlib::Symbols;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

/// Sorts `items` in the order of their keys: a keyed one by its key, one without by its
/// designation among the keyed ones ([`manual_rank`] of the designations in key order), then
/// by `then`.
pub fn sort<T, K: AsRef<str>>(items: &mut Vec<T>, key: impl Fn(&T) -> K, label: impl Fn(&T) -> &str, then: impl Fn(&T, &T) -> Ordering) {
    let keys: Vec<K> = items.iter().map(&key).collect();
    let mut keyed: Vec<usize> = (0..items.len()).filter(|&i| !keys[i].as_ref().is_empty()).collect();
    keyed.sort_by(|&a, &b| keys[a].as_ref().cmp(keys[b].as_ref()).then_with(|| then(&items[a], &items[b])));
    let order: Vec<String> = keyed.iter().map(|&i| label(&items[i]).to_string()).collect();
    let mut rank: Vec<usize> = items.iter().zip(&keys).map(|(t, k)| if k.as_ref().is_empty() { manual_rank(&order, label(t)) } else { 0 }).collect();
    for (p, &i) in keyed.iter().enumerate() {
        rank[i] = 2 * p + 1;
    }
    let mut ranked: Vec<(usize, T)> = rank.into_iter().zip(items.drain(..)).collect();
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| then(&a.1, &b.1)));
    items.extend(ranked.into_iter().map(|(_, t)| t));
}

/// The keys of a list in its new order, where `keys` are the keys its items have (in that
/// order) and `moved` the items that were moved: one that was not moved keeps its key, a moved
/// one, and one without a key, gets a key between its neighbours, so that a move changes the
/// keys of the moved items (and pins those without one). A list whose kept keys are foreign or
/// out of order is keyed anew.
pub fn keys_after_move(keys: &[String], moved: &[bool]) -> Vec<String> {
    let kept = |i: usize| !moved[i] && !keys[i].is_empty();
    let fixed: Vec<usize> = (0..keys.len()).filter(|&i| kept(i)).collect();
    if !fixed.iter().all(|&i| sort_key::valid(&keys[i])) || !fixed.windows(2).all(|w| keys[w[0]] < keys[w[1]]) {
        return sort_key::spread(keys.len());
    }
    let mut out = keys.to_vec();
    let mut last = String::new();
    for (i, key) in out.iter_mut().enumerate() {
        if !kept(i) {
            let next = (i + 1..keys.len()).find(|&j| kept(j)).map_or(String::new(), |j| keys[j].clone());
            *key = sort_key::between(&last, &next);
        }
        last = key.clone();
    }
    out
}

/// Whether a placed symbol is a terminal (`Some(true)`) or a plug pin (`Some(false)`) by the
/// symbols of `table`.
pub fn member(table: &Symbols, s: &SymbolInst) -> Option<bool> {
    kind_of(s, &*table.get(&s.sym)?)
}

/// Whether a placed symbol of definition `def` is a terminal or a plug pin ([`member`]).
pub fn kind_of(s: &SymbolInst, def: &crate::symbols::SymbolDef) -> Option<bool> {
    match s.func(def) {
        Func::Terminal => Some(true),
        Func::Plug(_) => Some(false),
        _ => None,
    }
}

/// An order by designations of a strip (`terminals`) or plug, with the levels of the
/// designations of a strip.
struct Legacy {
    tag: String,
    terminals: bool,
    order: Vec<String>,
    levels: BTreeMap<String, u8>,
}

/// Turns the orders by designation of `strips` and `plugs` into keys on their terminals and
/// pins among `symbols` (in schematic order; `member` tells which a symbol is) and empties them. Each strip or plug is keyed in
/// the order it was shown in: by the rank of the designation in the order, then designation,
/// level and schematic order, so that every computer opening the file gives the same keys.
/// Returns the keys given, by symbol ID.
pub fn upgrade<'a>(symbols: &mut [&mut SymbolInst], strips: impl IntoIterator<Item = (&'a String, &'a mut StripData)>, plugs: impl IntoIterator<Item = (&'a String, &'a mut PlugData)>, member: impl Fn(&SymbolInst) -> Option<bool>) -> BTreeMap<u64, String> {
    let mut legacy = Vec::new();
    for (tag, data) in strips.into_iter().filter(|(_, d)| !d.order.is_empty()) {
        legacy.push(Legacy { tag: tag.clone(), terminals: true, order: std::mem::take(&mut data.order), levels: data.levels.clone() });
    }
    for (tag, data) in plugs.into_iter().filter(|(_, d)| !d.order.is_empty()) {
        legacy.push(Legacy { tag: tag.clone(), terminals: false, order: std::mem::take(&mut data.order), levels: BTreeMap::new() });
    }
    let mut keys = BTreeMap::new();
    for l in &legacy {
        // Index in schematic order, designation and level of each member.
        let mut members: Vec<(usize, String, u8)> = symbols
            .iter()
            .enumerate()
            .filter(|(_, s)| s.tag == l.tag && member(s) == Some(l.terminals))
            .map(|(i, s)| (i, s.label.clone(), if l.terminals { s.own_level().or_else(|| l.levels.get(&s.label).copied()).unwrap_or(1).max(1) } else { 0 }))
            .collect();
        sort_manually(&mut members, &l.order, |m| &m.1, |a, b| natural_cmp(&a.1, &b.1).then(a.2.cmp(&b.2)).then(a.0.cmp(&b.0)));
        for (m, key) in members.iter().zip(sort_key::spread(members.len())) {
            symbols[m.0].sort_key = key.clone();
            keys.insert(symbols[m.0].id, key);
        }
    }
    keys
}

/// Puts the pasted terminals and pins `pasted` (symbol IDs) of the strip or plug `tag` after those
/// it had, each in its order, when one of them came with a key (else they take their places by
/// designation, as without an order). Those it had keep their places. Terminals and pins on the
/// analysed pages, ordered as `strips::terminals` and `plugs::pins` order them.
pub fn order_pasted(prj: &mut Project, tag: &str, pasted: &BTreeSet<u64>) {
    let table = prj.symbol_table();
    for terminals in [true, false] {
        // Page, symbol, designation, level and whether it was pasted.
        let mut members: Vec<(usize, usize, String, u8, bool)> = Vec::new();
        for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
            for (si, s) in pg.symbols.iter().enumerate().filter(|(_, s)| s.tag == tag && member(&table, s) == Some(terminals)) {
                let level = if terminals { s.own_level().unwrap_or(1) } else { 0 };
                members.push((pi, si, s.label.clone(), level, pasted.contains(&s.id)));
            }
        }
        let key = |m: &(usize, usize, String, u8, bool)| prj.pages[m.0].symbols[m.1].sort_key.clone();
        if members.iter().filter(|m| m.4).all(|m| key(m).is_empty()) {
            continue;
        }
        let (mut new, mut old): (Vec<_>, Vec<_>) = members.into_iter().partition(|m| m.4);
        for list in [&mut old, &mut new] {
            sort(list, key, |m| &m.2, |a, b| natural_cmp(&a.2, &b.2).then(a.3.cmp(&b.3)).then((a.0, a.1).cmp(&(b.0, b.1))));
        }
        let moved: Vec<bool> = old.iter().chain(&new).map(|m| m.4).collect();
        let keys: Vec<String> = old.iter().chain(&new).map(key).collect();
        let order: Vec<(usize, usize)> = old.iter().chain(&new).map(|m| (m.0, m.1)).collect();
        for ((p, s), k) in order.into_iter().zip(keys_after_move(&keys, &moved)) {
            prj.pages[p].symbols[s].sort_key = k;
        }
    }
}

/// Gives the symbols of a copy of the pages (a revision) the keys `keys` gave
/// their symbols; whether one changed.
pub fn follow(symbols: &mut [SymbolInst], keys: &BTreeMap<u64, String>) -> bool {
    let mut changed = false;
    for s in symbols {
        if let Some(k) = keys.get(&s.id).filter(|k| **k != s.sort_key) {
            s.sort_key = k.clone();
            changed = true;
        }
    }
    changed
}

/// Whether one of `symbols` has a key `keys` would change.
pub fn follows(symbols: &[SymbolInst], keys: &BTreeMap<u64, String>) -> bool {
    symbols.iter().any(|s| keys.get(&s.id).is_some_and(|k| *k != s.sort_key))
}

#[cfg(test)]
mod tests;
