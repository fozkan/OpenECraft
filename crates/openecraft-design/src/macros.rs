//! Macros: reusable circuit parts. A window macro is a selection of a page, a page
//! macro a complete page. Placeholders `{NAME}` in tags, texts, function texts,
//! designations and connection points are filled from value sets when inserting.
//! A macro can have variants (A, B, …): the same function in other versions, e.g. a
//! motor feeder direct on line or star-delta, chosen when inserting.

use crate::ops::ClipExt;
use openecraft_i18n::{tr, tr_fmt};
use crate::macro_class::MacroClassExt;
pub use crate::model::macros::{page_representation, Macro, MacroData, MacroKind, MacroPage, MacroRepresentation, MacroVariant, ValueSet, FIRST_VARIANT, MULTI_LINE, PANEL_2D, PREPLANNING, REPRESENTATIONS, SINGLE_LINE};
use crate::model::*;
use crate::ops::{self, Clip};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod eplan;
pub use eplan::{eplan_macros, letter as variant_letter};

/// A PXF window with several identified devices, or with connection symbols,
/// interruption points, connection definition points or structure boxes, becomes a
/// native multi-object macro; its wires are the automatic connections.
/// Its individual definitions are installed with the variant's symbol library.
pub fn eplan_window(v: &crate::symlib::ema::Variant) -> Option<Macro> {
    (!v.devices.is_empty() || !v.connections.is_empty()).then(|| window(v))
}

/// The page macro of a variant read from a page of a project export: what
/// [`eplan_window`] makes of a window, also for a page that only has graphics.
///
/// The items stay where the page has them (no anchor). What the page draws of its own
/// (lines, polygons, texts) becomes native shapes and texts; what is left of its
/// drawing is one symbol without an electrical function.
pub fn eplan_page(v: &crate::symlib::ema::Variant) -> Macro {
    let mut base = v.symbol.clone();
    let (shapes, texts) = native_items(&mut base.prims);
    if base.pins.is_empty() {
        base.func = crate::symbols::Func::Graphic;
        base.show_tag = false;
    }
    let mut m = Macro { kind: MacroKind::Page, page_description: v.description.clone(), ..window_of(v, &base) };
    m.clip.anchor = None;
    m.clip.shapes = shapes;
    m.clip.texts = texts;
    m
}

/// The lines, polygons, circles and texts of a drawing as page items (ids from 1);
/// the other primitives stay in `prims`.
fn native_items(prims: &mut Vec<crate::symbols::Prim>) -> (Vec<Shape>, Vec<TextItem>) {
    use crate::symbols::Prim;
    let (mut shapes, mut texts) = (Vec::new(), Vec::new());
    let mut id = 0;
    let mut next = || {
        id += 1;
        id
    };
    let typed = |mut shape: Shape, dash: crate::symbols::Dash| {
        shape.dashed = !dash.is_solid();
        // Dashed is the flag alone, as for a shape drawn on a page.
        if shape.dashed && dash != crate::symbols::Dash::Dashed {
            shape.line_type = dash.name().into();
        }
        shape
    };
    *prims = prims.iter().flat_map(Prim::one_coloured).collect();
    prims.retain(|prim| {
        match prim {
            Prim::Line { a, b, dashed, color, width } => shapes.push(typed(Shape { id: next(), kind: ShapeKind::Line, a: *a, b: *b, color: *color, width: *width, ..Default::default() }, *dashed)),
            Prim::Poly { pts, closed, fill, color, width, dashed, .. } => shapes.push(typed(poly(next(), pts, *closed, *fill, *width, *color), *dashed)),
            Prim::Path { pts, closed, fill, color, width, dashed, .. } => shapes.push(typed(poly(next(), pts, *closed, *fill, *width, *color), *dashed)),
            Prim::Circle { c, r, fill, color, width, dashed, .. } => {
                shapes.push(typed(Shape { id: next(), kind: ShapeKind::Circle, a: *c, b: *c + crate::geom::p(*r, 0.0), fill: *fill, color: *color, width: *width, ..Default::default() }, *dashed))
            }
            Prim::Text { pos, text, size, anchor, angle, color, width_factor } => {
                // Upside-down text is turned half a turn and anchored on the other side,
                // as a symbol draws its texts.
                let mut angle = ((angle.unwrap_or_default() + 180.0).rem_euclid(360.0)) - 180.0;
                let mut align = *anchor;
                let mut valign = VAnchor::Top;
                if angle > 90.0 || angle <= -90.0 {
                    angle += if angle > 0.0 { -180.0 } else { 180.0 };
                    align = match align {
                        crate::symbols::Anchor::Left => crate::symbols::Anchor::Right,
                        crate::symbols::Anchor::Right => crate::symbols::Anchor::Left,
                        centre => centre,
                    };
                    valign = VAnchor::Bottom;
                }
                texts.push(TextItem { id: next(), pos: *pos, text: text.clone(), size: *size, align, valign, angle, color: *color, width_factor: *width_factor, ..Default::default() })
            }
            _ => return true,
        }
        false
    });
    (shapes, texts)
}

