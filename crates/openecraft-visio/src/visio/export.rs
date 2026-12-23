//! Multi-page Microsoft Visio (`.vsdx`) export via [`openecraft_core::render::Draw`].

use openecraft_core::analysis::Analysis;
use openecraft_core::frame;
use openecraft_core::geom::{Cubic, P};
use openecraft_core::model::{Project, PropFont, SymbolInst, VAnchor};
use openecraft_core::plotstyle::{OutputMode, PlotDraw};
use openecraft_core::render::{draw_page, Draw, Ink, Opts, TextStyle};
use openecraft_core::structure;
use openecraft_core::symbols::{Anchor, SymbolDef};
use openecraft_core::xml::esc;
use openecraft_core::zip::ZipWriter;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

const MM_PER_INCH: f64 = 25.4;

#[derive(Clone, Debug)]
enum VisioGeom {
    Poly {
        /// Page-space coordinates in inches (y up).
        pts: Vec<(f64, f64)>,
        closed: bool,
        width_in: f64,
        color: String,
        dashed: bool,
        fill: Option<String>,
    },
    Circle {
        /// Page-space centre & radius in inches (y up).
        cx: f64,
        cy: f64,
        r: f64,
        width_in: f64,
        color: String,
        fill: Option<String>,
    },
    Curve {
        /// Page-space cubic Bézier pieces `[p0, p1, p2, p3]` in inches (y up).
        pieces: Vec<[(f64, f64); 4]>,
        closed: bool,
        width_in: f64,
        color: String,
        fill: Option<String>,
    },
    Text {
        /// Page-space anchor in inches (y up).
        x: f64,
        y: f64,
        text: String,
        size_in: f64,
        color: String,
        h: Anchor,
        v: VAnchor,
        angle_deg: f64,
        bold: bool,
        italic: bool,
        underline: bool,
        mono: bool,
    },
    Group {
        name: String,
        sym_key: String,
        children: Vec<VisioGeom>,
    },
}

impl VisioGeom {
    /// Bounding box in page inches `(min_x, min_y, max_x, max_y)`.
    fn bounds(&self) -> Option<(f64, f64, f64, f64)> {
        match self {
            VisioGeom::Poly { pts, .. } => {
                let first = *pts.first()?;
                let (mut min_x, mut min_y, mut max_x, mut max_y) = (first.0, first.1, first.0, first.1);
                for &(x, y) in pts.iter().skip(1) {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
                Some((min_x, min_y, max_x, max_y))
            }
            VisioGeom::Circle { cx, cy, r, .. } => Some((cx - r, cy - r, cx + r, cy + r)),
            VisioGeom::Curve { pieces, .. } => {
                // The control points may lie far outside of the curve.
                const STEPS: usize = 32;
                let first = pieces.first()?[0];
                let (mut min_x, mut min_y, mut max_x, mut max_y) = (first.0, first.1, first.0, first.1);
                for [p0, p1, p2, p3] in pieces {
                    for i in 1..=STEPS {
                        let t = i as f64 / STEPS as f64;
                        let u = 1.0 - t;
                        let at = |a: f64, b: f64, c: f64, d: f64| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
                        let (x, y) = (at(p0.0, p1.0, p2.0, p3.0), at(p0.1, p1.1, p2.1, p3.1));
                        min_x = min_x.min(x);
                        min_y = min_y.min(y);
                        max_x = max_x.max(x);
                        max_y = max_y.max(y);
                    }
                }
                Some((min_x, min_y, max_x, max_y))
            }
            VisioGeom::Text { x, y, text, size_in, h, v, .. } => {
                let (w, ht) = text_box_inches(text, *size_in);
                let (x0, x1) = match h {
                    Anchor::Left => (*x, *x + w),
                    Anchor::Center => (*x - w * 0.5, *x + w * 0.5),
                    Anchor::Right => (*x - w, *x),
                };
                let (y0, y1) = match v {
                    VAnchor::Top => (*y - ht, *y),
                    VAnchor::Middle => (*y - ht * 0.5, *y + ht * 0.5),
                    VAnchor::Bottom => (*y, *y + ht),
                };
                Some((x0, y0, x1, y1))
            }
            VisioGeom::Group { children, .. } => bounds_of(children),
        }
    }
}

fn bounds_of(items: &[VisioGeom]) -> Option<(f64, f64, f64, f64)> {
    let mut acc: Option<(f64, f64, f64, f64)> = None;
    for c in items {
        if let Some((a, b, c2, d)) = c.bounds() {
            acc = Some(match acc {
                None => (a, b, c2, d),
                Some((x0, y0, x1, y1)) => (x0.min(a), y0.min(b), x1.max(c2), y1.max(d)),
            });
        }
    }
    acc
}

fn text_box_inches(text: &str, size_in: f64) -> (f64, f64) {
    let lines: Vec<&str> = text.split('\n').collect();
    let max_chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1).max(1) as f64;
    let line_count = lines.len().max(1) as f64;
    let w = (max_chars * size_in * 0.65).max(size_in * 0.8);
    let h = (line_count * size_in * 1.35).max(size_in * 1.2);
    (w, h)
}

fn ink_color(ink: Ink) -> String {
    match ink {
        Ink::Frame | Ink::FrameText => "#555555".into(),
        Ink::CrossRef => "#1a3d8f".into(),
        Ink::Error => "#cc0000".into(),
        Ink::Plate => "#f2f2f2".into(),
        Ink::Fill => "#dcdcdc".into(),
        Ink::Color([r, g, b]) => format!("#{r:02x}{g:02x}{b:02x}"),
        Ink::Paper => "#ffffff".into(),
        _ => "#000000".into(),
    }
}

