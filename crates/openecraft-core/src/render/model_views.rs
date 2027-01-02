//! The views of a 3D model view page as groups, one of each enclosure: their placement,
//! gaps, scale, titles, visible devices and tag legend.

use super::*;
use crate::model::{Gap, MountingDefaults, ViewDir, ViewPlace};
use crate::modelview::{project, shown_items, Shown};
use std::cell::RefCell;
use std::sync::Arc;

/// Room around an automatic model view layout for titles and dimensions (mm on the page).
const LEFT: f32 = 25.0;
const RIGHT: f32 = 25.0;
const TOP: f32 = 14.0;
const BOTTOM: f32 = 22.0;
const GAP: f32 = 10.0;
const DIM_ROOM: f32 = 16.0;
const CAPTION: f32 = 8.0;

/// A 3D point projected onto the view plane (mm, y down).
pub(super) fn flat(dir: ViewDir, q: [f32; 3]) -> P {
    let v = project(dir, q);
    p(v[0], -v[1])
}

/// Bounding box of a sequence of 2D points.
pub(super) fn bounds_of(pts: impl Iterator<Item = P>) -> R {
    let mut b = R::nothing();
    for q in pts {
        b.extend(q);
    }
    b
}

/// The enclosure view `v` of a model view page of `kind` shows; none if it is gone.
pub fn view_enclosure<'a>(prj: &'a Project, kind: PageKind, v: &ViewPlace) -> Option<&'a Enclosure> {
    let id = v.enclosure.or(kind.enclosure())?;
    prj.layout.enclosures.iter().find(|e| e.id == id)
}

/// The solids shown by one model view, already filtered, cut and exploded.
pub fn view_parts(prj: &Project, e: &Enclosure, v: &ViewPlace) -> Vec<Shown> {
    let all = crate::export3d::lineup_item_solids(prj, e, v.lineup);
    shown_items(&all, v.section.as_ref(), v.explode, v.explode_axis, v.doors, v.dir == ViewDir::DoorInside, v.hide_devices, v.hide_profiles)
}

/// The bounding box of all projected triangles in `parts` (in raw projected mm, y down).
pub fn view_full_bounds(parts: &[Shown], dir: ViewDir) -> R {
    bounds_of(parts.iter().flat_map(|s| s.triangles.iter().flatten()).map(|q| flat(dir, *q)))
}

/// The part of a view shown, in view-local mm from `(0, 0)` (top-left of `full`).
pub fn view_part(full: R, v: &ViewPlace) -> R {
    if !full.is_valid() {
        return R::from_points(p(0.0, 0.0), p(0.0, 0.0));
    }
    let (w, h) = (full.width(), full.height());
    let Some([x, y, rw, rh]) = v.region else {
        return R::from_points(p(0.0, 0.0), p(w, h));
    };
    let from = p(x.clamp(0.0, (w - 1.0).max(0.0)), y.clamp(0.0, (h - 1.0).max(0.0)));
    R::from_points(from, p((from.x + rw.max(1.0)).min(w), (from.y + rh.max(1.0)).min(h)))
}

/// Cached 3D->2D projected geometry for one model view, independent of page placement, scale,
/// crop region, titles, dimensions and tag styling.
pub(super) struct CachedView {
    pub full: R,
    /// Pre-projected, lit, painter-sorted 2D faces in view-local mm (`flat - full.min`) with a
    /// feature-edge mask: bits `0..3` mark sharp 3D edges (`0-1`, `1-2`, `2-0`), bit `3` marks
    /// an enclosure component (stronger line weight than a box item).
    pub faces: Vec<([P; 3], [u8; 3], u8)>,
    /// Pre-projected enclosure front-frame outlines in view-local mm for open front views.
    pub outlines: Vec<[P; 2]>,
    /// Pre-projected section cut segments in view-local mm (`flat - full.min`).
    pub cuts: Vec<[P; 2]>,
    /// Per-solid 2D view-local bounding boxes for dimension snapping.
    pub snap_rects: Arc<Vec<R>>,
    /// Pre-occluded visible devices and accessories in reading order:
    /// `(enclosure_id, item_id, kind, view_local_rect)`.
    pub visible: Vec<(u64, u64, ItemKind, R)>,
}

#[derive(Clone, PartialEq, Eq)]
struct ViewCacheKey {
    enclosure: u64,
    lineup: bool,
    dir: u8,
    doors: bool,
    hide_devices: bool,
    hide_profiles: bool,
    section: Option<(u8, u32, bool)>,
    explode: u32,
    explode_axis: u8,
}

const VIEW_CACHE_MAX: usize = 64;

/// What the solids of the enclosures are made of: the cached views hold as long as none of it changes.
struct ModelSource {
    /// The pages with symbols: they order the terminals of the strips.
    pages: Vec<Arc<Page>>,
    enclosures: crate::model::EnclosureList,
    manufacturing: crate::model::manufacturing::Manufacturing,
    parts: Vec<crate::parts::Part>,
    devices: crate::model::ByDevice<crate::model::DeviceData>,
    strips: crate::model::ByDevice<crate::model::StripData>,
    symbols: crate::model::symlib::SymbolList,
    drives: Vec<String>,
}

impl ModelSource {
    fn of(prj: &Project) -> ModelSource {
        ModelSource {
            pages: drawn_pages(prj).cloned().collect(),
            enclosures: prj.layout.enclosures.clone(),
            manufacturing: prj.layout.manufacturing.clone(),
            parts: prj.parts.clone(),
            devices: prj.devices.clone(),
            strips: prj.strips.clone(),
            symbols: prj.symbols.clone(),
            drives: drive_values(prj),
        }
    }

    /// Whether the solids of `prj` are still these; rows that are shared are told by their address.
    fn holds(&self, prj: &Project) -> bool {
        let mut pages = self.pages.iter();
        self.enclosures == prj.layout.enclosures
            && self.manufacturing == prj.layout.manufacturing
            && self.devices == prj.devices
            && self.strips == prj.strips
            && self.symbols == prj.symbols
            && self.parts == prj.parts
            && self.drives == drive_values(prj)
            && drawn_pages(prj).all(|pg| pages.next().is_some_and(|was| Arc::ptr_eq(was, pg) || was.id == pg.id && was.symbols == pg.symbols))
            && pages.next().is_none()
    }
}