fn poly(id: u64, pts: &[crate::geom::P], closed: bool, fill: bool, width: f32, color: Option<[u8; 3]>) -> Shape {
    let kind = if closed && fill { ShapeKind::Polygon } else { ShapeKind::Polyline };
    let mut pts = pts.to_vec();
    if closed && !fill {
        pts.extend(pts.first().copied());
    }
    Shape { id, kind, pts, width, color, fill: closed && fill, ..Default::default() }
}

fn window(v: &crate::symlib::ema::Variant) -> Macro {
    window_of(v, &v.symbol)
}

fn window_of(v: &crate::symlib::ema::Variant, base: &crate::symlib::UserSymbol) -> Macro {
    let mut clip = Clip { anchor: Some(Default::default()), ..Clip::new() };
    for (symbol, tag, pos) in
        std::iter::once((base, "", Default::default())).chain(v.devices.iter().map(|d| (&d.symbol, d.tag.as_str(), d.position)))
    {
        if symbol.prims.is_empty() && symbol.pins.is_empty() {
            continue;
        }
        clip.symbol_defs.push(symbol.clone());
        clip.symbols.push(SymbolInst {
            id: clip.symbols.len() as u64 + 1,
            sym: symbol.key.clone(),
            tag: tag.into(),
            pos,
            // A terminal is numbered; its definition holds the number the file gives it.
            label: if symbol.func == crate::symbols::Func::Terminal { symbol.default_label.clone() } else { String::new() },
            pins: symbol.pins.iter().map(|p| p.label.clone()).collect(),
            ..Default::default()
        });
    }
    let c = &v.connections;
    for s in &c.interruptions {
        clip.symbols.push(SymbolInst { id: clip.symbols.len() as u64 + 1, ..s.clone() });
    }
    clip.junctions.clone_from(&c.junctions);
    let breaks = v.connection_markers.iter().filter(|m| m.kind == crate::symlib::ema::BREAK_POINT);
    clip.junctions.extend(breaks.map(|m| Junction::new(JunctionKind::Break, m.position)));
    clip.conn_defs.clone_from(&c.conn_defs);
    clip.structure_boxes.clone_from(&c.structure_boxes);
    Macro { name: v.symbol.name.clone(), category: "EPLAN".into(), description: v.description.clone(), clip, autoconnect: true, ..Default::default() }
}

/// The window macro ([`eplan_window`]) of a variant as a part stores it
/// (`Part::eplan_variants`), with the variant.
pub fn eplan_window_of(value: &serde_json::Value) -> Option<(crate::symlib::ema::Variant, Macro)> {
    if !value["devices"].is_array() && !value["connections"].is_object() {
        return None;
    }
    let v: crate::symlib::ema::Variant = serde::Deserialize::deserialize(value).ok()?;
    let m = eplan_window(&v)?;
    Some((v, m))
}

/// The window macro of the variant the user made the default of the part, when it is one of several devices.
pub fn chosen_window(part: &Part) -> Option<(crate::symlib::ema::Variant, Macro)> {
    part.chosen_eplan_variant().and_then(eplan_window_of)
}

/// The macro library (stored with the application, like the parts database).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MacroLibrary {
    pub macros: Vec<Macro>,
    /// The order the user gave the macro tree (roadmap 3.7): the category path or place of a macro
    /// (`item_numbers::macro_number`) by its sort key, as `ItemScheme::order` for the symbols.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub order: BTreeMap<String, String>,
}

