//! Terminal strips: terminal order, renumbering, jumpers (plug-in, saddle and wire
//! jumpers), multi-level terminals, spare terminals, the part of every terminal and
//! the layout of the strip on the rail.

use openecraft_i18n::{tr, tr_const, tr_fmt};
use crate::model::*;
use crate::netlist::{PinRef, pin_designation, Netlist};
use crate::parts::FnKind;
use crate::symbols::Func;

pub mod area_parts;
pub mod areas;
pub mod distributed;
pub mod own_parts;

/// A terminal of a strip as placed in the schematic.
#[derive(Clone, Debug, PartialEq)]
pub struct Terminal {
    pub page: usize,
    pub sym: usize,
    pub id: u64,
    pub label: String,
    /// Level of a multi-level block (1 = bottom).
    pub level: u8,
    /// What jumpers and references call it ([`Project::terminal_key`]): `label`, or
    /// `label@level` for a terminal on an upper level of a block of its own designation.
    pub key: String,
}

pub(crate) fn is_terminal(prj: &Project, s: &SymbolInst) -> bool {
    prj.symbol(&s.sym).map(|d| s.func(&d)) == Some(Func::Terminal)
}

/// [`Terminal::page`] of a terminal the project keeps unplaced ([`Project::unplaced_functions`]).
pub const OFF_PAGE: usize = usize::MAX;

/// The symbol of a terminal of [`all_terminals`].
pub fn symbol_of<'a>(prj: &'a Project, t: &Terminal) -> &'a SymbolInst {
    if t.page == OFF_PAGE {
        return prj.unplaced_function_at(t.sym).expect("a terminal of this project");
    }
    &prj.pages[t.page].symbols[t.sym]
}

fn symbol_of_mut<'a>(prj: &'a mut Project, t: &Terminal) -> &'a mut SymbolInst {
    if t.page == OFF_PAGE {
        return prj.unplaced_function_mut(t.id).expect("a terminal of this project");
    }
    &mut prj.pages[t.page].symbols[t.sym]
}

/// The terminals of `strip` that are on no page yet ([`Terminal::page`] is [`OFF_PAGE`]), in strip order.
pub fn unplaced_terminals(prj: &Project, strip: &str) -> Vec<Terminal> {
    if let Some(list) = kept_strip(prj, strip, |k| k.unplaced.clone()) {
        return list;
    }
    unplaced_where(prj, |tag| tag == strip).remove(strip).unwrap_or_default()
}

/// [`unplaced_terminals`] of the strips `want` takes, by strip: the pages are gone through once at most, for the
/// bottom terminals of their blocks.
fn unplaced_where(prj: &Project, want: impl Fn(&str) -> bool) -> std::collections::HashMap<String, Vec<Terminal>> {
    let mut out: std::collections::HashMap<String, Vec<Terminal>> = std::collections::HashMap::new();
    let list: Vec<(usize, &SymbolInst)> = prj.unplaced_functions().enumerate().filter(|(_, s)| want(s.tag.as_str()) && is_terminal(prj, s)).collect();
    let on: std::collections::HashSet<u64> = list.iter().filter(|(_, s)| s.block != 0 && s.block != s.id).map(|(_, s)| s.block).collect();
    let mut bases: std::collections::HashMap<u64, &SymbolInst> = prj.unplaced_functions().filter(|s| on.contains(&s.id)).map(|s| (s.id, s)).collect();
    if bases.len() < on.len() {
        bases.extend(prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| on.contains(&s.id)).map(|s| (s.id, s)));
    }
    for (sym, s) in list {
        let base = bases.get(&s.block).filter(|b| b.id != s.id && b.tag == s.tag).map(|b| b.label.as_str());
        let t = Terminal { page: OFF_PAGE, sym, id: s.id, label: s.label.clone(), level: s.own_level().unwrap_or(1), key: crate::model::terminal_blocks::key(s, base) };
        out.entry(s.tag.clone()).or_default().push(t);
    }
    out.values_mut().for_each(|v| sort_terminals(prj, v));
    out
}

/// [`terminals`] and [`unplaced_terminals`] together in strip order.
pub fn all_terminals(prj: &Project, strip: &str) -> Vec<Terminal> {
    let mut out = terminals(prj, strip);
    let unplaced = unplaced_terminals(prj, strip);
    if !unplaced.is_empty() {
        out.extend(unplaced);
        sort_terminals(prj, &mut out);
    }
    out
}

/// The most spare terminals a strip can have.
pub const MAX_SPARES: u32 = 1000;

/// Adds a spare terminal (not in the schematic) at the end of `strip` and returns its
/// designation; the navigator places it into a page like the others.
pub fn add_spare(prj: &mut Project, strip: &str) -> Result<String, String> {
    if !strip_tags(prj).iter().any(|t| t == strip) {
        return Err(tr_fmt!("No terminal strip {}", strip));
    }
    let data = prj.strips.entry(strip.to_string()).or_default();
    if data.spares >= MAX_SPARES {
        return Err(tr_fmt!("Strip {} already has {} spare terminals", strip, MAX_SPARES));
    }
    data.spares += 1;
    let last = strip_layout(prj, strip).into_iter().rev().find_map(|e| match e.kind {
        ElementKind::Spare(label) => Some(label),
        _ => None,
    });
    Ok(last.unwrap_or_default())
}

/// Tags of all terminal strips.
pub fn strip_tags(prj: &Project) -> Vec<String> {
    let mut v: Vec<String> =
        prj.pages.iter().flat_map(|p| p.symbols.iter()).filter(|s| is_terminal(prj, s) && !s.tag.is_empty()).map(|s| s.tag.clone()).collect();
    v.extend(prj.strips.keys().cloned());
    v.sort_by(|a, b| natural_cmp(a, b));
    v.dedup();
    v
}

/// How many designations of terminals and spare terminals each strip of the project ([`strip_tags`]) has to be marked with:
/// the elements of its [`strip_layout`] that are terminals, counted without looking up their parts.
pub fn marked_terminals(prj: &Project) -> std::collections::HashMap<String, usize> {
    let table = prj.symbol_table();
    let terminal = |s: &&SymbolInst| !s.tag.is_empty() && table.get(&s.sym).is_some_and(|d| s.func(&d) == Func::Terminal);
    let mut out: std::collections::HashMap<String, usize> = prj.strips.keys().map(|tag| (tag.clone(), 0)).collect();
    for s in prj.pages.iter().flat_map(|p| &p.symbols).filter(terminal) {
        if !out.contains_key(s.tag.as_str()) {
            out.insert(s.tag.clone(), 0);
        }
    }
    let mut lists = terminals_where(prj, |tag| out.contains_key(tag));
    for (strip, off) in unplaced_where(prj, |tag| out.contains_key(tag)) {
        let list = lists.entry(strip).or_default();
        list.extend(off);
        sort_terminals(prj, list);
    }
    for (strip, count) in &mut out {
        let list = lists.get(strip).map_or(&[][..], Vec::as_slice);
        let on: Vec<Option<u64>> = (0..list.len()).map(|i| base_of(prj, list, i)).collect();
        // As in `terminal_elements`: the bottom terminals, then those on a block that is not there.
        let mut bases = std::collections::HashSet::new();
        for (t, _) in list.iter().zip(&on).filter(|(_, b)| b.is_none()) {
            bases.insert(t.id);
            *count += usize::from(!(if t.level > 1 { &t.label } else { &t.key }).is_empty());
        }
        for (t, b) in list.iter().zip(&on) {
            if b.is_some_and(|b| !bases.contains(&b)) {
                bases.insert(t.id);
                *count += usize::from(!t.label.is_empty());
            }
        }
        *count += prj.strips.get(strip).map_or(0, |d| d.spares as usize);
    }
    out
}

/// The terminal a symbol is, on any page; none for another symbol.
pub fn terminal_at(prj: &Project, page: usize, sym: usize) -> Option<Terminal> {
    let s = prj.pages.get(page)?.symbols.get(sym).filter(|s| is_terminal(prj, s))?;
    Some(Terminal { page, sym, id: s.id, label: s.label.clone(), level: s.own_level().unwrap_or(1), key: prj.terminal_key(s) })
}

/// Terminals of a strip on the analysed pages in strip order: by the keys of their symbols
/// ([`SymbolInst::sort_key`]), a terminal without one placed by designation among the keyed
/// ones ([`terminal_order::sort`]), then schematic order.
pub fn terminals(prj: &Project, strip: &str) -> Vec<Terminal> {
    if let Some(list) = kept_strip(prj, strip, |k| k.terminals.clone()) {
        return list;
    }
    terminals_where(prj, |tag| tag == strip).remove(strip).unwrap_or_default()
}

/// What the pages say of one strip: whether it is one ([`is_strip`]) and its [`terminals`].
struct KeptStrip {
    /// What [`areas::part_of`] gives its terminals, by their ids; empty without areas with a part.
    area_parts: std::collections::HashMap<u64, String>,
    is_strip: bool,
    terminals: Vec<Terminal>,
    /// Its [`unplaced_terminals`].
    unplaced: Vec<Terminal>,
}

/// Some strips of one project by tag.
struct StripsOf {
    project: *const Project,
    strips: std::collections::HashMap<String, KeptStrip>,
}

thread_local! {
    static KEPT_STRIPS: std::cell::RefCell<Option<StripsOf>> = const { std::cell::RefCell::new(None) };
    static WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How often this thread went through all pages for the terminals of strips, for tests that count the work of a report.
pub fn walks() -> usize {
    WALKS.get()
}

/// Keeps strips while it lives ([`keep_strips`]); it borrows the project, which cannot change meanwhile.
#[must_use]
pub struct KeptStrips<'a> {
    before: Option<StripsOf>,
    _project: std::marker::PhantomData<&'a Project>,
}

impl Drop for KeptStrips<'_> {
    fn drop(&mut self) {
        let before = self.before.take();
        KEPT_STRIPS.with(|k| *k.borrow_mut() = before);
    }
}

/// What `read` gives of a strip kept for this project ([`keep_strips`]); none when it is not kept.
fn kept_strip<T>(prj: &Project, tag: &str, read: impl FnOnce(&KeptStrip) -> T) -> Option<T> {
    KEPT_STRIPS.with(|k| {
        let kept = k.borrow();
        kept.as_ref().filter(|k| std::ptr::eq(k.project, prj)).and_then(|k| k.strips.get(tag)).map(read)
    })
}

/// For a calculation on the strips `tags` of `prj`: until the result is dropped, [`is_strip`], [`terminals`] and what
/// builds on them find these (on this thread) without going through all pages for each.
pub fn keep_strips<'a>(prj: &'a Project, tags: &std::collections::BTreeSet<&str>) -> KeptStrips<'a> {
    WALKS.set(WALKS.get() + 1);
    let table = prj.symbol_table();
    let mut funcs: std::collections::HashMap<&str, (bool, bool)> = std::collections::HashMap::new();
    for s in prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| tags.contains(s.tag.as_str())) {
        let Some(d) = table.get(&s.sym) else { continue };
        let func = s.func(&d);
        let (main, terminal) = funcs.entry(s.tag.as_str()).or_default();
        *main |= matches!(func, Func::Main { .. }) && s.box_role == DeviceBoxRole::Device;
        *terminal |= matches!(func, Func::Terminal);
    }
    let mut lists = terminals_where(prj, |tag| tags.contains(tag));
    let mut off = unplaced_where(prj, |tag| tags.contains(tag));
    let mut strips = std::collections::HashMap::new();
    for tag in tags.iter().copied() {
        let (main, terminal) = funcs.get(tag).copied().unwrap_or_default();
        strips.insert(tag.to_string(), KeptStrip { is_strip: !main && (terminal || has_spares(prj, tag)), terminals: lists.remove(tag).unwrap_or_default(), unplaced: off.remove(tag).unwrap_or_default(), area_parts: Default::default() });
    }
    let with_area: std::collections::BTreeSet<&str> = areas::with_parts(prj).map(String::as_str).filter(|t| tags.contains(t)).collect();
    for tag in with_area {
        let kept = strips.get_mut(tag).expect("a tag of the list");
        let mut all = [kept.terminals.as_slice(), &kept.unplaced].concat();
        sort_terminals(prj, &mut all);
        kept.area_parts = areas::covered(prj, tag, &all).into_iter().map(|(id, c)| (id, c.part)).collect();
    }
    let kept = StripsOf { project: prj, strips };
    KeptStrips { before: KEPT_STRIPS.with(|k| k.borrow_mut().replace(kept)), _project: std::marker::PhantomData }
}

