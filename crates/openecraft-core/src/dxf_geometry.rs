//! The geometry of an ASCII DXF drawing (R12 … 2018): its entities in drawing millimetres
//! with their layers, block references resolved, and its layer table. Read by the
//! reference drawings (`crate::ref_drawing`) and by the DXF import of `openecraft-dxf`.

use openecraft_i18n::{tr, tr_fmt};
use crate::dxf_header::{BRIDGE_LAYER, GRAPHIC_BLOCK, LOGIC_LAYER, MARKER_BLOCKS, VIRTUAL_LAYER};
use crate::geom::{p, P, GRID, R};
use crate::model::symlib::{SymbolProperties, UserPin, UserSymbol};
use crate::symbols::{Anchor, BlockAlign, BlockRow, Dash, FieldKind, LabelSide, PictureSource, PortKind, Prim, PropertyBlock};
use crate::symlib::{self, inputs::moved_fields, translate};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// The look an object of a CAD drawing has of its own: colour, line width (mm) and fill (SOLID).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub color: Option<[u8; 3]>,
    pub width: f32,
    pub fill: bool,
    pub dash: Dash,
}

/// Drawing elements in DXF coordinates (y up).
#[derive(Clone, Debug, PartialEq)]
pub enum Geo {
    /// A line, outline or circle with the look its entity gives it (symbols only; the page import ignores it).
    Styled(Box<Geo>, Look),
    Line(P, P, bool),
    /// Straight segments through the points, closed back to the first.
    Poly(Vec<P>, bool, bool),
    Circle(P, f32, bool),
    /// Centre, radius, start angle and sweep in degrees, counter-clockwise.
    Arc(P, f32, f32, f32, bool),
    /// Centre, end of the major axis from the centre and the ratio of the minor axis.
    Ellipse(P, P, f32, bool),
    /// `width`: the width factor of its letters.
    Text { pos: P, text: String, height: f32, angle: f32, align: Anchor, color: Option<[u8; 3]>, width: f32 },
}

impl Geo {
    /// The look of the element (none for an element without one).
    pub fn look(&self) -> Look {
        match self {
            Geo::Styled(_, look) => *look,
            _ => Look::default(),
        }
    }

    /// The element without its look.
    pub fn plain(self) -> Geo {
        match self {
            Geo::Styled(g, _) => g.plain(),
            g => g,
        }
    }
}

/// A layer of the drawing's layer table.
pub struct DxfLayer {
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub print: bool,
    pub color: Option<[u8; 3]>,
    /// Line weight in mm (370 in 1/100 mm); `None`: the default.
    pub weight: Option<f32>,
}

pub type Entity = Vec<(i32, String)>;

#[derive(Default)]
pub struct Drawing {
    pub entities: Vec<Entity>,
    pub blocks: HashMap<String, (P, Vec<Entity>)>,
    pub layers: Vec<DxfLayer>,
    /// The colour and line width of the layers as the CAD program shows them; none for black or white.
    pub looks: HashMap<String, Look>,
    /// The picture files of the IMAGEDEF objects by handle.
    pub picture_files: HashMap<String, String>,
    /// The line types of the table, by their names in capitals.
    pub line_types: HashMap<String, Dash>,
    /// Drawing units in mm ($INSUNITS), 1 if unknown.
    pub unit: f32,
}

pub fn pairs(text: &str) -> Result<Vec<(i32, String)>, String> {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() < 2 {
        return Err(tr("Not a DXF file").into());
    }
    let mut out = Vec::with_capacity(lines.len() / 2);
    for c in lines.chunks(2) {
        let Some(v) = c.get(1) else { break };
        let code = c[0].trim().parse::<i32>().map_err(|_| tr("Not a DXF file (binary DXF is not supported)").to_string())?;
        out.push((code, v.trim_end_matches('\r').to_string()));
    }
    Ok(out)
}

pub fn parse(text: &str) -> Result<Drawing, String> {
    let all = pairs(text.trim_start_matches('\u{feff}'))?;
    if !all.iter().any(|(c, v)| *c == 0 && v.trim() == "SECTION") {
        return Err(tr("Not a DXF file").into());
    }
    let mut d = Drawing { unit: 1.0, ..Default::default() };
    let mut section = String::new();
    let mut i = 0;
    // Entities of the current block (name, base point) or the ENTITIES section.
    let mut block: Option<(String, P, Vec<Entity>)> = None;
    while i < all.len() {
        let (code, value) = (&all[i].0, all[i].1.trim());
        if *code != 0 {
            i += 1;
            continue;
        }
        // An entity: up to the next code 0.
        let start = i;
        i += 1;
        while i < all.len() && all[i].0 != 0 {
            i += 1;
        }
        let ent: Entity = all[start..i].iter().map(|(c, v)| (*c, v.trim().to_string())).collect();
        match value {
            "SECTION" => {
                section = get(&ent, 2).unwrap_or_default().to_string();
                // The header variables follow the section name before the next code 0.
                if let Some(k) = ent.iter().position(|(c, v)| *c == 9 && v == "$INSUNITS") {
                    d.unit = match ent.get(k + 1).map(|x| x.1.as_str()) {
                        Some("1") => 25.4,
                        Some("2") => 304.8,
                        Some("5") => 10.0,
                        Some("6") => 1000.0,
                        _ => 1.0,
                    };
                }
            }
            "ENDSEC" => section.clear(),
            // Off (negative colour) or frozen layers are hidden, locked ones locked;
            // 290 = 0: not plotted.
            "LAYER" if section == "TABLES" => {
                let own = get(&ent, 420).map_or_else(|| vec![(62, (num(&ent, 62, 7.0).abs()).to_string())], |v| vec![(420, v.to_string())]);
                let color = colour_of(&own).filter(|c| *c != [255, 255, 255]);
                d.looks.insert(get(&ent, 2).unwrap_or_default().to_string(), Look { color, width: lineweight(&ent), ..Default::default() });
                d.layers.push(DxfLayer {
                name: get(&ent, 2).unwrap_or_default().to_string(),
                visible: num(&ent, 62, 7.0) >= 0.0 && num(&ent, 70, 0.0) as i32 & 1 == 0,
                locked: num(&ent, 70, 0.0) as i32 & 4 != 0,
                print: get(&ent, 290) != Some("0"),
                color: layer_color(&ent),
                weight: Some(num(&ent, 370, -3.0)).filter(|w| *w > 0.0).map(|w| w / 100.0),
                });
            }
            "LTYPE" if section == "TABLES" => {
                let pattern: Vec<f32> = ent.iter().filter(|(c, _)| *c == 49).filter_map(|(_, v)| number(v)).collect();
                let dash = if !pattern.iter().any(|v| *v < 0.0) { Dash::Solid } else if pattern.contains(&0.0) { Dash::DashDot } else { Dash::Dashed };
                d.line_types.insert(get(&ent, 2).unwrap_or_default().to_uppercase(), dash);
            }
            "BLOCK" if section == "BLOCKS" => block = Some((get(&ent, 2).unwrap_or_default().to_string(), point(&ent, 10), Vec::new())),
            "ENDBLK" => {
                if let Some((name, base, ents)) = block.take() {
                    d.blocks.insert(name, (base, ents));
                }
            }
            "IMAGEDEF" if section == "OBJECTS" => {
                if let (Some(handle), Some(file)) = (get(&ent, 5), get(&ent, 1)) {
                    d.picture_files.insert(handle.to_uppercase(), file.to_string());
                }
            }
            _ if section == "ENTITIES" => d.entities.push(ent),
            _ if section == "BLOCKS" => {
                if let Some(b) = block.as_mut() {
                    b.2.push(ent);
                }
            }
            _ => {}
        }
    }
    Ok(d)
}

pub fn get(e: &Entity, code: i32) -> Option<&str> {
    e.iter().find(|(c, _)| *c == code).map(|(_, v)| v.as_str())
}

/// The number of a value: `nan` and `inf`, which `str::parse` takes, are none, as text that is no number.
pub fn number(v: &str) -> Option<f32> {
    v.parse::<f32>().ok().filter(|n| n.is_finite())
}

pub fn num(e: &Entity, code: i32, default: f32) -> f32 {
    get(e, code).and_then(number).unwrap_or(default)
}

pub fn point(e: &Entity, code: i32) -> P {
    p(num(e, code, 0.0), num(e, code + 10, 0.0))
}

/// All values of a repeated coordinate pair (polyline vertices, spline points).
pub fn points(e: &Entity, code: i32) -> Vec<P> {
    let mut v = Vec::new();
    for (k, (c, x)) in e.iter().enumerate() {
        if *c == code {
            let y = e[k + 1..].iter().find(|(c2, _)| *c2 == code + 10).and_then(|(_, y)| number(y)).unwrap_or(0.0);
            v.push(p(number(x).unwrap_or(0.0), y));
        }
    }
    v
}

pub fn dashed(e: &Entity) -> bool {
    get(e, 6).is_some_and(|l| {
        let l = l.to_ascii_uppercase();
        l.contains("DASH") || l.contains("HIDDEN") || l.contains("CENTER") || l.contains("DOT")
    })
}

/// DXF text codes: `\P` line breaks, `%%c` diameter, `%%d` degree, `%%p` plus/minus,
/// `\U+00B0` characters; MTEXT formatting (`{\fArial;…}`, `\H2.5;`) is dropped.
pub fn clean_text(s: &str) -> String {
    clean_codes(s, false)
}

/// The text of a TEXT object of a symbol: the codes of [`clean_text`], but angle brackets are characters (a token such as
/// `<DEVICE TAG>`) and the blanks at its ends stay.
pub fn clean_entity_text(s: &str) -> String {
    clean_codes(s, true)
}

