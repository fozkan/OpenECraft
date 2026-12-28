//! A placed macro with parameters changes in place (roadmap 2.49 PR 3): what its values and its macro gave before is
//! compared with what they give now, child by child, and only the difference is written. A child of the same key keeps
//! its device, its wires, its connection points and what was changed by hand. Everything that is refused is found
//! before the first write.

use super::{children_on, given, live_items, source, MacroBox};
use crate::geom::{dist_to_segment, P};
use crate::macro_class::{self, MacroClassExt, Placed, VARIANT};
use crate::macros::Macro;
use crate::model::macro_class::{Child, ChildKind, Children, Values};
use crate::model::jumper_links;
use crate::model::line::ShieldExtent;
use crate::model::routing3d::ShieldEnds;
use crate::model::macros::MacroKind;
use crate::model::properties::ValueMap;
use crate::model::region::Region;
use crate::model::structure::StructureBox;
use crate::model::{Cable, CableDef, ConnDef, DeviceData, Dimension, ImageItem, JumperLink, Junction, Page, PartRef, Project, Shape, SymbolInst, TextItem, Wire};
use crate::netlist::{pin_designation, PinRef};
use crate::ops::{self, Clip};
use crate::symbols::{Func, SymbolDef};
use crate::symlib::{inputs, library_key, library_symbol, scale_of, scaled_key, Symbols};
use crate::{placements, properties, routing, symbol_inputs};
use openecraft_i18n::{tr, tr_fmt};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Two points nearer than this are one.
const TOUCH: f32 = 0.01;
/// The fields of a text and of a symbol that say where and what it is: compared by themselves, or not at all.
const TEXT: &[&str] = &["id", "pos"];
const SYMBOL: &[&str] = &[
    "id", "sym", "pos", "rot", "mirror", "tag", "label", "function", "block", "auxiliary", "pins", "pin_placements", "point_ids", "point_max", "point_values", "plc_bindings", "template", "sort_key", "values",
];
/// The fields of a cable that are the page's, and its values, which can be rows of the project.
const CABLE: &[&str] = &["id", "tag", "core_rows", "shields", "values"];

/// What a change of a placed macro did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changed {
    /// The drawing it has now.
    pub variant: String,
    pub added: BTreeSet<u64>,
    pub removed: BTreeSet<u64>,
    /// What was changed by hand and has the value of the macro now.
    pub overwritten: Vec<Overwritten>,
    /// Wires and graphics of the macro that were changed by hand, and stay as they are; terminals, plug pins and PLC
    /// points that keep their number or address where the macro has another one now.
    pub left: BTreeSet<u64>,
    /// Devices that went with their last symbol.
    pub removed_devices: Vec<String>,
}

/// A value set by hand that the macro wrote over.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overwritten {
    /// The item; 0 for a property of the device.
    pub item: u64,
    pub device: String,
    pub property: String,
    /// The value it had.
    pub value: String,
}

/// Gives the box `b` of page `page_i` the macro `m` with the values `values`. `had` is the macro it was placed from, if
/// it is still known: without it all that the macro draws is written anew, and what it leaves blank stays. Refused, with nothing changed, for
/// values the macro does not take and when a wire that is not the macro's would lose its connection point. The pages
/// `held` by another user stay as they are, as released ones do.
pub(super) fn apply(prj: &mut Project, (page_i, held): (usize, &BTreeSet<u64>), b: &MacroBox, had: Option<&Macro>, m: &Macro, values: &Values) -> Result<Changed, String> {
    let is = m.placed(prj, values)?;
    let was = had.and_then(|h| h.placed(prj, &b.values).ok());
    let page = &prj.pages[page_i];
    let live = live_items(page, b);
    if live.is_empty() {
        return Err(tr("The macro box has no items left").into());
    }
    if page.switched_off_items().iter().any(|s| b.items.contains(&s.item.id())) {
        return Err(tr_fmt!("Macro {}: an option switches some of its items off. Switch it on to change the macro", b.name));
    }
    let known = was.is_some();
    let was = was.unwrap_or_else(|| Placed { clip: macro_class::unset(prj, m, &is), ..is.clone() });
    // Of the same drawing the items without a key are told by their ids.
    let same_drawing = known && was.variant == is.variant && had.is_some_and(|h| source(h) == source(m));
    let undo = (prj.pages[page_i].clone(), prj.symbols.clone());
    let cores = (!prj.cables.is_empty()).then(|| {
        let shown = crate::line::show_cores(prj);
        (prj.clone(), shown)
    });
    let done = Change::plan(prj, page_i, b, live, was, is, How { known, same_drawing, held }).and_then(|c| c.run(prj, m));
    match done {
        Ok((children, items, changed)) => {
            let values = given(m, values);
            let chosen = values.get(VARIANT).is_some_and(|v| !v.trim().is_empty());
            if let Some(x) = prj.pages[page_i].macro_boxes.iter_mut().find(|x| x.id == b.id) {
                x.variant = match m.is_class() {
                    true if chosen => String::new(),
                    true => m.wanted.clone(),
                    false => m.variant.clone(),
                };
                x.children = if m.is_class() { children } else { Children::new() };
                (x.items, x.values, x.source) = (items, values, source(m));
            }
            if let Some((was, shown)) = &cores {
                crate::line::follow_drawn(prj, was, shown);
            }
            Ok(changed)
        }
        Err(e) => {
            (prj.pages[page_i], prj.symbols) = undo;
            if let Some((_, shown)) = &cores {
                crate::line::hide_cores(prj, shown);
            }
            Err(e)
        }
    }
}

#[derive(Clone, Copy)]
struct How<'a> {
    /// Whether the former drawing is known.
    known: bool,
    same_drawing: bool,
    /// The pages (ids) another user of a shared project has locked.
    held: &'a BTreeSet<u64>,
}

/// A child on the page with its items in the former and in the new drawing.
struct Pair {
    id: u64,
    was: u64,
    is: u64,
}

struct Change<'a> {
    page: usize,
    b: &'a MacroBox,
    live: BTreeSet<u64>,
    /// The former and the new drawing, where they are on the page.
    was: Clip,
    is: Clip,
    how: How<'a>,
    /// The keys of the new drawing.
    children: Children,
    symbols: Vec<Pair>,
    texts: Vec<Pair>,
    /// The symbols of the former drawing by their ids there, those that go too.
    there: HashMap<u64, u64>,
    /// Symbols and texts whose child is gone.
    going: BTreeSet<u64>,
    /// Children of the new drawing that are not on the page yet.
    fresh: Vec<Child>,
    /// The former and the new description of the page of a page macro.
    description: (String, String),
    out: Changed,
}

impl<'a> Change<'a> {
    /// Finds the items of the page and of the two drawings that are the same child.
    fn plan(prj: &Project, page_i: usize, b: &'a MacroBox, live: BTreeSet<u64>, mut was: Placed, mut is: Placed, how: How<'a>) -> Result<Self, String> {
        // An older macro names the symbols of a DXF import by keys the project has no more; a paste repairs them as well.
        for clip in [&mut was.clip, &mut is.clip].into_iter().filter(|c| c.has_old_dxf_keys()) {
            clip.repair_dxf_keys(prj);
        }
        let page = &prj.pages[page_i];
        let there = |c: &Child| match c.kind {
            ChildKind::Symbol => page.symbols.iter().any(|s| s.id == c.item),
            ChildKind::Text => page.texts.iter().any(|t| t.id == c.item),
        };
        let mut at: Children = b.children.iter().filter(|(_, c)| live.contains(&c.item) && there(c)).map(|(k, c)| (k.clone(), *c)).collect();
        if b.children.is_empty() {
            at = macro_class::rematch(&was.clip, &was.children, &ops::copy(page, &live));
        }
        let (mut old, mut new) = (was.clip, is.clip);
        into_place(page, &at, &was.children, &mut old, &mut new);
        // Jumpers by number of an older macro: a paste turns them into links as well.
        for clip in [&mut old, &mut new].into_iter().filter(|c| c.has_legacy_order()) {
            clip.upgrade_terminal_order(prj);
        }
        let there = at.iter().filter(|(_, c)| c.kind == ChildKind::Symbol).filter_map(|(key, c)| Some((was.children.get(key)?.item, c.item))).collect();
        let mut c = Change {
            page: page_i, b, live, was: old, is: new, how, symbols: Vec::new(), texts: Vec::new(), there, going: BTreeSet::new(), fresh: Vec::new(),
            description: (was.page_description, is.page_description),
            children: is.children, out: Changed { variant: is.variant, ..Default::default() },
        };
        let partners = c.partners(prj, &was.children);
        for (key, child) in &was.children {
            let partner = partners.get(key);
            match (at.get(key).filter(|x| x.kind == child.kind), partner) {
                (Some(on), Some(is)) => {
                    let pair = Pair { id: on.item, was: child.item, is: *is };
                    if child.kind == ChildKind::Symbol { c.symbols.push(pair) } else { c.texts.push(pair) }
                }
                // Never there: deleted by hand is known by the key the box still has.
                (None, Some(is)) if !how.known && !b.children.contains_key(key) => c.fresh.push(Child { kind: child.kind, item: *is }),
                _ => {}
            }
        }
        let paired: BTreeSet<u64> = c.symbols.iter().chain(&c.texts).map(|p| p.id).collect();
        let left = page.symbols.iter().map(|s| s.id).chain(page.texts.iter().map(|t| t.id)).filter(|id| c.live.contains(id) && !paired.contains(id));
        c.going = left.filter(|_| !how.same_drawing).collect();
        let taken: BTreeSet<Child2> = was.children.iter().filter_map(|(key, x)| Some((x.kind == ChildKind::Text, *partners.get(key)?))).collect();
        c.fresh.extend(c.children.values().filter(|x| !taken.contains(&(x.kind == ChildKind::Text, x.item))));
        Ok(c)
    }

