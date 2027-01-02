//! Device / cross-reference index of a project.

use crate::geom::P;
use crate::model::page_types::DeviceScope;
use crate::model::{natural_cmp, InterruptionMode, Page, Project, SymbolInst};
use crate::properties::{by_place, device_role, DeviceRole};
use crate::symbols::{Func, PinKind};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Weak;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loc {
    pub page: usize,
    pub sym_id: u64,
    pub pos: P,
}

impl Loc {
    /// Complete cross reference, e.g. `/3.4` or `=A1+CAB1&EFS/3.4`.
    pub fn reference(&self, prj: &Project) -> String {
        let page = &prj.pages[self.page];
        format!("{}{}", prj.page_designation(page), crate::frame::reference(prj, self.page, self.pos))
    }

    /// Cross reference as shown on page `from` ([`crate::properties::position_from`]).
    pub fn reference_from(&self, prj: &Project, from: usize) -> String {
        crate::properties::position_from(prj, self.page, self.pos, from)
    }

    /// Schematic order: page, column, top to bottom, left to right.
    pub fn order(&self, prj: &Project) -> (usize, usize, i64, i64) {
        self.order_in(&crate::frame::page_frame(prj, self.page))
    }

    /// [`Loc::order`] with the frame of its page.
    fn order_in(&self, frame: &crate::frame::PlotFrame) -> (usize, usize, i64, i64) {
        let col = frame.column_index(self.pos);
        (self.page, col, (self.pos.y * 10.0) as i64, (self.pos.x * 10.0) as i64)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceEntry {
    pub mains: Vec<Loc>,
    pub auxs: Vec<Loc>,
    /// Terminals, PLC points (no main / aux relation).
    pub others: Vec<Loc>,
    /// The PLC points among `others`: the main function of their card (a PLC box)
    /// lists them and they refer to it.
    pub plc_points: Vec<Loc>,
    /// Single-line / overview representations.
    pub overviews: Vec<Loc>,
    /// Device boxes extending the device or showing its connection points.
    pub boxes: Vec<Loc>,
}

impl DeviceEntry {
    /// Sorts the aux functions and PLC points by page and position, for a stable
    /// contact image and list of references.
    pub(crate) fn sort_by_place(&mut self) {
        for locs in [&mut self.auxs, &mut self.plc_points] {
            locs.sort_by(|a, b| by_place((a.page, a.pos.x, a.pos.y), (b.page, b.pos.x, b.pos.y)));
        }
    }

    /// Adds a symbol of the device.
    pub(crate) fn add(&mut self, role: DeviceRole, loc: Loc) {
        match role {
            DeviceRole::Main => self.mains.push(loc),
            DeviceRole::Aux => self.auxs.push(loc),
            DeviceRole::Plc => {
                self.others.push(loc);
                self.plc_points.push(loc);
            }
            DeviceRole::Other => self.others.push(loc),
            DeviceRole::Overview => self.overviews.push(loc),
            DeviceRole::Box => self.boxes.push(loc),
        }
    }
}

/// Interruption point (symbol id) -> (symbol index, pin) of the connection point its
/// conductor lands on, for one page.
pub(crate) type Landings = HashMap<u64, (usize, usize)>;

/// The placed pins of a plug by designation, with what each is.
pub(crate) type PlugPins = HashMap<String, Vec<(Loc, PinKind)>>;

/// What was worked out so far, by page or tag. A cache of what the project
/// gives: it takes no part in comparison, and a clone starts empty.
#[derive(Debug)]
pub(crate) struct Cache<K, V>(pub(crate) std::sync::Mutex<HashMap<K, V>>);

impl<K, V> Default for Cache<K, V> {
    fn default() -> Self {
        Cache(Default::default())
    }
}

impl<K, V> Clone for Cache<K, V> {
    fn clone(&self) -> Self {
        Cache::default()
    }
}

impl<K, V> PartialEq for Cache<K, V> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// The pages that hold symbols of a device, by its tag; a page is read again when it changed, which its address tells
/// (as [`crate::model::connection::KeptPages`]). The indices an [`IndexDb`] builds from page changes share it, so
/// that a drag, which builds one in every frame, reads one page. It takes no part in comparison.
#[derive(Clone, Default)]
pub(crate) struct TagPages(std::sync::Arc<std::sync::Mutex<TagsRead>>);

#[derive(Default)]
struct TagsRead {
    /// Each page as read and its tags.
    pages: Vec<(Weak<Page>, BTreeSet<String>)>,
    on: HashMap<String, BTreeSet<usize>>,
}

impl TagsRead {
    fn forget(&mut self, page: usize, tags: BTreeSet<String>) {
        for tag in tags {
            if let Some(on) = self.on.get_mut(&tag) {
                on.remove(&page);
            }
        }
    }
}

impl TagPages {
    /// The indices of the pages of `prj` with a symbol of the tag `tag`, in their order.
    fn of(&self, prj: &Project, tag: &str) -> Vec<usize> {
        let mut read = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let pages = prj.pages.as_arcs();
        while read.pages.len() > pages.len() {
            let (_, tags) = read.pages.pop().unwrap_or_default();
            let page = read.pages.len();
            read.forget(page, tags);
        }
        for (i, page) in pages.iter().enumerate() {
            if read.pages.get(i).is_some_and(|(of, _)| std::ptr::eq(of.as_ptr(), std::sync::Arc::as_ptr(page))) {
                continue;
            }
            let tags: BTreeSet<String> = page.symbols.iter().map(|s| s.tag.clone()).collect();
            let now = (std::sync::Arc::downgrade(page), tags.clone());
            if i < read.pages.len() {
                let (_, was) = std::mem::replace(&mut read.pages[i], now);
                read.forget(i, was);
            } else {
                read.pages.push(now);
            }
            tags.into_iter().for_each(|tag| _ = read.on.entry(tag).or_default().insert(i));
        }
        read.on.get(tag).map(|on| on.iter().copied().collect()).unwrap_or_default()
    }
}

impl std::fmt::Debug for TagPages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TagPages")
    }
}

