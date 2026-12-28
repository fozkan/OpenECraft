//! A title block from a drawing: the lines, polylines and texts of a block (or of the
//! drawing) inside a rectangle as the elements of a title block, in mm from the top
//! left corner of the title block area; a rectangle smaller than the area sits in its
//! bottom right corner. Attributes become placeholders by their tag
//! (`DRAWINGTITLE1` → `{page.description}`), nested blocks are exploded, and layers
//! that are not plotted (off, frozen or not to plot) are left out. Lines running over
//! the rectangle are cut at its edges; arcs and circles become lines along them.

use super::{arc_points, bulge_arc, bulged, clean_entity_text, clean_text, dashed, get, layer_color, num, pairs, parse, point, Drawing, Entity, Geo, Tf};
use crate::frame::{TITLE_H, TITLE_W};
use crate::geom::{p, P, R};
use crate::model::document::Document;
use crate::model::forms::{FormItem, Picture, Show};
use crate::symbols::Anchor;
use openecraft_core::dxf::{form_text, picture_beside, title_block_dxf, title_block_items, title_block_pictures, GRID_LAYER, HELP_LAYER, IMAGE_MARK, QR_MARK, TITLE_BLOCK};
use openecraft_core::model::region::{self, contains};
use openecraft_core::dxf_geometry::{attribs_of, decoded, file_name, hatch_rings};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeSet, HashMap};

/// What [`read`] made of a drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct TitleBlock {
    pub items: Vec<FormItem>,
    /// Size of the area in mm; a title block higher than the title block area of a
    /// plot frame needs a frame `title_height` of its height.
    pub width: f32,
    pub height: f32,
    /// Attribute tags without a placeholder (left out).
    pub unmapped: Vec<String>,
    /// Entity types that are not taken (hatches with a pattern, dimensions …) and the files of pictures that were not found or are no
    /// PNG or JPEG.
    pub skipped: Vec<String>,
}

