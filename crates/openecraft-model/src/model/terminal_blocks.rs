//! Multi-level terminal blocks by ID (roadmap 2.21 PR 2): a terminal on an upper level names
//! the terminal whose block it stands on ([`SymbolInst::block`]). Older files gave a level by
//! the designation in the strip (`StripData::levels`: on the block of the terminal before) or
//! on the symbol (on the block of its own designation); [`upgrade`] turns both into blocks.

use crate::model::{natural_cmp, terminal_order, Project, StripData, SymbolInst};
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap};

/// The level and block [`upgrade`] gave a terminal, by symbol ID.
pub type Blocks = BTreeMap<u64, (Option<u8>, u64)>;

/// Whether `prj` has levels [`upgrade`] turns into blocks: levels by designation of a strip, or a
/// symbol on an upper level without a block.
pub fn pending(prj: &Project) -> bool {
    prj.strips.values().any(|d| !d.levels.is_empty()) || prj.pages.iter().flat_map(|p| &p.symbols).any(unblocked)
}

/// A symbol on an upper level that names no block: from a file of the builds before blocks.
fn unblocked(s: &SymbolInst) -> bool {
    s.own_level().is_some() && s.block == 0 && !s.tag.is_empty()
}

/// The terminal whose block terminal `s` stands on: a symbol of the same strip with the ID
/// of its [`SymbolInst::block`], also one that is on no page yet.
pub fn base<'a>(prj: &'a Project, s: &SymbolInst) -> Option<&'a SymbolInst> {
    if s.block == 0 || s.block == s.id {
        return None;
    }
    let unplaced = || prj.unplaced_functions().find(|b| b.id == s.block);
    crate::properties::find_symbol(prj, s.block).map(|(_, b)| b).or_else(unplaced).filter(|b| b.tag == s.tag)
}

/// The key of terminal `s` ([`Project::terminal_key`]) when the terminal its block names has
/// designation `base` (`None`: there is none in its strip).
pub fn key(s: &SymbolInst, base: Option<&str>) -> String {
    if s.block != 0 && s.own_level().is_some() && base.is_some_and(|b| b != s.label) {
        return s.label.clone();
    }
    s.terminal_key()
}

/// The keys of many terminals of one project, each as [`Project::terminal_key`] gives it: the symbols are gone through once,
/// for the first terminal on the block of another, not for each.
pub struct Keys<'a> {
    prj: &'a Project,
    /// The first symbol with each ID, as [`base`] finds it.
    by_id: OnceCell<HashMap<u64, &'a SymbolInst>>,
}

impl<'a> Keys<'a> {
    pub fn new(prj: &'a Project) -> Keys<'a> {
        Keys { prj, by_id: OnceCell::new() }
    }

    /// The key of terminal `s` of the project.
    pub fn key(&self, s: &SymbolInst) -> String {
        // A piece has the key of its terminal.
        let terminal = if s.is_piece() { self.symbols().get(&s.function).copied().filter(|f| !f.is_placement() && f.tag == s.tag) } else { None };
        let s = terminal.unwrap_or(s);
        let on_block = s.block != 0 && s.block != s.id && s.own_level().is_some();
        let bottom = if on_block { self.symbols().get(&s.block).filter(|b| b.tag == s.tag) } else { None };
        key(s, bottom.map(|b| b.label.as_str()))
    }

    fn symbols(&self) -> &HashMap<u64, &'a SymbolInst> {
        self.by_id.get_or_init(|| {
            crate::properties::walked();
            let mut by_id = HashMap::new();
            for s in self.prj.pages.iter().flat_map(|pg| pg.symbols.iter()).chain(self.prj.unplaced_functions()) {
                by_id.entry(s.id).or_insert(s);
            }
            by_id
        })
    }
}