fn drawn_pages(prj: &Project) -> impl Iterator<Item = &Arc<Page>> {
    prj.pages.as_arcs().iter().filter(|pg| !pg.symbols.is_empty())
}

/// What the machines on the floors say of their drives.
fn drive_values(prj: &Project) -> Vec<String> {
    let machines = prj.layout.enclosures.iter().flat_map(|e| &e.items).filter(|i| i.kind == ItemKind::Device && i.face == Face::Bottom && !i.tag.is_empty());
    machines.flat_map(|i| [panel::DRIVEN_BY, panel::DRIVE].map(|key| prj.device_own(&i.tag, key).map_or_else(String::new, |v| v.to_string()))).collect()
}

thread_local! {
    static VIEW_SOURCE: RefCell<Option<ModelSource>> = const { RefCell::new(None) };
    static VIEW_CACHE: RefCell<Vec<(ViewCacheKey, Arc<CachedView>)>> = const { RefCell::new(Vec::new()) };
}

fn cache_key(e: &Enclosure, v: &ViewPlace) -> ViewCacheKey {
    ViewCacheKey {
        enclosure: e.id,
        lineup: v.lineup,
        dir: v.dir as u8,
        doors: v.doors,
        hide_devices: v.hide_devices,
        hide_profiles: v.hide_profiles,
        section: v.section.map(|s| (s.axis as u8, s.at.to_bits(), s.flip)),
        explode: v.explode.to_bits(),
        explode_axis: v.explode_axis as u8,
    }
}

/// 3-bit feature-edge mask for each triangle of a 3D solid: bit `k` marks edge `k -> (k+1)%3`
/// when it is a boundary edge or a crease steeper than `cos_limit` (skipping coplanar quad
/// diagonals).
fn feature_edge_masks(tris: &[[[f32; 3]; 3]], cos_limit: f32) -> Vec<u8> {
    use std::collections::HashMap;
    #[derive(Clone, Copy)]
    enum Edge {
        Once([f32; 3]),
        Smooth([f32; 3]),
        Crease,
    }
    let quant = |v: [f32; 3]| [0, 1, 2].map(|k| (v[k] * 10.0).round() as i32);
    let key = |a: [f32; 3], b: [f32; 3]| {
        let (qa, qb) = (quant(a), quant(b));
        if qa <= qb { (qa, qb) } else { (qb, qa) }
    };
    let mut edges: HashMap<([i32; 3], [i32; 3]), Edge> = HashMap::with_capacity(tris.len() * 2);
    for t in tris {
        let u = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
        let w = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
        let n = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
        let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if l <= 1e-6 {
            continue;
        }
        let n = [n[0] / l, n[1] / l, n[2] / l];
        for i in 0..3 {
            let k = key(t[i], t[(i + 1) % 3]);
            edges
                .entry(k)
                .and_modify(|e| match *e {
                    Edge::Once(n0) | Edge::Smooth(n0) => {
                        let dot = (n0[0] * n[0] + n0[1] * n[1] + n0[2] * n[2]).abs();
                        *e = if dot < cos_limit { Edge::Crease } else { Edge::Smooth(n0) };
                    }
                    Edge::Crease => {}
                })
                .or_insert(Edge::Once(n));
        }
    }
    tris.iter()
        .map(|t| {
            let mut mask = 0u8;
            for i in 0..3 {
                if matches!(edges.get(&key(t[i], t[(i + 1) % 3])), Some(Edge::Once(_) | Edge::Crease)) {
                    mask |= 1 << i;
                }
            }
            mask
        })
        .collect()
}

/// Front-frame perimeter segments of each enclosure shown in an open front view so bayed
/// cabinets stay clearly separated even when side panels are open or no modular frame exists.
fn front_outlines(prj: &Project, e: &Enclosure, v: &ViewPlace, full: R) -> Vec<[P; 2]> {
    if v.dir != ViewDir::Front || v.doors || v.explode != 0.0 || v.section.is_some() {
        return Vec::new();
    }
    let layout = &prj.layout;
    let encs: Vec<(&Enclosure, [f32; 3])> = match layout.enclosures.iter().position(|x| x.id == e.id).filter(|_| v.lineup) {
        Some(ei) => {
            let pos = crate::panel::positions(layout);
            let base = [pos[ei][0], e.build.plinth, pos[ei][2]];
            crate::panel::lineup_of(layout, ei)
                .into_iter()
                .map(|i| {
                    let x = &layout.enclosures[i];
                    (x, [pos[i][0] - base[0], x.build.plinth - base[1], pos[i][2] - base[2]])
                })
                .collect()
        }
        None => vec![(e, [0.0; 3])],
    };
    let mut out = Vec::new();
    for (x, o) in encs {
        if x.is_room() || x.is_assembly() {
            continue;
        }
        let corners = [
            [o[0], o[1], o[2] + x.depth],
            [o[0] + x.width, o[1], o[2] + x.depth],
            [o[0] + x.width, o[1] + x.height, o[2] + x.depth],
            [o[0], o[1] + x.height, o[2] + x.depth],
        ]
        .map(|c| flat(v.dir, c) - full.min);
        for i in 0..4 {
            out.push([corners[i], corners[(i + 1) % 4]]);
        }
    }
    out
}

