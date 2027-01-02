//! The device / cross-reference index as queries (roadmap 2.4, `docs/architecture/queries.md`):
//! `page_index` reads one page and the symbols; [`IndexDb`] merges the pages in order, keeps the
//! merge and patches it with the pages that changed, naming the device tags that differ
//! (roadmap 2.41). [`Index::build`] stays as the legacy path the tests compare with.

use crate::changes::ChangeSet;
use super::{DeviceEntry, Index, Loc};
use crate::model::page_types::DeviceScope;
use crate::model::{Page, Project};
use crate::properties::device_role;
use crate::symbols::Func;
use crate::symlib::Symbols;
use openecraft_query::{Db, Durability, Error, Query};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Key of a page input: its hidden id, or its position for a project whose ids are
/// missing or repeated (old files). `(0, id)` or `(1, position)`.
type PageKey = (u32, u64);

/// A page as an input, with what the devices have on it (the types of the project decide):
/// equal when that is the same and it is the same copy or has the same content.
struct PageIn(Arc<Page>, DeviceScope);

impl PartialEq for PageIn {
    fn eq(&self, other: &Self) -> bool {
        self.1 == other.1 && (Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0)
    }
}

/// The symbols of the project as an input: equal for the same snapshot.
struct SymbolsIn(Symbols);

impl PartialEq for SymbolsIn {
    fn eq(&self, other: &Self) -> bool {
        self.0.same_snapshot(&other.0)
    }
}

/// What one page adds to the index; `Loc::page` is 0 here, the merge sets the position,
/// so moving a page in the list does not recompute it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageIndex {
    devices: BTreeMap<String, DeviceEntry>,
    interruptions: BTreeMap<String, Vec<Loc>>,
    star_sources: BTreeMap<String, Vec<Loc>>,
    cable_lines: BTreeMap<String, Vec<Loc>>,
}

static PAGE_INDEX: Query<PageKey, PageIndex> = Query { name: "page_index", run: page_index };

