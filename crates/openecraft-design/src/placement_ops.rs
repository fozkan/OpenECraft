//! Operations on the placements of functions (roadmap 2.19 PR 3, `docs/roadmap/plans/2-19-placements.md`):
//! drawing a function once more, moving a placement also to another page, removing it, choosing
//! the main function of a device and exchanging a symbol for one with as many connection points.
//! Each refuses what the representation types do not allow ([`representation::check_place`]).

use crate::device_boxes::with_points;
use crate::geom::P;
use crate::model::inspection::{SourceResult, TestResult};
use crate::model::released::Refusal;
use crate::model::{Project, SymbolInst};
use crate::placements::{self, can_be_placement, draws_main, main_candidates, may_be_main};
use crate::properties::{self, find_symbol};
use crate::representation;
use crate::symbols::{Func, SymbolRef};
use crate::panel::{self, Face};
use crate::{ops, routing};
use openecraft_i18n::tr_fmt;
use std::collections::BTreeSet;

/// What [`place`] did.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    /// The new symbol.
    pub id: u64,
    /// The symbol that held the function before, when the new one holds it now.
    pub moved_from: Option<u64>,
    pub wires_cut: usize,
}

fn missing(id: u64) -> String {
    tr_fmt!("No symbol with id {}", id)
}

/// The page of the placement `id` of a function, its symbol and the definition of it. Refuses a symbol that belongs to
/// no device: a potential, an interruption point, a junction, a graphic or a cable.
pub fn drawn(prj: &Project, id: u64) -> Result<(usize, &SymbolInst, SymbolRef), String> {
    let (page, s) = find_symbol(prj, id).ok_or_else(|| missing(id))?;
    let def = prj.symbol(&s.sym).ok_or_else(|| tr_fmt!("Unknown symbol: {}", s.sym))?;
    if s.tag.is_empty() || s.is_cable_symbol() || !def.func.has_tag() {
        return Err(tr_fmt!("Symbol {} belongs to no device: it is no placement of a function", id));
    }
    Ok((page, s, def))
}

/// Refuses an edit of released pages among `pages`.
pub fn released(prj: &Project, pages: impl IntoIterator<Item = usize>) -> Result<(), String> {
    let refusal = Refusal::of(prj, pages.into_iter().map(|i| prj.pages[i].id));
    if refusal.is_empty() {
        Ok(())
    } else {
        Err(refusal.refuse())
    }
}

/// The pages of the function `function` and of its placements.
fn pages_of(prj: &Project, function: u64) -> Vec<usize> {
    prj.pages.iter().enumerate().filter(|(_, p)| p.symbols.iter().any(|s| s.id == function || s.function == function)).map(|(i, _)| i).collect()
}

/// Draws the function of the symbol `id` once more, as `sym` at `pos` of page `page`. A function drawn only in
/// single-line gets the multi-line symbol it lacks this way: the new symbol is the function then, the old one its placement.
pub fn place(prj: &mut Project, id: u64, page: usize, sym: &str, pos: P, rot: u8, mirror: bool) -> Result<Placed, String> {
    let (_, s, _) = drawn(prj, id)?;
    let tag = s.tag.clone();
    let function = prj.function_id(id)?;
    let def = prj.symbol(sym).ok_or_else(|| tr_fmt!("Unknown symbol: {}", sym))?;
    let ty = representation::check_place(prj, function, page, sym, 0)?;
    released(prj, [page])?;
    let (at, f, old) = drawn(prj, function)?;
    // The evaluation knows the function by its multi-line symbol.
    let placement = can_be_placement(prj, page, sym);
    let takes_over = f.func(&old) == Func::Overview && can_be_placement(prj, at, &f.sym) && !placement && def.func.has_tag() && ty.main_allowed && prj.analysed(&prj.pages[page]);
    let mains = if takes_over { main_candidates(prj, &tag) } else { Vec::new() };
    // A function known as auxiliary stays one beside the main function.
    let auxiliary = f.auxiliary && !mains.is_empty() && !mains.contains(&function);
    if takes_over {
        match def.func {
            // The single-line symbol of a device drawn elsewhere already, not linked to it.
            Func::Main { .. } if !auxiliary && !mains.contains(&function) => {
                if let Some(main) = mains.first() {
                    return Err(tr_fmt!("{}: the device has its main function at symbol {}; place that function instead", tag, main));
                }
            }
            Func::Aux(_) | Func::Auxiliary if mains == [function] => return Err(tr_fmt!("{}: symbol {} draws no main function; exchange the symbol first", tag, sym)),
            _ => {}
        }
        released(prj, pages_of(prj, function))?;
    } else if !placement {
        return Err(placements::no_placement(&tag));
    }
    // Drawn with a symbol of the same kind it shows the connection point designations of the function.
    let pins = match old.func == def.func && f.pins.len() == def.pins.len() {
        true => f.pins.clone(),
        false => def.pins.iter().map(|pin| pin.label.to_string()).collect(),
    };
    let mut new = SymbolInst { id: prj.new_id(), sym: sym.to_string(), pos, rot, mirror, pins, ..SymbolInst::default() };
    new.set_tag(tag);
    properties::apply_default_scheme(prj, &mut new);
    let new_id = new.id;
    if takes_over {
        new.function = function;
        prj.pages[page].symbols.push(new);
        placements::exchange(prj, function, new_id);
        if let Some(s) = prj.pages[page].symbols.iter_mut().find(|s| s.id == new_id) {
            s.auxiliary = auxiliary;
        }
        ops::drop_misfits(prj, page, new_id);
    } else {
        prj.pages[page].symbols.push(new);
        placements::link(prj, new_id, function)?;
    }
    let wires_cut = routing::insert_into_wires(prj, page, &BTreeSet::from([new_id]));
    Ok(Placed { id: new_id, moved_from: takes_over.then_some(function), wires_cut })
}

