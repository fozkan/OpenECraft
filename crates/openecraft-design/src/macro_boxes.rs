//! Macro boxes (in the spirit of EPLAN's macro boxes and "update macros"): a window
//! macro placed on a page remembers its macro, variant, placeholder values and items.
//! When the macro changes in the library, the placed copies are updated (their items
//! replaced by the new content at the same place); a box edited on the page can be
//! saved back into the library.

use crate::engine::PROJECT;
use crate::geom::{p, R};
use crate::issue::{Issue, Severity};
use crate::issue;
use crate::macro_class::{MacroClassExt, Placed};
use crate::macros::{Macro, MacroExt, MacroLibrary, MacroRepresentation};
use crate::model::macro_class::{Child, ChildKind, Children, Values};
use crate::model::{Page, Project};
use crate::ops::{self, Clip};
use crate::routing;
pub use crate::model::macro_box::{MacroBox, MadeBy};
pub use change::{Changed, Keep, Overwritten};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};

pub mod by_hand;
mod change;

/// FNV-1a fingerprint of a macro's content (its clip as JSON).
pub fn fingerprint(clip: &Clip) -> u64 {
    hash(&serde_json::to_string(clip).unwrap_or_default())
}

fn hash(json: &str) -> u64 {
    json.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// The fingerprint of what a box of `m` depends on: its items and, for one with parameters,
/// those too with all its variants and the drawing of the further type asked for.
fn source(m: &Macro) -> u64 {
    if !m.is_class() {
        return fingerprint(&m.clip);
    }
    let whole = (&m.clip, &m.variant, &m.variants, &m.parameters, &m.bindings, &m.combinations, &m.children, m.further());
    let mut json = serde_json::to_string(&whole).unwrap_or_default();
    if !m.components.is_empty() {
        json.push_str(&serde_json::to_string(&m.components).unwrap_or_default());
    }
    // A symbol of an older DXF import counts by its key of today: the project repairs the macro it keeps, the library does not.
    hash(&json.replace("\"dxf_", "\"user:dxf:"))
}

/// The macro of a box as every insertion by name finds it ([`crate::macros::find`]), as the box has it ([`of_box`]).
fn library_macro(prj: &Project, lib: &MacroLibrary, b: &MacroBox) -> Option<Macro> {
    of_box(crate::macros::find(prj, lib, &b.name)?, &b.variant, b)
}

/// The macro `m` with the drawing `variant` ("": its own) as the representation type the box `b` shows.
fn of_box(m: &Macro, variant: &str, b: &MacroBox) -> Option<Macro> {
    let m = if variant.is_empty() { m.clone() } else { m.with_variant(variant)? };
    if b.representation.is_empty() { Some(m) } else { m.as_representation(&b.representation) }
}

/// Places a window macro at `at` on a page, records the box and draws the automatic
/// connections of its items ([`connect`]); returns the ids of the placed items. Refused for
/// values the macro does not take ([`MacroClassExt::placed`]).
pub fn place(prj: &mut Project, page_i: usize, m: &Macro, values: &BTreeMap<String, String>, at: crate::geom::P) -> Result<BTreeSet<u64>, String> {
    let clip = m.placed(prj, values)?.clip;
    crate::macros::import_properties(prj, m, false);
    let ids = ops::paste(prj, page_i, &clip, at);
    let id = record(prj, page_i, m, values, &ids);
    connect(prj, page_i, id, m, &ids, false);
    Ok(ids)
}

/// Draws the automatic connections between the items `ids` placed from `m` when it has
/// them ([`Macro::autoconnect`]) and adds the wires to its box `id`; with `page`, the
/// connection points still free are then also connected with the rest of the page (those
/// wires are not part of the box). Returns the number of wires drawn.
pub fn connect(prj: &mut Project, page_i: usize, id: u64, m: &Macro, ids: &BTreeSet<u64>, page: bool) -> usize {
    if !m.autoconnect {
        return 0;
    }
    let own = routing::apply_autoconnect_to(prj, page_i, ids, Some(ids));
    let n = own.len();
    if let Some(b) = prj.pages[page_i].macro_boxes.iter_mut().find(|b| b.id == id) {
        b.items.extend(own);
    }
    n + if page { routing::apply_autoconnect(prj, page_i, ids) } else { 0 }
}

/// Records a box for items placed from a macro, which the project keeps if it has parameters
/// ([`crate::macros::keep`]).
pub fn record(prj: &mut Project, page_i: usize, m: &Macro, values: &BTreeMap<String, String>, ids: &BTreeSet<u64>) -> u64 {
    let id = prj.new_id();
    let children = if m.is_class() { m.placed(prj, values).map(|p| children_on(&prj.pages[page_i], ids, &p.clip, &p.children)).unwrap_or_default() } else { Children::new() };
    prj.pages[page_i].macro_boxes.push(MacroBox { id, items: ids.iter().copied().collect(), children, ..boxed(m, values) });
    crate::macros::keep(prj, m);
    id
}

/// The items `ids` of `page` by the keys `children` of the items of `clip` they were just pasted from: a paste adds
/// the symbols and the texts in their order.
fn children_on(page: &Page, ids: &BTreeSet<u64>, clip: &Clip, children: &Children) -> Children {
    let symbols: Vec<u64> = page.symbols.iter().map(|s| s.id).filter(|id| ids.contains(id)).collect();
    let texts: Vec<u64> = page.texts.iter().map(|t| t.id).filter(|id| ids.contains(id)).collect();
    if (symbols.len(), texts.len()) != (clip.symbols.len(), clip.texts.len()) {
        return Children::new();
    }
    let on_page = |c: &Child| match c.kind {
        ChildKind::Symbol => clip.symbols.iter().position(|s| s.id == c.item).map(|i| symbols[i]),
        ChildKind::Text => clip.texts.iter().position(|t| t.id == c.item).map(|i| texts[i]),
    };
    children.iter().filter_map(|(key, c)| Some((key.clone(), Child { kind: c.kind, item: on_page(c)? }))).collect()
}

/// The box of `m` with `values`, without id and items.
fn boxed(m: &Macro, values: &BTreeMap<String, String>) -> MacroBox {
    let (variant, representation) = if m.is_class() { (&m.wanted, &m.shown) } else { (&m.variant, &m.representation) };
    MacroBox { name: m.name.clone(), variant: variant.clone(), representation: representation.clone(), values: given(m, values), source: source(m), ..Default::default() }
}

/// What a box of `m` keeps of `values`: of a macro with parameters the values given, not those that follow; a blank
/// parameter is none given. A blank placeholder stays, or its name would be shown.
fn given(m: &Macro, values: &Values) -> Values {
    let mut values = values.clone();
    if m.is_class() {
        let parameters = m.parameter_list();
        values.retain(|k, v| !v.trim().is_empty() || !parameters.iter().any(|p| p.name == *k));
    }
    values
}

/// The box of a page generated by `by` from the page macro `m`, without id and items. It holds the
/// values the macro reads, and its fingerprint covers the page description too.
pub fn of_page(m: &Macro, values: &BTreeMap<String, String>, by: MadeBy) -> MacroBox {
    let b = boxed(m, &m.values_read(values));
    MacroBox { source: hash(&format!("{} {}", b.source, m.page_description)), made_by: Some(by), ..b }
}

/// The children of the box of a page that was just filled with `placed`, which gave it `items`: also those of a macro
/// without parameters, so that a newer one of it finds its symbols again.
pub fn children_of_page(page: &Page, items: &[u64], placed: &Placed) -> Children {
    children_on(page, &items.iter().copied().collect(), &placed.clip, &placed.children)
}

/// Items of a box that still exist.
pub fn live_items(page: &Page, b: &MacroBox) -> BTreeSet<u64> {
    let all: BTreeSet<u64> = ops::all_ids(page).into_iter().collect();
    b.generated_items().into_iter().filter(|i| all.contains(i)).collect()
}

/// The area of a box on its page (its items' bounds); `None` once all items are gone.
pub fn bounds(prj: &Project, page_i: usize, b: &MacroBox) -> Option<R> {
    let symbols = prj.symbol_table();
    let page = &prj.pages[page_i];
    let mut r: Option<R> = None;
    for id in live_items(page, b) {
        if let Some(ib) = ops::item_bounds(&symbols, page, id) {
            r = Some(match r {
                Some(r) => R { min: p(r.min.x.min(ib.min.x), r.min.y.min(ib.min.y)), max: p(r.max.x.max(ib.max.x), r.max.y.max(ib.max.y)) },
                None => ib,
            });
        }
    }
    r
}

/// The boxes of the window macros of the project: (page index, box). Those of generated pages
/// belong to the generator and are left out.
pub fn all(prj: &Project) -> Vec<(usize, &MacroBox)> {
    prj.pages.iter().enumerate().flat_map(|(i, pg)| pg.macro_boxes.iter().filter(|b| b.made_by.is_none()).map(move |b| (i, b))).collect()
}

/// State of a box against the macro its name stands for now ([`crate::macros::find`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Current,
    /// The macro changed in the library, or its name stands for that of another standard now.
    Outdated,
    /// The macro is neither in a standard of the project, nor in the library, nor kept in the project.
    Missing,
}

