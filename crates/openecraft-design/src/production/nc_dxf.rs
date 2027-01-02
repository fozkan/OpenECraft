//! A sheet of an enclosure as DXF for NC machines, with the layers and the file name the project asks for
//! ([`NcDxf`]).

use super::{sheet_holes, sheet_openings, Hole, Opening, SheetExt};
use crate::geom::{p, P, R};
use crate::model::Project;
use crate::panel::{Fastening, Sheet};
pub use crate::model::manufacturing::{NcDxf, NcLayer, ThreadCircle};
use openecraft_i18n::{tr, tr_const, tr_fmt};
use std::fmt::Write;

/// Longest name of a layer in the files (AutoCAD release 12).
pub const MAX_LAYER: usize = 31;

/// The layers of the settings: key, title and the placeholders of the name.
pub const LAYERS: [(&str, &str, &[&str]); 5] = [
    ("outline", tr_const!("Outline"), &["face"]),
    ("hole", tr_const!("Holes"), &["face", "diameter"]),
    ("thread", tr_const!("Threads"), &["face", "diameter", "thread"]),
    ("stud", tr_const!("Weld studs"), &["face", "diameter", "thread"]),
    ("cutout", tr_const!("Cutouts"), &["face"]),
];

const FILE_PLACEHOLDERS: &[&str] = &["project", "enclosure", "face"];

/// The layers of the settings in the order of [`LAYERS`].
pub fn layers_of(s: &NcDxf) -> [&NcLayer; 5] {
    [&s.outline, &s.holes, &s.threads, &s.studs, &s.cutouts]
}

pub fn layers_mut(s: &mut NcDxf) -> [&mut NcLayer; 5] {
    [&mut s.outline, &mut s.holes, &mut s.threads, &mut s.studs, &mut s.cutouts]
}

fn layer_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '$' | '.')
}

fn fill(template: &str, values: &[(&str, &str)]) -> String {
    values.iter().fold(template.to_string(), |s, (key, value)| s.replace(&format!("{{{key}}}"), value))
}

/// The name of a layer: what no DXF reader takes becomes `_`.
fn whole_name(template: &str, face: &str, diameter: f32, thread: &str) -> String {
    let name = fill(template.trim(), &[("face", &face.to_uppercase()), ("diameter", &format!("{diameter:.1}")), ("thread", thread)]);
    let name: String = name.chars().map(|c| if layer_char(c) { c } else { '_' }).collect();
    if name.is_empty() { "0".into() } else { name }
}

/// [`whole_name`] up to [`MAX_LAYER`]: a thread can be any text.
pub(crate) fn layer_name(template: &str, face: &str, diameter: f32, thread: &str) -> String {
    whole_name(template, face, diameter, thread).chars().take(MAX_LAYER).collect()
}

/// Refuses a placeholder that is not in `known` and a brace that belongs to none.
fn check_placeholders(template: &str, known: &[&str]) -> Result<(), String> {
    let bare = fill(template, &known.iter().map(|k| (*k, "")).collect::<Vec<_>>());
    if bare.contains(['{', '}']) {
        let list: Vec<String> = known.iter().map(|k| format!("{{{k}}}")).collect();
        return Err(tr_fmt!("{} has an unknown placeholder. Known are: {}", template, list.join(", ")));
    }
    Ok(())
}

/// Why the settings cannot be used: a name no DXF reader takes, two colours for one layer, a file name no system takes.
pub fn check(s: &NcDxf) -> Result<(), String> {
    let mut seen: Vec<(String, u8)> = Vec::new();
    for ((_, title, known), layer) in LAYERS.iter().zip(layers_of(s)) {
        let name = layer.name.trim();
        if name.is_empty() {
            return Err(tr_fmt!("{}: the layer has no name", tr(title)));
        }
        check_placeholders(name, known)?;
        let bare = fill(name, &known.iter().map(|k| (*k, "")).collect::<Vec<_>>());
        if !bare.chars().all(layer_char) {
            return Err(tr_fmt!("{}: a layer name has only letters A to Z, digits and the characters _ - $ .", name));
        }
        // With the longest texts the placeholders get.
        if whole_name(name, "door_right", 100.0, "M10").len() > MAX_LAYER {
            return Err(tr_fmt!("{}: a layer name has at most {} characters", name, MAX_LAYER));
        }
        if layer.color == 0 {
            return Err(tr_fmt!("{}: the colour is a number from 1 to 255", tr(title)));
        }
        let upper = name.to_uppercase();
        if seen.iter().any(|(n, c)| *n == upper && *c != layer.color) {
            return Err(tr_fmt!("The layer {} has two colours", name));
        }
        seen.push((upper, layer.color));
    }
    if !s.limit_diameter.is_finite() || s.limit_diameter < 0.0 {
        return Err(tr("The limit diameter is not a length").to_string());
    }
    let file = s.file_name.trim();
    check_placeholders(file, FILE_PLACEHOLDERS)?;
    if file.is_empty() || file.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c)) {
        return Err(tr_fmt!("\"{}\" is not a file name", file));
    }
    Ok(())
}