/// Placeholders by attribute tag or text from `TAG={placeholder};…`.
pub fn mapping(text: &str) -> HashMap<String, String> {
    text.split(';')
        .filter_map(|pair| pair.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .filter(|(k, _)| !k.is_empty())
        .collect()
}

/// A rectangle `x1,y1,x2,y2`.
pub fn area(text: &str) -> Result<[f32; 4], String> {
    let v: Vec<f32> = text.split(',').filter_map(|x| x.trim().parse().ok()).filter(|x: &f32| x.is_finite()).collect();
    match v[..] {
        [x1, y1, x2, y2] if x1 != x2 && y1 != y2 => Ok([x1, y1, x2, y2]),
        _ => Err(tr("The area needs two corners: x1,y1,x2,y2").into()),
    }
}

/// The width factors of the text styles, by upper case name.
fn styles(text: &str) -> HashMap<String, f32> {
    let all = pairs(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    let mut widths = HashMap::new();
    let mut i = 0;
    while i < all.len() {
        let start = i;
        i += 1;
        while i < all.len() && all[i].0 != 0 {
            i += 1;
        }
        let ent: Entity = all[start..i].iter().map(|(c, v)| (*c, v.trim().to_string())).collect();
        if ent[0] == (0, "STYLE".to_string()) {
            widths.insert(get(&ent, 2).unwrap_or_default().to_uppercase(), num(&ent, 41, 1.0));
        }
    }
    widths
}

/// Drawing elements in drawing millimetres (y up).
enum Piece {
    Line(P, P, Look),
    /// A filled outline with its holes.
    Area(Vec<P>, Vec<Vec<P>>, Color),
    /// A picture between two opposite corners; it has no data when the file is not beside the drawing.
    Image(P, P, Picture),
    /// A filled rectangle by two opposite corners.
    Fill(P, P, Color),
    /// `fit`: the length the text is fitted into (aligned and fitted texts), else 0.
    Text { pos: P, text: String, height: f32, angle: f32, anchor: Anchor, width: f32, fit: f32, color: Color },
}

/// A colour of its own; `None`: the one the forms draw with.
type Color = Option<[u8; 3]>;

/// How a line is drawn: its weight in mm, dashes and colour.
#[derive(Clone, Copy)]
struct Look {
    weight: f32,
    dash: bool,
    color: Color,
}

struct Walk<'a> {
    d: &'a Drawing,
    map: &'a HashMap<String, String>,
    widths: HashMap<String, f32>,
    out: Vec<Piece>,
    unmapped: BTreeSet<String>,
    skipped: BTreeSet<String>,
    /// The drawing is one of the export.
    own: bool,
    /// The content of a file next to the drawing.
    beside: &'a dyn Fn(&str) -> Option<Vec<u8>>,
}

impl Walk<'_> {
    fn lines(&mut self, pts: &[P], tf: &Tf, look: Look) {
        for w in pts.windows(2) {
            self.out.push(Piece::Line(tf.apply(w[0]), tf.apply(w[1]), look));
        }
    }

    /// A polyline through vertices with the bulges of their segments: the bulged ones
    /// as lines along their arcs.
    fn polyline(&mut self, v: &[(P, f32)], closed: bool, tf: &Tf, look: Look) {
        let n = if closed { v.len() } else { v.len().saturating_sub(1) };
        for i in 0..n {
            let ((a, bulge), b) = (v[i], v[(i + 1) % v.len()].0);
            match (bulge != 0.0).then(|| bulge_arc(a, b, bulge, look.dash)).flatten() {
                Some(Geo::Arc(c, r, start, sweep, _)) => self.lines(&arc_points(c, r, start, start + sweep), tf, look),
                _ => self.lines(&[a, b], tf, look),
            }
        }
    }

    /// A layer that is not plotted: off, frozen or not to plot, Defpoints and the guides of an export.
    fn hidden(&self, layer: &str) -> bool {
        [HELP_LAYER, GRID_LAYER, "DEFPOINTS"].iter().any(|l| layer.eq_ignore_ascii_case(l)) || self.d.layers.iter().any(|l| l.name.eq_ignore_ascii_case(layer) && !(l.visible && l.print))
    }

    /// Line weight in mm: the entity's own (370 in 1/100 mm), by layer (-1 or none)
    /// that of `layer`, by block (-2) `block`, that of the block reference; else 0.25.
    fn weight(&self, e: &Entity, layer: &str, block: f32) -> f32 {
        match num(e, 370, -1.0) as i32 {
            w if w > 0 => w as f32 / 100.0,
            -2 => block,
            -1 => self.d.layers.iter().find(|l| l.name.eq_ignore_ascii_case(layer)).and_then(|l| l.weight).unwrap_or(0.25),
            _ => 0.25,
        }
    }

    /// The colour of `e`: its own, by layer (256 or none) that of `layer`, by block (0) `block`.
    fn color(&self, e: &Entity, layer: &str, block: Color) -> Color {
        // The layers of an export have the colours the forms draw with.
        let of_layer = matches!(get(e, 62).map(str::trim), None | Some("256")) && get(e, 420).is_none();
        if of_layer && layer.starts_with("OEC_") {
            return None;
        }
        match get(e, 62).map(|_| num(e, 62, 256.0) as i32) {
            _ if get(e, 420).is_some() => layer_color(e),
            None | Some(256) => self.d.layers.iter().find(|l| l.name.eq_ignore_ascii_case(layer)).and_then(|l| l.color),
            Some(0) => block,
            Some(_) => layer_color(e),
        }
    }

    /// A SOLID as a filled rectangle; gives whether it is one with level edges, the only fill a form has.
    fn solid(&mut self, e: &Entity, tf: &Tf, color: Color) -> bool {
        // The third and the fourth corner are crosswise; without a fourth it is a triangle.
        if get(e, 13).is_none() {
            return false;
        }
        let c = [10, 11, 13, 12].map(|code| tf.apply(point(e, code)));
        let r = R::from_points(c[0], c[2]);
        let on = |q: P, x: P| q.dist(x) < 0.01;
        let level = [p(c[0].x, c[2].y), p(c[2].x, c[0].y)];
        let square = r.width() > 1e-3 && r.height() > 1e-3 && (on(c[1], level[0]) && on(c[3], level[1]) || on(c[1], level[1]) && on(c[3], level[0]));
        if square {
            self.out.push(Piece::Fill(c[0], c[2], color));
        }
        square
    }

    /// A text with its placeholder: attributes by their tag (left out without one),
    /// other texts by their content.
    fn text(&mut self, e: &Entity, tf: &Tf, kind: &str, color: Color) {
        let raw = if kind == "MTEXT" {
            e.iter().filter(|(c, _)| *c == 3).map(|(_, v)| v.as_str()).chain(get(e, 1)).collect::<String>()
        } else {
            get(e, 1).unwrap_or_default().to_string()
        };
        let text = if kind == "MTEXT" { clean_text(&raw) } else { clean_entity_text(&raw).trim().to_string() };
        let field = matches!(kind, "ATTRIB" | "ATTDEF");
        // Invisible attributes are not drawn.
        if field && num(e, 70, 0.0) as i32 & 1 == 1 {
            return;
        }
        let shown = if field {
            let tag = get(e, 2).unwrap_or_default();
            match self.map.get(tag).or_else(|| self.map.iter().find(|(k, _)| k.eq_ignore_ascii_case(tag)).map(|(_, v)| v)) {
                Some(placeholder) => placeholder.clone(),
                // A block placed in an export shows its values, and a value may name a placeholder in any drawing.
                None if self.own || form_text(&text) != text => text,
                None => {
                    self.unmapped.insert(tag.to_string());
                    return;
                }
            }
        } else {
            self.map.get(&text).cloned().unwrap_or(text)
        };
        if shown.trim().is_empty() {
            return;
        }
        let h = num(e, 40, 2.5);
        let style = get(e, 7).unwrap_or("STANDARD").to_uppercase();
        // 41 of a multiline text is the width of its frame, not a width factor.
        let own = get(e, 41).filter(|_| kind != "MTEXT").and_then(|w| w.parse().ok()).filter(|w: &f32| w.is_finite());
        let width = own.or_else(|| self.widths.get(&style).copied()).unwrap_or(1.0);
        let mut fit = 0.0;
        let (pos, anchor, up) = if kind == "MTEXT" {
            // Attachment 1-3: top, 4-6: middle, 7-9: bottom; left, centre, right. The
            // further lines follow below the first one at the line pitch of the forms.
            let at = num(e, 71, 1.0) as i32;
            let anchor = [Anchor::Left, Anchor::Center, Anchor::Right][((at - 1).rem_euclid(3)) as usize];
            let below = (shown.lines().count().max(1) - 1) as f32 * h * openecraft_core::text::LINE;
            (point(e, 10), anchor, [-h / 2.0, below / 2.0, h / 2.0 + below][((at - 1) / 3).clamp(0, 2) as usize])
        } else {
            // Attributes keep their vertical alignment in 74 (73 is their field length).
            let (h_align, v_align) = (num(e, 72, 0.0) as i32, num(e, if kind == "TEXT" { 73 } else { 74 }, 0.0) as i32);
            // Aligned and fitted texts run from the first point to the second.
            let between = matches!(h_align, 3 | 5) && get(e, 11).is_some();
            if between {
                fit = tf.apply(point(e, 11)).dist(tf.apply(point(e, 10)));
            }
            let base = if !between && (h_align != 0 || v_align != 0) && get(e, 11).is_some() { point(e, 11) } else { point(e, 10) };
            let anchor = match h_align {
                1 | 4 => Anchor::Center,
                2 => Anchor::Right,
                _ => Anchor::Left,
            };
            // From the base line, bottom, middle or top to the middle of the line.
            let up = match (h_align, v_align) {
                (4, _) | (_, 2) => 0.0,
                (_, 3) => -h / 2.0,
                _ => h / 2.0,
            };
            (base, anchor, up)
        };
        let angle = num(e, 50, 0.0);
        let (sin, cos) = angle.to_radians().sin_cos();
        let (angle, height) = tf.text(angle, h);
        self.out.push(Piece::Text { pos: tf.apply(pos + p(-sin * up, cos * up)), text: shown, height, angle, anchor, width, fit, color });
    }

    /// The areas of a solid HATCH: a boundary inside another one is a hole, one inside a hole an area again.
    fn hatch(&mut self, e: &Entity, tf: &Tf, color: Color) -> bool {
        let Some(rings) = hatch_rings(e).filter(|r| !r.is_empty()) else { return false };
        let ring = |ring: Vec<P>| {
            let mut ring: Vec<P> = ring.into_iter().map(|q| tf.apply(q)).collect();
            // CAD programs add spikes of some 1/1000 mm where a point lies on the boundary, such as one of the grid.
            ring.dedup_by(|a, b| a.dist(*b) < 0.01);
            while ring.len() > 1 && ring[0].dist(ring[ring.len() - 1]) < 0.01 {
                ring.pop();
            }
            ring
        };
        let rings: Vec<Vec<P>> = rings.into_iter().map(ring).filter(|r| r.len() > 2).collect();
        if rings.is_empty() {
            return false;
        }
        let around = |i: usize| -> Vec<usize> {
            (0..rings.len()).filter(|&k| k != i && region::area(&rings[k]) > region::area(&rings[i]) && rings[i].iter().all(|q| contains(&rings[k], *q))).collect()
        };
        let around: Vec<Vec<usize>> = (0..rings.len()).map(around).collect();
        for (i, outer) in rings.iter().enumerate().filter(|(i, _)| around[*i].len().is_multiple_of(2)) {
            let holes = (0..rings.len()).filter(|&k| around[k].len() == around[i].len() + 1 && around[k].contains(&i));
            self.out.push(Piece::Area(outer.clone(), holes.map(|k| rings[k].clone()).collect(), color));
        }
        true
    }

    /// The elements of `ents`; those on layer 0 are on `layer0`, the layer of the block
    /// reference around them (0 at the top), those drawn by block as `block`.
    fn entities(&mut self, ents: &[Entity], tf: Tf, depth: usize, layer0: &str, block: Look) {
        let mut k = 0;
        while k < ents.len() {
            let e = &ents[k];
            let kind = e[0].1.as_str();
            let layer = match get(e, 8).unwrap_or("0") {
                "0" => layer0,
                own => own,
            };
            let off = self.hidden(layer);
            let color = self.color(e, layer, block.color);
            let look = Look { weight: self.weight(e, layer, block.weight), dash: dashed(e), color };
            match kind {
                _ if off => {}
                "LINE" => self.lines(&[point(e, 10), point(e, 11)], &tf, look),
                "LWPOLYLINE" => {
                    // A constant width (in drawing units) is the width of its lines.
                    let width = num(e, 43, 0.0);
                    let weight = if width > 0.0 { tf.text(0.0, width).1 } else { look.weight };
                    self.polyline(&bulged(e), num(e, 70, 0.0) as i32 & 1 == 1, &tf, Look { weight, ..look });
                }
                "POLYLINE" => {
                    let closed = num(e, 70, 0.0) as i32 & 1 == 1;
                    let mut v = Vec::new();
                    while k + 1 < ents.len() && ents[k + 1][0].1 == "VERTEX" {
                        k += 1;
                        v.push((point(&ents[k], 10), num(&ents[k], 42, 0.0)));
                    }
                    self.polyline(&v, closed, &tf, look);
                }
                "CIRCLE" => self.lines(&arc_points(point(e, 10), num(e, 40, 0.0), 0.0, 360.0), &tf, look),
                "ARC" => self.lines(&arc_points(point(e, 10), num(e, 40, 0.0), num(e, 50, 0.0), num(e, 51, 360.0)), &tf, look),
                "TEXT" | "MTEXT" | "ATTRIB" => self.text(e, &tf, kind, color),
                // The fields of the block or drawing read; those of the blocks in it come
                // as attributes.
                "ATTDEF" if depth == 0 => self.text(e, &tf, kind, color),
                "IMAGE" => {
                    // The corner, the vectors of a pixel and the size in pixels.
                    let (at, size) = (point(e, 10), point(e, 13));
                    let to = |v: P, n: f32| p(v.x * n, v.y * n);
                    let (u, v) = (to(point(e, 11), size.x), to(point(e, 12), size.y));
                    let (a, right, b) = (tf.apply(at), tf.apply(at + u), tf.apply(at + u + v));
                    let file = get(e, 340).and_then(|h| self.d.picture_files.get(&h.to_uppercase()));
                    // A picture of a title block has no angle.
                    if let Some(file) = file.filter(|_| (right.y - a.y).abs() < 0.01) {
                        let name = file_name(&decoded(file));
                        let read = picture_beside(&name, self.beside);
                        let missing = || Picture { file: Document::new(&name, &[]), px: [size.x as u32, size.y as u32] };
                        self.out.push(Piece::Image(a, b, read.unwrap_or_else(missing)));
                    } else {
                        self.skipped.insert(kind.to_string());
                    }
                }
                "SOLID" if self.solid(e, &tf, color) => {}
                "HATCH" if self.hatch(e, &tf, color) => {}
                "INSERT" => {
                    let name = get(e, 2).unwrap_or_default();
                    if let (Some((base, ents)), true) = (self.d.blocks.get(name), depth < 8) {
                        let local = Tf::new(num(e, 41, 1.0), num(e, 42, 1.0), num(e, 50, 0.0), point(e, 10));
                        let shift = Tf { at: p(-base.x, -base.y), ..Tf::ID };
                        self.entities(ents, shift.then(&local).then(&tf), depth + 1, layer, look);
                    }
                }
                "ATTDEF" | "VERTEX" | "SEQEND" | "POINT" | "VIEWPORT" => {}
                other => {
                    self.skipped.insert(other.to_string());
                }
            }
            k += 1;
        }
    }
}