    /// The item of the new drawing that each child `children` of the former one is: that of the same key, else what is
    /// drawn alike.
    fn partners(&self, prj: &Project, children: &Children) -> BTreeMap<String, u64> {
        let symbol = |clip: &Clip, id: u64| clip.symbols.iter().find(|s| s.id == id).map(|s| (s.sym.clone(), s.is_placement(), s.box_role.is_device() && s.size.is_none()));
        // A symbol becomes another one only if both are functions of a device.
        let exchangeable = |was: u64, is: u64| {
            let (Some(a), Some(b)) = (symbol(&self.was, was), symbol(&self.is, is)) else { return false };
            let tagged = |clip: &Clip, sym: &str| clip.symbol(prj, sym).is_some_and(|d| d.func.has_tag());
            a.1 == b.1 && (library_key(&a.0) == library_key(&b.0) || (!a.1 && a.2 && b.2 && tagged(&self.was, &a.0) && tagged(&self.is, &b.0)))
        };
        let mut out = BTreeMap::new();
        for (key, was) in children {
            if let Some(is) = self.children.get(key).filter(|is| is.kind == was.kind && (was.kind == ChildKind::Text || exchangeable(was.item, is.item))) {
                out.insert(key.clone(), is.item);
            }
        }
        if self.how.same_drawing {
            return out;
        }
        let rest: Children = children.iter().filter(|(key, _)| !out.contains_key(*key)).map(|(k, c)| (k.clone(), *c)).collect();
        let of = |kind: ChildKind| -> BTreeSet<u64> { children.iter().filter(|(_, c)| c.kind == kind).filter_map(|(key, _)| out.get(key)).copied().collect() };
        let (symbols, texts) = (of(ChildKind::Symbol), of(ChildKind::Text));
        let mut open = Clip { symbols: self.is.symbols.clone(), texts: self.is.texts.clone(), ..Default::default() };
        open.symbols.retain(|s| !symbols.contains(&s.id));
        open.texts.retain(|t| !texts.contains(&t.id));
        for (key, is) in macro_class::rematch_at((&self.was, P::default()), &rest, (&open, P::default())) {
            if is.kind == ChildKind::Text || rest.get(&key).is_some_and(|was| exchangeable(was.item, is.item)) {
                out.insert(key, is.item);
            }
        }
        out
    }

    fn run(mut self, prj: &mut Project, m: &Macro) -> Result<(Children, Vec<u64>, Changed), String> {
        let others = Others::find(&self, prj);
        self.out.left = others.left.clone();
        let mut refused = self.cut_off(prj, &others);
        let mut cables = self.cables_of(prj, &others);
        let page = &prj.pages[self.page];
        let before = (page.wires.clone(), points(&prj.symbol_table(), page, |_| true));
        self.out.removed.extend(others.going.iter().chain(&self.going));
        ops::delete(&mut prj.pages[self.page], &others.going);
        // What the wires of the box connected goes with them; every other wire keeps its points.
        let (keys, exchanged) = self.new_keys(prj);
        let plan = symbol_inputs::plan(prj, self.page, &keys)?;
        let mut lost = plan.lost.clone();
        lost.extend(self.points_that_go(prj, &exchanged));
        if m.autoconnect {
            self.drop_own_wires(prj, &lost);
        }
        refused.extend(symbol_inputs::wired(prj, &lost));
        if !refused.is_empty() {
            return Err(refused.join("\n"));
        }
        plan.apply(prj);
        for (id, key) in exchanged {
            ops::replace_symbol(prj, self.page, id, &key)?;
        }
        self.move_symbols(prj, &others);
        others.settle(&mut prj.pages[self.page]);
        // The last refusal: from here on more than the page and the symbols is written.
        let bridged = self.bridged(prj, &others, &before);
        if !bridged.is_empty() {
            return Err(bridged.join("\n"));
        }
        self.write_items(prj, &others)?;
        self.write_devices(prj);
        self.write_cables(prj, &others);
        let gone = self.tags_of(prj, &self.going);
        ops::delete(&mut prj.pages[self.page], &self.going);
        let mut children = self.add_fresh(prj, &others, &mut cables);
        self.drop_devices(prj, gone);
        for tag in cables {
            if let Some(i) = prj.cables.iter().position(|c| c.tag == tag).filter(|_| !ops::cable_in_use(prj, &tag)) {
                ops::remove_cable(prj, i);
                self.out.removed_devices.push(tag);
            }
        }
        prj.sync_device_ids();
        let page = &mut prj.pages[self.page];
        let (was, is) = &self.description;
        let new = if self.how.known { was != is } else { !is.is_empty() };
        if m.kind == MacroKind::Page && new && page.description != *is {
            if !self.how.known || page.description != *was {
                self.out.overwritten.push(Overwritten { property: "page.description".into(), value: page.description.clone(), ..Default::default() });
            }
            page.description.clone_from(is);
        }
        let mut items: BTreeSet<u64> = self.live.iter().chain(&self.out.added).filter(|id| !self.out.removed.contains(id)).copied().collect();
        if m.autoconnect {
            let wires = routing::apply_autoconnect_to(prj, self.page, &items, Some(&items));
            self.out.added.extend(&wires);
            items.extend(wires);
        }
        // The key of a child deleted by hand stays: it is not drawn again.
        for (key, child) in &self.children {
            if !children.contains_key(key) {
                if let Some(gone) = self.b.children.get(key).filter(|c| c.kind == child.kind && !items.contains(&c.item)) {
                    children.insert(key.clone(), *gone);
                }
            }
        }
        Ok((children, items.into_iter().collect(), self.out))
    }

    fn symbol(clip: &Clip, id: u64) -> Option<&SymbolInst> {
        clip.symbols.iter().find(|s| s.id == id)
    }