/// The terminals of the strips `want` takes, by strip, each as [`terminals`] gives them: one walk
/// of the pages for all of them.
fn terminals_where(prj: &Project, want: impl Fn(&str) -> bool) -> std::collections::HashMap<String, Vec<Terminal>> {
    WALKS.set(WALKS.get() + 1);
    // The symbols of the strips by ID on any page, for the bases of the blocks: the key of a
    // terminal ([`Project::terminal_key`]) without a search of every page for each.
    let mut ids: std::collections::HashMap<(u64, &str), &SymbolInst> = std::collections::HashMap::new();
    let mut found: Vec<(usize, usize, &SymbolInst)> = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        let analysed = prj.analysed(pg);
        for (si, s) in pg.symbols.iter().enumerate().filter(|(_, s)| want(s.tag.as_str())) {
            ids.entry((s.id, s.tag.as_str())).or_insert(s);
            if analysed && is_terminal(prj, s) {
                found.push((pi, si, s));
            }
        }
    }
    for s in prj.unplaced_functions().filter(|s| want(s.tag.as_str())) {
        ids.entry((s.id, s.tag.as_str())).or_insert(s);
    }
    let mut out: std::collections::HashMap<String, Vec<Terminal>> = std::collections::HashMap::new();
    for (page, sym, s) in found {
        let base = ids.get(&(s.block, s.tag.as_str())).filter(|_| s.block != s.id).map(|b| b.label.as_str());
        let t = Terminal { page, sym, id: s.id, label: s.label.clone(), level: s.own_level().unwrap_or(1), key: crate::model::terminal_blocks::key(s, base) };
        out.entry(s.tag.clone()).or_default().push(t);
    }
    for v in out.values_mut() {
        sort_terminals(prj, v);
    }
    out
}

/// Sorts terminals in strip order ([`terminals`]).
fn sort_terminals(prj: &Project, v: &mut Vec<Terminal>) {
    terminal_order::sort(v, |t| symbol_of(prj, t).sort_key.as_str(), |t| &t.label, |a, b| natural_cmp(&a.label, &b.label).then(a.level.cmp(&b.level)).then((a.page, a.sym).cmp(&(b.page, b.sym))));
}

/// Gives the symbols `order` (in their new order) the keys after a move of the `moved` ones
/// ([`terminal_order::keys_after_move`]): a keyed symbol that did not move keeps its key.
pub(crate) fn store_order(prj: &mut Project, order: &[(usize, usize)], moved: &[bool]) {
    let keys: Vec<String> = order.iter().map(|&(p, s)| prj.pages[p].symbols[s].sort_key.clone()).collect();
    for (&(p, s), key) in order.iter().zip(terminal_order::keys_after_move(&keys, moved)) {
        prj.pages[p].symbols[s].sort_key = key;
    }
}

/// [`store_order`] for a list of [`all_terminals`] in its new order.
pub(crate) fn store_order_of_all(prj: &mut Project, order: &[Terminal], moved: &[bool]) {
    let keys: Vec<String> = order.iter().map(|t| symbol_of(prj, t).sort_key.clone()).collect();
    for (t, key) in order.iter().zip(terminal_order::keys_after_move(&keys, moved)) {
        symbol_of_mut(prj, t).sort_key = key;
    }
}

/// Puts the terminals of `strip` with the designations `order` in that order, as `set_strip`
/// does: they get keys, the others none, so that those take their places by designation among
/// them; an empty order sorts the strip by designation.
pub fn set_order(prj: &mut Project, strip: &str, order: &[String]) {
    let list = terminals(prj, strip);
    let mut listed: Vec<&Terminal> = list.iter().filter(|t| order.contains(&t.label)).collect();
    listed.sort_by_key(|t| order.iter().position(|o| *o == t.label));
    let keys = openecraft_model::sort_key::spread(listed.len());
    for t in &list {
        let key = listed.iter().position(|l| (l.page, l.sym) == (t.page, t.sym)).map(|i| keys[i].clone()).unwrap_or_default();
        prj.pages[t.page].symbols[t.sym].sort_key = key;
    }
}

/// The designations of a strip in the units that move together, in strip order: the
/// blocks on the rail with all their levels. `list`: its [`terminals`].
pub fn order_blocks(prj: &Project, strip: &str, list: &[Terminal]) -> Vec<Vec<String>> {
    let mut blocks: Vec<Vec<String>> = Vec::new();
    for e in terminal_elements(prj, strip).iter().filter(|e| matches!(e.kind, ElementKind::Terminal(_))) {
        let keys = e.designations();
        let mut labels: Vec<String> = list.iter().filter(|t| keys.contains(&t.key.as_str())).map(|t| t.label.clone()).collect();
        if e.bottom_free {
            labels.insert(0, e.kind.title());
        }
        labels.retain(|l| !blocks.iter().flatten().any(|b| b == l));
        labels.dedup();
        if !labels.is_empty() {
            blocks.push(labels);
        }
    }
    blocks
}

/// Moves terminal `terminal` (a designation, or the key of a terminal on a level set on
/// its symbol: `3@2`) before terminal `before`, or to the end of the strip (`None`), and
/// stores the order. A terminal is found by its key or designation as written, else by
/// the one without blanks around it. A terminal moves with its whole block; before a
/// terminal of its own block it stays. Nothing is
/// renumbered, and only the keys of the moved symbols change (and those of terminals without a
/// key, which keep their places).
pub fn move_before(prj: &mut Project, strip: &str, terminal: &str, before: Option<&str>) -> Result<(), String> {
    let list = terminals(prj, strip);
    let designation = |key: &str| {
        let exact = list.iter().find(|t| t.key == key).or_else(|| list.iter().find(|t| t.label == key));
        let trimmed = || list.iter().find(|t| t.key.trim() == key.trim()).or_else(|| list.iter().find(|t| t.label.trim() == key.trim()));
        exact.or_else(trimmed).map(|t| t.label.clone()).ok_or_else(|| tr_fmt!("No terminal {} on strip {}", key, strip))
    };
    let label = designation(terminal)?;
    let before = before.map(designation).transpose()?;
    let mut blocks = order_blocks(prj, strip, &list);
    let Some(i) = blocks.iter().position(|b| b.contains(&label)) else { return Ok(()) };
    let at = before.and_then(|b| blocks.iter().position(|x| x.contains(&b)));
    let moving = blocks[i].clone();
    if move_in_list(&mut blocks, i, at) {
        let block_of = |t: &Terminal| blocks.iter().position(|b| b.contains(&t.label)).unwrap_or(blocks.len());
        let mut order: Vec<&Terminal> = list.iter().collect();
        order.sort_by_key(|t| block_of(t));
        let moved: Vec<bool> = order.iter().map(|t| moving.contains(&t.label)).collect();
        store_order(prj, &order.iter().map(|t| (t.page, t.sym)).collect::<Vec<_>>(), &moved);
    }
    Ok(())
}

/// Where the up and down buttons move terminal `index` (in strip order): its designation
/// and the terminal to put it before (`None`: the end), one block up or down; `None` when
/// it cannot move that way.
pub fn step(prj: &Project, strip: &str, index: usize, up: bool) -> Option<(String, Option<String>)> {
    let list = terminals(prj, strip);
    let label = list.get(index)?.label.clone();
    let blocks = order_blocks(prj, strip, &list);
    let i = blocks.iter().position(|b| b.contains(&label))?;
    let (_, before) = list_step(&(0..blocks.len()).collect::<Vec<_>>(), i, up)?;
    Some((label, before.map(|k| blocks[k][0].clone())))
}

/// Levels of multi-level terminals: 1 (bottom) to 9.
pub const MAX_LEVEL: u8 = MAX_TERMINAL_LEVEL;

/// Designation and level of a key typed by hand (`3`, `3@2`), as every front end reads
/// it ([`parse_terminal_key`]).
pub fn parse_key(text: &str) -> (&str, Option<u8>) {
    parse_terminal_key(text)
}

/// The key of a terminal symbol with designation `label` and level `level` of its own.
pub fn key_of(label: &str, level: Option<u8>) -> String {
    SymbolInst { label: label.to_string(), level, ..Default::default() }.terminal_key()
}

/// The jumper numbers follow the strip order by themselves ([`chains`]): nothing to renumber, so
/// it changes nothing and returns 0. Kept for scripts written before (roadmap 2.21 PR 4).
pub fn renumber_jumpers(_prj: &mut Project, _strip: &str) -> usize {
    0
}

/// Numbers the terminals 1, 2, 3 … in strip order; terminals with a non-numeric
/// designation (e.g. PE) keep it. Jumpers stay on their terminals; the order is on the keys of the symbols,
/// which stay (a terminal without a key in a strip with keys gets one, so that its new
/// designation does not move it). The terminals on no page yet are numbered with the others.
/// Returns the number of changed designations.
pub fn renumber(prj: &mut Project, strip: &str) -> usize {
    let list = all_terminals(prj, strip);
    let keyed = |t: &Terminal| !symbol_of(prj, t).sort_key.is_empty();
    if list.iter().any(keyed) && !list.iter().all(keyed) {
        store_order_of_all(prj, &list, &vec![false; list.len()]);
    }
    let new = renumbered(&list);
    let changed = new.len();
    for (i, label) in new {
        symbol_of_mut(prj, &list[i]).label = label;
    }
    changed
}

/// The places in `list` of the terminals of a strip that get another designation when it is numbered
/// 1, 2, 3 … ([`renumber`]), with that designation.
pub fn renumbered(list: &[Terminal]) -> Vec<(usize, String)> {
    let mut n = 0;
    let mut changed = Vec::new();
    // Designation before and after of the terminal before.
    let mut last: Option<(&str, String)> = None;
    for (i, t) in list.iter().enumerate() {
        if !t.label.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        // A terminal on an upper level set on its symbol stays on the block of its
        // designation: it takes the new designation of the terminal before if that had
        // the same one, else it starts a block with a number of its own.
        let new = match &last {
            Some((old, new)) if t.key != t.label && *old == t.label => new.clone(),
            _ => {
                n += 1;
                n.to_string()
            }
        };
        last = Some((t.label.as_str(), new.clone()));
        if t.label != new {
            changed.push((i, new));
        }
    }
    changed
}

// A terminal on an upper level stands on a block: the terminal its symbol names
// (`SymbolInst::block`), which keeps it there whatever its designation or place becomes. A
// change of a level puts it on the block it stood on, else that of a terminal with its
// designation, else that of the terminal before it in strip order. A symbol level is 2 to 9;
// level 1 is no level, and takes it off its block. A change that would give two symbols one
// key is refused (they would be one terminal); a new designation that another terminal has
// already is taken, as it always was, and the check of designations used twice reports it.

/// The terminal at the bottom of the block terminal `id` stands on among `list` (itself when
/// it stands on none there).
fn root(prj: &Project, list: &[Terminal], id: u64) -> u64 {
    let mut id = id;
    for _ in 0..=MAX_LEVEL {
        let Some(t) = list.iter().find(|t| t.id == id) else { break };
        let block = symbol_of(prj, t).block;
        if block == 0 || block == id || !list.iter().any(|o| o.id == block) {
            break;
        }
        id = block;
    }
    id
}

/// The terminal at the bottom of the block terminal `list[i]` stands on, if it stands on one:
/// that of its [`SymbolInst::block`] in `list`, or for a terminal on an upper level without one
/// (made by code that sets the level alone) that of the first terminal of its designation before
/// it, as levels on symbols always were.
fn base_of(prj: &Project, list: &[Terminal], i: usize) -> Option<u64> {
    let t = &list[i];
    if t.level < 2 {
        return None;
    }
    let block = symbol_of(prj, t).block;
    let base = if block != 0 && list.iter().any(|o| o.id == block) {
        root(prj, list, block)
    } else {
        root(prj, list, list[..i].iter().find(|o| o.label == t.label)?.id)
    };
    (base != t.id).then_some(base)
}

/// The index in `list` (the [`terminals`] of a strip) of the terminal at the bottom of the block
/// each stands on; its own for one that stands on none.
pub fn block_bases(prj: &Project, list: &[Terminal]) -> Vec<usize> {
    (0..list.len()).map(|i| base_of(prj, list, i).and_then(|id| list.iter().position(|t| t.id == id)).unwrap_or(i)).collect()
}

/// Gives the terminals of `list` that have no key one, so that they keep this order whatever
/// their designations become.
pub fn keep_order(prj: &mut Project, list: &[Terminal]) {
    store_order(prj, &list.iter().map(|t| (t.page, t.sym)).collect::<Vec<_>>(), &vec![false; list.len()]);
}

/// The block symbol `(page, sym)` of `list` goes on when it gets an upper level (0: one of its
/// own) with designation `label`: the one it stands on, else that of the first other terminal
/// with that designation, else (`before`, as the terminal strip window sets a level) that of
/// the terminal before it; `symbols` (those that change with it) are none of them.
fn block_for(prj: &Project, list: &[Terminal], page: usize, sym: usize, symbols: &[(usize, usize)], label: &str, before: bool) -> u64 {
    let s = &prj.pages[page].symbols[sym];
    let other = |t: &&Terminal| !symbols.contains(&(t.page, t.sym));
    if s.block != 0 && list.iter().filter(other).any(|t| t.id == s.block) {
        return root(prj, list, s.block);
    }
    if let Some(t) = list.iter().filter(other).find(|t| t.label == label) {
        return root(prj, list, t.id);
    }
    let Some(i) = list.iter().position(|t| (t.page, t.sym) == (page, sym)).filter(|_| before) else { return 0 };
    list[..i].iter().rev().find(other).map_or(0, |t| root(prj, list, t.id))
}

/// The key a terminal with designation `label` on `level` (`None`: 1) on `block` would have
/// ([`Project::terminal_key`]).
fn key_on(list: &[Terminal], label: &str, level: Option<u8>, block: u64) -> String {
    match list.iter().find(|t| t.id == block) {
        Some(b) if level.is_some() && b.label != label => label.to_string(),
        _ => key_of(label, level),
    }
}

