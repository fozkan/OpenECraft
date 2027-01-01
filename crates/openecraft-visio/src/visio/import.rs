//! Import of Microsoft Visio drawings (`.vsdx` OPC ZIP archives and `.vdx` XML drawings)
//! into an OpenECraft [`Project`].

use openecraft_core::frame;
use openecraft_core::geom::{p, P};
use openecraft_core::model::{PageKind, Project, Shape, ShapeKind, TextItem, VAnchor};
use openecraft_core::ops;
use openecraft_core::symbols::Anchor;
use openecraft_core::xml::{self, Element};
use openecraft_core::zip;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, HashMap, HashSet};

const MM_PER_INCH: f64 = 25.4;
/// The largest number of inches read from a file (25 km); larger or not finite values are left out.
const MAX_INCHES: f64 = 1.0e6;
/// The farthest a point may lie on a page, in inches: nested groups multiply their factors.
const MAX_PAGE_INCHES: f64 = 1.0e9;
/// Deepest nesting of shapes inside of masters (the shapes of a page are limited by the XML reader).
const MAX_SHAPE_DEPTH: usize = 32;
/// How much a drawing may read (elements of the file, `shape_weight`) and draw (lines, ellipses
/// and texts) from its masters.
const MAX_MASTER_ELEMENTS: usize = 50_000_000;
const MAX_MASTER_ITEMS: usize = 1_000_000;

/// Options controlling how Visio pages are placed onto OpenECraft schematic sheets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// Scale down drawings larger than the page's drawing area so everything stays visible.
    pub fit: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { fit: true }
    }
}

/// Result of importing a Visio document.
#[derive(Clone, Debug, PartialEq)]
pub struct Import {
    pub project: Project,
    /// Notes about parts of the file that were skipped or approximated.
    pub left_out: Vec<String>,
}

/// Imports a `.vsdx` or `.vdx` file with default options (`fit = true`).
pub fn import(bytes: &[u8]) -> Result<Import, String> {
    import_with(bytes, Options::default())
}

/// Imports a `.vsdx` (ZIP) or `.vdx` (XML) Visio document into a new OpenECraft [`Project`].
pub fn import_with(bytes: &[u8], options: Options) -> Result<Import, String> {
    let mut prj = Project::default();
    prj.pages.clear();
    let skipped = if bytes.starts_with(b"PK\x03\x04") {
        read_vsdx(bytes, options, &mut prj)?
    } else {
        read_vdx(bytes, options, &mut prj)?
    };
    if prj.pages.is_empty() {
        return Err(tr("The Visio file contains no pages").to_string());
    }
    let mut left_out = Vec::new();
    if skipped.rows > 0 {
        left_out.push(tr_fmt!("{} Visio geometry rows of an unknown kind were left out", skipped.rows));
    }
    if skipped.masters > 0 {
        left_out.push(tr_fmt!("{} shapes refer to a master (stencil) that was not found in the file: only their texts were imported", skipped.masters));
    }

    Ok(Import { project: prj, left_out })
}

/// Adds a page with what was collected from its shapes.
fn place_page(prj: &mut Project, name: &str, height_in: f64, mut prims: Vec<ParsedPrim>, options: Options) {
    let idx = prj.pages.len();
    let area = frame::project_default(prj).area();
    let draw_area = (area.min.x + 2.0, area.min.y + 2.0, area.max.x - 2.0, area.max.y - 2.0);
    let (aw, ah) = ((draw_area.2 - draw_area.0).max(10.0), (draw_area.3 - draw_area.1).max(10.0));

    prims.retain(ParsedPrim::is_drawable);

    let at = ops::add_page(prj, PageKind::Schematic, idx);
    prj.pages[at].description = name.to_string();
    if !name.is_empty() && prj.pages[at].name.is_empty() {
        prj.pages[at].name = format!("{}", idx + 1);
    }

    if prims.is_empty() {
        return;
    }

    // Compute bounds in mm (y down: y_mm = (page_h - y_in) * 25.4).
    let page_h_in = height_in.max(1.0);
    let to_mm = |x_in: f64, y_in: f64| p((x_in * MM_PER_INCH) as f32, ((page_h_in - y_in) * MM_PER_INCH) as f32);

    let (mut min, mut max) = (p(f32::MAX, f32::MAX), p(f32::MIN, f32::MIN));
    let mut extend = |q: P| {
        min = p(min.x.min(q.x), min.y.min(q.y));
        max = p(max.x.max(q.x), max.y.max(q.y));
    };
    for pr in &prims {
        match pr {
            ParsedPrim::Poly { pts, .. } => {
                for &(x, y) in pts {
                    extend(to_mm(x, y));
                }
            }
            ParsedPrim::Ellipse { cx, cy, rx, ry, .. } => {
                extend(to_mm(cx - rx, cy - ry));
                extend(to_mm(cx + rx, cy + ry));
            }
            ParsedPrim::Text { x, y, .. } => extend(to_mm(*x, *y)),
        }
    }

    let (w, h) = ((max.x - min.x).max(1e-3), (max.y - min.y).max(1e-3));
    let fits_directly = min.x >= draw_area.0 && min.y >= draw_area.1 && max.x <= draw_area.2 && max.y <= draw_area.3;
    let (scale, ox, oy) = if fits_directly {
        (1.0f32, 0.0f32, 0.0f32)
    } else {
        let s = if options.fit { (aw / w).min(ah / h).min(1.0) } else { 1.0 };
        (s, draw_area.0 - min.x * s, draw_area.1 - min.y * s)
    };
    let map_pt = |x_in: f64, y_in: f64| {
        let q = to_mm(x_in, y_in);
        p(ox + q.x * scale, oy + q.y * scale)
    };

    for pr in prims {
        let id = prj.new_id();
        match pr {
            ParsedPrim::Poly { pts, closed, width_mm, color, dashed, fill } => {
                let mut mpts: Vec<P> = pts.into_iter().map(|(x, y)| map_pt(x, y)).collect();
                mpts.dedup_by(|a, b| (a.x - b.x).abs() + (a.y - b.y).abs() < 1e-4);
                if mpts.len() < 2 {
                    continue;
                }
                let shape = if mpts.len() == 2 && !closed {
                    Shape {
                        id,
                        kind: ShapeKind::Line,
                        a: mpts[0],
                        b: mpts[1],
                        dashed,
                        width: (width_mm * scale).max(0.0),
                        color,
                        ..Default::default()
                    }
                } else if closed {
                    Shape {
                        id,
                        kind: ShapeKind::Polygon,
                        pts: mpts,
                        dashed,
                        width: (width_mm * scale).max(0.0),
                        color,
                        fill,
                        ..Default::default()
                    }
                } else {
                    Shape {
                        id,
                        kind: ShapeKind::Polyline,
                        pts: mpts,
                        dashed,
                        width: (width_mm * scale).max(0.0),
                        color,
                        ..Default::default()
                    }
                };
                prj.pages[at].graphics_mut().shapes_mut().push(shape);
            }
            ParsedPrim::Ellipse { cx, cy, rx, ry, width_mm, color, dashed, fill } => {
                let center = map_pt(cx, cy);
                let rx_mm = (rx * MM_PER_INCH) as f32 * scale;
                let ry_mm = (ry * MM_PER_INCH) as f32 * scale;
                let shape = if (rx_mm - ry_mm).abs() < 0.05 {
                    Shape {
                        id,
                        kind: ShapeKind::Circle,
                        a: center,
                        b: center + p(rx_mm, 0.0),
                        dashed,
                        width: (width_mm * scale).max(0.0),
                        color,
                        fill,
                        ..Default::default()
                    }
                } else {
                    Shape {
                        id,
                        kind: ShapeKind::Ellipse,
                        a: center - p(rx_mm, ry_mm),
                        b: center + p(rx_mm, ry_mm),
                        dashed,
                        width: (width_mm * scale).max(0.0),
                        color,
                        fill,
                        ..Default::default()
                    }
                };
                prj.pages[at].graphics_mut().shapes_mut().push(shape);
            }
            ParsedPrim::Text { x, y, text, size_mm, color, align, valign, angle_deg } => {
                let size = (size_mm * scale).max(1.0);
                prj.pages[at].texts.push(TextItem {
                    id,
                    pos: map_pt(x, y),
                    text,
                    size,
                    color,
                    angle: angle_deg.rem_euclid(360.0),
                    align,
                    valign,
                    ..Default::default()
                });
            }
        }
    }
}