impl MacroLibrary {
    /// A macro library file, or a file with a single macro. (Every object would parse
    /// as an empty library because of the defaults, so the key decides.)
    pub fn from_json(text: &str) -> Result<MacroLibrary, String> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let read = if value.get("macros").is_some() {
            serde_json::from_value(value)
        } else {
            serde_json::from_value::<Macro>(value).map(|m| MacroLibrary { macros: vec![m], ..Default::default() })
        };
        let mut lib: MacroLibrary = read.map_err(|e| e.to_string())?;
        lib.macros.iter_mut().for_each(Macro::settle_kind);
        Ok(lib)
    }

    /// The library as the applications store it between sessions.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// The library without its macros of several pages, and a library of those alone. The editor stores them apart: a build
    /// that does not know their kind could read neither the one library of both nor keep it at its end.
    pub fn split_pages(&self) -> (MacroLibrary, MacroLibrary) {
        let (pages, macros): (Vec<Macro>, Vec<Macro>) = self.macros.iter().cloned().partition(|m| m.kind == MacroKind::Pages);
        (MacroLibrary { macros, order: self.order.clone() }, MacroLibrary { macros: pages, ..Default::default() })
    }

    /// Adds a macro or replaces the one with the same name.
    pub fn upsert(&mut self, m: Macro) {
        match self.macros.iter_mut().find(|x| x.name == m.name) {
            Some(x) => *x = m,
            None => self.macros.push(m),
        }
        self.macros.sort_by(|a, b| natural_cmp(&a.category, &b.category).then_with(|| natural_cmp(&a.name, &b.name)));
    }

    /// Saves `m` as variant `variant` of the macro with its name: a new macro, or a
    /// new / replaced variant of an existing one. Returns whether the variant existed.
    pub fn upsert_variant(&mut self, mut m: Macro, variant: &str) -> bool {
        let variant = if variant.trim().is_empty() { FIRST_VARIANT } else { variant.trim() };
        match self.macros.iter_mut().find(|x| x.name == m.name) {
            Some(x) => {
                for d in std::mem::take(&mut m.properties) {
                    match x.properties.iter_mut().find(|e| e.key == d.key) {
                        Some(e) => *e = d,
                        None => x.properties.push(d),
                    }
                }
                // Whether its first page is a single-line drawing goes with the pages.
                if variant == x.main_variant() && (!m.pages.is_empty() || !x.pages.is_empty()) {
                    x.representation = m.representation;
                }
                let existed = x.set_variant(variant, m.description, m.clip, m.page_description);
                x.set_pages(variant, m.pages);
                existed
            }
            None => {
                m.variant = if variant == FIRST_VARIANT { String::new() } else { variant.to_string() };
                self.upsert(m);
                false
            }
        }
    }

    pub fn get(&self, name: &str) -> Option<&Macro> {
        self.macros.iter().find(|m| m.name == name)
    }

    /// The macro `name` as variant `variant` (empty: its own); without a name the only
    /// macro of the library.
    pub fn pick(&self, name: Option<&str>, variant: &str) -> Result<Macro, String> {
        let m = match name.map(str::trim).filter(|n| !n.is_empty()) {
            Some(name) => self.get(name).ok_or_else(|| tr_fmt!("No macro named {}", name))?,
            None if self.macros.len() == 1 => &self.macros[0],
            None => return Err(tr_fmt!("The library holds {} macros; name one", self.macros.len())),
        };
        m.with_variant(variant.trim()).ok_or_else(|| tr_fmt!("Macro {} has no variant {}", m.name, variant.trim()))
    }

    /// Removes the macro `name`, or only its further variant `variant`.
    pub fn remove(&mut self, name: &str, variant: &str) -> Result<(), String> {
        let i = self.macros.iter().position(|m| m.name == name).ok_or_else(|| tr_fmt!("No macro named {}", name))?;
        let variant = variant.trim();
        if variant.is_empty() {
            self.macros.remove(i);
            return Ok(());
        }
        let m = &mut self.macros[i];
        if variant == m.main_variant() {
            return Err(tr_fmt!("Variant {} is the macro itself; delete the macro instead", variant));
        }
        if m.remove_variant(variant) { Ok(()) } else { Err(tr_fmt!("Macro {} has no variant {}", name, variant)) }
    }

    /// Adds the macros of another library (same names are replaced), with its order of the entries this one has
    /// not ordered. Returns the count.
    pub fn merge(&mut self, other: MacroLibrary) -> usize {
        let n = other.macros.len();
        for m in other.macros {
            self.upsert(m);
        }
        for (entry, key) in other.order {
            self.order.entry(entry).or_insert(key);
        }
        n
    }
}

pub fn scan(s: &str, out: &mut BTreeSet<String>) {
    let mut rest = s;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) if end > 0 && after[..end].chars().all(|c| c.is_alphanumeric() || c == '_' || c == ' ' || c == '.') => {
                out.insert(after[..end].to_string());
                rest = &after[end + 1..];
            }
            _ => rest = after,
        }
    }
}