fn clean_codes(s: &str, entity: bool) -> String {
    let s = s.replace("%%c", "Ø").replace("%%C", "Ø").replace("%%d", "°").replace("%%D", "°").replace("%%p", "±").replace("%%P", "±");
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '{' | '}' if !entity => i += 1,
            '\\' if i + 1 < chars.len() => {
                let c = chars[i + 1];
                match c {
                    'P' | 'p' => {
                        out.push('\n');
                        i += 2;
                    }
                    'U' | 'u' if chars.get(i + 2) == Some(&'+') => {
                        let unit = |at: usize| {
                            let code = chars.get(at..at + 7).filter(|c| c[0] == '\\' && matches!(c[1], 'U' | 'u') && c[2] == '+')?;
                            u16::from_str_radix(&code[3..].iter().collect::<String>(), 16).ok()
                        };
                        let one = unit(i).and_then(|u| char::from_u32(u.into()));
                        // A character beyond U+FFFF is two codes, a surrogate pair.
                        let pair = || char::decode_utf16([unit(i)?, unit(i + 7)?]).next()?.ok();
                        if let Some(ch) = one {
                            out.push(ch);
                        } else if let Some(ch) = pair() {
                            out.push(ch);
                            i += 7;
                        }
                        i += 7;
                    }
                    '\\' | '{' | '}' => {
                        out.push(c);
                        i += 2;
                    }
                    // Formatting codes up to the next ';' (font, height, colour, …),
                    // single-letter switches (\L \l \O \o \K \k) without one.
                    'L' | 'l' | 'O' | 'o' | 'K' | 'k' => i += 2,
                    _ => {
                        while i < chars.len() && chars[i] != ';' {
                            i += 1;
                        }
                        i += 1;
                    }
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    if entity { out } else { out.trim().to_string() }
}

/// A position written with four decimals, read to the micrometre (the baseline of a text moves by its rounding).
fn round_mm(q: P) -> P {
    p((q.x * 1000.0).round() / 1000.0, (q.y * 1000.0).round() / 1000.0)
}

/// A boundary path of a HATCH: vertices with their bulges, a circle, or points along its edges.
enum HatchPath {
    Outline(Vec<(P, f32)>),
    Circle(P, f32),
    Ellipse(P, P, f32),
    Points(Vec<P>),
}

/// Reads the codes of a HATCH in their order; a code that is not asked for is passed over.
struct Codes<'a> {
    e: &'a Entity,
    at: usize,
}

impl Codes<'_> {
    fn take(&mut self, code: i32) -> Option<&str> {
        while self.at < self.e.len() {
            let (c, v) = &self.e[self.at];
            self.at += 1;
            if *c == code {
                return Some(v);
            }
        }
        None
    }

    fn f(&mut self, code: i32) -> Option<f32> {
        self.take(code)?.parse().ok().filter(|v: &f32| v.is_finite())
    }

    fn int(&mut self, code: i32) -> Option<i32> {
        self.take(code)?.parse().ok()
    }
}

/// The points of a curved edge of a HATCH in the direction of its boundary. `points` gives them counterclockwise from an
/// angle; a clockwise edge counts its angles clockwise.
fn edge_points(start: f32, sweep: f32, clockwise: bool, points: impl Fn(f32) -> Vec<P>) -> Vec<P> {
    if !clockwise {
        return points(start);
    }
    let mut pts = points(-start - sweep);
    pts.reverse();
    pts
}

/// The boundary paths of a HATCH: polyline paths (92 with bit 2) and edge paths of lines and arcs
/// (ellipses and splines leave the whole HATCH out).
fn hatch_paths(e: &Entity) -> Option<Vec<HatchPath>> {
    let mut c = Codes { e, at: 0 };
    let n = c.int(91)?;
    let mut out = Vec::new();
    for _ in 0..n {
        let kind = c.int(92)?;
        if kind & 2 != 0 {
            let bulged = c.int(72)? != 0;
            c.int(73)?;
            let k = c.int(93)?;
            let mut v = Vec::new();
            for _ in 0..k {
                let q = p(c.f(10)?, c.f(20)?);
                let b = if bulged { c.f(42)? } else { 0.0 };
                v.push((q, b));
            }
            out.push(HatchPath::Outline(v));
            continue;
        }
        let k = c.int(93)?;
        let mut pts: Vec<P> = Vec::new();
        for _ in 0..k {
            match c.int(72)? {
                1 => {
                    let (a, b) = (p(c.f(10)?, c.f(20)?), p(c.f(11)?, c.f(21)?));
                    pts.extend([a, b]);
                }
                2 => {
                    let (centre, r) = (p(c.f(10)?, c.f(20)?), c.f(40)?);
                    let (start, end) = (c.f(50)?, c.f(51)?);
                    let clockwise = c.int(73)? == 0;
                    let sweep = (end - start).rem_euclid(360.0);
                    if k == 1 && sweep == 0.0 {
                        out.push(HatchPath::Circle(centre, r));
                        pts.clear();
                        break;
                    }
                    let sweep = if sweep == 0.0 { 360.0 } else { sweep };
                    pts.extend(edge_points(start, sweep, clockwise, |from| arc_points(centre, r, from, from + sweep)));
                }
                3 => {
                    let (centre, major, ratio) = (p(c.f(10)?, c.f(20)?), p(c.f(11)?, c.f(21)?), c.f(40)?);
                    let (start, end) = (c.f(50)?, c.f(51)?);
                    let clockwise = c.int(73)? == 0;
                    let sweep = (end - start).rem_euclid(360.0);
                    let full = sweep == 0.0;
                    if k == 1 && full {
                        out.push(HatchPath::Ellipse(centre, major, ratio));
                        pts.clear();
                        break;
                    }
                    let sweep = if full { 360.0 } else { sweep };
                    pts.extend(edge_points(start, sweep, clockwise, |from| ellipse_points(centre, major, ratio, from.to_radians(), sweep.to_radians())));
                }
                _ => return None,
            }
        }
        if !pts.is_empty() {
            out.push(HatchPath::Points(pts));
        }
    }
    Some(out)
}

/// The boundaries of a solid HATCH as outlines, its curves as points; none for a pattern or a boundary with splines.
pub fn hatch_rings(e: &Entity) -> Option<Vec<Vec<P>>> {
    if get(e, 2) != Some("SOLID") {
        return None;
    }
    let ring = |path: HatchPath| {
        let mut pts = match path {
            HatchPath::Circle(c, r) => arc_points(c, r, 0.0, 360.0),
            HatchPath::Ellipse(c, m, ratio) => ellipse_points(c, m, ratio, 0.0, std::f32::consts::TAU),
            HatchPath::Points(pts) => pts,
            HatchPath::Outline(v) => bulge_points(&v),
        };
        pts.dedup_by(|a, b| a.dist(*b) < 1e-4);
        while pts.len() > 1 && pts[0].dist(pts[pts.len() - 1]) < 1e-4 {
            pts.pop();
        }
        pts
    };
    Some(hatch_paths(e)?.into_iter().map(ring).filter(|pts| pts.len() > 2).collect())
}

/// The elements of a HATCH's boundaries; false when it has a boundary of another kind.
fn hatch_geo(e: &Entity, dash: bool, geo: &mut Vec<Geo>) -> bool {
    let Some(paths) = hatch_paths(e) else { return false };
    for path in paths {
        match path {
            HatchPath::Circle(c, r) => geo.push(Geo::Circle(c, r, dash)),
            HatchPath::Ellipse(c, m, ratio) => geo.push(Geo::Ellipse(c, m, ratio, dash)),
            HatchPath::Points(pts) => polyline(geo, &pts, true, dash),
            HatchPath::Outline(v) => closed_outline(geo, &v, dash),
        }
    }
    true
}

/// Whether one closed element lies inside another: the boundaries of a HATCH with holes, which one filled shape for each
/// boundary would cover.
fn has_island(geo: &[Geo]) -> bool {
    let rings: Vec<(R, Vec<P>)> = geo
        .iter()
        .map(|g| {
            let pts = match g {
                Geo::Poly(pts, ..) => pts.clone(),
                Geo::Circle(c, r, _) => arc_points(*c, *r, 0.0, 360.0),
                Geo::Ellipse(c, m, ratio, _) => ellipse_points(*c, *m, *ratio, 0.0, std::f32::consts::TAU),
                _ => Vec::new(),
            };
            let mut bounds = R::nothing();
            pts.iter().for_each(|q| bounds.extend(*q));
            (bounds, pts)
        })
        .collect();
    rings.iter().enumerate().any(|(i, (outer, ring))| {
        rings.iter().enumerate().any(|(j, (inner, pts))| {
            i != j && !pts.is_empty() && outer.contains_rect(inner) && pts.iter().all(|q| crate::model::region::contains(ring, *q))
        })
    })
}

/// The line width of an entity (370, in 1/100 mm); none when ByLayer or ByBlock.
fn lineweight(e: &Entity) -> f32 {
    let v = num(e, 370, -3.0);
    if v >= 0.0 { v / 100.0 } else { 0.0 }
}

/// The colour an object holds of its own (true colour, group 420, or colour index, 62); none when it is by layer.
fn colour_of(e: &Entity) -> Option<[u8; 3]> {
    let v = num(e, 420, -1.0);
    if v >= 0.0 {
        let v = v as u32;
        return Some([(v >> 16) as u8, (v >> 8) as u8, v as u8]);
    }
    // A colour index of the CAD program (62): 0 by block, 256 by layer and 7 (black or white) are the layer's colour.
    match num(e, 62, 0.0) as u8 {
        index @ (1..=6 | 8..=255) if num(e, 62, 0.0) < 256.0 => Some(crate::graphics::aci_rgb(index)),
        _ => None,
    }
}