fn build_cached_view(prj: &Project, e: &Enclosure, v: &ViewPlace) -> CachedView {
    let parts = view_parts(prj, e, v);
    let dir = v.dir;
    let full = view_full_bounds(&parts, dir);
    if !full.is_valid() {
        return CachedView { full, faces: Vec::new(), outlines: Vec::new(), cuts: Vec::new(), snap_rects: Arc::new(Vec::new()), visible: Vec::new() };
    }
    let at = |q: [f32; 3]| project(dir, q);
    let mut raw_faces: Vec<(f32, [P; 3], [u8; 3], u8)> = Vec::new();
    let mut cuts: Vec<[P; 2]> = Vec::new();
    let mut snap_rects: Vec<R> = Vec::with_capacity(parts.len());
    // Per-solid projected triangles + 2D bounding box + max depth for fast O(1) AABB occlusion reject.
    struct SolidProj {
        item: Option<u64>,
        rect_flat: R,
        max_z: f32,
        tris: Vec<[[f32; 3]; 3]>,
    }
    let mut proj_solids: Vec<SolidProj> = Vec::with_capacity(parts.len());
    // In an uncut, unexploded closed-door front view, interior items whose 3D bounds lie strictly
    // inside and behind their enclosure's opaque door leaf cannot be seen; roof fans, side
    // louvers and bottom glands protruding outside the door silhouette are kept.
    let closed_doors: std::collections::HashMap<u64, ([f32; 2], [f32; 2], f32)> = if dir == ViewDir::Front && v.doors && v.explode == 0.0 && v.section.is_none() {
        let mut doors: std::collections::HashMap<u64, ([f32; 2], [f32; 2], f32)> = std::collections::HashMap::new();
        for s in parts.iter().filter(|s| s.is_door_leaf && !s.triangles.is_empty()) {
            let entry = doors.entry(s.enclosure).or_insert(([f32::MAX, f32::MIN], [f32::MAX, f32::MIN], f32::MAX));
            for q in s.triangles.iter().flatten() {
                entry.0[0] = entry.0[0].min(q[0]);
                entry.0[1] = entry.0[1].max(q[0]);
                entry.1[0] = entry.1[0].min(q[1]);
                entry.1[1] = entry.1[1].max(q[1]);
                entry.2 = entry.2.min(q[2]);
            }
        }
        doors
    } else {
        std::collections::HashMap::new()
    };
    for s in &parts {
        if s.item.is_some() && !s.on_door {
            if let Some(&(dx, dy, dz_back)) = closed_doors.get(&s.enclosure) {
                let (mut ix, mut iy, mut iz_max) = ([f32::MAX, f32::MIN], [f32::MAX, f32::MIN], f32::MIN);
                for q in s.triangles.iter().flatten() {
                    ix[0] = ix[0].min(q[0]);
                    ix[1] = ix[1].max(q[0]);
                    iy[0] = iy[0].min(q[1]);
                    iy[1] = iy[1].max(q[1]);
                    iz_max = iz_max.max(q[2]);
                }
                if ix[0] >= dx[0] && ix[1] <= dx[1] && iy[0] >= dy[0] && iy[1] <= dy[1] && iz_max <= dz_back + 0.5 {
                    proj_solids.push(SolidProj { item: s.item, rect_flat: R::nothing(), max_z: f32::MIN, tris: Vec::new() });
                    continue;
                }
            }
        }
        let dz = if is_door_front_item(s, dir) { DOOR_FRONT_SHIFT } else { 0.0 };
        let is_component = s.item.is_none();
        let closed_box = v.section.is_none() && s.triangles.len() == 12;
        let edge_masks = if is_component || s.triangles.len() <= 24 {
            let cos_limit = if is_component && s.triangles.len() > 400 { 0.5 } else { 0.85 };
            feature_edge_masks(&s.triangles, cos_limit)
        } else {
            Vec::new()
        };
        let comp_bit = if is_component { 0b1000 } else { 0 };
        let mut rect_flat = R::nothing();
        let mut max_z = f32::MIN;
        let mut tris = Vec::with_capacity(s.triangles.len());
        for (ti, t) in s.triangles.iter().enumerate() {
            let q = t.map(|v3| at([v3[0], v3[1], v3[2] + dz]));
            for pt in q {
                rect_flat.extend(p(pt[0], -pt[1]));
                max_z = max_z.max(pt[2]);
            }
            let u = [q[1][0] - q[0][0], q[1][1] - q[0][1], q[1][2] - q[0][2]];
            let w = [q[2][0] - q[0][0], q[2][1] - q[0][1], q[2][2] - q[0][2]];
            let nz_signed = u[0] * w[1] - u[1] * w[0];
            let nz = nz_signed.abs();
            let len = ((u[1] * w[2] - u[2] * w[1]).powi(2) + (u[2] * w[0] - u[0] * w[2]).powi(2) + nz * nz).sqrt();
            // Skip edge-on triangles, plus back faces of uncut 12-triangle closed boxes.
            let visible_tri = if closed_box { nz_signed > len * 1e-3 } else { nz > len * 1e-3 };
            if len > 0.0 && visible_tri {
                let light = 0.55 + 0.45 * nz / len;
                let pts = q.map(|pt| p(pt[0] - full.min.x, -pt[1] - full.min.y));
                let mask = edge_masks.get(ti).copied().unwrap_or(0);
                let edges = if mask != 0 { mask | comp_bit } else { 0 };
                raw_faces.push(((q[0][2] + q[1][2] + q[2][2]) / 3.0, pts, s.color.map(|c| (c as f32 * light) as u8), edges));
                tris.push(q);
            }
        }
        if rect_flat.is_valid() {
            snap_rects.push(R::from_points(rect_flat.min - full.min, rect_flat.max - full.min));
        }
        proj_solids.push(SolidProj { item: s.item, rect_flat, max_z, tris });
        for c in &s.cuts {
            cuts.push([flat(dir, c[0]) - full.min, flat(dir, c[1]) - full.min]);
        }
    }
    raw_faces.sort_by(|x, y| x.0.total_cmp(&y.0));
    let faces: Vec<([P; 3], [u8; 3], u8)> = raw_faces.into_iter().map(|(_, pts, color, edges)| (pts, color, edges)).collect();
    let outlines = front_outlines(prj, e, v, full);

    let mut visible: Vec<(u64, u64, ItemKind, R)> = Vec::new();
    if !v.hide_devices {
        for (s, sp) in parts.iter().zip(&proj_solids) {
            let Some(kind) = s.kind.filter(|k| matches!(k, ItemKind::Device | ItemKind::Accessory)) else {
                continue;
            };
            let Some(item_id) = s.item else { continue };
            if !sp.rect_flat.is_valid() || sp.tris.is_empty() {
                continue;
            }
            let c_flat = sp.rect_flat.center();
            let occluded = proj_solids.iter().any(|other| {
                other.item != Some(item_id)
                    && other.max_z > sp.max_z + 1.0
                    && other.rect_flat.is_valid()
                    && c_flat.x >= other.rect_flat.min.x
                    && c_flat.x <= other.rect_flat.max.x
                    && c_flat.y >= other.rect_flat.min.y
                    && c_flat.y <= other.rect_flat.max.y
                    && other.tris.iter().any(|t| tri_depth_at(*t, c_flat).is_some_and(|z| z > sp.max_z + 1.0))
            });
            if !occluded {
                let rect = R::from_points(sp.rect_flat.min - full.min, sp.rect_flat.max - full.min);
                visible.push((s.enclosure, item_id, kind, rect));
            }
        }
        visible.sort_by(|a, b| a.3.center().y.total_cmp(&b.3.center().y).then(a.3.min.x.total_cmp(&b.3.min.x)));
        let mut rows: Vec<Vec<(u64, u64, ItemKind, R)>> = Vec::new();
        for item in visible {
            match rows.last_mut() {
                Some(row) if item.3.center().y - row[0].3.center().y <= TAG_ROW => row.push(item),
                _ => rows.push(vec![item]),
            }
        }
        visible = rows
            .into_iter()
            .flat_map(|mut row| {
                row.sort_by(|a, b| a.3.min.x.total_cmp(&b.3.min.x));
                row
            })
            .collect();
    }
    CachedView { full, faces, outlines, cuts, snap_rects: Arc::new(snap_rects), visible }
}