/// A title block from the DXF drawing `text`: what the block `block` (else the drawing
/// itself) draws inside `area` (`x1,y1,x2,y2` in drawing units; else everything) with
/// the placeholders of `map` for attribute tags and texts. An area lower or narrower
/// than the title block area of the frames sits at its bottom and right edges. The
/// drawing is at 1:`scale`: 20 for one whose sheet is drawn 20 times its size.
pub fn read(text: &str, block: Option<&str>, map: &HashMap<String, String>, area: Option<[f32; 4]>, scale: f32) -> Result<TitleBlock, String> {
    read_beside(text, block, map, area, scale, &|_| None)
}

/// [`read`] with the PNG and JPEG pictures the drawing only names: `beside` gives the content of the file of a name
/// (without its folder) next to the drawing.
pub fn read_beside(text: &str, block: Option<&str>, map: &HashMap<String, String>, area: Option<[f32; 4]>, scale: f32, beside: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<TitleBlock, String> {
    if !(scale.is_finite() && scale > 0.0) {
        return Err(tr("The scale must be greater than 0").into());
    }
    let d = &parse(text)?;
    let unit = d.unit / scale;
    let ents = match block {
        Some(name) => &d.blocks.get(name).or_else(|| d.blocks.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, b)| b)).ok_or_else(|| tr_fmt!("The drawing has no block named {}", name))?.1,
        None => &d.entities,
    };
    // The elements an export of a title block holds, and where its corner is now.
    let (held, ents) = match block.is_none().then(|| held_items(ents)).flatten() {
        Some((held, ents)) => (Some(held), ents),
        None => (None, ents.clone()),
    };
    let origin = held.as_ref().map(|(_, at)| *at * unit);
    let (mut items, r, unmapped, mut skipped) = pieces(d, &ents, map, styles(text), area, unit, origin, beside);
    if let Some((held, _)) = held {
        items = merged(held, items);
    }
    // A box that is no picture of the export names a file beside the drawing.
    for item in &mut items {
        if let FormItem::Image { picture: Some(picture), .. } = item {
            let name = &picture.file.name;
            let read = if picture.px == [0, 0] { picture_beside(name, beside) } else { None };
            if let Some(read) = read {
                *picture = read;
            }
        }
    }
    items.retain(|item| match item {
        FormItem::Image { picture: Some(picture), .. } if no_file(picture) => {
            skipped.insert(picture.file.name.clone());
            false
        }
        _ => true,
    });
    if items.is_empty() {
        return Err(tr("The drawing has nothing in the area of the title block").into());
    }
    Ok(TitleBlock { items, width: r.width(), height: r.height(), unmapped: unmapped.into_iter().collect(), skipped: skipped.into_iter().collect() })
}