/// Whether an element that ends inside of `around` is a shape of the page itself, not of a group; `page`: how deep the
/// element of the page is. Only the first `<Shapes>` of a page counts.
fn is_page_shape(around: &[Element], el: &Element, page: usize) -> bool {
    el.name == "Shape" && around.len() == page + 2 && around[page + 1].name == "Shapes" && around[page].child("Shapes").is_none()
}

/// Reads the pages into `prj`. A shape is drawn as soon as it is read and not kept: the elements of a large drawing take
/// many times the memory of the file.
fn read_vsdx(bytes: &[u8], options: Options, prj: &mut Project) -> Result<Skipped, String> {
    let entries = zip::read_zip(bytes)?;
    let mut map: HashMap<String, Vec<u8>> = HashMap::with_capacity(entries.len());
    for (k, v) in entries {
        map.insert(k.replace('\\', "/"), v);
    }

    // Parse relationship target map from visio/pages/_rels/pages.xml.rels
    let rel_targets = parse_rels(&map, "visio/pages/_rels/pages.xml.rels", "visio/pages");

    // Order pages according to visio/pages/pages.xml when present
    let mut ordered: Vec<(String, f64, String)> = Vec::new();
    if let Some(pages_bytes) = map.get("visio/pages/pages.xml") {
        if let Ok(pages_root) = xml::parse(&String::from_utf8_lossy(pages_bytes)) {
            for (idx, pg) in pages_root.children("Page").enumerate() {
                let name = pg.attr("Name").or_else(|| pg.attr("NameU")).map(str::to_string).unwrap_or_else(|| format!("Page {}", idx + 1));
                let height_in = pg.child("PageSheet").and_then(|ps| cell_f64(ps, "PageHeight")).unwrap_or(11.6929);
                let target = pg
                    .child("Rel")
                    .and_then(|r| r.attr("id").or_else(|| r.attr("r:id")))
                    .and_then(|rid| rel_targets.get(rid))
                    .cloned()
                    .unwrap_or_else(|| format!("visio/pages/page{}.xml", idx + 1));
                ordered.push((name, height_in, target));
            }
        }
    }

    if ordered.is_empty() {
        let mut keys: Vec<String> = map
            .keys()
            .filter(|k| k.starts_with("visio/pages/page") && k.ends_with(".xml") && k.as_str() != "visio/pages/pages.xml")
            .cloned()
            .collect();
        keys.sort();
        for (idx, k) in keys.into_iter().enumerate() {
            ordered.push((format!("Page {}", idx + 1), 11.6929, k));
        }
    }

    let masters = read_vsdx_masters(&map);
    let mut walk = Walk::new(&masters);
    let mut seen = HashSet::new();
    for (name, height_in, path) in ordered {
        // Every page has a part of its own.
        if !seen.insert(path.clone()) {
            continue;
        }
        let Some(xml_bytes) = map.remove(&path) else { continue };
        xml::parse_with(&String::from_utf8_lossy(&xml_bytes), &mut |around, el| {
            if is_page_shape(around, &el, 0) {
                collect_shape(&el, Place::page(), &mut walk)?;
                return Ok(None);
            }
            Ok(Some(el))
        })?;
        place_page(prj, &name, height_in, std::mem::take(&mut walk.out), options);
    }
    Ok(walk.skipped)
}

fn read_vsdx_masters(map: &HashMap<String, Vec<u8>>) -> HashMap<String, Element> {
    let mut masters = HashMap::new();

    // Locate the masters index part via visio/_rels/document.xml.rels when present.
    let mut masters_index = "visio/masters/masters.xml".to_string();
    if let Some(doc_rels) = map.get("visio/_rels/document.xml.rels") {
        if let Ok(root) = xml::parse(&String::from_utf8_lossy(doc_rels)) {
            if let Some(target) = root
                .children("Relationship")
                .find(|r| r.attr("Type").is_some_and(|t| t.ends_with("/masters")))
                .and_then(|r| r.attr("Target"))
            {
                masters_index = part_path("visio", target);
            }
        }
    }

    let Some(masters_bytes) = map.get(&masters_index) else {
        return masters;
    };
    let Ok(masters_root) = xml::parse(&String::from_utf8_lossy(masters_bytes)) else {
        return masters;
    };

    let (base_dir, rels_path) = match masters_index.rsplit_once('/') {
        Some((dir, file)) => (dir.to_string(), format!("{dir}/_rels/{file}.rels")),
        None => (String::new(), format!("_rels/{masters_index}.rels")),
    };
    let rel_targets = parse_rels(map, &rels_path, &base_dir);

    let mut seen = HashSet::new();
    for (idx, m) in masters_root.children("Master").enumerate() {
        let Some(id) = m.attr("ID") else { continue };
        if let Some(inline) = master_shape(m) {
            masters.insert(id.to_string(), inline);
            continue;
        }
        let target = m
            .child("Rel")
            .and_then(|r| r.attr("id").or_else(|| r.attr("r:id")))
            .and_then(|rid| rel_targets.get(rid))
            .cloned()
            .unwrap_or_else(|| part_path(&base_dir, &format!("master{}.xml", idx + 1)));
        // Every master has a part of its own.
        if !seen.insert(target.clone()) {
            continue;
        }
        let Some(part_bytes) = map.get(&target) else { continue };
        let Ok(part_root) = xml::parse(&String::from_utf8_lossy(part_bytes)) else { continue };
        if let Some(shape) = master_shape(&part_root) {
            masters.insert(id.to_string(), shape);
        }
    }
    masters
}

/// The shape of a master from the element that holds its `<Shapes>`. A master of several shapes is
/// placed as a group of them, so they are read as one.
fn master_shape(holder: &Element) -> Option<Element> {
    let shapes = holder.child("Shapes")?;
    let mut top = shapes.children("Shape");
    let first = top.next()?;
    if top.next().is_none() {
        return Some(first.clone());
    }
    Some(Element {
        name: "Shape".to_string(),
        attrs: vec![("Type".to_string(), "Group".to_string())],
        children: vec![shapes.clone()],
        ..Default::default()
    })
}

fn parse_rels(map: &HashMap<String, Vec<u8>>, rels_path: &str, base_dir: &str) -> HashMap<String, String> {
    let mut targets = HashMap::new();
    let Some(rels_bytes) = map.get(rels_path) else {
        return targets;
    };
    let Ok(rels_root) = xml::parse(&String::from_utf8_lossy(rels_bytes)) else {
        return targets;
    };
    for rel in rels_root.children("Relationship") {
        if let (Some(id), Some(target)) = (rel.attr("Id"), rel.attr("Target")) {
            targets.insert(id.to_string(), part_path(base_dir, target));
        }
    }
    targets
}