/// Whether the symbols `symbols` (all of one key) of `strip` may become designation
/// `label` with level `level` of their own (`None`: none) on the block [`block_for`] gives.
/// Nothing changes.
fn check_change(prj: &Project, strip: &str, symbols: &[(usize, usize)], label: &str, level: Option<u8>, before: bool) -> Result<(), String> {
    let (page, sym) = symbols[0];
    let level_changes = prj.pages[page].symbols[sym].own_level() != level;
    if let Some(l) = level {
        if !(2..=MAX_LEVEL).contains(&l) {
            return Err(tr_fmt!("Not a terminal key: {} (the level after @ is 2 to 9)", format!("{label}@{l}")));
        }
    }
    let list = terminals(prj, strip);
    let block = if level.is_some() { block_for(prj, &list, page, sym, symbols, label, before) } else { 0 };
    let key = key_on(&list, label, level, block);
    let touches_level = level.is_some() || level_changes;
    if touches_level && list.iter().any(|t| t.key == key && !symbols.contains(&(t.page, t.sym))) {
        return Err(tr_fmt!("{}: terminal {} exists already; a second symbol on that level would be the same terminal", strip, key));
    }
    Ok(())
}

/// Makes the symbols `symbols` (all of one key) designation `label` with level `level`
/// of their own after [`check_change`], on the block [`block_for`] gives (none for level 1).
/// The symbol keeps its key, so its place, and its jumpers.
fn apply_change(prj: &mut Project, strip: &str, symbols: &[(usize, usize)], label: &str, level: Option<u8>, before: bool) {
    let (page, sym) = symbols[0];
    let list = terminals(prj, strip);
    let block = if level.is_some() { block_for(prj, &list, page, sym, symbols, label, before) } else { 0 };
    for &(page, sym) in symbols {
        let s = &mut prj.pages[page].symbols[sym];
        s.label = label.to_string();
        s.level = level;
        s.block = block;
    }
    if level.is_some() {
        areas::settle(prj, strip);
    }
}

/// A terminal symbol (page, index), the designation and the own level a key asks for.
type Keyed = (usize, usize, String, Option<u8>);

/// The terminal symbol `id` of `strip` and the designation and own level (`None`: none)
/// key `key` asks for, if it has a level (`3@2`, `3@1` for none) or the symbol shows one in
/// its key; `Ok(None)` for a bare designation of a symbol whose key is its designation (also
/// one on the block of a terminal with another designation, which keeps its level). Refused
/// for a symbol that is not a terminal of the strip on a schematic page.
fn keyed(prj: &Project, strip: &str, id: u64, key: &str) -> Result<Option<Keyed>, String> {
    let (label, level) = parse_key(key);
    // What is shown is the key: a bare designation on a symbol whose key shows its level
    // takes that level back to 1.
    let s = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id && s.tag == strip);
    let shows = s.is_some_and(|s| s.own_level().is_some() && prj.terminal_key(s) != s.label);
    let Some(level) = level.or(shows.then_some(1)) else { return Ok(None) };
    let Some(t) = terminals(prj, strip).into_iter().find(|t| t.id == id) else {
        return Err(if s.is_some() { tr_fmt!("{}: only terminals on schematic pages have levels ({})", strip, key) } else { tr_fmt!("No terminal {} on strip {}", id, strip) });
    };
    Ok(Some((t.page, t.sym, label.to_string(), (level > 1).then_some(level))))
}

/// Gives terminal symbol `id` of `strip` the key `key` (see [`parse_key`]). A bare
/// designation (`7`) of a symbol whose key is its designation is the label alone, as it
/// always was: nothing else moves and nothing is checked. A key with a level (`7@2`;
/// `7@1` removes the level), or a bare designation of a symbol whose key shows its level
/// (which takes it back to 1, as the key it shows), changes designation, level, block and
/// jumper in one checked step: a refused change leaves the project as it was, and only
/// terminals of the schematic have levels. Returns whether something changed. The front
/// ends call it through `panel::set_terminal_key`, which also fits a placed strip to its
/// blocks after a change of level.
pub fn set_key(prj: &mut Project, strip: &str, id: u64, key: &str) -> Result<bool, String> {
    let Some((page, sym, label, level)) = keyed(prj, strip, id, key)? else {
        let s = prj.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| s.id == id)).flat_map(|p| p.symbols.iter_mut()).find(|s| s.id == id && s.tag == strip);
        let s = s.ok_or_else(|| tr_fmt!("No terminal {} on strip {}", id, strip))?;
        if s.label == key {
            return Ok(false);
        }
        s.label = key.to_string();
        return Ok(true);
    };
    let s = &prj.pages[page].symbols[sym];
    if s.label == label && s.own_level() == level {
        return Ok(false);
    }
    check_change(prj, strip, &[(page, sym)], &label, level, false)?;
    apply_change(prj, strip, &[(page, sym)], &label, level, false);
    Ok(true)
}

/// Gives a terminal symbol just placed its key, as [`set_key`] does, but takes nothing
/// over that its first designation had: no jumper, no block it stood on, no place in the
/// order (no key: it takes its place by designation).
pub fn set_key_of_new(prj: &mut Project, strip: &str, id: u64, key: &str) -> Result<(), String> {
    if let Some(s) = prj.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| s.id == id)).flat_map(|p| p.symbols.iter_mut()).find(|s| s.id == id) {
        s.sort_key.clear();
        s.block = 0;
    }
    let Some((page, sym, label, level)) = keyed(prj, strip, id, key)? else {
        if let Some(s) = prj.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| s.id == id)).flat_map(|p| p.symbols.iter_mut()).find(|s| s.id == id) {
            s.label = key.to_string();
        }
        return Ok(());
    };
    check_change(prj, strip, &[(page, sym)], &label, level, false)?;
    let list = terminals(prj, strip);
    let block = if level.is_some() { block_for(prj, &list, page, sym, &[(page, sym)], &label, false) } else { 0 };
    let s = &mut prj.pages[page].symbols[sym];
    s.label = label;
    s.level = level;
    s.block = block;
    Ok(())
}

/// Gives terminal symbol `(page, sym)` of `strip` the designation `new`, as the terminal
/// strip window does. One whose key shows its level keeps it, checked as [`set_key`] checks;
/// any other is renamed exactly as the window always did; both keep their places, blocks and
/// jumpers.
pub fn relabel(prj: &mut Project, strip: &str, page: usize, sym: usize, new: &str) -> Result<(), String> {
    let s = &prj.pages[page].symbols[sym];
    let old_key = prj.terminal_key(s);
    if let Some(level) = s.own_level().filter(|_| old_key != s.label) {
        check_change(prj, strip, &[(page, sym)], new, Some(level), true)?;
        apply_change(prj, strip, &[(page, sym)], new, Some(level), true);
        return Ok(());
    }
    prj.pages[page].symbols[sym].label = new.to_string();
    Ok(())
}

/// Whether terminal symbol `(page, sym)` may move to strip `strip` (a new tag): one with
/// a level of its own only where its key is free there.
pub fn check_strip_change(prj: &Project, page: usize, sym: usize, strip: &str) -> Result<(), String> {
    let s = &prj.pages[page].symbols[sym];
    match s.own_level() {
        Some(level) if s.tag != strip => check_change(prj, strip, &[(page, sym)], &s.label, Some(level), false),
        _ => Ok(()),
    }
}

/// Puts terminal symbol `(page, sym)` of `strip` on `level` ([`SymbolInst::level`]; level
/// 1 is none) and its block (see above): one with no other terminal of its designation
/// starts a block of its own. Refused where another symbol has that key already.
pub fn set_symbol_level(prj: &mut Project, strip: &str, page: usize, sym: usize, level: u8) -> Result<(), String> {
    set_levels(prj, strip, &[(page, sym)], level, false)
}

/// Puts every symbol of terminal `key` (`3@2`) on `level`, as [`set_symbol_level`]
/// does for one: the terminal moves with all its symbols and its jumper. As in the
/// terminal strip window, one with no other terminal of its designation goes on the block
/// of the terminal before it.
pub fn set_key_level(prj: &mut Project, strip: &str, key: &str, level: u8) -> Result<(), String> {
    let symbols: Vec<(usize, usize)> = terminals(prj, strip).into_iter().filter(|t| t.key == key).map(|t| (t.page, t.sym)).collect();
    set_levels(prj, strip, &symbols, level, true)
}

/// Puts the symbols `symbols`, all of one key, on `level` (see [`block_for`] for `before`).
fn set_levels(prj: &mut Project, strip: &str, symbols: &[(usize, usize)], level: u8, before: bool) -> Result<(), String> {
    let Some(&(page, sym)) = symbols.first() else { return Ok(()) };
    let now = terminals(prj, strip).into_iter().find(|t| (t.page, t.sym) == (page, sym)).map(|t| t.level);
    if now == Some(level.max(1)) {
        return Ok(());
    }
    let label = prj.pages[page].symbols[sym].label.clone();
    let level = (level > 1).then_some(level);
    check_change(prj, strip, symbols, &label, level, before)?;
    apply_change(prj, strip, symbols, &label, level, before);
    Ok(())
}

/// A jumper of a strip as its links make it ([`StripData::links`]): the terminals one chain of
/// links joins, numbered 1 … n in strip order of their first terminal.
#[derive(Clone, Debug, PartialEq)]
pub struct Chain {
    pub number: u32,
    /// The kind of its first link.
    pub kind: JumperKind,
    /// Its terminals (symbol IDs) in strip order.
    pub ids: Vec<u64>,
    /// Their keys in strip order, each once.
    pub keys: Vec<String>,
    /// Its links, as indexes into [`StripData::links`].
    pub links: Vec<usize>,
}

/// The jumpers of `strip` as chains of their links, in strip order; a link with an end that is no
/// terminal of the strip on the analysed pages joins nothing ([`link_problems`]).
pub fn chains(prj: &Project, strip: &str) -> Vec<Chain> {
    match prj.strips.get(strip).filter(|d| !d.links.is_empty()) {
        Some(data) => chains_of(&terminals(prj, strip), &data.links),
        None => Vec::new(),
    }
}