pub fn state(prj: &Project, lib: &MacroLibrary, b: &MacroBox) -> State {
    match library_macro(prj, lib, b) {
        None => State::Missing,
        Some(m) if source(&m) != b.source => State::Outdated,
        Some(_) => State::Current,
    }
}

/// What an update did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Updated {
    pub updated: usize,
    /// Boxes on released pages (not changed).
    pub locked: usize,
    /// Boxes on pages another user of a shared project has locked (not changed).
    pub held: usize,
    pub missing: Vec<String>,
    /// Why boxes were left as they are: their macro does not take their values any more.
    pub refused: Vec<String>,
    /// Names of the pages whose boxes were updated, in page order.
    pub pages: Vec<String>,
}

/// Files the row of the tag `from` under `to`, unless `to` has one.
fn give_back<T: Clone>(rows: &mut crate::model::by_device::ByDevice<T>, from: &str, to: &str) {
    if let Some(row) = rows.remove(from) {
        rows.entry(to.to_string()).or_insert(row);
    }
}

/// Gives every outdated box the macro's new content (placeholders filled with the box's values). The items of a
/// macro with parameters change in place ([`set_values`]); those of another one are replaced at the top left corner of
/// the old area. The project keeps the new macro if it has parameters.
pub fn update(prj: &mut Project, lib: &MacroLibrary) -> Updated {
    update_macro(prj, lib, None)
}