/// Returns the cached projected geometry for model view `v` of enclosure `e`.
pub(super) fn cached_view(prj: &Project, e: &Enclosure, v: &ViewPlace) -> Arc<CachedView> {
    VIEW_SOURCE.with(|cell| {
        let mut source = cell.borrow_mut();
        if source.as_ref().is_none_or(|s| !s.holds(prj)) {
            *source = Some(ModelSource::of(prj));
            VIEW_CACHE.with(|cache| cache.borrow_mut().clear());
        }
    });
    let key = cache_key(e, v);
    VIEW_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(pos) = cache.iter().position(|(k, _)| *k == key) {
            let entry = cache.remove(pos);
            let out = Arc::clone(&entry.1);
            cache.push(entry);
            return out;
        }
        drop(cache);
        let built = Arc::new(build_cached_view(prj, e, v));
        let mut cache = cell.borrow_mut();
        if cache.len() >= VIEW_CACHE_MAX {
            cache.remove(0);
        }
        cache.push((key, Arc::clone(&built)));
        built
    })
}

/// Full width and height of model view `v` of enclosure `e` in real view mm (cached).
pub fn view_full_size(prj: &Project, e: &Enclosure, v: &ViewPlace) -> Option<(f32, f32)> {
    let full = cached_view(prj, e, v).full;
    full.is_valid().then(|| (full.width(), full.height()))
}

/// The size of a model view on the page; that of a note where its enclosure is gone or empty.
pub fn view_extent(prj: &Project, kind: PageKind, v: &ViewPlace) -> P {
    let Some(e) = view_enclosure(prj, kind, v) else {
        return p(60.0, 20.0);
    };
    let full = cached_view(prj, e, v).full;
    if !full.is_valid() {
        return p(60.0, 20.0);
    }
    let part = view_part(full, v);
    p(part.width(), part.height()) * (1.0 / v.scale_value())
}

/// Views one above the other, a place in a row: one view, or the top above the bottom.
type Cell = Vec<usize>;

struct AutoView {
    place: ViewPlace,
    solid: R,
    bounds: R,
}

impl AutoView {
    fn overall(&self) -> bool {
        self.place.overall && self.place.dir != ViewDir::Iso && self.solid.is_valid()
    }

    fn room(&self) -> (f32, f32) {
        if self.overall() {
            (DIM_ROOM, DIM_ROOM + CAPTION)
        } else {
            (0.0, CAPTION)
        }
    }
}

fn cell_width(views: &[AutoView], c: &Cell) -> f32 {
    c.iter().map(|&i| views[i].bounds.width()).fold(0.0, f32::max)
}

fn side_room(views: &[AutoView], c: &Cell) -> f32 {
    c.iter().map(|&i| views[i].room().0).fold(0.0, f32::max)
}

fn inner_room(views: &[AutoView], c: &Cell) -> f32 {
    c.iter().rev().skip(1).map(|&i| views[i].room().1 + GAP).sum()
}

fn tail_room(views: &[AutoView], c: &Cell) -> f32 {
    c.last().map_or(0.0, |&i| views[i].room().1)
}

fn auto_cells(views: &[AutoView], which: &[usize]) -> Vec<Cell> {
    let of = |dir: ViewDir| which.iter().copied().find(|&i| views[i].place.dir == dir);
    let (Some(top), Some(bottom)) = (of(ViewDir::Top), of(ViewDir::Bottom)) else {
        return which.iter().map(|&i| vec![i]).collect();
    };
    let (first, second) = (top.min(bottom), top.max(bottom));
    which.iter().filter(|&&i| i != second).map(|&i| if i == first { vec![top, bottom] } else { vec![i] }).collect()
}