impl PartialEq for TagPages {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// A map of the index, shared by its clones and copied by the first write while another one holds it: an [`IndexDb`]
/// keeps the index it hands out, and a drag has one built in every frame.
#[derive(Clone, Default, PartialEq)]
pub struct Shared<T>(std::sync::Arc<T>);

impl<T> std::ops::Deref for Shared<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> std::ops::DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        std::sync::Arc::make_mut(&mut self.0)
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Shared<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Index {
    pub devices: Shared<BTreeMap<String, DeviceEntry>>,
    pub interruptions: Shared<BTreeMap<String, Vec<Loc>>>,
    /// The sources of stars among them ([`crate::references::star_source`]), by name.
    pub star_sources: Shared<BTreeMap<String, Vec<Loc>>>,
    /// The definition lines of each cable by its tag, in the order of the pages: `sym_id` is the
    /// line, `pos` its left end (see [`crate::references::cable_lines`]).
    pub cable_lines: Shared<BTreeMap<String, Vec<Loc>>>,
    /// Where the conductors of the interruption points of a page land, filled when a
    /// cross reference text asks for it: page -> symbol id -> (symbol index, pin)
    /// (see [`crate::references::landing`]).
    pub(crate) landings: Cache<usize, Landings>,
    /// The pins of the plugs a counterpart refers to, by the tag of the plug (see [`crate::references`]).
    pub(crate) plug_pins: Cache<String, PlugPins>,
    /// The pages of each tag, read when a contact image asks for them ([`Index::pages_of`]).
    tag_pages: TagPages,
}

/// The cable definition lines of `page` with the tags of their cables, `Loc::page` 0.
pub(crate) fn cable_lines(page: &Page) -> impl Iterator<Item = (&str, Loc)> {
    page.cable_defs.iter().filter(|d| !d.cable.is_empty()).map(|d| {
        let pos = if (d.b.x, d.b.y) < (d.a.x, d.a.y) { d.b } else { d.a };
        (d.cable.as_str(), Loc { page: 0, sym_id: d.id, pos })
    })
}

impl Index {
    pub fn build(prj: &Project) -> Index {
        crate::references::install();
        Self::collect(prj, |_| true, true)
    }