/// [`update`] for the boxes of the macro `name` only (`None`: of every macro).
pub fn update_macro(prj: &mut Project, lib: &MacroLibrary, name: Option<&str>) -> Updated {
    update_except(prj, lib, name, &BTreeSet::new())
}

/// [`update_macro`] leaving the boxes `held` as they are (their ids, or those of whole pages: locked by another
/// user of a shared project), counted in [`Updated::held`]. With [`PROJECT`] among them the project does not take
/// anew a macro whose boxes are all current.
pub fn update_except(prj: &mut Project, lib: &MacroLibrary, name: Option<&str>, held: &BTreeSet<u64>) -> Updated {
    let mut res = Updated::default();
    let todo: Vec<(usize, u64)> =
        all(prj).into_iter().filter(|(_, b)| name.is_none_or(|n| b.name == n) && state(prj, lib, b) != State::Current).map(|(i, b)| (i, b.id)).collect();
    let was = prj.component_classes.clone();
    for (pi, id) in todo {
        let Some(b) = prj.pages[pi].macro_boxes.iter().find(|b| b.id == id).cloned() else { continue };
        let Some(m) = library_macro(prj, lib, &b) else {
            if !res.missing.contains(&b.name) {
                res.missing.push(b.name.clone());
            }
            continue;
        };
        if !prj.page_editable(&prj.pages[pi]) {
            res.locked += 1;
            continue;
        }
        if held.contains(&prj.pages[pi].id) || held.contains(&id) {
            res.held += 1;
            continue;
        }
        if let Err(e) = update_box(prj, lib, pi, &b, &m, &was, held) {
            if !res.refused.contains(&e) {
                res.refused.push(e);
            }
            continue;
        }
        res.updated += 1;
        if !res.pages.contains(&prj.pages[pi].name) {
            res.pages.push(prj.pages[pi].name.clone());
        }
    }
    // The project also takes a macro whose boxes are all current: a page macro leaves none, and presets
    // and descriptions change no box.
    if held.contains(&PROJECT) {
        return res;
    }
    // Not in place of one its standards decide on.
    let taken = |m: &&Macro| name.is_none_or(|n| m.name == n) && crate::macros::kept(prj, &m.name).is_some() && crate::macros::of_standards(prj, &m.name).is_none();
    let mut newer = BTreeSet::new();
    for m in lib.macros.iter().filter(taken).collect::<Vec<_>>() {
        if all(prj).iter().all(|(_, b)| b.name != m.name || state(prj, lib, b) == State::Current) {
            crate::macros::keep(prj, m);
            newer.insert(m.name.as_str());
        }
    }
    crate::macro_class::instances::follow(prj, lib, &newer);
    res
}

/// Whether the update of the box `b` changes its items in place, as that of a macro with parameters does.
pub fn in_place(prj: &Project, lib: &MacroLibrary, b: &MacroBox) -> bool {
    library_macro(prj, lib, b).is_some_and(|m| m.is_class())
}

/// What the update of the outdated box `b` on the page `page` alone makes of the project; none without its macro or when
/// that refuses the values of the box.
pub fn updated(prj: &Project, lib: &MacroLibrary, page: usize, b: &MacroBox) -> Option<Project> {
    let mut next = prj.clone();
    update_box(&mut next, lib, page, b, &library_macro(prj, lib, b)?, &prj.component_classes, &BTreeSet::new()).ok()?;
    Some(next)
}

/// Gives the box `b` on the page `pi` the content of its macro `m`; the pages `held` keep their symbols. `was`: the
/// macros the project kept before the update. Nothing changes when the macro does not take the values of the box.
fn update_box(prj: &mut Project, lib: &MacroLibrary, pi: usize, b: &MacroBox, m: &Macro, was: &[openecraft_parts::Shared<Macro>], held: &BTreeSet<u64>) -> Result<(), String> {
    if !m.is_class() {
        replace(prj, pi, b, m);
        // Unless it is that of the project itself, kept for a configuration, or the same one, or its standards decide on it.
        if crate::macros::of_standards(prj, &m.name).is_none() {
            prj.component_classes.retain(|k| k.name != m.name || lib.get(&k.name).is_none_or(|l| crate::macros::as_kept(l) == **k));
        }
        return Ok(());
    }
    let had = placed_from(prj, was, b);
    change::apply(prj, (pi, held), b, had.as_ref(), m, &b.values, &Keep::default())?;
    crate::macros::keep(prj, m);
    Ok(())
}

/// The macro the box `b` was placed from: among those the project kept, `was`, or in one of its standards, unless each has
/// a newer one since.
fn placed_from(prj: &Project, was: &[openecraft_parts::Shared<Macro>], b: &MacroBox) -> Option<Macro> {
    let standards = prj.standards.libraries.values().flat_map(|l| &l.component_class);
    was.iter().chain(standards).filter(|k| k.name == b.name).filter_map(|k| of_box(k, &b.variant, b)).find(|k| source(k) == b.source)
}