/// The part a relationship leads to: its target is relative to `base_dir` unless it starts with
/// `/` (OPC); `.` and `..` are resolved.
fn part_path(base_dir: &str, target: &str) -> String {
    let full = match target.strip_prefix('/') {
        Some(absolute) => absolute.to_string(),
        None if target.starts_with("visio/") => target.to_string(),
        None if base_dir.is_empty() => target.to_string(),
        None => format!("{base_dir}/{target}"),
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in full.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

/// As [`read_vsdx`]. The masters may stand behind the pages, so the file is gone through twice.
fn read_vdx(bytes: &[u8], options: Options, prj: &mut Project) -> Result<Skipped, String> {
    let text = String::from_utf8_lossy(bytes);
    let root = xml::parse_with(&text, &mut |_, el| Ok(Some(el).filter(|el| el.name != "Page")))?;
    let mut masters = HashMap::new();
    if let Some(masters_el) = root.child("Masters") {
        for m in masters_el.children("Master") {
            let Some(id) = m.attr("ID") else { continue };
            if let Some(shape) = master_shape(m) {
                masters.insert(id.to_string(), shape);
            }
        }
    }
    drop(root);

    let mut walk = Walk::new(&masters);
    xml::parse_with(&text, &mut |around, el| {
        let page = around.iter().position(|e| e.name == "Page");
        if page.is_some_and(|page| is_page_shape(around, &el, page)) {
            collect_shape(&el, Place::page(), &mut walk)?;
            return Ok(None);
        }
        if el.name == "Page" && page.is_none() {
            let name = el.attr("Name").or_else(|| el.attr("NameU")).map(str::to_string).unwrap_or_else(|| format!("Page {}", prj.pages.len() + 1));
            let height_in = el.child("PageSheet").and_then(|ps| cell_f64(ps, "PageHeight").or_else(|| vdx_tag_f64(ps, "PageHeight"))).unwrap_or(11.6929);
            place_page(prj, &name, height_in, std::mem::take(&mut walk.out), options);
            return Ok(None);
        }
        // The masters are read already.
        Ok(Some(el).filter(|el| page.is_some() || el.name != "Master"))
    })?;
    Ok(walk.skipped)
}

#[derive(Clone, Copy, Debug)]
struct Transform {
    /// Affine 2D transform mapping local inches -> page inches:
    /// `px = tx + m00 * lx + m01 * ly`, `py = ty + m10 * lx + m11 * ly`.
    m00: f64,
    m01: f64,
    m10: f64,
    m11: f64,
    tx: f64,
    ty: f64,
    /// The map turns by `angle_rad` after it mirrored left and right (`mirrored`).
    angle_rad: f64,
    mirrored: bool,
}

impl Transform {
    fn identity() -> Self {
        Self { m00: 1.0, m01: 0.0, m10: 0.0, m11: 1.0, tx: 0.0, ty: 0.0, angle_rad: 0.0, mirrored: false }
    }

    fn apply(&self, lx: f64, ly: f64) -> (f64, f64) {
        (self.tx + self.m00 * lx + self.m01 * ly, self.ty + self.m10 * lx + self.m11 * ly)
    }

    /// An angle in local coordinates as it is on the page.
    fn turned(&self, angle: f64) -> f64 {
        self.angle_rad + if self.mirrored { -angle } else { angle }
    }

    fn child(&self, pin: (f64, f64), loc: (f64, f64), angle: f64, (flip_x, flip_y): (bool, bool)) -> Self {
        let (s, c) = angle.sin_cos();
        let (fx, fy) = (if flip_x { -1.0 } else { 1.0 }, if flip_y { -1.0 } else { 1.0 });
        // Local point -> parent: Pin + Rot(angle) * Flip * (p - LocPin)
        let (a00, a01, a10, a11) = (c * fx, -s * fy, s * fx, c * fy);
        let ltx = pin.0 - (a00 * loc.0 + a01 * loc.1);
        let lty = pin.1 - (a10 * loc.0 + a11 * loc.1);
        Self {
            m00: self.m00 * a00 + self.m01 * a10,
            m01: self.m00 * a01 + self.m01 * a11,
            m10: self.m10 * a00 + self.m11 * a10,
            m11: self.m10 * a01 + self.m11 * a11,
            tx: self.tx + self.m00 * ltx + self.m01 * lty,
            ty: self.ty + self.m10 * ltx + self.m11 * lty,
            // Mirroring top and bottom is mirroring left and right and half a turn.
            angle_rad: self.turned(angle) + if flip_y { std::f64::consts::PI } else { 0.0 },
            mirrored: self.mirrored ^ flip_x ^ flip_y,
        }
    }

    fn scale(&self, sx: f64, sy: f64) -> Self {
        Self {
            m00: self.m00 * sx,
            m01: self.m01 * sy,
            m10: self.m10 * sx,
            m11: self.m11 * sy,
            tx: self.tx,
            ty: self.ty,
            angle_rad: self.angle_rad,
            mirrored: self.mirrored,
        }
    }
}

/// What the import leaves out, for the notes of the import.
#[derive(Default)]
struct Skipped {
    /// Geometry rows of an unknown kind.
    rows: usize,
    /// Shapes whose master could not be found in the file.
    masters: usize,
}

enum ParsedPrim {
    Poly {
        pts: Vec<(f64, f64)>,
        closed: bool,
        width_mm: f32,
        color: Option<[u8; 3]>,
        dashed: bool,
        fill: bool,
    },
    Ellipse {
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        width_mm: f32,
        color: Option<[u8; 3]>,
        dashed: bool,
        fill: bool,
    },
    Text {
        x: f64,
        y: f64,
        text: String,
        size_mm: f32,
        color: Option<[u8; 3]>,
        align: Anchor,
        valign: VAnchor,
        angle_deg: f32,
    },
}

impl ParsedPrim {
    /// Whether every point is a number within reach of a page.
    fn is_drawable(&self) -> bool {
        let ok = |v: f64| v.is_finite() && v.abs() <= MAX_PAGE_INCHES;
        match self {
            ParsedPrim::Poly { pts, .. } => pts.iter().all(|&(x, y)| ok(x) && ok(y)),
            ParsedPrim::Ellipse { cx, cy, rx, ry, .. } => ok(*cx) && ok(*cy) && ok(*rx) && ok(*ry),
            ParsedPrim::Text { x, y, .. } => ok(*x) && ok(*y),
        }
    }
}

/// Everything the shapes of a drawing are collected with, over all its pages.
struct Walk<'a> {
    /// Master ID -> shape of the master.
    masters: &'a HashMap<String, Element>,
    /// The masters whose content is being drawn: one that uses itself ends there.
    active: Vec<&'a str>,
    /// What masters may still add, in elements read and in items drawn: masters that use each
    /// other several times multiply a small file without end.
    elements_left: usize,
    items_left: usize,
    out: Vec<ParsedPrim>,
    skipped: Skipped,
}

impl<'a> Walk<'a> {
    fn new(masters: &'a HashMap<String, Element>) -> Self {
        Self { masters, active: Vec::new(), elements_left: MAX_MASTER_ELEMENTS, items_left: MAX_MASTER_ITEMS, out: Vec::new(), skipped: Skipped::default() }
    }

    fn too_much() -> String {
        tr("The masters (stencils) of the Visio file expand to too many shapes").to_string()
    }

    /// Counts a shape of a master that is read for a placed shape.
    fn charge_element(&mut self, el: &Element) -> Result<(), String> {
        self.elements_left = self.elements_left.checked_sub(shape_weight(el)).ok_or_else(Self::too_much)?;
        Ok(())
    }

    /// Counts what was drawn from a master since `out` had `from` items.
    fn charge_items(&mut self, from: usize) -> Result<(), String> {
        let drawn: usize = self.out[from..]
            .iter()
            .map(|pr| match pr {
                ParsedPrim::Poly { pts, .. } => 1 + pts.len() / 8,
                ParsedPrim::Ellipse { .. } => 1,
                ParsedPrim::Text { text, .. } => 1 + text.len() / 64,
            })
            .sum();
        self.items_left = self.items_left.checked_sub(drawn).ok_or_else(Self::too_much)?;
        Ok(())
    }
}

/// How much work a shape of a master is without its child shapes, in elements.
fn shape_weight(el: &Element) -> usize {
    fn subtree(el: &Element) -> usize {
        let values: usize = el.attrs.iter().map(|(_, v)| v.len()).sum();
        1 + (el.text.len() + values) / 16 + el.children.iter().map(subtree).sum::<usize>()
    }
    let content: usize = el.children.iter().map(|c| if c.name == "Shapes" { c.children.len() } else { subtree(c) }).sum();
    64 + content
}

/// Where a shape is drawn and what it inherits from.
#[derive(Clone, Copy)]
struct Place<'e> {
    /// Coordinates of the parent -> page.
    tf: Transform,
    /// Factors from the parent's master to the parent, for values inherited in its coordinates.
    scale: (f64, f64),
    /// The shape of the parent's master this one stands for (`MasterShape`).
    inherited: Option<&'e Element>,
    /// Levels inside of masters; 0 for a shape of the page.
    levels: usize,
}