/// The colour of a layer: its true colour (420), else the colours of the AutoCAD colour
/// index 1 to 6, 8 and 9 and the greys 250 to 254; 7 (black or white on the screen),
/// white (255 or a true colour of white, invisible on the page) and the other indices
/// keep the default colour.
pub fn layer_color(e: &Entity) -> Option<[u8; 3]> {
    if let Some(rgb) = get(e, 420).and_then(|v| v.trim().parse::<u32>().ok()) {
        let rgb = [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
        return (rgb != [255, 255, 255]).then_some(rgb);
    }
    match (num(e, 62, 7.0) as i32).abs() {
        1 => Some([255, 0, 0]),
        2 => Some([255, 255, 0]),
        3 => Some([0, 255, 0]),
        4 => Some([0, 255, 255]),
        5 => Some([0, 0, 255]),
        6 => Some([255, 0, 255]),
        8 => Some([128, 128, 128]),
        9 => Some([192, 192, 192]),
        n @ 250..=254 => {
            let g = [51, 80, 105, 130, 190][(n - 250) as usize];
            Some([g, g, g])
        }
        _ => None,
    }
}

/// Polyline through points.
pub fn polyline(out: &mut Vec<Geo>, pts: &[P], closed: bool, dash: bool) {
    if pts.len() >= 2 {
        out.push(Geo::Poly(pts.to_vec(), closed && pts.len() > 2, dash));
    }
}

/// Vertices of a lightweight polyline with the bulge of the segment after each.
pub fn bulged(e: &Entity) -> Vec<(P, f32)> {
    let mut v: Vec<(P, f32)> = Vec::new();
    for (c, x) in e {
        let x = number(x).unwrap_or(0.0);
        if *c == 10 {
            v.push((p(x, 0.0), 0.0));
            continue;
        }
        match (c, v.last_mut()) {
            (20, Some(last)) => last.0.y = x,
            (42, Some(last)) => last.1 = x,
            _ => {}
        }
    }
    v
}

/// A polyline `width` wide through vertices with the bulges of their segments (the tangent of a
/// quarter of the arc's angle, counter-clockwise when positive): the straight runs as
/// polylines, the bulged segments as arcs. A donut (two half circles, closed, with a
/// width; a filled dot such as a junction) is its outer circle.
fn bulge_polyline_wide(out: &mut Vec<Geo>, v: &[(P, f32)], closed: bool, width: f32, dash: bool) {
    if let ([(a, ba), (b, bb)], true, true) = (v, closed, width > 0.0) {
        if (ba.abs() - 1.0).abs() < 1e-3 && (bb.abs() - 1.0).abs() < 1e-3 && ba.signum() == bb.signum() {
            out.push(Geo::Circle((*a + *b) * 0.5, a.dist(*b) / 2.0 + width / 2.0, dash));
            return;
        }
    }
    let pts: Vec<P> = v.iter().map(|x| x.0).collect();
    if v.iter().all(|x| x.1 == 0.0) {
        polyline(out, &pts, closed, dash);
        return;
    }
    let segments = if closed { v.len() } else { v.len().saturating_sub(1) };
    let mut run: Vec<P> = Vec::new();
    for i in 0..segments {
        let ((a, bulge), b) = (v[i], pts[(i + 1) % v.len()]);
        if bulge == 0.0 {
            if run.is_empty() {
                run.push(a);
            }
            run.push(b);
            continue;
        }
        polyline(out, &std::mem::take(&mut run), false, dash);
        out.extend(bulge_arc(a, b, bulge, dash));
    }
    polyline(out, &run, false, dash);
}

/// A closed outline through vertices with the bulges of their segments in one piece: a circle (two half circles) or a polygon.
fn closed_outline(out: &mut Vec<Geo>, v: &[(P, f32)], dash: bool) {
    match v {
        [(a, ba), (b, bb)] if (ba.abs() - 1.0).abs() < 1e-3 && (ba - bb).abs() < 1e-3 => out.push(Geo::Circle((*a + *b) * 0.5, a.dist(*b) / 2.0, dash)),
        _ => polyline(out, &bulge_points(v), true, dash),
    }
}

/// The points of a closed outline through vertices with the bulges of their segments, its arcs as points.
fn bulge_points(v: &[(P, f32)]) -> Vec<P> {
    let mut pts = Vec::new();
    for (i, &(a, bulge)) in v.iter().enumerate() {
        let b = v[(i + 1) % v.len()].0;
        pts.push(a);
        if bulge == 0.0 {
            continue;
        }
        if let Some(Geo::Arc(c, r, start, sweep, _)) = bulge_arc(a, b, bulge, false) {
            let mut arc = arc_points(c, r, start, start + sweep);
            if bulge < 0.0 {
                arc.reverse();
            }
            // The ends of the arc are the vertices.
            pts.extend_from_slice(&arc[1..arc.len() - 1]);
        }
    }
    pts
}

/// The arc from `a` to `b` of a bulge.
pub fn bulge_arc(a: P, b: P, bulge: f32, dash: bool) -> Option<Geo> {
    let chord = a.dist(b);
    if chord < 1e-6 {
        return None;
    }
    let angle = 4.0 * bulge.atan();
    let r = chord / (2.0 * (angle / 2.0).sin().abs());
    // The centre lies left of a → b at this distance from the middle of the chord
    // (right of it for arcs beyond a half circle and for clockwise ones).
    let off = chord / 2.0 / (angle / 2.0).tan();
    let c = p((a.x + b.x) / 2.0 - (b.y - a.y) / chord * off, (a.y + b.y) / 2.0 + (b.x - a.x) / chord * off);
    // Clockwise arcs run counter-clockwise from their end.
    let from = if bulge > 0.0 { a } else { b };
    Some(Geo::Arc(c, r, (from.y - c.y).atan2(from.x - c.x).to_degrees(), angle.abs().to_degrees(), dash))
}

pub fn arc_points(c: P, r: f32, a0: f32, a1: f32) -> Vec<P> {
    let mut sweep = a1 - a0;
    while sweep <= 0.0 {
        sweep += 360.0;
    }
    let n = ((sweep / 5.0).ceil() as usize).max(2);
    (0..=n).map(|k| (a0 + sweep * k as f32 / n as f32).to_radians()).map(|a| p(c.x + r * a.cos(), c.y + r * a.sin())).collect()
}

/// Points of an ellipse (centre, end of the major axis, ratio) from the parameter `t0`
/// over `sweep` (radians), every 5°.
pub fn ellipse_points(c: P, m: P, ratio: f32, t0: f32, sweep: f32) -> Vec<P> {
    let minor = p(-m.y * ratio, m.x * ratio);
    let n = ((sweep.to_degrees() / 5.0).ceil() as usize).max(4);
    (0..=n)
        .map(|i| t0 + sweep * i as f32 / n as f32)
        .map(|t| p(c.x + m.x * t.cos() + minor.x * t.sin(), c.y + m.y * t.cos() + minor.y * t.sin()))
        .collect()
}

/// Points along a spline: the curve of its control points, knots and weights (16 per
/// knot span), else its fit points or its control points.
pub fn spline_points(e: &Entity) -> (Vec<P>, bool) {
    let ctrl = points(e, 10);
    let values = |code: i32| e.iter().filter(|(c, _)| *c == code).filter_map(|(_, v)| number(v)).collect::<Vec<_>>();
    let (knots, weights) = (values(40), values(41));
    let degree = num(e, 71, 3.0) as usize;
    // CAD programs write splines of up to degree 25; the work grows with its square.
    if (1..=25).contains(&degree) && ctrl.len() > degree && knots.len() == ctrl.len() + degree + 1 {
        let w = if weights.len() == ctrl.len() { weights } else { vec![1.0; ctrl.len()] };
        let (t0, t1) = (knots[degree], knots[ctrl.len()]);
        if t1 > t0 {
            let n = (ctrl.len() - degree) * 16;
            return ((0..=n).map(|i| de_boor(&ctrl, &w, &knots, degree, t0 + (t1 - t0) * i as f32 / n as f32)).collect(), true);
        }
    }
    let fit = points(e, 11);
    (if fit.len() >= 2 { fit } else { ctrl }, false)
}

/// Point of a rational B-spline of `degree` at `t` (de Boor, in homogeneous
/// coordinates).
pub fn de_boor(ctrl: &[P], w: &[f32], knots: &[f32], degree: usize, t: f32) -> P {
    let mut k = degree;
    while k + 1 < ctrl.len() && t >= knots[k + 1] {
        k += 1;
    }
    let mut d: Vec<[f32; 3]> = (k - degree..=k).map(|i| [ctrl[i].x * w[i], ctrl[i].y * w[i], w[i]]).collect();
    for r in 1..=degree {
        for j in (r..=degree).rev() {
            let i = j + k - degree;
            let den = knots[i + degree + 1 - r] - knots[i];
            let a = if den > 0.0 { (t - knots[i]) / den } else { 0.0 };
            let v = [0, 1, 2].map(|c| d[j - 1][c] * (1.0 - a) + d[j][c] * a);
            d[j] = v;
        }
    }
    let [x, y, h] = d[degree];
    if h.abs() > 1e-9 { p(x / h, y / h) } else { p(x, y) }
}

/// Transformation of a block reference: a linear map (scale, mirror, rotate), then a
/// move. Kept as a matrix: a mirrored block turns the blocks inside it the other way.
#[derive(Clone, Copy)]
pub struct Tf {
    /// Columns: images of the x and y axes.
    pub x: P,
    pub y: P,
    pub at: P,
}

impl Tf {
    pub const ID: Tf = Tf { x: P { x: 1.0, y: 0.0 }, y: P { x: 0.0, y: 1.0 }, at: P { x: 0.0, y: 0.0 } };

    /// Scale by `sx`, `sy`, turn by `deg` counter-clockwise, move to `at`.
    pub fn new(sx: f32, sy: f32, deg: f32, at: P) -> Tf {
        let (sin, cos) = deg.to_radians().sin_cos();
        Tf { x: p(cos * sx, sin * sx), y: p(-sin * sy, cos * sy), at }
    }

    /// The linear part only.
    pub fn map(&self, v: P) -> P {
        p(self.x.x * v.x + self.y.x * v.y, self.x.y * v.x + self.y.y * v.y)
    }

    pub fn apply(&self, q: P) -> P {
        self.at + self.map(q)
    }

    /// The scale of a transformation that keeps the shape of circles (turned,
    /// mirrored, equally scaled in x and y); `None` for others.
    pub fn uniform(&self) -> Option<f32> {
        let (sx, sy) = (self.x.x.hypot(self.x.y), self.y.x.hypot(self.y.y));
        let dot = self.x.x * self.y.x + self.x.y * self.y.y;
        ((sx - sy).abs() <= 1e-4 * sx.max(sy) && dot.abs() <= 1e-4 * sx * sy).then_some(sx)
    }

    pub fn mirrors(&self) -> bool {
        self.x.x * self.y.y - self.x.y * self.y.x < 0.0
    }

    /// An element transformed: circles, arcs and ellipses stay such where the
    /// transformation keeps their shape, else they become polylines along them.
    pub fn geo(&self, g: Geo) -> Geo {
        let k = self.uniform();
        match g {
            Geo::Line(a, b, dash) => Geo::Line(self.apply(a), self.apply(b), dash),
            Geo::Poly(pts, closed, dash) => Geo::Poly(pts.into_iter().map(|q| self.apply(q)).collect(), closed, dash),
            Geo::Circle(c, r, dash) => match k {
                Some(k) => Geo::Circle(self.apply(c), r * k, dash),
                None => {
                    let mut pts = arc_points(c, r, 0.0, 360.0);
                    pts.pop();
                    self.geo(Geo::Poly(pts, true, dash))
                }
            },
            Geo::Arc(c, r, start, sweep, dash) => match k {
                Some(k) => {
                    // Mirrored, the arc runs from its end.
                    let from = (if self.mirrors() { start + sweep } else { start }).to_radians();
                    let v = self.map(p(from.cos(), from.sin()));
                    Geo::Arc(self.apply(c), r * k, v.y.atan2(v.x).to_degrees(), sweep, dash)
                }
                None => self.geo(Geo::Poly(arc_points(c, r, start, start + sweep), false, dash)),
            },
            Geo::Ellipse(c, m, ratio, dash) => match k {
                Some(_) => Geo::Ellipse(self.apply(c), self.map(m), ratio, dash),
                None => {
                    let mut pts = ellipse_points(c, m, ratio, 0.0, std::f32::consts::TAU);
                    pts.pop();
                    self.geo(Geo::Poly(pts, true, dash))
                }
            },
            Geo::Text { pos, text, height, angle, align, color, width } => {
                let (angle, height) = self.text(angle, height);
                Geo::Text { pos: self.apply(pos), text, height, angle, align, color, width }
            }
            Geo::Styled(g, look) => Geo::Styled(Box::new(self.geo(*g)), look),
        }
    }

    pub fn then(&self, outer: &Tf) -> Tf {
        // Points go through self first, then outer.
        Tf { x: outer.map(self.x), y: outer.map(self.y), at: outer.apply(self.at) }
    }

    /// A text with the base line at `deg` and height `h`: its angle and height after
    /// the transformation.
    pub fn text(&self, deg: f32, h: f32) -> (f32, f32) {
        let (sin, cos) = deg.to_radians().sin_cos();
        let (along, up) = (self.map(p(cos, sin)), self.map(p(-sin, cos)));
        // The height counts across the new base line.
        let len = along.x.hypot(along.y).max(1e-9);
        let across = (along.x * up.y - along.y * up.x).abs() / len;
        (along.y.atan2(along.x).to_degrees(), h * across)
    }
}

/// The most objects of the drawing of a symbol, those of its blocks counted at every reference, and the most bytes of one.
pub const MAX_OBJECTS: usize = 50_000;
pub(crate) const MAX_SYMBOL_BYTES: usize = 20 << 20;

/// The keys of the two ends of a line.
type Ends = [(i64, i64); 2];

/// What reading an object costs of the work allowed for the drawing of a symbol, besides its size.
const OBJECT_WORK: usize = 20;

/// The elements of `ents` with their layers and their look ([`Geo::Styled`]); those on layer 0 take
/// `layer0`, the layer of the block reference around them (0 at the top). A closed polyline with arcs is one outline.
pub fn entities_looked(d: &Drawing, ents: &[Entity], tf: Tf, depth: usize, layer0: &str, out: &mut Vec<(String, Geo)>, skipped: &mut BTreeSet<String>) {
    let mut work = usize::MAX;
    entities_within(d, ents, tf, depth, layer0, out, skipped, &mut work, Reading::Whole);
}

/// [`entities_looked`] in millimetres; `None` for more than [`MAX_OBJECTS`], those of blocks counted at every reference.
pub fn entities_limited(d: &Drawing, ents: &[Entity], skipped: &mut BTreeSet<String>) -> Option<Vec<(String, Geo)>> {
    let (mut out, mut work) = (Vec::new(), MAX_OBJECTS * OBJECT_WORK * 2);
    entities_within(d, ents, Tf::new(d.unit, d.unit, 0.0, p(0.0, 0.0)), 0, "0", &mut out, skipped, &mut work, Reading::Whole);
    (work > 0).then_some(out)
}

/// [`entities_looked`] without the look, a closed polyline with arcs as its lines and arcs.
pub fn entities(d: &Drawing, ents: &[Entity], tf: Tf, depth: usize, layer0: &str, out: &mut Vec<(String, Geo)>, skipped: &mut BTreeSet<String>) {
    let (from, mut work) = (out.len(), usize::MAX);
    entities_within(d, ents, tf, depth, layer0, out, skipped, &mut work, Reading::Parts);
    let plain: Vec<(String, Geo)> = out.drain(from..).map(|(layer, g)| (layer, g.plain())).collect();
    out.extend(plain);
}

/// How [`entities_within`] gives the objects of a drawing.
#[derive(Clone, Copy, PartialEq)]
enum Reading {
    /// A closed polyline with arcs as its lines and arcs.
    Parts,
    /// A closed polyline with arcs as one outline.
    Whole,
    /// [`Reading::Whole`] for a symbol, which has no layers: the objects take the colour and line width of theirs.
    Symbol,
}

/// The line type of an object, by its name or, for a name nobody else uses, by its pattern in the table of the drawing.
fn line_type(d: &Drawing, e: &Entity) -> Dash {
    let name = get(e, 6).unwrap_or_default();
    let known = Dash::of_dxf(name);
    if known.is_solid() { d.line_types.get(&name.to_uppercase()).copied().unwrap_or_default() } else { known }
}

/// The colour and line width of an object. Those by layer are none, except for a symbol: there the layer gives them,
/// unless it is one of our own drawings (`OEC_`), whose colours are not those of the graphics.
fn look_of(d: &Drawing, e: &Entity, layer: &str, reading: Reading) -> (Option<[u8; 3]>, f32) {
    let (mut color, mut width) = (colour_of(e), lineweight(e));
    let of_layer = d.looks.get(layer).filter(|_| reading == Reading::Symbol && !layer.starts_with("OEC_"));
    if let Some(look) = of_layer {
        if get(e, 420).is_none() && matches!(num(e, 62, 256.0) as i32, 0 | 256) {
            color = look.color;
        }
        if matches!(num(e, 370, -1.0) as i32, -1 | -2) {
            width = look.width;
        }
    }
    (color, width)
}

/// [`entities_looked`] that stops when `work` is used up (0): every object read takes from it, by its size too, whether
/// it draws anything or not. `reading`: what becomes of outlines and layers.
#[allow(clippy::too_many_arguments)]
fn entities_within(d: &Drawing, ents: &[Entity], tf: Tf, depth: usize, layer0: &str, out: &mut Vec<(String, Geo)>, skipped: &mut BTreeSet<String>, work: &mut usize, reading: Reading) {
    let whole = reading != Reading::Parts;
    let size = |e: &Entity| e.iter().map(|(_, v)| v.len() + 8).sum::<usize>() / 16;
    let mut k = 0;
    while k < ents.len() {
        *work = work.saturating_sub(OBJECT_WORK + layer0.len() / 16 + size(&ents[k]));
        if *work == 0 {
            return;
        }
        let e = &ents[k];
        let kind = e[0].1.as_str();
        let layer = match get(e, 8).unwrap_or("0") {
            "0" => layer0,
            own => own,
        };
        let dash = dashed(e);
        let (color, width) = look_of(d, e, layer, reading);
        let mut geo = Vec::new();
        match kind {
            "LINE" => geo.push(Geo::Line(point(e, 10), point(e, 11), dash)),
            "LWPOLYLINE" => {
                // Its width: constant (43) or that of the first vertex (40, as DWG files give it).
                let width = num(e, 43, 0.0).max(num(e, 40, 0.0));
                let (v, closed) = (bulged(e), num(e, 70, 0.0) as i32 & 1 == 1);
                if whole && closed && width <= 0.0 {
                    closed_outline(&mut geo, &v, dash);
                } else {
                    bulge_polyline_wide(&mut geo, &v, closed, width, dash);
                }
            }
            "POLYLINE" => {
                let closed = num(e, 70, 0.0) as i32 & 1 == 1;
                let mut pts = Vec::new();
                while k + 1 < ents.len() && ents[k + 1][0].1 == "VERTEX" {
                    k += 1;
                    *work = work.saturating_sub(1 + size(&ents[k]));
                    pts.push((point(&ents[k], 10), num(&ents[k], 42, 0.0)));
                }
                if k + 1 < ents.len() && ents[k + 1][0].1 == "SEQEND" {
                    k += 1;
                }
                let width = num(e, 40, 0.0);
                if whole && closed && width <= 0.0 {
                    closed_outline(&mut geo, &pts, dash);
                } else {
                    bulge_polyline_wide(&mut geo, &pts, closed, width, dash);
                }
            }
            "CIRCLE" => geo.push(Geo::Circle(point(e, 10), num(e, 40, 0.0), dash)),
            "ARC" => {
                let (a0, a1) = (num(e, 50, 0.0), num(e, 51, 360.0));
                let sweep = (a1 - a0).rem_euclid(360.0);
                geo.push(Geo::Arc(point(e, 10), num(e, 40, 0.0), a0, if sweep == 0.0 { 360.0 } else { sweep }, dash));
            }
            "ELLIPSE" => {
                let (c, m) = (point(e, 10), point(e, 11));
                let ratio = num(e, 40, 1.0);
                let (t0, t1) = (num(e, 41, 0.0), num(e, 42, std::f32::consts::TAU));
                let mut sweep = t1 - t0;
                if sweep <= 0.0 {
                    sweep += std::f32::consts::TAU;
                }
                if sweep >= std::f32::consts::TAU - 1e-4 {
                    geo.push(Geo::Ellipse(c, m, ratio, dash));
                } else {
                    polyline(&mut geo, &ellipse_points(c, m, ratio, t0, sweep), false, dash);
                }
            }
            "SPLINE" => {
                let (pts, curve) = spline_points(e);
                polyline(&mut geo, &pts, !curve && num(e, 70, 0.0) as i32 & 1 == 1, dash);
            }
            "SOLID" | "TRACE" | "3DFACE" => {
                // A triangle is written with its last corner twice.
                let mut pts = vec![point(e, 10), point(e, 11), point(e, 13), point(e, 12)];
                if pts[2] == pts[3] {
                    pts.pop();
                }
                polyline(&mut geo, &pts, true, dash);
            }
            // Invisible attributes are data, not drawing.
            "ATTRIB" if num(e, 70, 0.0) as i32 & 1 != 0 => {}
            "TEXT" | "ATTRIB" => {
                let h = num(e, 40, 2.5);
                // Attributes keep their vertical alignment in 74 (73 is their field length).
                let aligned = num(e, 72, 0.0) != 0.0 || num(e, if kind == "TEXT" { 73 } else { 74 }, 0.0) != 0.0;
                let base = if aligned && get(e, 11).is_some() { point(e, 11) } else { point(e, 10) };
                let text = clean_entity_text(get(e, 1).unwrap_or(""));
                if !text.is_empty() {
                    let align = match num(e, 72, 0.0) as i32 {
                        1 | 4 => Anchor::Center,
                        2 => Anchor::Right,
                        _ => Anchor::Left,
                    };
                    geo.push(Geo::Text { pos: p(base.x, base.y + h / 2.0), text, height: h, angle: num(e, 50, 0.0), align, color, width: crate::model::width_factor(num(e, 41, 1.0)) });
                }
            }
            "MTEXT" => {
                let h = num(e, 40, 2.5);
                let raw: String = e.iter().filter(|(c, _)| *c == 3).map(|(_, v)| v.as_str()).chain(get(e, 1)).collect();
                let text = clean_text(&raw);
                if !text.is_empty() {
                    // 41 is the width of its frame, not a width factor.
                    // Attachment 1-3: top, 4-6: middle, 7-9: bottom (of the first line here).
                    let at = point(e, 10);
                    let y = match num(e, 71, 1.0) as i32 {
                        4..=6 => at.y,
                        7..=9 => at.y + h / 2.0 + (text.lines().count().max(1) - 1) as f32 * h * 1.4,
                        _ => at.y - h / 2.0,
                    };
                    geo.push(Geo::Text { pos: p(at.x, y), text, height: h, angle: num(e, 50, 0.0), align: Anchor::Left, color, width: 1.0 });
                }
            }
            // The settings of the drawing of a symbol are data too, with the marker they show.
            "INSERT" if get(e, 2).is_some_and(|name| MARKER_BLOCKS.contains(&name)) => {
                while k + 1 < ents.len() && ents[k + 1][0].1 == "ATTRIB" {
                    k += 1;
                }
            }
            "INSERT" | "DIMENSION" => {
                let name = get(e, 2).unwrap_or_default();
                if let (Some((base, block)), true) = (d.blocks.get(name), depth < 8) {
                    let (sx, sy, rot) = if kind == "INSERT" { (num(e, 41, 1.0), num(e, 42, 1.0), num(e, 50, 0.0)) } else { (1.0, 1.0, 0.0) };
                    let at = if kind == "INSERT" { point(e, 10) } else { p(0.0, 0.0) };
                    let local = Tf::new(sx, sy, rot, at);
                    // The block's base point lies at the insertion point.
                    let shift = Tf { at: p(-base.x, -base.y), ..Tf::ID };
                    let inner = shift.then(&local).then(&tf);
                    entities_within(d, block, inner, depth + 1, layer, out, skipped, work, reading);
                }
            }
            "VERTEX" | "SEQEND" | "ATTDEF" | "POINT" | "VIEWPORT" => {}
            "HATCH" => {
                if !hatch_geo(e, dash, &mut geo) {
                    skipped.insert(kind.to_string());
                }
            }
            other => {
                skipped.insert(other.to_string());
            }
        }
        // A hatch with a pattern or with holes is its boundaries only.
        let look = Look { color, width, fill: kind == "SOLID" || (kind == "HATCH" && get(e, 2) == Some("SOLID") && !has_island(&geo)), dash: line_type(d, e) };
        for g in geo {
            let g = if matches!(g, Geo::Text { .. }) { g } else { Geo::Styled(Box::new(g), look) };
            out.push((layer.to_string(), tf.geo(g)));
        }
        k += 1;
    }
}

/// The elements of a drawing with their layer, its layers and what is not read.
pub type Decoded = (Vec<(String, Geo)>, Vec<DxfLayer>, Vec<String>);

/// The drawing of a reference (`crate::ref_drawing`): its elements in drawing millimetres (y
/// up) with their layers, block references resolved, its layer table and the entity
/// types it leaves out.
pub fn geometry(text: &str) -> Result<Decoded, String> {
    let d = parse(text)?;
    let (mut geo, mut skipped) = (Vec::new(), BTreeSet::new());
    let unit = Tf::new(d.unit, d.unit, 0.0, p(0.0, 0.0));
    entities(&d, &d.entities, unit, 0, "0", &mut geo, &mut skipped);
    Ok((geo, d.layers, skipped.into_iter().collect()))
}

/// Ends of lines this near to each other meet, mm.
const MEET: f32 = 0.01;

/// The largest closed outline of a drawing as its corners (mm, y up), arcs as points: a closed polyline, a circle or
/// lines and arcs that meet at their ends.
pub fn largest_outline(text: &str) -> Result<Vec<P>, String> {
    let (mut rings, mut open): (Vec<Vec<P>>, Vec<Vec<P>>) = Default::default();
    for (_, g) in geometry(text)?.0 {
        match g.plain() {
            Geo::Line(a, b, _) => open.push(vec![a, b]),
            Geo::Poly(pts, true, _) => rings.push(pts),
            Geo::Poly(pts, false, _) => open.push(pts),
            Geo::Circle(c, r, _) => rings.push(arc_points(c, r, 0.0, 360.0)),
            Geo::Arc(c, r, from, sweep, _) => open.push(arc_points(c, r, from, from + sweep)),
            Geo::Ellipse(c, m, ratio, _) => rings.push(ellipse_points(c, m, ratio, 0.0, std::f32::consts::TAU)),
            Geo::Styled(..) | Geo::Text { .. } => {}
        }
    }
    rings.extend(joined(&open));
    let area = |r: &[P]| (0..r.len()).map(|i| (r[i] - r[0], r[(i + 1) % r.len()] - r[0])).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f32>().abs() / 2.0;
    rings.into_iter().filter(|r| area(r) > MEET).max_by(|a, b| area(a).total_cmp(&area(b))).ok_or_else(|| tr("The drawing has no closed outline").to_string())
}

/// The outlines that open lines form where their ends meet: every field between them, and what is around all of them.
fn joined(lines: &[Vec<P>]) -> Vec<Vec<P>> {
    // The points where ends meet, found by the cell of a grid they lie in.
    let mut nodes: Vec<P> = Vec::new();
    let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut node = |q: P| {
        let (x, y) = ((q.x / MEET).floor() as i64, (q.y / MEET).floor() as i64);
        let near = (x - 1..=x + 1).flat_map(|x| (y - 1..=y + 1).map(move |y| (x, y))).filter_map(|c| cells.get(&c)).flatten().copied().find(|n| nodes[*n].dist(q) < MEET);
        near.unwrap_or_else(|| {
            nodes.push(q);
            cells.entry((x, y)).or_default().push(nodes.len() - 1);
            nodes.len() - 1
        })
    };
    // Every line there (an even number) and back (the odd one after it).
    let (mut ways, mut ends): (Vec<Vec<P>>, Vec<[usize; 2]>) = Default::default();
    for l in lines.iter().filter(|l| l.len() > 1) {
        let (a, b) = (node(l[0]), node(l[l.len() - 1]));
        if a != b || l.len() > 2 {
            ways.extend([l.clone(), l.iter().rev().copied().collect()]);
            ends.extend([[a, b], [b, a]]);
        }
    }
    let mut out: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    for (w, [from, _]) in ends.iter().enumerate() {
        out[*from].push(w);
    }
    // A line with a loose end is part of no outline.
    let mut loose: Vec<usize> = (0..out.len()).collect();
    while let Some(n) = loose.pop() {
        if let [w] = out[n][..] {
            out[n].clear();
            out[ends[w][1]].retain(|v| *v != (w ^ 1));
            loose.push(ends[w][1]);
        }
    }
    // Along each way and at its end into the next one to the right.
    let mut rings = Vec::new();
    let mut used = vec![false; ways.len()];
    for start in out.iter().flatten().copied() {
        let (mut run, mut at): (Vec<usize>, usize) = (Vec::new(), start);
        while !used[at] {
            used[at] = true;
            run.push(at);
            let came = &ways[at];
            let along = came[came.len() - 1] - came[came.len() - 2];
            let turn = |w: &usize| {
                let go = ways[*w][1] - ways[*w][0];
                let angle = (along.x * go.y - along.y * go.x).atan2(along.x * go.x + along.y * go.y);
                // Straight back, along a line drawn twice, is the last choice.
                if angle < 1e-3 - std::f32::consts::PI { -angle } else { angle }
            };
            let Some(next) = out[ends[at][1]].iter().copied().filter(|w| *w != (at ^ 1)).min_by(|a, b| turn(a).total_cmp(&turn(b))) else { break };
            if let Some(k) = run.iter().position(|w| *w == next) {
                rings.push(run[k..].iter().flat_map(|w| &ways[*w][..ways[*w].len() - 1]).copied().collect());
                break;
            }
            at = next;
        }
    }
    rings
}

/// A drawing element as a primitive of a symbol: `local` maps drawing millimetres to the
/// symbol, `scale` sizes the circles and texts; curves become polylines.
pub fn symbol_prim(g: Geo, local: impl Fn(P) -> P, scale: f32) -> Prim {
    match g {
        Geo::Styled(g, look) => match symbol_prim(*g, local, scale) {
            Prim::Line { a, b, .. } => Prim::Line { a, b, dashed: look.dash, color: look.color, width: look.width },
            Prim::Poly { pts, closed, .. } => Prim::Poly { pts, closed, fill: look.fill, color: look.color, width: look.width, dashed: look.dash, paint: fill_alone(look) },
            Prim::Circle { c, r, .. } => Prim::Circle { c, r, fill: look.fill, color: look.color, width: look.width, dashed: look.dash, paint: fill_alone(look) },
            prim => prim,
        },
        Geo::Line(a, b, dashed) => Prim::Line { a: local(a), b: local(b), dashed: dashed.into(), color: None, width: 0.0 },
        Geo::Poly(pts, closed, dashed) => Prim::Poly { pts: pts.into_iter().map(local).collect(), closed, fill: false, color: None, width: 0.0, dashed: dashed.into(), paint: Default::default() },
        Geo::Circle(c, r, dashed) => Prim::Circle { c: local(c), r: r * scale, fill: false, color: None, width: 0.0, dashed: dashed.into(), paint: Default::default() },
        Geo::Arc(c, r, start, sweep, dashed) => Prim::Poly { pts: arc_points(c, r, start, start + sweep).into_iter().map(local).collect(), closed: false, fill: false, color: None, width: 0.0, dashed: dashed.into(), paint: Default::default() },
        Geo::Ellipse(c, m, ratio, dashed) => Prim::Poly { pts: ellipse_points(c, m, ratio, 0.0, std::f32::consts::TAU).into_iter().map(local).collect(), closed: true, fill: false, color: None, width: 0.0, dashed: dashed.into(), paint: Default::default() },
        Geo::Text { pos, text, height, angle, align, color, width } => Prim::Text { pos: local(pos), text, size: (height * scale).max(1.0), anchor: align, angle: Some((angle * 1000.0).round() / 1000.0).filter(|a| *a != 0.0), color, width_factor: width },
    }
}

/// An element of the drawing of a symbol: a text stands on the baseline it has there, at its height.
fn own_prim(g: Geo) -> Prim {
    let page = |q: P| p(q.x, -q.y);
    let base = match &g {
        // `entities` gives the point half a height above the baseline.
        Geo::Text { pos, height, .. } => Some((p(pos.x, pos.y - height / 2.0), *height)),
        _ => None,
    };
    let mut prim = symbol_prim(g, page, 1.0);
    if let (Prim::Text { pos, size, angle, .. }, Some((base, height))) = (&mut prim, base) {
        *size = height.max(0.1);
        let down = p(0.0, *size * crate::draw::baseline(crate::model::VAnchor::Middle));
        *pos = round_mm(page(base) - down.turned(angle.unwrap_or_default()));
    }
    prim
}

/// A symbol read from a DXF drawing: its graphics, connection points and bridges, and the
/// settings of the connection points by their index.
#[derive(Default)]
pub struct SymbolParts {
    pub prims: Vec<Prim>,
    pub pins: Vec<UserPin>,
    pub bridges: Vec<(usize, usize)>,
    pub pin_directions: BTreeMap<usize, u8>,
    pub pin_label_sides: BTreeMap<usize, LabelSide>,
    pub fluid_ports: BTreeMap<usize, PortKind>,
    /// The ATTRIB fields of the `OEC_SYMBOL` block: the symbol settings by tag.
    pub settings: HashMap<String, String>,
    /// How many objects of the drawing are not read (types such as `HATCH`, `SPLINE` …).
    pub skipped: usize,
    /// Where the connection points are now, by their index when the symbol was exported.
    pub(crate) places: HashMap<usize, usize>,
}

/// The ATTRIB fields that follow the INSERT at `k`; `k` moves past them.
fn attribs_after(d: &Drawing, k: &mut usize) -> HashMap<String, String> {
    attribs_of(&d.entities, k)
}

/// The ATTRIB fields of `entities` from `k` on; `k` moves past them.
pub fn attribs_of(entities: &[Entity], k: &mut usize) -> HashMap<String, String> {
    let mut out = HashMap::new();
    while *k < entities.len() && get(&entities[*k], 0) == Some("ATTRIB") {
        let a = &entities[*k];
        if let (Some(tag), Some(value)) = (get(a, 2), get(a, 1)) {
            out.insert(tag.to_string(), value.to_string());
        }
        *k += 1;
    }
    out
}

/// The value of the field `tag`, with the fields `TAG_1`, `TAG_2`, … it goes on in (`dxf::symbol_dxf` writes them).
pub fn field(attribs: &HashMap<String, String>, tag: &str) -> String {
    let mut text = attribs.get(tag).cloned().unwrap_or_default();
    for i in 1.. {
        let Some(more) = attribs.get(&format!("{tag}_{i}")) else { break };
        text.push_str(more);
    }
    decoded(&text)
}

/// A text with its codes `\U+XXXX` (UTF-16) read; nothing else has a meaning in a field.
pub fn decoded(text: &str) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("\\U+") {
        units.extend(rest[..i].encode_utf16());
        rest = &rest[i + 3..];
        match rest.get(..4).and_then(|hex| u16::from_str_radix(hex, 16).ok()) {
            Some(unit) => {
                units.push(unit);
                rest = &rest[4..];
            }
            None => units.extend("\\U+".encode_utf16()),
        }
    }
    units.extend(rest.encode_utf16());
    String::from_utf16_lossy(&units)
}

