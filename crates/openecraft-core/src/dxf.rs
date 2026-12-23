//! DXF export (AutoCAD R12, millimetres): lines, polylines, circles and texts on
//! layers by kind (lines, wires, texts, frame, cross references …) in the text style
//! `OEC`. Several pages are placed side by side. The exports write it as a drawing of
//! AutoCAD 2004 ([`crate::dwg`]). Every placed symbol is a block reference whose fields
//! (device tag, function text, connection point designations, properties) are
//! attributes; exploded, its elements stand alone. A page can also be written in the
//! coordinates of one of its reference drawings ([`page_dxf_in_reference`]), so that the
//! other trade takes it into its drawing as an external reference.

use crate::geom::{p, P};
use crate::model::symlib::UserSymbol;
use crate::model::{Project, SymbolInst};
use crate::render::ref_drawing::Affine;
use crate::render::{draw_page, Draw, Ink, Opts, TextStyle, VAnchor};
use crate::analysis::Analysis;
use crate::symbols::{Anchor, Prim, SymbolDef};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// Layers: name and AutoCAD colour index.
const LAYERS: [(&str, u8); 8] = [
    ("OEC_LINES", 7),
    ("OEC_WIRES", 5),
    ("OEC_TEXT", 7),
    ("OEC_FRAME", 8),
    ("OEC_XREF", 4),
    ("OEC_ERROR", 1),
    ("OEC_FILL", 9),
    (HIDDEN_LAYER, 8),
];

/// The further layers of the drawing of a symbol ([`symbol_dxf`]).
const SYMBOL_LAYERS: [(&str, u8); 3] = [(LOGIC_LAYER, 3), (VIRTUAL_LAYER, 2), (BRIDGE_LAYER, 6)];

pub use crate::dxf_header::{header, is_logic_block, BRIDGE_LAYER, HIDDEN_LAYER, LOGIC_LAYER, TEXT_STYLE, VIRTUAL_LAYER};
use crate::dxf_header::{header_with, MARKER_BLOCKS};

/// Invisible attributes of every symbol block, on [`HIDDEN_LAYER`]: the full device tag and
/// the symbol.
pub const TAG_ATTRIBUTE: &str = "OEC_TAG";
pub const SYMBOL_ATTRIBUTE: &str = "OEC_SYMBOL";

fn layer(ink: Ink) -> &'static str {
    match ink {
        Ink::Wire | Ink::Highlight | Ink::Color(_) => "OEC_WIRES",
        Ink::Text => "OEC_TEXT",
        Ink::Frame | Ink::FrameText => "OEC_FRAME",
        Ink::CrossRef => "OEC_XREF",
        Ink::Error => "OEC_ERROR",
        Ink::Plate | Ink::Fill | Ink::Paper => "OEC_FILL",
        _ => "OEC_LINES",
    }
}

/// Text for DXF: non-ASCII characters as `\U+XXXX`; the code has four digits, so
/// characters beyond U+FFFF become `?`.
fn dxf_text(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if (' '..='~').contains(&c) {
            out.push(c);
        } else if (c as u32) <= 0xFFFF {
            let _ = write!(out, "\\U+{:04X}", c as u32);
        } else {
            out.push('?');
        }
    }
    out
}

/// A name of blocks and attribute tags: letters, digits, `-` and `_`, upper case.
fn dxf_name(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_uppercase() } else { '_' }).collect()
}

/// A coordinate with three decimals, without a negative zero.
fn num(v: f32) -> String {
    let s = format!("{v:.3}");
    if s == "-0.000" { "0.000".into() } else { s }
}

/// FNV-1a hash of a block definition, folded to 32 bits (its name).
fn fingerprint(text: &str) -> u32 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    (h ^ (h >> 32)) as u32
}

/// Where the elements drawn go.
#[derive(Clone, Copy, PartialEq)]
enum Sink {
    /// The entities of the drawing.
    Out,
    /// The definition of the block of the symbol drawn now (relative to its position).
    Def,
    /// The attributes of its block reference.
    Attribs,
}

/// A placed symbol while it is drawn.
struct Symbol {
    /// Name of the symbol (the block's name begins with it).
    name: String,
    /// Insertion point on the page.
    pos: P,
    def: String,
    attribs: String,
    /// Attribute tags given out.
    tags: Vec<String>,
}

pub struct DxfDraw {
    out: String,
    /// Horizontal offset of the current page.
    dx: f32,
    /// Paper height of the current page (DXF y runs upwards).
    h: f32,
    /// Layer of the project the following elements are on.
    user_layer: Option<String>,
    /// DXF layer of each project layer (unique, see [`user_layers`]).
    user_layers: HashMap<String, String>,
    /// DXF layers with a dashing line type: the lines drawn solid on them are written
    /// CONTINUOUS, since the page draws its dashes itself.
    dashed_layers: HashSet<String>,
    /// Placed symbols as block references; otherwise exploded.
    blocks: bool,
    /// Block definitions in the order of their first use: name and entities.
    defs: Vec<(String, String)>,
    symbol: Option<Symbol>,
    sink: Sink,
    /// Field of the symbol the following texts show.
    field: Option<String>,
    /// From the page to the drawing of a reference drawing (y up, mm): the page is
    /// written in its coordinates.
    place: Option<Affine>,
}

/// DXF layer of a project layer (the default layer has none of its own).
fn user_layer_name(name: &str) -> String {
    format!("USER_{}", dxf_name(name))
}