fn auto_arrange(views: &[AutoView], which: &[usize], space: &R) -> (f32, Vec<Vec<Cell>>) {
    let cells = auto_cells(views, which);
    let most = if cells.len() < which.len() { 1 } else { cells.len().max(1) };
    let mut best: Option<(f32, Vec<Vec<Cell>>)> = None;
    for r in 1..=most {
        let rows: Vec<Vec<Cell>> = cells.chunks(cells.len().div_ceil(r).max(1)).map(<[Cell]>::to_vec).collect();
        let mut needed = 0.0f32;
        for row in &rows {
            let real: f32 = row.iter().map(|c| cell_width(views, c)).sum();
            let room = row.iter().map(|c| side_room(views, c)).sum::<f32>() + GAP * (row.len() - 1) as f32;
            needed = needed.max(real / (space.width() - room).max(1.0));
        }
        let real: f32 = rows.iter().map(|row| row.iter().map(|c| c.iter().map(|&i| views[i].bounds.height()).sum()).fold(0.0, f32::max)).sum();
        let room = rows.iter().map(|row| row.iter().map(|c| inner_room(views, c) + tail_room(views, c)).fold(0.0, f32::max)).sum::<f32>() + GAP * (rows.len() - 1) as f32;
        needed = needed.max(real / (space.height() - room).max(1.0));
        if best.as_ref().is_none_or(|b| needed < b.0) {
            best = Some((needed, rows));
        }
    }
    best.unwrap_or((1.0, Vec::new()))
}

/// The views of a 3D model view page: those placed by hand (`page.model.placed`), else the
/// automatic layout of `page.model.places()` materialised with concrete positions and scale.
/// Empty for another page or if the page's enclosure is missing in automatic mode.
pub fn model_views(prj: &Project, page_i: usize) -> Vec<ViewPlace> {
    let Some(page) = prj.pages.get(page_i) else { return Vec::new() };
    let PageKind::Model(id) = page.kind else { return Vec::new() };
    if !page.model.placed.is_empty() {
        return page.model.placed.clone();
    }
    let Some(e) = prj.layout.enclosures.iter().find(|e| e.id == id) else { return Vec::new() };
    let model = &page.model;
    let views: Vec<AutoView> = model
        .places()
        .into_iter()
        .enumerate()
        .map(|(i, mut place)| {
            place.lineup = model.lineup;
            if i == 0 {
                place.section = model.section;
                place.explode = model.explode;
                place.explode_axis = model.explode_axis;
            }
            let shown_v = model.defaults.applied_model(&place);
            let solid = cached_view(prj, e, &shown_v).full;
            let mut bounds = solid;
            if i == 0 {
                for q in model.dimensions.iter().flat_map(|m| [m.a, m.b]) {
                    bounds.extend(flat(place.dir, q));
                }
            }
            AutoView { place, solid, bounds }
        })
        .collect();
    if views.iter().all(|v| !v.bounds.is_valid()) {
        return Vec::new();
    }
    let frame = crate::frame::of_page(prj, page_i);
    let a = frame.area();
    let space = R::from_points(p(a.min.x + LEFT, a.min.y + TOP), p(a.max.x - RIGHT, a.max.y - BOTTOM));
    let valid: Vec<usize> = (0..views.len()).filter(|&i| views[i].bounds.is_valid()).collect();
    let auto: Vec<usize> = valid.iter().copied().filter(|&i| views[i].place.at.is_none()).collect();
    let (needed, rows) = auto_arrange(&views, if auto.is_empty() { &valid } else { &auto }, &space);
    let n = if page.scale > 1.0 { page.scale } else { drawing_scale((needed, 1.0), (1.0, 1.0)) };
    let k = 1.0 / n;
    let mut corner: Vec<Option<P>> = vec![None; views.len()];
    let cell_h = |c: &Cell| c.iter().map(|&i| views[i].bounds.height() * k).sum::<f32>() + inner_room(&views, c);
    let row_h = |row: &[Cell]| row.iter().map(cell_h).fold(0.0, f32::max);
    let row_room = |row: &[Cell]| row.iter().map(|c| tail_room(&views, c)).fold(0.0, f32::max);
    if !auto.is_empty() {
        let total = rows.iter().map(|r| row_h(r) + row_room(r)).sum::<f32>() + GAP * (rows.len() - 1) as f32;
        let mut y = space.min.y + ((space.height() - total) / 2.0).max(0.0);
        for row in &rows {
            let width = row.iter().map(|c| cell_width(&views, c) * k + side_room(&views, c)).sum::<f32>() + GAP * (row.len() - 1) as f32;
            let mut x = space.min.x + ((space.width() - width) / 2.0).max(0.0);
            let h = row_h(row);
            for cell in row {
                let w = cell_width(&views, cell) * k;
                let mut top = y + (h - cell_h(cell)) / 2.0;
                for &i in cell {
                    let b = &views[i].bounds;
                    corner[i] = Some(p(x + (w - b.width() * k) / 2.0, top));
                    top += b.height() * k + views[i].room().1 + GAP;
                }
                x += w + side_room(&views, cell) + GAP;
            }
            y += h + row_room(row) + GAP;
        }
    }
    for &i in valid.iter().filter(|&&i| views[i].place.at.is_some()) {
        let (b, at) = (&views[i].bounds, views[i].place.at.unwrap_or_default());
        corner[i] = Some(p(a.min.x + at[0] - b.width() * k / 2.0, a.min.y + at[1] - b.height() * k / 2.0));
    }
    let round = |v: f32| (v * 10.0).round() / 10.0;
    views
        .into_iter()
        .enumerate()
        .map(|(i, v)| {
            let mut place = v.place;
            place.scale = Some(n);
            if let Some(c) = corner[i] {
                let centre = if v.solid.is_valid() {
                    c + (v.solid.center() - v.bounds.min) * k - a.min
                } else {
                    c + p(v.bounds.width(), v.bounds.height()) * (k * 0.5) - a.min
                };
                place.at = Some([round(centre.x), round(centre.y)]);
            }
            place
        })
        .collect()
}

/// Where the views of a 3D model view page stand on it, in their order; empty for another page.
pub fn placed_view_rects(prj: &Project, page_i: usize) -> Vec<R> {
    view_rects(prj, page_i, &model_views(prj, page_i))
}