/// Places the function of the symbol `id`, the main one of its device, in the enclosure `enclosure` of the panel layout, the
/// article and the size from the parts of the device. Gives the new item.
pub fn place_in_panel(prj: &mut Project, id: u64, enclosure: usize, face: Face, at: P) -> Result<u64, String> {
    let (_, s, _) = drawn(prj, id)?;
    let tag = s.tag.clone();
    let function = prj.function_id(id)?;
    let ty = representation::representation_type("panel_2d").expect("built-in type");
    if !representation::is_active(prj, ty) {
        return Err(tr_fmt!("The representation type {} is not active in this project", ty.key));
    }
    match main_candidates(prj, &tag).first() {
        Some(main) if *main == function => {}
        Some(main) => return Err(tr_fmt!("{}: the device has its main function at symbol {}; place that function instead", tag, main)),
        None => return Err(tr_fmt!("{}: the device has no main function to place in the panel layout; use place_panel_device", tag)),
    }
    let items = || prj.layout.enclosures.iter().flat_map(|e| e.items.iter().map(move |it| (e, it)));
    if let Some((e, _)) = items().find(|(_, it)| it.tag == tag && placements::item_function(prj, it).is_some()) {
        return Err(tr_fmt!("{}: the function is already placed as {} in enclosure {}", tag, ty.key, e.name));
    }
    // Mounted with another item: a member of a placed fluid group, the coil of a placed valve.
    if let Some((e, _)) = panel::locate(prj, &tag).filter(|(_, it)| it.tag != tag) {
        return Err(tr_fmt!("{}: the function is already placed as {} in enclosure {}", tag, ty.key, prj.layout.enclosures[e].name));
    }
    let item = panel::place_device_on(prj, enclosure, &tag, at, face).ok_or_else(|| tr_fmt!("No enclosure {}", enclosure + 1))?;
    crate::part_macros::place_panel_items(prj, enclosure, item);
    Ok(item)
}

/// Removes the device item `id` from the panel layout; what is mounted on it stays. Gives its tag and the function it showed.
pub fn remove_item(prj: &mut Project, id: u64) -> Result<(String, Option<u64>), String> {
    let found = prj.layout.enclosures.iter().enumerate().find_map(|(e, enc)| enc.item(id).map(|it| (e, it)));
    let (enclosure, item) = found.ok_or_else(|| missing(id))?;
    let out = (item.tag.clone(), placements::item_function(prj, item));
    panel::remove_items(&mut prj.layout.enclosures[enclosure], &[id]);
    Ok(out)
}