/// Whether the drawing is an export of a title block ([`title_block_dxf`]).
pub fn exported(text: &str) -> Result<bool, String> {
    Ok(held_items(&parse(text)?.entities).is_some())
}

/// What `ents` draw inside `area`, as elements of a form: from the top left corner of the title block area, or of an export
/// from its corner `origin`.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn pieces(d: &Drawing, ents: &[Entity], map: &HashMap<String, String>, widths: HashMap<String, f32>, area: Option<[f32; 4]>, unit: f32, origin: Option<P>, beside: &dyn Fn(&str) -> Option<Vec<u8>>) -> (Vec<FormItem>, R, BTreeSet<String>, BTreeSet<String>) {
    let mut w = Walk { d, map, widths, out: Vec::new(), unmapped: BTreeSet::new(), skipped: BTreeSet::new(), own: origin.is_some(), beside };
    w.entities(ents, Tf::new(unit, unit, 0.0, p(0.0, 0.0)), 0, "0", Look { weight: 0.25, dash: false, color: None });
    let r = match area {
        Some([x1, y1, x2, y2]) => R::from_points(p(x1, y1) * unit, p(x2, y2) * unit),
        None => {
            let mut r = R::nothing();
            for piece in &w.out {
                match piece {
                    Piece::Line(a, b, _) | Piece::Fill(a, b, _) | Piece::Image(a, b, _) => {
                        r.extend(*a);
                        r.extend(*b);
                    }
                    Piece::Area(pts, ..) => pts.iter().for_each(|q| r.extend(*q)),
                    Piece::Text { pos, .. } => r.extend(*pos),
                }
            }
            r
        }
    };
    let inside = |q: P| r.expand(0.01).contains(q);
    // Title block coordinates: from the top left corner of the title block area, y
    // down, the rectangle in its bottom right corner.
    let shift = p((TITLE_W - r.width()).max(0.0), (TITLE_H - r.height()).max(0.0));
    let at = |q: P| match origin {
        Some(o) => p(q.x - o.x, o.y - q.y),
        None => p(q.x - r.min.x, r.max.y - q.y) + shift,
    };
    // A line running over the rectangle is cut at its edges.
    let onto = |q: P| p(q.x.clamp(r.min.x, r.max.x), q.y.clamp(r.min.y, r.max.y));
    let clip = |a: P, b: P| r.expand(0.01).clip(a, b).map(|(a, b)| (onto(a), onto(b)));
    let mut items = Vec::new();
    let mut seen = BTreeSet::new();
    for piece in std::mem::take(&mut w.out) {
        match piece {
            Piece::Line(a, b, look) => {
                let Some((a, b)) = clip(a, b).filter(|(a, b)| a.dist(*b) > 1e-4) else { continue };
                let (a, b) = (at(a), at(b));
                // The same line drawn twice (overlapping blocks) is taken once; an export can have two looks on one place.
                let key = |q: P| ((q.x * 100.0).round() as i64, (q.y * 100.0).round() as i64);
                let own = w.own.then(|| ((look.weight * 100.0).round() as i64, look.color, look.dash));
                if !seen.insert((key(a).min(key(b)), key(a).max(key(b)), own)) {
                    continue;
                }
                items.push(FormItem::Line { a, b, width: look.weight, color: look.color, dashed: look.dash, show: Show::default() });
            }
            Piece::Area(pts, holes, color) => {
                let mut f = R::nothing();
                pts.iter().for_each(|q| f.extend(*q));
                if !inside(f.center()) {
                    continue;
                }
                let ring = |ring: Vec<P>| ring.into_iter().map(at).collect::<Vec<P>>();
                let corners = [f.min, p(f.max.x, f.min.y), f.max, p(f.min.x, f.max.y)];
                // A rectangle without a colour is filled in that of the plates.
                if color.is_some() && holes.is_empty() && pts.len() == 4 && corners.iter().all(|c| pts.iter().any(|q| q.dist(*c) < 0.01)) {
                    let f = R::from_points(at(f.min), at(f.max));
                    items.push(FormItem::Rect { a: f.min, b: f.max, width: 0.0, fill: true, color, dashed: false, show: Show::default() });
                } else {
                    items.push(FormItem::Area { pts: ring(pts), holes: holes.into_iter().map(ring).collect(), color, show: Show::default() });
                }
            }
            Piece::Image(a, b, picture) if inside((a + b) * 0.5) => {
                let f = R::from_points(at(a), at(b));
                items.push(FormItem::Image { a: f.min, b: f.max, picture: Some(picture), show: Show::default() });
            }
            Piece::Image(..) => {}
            Piece::Fill(a, b, color) => {
                let f = R::from_points(a, b);
                let (a, b) = (onto(f.min), onto(f.max));
                if b.x - a.x > 1e-3 && b.y - a.y > 1e-3 {
                    let (a, b) = (at(p(a.x, b.y)), at(p(b.x, a.y)));
                    items.push(FormItem::Rect { a, b, width: 0.0, fill: true, color, dashed: false, show: Show::default() });
                }
            }
            // The height of a CAD text is that of its capitals, the size of a text (ISO 3098).
            Piece::Text { pos, text, height, angle, anchor, width, fit, color } if inside(pos) => items.push(FormItem::Text {
                pos: at(pos),
                text: form_text(&text),
                size: height,
                anchor,
                label: false,
                max_width: fit,
                width_factor: crate::model::width_factor(width),
                bold: false,
                italic: false,
                angle: if angle.abs() < 1e-3 { 0.0 } else { angle.rem_euclid(360.0) },
                color,
                show: Show::default(),
            }),
            _ => {}
        }
    }
    (with_boxes(items), r, w.unmapped, w.skipped)
}