    /// The keys the paired symbols are drawn with now: those that only change their values, and those that become
    /// another library symbol.
    fn new_keys(&self, prj: &mut Project) -> (Keys, Keys) {
        let (mut values, mut exchanged) = (Vec::new(), Vec::new());
        for pair in &self.symbols {
            let (Some(was), Some(is)) = (Self::symbol(&self.was, pair.was), Self::symbol(&self.is, pair.is)) else { continue };
            let Some(sym) = prj.pages[self.page].symbols.iter().find(|s| s.id == pair.id).map(|s| s.sym.clone()) else { continue };
            fn def<'c>(clip: &'c Clip, key: &str) -> Option<&'c crate::symlib::UserSymbol> {
                clip.symbol_defs.iter().find(|u| u.key == library_key(key))
            }
            let mut library = library_key(&sym).to_string();
            if !self.how.known || library_key(&was.sym) != library_key(&is.sym) || def(&self.was, &was.sym) != def(&self.is, &is.sym) {
                library = match def(&self.is, &is.sym) {
                    Some(u) => ops::merge_symbol_definitions(prj, std::slice::from_ref(u)).remove(0),
                    None => library_key(&is.sym).to_string(),
                };
            }
            let (before, after) = (if self.how.known { inputs::values_of(&was.sym) } else { Default::default() }, inputs::values_of(&is.sym));
            let mut set = inputs::values_of(&sym);
            for name in before.keys().chain(after.keys()).filter(|n| before.get(*n) != after.get(*n)) {
                match after.get(name) {
                    Some(value) => set.insert(name.clone(), value.clone()),
                    None => set.remove(name),
                };
            }
            let scale = if !self.how.known || (scale_of(&was.sym).1 - scale_of(&is.sym).1).abs() > f32::EPSILON { scale_of(&is.sym).1 } else { scale_of(&sym).1 };
            let mut key = library.clone();
            if let Some(u) = library_symbol(prj, &library) {
                set.retain(|name, _| u.inputs.iter().any(|i| i.name == *name));
                key = scaled_key(&inputs::with_values(&library, &set), scale);
            }
            if key == sym {
                continue;
            }
            if library == library_key(&sym) && library_symbol(prj, &key).is_some() { values.push((pair.id, key)) } else { exchanged.push((pair.id, key)) }
        }
        (values, exchanged)
    }

    /// The connection points of the symbols that go, and those that a symbol drawn with another one has no more.
    fn points_that_go(&self, prj: &Project, exchanged: &[(u64, String)]) -> Vec<PinRef> {
        let mut lost = Vec::new();
        for (sym, s) in prj.pages[self.page].symbols.iter().enumerate() {
            let kept = match exchanged.iter().find(|(id, _)| *id == s.id) {
                Some((_, key)) => prj.symbol(key).map_or(0, |d| d.pins.len()),
                None if self.going.contains(&s.id) => 0,
                None => continue,
            };
            let points = prj.symbol(&s.sym).map_or(0, |d| d.pins.len());
            lost.extend((kept..points).map(|pin| PinRef { page: self.page, sym, pin }));
        }
        // Points of the macro that touch only each other go together.
        let at: Vec<P> = lost.iter().filter_map(|pin| pin.world(prj)).collect();
        let page = &prj.pages[self.page];
        let all = pins(&prj.symbol_table(), page, |_| true);
        let inner = |q: P| {
            let here = |list: &[P]| list.iter().filter(|x| x.same(q)).count();
            here(&at) > 1 && here(&at) == here(&all) && !page.wires.iter().any(|w| dist_to_segment(q, w.a, w.b) < TOUCH)
        };
        lost.retain(|pin| !pin.world(prj).is_some_and(inner));
        lost
    }

    /// What is outside the box and connected to a wire of the macro that goes: wires that end at it and connection points
    /// on it. Nothing would be left to connect them to.
    fn cut_off(&self, prj: &Project, others: &Others) -> Vec<String> {
        let page = &prj.pages[self.page];
        let ends: Vec<(&Wire, P)> = page.wires.iter().filter(|w| !self.live.contains(&w.id)).flat_map(|w| [(w, w.a), (w, w.b)]).collect();
        let symbols = prj.symbol_table();
        let outside = points(&symbols, page, |s| !self.live.contains(&s.id));
        let new_points: Vec<P> = self.is.symbols.iter().filter_map(|s| Some((s, self.is.symbol(prj, &s.sym)?))).flat_map(|(s, d)| (0..d.pins.len()).map(|i| d.pin_world(i, s.pos, s.rot, s.mirror)).collect::<Vec<_>>()).collect();
        let kept = |q: P| {
            let on_new = self.is.wires.iter().any(|w| dist_to_segment(q, w.a, w.b) < TOUCH) || new_points.iter().any(|x| x.same(q));
            on_new || pins(&symbols, page, |s| self.live.contains(&s.id)).iter().any(|x| x.same(q))
        };
        let mut out: Vec<String> = Vec::new();
        for gone in page.wires.iter().filter(|w| others.going.contains(&w.id)) {
            for (w, q) in ends.iter().filter(|(_, q)| dist_to_segment(*q, gone.a, gone.b) < TOUCH && !kept(*q)) {
                let refusal = tr_fmt!("Wire {} ends at a line of the macro that would go. Remove the wire first", wire_name(page, w, *q));
                if !out.contains(&refusal) {
                    out.push(refusal);
                }
            }
            for (id, pin, _) in outside.iter().filter(|(.., q)| dist_to_segment(*q, gone.a, gone.b) < TOUCH && !kept(*q)) {
                let Some(sym) = page.symbols.iter().position(|s| s.id == *id) else { continue };
                let refusal = tr_fmt!("Connection point {} is at a line of the macro that would go. Move the device first", pin_designation(prj, PinRef { page: self.page, sym, pin: *pin }));
                if !out.contains(&refusal) {
                    out.push(refusal);
                }
            }
        }
        out
    }

    /// Wires that followed a connection point and run over that of another device now, which they would bridge. `before`:
    /// the wires and the connection points of the page as they were. The macro says itself where its wires are.
    fn bridged(&self, prj: &Project, others: &Others, (wires, were): &(Vec<Wire>, Vec<Point>)) -> Vec<String> {
        let page = &prj.pages[self.page];
        let old: HashMap<u64, &Wire> = wires.iter().map(|w| (w.id, w)).collect();
        let followed: Vec<(&Wire, &Wire)> = page.wires.iter().filter(|w| !others.places.contains_key(&w.id)).filter_map(|w| Some((*old.get(&w.id)?, w))).filter(|(old, w)| !old.a.same(w.a) || !old.b.same(w.b)).collect();
        if followed.is_empty() {
            return Vec::new();
        }
        let mut now: Vec<(String, Point)> = Vec::new();
        for (id, pin, q) in points(&prj.symbol_table(), page, |s| !self.going.contains(&s.id)) {
            now.push((page.symbols.iter().find(|s| s.id == id).map(|s| s.tag.clone()).unwrap_or_default(), (id, pin, q)));
        }
        for s in self.is.symbols.iter().filter(|s| self.fresh.contains(&Child { kind: ChildKind::Symbol, item: s.id })) {
            if let Some(d) = self.is.symbol(prj, &s.sym) {
                now.extend((0..d.pins.len()).map(|i| (s.tag.clone(), (0, i, d.pin_world(i, s.pos, s.rot, s.mirror)))));
            }
        }
        let mut out: Vec<String> = Vec::new();
        for (old, w) in followed {
            let over = |(id, pin, q): &Point| {
                let was_on = || were.iter().any(|(i, p, at)| (i, p) == (id, pin) && dist_to_segment(*at, old.a, old.b) < TOUCH);
                !q.same(w.a) && !q.same(w.b) && dist_to_segment(*q, w.a, w.b) < TOUCH && !was_on()
            };
            if let Some((tag, _)) = now.iter().find(|(_, point)| over(point)) {
                let end = if old.a.same(w.a) { old.b } else { old.a };
                out.push(tr_fmt!("Wire {} would run over a connection point of {} and bridge it. Remove the wire first", wire_name(page, w, end), tag));
            }
        }
        out
    }

    /// Takes away the automatic connections of the macro at the points `lost`: its own wires do not hold them.
    fn drop_own_wires(&mut self, prj: &mut Project, lost: &[PinRef]) {
        let points: Vec<P> = lost.iter().filter_map(|pin| pin.world(prj)).collect();
        let page = &prj.pages[self.page];
        let outer = outer_points(&prj.symbol_table(), page, &self.live);
        let own = |w: &&Wire| self.live.contains(&w.id) && points.iter().any(|q| w.a.same(*q) || w.b.same(*q)) && !touches(w, &outer);
        let ids: BTreeSet<u64> = page.wires.iter().filter(own).map(|w| w.id).collect();
        ops::delete(&mut prj.pages[self.page], &ids);
        self.out.removed.extend(ids);
    }

    /// Puts the symbols where the new drawing has them, unless they were moved by hand; the wires follow their points.
    fn move_symbols(&self, prj: &mut Project, others: &Others) {
        let symbols = prj.symbol_table();
        let page = &mut prj.pages[self.page];
        let mut moves: Vec<(P, P)> = Vec::new();
        for pair in &self.symbols {
            let (Some(was), Some(is)) = (Self::symbol(&self.was, pair.was), Self::symbol(&self.is, pair.is)) else { continue };
            let Some(s) = page.symbols.iter_mut().find(|s| s.id == pair.id) else { continue };
            let place = |s: &SymbolInst| (s.pos.key(), s.rot, s.mirror);
            if place(s) == place(is) || (self.how.known && (place(was) == place(is) || place(s) != place(was))) {
                continue;
            }
            if let Some(d) = symbols.get(&s.sym) {
                moves.extend((0..d.pins.len()).map(|i| (d.pin_world(i, s.pos, s.rot, s.mirror), d.pin_world(i, is.pos, is.rot, is.mirror))));
            }
            (s.pos, s.rot, s.mirror) = (is.pos, is.rot, is.mirror);
        }
        // What is connected to a wire of the macro follows its ends.
        for new in &others.wires {
            if let Some((old, _)) = others.places.get(&new.id).filter(|(old, _)| old.len() == 2) {
                moves.extend([(old[0], new.a), (old[1], new.b)]);
            }
        }
        moves.retain(|(a, b)| !a.same(*b));
        ops::follow_points(page, &moves);
    }

    /// Writes what differs between the two drawings into the items that stay.
    fn write_items(&mut self, prj: &mut Project, others: &Others) -> Result<(), String> {
        let known = self.how.known;
        let page = &mut prj.pages[self.page];
        others.write(page);
        self.out.overwritten.extend(others.overwritten.iter().cloned());
        for pair in &self.texts {
            let find = |clip: &Clip, id: u64| clip.texts.iter().find(|t| t.id == id).cloned();
            let (Some(was), Some(is)) = (find(&self.was, pair.was), find(&self.is, pair.is)) else { continue };
            let Some(t) = page.texts.iter_mut().find(|t| t.id == pair.id) else { continue };
            if !known || (t.pos.same(was.pos) && !was.pos.same(is.pos)) {
                t.pos = is.pos;
            }
            if let Some(new) = merged(t, known.then_some(&was), &is, TEXT, pair.id, "", &mut self.out.overwritten)? {
                *t = new;
            }
        }
        let labels = self.new_labels(prj);
        for pair in &self.symbols {
            let (Some(was), Some(is)) = (Self::symbol(&self.was, pair.was), Self::symbol(&self.is, pair.is)) else { continue };
            let points = self.former_points(prj, was, is);
            let label = labels.get(&pair.id).copied();
            if label == Some(Label::Kept) {
                self.out.left.insert(pair.id);
            }
            let Some(s) = prj.pages[self.page].symbols.iter_mut().find(|s| s.id == pair.id) else { continue };
            if let Some(mut new) = merged(s, known.then_some(was), is, SYMBOL, pair.id, &s.tag, &mut self.out.overwritten)? {
                // In memory only: the text the item was read from does not have them.
                (new.device, new.cable_ref) = (s.device, s.cable_ref);
                *s = new;
            }
            if label == Some(Label::Taken) {
                note(&mut self.out.overwritten, pair.id, &s.tag, "label", &s.label, if known { &was.label } else { "" });
                s.label.clone_from(&is.label);
            }
            if s.pins.len() == is.pins.len() && points.len() == is.pins.len() {
                let was = s.pins.clone();
                for ((mine, new), old) in s.pins.iter_mut().zip(&is.pins).zip(&points) {
                    if if known { old.as_ref() != Some(new) } else { !new.is_empty() } {
                        mine.clone_from(new);
                    }
                }
                // A point that is new has no designation of anyone yet.
                for ((mine, old), _) in was.iter().zip(&points).zip(&s.pins).filter(|((mine, _), now)| mine != now) {
                    if let Some(old) = old {
                        note(&mut self.out.overwritten, pair.id, &s.tag, "pins", mine, if known { old } else { "" });
                    }
                }
            }
            let tag = s.tag.clone();
            let keys: BTreeSet<String> = was.values.rest().keys().chain(is.values.rest().keys()).filter(|k| if known { was.values.text(k) != is.values.text(k) } else { is.values.text(k).is_some_and(|t| !t.is_empty()) }).cloned().collect();
            for key in keys {
                let text = |x: &SymbolInst| properties::map_text(prj, &x.values, &key).map(|t| t.into_owned()).unwrap_or_default();
                let (old, new) = (if known { text(was) } else { String::new() }, text(is));
                let mine = prj.pages[self.page].symbols.iter().find(|s| s.id == pair.id).map(|s| prj.function_of(s)).and_then(|f| properties::own(prj, f.id, &f.values, &key)).map(|t| t.into_owned()).unwrap_or_default();
                if mine != new {
                    note(&mut self.out.overwritten, pair.id, &tag, &key, &mine, &old);
                    prj.put_function_value(pair.id, &key, &new);
                }
            }
        }
        Ok(())
    }

    /// What becomes of the designations of the symbols that stay, by their ids; those without another one are left out.
    /// The insertion gave a terminal, a plug pin and a PLC point the next free number or address: it is only exchanged
    /// for another one while it is that of the macro, and when no other has the new one. The points of a device change
    /// together, as in a strip that is numbered anew, or not at all.
    fn new_labels(&self, prj: &Project) -> HashMap<u64, Label> {
        let known = self.how.known;
        let mut out = HashMap::new();
        let mut open: Vec<(&SymbolInst, Func, &str)> = Vec::new();
        for pair in &self.symbols {
            let (Some(was), Some(is)) = (Self::symbol(&self.was, pair.was), Self::symbol(&self.is, pair.is)) else { continue };
            let Some(s) = prj.pages[self.page].symbols.iter().find(|s| s.id == pair.id) else { continue };
            if s.label == is.label || if known { was.label == is.label } else { is.label.is_empty() } {
                continue;
            }
            match prj.symbol(&s.sym).filter(|d| !s.is_placement() && numbered(s, d, &is.label)) {
                Some(def) if known && s.label == was.label => open.push((s, s.func(&def), &is.label)),
                Some(_) if known => {
                    out.insert(s.id, Label::Kept);
                }
                Some(_) if !s.label.is_empty() => {}
                _ => {
                    out.insert(s.id, Label::Taken);
                }
            }
        }
        let level = |s: &SymbolInst| s.own_level().unwrap_or(1);
        let has_it = |o: &SymbolInst, (s, func, label): &(&SymbolInst, Func, &str)| {
            let gets = open.iter().find(|(x, ..)| x.id == o.id).map_or(o.label.as_str(), |(.., label)| label);
            o.id != s.id && o.tag == s.tag && gets == *label && !o.is_placement() && level(o) == level(s) && prj.symbol(&o.sym).is_some_and(|d| o.func(&d) == *func)
        };
        let blocked: Vec<_> = open.iter().filter(|x| prj.pages.iter().flat_map(|p| &p.symbols).any(|o| has_it(o, x))).collect();
        for (s, func, _) in &open {
            let kept = blocked.iter().any(|(b, f, _)| b.tag == s.tag && f == func);
            out.insert(s.id, if kept { Label::Kept } else { Label::Taken });
        }
        out
    }

    /// The designation the former drawing gave each connection point of `is`; `None` for a point it did not show.
    fn former_points(&self, prj: &Project, was: &SymbolInst, is: &SymbolInst) -> Vec<Option<String>> {
        let u = self.is.symbol_defs.iter().find(|u| u.key == library_key(&is.sym)).or_else(|| library_symbol(prj, &is.sym)).filter(|u| !u.inputs.is_empty() && library_key(&was.sym) == library_key(&is.sym));
        let Some(u) = u else { return (0..is.pins.len()).map(|i| was.pins.get(i).cloned()).collect() };
        let (old, new) = (inputs::resolve(u, &inputs::values_of(&was.sym)).1, inputs::resolve(u, &inputs::values_of(&is.sym)).1);
        new.iter().map(|i| old.iter().position(|o| o == i).and_then(|at| was.pins.get(at).cloned())).collect()
    }

    /// Gives the devices of the symbols that stay what the new drawing has in place of the former one.
    fn write_devices(&mut self, prj: &mut Project) {
        for part in self.is.parts.iter() {
            if !prj.parts.iter().any(|p| p.number == part.number) {
                prj.parts.push(part.clone());
            }
        }
        let mut done: BTreeSet<String> = BTreeSet::new();
        for pair in &self.symbols {
            let (Some(was), Some(is)) = (Self::symbol(&self.was, pair.was), Self::symbol(&self.is, pair.is)) else { continue };
            let Some(tag) = prj.pages[self.page].symbols.iter().find(|s| s.id == pair.id).map(|s| s.tag.clone()).filter(|t| !t.is_empty() && !done.contains(t)) else { continue };
            let none = DeviceData::default();
            let mut old = self.was.devices.get(&was.tag).unwrap_or(&none).clone();
            let mut new = self.is.devices.get(&is.tag).unwrap_or(&none).clone();
            let mine = prj.devices.get(&tag).unwrap_or(&none);
            if !self.how.known {
                // What the macro leaves blank stays as it is on the page.
                old = DeviceData::default();
                if new.description.is_empty() {
                    old.description.clone_from(&mine.description);
                    new.description.clone_from(&mine.description);
                }
                if !new.parts.iter().any(|p| p.role.is_main()) {
                    let main: Vec<PartRef> = mine.parts.iter().filter(|p| p.role.is_main()).take(1).cloned().collect();
                    old.parts.clone_from(&main);
                    new.parts.splice(0..0, main);
                }
                new.values.retain(|_, v| !v.is_empty());
            }
            // A lone contact brings no part, as when it is pasted.
            let draws_main = self.symbols.iter().filter_map(|p| prj.pages[self.page].symbols.iter().find(|s| s.id == p.id && s.tag == tag)).any(|s| placements::draws_main(prj, s));
            if draws_main {
                Self::write_parts(prj, self.how.held, &tag, &old, &new, &mut self.out.overwritten);
            }
            if old.description != new.description {
                let device = prj.devices.entry(tag.clone()).or_default();
                note(&mut self.out.overwritten, 0, &tag, "device.description", &device.description, &old.description);
                device.description.clone_from(&new.description);
            }
            let keys: BTreeSet<&String> = old.values.keys().chain(new.values.keys()).filter(|k| old.values.get(*k) != new.values.get(*k) && *k != "device.material_owner").collect();
            for key in keys {
                let text = |d: &DeviceData| properties::map_text(prj, &d.values, key).map(|t| t.into_owned()).unwrap_or_default();
                let (had, gets) = (text(&old), text(&new));
                let mine = prj.device_own(&tag, key).map(|t| t.into_owned()).unwrap_or_default();
                if mine != gets {
                    note(&mut self.out.overwritten, 0, &tag, key, &mine, &had);
                    prj.devices.entry(tag.clone()).or_default();
                    prj.put_device_value(&tag, key, &gets);
                }
            }
            done.insert(tag);
        }
    }

    /// Gives the cables that stay the data the new drawing has in place of the former one.
    fn write_cables(&mut self, prj: &mut Project, others: &Others) {
        let known = self.how.known;
        for k in &others.cables {
            let find = |clip: &Clip, tag: &str| clip.cables.iter().find(|c| c.tag == tag).cloned();
            let Some(mut is) = find(&self.is, &k.is) else { continue };
            let mut was = find(&self.was, &k.was).filter(|_| known).unwrap_or_default();
            // The shield of an older macro is in fields the cables of the project do not have any more.
            is.migrate_shield(|| 0);
            was.migrate_shield(|| 0);
            let Some(at) = prj.cables.iter().position(|c| c.tag == k.tag) else { continue };
            let from = self.out.overwritten.len();
            if let Ok(Some(mut new)) = merged::<Cable>(&prj.cables[at], known.then_some(&was), &is, CABLE, 0, &k.tag, &mut self.out.overwritten) {
                new.rename_core_rows(&prj.cables[at].core_list());
                prj.cables[at] = new;
            }
            let shield = |c: &Cable| c.overall_shield().map(|s| (s.extent == ShieldExtent::All, c.shield_ends()));
            let (had, gets, mine) = (shield(&was), shield(&is), shield(&prj.cables[at]));
            if had != gets && mine != gets {
                let on = |s: Option<(bool, ShieldEnds)>| s.map_or(String::new(), |s| s.0.to_string());
                let ends = |s: Option<(bool, ShieldEnds)>| serde_json::to_value(s.unwrap_or_default().1).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
                note(&mut self.out.overwritten, 0, &k.tag, "shielded", &on(mine), &on(had));
                note(&mut self.out.overwritten, 0, &k.tag, "shield_ends", &ends(mine), &ends(had));
                match gets {
                    Some((on, ends)) => {
                        let id = prj.new_id();
                        prj.cables[at].set_shielded(on, || id);
                        prj.cables[at].set_shield_ends(ends, || id);
                    }
                    None => prj.cables[at].shields.retain(|s| !matches!(s.extent, ShieldExtent::All | ShieldExtent::None)),
                }
            }
            self.write_cores(prj, at, &was, &is);
            self.out.overwritten[from..].iter_mut().for_each(|o| o.property.insert_str(0, "cable."));
            if !known {
                is.values.retain(|_, v| !v.is_empty());
            }
            for key in was.values.keys().chain(is.values.keys()).filter(|k| was.values.get(*k) != is.values.get(*k)).collect::<BTreeSet<_>>() {
                let text = |c: &Cable| properties::map_text(prj, &c.values, key).map(|t| t.into_owned()).unwrap_or_default();
                let (had, gets) = (text(&was), text(&is));
                let mine = prj.cables[at].own(prj, key).map(|t| t.into_owned()).unwrap_or_default();
                if mine != gets {
                    note(&mut self.out.overwritten, 0, &k.tag, key, &mine, &had);
                    prj.put_cable_value(&k.tag, key, &gets);
                }
            }
        }
    }

    /// The colour and cross-section of the cores of the cable `at`, those of the former drawing `was` by their name or, if
    /// it took the place of one that is gone, by that.
    fn write_cores(&mut self, prj: &mut Project, at: usize, was: &Cable, is: &Cable) {
        let (old, new) = (was.core_list(), is.core_list());
        for (i, name) in new.iter().enumerate() {
            let own = |c: &Cable, name: &str| c.core_row(name).map(|r| [r.color.clone(), r.cross_section.clone()]).unwrap_or_default();
            let (had, gets, mine) = (own(was, old.get(i).filter(|o| !old.contains(name) && !new.contains(o)).unwrap_or(name)), own(is, name), own(&prj.cables[at], name));
            for (n, field) in ["color", "cross_section"].into_iter().enumerate() {
                if had[n] == gets[n] || mine[n] == gets[n] {
                    continue;
                }
                let id = prj.new_id();
                let Some(row) = prj.cables[at].core_row_mut(name, || id) else { continue };
                *(if n == 0 { &mut row.color } else { &mut row.cross_section }) = gets[n].clone();
                note(&mut self.out.overwritten, 0, &prj.cables[at].tag, &format!("core {name} {field}"), &mine[n], &had[n]);
            }
        }
    }

    fn write_parts(prj: &mut Project, held: &BTreeSet<u64>, tag: &str, old: &DeviceData, new: &DeviceData, out: &mut Vec<Overwritten>) {
        let main = |d: &DeviceData| d.parts.iter().find(|p| p.role.is_main()).map(|p| p.number.clone()).unwrap_or_default();
        let (had, gets) = (main(old), main(new));
        if had != gets {
            let id = prj.new_id();
            let device = prj.devices.entry(tag.to_string()).or_default();
            let mine = main(device);
            if macro_class::set_main_part(device, &gets, id) {
                note(out, 0, tag, macro_class::PART, &mine, &had);
                // The functions were paired with the templates of the part there was. Released pages and those another
                // user holds stay as they are, the others are not copied.
                let chosen = |p: &Page| !p.locked && !held.contains(&p.id) && p.symbols.iter().any(|s| s.tag == tag && s.template != 0);
                for p in prj.pages.iter_mut().filter(|p| chosen(p)) {
                    p.symbols.iter_mut().filter(|s| s.tag == tag).for_each(|s| s.template = 0);
                }
            }
        }
        // Accessories by their place in the list.
        let more = |d: &DeviceData| d.parts.iter().filter(|p| !p.role.is_main()).cloned().collect::<Vec<PartRef>>();
        let (had, gets) = (more(old), more(new));
        for i in 0..had.len().max(gets.len()) {
            let (a, b) = (had.get(i), gets.get(i));
            if a.map(|p| &p.number) == b.map(|p| &p.number) {
                continue;
            }
            let id = prj.new_id();
            let device = prj.devices.entry(tag.to_string()).or_default();
            let at = a.and_then(|a| device.parts.iter().position(|p| !p.role.is_main() && p.number == a.number));
            match (at, b) {
                (Some(at), Some(b)) => device.parts[at].number.clone_from(&b.number),
                (Some(at), None) => {
                    device.parts.remove(at);
                }
                (None, Some(b)) if a.is_none() && !device.parts.iter().any(|p| !p.role.is_main() && p.number == b.number) => device.parts.push(PartRef { id, ..b.clone() }),
                _ => {}
            }
        }
    }

    fn tags_of(&self, prj: &Project, ids: &BTreeSet<u64>) -> BTreeSet<String> {
        prj.pages[self.page].symbols.iter().filter(|s| ids.contains(&s.id) && !s.tag.is_empty() && !s.is_cable_symbol()).map(|s| s.tag.clone()).collect()
    }

    /// The cables of the items that go.
    fn cables_of(&self, prj: &Project, others: &Others) -> BTreeSet<String> {
        let page = &prj.pages[self.page];
        let goes = |id: u64| others.going.contains(&id) || self.going.contains(&id);
        let symbols = page.symbols.iter().filter(|s| goes(s.id) && s.is_cable_symbol()).map(|s| s.tag.as_str());
        let wires = page.wires.iter().filter(|w| goes(w.id)).map(|w| w.cable.as_str());
        let points = page.conn_defs.iter().filter(|c| goes(c.id)).map(|c| c.cable.as_str());
        let lines = page.cable_defs.iter().filter(|c| goes(c.id)).map(|c| c.cable.as_str());
        symbols.chain(wires).chain(points).chain(lines).filter(|t| !t.is_empty()).map(String::from).collect()
    }

    /// The device of a child that went has no place any more, unless it is drawn or mounted elsewhere, or is a plug with
    /// a definition the macro did not bring: that one exists without a placed pin.
    fn drop_devices(&mut self, prj: &mut Project, tags: BTreeSet<String>) {
        let brought = self.was.plugs.values().any(|d| d.definition.is_some());
        for tag in tags {
            let defined = !brought && prj.plugs.get(&tag).is_some_and(|d| d.definition.is_some());
            let mounted = prj.layout.enclosures.iter().any(|e| e.device_tag == tag || e.items.iter().any(|i| i.tag == tag));
            let drawn = prj.whole_project().pages.iter().flat_map(|p| &p.symbols).any(|s| s.tag == tag);
            if mounted || drawn || defined {
                continue;
            }
            prj.devices.remove(&tag);
            prj.strips.remove(&tag);
            prj.plugs.remove(&tag);
            prj.plc_cards.remove(&tag);
            self.out.removed_devices.push(tag);
        }
    }

    /// Pastes what only the new drawing has. A symbol of a device that stays belongs to it. What a paste cannot know, as
    /// the devices, cables and strips that stay are not in it, is written after: the cables of the lines and the jumpers.
    /// Returns the items of the page by the keys of the new drawing; `left` gets the cables that items were taken off.
    fn add_fresh(&mut self, prj: &mut Project, others: &Others, left: &mut BTreeSet<String>) -> Children {
        let is_fresh = |kind: ChildKind, id: u64| self.fresh.contains(&Child { kind, item: id });
        let mut clip = Clip { anchor: Some(P::default()), ..self.is.clone() };
        clip.symbols.retain(|s| is_fresh(ChildKind::Symbol, s.id));
        clip.texts.retain(|t| is_fresh(ChildKind::Text, t.id));
        others.only_fresh(&mut clip);
        // The devices and cables there are, by their names in the drawing.
        let mut cables: HashMap<String, String> = others.cables.iter().map(|k| (k.is.clone(), k.tag.clone())).collect();
        let mut tags: HashMap<String, String> = HashMap::new();
        let mut on_page: HashMap<u64, u64> = HashMap::new();
        for pair in &self.symbols {
            on_page.insert(pair.is, pair.id);
            let mine = prj.pages[self.page].symbols.iter().find(|s| s.id == pair.id);
            if let (Some(is), Some(mine)) = (Self::symbol(&self.is, pair.is).filter(|s| !s.tag.is_empty()), mine) {
                tags.entry(is.tag.clone()).or_insert_with(|| mine.tag.clone());
            }
        }
        for (is, mine) in &cables {
            tags.entry(is.clone()).or_insert_with(|| mine.clone());
        }
        let used: BTreeSet<String> = clip.symbols.iter().map(|s| s.tag.clone()).filter(|t| !t.is_empty() && !tags.contains_key(t)).collect();
        clip.devices.retain(|tag, _| used.contains(tag));
        clip.device_part_additions.retain(|tag, _| used.contains(tag));
        clip.strips.retain(|tag, _| used.contains(tag));
        clip.plugs.retain(|tag, _| used.contains(tag));
        clip.plc_cards.retain(|tag, _| used.contains(tag));
        let changed: Vec<&Line> = others.lines.iter().filter(|l| if self.how.known { l.was != l.is } else { !l.is.0.is_empty() }).collect();
        let mut wanted = cable_tags(&clip);
        wanted.extend(used.iter().cloned().chain(changed.iter().map(|l| l.is.0.clone())));
        // A paste gives lines their cable and core only with the cable: one that stays goes along as a copy.
        clip.cables.retain(|c| wanted.contains(&c.tag));
        clip.cables.sort_by_key(|c| cables.contains_key(&c.tag));
        // A line for each cable tells the tag it gets, and is a paste without other items; it goes again.
        let drawn = clip.wires.len();
        clip.wires.extend(clip.cables.iter().zip(0..).map(|(c, i)| Wire { id: u64::MAX - i, cable: c.tag.clone(), ..Default::default() }));
        let keys: BTreeSet<String> = clip.symbols.iter().map(|s| library_key(&s.sym).to_string()).collect();
        clip.symbol_defs.retain(|u| keys.contains(&u.key));
        for s in clip.symbols.iter_mut() {
            if let Some(tag) = tags.get(&s.tag) {
                s.set_tag(tag.clone());
            }
        }
        let numbering = prj.numbering.clone();
        let mut ids = ops::paste(prj, self.page, &clip, P::default());
        let mut copies: HashMap<String, String> = HashMap::new();
        let carriers: BTreeSet<u64> = prj.pages[self.page].wires.iter().filter(|w| ids.contains(&w.id)).zip(&clip.wires).skip(drawn).map(|(w, of)| {
            match cables.get(&of.cable) {
                Some(stays) => drop(copies.insert(w.cable.clone(), stays.clone())),
                None => drop(cables.insert(of.cable.clone(), w.cable.clone())),
            }
            w.id
        }).collect();
        ops::delete(&mut prj.pages[self.page], &carriers);
        ids.retain(|id| !carriers.contains(id));
        clip.wires.truncate(drawn);
        let all: Children = clip.symbols.iter().map(|s| (ChildKind::Symbol, s.id)).chain(clip.texts.iter().map(|t| (ChildKind::Text, t.id))).map(|(kind, item)| (format!("{kind:?}{item}"), Child { kind, item })).collect();
        let mut pasted: HashMap<Child2, u64> = HashMap::new();
        for (key, new) in children_on(&prj.pages[self.page], &ids, &clip, &all) {
            pasted.insert((all[&key].kind == ChildKind::Text, all[&key].item), new.item);
        }
        for s in &self.is.symbols {
            let Some(id) = pasted.get(&(false, s.id)).copied() else { continue };
            let function = on_page.get(&s.function).copied().filter(|_| s.is_placement());
            let block = on_page.get(&s.block).copied().filter(|_| s.block != 0);
            let tag = tags.get(&s.tag).cloned();
            let Some(new) = prj.pages[self.page].symbols.iter_mut().find(|x| x.id == id) else { continue };
            new.function = function.unwrap_or(new.function);
            new.block = block.unwrap_or(new.block);
            if let Some(tag) = tag {
                new.set_tag(tag);
            }
        }
        self.give_cables(prj, others, &cables, &changed, (&ids, &copies), left);
        for copy in copies.iter().filter(|(copy, stays)| copy != stays).map(|(copy, _)| copy) {
            if let Some(i) = prj.cables.iter().position(|c| c.tag == *copy) {
                ops::remove_cable(prj, i);
            }
        }
        self.write_jumpers(prj, &pasted);
        prj.drop_unused_tags(numbering);
        self.out.added.extend(&ids);
        let pair_of = |c: &Child| if c.kind == ChildKind::Text { &self.texts } else { &self.symbols }.iter().find(|p| p.is == c.item).map(|p| p.id);
        let item = |c: &Child| pair_of(c).or_else(|| pasted.get(&(c.kind == ChildKind::Text, c.item)).copied());
        self.children.iter().filter_map(|(key, c)| Some((key.clone(), Child { kind: c.kind, item: item(c)? }))).collect()
    }

    /// Gives the new items (`fresh`: their ids, and the cables that stay by the tags of their copies) the cable that
    /// stays, and the items that stay the one they have in the new drawing (`changed`; [`merged`] gives them the core).
    /// `cables`: the tags of the page by those of the new drawing.
    fn give_cables(&mut self, prj: &mut Project, others: &Others, cables: &HashMap<String, String>, changed: &[&Line], (ids, copies): (&BTreeSet<u64>, &HashMap<String, String>), left: &mut BTreeSet<String>) {
        let page = &prj.pages[self.page];
        let lines = page.wires.iter().map(|w| (w.id, w.cable.as_str())).chain(page.conn_defs.iter().map(|c| (c.id, c.cable.as_str()))).chain(page.cable_defs.iter().map(|c| (c.id, c.cable.as_str())));
        let mine: HashMap<u64, &str> = lines.chain(page.symbols.iter().filter(|s| !s.is_placement()).map(|s| (s.id, prj.function_of(s).values.cable()))).collect();
        let mut new: HashMap<u64, String> = mine.iter().filter(|(id, _)| ids.contains(id)).filter_map(|(id, cable)| Some((*id, copies.get(*cable)?.clone()))).collect();
        for l in changed {
            let Some(&cable) = mine.get(&l.id) else { continue };
            let gets = match cables.get(&l.is.0) {
                Some(tag) => tag.as_str(),
                None if l.is.0.is_empty() => "",
                None => continue, // The macro does not have the cable.
            };
            if cable != gets {
                let had = others.tags.get(&l.was.0).filter(|_| self.how.known).map_or("", String::as_str);
                note(&mut self.out.overwritten, l.id, "", "cable", cable, had);
                if others.tags.values().any(|t| t == cable) {
                    left.insert(cable.to_string());
                }
                new.insert(l.id, gets.to_string());
            }
        }
        let symbols: Vec<u64> = page.symbols.iter().map(|s| s.id).filter(|id| new.contains_key(id)).collect();
        for id in symbols {
            prj.put_function_value(id, "function.cable", &new[&id]);
        }
        let page = &mut prj.pages[self.page];
        page.wires.iter_mut().for_each(|w| if let Some(cable) = new.get(&w.id) { w.set_cable(cable) });
        page.conn_defs.iter_mut().for_each(|c| if let Some(cable) = new.get(&c.id) { c.set_cable(cable) });
        page.cable_defs.iter_mut().for_each(|c| if let Some(cable) = new.get(&c.id) { c.set_cable(cable) });
    }

    /// Links the terminals as the new drawing does: the jumpers only the former one had go, those only the new one has
    /// come. What the paste of a new strip linked is there already.
    fn write_jumpers(&self, prj: &mut Project, pasted: &HashMap<Child2, u64>) {
        fn links(clip: &Clip, id: impl Fn(u64) -> Option<u64>) -> Vec<JumperLink> {
            clip.strips.values().flat_map(|d| jumper_links::remapped(&d.links, &id)).map(|l| JumperLink { number: 0, ..l }).collect()
        }
        let same = |x: &JumperLink, y: &JumperLink| (x.a, x.b) == (y.a, y.b) || (x.b, x.a) == (y.a, y.b);
        let was = if self.how.known { links(&self.was, |id| self.there.get(&id).copied()) } else { Vec::new() };
        let is = links(&self.is, |id| self.symbols.iter().find(|p| p.is == id).map(|p| p.id).or_else(|| pasted.get(&(false, id)).copied()));
        let only = |list: &[JumperLink], other: &[JumperLink]| -> Vec<JumperLink> { list.iter().filter(|l| !other.iter().any(|o| same(l, o) && l.kind == o.kind)).cloned().collect() };
        for (link, comes) in only(&was, &is).into_iter().map(|l| (l, false)).chain(only(&is, &was).into_iter().map(|l| (l, true))) {
            let tag = |id: u64| prj.pages[self.page].symbols.iter().find(|s| s.id == id).map(|s| s.tag.clone());
            if !comes {
                let linked: Vec<String> = prj.strips.iter().filter(|(_, d)| d.links.iter().any(|l| same(l, &link))).map(|(tag, _)| tag.clone()).collect();
                for tag in linked {
                    let Some(d) = prj.strips.get_mut(&tag) else { continue };
                    d.links.retain(|l| !same(l, &link));
                    if *d == Default::default() {
                        prj.strips.remove(&tag);
                    }
                }
            } else if let Some(strip) = tag(link.a.symbol).filter(|t| !t.is_empty() && Some(t) == tag(link.b.symbol).as_ref()) {
                let data = prj.strips.entry(strip).or_default();
                if !data.links.iter().any(|l| same(l, &link)) {
                    data.links.push(link);
                }
            }
        }
    }
}