impl Place<'_> {
    /// A shape of the page itself.
    fn page() -> Self {
        Self { tf: Transform::identity(), scale: (1.0, 1.0), inherited: None, levels: 0 }
    }
}

fn collect_shape(el: &Element, at: Place, walk: &mut Walk) -> Result<(), String> {
    // A subshape removed from an instance keeps its place in the file.
    if at.levels > MAX_SHAPE_DEPTH || deleted(el) {
        return Ok(());
    }
    let Place { tf: parent_tf, scale: parent_scale, .. } = at;
    let first_item = walk.out.len();

    let masters = walk.masters;
    let own_master = el
        .attr("Master")
        .and_then(|id| masters.get_key_value(id))
        .filter(|(id, _)| !walk.active.contains(&id.as_str()));
    let master = own_master.map(|(_, m)| m).or(at.inherited);
    if at.levels > 0 {
        walk.charge_element(el)?;
    }
    if let Some(m) = master {
        walk.charge_element(m)?;
    }

    // Begin and end of a 1D shape, in the coordinates of the parent.
    let own_ends = ["BeginX", "BeginY", "EndX", "EndY"].iter().any(|&name| shape_f64(el, name).is_some());
    let begin_end = begin_end_of(el, master, parent_scale);
    let (ends_pin_x, ends_pin_y, ends_w, ends_angle) = match begin_end {
        Some((bx, by, ex, ey)) => ((bx + ex) * 0.5, (by + ey) * 0.5, (ex - bx).hypot(ey - by), (ey - by).atan2(ex - bx)),
        None => (0.0, 0.0, 0.0, 0.0),
    };
    // Own ends say more than the size and place of the master; a shape with an own size says
    // everything that differs from its master, also when its ends do not lie on its x axis.
    let own_size = shape_f64(el, "Width").is_some() || shape_f64(el, "Height").is_some();
    let base = if own_ends { None } else { master };
    let angle_base = if own_ends && !own_size { None } else { master };
    let angle = eff_f64(el, angle_base, "Angle").unwrap_or(ends_angle);
    // The factors along the axes of the shape, which may be turned in its parent.
    let along_x = (angle.cos() * parent_scale.0).hypot(angle.sin() * parent_scale.1);
    let along_y = (angle.sin() * parent_scale.0).hypot(angle.cos() * parent_scale.1);
    let w = eff_scaled_f64(el, base, "Width", along_x).unwrap_or(ends_w);
    let h = eff_scaled_f64(el, master, "Height", along_y).unwrap_or(0.0);
    let pin_x = eff_scaled_f64(el, base, "PinX", parent_scale.0).unwrap_or(ends_pin_x);
    let pin_y = eff_scaled_f64(el, base, "PinY", parent_scale.1).unwrap_or(ends_pin_y);

    let (scale_x, scale_y) = master_scale(master, w, h);
    let loc_x = eff_scaled_f64(el, master, "LocPinX", scale_x).unwrap_or(w * 0.5);
    let loc_y = eff_scaled_f64(el, master, "LocPinY", scale_y).unwrap_or(h * 0.5);
    let flip = |name: &str| eff_f64(el, master, name).unwrap_or(0.0) != 0.0;

    let tf = parent_tf.child((pin_x, pin_y), (loc_x, loc_y), angle, (flip("FlipX"), flip("FlipY")));
    // The ends on the page: those of the master are where the master has them, not this shape.
    let line_ends = begin_end.map(|(bx, by, ex, ey)| {
        if own_ends {
            (parent_tf.apply(bx, by), parent_tf.apply(ex, ey))
        } else {
            (tf.apply(0.0, loc_y), tf.apply(w, loc_y))
        }
    });

    let line_pat = eff_f64(el, master, "LinePattern").unwrap_or(1.0) as i32;
    let fill_pat = eff_f64(el, master, "FillPattern").unwrap_or(0.0) as i32;
    let width_mm = (eff_f64(el, master, "LineWeight").unwrap_or(0.01) * MM_PER_INCH) as f32;
    let line_color = eff_str(el, master, "LineColor").and_then(parse_visio_rgb);
    let fill_color = eff_str(el, master, "FillForegnd").and_then(parse_visio_rgb);
    let dashed = line_pat > 1;
    let has_line = line_pat != 0;
    let has_fill = fill_pat != 0;

    // 1. Parse geometry sections (VSDX <Section N="Geometry"> and VDX <Geom>), inheriting from master
    let mut parsed_any_geom = false;
    for (own_sec, master_sec) in merged_geom_sections(el, master) {
        if own_sec.or(master_sec).is_some_and(deleted) {
            continue;
        }
        let no_show = geom_flag(own_sec, master_sec, "NoShow", false);
        if no_show {
            continue;
        }
        let no_line = geom_flag(own_sec, master_sec, "NoLine", false);
        let no_fill = geom_flag(own_sec, master_sec, "NoFill", true);
        let draw_line = has_line && !no_line;
        let draw_fill = has_fill && !no_fill;
        if !draw_line && !draw_fill {
            continue;
        }

        let mut pts: Vec<(f64, f64)> = Vec::new();
        let mut cur_local: Option<(f64, f64)> = None;
        for row in merged_rows(own_sec, master_sec) {
            match row.kind() {
                "MoveTo" => {
                    flush_poly(&mut pts, draw_fill, width_mm, line_color, fill_color, dashed, &mut walk.out);
                    let lx = row.value("X", scale_x).unwrap_or(0.0);
                    let ly = row.value("Y", scale_y).unwrap_or(0.0);
                    pts.push(tf.apply(lx, ly));
                    cur_local = Some((lx, ly));
                    parsed_any_geom = true;
                }
                "RelMoveTo" => {
                    flush_poly(&mut pts, draw_fill, width_mm, line_color, fill_color, dashed, &mut walk.out);
                    let lx = row.value("X", 1.0).unwrap_or(0.0) * w;
                    let ly = row.value("Y", 1.0).unwrap_or(0.0) * h;
                    pts.push(tf.apply(lx, ly));
                    cur_local = Some((lx, ly));
                    parsed_any_geom = true;
                }
                "LineTo" => {
                    let lx = row.value("X", scale_x).unwrap_or(0.0);
                    let ly = row.value("Y", scale_y).unwrap_or(0.0);
                    pts.push(tf.apply(lx, ly));
                    cur_local = Some((lx, ly));
                    parsed_any_geom = true;
                }
                "RelLineTo" => {
                    let lx = row.value("X", 1.0).unwrap_or(0.0) * w;
                    let ly = row.value("Y", 1.0).unwrap_or(0.0) * h;
                    pts.push(tf.apply(lx, ly));
                    cur_local = Some((lx, ly));
                    parsed_any_geom = true;
                }
                "Ellipse" => {
                    let ex = row.value("X", scale_x).unwrap_or(w * 0.5);
                    let ey = row.value("Y", scale_y).unwrap_or(h * 0.5);
                    let ax = row.value("A", scale_x).unwrap_or(w);
                    let ay = row.value("B", scale_y).unwrap_or(ey);
                    let cx_p = row.value("C", scale_x).unwrap_or(ex);
                    let cy_p = row.value("D", scale_y).unwrap_or(h);
                    let (pcx, pcy) = tf.apply(ex, ey);
                    let (pa_x, pa_y) = tf.apply(ax, ay);
                    let (pc_x, pc_y) = tf.apply(cx_p, cy_p);
                    let rx = (pa_x - pcx).hypot(pa_y - pcy);
                    let ry = (pc_x - pcx).hypot(pc_y - pcy);
                    // Turned by a quarter, the first axis is the vertical one.
                    let (rx, ry) = if (pa_y - pcy).abs() > (pa_x - pcx).abs() { (ry, rx) } else { (rx, ry) };
                    if rx > 1e-5 && ry > 1e-5 {
                        walk.out.push(ParsedPrim::Ellipse {
                            cx: pcx,
                            cy: pcy,
                            rx,
                            ry,
                            width_mm: if draw_line { width_mm } else { 0.0 },
                            color: if draw_fill && !draw_line { fill_color } else { line_color },
                            dashed,
                            fill: draw_fill,
                        });
                        parsed_any_geom = true;
                    }
                }
                "ArcTo" => {
                    if let (Some(x1), Some(y1)) = (row.value("X", scale_x), row.value("Y", scale_y)) {
                        if let Some((x0, y0)) = cur_local {
                            let dx = x1 - x0;
                            let dy = y1 - y0;
                            let chord = dx.hypot(dy);
                            let bow_scale = if chord > 1e-9 {
                                let (nx, ny) = (-dy / chord, dx / chord);
                                (nx * scale_x).hypot(ny * scale_y)
                            } else {
                                1.0
                            };
                            let bow = row.value("A", bow_scale).unwrap_or(0.0);
                            push_arc_to((x0, y0), (x1, y1), bow, &tf, &mut pts);
                        } else {
                            pts.push(tf.apply(x1, y1));
                        }
                        cur_local = Some((x1, y1));
                        parsed_any_geom = true;
                    }
                }
                "EllipticalArcTo" | "RelEllipticalArcTo" => {
                    let rel = row.kind() == "RelEllipticalArcTo";
                    let (sx, sy) = if rel { (w, h) } else { (scale_x, scale_y) };
                    let read_xy = |nx: &str, ny: &str| -> Option<(f64, f64)> {
                        if rel {
                            Some((row.value(nx, 1.0)? * w, row.value(ny, 1.0)? * h))
                        } else {
                            Some((row.value(nx, sx)?, row.value(ny, sy)?))
                        }
                    };
                    if let Some((x1, y1)) = read_xy("X", "Y") {
                        if let (Some((x0, y0)), Some((mx, my))) = (cur_local, read_xy("A", "B")) {
                            let angle_c = row.value("C", 1.0).unwrap_or(0.0);
                            let ratio_d = row.value("D", 1.0).unwrap_or(1.0);
                            // Angle and ratio of the master are those of its size: the arc is made there and stretched.
                            let stretched = !row.has_own("C") && !row.has_own("D") && row.master.is_some() && scale_x.abs() > 1e-6 && scale_y.abs() > 1e-6;
                            let (kx, ky) = if stretched { (scale_x, scale_y) } else { (1.0, 1.0) };
                            push_elliptical_arc_to((x0 / kx, y0 / ky), (mx / kx, my / ky), (x1 / kx, y1 / ky), angle_c, ratio_d, &tf.scale(kx, ky), &mut pts);
                        } else {
                            pts.push(tf.apply(x1, y1));
                        }
                        cur_local = Some((x1, y1));
                        parsed_any_geom = true;
                    }
                }
                "RelCubBezTo" => {
                    if let (Some(x1), Some(y1)) = (row.value("X", 1.0), row.value("Y", 1.0)) {
                        let p3 = (x1 * w, y1 * h);
                        if let (Some(p0), Some(a), Some(b), Some(c), Some(d)) = (
                            cur_local,
                            row.value("A", 1.0),
                            row.value("B", 1.0),
                            row.value("C", 1.0),
                            row.value("D", 1.0),
                        ) {
                            push_cubic_bezier(p0, (a * w, b * h), (c * w, d * h), p3, &tf, &mut pts);
                        } else {
                            pts.push(tf.apply(p3.0, p3.1));
                        }
                        cur_local = Some(p3);
                        parsed_any_geom = true;
                    }
                }
                "RelQuadBezTo" => {
                    if let (Some(x1), Some(y1)) = (row.value("X", 1.0), row.value("Y", 1.0)) {
                        let p2 = (x1 * w, y1 * h);
                        if let (Some(p0), Some(a), Some(b)) = (cur_local, row.value("A", 1.0), row.value("B", 1.0)) {
                            push_quad_bezier(p0, (a * w, b * h), p2, &tf, &mut pts);
                        } else {
                            pts.push(tf.apply(p2.0, p2.1));
                        }
                        cur_local = Some(p2);
                        parsed_any_geom = true;
                    }
                }
                // Visio writes `PolylineTo`, its documentation also names it `PolyLineTo`.
                "PolylineTo" | "PolyLineTo" => {
                    let mut last_added: Option<(f64, f64)> = None;
                    match row.polyline((w, h), (scale_x, scale_y)) {
                        Some(points) => {
                            for (lx, ly) in points {
                                pts.push(tf.apply(lx, ly));
                                last_added = Some((lx, ly));
                                parsed_any_geom = true;
                            }
                        }
                        None => walk.skipped.rows += 1,
                    }
                    if let (Some(lx), Some(ly)) = (row.value("X", scale_x), row.value("Y", scale_y)) {
                        let same = last_added.is_some_and(|(px, py)| (px - lx).abs() + (py - ly).abs() < 1e-6);
                        if !same {
                            pts.push(tf.apply(lx, ly));
                        }
                        cur_local = Some((lx, ly));
                        parsed_any_geom = true;
                    } else if let Some(last) = last_added {
                        cur_local = Some(last);
                    }
                }
                "NURBSTo" | "SplineStart" | "SplineKnot" => {
                    if let (Some(lx), Some(ly)) = (row.value("X", scale_x), row.value("Y", scale_y)) {
                        pts.push(tf.apply(lx, ly));
                        cur_local = Some((lx, ly));
                        parsed_any_geom = true;
                    }
                }
                _ => {
                    walk.skipped.rows += 1;
                }
            }
        }
        flush_poly(&mut pts, draw_fill, width_mm, line_color, fill_color, dashed, &mut walk.out);
    }

    let is_group = el.attr("Type") == Some("Group") || master.is_some_and(|m| m.attr("Type") == Some("Group"));

    // 2. 1D Connector fallback (BeginX/BeginY -> EndX/EndY when no Geometry section was present)
    if !parsed_any_geom && !is_group {
        if let Some((p0, p1)) = line_ends {
            if (p0.0 - p1.0).abs() + (p0.1 - p1.1).abs() > 1e-6 && has_line {
                walk.out.push(ParsedPrim::Poly {
                    pts: vec![p0, p1],
                    closed: false,
                    width_mm,
                    color: line_color,
                    dashed,
                    fill: false,
                });
            }
        }
    }

    // The subshapes of an instance name the shape of the master of their group.
    let master_missing = master.is_none()
        && (el.attr("Master").is_some_and(|id| !masters.contains_key(id)) || (at.levels == 0 && el.attr("MasterShape").is_some()));
    if master_missing && !parsed_any_geom && begin_end.is_none() && el.child("Shapes").is_none() {
        walk.skipped.masters += 1;
    }

    // 3. Shape text (<Text>...</Text>) — honours TxtPinX/TxtPinY and 1D connector midpoints
    if let Some(txt_el) = el.child("Text").or_else(|| master.and_then(|m| m.child("Text"))) {
        let text = collect_all_text(txt_el).trim().to_string();
        if !text.is_empty() {
            let size_in = eff_section_row_f64(el, master, "Character", "Size").unwrap_or(0.11);
            let color = eff_section_row_str(el, master, "Character", "Color").and_then(parse_visio_rgb);
            let horz = eff_section_row_f64(el, master, "Paragraph", "HorzAlign").unwrap_or(1.0) as i32;
            let vert = eff_f64(el, master, "VerticalAlign").unwrap_or(1.0) as i32;
            let align = match horz {
                0 => Anchor::Left,
                2 => Anchor::Right,
                _ => Anchor::Center,
            };
            let valign = match vert {
                0 => VAnchor::Top,
                2 => VAnchor::Bottom,
                _ => VAnchor::Middle,
            };
            let (tx, ty, text_angle_deg) = if let (Some(tpx), Some(tpy)) = (
                eff_scaled_f64(el, master, "TxtPinX", scale_x),
                eff_scaled_f64(el, master, "TxtPinY", scale_y),
            ) {
                let (px, py) = tf.apply(tpx, tpy);
                let txt_ang = eff_f64(el, master, "TxtAngle").unwrap_or(0.0);
                (px, py, tf.turned(txt_ang).to_degrees() as f32)
            } else if let Some((p0, p1)) = line_ends {
                // 1D connector label without TxtPinX/Y: keep horizontal at the connector midpoint
                let (px, py) = ((p0.0 + p1.0) * 0.5, (p0.1 + p1.1) * 0.5);
                (px, py, parent_tf.angle_rad.to_degrees() as f32)
            } else {
                let anchor_lx = match align {
                    Anchor::Center => w * 0.5,
                    // Text is never mirrored: its left is the right side of a mirrored shape.
                    Anchor::Left => if tf.mirrored { w } else { 0.0 },
                    Anchor::Right => if tf.mirrored { 0.0 } else { w },
                };
                let anchor_ly = match valign {
                    VAnchor::Top => h,
                    VAnchor::Middle => h * 0.5,
                    VAnchor::Bottom => 0.0,
                };
                let (px, py) = tf.apply(anchor_lx, anchor_ly);
                (px, py, tf.angle_rad.to_degrees() as f32)
            };
            walk.out.push(ParsedPrim::Text {
                x: tx,
                y: ty,
                text,
                size_mm: (size_in * MM_PER_INCH) as f32,
                color,
                align,
                valign,
                angle_deg: text_angle_deg,
            });
        }
    }

    if master.is_some() || at.levels > 0 {
        walk.charge_items(first_item)?;
    }

    // 4. Recursively descend into child shapes of a Group (merging instance overrides with master children)
    let master_children: Vec<&Element> = master
        .and_then(|m| m.child("Shapes"))
        .map(|s| s.children("Shape").collect())
        .unwrap_or_default();
    let master_by_id: HashMap<&str, &Element> = master_children
        .iter()
        .filter_map(|mc| mc.attr("ID").map(|id| (id, *mc)))
        .collect();
    let mut overridden: HashSet<&str> = HashSet::new();

    if let Some(children) = el.child("Shapes") {
        for sub in children.children("Shape") {
            let sub_master = sub.attr("MasterShape").and_then(|id| {
                overridden.insert(id);
                master_by_id.get(id).copied()
            });
            let levels = if at.levels > 0 { at.levels + 1 } else { 0 };
            collect_shape(sub, Place { tf, scale: (scale_x, scale_y), inherited: sub_master, levels }, walk)?;
        }
    }

    if !master_children.is_empty() {
        if let Some((id, _)) = own_master {
            walk.active.push(id.as_str());
        }
        let place = Place { tf: tf.scale(scale_x, scale_y), scale: (1.0, 1.0), inherited: None, levels: at.levels + 1 };
        for mc in master_children {
            if mc.attr("ID").is_some_and(|id| overridden.contains(id)) {
                continue;
            }
            collect_shape(mc, place, walk)?;
        }
        if own_master.is_some() {
            walk.active.pop();
        }
    }
    Ok(())
}

