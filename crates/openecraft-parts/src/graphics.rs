//! Graphical models of parts: a 2D front view (for mounting layouts) and a 3D mesh
//! (for the 3D panel view), with importers for SVG, STL and OBJ.
//!
//! Units are millimetres.
//! - 2D: origin at the top left corner of the front view, x to the right, y down.
//! - 3D: x to the right, y up, z towards the viewer (out of the mounting plate).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Largest mesh accepted by the importers.
pub const MAX_TRIANGLES: usize = 200_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Prim2d {
    Line { a: [f32; 2], b: [f32; 2] },
    Rect { min: [f32; 2], max: [f32; 2], #[serde(default)] fill: bool },
    Circle { c: [f32; 2], r: f32, #[serde(default)] fill: bool },
    Polyline { pts: Vec<[f32; 2]>, #[serde(default)] closed: bool, #[serde(default)] fill: bool },
    Text { pos: [f32; 2], text: String, size: f32 },
}

/// Front view of a part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Model2d {
    pub width: f32,
    pub height: f32,
    pub prims: Vec<Prim2d>,
}

/// Estimated width of a text of a front view, for one that is placed by its middle.
pub fn text_width(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * 0.7
}

impl Prim2d {
    /// Its measures are numbers a project file can hold: `1e300` reads as infinite, which JSON writes as `null`.
    fn measured(&self) -> bool {
        match self {
            Prim2d::Line { a, b } => at_ok(a) && at_ok(b),
            Prim2d::Rect { min, max, .. } => at_ok(min) && at_ok(max),
            Prim2d::Circle { c, r, .. } => at_ok(c) && ok(*r),
            Prim2d::Polyline { pts, .. } => pts.iter().all(at_ok),
            Prim2d::Text { pos, size, .. } => at_ok(pos) && ok(*size),
        }
    }

    /// Moves its points by `f`, a map that keeps the directions of the axes or swaps them.
    pub fn map_points(&mut self, f: impl Fn([f32; 2]) -> [f32; 2]) {
        match self {
            Prim2d::Line { a, b } => (*a, *b) = (f(*a), f(*b)),
            Prim2d::Rect { min, max, .. } => {
                let (a, b) = (f(*min), f(*max));
                *min = [a[0].min(b[0]), a[1].min(b[1])];
                *max = [a[0].max(b[0]), a[1].max(b[1])];
            }
            Prim2d::Circle { c: p, .. } | Prim2d::Text { pos: p, .. } => *p = f(*p),
            Prim2d::Polyline { pts, .. } => pts.iter_mut().for_each(|p| *p = f(*p)),
        }
    }
}

fn ok(v: f32) -> bool {
    v.abs() < 1e9
}

fn at_ok(q: &[f32; 2]) -> bool {
    ok(q[0]) && ok(q[1])
}

impl Model2d {
    /// The drawing `prims` with its own extent as the view; `None` for one without an extent.
    pub fn around(mut prims: Vec<Prim2d>) -> Option<Model2d> {
        prims.retain(Prim2d::measured);
        let (min, max) = bounds_2d(&prims);
        let (width, height) = (max[0] - min[0], max[1] - min[1]);
        if !(width > 0.0 && height > 0.0) {
            return None;
        }
        prims.iter_mut().for_each(|prim| prim.map_points(|p| [p[0] - min[0], p[1] - min[1]]));
        Some(Model2d { width, height, prims })
    }

    /// Turns the view by 90° clockwise. Its texts stay upright, turned about their middle.
    pub fn rotate90(&mut self) {
        let height = self.height;
        let turned = |[x, y]: [f32; 2]| [height - y, x];
        for prim in &mut self.prims {
            if let Prim2d::Text { pos, text, size } = prim {
                let half = text_width(text, *size) / 2.0;
                let [x, y] = turned([pos[0] + half, pos[1]]);
                *pos = [x - half, y];
            } else {
                prim.map_points(turned);
            }
        }
        (self.width, self.height) = (self.height, self.width);
    }

    /// Multiplies all measures by `f`.
    pub fn scale(&mut self, f: f32) {
        for prim in &mut self.prims {
            prim.map_points(|p| p.map(|v| v * f));
            if let Prim2d::Circle { r: v, .. } | Prim2d::Text { size: v, .. } = prim {
                *v *= f;
            }
        }
        self.width *= f;
        self.height *= f;
    }
}

/// Triangle mesh of a part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mesh3d {
    pub vertices: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    /// Colour (red, green, blue) of each triangle; triangles without one (all of an
    /// imported mesh) have the colour the view gives the device.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<[u8; 3]>,
}

/// Colour of the triangles of a painted mesh that were not painted.
pub const UNPAINTED: [u8; 3] = [200, 204, 210];

/// Colour of the door of an enclosure's model (with what is mounted on it: hinge
/// leaves, lock, seal): the panel layout opens the triangles of this colour with the
/// door.
pub const DOOR_PAINT: [u8; 3] = [190, 194, 200];

impl Mesh3d {
    /// Axis aligned bounding box (min, max).
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for v in &self.vertices {
            for k in 0..3 {
                min[k] = min[k].min(v[k]);
                max[k] = max[k].max(v[k]);
            }
        }
        if self.vertices.is_empty() {
            ([0.0; 3], [0.0; 3])
        } else {
            (min, max)
        }
    }

    /// Width, height, depth.
    pub fn size(&self) -> [f32; 3] {
        let (min, max) = self.bounds();
        [max[0] - min[0], max[1] - min[1], max[2] - min[2]]
    }

    /// Moves the mesh so that its bounding box starts at the origin.
    pub fn normalize(&mut self) {
        let (min, _) = self.bounds();
        for v in &mut self.vertices {
            for k in 0..3 {
                v[k] -= min[k];
            }
        }
    }

    pub fn scale(&mut self, f: f32) {
        for v in &mut self.vertices {
            for c in v.iter_mut() {
                *c *= f;
            }
        }
        self.normalize();
    }

    /// Rotates by 90° around an axis (0 = x, 1 = y, 2 = z), right handed.
    pub fn rotate90(&mut self, axis: usize) {
        for v in &mut self.vertices {
            let [x, y, z] = *v;
            *v = match axis {
                0 => [x, -z, y],
                1 => [z, y, -x],
                _ => [-y, x, z],
            };
        }
        self.normalize();
    }

    /// Colour of triangle `i`, if the mesh is painted.
    pub fn color(&self, i: usize) -> Option<[u8; 3]> {
        self.colors.get(i).copied()
    }

    /// Paints the triangles from `from` on with `c` (the ones before without a colour
    /// get [`UNPAINTED`]).
    pub fn paint(&mut self, from: usize, c: [u8; 3]) {
        let from = from.min(self.triangles.len());
        if self.colors.len() < from {
            self.colors.resize(from, UNPAINTED);
        }
        self.colors.truncate(from);
        self.colors.resize(self.triangles.len(), c);
    }

    /// A box painted with `c`.
    pub fn add_painted_box(&mut self, min: [f32; 3], max: [f32; 3], c: [u8; 3]) {
        let from = self.triangles.len();
        self.add_box(min, max);
        self.paint(from, c);
    }

    /// A closed frustum along `axis` (0 = x, 1 = y, 2 = z) from the centre `base` over
    /// `len`, with the radius `r0` at the base and `r1` at the other end, `n` sides,
    /// painted with `c` (outward facing, counter clockwise triangles).
    #[allow(clippy::too_many_arguments)]
    pub fn add_frustum(&mut self, base: [f32; 3], axis: usize, r0: f32, r1: f32, len: f32, n: usize, c: [u8; 3]) {
        let from = self.triangles.len();
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        let first = self.vertices.len() as u32;
        let n = n.max(3);
        for (r, along) in [(r0, 0.0), (r1, len)] {
            for k in 0..n {
                let t = k as f32 / n as f32 * std::f32::consts::TAU;
                let mut q = base;
                q[u] += r * t.cos();
                q[v] += r * t.sin();
                q[axis] += along;
                self.vertices.push(q);
            }
        }
        let mut c1 = base;
        c1[axis] += len;
        self.vertices.push(base);
        self.vertices.push(c1);
        let (bottom, top, n32) = (first, first + n as u32, n as u32);
        let (cb, ct) = (first + 2 * n32, first + 2 * n32 + 1);
        for k in 0..n32 {
            let k1 = (k + 1) % n32;
            self.triangles.push([bottom + k, bottom + k1, top + k1]);
            self.triangles.push([bottom + k, top + k1, top + k]);
            if r0 > 0.0 {
                self.triangles.push([cb, bottom + k1, bottom + k]);
            }
            if r1 > 0.0 {
                self.triangles.push([ct, top + k, top + k1]);
            }
        }
        self.paint(from, c);
    }

    /// A closed cylinder (see [`Mesh3d::add_frustum`]).
    #[allow(clippy::too_many_arguments)]
    pub fn add_cylinder(&mut self, base: [f32; 3], axis: usize, r: f32, len: f32, n: usize, c: [u8; 3]) {
        self.add_frustum(base, axis, r, r, len, n, c);
    }

    /// Adds an axis aligned box (outward facing, counter clockwise triangles).
    pub fn add_box(&mut self, min: [f32; 3], max: [f32; 3]) {
        let base = self.vertices.len() as u32;
        for i in 0..8u32 {
            self.vertices.push([
                if i & 4 == 0 { min[0] } else { max[0] },
                if i & 2 == 0 { min[1] } else { max[1] },
                if i & 1 == 0 { min[2] } else { max[2] },
            ]);
        }
        // Faces as quads of corner indices (bits: x y z), counter clockwise from outside.
        let quads = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
        for q in quads {
            self.triangles.push([base + q[0], base + q[1], base + q[2]]);
            self.triangles.push([base + q[0], base + q[2], base + q[3]]);
        }
    }
}