/// Replaces the items of the box `b` of page `pi` by those of `m`, a macro without parameters.
fn replace(prj: &mut Project, pi: usize, b: &MacroBox, m: &Macro) {
    let clip = m.resolve(&b.values);
    let old = live_items(&prj.pages[pi], b);
    // Measured like paste places a clip (insertion points, not drawn extents), or
    // every update would move the content.
    let placed = ops::copy(&prj.pages[pi], &old).bounds();
    let at = if placed.is_valid() { placed.min } else { clip.bounds().min };
    // Device tags (renamed when placed) and hidden ids of the old symbols by symbol and place.
    let old_tags: Vec<(String, crate::geom::P, String, u64)> =
        prj.pages[pi].symbols.iter().filter(|s| old.contains(&s.id) && !s.tag.is_empty()).map(|s| (s.sym.clone(), s.pos - at, s.tag.clone(), s.id)).collect();
    let auxiliary: std::collections::BTreeSet<u64> = prj.pages[pi].symbols.iter().filter(|s| old.contains(&s.id) && s.auxiliary).map(|s| s.id).collect();
    // The ids of these devices with the properties set for them: a device no symbol shows for a moment loses both.
    let had: BTreeMap<String, (u64, Vec<_>)> = old_tags
        .iter()
        .filter_map(|(_, _, tag, _)| prj.device_id(tag).map(|id| (tag.clone(), (id, prj.property_rows.of_object(id).map(|(prop, index, v)| (prop, index, v.clone())).collect()))))
        .collect();
    ops::delete(&mut prj.pages[pi], &old);
    let numbering = prj.numbering.clone();
    let known: BTreeSet<String> = prj.unplaced_tags().map(String::from).collect();
    let ids = ops::paste(prj, pi, &clip, at);
    let mut new = std::collections::BTreeMap::new();
    let mut back = BTreeMap::new();
    for s in prj.pages[pi].symbols.iter_mut().filter(|s| ids.contains(&s.id) && !s.tag.is_empty()) {
        let rel = s.pos - at;
        if let Some((_, _, tag, old)) = old_tags.iter().find(|(sym, q, ..)| *sym == s.sym && (q.x - rel.x).abs() < 1.0 && (q.y - rel.y).abs() < 1.0) {
            back.entry(s.tag.clone()).or_insert_with(|| tag.clone());
            s.set_tag(tag.clone());
            new.insert(*old, s.id);
        }
    }
    // A symbol the library added or moved belongs to the device it was pasted with.
    for s in prj.pages[pi].symbols.iter_mut().filter(|s| ids.contains(&s.id) && !new.values().any(|id| *id == s.id)) {
        if let Some(tag) = back.get(&s.tag) {
            s.set_tag(tag.clone());
        }
    }
    let mut lost = false;
    for (tag, (id, rows)) in had {
        if prj.device_id(&tag) == Some(id) || !prj.pages.iter().flat_map(|pg| &pg.symbols).any(|s| s.tag == tag) {
            continue;
        }
        lost = true;
        prj.names.insert(tag, id);
        for (prop, index, value) in rows {
            prj.property_rows.set(id, prop, index, Some(value));
        }
    }
    // The data of the macro the paste filed under the new tag goes with it: a device that has its own keeps that.
    let placed = prj.all_tags();
    back.retain(|from, to| from != to && !known.contains(from) && !placed.contains(from));
    if !back.is_empty() {
        for (from, to) in &back {
            give_back(&mut prj.devices, from, to);
            give_back(&mut prj.strips, from, to);
            give_back(&mut prj.plugs, from, to);
            give_back(&mut prj.plc_cards, from, to);
        }
        for owner in prj.devices.values_mut().filter(|d| d.values.contains_key("device.material_owner")).filter_map(|d| d.values.get_mut("device.material_owner")) {
            if let Some(to) = back.get(owner.as_str()) {
                *owner = to.clone();
            }
        }
    }
    if lost || !back.is_empty() {
        prj.sync_device_ids();
    }
    prj.drop_unused_tags(numbering);
    // An auxiliary function stays one beside the main function of its device outside the box.
    let mains: std::collections::BTreeSet<String> = if auxiliary.is_empty() {
        Default::default()
    } else {
        prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| !ids.contains(&s.id) && !s.auxiliary && crate::placements::draws_main(prj, s)).map(|s| s.tag.clone()).collect()
    };
    let again: std::collections::BTreeSet<u64> = auxiliary.iter().filter_map(|id| new.get(id)).copied().collect();
    prj.pages[pi].symbols.iter_mut().filter(|s| again.contains(&s.id) && mains.contains(&s.tag)).for_each(|s| s.auxiliary = true);
    // Further placements of the replaced functions, in the box and elsewhere, stay theirs.
    crate::placements::renumbered(prj, &new);
    // So do the cores that carry their connections and the harness wires.
    for c in &mut prj.cables {
        c.remap_connections(|id| Some(new.get(&id).copied().unwrap_or(id)));
    }
    for h in &mut prj.harnesses {
        h.remap_wires(|id| Some(new.get(&id).copied().unwrap_or(id)));
    }
    let wires = if m.autoconnect { routing::apply_autoconnect_to(prj, pi, &ids, Some(&ids)) } else { Vec::new() };
    if let Some(x) = prj.pages[pi].macro_boxes.iter_mut().find(|x| x.id == b.id) {
        x.items = ids.into_iter().chain(wires).collect();
        x.source = source(m);
        // Those of a macro with parameters it had before.
        x.children = Children::new();
    }
}

