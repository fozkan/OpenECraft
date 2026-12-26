//! DXF import (ASCII DXF, R12 … 2018): an old drawing as graphics on a new schematic
//! page – lines, polylines (their bulges as arcs), circles, arcs, ellipses, splines,
//! texts and block references (also those of dimensions) on the layers of the drawing,
//! scaled to fit the drawing area of the page. Circles, arcs and ellipses stay such
//! shapes; splines and parts of ellipses become polylines along the curve.

use openecraft_i18n::tr;
use crate::geom::{p, P};
use crate::model::*;
use std::collections::{BTreeSet, HashMap};

pub mod title_block;

pub use crate::dxf_geometry::*;

/// How the drawing is put on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct DxfOptions {
    /// Scale down drawings that do not fit into the drawing area (keeps 1:1 otherwise).
    pub fit: bool,
    /// Blocks become symbols, their references placed symbols and the attributes the
    /// mapping names their tag and properties (`None`: everything is graphics).
    pub symbols: Option<AttMap>,
}

impl Default for DxfOptions {
    fn default() -> Self {
        DxfOptions { fit: true, symbols: None }
    }
}

/// What an import brought in.
#[derive(Clone, Debug, PartialEq)]
pub struct DxfImport {
    pub page: usize,
    /// Straight lines.
    pub lines: usize,
    /// Graphic elements of every kind: lines, polylines, circles, arcs, ellipses.
    pub shapes: usize,
    pub texts: usize,
    /// Placed symbols (with `DxfOptions::symbols`).
    pub symbols: usize,
    /// Layers of the drawing the page uses (added to the project's layers).
    pub layers: Vec<String>,
    /// Scale from drawing millimetres to the page.
    pub scale: f32,
    /// Bounds of the decoded geometry in drawing millimetres (y up).
    pub source_min: P,
    pub source_max: P,
    /// Page position corresponding to the drawing's top-left bound.
    pub page_origin: P,
    /// Entity types that are not imported (images, hatches with boundaries of splines, …).
    pub skipped: Vec<String>,
}

/// Whether two closed shapes have the same outline, up to rounding.
fn same_outline(a: &Shape, b: &Shape) -> bool {
    let near = |p: P, q: P| p.dist(q) < 0.01;
    a.kind == b.kind
        && match a.kind {
            ShapeKind::Polygon => same_ring(&a.pts, &b.pts),
            ShapeKind::Circle => near(a.a, b.a) && (a.a.dist(a.b) - b.a.dist(b.b)).abs() < 0.01,
            _ => near(a.a, b.a) && near(a.b, b.b) && (a.angle - b.angle).abs() < 0.01,
        }
}

/// Takes out the outlines a hatch of the same boundary is drawn over: a CAD drawing holds a filled shape as both, a page
/// as one shape in the colour and on the layer of the hatch, with the line width of the outline. Gives how many.
fn merge_fills(shapes: &mut Vec<Shape>) -> usize {
    let left = |s: &Shape| match s.kind {
        ShapeKind::Polygon => s.pts.iter().map(|q| q.x).reduce(f32::min),
        ShapeKind::Circle => Some(s.a.x - s.a.dist(s.b)),
        ShapeKind::Ellipse => Some(s.a.x.min(s.b.x)),
        _ => None,
    };
    let merged = outlines_of_fills(shapes.len(), |i| Some((left(&shapes[i])?, shapes[i].fill)), |a, b| same_outline(&shapes[a], &shapes[b]));
    for (&outline, &fill) in &merged {
        shapes[fill].width = shapes[fill].width.max(shapes[outline].width);
    }
    let mut i = 0;
    shapes.retain(|_| {
        i += 1;
        !merged.contains_key(&(i - 1))
    });
    merged.len()
}

/// Inserts a DXF drawing as a new schematic page after `after`.
pub fn import_page(prj: &mut Project, text: &str, description: &str, after: usize, opts: DxfOptions) -> Result<DxfImport, String> {
    import_with(prj, text, description, after, opts, 1.0)
}