pub fn fill(s: &str, values: &BTreeMap<String, String>) -> String {
    let mut out = s.to_string();
    for (k, v) in values {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

/// Calls `f` with every tag a clip names through the setter of its holder (a symbol's device, the
/// cable of a wire, a connection definition and a cable definition), and sets what `f` made of it:
/// [`texts_mut`] leaves them out, so that no holder stays bound to the device or cable its text was.
fn each_named_tag(clip: &mut Clip, mut f: impl FnMut(&mut String)) {
    for s in &mut clip.symbols {
        let mut tag = s.tag.clone();
        f(&mut tag);
        s.set_tag(tag);
    }
    for w in &mut clip.wires {
        let mut tag = w.cable.clone();
        f(&mut tag);
        w.set_cable(tag);
    }
    for c in &mut clip.conn_defs {
        let mut tag = c.cable.clone();
        f(&mut tag);
        c.set_cable(tag);
    }
    for c in &mut clip.cable_defs {
        let mut tag = c.cable.clone();
        f(&mut tag);
        c.set_cable(tag);
    }
}

/// The texts of a planned device besides its tag that may hold placeholders (a tag is no
/// `&mut` text: `conventions/structure_text.txt`).
fn planned_texts(d: &mut crate::model::preplanning::PlannedDevice) -> [&mut String; 5] {
    [&mut d.kind, &mut d.description, &mut d.voltage, &mut d.part, &mut d.macro_name]
}

/// Every other text of a clip that may hold placeholders.
fn texts_mut(clip: &mut Clip) -> Vec<&mut String> {
    let mut v: Vec<&mut String> = Vec::new();
    for s in &mut clip.symbols {
        v.push(&mut s.label);
        v.push(&mut s.function_text);
        v.extend(s.values.values_mut());
        v.extend(s.pins.iter_mut());
    }
    for definition in clip.symbol_defs.iter_mut() {
        v.extend([&mut definition.letter,&mut definition.default_label,&mut definition.default_function_text]);
        v.extend(definition.default_values.values_mut());
        v.extend(definition.pins.iter_mut().map(|pin|&mut pin.label));
        for primitive in &mut definition.prims {
            match primitive.plain_mut() {
                crate::symbols::Prim::Text {text,..}=>v.push(text),
                crate::symbols::Prim::PropertyBlock(block)=>{
                    v.extend(block.rows.iter_mut().filter_map(|row|match row {
                        crate::symbols::BlockRow::Text(text)=>Some(text),
                        _=>None,
                    }));
                }
                _=>{}
            }
        }
    }
    for w in &mut clip.wires {
        v.push(&mut w.color);
        v.push(&mut w.cross_section);
        v.push(&mut w.core);
    }
    for cable in &mut clip.cables {
        v.extend([&mut cable.tag,&mut cable.cable_type,&mut cable.cores,&mut cable.cross_section,
                  &mut cable.part,&mut cable.description]);
        v.extend(cable.values.values_mut());
    }
    for definition in &mut clip.conn_defs {
        v.push(&mut definition.core);
    }
    v.extend(clip.texts.iter_mut().map(|t| &mut t.text));
    for device in clip.devices.values_mut() {
        v.push(&mut device.description);
        v.extend(device.values.values_mut());
        v.extend(device.parts.iter_mut().map(|p| &mut p.number));
    }
    for part in &mut clip.parts {
        v.push(&mut part.number);
        v.push(&mut part.description);
        v.extend(part.descriptions.values_mut());
    }
    v
}

/// Behaviour of [`Macro`] that needs more than the model.
pub trait MacroExt {
    /// Placeholders used in the macro, sorted.
    fn placeholders(&self) -> Vec<String>;

    /// Those of `values` the macro reads: its parameters and what fills a placeholder of it, in any of
    /// its variants, or of a value it reads.
    fn values_read(&self, values: &BTreeMap<String, String>) -> BTreeMap<String, String>;

    /// The macro's items with the placeholders filled in (unknown ones stay); also in the
    /// orders by designation of an older macro, which the paste turns into keys.
    fn resolve(&self, values: &BTreeMap<String, String>) -> Clip;

    /// Sets the items of a variant (adds it if new); the keys of its children go to the new items
    /// ([`crate::macro_class::rematch`]). Returns whether it existed.
    fn set_variant(&mut self, name: &str, description: String, clip: Clip, page_description: String) -> bool;

    /// The panel layout representation with the placeholders of its tags and parts filled in.
    fn panel(&self, values: &BTreeMap<String, String>) -> Option<crate::model::panel::PanelMacro>;

    /// The planned devices of the pre-planning representation with the placeholders filled in.
    fn planned(&self, values: &BTreeMap<String, String>) -> Option<Vec<crate::model::preplanning::PlannedDevice>>;

    /// Sets the further representation `r` (or the macro's own items if they are of its type).
    /// Returns whether the macro held that type.
    fn set_representation(&mut self, r: MacroRepresentation) -> Result<bool, String>;

    /// Takes over the user defined definitions of `prj` whose keys the values of the
    /// clip use, so that inserting the macro into another project can bring them along.
    fn include_properties(&mut self, prj: &Project);
}

impl MacroExt for Macro {
    fn placeholders(&self) -> Vec<String> {
        let mut set = BTreeSet::new();
        for clip in std::iter::once(&self.clip).chain(self.pages.iter().map(|p| &p.clip)).chain(self.representations.iter().map(|r| &r.clip)) {
            let mut clip = clip.clone();
            for t in texts_mut(&mut clip) {
                scan(t, &mut set);
            }
            each_named_tag(&mut clip, |t| scan(t, &mut set));
            for tag in clip.devices.keys() {
                scan(tag, &mut set);
            }
            for (tag,numbers) in &clip.device_part_additions {
                scan(tag,&mut set);
                for number in numbers {scan(number,&mut set);}
            }
        }
        for r in &self.representations {
            for i in r.panel.iter().flat_map(|p| &p.items) {
                scan(&i.tag, &mut set);
                scan(&i.part, &mut set);
            }
            for d in &r.planned {
                scan(&d.tag, &mut set);
                for t in planned_texts(&mut d.clone()) {
                    scan(t, &mut set);
                }
            }
        }
        scan(&self.page_description, &mut set);
        self.pages.iter().for_each(|p| scan(&p.page_description, &mut set));
        set.into_iter().collect()
    }

    fn panel(&self, values: &BTreeMap<String, String>) -> Option<crate::model::panel::PanelMacro> {
        let mut m = self.representations.iter().find(|r| r.kind == PANEL_2D)?.panel.clone().filter(|p| !p.items.is_empty())?;
        m.name = self.name.clone();
        for i in &mut m.items {
            let tag = fill(&i.tag, values);
            i.set_tag(tag);
            i.part = fill(&i.part, values);
        }
        Some(m)
    }

    fn planned(&self, values: &BTreeMap<String, String>) -> Option<Vec<crate::model::preplanning::PlannedDevice>> {
        let r = self.representations.iter().find(|r| r.kind == PREPLANNING && !r.planned.is_empty())?;
        Some(r.planned.iter().map(|d| {
            let mut d = crate::model::preplanning::PlannedDevice { tag: fill(&d.tag, values), ..d.clone() };
            for t in planned_texts(&mut d) {
                *t = fill(t, values);
            }
            d
        }).collect())
    }

    fn set_representation(&mut self, r: MacroRepresentation) -> Result<bool, String> {
        if !REPRESENTATIONS.contains(&r.kind.as_str()) {
            return Err(tr_fmt!("Unknown representation type: {}", r.kind));
        }
        if r.is_empty() {
            return Err(tr_fmt!("The representation {} holds nothing", r.kind));
        }
        if !r.clip.is_empty() {
            self.one_drawing()?;
        }
        if r.kind == self.representation_key() {
            let (own, page) = (self.main_variant().to_string(), self.page_description.clone());
            return Ok(self.set_variant(&own, String::new(), r.clip, page));
        }
        let had = self.representations.iter().any(|x| x.kind == r.kind);
        self.representations.retain(|x| x.kind != r.kind);
        self.representations.push(r);
        self.representations.sort_by_key(|x| REPRESENTATIONS.iter().position(|k| *k == x.kind));
        Ok(had)
    }

    fn values_read(&self, values: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        // As [`fill`] finds them: any name in braces, wherever the drawings have it.
        let mut texts = serde_json::to_string(&(&self.clip, &self.pages, &self.variants, &self.page_description)).unwrap_or_default();
        let parameters = self.parameter_list();
        let mut read = BTreeMap::new();
        loop {
            let more: Vec<_> = values
                .iter()
                .filter(|(k, _)| !read.contains_key(*k))
                .filter(|(k, _)| parameters.iter().any(|p| p.name == **k) || texts.contains(serde_json::json!(format!("{{{k}}}")).to_string().trim_matches('"')))
                .collect();
            if more.is_empty() {
                return read;
            }
            for (k, v) in more {
                texts.push_str(&serde_json::json!(v).to_string());
                read.insert(k.clone(), v.clone());
            }
        }
    }

    fn resolve(&self, values: &BTreeMap<String, String>) -> Clip {
        let mut clip = self.clip.clone();
        for t in texts_mut(&mut clip) {
            *t = fill(t, values);
        }
        each_named_tag(&mut clip, |t| *t = fill(t, values));
        clip.devices = clip.devices.into_iter().map(|(tag, data)| (fill(&tag, values), data)).collect();
        let labels = |v: Vec<String>| v.into_iter().map(|l| fill(&l, values)).collect();
        clip.strips = clip.strips.into_iter().map(|(tag, s)| (fill(&tag, values), crate::model::StripData {
            order: labels(s.order),
            jumpers: s.jumpers.into_iter().map(|(l, n)| (fill(&l, values), n)).collect(),
            levels: s.levels.into_iter().map(|(l, n)| (fill(&l, values), n)).collect(),
            ..s
        })).collect();
        clip.plugs = clip.plugs.into_iter().map(|(tag, p)| (fill(&tag, values), crate::model::plugs::PlugData {
            order: labels(p.order),
            mate: None,
            definition: p.definition.map(|d| crate::model::plugs::PlugDef {
                text: fill(&d.text, values),
                pins: d.pins.into_iter().map(|(l, k)| (fill(&l, values), k)).collect(),
                ..d
            }),
        })).collect();
        clip.plc_cards = clip.plc_cards.into_iter().map(|(tag, card)| (fill(&tag, values), card)).collect();
        clip.device_part_additions=clip.device_part_additions.into_iter().map(|(tag,numbers)|(fill(&tag,values),numbers.into_iter().map(|number|fill(&number,values)).collect())).collect();
        clip
    }

    fn set_variant(&mut self, name: &str, description: String, mut clip: Clip, page_description: String) -> bool {
        if let Some(old) = self.drawn(name) {
            crate::macro_class::bring_parts(self, &old.clip, &mut clip);
        }
        if name == self.main_variant() {
            self.children = crate::macro_class::rematch(&self.clip, &self.children, &clip);
            self.clip = clip;
            self.page_description = page_description;
            return true;
        }
        match self.variants.iter_mut().find(|v| v.name == name) {
            Some(v) => {
                v.children = crate::macro_class::rematch(&v.clip, &v.children, &clip);
                v.clip = clip;
                v.page_description = page_description;
                v.description = description;
                true
            }
            None => {
                let v = MacroVariant { name: name.to_string(), description, clip, page_description, ..Default::default() };
                self.variants.push(crate::macro_class::keyed(v, &self.clip, &self.children));
                self.variants.sort_by(|a, b| natural_cmp(&a.name, &b.name));
                false
            }
        }
    }

    fn include_properties(&mut self, prj: &Project) {
        let used: BTreeSet<&str> = self
            .clips()
            .flat_map(|clip| {
                clip.symbols
                    .iter()
                    // The keys of the fields of a symbol are built in.
                    .flat_map(|s| s.values.rest().keys())
                    .chain(clip.devices.values().flat_map(|d| d.values.keys()))
                    .chain(clip.cables.iter().flat_map(|c| c.values.keys()))
                    .chain(clip.regions.iter().flat_map(|r| r.values.keys()))
            })
            .map(|k| crate::properties::split_key(k).0)
            .collect();
        let mut taken: Vec<&crate::properties::PropDef> = prj.property_db.properties.iter().filter(|d| used.contains(d.key.as_str())).collect();
        // The properties the formats of those read come along, and those the formats of
        // these read: the macro must compute the same values in the project it is put into.
        let mut at = 0;
        while at < taken.len() {
            for b in &taken[at].format.bindings {
                if let Some(d) = prj.property_db.properties.iter().find(|d| d.id == b.id && !b.id.is_none()) {
                    if !taken.iter().any(|t| t.id == d.id) {
                        taken.push(d);
                    }
                }
            }
            at += 1;
        }
        self.properties = taken.into_iter().cloned().collect();
    }
}

/// The definitions of a macro that `prj` does not have yet.
pub fn missing_properties(prj: &Project, m: &Macro) -> Vec<crate::properties::PropDef> {
    m.properties.iter().filter(|d| !prj.property_db.properties.iter().any(|x| x.key == d.key)).cloned().collect()
}

/// Takes the missing definitions of a macro over into the project. Returns the number
/// taken over.
pub fn accept_properties(prj: &mut Project, m: &Macro) -> usize {
    let mut properties = missing_properties(prj, m);
    // What the formats of the macro's definitions read, by key, before the ids change: ids
    // mean something only in the project the macro was made in.
    let bound = crate::properties::Library { properties: m.properties.clone(), ..Default::default() }.bound_formats();
    // Custom ids are per client: an id another definition of this project has must
    // not match it in the merge, so a fresh one is assigned instead.
    for d in &mut properties {
        if prj.property_db.properties.iter().any(|x| x.id == d.id) {
            d.id = crate::properties::PropId(0);
        }
    }
    let lib = crate::properties::Library { properties, ..Default::default() };
    crate::properties::merge_library_bound(prj, lib, bound)
}

/// Applies the project setting before a macro is inserted. With `interactive` and the
/// setting "ask" nothing is taken over and the missing definitions are returned, for
/// the front end to ask about ([`accept_properties`] after a yes); otherwise "ask"
/// takes them over like "always".
pub fn import_properties(prj: &mut Project, m: &Macro, interactive: bool) -> Vec<crate::properties::PropDef> {
    use crate::properties::AcceptProperties;
    match prj.accept_properties_from_macros {
        AcceptProperties::Never => {}
        AcceptProperties::Always => {
            accept_properties(prj, m);
        }
        AcceptProperties::Ask if interactive => return missing_properties(prj, m),
        AcceptProperties::Ask => {
            accept_properties(prj, m);
        }
    }
    Vec::new()
}

/// Window macro from the selected items of a page.
pub fn from_selection(page: &Page, sel: &BTreeSet<u64>, name: &str) -> Macro {
    Macro { name: name.into(), kind: MacroKind::Window, clip: ops::copy(page, sel), ..Default::default() }
}

/// Page macro from a complete page.
pub fn from_page(page: &Page, name: &str) -> Macro {
    let all = ops::all_ids(page).into_iter().collect();
    Macro {
        name: name.into(),
        kind: MacroKind::Page,
        clip: ops::copy(page, &all),
        page_description: page.description.clone(),
        description: page.description.clone(),
        ..Default::default()
    }
}

/// A macro of page `page_i` with the project data it needs in another project (symbol
/// definitions, device assignments, cables, parts), as the editor saves it: the items
/// `items` (device boxes with their points) as a window macro, the whole page as a
/// page macro (`None`).
pub fn capture(prj: &Project, page_i: usize, items: Option<&BTreeSet<u64>>, name: &str) -> Result<Macro, String> {
    let page = &prj.pages[page_i];
    let mut m = match items {
        None => from_page(page, name),
        Some(items) => {
            if items.is_empty() {
                return Err(tr_fmt!("No items to save in {}", page.name));
            }
            let all: BTreeSet<u64> = ops::all_ids(page).into_iter().collect();
            if let Some(id) = items.iter().find(|id| !all.contains(id)) {
                return Err(tr_fmt!("No item with id {}", id));
            }
            from_selection(page, &crate::device_boxes::with_points(prj, page_i, items), name)
        }
    };
    m.clip.include_project_data(prj);
    m.clip.include_layers(prj);
    crate::line::give_shown(prj, &mut m.clip.wires);
    m.include_properties(prj);
    Ok(m)
}

/// A macro of the pages `pages` (indices) of the project, in this order, each with what [`capture`] takes of a page; one
/// page alone is a page macro.
pub fn capture_pages(prj: &Project, pages: &[usize], name: &str) -> Result<Macro, String> {
    let &[first, _, ..] = pages else {
        let first = pages.first().ok_or_else(|| tr("Choose the pages to copy").to_string())?;
        return capture(prj, *first, None, name);
    };
    if let Some(page) = pages.iter().map(|&i| &prj.pages[i]).find(|p| !p.kind.is_drawing()) {
        return Err(tr_fmt!("Page {} is no drawing", page.name));
    }
    let mut drawings: Vec<Clip> = pages.iter().map(|&i| {
        let page = &prj.pages[i];
        // Their tags stay complete, as the structure boxes come along.
        let mut clip = Clip { symbols: page.symbols.clone(), ..from_page(page, name).clip };
        clip.include_layers(prj);
        clip
    }).collect();
    // The data of the items of all pages goes to the first one: a strip or a plug can have its terminals on several.
    let mut all = Clip {
        symbols: drawings.iter().flat_map(|c| &c.symbols).cloned().collect(),
        wires: drawings.iter().flat_map(|c| &c.wires).cloned().collect(),
        conn_defs: drawings.iter().flat_map(|c| &c.conn_defs).cloned().collect(),
        cable_defs: drawings.iter().flat_map(|c| &c.cable_defs).cloned().collect(),
        ..drawings[0].clone()
    };
    all.include_project_data(prj);
    let mut symbols = std::mem::take(&mut all.symbols).into_iter();
    for clip in &mut drawings {
        clip.symbols = symbols.by_ref().take(clip.symbols.len()).collect();
        crate::line::give_shown(prj, &mut clip.wires);
    }
    let own = drawings.remove(0);
    let clip = Clip { symbols: own.symbols, wires: own.wires, conn_defs: own.conn_defs, cable_defs: own.cable_defs, ..all };
    let representation = |i: usize| if page_representation(&prj.pages[i]) == SINGLE_LINE { SINGLE_LINE.to_string() } else { String::new() };
    let further = drawings.into_iter().zip(&pages[1..]);
    let mut m = Macro {
        name: name.into(),
        kind: MacroKind::Pages,
        clip,
        page_description: prj.pages[first].description.clone(),
        description: prj.pages[first].description.clone(),
        representation: representation(first),
        pages: further.map(|(clip, &i)| MacroPage { clip, page_description: prj.pages[i].description.clone(), representation: representation(i) }).collect(),
        ..Default::default()
    };
    m.include_properties(prj);
    Ok(m)
}

/// The macro `name` the project keeps: one with parameters, or one a configuration can contain.
pub fn kept<'a>(prj: &'a Project, name: &str) -> Option<&'a Macro> {
    prj.component_classes.iter().find(|m| m.name == name).map(|m| &**m)
}