/// The macros the project has under `name`, in its standards and in General: the one the name stands for now first.
pub fn versions<'a>(prj: &'a Project, name: &str) -> Vec<&'a Macro> {
    let standards = prj.standards.libraries.values().flat_map(|l| &l.component_class);
    let all = prj.component_classes.iter().chain(standards).map(|m| &**m).filter(|m| m.name == name);
    crate::macros::of_project(prj, name).into_iter().chain(all).collect()
}

/// The macro the box `b` was placed from, with all its variants, while the project has it, in whatever standard.
pub fn origin<'a>(prj: &'a Project, b: &MacroBox) -> Option<&'a Macro> {
    versions(prj, &b.name).into_iter().find(|m| of_box(m, &b.variant, b).is_some_and(|m| source(&m) == b.source))
}

/// The macro of the project that says what the box `b` is: the one it was placed from ([`origin`]), which a change of
/// the standards does not replace, else the one its name stands for.
pub fn macro_of<'a>(prj: &'a Project, b: &MacroBox) -> Option<&'a Macro> {
    let now = crate::macros::of_project(prj, &b.name);
    // Mostly there is one alone.
    if versions(prj, &b.name).iter().all(|m| now.is_some_and(|n| std::ptr::eq(n, *m))) {
        return now;
    }
    origin(prj, b).or(now)
}

/// The macro of the box `b` ([`macro_of`]) if the box can be given other values: one with parameters, or one the
/// project has for a configuration.
pub fn changeable<'a>(prj: &'a Project, b: &MacroBox) -> Option<&'a Macro> {
    let m = macro_of(prj, b)?;
    let kept = || crate::macros::kept(prj, &b.name).is_some_and(|k| std::ptr::eq(k, m));
    let contained = || prj.configuration.instances.iter().any(|i| crate::macro_class::instances::contained(prj, i).iter().any(|c| c.name == b.name));
    (m.is_class() || kept() || contained()).then_some(m)
}

/// Why the box `b` has to be updated before it is given other values: the project does not have the macro it was placed
/// from any more, and another one would change its drawing unasked. Says so when a standard decides on the macro: the
/// update then draws that one, also over the macro of a part. None when the update would refuse the values of the box,
/// which only other values can end, or finds no such variant ([`set_values`] refuses that).
pub fn update_first(prj: &Project, b: &MacroBox) -> Option<String> {
    if origin(prj, b).is_some() {
        return None;
    }
    let m = of_box(crate::macros::of_project(prj, &b.name)?, &b.variant, b)?;
    m.placed(prj, &b.values).ok()?;
    let standard = crate::macros::of_standards(prj, &b.name).and_then(|_| prj.resolve(crate::macros::LIBRARY_KIND, &b.name)).map(|r| r.standard);
    Some(match standard {
        Some(standard) => tr_fmt!("Macro {}: the project no longer has the macro this box was placed from. Updating the box draws the one of the standard {} instead", b.name, standard),
        None => tr_fmt!("Macro {}: the project no longer has the macro this box was placed from. Update the box first", b.name),
    })
}

/// Whether to offer the update for the box `b`: its macro changed, or the project has another one than it was placed
/// from, whose place the update gives back to that of the library.
pub fn to_update(prj: &Project, lib: &MacroLibrary, b: &MacroBox) -> bool {
    match state(prj, lib, b) {
        State::Outdated => true,
        State::Current => update_first(prj, b).is_some(),
        State::Missing => false,
    }
}

/// What to tell when the macro `m` a part brings is placed and a standard of the project decides on another one of its
/// name: the box does not say that its macro is that of a part.
pub fn other_in_standard(prj: &Project, m: &Macro) -> Option<String> {
    let found = crate::macros::of_standards(prj, &m.name).filter(|found| source(found) != source(m))?;
    let standard = prj.resolve(crate::macros::LIBRARY_KIND, &found.name)?.standard;
    Some(tr_fmt!("The macro {} of the part has the name of another one in the standard {}: updating the macro boxes would replace its drawing", m.name, standard))
}