/// Collects triangles and merges identical vertices (STL / OBJ / STEP import).
pub struct MeshBuilder {
    scale: f32,
    mesh: Mesh3d,
    index: HashMap<(i64, i64, i64), u32>,
}

impl Default for MeshBuilder {
    fn default() -> Self {
        MeshBuilder::new()
    }
}

impl MeshBuilder {
    pub fn new() -> MeshBuilder {
        MeshBuilder::scaled(1.0)
    }

    /// A builder that multiplies every coordinate by `scale` (millimetres per unit of the
    /// file) before it merges the vertices, which it compares to a thousandth of a millimetre.
    pub fn scaled(scale: f32) -> MeshBuilder {
        MeshBuilder { scale, mesh: Mesh3d::default(), index: HashMap::new() }
    }

    fn vertex(&mut self, v: [f32; 3]) -> u32 {
        let v = v.map(|c| c * self.scale);
        let key = ((v[0] * 1000.0).round() as i64, (v[1] * 1000.0).round() as i64, (v[2] * 1000.0).round() as i64);
        if let Some(&i) = self.index.get(&key) {
            return i;
        }
        let i = self.mesh.vertices.len() as u32;
        self.mesh.vertices.push(v);
        self.index.insert(key, i);
        i
    }

    /// Adds a triangle; an error once the mesh has [`MAX_TRIANGLES`] triangles.
    pub fn triangle(&mut self, a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> Result<(), String> {
        if self.mesh.triangles.len() >= MAX_TRIANGLES {
            return Err(format!("model has more than {MAX_TRIANGLES} triangles"));
        }
        let t = [self.vertex(a), self.vertex(b), self.vertex(c)];
        if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
            self.mesh.triangles.push(t);
            if !self.mesh.colors.is_empty() {
                self.mesh.colors.push(UNPAINTED);
            }
        }
        Ok(())
    }

    /// Adds a painted triangle, retaining colour alignment when vertices merge.
    pub fn painted_triangle(&mut self, a: [f32; 3], b: [f32; 3], c: [f32; 3], color: [u8; 3]) -> Result<(), String> {
        let from = self.mesh.triangles.len();
        self.triangle(a, b, c)?;
        if self.mesh.triangles.len() > from {
            self.mesh.paint(from, color);
        }
        Ok(())
    }

    /// The mesh, moved to the origin; an error without triangles.
    pub fn finish(mut self) -> Result<Mesh3d, String> {
        if self.mesh.triangles.is_empty() {
            return Err("no triangles found".into());
        }
        if self.mesh.vertices.iter().flatten().any(|c| !c.is_finite()) {
            return Err("invalid coordinates".into());
        }
        self.mesh.normalize();
        Ok(self.mesh)
    }
}

/// Reads an STL file (ASCII or binary).
pub fn parse_stl(bytes: &[u8]) -> Result<Mesh3d, String> {
    parse_stl_in(bytes, 1.0)
}

/// Reads an STL file whose coordinates are in a unit of `mm` millimetres.
pub fn parse_stl_in(bytes: &[u8], mm: f32) -> Result<Mesh3d, String> {
    let is_ascii = bytes.starts_with(b"solid") && {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_lowercase();
        head.contains("facet") || head.contains("endsolid")
    };
    let mut b = MeshBuilder::scaled(mm);
    if is_ascii {
        let text = String::from_utf8_lossy(bytes);
        let mut verts: Vec<[f32; 3]> = Vec::new();
        for line in text.lines() {
            let mut it = line.split_whitespace();
            match it.next() {
                Some("vertex") => {
                    let c: Vec<f32> = it.filter_map(|x| x.parse().ok()).collect();
                    if c.len() != 3 {
                        return Err(format!("invalid vertex line: {line}"));
                    }
                    verts.push([c[0], c[1], c[2]]);
                }
                Some("endloop") => {
                    // Facets are usually triangles; larger loops are fanned.
                    for i in 1..verts.len().saturating_sub(1) {
                        b.triangle(verts[0], verts[i], verts[i + 1])?;
                    }
                    verts.clear();
                }
                _ => {}
            }
        }
    } else {
        if bytes.len() < 84 {
            return Err("file too short for a binary STL".into());
        }
        let n = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
        if bytes.len() < 84 + n * 50 {
            return Err("binary STL is truncated".into());
        }
        let f = |o: usize| f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
        for t in 0..n {
            let o = 84 + t * 50 + 12; // skip the normal
            let v = |k: usize| [f(o + k * 12), f(o + k * 12 + 4), f(o + k * 12 + 8)];
            b.triangle(v(0), v(1), v(2))?;
        }
    }
    b.finish()
}

/// Reads a Wavefront OBJ file (vertices and faces; polygons are fanned).
pub fn parse_obj(text: &str) -> Result<Mesh3d, String> {
    parse_obj_in(text, 1.0)
}

/// Reads a Wavefront OBJ file whose coordinates are in a unit of `mm` millimetres.
pub fn parse_obj_in(text: &str, mm: f32) -> Result<Mesh3d, String> {
    let mut verts: Vec<[f32; 3]> = Vec::new();
    let mut b = MeshBuilder::scaled(mm);
    for line in text.lines() {
        let mut it = line.split_whitespace();
        match it.next() {
            Some("v") => {
                let c: Vec<f32> = it.take(3).filter_map(|x| x.parse().ok()).collect();
                if c.len() != 3 {
                    return Err(format!("invalid vertex line: {line}"));
                }
                verts.push([c[0], c[1], c[2]]);
            }
            Some("f") => {
                let idx: Result<Vec<usize>, String> = it
                    .map(|tok| {
                        let i: i64 = tok.split('/').next().unwrap_or("").parse().map_err(|_| format!("invalid face: {line}"))?;
                        let i = if i < 0 { verts.len() as i64 + i } else { i - 1 };
                        if i < 0 || i as usize >= verts.len() {
                            return Err(format!("face index out of range: {line}"));
                        }
                        Ok(i as usize)
                    })
                    .collect();
                let idx = idx?;
                for i in 1..idx.len().saturating_sub(1) {
                    b.triangle(verts[idx[0]], verts[idx[i]], verts[idx[i + 1]])?;
                }
            }
            _ => {}
        }
    }
    b.finish()
}

/// Reads a 3D model by file name extension (`.stl`, `.obj` or `.ifc`).
pub fn parse_mesh(name: &str, bytes: &[u8]) -> Result<Mesh3d, String> {
    let lower = name.to_lowercase();
    if lower.ends_with(".obj") {
        parse_obj(&String::from_utf8_lossy(bytes))
    } else if lower.ends_with(".stl") {
        parse_stl(bytes)
    } else if lower.ends_with(".ifc") {
        crate::ifc::parse_ifc(bytes)
    } else {
        Err("unsupported 3D format (use STL, OBJ or IFC)".into())
    }
}