/// Moves the placement `id` to `pos`, with `page` another page too: the symbol keeps its id, its tag and its links, the
/// wires of the page it leaves stay there. Gives the number of wires it was put into.
pub fn move_to(prj: &mut Project, id: u64, page: usize, pos: P) -> Result<usize, String> {
    let (from, s, _) = drawn(prj, id)?;
    let d = pos - s.pos;
    let function = prj.function_id(id).unwrap_or(id);
    // Within its page a symbol stays what it is.
    let ty = if page == from { representation::placed_type(prj, page, s) } else { representation::check_place(prj, function, page, &s.sym, id)? };
    if page != from && !s.is_placement() && !ty.main_allowed && main_candidates(prj, &s.tag) == [id] {
        return Err(tr_fmt!("{}: the function itself cannot be drawn on overview page {}; place it there with place_function", s.tag, prj.pages[page].name));
    }
    // A multi-line symbol is a placement on an overview page, or a pair cross-reference on a page the evaluation reads.
    let pair = || drawn(prj, function).is_ok_and(|(at, f, _)| placements::can_be_pair(prj, page, s, at, f));
    if page != from && s.is_placement() && !can_be_placement(prj, page, &s.sym) && !pair() {
        return Err(placements::no_placement(&s.tag));
    }
    released(prj, [from, page])?;
    let sel = with_points(prj, from, &BTreeSet::from([id]));
    if from == page {
        routing::move_selection(prj, page, &sel, d);
        return Ok(0);
    }
    let mut symbols: Vec<SymbolInst> = prj.pages[from].symbols.iter().filter(|s| sel.contains(&s.id)).cloned().collect();
    ops::delete(&mut prj.pages[from], &sel);
    for s in &mut symbols {
        s.pos = s.pos + d;
    }
    prj.pages[page].symbols.extend(symbols);
    Ok(routing::insert_into_wires(prj, page, &sel))
}

/// Gives the function of the symbol `id` the device tag `new`: the scope of a placed function, where
/// [`ops::rename_device`] is the scope of the device (roadmap 2.2b, issue #1132). The function leaves its device and joins
/// the device `new`, made when missing, with what is set on it: its properties, connection points, further placements
/// and the points of a device box; as the main function of its device also the parts of the device and its panel
/// item. What it inherited comes from the new device. A device left without functions is deleted; one whose only
/// function moves to a free tag is renamed, so that it keeps its id and every reference. A symbol of no device
/// (a cable symbol, one without a tag) only shows the new text; a shield point takes the shield of the cable `new`. Gives whether anything changed.
pub fn retag(prj: &mut Project, id: u64, new: &str) -> Result<bool, String> {
    if let Some((_, s)) = find_symbol(prj, id).filter(|(_, s)| s.is_shield_point()) {
        if s.tag == new {
            return Ok(false);
        }
        return crate::shield_point::choose(prj, id, new, None).map(|_| true);
    }
    let function = prj.function_id(id)?;
    let Ok((page, s, _)) = drawn(prj, function) else {
        let (page, s) = find_symbol(prj, id).ok_or_else(|| missing(id))?;
        if s.tag == new {
            return Ok(false);
        }
        let at = prj.pages[page].symbols.iter().position(|s| s.id == id).expect("found");
        prj.pages[page].symbols[at].set_tag(new);
        return Ok(true);
    };
    let old = s.tag.clone();
    if old == new {
        return Ok(false);
    }
    let moved = with_points(prj, page, &BTreeSet::from([function]));
    let shared = placements::every(prj).any(|s| s.tag == old && !moved.contains(&s.id) && s.function != function);
    // A plug with other pins in its definition stays with them: the pin leaves it.
    let defined = crate::model::plugs::definition(prj, &old).is_some_and(|d| d.pins.keys().any(|l| *l != s.label));
    if !shared && !defined && ops::rename_problem(prj, &old, new).is_none() {
        ops::rename_device(prj, &old, new);
        return Ok(true);
    }
    // A function whose tag is cleared belongs to no device: nothing goes with it.
    let main = !new.is_empty() && !defined && main_candidates(prj, &old).first() == Some(&function);
    let items: Vec<(usize, u64)> = match main {
        true => prj.layout.enclosures.iter().enumerate().flat_map(|(e, enc)| enc.items.iter().map(move |it| (e, it))).filter(|(_, it)| it.tag == old && placements::item_function(prj, it) == Some(function)).map(|(e, it)| (e, it.id)).collect(),
        false => Vec::new(),
    };
    for s in prj.pages[page].symbols.iter_mut().filter(|s| moved.contains(&s.id)) {
        s.set_tag(new);
    }
    for (e, item) in items {
        if let Some(it) = prj.layout.enclosures[e].items.iter_mut().find(|it| it.id == item) {
            it.set_tag(new);
        }
    }
    // The parts sit on the main function (EPLAN E-04-045): they go with it.
    if let Some(parts) = prj.devices.get_mut(&old).filter(|_| main).map(|d| std::mem::take(&mut d.parts)).filter(|p| !p.is_empty()) {
        prj.devices.entry(new.to_string()).or_default().parts.extend(parts);
    }
    // The last function took the device with it; a terminal strip, a plug or a PLC card keeps its data. Its further
    // placements follow it after this edit (`placements::changes`).
    let orphan = !placements::every(prj).any(|s| s.tag == old && s.function != function) && !prj.strips.contains_key(&old) && !prj.plugs.contains_key(&old) && !prj.plc_cards.contains_key(&old);
    if orphan {
        prj.devices.remove(&old);
        for enc in prj.layout.enclosures.iter_mut().filter(|enc| enc.items.iter().any(|it| it.tag == old)) {
            let ids: Vec<u64> = enc.items.iter().filter(|it| it.kind == crate::model::panel::ItemKind::Device && it.tag == old).map(|it| it.id).collect();
            if !ids.is_empty() {
                panel::remove_items(enc, &ids);
            }
        }
    }
    Ok(true)
}