/// The chains of `links` among the terminals `list` (in strip order).
fn chains_of(list: &[Terminal], links: &[JumperLink]) -> Vec<Chain> {
    let at: std::collections::HashMap<u64, usize> = list.iter().enumerate().rev().map(|(i, t)| (t.id, i)).collect();
    let mut parent: Vec<usize> = (0..list.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let ends = |l: &JumperLink| Some((*at.get(&l.a.symbol)?, *at.get(&l.b.symbol)?));
    for (a, b) in links.iter().filter_map(ends) {
        let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
        parent[ra.max(rb)] = ra.min(rb);
    }
    let mut by_root: std::collections::BTreeMap<usize, Chain> = std::collections::BTreeMap::new();
    for (li, (a, b)) in links.iter().enumerate().filter_map(|(li, l)| Some((li, ends(l)?))) {
        let r = root(&mut parent, a);
        let c = by_root.entry(r).or_insert_with(|| Chain { number: 0, kind: links[li].kind, ids: Vec::new(), keys: Vec::new(), links: Vec::new() });
        c.links.push(li);
        for i in [a, b] {
            if !c.ids.contains(&list[i].id) {
                c.ids.push(list[i].id);
            }
        }
    }
    let mut out: Vec<Chain> = by_root.into_values().collect();
    for c in &mut out {
        c.ids.sort_by_key(|id| at[id]);
        c.kind = c.links.iter().map(|&li| (ends(&links[li]).map_or(usize::MAX, |(a, b)| a.min(b)), links[li].kind)).min_by_key(|x| x.0).map_or(c.kind, |x| x.1);
        for id in &c.ids {
            let key = &list[at[id]].key;
            if !c.keys.contains(key) {
                c.keys.push(key.clone());
            }
        }
    }
    out.sort_by_key(|c| c.ids.first().map(|id| at[id]));
    for (i, c) in out.iter_mut().enumerate() {
        c.number = i as u32 + 1;
    }
    out
}

/// The jumper number of each terminal key of `strip` that is on a jumper ([`chains`]).
pub fn jumper_numbers(prj: &Project, strip: &str) -> std::collections::BTreeMap<String, u32> {
    chains(prj, strip).into_iter().flat_map(|c| c.keys.into_iter().map(move |k| (k, c.number))).collect()
}

/// Puts terminal `key` (its designation, or `designation@level`; the first symbol in strip order
/// with it) on the jumper shown as `jumper` ([`chains`]), next to its neighbour in strip order on
/// it; 0 takes it off its jumper, whose terminals on either side are linked. A number no jumper
/// shows begins one on this terminal alone, which the next terminal set to that number joins.
pub fn set_jumper(prj: &mut Project, strip: &str, key: &str, jumper: u32) {
    let list = terminals(prj, strip);
    let Some(id) = list.iter().find(|t| t.key == key).map(|t| t.id) else { return };
    let before = chains(prj, strip);
    if jumper > 0 && before.iter().any(|c| c.number == jumper && c.ids.contains(&id)) {
        return;
    }
    // The jumper asked for, by its terminals, before this one leaves its own.
    let shown = before.iter().find(|c| c.number == jumper);
    let target: Vec<u64> = shown.map(|c| c.ids.iter().copied().filter(|t| *t != id).collect()).unwrap_or_default();
    let rank = |t: u64| list.iter().position(|x| x.id == t).unwrap_or(usize::MAX);
    let data = prj.strips.entry(strip.to_string()).or_default();
    crate::model::jumper_links::bridge(&mut data.links, &std::collections::BTreeSet::from([id]), rank);
    if jumper == 0 {
        return;
    }
    let kind = shown.map(|c| c.kind).unwrap_or_default();
    // A jumper begun on one terminal: shown as that number, else given it.
    let lone = match target.as_slice() {
        [one] => data.links.iter().position(|l| l.is_lone() && l.a.symbol == *one),
        [] if shown.is_none() => data.links.iter().position(|l| l.is_lone() && l.number == jumper),
        _ => None,
    };
    if let Some(i) = lone {
        let l = data.links.remove(i);
        data.links.push(JumperLink::new(l.a.symbol, id, l.kind));
        return;
    }
    // Between its neighbours on the jumper where they are linked with each other, else next to one.
    let at = rank(id);
    let prev = target.iter().copied().filter(|t| rank(*t) < at).max_by_key(|t| rank(*t));
    let next = target.iter().copied().filter(|t| rank(*t) > at).min_by_key(|t| rank(*t));
    match (prev, next) {
        (Some(p), Some(n)) if data.links.iter().any(|l| l.joins(p, n)) => {
            let i = data.links.iter().position(|l| l.joins(p, n)).unwrap_or_default();
            let kind = data.links.remove(i).kind;
            data.links.push(JumperLink::new(p, id, kind));
            data.links.push(JumperLink::new(id, n, kind));
        }
        (Some(t), _) | (None, Some(t)) => data.links.push(JumperLink::new(t, id, kind)),
        (None, None) => data.links.push(JumperLink::lone(id, kind, jumper)),
    }
}

/// Gives the jumper shown as `jumper` ([`chains`]), or begun on one terminal with that number, the
/// kind `kind` on all its links. Refused for a number no jumper has.
pub fn set_jumper_kind(prj: &mut Project, strip: &str, jumper: u32, kind: JumperKind) -> Result<(), String> {
    let links: Vec<usize> = match chains(prj, strip).into_iter().find(|c| c.number == jumper) {
        Some(c) => c.links,
        None => prj.strips.get(strip).map(|d| d.links.iter().enumerate().filter(|(_, l)| l.is_lone() && l.number == jumper).map(|(i, _)| i).collect()).unwrap_or_default(),
    };
    if links.is_empty() {
        return Err(tr_fmt!("No jumper {} on strip {}", jumper, strip));
    }
    if let Some(data) = prj.strips.get_mut(strip) {
        for i in links {
            data.links[i].kind = kind;
        }
    }
    Ok(())
}

/// Sets the level of terminal `t` as the terminal strip window, the properties and
/// `set_terminal` do. Where another terminal of the schematic shares its designation (a
/// multi-level block drawn as `3`, `3`, `3`), the level goes on the symbol of `t` alone, so
/// that each becomes a level of its own (#1047); a further placement of a terminal is no
/// terminal of its own and shares nothing. Else on all symbols of its key. An upper level
/// puts it on a block (see above): `1`, `1+`, `1-` with levels 1, 2, 3 form one.
pub fn set_level(prj: &mut Project, strip: &str, t: &Terminal, level: u8) -> Result<(), String> {
    if level > MAX_LEVEL {
        return Err(tr_fmt!("Not a terminal key: {} (the level after @ is 2 to 9)", format!("{}@{level}", t.label)));
    }
    let list = terminals(prj, strip);
    if alone(&list, t) {
        return set_symbol_level(prj, strip, t.page, t.sym, level);
    }
    set_key_level(prj, strip, &t.key, level)
}

/// Whether a level of the terminal `t` of the strip `list` goes on its symbol alone: another shares its designation.
fn alone(list: &[Terminal], t: &Terminal) -> bool {
    let shared = list.iter().any(|o| o.label == t.label && (o.page, o.sym) != (t.page, t.sym));
    shared && list.iter().any(|o| (o.page, o.sym) == (t.page, t.sym))
}

/// The symbols (page, index) that get the level of the terminal `t` of the strip `list` ([`set_level`]).
pub fn level_symbols(list: &[Terminal], t: &Terminal) -> Vec<(usize, usize)> {
    if alone(list, t) {
        return vec![(t.page, t.sym)];
    }
    list.iter().filter(|o| o.key == t.key).map(|o| (o.page, o.sym)).collect()
}

/// One row of the terminal diagram / strip editor.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub terminal: Option<Terminal>,
    pub label: String,
    /// Level of a multi-level terminal (1 = bottom).
    pub level: u8,
    pub jumper: u32,
    pub external: String,
    pub internal: String,
    pub potential: String,
    pub location: String,
    pub function_text: String,
}

/// The designation of a connection point and the symbol (page, index) it is of.
type Named = (String, (usize, usize));

/// The connection points on the nets of a netlist with the terminal sides apart, as [`rows_of`] names them: those of a net
/// are named and sorted once, however many terminals are on it (a potential runs over the whole project).
pub struct NetTargets<'a> {
    prj: &'a Project,
    open: &'a Netlist,
    /// By net: the designations in order.
    nets: std::collections::HashMap<usize, Vec<Named>>,
    /// The pieces of the distributed terminals (page, symbol index), by the id of the terminal.
    pieces: std::collections::HashMap<u64, Vec<(usize, usize)>>,
}

impl<'a> NetTargets<'a> {
    pub fn new(prj: &'a Project, open: &'a Netlist) -> Self {
        NetTargets { prj, open, nets: std::collections::HashMap::new(), pieces: prj.pieces() }
    }

    /// The connection points on `net`, without those of the symbol `exclude`.
    fn of(&mut self, net: Option<usize>, exclude: (usize, usize)) -> String {
        let Some(ni) = net else { return String::new() };
        let (prj, open) = (self.prj, self.open);
        let named = self.nets.entry(ni).or_insert_with(|| {
            let mut v: Vec<Named> = open.nets[ni].pins.iter().map(|p| (pin_designation(prj, *p), (p.page, p.sym))).collect();
            v.sort_by(|a, b| natural_cmp(&a.0, &b.0));
            v
        });
        let mut out = String::new();
        let mut last: Option<&str> = None;
        for (name, _) in named.iter().filter(|(_, at)| *at != exclude) {
            if last == Some(name.as_str()) {
                continue;
            }
            if last.is_some() {
                out.push_str(", ");
            }
            out.push_str(name);
            last = Some(name.as_str());
        }
        out
    }
}

/// Terminal diagram rows of a strip: its terminals, those on no page yet, then the spare
/// terminals (both without [`Row::terminal`]). `nl`: potentials,
/// `open`: terminal sides apart.
pub fn rows(prj: &Project, strip: &str, nl: &Netlist, open: &Netlist) -> Vec<Row> {
    rows_of(strip, nl, &mut NetTargets::new(prj, open))
}

/// [`rows`] for many strips of a project, one after the other: `targets` keeps what they read of the nets.
pub fn rows_of(strip: &str, nl: &Netlist, targets: &mut NetTargets) -> Vec<Row> {
    let (prj, open) = (targets.prj, targets.open);
    let data = prj.strips.get(strip).cloned().unwrap_or_default();
    let numbers = jumper_numbers(prj, strip);
    let mut out = Vec::new();
    let mut max = 0u32;
    for t in terminals(prj, strip) {
        let s = &prj.pages[t.page].symbols[t.sym];
        let below = external_below(prj, s);
        max = max.max(t.label.parse().unwrap_or(0));
        let pieces = targets.pieces.get(&t.id).cloned().unwrap_or_default();
        // Every connection point of a side: a terminal can have two clamps on a side.
        let mut side = |bottom: bool| {
            let mut read: Vec<String> = Vec::new();
            // Those of the terminal, then those of its pieces.
            for (page, sym) in std::iter::once((t.page, t.sym)).chain(pieces.iter().copied()) {
                let s = &prj.pages[page].symbols[sym];
                let pins = prj.symbol(&s.sym).map_or(vec![usize::from(bottom)], |d| d.side_pins(bottom));
                read.extend(pins.iter().map(|&i| targets.of(open.pin_net.get(&(s.id, i)).copied(), (page, sym))));
            }
            let mut all: Vec<&str> = Vec::new();
            for v in &read {
                // What the clamps before this one have already.
                let before: std::collections::HashSet<&str> = all.iter().copied().collect();
                all.extend(v.split(", ").filter(|x| !x.is_empty() && !before.contains(x)));
            }
            all.join(", ")
        };
        out.push(Row {
            level: t.level,
            label: t.label.clone(),
            jumper: numbers.get(&t.key).copied().unwrap_or(0),
            external: side(below),
            internal: side(!below),
            potential: nl.pin_net.get(&(s.id, 0)).map(|&n| crate::potentials::name_at(prj, nl, n)).unwrap_or_default(),
            location: crate::frame::reference(prj, t.page, s.pos),
            function_text: crate::text::function_text(prj, t.page, s).replace('\n', " "),
            terminal: Some(t),
        });
    }
    let spare = |label, level| Row {
        terminal: None,
        label,
        level,
        jumper: 0,
        external: String::new(),
        internal: String::new(),
        potential: String::new(),
        location: String::new(),
        function_text: "spare".into(),
    };
    for t in unplaced_terminals(prj, strip) {
        max = max.max(t.label.parse().unwrap_or(0));
        out.push(spare(t.key, t.level));
    }
    out.extend((1..=data.spares).map(|i| spare((max + i).to_string(), 1)));
    out
}

/// Width of a terminal whose part has no mounting data (mm).
pub const TERMINAL_WIDTH: f32 = 5.2;
/// Widths of end brackets and end plates whose parts are unknown (mm).
pub const END_BRACKET_WIDTH: f32 = 9.0;
pub const END_PLATE_WIDTH: f32 = 1.5;

/// Symbol of protective earth terminals.
pub const PE_SYMBOL: &str = "term_pe";

/// A symbol of protective earth terminals: [`PE_SYMBOL`], a symbol of a national set drawn like it or a copy of one in
/// the project ([`Project::origin_symbol`]).
pub fn is_pe_symbol(prj: &Project, sym: &str) -> bool {
    prj.origin_symbol(sym) == PE_SYMBOL
}

/// A protective earth terminal part (tech data `Terminal type: PE`).
pub fn is_pe_part(part: &Part) -> bool {
    part.data_value("Terminal type").is_some_and(|t| t.eq_ignore_ascii_case("PE"))
}

/// A part whose functions are all terminals.
pub fn is_terminal_part(part: &Part) -> bool {
    !part.functions.is_empty() && part.functions.iter().all(|f| f.kind == FnKind::Terminal)
}

/// Terminal parts of a strip in the order of its parts list (project parts first,
/// then the built-in catalog), variants resolved.
fn terminal_parts<'a>(prj: &'a Project, strip: &str) -> Vec<std::borrow::Cow<'a, Part>> {
    let Some(data) = prj.devices.get(strip) else { return Vec::new() };
    data.parts
        .iter()
        .filter_map(|r| part_by_number(prj, &r.number))
        .filter(|p| is_terminal_part(p))
        .collect()
}

/// The part of a terminal: PE terminals take the strip's PE terminal part, all others
/// its first other terminal part; either falls back to the first terminal part.
pub fn terminal_part<'a>(prj: &'a Project, strip: &str, pe: bool) -> Option<std::borrow::Cow<'a, Part>> {
    let mut parts = terminal_parts(prj, strip);
    let k = parts.iter().position(|p| is_pe_part(p) == pe).unwrap_or(0);
    (k < parts.len()).then(|| parts.swap_remove(k))
}

/// The part of its own of terminal symbol `s`: the one its function names among those of the strip
/// (`function.part_number`). None for a terminal that takes the part of the strip ([`terminal_part`]).
fn own_part<'a>(prj: &'a Project, s: &SymbolInst) -> Option<std::borrow::Cow<'a, Part>> {
    let number = s.values.contains_key(own_parts::PART_NUMBER).then(|| s.selected_part_number(prj)).flatten()?;
    part_by_number(prj, number)
}

/// The part of terminal symbol `s`: that of its area ([`areas`]), else its own, else that of its strip.
pub fn part_of_terminal<'a>(prj: &'a Project, s: &SymbolInst) -> Option<std::borrow::Cow<'a, Part>> {
    match areas::part_of(prj, s) {
        Some(number) => part_by_number(prj, &number),
        None => part_outside_areas(prj, s),
    }
}

fn part_outside_areas<'a>(prj: &'a Project, s: &SymbolInst) -> Option<std::borrow::Cow<'a, Part>> {
    own_part(prj, s).or_else(|| terminal_part(prj, &s.tag, is_pe_symbol(prj, &s.sym)))
}

fn part_by_number<'a>(prj: &'a Project, number: &str) -> Option<std::borrow::Cow<'a, Part>> {
    crate::parts::find_part(prj, None, number)
}