/// Turns the levels by designation of `strips` and the levels on symbols without a block into
/// levels and blocks on the terminals among `symbols` (whether its page is analysed, the symbol;
/// in schematic order; `member` tells a terminal), and empties the levels of the strips. The
/// blocks are those the strip showed: in strip order a terminal on an upper level joins the
/// block before it, one with a level on its symbol only the block of its designation; one that
/// joins none starts a block of its own. A terminal with a block keeps it. A jumper of a terminal
/// that comes to be called `designation@level` goes with it. Returns what was given, by symbol ID.
pub fn upgrade<'a>(symbols: &mut [(bool, &mut SymbolInst)], strips: impl IntoIterator<Item = (&'a String, &'a mut StripData)>, member: impl Fn(&SymbolInst) -> Option<bool>) -> Blocks {
    let mut rows: BTreeMap<String, &mut StripData> = strips.into_iter().map(|(t, d)| (t.clone(), d)).collect();
    let mut tags: Vec<String> = rows.iter().filter(|(_, d)| !d.levels.is_empty()).map(|(t, _)| t.clone()).collect();
    tags.extend(symbols.iter().filter(|(_, s)| unblocked(s) && member(s) == Some(true)).map(|(_, s)| s.tag.clone()));
    tags.sort();
    tags.dedup();
    let mut given = Blocks::new();
    for tag in tags {
        let mut data = rows.remove(&tag);
        let levels = data.as_mut().map(|d| std::mem::take(&mut d.levels)).unwrap_or_default();
        let level_of = |s: &SymbolInst| s.own_level().or_else(|| levels.get(&s.label).copied()).unwrap_or(1).max(1);
        // Index in schematic order, designation and level of each terminal on an analysed page.
        let mut list: Vec<(usize, String, u8)> =
            symbols.iter().enumerate().filter(|(_, (a, s))| *a && s.tag == tag && member(s) == Some(true)).map(|(i, (_, s))| (i, s.label.clone(), level_of(s))).collect();
        terminal_order::sort(&mut list, |m| symbols[m.0].1.sort_key.clone(), |m| &m.1, |a, b| natural_cmp(&a.1, &b.1).then(a.2.cmp(&b.2)).then(a.0.cmp(&b.0)));
        // The base of the last block and its designation.
        let mut last: Option<(u64, String)> = None;
        // Level and block by designation and level of its own, for the symbols of other pages.
        let mut by_key: BTreeMap<(String, Option<u8>), (Option<u8>, u64)> = BTreeMap::new();
        for (i, label, lv) in list {
            let s = &mut *symbols[i].1;
            if s.block != 0 {
                continue;
            }
            let on_symbol = s.own_level().is_some();
            let joins = last.as_ref().filter(|(_, l)| lv > 1 && (!on_symbol || *l == label));
            let block = match joins {
                Some((b, _)) => *b,
                None => {
                    last = Some((s.id, label.clone()));
                    0
                }
            };
            if !on_symbol && lv > 1 && block == 0 {
                if let Some(d) = data.as_mut() {
                    if let Some(j) = d.jumpers.remove(&label) {
                        d.jumpers.insert(format!("{label}@{lv}"), j);
                    }
                }
            }
            let key = (label, s.own_level());
            let now = ((lv > 1).then_some(lv), block);
            if now != (s.level, s.block) {
                (s.level, s.block) = now;
                given.insert(s.id, now);
            }
            by_key.entry(key).or_insert(now);
        }
        for (_, s) in symbols.iter_mut().filter(|(a, s)| !*a && s.tag == tag && s.block == 0 && member(s) == Some(true)) {
            if let Some(&now) = by_key.get(&(s.label.clone(), s.own_level())).filter(|n| **n != (s.level, s.block)) {
                (s.level, s.block) = now;
                given.insert(s.id, now);
            }
        }
    }
    given
}

/// Gives the symbols of a copy of the pages (a revision) the levels and blocks
/// `blocks` gave their symbols; whether one changed.
pub fn follow(symbols: &mut [SymbolInst], blocks: &Blocks) -> bool {
    let mut changed = false;
    for s in symbols {
        if let Some(&(level, block)) = blocks.get(&s.id).filter(|b| **b != (s.level, s.block)) {
            (s.level, s.block) = (level, block);
            changed = true;
        }
    }
    changed
}

/// Whether one of `symbols` has a level or block `blocks` would change.
pub fn follows(symbols: &[SymbolInst], blocks: &Blocks) -> bool {
    symbols.iter().any(|s| blocks.get(&s.id).is_some_and(|b| *b != (s.level, s.block)))
}

/// Points the blocks of the copied `symbols` (`new`: the new ID of each old one) to the copies of
/// their bases; one whose base was not copied with it stands alone.
pub fn remap<'a>(symbols: impl IntoIterator<Item = &'a mut SymbolInst>, new: impl Fn(u64) -> Option<u64>) {
    for s in symbols.into_iter().filter(|s| s.block != 0) {
        s.block = new(s.block).unwrap_or(0);
    }
}

#[cfg(test)]
mod tests;