fn begin_end_of(el: &Element, master: Option<&Element>, scale: (f64, f64)) -> Option<(f64, f64, f64, f64)> {
    match (
        eff_scaled_f64(el, master, "BeginX", scale.0),
        eff_scaled_f64(el, master, "BeginY", scale.1),
        eff_scaled_f64(el, master, "EndX", scale.0),
        eff_scaled_f64(el, master, "EndY", scale.1),
    ) {
        (Some(bx), Some(by), Some(ex), Some(ey)) => Some((bx, by, ex, ey)),
        _ => None,
    }
}

/// The factors from the size of the master to the size `w` x `h` of a shape placed from it.
fn master_scale(master: Option<&Element>, w: f64, h: f64) -> (f64, f64) {
    let Some(m) = master else {
        return (1.0, 1.0);
    };
    let ratio = |inst: f64, mval: Option<f64>| -> f64 {
        match mval {
            Some(mv) if mv.abs() > 1e-6 => {
                let r = inst / mv;
                if r.is_finite() && r.abs() <= MAX_INCHES { r } else { 1.0 }
            }
            _ => 1.0,
        }
    };
    (ratio(w, shape_f64(m, "Width")), ratio(h, shape_f64(m, "Height")))
}

fn eff_str<'a>(el: &'a Element, master: Option<&'a Element>, name: &str) -> Option<&'a str> {
    shape_str(el, name).or_else(|| master.and_then(|m| shape_str(m, name)))
}