/// A setting read from its DXF field: JSON, or else a text as it is.
fn read_setting<T: serde::de::DeserializeOwned>(s: &str) -> Option<T> {
    serde_json::from_str(s).ok().or_else(|| serde_json::from_value(serde_json::Value::String(s.to_string())).ok())
}

/// [`read_setting`] of a value with measures: none when one is not finite, which a project file cannot hold (JSON reads
/// `1e300` as infinite and writes it as `null`).
pub(crate) fn read_measures<T: serde::Serialize + serde::de::DeserializeOwned>(s: &str) -> Option<T> {
    let value: T = read_setting(s)?;
    serde_json::from_str(&serde_json::to_string(&value).ok()?).ok()
}

impl SymbolParts {
    /// Graphics alone, as a picture gives them.
    pub fn of(prims: Vec<Prim>) -> SymbolParts {
        SymbolParts { prims, ..Default::default() }
    }

    /// Width and height of the graphics and connection points in mm (0 without any).
    pub fn size(&self) -> P {
        let r = extent(&self.prims, &self.pins);
        if r.is_valid() { r.max - r.min } else { P::default() }
    }

    /// Whether the drawing may take another size: not one with connection points, which stand on their grid.
    pub fn scalable(&self) -> bool {
        self.pins.is_empty()
    }