fn page_index(db: &Db, key: PageKey) -> Result<PageIndex, Error> {
    let page = db.input::<_, PageIn>("page", &key)?;
    let symbols = db.input::<_, SymbolsIn>("symbols", &())?;
    let (page, scope) = (&page.0, page.1);
    let mut idx = PageIndex::default();
    if scope == DeviceScope::Nothing {
        return Ok(idx);
    }
    if scope == DeviceScope::Functions {
        for (tag, loc) in super::cable_lines(page) {
            idx.cable_lines.entry(tag.to_string()).or_default().push(loc);
        }
    }
    for s in &page.symbols {
        let Some(def) = symbols.0.get(&s.sym) else { continue };
        let loc = Loc { page: 0, sym_id: s.id, pos: s.pos };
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
    Ok(idx)
}

/// The pages merged in order: what `Index::build` gives.
fn merge(parts: &[Arc<PageIndex>]) -> Index {
    let mut idx = Index::default();
    for (pi, part) in parts.iter().enumerate() {
        add_page(&mut idx, pi, part, None);
    }
    // Same order as `Index::build`.
    for dev in idx.devices.values_mut() {
        dev.sort_by_place();
    }
    idx
}

/// Adds what `part` holds as the page at `pi`, all of it or only the device `only`. The page's own
/// entries go after those of the pages before it: the merge adds them in order, a patch puts them
/// in their place ([`splice`]).
fn add_page(idx: &mut Index, pi: usize, part: &PageIndex, only: Option<&str>) {
    let at = |l: &Loc| Loc { page: pi, ..*l };
    if only.is_none() {
        for (name, locs) in &part.interruptions {
            idx.interruptions.entry(name.clone()).or_default().extend(locs.iter().map(at));
        }
        for (name, locs) in &part.star_sources {
            idx.star_sources.entry(name.clone()).or_default().extend(locs.iter().map(at));
        }
        for (tag, locs) in &part.cable_lines {
            idx.cable_lines.entry(tag.clone()).or_default().extend(locs.iter().map(at));
        }
    }
    for (tag, d) in part.devices.iter().filter(|(t, _)| only.is_none_or(|o| o == t.as_str())) {
        let e = idx.devices.entry(tag.clone()).or_default();
        e.mains.extend(d.mains.iter().map(at));
        e.auxs.extend(d.auxs.iter().map(at));
        e.others.extend(d.others.iter().map(at));
        e.plc_points.extend(d.plc_points.iter().map(at));
        e.overviews.extend(d.overviews.iter().map(at));
        e.boxes.extend(d.boxes.iter().map(at));
    }
}

/// Replaces the entries of page `pi` in `v`, which is ordered by page, with `new`.
fn splice<T>(v: &mut Vec<T>, page: impl Fn(&T) -> usize, pi: usize, new: impl IntoIterator<Item = T>) {
    let start = v.partition_point(|x| page(x) < pi);
    let end = start + v[start..].iter().take_while(|x| page(x) == pi).count();
    v.splice(start..end, new);
}

/// Replaces in the map entry `key` the entries of page `pi` with `new`; an entry left empty goes.
fn patch_entry<T>(map: &mut BTreeMap<String, Vec<T>>, key: &str, page: impl Fn(&T) -> usize, pi: usize, new: Vec<T>) {
    let v = map.entry(key.to_string()).or_default();
    splice(v, page, pi, new);
    if v.is_empty() {
        map.remove(key);
    }
}

/// The keys of either map, once each.
fn both<T>(a: &BTreeMap<String, T>, b: &BTreeMap<String, T>) -> BTreeSet<String> {
    a.keys().chain(b.keys()).cloned().collect()
}

/// Changes the merged `idx` from the page at `pi` as `old` to it as `new`; adds the tags whose
/// entries differ to `tags`.
fn patch(idx: &mut Index, pi: usize, old: &PageIndex, new: &PageIndex, tags: &mut BTreeSet<String>) {
    let at = |l: &Loc| Loc { page: pi, ..*l };
    for name in &both(&old.interruptions, &new.interruptions) {
        if old.interruptions.get(name) != new.interruptions.get(name) {
            let locs = new.interruptions.get(name).into_iter().flatten().map(at).collect();
            patch_entry(&mut idx.interruptions, name, |l| l.page, pi, locs);
        }
    }
    for name in &both(&old.star_sources, &new.star_sources) {
        if old.star_sources.get(name) != new.star_sources.get(name) {
            let locs = new.star_sources.get(name).into_iter().flatten().map(at).collect();
            patch_entry(&mut idx.star_sources, name, |l| l.page, pi, locs);
        }
    }
    for tag in &both(&old.cable_lines, &new.cable_lines) {
        if old.cable_lines.get(tag) != new.cable_lines.get(tag) {
            let locs = new.cable_lines.get(tag).into_iter().flatten().map(at).collect();
            patch_entry(&mut idx.cable_lines, tag, |l| l.page, pi, locs);
        }
    }
    for tag in &both(&old.devices, &new.devices) {
        if old.devices.get(tag) == new.devices.get(tag) {
            continue;
        }
        tags.insert(tag.clone());
        let d = new.devices.get(tag).cloned().unwrap_or_default();
        let e = idx.devices.entry(tag.clone()).or_default();
        let page = |l: &Loc| l.page;
        splice(&mut e.mains, page, pi, d.mains.iter().map(at));
        splice(&mut e.auxs, page, pi, d.auxs.iter().map(at));
        splice(&mut e.others, page, pi, d.others.iter().map(at));
        splice(&mut e.plc_points, page, pi, d.plc_points.iter().map(at));
        splice(&mut e.overviews, page, pi, d.overviews.iter().map(at));
        splice(&mut e.boxes, page, pi, d.boxes.iter().map(at));
        e.sort_by_place();
        if *e == DeviceEntry::default() {
            idx.devices.remove(tag);
        }
    }
}

/// The merge [`IndexDb`] keeps: the pages it was made of, in order, and the index.
#[derive(Clone, Default)]
struct Merged {
    keys: Vec<PageKey>,
    parts: Vec<Arc<PageIndex>>,
    index: Index,
    symbols: Option<Symbols>,
}

/// The query database of the index and the copies of the pages it was fed. A clone is a
/// snapshot: it keeps the inputs and the results and goes on on its own.
#[derive(Default, Clone)]
pub struct IndexDb {
    db: Db,
    pages: BTreeMap<PageKey, (Arc<Page>, DeviceScope)>,
    /// Pages the last build compared with the ones held.
    compared: usize,
    /// How many times the index was built, for tests that count the work of idle frames.
    builds: usize,
    merged: Option<Merged>,
    /// The tags whose entries the last build changed; `None`: all may have.
    changed: Option<BTreeSet<String>>,
    /// How many builds merged all pages.
    merges: usize,
}

impl IndexDb {
    /// The index of `prj`; only the pages that differ from the last call are read again.
    pub fn build(&mut self, prj: &Project) -> Index {
        self.build_changed(prj, None)
    }

    /// Like [`IndexDb::build`] for a project that differs from the last one by `changes`
    /// only: a page they do not name is not compared, the symbol table only when they
    /// name more than pages. `None`: compare everything. An index of an earlier call that is still held
    /// makes the pages that changed copy it whole: give it up first.
    pub fn build_changed(&mut self, prj: &Project, changes: Option<&ChangeSet>) -> Index {
        self.compared = 0;
        self.builds += 1;
        let mut set: Vec<(usize, PageKey)> = Vec::new();
        let ids: std::collections::BTreeSet<u64> = prj.pages.iter().map(|p| p.id).collect();
        let keyed = ids.len() == prj.pages.len() && !ids.contains(&0);
        let keys: Vec<PageKey> = prj.pages.iter().enumerate().map(|(i, p)| if keyed { (0, p.id) } else { (1, i as u64) }).collect();
        // A removed page (or one whose key changed) takes its input and its results along.
        let live: std::collections::BTreeSet<PageKey> = keys.iter().copied().collect();
        let gone: Vec<PageKey> = self.pages.keys().filter(|k| !live.contains(*k)).copied().collect();
        self.db.remove_inputs("page", &gone);
        self.pages.retain(|k, _| live.contains(k));
        let mut symbols = None;
        if changes.is_none_or(ChangeSet::beyond_pages) {
            let table = prj.symbol_table();
            symbols = Some(table.clone());
            self.db.set_input("symbols", &(), SymbolsIn(table), Durability::High);
        }
        for (pi, (key, page)) in keys.iter().zip(prj.pages.as_arcs()).enumerate() {
            // The type of a page that did not change may have: its scope is looked at every time.
            let scope = prj.device_scope(page);
            let held = self.pages.get(key);
            let kept = match held {
                Some(_) if changes.is_some_and(|c| !c.page_may_differ(page.id)) => true,
                held => {
                    self.compared += 1;
                    held.is_some_and(|(have, _)| Arc::ptr_eq(have, page) || have == page)
                }
            };
            let copy = match held {
                Some((_, had)) if kept && *had == scope => continue,
                Some((have, _)) if kept => have.clone(),
                _ => page.clone(),
            };
            self.pages.insert(*key, (copy.clone(), scope));
            self.db.set_input("page", key, PageIn(copy, scope), Durability::Low);
            set.push((pi, *key));
        }
        let get = |key: PageKey| self.db.get(&PAGE_INDEX, key).expect("the index queries read inputs that are set and are not cancelled");
        // `Loc::page` is a position: another list of pages (or other symbols, which may change any page) merges in full.
        let same_symbols = |m: &Merged| symbols.as_ref().is_none_or(|s| m.symbols.as_ref().is_some_and(|h| h.same_snapshot(s)));
        match self.merged.as_mut().filter(|m| m.keys == keys && same_symbols(m)) {
            Some(m) => {
                let mut tags = BTreeSet::new();
                for (pi, key) in set {
                    let new = get(key);
                    let old = std::mem::replace(&mut m.parts[pi], new.clone());
                    if !Arc::ptr_eq(&old, &new) && *old != *new {
                        patch(&mut m.index, pi, &old, &new, &mut tags);
                    }
                }
                self.changed = Some(tags);
                m.index.clone()
            }
            None => {
                let parts: Vec<Arc<PageIndex>> = keys.iter().map(|k| get(*k)).collect();
                let index = merge(&parts);
                let symbols = symbols.or_else(|| self.merged.take().and_then(|m| m.symbols));
                self.merges += 1;
                self.changed = None;
                let out = index.clone();
                self.merged = Some(Merged { keys, parts, index, symbols });
                out
            }
        }
    }

    /// The device tags whose entries the last build changed (added, removed or placed otherwise);
    /// `None`: it merged all pages, any tag may differ.
    pub fn changed_tags(&self) -> Option<&BTreeSet<String>> {
        self.changed.as_ref()
    }

    /// How many builds merged all pages (the first one, another list of pages, other symbols).
    pub fn merges(&self) -> usize {
        self.merges
    }

    /// How many times the index was built ([`IndexDb::build`], [`IndexDb::build_changed`]).
    pub fn builds(&self) -> usize {
        self.builds
    }

    /// Pages the last [`IndexDb::build`] compared with the ones held.
    pub fn compared(&self) -> usize {
        self.compared
    }

    /// How often the query of this name ran (`page_index`), for tests.
    pub fn recomputed(&self, query: &str) -> usize {
        self.db.recomputed(query)
    }

    /// The inputs and the results the database holds.
    pub fn entries(&self) -> (usize, usize) {
        (self.db.inputs(), self.db.memos())
    }
}