fn eff_f64(el: &Element, master: Option<&Element>, name: &str) -> Option<f64> {
    shape_f64(el, name).or_else(|| master.and_then(|m| shape_f64(m, name)))
}

fn eff_scaled_f64(el: &Element, master: Option<&Element>, name: &str, scale: f64) -> Option<f64> {
    shape_f64(el, name).or_else(|| {
        master
            .and_then(|m| shape_f64(m, name))
            .map(|v| v * scale)
            .filter(|v| v.is_finite() && v.abs() <= MAX_INCHES)
    })
}

fn eff_section_row_str<'a>(el: &'a Element, master: Option<&'a Element>, section: &str, cell: &str) -> Option<&'a str> {
    section_row_str(el, section, cell).or_else(|| master.and_then(|m| section_row_str(m, section, cell)))
}

fn eff_section_row_f64(el: &Element, master: Option<&Element>, section: &str, cell: &str) -> Option<f64> {
    section_row_f64(el, section, cell).or_else(|| master.and_then(|m| section_row_f64(m, section, cell)))
}

fn geom_sections(el: &Element) -> Vec<&Element> {
    el.children
        .iter()
        .filter(|c| (c.name == "Section" && c.attr("N") == Some("Geometry")) || c.name == "Geom")
        .collect()
}

fn geom_rows(sec: &Element) -> Vec<&Element> {
    sec.children
        .iter()
        .filter(|c| c.name == "Row" || is_vdx_geom_row(&c.name))
        .collect()
}

/// Whether an instance removed this shape, section or row of its master.
fn deleted(el: &Element) -> bool {
    matches!(el.attr("Del"), Some("1" | "true"))
}

/// A row of a geometry section: the cells of the shape before those of its master.
#[derive(Clone, Copy)]
struct GeomRow<'a> {
    own: Option<&'a Element>,
    master: Option<&'a Element>,
}

impl<'a> GeomRow<'a> {
    fn kind(&self) -> &'a str {
        self.own.and_then(row_kind).or_else(|| self.master.and_then(row_kind)).unwrap_or("Row")
    }

    /// A cell; the value of the master is in its size and multiplied by `scale`.
    fn value(&self, name: &str, scale: f64) -> Option<f64> {
        self.own.and_then(|r| row_f64(r, name)).or_else(|| self.master.and_then(|r| row_f64(r, name)).map(|v| v * scale))
    }

    /// Whether the shape itself has a cell.
    fn has_own(&self, name: &str) -> bool {
        self.own.is_some_and(|r| row_f64(r, name).is_some())
    }

    /// The points between the start and the end of a `PolylineTo` row in a shape of this size.
    fn polyline(&self, size: (f64, f64), scale: (f64, f64)) -> Option<Vec<(f64, f64)>> {
        self.own
            .and_then(|r| row_polyline(r, size, (1.0, 1.0)))
            .or_else(|| self.master.and_then(|r| row_polyline(r, size, scale)))
    }
}

/// What a row draws: `T` of a `.vsdx` row, the name of a `.vdx` one.
fn row_kind(row: &Element) -> Option<&str> {
    row.attr("T").or_else(|| (row.name != "Row").then_some(row.name.as_str()))
}