// ---------------------------------------------------------------------- SVG

/// A text of an XML file with its entities read.
fn unescaped(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let known = rest.find(';').and_then(|end| {
            let name = &rest[1..end];
            let c = match name {
                "lt" => '<',
                "gt" => '>',
                "amp" => '&',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let code = name.strip_prefix('#')?;
                    char::from_u32(code.strip_prefix(['x', 'X']).map_or_else(|| code.parse().ok(), |hex| u32::from_str_radix(hex, 16).ok())?)?
                }
            };
            Some((c, end + 1))
        });
        let (c, len) = known.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[len..];
    }
    out + rest
}

/// Where the tag or comment at the start of `s` ends (its `>`); one in a quoted attribute is no end.
fn tag_end(s: &str) -> Option<usize> {
    // An apostrophe in a comment opens no attribute.
    if s.starts_with("<!--") {
        return s.find("-->").map(|i| i + 2);
    }
    let mut quote = None;
    for (i, b) in s.bytes().enumerate() {
        match (quote, b) {
            (Some(q), b) if q == b => quote = None,
            (None, b'"' | b'\'') => quote = Some(b),
            (None, b'>') => return Some(i),
            _ => {}
        }
    }
    None
}

/// What follows the end of the element `name` whose content starts `s`.
fn after_element<'a>(s: &'a str, name: &str) -> &'a str {
    let (mut rest, mut depth) = (s, 1);
    while let Some(lt) = rest.find('<') {
        let Some(gt) = tag_end(&rest[lt..]) else { return "" };
        let tag = &rest[lt + 1..lt + gt];
        rest = &rest[lt + gt + 1..];
        match tag.split_whitespace().next() {
            Some(end) if end.strip_prefix('/') == Some(name) => depth -= 1,
            Some(start) if start == name && !tag.ends_with('/') => depth += 1,
            _ => {}
        }
        if depth == 0 {
            return rest;
        }
    }
    ""
}

/// Attributes of an SVG element.
fn attributes(tag: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let chars: Vec<char> = tag.chars().collect();
    let mut i = 0;
    // Skip the element name
    while i < chars.len() && !chars[i].is_whitespace() {
        i += 1;
    }
    while i < chars.len() {
        while i < chars.len() && (chars[i].is_whitespace() || chars[i] == '/') {
            i += 1;
        }
        let start = i;
        while i < chars.len() && chars[i] != '=' && !chars[i].is_whitespace() {
            i += 1;
        }
        let name: String = chars[start..i].iter().collect();
        while i < chars.len() && (chars[i].is_whitespace() || chars[i] == '=') {
            i += 1;
        }
        if i < chars.len() && (chars[i] == '"' || chars[i] == '\'') {
            let q = chars[i];
            i += 1;
            let vs = i;
            while i < chars.len() && chars[i] != q {
                i += 1;
            }
            map.insert(name, unescaped(&chars[vs..i].iter().collect::<String>()));
            i += 1;
        } else if !name.is_empty() {
            map.insert(name, String::new());
        }
    }
    map
}