    /// The index with the functions of one device alone, for a single question about it.
    pub fn of_device(prj: &Project, tag: &str) -> Index {
        Self::collect(prj, |s| s.tag == tag, false)
    }

    fn collect(prj: &Project, wanted: impl Fn(&SymbolInst) -> bool, lines: bool) -> Index {
        let mut idx = Index::default();
        for (pi, page) in prj.pages.iter().enumerate() {
            // Of a schematic or overview page that is not analysed only the single-line
            // representations belong to the devices.
            let scope = prj.device_scope(page);
            if scope == DeviceScope::Nothing {
                continue;
            }
            if scope == DeviceScope::Functions {
                for (tag, loc) in cable_lines(page).filter(|_| lines) {
                    idx.cable_lines.entry(tag.to_string()).or_default().push(Loc { page: pi, ..loc });
                }
            }
            for s in page.symbols.iter().filter(|s| wanted(s)) {
                let Some(def) = prj.symbol(&s.sym) else { continue };
                let loc = Loc { page: pi, sym_id: s.id, pos: s.pos };
                if s.func(&def) == Func::Interruption {
                    if scope == DeviceScope::Functions {
                        idx.interruptions.entry(s.interruption_key()).or_default().push(loc);
                        if crate::references::star_source(s) {
                            idx.star_sources.entry(s.interruption_key()).or_default().push(loc);
                        }
                    }
                } else if let Some(role) = device_role(scope, &def, s) {
                    idx.devices.entry(s.tag.clone()).or_default().add(role, loc);
                }
            }
        }
        for dev in idx.devices.values_mut() {
            dev.sort_by_place();
        }
        idx
    }

    /// The indices of the pages of `prj` with a symbol of the tag `tag`, in their order, whatever changed since the
    /// index was built.
    pub fn pages_of(&self, prj: &Project, tag: &str) -> Vec<usize> {
        self.tag_pages.of(prj, tag)
    }

    /// The counterparts an interruption point refers to (see [`InterruptionMode`]), in
    /// schematic order. A name with a source of a star is a star: the source refers to all points that are none, the
    /// others to the source, or to each of several.
    pub fn interruption_targets(&self, prj: &Project, name: &str, me: u64) -> Vec<Loc> {
        let Some(locs) = self.interruptions.get(name) else { return Vec::new() };
        let mut all: Vec<Loc> = locs.clone();
        all.sort_by_key(|l| l.page);
        let Some(mine) = all.iter().find(|l| l.sym_id == me).map(|l| l.page) else { return Vec::new() };
        if let Some(sources) = self.star_sources.get(name) {
            let source = |l: &Loc| sources.iter().any(|s| s.sym_id == l.sym_id);
            let of_source = sources.iter().any(|s| s.sym_id == me);
            all.retain(|l| source(l) != of_source);
            sort_pages(prj, &mut all, |_| true);
            return all;
        }
        let first = all[0].page;
        let (before, after) = (all.iter().rev().find(|l| l.page < mine).map(|l| l.page), all.iter().find(|l| l.page > mine).map(|l| l.page));
        // The order within a page reads its frame: a potential runs over every page, so only the pages the
        // counterparts are taken from are put in order.
        let taken = |page: usize| match prj.xref.interruptions {
            InterruptionMode::All => true,
            InterruptionMode::Star => page == first || mine == first,
            InterruptionMode::Pairs | InterruptionMode::Chain => page == mine || Some(page) == before || Some(page) == after,
        };
        sort_pages(prj, &mut all, taken);
        let Some(at) = all.iter().position(|l| l.sym_id == me) else { return Vec::new() };
        match prj.xref.interruptions {
            InterruptionMode::All => all.into_iter().filter(|l| l.sym_id != me).collect(),
            InterruptionMode::Star if at == 0 => all.into_iter().skip(1).collect(),
            InterruptionMode::Star => vec![all[0]],
            InterruptionMode::Pairs => {
                let partner = if at % 2 == 0 { at + 1 } else { at - 1 };
                all.get(partner).copied().into_iter().collect()
            }
            InterruptionMode::Chain => chain_targets(prj, &all, at).0,
        }
    }