/// `items` with a QR code for every square that has a text after [`QR_MARK`] in it, and a picture without its data for
/// every rectangle with one after [`IMAGE_MARK`].
fn with_boxes(mut items: Vec<FormItem>) -> Vec<FormItem> {
    let mut boxed: Vec<(usize, FormItem)> = Vec::new();
    // Boxes on one place share their lines, which the reader takes once: they go when all are found.
    let mut lines: BTreeSet<usize> = BTreeSet::new();
    for (k, item) in items.iter().enumerate() {
        let FormItem::Text { pos, text, .. } = item else { continue };
        let after = |mark: &str| text.get(..mark.len()).filter(|m| m.eq_ignore_ascii_case(mark)).map(|_| text[mark.len()..].trim()).filter(|t| !t.is_empty());
        let made = if let Some(content) = after(QR_MARK) {
            box_around(&items, *pos, true).map(|(r, sides)| (FormItem::qr(r.min, r.width(), content), sides))
        } else if let Some(name) = after(IMAGE_MARK) {
            let picture = Picture { file: Document::new(&file_name(name), &[]), px: [0, 0] };
            box_around(&items, *pos, false).map(|(r, sides)| (FormItem::image(r.min, r.max, Some(picture)), sides))
        } else {
            None
        };
        if let Some((item, sides)) = made {
            lines.extend(sides);
            boxed.push((k, item));
        }
    }
    for (k, item) in boxed {
        items[k] = item;
    }
    let mut i = 0;
    items.retain(|_| {
        i += 1;
        !lines.contains(&(i - 1))
    });
    items
}