    /// Scales the graphics and connection points about the origin by `k`.
    pub fn scale(&mut self, k: f32) {
        self.prims.iter_mut().for_each(|prim| symlib::scale(prim, k));
        for pin in &mut self.pins {
            pin.pos = pin.pos * k;
        }
    }

    /// Takes the connection points `objs`: their index when the symbol was exported (`usize::MAX`: new), place and fields.
    pub(crate) fn take_pins(&mut self, mut objs: Vec<(usize, P, HashMap<String, String>)>) {
        objs.sort_by_key(|(i, _, _)| *i);
        for (i, (index, at, attribs)) in objs.iter().enumerate() {
            if *index != usize::MAX {
                self.places.entry(*index).or_insert(i);
            }
            let text = |tag: &str| field(attribs, tag);
            self.pins.push(UserPin { pos: *at, label: text("DESIGNATION"), internal: text("INTERNAL") == "1", when: text("WHEN") });
            if let Ok(v) = text("CONTACT_DIRECTION").parse() {
                self.pin_directions.insert(i, v);
            }
            if let Some(v) = read_setting(&text("DESIGNATION_SIDE")) {
                self.pin_label_sides.insert(i, v);
            }
            if let Some(v) = read_setting(&text("FLUID_PORT")) {
                self.fluid_ports.insert(i, v);
            }
        }
    }