/// Gives the box `id` of page `page_i` other values: `set` on top of those it has, `None` for one that is not given
/// any more. Its items change in place, as [`change::apply`] says, by the macro it was placed from. Refused for a box whose
/// macro the project does not keep, for one to update first ([`update_first`]) and for one of a generated page.
pub fn set_values(prj: &mut Project, page_i: usize, id: u64, set: &BTreeMap<String, Option<String>>) -> Result<Changed, String> {
    let b = prj.pages[page_i].macro_boxes.iter().find(|b| b.id == id).cloned().ok_or_else(|| tr("Unknown macro box").to_string())?;
    if b.made_by.is_some() {
        return Err(tr_fmt!("Page {} is generated and cannot be edited", prj.pages[page_i].name));
    }
    let m = changeable(prj, &b).cloned().ok_or_else(|| tr_fmt!("The macro {} has no parameters", b.name))?;
    if let Some(why) = update_first(prj, &b) {
        return Err(why);
    }
    // The macro has no drawing the box shows: only a variant given now says which one to draw.
    let listed = m.parameter_list().iter().any(|p| p.name == crate::macro_class::VARIANT);
    // One chosen by its value is there; a macro that asks for it refuses the value itself.
    let chosen = b.values.get(crate::macro_class::VARIANT).filter(|v| m.is_class() && !listed && !v.trim().is_empty());
    let shows = chosen.map_or(b.variant.as_str(), |v| v.trim());
    let lost = m.with_variant(shows).is_none();
    let known = |name: &String| (lost && name == crate::macro_class::VARIANT) || m.parameter_list().iter().any(|p| p.name == *name) || m.variant_names().iter().any(|v| m.drawn(v).is_some_and(|m| m.placeholders().contains(name)));
    if let Some(name) = set.keys().find(|name| !known(name) && !b.values.contains_key(*name)) {
        return Err(tr_fmt!("{} is no parameter of the macro", name));
    }
    let mut values = b.values.clone();
    for (name, value) in set {
        match value {
            Some(value) => values.insert(name.clone(), value.clone()),
            None => values.remove(name),
        };
    }
    // Without a value of its own the drawing stays the one that was asked for when it was placed.
    let asked = set.get(crate::macro_class::VARIANT);
    let had = placed_from(prj, &prj.component_classes, &b);
    let wanted = if m.is_class() && (listed || !lost) {
        if asked.is_some() { "" } else { &b.variant }
    } else if listed || lost {
        // The choice of the drawing, the only parameter of a macro that has none of its own.
        values.remove(crate::macro_class::VARIANT);
        let name = asked.map_or(shows, |v| v.as_deref().unwrap_or_default().trim());
        if asked.is_some() && m.with_variant(name).is_none() {
            return Err(tr_fmt!("Macro {} has no variant {}", m.name, name));
        }
        name
    } else {
        &b.variant
    };
    let m = m.with_variant(wanted).ok_or_else(|| tr_fmt!("Macro {} has no variant {}", m.name, wanted))?;
    let m = of_box(&m, "", &b).ok_or_else(|| tr_fmt!("Unknown representation type: {}", b.representation))?;
    change::apply(prj, (page_i, &BTreeSet::new()), &b, had.as_ref(), &m, &values, &Keep::default())
}

/// Gives the box `id` of page `page_i` the macro `m` with `values` in place, as [`set_values`] does, whatever macro it
/// is (one with placeholders alone, a newer one) and whatever page. `had` is the macro it was placed from, if known.
pub fn change(prj: &mut Project, page_i: usize, id: u64, had: Option<&Macro>, m: &Macro, values: &Values) -> Result<Changed, String> {
    change_except(prj, page_i, id, had, m, values, &Keep::default())
}

/// [`change`] that leaves alone what `keep` names. Refused where the new drawing leaves no place for it.
pub fn change_except(prj: &mut Project, page_i: usize, id: u64, had: Option<&Macro>, m: &Macro, values: &Values, keep: &Keep) -> Result<Changed, String> {
    let b = prj.pages[page_i].macro_boxes.iter().find(|b| b.id == id).cloned().ok_or_else(|| tr("Unknown macro box").to_string())?;
    change::apply(prj, (page_i, &BTreeSet::new()), &b, had, m, values, keep)
}

/// The macro that gives the input `input` of the placed symbol `id` of page `page_i` its value: it would undo a value
/// set at the symbol.
pub fn feeding(prj: &Project, page_i: usize, id: u64, input: &str) -> Option<String> {
    prj.pages[page_i].macro_boxes.iter().find_map(|b| {
        let key = b.children.iter().find(|(_, c)| c.kind == ChildKind::Symbol && c.item == id)?.0;
        let m = of_box(macro_of(prj, b)?, &b.variant, b)?;
        let placed = m.placed(prj, &b.values).ok()?;
        let item = placed.children.get(key)?.item;
        crate::macro_class::fed_inputs(&m, &placed.variant, item).contains(input).then(|| b.name.clone())
    })
}

/// The issues of the check `macro_values`: placed macros with parameters whose macro is gone, does not take their
/// values any more, or has children that were deleted from the page.
pub fn problems(prj: &Project) -> Vec<Issue> {
    let mut out = Vec::new();
    for (page, b) in all(prj) {
        let kept = macro_of(prj, b);
        if b.children.is_empty() && kept.is_none_or(|m| !m.is_class()) {
            continue; // A macro without parameters.
        }
        let live = live_items(&prj.pages[page], b);
        // Shown at an item of it: a box has no place of its own.
        let Some(at) = live.first().map(|id| (page, *id)) else { continue };
        let Some(m) = kept.and_then(|m| of_box(m, &b.variant, b)) else {
            out.push(issue!(Severity::Error, Some(at), "Macro {}: the project does not have it, so its values cannot be changed", b.name));
            continue;
        };
        let parameters = m.parameter_list();
        for (name, value) in &b.values {
            if let Some(e) = parameters.iter().find(|p| p.name == *name).and_then(|p| p.check(value).err()) {
                out.push(issue!(Severity::Error, Some(at), "Macro {}: value {} of {}: {}", b.name, value, name, e));
            }
        }
        if out.last().is_some_and(|i: &Issue| i.target == Some(at)) {
            continue;
        }
        match m.placed(prj, &b.values) {
            Err(e) => out.push(Issue::plain(Severity::Error, e, Some(at))),
            Ok(placed) => {
                let off: BTreeSet<u64> = prj.pages[page].switched_off_items().iter().map(|s| s.item.id()).collect();
                let gone: Vec<&str> = b.children.iter().filter(|(key, c)| c.kind == ChildKind::Symbol && placed.children.contains_key(*key) && !live.contains(&c.item) && !off.contains(&c.item)).map(|(key, _)| key.as_str()).collect();
                if !gone.is_empty() {
                    out.push(issue!(Severity::Warning, Some(at), "Macro {}: missing on the page: {}", b.name, gone.join(", ")));
                }
            }
        }
    }
    out
}