/// DXF layers of the project layers, added to `layers` in the order of the list: names
/// that become equal (DXF layer names know neither blanks nor case) get a number in the
/// byte order of the project names, so that moving a layer changes no DXF name.
fn user_layers(prj: &Project, layers: &mut Vec<(String, u8)>, attrs: &mut HashMap<String, String>) -> HashMap<String, String> {
    let names: Vec<String> = crate::graphics::layer_names(prj).into_iter().filter(|n| !n.is_empty()).collect();
    let mut sorted = names.clone();
    sorted.sort();
    sorted.dedup();
    let mut taken: Vec<String> = layers.iter().map(|(n, _)| n.clone()).collect();
    let mut out = HashMap::new();
    for name in sorted {
        let base = user_layer_name(&name);
        let mut dxf = base.clone();
        let mut k = 2;
        while taken.iter().any(|n| n.eq_ignore_ascii_case(&dxf)) {
            dxf = format!("{base}_{k}");
            k += 1;
        }
        taken.push(dxf.clone());
        out.insert(name, dxf);
    }
    for name in &names {
        let dxf = &out[name];
        if layers.iter().any(|(n, _)| n == dxf) {
            continue;
        }
        layers.push((dxf.clone(), 7));
        if let Some(l) = crate::graphics::layer(prj, name) {
            attrs.insert(dxf.clone(), layer_attributes(l));
        }
    }
    out
}

/// Lineweight (1/100 mm) of group 370: only these values are valid.
fn lineweight(mm: f32) -> i32 {
    const STANDARD: [i32; 24] =
        [0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200, 211];
    let w = (mm * 100.0).round() as i32;
    *STANDARD.iter().min_by_key(|s| (**s - w).abs()).unwrap()
}

/// The DXF line type of a layer. A line type of the table is drawn as its strokes, which
/// the layer must not dash again.
fn layer_line_type(l: &crate::graphics::Layer) -> &'static str {
    use crate::graphics::LineType;
    match l.line_type {
        _ if !l.line_type_name.is_empty() => "CONTINUOUS",
        LineType::Solid => "CONTINUOUS",
        LineType::Dashed => "DASHED",
        LineType::DashDot => "DASHDOT",
    }
}

/// The DXF layers of `user_layers` whose line type dashes (see [`layer_line_type`]).
fn dashed_layers(prj: &Project, user_layers: &HashMap<String, String>) -> HashSet<String> {
    user_layers.iter().filter(|(name, _)| crate::graphics::layer(prj, name).is_some_and(|l| layer_line_type(l) != "CONTINUOUS")).map(|(_, dxf)| dxf.clone()).collect()
}

/// Line type, true colour, line weight and transparency of a layer as DXF group codes
/// (the plot style has no place in R12 files).
fn layer_attributes(l: &crate::graphics::Layer) -> String {
    let mut out = String::new();
    let _ = write!(out, "6\n{}\n", layer_line_type(l));
    if let Some([r, g, b]) = l.color {
        let _ = write!(out, "420\n{}\n", (r as u32) << 16 | (g as u32) << 8 | b as u32);
    }
    if l.weight > 0.0 {
        let _ = write!(out, "370\n{}\n", lineweight(l.weight));
    }
    if l.transparency > 0 {
        let opacity = 255 - (l.transparency.min(crate::graphics::MAX_TRANSPARENCY) as u32 * 255 + 50) / 100;
        let _ = write!(out, "440\n{}\n", 0x0200_0000 + opacity);
    }
    out
}

/// The layer of the project each DXF layer of an export of `prj` was written from, by
/// the lower case DXF name: the layers by kind are the default layer ("").
pub fn exported_layers(prj: &Project) -> HashMap<String, String> {
    let mut layers: Vec<(String, u8)> = LAYERS.iter().map(|(n, c)| (n.to_string(), *c)).collect();
    let mut out: HashMap<String, String> = LAYERS.iter().map(|(n, _)| (n.to_lowercase(), String::new())).collect();
    out.extend(user_layers(prj, &mut layers, &mut HashMap::new()).into_iter().map(|(name, dxf)| (dxf.to_lowercase(), name)));
    out
}

/// Where the baseline of a text placed at `pos` starts, for programs that do not heed its
/// alignment: the others place it by that.
fn text_start(pos: P, text: &str, st: &TextStyle) -> P {
    let width = st.width * if st.font == crate::model::PropFont::Mono {
        text.chars().count() as f32 * 0.6 * crate::text_height::em(st.size, crate::text_height::COURIER_CAP)
    } else {
        crate::text::drawn_width(text, st.size, false)
    };
    let left = width * match st.h {
        Anchor::Left => 0.0,
        Anchor::Center => 0.5,
        Anchor::Right => 1.0,
    };
    baseline_at(pos, st) + crate::text::rotate(P { x: -left, y: 0.0 }, st.angle)
}

/// The point of the baseline of a text placed at `pos` below (turned: beside) its anchor.
fn baseline_at(pos: P, st: &TextStyle) -> P {
    pos + crate::text::rotate(P { x: 0.0, y: st.size * crate::render::baseline(st.v) }, st.angle)
}

impl DxfDraw {
    fn new(user_layers: HashMap<String, String>, h: f32, blocks: bool) -> DxfDraw {
        DxfDraw { out: String::new(), dx: 0.0, h, user_layer: None, user_layers, dashed_layers: HashSet::new(), blocks, defs: Vec::new(), symbol: None, sink: Sink::Out, field: None, place: None }
    }