/// What becomes of the designation of a symbol that stays when the macro has another one for it.
#[derive(Clone, Copy, PartialEq)]
enum Label {
    Taken,
    /// The number or address of the page stays.
    Kept,
}

/// Whether an insertion exchanges the designation `label` of `s` for the next free number or address. An address of a PLC
/// is any designation with a digit here.
fn numbered(s: &SymbolInst, def: &SymbolDef, label: &str) -> bool {
    match s.func(def) {
        Func::Terminal | Func::Plug(_) => label.chars().all(|c| c.is_ascii_digit()),
        Func::Plc => def.plc_channel.is_none() && def.plc_channels.is_empty() && label.contains(|c: char| c.is_ascii_digit()),
        _ => false,
    }
}

/// The cables the items of `clip` name.
fn cable_tags(clip: &Clip) -> BTreeSet<String> {
    let lines = clip.wires.iter().map(|x| x.cable.as_str()).chain(clip.conn_defs.iter().map(|x| x.cable.as_str())).chain(clip.cable_defs.iter().map(|x| x.cable.as_str()));
    lines.chain(clip.symbols.iter().map(|x| x.values.cable())).filter(|t| !t.is_empty()).map(String::from).collect()
}

/// A wire in a message: its number, else the place `q` of its end.
fn wire_name(page: &Page, w: &Wire, q: P) -> String {
    let number = page.conn_defs.iter().find(|c| c.line == w.id && !c.number.is_empty()).map(|c| c.number.clone());
    number.unwrap_or_else(|| format!("({:.0}, {:.0})", q.x, q.y))
}