/// The choices of the property `terminal.type`, which a part can name as `Terminal type`.
pub const TERMINAL_TYPES: [&str; 11] = [
    tr_const!("Feed-through"),
    tr_const!("PE"),
    tr_const!("N"),
    tr_const!("Disconnect"),
    tr_const!("Fuse"),
    tr_const!("Sensor"),
    tr_const!("Actuator"),
    tr_const!("Multi-level"),
    tr_const!("Shield"),
    tr_const!("Switching"),
    tr_const!("Diode"),
];

/// What kind of terminal `s` is (one of [`TERMINAL_TYPES`]): as entered, else as its symbol shows, else as its part says,
/// else a feed-through terminal.
pub fn terminal_type(prj: &Project, s: &SymbolInst) -> &'static str {
    terminal_type_in(prj, s, || strip_terminal_type(prj, &s.tag))
}

fn known_type(t: &str) -> Option<&'static str> {
    TERMINAL_TYPES.into_iter().find(|k| k.eq_ignore_ascii_case(t.trim()))
}

/// The type the part `part` of a terminal names. A strip with nothing but a PE part gives that one to every terminal.
fn type_of_part(part: &Part) -> Option<&'static str> {
    part.data_value("Terminal type").and_then(|t| known_type(&t)).filter(|t| *t != "PE")
}

/// The type the part of the strip `strip` gives its terminals, for [`terminal_type_in`].
pub fn strip_terminal_type(prj: &Project, strip: &str) -> Option<&'static str> {
    terminal_part(prj, strip, false).and_then(|p| type_of_part(&p))
}

/// [`terminal_type`] with the type of its strip ([`strip_terminal_type`]) given, so that the terminals of a strip look its
/// part up once.
pub fn terminal_type_in(prj: &Project, s: &SymbolInst, of_strip: impl FnOnce() -> Option<&'static str>) -> &'static str {
    let by_symbol = || match prj.origin_symbol(&s.sym) {
        PE_SYMBOL => Some("PE"),
        "term_n" => Some("N"),
        "term_disc" => Some("Disconnect"),
        "term_fuse" => Some("Fuse"),
        _ => None,
    };
    let by_part = || match areas::part_of(prj, s) {
        Some(number) => part_by_number(prj, &number).and_then(|p| type_of_part(&p)),
        None => own_part(prj, prj.function_of(s)).map_or_else(of_strip, |p| type_of_part(&p)),
    };
    prj.function_of(s).own(prj, "terminal.type").and_then(|t| known_type(&t)).or_else(by_symbol).or_else(by_part).unwrap_or(TERMINAL_TYPES[0])
}

/// The potential types (attribute `potential_type`) of the connection points of terminal `s` that are connected inside
/// it, where they differ.
fn mixed_potentials(prj: &Project, s: &SymbolInst) -> Option<String> {
    let def = prj.symbol(&s.sym)?;
    let s = prj.function_of(s);
    // The points connected with each other have one number.
    let mut group: Vec<usize> = (0..def.pins.len()).collect();
    for &(a, b) in &def.bridges {
        let (keep, gone) = (*group.get(a)?, *group.get(b)?);
        group.iter_mut().filter(|g| **g == gone).for_each(|g| *g = keep);
    }
    let types = |of: usize| -> std::collections::BTreeSet<String> {
        let points = (0..group.len()).filter(|&pin| group[pin] == of);
        points.filter_map(|pin| s.point_value(&def, pin, "potential_type")).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect()
    };
    let mixed = (0..group.len()).map(types).find(|t| t.len() > 1)?;
    Some(mixed.into_iter().collect::<Vec<_>>().join(", "))
}

/// Opens or closes the terminals `ids` of `strip` ([`SymbolInst::opened`]). Refused, and nothing changes, for one that
/// cannot be opened by its [`terminal_type`].
pub fn set_opened(prj: &mut Project, strip: &str, ids: &[u64], opened: bool) -> Result<(), String> {
    let list: Vec<Terminal> = terminals(prj, strip);
    if let Some(id) = ids.iter().find(|id| !list.iter().any(|t| t.id == **id)) {
        return Err(tr_fmt!("No terminal {} on strip {}", id, strip));
    }
    let chosen: Vec<&Terminal> = list.iter().filter(|t| ids.contains(&t.id)).collect();
    if opened {
        let fixed = chosen.iter().find_map(|t| Some(terminal_type(prj, &prj.pages[t.page].symbols[t.sym])).filter(|k| !["Disconnect", "Switching", "Fuse"].contains(k)).map(|k| (t, k)));
        if let Some((t, kind)) = fixed {
            return Err(tr_fmt!("{}: terminal {} cannot be opened, its type is {}; disconnect, switching and fuse terminals can", strip, t.key, tr(kind)));
        }
    }
    for t in chosen {
        prj.pages[t.page].symbols[t.sym].opened = opened;
    }
    Ok(())
}

/// Whether the external side of the terminal `s` is the lower one: as its strip says, the other way round when its
/// sides are swapped ([`SymbolInst::sides_swapped`]).
pub fn external_below(prj: &Project, s: &SymbolInst) -> bool {
    prj.strips.get(&s.tag).is_some_and(|d| d.external_below) != s.sides_swapped
}

/// Swaps the external and internal side of the terminals `ids` of `strip`, those of their pieces too; a second time takes
/// it back. Refused, and nothing changes, for an id that is none of its terminals.
pub fn swap_sides(prj: &mut Project, strip: &str, ids: &[u64]) -> Result<(), String> {
    let list = terminals(prj, strip);
    if let Some(id) = ids.iter().find(|id| !list.iter().any(|t| t.id == **id)) {
        return Err(tr_fmt!("No terminal {} on strip {}", id, strip));
    }
    for t in list.iter().filter(|t| ids.contains(&t.id)) {
        let s = &mut prj.pages[t.page].symbols[t.sym];
        s.sides_swapped = !s.sides_swapped;
    }
    Ok(())
}

/// What sits on the rail at one place of a strip.
#[derive(Clone, Debug, PartialEq)]
pub enum ElementKind {
    /// A terminal of the schematic (designation).
    Terminal(String),
    /// A spare terminal (designation), or a block whose terminals are all on no page yet.
    Spare(String),
    /// Holds the strip on the rail, at both ends.
    EndBracket,
    /// Covers the open side of the last terminal of a kind.
    EndPlate,
}

/// One element of a terminal strip on the rail.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub kind: ElementKind,
    /// Part number; empty if the strip has no terminal part.
    pub part: String,
    /// Width along the rail (mm).
    pub width: f32,
    /// Further levels of a multi-level terminal block, the lowest first: (level, designation).
    pub levels: Vec<(u8, String)>,
    /// No terminal of the schematic on level 1 of the block, only on its upper levels
    /// (levels set on the symbols): the designation of `kind` names the block alone.
    pub bottom_free: bool,
    /// The main terminal whose area gives the block its part ([`areas`]); `None`: the part is one of the strip.
    pub area: Option<u64>,
    /// The part is the one of a block before it, which one device of several blocks is counted with.
    pub further: bool,
}

impl Element {
    /// Designation on `level` of this block (level 1 is the element's own, unless it is
    /// [`Element::bottom_free`]).
    pub fn at_level(&self, level: u8) -> Option<&str> {
        match (&self.kind, level) {
            (_, 0 | 1) if self.bottom_free => None,
            (ElementKind::Terminal(l) | ElementKind::Spare(l), 0 | 1) => Some(l),
            _ => self.levels.iter().find(|(v, _)| *v == level).map(|(_, l)| l.as_str()),
        }
    }

    /// Designations of the terminals on all levels of the block.
    pub fn designations(&self) -> Vec<&str> {
        let own = match &self.kind {
            ElementKind::Terminal(_) | ElementKind::Spare(_) if self.bottom_free => None,
            ElementKind::Terminal(l) | ElementKind::Spare(l) => Some(l.as_str()),
            _ => None,
        };
        own.into_iter().chain(self.levels.iter().map(|(_, l)| l.as_str())).collect()
    }
}

/// Levels of a terminal part (tech data `Levels: 3`, otherwise 1).
pub fn part_levels(part: &Part) -> u8 {
    part.tech_value("Levels").and_then(|v| v.trim().parse().ok()).unwrap_or(1).max(1)
}

/// Accessory element named by the tech data `key` of a terminal part (`End bracket`,
/// `End plate`).
fn accessory(prj: &Project, terminal_part: &str, key: &str, kind: ElementKind, default_width: f32) -> Option<Element> {
    let number = part_by_number(prj, terminal_part)?.tech_value(key)?.trim().to_string();
    let width = part_by_number(prj, &number).and_then(|p| p.size()).map(|s| s[0]).unwrap_or(default_width);
    Some(Element { kind, part: number, width, levels: Vec::new(), bottom_free: false, area: None, further: false })
}

/// Product group of end bracket parts.
pub const END_BRACKET_GROUP: &str = "End bracket";

/// The end bracket part in the parts list of a strip (product group `End bracket`).
pub fn strip_end_bracket<'a>(prj: &'a Project, strip: &str) -> Option<std::borrow::Cow<'a, Part>> {
    let data = prj.devices.get(strip)?;
    data.parts.iter().filter_map(|r| part_by_number(prj, &r.number)).find(|p| p.subgroup.eq_ignore_ascii_case(END_BRACKET_GROUP))
}

/// The strip on the rail in order, each element with its part and width: an end
/// bracket, the terminals, the spare terminals, an end bracket. An end plate follows
/// the last terminal of each part (where the next terminal has another part, and at
/// the end). The accessory parts come from the tech data of the terminal parts
/// (`End bracket: …`, `End plate: …`), unless the strip has `manual_accessories`;
/// an end bracket part in the strip's parts list takes the place of the one in the
/// tech data. Reports, the bill of materials and the panel layout all work from this.
pub fn strip_layout(prj: &Project, strip: &str) -> Vec<Element> {
    let terminals = terminal_elements(prj, strip);
    if terminals.is_empty() || prj.strips.get(strip).is_some_and(|d| d.manual_accessories) {
        return terminals;
    }
    let own = strip_end_bracket(prj, strip)
        .map(|p| Element { kind: ElementKind::EndBracket, part: p.number.clone(), width: p.size().map(|s| s[0]).unwrap_or(END_BRACKET_WIDTH), levels: Vec::new(), bottom_free: false, area: None, further: false });
    let bracket = |part: &str| own.clone().or_else(|| accessory(prj, part, "End bracket", ElementKind::EndBracket, END_BRACKET_WIDTH));
    let mut out: Vec<Element> = bracket(&terminals[0].part).into_iter().collect();
    for (i, e) in terminals.iter().enumerate() {
        out.push(e.clone());
        if terminals.get(i + 1).is_none_or(|next| next.part != e.part) {
            out.extend(accessory(prj, &e.part, "End plate", ElementKind::EndPlate, END_PLATE_WIDTH));
        }
    }
    out.extend(bracket(&terminals[terminals.len() - 1].part));
    out
}

/// Length of a strip on the rail (mm): the widths of its [`strip_layout`].
pub fn strip_length(prj: &Project, strip: &str) -> f32 {
    strip_layout(prj, strip).iter().map(|e| e.width).sum()
}

/// Terminals, those on no page yet and spare terminals of a strip with their parts. A block with a
/// terminal on a page is one of the schematic ([`ElementKind::Terminal`]). A terminal on an upper level
/// stands on the block its symbol names ([`SymbolInst::block`]) when that terminal is in the
/// strip; else it starts a block of its own without a terminal on level 1
/// ([`Element::bottom_free`]).
fn terminal_elements(prj: &Project, strip: &str) -> Vec<Element> {
    terminal_blocks(prj, strip).0
}

/// [`terminal_elements`] and the symbol ids of the terminals at the bottom of the first of them; the
/// spare terminals after those have none.
fn terminal_blocks(prj: &Project, strip: &str) -> (Vec<Element>, Vec<u64>) {
    let element = |kind, part: Option<std::borrow::Cow<'_, Part>>| {
        let width = part.as_ref().and_then(|p| p.size()).map(|s| s[0]).unwrap_or(TERMINAL_WIDTH);
        Element { kind, part: part.map(|p| p.number.clone()).unwrap_or_default(), width, levels: Vec::new(), bottom_free: false, area: None, further: false }
    };
    let list = all_terminals(prj, strip);
    let on: Vec<Option<u64>> = (0..list.len()).map(|i| base_of(prj, &list, i)).collect();
    let covered = areas::covered(prj, strip, &list);
    let mut out: Vec<Element> = Vec::new();
    // The terminal at the bottom of each block of `out`.
    let mut bases: Vec<u64> = Vec::new();
    let mut max = 0u32;
    for (t, _) in list.iter().zip(&on).filter(|(_, b)| b.is_none()) {
        let symbol = symbol_of(prj, t);
        max = max.max(t.label.parse().unwrap_or(0));
        let part = part_outside_areas(prj, symbol);
        bases.push(t.id);
        if t.level > 1 {
            let mut block = element(ElementKind::Terminal(t.label.clone()), part);
            block.levels.push((t.level, t.key.clone()));
            block.bottom_free = true;
            out.push(block);
            continue;
        }
        out.push(element(ElementKind::Terminal(t.key.clone()), part));
    }
    for (t, b) in list.iter().zip(&on) {
        let Some(b) = *b else { continue };
        max = max.max(t.label.parse().unwrap_or(0));
        match bases.iter().position(|x| *x == b) {
            Some(i) => out[i].levels.push((t.level, t.key.clone())),
            // Blocks that name each other in a circle: each stands alone.
            None => {
                let mut block = element(ElementKind::Terminal(t.label.clone()), terminal_part(prj, strip, false));
                block.levels.push((t.level, t.key.clone()));
                block.bottom_free = true;
                bases.push(t.id);
                out.push(block);
            }
        }
    }
    // By level, not by designation: 1a on level 2 stands below 1PE on level 4.
    out.iter_mut().for_each(|e| e.levels.sort_by_key(|(level, _)| *level));
    if list.iter().any(|t| t.page == OFF_PAGE) {
        let placed: Vec<u64> = list.iter().zip(&on).filter(|(t, _)| t.page != OFF_PAGE).map(|(t, b)| b.unwrap_or(t.id)).collect();
        for (e, _) in out.iter_mut().zip(&bases).filter(|(_, base)| !placed.contains(base)) {
            if let ElementKind::Terminal(label) = &e.kind {
                e.kind = ElementKind::Spare(label.clone());
            }
        }
    }
    parts_of_areas(prj, &covered, &bases, &mut out);
    let spares = prj.strips.get(strip).map(|d| d.spares).unwrap_or(0);
    for i in 1..=spares {
        out.push(element(ElementKind::Spare((max + i).to_string()), terminal_part(prj, strip, false)));
    }
    (out, bases)
}