pub(super) fn view_rects(prj: &Project, page_i: usize, views: &[ViewPlace]) -> Vec<R> {
    let Some(page) = prj.pages.get(page_i) else { return Vec::new() };
    if views.is_empty() || !matches!(page.kind, PageKind::Model(_)) {
        return Vec::new();
    }
    let corner = crate::frame::of_page(prj, page_i).area().min;
    views
        .iter()
        .map(|v| {
            let at = v.at_value();
            let (middle, half) = (corner + p(at[0], at[1]), view_extent(prj, page.kind, v) * 0.5);
            R::from_points(middle - half, middle + half)
        })
        .collect()
}

/// A further 3D view of `e` from `dir` on a model view page of `kind`.
pub fn next_model_view(prj: &Project, kind: PageKind, views: &[ViewPlace], e: &Enclosure, dir: ViewDir) -> ViewPlace {
    let mut next = ViewPlace {
        enclosure: Some(e.id).filter(|id| Some(*id) != kind.enclosure()),
        dir,
        at: Some([150.0, 100.0]),
        ..ViewPlace::default()
    };
    let Some(last) = views.last() else { return next };
    let half = |v: &ViewPlace| view_extent(prj, kind, v) * 0.5;
    let neighbour = views.iter().rev().find(|v| v.dir == dir && v.enclosure != next.enclosure);
    let group = views.iter().rev().find(|v| v.enclosure == next.enclosure && !v.independent);
    next.scale = Some(group.or(neighbour).unwrap_or(last).scale_value());
    next.gaps = group.map_or([None; 2], |v| v.gaps);
    if let Some(g) = group {
        next.lineup = g.lineup;
    }
    let anchor = group.unwrap_or(last);
    let own = half(&next);
    let at = match neighbour {
        Some(n) => {
            let of = half(n);
            let n_at = n.at_value();
            let (mut x, y) = (n_at[0] + of.x + own.x + 10.0, n_at[1] + of.y - own.y);
            let covered = |v: &ViewPlace| {
                let h = half(v);
                let va = v.at_value();
                (va[0] - x).abs() < h.x + own.x - 0.1 && (va[1] - y).abs() < h.y + own.y - 0.1
            };
            if views.iter().any(covered) {
                x = views.iter().map(|v| v.at_value()[0] + half(v).x).fold(0.0, f32::max) + 10.0 + own.x;
            }
            [x, y]
        }
        None => {
            let a_at = anchor.at_value();
            [a_at[0] + half(anchor).x + own.x + 15.0, a_at[1]]
        }
    };
    next.at = Some([(at[0] * 10.0).round() / 10.0, (at[1] * 10.0).round() / 10.0]);
    next
}

/// A detail of view `i` of a 3D model view page: `region` of its view (x, y, width, height in
/// real view mm) at a scale 2.5 times larger, right of the views, with the next free letter.
pub fn detail_view(prj: &Project, page_i: usize, i: usize, region: [f32; 4]) -> Option<ViewPlace> {
    prj.pages.get(page_i)?;
    let views = model_views(prj, page_i);
    let of = views.get(i)?;
    let rects = placed_view_rects(prj, page_i);
    let area = crate::frame::of_page(prj, page_i).area();
    let scale = (of.scale_value() * 4.0).round().max(1.0) / 10.0;
    let (w, h) = (region[2] / scale, region[3] / scale);
    let right = rects.iter().map(|r| r.max.x).fold(0.0, f32::max) - area.min.x;
    let x = (right + 10.0 + w / 2.0).min(area.width() - w / 2.0 - 5.0).max(w / 2.0);
    let y = (rects.get(i)?.min.y - area.min.y + h / 2.0).min(area.height() - h / 2.0 - 5.0).max(h / 2.0);
    let used = |t: &String| views.iter().any(|v| v.detail == *t);
    let detail = ('A'..='Z').map(String::from).chain((1..).map(|n| format!("A{n}"))).find(|t| !used(t))?;
    let round = |v: f32| (v * 10.0).round() / 10.0;
    Some(ViewPlace {
        region: Some(region),
        scale: Some(scale),
        at: Some([round(x), round(y)]),
        independent: true,
        detail,
        overall: false,
        dims: Vec::new(),
        gaps: [None; 2],
        title: None,
        title_below: String::new(),
        ..of.clone()
    })
}

fn clusters(mut spans: Vec<(usize, f32, f32)>) -> Vec<(Vec<usize>, f32, f32)> {
    spans.sort_by(|a, b| a.1.total_cmp(&b.1));
    let mut out: Vec<(Vec<usize>, f32, f32)> = Vec::new();
    for (n, from, to) in spans {
        match out.last_mut() {
            Some((of, a, b)) if b.min(to) - a.max(from) > 0.5 * (*b - *a).min(to - from) => {
                of.push(n);
                *b = b.max(to);
            }
            _ => out.push((vec![n], from, to)),
        }
    }
    out
}

/// Stands the group of view `i` with its gaps: its columns beside each other, the views of a
/// column below each other. View `keep` of it stays where it is.
pub fn arrange(prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut [ViewPlace], i: usize, keep: usize) {
    let (group, gaps, stays) = (ViewPlace::group(views, i), page.applied_model(&views[i]).gaps, views[keep].at_value());
    let span = |views: &[ViewPlace], n: usize, axis: usize| {
        let half = view_extent(prj, kind, &views[n]) * 0.5;
        let (at, half) = (views[n].at_value()[axis], if axis == 0 { half.x } else { half.y });
        (n, at - half, at + half)
    };
    let line_up = |views: &mut [ViewPlace], of: Vec<(Vec<usize>, f32, f32)>, axis: usize, gap: f32| {
        let mut end = None;
        for (moved, from, to) in of {
            let by = end.map_or(0.0, |end: f32| end + gap - from);
            for n in moved {
                let mut a = views[n].at_value();
                a[axis] += by;
                views[n].at = Some(a);
            }
            end = Some(to + by);
        }
    };
    let columns = clusters(group.iter().map(|n| span(views, *n, 0)).collect());
    if let Some(Gap::Mm(gap)) = gaps[1] {
        for (column, ..) in &columns {
            let rows = clusters(column.iter().map(|n| span(views, *n, 1)).collect());
            line_up(views, rows, 1, gap);
        }
    }
    if let Some(Gap::Mm(gap)) = gaps[0] {
        line_up(views, columns, 0, gap);
    }
    let keep_at = views[keep].at_value();
    let by = [stays[0] - keep_at[0], stays[1] - keep_at[1]];
    for n in group {
        let cur = views[n].at_value();
        views[n].at = Some([0, 1].map(|axis| ((cur[axis] + by[axis]) * 100.0).round() / 100.0));
    }
}