/// The keys placed symbols are drawn with, by their ids.
type Keys = Vec<(u64, String)>;

/// A child for a set: whether it is a text, and its item.
type Child2 = (bool, u64);

/// A connection point on the page: its symbol, its place in the symbol, and where it is.
type Point = (u64, usize, P);

fn points(symbols: &Symbols, page: &Page, of: impl Fn(&SymbolInst) -> bool) -> Vec<Point> {
    let mut out = Vec::new();
    for s in page.symbols.iter().filter(|s| of(s)) {
        if let Some(d) = symbols.get(&s.sym) {
            out.extend((0..d.pins.len()).map(|i| (s.id, i, d.pin_world(i, s.pos, s.rot, s.mirror))));
        }
    }
    out
}

fn pins(symbols: &Symbols, page: &Page, of: impl Fn(&SymbolInst) -> bool) -> Vec<P> {
    points(symbols, page, of).into_iter().map(|(.., q)| q).collect()
}

/// The connection points of the page outside the box and the wires there.
fn outer_points(symbols: &Symbols, page: &Page, live: &BTreeSet<u64>) -> (Vec<P>, Vec<(P, P)>) {
    let wires: Vec<(P, P)> = page.wires.iter().filter(|w| !live.contains(&w.id)).map(|w| (w.a, w.b)).collect();
    let mut points = pins(symbols, page, |s| !live.contains(&s.id));
    points.extend(wires.iter().flat_map(|(a, b)| [*a, *b]));
    (points, wires)
}