/// The smallest rectangle (or square) of four lines around `at` and the lines; of lines on one place the thinnest, as a
/// frame around an element is thicker than the box of its export.
fn box_around(items: &[FormItem], at: P, square: bool) -> Option<(R, [usize; 4])> {
    let near = |a: f32, b: f32| (a - b).abs() < 0.05;
    let lines: Vec<(usize, R, f32)> = items.iter().enumerate().filter_map(|(i, item)| if let FormItem::Line { a, b, width, .. } = item { Some((i, R::from_points(*a, *b), *width)) } else { None }).collect();
    let side = |from: P, to: P| {
        let on = lines.iter().filter(|(_, l, _)| near(l.min.x, from.x) && near(l.min.y, from.y) && near(l.max.x, to.x) && near(l.max.y, to.y));
        on.min_by(|a, b| a.2.total_cmp(&b.2)).map(|(i, ..)| *i)
    };
    let level = || lines.iter().map(|(_, l, _)| *l).filter(|l| near(l.min.y, l.max.y) && l.min.x <= at.x && at.x <= l.max.x && l.width() > 1.0);
    let mut best: Option<(R, [usize; 4])> = None;
    for top in level().filter(|l| l.min.y <= at.y) {
        for bottom in level().filter(|l| l.max.y >= at.y && near(l.min.x, top.min.x) && near(l.max.x, top.max.x)) {
            let r = R { min: top.min, max: bottom.max };
            // A square drawn by hand is not exact.
            let fits = r.height() > 1.0 && (!square || (r.width() - r.height()).abs() < (r.width() * 0.02).max(0.05));
            if !fits || best.as_ref().is_some_and(|(b, _)| b.width() * b.height() <= r.width() * r.height()) {
                continue;
            }
            let (a, b) = (r.min, r.max);
            if let (Some(t), Some(u), Some(l), Some(m)) = (side(a, p(b.x, a.y)), side(p(a.x, b.y), b), side(a, p(a.x, b.y)), side(p(b.x, a.y), b)) {
                best = Some((r, [t, u, l, m]));
            }
        }
    }
    best
}

/// The elements in the field of an exported title block with its insertion point, and the other entities; `None` for any
/// other drawing.
#[allow(clippy::type_complexity)]
fn held_items(ents: &[Entity]) -> Option<((Vec<FormItem>, P), Vec<Entity>)> {
    let i = ents.iter().position(|e| get(e, 0) == Some("INSERT") && get(e, 2) == Some(TITLE_BLOCK))?;
    let mut k = i + 1;
    let items = title_block_items(&attribs_of(ents, &mut k))?;
    Some(((items, point(&ents[i], 10)), ents[..i].iter().chain(&ents[k..]).cloned().collect()))
}

/// What the drawing of one element of an export is read as.
fn drawn(item: &FormItem) -> Vec<FormItem> {
    let item = std::slice::from_ref(item);
    let text = title_block_dxf(item, &title_block_pictures(item, "p", |_, _| false), None);
    // Without the field: the drawing alone, from the corner of the form.
    let Ok(d) = parse(&text) else { return Vec::new() };
    let Some((_, ents)) = held_items(&d.entities) else { return Vec::new() };
    let (map, area) = (HashMap::new(), None);
    pieces(&d, &ents, &map, styles(&text), area, 1.0, Some(p(0.0, 0.0)), &|_| None).0
}

/// Whether the file of a picture was not found beside the drawing.
fn no_file(picture: &Picture) -> bool {
    picture.file.data.is_empty()
}

/// The picture of an element after its drawing was read: the file beside the drawing is what the CAD program shows, also
/// when it was replaced by another picture of its name.
fn take_picture(item: &mut FormItem, found: &FormItem) {
    if let (FormItem::Image { picture: Some(held), .. }, FormItem::Image { picture: Some(read), .. }) = (item, found) {
        if !no_file(read) && read.file.data != held.file.data {
            *held = read.clone();
        }
    }
}

/// Whether the element `found` can be the held one moved or resized: a picture of the same content, or of the same size
/// in pixels when its file is missing.
fn may_be(held: &FormItem, found: &FormItem) -> bool {
    match (held, found) {
        (FormItem::Image { picture: Some(held), .. }, FormItem::Image { picture: Some(read), .. }) => {
            if no_file(read) { read.px == held.px || read.file.name == held.file.name } else { read.file.data == held.file.data }
        }
        _ => true,
    }
}