/// Draw back end that collects geometry for one Visio page.
pub struct VsdxDraw {
    page_h_mm: f64,
    grouped: bool,
    items: Vec<VisioGeom>,
    group_stack: Vec<(String, String, Vec<VisioGeom>)>,
}

impl VsdxDraw {
    pub fn new(page_h_mm: f64) -> Self {
        Self::with_groups(page_h_mm, true)
    }

    pub fn with_groups(page_h_mm: f64, grouped: bool) -> Self {
        Self { page_h_mm, grouped, items: Vec::new(), group_stack: Vec::new() }
    }

    fn pt(&self, q: P) -> (f64, f64) {
        (q.x as f64 / MM_PER_INCH, (self.page_h_mm - q.y as f64) / MM_PER_INCH)
    }

    fn push(&mut self, item: VisioGeom) {
        if let Some((_, _, children)) = self.group_stack.last_mut() {
            children.push(item);
        } else {
            self.items.push(item);
        }
    }

    fn finish_page_xml(&self, masters: &HashMap<String, u32>) -> String {
        let mut out = String::with_capacity(16 * 1024);
        out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
        out.push_str("<PageContents xmlns=\"http://schemas.microsoft.com/office/visio/2012/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xml:space=\"preserve\">\n");
        out.push_str("  <Shapes>\n");
        let mut next_id: u32 = 1;
        for item in &self.items {
            write_shape(&mut out, item, (0.0, 0.0), masters, &mut next_id, 4);
        }
        out.push_str("  </Shapes>\n");
        out.push_str("</PageContents>\n");
        out
    }
}

impl Draw for VsdxDraw {
    fn line(&mut self, a: P, b: P, width: f32, ink: Ink, dashed: bool) {
        let pa = self.pt(a);
        let pb = self.pt(b);
        if (pa.0 - pb.0).abs() + (pa.1 - pb.1).abs() < 1e-7 {
            return;
        }
        self.push(VisioGeom::Poly {
            pts: vec![pa, pb],
            closed: false,
            width_in: (width.max(0.1) as f64) / MM_PER_INCH,
            color: ink_color(ink),
            dashed,
            fill: None,
        });
    }

    fn poly(&mut self, pts: &[P], closed: bool, width: f32, ink: Ink, fill: bool) {
        if pts.len() < 2 {
            return;
        }
        let converted: Vec<(f64, f64)> = pts.iter().map(|&q| self.pt(q)).collect();
        let col = ink_color(ink);
        let fill_col = if fill { Some(col.clone()) } else { None };
        let stroke_w = if fill && width <= 0.0 { 0.0 } else { (width.max(0.1) as f64) / MM_PER_INCH };
        self.push(VisioGeom::Poly { pts: converted, closed, width_in: stroke_w, color: col, dashed: false, fill: fill_col });
    }

    fn curve(&mut self, pieces: &[Cubic], closed: bool, width: f32, ink: Ink, fill: bool) {
        if pieces.is_empty() {
            return;
        }
        let converted: Vec<[(f64, f64); 4]> = pieces
            .iter()
            .map(|c| [self.pt(c[0]), self.pt(c[1]), self.pt(c[2]), self.pt(c[3])])
            .collect();
        let col = ink_color(ink);
        let fill_col = if fill { Some(col.clone()) } else { None };
        let stroke_w = if fill && width <= 0.0 { 0.0 } else { (width.max(0.1) as f64) / MM_PER_INCH };
        self.push(VisioGeom::Curve { pieces: converted, closed, width_in: stroke_w, color: col, fill: fill_col });
    }

    fn circle(&mut self, c: P, r: f32, width: f32, ink: Ink, fill: bool) {
        let r_in = r as f64 / MM_PER_INCH;
        if r_in <= 1e-6 {
            return;
        }
        let (cx, cy) = self.pt(c);
        let col = ink_color(ink);
        let fill_col = if fill { Some(col.clone()) } else { None };
        let stroke_w = if fill && width <= 0.0 { 0.0 } else { (width.max(0.1) as f64) / MM_PER_INCH };
        self.push(VisioGeom::Circle { cx, cy, r: r_in, width_in: stroke_w, color: col, fill: fill_col });
    }

    fn text(&mut self, pos: P, text: &str, size: f32, h: Anchor, v: VAnchor, ink: Ink) {
        self.styled_text(pos, text, &TextStyle::plain(size, h, v), ink);
    }

    fn styled_text(&mut self, pos: P, text: &str, style: &TextStyle, ink: Ink) {
        if text.is_empty() {
            return;
        }
        let (x, y) = self.pt(pos);
        let size_in = (style.size.max(0.5) as f64) / MM_PER_INCH;
        self.push(VisioGeom::Text {
            x,
            y,
            text: text.to_string(),
            size_in,
            color: ink_color(ink),
            h: style.h,
            v: style.v,
            angle_deg: style.angle as f64,
            bold: style.bold,
            italic: style.italic,
            underline: style.underline,
            mono: style.font == PropFont::Mono,
        });
    }

    fn begin_symbol(&mut self, def: &SymbolDef, s: &SymbolInst) {
        if !self.grouped {
            return;
        }
        let name = if !s.tag.trim().is_empty() {
            s.tag.trim().to_string()
        } else {
            def.name.to_string()
        };
        self.group_stack.push((name, def.key.to_string(), Vec::new()));
    }

    fn end_symbol(&mut self) {
        if !self.grouped {
            return;
        }
        if let Some((name, sym_key, children)) = self.group_stack.pop() {
            if !children.is_empty() {
                self.push(VisioGeom::Group { name, sym_key, children });
            }
        }
    }
}