/// The library kind of the window and page macros (`openecraft_model::model::standards`).
pub const LIBRARY_KIND: &str = "component_class";

/// The macro `name` the standards of the project decide on, whatever the macro library holds: that of a standard
/// other than General, or the one it is pinned to.
pub fn of_standards<'a>(prj: &'a Project, name: &str) -> Option<&'a Macro> {
    prj.resolve(LIBRARY_KIND, name).filter(|r| r.pinned || r.standard != standards::GENERAL)?;
    prj.library_component_class(name)
}

/// The macro `name` the project has itself, whatever the macro library holds: that of its standards, else its copy.
pub fn of_project<'a>(prj: &'a Project, name: &str) -> Option<&'a Macro> {
    of_standards(prj, name).or_else(|| kept(prj, name))
}

/// The macro `name`, the one lookup of everything that inserts, updates or generates by name: that of the project's
/// standards ([`of_standards`]), else that of the macro library `lib`, else the copy the project keeps ([`kept`]). The
/// library comes before the copy, so that a macro changed there reaches the project that uses it.
pub fn find<'a>(prj: &'a Project, lib: &'a MacroLibrary, name: &str) -> Option<&'a Macro> {
    of_standards(prj, name).or_else(|| lib.get(name)).or_else(|| kept(prj, name))
}