/// [`import_page`] with texts of at least the height `smallest`.
fn import_with(prj: &mut Project, text: &str, description: &str, after: usize, opts: DxfOptions, smallest: f32) -> Result<DxfImport, String> {
    let d = parse(text)?;
    let mut geo = Vec::new();
    let mut skipped = BTreeSet::new();
    let unit = Tf::new(d.unit, d.unit, 0.0, p(0.0, 0.0));
    let (rest, inserts) = match &opts.symbols {
        Some(map) => symbols::split(&d, map),
        None => (d.entities.clone(), Vec::new()),
    };
    entities_looked(&d, &rest, unit, 0, "0", &mut geo, &mut skipped);
    // The references count for the bounds and the scale, though they are no graphics.
    let flat = geo.len();
    for ins in &inserts {
        entities_looked(&d, std::slice::from_ref(&ins.ent), unit, 0, "0", &mut geo, &mut skipped);
    }
    if geo.is_empty() {
        return Err(tr("The DXF file contains nothing that can be imported").into());
    }
    let (mut min, mut max) = (p(f32::MAX, f32::MAX), p(f32::MIN, f32::MIN));
    let mut extend = |q: P| {
        min = p(min.x.min(q.x), min.y.min(q.y));
        max = p(max.x.max(q.x), max.y.max(q.y));
    };
    for g in geo.iter().map(|(_, g)| g.clone().plain()) {
        match &g {
            Geo::Styled(..) => unreachable!("plain element"),
            Geo::Line(a, b, _) => {
                extend(*a);
                extend(*b);
            }
            Geo::Poly(pts, ..) => pts.iter().for_each(|q| extend(*q)),
            Geo::Circle(c, r, _) => arc_points(*c, *r, 0.0, 360.0).into_iter().for_each(&mut extend),
            Geo::Arc(c, r, start, sweep, _) => arc_points(*c, *r, *start, start + sweep).into_iter().for_each(&mut extend),
            Geo::Ellipse(c, m, ratio, _) => ellipse_points(*c, *m, *ratio, 0.0, std::f32::consts::TAU).into_iter().for_each(&mut extend),
            Geo::Text { pos, .. } => extend(*pos),
        }
    }
    let (w, h) = ((max.x - min.x).max(1e-3), (max.y - min.y).max(1e-3));
    // Drawing area of the new page above the title block.
    let area = crate::frame::project_default(prj).area();
    let area = (area.min.x, area.min.y, area.max.x - 5.0, area.max.y - 5.0);
    let (aw, ah) = (area.2 - area.0, area.3 - area.1);
    let scale = if opts.fit { (aw / w).min(ah / h).min(1.0) } else { 1.0 };
    // DXF y up → page y down; the drawing's top left corner at the area's.
    let to_page = |q: P| p(area.0 + (q.x - min.x) * scale, area.1 + (max.y - q.y) * scale);
    // The layers of the drawing, with the state the drawing gives them; layer 0 is the
    // page's default layer. Layer names are the same in any case, as in CAD programs:
    // a layer the project has already takes the elements. The layers of an export of
    // OpenECraft go back to the layers they were written from.
    let exported = crate::dxf::exported_layers(prj);
    let mut names: HashMap<String, String> = HashMap::new();
    for (name, _) in &geo {
        let key = name.to_lowercase();
        if name.is_empty() || name == "0" || names.contains_key(&key) {
            continue;
        }
        let known = exported.get(&key).or_else(|| prj.layers.iter().find(|l| l.name.to_lowercase() == key).map(|l| &l.name)).cloned();
        let name = known.unwrap_or_else(|| {
            let own = d.layers.iter().find(|l| l.name.to_lowercase() == key);
            let (visible, locked, print, color) = own.map_or((true, false, true, None), |l| (l.visible, l.locked, l.print, l.color));
            prj.layers.push(crate::model::graphics::Layer { name: name.clone(), visible, locked, print, color, ..Default::default() });
            name.clone()
        });
        names.insert(key, name);
    }
    let used: BTreeSet<String> = names.values().filter(|n| !n.is_empty()).cloned().collect();
    let at = crate::ops::add_page(prj, PageKind::Schematic, after + 1);
    prj.pages[at].description = description.to_string();
    let (mut lines, mut shapes, mut texts) = (0, 0, 0);
    for (layer, g) in geo.into_iter().take(flat) {
        let look = g.look();
        let g = g.plain();
        let id = prj.new_id();
        let layer = if layer == "0" { String::new() } else { names.get(&layer.to_lowercase()).cloned().unwrap_or(layer) };
        // White lines and texts are invisible on the page, as the colour of a layer is (`layer_color`).
        let seen = |c: Option<[u8; 3]>| c.filter(|c| *c != [255, 255, 255]);
        let color = if look.fill { look.color } else { seen(look.color) };
        let shape = |kind, a, b, dashed| Shape { id, kind, a, b, dashed, color, width: look.width, layer: layer.clone(), ..Default::default() };
        let s = match g {
            Geo::Styled(..) => unreachable!("plain element"),
            Geo::Line(a, b, dashed) => {
                let (a, b) = (to_page(a), to_page(b));
                if (a.x - b.x).abs() + (a.y - b.y).abs() < 1e-4 {
                    continue;
                }
                lines += 1;
                shape(ShapeKind::Line, a, b, dashed)
            }
            Geo::Poly(pts, closed, dashed) => {
                let mut pts: Vec<P> = pts.into_iter().map(to_page).collect();
                pts.dedup_by(|a, b| (a.x - b.x).abs() + (a.y - b.y).abs() < 1e-4);
                match (pts.len(), closed) {
                    (0 | 1, _) => continue,
                    (2, _) => {
                        lines += 1;
                        shape(ShapeKind::Line, pts[0], pts[1], dashed)
                    }
                    (_, true) => Shape { pts, fill: look.fill, ..shape(ShapeKind::Polygon, P::default(), P::default(), dashed) },
                    (_, false) => Shape { pts, ..shape(ShapeKind::Polyline, P::default(), P::default(), dashed) },
                }
            }
            Geo::Circle(c, r, dashed) => {
                let a = to_page(c);
                Shape { fill: look.fill, ..shape(ShapeKind::Circle, a, a + p(r * scale, 0.0), dashed) }
            }
            Geo::Arc(c, r, start, sweep, dashed) => {
                let s = start.to_radians();
                Shape { sweep, ..shape(ShapeKind::Arc, to_page(c), to_page(p(c.x + r * s.cos(), c.y + r * s.sin())), dashed) }
            }
            Geo::Ellipse(c, m, ratio, dashed) => {
                let (major, centre) = (m.x.hypot(m.y) * scale, to_page(c));
                let half = p(major, major * ratio);
                Shape { angle: m.y.atan2(m.x).to_degrees().rem_euclid(360.0), fill: look.fill, ..shape(ShapeKind::Ellipse, centre - half, centre + half, dashed) }
            }
            Geo::Text { pos, text, height, angle, align, color, width } => {
                // The height of a CAD text is that of its capitals, as a size of ISO 3098.
                let size = (height * scale).max(smallest);
                prj.pages[at].texts.push(TextItem { id, pos: to_page(pos), text, size, angle: angle.rem_euclid(360.0), align, color: seen(color), layer, width_factor: width, ..Default::default() });
                texts += 1;
                continue;
            }
        };
        prj.pages[at].graphics_mut().shapes_mut().push(s);
        shapes += 1;
    }
    shapes -= merge_fills(prj.pages[at].graphics_mut().shapes_mut());
    let symbols = symbols::place(prj, at, &d, &inserts, scale, to_page);
    Ok(DxfImport { page: at, lines, shapes, texts, symbols, layers: used.into_iter().collect(), scale, source_min: min, source_max: max,
        page_origin: p(area.0, area.1), skipped: skipped.into_iter().collect() })
}

mod insert;
mod propose;
mod symbols;
pub use insert::DrawingClip;
pub use propose::{propose, tagged_blocks};
pub use symbols::{AttMap, AttTarget};

#[cfg(test)]
mod tests;