/// The rows of a section of a shape and of its master, merged by their `IX`.
fn merged_rows<'a>(own: Option<&'a Element>, master: Option<&'a Element>) -> Vec<GeomRow<'a>> {
    let own_rows = own.map(geom_rows).unwrap_or_default();
    let master_rows = master.map(geom_rows).unwrap_or_default();
    if master_rows.is_empty() {
        return own_rows.into_iter().filter(|r| !deleted(r)).map(|r| GeomRow { own: Some(r), master: None }).collect();
    }
    if own_rows.is_empty() {
        return master_rows.into_iter().filter(|r| !deleted(r)).map(|r| GeomRow { own: None, master: Some(r) }).collect();
    }
    let ix = |i: usize, r: &Element| r.attr("IX").and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(i + 1);
    let mut rows: BTreeMap<usize, GeomRow<'a>> = BTreeMap::new();
    for (i, r) in master_rows.into_iter().enumerate().filter(|(_, r)| !deleted(r)) {
        rows.insert(ix(i, r), GeomRow { own: None, master: Some(r) });
    }
    for (i, r) in own_rows.into_iter().enumerate() {
        let key = ix(i, r);
        if deleted(r) {
            rows.remove(&key);
            continue;
        }
        // A row of another kind counts its cells differently.
        let base = rows.get(&key).and_then(|m| m.master).filter(|m| row_kind(r).is_none_or(|k| row_kind(m) == Some(k)));
        rows.insert(key, GeomRow { own: Some(r), master: base });
    }
    rows.into_values().collect()
}

fn geom_flag(own: Option<&Element>, master: Option<&Element>, name: &str, default: bool) -> bool {
    let read = |sec: &Element| cell_f64(sec, name).or_else(|| vdx_tag_f64(sec, name));
    own.and_then(read)
        .or_else(|| master.and_then(read))
        .map(|v| v != 0.0)
        .unwrap_or(default)
}

fn merged_geom_sections<'a>(el: &'a Element, master: Option<&'a Element>) -> Vec<(Option<&'a Element>, Option<&'a Element>)> {
    let own = geom_sections(el);
    let m_secs = master.map(geom_sections).unwrap_or_default();
    if m_secs.is_empty() {
        return own.into_iter().map(|s| (Some(s), None)).collect();
    }
    if own.is_empty() {
        return m_secs.into_iter().map(|s| (None, Some(s))).collect();
    }
    let key = |idx: usize, sec: &'a Element| -> String {
        sec.attr("IX").map(str::to_string).unwrap_or_else(|| idx.to_string())
    };
    let own_map: HashMap<String, &'a Element> = own
        .iter()
        .enumerate()
        .map(|(i, &s)| (key(i, s), s))
        .collect();
    let mut seen = HashSet::new();
    let mut merged = Vec::new();
    for (i, m_sec) in m_secs.into_iter().enumerate() {
        let k = key(i, m_sec);
        let o_sec = own_map.get(&k).copied();
        if o_sec.is_some() {
            seen.insert(k);
        }
        merged.push((o_sec, Some(m_sec)));
    }
    for (i, o_sec) in own.into_iter().enumerate() {
        let k = key(i, o_sec);
        if !seen.contains(&k) {
            merged.push((Some(o_sec), None));
        }
    }
    merged
}

fn flush_poly(
    pts: &mut Vec<(f64, f64)>,
    draw_fill: bool,
    width_mm: f32,
    line_color: Option<[u8; 3]>,
    fill_color: Option<[u8; 3]>,
    dashed: bool,
    out: &mut Vec<ParsedPrim>,
) {
    if pts.len() < 2 {
        pts.clear();
        return;
    }
    let closed = pts.len() >= 3 && {
        let a = pts[0];
        let b = *pts.last().unwrap();
        (a.0 - b.0).abs() + (a.1 - b.1).abs() < 1e-4
    };
    if closed {
        pts.pop();
    }
    out.push(ParsedPrim::Poly {
        pts: std::mem::take(pts),
        closed,
        width_mm,
        color: if draw_fill && width_mm <= 0.0 { fill_color } else { line_color },
        dashed,
        fill: draw_fill && closed,
    });
}

/// The lines an arc is drawn with, 5 degrees each: an even number, so that its middle is a point.
fn arc_steps(sweep: f64) -> usize {
    let steps = ((sweep.abs() / (std::f64::consts::PI / 36.0)).ceil() as usize).clamp(4, 72);
    steps + (steps & 1)
}

/// Tessellates a Visio `ArcTo` circular arc from `p0` to `p1` with sagitta `bow`
/// (positive for an arc drawn counterclockwise, which lies on the right of `p0 -> p1`).
fn push_arc_to(p0: (f64, f64), p1: (f64, f64), bow: f64, tf: &Transform, pts: &mut Vec<(f64, f64)>) {
    let dx = p1.0 - p0.0;
    let dy = p1.1 - p0.1;
    let chord = dx.hypot(dy);
    if chord < 1e-9 || bow.abs() < 1e-7 {
        pts.push(tf.apply(p1.0, p1.1));
        return;
    }
    let abs_b = bow.abs();
    let r = (chord * chord) / (8.0 * abs_b) + abs_b * 0.5;
    if !r.is_finite() || r > MAX_INCHES {
        pts.push(tf.apply(p1.0, p1.1));
        return;
    }
    let (mx, my) = ((p0.0 + p1.0) * 0.5, (p0.1 + p1.1) * 0.5);
    let (nx, ny) = (dy / chord, -dx / chord);
    let center_offset = bow - bow.signum() * r;
    let cx = mx + nx * center_offset;
    let cy = my + ny * center_offset;
    let a0 = (p0.1 - cy).atan2(p0.0 - cx);
    let a1 = (p1.1 - cy).atan2(p1.0 - cx);
    let mut sweep = a1 - a0;
    if bow > 0.0 {
        while sweep <= 0.0 {
            sweep += std::f64::consts::TAU;
        }
    } else {
        while sweep >= 0.0 {
            sweep -= std::f64::consts::TAU;
        }
    }
    let steps = arc_steps(sweep);
    for i in 1..steps {
        let ang = a0 + sweep * (i as f64 / steps as f64);
        pts.push(tf.apply(cx + r * ang.cos(), cy + r * ang.sin()));
    }
    pts.push(tf.apply(p1.0, p1.1));
}

/// Tessellates a Visio `EllipticalArcTo` / `RelEllipticalArcTo` passing through `p0 -> pm -> p1`
/// with major-axis angle `angle_c` (radians) and major/minor axis ratio `ratio_d`.
fn push_elliptical_arc_to(
    p0: (f64, f64),
    pm: (f64, f64),
    p1: (f64, f64),
    angle_c: f64,
    ratio_d: f64,
    tf: &Transform,
    pts: &mut Vec<(f64, f64)>,
) {
    if !ratio_d.is_finite() || ratio_d <= 1e-4 || ratio_d > 1e4 {
        pts.push(tf.apply(p1.0, p1.1));
        return;
    }
    let (cos_c, sin_c) = (angle_c.cos(), angle_c.sin());
    // Rotate by -angle_c into axis-aligned space and scale Y by ratio_d to turn the ellipse into a circle.
    let to_circle = |(x, y): (f64, f64)| -> (f64, f64) {
        let rx = cos_c * x + sin_c * y;
        let ry = -sin_c * x + cos_c * y;
        (rx, ry * ratio_d)
    };
    let q0 = to_circle(p0);
    let qm = to_circle(pm);
    let q1 = to_circle(p1);

    let ax = qm.0 - q0.0;
    let ay = qm.1 - q0.1;
    let bx = q1.0 - q0.0;
    let by = q1.1 - q0.1;
    let det = 2.0 * (ax * by - ay * bx);
    if det.abs() < 1e-9 {
        pts.push(tf.apply(p1.0, p1.1));
        return;
    }
    let a2 = ax * ax + ay * ay;
    let b2 = bx * bx + by * by;
    let cx = q0.0 + (by * a2 - ay * b2) / det;
    let cy = q0.1 + (ax * b2 - bx * a2) / det;
    let r = (q0.0 - cx).hypot(q0.1 - cy);
    if !r.is_finite() || !(1e-9..=MAX_INCHES).contains(&r) {
        pts.push(tf.apply(p1.0, p1.1));
        return;
    }

    let a0 = (q0.1 - cy).atan2(q0.0 - cx);
    let am = (qm.1 - cy).atan2(qm.0 - cx);
    let a1 = (q1.1 - cy).atan2(q1.0 - cx);
    let ccw_m = (am - a0).rem_euclid(std::f64::consts::TAU);
    let ccw_1 = (a1 - a0).rem_euclid(std::f64::consts::TAU);
    let sweep = if ccw_m <= ccw_1 { ccw_1 } else { ccw_1 - std::f64::consts::TAU };

    let steps = arc_steps(sweep);
    for i in 1..steps {
        let ang = a0 + sweep * (i as f64 / steps as f64);
        let qx = cx + r * ang.cos();
        let qy = (cy + r * ang.sin()) / ratio_d;
        let lx = cos_c * qx - sin_c * qy;
        let ly = sin_c * qx + cos_c * qy;
        pts.push(tf.apply(lx, ly));
    }
    pts.push(tf.apply(p1.0, p1.1));
}