fn numbers<T: std::str::FromStr>(s: &str) -> Vec<T> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<T>| {
        if let Ok(v) = cur.parse() {
            out.push(v);
        }
        cur.clear();
    };
    for c in s.chars() {
        match c {
            '0'..='9' | '.' | 'e' | 'E' => {
                // A second '.' starts a new number ("1.5.5" = 1.5 .5)
                if c == '.' && cur.contains('.') && !cur.contains(['e', 'E']) {
                    flush(&mut cur, &mut out);
                }
                cur.push(c);
            }
            '-' | '+' if !(cur.ends_with('e') || cur.ends_with('E')) => {
                flush(&mut cur, &mut out);
                cur.push(c);
            }
            '-' | '+' => cur.push(c),
            _ => flush(&mut cur, &mut out),
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// Length in mm ("10mm", "1cm", "2in", "30" = user units).
fn length_mm(s: &str) -> Option<(f32, bool)> {
    let s = s.trim();
    let (num, unit) = s.split_at(s.find(|c: char| c.is_alphabetic() || c == '%').unwrap_or(s.len()));
    let v: f32 = num.trim().parse().ok()?;
    match unit.trim() {
        "mm" => Some((v, true)),
        "cm" => Some((v * 10.0, true)),
        "in" => Some((v * 25.4, true)),
        "pt" => Some((v * 25.4 / 72.0, true)),
        "px" | "" => Some((v, false)),
        _ => None,
    }
}

/// Lines a Bézier curve of a path is drawn with.
const CURVE_STEPS: usize = 8;

/// The numbers of an arc command; its flags may stand without a separator (`a1 1 0 01.5.5`).
fn arc_numbers(s: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut rest = s;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        if matches!(out.len() % 7, 3 | 4) && rest.starts_with(['0', '1']) {
            out.push(if rest.starts_with('1') { 1.0 } else { 0.0 });
            rest = &rest[1..];
            continue;
        }
        let (mut dot, mut exponent, mut before) = (false, false, ' ');
        let end = rest.find(|c: char| {
            let goes_on = match c {
                '0'..='9' => true,
                '.' => !std::mem::replace(&mut dot, true) && !exponent,
                'e' | 'E' => !std::mem::replace(&mut exponent, true),
                '-' | '+' => matches!(before, ' ' | 'e' | 'E'),
                _ => false,
            };
            before = c;
            !goes_on
        });
        let (number, after) = rest.split_at(end.unwrap_or(rest.len()));
        let Ok(v) = number.parse() else { return out };
        out.push(v);
        rest = after;
    }
}

/// The points of an arc of a path behind its start `from`, by its `rx ry turn large sweep` and its end.
fn arc_points(from: [f64; 2], arc: &[f64], end: [f64; 2], step: f64) -> Vec<[f64; 2]> {
    let (mut rx, mut ry) = (arc[0].abs(), arc[1].abs());
    if rx == 0.0 || ry == 0.0 || from == end {
        return vec![end];
    }
    let (sin, cos) = arc[2].to_radians().sin_cos();
    let (dx, dy) = ((from[0] - end[0]) / 2.0, (from[1] - end[1]) / 2.0);
    let (x, y) = (cos * dx + sin * dy, cos * dy - sin * dx);
    // Radii too small for the distance grow to it.
    let grown = ((x / rx).powi(2) + (y / ry).powi(2)).sqrt().max(1.0);
    rx *= grown;
    ry *= grown;
    let far = (rx * y).powi(2) + (ry * x).powi(2);
    let side = if (arc[3] != 0.0) == (arc[4] != 0.0) { -1.0 } else { 1.0 };
    let k = side * (((rx * ry).powi(2) - far) / far).max(0.0).sqrt();
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let centre = [cos * cx - sin * cy + (from[0] + end[0]) / 2.0, sin * cx + cos * cy + (from[1] + end[1]) / 2.0];
    let first = ((y - cy) / ry).atan2((x - cx) / rx);
    let mut sweep = ((-y - cy) / ry).atan2((-x - cx) / rx) - first;
    if arc[4] != 0.0 && sweep < 0.0 {
        sweep += std::f64::consts::TAU;
    } else if arc[4] == 0.0 && sweep > 0.0 {
        sweep -= std::f64::consts::TAU;
    }
    let steps = (sweep.abs() / step.to_radians()).ceil().max(1.0) as usize;
    let point = |i: usize| {
        let (s, c) = (first + sweep * i as f64 / steps as f64).sin_cos();
        [centre[0] + cos * rx * c - sin * ry * s, centre[1] + sin * rx * c + cos * ry * s]
    };
    (1..steps).map(point).chain([end]).collect()
}

/// Path data → polylines (Bézier curves as short lines, arcs as lines of at most `degrees`) with whether each is closed.
pub fn path_lines(d: &str, degrees: f64) -> Vec<(Vec<[f64; 2]>, bool)> {
    let mut out = Vec::new();
    let mut cur: Vec<[f64; 2]> = Vec::new();
    let (mut x, mut y) = (0.0f64, 0.0f64);
    // The last control point of the curve before, which a smooth curve mirrors.
    let mut control: Option<(char, [f64; 2])> = None;
    let mut start = [0.0f64, 0.0f64];
    // Split into commands with their numbers
    let mut cmds: Vec<(char, Vec<f64>)> = Vec::new();
    let mut buf = String::new();
    let mut cmd: Option<char> = None;
    let values = |k: char, s: &str| if k.eq_ignore_ascii_case(&'A') { arc_numbers(s) } else { numbers(s) };
    for c in d.chars() {
        if c.is_ascii_alphabetic() && c != 'e' && c != 'E' {
            if let Some(k) = cmd {
                cmds.push((k, values(k, &buf)));
            }
            cmd = Some(c);
            buf.clear();
        } else {
            buf.push(c);
        }
    }
    if let Some(k) = cmd {
        cmds.push((k, values(k, &buf)));
    }
    let finish = |cur: &mut Vec<[f64; 2]>, closed: bool, out: &mut Vec<(Vec<[f64; 2]>, bool)>| {
        if cur.len() >= 2 {
            out.push((std::mem::take(cur), closed));
        } else {
            cur.clear();
        }
    };
    for (k, n) in cmds {
        let rel = k.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        let upper = k.to_ascii_uppercase();
        if !matches!(upper, 'C' | 'S' | 'Q' | 'T') {
            control = None;
        }
        // number of values per segment
        let step = match k.to_ascii_uppercase() {
            'M' | 'L' | 'T' => 2,
            'H' | 'V' => 1,
            'S' | 'Q' => 4,
            'C' => 6,
            'A' => 7,
            _ => 0,
        };
        match k.to_ascii_uppercase() {
            'Z' => {
                x = start[0];
                y = start[1];
                finish(&mut cur, true, &mut out);
            }
            _ if step == 0 => {}
            _ => {
                for (seg, chunk) in n.chunks(step).enumerate() {
                    if chunk.len() < step {
                        break;
                    }
                    let (ox, oy) = if rel { (x, y) } else { (ox, oy) };
                    // Behind a closed ring the line goes on from its start.
                    if cur.is_empty() && upper != 'M' {
                        cur.push([x, y]);
                    }
                    if matches!(upper, 'C' | 'S' | 'Q' | 'T') {
                        let from = [x, y];
                        let point = |k: usize| [chunk[k] + ox, chunk[k + 1] + oy];
                        let mirrored = |kinds: [char; 2]| control.filter(|(kind, _)| kinds.contains(kind)).map_or(from, |(_, c)| [2.0 * x - c[0], 2.0 * y - c[1]]);
                        let between = |a: [f64; 2], b: [f64; 2]| [a[0] + (b[0] - a[0]) * 2.0 / 3.0, a[1] + (b[1] - a[1]) * 2.0 / 3.0];
                        // The curve as a cubic one: its two control points and its end.
                        let (c1, c2, end) = match upper {
                            'C' => (point(0), point(2), point(4)),
                            'S' => (mirrored(['C', 'S']), point(0), point(2)),
                            _ => {
                                let (q, end) = if upper == 'Q' { (point(0), point(2)) } else { (mirrored(['Q', 'T']), point(0)) };
                                control = Some((upper, q));
                                (between(from, q), between(end, q), end)
                            }
                        };
                        if matches!(upper, 'C' | 'S') {
                            control = Some((upper, c2));
                        }
                        for part in 1..CURVE_STEPS {
                            let t = part as f64 / CURVE_STEPS as f64;
                            let u = 1.0 - t;
                            let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                            cur.push([w0 * from[0] + w1 * c1[0] + w2 * c2[0] + w3 * end[0], w0 * from[1] + w1 * c1[1] + w2 * c2[1] + w3 * end[1]]);
                        }
                        [x, y] = end;
                        cur.push(end);
                        continue;
                    }
                    match upper {
                        'H' => x = chunk[0] + ox,
                        'V' => y = chunk[0] + oy,
                        'A' => {
                            let end = [chunk[5] + ox, chunk[6] + oy];
                            cur.extend(arc_points([x, y], chunk, end, degrees));
                            [x, y] = end;
                            continue;
                        }
                        _ => {
                            x = chunk[step - 2] + ox;
                            y = chunk[step - 1] + oy;
                        }
                    }
                    if k.eq_ignore_ascii_case(&'M') && seg == 0 {
                        finish(&mut cur, false, &mut out);
                        start = [x, y];
                    }
                    cur.push([x, y]);
                }
            }
        }
    }
    finish(&mut cur, false, &mut out);
    out
}

fn path_polylines(d: &str) -> Vec<(Vec<[f32; 2]>, bool)> {
    path_lines(d, 15.0).into_iter().map(|(points, closed)| (points.into_iter().map(|p| p.map(|v| v as f32)).collect(), closed)).collect()
}

/// For every line of a filled path the rings its fill leaves out (their indices), none for such a ring itself: it is
/// part of the outline around it. A fill closes every line. `even_odd`: the fill rule, otherwise a ring is left out when it runs the other way round.
fn ring_holes(lines: &[(Vec<[f32; 2]>, bool)], even_odd: bool) -> Vec<Option<Vec<usize>>> {
    let area = |pts: &[[f32; 2]]| pts.iter().zip(pts.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f32>();
    let areas: Vec<f32> = lines.iter().map(|(pts, _)| area(pts)).collect();
    let inside = |q: [f32; 2], pts: &[[f32; 2]]| {
        let crossed = pts.iter().zip(pts.iter().cycle().skip(1)).filter(|(a, b)| (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (q[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]));
        crossed.count() % 2 == 1
    };
    // Left, top, right, bottom: most rings of a traced picture are told apart by them.
    let boxes: Vec<[f32; 4]> = lines.iter().map(|(pts, _)| pts.iter().fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], |b, q| [b[0].min(q[0]), b[1].min(q[1]), b[2].max(q[0]), b[3].max(q[1])])).collect();
    let boxed = |i: usize, k: usize| boxes[k][0] <= boxes[i][0] && boxes[k][1] <= boxes[i][1] && boxes[k][2] >= boxes[i][2] && boxes[k][3] >= boxes[i][3];
    let around: Vec<Vec<usize>> = (0..lines.len())
        .map(|i| (0..lines.len()).filter(|&k| areas[i] != 0.0 && areas[k].abs() > areas[i].abs() && boxed(i, k) && lines[i].0.iter().all(|q| inside(*q, &lines[k].0))).collect())
        .collect();
    let is_hole = |i: usize| match even_odd {
        true => around[i].len() % 2 == 1,
        false => !around[i].is_empty() && around[i].iter().map(|&k| areas[k].signum()).sum::<f32>() + areas[i].signum() == 0.0,
    };
    let mut out: Vec<Option<Vec<usize>>> = (0..lines.len()).map(|i| (!is_hole(i)).then(Vec::new)).collect();
    for i in (0..lines.len()).filter(|&i| is_hole(i)) {
        let holder = around[i].iter().copied().filter(|&k| !is_hole(k)).min_by(|a, b| areas[*a].abs().total_cmp(&areas[*b].abs()));
        if let Some(held) = holder.and_then(|k| out[k].as_mut()) {
            held.push(i);
        }
    }
    out
}

/// An affine map of the plane as SVG writes it: x' = a·x + c·y + e, y' = b·x + d·y + f.
type Affine = [f32; 6];

/// The map `outer` after the map `inner`.
fn compose(outer: &Affine, inner: &Affine) -> Affine {
    let ([a, b, c, d, e, f], [a2, b2, c2, d2, e2, f2]) = (*outer, *inner);
    [a * a2 + c * b2, b * a2 + d * b2, a * c2 + c * d2, b * c2 + d * d2, a * e2 + c * f2 + e, b * e2 + d * f2 + f]
}

fn apply(m: &Affine, p: [f32; 2]) -> [f32; 2] {
    [m[0] * p[0] + m[2] * p[1] + m[4], m[1] * p[0] + m[3] * p[1] + m[5]]
}

/// The map of a `transform` attribute (`translate(10 5) rotate(90)`): the last
/// function is applied first.
fn transform(value: &str) -> Affine {
    let mut m = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    for function in value.split(')') {
        let Some((name, arguments)) = function.split_once('(') else { continue };
        let n = numbers::<f32>(arguments);
        let or = |k: usize, default: f32| n.get(k).copied().unwrap_or(default);
        let t = match (name.trim_matches(|c: char| c.is_whitespace() || c == ','), n.len()) {
            ("matrix", 6) => [n[0], n[1], n[2], n[3], n[4], n[5]],
            ("translate", 1 | 2) => [1.0, 0.0, 0.0, 1.0, n[0], or(1, 0.0)],
            ("scale", 1 | 2) => [n[0], 0.0, 0.0, or(1, n[0]), 0.0, 0.0],
            ("rotate", 1 | 3) => {
                let ((sin, cos), cx, cy) = (n[0].to_radians().sin_cos(), or(1, 0.0), or(2, 0.0));
                [cos, sin, -sin, cos, cx - cos * cx + sin * cy, cy - sin * cx - cos * cy]
            }
            ("skewX", 1) => [1.0, 0.0, n[0].to_radians().tan(), 1.0, 0.0, 0.0],
            ("skewY", 1) => [1.0, n[0].to_radians().tan(), 0.0, 1.0, 0.0, 0.0],
            _ => continue,
        };
        m = compose(&m, &t);
    }
    m
}

/// A paint of an element (`fill`, `stroke`): from its style, else its attribute.
fn paint(attributes: &HashMap<String, String>, name: &str) -> Option<String> {
    let style = attributes.get("style").map(String::as_str).unwrap_or_default();
    let styled = style.split(';').find_map(|entry| entry.split_once(':').filter(|(key, _)| key.trim() == name).map(|(_, value)| value));
    styled.or_else(|| attributes.get(name).map(String::as_str)).map(|value| value.trim().trim_end_matches("!important").trim_end().to_ascii_lowercase())
}

/// A rule of a `<style>` element for elements by their name, `#id` and `.class`; other selectors are not read.
struct StyleRule {
    name: String,
    id: Option<String>,
    classes: Vec<String>,
    style: String,
}

impl StyleRule {
    fn weight(&self) -> (bool, usize, bool) {
        (self.id.is_some(), self.classes.len(), !self.name.is_empty())
    }
}

fn without_comments(s: &str) -> String {
    let mut parts = s.split("/*");
    let first = parts.next().unwrap_or_default().to_string();
    parts.fold(first, |out, part| out + part.split_once("*/").map_or("", |(_, after)| after))
}

fn style_rules(text: &str) -> Vec<StyleRule> {
    let mut out = Vec::new();
    for part in text.split("<style").skip(1) {
        let Some(start) = tag_end(part) else { continue };
        let sheet = without_comments(part[start + 1..].split("</style").next().unwrap_or_default());
        for rule in sheet.replace("<![CDATA[", "").split('}') {
            let Some((selectors, style)) = rule.split_once('{') else { continue };
            for selector in selectors.split(',').map(str::trim).filter(|s| !s.is_empty() && !s.contains([' ', '>', ':', '[', '+', '~', '@', '\n'])) {
                let mut found = StyleRule { name: String::new(), id: None, classes: Vec::new(), style: style.to_string() };
                for piece in selector.split_inclusive(|_: char| true).fold(Vec::<String>::new(), |mut pieces, c| {
                    match pieces.last_mut() {
                        Some(last) if c != "." && c != "#" => last.push_str(c),
                        _ => pieces.push(c.to_string()),
                    }
                    pieces
                }) {
                    if let Some(class) = piece.strip_prefix('.') {
                        found.classes.push(class.to_string());
                    } else if let Some(id) = piece.strip_prefix('#') {
                        found.id = Some(id.to_string());
                    } else if piece != "*" {
                        found.name = piece;
                    }
                }
                out.push(found);
            }
        }
    }
    // Of rules of one weight the last one holds; a style takes its first entry of a name.
    out.reverse();
    out.sort_by_key(|rule| std::cmp::Reverse(rule.weight()));
    out
}

/// The attributes of an element with the rules for it behind its own style.
fn styled_attributes(tag: &str, rules: &[StyleRule]) -> HashMap<String, String> {
    let mut a = attributes(tag);
    let name = tag.split_whitespace().next().unwrap_or("").trim_end_matches('/');
    let has_class = |class: &String| a.get("class").is_some_and(|own| own.split_whitespace().any(|c| c == class));
    let fits = |rule: &&StyleRule| (rule.name.is_empty() || rule.name == name) && rule.id.as_ref().is_none_or(|id| a.get("id") == Some(id)) && rule.classes.iter().all(has_class);
    let more: String = rules.iter().filter(fits).map(|rule| format!(";{}", rule.style)).collect();
    if !more.is_empty() || a.get("style").is_some_and(|s| s.contains("/*")) {
        let own = without_comments(a.get("style").map(String::as_str).unwrap_or_default());
        a.insert("style".into(), own + &more);
    }
    a
}

/// A length in user units; `per_mm`: user units of a millimetre, `whole`: what 100 % are.
fn user_length(s: &str, per_mm: f32, em: f32, whole: f32) -> Option<f32> {
    let s = s.trim();
    if let Ok(v) = s.parse() {
        return Some(v);
    }
    let (number, unit) = s.split_at(s.trim_end_matches(|c: char| c.is_alphabetic() || c == '%').len());
    let v: f32 = number.trim().parse().ok()?;
    Some(match unit {
        "px" => v,
        "em" | "rem" => v * em,
        "ex" => v * em / 2.0,
        "%" => v * whole / 100.0,
        "pc" => v * per_mm * 25.4 / 6.0,
        _ => length_mm(s)?.0 * per_mm,
    })
}

/// The look an element has by its own attributes and the group around it ([`INHERITED`]), its font size in user units.
fn inherited(around: &Look, a: &HashMap<String, String>, per_mm: f32) -> Look {
    let mut look = around.clone();
    for (own, name) in look.iter_mut().zip(INHERITED) {
        let Some(value) = paint(a, name).filter(|v| v != "inherit") else { continue };
        if name == "font-size" {
            let em = own.as_ref().and_then(|v| v.parse().ok()).unwrap_or(EM);
            if let Some(size) = user_length(&value, per_mm, em, em) {
                *own = Some(size.to_string());
            }
        } else {
            *own = Some(value);
        }
    }
    look
}

/// A user unit of an SVG drawing without a scale of its own (1 px) in mm.
const PX: f32 = 25.4 / 96.0;

/// The size of a drawing in mm by the SVG specification, and the mm of its user unit along x and y.
fn true_size(root: &HashMap<String, String>, view: &[f32]) -> ([f32; 2], [f32; 2]) {
    // A share of the window it is shown in is no size.
    let given = |k: &str| {
        let v = root.get(k).filter(|v| !v.contains('%'))?;
        let mm = match length_mm(v) {
            Some((mm, true)) => mm,
            _ => user_length(v, 1.0 / PX, EM, 0.0)? * PX,
        };
        Some(mm).filter(|mm| mm.is_finite() && *mm > 0.0)
    };
    let (w, h) = (given("width"), given("height"));
    let &[_, _, vw, vh] = view else { return ([w.unwrap_or(0.0), h.unwrap_or(0.0)], [PX; 2]) };
    if vw <= 0.0 || vh <= 0.0 {
        return ([w.unwrap_or(0.0), h.unwrap_or(0.0)], [PX; 2]);
    }
    let (w, h) = match (w, h) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, w * vh / vw),
        (None, Some(h)) => (h * vw / vh, h),
        (None, None) => (vw * PX, vh * PX),
    };
    let map = view_map(root, w, h);
    ([w, h], [map[0], map[3]])
}

