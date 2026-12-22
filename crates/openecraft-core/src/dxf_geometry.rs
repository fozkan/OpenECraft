//! The geometry of an ASCII DXF drawing (R12 … 2018): its entities in drawing millimetres
//! with their layers, block references resolved, and its layer table. Read by the
//! reference drawings (`crate::ref_drawing`) and by the DXF import of `openecraft-dxf`.

use openecraft_i18n::tr;
use crate::geom::{p, P};
use crate::symbols::{Anchor, Prim};
use crate::model::symlib::translate;
use std::collections::{BTreeSet, HashMap};

/// Drawing elements in DXF coordinates (y up).
#[derive(Clone, Debug, PartialEq)]
pub enum Geo {
    Line(P, P, bool),
    /// Straight segments through the points, closed back to the first.
    Poly(Vec<P>, bool, bool),
    Circle(P, f32, bool),
    /// Centre, radius, start angle and sweep in degrees, counter-clockwise.
    Arc(P, f32, f32, f32, bool),
    /// Centre, end of the major axis from the centre and the ratio of the minor axis.
    Ellipse(P, P, f32, bool),
    Text { pos: P, text: String, height: f32, angle: f32, align: Anchor },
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
            "LAYER" if section == "TABLES" => d.layers.push(DxfLayer {
                name: get(&ent, 2).unwrap_or_default().to_string(),
                visible: num(&ent, 62, 7.0) >= 0.0 && num(&ent, 70, 0.0) as i32 & 1 == 0,
                locked: num(&ent, 70, 0.0) as i32 & 4 != 0,
                print: get(&ent, 290) != Some("0"),
                color: layer_color(&ent),
                weight: Some(num(&ent, 370, -3.0)).filter(|w| *w > 0.0).map(|w| w / 100.0),
            }),
            "BLOCK" if section == "BLOCKS" => block = Some((get(&ent, 2).unwrap_or_default().to_string(), point(&ent, 10), Vec::new())),
            "ENDBLK" => {
                if let Some((name, base, ents)) = block.take() {
                    d.blocks.insert(name, (base, ents));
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
    let s = s.replace("%%c", "Ø").replace("%%C", "Ø").replace("%%d", "°").replace("%%D", "°").replace("%%p", "±").replace("%%P", "±");
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '{' | '}' => i += 1,
            '\\' if i + 1 < chars.len() => {
                let c = chars[i + 1];
                match c {
                    'P' | 'p' => {
                        out.push('\n');
                        i += 2;
                    }
                    'U' | 'u' if chars.get(i + 2) == Some(&'+') => {
                        let hex: String = chars[i + 3..(i + 7).min(chars.len())].iter().collect();
                        if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                            out.push(ch);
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
    out.trim().to_string()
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

/// A polyline through vertices with the bulges of their segments (the tangent of a
/// quarter of the arc's angle, counter-clockwise when positive): the straight runs
/// as polylines, the bulged segments as arcs.
pub fn bulge_polyline(out: &mut Vec<Geo>, v: &[(P, f32)], closed: bool, dash: bool) {
    bulge_polyline_wide(out, v, closed, 0.0, dash);
}

/// [`bulge_polyline`] of a polyline `width` wide: a donut (two half circles, closed, with a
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
    if degree >= 1 && ctrl.len() > degree && knots.len() == ctrl.len() + degree + 1 {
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
            Geo::Text { pos, text, height, angle, align } => {
                let (angle, height) = self.text(angle, height);
                Geo::Text { pos: self.apply(pos), text, height, angle, align }
            }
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

/// The elements of `ents` with their layers; those on layer 0 take `layer0`, the layer
/// of the block reference around them (0 at the top).
/// The most objects of a symbol drawing (after the expansion of its blocks), and the most bytes of one.
pub const MAX_OBJECTS: usize = 50_000;
const MAX_SYMBOL_BYTES: usize = 5 << 20;

pub fn entities(d: &Drawing, ents: &[Entity], tf: Tf, depth: usize, layer0: &str, out: &mut Vec<(String, Geo)>, skipped: &mut BTreeSet<String>) {
    entities_within(d, ents, tf, depth, layer0, out, skipped, usize::MAX);
}

/// [`entities`] that stops once `out` holds `limit` objects.
#[allow(clippy::too_many_arguments)]
fn entities_within(d: &Drawing, ents: &[Entity], tf: Tf, depth: usize, layer0: &str, out: &mut Vec<(String, Geo)>, skipped: &mut BTreeSet<String>, limit: usize) {
    let mut k = 0;
    while k < ents.len() {
        if out.len() >= limit {
            return;
        }
        let e = &ents[k];
        let kind = e[0].1.as_str();
        let layer = match get(e, 8).unwrap_or("0") {
            "0" => layer0,
            own => own,
        };
        let dash = dashed(e);
        let mut geo = Vec::new();
        match kind {
            "LINE" => geo.push(Geo::Line(point(e, 10), point(e, 11), dash)),
            "LWPOLYLINE" => {
                // Its width: constant (43) or that of the first vertex (40, as DWG files give it).
                let width = num(e, 43, 0.0).max(num(e, 40, 0.0));
                bulge_polyline_wide(&mut geo, &bulged(e), num(e, 70, 0.0) as i32 & 1 == 1, width, dash)
            }
            "POLYLINE" => {
                let closed = num(e, 70, 0.0) as i32 & 1 == 1;
                let mut pts = Vec::new();
                while k + 1 < ents.len() && ents[k + 1][0].1 == "VERTEX" {
                    k += 1;
                    pts.push((point(&ents[k], 10), num(&ents[k], 42, 0.0)));
                }
                if k + 1 < ents.len() && ents[k + 1][0].1 == "SEQEND" {
                    k += 1;
                }
                bulge_polyline_wide(&mut geo, &pts, closed, num(e, 40, 0.0), dash);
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
                let pts = [point(e, 10), point(e, 11), point(e, 13), point(e, 12)];
                polyline(&mut geo, &pts, true, dash);
            }
            // Invisible attributes are data, not drawing.
            "ATTRIB" if num(e, 70, 0.0) as i32 & 1 != 0 => {}
            "TEXT" | "ATTRIB" => {
                let h = num(e, 40, 2.5);
                // Attributes keep their vertical alignment in 74 (73 is their field length).
                let aligned = num(e, 72, 0.0) != 0.0 || num(e, if kind == "TEXT" { 73 } else { 74 }, 0.0) != 0.0;
                let base = if aligned && get(e, 11).is_some() { point(e, 11) } else { point(e, 10) };
                let text = clean_text(get(e, 1).unwrap_or(""));
                if !text.is_empty() {
                    let align = match num(e, 72, 0.0) as i32 {
                        1 | 4 => Anchor::Center,
                        2 => Anchor::Right,
                        _ => Anchor::Left,
                    };
                    geo.push(Geo::Text { pos: p(base.x, base.y + h / 2.0), text, height: h, angle: num(e, 50, 0.0), align });
                }
            }
            "MTEXT" => {
                let h = num(e, 40, 2.5);
                let raw: String = e.iter().filter(|(c, _)| *c == 3).map(|(_, v)| v.as_str()).chain(get(e, 1)).collect();
                let text = clean_text(&raw);
                if !text.is_empty() {
                    // Attachment 1-3: top, 4-6: middle, 7-9: bottom (of the first line here).
                    let at = point(e, 10);
                    let y = match num(e, 71, 1.0) as i32 {
                        4..=6 => at.y,
                        7..=9 => at.y + h / 2.0 + (text.lines().count().max(1) - 1) as f32 * h * 1.4,
                        _ => at.y - h / 2.0,
                    };
                    geo.push(Geo::Text { pos: p(at.x, y), text, height: h, angle: num(e, 50, 0.0), align: Anchor::Left });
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
                    entities_within(d, block, inner, depth + 1, layer, out, skipped, limit);
                }
            }
            "VERTEX" | "SEQEND" | "ATTDEF" | "POINT" | "VIEWPORT" => {}
            other => {
                skipped.insert(other.to_string());
            }
        }
        for g in geo {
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

/// A drawing element as a primitive of a symbol: `local` maps drawing millimetres to the
/// symbol, `scale` sizes the circles and texts; curves become polylines.
pub fn symbol_prim(g: Geo, local: impl Fn(P) -> P, scale: f32) -> Prim {
    match g {
        Geo::Line(a, b, dashed) => Prim::Line { a: local(a), b: local(b), dashed },
        Geo::Poly(pts, closed, _) => Prim::Poly { pts: pts.into_iter().map(local).collect(), closed, fill: false },
        Geo::Circle(c, r, _) => Prim::Circle { c: local(c), r: r * scale, fill: false, color: None },
        Geo::Arc(c, r, start, sweep, _) => Prim::Poly { pts: arc_points(c, r, start, start + sweep).into_iter().map(local).collect(), closed: false, fill: false },
        Geo::Ellipse(c, m, ratio, _) => Prim::Poly { pts: ellipse_points(c, m, ratio, 0.0, std::f32::consts::TAU).into_iter().map(local).collect(), closed: true, fill: false },
        Geo::Text { pos, text, height, angle, align } => Prim::Text { pos: local(pos), text, size: (height * scale).max(1.0), anchor: align, angle: Some(-angle).filter(|a| *a != 0.0), color: None },
    }
}

/// A symbol read from a DXF drawing: its graphics, connection points and bridges, and the
/// settings of the connection points by their index.
#[derive(Default)]
pub struct SymbolParts {
    pub prims: Vec<Prim>,
    pub pins: Vec<crate::model::symlib::UserPin>,
    pub bridges: Vec<(usize, usize)>,
    pub pin_directions: std::collections::BTreeMap<usize, u8>,
    pub pin_label_sides: std::collections::BTreeMap<usize, crate::symbols::LabelSide>,
    pub fluid_ports: std::collections::BTreeMap<usize, crate::symbols::PortKind>,
    /// The ATTRIB fields of the `OEC_SYMBOL` block: the symbol settings by tag.
    pub settings: HashMap<String, String>,
    /// How many objects of the drawing are not read (types such as `HATCH`, `SPLINE` …).
    pub skipped: usize,
}

/// The ATTRIB fields that follow the INSERT at `k`; `k` moves past them.
fn attribs_after(d: &Drawing, k: &mut usize) -> HashMap<String, String> {
    let mut out = HashMap::new();
    while *k < d.entities.len() && get(&d.entities[*k], 0) == Some("ATTRIB") {
        let a = &d.entities[*k];
        if let (Some(tag), Some(value)) = (get(a, 2), get(a, 1)) {
            out.insert(tag.to_string(), value.to_string());
        }
        *k += 1;
    }
    out
}

/// A setting read from its DXF field: JSON, or else a text as it is.
fn read_setting<T: serde::de::DeserializeOwned>(s: &str) -> Option<T> {
    serde_json::from_str(s).ok().or_else(|| serde_json::from_value(serde_json::Value::String(s.to_string())).ok())
}

impl SymbolParts {
    /// Puts the parts into the symbol `u`: graphics, connection points, bridges and the settings.
    pub fn apply_to(self, u: &mut crate::model::symlib::UserSymbol) {
        let text = |tag: &str| self.settings.get(tag).cloned();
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
        if let Some(v) = text("PROPERTIES").and_then(|s| read_setting::<crate::model::symlib::SymbolProperties>(&s)) {
            u.default_values = v.default_values;
            u.auto_number = v.auto_number;
            u.plc_point = v.plc_point;
            u.plc_channel = v.plc_channel;
            u.plc_channels = v.plc_channels;
            u.based_on = v.based_on;
            u.ema_revision = v.ema_revision;
            u.source_data = v.source_data;
        }
        u.prims = self.prims;
        u.pins = self.pins;
        u.bridges = self.bridges;
        u.pin_directions = self.pin_directions;
        u.pin_label_sides = self.pin_label_sides;
        u.fluid_ports = self.fluid_ports;
    }
}

impl SymbolParts {
    /// Adds the graphics, connection points and bridges to the symbol `u`, placed 5 mm right of its
    /// content; the settings of `u` stay.
    pub fn append_to(self, u: &mut crate::model::symlib::UserSymbol) {
        let mut bounds = crate::geom::R::nothing();
        for prim in &u.prims {
            bounds.union(crate::symbols::prim_bounds(prim));
        }
        for pin in &u.pins {
            bounds.extend(pin.pos);
        }
        let dx = if bounds.min.x <= bounds.max.x { bounds.max.x + 5.0 } else { 0.0 };
        let shift = p(dx, 0.0);
        let base = u.pins.len();
        u.prims.extend(self.prims.into_iter().map(|mut prim| {
            translate(&mut prim, shift);
            prim
        }));
        u.pins.extend(self.pins.into_iter().map(|mut pin| {
            pin.pos = pin.pos + shift;
            pin
        }));
        u.bridges.extend(self.bridges.into_iter().map(|(a, b)| (a + base, b + base)));
        u.pin_directions.extend(self.pin_directions.into_iter().map(|(i, v)| (i + base, v)));
        u.pin_label_sides.extend(self.pin_label_sides.into_iter().map(|(i, v)| (i + base, v)));
        u.fluid_ports.extend(self.fluid_ports.into_iter().map(|(i, v)| (i + base, v)));
    }
}

/// The model space of a DXF drawing as a symbol: millimetres, y down as on a page, the least
/// corner of the graphics and pins at the origin. `OEC_PIN` and `OEC_BRIDGE` objects of the
/// logic layer give the pins and bridges; the other objects of that layer are their drawing.
pub fn symbol_parts(text: &str) -> Result<SymbolParts, String> {
    if text.len() > MAX_SYMBOL_BYTES {
        return Err(format!("more than {} MB", MAX_SYMBOL_BYTES >> 20));
    }
    let d = parse(text)?;
    let objects = d.entities.len() + d.blocks.values().map(|(_, b)| b.len()).sum::<usize>();
    if objects > MAX_OBJECTS {
        return Err(format!("more than {MAX_OBJECTS} objects"));
    }
    for e in d.entities.iter().chain(d.blocks.values().flat_map(|(_, b)| b.iter())) {
        let name = get(e, 2).unwrap_or_default();
        if get(e, 0) == Some("INSERT") && !d.blocks.contains_key(name) {
            return Err(format!("block {name} is not defined"));
        }
    }
    let logic = |e: &Entity| matches!(get(e, 8), Some(crate::dxf_header::LOGIC_LAYER | crate::dxf_header::VIRTUAL_LAYER));
    let mut pin_objs: Vec<(usize, P, HashMap<String, String>)> = Vec::new();
    let mut text_objs: Vec<(P, HashMap<String, String>)> = Vec::new();
    let mut block_objs: Vec<(P, HashMap<String, String>)> = Vec::new();
    let mut image_objs: Vec<HashMap<String, String>> = Vec::new();
    let mut lines: Vec<Entity> = Vec::new();
    let mut settings = HashMap::new();
    let mut symbols = 0;
    let mut rest: Vec<Entity> = Vec::new();
    let mut k = 0;
    while k < d.entities.len() {
        let e = &d.entities[k];
        k += 1;
        if get(e, 0) == Some("INSERT") && get(e, 2) == Some("OEC_SYMBOL") {
            symbols += 1;
        }
        if get(e, 8) == Some(crate::dxf_header::BRIDGE_LAYER) && get(e, 0) == Some("LINE") {
            lines.push(e.clone());
            continue;
        }
        if !logic(e) {
            rest.push(e.clone());
            continue;
        }
        let ids: Vec<&str> = e.iter().filter(|(c, _)| *c == 1000).map(|(_, v)| v.as_str()).collect();
        match (get(e, 0), get(e, 2)) {
            (Some("INSERT"), Some("OEC_PIN")) => {
                let attribs = attribs_after(&d, &mut k);
                let index = ids.first().and_then(|v| v.parse().ok()).unwrap_or(usize::MAX);
                pin_objs.push((index, p(num(e, 10, 0.0), num(e, 20, 0.0)), attribs));
            }
            (Some("INSERT"), Some("OEC_TEXT")) => {
                let attribs = attribs_after(&d, &mut k);
                text_objs.push((p(num(e, 10, 0.0), num(e, 20, 0.0)), attribs));
            }
            (Some("INSERT"), Some("OEC_BLOCK")) => {
                let attribs = attribs_after(&d, &mut k);
                block_objs.push((p(num(e, 10, 0.0), num(e, 20, 0.0)), attribs));
            }
            (Some("INSERT"), Some("OEC_IMAGE")) => image_objs.push(attribs_after(&d, &mut k)),
            (Some("INSERT"), Some("OEC_SYMBOL")) => settings = attribs_after(&d, &mut k),
            _ => {}
        }
    }
    if symbols > 1 {
        return Err("more than one OEC_SYMBOL block".to_string());
    }
    pin_objs.retain(|(i, _, _)| *i < usize::MAX);
    pin_objs.sort_by_key(|(i, _, _)| *i);
    // A bridge LINE whose ends both lie on connection points is a bridge; any other line is a graphic.
    let at_pin = |q: P| pin_objs.iter().position(|(_, at, _)| (at.x - q.x).abs() < 1e-3 && (at.y - q.y).abs() < 1e-3);
    let mut bridges = Vec::new();
    for line in lines {
        let start = at_pin(p(num(&line, 10, 0.0), num(&line, 20, 0.0)));
        let end = at_pin(p(num(&line, 11, 0.0), num(&line, 21, 0.0)));
        match (start, end) {
            (Some(a), Some(b)) if a != b => bridges.push((a, b)),
            _ => rest.push(line),
        }
    }
    let mut geo = Vec::new();
    let mut skipped = BTreeSet::new();
    entities_within(&d, &rest, Tf::new(d.unit, d.unit, 0.0, p(0.0, 0.0)), 0, "0", &mut geo, &mut skipped, MAX_OBJECTS);
    if geo.len() >= MAX_OBJECTS {
        return Err(format!("more than {MAX_OBJECTS} objects"));
    }
    let mut prims: Vec<Prim> = geo.into_iter().map(|(_, g)| symbol_prim(g, |q| p(q.x, -q.y), 1.0)).collect();
    for (at, attribs) in &text_objs {
        let text = |tag: &str| attribs.get(tag).map(String::as_str).unwrap_or_default();
        let (Some(kind), Ok(size), Some(anchor)) = (read_setting(text("KIND")), text("SIZE").parse(), read_setting::<Anchor>(text("ANCHOR"))) else { continue };
        let angle = text("ANGLE").parse().ok();
        prims.push(Prim::Field { kind, pos: p(at.x, -at.y), size, anchor, angle });
    }
    for attribs in &image_objs {
        let text = |tag: &str| attribs.get(tag).map(String::as_str).unwrap_or_default();
        let Some(corners) = read_setting::<[P; 4]>(text("CORNERS")) else { continue };
        let mut data = String::new();
        for i in 0.. {
            let Some(chunk) = attribs.get(&format!("DATA{i}")) else { break };
            data.push_str(chunk);
        }
        let (name, data, corners) = (text("NAME").to_string(), data.into(), corners.map(|q| p(q.x, -q.y)));
        prims.push(match read_setting::<crate::symbols::PictureSource>(text("SOURCE")) {
            Some(source) => Prim::PartPicture { source, name, data, corners },
            None => Prim::Image { name, data, corners },
        });
    }
    for (at, attribs) in &block_objs {
        let text = |tag: &str| attribs.get(tag).map(String::as_str).unwrap_or_default();
        let (Ok(size), Some(anchor), Ok(angle), Some(align), Some(step), Some(rows)) = (
            text("SIZE").parse(),
            read_setting::<Anchor>(text("ANCHOR")),
            text("ANGLE").parse(),
            read_setting::<crate::symbols::BlockAlign>(text("ALIGN")),
            read_setting::<P>(text("STEP")),
            read_setting::<Vec<crate::symbols::BlockRow>>(text("ROWS")),
        ) else { continue };
        let color = read_setting::<Option<[u8; 3]>>(text("COLOR")).flatten();
        prims.push(Prim::PropertyBlock(crate::symbols::PropertyBlock { rows, pos: p(at.x, -at.y), step, size, anchor, angle, align, color }));
    }
    let skipped = rest.iter().filter(|e| get(e, 0).is_some_and(|t| skipped.contains(t))).count();
    let mut out = SymbolParts { settings, skipped, ..Default::default() };
    for (i, (_, at, attribs)) in pin_objs.iter().enumerate() {
        let text = |tag: &str| attribs.get(tag).map(String::as_str).unwrap_or_default();
        out.pins.push(crate::model::symlib::UserPin { pos: p(at.x, -at.y), label: text("DESIGNATION").to_string(), internal: text("INTERNAL") == "1" });
        if let Ok(v) = text("CONTACT_DIRECTION").parse() {
            out.pin_directions.insert(i, v);
        }
        if let Ok(v) = serde_json::from_value(serde_json::Value::String(text("DESIGNATION_SIDE").to_string())) {
            out.pin_label_sides.insert(i, v);
        }
        if let Ok(v) = serde_json::from_value(serde_json::Value::String(text("FLUID_PORT").to_string())) {
            out.fluid_ports.insert(i, v);
        }
    }
    // A drawing of OpenECraft keeps its coordinates (its export writes them as they are); any other drawing
    // moves its exact least corner to the origin (`bounds_of` adds a margin of 0.5 mm, which would move it).
    let from_oec = symbols > 0 || !out.pins.is_empty();
    let mut least = crate::geom::R::nothing();
    for prim in &prims {
        least.union(crate::symbols::prim_bounds(prim));
    }
    for pin in &out.pins {
        least.extend(pin.pos);
    }
    if !from_oec && least.min.x <= least.max.x {
        for prim in &mut prims {
            translate(prim, p(-least.min.x, -least.min.y));
        }
        for pin in &mut out.pins {
            pin.pos = pin.pos + p(-least.min.x, -least.min.y);
        }
    }
    out.bridges = bridges;
    out.prims = prims;
    Ok(out)
}