/// The name of the file of a sheet without its extension.
pub fn file_name(prj: &Project, enc: usize, sheet: impl Into<Sheet>) -> String {
    let e = &prj.layout.enclosures[enc];
    file_name_of(prj, &e.name, &sheet.into().key(e))
}

/// [`file_name`] of anything made for the enclosure of this name; `face` is what `{face}` stands for.
pub(crate) fn file_name_of(prj: &Project, enclosure: &str, face: &str) -> String {
    let plain = |s: &str| s.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect::<String>();
    let settings = &prj.layout.manufacturing.nc_dxf;
    let name = fill(settings.file_name.trim(), &[("project", &plain(&prj.info.name)), ("enclosure", &plain(enclosure)), ("face", &plain(face))]);
    let name: String = name.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect();
    if name.is_empty() { "nc".into() } else { name }
}

/// The layers of a file: the first of a name counts.
#[derive(Default)]
pub(crate) struct Layers(Vec<(String, u8)>);

impl Layers {
    pub(crate) fn add(&mut self, name: String, color: u8) {
        if !self.0.iter().any(|l| l.0.eq_ignore_ascii_case(&name)) {
            self.0.push((name, color.max(1)));
        }
    }

    /// The DXF file with these layers and entities.
    pub(crate) fn file(&self, entities: &str) -> String {
        let mut out = String::new();
        crate::dxf_header::header(&mut out, &self.0);
        let _ = write!(out, "0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n");
        out
    }
}

fn point(out: &mut String, q: P) {
    let _ = write!(out, "10\n{:.3}\n20\n{:.3}\n30\n0.0\n", q.x, q.y);
}

/// A closed polyline, y up: its corners, each with the bulge of the side to the next (0: straight, 1: a half circle
/// counterclockwise).
pub(crate) fn polyline(out: &mut String, layer: &str, corners: &[(P, f32)]) {
    let _ = write!(out, "0\nPOLYLINE\n8\n{layer}\n66\n1\n70\n1\n10\n0.0\n20\n0.0\n30\n0.0\n");
    for (q, bulge) in corners {
        let _ = write!(out, "0\nVERTEX\n8\n{layer}\n");
        point(out, *q);
        if *bulge != 0.0 {
            let _ = write!(out, "42\n{bulge:.6}\n");
        }
    }
    let _ = write!(out, "0\nSEQEND\n8\n{layer}\n");
}

/// A circle, y up.
pub(crate) fn circle(out: &mut String, layer: &str, c: P, r: f32) {
    let _ = write!(out, "0\nCIRCLE\n8\n{layer}\n");
    point(out, c);
    let _ = write!(out, "40\n{r:.3}\n");
}

/// The outline of a cutout with rounded corners: its points clockwise on the face, each with the bulge of the arc to the
/// next as DXF counts it with y up (the tangent of a quarter of its angle, negative: clockwise; 0: a straight side).
fn rounded(o: &Opening) -> Vec<(P, f32)> {
    let r = o.radius.clamp(0.0, o.w.min(o.h) / 2.0);
    let (u, v) = o.axes();
    let (x, y) = (o.w / 2.0, o.h / 2.0);
    let quarter = -(std::f32::consts::FRAC_PI_8).tan();
    let corners = [([x, y - r], [x - r, y]), ([r - x, y], [-x, y - r]), ([-x, r - y], [r - x, -y]), ([x - r, -y], [x, r - y])];
    let at = |[x, y]: [f32; 2]| o.center + u * x + v * y;
    let points: Vec<(P, f32)> = corners.into_iter().flat_map(|(from, to)| [(at(from), quarter), (at(to), 0.0)]).collect();
    // The ends of a slot have no side between their quarters.
    (0..points.len()).filter(|&i| points[i].1 != 0.0 || points[i].0.dist(points[(i + 1) % points.len()].0) > 1e-3).map(|i| points[i]).collect()
}