fn push_cubic_bezier(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), tf: &Transform, pts: &mut Vec<(f64, f64)>) {
    const STEPS: usize = 12;
    for i in 1..STEPS {
        let t = i as f64 / STEPS as f64;
        let u = 1.0 - t;
        let lx = u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0;
        let ly = u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1;
        pts.push(tf.apply(lx, ly));
    }
    pts.push(tf.apply(p3.0, p3.1));
}

fn push_quad_bezier(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), tf: &Transform, pts: &mut Vec<(f64, f64)>) {
    const STEPS: usize = 10;
    for i in 1..STEPS {
        let t = i as f64 / STEPS as f64;
        let u = 1.0 - t;
        let lx = u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0;
        let ly = u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1;
        pts.push(tf.apply(lx, ly));
    }
    pts.push(tf.apply(p2.0, p2.1));
}

/// The points of a `POLYLINE(xType, yType, x1, y1, ...)` formula: a type of 0 counts in parts of the
/// width or height, another one in local coordinates (times `scale`). None when it is another text
/// or has something that is no number.
fn parse_polyline(raw: &str, (w, h): (f64, f64), (scale_x, scale_y): (f64, f64)) -> Option<Vec<(f64, f64)>> {
    let (head, rest) = raw.split_once('(')?;
    if !head.trim().eq_ignore_ascii_case("POLYLINE") {
        return None;
    }
    let nums = rest.trim_end().strip_suffix(')')?.split(',').map(number).collect::<Option<Vec<f64>>>()?;
    let (types, coords) = nums.split_at_checked(2)?;
    // Every x has a y.
    let (points, []) = coords.as_chunks::<2>() else { return None };
    let fx = if types[0] == 0.0 { w } else { scale_x };
    let fy = if types[1] == 0.0 { h } else { scale_y };
    Some(points.iter().map(|&[x, y]| (x * fx, y * fy)).collect())
}

fn is_vdx_geom_row(name: &str) -> bool {
    matches!(
        name,
        "MoveTo"
            | "LineTo"
            | "RelMoveTo"
            | "RelLineTo"
            | "Ellipse"
            | "ArcTo"
            | "EllipticalArcTo"
            | "RelEllipticalArcTo"
            | "RelCubBezTo"
            | "RelQuadBezTo"
            | "PolylineTo"
            | "PolyLineTo"
            | "NURBSTo"
            | "SplineStart"
            | "SplineKnot"
    )
}

fn collect_all_text(el: &Element) -> String {
    let mut s = el.text.clone();
    for c in &el.children {
        s.push_str(&collect_all_text(c));
    }
    s
}

fn cell_str<'a>(el: &'a Element, name: &str) -> Option<&'a str> {
    el.children("Cell").find(|c| c.attr("N") == Some(name)).and_then(|c| c.attr("V"))
}

fn cell_f64(el: &Element, name: &str) -> Option<f64> {
    number(cell_str(el, name)?)
}

/// A number of the file: none when it is not finite or larger than [`MAX_INCHES`].
fn number(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite() && v.abs() <= MAX_INCHES)
}

fn vdx_tag_str<'a>(el: &'a Element, name: &str) -> Option<&'a str> {
    if let Some(c) = el.child(name) {
        return Some(c.text.trim());
    }
    for container in ["XForm", "XForm1D", "TextXForm", "Line", "Fill", "TextBlock"] {
        if let Some(sub) = el.child(container).and_then(|s| s.child(name)) {
            return Some(sub.text.trim());
        }
    }
    None
}

fn vdx_tag_f64(el: &Element, name: &str) -> Option<f64> {
    number(vdx_tag_str(el, name)?)
}

fn shape_str<'a>(el: &'a Element, name: &str) -> Option<&'a str> {
    cell_str(el, name).or_else(|| vdx_tag_str(el, name))
}

fn shape_f64(el: &Element, name: &str) -> Option<f64> {
    number(shape_str(el, name)?)
}

fn row_f64(row: &Element, name: &str) -> Option<f64> {
    cell_f64(row, name).or_else(|| row.child(name).and_then(|c| number(&c.text)))
}

/// The points in the `A` cell of a `PolylineTo` row: its value, else its formula (which is only
/// `Inh` where a shape takes it from its master).
fn row_polyline(row: &Element, size: (f64, f64), scale: (f64, f64)) -> Option<Vec<(f64, f64)>> {
    let cell = row.children("Cell").find(|c| c.attr("N") == Some("A"));
    let tag = row.child("A");
    let texts = [cell.and_then(|c| c.attr("V")), tag.map(|t| t.text.as_str()), cell.and_then(|c| c.attr("F")), tag.and_then(|t| t.attr("F"))];
    texts.into_iter().flatten().find_map(|text| parse_polyline(text, size, scale))
}

fn section_row_str<'a>(el: &'a Element, section: &str, cell: &str) -> Option<&'a str> {
    // VSDX: <Section N="Character"><Row IX="0"><Cell N="Size" V="..."/>
    if let Some(sec) = el.children("Section").find(|s| s.attr("N") == Some(section)) {
        if let Some(row) = sec.child("Row") {
            if let Some(v) = cell_str(row, cell) {
                return Some(v);
            }
        }
    }
    // VDX: <Char><Size>...</Size></Char> or <Para><HorzAlign>...</HorzAlign></Para>
    let vdx_sec = match section {
        "Character" => "Char",
        "Paragraph" => "Para",
        other => other,
    };
    el.child(vdx_sec).and_then(|s| s.child(cell)).map(|c| c.text.trim())
}

fn section_row_f64(el: &Element, section: &str, cell: &str) -> Option<f64> {
    number(section_row_str(el, section, cell)?)
}

/// Parses hex (`#RRGGBB`), `RGB(r,g,b)` or standard Visio palette indices `0..=23`.
fn parse_visio_rgb(raw: &str) -> Option<[u8; 3]> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 6 && hex.is_ascii() {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some([r, g, b]);
        }
    }
    if let Some(inner) = s.strip_prefix("RGB(").or_else(|| s.strip_prefix("rgb(")).and_then(|t| t.strip_suffix(')')) {
        let nums: Vec<u8> = inner.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        if nums.len() >= 3 {
            return Some([nums[0], nums[1], nums[2]]);
        }
    }
    match s.parse::<u8>().ok()? {
        0 => Some([0, 0, 0]),
        1 => Some([255, 255, 255]),
        2 => Some([255, 0, 0]),
        3 => Some([0, 255, 0]),
        4 => Some([0, 0, 255]),
        5 => Some([255, 255, 0]),
        6 => Some([255, 0, 255]),
        7 => Some([0, 255, 255]),
        8 => Some([128, 0, 0]),
        9 => Some([0, 128, 0]),
        10 => Some([0, 0, 128]),
        11 => Some([128, 128, 0]),
        12 => Some([128, 0, 128]),
        13 => Some([0, 128, 128]),
        14 => Some([192, 192, 192]),
        15 => Some([128, 128, 128]),
        _ => None,
    }
}