    fn target(&mut self) -> &mut String {
        match (self.sink, &mut self.symbol) {
            (Sink::Def, Some(s)) => &mut s.def,
            (Sink::Attribs, Some(s)) => &mut s.attribs,
            _ => &mut self.out,
        }
    }

    fn pt(&mut self, code: u16, q: P) {
        let (x, y) = match (&self.symbol, self.sink, &self.place) {
            (Some(s), Sink::Def, _) => (q.x - s.pos.x, s.pos.y - q.y),
            (_, _, Some(m)) => {
                let q = m.apply(q);
                (q.x, q.y)
            }
            _ => (q.x + self.dx, self.h - q.y),
        };
        let _ = write!(self.target(), "{}\n{}\n{}\n{}\n{}\n0.0\n", code, num(x), code + 10, num(y), code + 20);
    }

    /// Scale and turn of what is written now: those of the reference drawing's
    /// coordinates, none inside a block definition.
    fn placed(&self) -> (f32, f32) {
        match (&self.place, self.sink) {
            (Some(m), Sink::Out | Sink::Attribs) => (m.factor(), m.angle()),
            _ => (1.0, 0.0),
        }
    }

    fn layer_name(&self, ink: Ink) -> String {
        match &self.user_layer {
            Some(l) => self.user_layers.get(l).cloned().unwrap_or_else(|| user_layer_name(l)),
            None => layer(ink).to_string(),
        }
    }

    fn entity(&mut self, kind: &str, ink: Ink, dashed: bool) {
        let name = self.layer_name(ink);
        let solid_on_dashed = !dashed && matches!(kind, "LINE" | "POLYLINE" | "CIRCLE") && self.dashed_layers.contains(&name);
        let out = self.target();
        let _ = write!(out, "0\n{kind}\n8\n{name}\n");
        // A colour of its own (a coloured wire, a revision mark): the nearest colour index and the true colour.
        // Black only as index 7, which CAD programs show in the line colour of their background.
        if let Ink::Color(rgb @ [r, g, b]) = ink {
            match crate::graphics::aci_of(rgb) {
                7 => out.push_str("62\n7\n"),
                aci => { let _ = write!(out, "62\n{aci}\n420\n{}\n", (r as u32) << 16 | (g as u32) << 8 | b as u32); }
            }
        }
        if dashed {
            out.push_str("6\nDASHED\n");
        } else if solid_on_dashed {
            out.push_str("6\nCONTINUOUS\n");
        }
    }

    /// A TEXT, or with `attribute` (tag, flags) an ATTDEF of the block drawn now and
    /// an ATTRIB of its reference.
    fn text_entity(&mut self, pos: P, text: &str, st: &TextStyle, ink: Ink, attribute: Option<(&str, u8)>) {
        let kind = match (attribute, self.sink) {
            (None, _) => "TEXT",
            (Some(_), Sink::Def) => "ATTDEF",
            (Some(_), _) => "ATTRIB",
        };
        if attribute.is_some_and(|(_, flags)| flags & 1 != 0) {
            let _ = write!(self.target(), "0\n{kind}\n8\n{HIDDEN_LAYER}\n");
        } else {
            self.entity(kind, ink, false);
        }
        // Equal symbols share a definition whatever the values of their attributes.
        self.pt(10, text_start(pos, if kind == "ATTDEF" { "" } else { text }, st));
        // Cap height of the SVG / screen text (font size 1.25 × size); `%%u` underlines.
        let shown = if kind == "ATTDEF" { String::new() } else { format!("{}{}", if st.underline { "%%u" } else { "" }, dxf_text(text)) };
        let (k, turn) = self.placed();
        let angle = st.angle + turn;
        let out = self.target();
        let style = if st.font == crate::model::PropFont::Mono { "MONO" } else { TEXT_STYLE };
        let _ = write!(out, "40\n{:.3}\n1\n{}\n7\n{style}\n", st.size * crate::render::CAP_HEIGHT * k, shown);
        if let Some((tag, flags)) = attribute {
            if kind == "ATTDEF" {
                let _ = write!(out, "3\n{tag}\n");
            }
            let _ = write!(out, "2\n{tag}\n70\n{flags}\n");
        }
        if st.width != 1.0 {
            let _ = write!(out, "41\n{:.3}\n", st.width);
        }
        if angle != 0.0 {
            let _ = write!(out, "50\n{:.3}\n", angle);
        }
        if st.italic {
            out.push_str("51\n15.0\n");
        }
        let h = match st.h {
            Anchor::Left => 0,
            Anchor::Center => 1,
            Anchor::Right => 2,
        };
        // Vertically every text stands on its baseline: CAD programs measure top, middle and
        // bottom by their own fonts, and nanoCAD ignores them on attributes (#1023). The
        // aligned point is the baseline below the anchor; attributes keep the vertical
        // alignment in 74 (73 is their field length).
        let _ = write!(out, "72\n{h}\n{}\n0\n", if attribute.is_some() { 74 } else { 73 });
        self.pt(11, baseline_at(pos, st));
    }

    /// An attribute of the symbol drawn now: its definition and its value.
    fn attribute(&mut self, field: &str, pos: P, text: &str, st: &TextStyle, ink: Ink, flags: u8) {
        let Some(s) = &mut self.symbol else { return };
        let base = match dxf_name(field) {
            n if n.is_empty() => "FIELD".to_string(),
            n => n,
        };
        let mut tag = base.clone();
        let mut k = 2;
        while s.tags.contains(&tag) {
            tag = format!("{base}_{k}");
            k += 1;
        }
        s.tags.push(tag.clone());
        for sink in [Sink::Def, Sink::Attribs] {
            self.sink = sink;
            self.text_entity(pos, text, st, ink, Some((&tag, flags)));
        }
        self.sink = Sink::Def;
    }