/// Canonical geometry key for a symbol group's non-text geometry (translation-invariant) and its
/// bounds; none for a symbol that gets no master.
fn symbol_geom_fingerprint(sym_key: &str, children: &[VisioGeom]) -> Option<(String, (f64, f64, f64, f64))> {
    if sym_key.is_empty() || children.iter().any(|c| matches!(c, VisioGeom::Group { .. })) {
        return None;
    }
    let geoms: Vec<&VisioGeom> = children.iter().filter(|c| !matches!(c, VisioGeom::Text { .. })).collect();
    if geoms.is_empty() {
        return None;
    }
    let mut bounds: Option<(f64, f64, f64, f64)> = None;
    for g in &geoms {
        if let Some((a, b, c2, d)) = g.bounds() {
            bounds = Some(match bounds {
                None => (a, b, c2, d),
                Some((x0, y0, x1, y1)) => (x0.min(a), y0.min(b), x1.max(c2), y1.max(d)),
            });
        }
    }
    let (min_x, min_y, max_x, max_y) = bounds?;
    let mut fp = String::with_capacity(256);
    let _ = write!(fp, "{sym_key}|");
    for g in geoms {
        append_geom_fingerprint(&mut fp, g, (min_x, min_y));
    }
    Some((fp, (min_x, min_y, max_x, max_y)))
}

/// Micrometres: places on the grid are whole numbers, so that rounding hardly ever tells equal symbols apart.
fn quantum(v: f64) -> i64 {
    (v * MM_PER_INCH * 1000.0).round() as i64
}

fn append_geom_fingerprint(out: &mut String, item: &VisioGeom, origin: (f64, f64)) {
    match item {
        VisioGeom::Poly { pts, closed, width_in, color, dashed, fill } => {
            let _ = write!(out, "P:{}:{}:{}:{}:{:?}:", *closed as u8, *dashed as u8, quantum(*width_in), color, fill);
            for &(x, y) in pts {
                let _ = write!(out, "{},{};", quantum(x - origin.0), quantum(y - origin.1));
            }
            out.push('|');
        }
        VisioGeom::Circle { cx, cy, r, width_in, color, fill } => {
            let _ = write!(
                out,
                "C:{},{},{}:{}:{}:{:?}|",
                quantum(cx - origin.0),
                quantum(cy - origin.1),
                quantum(*r),
                quantum(*width_in),
                color,
                fill
            );
        }
        VisioGeom::Curve { pieces, closed, width_in, color, fill } => {
            let _ = write!(out, "B:{}:{}:{}:{:?}:", *closed as u8, quantum(*width_in), color, fill);
            for piece in pieces {
                for &(x, y) in piece {
                    let _ = write!(out, "{},{};", quantum(x - origin.0), quantum(y - origin.1));
                }
            }
            out.push('|');
        }
        VisioGeom::Group { .. } | VisioGeom::Text { .. } => {}
    }
}

/// ID of the first shape in the group of a master; the others follow in the order they are drawn.
const FIRST_MASTER_SHAPE: u32 = 2;

struct ExportMaster {
    id: u32,
    name: String,
    /// Width and height in inches.
    size: (f64, f64),
    xml: String,
}

fn build_export_masters(draws: &[&VsdxDraw]) -> (Vec<ExportMaster>, HashMap<String, u32>) {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for draw in draws {
        count_group_fingerprints(&draw.items, &mut counts);
    }

    let mut id_by_fp: HashMap<String, u32> = HashMap::new();
    let mut masters: Vec<ExportMaster> = Vec::new();
    let mut used_names: HashSet<String> = HashSet::new();
    let empty_map: HashMap<String, u32> = HashMap::new();

    for draw in draws {
        collect_export_masters(&draw.items, &counts, &empty_map, &mut id_by_fp, &mut masters, &mut used_names);
    }
    (masters, id_by_fp)
}

fn count_group_fingerprints(items: &[VisioGeom], counts: &mut HashMap<String, usize>) {
    for item in items {
        if let VisioGeom::Group { sym_key, children, .. } = item {
            if let Some((fp, _)) = symbol_geom_fingerprint(sym_key, children) {
                *counts.entry(fp).or_insert(0) += 1;
            }
        }
    }
}