/// Saves the items of a box back into the library as the box's macro (its variant, for a macro
/// with parameters the one its values choose, or its further representation type, if it has one);
/// the other variants and types and the parameters stay. Placeholder values of the box are not
/// turned back into placeholders. Refused for a macro of another standard than General, which the library would not
/// reach. One the project is pinned to is changed in the project, and in the library unless that has another one of its
/// name: gives whether the library took it.
pub fn save_to_library(prj: &mut Project, page_i: usize, id: u64, lib: &mut MacroLibrary) -> Result<bool, String> {
    let b = prj.pages[page_i].macro_boxes.iter().find(|b| b.id == id && b.made_by.is_none()).cloned().ok_or_else(|| tr("Unknown macro box").to_string())?;
    prj.refuse_shadowed(crate::macros::LIBRARY_KIND, &b.name)?;
    let items = live_items(&prj.pages[page_i], &b);
    if items.is_empty() {
        return Err(tr("The macro box has no items left").into());
    }
    let mut m = crate::macros::from_selection(&prj.pages[page_i], &items, &b.name);
    crate::placements::detach_lone(&mut m.clip.symbols.iter_mut().collect::<Vec<_>>(), prj, crate::properties::row_texts);
    crate::line::give_shown(prj, &mut m.clip.wires);
    m.include_properties(prj);
    // General's, as another standard was refused.
    let pinned = crate::macros::of_standards(prj, &b.name).cloned();
    let other = pinned.as_ref().is_some_and(|k| lib.get(&b.name).is_some_and(|l| crate::macros::as_kept(l) != crate::macros::as_kept(k)));
    let mut own_copy = MacroLibrary { macros: pinned.iter().filter(|_| other).cloned().collect(), ..Default::default() };
    let lib = if other { &mut own_copy } else { lib };
    // The parameters of a macro this library does not have are those of the one the project keeps.
    if let Some(kept) = crate::macros::kept(prj, &b.name).filter(|_| lib.get(&b.name).is_none()) {
        lib.upsert(kept.clone());
    }
    // The box shows the macro's own items, not those of a further type.
    let own = lib.get(&b.name).is_none_or(|old| b.representation.is_empty() || b.representation == old.representation_key());
    m.representation = b.representation.clone();
    let mut variant = b.variant.clone();
    if let Some(old) = lib.get(&b.name) {
        // The items of a page macro do not say what it calls its page.
        m.page_description = old.drawn(&variant).map_or_else(String::new, |v| v.page_description);
        if old.is_class() {
            // Its symbols with inputs and its devices are needed wherever it is inserted.
            m.clip.include_project_data(prj);
            if own {
                variant = old.with_variant(&b.variant).unwrap_or_else(|| old.clone()).placed(prj, &b.values)?.variant;
            }
        } else if variant.is_empty() {
            variant = old.main_variant().to_string();
        }
        m.description = old.drawn(&variant).map_or_else(|| old.description.clone(), |v| v.description);
        m.autoconnect = old.autoconnect;
    }
    if let Some(mut changed) = lib.get(&b.name).filter(|_| !own).cloned() {
        // Only the drawing of its type changes, not the macro's own.
        for d in m.properties {
            match changed.properties.iter_mut().find(|e| e.key == d.key) {
                Some(e) => *e = d,
                None => changed.properties.push(d),
            }
        }
        changed.set_representation(MacroRepresentation { kind: b.representation.clone(), clip: m.clip, ..Default::default() })?;
        lib.upsert(changed);
    } else if variant.is_empty() {
        lib.upsert(m);
    } else {
        lib.upsert_variant(m, &variant);
    }
    let saved = lib.get(&b.name).and_then(|m| of_box(m, &b.variant, &b));
    let source = saved.as_ref().map_or(0, source);
    let children = saved.as_ref().filter(|m| m.is_class()).and_then(|m| m.placed(prj, &b.values).ok()).map(|p| p.children).unwrap_or_default();
    if let Some(m) = lib.get(&b.name).filter(|_| pinned.is_some()) {
        crate::macros::put(prj, m);
    } else if let Some(m) = saved {
        crate::macros::keep(prj, &m);
    }
    if let Some(x) = prj.pages[page_i].macro_boxes.iter_mut().find(|x| x.id == id) {
        x.source = source;
        // The items of the box are the drawing now.
        x.children = children;
    }
    Ok(!other)
}

/// Removes a box; its items stay on the page. That of a generated page stays too.
pub fn remove(prj: &mut Project, page_i: usize, id: u64) -> bool {
    let before = prj.pages[page_i].macro_boxes.len();
    prj.pages[page_i].macro_boxes.retain(|b| b.id != id || b.made_by.is_some());
    prj.pages[page_i].macro_boxes.len() < before
}

/// Removes boxes whose items are all gone; returns how many.
pub fn remove_empty(prj: &mut Project) -> usize {
    let mut n = 0;
    for i in 0..prj.pages.len() {
        let pg = &prj.pages[i];
        let all: BTreeSet<u64> = if pg.macro_boxes.is_empty() { continue } else { ops::all_ids(pg).into_iter().collect() };
        let empty = pg.macro_boxes.iter().filter(|b| b.made_by.is_none() && !b.items.iter().any(|i| all.contains(i))).count();
        if empty > 0 {
            prj.pages[i].macro_boxes.retain(|b| b.made_by.is_some() || b.items.iter().any(|i| all.contains(i)));
            n += empty;
        }
    }
    n
}