    /// The fields that show connection points follow them.
    pub(crate) fn follow_pins(&mut self) {
        // Connection points taken out in the CAD program: the fields that show the others follow them.
        if self.places.iter().any(|(old, new)| old != new) {
            self.prims = self.prims.iter().filter_map(|prim| moved_fields(prim, &|i| self.places.get(&i).copied())).collect();
        }
    }

    fn properties(&self) -> Option<SymbolProperties> {
        read_setting(&field(&self.settings, "PROPERTIES"))
    }

    /// Puts the parts into the symbol `u`: graphics, connection points, bridges and the settings.
    pub fn apply_to(self, u: &mut UserSymbol) {
        let text = |tag: &str| self.settings.contains_key(tag).then(|| field(&self.settings, tag));
        if let Some(v) = text("NAME") { u.name = v; }
        if let Some(v) = text("LIBRARY") { u.library = v; }
        if let Some(v) = text("SORT_KEY") { u.sort_key = v; }
        if let Some(v) = text("LETTER") { u.letter = v; }
        if let Some(v) = text("NUMBER") { u.number = v; }
        if let Some(v) = text("CLASS") { u.class = v; }
        if let Some(v) = text("DEFAULT_LABEL") { u.default_label = v; }
        if let Some(v) = text("DEFAULT_FUNCTION_TEXT") { u.default_function_text = v; }
        if let Some(v) = text("FUNC").and_then(|s| read_setting(&s)) { u.func = v; }
        if let Some(v) = text("DOMAIN").and_then(|s| read_setting(&s)) { u.domain = v; }
        if let Some(v) = text("SHOW_TAG").and_then(|s| read_setting(&s)) { u.show_tag = v; }
        if let Some(v) = text("SHOW_PIN_LABELS").and_then(|s| read_setting(&s)) { u.show_pin_labels = v; }
        if let Some(v) = text("SINGLE_LINE").and_then(|s| read_setting(&s)) { u.single_line = v; }
        if let Some(v) = text("LATCHING").and_then(|s| read_setting(&s)) { u.latching = v; }
        if let Some(v) = text("DIRECTED_JUNCTION").and_then(|s| read_setting(&s)) { u.directed_junction = v; }
        if let Some(v) = text("CATEGORY").and_then(|s| read_setting(&s)) { u.category = v; }
        if let Some(v) = text("FUNCTION_KIND").and_then(|s| read_setting(&s)) { u.function_kind = v; }
        if let Some(v) = self.properties() {
            let at = |old: usize| self.places.get(&old).copied();
            u.default_values = v.default_values;
            u.auto_number = v.auto_number;
            u.plc_point = v.plc_point;
            u.plc_channel = v.plc_channel;
            u.plc_channels = v.plc_channels;
            for channel in &mut u.plc_channels {
                channel.pins = channel.pins.iter().filter_map(|&i| at(i)).collect();
                channel.signal_pin = channel.signal_pin.and_then(at);
            }
            u.based_on = v.based_on;
            u.ema_revision = v.ema_revision;
            u.source_data = v.source_data;
            u.inputs = v.inputs;
        }
        u.prims = self.prims;
        u.pins = self.pins;
        u.bridges = self.bridges;
        u.pin_directions = self.pin_directions;
        u.pin_label_sides = self.pin_label_sides;
        u.fluid_ports = self.fluid_ports;
    }

    /// Adds the graphics, connection points and bridges to the symbol `u`, at least 5 mm right of its content and on the
    /// grid of the connection points, with the inputs their conditions read; the settings of `u` stay. A connection point
    /// whose designation `u` has already gets the next free number, as when it is pasted.
    pub fn append_to(self, u: &mut UserSymbol) {
        let (open, new) = (extent(&u.prims, &u.pins), extent(&self.prims, &self.pins));
        let dx = if open.is_valid() && new.is_valid() { ((open.max.x + 5.0 - new.min.x) / GRID).ceil() * GRID } else { 0.0 };
        let shift = p(dx, 0.0);
        let base = u.pins.len();
        for input in self.properties().unwrap_or_default().inputs {
            if u.inputs.iter().all(|i| i.name != input.name) {
                u.inputs.push(input);
            }
        }
        u.prims.extend(self.prims.iter().filter_map(|prim| moved_fields(prim, &|i| Some(i + base))).map(|mut prim| {
            translate(&mut prim, shift);
            prim
        }));
        // Connection points of different conditions share a designation: they do in the copy too.
        let mut renamed: HashMap<String, String> = HashMap::new();
        let mut last = u.pins.iter().chain(&self.pins).filter_map(|pin| pin.label.parse::<u32>().ok()).max().unwrap_or(0);
        for mut pin in self.pins {
            pin.pos = pin.pos + shift;
            if let Some(label) = renamed.get(&pin.label) {
                pin.label = label.clone();
            } else if !pin.label.is_empty() && u.pins[..base].iter().any(|x| x.label == pin.label) {
                last = last.saturating_add(1);
                let label = last.to_string();
                renamed.insert(std::mem::replace(&mut pin.label, label.clone()), label);
            }
            u.pins.push(pin);
        }
        u.bridges.extend(self.bridges.into_iter().map(|(a, b)| (a + base, b + base)));
        u.pin_directions.extend(self.pin_directions.into_iter().map(|(i, v)| (i + base, v)));
        u.pin_label_sides.extend(self.pin_label_sides.into_iter().map(|(i, v)| (i + base, v)));
        u.fluid_ports.extend(self.fluid_ports.into_iter().map(|(i, v)| (i + base, v)));
    }
}

/// The exact extent of graphics and connection points (`bounds_of` adds a margin).
pub(crate) fn extent(prims: &[Prim], pins: &[UserPin]) -> R {
    let mut out = R::nothing();
    for bounds in prims.iter().map(crate::symbols::prim_bounds).filter(R::is_valid) {
        out.union(bounds);
    }
    for pin in pins {
        out.extend(pin.pos);
    }
    out
}

/// Whether every measure of a graphic is a number a project file can hold: scales of blocks multiply, and moves add.
fn is_finite(prim: &Prim) -> bool {
    let ok = |q: &P| q.x.is_finite() && q.y.is_finite();
    match prim {
        Prim::Line { a, b, .. } => ok(a) && ok(b),
        Prim::Poly { pts, .. } | Prim::Path { pts, .. } => pts.iter().all(ok),
        Prim::Circle { c, r, .. } => ok(c) && r.is_finite(),
        Prim::Text { pos, size, angle, .. } | Prim::Field { pos, size, angle, .. } => ok(pos) && size.is_finite() && angle.is_none_or(f32::is_finite),
        Prim::PropertyBlock(block) => ok(&block.pos),
        Prim::Image { corners, .. } | Prim::PartPicture { corners, .. } => corners.iter().all(ok),
        Prim::When { draw, .. } => is_finite(draw),
    }
}