fn collect_export_masters(
    items: &[VisioGeom],
    counts: &HashMap<String, usize>,
    empty_map: &HashMap<String, u32>,
    id_by_fp: &mut HashMap<String, u32>,
    masters: &mut Vec<ExportMaster>,
    used_names: &mut HashSet<String>,
) {
    for item in items {
        let VisioGeom::Group { sym_key, children, .. } = item else { continue };
        let Some((fp, (min_x, min_y, max_x, max_y))) = symbol_geom_fingerprint(sym_key, children) else {
            continue;
        };
        if counts.get(&fp).copied().unwrap_or(0) < 2 || id_by_fp.contains_key(&fp) {
            continue;
        }
        let id = (masters.len() + 1) as u32;
        let base_name = sym_key.trim();
        let mut name = base_name.to_string();
        let mut suffix = 2u32;
        while !used_names.insert(name.to_lowercase()) {
            name = format!("{base_name}_{suffix}");
            suffix += 1;
        }

        let w = (max_x - min_x).max(0.001);
        let h = (max_y - min_y).max(0.001);
        let safe_name = esc(&name);
        let mut xml = String::with_capacity(2048);
        xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
        xml.push_str("<MasterContents xmlns=\"http://schemas.microsoft.com/office/visio/2012/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xml:space=\"preserve\">\n");
        xml.push_str("  <Shapes>\n");
        let _ = writeln!(xml, "    <Shape ID=\"1\" NameU=\"{safe_name}\" Name=\"{safe_name}\" Type=\"Group\">");
        let _ = writeln!(xml, "      <Cell N=\"PinX\" V=\"{:.6}\"/>", w * 0.5);
        let _ = writeln!(xml, "      <Cell N=\"PinY\" V=\"{:.6}\"/>", h * 0.5);
        let _ = writeln!(xml, "      <Cell N=\"Width\" V=\"{w:.6}\"/>");
        let _ = writeln!(xml, "      <Cell N=\"Height\" V=\"{h:.6}\"/>");
        let _ = writeln!(xml, "      <Cell N=\"LocPinX\" V=\"{:.6}\"/>", w * 0.5);
        let _ = writeln!(xml, "      <Cell N=\"LocPinY\" V=\"{:.6}\"/>", h * 0.5);
        let _ = writeln!(xml, "      <Cell N=\"LinePattern\" V=\"0\"/>");
        let _ = writeln!(xml, "      <Cell N=\"FillPattern\" V=\"0\"/>");
        xml.push_str("      <Shapes>\n");
        let mut next_id = FIRST_MASTER_SHAPE;
        for child in children {
            if !matches!(child, VisioGeom::Text { .. }) {
                write_shape(&mut xml, child, (min_x, min_y), empty_map, &mut next_id, 8);
            }
        }
        xml.push_str("      </Shapes>\n");
        xml.push_str("    </Shape>\n");
        xml.push_str("  </Shapes>\n");
        xml.push_str("</MasterContents>\n");

        id_by_fp.insert(fp, id);
        masters.push(ExportMaster { id, name, size: (w, h), xml });
    }
}