/// The project property that makes a project a macro project (roadmap 4.3).
pub const MACRO_PROJECT: &str = "project.macro_project";
/// The page property that makes a page of a macro project a page macro of this name.
pub const PAGE_MACRO_NAME: &str = "page.macro_name";

/// Whether the project is a macro project.
pub fn is_macro_project(prj: &Project) -> bool {
    crate::properties::get(prj, &crate::properties::Object::Project, MACRO_PROJECT) == "true"
}

/// What a macro is generated from: a page named as a page macro (`items` none) or a box.
struct Source {
    name: String,
    variant: String,
    representation: &'static str,
    page: usize,
    items: Option<BTreeSet<u64>>,
}

/// The macros of a macro project, as EPLAN's "Generate macros" makes them: every box of a
/// page drawn by hand a window macro, every page with a macro name a page macro. Boxes of one name
/// are its variants and representation types (multi-line or single-line, from the box or its
/// page); a further type belongs to the macro, for every variant. The library is the same for
/// the same project: sorted by name, its own type and first variant first.
pub fn generate(prj: &Project) -> Result<MacroLibrary, String> {
    use crate::macros::{page_representation, FIRST_VARIANT, MULTI_LINE, REPRESENTATIONS, SINGLE_LINE};
    if !is_macro_project(prj) {
        return Err(openecraft_i18n::tr("The project is no macro project (project property Macro project)").into());
    }
    let mut sources = Vec::new();
    for (i, pg) in prj.pages.iter().enumerate().filter(|(_, pg)| prj.drawn_by_hand(pg)) {
        let own = page_representation(pg);
        let name = crate::properties::get(prj, &crate::properties::Object::Page(pg.id), PAGE_MACRO_NAME).trim().to_string();
        if !name.is_empty() {
            sources.push(Source { name, variant: String::new(), representation: own, page: i, items: None });
        }
        for b in pg.macro_boxes.iter().filter(|b| !b.name.trim().is_empty()) {
            let items = live_items(pg, b);
            let representation = if b.representation.is_empty() { own } else if b.representation == SINGLE_LINE { SINGLE_LINE } else { MULTI_LINE };
            if !items.is_empty() {
                sources.push(Source { name: b.name.trim().to_string(), variant: b.variant.trim().to_string(), representation, page: i, items: Some(items) });
            }
        }
    }
    let rank = |s: &Source| REPRESENTATIONS.iter().position(|k| *k == s.representation);
    let variant = |s: &Source| if s.variant.is_empty() { FIRST_VARIANT.to_string() } else { s.variant.clone() };
    sources.sort_by(|a, b| crate::model::natural_cmp(&a.name, &b.name).then(rank(a).cmp(&rank(b))).then_with(|| crate::model::natural_cmp(&variant(a), &variant(b))));
    let mut lib = MacroLibrary::default();
    for s in sources {
        let mut m = crate::macros::capture(prj, s.page, s.items.as_ref(), &s.name)?;
        let page = &prj.pages[s.page].name;
        let Some(old) = lib.get(&s.name).cloned() else {
            m.representation = if s.representation == MULTI_LINE { String::new() } else { s.representation.to_string() };
            m.variant = if variant(&s) == FIRST_VARIANT { String::new() } else { s.variant };
            lib.upsert(m);
            continue;
        };
        if old.kind != m.kind {
            return Err(openecraft_i18n::tr_fmt!("Macro {} is defined as a page macro and as a window macro (page {})", s.name, page));
        }
        if old.representation_key() == s.representation {
            if old.variant_names().contains(&variant(&s)) {
                return Err(openecraft_i18n::tr_fmt!("Macro {} variant {} is defined twice (page {})", s.name, variant(&s), page));
            }
            lib.upsert_variant(m, &s.variant);
        } else {
            if old.representations.iter().any(|r| r.kind == s.representation) {
                return Err(openecraft_i18n::tr_fmt!("Macro {} representation {} is defined twice (page {})", s.name, s.representation, page));
            }
            let mut changed = old;
            for d in m.properties {
                if !changed.properties.iter().any(|e| e.key == d.key) {
                    changed.properties.push(d);
                }
            }
            changed.set_representation(MacroRepresentation { kind: s.representation.to_string(), clip: m.clip, ..Default::default() })?;
            lib.upsert(changed);
        }
    }
    Ok(lib)
}

/// The files of generated macros: one JSON file per macro, named after it (characters a file
/// name cannot hold replaced by `_`), in the order of the library. A name another file has, also in other case, gets a
/// number.
pub fn macro_files(lib: &MacroLibrary) -> Vec<(String, String)> {
    let mut taken = BTreeSet::new();
    lib.macros
        .iter()
        .map(|m| {
            let name: String = m.name.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c }).collect();
            let mut file = format!("{name}.json");
            let mut n = 1;
            while !taken.insert(file.to_lowercase()) {
                n += 1;
                file = format!("{name}_{n}.json");
            }
            (file, serde_json::to_string_pretty(m).unwrap_or_default() + "\n")
        })
        .collect()
}