/// Every macro that can be inserted, each as [`find`] gives it: those of `lib` in their order, then those only the
/// project has.
pub fn available<'a>(prj: &'a Project, lib: &'a MacroLibrary) -> Vec<&'a Macro> {
    let own = prj.resolved_items(LIBRARY_KIND, |s| s.component_class);
    if own.is_empty() {
        return lib.macros.iter().collect();
    }
    let listed: BTreeSet<&str> = lib.macros.iter().map(|m| m.name.as_str()).collect();
    // As `of_standards` tells, without looking every name up in every standard: panes ask for this each frame.
    let general: BTreeSet<*const Macro> = prj.component_classes.iter().map(|m| std::ptr::from_ref(&**m)).collect();
    let decided = |m: &&Macro| !general.contains(&std::ptr::from_ref(*m)) || prj.standards.pin(LIBRARY_KIND, &m.name) == Some(standards::GENERAL);
    let first: BTreeMap<&str, &Macro> = own.iter().map(|m| &***m).filter(decided).map(|m| (m.name.as_str(), m)).collect();
    let library = lib.macros.iter().map(|m| first.get(m.name.as_str()).copied().unwrap_or(m));
    library.chain(own.into_iter().map(|m| &**m).filter(|m| !listed.contains(m.name.as_str()))).collect()
}