/// Gives the blocks `out`, whose lowest terminals are `bases`, the parts of their areas. A part of several terminals is
/// one device over its blocks, which share its width.
fn parts_of_areas(prj: &Project, covered: &std::collections::HashMap<u64, areas::Covered>, bases: &[u64], out: &mut [Element]) {
    if covered.is_empty() {
        return;
    }
    for (e, c) in out.iter_mut().zip(bases).filter_map(|(e, id)| Some((e, covered.get(id)?))) {
        (e.area, e.width) = (Some(c.main), TERMINAL_WIDTH);
        e.part.clone_from(&c.part);
    }
    let mains: std::collections::BTreeSet<u64> = out.iter().filter(|e| !e.part.is_empty()).filter_map(|e| e.area).collect();
    for main in mains {
        let mut of: Vec<&mut Element> = out.iter_mut().filter(|e| e.area == Some(main) && !e.part.is_empty()).collect();
        let width = part_by_number(prj, &of[0].part).and_then(|p| p.size()).map_or(TERMINAL_WIDTH * of.len() as f32, |s| s[0]);
        let share = width / of.len() as f32;
        for (i, e) in of.iter_mut().enumerate() {
            (e.width, e.further) = (share, i > 0);
        }
    }
}

/// Why a jumper cannot be fitted as planned.
#[derive(Clone, Debug, PartialEq)]
pub enum JumperProblem {
    /// The terminal part names no jumper parts (tech data `Jumper: …`).
    NoPart,
    /// It needs more poles than the longest jumper part has.
    TooShort { needed: u32, longest: u32 },
    /// An end plate or end bracket lies between its terminals.
    Blocked,
    /// It connects terminals of different parts.
    MixedParts,
    /// It includes a PE terminal.
    Pe,
    /// A plug-in or saddle jumper between terminals on different levels.
    DifferentLevels,
    /// A busbar passes terminals it does not connect: it touches every terminal it lies on.
    Skips(Vec<String>),
}

/// A plug-in jumper of a strip: from the first to the last terminal with the same
/// jumper number.
#[derive(Clone, Debug, PartialEq)]
pub struct Jumper {
    pub number: u32,
    pub kind: JumperKind,
    /// Level the jumper bridges (1 for single-level terminals).
    pub level: u8,
    /// Jumper part; empty without a suitable one.
    pub part: String,
    /// Poles of the part (cut to the length of `span` if longer).
    pub poles: u32,
    /// Terminals the jumper spans, in strip order.
    pub span: Vec<String>,
    /// Terminals in the span that are not jumpered: their teeth are broken off.
    pub broken: Vec<String>,
    pub problem: Option<JumperProblem>,
    /// Length of a busbar (mm): the widths of the elements it lies on; 0 for other kinds.
    pub length: f32,
}

impl Jumper {
    /// `3 poles`, or `cut from 10 to 3 poles` for a longer part; wire jumpers: the
    /// number of wires.
    pub fn length_text(&self) -> String {
        if self.kind == JumperKind::Busbar {
            return tr_fmt!("{} mm", format!("{:.1}", self.length));
        }
        if self.kind == JumperKind::Wire {
            return tr_fmt!("{} wires", self.span.len().saturating_sub(1));
        }
        match self.span.len() as u32 {
            n if self.poles > n => tr_fmt!("cut from {} to {} poles", self.poles, n),
            n => tr_fmt!("{} poles", n),
        }
    }

    /// `break off at 2, 4`; empty if every terminal of the span is jumpered.
    pub fn broken_text(&self) -> String {
        if self.broken.is_empty() {
            String::new()
        } else {
            tr_fmt!("break off at {}", self.broken.join(", "))
        }
    }

    /// `terminals 1 – 3`.
    pub fn span_text(&self) -> String {
        tr_fmt!("terminals {} – {}", self.span.first().cloned().unwrap_or_default(), self.span.last().cloned().unwrap_or_default())
    }

    /// The problem as a sentence (project check, terminal strip window).
    pub fn problem_text(&self, strip: &str) -> Option<String> {
        let n = self.number;
        Some(match self.problem.as_ref()? {
            JumperProblem::Blocked => tr_fmt!("{}: jumper {} crosses an end plate or end bracket", strip, n),
            JumperProblem::MixedParts => tr_fmt!("{}: jumper {} connects terminals of different parts", strip, n),
            JumperProblem::Pe => tr_fmt!("{}: jumper {} includes a PE terminal", strip, n),
            JumperProblem::DifferentLevels => tr_fmt!("{}: jumper {} connects terminals on different levels; use a wire jumper", strip, n),
            JumperProblem::Skips(terms) => tr_fmt!("{}: busbar {} passes terminals {} without them: a busbar touches every terminal it lies on (two busbars, or the terminals elsewhere)", strip, n, terms.join(", ")),
            JumperProblem::TooShort { needed, longest } => tr_fmt!("{}: jumper {} needs {} poles, the longest jumper part has {}", strip, n, needed, longest),
            JumperProblem::NoPart => tr_fmt!("{}: no jumper part for jumper {} (tech data Jumper of the terminal part)", strip, n),
        })
    }
}

impl ElementKind {
    /// Name for lists: the designation of terminals, the kind of accessories.
    pub fn title(&self) -> String {
        match self {
            ElementKind::Terminal(label) | ElementKind::Spare(label) => label.clone(),
            ElementKind::EndBracket => tr("End bracket").into(),
            ElementKind::EndPlate => tr("End plate").into(),
        }
    }
}

/// Name of a jumper kind.
pub fn jumper_kind_title(k: JumperKind) -> &'static str {
    k.title()
}

/// Name of what joins two terminals without a wire ([`crate::netlist::Connection::joint`]).
pub fn joint_title(code: &str) -> &'static str {
    JumperKind::from_code(code).map_or_else(|| tr("mounting rail"), JumperKind::title)
}

/// Poles of a jumper part (tech data `Poles: 3`).
fn poles(prj: &Project, number: &str) -> u32 {
    part_by_number(prj, number).and_then(|p| p.tech_value("Poles").and_then(|v| v.trim().parse().ok())).unwrap_or(0)
}