/// Whether the wire is connected to something outside the box.
fn touches(w: &Wire, (points, wires): &(Vec<P>, Vec<(P, P)>)) -> bool {
    points.iter().any(|q| dist_to_segment(*q, w.a, w.b) < TOUCH) || wires.iter().any(|(a, b)| dist_to_segment(w.a, *a, *b) < TOUCH || dist_to_segment(w.b, *a, *b) < TOUCH)
}

/// Turns and moves the drawings `was` and `is` to where the children `at` are on the page: most of them say where.
fn into_place(page: &Page, at: &Children, keys: &Children, was: &mut Clip, is: &mut Clip) {
    let pairs: Vec<(u64, u64)> = at.iter().filter(|(_, c)| c.kind == ChildKind::Symbol).filter_map(|(key, c)| Some((c.item, keys.get(key)?.item))).collect();
    let mut turns: BTreeMap<(bool, u8), usize> = BTreeMap::new();
    for (id, item) in &pairs {
        if let (Some(s), Some(c)) = (page.symbols.iter().find(|s| s.id == *id), was.symbols.iter().find(|s| s.id == *item)) {
            let mirror = s.mirror != c.mirror;
            let own = if mirror { (4 - c.rot % 4) % 4 } else { c.rot % 4 };
            *turns.entry((mirror, (s.rot % 4 + 4 - own) % 4)).or_default() += 1;
        }
    }
    if let Some(((mirror, rot), _)) = turns.into_iter().max_by_key(|(turn, n)| (*n, std::cmp::Reverse(*turn))) {
        was.transform(rot, mirror);
        is.transform(rot, mirror);
    }
    let mut offsets: BTreeMap<(i64, i64), (usize, P)> = BTreeMap::new();
    for (key, c) in at {
        let place = |symbols: &[SymbolInst], texts: &[TextItem], id: u64| match c.kind {
            ChildKind::Symbol => symbols.iter().find(|s| s.id == id).map(|s| s.pos),
            ChildKind::Text => texts.iter().find(|t| t.id == id).map(|t| t.pos),
        };
        let Some(item) = keys.get(key).filter(|k| k.kind == c.kind) else { continue };
        if let (Some(on), Some(of)) = (place(&page.symbols, &page.texts, c.item), place(&was.symbols, &was.texts, item.item)) {
            offsets.entry((on - of).key()).or_insert((0, on - of)).0 += 1;
        }
    }
    let d = offsets.into_values().max_by_key(|(n, _)| *n).map_or(P::default(), |(_, d)| d);
    shift(was, d);
    shift(is, d);
}

