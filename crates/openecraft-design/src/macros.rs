//! Macros: reusable circuit parts. A window macro is a selection of a page, a page
//! macro a complete page. Placeholders `{NAME}` in tags, texts, function texts,
//! designations and connection points are filled from value sets when inserting.
//! A macro can have variants (A, B, …): the same function in other versions, e.g. a
//! motor feeder direct on line or star-delta, chosen when inserting.

use crate::ops::ClipExt;
use openecraft_i18n::tr_fmt;
use crate::model::*;
use crate::ops::{self, Clip};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MacroKind {
    #[default]
    Window,
    Page,
}

/// Named values for the placeholders of a macro (e.g. "Pump 1.5 kW").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ValueSet {
    pub name: String,
    pub values: BTreeMap<String, String>,
}

/// A further variant of a macro.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MacroVariant {
    pub name: String,
    pub description: String,
    pub clip: Clip,
    pub page_description: String,
}

/// Name of the variant a macro holds in its own items when none is given.
pub const FIRST_VARIANT: &str = "A";

/// The representation type of a macro's own items when it names none.
pub const MULTI_LINE: &str = "multi_line";
pub const SINGLE_LINE: &str = "single_line";
pub const PANEL_2D: &str = "panel_2d";
pub const PREPLANNING: &str = "preplanning";
/// The representation types a macro can hold (roadmap 4.2), keys of `openecraft_model::representation`.
pub const REPRESENTATIONS: [&str; 4] = [MULTI_LINE, SINGLE_LINE, PANEL_2D, PREPLANNING];

/// A further representation type of a macro (roadmap 4.2): what placing it draws on another
/// kind of page. The further types belong to the macro, for every variant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MacroRepresentation {
    /// Key of the representation type ([`REPRESENTATIONS`]).
    pub kind: String,
    /// Items of a page: multi-line and single-line.
    #[serde(skip_serializing_if = "Clip::is_empty")]
    pub clip: Clip,
    /// Items of the panel layout.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panel: Option<crate::model::panel::PanelMacro>,
    /// Planned devices of a pre-planning segment.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub planned: Vec<crate::model::preplanning::PlannedDevice>,
}

impl MacroRepresentation {
    fn is_empty(&self) -> bool {
        self.clip.is_empty() && self.panel.as_ref().is_none_or(|p| p.items.is_empty()) && self.planned.is_empty()
    }
}