/// Whether `tag` is a terminal strip, a plug or a PLC card with data of its own.
fn has_strip_data(prj: &Project, tag: &str) -> bool {
    prj.strips.contains_key(tag) || prj.plugs.contains_key(tag) || prj.plc_cards.contains_key(tag)
}

/// Whether `into` is a device of its own that a rename of `from` would meet.
pub fn meets_device(prj: &Project, from: &str, into: &str) -> bool {
    from != into && (prj.all_tags().iter().any(|t| t == into) || prj.unplaced_tags().any(|t| t == into))
}

/// Why the device `from` cannot join the device `into` ([`merge_device`]), whatever the revision; none: it can, once
/// the pages of `from` are not released ([`ops::rename_released`]).
pub fn merge_problem(prj: &Project, from: &str, into: &str) -> Option<String> {
    if let Some(tag) = [from, into].into_iter().find(|t| prj.cable(t).is_some() || prj.harnesses.iter().any(|h| h.tag == **t)) {
        return Some(tr_fmt!("{} is a cable or a harness and cannot be merged with a device", tag));
    }
    // A device is the head of one PLC station.
    let head = |tag: &str| prj.plc.stations.iter().any(|s| s.tag == tag);
    if (has_strip_data(prj, from) && has_strip_data(prj, into)) || (head(from) && head(into)) {
        return Some(tr_fmt!("{} and {} are both a terminal strip, plug or PLC card and cannot be merged", from, into));
    }
    // The results of a circuit or a source are one record, and measured values of two are never mixed.
    let tested = |tag: &str| prj.inspection.results.iter().any(|r| r.circuit == tag && !untested(r));
    let measured = |tag: &str| prj.inspection.sources.iter().any(|r| r.device == tag && !unmeasured(r));
    if (tested(from) && tested(into)) || (measured(from) && measured(into)) {
        return Some(tr_fmt!("{} and {} both have results in the inspection and test report; clear those of one of them first", from, into));
    }
    None
}

/// Whether every value of the results was cleared.
fn untested(r: &TestResult) -> bool {
    *r == TestResult { circuit: r.circuit.clone(), rev: r.rev, ..Default::default() }
}

/// [`untested`] for the results of a source.
fn unmeasured(r: &SourceResult) -> bool {
    *r == SourceResult { device: r.device.clone(), rev: r.rev, ..Default::default() }
}