    /// The name of the block with the definition `def`, begun with `OEC_` and `short`; a new one is added.
    fn block(&mut self, short: &str, def: String) -> String {
        let base = format!("OEC_{short}_{:08X}", fingerprint(&def));
        let mut name = base.clone();
        let mut k = 2;
        loop {
            match self.defs.iter().find(|(n, _)| *n == name) {
                Some((_, have)) if *have == def => return name,
                Some(_) => {
                    name = format!("{base}_{k}");
                    k += 1;
                }
                None => {
                    self.defs.push((name.clone(), def));
                    return name;
                }
            }
        }
    }

    /// The drawing: header, block definitions and entities.
    fn finish(self, layers: &[(String, u8)], attrs: &HashMap<String, String>) -> String {
        let mut out = String::new();
        header_with(&mut out, layers, attrs);
        if !self.defs.is_empty() {
            out.push_str("0\nSECTION\n2\nBLOCKS\n");
            for (name, def) in &self.defs {
                let _ = write!(out, "0\nBLOCK\n8\n0\n2\n{name}\n70\n2\n10\n0.0\n20\n0.0\n30\n0.0\n3\n{name}\n{def}0\nENDBLK\n8\n0\n");
            }
            out.push_str("0\nENDSEC\n");
        }
        out.push_str("0\nSECTION\n2\nENTITIES\n");
        out.push_str(&self.out);
        out.push_str("0\nENDSEC\n0\nEOF\n");
        out
    }
}

impl Draw for DxfDraw {
    fn layer(&mut self, name: Option<&str>) {
        self.user_layer = name.filter(|n| !n.is_empty()).map(String::from);
    }

    fn begin_symbol(&mut self, def: &SymbolDef, s: &SymbolInst) {
        if !self.blocks || self.symbol.is_some() {
            return;
        }
        self.symbol = Some(Symbol { name: def.key.to_string(), pos: s.pos, def: String::new(), attribs: String::new(), tags: Vec::new() });
        self.sink = Sink::Def;
        let st = TextStyle::plain(2.5, Anchor::Left, VAnchor::Bottom);
        self.attribute(TAG_ATTRIBUTE, s.pos, &s.tag, &st, Ink::Text, 1);
        self.attribute(SYMBOL_ATTRIBUTE, s.pos, def.key, &st, Ink::Text, 1);
    }

    fn end_symbol(&mut self) {
        let Some(s) = self.symbol.take() else { return };
        self.sink = Sink::Out;
        // Equal definitions share a block; the name follows from the definition.
        let short: String = dxf_name(&s.name).chars().take(18).collect();
        let name = self.block(&short, s.def);
        let layer = self.layer_name(Ink::Line);
        let _ = write!(self.out, "0\nINSERT\n8\n{layer}\n66\n1\n2\n{name}\n");
        self.pt(10, s.pos);
        if self.place.is_some() {
            let (k, turn) = self.placed();
            let _ = write!(self.out, "41\n{}\n42\n{}\n43\n{}\n50\n{}\n", num(k), num(k), num(k), num(turn));
        }
        self.out.push_str(&s.attribs);
        let _ = write!(self.out, "0\nSEQEND\n8\n{layer}\n");
    }

    fn field(&mut self, name: Option<&str>) {
        self.field = name.map(String::from);
    }

    fn line(&mut self, a: P, b: P, _width: f32, ink: Ink, dashed: bool) {
        self.entity("LINE", ink, dashed);
        self.pt(10, a);
        self.pt(11, b);
    }

    fn poly(&mut self, pts: &[P], closed: bool, _width: f32, ink: Ink, fill: bool) {
        if fill && (pts.len() == 3 || pts.len() == 4) {
            // SOLID corners are given in the order 1, 2, 4, 3.
            self.entity("SOLID", ink, false);
            let order = if pts.len() == 4 { [0, 1, 3, 2] } else { [0, 1, 2, 2] };
            for (i, k) in order.into_iter().enumerate() {
                self.pt(10 + i as u16, pts[k]);
            }
            return;
        }
        self.entity("POLYLINE", ink, false);
        let _ = write!(self.target(), "66\n1\n70\n{}\n10\n0.0\n20\n0.0\n30\n0.0\n", if closed || fill { 1 } else { 0 });
        for q in pts {
            self.entity("VERTEX", ink, false);
            self.pt(10, *q);
        }
        self.entity("SEQEND", ink, false);
    }

    fn fan(&mut self, c: P, pts: &[P], ink: Ink) {
        for w in pts.windows(2) {
            self.poly(&[c, w[0], w[1]], true, 0.0, ink, true);
        }
    }

    fn circle(&mut self, c: P, r: f32, _width: f32, ink: Ink, fill: bool) {
        self.entity("CIRCLE", ink, false);
        self.pt(10, c);
        let k = self.placed().0;
        let _ = write!(self.target(), "40\n{:.3}\n", r * k);
        if !fill {
            return;
        }
        // A filled circle (the dot of a junction) as a donut over it: a closed polyline of two
        // half circles through the middle of the radius, as wide as the radius, which every
        // reader fills; CIRCLE has no fill (#1023).
        self.entity("POLYLINE", ink, false);
        let w = r * k;
        let _ = write!(self.target(), "66\n1\n70\n1\n40\n{w:.3}\n41\n{w:.3}\n10\n0.0\n20\n0.0\n30\n0.0\n");
        for x in [-r / 2.0, r / 2.0] {
            self.entity("VERTEX", ink, false);
            self.pt(10, c + P { x, y: 0.0 });
            self.target().push_str("42\n1.0\n");
        }
        self.entity("SEQEND", ink, false);
    }