/// Whether the corners of two closed outlines are the same, whatever corner they begin at and way round they run.
pub fn same_ring(a: &[P], b: &[P]) -> bool {
    let near = |p: P, q: P| p.dist(q) < 0.01;
    let n = a.len();
    n == b.len()
        && (0..n).filter(|&k| near(a[0], b[k])).any(|k| {
            (0..n).all(|i| near(a[i], b[(k + i) % n])) || (0..n).all(|i| near(a[i], b[(k + n - i) % n]))
        })
}

/// Whether two graphics have the same closed outline, whatever corner it begins at and way round it runs.
fn same_outline(a: &Prim, b: &Prim) -> bool {
    let near = |p: P, q: P| p.dist(q) < 0.01;
    match (a, b) {
        (Prim::Circle { c, r, .. }, Prim::Circle { c: d, r: s, .. }) => near(*c, *d) && (r - s).abs() < 0.01,
        (Prim::Poly { pts: a, closed: true, .. }, Prim::Poly { pts: b, closed: true, .. }) => same_ring(a, b),
        _ => false,
    }
}

/// The paint of an object of a drawing: a fill (SOLID, HATCH) has no outline of its own.
fn fill_alone(look: Look) -> crate::symbols::Paint {
    crate::symbols::Paint { fill_color: None, no_stroke: look.fill }
}

/// The outline of a shape: colour, width and dashes.
fn outline_look(prim: &Prim) -> Option<(Option<[u8; 3]>, f32, Dash)> {
    match prim {
        Prim::Poly { color, width, dashed, .. } | Prim::Circle { color, width, dashed, .. } => Some((*color, *width, *dashed)),
        _ => None,
    }
}

/// A CAD drawing holds a filled shape as a hatch and its outline, a symbol as one graphic. An outline goes into the fill
/// that directly precedes it or that is drawn over it later; the fill keeps its place in the order and its colour. A
/// fill in the normal line colour with an outline of another one stays apart: a graphic cannot name that colour.
fn merge_fills(prims: &mut Vec<Prim>) {
    let shape = |i: usize| match &prims[i] {
        Prim::Circle { c, r, fill, paint, .. } if *fill == paint.no_stroke => Some((c.x - r, *fill)),
        Prim::Poly { pts, closed: true, fill, paint, .. } if *fill == paint.no_stroke => Some((pts.iter().map(|q| q.x).reduce(f32::min)?, *fill)),
        _ => None,
    };
    let colours = |fill: usize, outline: usize| {
        let of = |i: usize| outline_look(&prims[i]).and_then(|(color, ..)| color);
        of(fill).is_some() || of(outline).is_none()
    };
    let same = |fill: usize, outline: usize| colours(fill, outline) && same_outline(&prims[fill], &prims[outline]);
    let mut merged: BTreeMap<usize, usize> = (1..prims.len())
        .filter(|&i| matches!((shape(i - 1), shape(i)), (Some((_, true)), Some((_, false)))) && same(i - 1, i))
        .map(|i| (i, i - 1))
        .collect();
    let done: BTreeSet<usize> = merged.iter().flat_map(|(a, b)| [*a, *b]).collect();
    merged.extend(outlines_of_fills(prims.len(), |i| shape(i).filter(|_| !done.contains(&i)), same));
    for (&outline, &fill) in &merged {
        let Some((pen, line, dashes)) = outline_look(&prims[outline]) else { continue };
        if let Prim::Poly { color, width, dashed, paint, .. } | Prim::Circle { color, width, dashed, paint, .. } = &mut prims[fill] {
            let own = color.filter(|_| *color != pen);
            (*color, *width, *dashed) = (pen, line, dashes);
            *paint = crate::symbols::Paint { fill_color: own, no_stroke: false };
        }
    }
    let mut i = 0;
    prims.retain(|_| {
        i += 1;
        !merged.contains_key(&(i - 1))
    });
}

/// The outlines among `n` graphics that a fill of the same boundary is drawn over, each with that fill. `outline`: the
/// left edge of a closed graphic and whether it is filled; `same`: whether two graphics have the same boundary.
pub fn outlines_of_fills(n: usize, outline: impl Fn(usize) -> Option<(f32, bool)>, same: impl Fn(usize, usize) -> bool) -> BTreeMap<usize, usize> {
    let closed: Vec<(usize, f32, bool)> = (0..n).filter_map(|i| outline(i).map(|(x, fill)| (i, x, fill))).collect();
    // By their left edge, so that a fill is compared with the outlines beside it only.
    let mut outlines: Vec<(f32, usize)> = closed.iter().filter(|c| !c.2).map(|c| (c.1, c.0)).collect();
    outlines.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged = BTreeMap::new();
    for &(fill, x, _) in closed.iter().filter(|c| c.2) {
        let from = outlines.partition_point(|o| o.0 < x - 0.02);
        let mut beside = outlines[from..].iter().take_while(|o| o.0 <= x + 0.02).map(|o| o.1);
        if let Some(outline) = beside.find(|o| *o < fill && !merged.contains_key(o) && same(fill, *o)) {
            merged.insert(outline, fill);
        }
    }
    merged
}

/// The graphics of a symbol in the order of the drawing, and what is read of it on the way.
struct Graphics<'a> {
    d: &'a Drawing,
    prims: Vec<Prim>,
    /// Plain objects not read yet: a polyline and its vertices are read together.
    plain: Vec<Entity>,
    /// The IMAGE objects among `prims` with their files: the IMAGES field of the symbol has the pictures.
    placed: Vec<(usize, String)>,
    skipped: usize,
    work: usize,
}

impl Graphics<'_> {
    /// Reads the plain objects collected.
    fn read_plain(&mut self) {
        let ents = std::mem::take(&mut self.plain);
        let (mut geo, mut types) = (Vec::new(), BTreeSet::new());
        let unit = Tf::new(self.d.unit, self.d.unit, 0.0, p(0.0, 0.0));
        entities_within(self.d, &ents, unit, 0, "0", &mut geo, &mut types, &mut self.work, Reading::Symbol);
        self.skipped += ents.iter().filter(|e| get(e, 0).is_some_and(|t| types.contains(t))).count();
        for prim in geo.into_iter().map(|(_, g)| own_prim(g)) {
            if is_finite(&prim) {
                self.prims.push(prim);
            } else {
                self.skipped += 1;
            }
        }
    }

    /// An IMAGE object: its place here, its picture follows from the symbol's fields.
    fn push_image(&mut self, e: &Entity) {
        let Some(file) = get(e, 340).and_then(|h| self.d.picture_files.get(&h.to_uppercase())) else {
            self.skipped += 1;
            return;
        };
        let (at, u, v, size) = (point(e, 10), point(e, 11), point(e, 12), point(e, 13));
        let (right, up) = (u * size.x, v * size.y);
        let corners = [at + up, at + right + up, at + right, at].map(|q| round_mm(p(q.x, -q.y) * self.d.unit));
        let before = self.skipped;
        self.push(Some(Prim::Image { name: String::new(), data: Default::default(), corners }));
        if self.skipped == before {
            self.placed.push((self.prims.len() - 1, file_name(&decoded(file))));
        }
    }

    fn push(&mut self, prim: Option<Prim>) {
        match prim.filter(is_finite) {
            Some(prim) => {
                self.read_plain();
                self.prims.push(prim);
            }
            None => self.skipped += 1,
        }
    }
}

/// The model space of a DXF drawing as a symbol: millimetres, y down as on a page. The blocks of the drawings of symbols
/// (`dxf::symbol_dxf`) give the settings, connection points, dynamic texts, pictures and the graphics no plain object
/// holds, the lines of [`BRIDGE_LAYER`] the bridges; other objects of their layers are the drawing of these. Such a
/// drawing keeps its coordinates, any other has the least corner of its graphics at the origin.
pub fn symbol_parts(text: &str) -> Result<SymbolParts, String> {
    symbol_parts_beside(text, |_| None)
}