/// A sheet (face or leaf of the door) as DXF for NC machines: outline, holes, threads, weld studs and cutouts on the
/// layers of the project's settings, as shipped `PLATE`, one layer per hole diameter (`HOLE_D4.2`), `THREAD`,
/// `STUD_M5` and `CUTOUT`; millimetres, origin bottom left.
pub fn nc_dxf(prj: &Project, enc: usize, sheet: impl Into<Sheet>) -> String {
    let sheet = sheet.into();
    let e = &prj.layout.enclosures[enc];
    let s = &prj.layout.manufacturing.nc_dxf;
    let (fw, fh) = sheet.size(e);
    let key = sheet.key(e);
    let name = |l: &NcLayer, d: f32, thread: &str| layer_name(&l.name, &key, d, thread);
    let (outline, cutout) = (name(&s.outline, 0.0, ""), name(&s.cutouts, 0.0, ""));
    let (studs, holes): (Vec<Hole>, Vec<Hole>) = sheet_holes(e, prj, sheet).into_iter().partition(|h| h.fastening == Fastening::Stud);
    let large = |d: f32| s.limit_diameter > 0.0 && d > s.limit_diameter;
    // Circles by layer, holes before studs before cutouts.
    let mut layers = Layers::default();
    layers.add(outline.clone(), s.outline.color);
    layers.add(cutout.clone(), s.cutouts.color);
    if !s.threads.name.contains('{') {
        layers.add(name(&s.threads, 0.0, ""), s.threads.color);
    }
    let mut circles: Vec<(String, P, f32)> = Vec::new();
    let mut marks: Vec<(String, u8)> = Vec::new();
    for h in &holes {
        let hole = name(&s.holes, h.diameter, "");
        if h.thread.is_empty() {
            if large(h.diameter) {
                circles.push((cutout.clone(), h.pos, h.diameter / 2.0));
            } else {
                layers.add(hole.clone(), s.holes.color);
                circles.push((hole, h.pos, h.diameter / 2.0));
            }
            continue;
        }
        let mark = name(&s.threads, h.diameter, &h.thread);
        marks.push((mark.clone(), s.threads.color));
        if s.thread_circle == ThreadCircle::Both {
            layers.add(hole.clone(), s.holes.color);
            circles.push((hole, h.pos, h.diameter / 2.0));
        }
        let nominal: f32 = h.thread.trim_start_matches('M').parse().unwrap_or(h.diameter);
        let d = if s.thread_circle == ThreadCircle::Core { h.diameter } else { nominal };
        circles.push((mark, h.pos, d / 2.0));
    }
    for (mark, color) in marks {
        layers.add(mark, color);
    }
    for h in &studs {
        let stud = name(&s.studs, h.diameter, &h.thread_size);
        layers.add(stud.clone(), s.studs.color);
        circles.push((stud, h.pos, h.diameter / 2.0));
    }
    let openings = sheet_openings(e, prj, sheet);
    // A small round opening is drilled like a hole.
    let drilled = |round: bool, d: f32| round && s.limit_diameter > 0.0 && !large(d);
    for o in openings.iter().filter(|o| drilled(o.round, o.w)) {
        layers.add(name(&s.holes, o.w, ""), s.holes.color);
    }

    let mut out = String::new();
    let up = |q: P| p(q.x, fh - q.y);
    let polyline = |out: &mut String, layer: &str, corners: &[(P, f32)]| polyline(out, layer, &corners.iter().map(|&(q, bulge)| (up(q), bulge)).collect::<Vec<_>>());
    let polygon = |out: &mut String, layer: &str, corners: &[P]| polyline(out, layer, &corners.iter().map(|q| (*q, 0.0)).collect::<Vec<_>>());
    let rect = |r: R| [r.min, p(r.max.x, r.min.y), r.max, p(r.min.x, r.max.y)];
    let circle = |out: &mut String, layer: &str, c: P, r: f32| circle(out, layer, up(c), r);
    polygon(&mut out, &outline, &rect(R::from_points(p(0.0, 0.0), p(fw, fh))));
    for (layer, at, r) in &circles {
        circle(&mut out, layer, *at, *r);
    }
    for o in openings {
        if o.round {
            let layer = if drilled(true, o.w) { name(&s.holes, o.w, "") } else { cutout.clone() };
            circle(&mut out, &layer, o.center, o.w / 2.0);
        } else if o.angle == 0.0 && o.radius == 0.0 && o.is_rect() {
            let half = p(o.w / 2.0, o.h / 2.0);
            polygon(&mut out, &cutout, &rect(R::from_points(o.center - half, o.center + half)));
        } else if o.radius > 0.0 {
            polyline(&mut out, &cutout, &rounded(&o));
        } else {
            polygon(&mut out, &cutout, &o.outline());
        }
    }
    layers.file(&out)
}

#[cfg(test)]
mod tests;