    fn text(&mut self, pos: P, text: &str, size: f32, h: Anchor, v: VAnchor, ink: Ink) {
        self.styled_text(pos, text, &TextStyle::plain(size, h, v), ink);
    }

    fn styled_text(&mut self, pos: P, text: &str, st: &TextStyle, ink: Ink) {
        if text.is_empty() {
            return;
        }
        match (self.symbol.is_some(), self.field.clone()) {
            (true, Some(field)) => self.attribute(&field, pos, text, st, ink, 0),
            _ => self.text_entity(pos, text, st, ink, None),
        }
    }
}

/// A free drawing `h` mm high as a DXF drawing (DXF y runs upwards): a symbol alone,
/// as [`crate::svg::drawing_svg`] draws it as a picture.
pub fn drawing_dxf(h: f32, f: impl FnOnce(&mut DxfDraw)) -> String {
    drawing_on(&LAYERS, h, f)
}

fn drawing_on(layers: &[(&str, u8)], h: f32, f: impl FnOnce(&mut DxfDraw)) -> String {
    let layers: Vec<(String, u8)> = layers.iter().map(|(n, c)| (n.to_string(), *c)).collect();
    let mut d = DxfDraw::new(HashMap::new(), h, false);
    f(&mut d);
    d.finish(&layers, &HashMap::new())
}

/// The ATTRIB fields of the settings of a symbol (`OEC_SYMBOL`), of a connection point (`OEC_PIN`), of a dynamic text
/// (`OEC_TEXT`) and of an attribute block (`OEC_BLOCK`).
pub const SYMBOL_FIELDS: [&str; 18] = ["NAME", "LIBRARY", "SORT_KEY", "LETTER", "NUMBER", "CLASS", "FUNC", "DOMAIN", "SHOW_TAG", "SHOW_PIN_LABELS", "DEFAULT_LABEL", "DEFAULT_FUNCTION_TEXT", "SINGLE_LINE", "LATCHING", "DIRECTED_JUNCTION", "CATEGORY", "FUNCTION_KIND", "PROPERTIES"];
pub const PIN_FIELDS: [&str; 7] = ["DESIGNATION", "DESIGNATION_SIDE", "CONTACT_DIRECTION", "INTERNAL", "FLUID_PORT", "WHEN", "INDEX"];
const TEXT_FIELDS: [&str; 4] = ["KIND", "SIZE", "ANCHOR", "ANGLE"];
const BLOCK_FIELDS: [&str; 7] = ["SIZE", "ANCHOR", "ANGLE", "ALIGN", "STEP", "COLOR", "ROWS"];

/// The user symbol `u` as a DXF drawing that `dxf_geometry::symbol_parts` reads back: its graphics in their order, lines,
/// outlines, circles and texts as such, what these cannot hold as blocks with fields; then its settings, connection
/// points and bridges ([`logic_objects`]).
pub fn symbol_dxf(u: &UserSymbol) -> String {
    let inst = SymbolInst { sym: u.key.clone(), ..Default::default() };
    let layers: Vec<(&str, u8)> = LAYERS.iter().chain(&SYMBOL_LAYERS).copied().collect();
    drawing_on(&layers, 0.0, |d| {
        for prim in &u.prims {
            symbol_graphic(d, prim, &inst);
        }
        logic_objects(d, u);
    })
}

/// A graphic of a symbol. A dynamic text and an attribute block are blocks at their position, a picture one at its first
/// corner, with their settings as fields.
fn symbol_graphic(d: &mut DxfDraw, prim: &Prim, inst: &SymbolInst) {
    let image = |d: &mut DxfDraw, name: &str, data: &str, corners: &[P; 4], source: String| {
        let flipped = corners.map(|q| p(q.x, -q.y));
        logic_block(d, "OEC_IMAGE", corners[0], &["NAME", "CORNERS", "SOURCE", "DATA"], &[name.to_string(), setting_text(&flipped), source, data.to_string()]);
    };
    match prim {
        Prim::Field { kind, pos, size, anchor, angle } => {
            let values = [setting_text(kind), size.to_string(), setting_text(anchor), angle.map_or(String::new(), |a| a.to_string())];
            logic_block(d, "OEC_TEXT", *pos, &TEXT_FIELDS, &values);
        }
        Prim::PropertyBlock(block) => {
            let values = [
                block.size.to_string(), setting_text(&block.anchor), block.angle.to_string(), setting_text(&block.align),
                setting_text(&block.step), setting_text(&block.color), setting_text(&block.rows),
            ];
            logic_block(d, "OEC_BLOCK", block.pos, &BLOCK_FIELDS, &values);
        }
        Prim::Image { name, data, corners } => image(d, name, data, corners, String::new()),
        Prim::PartPicture { source, name, data, corners } => image(d, name, data, corners, setting_text(source)),
        prim if comes_back(prim) => crate::render::draw_prims(d, std::slice::from_ref(prim), inst, Ink::Line),
        prim => graphic_block(d, prim, inst),
    }
}