/// Keeps the macro `m` in the project that uses it if it has parameters, in place of the one of its name. One of
/// another standard stays there alone, and a copy the project is pinned to is not replaced.
pub fn keep(prj: &mut Project, m: &Macro) {
    if m.is_class() && of_standards(prj, &m.name).is_none() {
        put(prj, m);
    }
}

/// The macro `m` as a project keeps it: whatever variant or representation type was asked for, and one without parameters with a key for
/// each of its symbols.
pub fn as_kept(m: &Macro) -> Macro {
    let mut m = Macro { wanted: String::new(), shown: String::new(), ..m.clone() };
    if !m.is_class() {
        m.name_children();
    }
    m
}

/// Keeps the macro `m`, which has all its variants, in the project in place of the one of its name. One of another
/// standard stays there alone: General's copy is the project's own.
pub(crate) fn put(prj: &mut Project, m: &Macro) {
    if prj.shadowed(LIBRARY_KIND, &m.name).is_some() {
        return;
    }
    let m = as_kept(m);
    match prj.component_classes.iter_mut().find(|k| k.name == m.name) {
        Some(k) if **k == m => {}
        Some(k) => *k = m.into(),
        None => prj.component_classes.push(m.into()),
    }
}

/// Inserts a page macro as a new schematic page after page `after`, in the structure
/// of the macro's page; one with parameters gets a macro box. Its single-line drawing, inserted after an overview page or
/// as the macro's own type, becomes an overview page (roadmap 4.2). Returns the index
/// of the new page; refused for values the macro does not take ([`MacroClassExt::placed`]).
pub fn insert_page(prj: &mut Project, after: usize, m: &Macro, values: &BTreeMap<String, String>) -> Result<usize, String> {
    let after_overview = prj.pages.get(after).is_some_and(|p| p.kind == PageKind::Overview);
    insert_drawing(prj, after, m, values, after_overview)
}