fn write_shape(
    out: &mut String,
    item: &VisioGeom,
    origin: (f64, f64),
    masters: &HashMap<String, u32>,
    next_id: &mut u32,
    indent: usize,
) {
    let pad = " ".repeat(indent);
    match item {
        VisioGeom::Group { name, sym_key, children } => {
            if let Some((fp, (min_x, min_y, max_x, max_y))) = symbol_geom_fingerprint(sym_key, children) {
                if let Some(&master_id) = masters.get(&fp) {
                    let w = (max_x - min_x).max(0.001);
                    let h = (max_y - min_y).max(0.001);
                    let pin_x = (min_x + max_x) * 0.5 - origin.0;
                    let pin_y = (min_y + max_y) * 0.5 - origin.1;
                    let id = *next_id;
                    *next_id += 1;
                    let safe_name = esc(name);
                    let _ = writeln!(out, "{pad}<Shape ID=\"{id}\" NameU=\"{safe_name}\" Name=\"{safe_name}\" Type=\"Group\" Master=\"{master_id}\">");
                    let _ = writeln!(out, "{pad}  <Cell N=\"PinX\" V=\"{pin_x:.6}\"/>");
                    let _ = writeln!(out, "{pad}  <Cell N=\"PinY\" V=\"{pin_y:.6}\"/>");
                    let _ = writeln!(out, "{pad}  <Cell N=\"Width\" V=\"{w:.6}\"/>");
                    let _ = writeln!(out, "{pad}  <Cell N=\"Height\" V=\"{h:.6}\"/>");
                    let _ = writeln!(out, "{pad}  <Cell N=\"LocPinX\" V=\"{:.6}\"/>", w * 0.5);
                    let _ = writeln!(out, "{pad}  <Cell N=\"LocPinY\" V=\"{:.6}\"/>", h * 0.5);
                    // Every shape of the master is named, in the order of the drawing among the texts.
                    let _ = writeln!(out, "{pad}  <Shapes>");
                    let mut master_shape = FIRST_MASTER_SHAPE;
                    for child in children {
                        if matches!(child, VisioGeom::Text { .. }) {
                            write_shape(out, child, (min_x, min_y), masters, next_id, indent + 4);
                        } else {
                            let _ = writeln!(out, "{pad}    <Shape ID=\"{next_id}\" Type=\"Shape\" MasterShape=\"{master_shape}\"/>");
                            *next_id += 1;
                            master_shape += 1;
                        }
                    }
                    let _ = writeln!(out, "{pad}  </Shapes>");
                    let _ = writeln!(out, "{pad}</Shape>");
                    return;
                }
            }
            let Some((min_x, min_y, max_x, max_y)) = item.bounds() else { return };
            let w = (max_x - min_x).max(0.001);
            let h = (max_y - min_y).max(0.001);
            let pin_x = (min_x + max_x) * 0.5 - origin.0;
            let pin_y = (min_y + max_y) * 0.5 - origin.1;
            let id = *next_id;
            *next_id += 1;
            let safe_name = esc(name);
            let _ = writeln!(out, "{pad}<Shape ID=\"{id}\" NameU=\"{safe_name}\" Name=\"{safe_name}\" Type=\"Group\">");
            let _ = writeln!(out, "{pad}  <Cell N=\"PinX\" V=\"{pin_x:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"PinY\" V=\"{pin_y:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"Width\" V=\"{w:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"Height\" V=\"{h:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LocPinX\" V=\"{:.6}\"/>", w * 0.5);
            let _ = writeln!(out, "{pad}  <Cell N=\"LocPinY\" V=\"{:.6}\"/>", h * 0.5);
            let _ = writeln!(out, "{pad}  <Cell N=\"LinePattern\" V=\"0\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"FillPattern\" V=\"0\"/>");
            let _ = writeln!(out, "{pad}  <Shapes>");
            for child in children {
                write_shape(out, child, (min_x, min_y), masters, next_id, indent + 4);
            }
            let _ = writeln!(out, "{pad}  </Shapes>");
            let _ = writeln!(out, "{pad}</Shape>");
        }
        VisioGeom::Poly { pts, closed, width_in, color, dashed, fill } => {
            let Some((min_x, min_y, max_x, max_y)) = item.bounds() else { return };
            let w = (max_x - min_x).max(0.0005);
            let h = (max_y - min_y).max(0.0005);
            let pin_x = (min_x + max_x) * 0.5 - origin.0;
            let pin_y = (min_y + max_y) * 0.5 - origin.1;
            let id = *next_id;
            *next_id += 1;

            let line_pat = if *width_in <= 0.0 {
                0
            } else if *dashed {
                2
            } else {
                1
            };
            let no_fill = if fill.is_some() { 0 } else { 1 };
            let no_line = if *width_in <= 0.0 { 1 } else { 0 };

            let _ = writeln!(out, "{pad}<Shape ID=\"{id}\" Type=\"Shape\">");
            let _ = writeln!(out, "{pad}  <Cell N=\"PinX\" V=\"{pin_x:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"PinY\" V=\"{pin_y:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"Width\" V=\"{w:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"Height\" V=\"{h:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LocPinX\" V=\"{:.6}\"/>", w * 0.5);
            let _ = writeln!(out, "{pad}  <Cell N=\"LocPinY\" V=\"{:.6}\"/>", h * 0.5);
            let _ = writeln!(out, "{pad}  <Cell N=\"LineWeight\" V=\"{width_in:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LineColor\" V=\"{color}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LinePattern\" V=\"{line_pat}\"/>");
            if let Some(fc) = fill {
                let _ = writeln!(out, "{pad}  <Cell N=\"FillForegnd\" V=\"{fc}\"/>");
                let _ = writeln!(out, "{pad}  <Cell N=\"FillPattern\" V=\"1\"/>");
            } else {
                let _ = writeln!(out, "{pad}  <Cell N=\"FillPattern\" V=\"0\"/>");
            }
            let _ = writeln!(out, "{pad}  <Section N=\"Geometry\" IX=\"0\">");
            let _ = writeln!(out, "{pad}    <Cell N=\"NoFill\" V=\"{no_fill}\"/>");
            let _ = writeln!(out, "{pad}    <Cell N=\"NoLine\" V=\"{no_line}\"/>");
            let _ = writeln!(out, "{pad}    <Cell N=\"NoShow\" V=\"0\"/>");
            let mut row_ix = 1u32;
            for (i, &(px, py)) in pts.iter().enumerate() {
                let lx = px - min_x;
                let ly = py - min_y;
                let tag = if i == 0 { "MoveTo" } else { "LineTo" };
                let _ = writeln!(out, "{pad}    <Row T=\"{tag}\" IX=\"{row_ix}\"><Cell N=\"X\" V=\"{lx:.6}\"/><Cell N=\"Y\" V=\"{ly:.6}\"/></Row>");
                row_ix += 1;
            }
            if *closed {
                if let Some(&(fx, fy)) = pts.first() {
                    let lx = fx - min_x;
                    let ly = fy - min_y;
                    let _ = writeln!(out, "{pad}    <Row T=\"LineTo\" IX=\"{row_ix}\"><Cell N=\"X\" V=\"{lx:.6}\"/><Cell N=\"Y\" V=\"{ly:.6}\"/></Row>");
                }
            }
            let _ = writeln!(out, "{pad}  </Section>");
            let _ = writeln!(out, "{pad}</Shape>");
        }
        VisioGeom::Circle { cx, cy, r, width_in, color, fill } => {
            let d = r * 2.0;
            let pin_x = cx - origin.0;
            let pin_y = cy - origin.1;
            let id = *next_id;
            *next_id += 1;
            let line_pat = if *width_in <= 0.0 { 0 } else { 1 };
            let no_fill = if fill.is_some() { 0 } else { 1 };
            let no_line = if *width_in <= 0.0 { 1 } else { 0 };

            let _ = writeln!(out, "{pad}<Shape ID=\"{id}\" Type=\"Shape\">");
            let _ = writeln!(out, "{pad}  <Cell N=\"PinX\" V=\"{pin_x:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"PinY\" V=\"{pin_y:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"Width\" V=\"{d:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"Height\" V=\"{d:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LocPinX\" V=\"{r:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LocPinY\" V=\"{r:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LineWeight\" V=\"{width_in:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LineColor\" V=\"{color}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LinePattern\" V=\"{line_pat}\"/>");
            if let Some(fc) = fill {
                let _ = writeln!(out, "{pad}  <Cell N=\"FillForegnd\" V=\"{fc}\"/>");
                let _ = writeln!(out, "{pad}  <Cell N=\"FillPattern\" V=\"1\"/>");
            } else {
                let _ = writeln!(out, "{pad}  <Cell N=\"FillPattern\" V=\"0\"/>");
            }
            let _ = writeln!(out, "{pad}  <Section N=\"Geometry\" IX=\"0\">");
            let _ = writeln!(out, "{pad}    <Cell N=\"NoFill\" V=\"{no_fill}\"/>");
            let _ = writeln!(out, "{pad}    <Cell N=\"NoLine\" V=\"{no_line}\"/>");
            let _ = writeln!(out, "{pad}    <Cell N=\"NoShow\" V=\"0\"/>");
            let _ = writeln!(
                out,
                "{pad}    <Row T=\"Ellipse\" IX=\"1\"><Cell N=\"X\" V=\"{r:.6}\"/><Cell N=\"Y\" V=\"{r:.6}\"/><Cell N=\"A\" V=\"{d:.6}\"/><Cell N=\"B\" V=\"{r:.6}\"/><Cell N=\"C\" V=\"{r:.6}\"/><Cell N=\"D\" V=\"{d:.6}\"/></Row>"
            );
            let _ = writeln!(out, "{pad}  </Section>");
            let _ = writeln!(out, "{pad}</Shape>");
        }
        VisioGeom::Curve { pieces, closed, width_in, color, fill } => {
            let Some((min_x, min_y, max_x, max_y)) = item.bounds() else { return };
            let w = (max_x - min_x).max(0.0005);
            let h = (max_y - min_y).max(0.0005);
            let pin_x = (min_x + max_x) * 0.5 - origin.0;
            let pin_y = (min_y + max_y) * 0.5 - origin.1;
            let id = *next_id;
            *next_id += 1;
            let line_pat = if *width_in <= 0.0 { 0 } else { 1 };
            let no_fill = if fill.is_some() && *closed { 0 } else { 1 };
            let no_line = if *width_in <= 0.0 { 1 } else { 0 };
            let rx = |x: f64| (x - min_x) / w;
            let ry = |y: f64| (y - min_y) / h;

            let _ = writeln!(out, "{pad}<Shape ID=\"{id}\" Type=\"Shape\">");
            let _ = writeln!(out, "{pad}  <Cell N=\"PinX\" V=\"{pin_x:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"PinY\" V=\"{pin_y:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"Width\" V=\"{w:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"Height\" V=\"{h:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LocPinX\" V=\"{:.6}\"/>", w * 0.5);
            let _ = writeln!(out, "{pad}  <Cell N=\"LocPinY\" V=\"{:.6}\"/>", h * 0.5);
            let _ = writeln!(out, "{pad}  <Cell N=\"LineWeight\" V=\"{width_in:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LineColor\" V=\"{color}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LinePattern\" V=\"{line_pat}\"/>");
            if let Some(fc) = fill.as_ref().filter(|_| *closed) {
                let _ = writeln!(out, "{pad}  <Cell N=\"FillForegnd\" V=\"{fc}\"/>");
                let _ = writeln!(out, "{pad}  <Cell N=\"FillPattern\" V=\"1\"/>");
            } else {
                let _ = writeln!(out, "{pad}  <Cell N=\"FillPattern\" V=\"0\"/>");
            }
            let _ = writeln!(out, "{pad}  <Section N=\"Geometry\" IX=\"0\">");
            let _ = writeln!(out, "{pad}    <Cell N=\"NoFill\" V=\"{no_fill}\"/>");
            let _ = writeln!(out, "{pad}    <Cell N=\"NoLine\" V=\"{no_line}\"/>");
            let _ = writeln!(out, "{pad}    <Cell N=\"NoShow\" V=\"0\"/>");
            let start = pieces[0][0];
            let _ = writeln!(
                out,
                "{pad}    <Row T=\"RelMoveTo\" IX=\"1\"><Cell N=\"X\" V=\"{:.6}\"/><Cell N=\"Y\" V=\"{:.6}\"/></Row>",
                rx(start.0),
                ry(start.1)
            );
            for (idx, piece) in pieces.iter().enumerate() {
                let row_ix = idx + 2;
                let [_, p1, p2, p3] = *piece;
                let _ = writeln!(
                    out,
                    "{pad}    <Row T=\"RelCubBezTo\" IX=\"{row_ix}\"><Cell N=\"X\" V=\"{:.6}\"/><Cell N=\"Y\" V=\"{:.6}\"/><Cell N=\"A\" V=\"{:.6}\"/><Cell N=\"B\" V=\"{:.6}\"/><Cell N=\"C\" V=\"{:.6}\"/><Cell N=\"D\" V=\"{:.6}\"/></Row>",
                    rx(p3.0),
                    ry(p3.1),
                    rx(p1.0),
                    ry(p1.1),
                    rx(p2.0),
                    ry(p2.1),
                );
            }
            let _ = writeln!(out, "{pad}  </Section>");
            let _ = writeln!(out, "{pad}</Shape>");
        }
        VisioGeom::Text { x, y, text, size_in, color, h, v, angle_deg, bold, italic, underline, mono } => {
            let (w, ht) = text_box_inches(text, *size_in);
            let loc_x = match h {
                Anchor::Left => 0.0,
                Anchor::Center => w * 0.5,
                Anchor::Right => w,
            };
            let loc_y = match v {
                VAnchor::Top => ht,
                VAnchor::Middle => ht * 0.5,
                VAnchor::Bottom => 0.0,
            };
            let horz_align = match h {
                Anchor::Left => 0,
                Anchor::Center => 1,
                Anchor::Right => 2,
            };
            let vert_align = match v {
                VAnchor::Top => 0,
                VAnchor::Middle => 1,
                VAnchor::Bottom => 2,
            };
            let style_bits: u32 = u32::from(*bold) | (u32::from(*italic) << 1) | (u32::from(*underline) << 2);
            let angle_rad = angle_deg.to_radians();
            let pin_x = x - origin.0;
            let pin_y = y - origin.1;
            let id = *next_id;
            *next_id += 1;

            let _ = writeln!(out, "{pad}<Shape ID=\"{id}\" Type=\"Shape\">");
            let _ = writeln!(out, "{pad}  <Cell N=\"PinX\" V=\"{pin_x:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"PinY\" V=\"{pin_y:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"Width\" V=\"{w:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"Height\" V=\"{ht:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LocPinX\" V=\"{loc_x:.6}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LocPinY\" V=\"{loc_y:.6}\"/>");
            if angle_rad.abs() > 1e-6 {
                let _ = writeln!(out, "{pad}  <Cell N=\"Angle\" V=\"{angle_rad:.6}\"/>");
            }
            let _ = writeln!(out, "{pad}  <Cell N=\"LinePattern\" V=\"0\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"FillPattern\" V=\"0\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"VerticalAlign\" V=\"{vert_align}\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"TopMargin\" V=\"0\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"BottomMargin\" V=\"0\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"LeftMargin\" V=\"0\"/>");
            let _ = writeln!(out, "{pad}  <Cell N=\"RightMargin\" V=\"0\"/>");
            let _ = writeln!(out, "{pad}  <Section N=\"Character\">");
            let _ = writeln!(out, "{pad}    <Row IX=\"0\">");
            let _ = writeln!(out, "{pad}      <Cell N=\"Font\" V=\"{}\"/>", if *mono { "Courier New" } else { "Arial" });
            let _ = writeln!(out, "{pad}      <Cell N=\"Color\" V=\"{color}\"/>");
            let _ = writeln!(out, "{pad}      <Cell N=\"Style\" V=\"{style_bits}\"/>");
            let _ = writeln!(out, "{pad}      <Cell N=\"Size\" V=\"{size_in:.6}\"/>");
            let _ = writeln!(out, "{pad}    </Row>");
            let _ = writeln!(out, "{pad}  </Section>");
            let _ = writeln!(out, "{pad}  <Section N=\"Paragraph\">");
            let _ = writeln!(out, "{pad}    <Row IX=\"0\"><Cell N=\"HorzAlign\" V=\"{horz_align}\"/></Row>");
            let _ = writeln!(out, "{pad}  </Section>");
            let _ = writeln!(out, "{pad}  <Text>{}</Text>", esc(text));
            let _ = writeln!(out, "{pad}</Shape>");
        }
    }
}