/// Whether the DXF object drawn for a graphic holds all of it: no condition, fill, line width or colour of its own.
fn comes_back(prim: &Prim) -> bool {
    match prim {
        Prim::Line { color, width, .. } => color.is_none() && *width == 0.0,
        Prim::Poly { pts, closed, fill, color, width } => !fill && color.is_none() && *width == 0.0 && pts.len() > usize::from(*closed) + 1,
        Prim::Circle { fill, color, .. } => !fill && color.is_none(),
        Prim::Text { text, size, angle, color, .. } => {
            // A text turned beyond upright is drawn the other way round, a text without an angle stays horizontal.
            let upright = angle.is_none_or(|a| a.abs() > 0.01 && a > -89.9 && a <= 90.0);
            let plain = !text.is_empty() && crate::dxf_geometry::clean_text(text) == *text && text.chars().all(|c| !c.is_control() && c as u32 <= 0xFFFF);
            color.is_none() && *size > 0.0 && upright && plain
        }
        _ => false,
    }
}

/// A graphic as a block reference at the origin of the symbol: its block shows it, its field `PRIM` is the graphic (JSON).
fn graphic_block(d: &mut DxfDraw, prim: &Prim, inst: &SymbolInst) {
    d.symbol = Some(Symbol { name: String::new(), pos: P::default(), def: String::new(), attribs: String::new(), tags: Vec::new() });
    d.sink = Sink::Def;
    crate::render::draw_prims(d, std::slice::from_ref(prim), inst, Ink::Line);
    d.sink = Sink::Out;
    let mut def = d.symbol.take().map(|s| s.def).unwrap_or_default();
    if def.is_empty() {
        // A dynamic text shows nothing without a device.
        def = centred_marker("GRAPHIC");
    }
    let name = d.block("$GRAPHIC", def);
    logic_block(d, &name, P::default(), &["PRIM"], &[setting_text(prim)]);
}

/// An INSERT of the logic block `name` at `pos` (editor coordinates), its ATTRIB fields `tags` set to `values`.
fn logic_block(d: &mut DxfDraw, name: &str, pos: P, tags: &[&str], values: &[String]) {
    let (x, y) = (pos.x, -pos.y);
    let _ = write!(d.out, "0\nINSERT\n8\n{LOGIC_LAYER}\n2\n{name}\n10\n{x:.4}\n20\n{y:.4}\n66\n1\n");
    for (i, (tag, value)) in tags.iter().zip(values).enumerate() {
        d.out.push_str(&attribs(tag, value, x, y - i as f32 * FIELD_STEP));
    }
    let _ = write!(d.out, "0\nSEQEND\n8\n{LOGIC_LAYER}\n");
}

/// The marker of a block with its centre at the insertion point (0, 0).
fn centred_marker(name: &str) -> String {
    let w = name.chars().count() as f32 * FIELD_HEIGHT;
    marker(name, -w / 2.0, -FIELD_HEIGHT / 2.0)
}

/// The attribute definitions of a logic block, one under the other from its insertion point.
fn stacked_attdefs(tags: &[&str]) -> String {
    tags.iter().enumerate().map(|(i, tag)| attdef(tag, 0.0, -(i as f32) * FIELD_STEP)).collect()
}

/// The marker of a virtual block, as static geometry of its block definition: its name in a box
/// on [`VIRTUAL_LAYER`], at `(x, y)` in block coordinates. The box fits the text (capitals about
/// one text height wide).
fn marker(name: &str, x: f32, y: f32) -> String {
    let h = FIELD_HEIGHT;
    let w = name.chars().count() as f32 * h + 2.0 * MARKER_MARGIN;
    let (x0, y0, x1, y1) = (x - MARKER_MARGIN, y - MARKER_MARGIN, x + w - MARKER_MARGIN, y + h + MARKER_MARGIN);
    let mut out = String::new();
    for ((ax, ay), (bx, by)) in [((x0, y0), (x1, y0)), ((x1, y0), (x1, y1)), ((x1, y1), (x0, y1)), ((x0, y1), (x0, y0))] {
        let _ = write!(out, "0\nLINE\n8\n{VIRTUAL_LAYER}\n10\n{ax:.4}\n20\n{ay:.4}\n11\n{bx:.4}\n21\n{by:.4}\n");
    }
    // Middle centre of the box: the alignment point (11, 21) is the centre, with horizontal centre (72) and middle (73) alignment.
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let _ = write!(out, "0\nTEXT\n8\n{VIRTUAL_LAYER}\n10\n{cx:.4}\n20\n{cy:.4}\n40\n{h:.4}\n1\n{name}\n72\n1\n73\n2\n11\n{cx:.4}\n21\n{cy:.4}\n");
    out
}