/// Gives the group of view `i` its gaps; its first view stays.
pub fn set_gaps(prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut [ViewPlace], i: usize, gaps: [Option<Gap>; 2]) {
    let group = ViewPlace::group(views, i);
    group.iter().for_each(|n| views[*n].gaps = gaps);
    arrange(prj, kind, page, views, i, group[0]);
}

/// Stands every group with the gaps it has from the page or itself; the first view of each stays.
pub fn arrange_all(prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut [ViewPlace]) {
    for i in 0..views.len() {
        if ViewPlace::group(views, i)[0] == i {
            arrange(prj, kind, page, views, i, i);
        }
    }
}

/// Gives the group of view `i` the scale `scale`, around view `i`; the gaps stay the same on the page.
pub fn scale_to(prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut [ViewPlace], i: usize, scale: f32) {
    ViewPlace::scale_to(views, i, scale);
    arrange(prj, kind, page, views, i, i);
}

/// Adds `view` to its group.
pub fn add(prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut Vec<ViewPlace>, view: ViewPlace) {
    views.push(view);
    let last = views.len() - 1;
    let first = ViewPlace::group(views, last)[0];
    arrange(prj, kind, page, views, last, first);
}

/// Takes view `i` out of its group, where it stands, or back into it, with the scale and the gaps of the group.
pub fn set_independent(prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut [ViewPlace], i: usize, on: bool) {
    if views[i].independent == on {
        return;
    }
    (views[i].independent, views[i].gaps) = (on, [None; 2]);
    let other = ViewPlace::group(views, i).into_iter().find(|n| *n != i);
    if let Some(n) = other {
        (views[i].scale, views[i].gaps) = (views[n].scale, views[n].gaps);
        arrange(prj, kind, page, views, i, n);
    }
}

/// What `format` makes of the title of view `i` of `page`.
pub fn title_example(prj: &Project, page: &Page, views: &[ViewPlace], i: usize, format: &str) -> String {
    let filled = |e| Titles::of_page(prj, page, views).fill(format, e, &views[i]);
    view_enclosure(prj, page.kind, &views[i]).map(filled).unwrap_or_default()
}

/// What the titles of the views of a model view page say by themselves.
#[derive(Clone, Copy)]
pub(super) struct Titles {
    pub enclosure: bool,
    pub scale: bool,
    pub hide_scale: bool,
}

impl Titles {
    pub fn of_page(prj: &Project, page: &Page, views: &[ViewPlace]) -> Titles {
        let mut shown = views.iter().filter_map(|v| view_enclosure(prj, page.kind, v)).map(|e| e.id);
        let first = shown.next();
        let one_scale = views.is_empty() || views.iter().all(|v| (v.scale_value() - views[0].scale_value()).abs() < 1e-4);
        Titles {
            enclosure: shown.any(|id| Some(id) != first),
            scale: !one_scale || page.hide_enclosure_info,
            hide_scale: page.hide_scale,
        }
    }

    pub fn view_heading(v: &ViewPlace) -> String {
        let mut label = tr(v.dir.title()).to_string();
        if v.doors && v.dir != ViewDir::DoorInside {
            label = format!("{} ({})", label, tr("doors closed"));
        }
        if let Some(s) = &v.section {
            label = format!("{label}, {}", tr_fmt!("section at {} = {} mm", s.axis.key(), s.at.round()));
        }
        if v.explode != 0.0 {
            label = format!("{label}, {}", tr("exploded"));
        }
        label
    }

    pub fn fill(&self, format: &str, e: &Enclosure, v: &ViewPlace) -> String {
        let view = Self::view_heading(v);
        let scale = if self.hide_scale { String::new() } else { tr_fmt!("Scale 1:{}", v.scale_value()) };
        let mut default = if self.enclosure { format!("{}  -  {view}", e.name) } else { view.clone() };
        if self.scale && !scale.is_empty() {
            default = format!("{default}  -  {scale}");
        }
        let text = format
            .replace("{default}", &default)
            .replace("{view}", &view)
            .replace("{enclosure}", &e.name)
            .replace("{scale}", &scale);
        if scale.is_empty() && format.contains("{scale}") {
            return text.trim().trim_end_matches([' ', '-']).trim_start_matches("- ").to_string();
        }
        text
    }

    pub fn title(&self, e: &Enclosure, v: &ViewPlace) -> String {
        let title = self.fill(v.title.as_deref().unwrap_or("{default}"), e, v);
        match (v.detail.is_empty(), title.is_empty()) {
            (true, _) => title,
            (false, true) => v.detail.clone(),
            (false, false) => format!("{}  -  {title}", v.detail),
        }
    }
}

/// One device visible in a 3D model view, with its projected 2D box in view-local mm.
pub(super) struct VisibleDevice<'a> {
    pub enclosure: &'a Enclosure,
    pub item: &'a PanelItem,
    /// Bounding box of the device in view-local mm (`flat - full.min`).
    pub rect: R,
}