fn shift(clip: &mut Clip, d: P) {
    clip.symbols.iter_mut().for_each(|x| x.pos = x.pos + d);
    clip.texts.iter_mut().for_each(|x| x.pos = x.pos + d);
    clip.conn_defs.iter_mut().for_each(|x| x.pos = x.pos + d);
    clip.junctions.iter_mut().for_each(|x| x.pos = x.pos + d);
    clip.wires.iter_mut().for_each(|x| (x.a, x.b) = (x.a + d, x.b + d));
    clip.dimensions.iter_mut().for_each(|x| (x.a, x.b) = (x.a + d, x.b + d));
    clip.images.iter_mut().for_each(|x| (x.a, x.b) = (x.a + d, x.b + d));
    clip.cable_defs.iter_mut().for_each(|x| (x.a, x.b) = (x.a + d, x.b + d));
    clip.structure_boxes.iter_mut().for_each(|x| (x.a, x.b) = (x.a + d, x.b + d));
    clip.shapes.iter_mut().for_each(|x| crate::graphics::map_shape(x, |q| q + d));
    clip.regions.iter_mut().for_each(|x| x.polygon.iter_mut().for_each(|q| *q = *q + d));
}

// ---------------------------------------------------------- what differs

fn note(out: &mut Vec<Overwritten>, item: u64, device: &str, property: &str, mine: &str, was: &str) {
    if mine != was {
        out.push(Overwritten { item, device: device.into(), property: property.into(), value: mine.into() });
    }
}

/// `page` with what differs between `was` and `is`, field by field; `None` if nothing does. A value of the page that
/// is neither of them was set by hand and is noted. Without `was` all that `is` has is taken, blank fields left out.
fn merged<T: Serialize + DeserializeOwned>(page: &T, was: Option<&T>, is: &T, skip: &[&str], item: u64, device: &str, out: &mut Vec<Overwritten>) -> Result<Option<T>, String> {
    let json = |x: &T| serde_json::to_value(x).map_err(|e| e.to_string());
    let mut is = json(is)?;
    let was = match was {
        Some(was) => json(was)?,
        None => {
            if let Some(fields) = is.as_object_mut() {
                fields.retain(|_, v| !blank(v));
            }
            Value::Object(Default::default())
        }
    };
    if differing(&was, &is).iter().all(|k| skip.contains(&k.as_str())) {
        return Ok(None);
    }
    let before = json(page)?;
    let mut after = before.clone();
    take_over(&mut after, &was, &is, skip, "", &mut |property, mine| out.push(Overwritten { item, device: device.into(), property: property.into(), value: mine }));
    if after == before { Ok(None) } else { serde_json::from_value(after).map(Some).map_err(|e| e.to_string()) }
}

fn blank(v: &Value) -> bool {
    match v {
        Value::Null | Value::Bool(false) => true,
        Value::Number(n) => n.as_f64() == Some(0.0),
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.values().all(blank),
        Value::Bool(true) => false,
    }
}

fn differing(a: &Value, b: &Value) -> Vec<String> {
    let (Some(a), Some(b)) = (a.as_object(), b.as_object()) else { return Vec::new() };
    let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    keys.into_iter().filter(|k| !alike(a.get(*k), b.get(*k))).cloned().collect()
}

fn json_differs<T: Serialize>(was: &T, is: &T, skip: &[&str]) -> bool {
    let json = |x: &T| serde_json::to_value(x).unwrap_or_default();
    differing(&json(was), &json(is)).iter().any(|k| !skip.contains(&k.as_str()))
}

/// Whether two values are the same, coordinates within a rounding.
fn alike(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (Some(Value::Number(a)), Some(Value::Number(b))) => a == b || a.as_f64().zip(b.as_f64()).is_some_and(|(a, b)| (a - b).abs() < f64::from(TOUCH)),
        (Some(Value::Array(a)), Some(Value::Array(b))) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| alike(Some(a), Some(b))),
        (Some(a @ Value::Object(_)), Some(b @ Value::Object(_))) => differing(a, b).is_empty(),
        _ => a == b,
    }
}

fn take_over(page: &mut Value, was: &Value, is: &Value, skip: &[&str], path: &str, by_hand: &mut dyn FnMut(&str, String)) {
    for key in differing(was, is).into_iter().filter(|k| !skip.contains(&k.as_str())) {
        let (old, new) = (was.get(&key), is.get(&key));
        let Some(mine) = page.as_object_mut() else { return };
        if alike(mine.get(&key), new) {
            continue;
        }
        let name = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
        if let (Some(mine @ Value::Object(_)), Some(old @ Value::Object(_)), Some(new @ Value::Object(_))) = (mine.get_mut(&key), old, new) {
            take_over(mine, old, new, &[], &name, by_hand);
            continue;
        }
        if !alike(mine.get(&key), old) {
            by_hand(&name, mine.get(&key).map(|v| v.as_str().map_or_else(|| v.to_string(), String::from)).unwrap_or_default());
        }
        match new {
            Some(value) => mine.insert(key, value.clone()),
            None => mine.remove(&key),
        };
    }
}

// ---------------------------------------------------------- items without a key

/// Wires, graphics and the like: told by their place.
trait Other: Clone + Serialize + DeserializeOwned {
    /// The fields that are the page's.
    const SKIP: &'static [&'static str];
    fn of(clip: &Clip) -> &[Self];
    fn on(page: &Page) -> Vec<Self>;
    fn id(&self) -> u64;
    fn place(&self) -> Vec<P>;
    /// What of `mine` only the memory has.
    fn restore(&mut self, _mine: &Self) {}
    /// Its cable and its core there. The cable is written by [`Change::give_cables`].
    fn cabled(&self) -> (&str, &str) {
        ("", "")
    }

    fn same_place(&self, o: &Self) -> bool {
        let (a, b) = (self.place(), o.place());
        let near = |(x, y): (&P, &P)| (x.x - y.x).abs() < 0.05 && (x.y - y.y).abs() < 0.05;
        a.len() == b.len() && (a.iter().zip(&b).all(near) || a.iter().rev().zip(&b).all(near))
    }
}

type Drawn<'a> = (&'a [Shape], &'a [Dimension], &'a [ImageItem]);

fn drawn(c: &Clip) -> Drawn<'_> {
    (&c.shapes, &c.dimensions, &c.images)
}

fn drawn_on(page: &Page) -> (Vec<Shape>, Vec<Dimension>, Vec<ImageItem>) {
    if !page.has_graphics() {
        return Default::default();
    }
    let g = page.graphics();
    (g.shapes().to_vec(), g.dimensions().to_vec(), g.images().to_vec())
}

macro_rules! other {
    ($t:ty, |$c:ident| $list:expr, |$p:ident| $on:expr, $skip:expr, |$x:ident| $place:expr $(, |$l:ident| $cabled:expr)?) => {
        impl Other for $t {
            const SKIP: &'static [&'static str] = $skip;
            fn of($c: &Clip) -> &[Self] {
                $list
            }
            fn on($p: &Page) -> Vec<Self> {
                $on
            }
            fn id(&self) -> u64 {
                self.id
            }
            fn place(&self) -> Vec<P> {
                let $x = self;
                $place
            }
            $(fn restore(&mut self, mine: &Self) {
                self.cable_ref = mine.cable_ref;
            }
            fn cabled(&self) -> (&str, &str) {
                let $l = self;
                $cabled
            })?
        }
    };
}

other!(Wire, |c| &c.wires, |p| p.wires.clone(), &["id", "cable", "number"], |x| vec![x.a, x.b], |x| (&x.cable, &x.core));
other!(Shape, |c| drawn(c).0, |p| drawn_on(p).0, &["id"], |x| [&[x.a, x.b][..], &x.pts].concat());
other!(Dimension, |c| drawn(c).1, |p| drawn_on(p).1, &["id"], |x| vec![x.a, x.b]);
other!(ImageItem, |c| drawn(c).2, |p| drawn_on(p).2, &["id"], |x| vec![x.a, x.b]);
other!(ConnDef, |c| &c.conn_defs, |p| p.conn_defs.clone(), &["id", "cable", "number", "line", "from", "to"], |x| vec![x.pos], |x| (&x.cable, &x.core));
other!(CableDef, |c| &c.cable_defs, |p| p.cable_defs.clone(), &["id", "cable"], |x| vec![x.a, x.b], |x| (&x.cable, ""));
other!(Junction, |c| &c.junctions, |p| p.junctions.clone(), &["id"], |x| vec![x.pos]);
other!(StructureBox, |c| &c.structure_boxes, |p| p.structure_boxes.clone(), &["id"], |x| vec![x.a, x.b]);
other!(Region, |c| &c.regions, |p| p.regions.clone(), &["id"], |x| x.polygon.clone());

/// An item that stays, with its cable and core in the former and in the new drawing.
struct Line {
    id: u64,
    was: (String, String),
    is: (String, String),
}