/// The settings, connection points and bridges of a symbol as DXF objects. A connection point is an `OEC_PIN` INSERT at its
/// position with ATTRIB fields ([`PIN_FIELDS`]); a bridge is a LINE on [`BRIDGE_LAYER`] between the connection points it
/// links.
fn logic_objects(d: &mut DxfDraw, u: &UserSymbol) {
    // A connection point is the circle the editor draws for it (render.rs: radius 0.6),
    // its fields stacked to its right, in the order of PIN_FIELDS.
    let pin_def = format!(
        "0\nCIRCLE\n8\n{LOGIC_LAYER}\n10\n0.0000\n20\n0.0000\n40\n0.6000\n{}",
        PIN_FIELDS.iter().enumerate().map(|(i, tag)| attdef(tag, PIN_FIELD_X, PIN_FIELD_Y - i as f32 * FIELD_STEP)).collect::<String>()
    );
    // The symbol's fields stacked below its marker, left aligned, in the order of SYMBOL_FIELDS. The block's
    // top edge lies BLOCK_GAP below the lowest object (DXF y is the editor's y mirrored), and its insertion
    // point is the centre of the block: its definition is drawn relative to that point.
    // bounds_of adds a 0.5 mm margin to the objects; the block is placed from the objects themselves.
    let bounds = crate::symbols::bounds_of(&u.prims, u.pins.iter().map(|pin| pin.pos)).expand(-0.5);
    let (left, top) = if bounds.is_valid() { (bounds.min.x, -bounds.max.y - BLOCK_GAP) } else { (0.0, 0.0) };
    let n = SYMBOL_FIELDS.len() as f32;
    let my = top - FIELD_HEIGHT - MARKER_MARGIN;
    let bottom = my - SYMBOL_FIELD_GAP - (n - 1.0) * FIELD_STEP;
    let width = SYMBOL_FIELDS.iter().map(|tag| tag.len()).max().unwrap_or(0) as f32 * FIELD_HEIGHT;
    let (cx, cy) = (left + width / 2.0, (top + bottom) / 2.0);
    let stack = |i: usize| (left, my - SYMBOL_FIELD_GAP - i as f32 * FIELD_STEP);
    let symbol_def = marker("SYMBOL", left - cx, my - cy)
        + &SYMBOL_FIELDS.iter().enumerate().map(|(i, tag)| { let (x, y) = stack(i); attdef(tag, x - cx, y - cy) }).collect::<String>();
    // A dynamic text (field) and an attribute block are logic blocks at their position, with their settings as ATTRIB fields.
    // Their fields are hidden, so each block shows a marker box at its insertion point, as the virtual blocks do.
    let text_def = centred_marker("TEXT") + &stacked_attdefs(&TEXT_FIELDS);
    let block_def = centred_marker("BLOCK") + &stacked_attdefs(&BLOCK_FIELDS);
    let image_def = centred_marker("IMAGE");
    for (name, def) in MARKER_BLOCKS.into_iter().zip([pin_def, symbol_def, text_def, block_def, image_def]) {
        if !d.defs.iter().any(|(n, _)| n == name) {
            d.defs.push((name.to_string(), def));
        }
    }
    let settings = [
        setting_text(&u.name), setting_text(&u.library), setting_text(&u.sort_key), setting_text(&u.letter), setting_text(&u.number),
        setting_text(&u.class), setting_text(&u.func), setting_text(&u.domain), setting_text(&u.show_tag), setting_text(&u.show_pin_labels),
        setting_text(&u.default_label), setting_text(&u.default_function_text), setting_text(&u.single_line), setting_text(&u.latching),
        setting_text(&u.directed_junction), setting_text(&u.category), setting_text(&u.function_kind),
        setting_text(&crate::model::symlib::SymbolProperties {
            default_values: u.default_values.clone(), auto_number: u.auto_number, plc_point: u.plc_point, plc_channel: u.plc_channel.clone(),
            plc_channels: u.plc_channels.clone(), based_on: u.based_on.clone(), ema_revision: u.ema_revision.clone(), source_data: u.source_data.clone(),
            inputs: u.inputs.clone(), bridges: u.bridges.clone(),
        }),
    ];
    let _ = write!(d.out, "0\nINSERT\n8\n{LOGIC_LAYER}\n2\nOEC_SYMBOL\n10\n{cx:.4}\n20\n{cy:.4}\n66\n1\n");
    for (i, (tag, value)) in SYMBOL_FIELDS.iter().zip(settings).enumerate() {
        let (x, y) = stack(i);
        d.out.push_str(&attribs(tag, &value, x, y));
    }
    let _ = write!(d.out, "0\nSEQEND\n8\n{LOGIC_LAYER}\n");
    let at = |q: P| (q.x, -q.y);
    for (i, pin) in u.pins.iter().enumerate() {
        let (x, y) = at(pin.pos);
        let side = u.pin_label_sides.get(&i).map_or(String::new(), setting_text);
        let direction = u.pin_directions.get(&i).map_or(String::new(), |v| v.to_string());
        let fluid = u.fluid_ports.get(&i).map_or(String::new(), setting_text);
        let values = [
            pin.label.clone(),
            side,
            direction,
            if pin.internal { "1" } else { "0" }.to_string(),
            fluid,
            pin.when.clone(),
            i.to_string(),
        ];
        let _ = write!(d.out, "0\nINSERT\n8\n{LOGIC_LAYER}\n2\nOEC_PIN\n10\n{x:.4}\n20\n{y:.4}\n66\n1\n");
        for (j, (tag, value)) in PIN_FIELDS.iter().zip(values).enumerate() {
            d.out.push_str(&attribs(tag, &value, x + PIN_FIELD_X, y + PIN_FIELD_Y - j as f32 * FIELD_STEP));
        }
        let _ = write!(d.out, "0\nSEQEND\n8\n{LOGIC_LAYER}\n");
    }
    // A bridge is a LINE on the bridge layer between the two connection points it links.
    for &(a, b) in &u.bridges {
        let (Some(pa), Some(pb)) = (u.pins.get(a), u.pins.get(b)) else { continue };
        let ((x1, y1), (x2, y2)) = (at(pa.pos), at(pb.pos));
        let _ = write!(d.out, "0\nLINE\n8\n{BRIDGE_LAYER}\n10\n{x1:.4}\n20\n{y1:.4}\n11\n{x2:.4}\n21\n{y2:.4}\n");
    }
}