/// Joins the device `from` with the device `into` (roadmap 2.17, step E of issue #1132): its functions, panel items and
/// every reference go to `into`, which keeps its id. The parts of both stay, the main part of `into` stays the main
/// part. A description or property value of `into` stays; `from` fills the missing ones. What does not fit, such as two
/// main functions, is left to the checks. The caller asks [`merge_problem`] first.
pub fn merge_device(prj: &mut Project, from: &str, into: &str) {
    if from == into {
        return;
    }
    let (source, target) = (properties::Object::Device(from.into()), properties::Object::Device(into.into()));
    // Parts of either device that are ordered stay in the bill of materials.
    let excluded = |prj: &Project, tag: &str| prj.device_own(tag, "device.exclude_from_bom").is_some_and(|v| v.eq_ignore_ascii_case("true"));
    let ordered = [from, into].into_iter().any(|t| !excluded(prj, t) && prj.devices.get(t).is_some_and(|d| !d.parts.is_empty()));
    if let Some(data) = prj.devices.get(from).cloned() {
        let row = prj.devices.entry(into.to_string()).or_default();
        row.parts.extend(data.parts);
        if row.description.is_empty() {
            row.description = data.description;
        }
        row.extra.fill(data.extra);
    }
    for key in properties::own_device_keys(prj, from) {
        let value = properties::stored(prj, &source, &key).map(|v| v.into_owned());
        if let Some(value) = value.filter(|_| properties::stored(prj, &target, &key).is_none()) {
            properties::put(prj, &target, &key, &value);
        }
    }
    if ordered && excluded(prj, into) {
        properties::put(prj, &target, "device.exclude_from_bom", "");
    }
    if let (Some(old), Some(new)) = (prj.device_id(from), prj.device_id(into)) {
        // Rows of properties this version does not know.
        let rows: Vec<_> = prj.property_rows.of_object(old).filter(|(p, i, _)| prj.property_rows.get(new, *p, *i).is_none()).map(|(p, i, v)| (p, i, v.clone())).collect();
        for (prop, index, value) in rows {
            if !properties::all_defs(prj).any(|d| d.id == prop) {
                prj.property_rows.set(new, prop, index, Some(value));
            }
        }
        let keys: Vec<(String, String)> = prj.foreign_keys.iter().filter(|k| k.object == old).map(|k| (k.system.to_string(), k.foreign.to_string())).collect();
        // An object has one key per system: a second one stays at the id that is gone, as that of a deleted device, so
        // that the next import does not create the device again.
        for (system, foreign) in keys {
            if prj.foreign_keys.foreign(&system, new).is_none() {
                prj.foreign_keys.put(&system, &foreign, Some(new));
            }
        }
        // The links by id: the counterpart of a plug, the device a planned one was refined into.
        prj.plugs.values_mut().filter(|p| p.mate == Some(old)).for_each(|p| p.mate = Some(new));
        prj.preplanning.segments.iter_mut().flat_map(|s| &mut s.devices).filter(|d| d.refined == old).for_each(|d| d.refined = new);
    }
    // One record of results and one place in the field per device.
    prj.inspection.results.retain(|r| !(untested(r) && (r.circuit == from || r.circuit == into)));
    prj.inspection.sources.retain(|r| !(unmeasured(r) && (r.device == from || r.device == into)));
    if prj.field.places.iter().any(|p| p.tag == into) {
        prj.field.places.retain(|p| p.tag != from);
    }
    // The row is joined: the rename below only moves the references.
    prj.devices.remove(from);
    ops::rename_device(prj, from, into);
    // A list that named both devices names the one device once.
    let once = |list: &mut Vec<crate::model::device_ref::DeviceText>| {
        let mut seen = false;
        list.retain(|t| t.as_str() != into || !std::mem::replace(&mut seen, true));
    };
    prj.pct_loops.iter_mut().for_each(|l| once(&mut l.devices));
    prj.review.requests.iter_mut().for_each(|r| once(&mut r.devices));
    for s in prj.electrical.safety.iter_mut().flat_map(|x| &mut x.subsystems) {
        once(&mut s.devices);
        once(&mut s.channel2);
    }
    for g in &mut prj.fluid.groups {
        once(&mut g.members);
        if g.tag.as_str() == into {
            g.members.retain(|m| m.as_str() != into);
        }
    }
    for (valve, devices) in &mut prj.fluid.links {
        once(devices);
        if valve.as_str() == into {
            devices.retain(|d| d.as_str() != into);
        }
    }
    prj.fluid.links.retain(|_, devices| !devices.is_empty());
    for key in ["device.material_owner", "device.driven_by"] {
        if prj.device_own(into, key).is_some_and(|v| v == into) {
            properties::put(prj, &target, key, "");
        }
    }
    prj.settle_part_refs();
}

fn only_main(tag: &str) -> String {
    tr_fmt!("{}: this is the only placement of the main function; move the role with set_main_function or delete the device with delete_device", tag)
}