/// A cable that stays: its tags in the former and in the new drawing, and on the page.
struct Kept {
    was: String,
    is: String,
    tag: String,
}

/// What happens to the items of the box without a key, and to the cables.
#[derive(Default)]
struct Others {
    going: BTreeSet<u64>,
    left: BTreeSet<u64>,
    /// The cables of the page by their tags in the former drawing.
    tags: BTreeMap<String, String>,
    cables: Vec<Kept>,
    lines: Vec<Line>,
    /// The tags in the former drawing and on the page of each item there: what `tags` is made of.
    seen: Vec<(String, String)>,
    /// Where the items that stay were, and where they are in the new drawing.
    places: HashMap<u64, (Vec<P>, Vec<P>)>,
    overwritten: Vec<Overwritten>,
    wires: Vec<Wire>,
    shapes: Vec<Shape>,
    dimensions: Vec<Dimension>,
    images: Vec<ImageItem>,
    conn_defs: Vec<ConnDef>,
    cable_defs: Vec<CableDef>,
    junctions: Vec<Junction>,
    structure_boxes: Vec<StructureBox>,
    regions: Vec<Region>,
    /// The items of the new drawing that are not on the page, by the name of their list.
    fresh: HashMap<&'static str, BTreeSet<u64>>,
}

impl Others {
    fn find(c: &Change, prj: &Project) -> Others {
        let page = &prj.pages[c.page];
        let mut r = Others::default();
        r.wires = r.compare("wires", c, page);
        r.shapes = r.compare("shapes", c, page);
        r.dimensions = r.compare("dimensions", c, page);
        r.images = r.compare("images", c, page);
        r.conn_defs = r.compare("conn_defs", c, page);
        r.cable_defs = r.compare("cable_defs", c, page);
        r.junctions = r.compare("junctions", c, page);
        r.structure_boxes = r.compare("structure_boxes", c, page);
        r.regions = r.compare("regions", c, page);
        r.find_cables(c, prj);
        r
    }

    fn find_cables(&mut self, c: &Change, prj: &Project) {
        let mine = |id: u64| prj.pages[c.page].symbols.iter().find(|s| s.id == id);
        for (was, id) in &c.there {
            if let (Some(was), Some(s)) = (Change::symbol(&c.was, *was), mine(*id)) {
                self.seen.push((was.values.cable().into(), prj.function_of(s).values.cable().into()));
            }
        }
        for pair in &c.symbols {
            // The symbol of a cable is told by its key.
            if let (Some(was), Some(is)) = (Change::symbol(&c.was, pair.was), Change::symbol(&c.is, pair.is)) {
                if !was.is_cable_symbol() && !is.is_cable_symbol() {
                    self.lines.push(Line { id: pair.id, was: (was.values.cable().into(), String::new()), is: (is.values.cable().into(), String::new()) });
                }
            }
        }
        // Most items of a cable say which one it is: one can be on another cable by hand.
        let mut votes: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
        for (was, mine) in std::mem::take(&mut self.seen).into_iter().filter(|(was, mine)| !was.is_empty() && !mine.is_empty()) {
            *votes.entry(was).or_default().entry(mine).or_default() += 1;
        }
        self.tags = votes.into_iter().filter_map(|(was, of)| Some((was, of.into_iter().rev().max_by_key(|(_, n)| *n)?.0))).collect();
        let (before, after) = (cable_tags(&c.was), cable_tags(&c.is));
        for is in &after {
            // Under another tag it is the same cable if its items were on one that is not drawn any more.
            let renamed = || self.lines.iter().find(|l| l.is.0 == *is && !l.was.0.is_empty() && !after.contains(&l.was.0) && !self.cables.iter().any(|k| k.was == l.was.0)).map(|l| l.was.0.clone());
            let was = if before.contains(is) { Some(is.clone()) } else { renamed() };
            if let Some((was, tag)) = was.and_then(|was| Some((was.clone(), self.tags.get(&was)?.clone()))) {
                self.cables.push(Kept { was, is: is.clone(), tag });
            }
        }
    }

    /// Puts the wires, junctions and definition points that stay where the new drawing has them: they do not follow the
    /// connection points that were at their ends. What else is on such a wire keeps its share of it.
    fn settle(&self, page: &mut Page) {
        for w in &mut page.wires {
            let Some([a, b]) = self.places.get(&w.id).map(|(_, new)| &new[..]) else { continue };
            if (w.a, w.b) == (*a, *b) {
                continue;
            }
            let there = Wire { a: *a, b: *b, ..w.clone() };
            for c in page.conn_defs.iter_mut().filter(|c| c.line == w.id && c.lies_on(w)) {
                c.t = w.share_at(c.pos);
                c.pos = there.at_share(c.t);
            }
            *w = there;
        }
        for j in &mut page.junctions {
            if let Some([q]) = self.places.get(&j.id).map(|(_, new)| &new[..]) {
                j.pos = *q;
            }
        }
        for c in page.conn_defs.iter_mut().filter(|c| c.line == 0 || self.places.contains_key(&c.line)) {
            if let Some([q]) = self.places.get(&c.id).map(|(_, new)| &new[..]) {
                c.pos = *q;
            }
        }
    }

    /// Finds the items of one kind on the page. Returns those that change, as they are then.
    fn compare<T: Other>(&mut self, list: &'static str, c: &Change, page: &Page) -> Vec<T> {
        let (was, is) = (T::of(&c.was), T::of(&c.is));
        let mut taken = vec![false; is.len()];
        let mut partners = Vec::new();
        for (i, x) in was.iter().enumerate() {
            let by_id = c.how.same_drawing || !c.how.known;
            let at = if by_id { is.iter().position(|y| y.id() == x.id()).filter(|_| i < is.len()) } else { (0..is.len()).find(|&k| !taken[k] && x.same_place(&is[k])) };
            if let Some(k) = at {
                taken[k] = true;
            }
            partners.push(at);
        }
        let mut found = vec![false; was.len()];
        let mut loose = BTreeSet::new();
        let mut out = Vec::new();
        for mine in T::on(page).into_iter().filter(|x| c.live.contains(&x.id())) {
            let here = |k: &usize| !found[*k] && (was[*k].same_place(&mine) || (!c.how.known && partners[*k].is_some_and(|n| is[n].same_place(&mine))));
            let Some(k) = (0..was.len()).find(here) else {
                loose.insert(mine.id());
                continue;
            };
            found[k] = true;
            self.seen.push((was[k].cabled().0.into(), mine.cabled().0.into()));
            let Some(n) = partners[k] else {
                self.going.insert(mine.id());
                continue;
            };
            let cabled = |x: &T| (x.cabled().0.to_string(), x.cabled().1.to_string());
            self.lines.push(Line { id: mine.id(), was: cabled(&was[k]), is: cabled(&is[n]) });
            let mut place = mine.place();
            if let Ok(Some(mut new)) = merged(&mine, c.how.known.then_some(&was[k]), &is[n], T::SKIP, mine.id(), "", &mut self.overwritten) {
                new.restore(&mine);
                place = new.place();
                out.push(new);
            }
            self.places.insert(mine.id(), (mine.place(), place));
        }
        // Changed by hand, or connected by the insertion. Of another drawing it goes, unless it may be the one of an item
        // that is still drawn.
        let still = c.how.known && (0..was.len()).any(|k| !found[k] && partners[k].is_some());
        if c.how.same_drawing || still {
            let differs = |k: usize| partners[k].is_none_or(|n| was[k].cabled() != is[n].cabled() || json_differs(&was[k], &is[n], T::SKIP));
            if (0..was.len()).any(|k| !found[k] && differs(k)) {
                self.left.extend(loose);
            }
        } else {
            self.going.extend(loose);
        }
        let missing = (0..was.len()).filter(|k| !c.how.known && !found[*k]).filter_map(|k| partners[k]);
        let fresh = (0..is.len()).filter(|n| !taken[*n]).chain(missing).map(|n| is[n].id()).collect();
        self.fresh.insert(list, fresh);
        out
    }

    /// Writes the items that change.
    fn write(&self, page: &mut Page) {
        fn put<T: Other>(list: &mut [T], new: &[T]) {
            for x in new {
                if let Some(old) = list.iter_mut().find(|o| o.id() == x.id()) {
                    old.clone_from(x);
                }
            }
        }
        put(&mut page.wires, &self.wires);
        put(&mut page.conn_defs, &self.conn_defs);
        put(&mut page.cable_defs, &self.cable_defs);
        put(&mut page.junctions, &self.junctions);
        put(&mut page.structure_boxes, &self.structure_boxes);
        put(&mut page.regions, &self.regions);
        if !self.shapes.is_empty() {
            put(page.graphics_mut().shapes_mut(), &self.shapes);
        }
        if !self.dimensions.is_empty() {
            put(page.graphics_mut().dimensions_mut(), &self.dimensions);
        }
        if !self.images.is_empty() {
            put(page.graphics_mut().images_mut(), &self.images);
        }
    }

    /// Leaves in `clip`, the new drawing, what is not on the page yet.
    fn only_fresh(&self, clip: &mut Clip) {
        fn keep<T: Other>(list: &mut Vec<T>, fresh: Option<&BTreeSet<u64>>) {
            list.retain(|x| fresh.is_some_and(|f| f.contains(&x.id())));
        }
        keep(&mut clip.wires, self.fresh.get("wires"));
        keep(&mut clip.shapes, self.fresh.get("shapes"));
        keep(&mut clip.dimensions, self.fresh.get("dimensions"));
        keep(&mut clip.images, self.fresh.get("images"));
        keep(&mut clip.conn_defs, self.fresh.get("conn_defs"));
        keep(&mut clip.cable_defs, self.fresh.get("cable_defs"));
        keep(&mut clip.junctions, self.fresh.get("junctions"));
        keep(&mut clip.structure_boxes, self.fresh.get("structure_boxes"));
        keep(&mut clip.regions, self.fresh.get("regions"));
    }
}

#[cfg(test)]
mod tests;