/// The representation type a macro draws on `page`: the panel layout on a mounting layout,
/// single-line on an overview page, multi-line on every other.
pub fn page_representation(page: &Page) -> &'static str {
    match page.kind {
        PageKind::Mounting(_) => PANEL_2D,
        PageKind::Overview => SINGLE_LINE,
        _ => MULTI_LINE,
    }
}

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
    *prims = prims.iter().flat_map(Prim::one_coloured).collect();
    prims.retain(|prim| {
        match prim {
            Prim::Line { a, b, dashed, color, width } => shapes.push(Shape { id: next(), kind: ShapeKind::Line, a: *a, b: *b, dashed: *dashed, color: *color, width: *width, ..Default::default() }),
            Prim::Poly { pts, closed, fill, color, width, dashed, .. } => shapes.push(poly(next(), pts, *closed, *fill, *width, *color, *dashed)),
            Prim::Path { pts, closed, fill, color, width, dashed, .. } => shapes.push(poly(next(), pts, *closed, *fill, *width, *color, *dashed)),
            Prim::Circle { c, r, fill, color, width, dashed, .. } => {
                shapes.push(Shape { id: next(), kind: ShapeKind::Circle, a: *c, b: *c + crate::geom::p(*r, 0.0), fill: *fill, color: *color, width: *width, dashed: *dashed, ..Default::default() })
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

fn poly(id: u64, pts: &[crate::geom::P], closed: bool, fill: bool, width: f32, color: Option<[u8; 3]>, dashed: bool) -> Shape {
    let kind = if closed && fill { ShapeKind::Polygon } else { ShapeKind::Polyline };
    let mut pts = pts.to_vec();
    if closed && !fill {
        pts.extend(pts.first().copied());
    }
    Shape { id, kind, pts, width, color, dashed, fill: closed && fill, ..Default::default() }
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Macro {
    pub name: String,
    pub category: String,
    pub description: String,
    pub kind: MacroKind,
    pub clip: Clip,
    /// Page macros: description of the inserted page.
    pub page_description: String,
    pub value_sets: Vec<ValueSet>,
    /// Name of the variant held in `clip` (empty: [`FIRST_VARIANT`]).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub variant: String,
    /// The other variants.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<MacroVariant>,
    /// User defined property definitions the values of the clip use.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<crate::properties::PropDef>,
    /// Inserting it draws the automatic connections of its items (EPLAN window macros
    /// hold no wires).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub autoconnect: bool,
    /// Representation type of `clip` (empty: [`MULTI_LINE`]).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub representation: String,
    /// Its further representation types, one per type.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub representations: Vec<MacroRepresentation>,
}

/// The macro library (stored with the application, like the parts database).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MacroLibrary {
    pub macros: Vec<Macro>,
}

impl MacroLibrary {
    /// A macro library file, or a file with a single macro. (Every object would parse
    /// as an empty library because of the defaults, so the key decides.)
    pub fn from_json(text: &str) -> Result<MacroLibrary, String> {
        let value: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if value.get("macros").is_some() {
            serde_json::from_value(value).map_err(|e| e.to_string())
        } else {
            serde_json::from_value::<Macro>(value).map(|m| MacroLibrary { macros: vec![m] }).map_err(|e| e.to_string())
        }
    }

    /// The library as the applications store it between sessions.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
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
                x.set_variant(variant, m.description, m.clip, m.page_description)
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

    /// Adds the macros of another library (same names are replaced). Returns the count.
    pub fn merge(&mut self, other: MacroLibrary) -> usize {
        let n = other.macros.len();
        for m in other.macros {
            self.upsert(m);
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
    }
    v
}

impl Macro {
    /// Placeholders used in the macro, sorted.
    pub fn placeholders(&self) -> Vec<String> {
        let mut set = BTreeSet::new();
        for clip in std::iter::once(&self.clip).chain(self.representations.iter().map(|r| &r.clip)) {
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
        set.into_iter().collect()
    }

    /// Key of the representation type of the macro's own items.
    pub fn representation_key(&self) -> &str {
        if self.representation.is_empty() { MULTI_LINE } else { &self.representation }
    }

    /// The representation types the macro holds, its own first.
    pub fn representation_keys(&self) -> Vec<&str> {
        std::iter::once(self.representation_key()).chain(self.representations.iter().map(|r| r.kind.as_str())).collect()
    }

    /// The macro drawing the representation type `key` on a page: its own items or those of
    /// the further type; `None` if it holds no items of a page of that type.
    pub fn as_representation(&self, key: &str) -> Option<Macro> {
        if key == self.representation_key() {
            return Some(self.clone());
        }
        let r = self.representations.iter().find(|r| r.kind == key && !r.clip.is_empty())?;
        Some(Macro { clip: r.clip.clone(), representation: key.to_string(), ..self.clone() })
    }

    /// The macro as it is placed on `page` ([`page_representation`]): the items of the type of
    /// the page, else its own, as a macro without further types is placed on every page.
    pub fn for_page(&self, page: &Page) -> Macro {
        self.as_representation(page_representation(page)).unwrap_or_else(|| self.clone())
    }

    /// The panel layout representation with the placeholders of its tags and parts filled in.
    pub fn panel(&self, values: &BTreeMap<String, String>) -> Option<crate::model::panel::PanelMacro> {
        let mut m = self.representations.iter().find(|r| r.kind == PANEL_2D)?.panel.clone().filter(|p| !p.items.is_empty())?;
        m.name = self.name.clone();
        for i in &mut m.items {
            let tag = fill(&i.tag, values);
            i.set_tag(tag);
            i.part = fill(&i.part, values);
        }
        Some(m)
    }

    /// The planned devices of the pre-planning representation with the placeholders filled in.
    pub fn planned(&self, values: &BTreeMap<String, String>) -> Option<Vec<crate::model::preplanning::PlannedDevice>> {
        let r = self.representations.iter().find(|r| r.kind == PREPLANNING && !r.planned.is_empty())?;
        Some(r.planned.iter().map(|d| {
            let mut d = crate::model::preplanning::PlannedDevice { tag: fill(&d.tag, values), ..d.clone() };
            for t in planned_texts(&mut d) {
                *t = fill(t, values);
            }
            d
        }).collect())
    }

    /// Sets the further representation `r` (or the macro's own items if they are of its type).
    /// Returns whether the macro held that type.
    pub fn set_representation(&mut self, r: MacroRepresentation) -> Result<bool, String> {
        if !REPRESENTATIONS.contains(&r.kind.as_str()) {
            return Err(tr_fmt!("Unknown representation type: {}", r.kind));
        }
        if r.is_empty() {
            return Err(tr_fmt!("The representation {} holds nothing", r.kind));
        }
        if r.kind == self.representation_key() {
            self.clip = r.clip;
            return Ok(true);
        }
        let had = self.representations.iter().any(|x| x.kind == r.kind);
        self.representations.retain(|x| x.kind != r.kind);
        self.representations.push(r);
        self.representations.sort_by_key(|x| REPRESENTATIONS.iter().position(|k| *k == x.kind));
        Ok(had)
    }

    /// The macro's items with the placeholders filled in (unknown ones stay); also in the
    /// orders by designation of an older macro, which the paste turns into keys.
    pub fn resolve(&self, values: &BTreeMap<String, String>) -> Clip {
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
        clip.plugs = clip.plugs.into_iter().map(|(tag, p)| (fill(&tag, values), crate::model::plugs::PlugData { order: labels(p.order), mate: None })).collect();
        clip.plc_cards = clip.plc_cards.into_iter().map(|(tag, card)| (fill(&tag, values), card)).collect();
        clip.device_part_additions=clip.device_part_additions.into_iter().map(|(tag,numbers)|(fill(&tag,values),numbers.into_iter().map(|number|fill(&number,values)).collect())).collect();
        clip
    }

    /// Name of the variant held in the macro's own items.
    pub fn main_variant(&self) -> &str {
        if self.variant.is_empty() { FIRST_VARIANT } else { &self.variant }
    }

    /// All variant names, the macro's own first.
    pub fn variant_names(&self) -> Vec<String> {
        std::iter::once(self.main_variant().to_string()).chain(self.variants.iter().map(|v| v.name.clone())).collect()
    }

    /// The macro as variant `name` (its items, page and variant description); `None`
    /// if there is no such variant. An empty name is the macro's own variant.
    pub fn with_variant(&self, name: &str) -> Option<Macro> {
        if name.is_empty() || name == self.main_variant() {
            return Some(Macro { variants: Vec::new(), ..self.clone() });
        }
        let v = self.variants.iter().find(|v| v.name == name)?;
        Some(Macro {
            clip: v.clip.clone(),
            page_description: v.page_description.clone(),
            description: if v.description.is_empty() { self.description.clone() } else { v.description.clone() },
            variant: v.name.clone(),
            variants: Vec::new(),
            ..self.clone()
        })
    }

    /// Sets the items of a variant (adds it if new). Returns whether it existed.
    pub fn set_variant(&mut self, name: &str, description: String, clip: Clip, page_description: String) -> bool {
        if name == self.main_variant() {
            self.clip = clip;
            self.page_description = page_description;
            return true;
        }
        match self.variants.iter_mut().find(|v| v.name == name) {
            Some(v) => {
                v.clip = clip;
                v.page_description = page_description;
                v.description = description;
                true
            }
            None => {
                self.variants.push(MacroVariant { name: name.to_string(), description, clip, page_description });
                self.variants.sort_by(|a, b| natural_cmp(&a.name, &b.name));
                false
            }
        }
    }

    /// Removes a further variant (the macro's own variant stays).
    pub fn remove_variant(&mut self, name: &str) -> bool {
        let n = self.variants.len();
        self.variants.retain(|v| v.name != name);
        n != self.variants.len()
    }

    /// Number of symbols / wires / texts and graphics.
    pub fn summary(&self) -> String {
        let c = &self.clip;
        tr_fmt!("{} symbols, {} wires, {} texts / graphics", c.symbols.len(), c.wires.len(), c.texts.len() + c.shapes.len())
    }
}

impl Macro {
    /// Takes over the user defined definitions of `prj` whose keys the values of the
    /// clip use, so that inserting the macro into another project can bring them along.
    pub fn include_properties(&mut self, prj: &Project) {
        let used: BTreeSet<&str> = std::iter::once(&self.clip)
            .chain(self.variants.iter().map(|v| &v.clip))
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
    crate::line::give_shown(prj, &mut m.clip.wires);
    m.include_properties(prj);
    Ok(m)
}

/// Inserts a page macro as a new schematic page after page `after`, in the structure
/// of the macro's page. Its single-line drawing, inserted after an overview page or
/// as the macro's own type, becomes an overview page (roadmap 4.2). Returns the index
/// of the new page.
pub fn insert_page(prj: &mut Project, after: usize, m: &Macro, values: &BTreeMap<String, String>) -> usize {
    let after_overview = prj.pages.get(after).is_some_and(|p| p.kind == PageKind::Overview);
    insert_drawing(prj, after, m, values, after_overview)
}

/// Adds a page macro as a new last page, for pages that are generated: whatever page is the last
/// one now, the macro's own type decides the kind of the new one. Returns its index.
pub fn append_page(prj: &mut Project, m: &Macro, values: &BTreeMap<String, String>) -> usize {
    let last = prj.pages.len().saturating_sub(1);
    insert_drawing(prj, last, m, values, false)
}

/// [`insert_page`] with the single-line drawing of the macro if it has one and `overview` asks for it.
fn insert_drawing(prj: &mut Project, after: usize, m: &Macro, values: &BTreeMap<String, String>, overview: bool) -> usize {
    let single = (overview || m.representation_key() == SINGLE_LINE).then(|| m.as_representation(SINGLE_LINE)).flatten();
    let kind = if single.is_some() { PageKind::Overview } else { PageKind::Schematic };
    let m = single.as_ref().unwrap_or(m);
    let clip = m.resolve(values);
    let at = (after + 1).min(prj.pages.len());
    let id = prj.new_id();
    let mut page = Page::new(id, &ops::next_page_name(prj, at), &fill(&m.page_description, values), kind);
    clip.structure().apply_to(&mut page);
    ops::insert_page(prj, at, page);
    prj.page_number_given(at);
    // Items keep their position on the page.
    let origin = clip.bounds().min;
    ops::paste(prj, at, &clip, origin);
    at
}