/// Where an `<svg>` or a `<symbol>` of the size `w` × `h` draws its `viewBox`: in the middle, as large as it fits.
fn view_map(a: &HashMap<String, String>, w: f32, h: f32) -> Affine {
    let [vx, vy, vw, vh] = numbers::<f32>(a.get("viewBox").map(String::as_str).unwrap_or_default())[..] else { return [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] };
    if vw <= 0.0 || vh <= 0.0 {
        return [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    }
    let (mut kx, mut ky) = (w / vw, h / vh);
    let ratio = a.get("preserveAspectRatio").map_or("", |v| v.trim());
    if !ratio.starts_with("none") {
        kx = if ratio.ends_with("slice") { kx.max(ky) } else { kx.min(ky) };
        ky = kx;
    }
    [kx, 0.0, 0.0, ky, (w - vw * kx) / 2.0 - vx * kx, (h - vh * ky) / 2.0 - vy * ky]
}

/// Where the elements with an `id` start.
fn elements_by_id(text: &str) -> HashMap<String, usize> {
    let (mut out, mut at) = (HashMap::new(), 0);
    while let Some(lt) = text[at..].find('<').map(|i| at + i) {
        let Some(gt) = tag_end(&text[lt..]) else { break };
        if let Some(id) = attributes(&text[lt + 1..lt + gt]).remove("id") {
            out.entry(id).or_insert(lt);
        }
        at = lt + gt + 1;
    }
    out
}

/// Elements whose content is not drawn where it stands.
const NOT_DRAWN: [&str; 7] = ["style", "defs", "clipPath", "mask", "pattern", "marker", "symbol"];

/// What the groups around an element give it when it has none of its own.
const INHERITED: [&str; 9] = ["fill", "stroke", "stroke-width", "stroke-dasharray", "font-size", "text-anchor", "color", "visibility", "fill-rule"];
/// The values of [`INHERITED`].
type Look = [Option<String>; 9];
/// The font size where a drawing gives none, for lengths that are measured by it.
const EM: f32 = 16.0;
/// How deep copies (`<use>`) hold copies, and how much of a drawing they repeat in all, in bytes.
const MAX_COPY_DEPTH: usize = 16;
const MAX_COPIED: usize = 20 << 20;

/// The attributes OpenECraft writes the data of a symbol in that SVG has no element for: a graphic, a connection point.
pub const SVG_GRAPHIC: &str = "data-oec-graphic";
pub const SVG_PIN: &str = "data-oec-pin";
/// The attribute of a group that names the layer of OpenECraft it is.
pub const SVG_LAYER: &str = "data-oec-layer";

/// What an element of an SVG drawing shows, in mm.
#[derive(Clone, Debug, PartialEq)]
pub enum SvgShape {
    Prim(Prim2d),
    /// A picture (`href` as written) with its corners, the top left one first, clockwise.
    Image { corners: [[f32; 2]; 4], href: String },
    /// A group with [`SVG_GRAPHIC`] or [`SVG_PIN`], moved by `at`; `inner`: its content as written.
    Data { at: [f32; 2], inner: String },
}

/// An element of an SVG drawing with its look.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgElement {
    pub shape: SvgShape,
    /// The paints in lower case, as written (`#eee`, `black`, `none`); none: not given.
    pub fill: Option<String>,
    pub stroke: Option<String>,
    /// Line width in mm; none: not given.
    pub width: Option<f32>,
    /// Strokes and gaps in mm.
    pub dash: Vec<f32>,
    /// `text-anchor` of a text, its angle in degrees (clockwise) and the width of its letters by their height.
    pub anchor: Option<String>,
    pub angle: f32,
    pub stretch: f32,
    /// The rings inside a filled outline that its fill leaves out.
    pub holes: Vec<Vec<[f32; 2]>>,
    /// The layer ([`SVG_LAYER`]) it lies in.
    pub layer: Option<String>,
    /// Its attributes `data-…`.
    pub data: HashMap<String, String>,
}