/// [`symbol_parts`] with the PNG and JPEG pictures the drawing only names: `beside` gives the content of the file of a
/// name (without its folder) next to the drawing.
pub fn symbol_parts_beside(text: &str, beside: impl Fn(&str) -> Option<Vec<u8>>) -> Result<SymbolParts, String> {
    let too_many = || tr_fmt!("The drawing has more than {} objects", MAX_OBJECTS);
    if text.len() > MAX_SYMBOL_BYTES {
        return Err(tr_fmt!("The drawing has more than {} MB", MAX_SYMBOL_BYTES >> 20));
    }
    let d = parse(text)?;
    if d.entities.len() + d.blocks.values().map(|(_, b)| b.len()).sum::<usize>() > MAX_OBJECTS {
        return Err(too_many());
    }
    for e in d.entities.iter().chain(d.blocks.values().flat_map(|(_, b)| b.iter())) {
        let name = get(e, 2).unwrap_or_default();
        if get(e, 0) == Some("INSERT") && !d.blocks.contains_key(name) {
            return Err(tr_fmt!("The drawing refers to the block {}, which it does not define", name));
        }
    }
    let mut graphics = Graphics { d: &d, prims: Vec::new(), plain: Vec::new(), placed: Vec::new(), skipped: 0, work: MAX_OBJECTS * OBJECT_WORK * 2 };
    let mut pin_objs: Vec<(usize, P, HashMap<String, String>)> = Vec::new();
    let mut lines: Vec<Entity> = Vec::new();
    let mut settings = HashMap::new();
    let mut symbols = 0;
    let mut k = 0;
    while k < d.entities.len() {
        let e = &d.entities[k];
        k += 1;
        let (kind, layer) = (get(e, 0).unwrap_or_default(), get(e, 8).unwrap_or("0"));
        let name = if kind == "INSERT" { get(e, 2).unwrap_or_default() } else { "" };
        let at = p(num(e, 10, 0.0), -num(e, 20, 0.0)) * d.unit;
        let at = if at.x.is_finite() && at.y.is_finite() { at } else { P::default() };
        match name {
            "OEC_SYMBOL" => {
                symbols += 1;
                settings = attribs_after(&d, &mut k);
            }
            "OEC_PIN" => {
                let attribs = attribs_after(&d, &mut k);
                // A connection point added in the CAD program has no index: it comes after the others.
                pin_objs.push((field(&attribs, "INDEX").parse().unwrap_or(usize::MAX), at, attribs));
            }
            "OEC_TEXT" => graphics.push(text_field(at, &attribs_after(&d, &mut k))),
            "OEC_BLOCK" => graphics.push(property_block(at, &attribs_after(&d, &mut k))),
            "OEC_IMAGE" => graphics.push(picture(&attribs_after(&d, &mut k))),
            // Drawings of symbols before their graphics were plain objects.
            name if name.starts_with(GRAPHIC_BLOCK) => {
                let attribs = attribs_after(&d, &mut k);
                // One turned or scaled in the CAD program is read as it is drawn.
                let moved_only = num(e, 41, 1.0) == 1.0 && num(e, 42, 1.0) == 1.0 && num(e, 50, 0.0) == 0.0;
                match read_measures::<Prim>(&field(&attribs, "PRIM")).filter(|_| moved_only) {
                    Some(mut prim) => {
                        translate(&mut prim, at);
                        graphics.push(Some(prim));
                    }
                    None => graphics.plain.push(e.clone()),
                }
            }
            _ if layer == BRIDGE_LAYER && kind == "LINE" => lines.push(e.clone()),
            _ if layer == LOGIC_LAYER || layer == VIRTUAL_LAYER => {}
            _ if kind == "IMAGE" => graphics.push_image(e),
            _ => graphics.plain.push(e.clone()),
        }
    }
    if symbols > 1 {
        return Err(tr("The drawing has more than one symbol (block OEC_SYMBOL)").to_string());
    }
    let mut out = SymbolParts { settings, ..Default::default() };
    out.take_pins(pin_objs);
    // A bridge LINE whose ends both lie on connection points is a bridge; any other line is a graphic. Of several points
    // in one place (each with its condition) the bridges of the exported symbol say which ones it links.
    let mut points: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, pin) in out.pins.iter().enumerate() {
        points.entry(pin.pos.key()).or_default().push(i);
    }
    let mut exported: HashMap<Ends, Vec<(usize, usize)>> = HashMap::new();
    for (a, b) in out.properties().unwrap_or_default().bridges.into_iter().rev() {
        if let (Some(&a), Some(&b)) = (out.places.get(&a), out.places.get(&b)) {
            exported.entry([out.pins[a].pos.key(), out.pins[b].pos.key()]).or_default().push((a, b));
        }
    }
    for line in lines {
        let end = |code: i32| (p(num(&line, code, 0.0), -num(&line, code + 10, 0.0)) * d.unit).key();
        let ends = [end(10), end(11)];
        let link = exported.get_mut(&ends).and_then(Vec::pop).or_else(|| {
            let (&a, others) = (points.get(&ends[0])?.first()?, points.get(&ends[1])?);
            Some((a, *others.iter().find(|b| **b != a)?))
        });
        match link {
            Some(link) => out.bridges.push(link),
            None => graphics.plain.push(line),
        }
    }
    graphics.read_plain();
    if graphics.work == 0 {
        return Err(too_many());
    }
    out.skipped = graphics.skipped;
    // The file beside the drawing is what the CAD program shows, also when it was replaced by another picture of its name.
    // Without it the picture the symbol holds is taken.
    let pictures: Vec<(String, String, String, Option<PictureSource>)> = read_setting(&field(&out.settings, "IMAGES")).unwrap_or_default();
    for (i, file) in graphics.placed.into_iter().rev() {
        let Prim::Image { corners, .. } = graphics.prims[i] else { continue };
        let held = pictures.iter().find(|(f, ..)| f.eq_ignore_ascii_case(&file));
        let placed = beside(&file)
            .filter(|b| crate::graphics::image_pixels(b).is_some_and(|[w, h]| w > 0 && h > 0))
            .map(|b| crate::model::document::Document::new(&file, &b).data);
        let (name, data) = match (held, placed) {
            (Some((_, name, data, _)), placed) if placed.as_ref().is_none_or(|p| **p == *data) => (name.clone(), data.clone().into()),
            (_, Some(placed)) => (file, placed),
            _ => {
                graphics.prims.remove(i);
                out.skipped += 1;
                continue;
            }
        };
        graphics.prims[i] = match held.and_then(|(.., source)| *source) {
            Some(source) => Prim::PartPicture { source, name, data, corners },
            None => Prim::Image { name, data, corners },
        };
    }
    out.prims = graphics.prims.into_iter().map(token_prim).collect();
    // The graphics of the GRAPHICS field go back to their positions in the list they were written from.
    let mut kept: Vec<(usize, serde_json::Value)> = read_setting(&field(&out.settings, "GRAPHICS")).unwrap_or_default();
    kept.sort_by_key(|(i, _)| *i);
    for (i, value) in kept {
        match read_measures::<Prim>(&value.to_string()) {
            Some(prim) => out.prims.insert(i.min(out.prims.len()), prim),
            None => out.skipped += 1,
        }
    }
    // After the graphics above: their positions count the outlines too.
    merge_fills(&mut out.prims);
    out.follow_pins();
    let least = extent(&out.prims, &out.pins);
    if symbols == 0 && out.pins.is_empty() && least.is_valid() {
        for prim in &mut out.prims {
            translate(prim, -least.min);
        }
    }
    Ok(out)
}

/// A user symbol `name` of the DXF drawing `text`, at most `width` mm wide and `height` mm high in its proportions, with
/// the connection points `pins` after those it has; its key is new among `symbols`.
pub fn drawing_symbol(symbols: &[UserSymbol], name: &str, text: &str, width: f32, height: Option<f32>, pins: Vec<UserPin>) -> Result<UserSymbol, String> {
    if !(width > 0.0 && height.is_none_or(|h| h > 0.0)) {
        return Err(tr("Width and height must be greater than 0").into());
    }
    let mut parts = symbol_parts(text)?;
    let size = parts.size();
    let k = [(width, size.x), (height.unwrap_or(f32::INFINITY), size.y)].into_iter().filter(|(_, s)| *s > 1e-3).map(|(to, s)| to / s).fold(f32::INFINITY, f32::min);
    parts.scale(if k.is_finite() { k } else { 1.0 });
    let mut u = UserSymbol::default();
    parts.apply_to(&mut u);
    u.name = name.trim().to_string();
    u.key = symlib::new_key(symbols, &u.name);
    u.pins.extend(pins);
    Ok(u)
}

/// A dynamic text from the fields of its block `OEC_TEXT`.
fn text_field(pos: P, attribs: &HashMap<String, String>) -> Option<Prim> {
    let text = |tag: &str| field(attribs, tag);
    Some(Prim::Field { kind: read_setting(&text("KIND"))?, pos, size: number(&text("SIZE"))?, anchor: read_setting(&text("ANCHOR"))?, angle: number(&text("ANGLE")) })
}

/// An attribute block from the fields of its block `OEC_BLOCK`.
fn property_block(pos: P, attribs: &HashMap<String, String>) -> Option<Prim> {
    let text = |tag: &str| field(attribs, tag);
    Some(Prim::PropertyBlock(PropertyBlock {
        rows: read_setting::<Vec<BlockRow>>(&text("ROWS"))?,
        pos,
        step: read_measures(&text("STEP"))?,
        size: number(&text("SIZE"))?,
        anchor: read_setting(&text("ANCHOR"))?,
        angle: number(&text("ANGLE"))?,
        align: read_setting::<BlockAlign>(&text("ALIGN"))?,
        color: read_setting::<Option<[u8; 3]>>(&text("COLOR")).flatten(),
    }))
}

/// The text of a dynamic field as written in a TEXT object: its token, read back by [`token_prim`].
pub(crate) fn field_token(kind: &FieldKind) -> String {
    match kind {
        FieldKind::Label => "<LABEL>".into(),
        FieldKind::Tag => "<DEVICE TAG>".into(),
        FieldKind::TagName => "<DEVICE NAME ONLY>".into(),
        FieldKind::FunctionText => "<FUNCTION TEXT>".into(),
        FieldKind::Pin(n) => format!("<CONNECTION POINT {n}>"),
        FieldKind::Product(n) => format!("<PRODUCT DESIGNATION LEVELS {n}>"),
    }
}

/// The text of a row of an attribute block as a TEXT object: the token of a property or field, the text itself.
pub(crate) fn row_token(row: &BlockRow) -> String {
    match row {
        BlockRow::Property(key) => format!("<PROPERTY {key}>"),
        BlockRow::Field(kind) => field_token(kind),
        BlockRow::Text(text) => text.clone(),
    }
}

/// A TEXT object whose whole text is a token becomes the field or property row it names; any other text stays text.
fn token_prim(prim: Prim) -> Prim {
    let Prim::Text { pos, text, size, anchor, angle, color, width_factor } = prim else { return prim };
    let inner = text.strip_prefix('<').and_then(|t| t.strip_suffix('>'));
    let kind = match inner {
        Some("LABEL") => FieldKind::Label,
        Some("DEVICE TAG") => FieldKind::Tag,
        Some("DEVICE NAME ONLY") => FieldKind::TagName,
        Some("FUNCTION TEXT") => FieldKind::FunctionText,
        Some(token) => {
            if let Some(key) = token.strip_prefix("PROPERTY ") {
                let rows = vec![BlockRow::Property(key.to_string())];
                let angle = angle.unwrap_or_default();
                return Prim::PropertyBlock(PropertyBlock { rows, pos, step: P::default(), size, anchor, angle, align: BlockAlign::Start, color });
            }
            if let Some(n) = token.strip_prefix("CONNECTION POINT ").and_then(|n| n.parse().ok()) {
                FieldKind::Pin(n)
            } else if let Some(n) = token.strip_prefix("PRODUCT DESIGNATION LEVELS ").and_then(|n| n.parse().ok()) {
                FieldKind::Product(n)
            } else {
                return Prim::Text { pos, text, size, anchor, angle, color, width_factor };
            }
        }
        None => return Prim::Text { pos, text, size, anchor, angle, color, width_factor },
    };
    Prim::Field { kind, pos, size, anchor, angle }
}

/// Whether a text reads back as a dynamic text or property row ([`token_prim`]).
pub(crate) fn is_token(text: &str) -> bool {
    let prim = Prim::Text { pos: P::default(), text: text.to_string(), size: 1.0, anchor: Anchor::Left, angle: None, color: None, width_factor: 1.0 };
    !matches!(token_prim(prim), Prim::Text { .. })
}

/// The file of a path, which a CAD program may have made absolute.
pub fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

/// An image, or with a source a part picture, from the fields of its block `OEC_IMAGE`.
fn picture(attribs: &HashMap<String, String>) -> Option<Prim> {
    let text = |tag: &str| field(attribs, tag);
    let corners = read_measures::<[P; 4]>(&text("CORNERS"))?.map(|q| p(q.x, -q.y));
    let (name, data) = (text("NAME"), text("DATA").into());
    Some(match read_setting::<PictureSource>(&text("SOURCE")) {
        Some(source) => Prim::PartPicture { source, name, data, corners },
        None => Prim::Image { name, data, corners },
    })
}

#[cfg(test)]
mod tests;