/// Height, line step and offsets of the visible attribute fields of a connection point and of a symbol.
const FIELD_HEIGHT: f32 = 1.0;
/// Space between a virtual block's marker text and the border of its box.
const MARKER_MARGIN: f32 = 0.5;
/// Distance between the lowest object of a symbol and the top of its `OEC_SYMBOL` block.
const BLOCK_GAP: f32 = 10.0;
const FIELD_STEP: f32 = 3.5;
const PIN_FIELD_X: f32 = 1.5;
const PIN_FIELD_Y: f32 = 1.0;
const SYMBOL_FIELD_GAP: f32 = 4.0;

/// An ATTDEF of a block definition at `(x, y)` in block coordinates.
fn attdef(tag: &str, x: f32, y: f32) -> String {
    format!("0\nATTDEF\n8\n{LOGIC_LAYER}\n10\n{x:.4}\n20\n{y:.4}\n40\n{FIELD_HEIGHT:.4}\n1\n\n3\n{tag}\n2\n{tag}\n70\n1\n")
}

/// Most characters of a field in one ATTRIB: a text of a DXF drawing has at most 255.
const FIELD_CHUNK: usize = 200;

/// The ATTRIBs of a field of a block reference at `(x, y)`: a value longer than [`FIELD_CHUNK`] goes on in the fields
/// `TAG_1`, `TAG_2`, … (read by `dxf_geometry::field`).
fn attribs(tag: &str, value: &str, x: f32, y: f32) -> String {
    let mut out = String::new();
    for (i, chunk) in field_chunks(value).iter().enumerate() {
        let tag = if i == 0 { tag.to_string() } else { format!("{tag}_{i}") };
        let _ = write!(out, "0\nATTRIB\n8\n{LOGIC_LAYER}\n10\n{x:.4}\n20\n{y:.4}\n40\n{FIELD_HEIGHT:.4}\n1\n{chunk}\n2\n{tag}\n70\n1\n");
    }
    out
}

/// A value in the texts of its ATTRIBs, with the characters a DXF text cannot hold or gives another meaning as `\U+XXXX`
/// (UTF-16): all beyond ASCII, line breaks, `^`, a backslash that would begin such a code, blanks at the ends.
fn field_chunks(value: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        let line = out.last().map_or(0, String::len);
        let at_end = line == 0 || line + 16 > FIELD_CHUNK || chars.peek().is_none();
        let plain = match c {
            ' ' => !at_end,
            '\\' => !matches!(chars.peek(), Some('U' | 'M')),
            '^' => false,
            c => c.is_ascii_graphic(),
        };
        let unit = if plain { c.to_string() } else { c.encode_utf16(&mut [0; 2]).iter().map(|u| format!("\\U+{u:04X}")).collect() };
        if line + unit.len() > FIELD_CHUNK {
            out.push(String::new());
        }
        if let Some(last) = out.last_mut() {
            last.push_str(&unit);
        }
    }
    out
}

/// A setting as its DXF field: a text as it is, any other value as JSON.
pub fn setting_text<T: serde::Serialize>(v: &T) -> String {
    match serde_json::to_value(v) {
        Ok(serde_json::Value::String(s)) => s,
        Ok(v) => v.to_string(),
        Err(_) => String::new(),
    }
}

/// Pages as one DXF drawing, drawn with the host's analysis; `blocks`: the symbols as
/// block references with their fields as attributes, else exploded.
pub fn pages_dxf_with(prj: &Project, an: &Analysis, pages: &[usize], blocks: bool) -> String {
    let idx = &an.index;
    let mut layers: Vec<(String, u8)> = LAYERS.iter().map(|(n, c)| (n.to_string(), *c)).collect();
    let mut attrs = HashMap::new();
    let user_layers = user_layers(prj, &mut layers, &mut attrs);
    let dashed = dashed_layers(prj, &user_layers);
    let mut d = DxfDraw::new(user_layers, 0.0, blocks);
    d.dashed_layers = dashed;
    for &i in pages {
        let (w, h) = crate::frame::of_page(prj, i).size();
        d.h = h;
        draw_page(&mut d, prj, idx, an, i, &Opts::default());
        d.dx += w + 20.0;
    }
    d.finish(&layers, &attrs)
}

/// The page `page` as one DXF drawing in the coordinates of its reference drawing `id`
/// (millimetres, y up): its own elements without the plot frame and the title block,
/// on the layers of the project, the reference drawings with `with_reference`. The
/// other trade takes it into its drawing as an external reference at the origin.
pub fn page_dxf_in_reference(prj: &Project, an: &Analysis, page: usize, id: u64, with_reference: bool, blocks: bool) -> Result<String, String> {
    let r = prj.pages.get(page).and_then(|pg| pg.graphics().ref_drawings().iter().find(|r| r.id == id)).ok_or_else(|| openecraft_i18n::tr("No such reference drawing on the page").to_string())?;
    let back = Affine::of(r).inverse().ok_or_else(|| openecraft_i18n::tr("The reference drawing has no scale").to_string())?;
    let mut layers: Vec<(String, u8)> = LAYERS.iter().map(|(n, c)| (n.to_string(), *c)).collect();
    let mut attrs = HashMap::new();
    let user_layers = user_layers(prj, &mut layers, &mut attrs);
    let dashed = dashed_layers(prj, &user_layers);
    let mut d = DxfDraw::new(user_layers, 0.0, blocks);
    d.dashed_layers = dashed;
    d.place = Some(back);
    let opts = Opts { hide_frame: true, hide_ref_drawings: !with_reference, ..Default::default() };
    draw_page(&mut d, prj, &an.index, an, page, &opts);
    Ok(d.finish(&layers, &attrs))
}

#[cfg(test)]
mod tests;