impl SvgElement {
    /// Its measures are numbers a project file can hold ([`Prim2d::measured`]).
    fn measured(&self) -> bool {
        let shape = match &self.shape {
            SvgShape::Prim(prim) => prim.measured(),
            SvgShape::Image { corners, .. } => corners.iter().all(at_ok),
            SvgShape::Data { at, .. } => at_ok(at),
        };
        shape && self.width.is_none_or(ok) && self.dash.iter().all(|v| ok(*v)) && ok(self.angle) && ok(self.stretch) && self.holes.iter().flatten().all(at_ok)
    }

    /// Has a fill that is not the paper.
    pub fn filled(&self) -> bool {
        self.fill.as_deref().is_some_and(|f| !matches!(f, "none" | "transparent" | "white" | "#fff" | "#ffffff"))
    }

    /// Something of it is seen on paper.
    pub fn visible(&self) -> bool {
        !matches!(self.shape, SvgShape::Prim(_)) || self.stroke.as_deref() != Some("none") || self.filled()
    }
}

/// An SVG drawing ([`read_svg`]).
pub struct Svg {
    /// The attributes of the `<svg>` element.
    pub root: HashMap<String, String>,
    /// The top left corner of the view and its size, in mm.
    pub origin: [f32; 2],
    pub page: [f32; 2],
    pub elements: Vec<SvgElement>,
    /// How many elements were left out for a measure no project file can hold.
    pub unmeasured: usize,
}

/// Reads the drawing elements of an SVG file (`line`, `rect`, `circle`, `ellipse`, `polyline`, `polygon`, `path`, `text`,
/// `image`) and their copies (`use`), placed by their transforms and those of the groups around them, in the coordinates
/// of the drawing, with the rules of its `<style>`. What is hidden is left out, except on a layer of OpenECraft. Bézier
/// curves and arcs become short lines. Lengths are millimetres by `width` / `height` and the `viewBox`,
/// otherwise one user unit is one millimetre.
pub fn read_svg(text: &str) -> Result<Svg, String> {
    read(text, false)
}

/// [`read_svg`] in the true size of the drawing by the SVG specification: without a unit its lengths are pixels, 96 per inch.
pub fn read_svg_true_size(text: &str) -> Result<Svg, String> {
    read(text, true)
}

