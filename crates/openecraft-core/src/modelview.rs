//! The geometry of 3D model view pages ([`crate::model::ModelView`]): the solids of an
//! enclosure cut open at a section plane, moved apart for an exploded view and projected
//! in parallel onto the page. Pure functions on triangles; the drawing is
//! `render::model_view`.

use crate::export3d::{ItemSolid, Solid};
use crate::model::{Axis3, HandDim, ModelView, SectionPlane, ViewDir};
use crate::model::panel::ItemKind;

pub type Tri = [[f32; 3]; 3];

/// One solid of the view after cutting and exploding.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub enclosure: u64,
    pub item: Option<u64>,
    pub kind: Option<ItemKind>,
    /// Belongs to the door (door leaf, crossing, or item mounted on Face::Door).
    pub on_door: bool,
    /// The door leaf or crossing itself (not an item mounted on the door).
    pub is_door_leaf: bool,
    pub color: [u8; 3],
    pub triangles: Vec<Tri>,
    /// Where the section plane cuts the solid.
    pub cuts: Vec<[[f32; 3]; 2]>,
}

/// The part of `tris` on the kept side of the plane, and the segments where the plane
/// cuts them.
pub fn cut(tris: &[Tri], s: &SectionPlane) -> (Vec<Tri>, Vec<[[f32; 3]; 2]>) {
    let k = s.axis.index();
    let side = if s.flip { -1.0 } else { 1.0 };
    let dist = |q: [f32; 3]| side * (s.at - q[k]);
    let (mut kept, mut cuts) = (Vec::new(), Vec::new());
    for t in tris {
        let (mut poly, mut on) = (Vec::with_capacity(4), Vec::with_capacity(2));
        for i in 0..3 {
            let (a, b) = (t[i], t[(i + 1) % 3]);
            let (da, db) = (dist(a), dist(b));
            if da >= 0.0 {
                poly.push(a);
            }
            if (da >= 0.0) != (db >= 0.0) {
                let f = da / (da - db);
                let q = [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * f);
                poly.push(q);
                on.push(q);
            }
        }
        for i in 1..poly.len().saturating_sub(1) {
            kept.push([poly[0], poly[i], poly[i + 1]]);
        }
        if let [a, b] = on[..] {
            cuts.push([a, b]);
        }
    }
    (kept, cuts)
}

/// How far each solid moves for an exploded view: away from the middle of the model
/// along the explosion axis, in proportion to its distance from it.
pub fn explode_offsets_by(solids: &[&Solid], explode: f32, axis: Axis3) -> Vec<[f32; 3]> {
    let k = axis.index();
    let centre = |s: &&Solid| {
        let (lo, hi) = s.triangles.iter().flatten().fold((f32::MAX, f32::MIN), |m, q| (m.0.min(q[k]), m.1.max(q[k])));
        (lo, hi)
    };
    let spans: Vec<(f32, f32)> = solids.iter().map(centre).collect();
    let lo = spans.iter().map(|s| s.0).fold(f32::MAX, f32::min);
    let hi = spans.iter().map(|s| s.1).fold(f32::MIN, f32::max);
    let mid = (lo + hi) / 2.0;
    spans
        .iter()
        .map(|s| {
            let mut o = [0.0; 3];
            if explode != 0.0 && s.0 <= s.1 {
                o[k] = ((s.0 + s.1) / 2.0 - mid) * explode;
            }
            o
        })
        .collect()
}

/// How far each solid moves for an exploded view: away from the middle of the model
/// along the explosion axis, in proportion to its distance from it.
pub fn explode_offsets(solids: &[Solid], v: &ModelView) -> Vec<[f32; 3]> {
    let refs: Vec<&Solid> = solids.iter().collect();
    explode_offsets_by(&refs, v.explode, v.explode_axis)
}

/// The solids of the view: cut at the section plane, then moved apart. See-through
/// solids (doors, walls of a room) are left out unless `doors`.
pub fn shown(solids: &[Solid], v: &ModelView, doors: bool) -> Vec<Shown> {
    let offsets = explode_offsets(solids, v);
    let mut out = Vec::new();
    for (s, o) in solids.iter().zip(offsets).filter(|(s, _)| doors || !s.transparent) {
        let (tris, cuts) = match &v.section {
            Some(p) => cut(&s.triangles, p),
            None => (s.triangles.clone(), Vec::new()),
        };
        let at = |q: [f32; 3]| [q[0] + o[0], q[1] + o[1], q[2] + o[2]];
        out.push(Shown {
            enclosure: 0,
            item: None,
            kind: None,
            on_door: s.transparent,
            is_door_leaf: s.transparent,
            color: s.color,
            triangles: tris.into_iter().map(|t| t.map(at)).collect(),
            cuts: cuts.into_iter().map(|c| c.map(at)).collect(),
        });
    }
    out
}

/// The solids of one placed 3D view with item metadata: filtered by doors, devices and
/// profiles, cut at `section`, then moved apart along `explode_axis`. When `door_only`
/// is true (inside of the front door), only door-mounted solids and the door leaf are kept.
#[allow(clippy::too_many_arguments)]
pub fn shown_items(
    solids: &[ItemSolid],
    section: Option<&SectionPlane>,
    explode: f32,
    explode_axis: Axis3,
    doors: bool,
    door_only: bool,
    hide_devices: bool,
    hide_profiles: bool,
) -> Vec<Shown> {
    let refs: Vec<&Solid> = solids.iter().map(|s| &s.solid).collect();
    let offsets = explode_offsets_by(&refs, explode, explode_axis);
    let mut out = Vec::new();
    for (s, o) in solids.iter().zip(offsets) {
        if door_only {
            if !s.on_door {
                continue;
            }
        } else if !doors && (s.solid.transparent || s.on_door) {
            continue;
        }
        if hide_devices && matches!(s.kind, Some(ItemKind::Device | ItemKind::Accessory)) {
            continue;
        }
        if hide_profiles && s.kind.is_some_and(ItemKind::is_profile) {
            continue;
        }
        let (tris, cuts) = match section {
            Some(p) => cut(&s.solid.triangles, p),
            None => (s.solid.triangles.clone(), Vec::new()),
        };
        let at = |q: [f32; 3]| [q[0] + o[0], q[1] + o[1], q[2] + o[2]];
        out.push(Shown {
            enclosure: s.enclosure,
            item: s.item,
            kind: s.kind,
            on_door: s.on_door,
            is_door_leaf: s.is_door_leaf,
            color: s.solid.color,
            triangles: tris.into_iter().map(|t| t.map(at)).collect(),
            cuts: cuts.into_iter().map(|c| c.map(at)).collect(),
        });
    }
    out
}

/// A point of the model in the view: to the right, up and towards the viewer.
pub fn project(dir: ViewDir, q: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = q;
    match dir {
        ViewDir::Front => [x, y, z],
        ViewDir::DoorInside | ViewDir::Back => [-x, y, -z],
        ViewDir::Left => [z, y, -x],
        ViewDir::Right => [-z, y, x],
        ViewDir::Top => [x, -z, y],
        ViewDir::Bottom => [x, z, -y],
        ViewDir::Iso => [(x - z) / 2f32.sqrt(), (2.0 * y - x - z) / 6f32.sqrt(), (x + y + z) / 3f32.sqrt()],
    }
}

/// The length a hand dimension measures (mm).
pub fn length(d: &HandDim) -> f32 {
    (0..3).map(|c| (d.b[c] - d.a[c]).powi(2)).sum::<f32>().sqrt()
}

#[cfg(test)]
mod tests;