/// Inserts the pages of a macro after page `after`, in their order and each in the structure it was saved in; one of one
/// page as [`insert_page`] does. Returns the indices of the new pages.
pub fn insert_pages(prj: &mut Project, after: usize, m: &Macro, values: &BTreeMap<String, String>) -> Result<std::ops::Range<usize>, String> {
    if m.kind == MacroKind::Pages && m.is_class() {
        return Err(several_with_parameters(m));
    }
    if m.pages.is_empty() {
        // A variant of one page in a macro that has others of several.
        let m = Macro { kind: MacroKind::Page, ..m.clone() };
        return insert_page(prj, after, &m, values).map(|at| at..at + 1);
    }
    let filled = |clip: &Clip| Macro { clip: clip.clone(), ..Default::default() }.resolve(values);
    let first = (after + 1).min(prj.pages.len());
    let own = (&m.clip, &m.page_description, &m.representation);
    let mut clips = Vec::new();
    for (clip, description, representation) in std::iter::once(own).chain(m.pages.iter().map(|p| (&p.clip, &p.page_description, &p.representation))) {
        let at = first + clips.len();
        let id = prj.new_id();
        let kind = if representation == SINGLE_LINE { PageKind::Overview } else { PageKind::Schematic };
        let page = Page::new(id, &ops::next_page_name(prj, at), &fill(description, values), kind);
        ops::insert_page(prj, at, page);
        prj.page_number_given(at);
        clips.push(filled(clip));
    }
    ops::paste_pages(prj, first, &clips);
    Ok(first..first + clips.len())
}

/// Why a macro with parameters cannot have several pages: its bindings name items of one drawing.
pub(crate) fn several_with_parameters(m: &Macro) -> String {
    tr_fmt!("Macro {}: a macro of several pages cannot have parameters or components", m.name)
}

/// Adds a page macro as a new last page, for pages that are generated: whatever page is the last
/// one now, the macro's own type decides the kind of the new one. Returns its index.
pub fn append_page(prj: &mut Project, m: &Macro, values: &BTreeMap<String, String>) -> Result<usize, String> {
    let last = prj.pages.len().saturating_sub(1);
    insert_drawing(prj, last, m, values, false)
}

/// [`insert_page`] with the single-line drawing of the macro if it has one and `overview` asks for it.
fn insert_drawing(prj: &mut Project, after: usize, m: &Macro, values: &BTreeMap<String, String>, overview: bool) -> Result<usize, String> {
    let single = (overview || m.representation_key() == SINGLE_LINE).then(|| m.as_representation(SINGLE_LINE)).flatten();
    let kind = if single.is_some() { PageKind::Overview } else { PageKind::Schematic };
    let m = single.as_ref().unwrap_or(m);
    let crate::macro_class::Placed { clip, page_description, .. } = m.placed(prj, values)?;
    let at = insert_clip_page(prj, after, &clip, &page_description, kind);
    if m.is_class() {
        let ids = ops::all_ids(&prj.pages[at]).into_iter().collect();
        crate::macro_boxes::record(prj, at, m, values, &ids);
    }
    Ok(at)
}

/// [`insert_page`] with the items `clip` as they are, on a page of the kind `kind`.
pub fn insert_clip_page(prj: &mut Project, after: usize, clip: &Clip, page_description: &str, kind: PageKind) -> usize {
    let at = (after + 1).min(prj.pages.len());
    let id = prj.new_id();
    let page = Page::new(id, &ops::next_page_name(prj, at), "", kind);
    ops::insert_page(prj, at, page);
    prj.page_number_given(at);
    fill_page(prj, at, clip, &clip.structure(), page_description);
    at
}

/// The kind of a page made of the own items of the page macro `m`.
pub fn page_kind(m: &Macro) -> PageKind {
    if m.representation_key() == SINGLE_LINE { PageKind::Overview } else { PageKind::Schematic }
}

/// Puts the items `clip` of a page macro on the empty page `at`, which gets the structure `structure`: the tags
/// move into it from that of `clip`.
pub fn fill_page(prj: &mut Project, at: usize, clip: &Clip, structure: &structure::Dt, page_description: &str) {
    let page = &mut prj.pages[at];
    page.description = page_description.into();
    structure.apply_to(page);
    // Items keep their position on the page.
    let origin = clip.bounds().min;
    ops::paste(prj, at, clip, origin);
}