fn read(text: &str, true_sized: bool) -> Result<Svg, String> {
    let svg_start = text.find("<svg").ok_or("not an SVG file")?;
    let svg_end = tag_end(&text[svg_start..]).ok_or("broken <svg> element")? + svg_start;
    let root = attributes(&text[svg_start + 1..svg_end]);
    let view: Vec<f32> = root.get("viewBox").map(|v| numbers(v)).unwrap_or_default();
    let w = root.get("width").and_then(|v| length_mm(v));
    let h = root.get("height").and_then(|v| length_mm(v));
    let (vx, vy, mut vw, mut vh) = if view.len() == 4 {
        (view[0], view[1], view[2], view[3])
    } else {
        (0.0, 0.0, w.map(|x| x.0).unwrap_or(0.0), h.map(|x| x.0).unwrap_or(0.0))
    };
    // Physical size if width/height carry units, else user units = mm
    let (mut mw, mut mh) = match (w, h) {
        (Some((w, true)), Some((h, true))) => (w, h),
        _ => (vw, vh),
    };
    let (mut sx, mut sy) = if vw > 0.0 && vh > 0.0 { (mw / vw, mh / vh) } else { (1.0, 1.0) };
    // A drawing without a view box that has its size in millimetres is drawn in them.
    let mut per_mm = if view.len() != 4 && w.is_some_and(|w| w.1) { 1.0 } else { 96.0 / 25.4 };
    if true_sized {
        ([mw, mh], [sx, sy]) = true_size(&root, &view);
        per_mm = 1.0 / PX;
        if view.len() != 4 {
            (vw, vh) = (mw / PX, mh / PX);
        }
    }
    let rules = style_rules(text);
    let mut ids: Option<HashMap<String, usize>> = None;
    /// What the groups around an element give it: the map to millimetres, the look ([`INHERITED`]) and the layer.
    struct Group {
        map: Affine,
        look: Look,
        layer: Option<String>,
    }
    let mut groups = vec![Group { map: [sx, 0.0, 0.0, sy, 0.0, 0.0], look: inherited(&Look::default(), &styled_attributes(&text[svg_start + 1..svg_end], &rules), per_mm), layer: None }];

    let mut elements = Vec::new();
    let mut rest = &text[svg_end + 1..];
    // What follows the copies that are being read, how many groups were open there and where their originals are.
    let mut copies: Vec<(&str, usize, usize)> = Vec::new();
    let mut copied = 0;
    loop {
        let Some(lt) = rest.find('<') else {
            let Some((after, open, _)) = copies.pop() else { break };
            rest = after;
            groups.truncate(open);
            continue;
        };
        if rest[lt..].starts_with("<!--") {
            rest = rest[lt..].find("-->").map_or("", |end| &rest[lt + end + 3..]);
            continue;
        }
        let gt = tag_end(&rest[lt..]).ok_or("unterminated element")? + lt;
        let (tag, after) = (&rest[lt + 1..gt], &rest[gt + 1..]);
        rest = after;
        let name = tag.split_whitespace().next().unwrap_or("").trim_end_matches('/');
        if matches!(name, "/g" | "/a" | "/svg") {
            if groups.len() > 1 {
                groups.pop();
            }
            continue;
        }
        if NOT_DRAWN.contains(&name) && !tag.ends_with('/') {
            rest = after.find(&format!("</{name}")).map_or("", |end| &after[end..]);
            continue;
        }
        let Some(group) = groups.last() else { break };
        let a = styled_attributes(tag, &rules);
        let on_layer = group.layer.is_some() || a.contains_key(SVG_LAYER);
        if !on_layer && paint(&a, "display").is_some_and(|v| v == "none") {
            if !tag.ends_with('/') {
                rest = after_element(after, name);
            }
            continue;
        }
        let m = a.get("transform").map_or(group.map, |t| compose(&group.map, &transform(t)));
        let look = inherited(&group.look, &a, per_mm);
        let em = look[4].as_ref().and_then(|v| v.parse().ok()).unwrap_or(EM);
        let length = |a: &HashMap<String, String>, k: &str| {
            let whole = match k {
                "x" | "x1" | "x2" | "cx" | "rx" | "dx" | "width" => vw,
                "y" | "y1" | "y2" | "cy" | "ry" | "dy" | "height" => vh,
                _ => vw.hypot(vh) / std::f32::consts::SQRT_2,
            };
            // Of a list (the places of the letters of a text) the first.
            a.get(k).and_then(|v| user_length(v, per_mm, em, whole).or_else(|| numbers(v).first().copied()))
        };
        let num = |a: &HashMap<String, String>, k: &str| length(a, k).unwrap_or(0.0);
        let scale = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
        let element_of = |shape: SvgShape, look: &Look| {
            let [fill, stroke, width, dash, _, anchor, color, ..] = look.clone();
            let color = color.unwrap_or_else(|| "black".into());
            let [fill, stroke] = [fill, stroke].map(|paint| paint.map(|v| if v == "currentcolor" { color.clone() } else { v }));
            SvgElement {
                shape,
                fill,
                stroke,
                width: width.and_then(|v| user_length(&v, per_mm, em, vw.hypot(vh) / std::f32::consts::SQRT_2)).map(|v| v * scale),
                dash: dash.map(|v| numbers(&v).iter().map(|v| v * scale).collect()).unwrap_or_default(),
                anchor,
                angle: 0.0,
                stretch: 1.0,
                holes: Vec::new(),
                layer: group.layer.clone(),
                data: a.iter().filter(|(k, _)| k.starts_with("data-")).map(|(k, v)| (k.clone(), v.clone())).collect(),
            }
        };
        let element = |shape: SvgShape| element_of(shape, &look);
        if matches!(name, "a" | "svg") {
            if !tag.ends_with('/') {
                let inner = if name == "svg" { compose(&[1.0, 0.0, 0.0, 1.0, num(&a, "x"), num(&a, "y")], &view_map(&a, length(&a, "width").unwrap_or(vw), length(&a, "height").unwrap_or(vh))) } else { [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] };
                groups.push(Group { map: compose(&m, &inner), look, layer: group.layer.clone() });
            }
            continue;
        }
        if name == "use" {
            let id = a.get("href").or_else(|| a.get("xlink:href")).and_then(|v| v.trim().strip_prefix('#'));
            // Looking for the end of an original costs time too.
            if copied > MAX_COPIED {
                continue;
            }
            let Some(&start) = id.and_then(|id| ids.get_or_insert_with(|| elements_by_id(text)).get(id)) else { continue };
            let Some(end) = tag_end(&text[start..]) else { continue };
            let (tag, content) = (&text[start + 1..start + end], &text[start + end + 1..]);
            let kind = tag.split_whitespace().next().unwrap_or("").trim_end_matches('/');
            let content_end = if tag.ends_with('/') { content } else { after_element(content, kind) };
            let mut source = &text[start..text.len() - content_end.len()];
            copied += source.len();
            if copies.len() >= MAX_COPY_DEPTH || copied > MAX_COPIED || copies.iter().any(|(_, _, original)| *original == start) {
                continue;
            }
            let mut map = compose(&m, &[1.0, 0.0, 0.0, 1.0, num(&a, "x"), num(&a, "y")]);
            let mut look = look;
            if kind == "symbol" {
                let symbol = styled_attributes(tag, &rules);
                let size = |k: &str, whole: f32| length(&a, k).or_else(|| length(&symbol, k)).unwrap_or(whole);
                map = compose(&map, &view_map(&symbol, size("width", vw), size("height", vh)));
                look = inherited(&look, &symbol, per_mm);
                source = source.get(end + 1..).unwrap_or_default();
                source = &source[..source.rfind("</").unwrap_or(0)];
            }
            copies.push((rest, groups.len(), start));
            groups.push(Group { map, look, layer: group.layer.clone() });
            rest = source;
            continue;
        }
        if name == "g" {
            // One turned or stretched in another program is read as it is drawn.
            let moved_only = m[..4].iter().zip([sx, 0.0, 0.0, sy]).all(|(v, own)| (v - own).abs() < 1e-5);
            if a.contains_key(SVG_PIN) || (a.contains_key(SVG_GRAPHIC) && moved_only) {
                if !tag.ends_with('/') {
                    rest = after_element(after, "g");
                }
                let inner = after[..after.len() - rest.len()].to_string();
                elements.push(element(SvgShape::Data { at: [m[4], m[5]], inner }));
            } else if !tag.ends_with('/') {
                let layer = a.get(SVG_LAYER).cloned().or_else(|| group.layer.clone());
                groups.push(Group { map: m, look, layer });
            }
            continue;
        }
        let at = |x: f32, y: f32| apply(&m, [x, y]);
        // Lengths along the axes of the element; equal ones at a right angle keep circles round.
        let (scale_x, scale_y) = (m[0].hypot(m[1]), m[2].hypot(m[3]));
        let straight = m[1] == 0.0 && m[2] == 0.0;
        let round = (scale_x - scale_y).abs() <= 1e-4 * scale_x.max(scale_y) && (m[0] * m[2] + m[1] * m[3]).abs() <= 1e-4 * scale_x * scale_y;
        let ellipse = |cx: f32, cy: f32, rx: f32, ry: f32| -> Vec<[f32; 2]> {
            (0..24)
                .map(|i| {
                    let t = i as f32 / 24.0 * std::f32::consts::TAU;
                    at(cx + rx * t.cos(), cy + ry * t.sin())
                })
                .collect()
        };
        let fill = true;
        let before = elements.len();
        let mut push = |prim: Prim2d| elements.push(element(SvgShape::Prim(prim)));
        match name {
            "line" => push(Prim2d::Line { a: at(num(&a, "x1"), num(&a, "y1")), b: at(num(&a, "x2"), num(&a, "y2")) }),
            "rect" => {
                let (x, y, w, h) = (num(&a, "x"), num(&a, "y"), num(&a, "width"), num(&a, "height"));
                // A radius that is not given is the other one.
                let radius = |k: &str| length(&a, k).filter(|r| *r >= 0.0);
                let rx = radius("rx").or(radius("ry")).unwrap_or(0.0).min(w / 2.0);
                let ry = radius("ry").or(radius("rx")).unwrap_or(0.0).min(h / 2.0);
                if w <= 0.0 || h <= 0.0 {
                    // Not drawn.
                } else if rx > 0.0 && ry > 0.0 {
                    let corners = [(x + w - rx, y + ry, -90.0f32), (x + w - rx, y + h - ry, 0.0), (x + rx, y + h - ry, 90.0), (x + rx, y + ry, 180.0)];
                    let pts = corners.iter().flat_map(|&(cx, cy, from)| (0..=6).map(move |i| (cx, cy, (from + i as f32 * 15.0).to_radians())));
                    push(Prim2d::Polyline { pts: pts.map(|(cx, cy, t)| at(cx + rx * t.cos(), cy + ry * t.sin())).collect(), closed: true, fill });
                } else if straight {
                    push(Prim2d::Rect { min: at(x, y), max: at(x + w, y + h), fill });
                } else {
                    push(Prim2d::Polyline { pts: vec![at(x, y), at(x + w, y), at(x + w, y + h), at(x, y + h)], closed: true, fill });
                }
            }
            "circle" if num(&a, "r") <= 0.0 => {}
            "circle" if round => push(Prim2d::Circle { c: at(num(&a, "cx"), num(&a, "cy")), r: num(&a, "r") * scale_x, fill }),
            "circle" => push(Prim2d::Polyline { pts: ellipse(num(&a, "cx"), num(&a, "cy"), num(&a, "r"), num(&a, "r")), closed: true, fill }),
            "ellipse" => {
                let radius = |k: &str| length(&a, k).filter(|r| *r >= 0.0);
                let (rx, ry) = (radius("rx").or(radius("ry")).unwrap_or(0.0), radius("ry").or(radius("rx")).unwrap_or(0.0));
                if rx > 0.0 && ry > 0.0 {
                    push(Prim2d::Polyline { pts: ellipse(num(&a, "cx"), num(&a, "cy"), rx, ry), closed: true, fill });
                }
            }
            "polyline" | "polygon" => {
                let n = numbers::<f32>(a.get("points").map(String::as_str).unwrap_or(""));
                let pts: Vec<[f32; 2]> = n.as_chunks::<2>().0.iter().map(|c| at(c[0], c[1])).collect();
                if pts.len() >= 2 {
                    push(Prim2d::Polyline { pts, closed: name == "polygon", fill: name == "polygon" });
                }
            }
            "path" => {
                let lines = path_polylines(a.get("d").map(String::as_str).unwrap_or("")).into_iter();
                let lines: Vec<_> = lines.map(|(pts, closed)| (pts.into_iter().map(|p| at(p[0], p[1])).collect::<Vec<_>>(), closed)).collect();
                let filled = look[0].as_deref() != Some("none");
                let even_odd = look[8].as_deref() == Some("evenodd");
                let holes = if filled { ring_holes(&lines, even_odd) } else { vec![Some(Vec::new()); lines.len()] };
                for ((pts, closed), held) in lines.iter().zip(holes) {
                    let Some(held) = held else { continue };
                    let mut e = element(SvgShape::Prim(Prim2d::Polyline { pts: pts.clone(), closed: *closed, fill: *closed }));
                    e.holes = held.into_iter().map(|i| lines[i].0.clone()).collect();
                    elements.push(e);
                }
            }
            "text" if !tag.ends_with('/') => {
                let mut inner = &after[..after.find("</text>").unwrap_or(0)];
                // The text, and a further one from every part (`tspan`) that has a place of its own.
                let mut runs = vec![([num(&a, "x") + num(&a, "dx"), num(&a, "y") + num(&a, "dy")], String::new(), look.clone())];
                let mut looks = vec![look.clone()];
                loop {
                    let lt = inner.find('<').unwrap_or(inner.len());
                    let (place, content, shown) = runs.last_mut().expect("the text itself");
                    content.push_str(&inner[..lt]);
                    let Some(gt) = tag_end(&inner[lt..]) else { break };
                    let part = &inner[lt + 1..lt + gt];
                    inner = &inner[lt + gt + 1..];
                    match part.split_whitespace().next() {
                        Some("/tspan") if looks.len() > 1 => {
                            looks.pop();
                        }
                        Some("tspan") if !part.ends_with('/') => {
                            let b = styled_attributes(part, &rules);
                            let own = inherited(&looks[looks.len() - 1], &b, per_mm);
                            looks.push(own.clone());
                            let next = [length(&b, "x").unwrap_or(place[0]) + num(&b, "dx"), length(&b, "y").unwrap_or(place[1]) + num(&b, "dy")];
                            if content.trim().is_empty() {
                                (*place, *shown) = (next, own);
                            } else if b.contains_key("x") || b.contains_key("y") {
                                runs.push((next, String::new(), own));
                            }
                        }
                        _ => {}
                    }
                }
                let keep = a.get("xml:space").is_some_and(|v| v == "preserve");
                let single = runs.len() == 1;
                for ([x, y], content, look) in runs {
                    let content = unescaped(&content);
                    let content = if keep { content } else { content.split_whitespace().collect::<Vec<_>>().join(" ") };
                    if content.is_empty() || (!single && content.trim().is_empty()) {
                        continue;
                    }
                    let size = look[4].as_ref().and_then(|v| v.parse().ok()).unwrap_or(3.0) * scale_y;
                    let mut text = element_of(SvgShape::Prim(Prim2d::Text { pos: at(x, y), text: content, size }), &look);
                    text.angle = m[1].atan2(m[0]).to_degrees();
                    text.stretch = if scale_y > 0.0 { scale_x / scale_y } else { 1.0 };
                    elements.push(text);
                }
            }
            "image" => {
                let (x, y, w, h) = (num(&a, "x"), num(&a, "y"), num(&a, "width"), num(&a, "height"));
                let href = a.get("href").or_else(|| a.get("xlink:href")).cloned().unwrap_or_default();
                elements.push(element(SvgShape::Image { corners: [at(x, y), at(x + w, y), at(x + w, y + h), at(x, y + h)], href }));
            }
            _ => {}
        }
        if !on_layer && look[7].as_deref().is_some_and(|v| v != "visible") {
            elements.truncate(before);
        }
    }
    let read = elements.len();
    elements.retain(SvgElement::measured);
    Ok(Svg { root, origin: [vx * sx, vy * sy], page: [mw, mh], unmeasured: read - elements.len(), elements })
}