    /// Device tags in natural order.
    pub fn sorted_tags(&self) -> Vec<&String> {
        let mut v: Vec<&String> = self.devices.keys().collect();
        v.sort_by(|a, b| natural_cmp(a, b));
        v
    }
}

/// Puts the points `all`, sorted by page, in schematic order on each page that is `taken`.
fn sort_pages(prj: &Project, all: &mut [Loc], taken: impl Fn(usize) -> bool) {
    for on_page in all.chunk_by_mut(|a, b| a.page == b.page).filter(|c| c.len() > 1 && taken(c[0].page)) {
        let frame = crate::frame::page_frame(prj, on_page[0].page);
        on_page.sort_by_cached_key(|l| l.order_in(&frame));
    }
}

/// From page to page ([`InterruptionMode::Chain`]): the points of one name `all`, in schematic order, that the
/// point `at` refers to, and whether they run the other way. The points of the first page go on and those of the
/// last page come from before, whatever their arrows, unless that page has points of both directions; the others go
/// as [`outgoing`] says, and one that goes on from the last page has no counterpart yet. A point goes on to the
/// next page of the name (comes from the previous one) and refers to the points there that come in (go out), or to
/// all points there when none does (`false`). On one page the points refer to each other.
pub fn chain_targets(prj: &Project, all: &[Loc], at: usize) -> (Vec<Loc>, bool) {
    let mut pages: Vec<usize> = all.iter().map(|l| l.page).collect();
    pages.dedup();
    let (first, last) = (pages[0], pages[pages.len() - 1]);
    if first == last {
        return (all.iter().filter(|l| l.sym_id != all[at].sym_id).copied().collect(), true);
    }
    let both = |page: usize| {
        let mut there = all.iter().filter(|l| l.page == page).map(|l| outgoing(prj, l));
        there.next().is_some_and(|one| there.any(|other| other != one))
    };
    let (first_both, last_both) = (both(first), both(last));
    let goes_on = |l: &Loc| match l.page {
        page if page == first && !first_both => true,
        page if page == last && !last_both => false,
        _ => outgoing(prj, l),
    };
    let forward = goes_on(&all[at]);
    let k = pages.iter().position(|p| *p == all[at].page).unwrap_or_default();
    let next = if forward { pages.get(k + 1) } else { k.checked_sub(1).map(|k| &pages[k]) };
    let Some(&page) = next else { return (Vec::new(), true) };
    let there: Vec<Loc> = all.iter().filter(|l| l.page == page).copied().collect();
    let ends: Vec<Loc> = there.iter().filter(|l| goes_on(l) != forward).copied().collect();
    if ends.is_empty() { (there, false) } else { (ends, true) }
}

/// Does the conductor of an interruption point go on at a later page? As its property
/// [`crate::references::DIRECTION_PROPERTY`] says, else when its arrow runs to the right
/// or down.
pub fn outgoing(prj: &Project, l: &Loc) -> bool {
    let Some(s) = prj.pages[l.page].symbols.iter().find(|s| s.id == l.sym_id) else { return true };
    if let Some(out) = crate::references::chain_direction(prj, s) {
        return out;
    }
    let Some(def) = prj.symbol(&s.sym) else { return true };
    let (_, dir) = def.arrow(s.pos, s.rot, s.mirror);
    if dir.x.abs() > dir.y.abs() { dir.x > 0.0 } else { dir.y > 0.0 }
}

pub mod query;
pub use query::IndexDb;

#[cfg(test)]
mod tests;