/// Removes the placement `id`. The symbol that holds the function hands it to a further placement
/// ([`placements::changes`], run after the edit); the only placement that can be the main function of the device stays.
/// Gives the symbol that holds the function then, none where the function is gone.
pub fn remove(prj: &mut Project, id: u64) -> Result<Option<u64>, String> {
    let (page, s, _) = drawn(prj, id)?;
    let tag = s.tag.clone();
    // The connection points of a device box go with it, each a function that may have placements.
    let sel = with_points(prj, page, &BTreeSet::from([id]));
    let functions = sel.iter().copied().filter(|x| find_symbol(prj, *x).is_some_and(|(_, s)| !s.is_placement()));
    released(prj, functions.flat_map(|x| pages_of(prj, x)).chain([page]))?;
    let holder = if s.is_placement() {
        prj.function_id(id).ok()
    } else {
        let heir = placements::heir(prj, id, &tag);
        let main = heir.and_then(|h| find_symbol(prj, h)).is_some_and(|(page, h)| may_be_main(prj, page, h));
        if !main && main_candidates(prj, &tag) == [id] {
            return Err(only_main(&tag));
        }
        heir
    };
    ops::delete(&mut prj.pages[page], &sel);
    Ok(holder)
}

/// Makes the function of the symbol `id` the main function of its device: the other symbols of a main function of the
/// device become auxiliary. Gives the main function and those.
pub fn set_main(prj: &mut Project, id: u64) -> Result<(u64, Vec<u64>), String> {
    let (_, s, _) = drawn(prj, id)?;
    let tag = s.tag.clone();
    let main = prj.function_id(id)?;
    let (page, ..) = drawn(prj, main)?;
    if !prj.pages.iter().enumerate().flat_map(|(i, p)| p.symbols.iter().map(move |s| (i, s))).any(|(i, s)| (s.id == main || s.function == main) && may_be_main(prj, i, s)) {
        return Err(tr_fmt!("{}: the function is in no representation that can hold the main function", tag));
    }
    let rivals: Vec<(usize, u64, bool)> =
        prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)).flat_map(|(i, p)| p.symbols.iter().map(move |s| (i, s))).filter(|(_, s)| s.tag == tag && draws_main(prj, s)).map(|(i, s)| (i, s.id, s.auxiliary)).collect();
    let others: Vec<u64> = rivals.iter().map(|r| r.1).filter(|id| *id != main).collect();
    if main_candidates(prj, &tag) == [main] && !rivals.contains(&(page, main, true)) {
        return Ok((main, others));
    }
    if !rivals.iter().any(|r| r.1 == main) {
        return Err(tr_fmt!("{}: symbol {} draws no main function; exchange the symbol first", tag, main));
    }
    let changed: Vec<(usize, u64)> = rivals.into_iter().filter(|(_, id, auxiliary)| *auxiliary == (*id == main)).map(|(page, id, _)| (page, id)).collect();
    released(prj, changed.iter().map(|c| c.0))?;
    for (page, id) in changed {
        if let Some(s) = prj.pages[page].symbols.iter_mut().find(|s| s.id == id) {
            s.auxiliary = id != main;
        }
    }
    Ok((main, others))
}

/// Exchanges the symbol of the placement `id` for `key` ([`ops::replace_symbol`]), which has as many connection points.
pub fn replace_symbol(prj: &mut Project, id: u64, key: &str) -> Result<(), String> {
    let (page, s, old) = drawn(prj, id)?;
    let key = &crate::symlib::inputs::taken_over(prj, key, &s.sym);
    let new = prj.symbol(key).ok_or_else(|| tr_fmt!("Unknown symbol: {}", key))?;
    if old.pins.len() != new.pins.len() {
        return Err(tr_fmt!("{}: symbol {} has {} connection points, the symbol drawn has {}", s.tag, key, new.pins.len(), old.pins.len()));
    }
    if representation::symbol_type(prj, page, key) != representation::symbol_type(prj, page, &s.sym) {
        let ty = representation::check_place(prj, prj.function_id(id).unwrap_or(id), page, key, id)?;
        if !s.is_placement() && !ty.main_allowed && main_candidates(prj, &s.tag) == [id] {
            return Err(only_main(&s.tag));
        }
    }
    released(prj, [page])?;
    routing::replace_symbol(prj, page, id, key).map(|_| ())
}