/// The lines, shapes and texts of an SVG file ([`read_svg`]). The view is the extent of the drawing, not the page it lies
/// on (a drawing exported from a CAD program lies somewhere on a sheet). Elements that are not visible are left out:
/// without a stroke and without a fill, or with a white one.
pub fn parse_svg(text: &str) -> Result<Model2d, String> {
    let svg = read_svg(text)?;
    let mut prims = Vec::new();
    for element in svg.elements.iter().filter(|e| e.visible()) {
        let SvgShape::Prim(prim) = &element.shape else { continue };
        let mut prim = prim.clone();
        if let Prim2d::Rect { fill, .. } | Prim2d::Circle { fill, .. } | Prim2d::Polyline { fill, .. } = &mut prim {
            *fill &= element.filled();
        }
        prims.push(prim);
        prims.extend(element.holes.iter().map(|pts| Prim2d::Polyline { pts: pts.clone(), closed: true, fill: element.filled() }));
    }
    if prims.is_empty() {
        return Err("no drawing elements found".into());
    }
    let (min, max) = bounds_2d(&prims);
    let (width, height) = (max[0] - min[0], max[1] - min[1]);
    // A drawing without an extent (a single straight line) keeps its page.
    let sized = width > 0.0 && height > 0.0;
    let by = if sized { min } else { svg.origin };
    if by != [0.0, 0.0] {
        prims.iter_mut().for_each(|prim| prim.map_points(|p| [p[0] - by[0], p[1] - by[1]]));
    }
    if sized {
        return Ok(Model2d { width, height, prims });
    }
    let [mw, mh] = svg.page;
    let (width, height) = if mw > 0.0 && mh > 0.0 { (mw, mh) } else { ((max[0] - by[0]).max(0.0), (max[1] - by[1]).max(0.0)) };
    Ok(Model2d { width, height, prims })
}

/// The corners of the box around 2D primitives (a text by its position).
fn bounds_2d(prims: &[Prim2d]) -> ([f32; 2], [f32; 2]) {
    let (mut min, mut max) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
    let mut ext = |p: [f32; 2]| {
        for k in 0..2 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    };
    for p in prims {
        match p {
            Prim2d::Line { a, b } | Prim2d::Rect { min: a, max: b, .. } => {
                ext(*a);
                ext(*b);
            }
            Prim2d::Circle { c, r, .. } => {
                ext([c[0] - r, c[1] - r]);
                ext([c[0] + r, c[1] + r]);
            }
            Prim2d::Polyline { pts, .. } => pts.iter().for_each(|p| ext(*p)),
            Prim2d::Text { pos, .. } => ext(*pos),
        }
    }
    (min, max)
}

#[cfg(test)]
mod tests;