/// The jumpers of a strip with their parts: plug-in and saddle jumpers take the
/// shortest jumper part of the terminal part (tech data `Jumper: …` / `Saddle jumper:
/// …`) that spans the group; wire jumpers need no part.
pub fn strip_jumpers(prj: &Project, strip: &str) -> Vec<Jumper> {
    let Some(data) = prj.strips.get(strip).filter(|d| !d.links.is_empty()) else { return Vec::new() };
    let layout = strip_layout(prj, strip);
    let list = terminals(prj, strip);
    let mut out = Vec::new();
    for chain in chains_of(&list, &data.links) {
        let (number, kind) = (chain.number, chain.kind);
        let group: Vec<&String> = chain.keys.iter().collect();
        let lv = |l: &str| list.iter().find(|t| t.key == l).map_or(1, |t| t.level);
        let level = group.first().map_or(1, |l| lv(l));
        let mixed_levels = group.iter().any(|l| lv(l) != level);
        let at: Vec<usize> = layout.iter().enumerate().filter(|(_, e)| e.designations().iter().any(|d| group.iter().any(|g| g.as_str() == *d))).map(|(i, _)| i).collect();
        let (Some(&lo), Some(&hi)) = (at.first(), at.last()) else { continue };
        if group.len() < 2 {
            continue;
        }
        let elements = &layout[lo..=hi];
        let span: Vec<String> = if kind == JumperKind::Wire || mixed_levels {
            elements.iter().flat_map(|e| e.designations()).filter(|d| group.iter().any(|g| g.as_str() == *d)).map(String::from).collect()
        } else {
            // A block without a terminal on level 1 still takes a tooth, named by the block.
            elements
                .iter()
                .filter_map(|e| match e.at_level(level) {
                    Some(d) => Some(d.to_string()),
                    None if level <= 1 && e.bottom_free => Some(e.kind.title()),
                    None => None,
                })
                .collect()
        };
        let broken: Vec<String> = if matches!(kind, JumperKind::Wire | JumperKind::Busbar) { Vec::new() } else { span.iter().filter(|l| !group.contains(l)).cloned().collect() };
        let first = &layout[lo].part;
        let pe = part_by_number(prj, first).is_some_and(|p| is_pe_part(&p));
        if kind == JumperKind::Wire {
            let problem = pe.then_some(JumperProblem::Pe);
            out.push(Jumper { number, kind, level, part: String::new(), poles: 0, span, broken, problem, length: 0.0 });
            continue;
        }
        if kind == JumperKind::Busbar {
            // A busbar touches every terminal it lies on: none in between may be left out.
            let skipped: Vec<String> = span.iter().filter(|l| !group.contains(l)).cloned().collect();
            let part = part_by_number(prj, first).and_then(|p| p.tech_value("Busbar").map(|v| v.split(',').next().unwrap_or("").trim().to_string())).unwrap_or_default();
            let problem = if mixed_levels {
                Some(JumperProblem::DifferentLevels)
            } else if !skipped.is_empty() {
                Some(JumperProblem::Skips(skipped))
            } else {
                None
            };
            let length = elements.iter().map(|e| e.width).sum();
            out.push(Jumper { number, kind, level, part, poles: 0, span, broken, problem, length });
            continue;
        }
        let key = if kind == JumperKind::Saddle { "Saddle jumper" } else { "Jumper" };
        let candidates: Vec<(String, u32)> = part_by_number(prj, first)
            .and_then(|p| p.tech_value(key).map(|list| list.split(',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).map(|n| (n.clone(), poles(prj, &n))).collect()))
            .unwrap_or_default();
        let needed = span.len() as u32;
        let fitting = candidates.iter().filter(|c| c.1 >= needed).min_by_key(|c| c.1);
        let (part, poles) = fitting.cloned().unwrap_or_default();
        let problem = if mixed_levels {
            Some(JumperProblem::DifferentLevels)
        } else if elements.iter().any(|e| matches!(e.kind, ElementKind::EndPlate | ElementKind::EndBracket)) {
            Some(JumperProblem::Blocked)
        } else if elements.iter().any(|e| e.part != *first) {
            Some(JumperProblem::MixedParts)
        } else if pe {
            Some(JumperProblem::Pe)
        } else if candidates.is_empty() {
            Some(JumperProblem::NoPart)
        } else if fitting.is_none() {
            Some(JumperProblem::TooShort { needed, longest: candidates.iter().map(|c| c.1).max().unwrap_or(0) })
        } else {
            None
        };
        out.push(Jumper { number, kind, level, part, poles, span, broken, problem, length: 0.0 });
    }
    out
}

/// Multi-level blocks with more levels than their part has (tech data `Levels`), a level
/// missing between the lowest and the highest of a block (from level 1, unless no terminal
/// of the block is on it), two terminals on one level, a terminal on the block of one that is
/// not in the strip, one that does not stand next to its block in strip order, and one whose
/// connection points have different potential types.
pub fn level_problems(prj: &Project, strip: &str) -> Vec<String> {
    level_findings(prj, strip).into_iter().map(|(message, _)| message).collect()
}

/// [`level_problems`], each with the ids of the terminals it is about.
pub fn level_findings(prj: &Project, strip: &str) -> Vec<(String, Vec<u64>)> {
    level_findings_with(prj, strip, &prj.pieces())
}

/// [`level_findings`] with the pieces of the distributed terminals of the project ([`Project::pieces`]), for a caller that
/// asks for many strips.
pub fn level_findings_with(prj: &Project, strip: &str, pieces: &std::collections::HashMap<u64, Vec<(usize, usize)>>) -> Vec<(String, Vec<u64>)> {
    let mut v = Vec::new();
    let layout = strip_layout(prj, strip);
    let list = all_terminals(prj, strip);
    for e in &layout {
        let (ElementKind::Terminal(label) | ElementKind::Spare(label)) = &e.kind else { continue };
        let block = || list.iter().filter(|t| e.designations().contains(&t.key.as_str())).map(|t| t.id).collect::<Vec<_>>();
        let top = e.levels.iter().map(|(l, _)| *l).max().unwrap_or(1);
        let own = |p: &Part| if e.area.is_some() { areas::templates(p).min(usize::from(u8::MAX)) as u8 } else { part_levels(p) };
        let has = part_by_number(prj, &e.part).map_or(1, |p| own(&p));
        // A block the part of its area has no template for is named by the findings of the areas.
        if top > has && (e.area.is_none() || !e.part.is_empty()) {
            v.push((tr_fmt!("{}: terminal {} uses {} levels, its part {} has {}", strip, label, top, e.part, has), block()));
        }
        let mut taken: Vec<u8> = if e.bottom_free { Vec::new() } else { vec![1] };
        for (l, _) in &e.levels {
            if taken.contains(l) {
                v.push((tr_fmt!("{}: block {} has two terminals on level {}", strip, label, l), block()));
            }
            taken.push(*l);
        }
        let low = taken.iter().copied().min().unwrap_or(1);
        for l in (low + 1..top).filter(|l| !taken.contains(l)) {
            v.push((tr_fmt!("{}: block {} has no terminal on level {}", strip, label, l), block()));
        }
    }
    for (i, t) in list.iter().enumerate() {
        let s = symbol_of(prj, t);
        if let Some(types) = mixed_potentials(prj, s) {
            v.push((tr_fmt!("{}: terminal {} connects points of different potential types: {}", strip, t.key, types), vec![t.id]));
        }
        if s.level.is_some_and(|l| l > MAX_LEVEL) {
            v.push((tr_fmt!("{}: terminal {} has a level in the project file that is not 1 to 9; it counts as no level", strip, t.label), vec![t.id]));
        }
        if s.block != 0 && t.level > 1 && !list.iter().any(|o| o.id == s.block) {
            v.push((tr_fmt!("{}: terminal {} stands on the block of a terminal that is not in the strip", strip, t.key), vec![t.id]));
            continue;
        }
        let Some(base) = base_of(prj, &list, i) else { continue };
        let Some(b) = list.iter().position(|o| o.id == base) else { continue };
        // Between the terminal and its block only terminals of the same block.
        let (lo, hi) = (i.min(b), i.max(b));
        if (lo..=hi).any(|k| k != b && base_of(prj, &list, k) != Some(base)) {
            v.push((tr_fmt!("{}: terminal {} does not stand next to its block {}", strip, t.key, list[b].key), vec![t.id, list[b].id]));
        }
    }
    v.extend(areas::findings(prj, strip));
    v.extend(distributed::findings(prj, strip, pieces));
    v
}

/// The board a strip belongs to for its mounting rail: the cabinet it is placed in, else
/// its tag without the last product aspect (`=HV+HWR-XPE` → `=HV+HWR`); a strip with
/// neither (`-X1`) is a board of its own, so that it shares its rail with no other strip.
fn rail_board(prj: &Project, strip: &str) -> String {
    match prj.layout.find_device(strip).map(|(ei, _)| &prj.layout.enclosures[ei]).filter(|e| !e.is_room()) {
        Some(e) => e.name.clone(),
        None => match strip.rfind('-').map(|i| &strip[..i]).filter(|b| !b.is_empty()) {
            Some(b) => b.to_string(),
            None => format!("\u{2}{strip}"),
        },
    }
}

/// The PE terminals connected by the mounting rail (strips with [`StripData::pe_rail`]),
/// board by board: (strip, terminal key) of each.
pub fn rail_groups(prj: &Project) -> Vec<Vec<(String, String)>> {
    let mut boards: std::collections::BTreeMap<String, Vec<(String, String)>> = std::collections::BTreeMap::new();
    for strip in prj.strips.iter().filter(|(_, d)| d.pe_rail).map(|(s, _)| s) {
        for t in terminals(prj, strip) {
            if is_pe_symbol(prj, &prj.pages[t.page].symbols[t.sym].sym) {
                boards.entry(rail_board(prj, strip)).or_default().push((strip.clone(), t.key));
            }
        }
    }
    boards.into_values().filter(|g| g.len() > 1).collect()
}

/// The PE terminal `key` of `strip` lies on the mounting rail of its board.
pub fn on_rail(prj: &Project, strip: &str, key: &str) -> bool {
    prj.strips.get(strip).is_some_and(|d| d.pe_rail) && terminals(prj, strip).iter().any(|t| t.key == key && is_pe_symbol(prj, &prj.pages[t.page].symbols[t.sym].sym))
}

/// The terminals each jumper of all strips joins ([`chains`]): (strip, terminal keys), the keys
/// on the pages, so that the netlist joins them as before.
pub fn jumper_groups(prj: &Project) -> Vec<(String, Vec<String>)> {
    jumper_joints(prj).into_iter().map(|(strip, _, keys)| (strip, keys)).collect()
}

/// [`jumper_groups`] with the kind of each jumper.
fn jumper_joints(prj: &Project) -> Vec<(String, JumperKind, Vec<String>)> {
    let linked: std::collections::HashSet<&str> = prj.strips.iter().filter(|(_, d)| !d.links.is_empty()).map(|(s, _)| s.as_str()).collect();
    if linked.is_empty() {
        return Vec::new();
    }
    // Run on every change of the project: the terminals of all these strips in one walk of the pages.
    let lists = terminals_where(prj, |tag| linked.contains(tag));
    let mut v = Vec::new();
    for (strip, data) in prj.strips.iter().filter(|(_, d)| !d.links.is_empty()) {
        let list = lists.get(strip.as_str()).map_or(&[][..], Vec::as_slice);
        v.extend(chains_of(list, &data.links).into_iter().filter(|c| c.keys.len() > 1).map(|c| (strip.clone(), c.kind, c.keys)));
    }
    v
}

/// What connects terminals with each other without a wire: the jumpers of the strips (but not
/// wire jumpers, which are wires) and the mounting rail of the PE terminals. The wiring sets no
/// wire between two terminals joined like this.
#[derive(Default, PartialEq)]
pub struct Joints {
    /// The joints each terminal (strip, key) is on, as indexes into `joints`.
    on: std::collections::HashMap<(String, String), Vec<usize>>,
    /// The code of each joint ([`JumperKind::code`], [`JumperKind::RAIL`]) and the group of
    /// joints that share terminals: all their terminals are connected.
    joints: Vec<(&'static str, usize)>,
}

impl Joints {
    pub fn new(prj: &Project) -> Joints {
        let mut out = Joints::default();
        for (strip, kind, keys) in jumper_joints(prj).into_iter().filter(|(_, kind, _)| *kind != JumperKind::Wire) {
            out.join(kind.code(), keys.into_iter().map(|k| (strip.clone(), k)));
        }
        for rail in rail_groups(prj) {
            out.join(JumperKind::RAIL, rail.into_iter());
        }
        out
    }

    fn join(&mut self, code: &'static str, terminals: impl Iterator<Item = (String, String)>) {
        let n = self.joints.len();
        self.joints.push((code, n));
        for t in terminals {
            let on = self.on.entry(t).or_default();
            let met = on.first().map(|&j| self.joints[j].1);
            on.push(n);
            // Two joints on one terminal connect the terminals of both.
            if let Some(met) = met {
                let own = self.joints[n].1;
                self.joints.iter_mut().filter(|j| j.1 == own).for_each(|j| j.1 = met);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.joints.is_empty()
    }

    /// What these say about the connection points `pins` alone, numbered by the joints on them only.
    pub fn of_pins(&self, prj: &Project, pins: impl Iterator<Item = PinRef>) -> Joints {
        let mut out = Joints::default();
        for p in pins {
            if let Some(on) = self.of(prj, p) {
                let s = &prj.pages[p.page].symbols[p.sym];
                out.on.insert((s.tag.clone(), prj.terminal_key(s)), on.clone());
            }
        }
        let used: std::collections::BTreeSet<usize> = out.on.values().flatten().copied().collect();
        let used: Vec<usize> = used.into_iter().collect();
        let of = |j: usize| used.iter().position(|&u| self.joints[u].1 == self.joints[j].1).unwrap_or_default();
        out.joints = used.iter().map(|&j| (self.joints[j].0, of(j))).collect();
        out.on.values_mut().flatten().for_each(|j| *j = used.binary_search(j).unwrap_or_default());
        if out.joints.is_empty() && !self.is_empty() {
            // Without any joint the wires are chained in another way ([`Reached`]).
            out.joints.push((JumperKind::RAIL, 0));
        }
        out
    }

    fn of(&self, prj: &Project, p: PinRef) -> Option<&Vec<usize>> {
        let s = &prj.pages[p.page].symbols[p.sym];
        if self.is_empty() || !is_terminal(prj, s) {
            return None;
        }
        self.on.get(&(s.tag.clone(), prj.terminal_key(s)))
    }

    /// The terminals connected with the one of `p`, as a number they share.
    fn group(&self, prj: &Project, p: PinRef) -> Option<usize> {
        self.of(prj, p).and_then(|on| on.first()).map(|&j| self.joints[j].1)
    }

    /// The code of what connects the terminals of `a` and `b`: the joint both are on, else the
    /// first of `a` (two jumpers that meet at a terminal between them). `None`: not connected,
    /// or two points of one terminal.
    pub fn between(&self, prj: &Project, a: PinRef, b: PinRef) -> Option<&'static str> {
        let (on_a, on_b) = (self.of(prj, a)?, self.of(prj, b)?);
        let key = |p: PinRef| (&prj.pages[p.page].symbols[p.sym].tag, prj.terminal_key(&prj.pages[p.page].symbols[p.sym]));
        if key(a) == key(b) || self.group(prj, a) != self.group(prj, b) {
            return None;
        }
        on_a.iter().find(|j| on_b.contains(j)).or(on_a.first()).map(|&j| self.joints[j].0)
    }
}

/// The connection points a chain of wires has reached, those joined without a wire
/// ([`Joints`]) with each other from the start.
pub struct Reached {
    group: std::collections::HashMap<(usize, usize, usize), usize>,
}

impl Reached {
    pub fn new(prj: &Project, joints: &Joints, pairs: &[[PinRef; 2]]) -> Reached {
        let mut group = std::collections::HashMap::new();
        let mut first: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        for p in pairs.iter().flatten() {
            let n = group.len();
            let own = joints.group(prj, *p).map_or(n, |g| *first.entry(g).or_insert(n));
            group.entry((p.page, p.sym, p.pin)).or_insert(own);
        }
        Reached { group }
    }

    /// Adds the wire `pair`; whether its ends were not connected yet.
    pub fn add(&mut self, pair: &[PinRef; 2]) -> bool {
        let [Some(a), Some(b)] = pair.map(|p| self.group.get(&(p.page, p.sym, p.pin)).copied()) else { return true };
        self.group.values_mut().filter(|g| **g == b).for_each(|g| *g = a);
        a != b
    }
}

/// The terminals a jumper joins to others, by page and symbol index: those with the keys of
/// [`jumper_groups`], found in the same one walk of the pages, so that no key is looked up per terminal.
pub fn jumpered_terminals(prj: &Project) -> std::collections::HashSet<(usize, usize)> {
    let linked: std::collections::HashSet<&str> = prj.strips.iter().filter(|(_, d)| !d.links.is_empty()).map(|(s, _)| s.as_str()).collect();
    let mut out = std::collections::HashSet::new();
    if linked.is_empty() {
        return out;
    }
    let lists = terminals_where(prj, |tag| linked.contains(tag));
    for (strip, data) in prj.strips.iter().filter(|(_, d)| !d.links.is_empty()) {
        let list = lists.get(strip.as_str()).map_or(&[][..], Vec::as_slice);
        let keys: std::collections::HashSet<String> = chains_of(list, &data.links).into_iter().filter(|c| c.keys.len() > 1).flat_map(|c| c.keys).collect();
        out.extend(list.iter().filter(|t| keys.contains(&t.key)).map(|t| (t.page, t.sym)));
    }
    out
}

/// What is wrong with a link of a jumper (plan 2.21, decision 8).
#[derive(Clone, Debug, PartialEq)]
pub enum LinkProblem {
    /// An end is no terminal of the strip (deleted, on another strip, or not analysed): the key of
    /// the end that is one, if one is.
    Loose { key: Option<String>, ids: Vec<u64> },
    /// The links of a jumper run in a circle.
    Cycle { number: u32, ids: Vec<u64> },
    /// A terminal does not take the kind of its jumper (the attribute `jumper_kinds` of its point).
    Refused { key: String, kind: JumperKind, id: u64 },
}

/// The kinds of jumper connection point `point` of `s` takes (attribute `jumper_kinds`): those set
/// on it, for point 0 (the terminal as a whole) those of all its points; empty: any.
pub(crate) fn accepted_kinds(prj: &Project, s: &SymbolInst, point: u32) -> Vec<String> {
    let Some(def) = prj.symbol(&s.sym) else { return Vec::new() };
    let pins: Vec<usize> = match point {
        0 => (0..def.pins.len()).collect(),
        p => s.pin_of_point(p).into_iter().collect(),
    };
    pins.iter().filter_map(|&pin| s.point_value(&def, pin, "jumper_kinds")).flat_map(|v| v.split(',').map(|w| w.trim().to_ascii_lowercase()).filter(|w| !w.is_empty()).collect::<Vec<_>>()).collect()
}

/// The links of `strip` with an end that is no terminal of it, the jumpers whose links run in a
/// circle and the terminals that do not take the kind of their jumper.
pub fn link_problems(prj: &Project, strip: &str) -> Vec<LinkProblem> {
    let Some(data) = prj.strips.get(strip).filter(|d| !d.links.is_empty()) else { return Vec::new() };
    let list = terminals(prj, strip);
    let find = |id: u64| list.iter().find(|t| t.id == id);
    // An end in an inactive model option is away for now, not loose.
    let off = crate::model::jumper_links::switched_off_ids(prj);
    let loose = |id: u64| find(id).is_none() && !off.contains(&id);
    let mut out = Vec::new();
    for l in &data.links {
        let (a, b) = (find(l.a.symbol), find(l.b.symbol));
        if loose(l.a.symbol) || loose(l.b.symbol) {
            out.push(LinkProblem::Loose { key: a.or(b).map(|t| t.key.clone()), ids: [l.a.symbol, l.b.symbol].into_iter().filter(|id| find(*id).is_some()).collect() });
        }
    }
    for c in chains_of(&list, &data.links) {
        // A tree of n terminals has n-1 links: one more closes a circle.
        let links = c.links.iter().filter(|&&i| !data.links[i].is_lone()).count();
        if links >= c.ids.len() && c.ids.len() > 1 {
            out.push(LinkProblem::Cycle { number: c.number, ids: c.ids.clone() });
        }
        for &i in &c.links {
            let l = &data.links[i];
            for end in [l.a, l.b] {
                let Some(t) = find(end.symbol) else { continue };
                let kinds = accepted_kinds(prj, &prj.pages[t.page].symbols[t.sym], end.point);
                let refused = LinkProblem::Refused { key: t.key.clone(), kind: l.kind, id: t.id };
                if !kinds.is_empty() && !kinds.iter().any(|k| k == l.kind.code()) && !out.contains(&refused) {
                    out.push(refused);
                }
            }
        }
    }
    out
}

/// Whether strip `tag` has spare terminals, which are on no page.
pub(crate) fn has_spares(prj: &Project, tag: &str) -> bool {
    prj.strips.get(tag).is_some_and(|d| d.spares > 0)
}

/// A device is a terminal strip: it has terminals, if only spare ones, and no main function.
pub fn is_strip(prj: &Project, tag: &str) -> bool {
    if let Some(strip) = kept_strip(prj, tag, |k| k.is_strip) {
        return strip;
    }
    let funcs = || prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.tag == tag).filter_map(|s| prj.symbol(&s.sym).map(|d| (s.func(&d), s.box_role)));
    !funcs().any(|(f, role)| matches!(f, Func::Main { .. }) && role == DeviceBoxRole::Device) && (has_spares(prj, tag) || funcs().any(|(f, _)| matches!(f, Func::Terminal)))
}

/// Terminals of `number` placed one by one in the panel layout that the strip layout does not draw.
fn undrawn_panel_terminals(prj: &Project, tag: &str, number: &str, layout: &[Element]) -> usize {
    // A terminal placed by hand is named by its block, also one without a terminal on level 1.
    let blocks = layout.iter().filter_map(|e| match &e.kind {
        ElementKind::Terminal(l) | ElementKind::Spare(l) => Some(l.as_str()),
        _ => None,
    });
    let drawn: std::collections::BTreeSet<_> = layout.iter().flat_map(|e| e.designations()).chain(blocks).collect();
    prj.layout.enclosures.iter().flat_map(|e| &e.items)
        .filter(|i| i.kind == crate::model::panel::ItemKind::Device && i.tag == tag && i.part == number && !i.terminal.is_empty() && !drawn.contains(i.terminal.as_str()))
        .map(|i| i.terminal.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

/// How many terminals of strip `tag` with the blocks `layout` have the part `number`.
fn uses(prj: &Project, tag: &str, number: &str, layout: &[Element]) -> usize {
    layout.iter().filter(|e| matches!(e.kind, ElementKind::Terminal(_) | ElementKind::Spare(_)) && e.area.is_none() && e.part == number).count() + undrawn_panel_terminals(prj, tag, number, layout)
}

/// The parts a device is made of and how many of each, as the bill of materials counts
/// them: a terminal strip (`strip`, see [`is_strip`]) its terminal parts as often as its
/// layout uses them, its end brackets, end plates and jumpers (busbars in metres), other
/// devices each part once, times its count. `physical` names the parts an item or an
/// enclosure stands for already (left out unless the count is for the whole device).
pub fn device_parts(prj: &Project, tag: &str, strip: bool, physical: &dyn Fn(&str) -> bool) -> Vec<(String, f32)> {
    device_part_rows(prj, tag, strip, physical).into_iter().map(|(_, part, qty)| (part, qty)).collect()
}

/// [`device_parts`] with the id of the part reference each comes from, 0 for the end brackets,
/// end plates and jumpers of a terminal strip.
pub fn device_part_rows(prj: &Project, tag: &str, strip: bool, physical: &dyn Fn(&str) -> bool) -> Vec<(u64, String, f32)> {
    let rows = prj.devices.get(tag).map(|d| d.parts.as_slice()).unwrap_or_default();
    let mut out: Vec<(u64, String, f32)> = Vec::new();
    let layout = if strip { strip_layout(prj, tag) } else { Vec::new() };
    let jumpers = if strip { strip_jumpers(prj, tag) } else { Vec::new() };
    let mut accessories: Vec<&str> = layout.iter().filter(|e| matches!(e.kind, ElementKind::EndBracket | ElementKind::EndPlate)).map(|e| e.part.as_str()).collect();
    accessories.extend(jumpers.iter().filter(|j| !j.part.is_empty() && j.kind != JumperKind::Busbar).map(|j| j.part.as_str()));
    for j in jumpers.iter().filter(|j| !j.part.is_empty() && j.kind == JumperKind::Busbar) {
        out.push((0, j.part.clone(), j.length / 1000.0));
    }
    out.extend(accessories.iter().map(|p| (0, p.to_string(), 1.0)));
    // The parts of the areas, one each.
    let of_areas = layout.iter().filter(|e| e.area.is_some() && !e.further && !e.part.is_empty() && !physical(&e.part));
    out.extend(of_areas.map(|e| (0, e.part.clone(), 1.0)));
    for r in rows.iter().filter(|r| r.quantity() > 0) {
        if !r.total && physical(&r.number) {
            continue;
        }
        if !r.total && accessories.contains(&r.number.as_str()) {
            // Counted above, but not where an older project has it as the part of a terminal: once for each of those.
            let used = uses(prj, tag, &r.number, &layout);
            if used > 0 && !out.iter().any(|(row, part, _)| *row != 0 && *part == r.number) {
                out.push((r.id, r.number.clone(), used as f32));
            }
            continue;
        }
        // Terminal parts as often as the strip layout uses them (PE terminals their own part), other parts once.
        let used = uses(prj, tag, &r.number, &layout);
        let terminal_part = !layout.is_empty() && part_by_number(prj, &r.number).is_some_and(|p| is_terminal_part(&p));
        let per_device = if r.total { 1 } else if used > 0 || terminal_part { used } else { 1 };
        if per_device > 0 {
            out.push((r.id, r.number.clone(), (per_device * r.quantity() as usize) as f32));
        }
    }
    out
}

/// The part references of terminal strip `tag` (id, part number) that count per terminal but
/// that no terminal uses: [`device_part_rows`] leaves them out.
pub fn unused_terminal_parts(prj: &Project, tag: &str) -> Vec<(u64, String)> {
    let Some(data) = prj.devices.get(tag) else { return Vec::new() };
    let counted = |r: &&crate::parts::PartRef| !r.total && r.quantity() > 0 && part_by_number(prj, &r.number).is_some_and(|p| is_terminal_part(&p));
    if !data.parts.iter().any(|r| counted(&r)) || !is_strip(prj, tag) || strip_layout(prj, tag).is_empty() {
        return Vec::new();
    }
    let rows = device_part_rows(prj, tag, true, &|_| false);
    data.parts.iter().filter(counted).filter(|r| !rows.iter().any(|(row, part, _)| *row == r.id && *part == r.number)).map(|r| (r.id, r.number.clone())).collect()
}

/// Whether an item stands for device `tag` as a whole, not for one terminal or one of its parts.
fn is_whole(i: &crate::model::panel::PanelItem) -> bool {
    i.terminal.is_empty() && !i.single_part
}

/// Whether the terminals of `tag` are counted: it is a terminal strip, or one without a terminal in the schematic whose
/// terminals are placed one by one in the panel layout.
pub fn counts_terminals(prj: &Project, tag: &str) -> bool {
    let by_itself = |i: &crate::model::panel::PanelItem| i.kind == crate::model::panel::ItemKind::Device && i.tag == tag && !i.terminal.is_empty();
    is_strip(prj, tag) || (prj.layout.enclosures.iter().flat_map(|e| &e.items).any(by_itself) && terminals(prj, tag).is_empty())
}

/// The parts of terminal strip `tag` that are in enclosure `e`, as [`device_parts`] counts them, and the share of its
/// terminals there. Each terminal counts once: where it is placed by itself, otherwise where the strip is placed as a whole.
pub fn parts_in(prj: &Project, e: &crate::model::panel::Enclosure, tag: &str) -> (Vec<(String, f32)>, f32) {
    let items: Vec<(bool, &crate::model::panel::PanelItem)> = prj
        .layout
        .enclosures
        .iter()
        .flat_map(|o| o.items.iter().map(move |i| (o.id == e.id, i)))
        .filter(|(_, i)| i.kind == crate::model::panel::ItemKind::Device && i.tag == tag)
        .collect();
    // The blocks: part, designations (also the one naming the block alone) and whether it is placed by itself here.
    let layout = strip_layout(prj, tag);
    let mut blocks: Vec<(&str, Vec<&str>, Option<bool>)> = layout
        .iter()
        .filter_map(|b| match &b.kind {
            ElementKind::Terminal(l) | ElementKind::Spare(l) => Some((b.part.as_str(), std::iter::once(l.as_str()).chain(b.designations()).collect(), None)),
            _ => None,
        })
        .collect();
    for (here, i) in items.iter().filter(|(_, i)| !i.terminal.is_empty()) {
        // Several terminals may have one designation; a second level of a placed block is no further block.
        let named = |b: &(&str, Vec<&str>, Option<bool>)| b.1.contains(&i.terminal.as_str());
        match blocks.iter().position(|b| named(b) && b.2.is_none()) {
            Some(b) => blocks[b].2 = Some(*here),
            None if blocks.iter().any(named) => {}
            None => blocks.push((&i.part, vec![&i.terminal], Some(*here))),
        }
    }
    // An unnumbered terminal placed by itself is one of the blocks of its part.
    for (here, i) in items.iter().filter(|(_, i)| i.terminal.is_empty() && i.single_part) {
        if let Some(b) = blocks.iter_mut().find(|b| b.2.is_none() && b.0 == i.part) {
            b.2 = Some(*here);
        }
    }
    let whole = items.iter().any(|(_, i)| is_whole(i));
    // Without a whole placement the rest of the strip is with its first item.
    let rest_here = if whole { items.iter().any(|(here, i)| *here && is_whole(i)) } else { items.first().is_some_and(|(here, _)| *here) };
    let share = |part: Option<&str>| {
        let of = || blocks.iter().filter(|b| part.is_none_or(|p| p == b.0));
        let here = of().filter(|b| b.2.unwrap_or(whole && rest_here)).count();
        (of().count() > 0).then(|| here as f32 / of().count() as f32)
    };
    let rest = if rest_here { 1.0 } else { 0.0 };
    let parts = device_part_rows(prj, tag, true, &|_| false)
        .into_iter()
        .map(|(row, part, qty)| {
            let of_area = layout.iter().any(|b| b.area.is_some() && b.part == part);
            let share = share(Some(&part)).filter(|_| row != 0 || of_area).unwrap_or(rest);
            (part, qty * share)
        })
        .filter(|(_, qty)| *qty > 0.0)
        .collect();
    (parts, share(None).unwrap_or(rest))
}

/// The enclosure that has device `tag` already, when a further placement would have it twice: the device as a whole, or
/// its terminal `terminal` more often than the strip has one of that designation. An item without a tag is no device.
pub fn placed_in<'a>(prj: &'a Project, tag: &str, terminal: &str) -> Option<&'a str> {
    if tag.is_empty() {
        return None;
    }
    let mut placed = prj.layout.enclosures.iter().flat_map(|e| e.items.iter().map(move |i| (e.name.as_str(), i)));
    let of = |i: &crate::model::panel::PanelItem| i.kind == crate::model::panel::ItemKind::Device && i.tag == tag;
    if terminal.is_empty() {
        return placed.find(|(_, i)| of(i) && is_whole(i)).map(|(e, _)| e);
    }
    let there: Vec<&str> = placed.filter(|(_, i)| of(i) && i.terminal == terminal).map(|(e, _)| e).collect();
    let blocks = || strip_layout(prj, tag).iter().filter(|b| b.designations().contains(&terminal)).count();
    there.first().copied().filter(|_| there.len() >= blocks())
}