/// Whether two elements read from a drawing are the same, the second one moved by `d`.
fn same(a: &FormItem, b: &FormItem, d: P) -> bool {
    let near = |x: P, y: P| (x + d).dist(y) < 0.02;
    let close = |x: f32, y: f32| (x - y).abs() < 0.01;
    match (a, b) {
        (FormItem::Line { a, b, width, color, dashed, .. }, FormItem::Line { a: a2, b: b2, width: w2, color: c2, dashed: d2, .. }) => {
            (near(*a, *a2) && near(*b, *b2) || near(*a, *b2) && near(*b, *a2)) && close(*width, *w2) && color == c2 && dashed == d2
        }
        (FormItem::Rect { a, b, color, .. }, FormItem::Rect { a: a2, b: b2, color: c2, .. }) => near(*a, *a2) && near(*b, *b2) && color == c2,
        (FormItem::Image { a, b, .. }, FormItem::Image { a: a2, b: b2, .. }) => near(*a, *a2) && near(*b, *b2),
        (
            FormItem::Text { pos, text, size, anchor, angle, color, .. },
            FormItem::Text { pos: p2, text: t2, size: s2, anchor: n2, angle: g2, color: c2, .. },
        ) => near(*pos, *p2) && text == t2 && close(*size, *s2) && anchor == n2 && (angle - g2).abs() < 0.05 && color == c2,
        (FormItem::Qr { a, size, text, .. }, FormItem::Qr { a: a2, size: s2, text: t2, .. }) => near(*a, *a2) && close(*size, *s2) && text == t2,
        (FormItem::Area { pts, holes, color, .. }, FormItem::Area { pts: p2, holes: h2, color: c2, .. }) => {
            // A CAD program can begin an outline at another corner.
            let ring = |a: &[P], b: &[P]| a.len() == b.len() && a.iter().all(|x| b.iter().any(|y| near(*x, *y)));
            ring(pts, p2) && holes.len() == h2.len() && holes.iter().all(|h| h2.iter().any(|k| ring(h, k))) && color == c2
        }
        _ => false,
    }
}

/// A corner of an element, to find where it moved to.
fn corner(item: &FormItem) -> P {
    match item {
        FormItem::Line { a, b, .. } => p(a.x.min(b.x), a.y.min(b.y)),
        FormItem::Rect { a, .. } | FormItem::Image { a, .. } | FormItem::Qr { a, .. } => *a,
        FormItem::Text { pos, .. } => *pos,
        FormItem::Area { pts, .. } => pts.iter().copied().reduce(|a, b| p(a.x.min(b.x), a.y.min(b.y))).unwrap_or_default(),
    }
}

/// The elements `held` by an export after its drawing was changed to `found`: an element drawn as before stays with all
/// its settings, one that was moved as a whole moves, one that is gone goes. What else the drawing has comes as it is
/// drawn, a text with the settings of the element that had it.
fn merged(held: Vec<FormItem>, found: Vec<FormItem>) -> Vec<FormItem> {
    let mut used = vec![false; found.len()];
    let place = |parts: &[FormItem], d: P, free: Option<&[bool]>| -> Option<Vec<usize>> {
        parts.iter().map(|part| (0..found.len()).find(|&i| free.is_none_or(|used| !used[i]) && same(part, &found[i], d))).collect()
    };
    let mut held: Vec<_> = held.into_iter().map(|item| (drawn(&item), item)).collect();
    // Two elements can share a line, which the reader takes once.
    let mut kept: Vec<bool> = held.iter_mut().map(|(parts, item)| {
        // Pictures are never taken once for two: each its own, the one of its content first.
        let at = match parts.as_slice() {
            [part @ FormItem::Image { .. }] => (0..found.len()).filter(|&i| !used[i] && same(part, &found[i], p(0.0, 0.0))).min_by_key(|&i| !may_be(item, &found[i])).map(|i| vec![i]),
            _ => place(parts, p(0.0, 0.0), None),
        };
        at.iter().flatten().for_each(|&i| {
            used[i] = true;
            take_picture(item, &found[i]);
        });
        at.is_some()
    }).collect();
    let mut gone: Vec<FormItem> = Vec::new();
    let mut out = Vec::new();
    // How far the elements that took a line were moved: others moved as far can share it.
    let mut shift: Vec<Option<P>> = vec![None; found.len()];
    for ((parts, mut item), kept) in held.into_iter().zip(&mut kept) {
        if !*kept {
            let moved = (0..found.len()).filter(|&i| (!used[i] || shift[i].is_some()) && may_be(&item, &found[i])).find_map(|i| {
                let d = corner(&found[i]) - corner(&parts[0]);
                let shared = |k: usize| matches!(found[k], FormItem::Line { .. }) && shift[k].is_some_and(|s| s.dist(d) < 0.02);
                let taken: Vec<bool> = (0..found.len()).map(|k| used[k] && !shared(k)).collect();
                place(&parts, d, Some(&taken)).map(|at| (d, at))
            });
            if let Some((d, at)) = moved {
                at.into_iter().for_each(|i| {
                    used[i] = true;
                    shift[i] = Some(d);
                    take_picture(&mut item, &found[i]);
                });
                item.translate(d);
                *kept = true;
            }
        }
        if *kept { out.push(item) } else { gone.push(item) }
    }
    let first = out.len();
    for (mut item, _) in found.into_iter().zip(used).filter(|(_, used)| !used) {
        match &mut item {
            // A picture that was resized; any other is a new one.
            FormItem::Image { .. } => {
                if let Some(i) = gone.iter().position(|g| matches!(g, FormItem::Image { .. }) && may_be(g, &item)) {
                    if let (FormItem::Image { picture, show, .. }, FormItem::Image { picture: old, show: when, .. }) = (&mut item, gone.remove(i)) {
                        (*picture, *show) = (old, when);
                    }
                }
            }
            FormItem::Text { text, label, max_width, bold, italic, show, .. } => {
                let old = gone.iter().position(|g| matches!(g, FormItem::Text { text: t, .. } if t == text));
                if let Some(FormItem::Text { label: l, max_width: m, bold: b, italic: i, show: s, .. }) = old.map(|i| gone.remove(i)) {
                    (*label, *max_width, *bold, *italic, *show) = (l, m, b, i, s);
                }
            }
            // An area that was resized or has another colour.
            FormItem::Area { pts, holes, show, .. } => {
                let old = gone.iter().position(|g| matches!(g, FormItem::Area { pts: p2, holes: h2, .. } if p2.len() == pts.len() && h2.len() == holes.len()));
                if let Some(i) = old {
                    *show = gone.remove(i).show().clone();
                }
            }
            // A code that was resized or has another content.
            FormItem::Qr { text, show, .. } => {
                let codes = || gone.iter().enumerate().filter_map(|(i, g)| if let FormItem::Qr { text, .. } = g { Some((i, text)) } else { None });
                if let Some((i, _)) = codes().find(|(_, t)| *t == text).or_else(|| codes().next()) {
                    *show = gone.remove(i).show().clone();
                }
            }
            _ => {}
        }
        out.push(item);
    }
    keep_conditions(&mut out[first..], &gone);
    out
}