/// Interpolated projected depth `z` of a triangle at 2D point `pt` (y down), if `pt` lies inside it.
fn tri_depth_at(q: [[f32; 3]; 3], pt: P) -> Option<f32> {
    let (ax, ay) = (q[0][0], -q[0][1]);
    let (bx, by) = (q[1][0], -q[1][1]);
    let (cx, cy) = (q[2][0], -q[2][1]);
    if pt.x < ax.min(bx).min(cx) || pt.x > ax.max(bx).max(cx) || pt.y < ay.min(by).min(cy) || pt.y > ay.max(by).max(cy) {
        return None;
    }
    let denom = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy);
    if denom.abs() < 1e-4 {
        return None;
    }
    let w0 = ((by - cy) * (pt.x - cx) + (cx - bx) * (pt.y - cy)) / denom;
    let w1 = ((cy - ay) * (pt.x - cx) + (ax - cx) * (pt.y - cy)) / denom;
    let w2 = 1.0 - w0 - w1;
    if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
        Some(w0 * q[0][2] + w1 * q[1][2] + w2 * q[2][2])
    } else {
        None
    }
}

/// Whether a solid is an exterior door-mounted device or accessory that sits flush with the
/// outside of the closed door leaf (drawn proud of the 2 mm door sheet when viewed from the front).
pub(super) fn is_door_front_item(s: &Shown, dir: ViewDir) -> bool {
    s.on_door && !s.is_door_leaf && matches!(s.kind, Some(ItemKind::Device | ItemKind::Accessory)) && project(dir, [0.0, 0.0, 1.0])[2] > 0.01
}

/// Depth shift applied to exterior door-mounted items so their front bezel sits in front of the
/// 2 mm closed door sheet in painter's algorithm and occlusion checks.
pub(super) const DOOR_FRONT_SHIFT: f32 = 2.5;

/// The tagged devices (and visible accessories when `include_accessories`) of `cached` that are
/// visible in `v` and intersect the shown region `part`, in reading order.
pub(super) fn visible_items_cached<'a>(prj: &'a Project, cached: &CachedView, v: &ViewPlace, part: R, include_accessories: bool) -> Vec<VisibleDevice<'a>> {
    if v.hide_devices || !cached.full.is_valid() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for &(enc_id, item_id, kind, rect) in &cached.visible {
        if kind == ItemKind::Accessory && !include_accessories {
            continue;
        }
        if rect.max.x <= part.min.x || rect.min.x >= part.max.x || rect.max.y <= part.min.y || rect.min.y >= part.max.y {
            continue;
        }
        let Some(enc) = prj.layout.enclosures.iter().find(|e| e.id == enc_id) else { continue };
        let Some(it) = enc.items.iter().find(|i| i.id == item_id) else { continue };
        if kind == ItemKind::Device && (!it.terminal.is_empty() || it.tag.is_empty()) {
            continue;
        }
        if kind == ItemKind::Accessory && it.part.is_empty() {
            continue;
        }
        out.push(VisibleDevice { enclosure: enc, item: it, rect });
    }
    out
}

/// The tagged devices of `e` that are visible in `v`, in reading order (used by tests).
#[cfg(test)]
pub(super) fn visible_devices<'a>(prj: &'a Project, e: &'a Enclosure, v: &ViewPlace) -> Vec<VisibleDevice<'a>> {
    if v.hide_tags {
        return Vec::new();
    }
    let cached = cached_view(prj, e, v);
    let part = view_part(cached.full, v);
    visible_items_cached(prj, &cached, v, part, false)
}

/// The numbers of the 3D views whose tags do not fit their devices, and the tags of their legend.
pub(super) fn placed_model_numbers(prj: &Project, page: &Page, views: &[ViewPlace]) -> (BTreeMap<u64, TagNumber>, Vec<String>) {
    let (mut numbers, mut list) = (BTreeMap::new(), Vec::<String>::new());
    let shown_encs: Vec<u64> = views.iter().filter_map(|v| view_enclosure(prj, page.kind, v).map(|e| e.id)).collect();
    let many = shown_encs.first().is_some_and(|first| shown_encs.iter().any(|id| id != first))
        || views.iter().any(|v| v.lineup);
    let none = BTreeMap::new();
    for v in views.iter().filter(|v| !v.own_tags && !v.hide_tags && !v.hide_devices) {
        let Some(e) = view_enclosure(prj, page.kind, v) else { continue };
        let cached = cached_view(prj, e, v);
        let part = view_part(cached.full, v);
        let k = 1.0 / v.scale_value();
        let tags = PageTags::of_model_view(v, &none);
        for dev in visible_items_cached(prj, &cached, v, part, false) {
            let text = tags.text(prj, dev.enclosure, dev.item);
            let (pw, ph) = (dev.rect.width() * k, dev.rect.height() * k);
            let wanted = tags.size((dev.rect.width().min(dev.rect.height()) * 0.22).clamp(3.0, 9.0) * k * 0.8);
            if tags.placed(&text, wanted, (pw, ph)).is_some() {
                continue;
            }
            if numbers.contains_key(&dev.item.id) {
                continue;
            }
            let text = if many && !text.starts_with(['+', '=']) { format!("{}{text}", dev.enclosure.name) } else { text };
            let n = list.iter().position(|t| *t == text).unwrap_or_else(|| {
                list.push(text);
                list.len() - 1
            });
            numbers.insert(dev.item.id, TagNumber { number: n + 1, rank: numbers.len() });
        }
    }
    (numbers, list)
}

/// The legend of a 3D model view page: its place in mm from the top left corner of the
/// drawing area, and the area it covers on the page. None where the page has no legend.
pub fn placed_legend(prj: &Project, page_i: usize) -> Option<([f32; 2], R)> {
    let page = prj.pages.get(page_i).filter(|page| matches!(page.kind, PageKind::Model(_)))?;
    let views: Vec<ViewPlace> = model_views(prj, page_i).iter().map(|v| page.model.defaults.applied_model(v)).collect();
    let len = placed_model_numbers(prj, page, &views).1.len();
    if len == 0 {
        return None;
    }
    let frame = crate::frame::of_page(prj, page_i);
    let (at, rows, columns) = legend_place(page, &frame, len);
    let size = p(columns as f32 * TAG_LEGEND_COLUMN, 4.0 + (rows.min(len) as f32 + 0.5) * TAG_LEGEND_ROW);
    let from = at - frame.area().min;
    Some(([from.x, from.y], R::from_points(at - p(1.0, 3.0), at + size)))
}

#[cfg(test)]
mod tests;