/// Exports all pages of `prj` as a `.vsdx` archive.
pub fn export_document(prj: &Project, an: &Analysis) -> Vec<u8> {
    let all: Vec<usize> = (0..prj.pages.len()).collect();
    export_pages(prj, an, &all, OutputMode::Colour)
}

/// Exports the selected pages `sel` of `prj` as a standard multi-page `.vsdx` archive
/// with placed symbols grouped by device.
pub fn export_pages(prj: &Project, an: &Analysis, sel: &[usize], mode: OutputMode) -> Vec<u8> {
    export_pages_with(prj, an, sel, mode, true)
}

/// Exports the selected pages `sel` of `prj` as a standard multi-page `.vsdx` archive.
/// When `grouped` is `false`, placed symbols are exploded into flat shapes.
pub fn export_pages_with(prj: &Project, an: &Analysis, sel: &[usize], mode: OutputMode, grouped: bool) -> Vec<u8> {
    let mut zip = ZipWriter::new(&prj.info.date);
    let mut drawn_pages: Vec<(usize, String, f64, f64, VsdxDraw)> = Vec::with_capacity(sel.len());
    let mut used_names = HashSet::new();

    for (idx, &page_i) in sel.iter().enumerate() {
        let Some(page) = prj.pages.get(page_i) else { continue };
        let (w_mm, h_mm) = frame::of_page(prj, page_i).size();
        let mut draw = VsdxDraw::with_groups(h_mm as f64, grouped);
        let opts = Opts::default();
        if PlotDraw::needed(prj, mode) {
            let mut plot = PlotDraw::new(&mut draw, prj, mode);
            draw_page(&mut plot, prj, &an.index, an, page_i, &opts);
        } else {
            draw_page(&mut draw, prj, &an.index, an, page_i, &opts);
        }

        let base_name = {
            let full = structure::page_full_name(page);
            if full.trim().is_empty() { format!("Page {}", idx + 1) } else { full }
        };
        let mut name = base_name.clone();
        let mut n = 2;
        while !used_names.insert(name.to_lowercase()) {
            name = format!("{base_name} ({n})");
            n += 1;
        }
        drawn_pages.push((idx + 1, name, w_mm as f64 / MM_PER_INCH, h_mm as f64 / MM_PER_INCH, draw));
    }

    let draw_refs: Vec<&VsdxDraw> = drawn_pages.iter().map(|(_, _, _, _, d)| d).collect();
    let (masters, master_ids) = if grouped {
        build_export_masters(&draw_refs)
    } else {
        (Vec::new(), HashMap::new())
    };
    let page_meta: Vec<(usize, String, f64, f64, String)> = drawn_pages
        .into_iter()
        .map(|(num, name, w_in, h_in, draw)| {
            let xml = draw.finish_page_xml(&master_ids);
            (num, name, w_in, h_in, xml)
        })
        .collect();

    // 1. [Content_Types].xml
    let mut ct = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\n\
           <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\n\
           <Default Extension=\"xml\" ContentType=\"application/xml\"/>\n\
           <Override PartName=\"/visio/document.xml\" ContentType=\"application/vnd.ms-visio.drawing.main+xml\"/>\n\
           <Override PartName=\"/visio/pages/pages.xml\" ContentType=\"application/vnd.ms-visio.pages+xml\"/>\n",
    );
    if !masters.is_empty() {
        ct.push_str("  <Override PartName=\"/visio/masters/masters.xml\" ContentType=\"application/vnd.ms-visio.masters+xml\"/>\n");
        for m in &masters {
            let _ = writeln!(
                ct,
                "  <Override PartName=\"/visio/masters/master{}.xml\" ContentType=\"application/vnd.ms-visio.master+xml\"/>",
                m.id
            );
        }
    }
    for (num, ..) in &page_meta {
        let _ = writeln!(ct, "  <Override PartName=\"/visio/pages/page{num}.xml\" ContentType=\"application/vnd.ms-visio.page+xml\"/>");
    }
    ct.push_str("</Types>\n");
    zip.add("[Content_Types].xml", ct.as_bytes());

    // 2. _rels/.rels
    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
          <Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/document\" Target=\"visio/document.xml\"/>\n\
        </Relationships>\n";
    zip.add("_rels/.rels", root_rels.as_bytes());

    // 3. visio/document.xml & visio/_rels/document.xml.rels
    let doc_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
        <VisioDocument xmlns=\"http://schemas.microsoft.com/office/visio/2012/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xml:space=\"preserve\">\n\
          <DocumentSettings DefaultTabStop=\"0.5\">\n\
            <GlueSettings>9</GlueSettings>\n\
            <SnapSettings>65847</SnapSettings>\n\
          </DocumentSettings>\n\
          <DocumentSheet NameU=\"TheDoc\">\n\
            <Cell N=\"OutputFormat\" V=\"0\"/>\n\
          </DocumentSheet>\n\
        </VisioDocument>\n";
    zip.add("visio/document.xml", doc_xml.as_bytes());

    let mut doc_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n\
           <Relationship Id=\"rId1\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/pages\" Target=\"pages/pages.xml\"/>\n",
    );
    if !masters.is_empty() {
        doc_rels.push_str(
            "  <Relationship Id=\"rId2\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/masters\" Target=\"masters/masters.xml\"/>\n",
        );
    }
    doc_rels.push_str("</Relationships>\n");
    zip.add("visio/_rels/document.xml.rels", doc_rels.as_bytes());

    // 3b. visio/masters/ (shared stencils for repeated symbols)
    if !masters.is_empty() {
        let mut masters_xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
             <Masters xmlns=\"http://schemas.microsoft.com/office/visio/2012/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xml:space=\"preserve\">\n",
        );
        let mut masters_rels = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
             <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n",
        );
        for m in &masters {
            let safe = esc(&m.name);
            let _ = writeln!(masters_xml, "  <Master ID=\"{}\" NameU=\"{safe}\" Name=\"{safe}\">", m.id);
            let _ = writeln!(masters_xml, "    <PageSheet>");
            let _ = writeln!(masters_xml, "      <Cell N=\"PageWidth\" V=\"{:.6}\"/>", m.size.0);
            let _ = writeln!(masters_xml, "      <Cell N=\"PageHeight\" V=\"{:.6}\"/>", m.size.1);
            let _ = writeln!(masters_xml, "      <Cell N=\"PageScale\" V=\"1\" U=\"MM\"/>");
            let _ = writeln!(masters_xml, "      <Cell N=\"DrawingScale\" V=\"1\" U=\"MM\"/>");
            let _ = writeln!(masters_xml, "    </PageSheet>");
            let _ = writeln!(masters_xml, "    <Rel r:id=\"rId{}\"/>", m.id);
            let _ = writeln!(masters_xml, "  </Master>");
            let _ = writeln!(
                masters_rels,
                "  <Relationship Id=\"rId{}\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/master\" Target=\"master{}.xml\"/>",
                m.id, m.id
            );
            zip.add(&format!("visio/masters/master{}.xml", m.id), m.xml.as_bytes());
        }
        masters_xml.push_str("</Masters>\n");
        masters_rels.push_str("</Relationships>\n");
        zip.add("visio/masters/masters.xml", masters_xml.as_bytes());
        zip.add("visio/masters/_rels/masters.xml.rels", masters_rels.as_bytes());
    }

    // 4. visio/pages/pages.xml & visio/pages/_rels/pages.xml.rels
    let mut pages_xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Pages xmlns=\"http://schemas.microsoft.com/office/visio/2012/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xml:space=\"preserve\">\n",
    );
    let mut pages_rels = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\n",
    );
    for (num, name, w_in, h_in, xml) in &page_meta {
        let safe = esc(name);
        let _ = writeln!(pages_xml, "  <Page ID=\"{num}\" NameU=\"{safe}\" Name=\"{safe}\">");
        let _ = writeln!(pages_xml, "    <PageSheet>");
        let _ = writeln!(pages_xml, "      <Cell N=\"PageWidth\" V=\"{w_in:.6}\"/>");
        let _ = writeln!(pages_xml, "      <Cell N=\"PageHeight\" V=\"{h_in:.6}\"/>");
        let _ = writeln!(pages_xml, "      <Cell N=\"PageScale\" V=\"1\" U=\"MM\"/>");
        let _ = writeln!(pages_xml, "      <Cell N=\"DrawingScale\" V=\"1\" U=\"MM\"/>");
        let _ = writeln!(pages_xml, "      <Cell N=\"DrawingSizeType\" V=\"4\"/>");
        let _ = writeln!(pages_xml, "    </PageSheet>");
        let _ = writeln!(pages_xml, "    <Rel r:id=\"rId{num}\"/>");
        let _ = writeln!(pages_xml, "  </Page>");

        let _ = writeln!(
            pages_rels,
            "  <Relationship Id=\"rId{num}\" Type=\"http://schemas.microsoft.com/visio/2010/relationships/page\" Target=\"page{num}.xml\"/>"
        );
        zip.add(&format!("visio/pages/page{num}.xml"), xml.as_bytes());
    }
    pages_xml.push_str("</Pages>\n");
    pages_rels.push_str("</Relationships>\n");
    zip.add("visio/pages/pages.xml", pages_xml.as_bytes());
    zip.add("visio/pages/_rels/pages.xml.rels", pages_rels.as_bytes());

    zip.finish()
}