/// Whether the line `new` is `old` with another length: on the same straight line, from one of its ends the same way.
fn lengthened(old: (P, P), new: (P, P)) -> bool {
    [(old.0, old.1), (old.1, old.0)].into_iter().any(|(a, b)| {
        [(new.0, new.1), (new.1, new.0)].into_iter().any(|(c, d)| {
            let (u, v) = (b - a, d - c);
            let long = u.x.hypot(u.y) * v.x.hypot(v.y);
            a.dist(c) < 0.05 && long > 0.0 && (u.x * v.y - u.y * v.x).abs() < long * 0.002 && u.x * v.x + u.y * v.y > 0.0
        })
    })
}

/// Lines and rectangles of the drawing `new` that are `gone` ones with another size get their conditions.
fn keep_conditions(new: &mut [FormItem], gone: &[FormItem]) {
    let free = |item: &FormItem| *item.show() == Show::default();
    for old in gone.iter().filter(|g| !free(g)) {
        match old {
            FormItem::Line { a, b, .. } => {
                let line = new.iter_mut().find(|i| free(i) && matches!(i, FormItem::Line { a: c, b: d, .. } if lengthened((*a, *b), (*c, *d))));
                if let Some(line) = line {
                    *line.show_mut() = old.show().clone();
                }
            }
            FormItem::Rect { a, b, .. } => {
                let corners = |r: R| [r.min, p(r.max.x, r.min.y), r.max, p(r.min.x, r.max.y)];
                let c = corners(R::from_points(*a, *b));
                // The sides at a corner that stayed give the new rectangle.
                let mut ends: Vec<P> = Vec::new();
                for item in new.iter_mut().filter(|i| free(i)) {
                    let same = match item {
                        FormItem::Rect { a, b, .. } => corners(R::from_points(*a, *b)).iter().zip(&c).any(|(p, q)| p.dist(*q) < 0.05),
                        FormItem::Line { a, b, .. } if (0..4).any(|i| lengthened((c[i], c[(i + 1) % 4]), (*a, *b))) => {
                            ends.extend([*a, *b]);
                            true
                        }
                        _ => false,
                    };
                    if same {
                        *item.show_mut() = old.show().clone();
                    }
                }
                let Some(now) = ends.iter().map(|e| R::from_points(*e, *e)).reduce(|r, e| R::from_points(p(r.min.x.min(e.min.x), r.min.y.min(e.min.y)), p(r.max.x.max(e.max.x), r.max.y.max(e.max.y)))) else { continue };
                let corner = |q: P| corners(now).iter().any(|c| c.dist(q) < 0.05);
                for item in new.iter_mut().filter(|i| free(i)) {
                    if matches!(item, FormItem::Line { a, b, .. } if corner(*a) && corner(*b)) {
                        *item.show_mut() = old.show().clone();
                    }
                }
            }
            _ => {}
        }
    }
}

/// The scale to suggest for a title block read at 1:1: 1 when it fits the title block area, else the first usual scale at
/// which it does and its smallest text has the height of a label.
pub fn suggested_scale(tb: &TitleBlock) -> f32 {
    const LABEL: f32 = 2.5;
    let smallest = tb.items.iter().filter_map(|i| if let FormItem::Text { size, .. } = i { Some(*size) } else { None }).reduce(f32::min).unwrap_or(0.0);
    let width = TITLE_W + 1.0;
    if tb.width <= width {
        return 1.0;
    }
    let scales = [2.0, 2.5, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 250.0, 500.0, 1000.0];
    scales.into_iter().find(|s| tb.width / s <= width && smallest / s <= LABEL).unwrap_or(1.0)
}

#[cfg(test)]
mod tests;
