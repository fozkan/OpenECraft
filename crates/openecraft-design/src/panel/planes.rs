//! Mounting planes of a cabinet beside its own faces ([`MountingPlane`]): sheets
//! parallel to the mounting plate or to a wall that carry devices, rails and cable ducts
//! on both of their sides. A plate stands on stand-offs on its base face, a partition
//! is fixed to the walls around it and a swing frame hangs on hinges behind the door.
//!
//! Side `s` of plane `id` is the face [`Face::Plane`]`(id, s)`: side 0 faces away from
//! the base face, side 1 towards it. Both are seen onto the sheet like the mounting
//! plate (x to the right, y downwards from the top left corner of the sheet as it is
//! seen, `z` away from the sheet); the sides of a horizontal plane are seen from above
//! and from below, the front at the bottom and at the top.

use crate::panel::EnclosureExt;
use super::{face_frame, in_frame, item_box, item_name, CheckKind, DoorHinge, Enclosure, Face, ItemKind, PLATE_MARGIN, PLATE_THICKNESS};
use crate::geom::{p, P};
use crate::issue::Severity;
use crate::model::Project;
use crate::parts::vec3::V3;
use openecraft_i18n::tr_fmt;
pub use crate::model::panel::{MountingPlane, PlaneKind};

/// Distance of a new plate from its base face (the length of its stand-offs), mm.
pub const PLANE_DISTANCE: f32 = 50.0;
/// Distance of a new swing frame behind the door, mm.
pub const SWING_FRAME_SETBACK: f32 = 150.0;
/// A stand-off across, mm.
pub const STANDOFF_SIZE: f32 = 12.0;
/// Distance of the stand-offs from the edges of their plate, mm.
pub const STANDOFF_INSET: f32 = 15.0;
/// The stand-offs along an edge are no further apart than this, mm.
pub const STANDOFF_PITCH: f32 = 500.0;
/// Wire loop across the hinge of a swing frame.
pub const SWING_LOOP: f32 = 150.0;

/// The faces of a cabinet a plane can be parallel to.
pub const PLANE_BASES: [Face; 6] = [Face::Plate, Face::Left, Face::Right, Face::Rear, Face::Roof, Face::Bottom];

/// The plane of an enclosure with this id.
pub fn plane(e: &Enclosure, id: u64) -> Option<&MountingPlane> {
    e.planes.iter().find(|x| x.id == id)
}

/// The plane a face is a side of.
pub fn plane_of(e: &Enclosure, face: Face) -> Option<&MountingPlane> {
    match face {
        Face::Plane(id, _) => plane(e, id),
        _ => None,
    }
}

/// Both sides of the planes of a cabinet, in their order.
pub fn plane_faces(e: &Enclosure) -> Vec<Face> {
    e.planes.iter().flat_map(|x| [Face::Plane(x.id, 0), Face::Plane(x.id, 1)]).collect()
}

/// Direction a side of a plane faces, in enclosure coordinates (a unit vector along an
/// axis): where its items stand out of the sheet.
pub fn plane_normal(e: &Enclosure, pl: &MountingPlane, side: u8) -> V3 {
    let n = face_frame(e, base_of(pl))[3];
    if side == 0 { n } else { n.map(|v| -v) }
}

/// The base face of a plane: one of [`PLANE_BASES`], the mounting plate for any other.
fn base_of(pl: &MountingPlane) -> Face {
    if PLANE_BASES.contains(&pl.base) { pl.base } else { Face::Plate }
}

/// Title of a side of a plane: its name and where the side is seen from.
pub fn plane_face_title(e: &Enclosure, face: Face) -> String {
    let Face::Plane(id, side) = face else { return face.title().to_string() };
    let Some(pl) = plane(e, id) else { return face.title().to_string() };
    let n = plane_normal(e, pl, side);
    let name = &pl.name;
    if n[2] > 0.5 {
        tr_fmt!("{} from the front", name)
    } else if n[2] < -0.5 {
        tr_fmt!("{} from behind", name)
    } else if n[0] > 0.5 {
        tr_fmt!("{} from the right", name)
    } else if n[0] < -0.5 {
        tr_fmt!("{} from the left", name)
    } else if n[1] < -0.5 {
        tr_fmt!("{} from above", name)
    } else {
        tr_fmt!("{} from below", name)
    }
}

/// Key of a side of a plane on the command line: `plane1a`, `plane1b`, `plane2a`, ….
pub fn plane_face_key(e: &Enclosure, face: Face) -> String {
    match face {
        Face::Plane(id, s) => format!("plane{}{}", e.planes.iter().position(|x| x.id == id).map_or(0, |k| k + 1), if s == 0 { "a" } else { "b" }),
        f => f.key().into(),
    }
}

/// A side of a plane from its key (`plane1a`; `plane1`: its side a).
pub fn plane_face_from_key(e: &Enclosure, key: &str) -> Option<Face> {
    let k = key.trim().to_lowercase();
    let rest = k.strip_prefix("plane")?;
    let (num, side) = match rest.chars().last() {
        Some('a') => (&rest[..rest.len() - 1], 0),
        Some('b') => (&rest[..rest.len() - 1], 1),
        _ => (rest, 0),
    };
    let pl = e.planes.get(num.trim().parse::<usize>().ok()?.checked_sub(1)?)?;
    Some(Face::Plane(pl.id, side))
}

/// The sheet of a plane as a box in enclosure coordinates.
pub fn sheet_box(e: &Enclosure, pl: &MountingPlane) -> (V3, V3) {
    let frame = face_frame(e, base_of(pl));
    let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for c in 0..8 {
        let v = [
            if c & 1 == 0 { pl.x } else { pl.x + pl.w },
            if c & 2 == 0 { pl.y } else { pl.y + pl.h },
            if c & 4 == 0 { pl.distance } else { pl.distance + pl.thickness },
        ];
        let q = in_frame(&frame, v);
        for k in 0..3 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    (lo, hi)
}

/// The sheet of a plane as boxes in enclosure coordinates, the cutouts on both of its
/// sides left open: what stands in the way of a wire, and what the 3D view shows.
pub fn sheet_pieces(e: &Enclosure, pl: &MountingPlane) -> Vec<(V3, V3)> {
    let sheet = sheet_box(e, pl);
    // The axes of the sheet (not the one it is thin along).
    let n = face_frame(e, base_of(pl))[3];
    let axes: Vec<usize> = (0..3).filter(|&k| n[k].abs() < 0.5).collect();
    let (a, b) = (axes[0], axes[1]);
    let mut boxes = vec![sheet];
    for cut in e.items.iter().filter(|i| i.kind == ItemKind::Cutout && matches!(i.face, Face::Plane(id, _) if id == pl.id)) {
        let (lo, hi) = item_box(e, cut);
        let mut next = Vec::new();
        for (min, max) in boxes {
            if lo[a] >= max[a] || hi[a] <= min[a] || lo[b] >= max[b] || hi[b] <= min[b] {
                next.push((min, max));
                continue;
            }
            // Before and after the cutout along the first axis across the whole piece,
            // beside it along the second between them.
            let with = |mut q: V3, k: usize, v: f32| {
                q[k] = v;
                q
            };
            if lo[a] > min[a] {
                next.push((min, with(max, a, lo[a])));
            }
            if hi[a] < max[a] {
                next.push((with(min, a, hi[a]), max));
            }
            let (s, t) = (with(min, a, lo[a].max(min[a])), with(max, a, hi[a].min(max[a])));
            if lo[b] > min[b] {
                next.push((s, with(t, b, lo[b])));
            }
            if hi[b] < max[b] {
                next.push((with(s, b, hi[b]), t));
            }
        }
        boxes = next;
    }
    boxes
}

/// How far beside the sheet of a plane a route is still shown in the view of its
/// sides, mm.
pub const VIEW_MARGIN: f32 = 25.0;

/// The stretches of a route (`points`, enclosure coordinates) at a side of a plane, in
/// the coordinates of that side (x, y, distance from the sheet): where it runs over the
/// sheet or no further than [`VIEW_MARGIN`] beside it, in front of that side and no
/// further from it than items may stand out. What the view of the side shows of a
/// route: not what runs behind the sheet or elsewhere in the cabinet.
pub fn route_on_side(e: &Enclosure, face: Face, points: &[V3]) -> Vec<Vec<V3>> {
    let (w, h) = e.face_size(face);
    let room = e.face_room(face).max(1.0);
    let bounds = ([-VIEW_MARGIN, -VIEW_MARGIN, -0.5], [w + VIEW_MARGIN, h + VIEW_MARGIN, room]);
    let local: Vec<V3> = points.iter().map(|q| super::point_on_face(e, face, *q)).collect();
    let mut out: Vec<Vec<V3>> = Vec::new();
    for s in local.windows(2) {
        let Some((t0, t1)) = crate::parts::vec3::segment_in_box(s[0], s[1], bounds) else { continue };
        let at = |t: f32| -> V3 { std::array::from_fn(|k| s[0][k] + (s[1][k] - s[0][k]) * t) };
        let (a, b) = (at(t0), at(t1));
        match out.last_mut() {
            Some(piece) if piece.last().is_some_and(|q| (0..3).all(|k| (q[k] - a[k]).abs() < 0.01)) => piece.push(b),
            _ => out.push(vec![a, b]),
        }
    }
    out
}

/// A grip of a plane selected in the 3D view: what dragging it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaneGrip {
    /// In the middle of the sheet: moves it along its base face.
    Move,
    /// In front of the middle of the sheet: its distance from its base face.
    Distance,
    /// The middles of its edges (in the coordinates of its base face: the edge at its
    /// x, at x + w, at its y and at y + h): its size.
    X0,
    X1,
    Y0,
    Y1,
}

impl PlaneGrip {
    pub const ALL: [PlaneGrip; 6] = [PlaneGrip::Move, PlaneGrip::Distance, PlaneGrip::X0, PlaneGrip::X1, PlaneGrip::Y0, PlaneGrip::Y1];
}

/// How far in front of its sheet the distance grip of a plane is, mm.
pub const DISTANCE_GRIP: f32 = 60.0;

/// The grips of a plane in enclosure coordinates, on the surface of its sheet that
/// faces away from its base face.
pub fn plane_grips(e: &Enclosure, pl: &MountingPlane) -> Vec<(PlaneGrip, V3)> {
    let frame = face_frame(e, base_of(pl));
    let z = pl.distance + pl.thickness;
    let (cx, cy) = (pl.x + pl.w / 2.0, pl.y + pl.h / 2.0);
    PlaneGrip::ALL
        .into_iter()
        .map(|g| {
            let at = match g {
                PlaneGrip::Move => [cx, cy, z],
                PlaneGrip::Distance => [cx, cy, z + DISTANCE_GRIP],
                PlaneGrip::X0 => [pl.x, cy, z],
                PlaneGrip::X1 => [pl.x + pl.w, cy, z],
                PlaneGrip::Y0 => [cx, pl.y, z],
                PlaneGrip::Y1 => [cx, pl.y + pl.h, z],
            };
            (g, in_frame(&frame, at))
        })
        .collect()
}

/// Plane `from` after its grip was dragged by `delta` (enclosure coordinates): moved
/// along its base face, nearer to it or further from it, or an edge moved; in steps of
/// the snap grid and never smaller than a plane can be. A sheet inside the cabinet
/// stops at its walls.
pub fn drag_plane(e: &Enclosure, from: &MountingPlane, grip: PlaneGrip, delta: V3) -> MountingPlane {
    let [_, u, v, n] = face_frame(e, base_of(from));
    let along = |d: V3, a: V3| d[0] * a[0] + d[1] * a[1] + d[2] * a[2];
    let (du, dv, dn) = (along(delta, u), along(delta, v), along(delta, n));
    let snap = super::snap;
    let mut pl = from.clone();
    match grip {
        PlaneGrip::Move => (pl.x, pl.y) = (snap(from.x + du), snap(from.y + dv)),
        PlaneGrip::Distance => pl.distance = snap(from.distance + dn).max(0.0),
        PlaneGrip::X0 => {
            pl.x = snap(from.x + du).min(from.x + from.w - 10.0);
            pl.w = from.x + from.w - pl.x;
        }
        PlaneGrip::X1 => pl.w = (snap(from.x + from.w + du) - from.x).max(10.0),
        PlaneGrip::Y0 => {
            pl.y = snap(from.y + dv).min(from.y + from.h - 10.0);
            pl.h = from.y + from.h - pl.y;
        }
        PlaneGrip::Y1 => pl.h = (snap(from.y + from.h + dv) - from.y).max(10.0),
    }
    normalize_plane(&mut pl);
    if let (None, Some(back)) = (back_inside(e, from), back_inside(e, &pl)) {
        let (su, sv, sn) = (along(back, u), along(back, v), along(back, n));
        match grip {
            PlaneGrip::Move => (pl.x, pl.y) = (pl.x + su, pl.y + sv),
            PlaneGrip::Distance => pl.distance += sn,
            PlaneGrip::X0 => (pl.x, pl.w) = (pl.x + su, pl.w - su),
            PlaneGrip::X1 => pl.w += su,
            PlaneGrip::Y0 => (pl.y, pl.h) = (pl.y + sv, pl.h - sv),
            PlaneGrip::Y1 => pl.h += sv,
        }
    }
    pl
}

/// How far the sheet of a plane has to move to be inside the walls of the cabinet
/// (enclosure coordinates); none for a sheet that is inside.
pub(super) fn back_inside(e: &Enclosure, pl: &MountingPlane) -> Option<V3> {
    let (lo, hi) = sheet_box(e, pl);
    let t = e.wall();
    let max = [e.width - t, e.height - t, e.depth - t];
    let back: V3 = std::array::from_fn(|k| if lo[k] < t - 0.01 { t - lo[k] } else if hi[k] > max[k] + 0.01 { max[k] - hi[k] } else { 0.0 });
    back.iter().any(|b| *b != 0.0).then_some(back)
}

/// The face of a cabinet a new plane is parallel to for a point clicked in the 3D view
/// (enclosure coordinates): the face whose surface the point is on (the mounting plate,
/// a side, the rear wall, the roof or the bottom), the mounting plate for any other
/// point inside the cabinet (a device on it, a duct); none outside the cabinet.
pub fn base_at(e: &Enclosure, q: V3) -> Option<Face> {
    if e.is_room() || e.is_assembly() {
        return None;
    }
    let on = |face: Face| {
        let [x, y, z] = super::point_on_face(e, face, q);
        let (w, h) = e.face_size(face);
        (z.abs() <= 3.0 && x >= -1.0 && y >= -1.0 && x <= w + 1.0 && y <= h + 1.0).then_some((z.abs(), face))
    };
    let nearest = PLANE_BASES.into_iter().filter_map(on).min_by(|a, b| a.0.total_cmp(&b.0)).map(|b| b.1);
    let inside = q[0] >= -1.0 && q[1] >= -1.0 && q[2] >= -1.0 && q[0] <= e.width + 1.0 && q[1] <= e.height + 1.0 && q[2] <= e.depth + 1.0;
    nearest.or(inside.then_some(Face::Plate))
}

/// The plane whose sheet a point of the cabinet (enclosure coordinates) is on, as far
/// as `tolerance` from it: what a click on a sheet in the 3D view selects.
pub fn plane_at(e: &Enclosure, q: V3, tolerance: f32) -> Option<u64> {
    e.planes.iter().find(|pl| {
        let (lo, hi) = sheet_box(e, pl);
        (0..3).all(|k| q[k] >= lo[k] - tolerance && q[k] <= hi[k] + tolerance)
    }).map(|pl| pl.id)
}

/// The directions of x and y of a surface facing `n`, seen onto it.
fn seen_onto(n: V3) -> (V3, V3) {
    if n[2] > 0.5 {
        ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
    } else if n[2] < -0.5 {
        ([-1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
    } else if n[0] > 0.5 {
        ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0])
    } else if n[0] < -0.5 {
        ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0])
    } else if n[1] < -0.5 {
        ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0])
    } else {
        ([1.0, 0.0, 0.0], [0.0, 0.0, -1.0])
    }
}

/// Frame of a side of a plane (see `super::face_frame`); the frame of the mounting
/// plate for a plane the cabinet does not have.
pub(super) fn frame(e: &Enclosure, face: Face) -> [V3; 4] {
    let (Face::Plane(_, side), Some(pl)) = (face, plane_of(e, face)) else { return face_frame(e, Face::Plate) };
    let (lo, hi) = sheet_box(e, pl);
    let n = plane_normal(e, pl, side);
    let (u, v) = seen_onto(n);
    let o = std::array::from_fn(|k| {
        let along = if n[k].abs() > 0.5 { n[k] } else { -(u[k] + v[k]) };
        if along > 0.0 { hi[k] } else { lo[k] }
    });
    [o, u, v, n]
}

/// Size of a side of a plane: its sheet.
pub(super) fn face_size(e: &Enclosure, face: Face) -> (f32, f32) {
    plane_of(e, face).map_or((0.0, 0.0), |x| (x.w, x.h))
}

/// How far items may stand out of a side of a plane: up to the wall, the mounting plate
/// or the door it faces.
pub(super) fn face_room(e: &Enclosure, face: Face) -> f32 {
    let (Face::Plane(_, side), Some(pl)) = (face, plane_of(e, face)) else { return 0.0 };
    let (lo, hi) = sheet_box(e, pl);
    let n = plane_normal(e, pl, side);
    let t = e.wall();
    let back = if e.no_implicit_plate || super::is_rack(e) { t } else { e.mounting_z().max(t) };
    let inside = ([t, t, back], [e.width - t, e.height - t, e.depth - t - e.door_clearance]);
    let k = (0..3).find(|&k| n[k].abs() > 0.5).unwrap_or(2);
    (if n[k] > 0.0 { inside.1[k] - hi[k] } else { lo[k] - inside.0[k] }).max(0.0)
}

/// Keeps a plane what its kind allows: a swing frame parallel to the front, a base
/// face a plane can have, a sheet with a size and no negative distance.
pub fn normalize_plane(pl: &mut MountingPlane) {
    if pl.kind == PlaneKind::SwingFrame || !PLANE_BASES.contains(&pl.base) {
        pl.base = Face::Plate;
    }
    if pl.kind != PlaneKind::SwingFrame {
        pl.hinge = DoorHinge::Left;
    }
    if pl.kind != PlaneKind::Plate {
        pl.standoff.clear();
    }
    pl.w = pl.w.max(10.0);
    pl.h = pl.h.max(10.0);
    pl.thickness = if pl.thickness > 0.0 { pl.thickness } else { PLATE_THICKNESS };
    pl.distance = pl.distance.max(0.0);
}

/// A plane of `kind` parallel to `base` as it is first put into a cabinet (without an
/// id and a name): a plate over its base face on stand-offs, a partition in the middle
/// of the cabinet, a swing frame behind the door.
pub fn default_plane(e: &Enclosure, kind: PlaneKind, base: Face) -> MountingPlane {
    let base = if kind == PlaneKind::SwingFrame || !PLANE_BASES.contains(&base) { Face::Plate } else { base };
    let (fw, fh) = e.face_size(base);
    // A swing frame leaves room beside it for its hinges and the loop of its wires.
    let m = match (kind, base) {
        (PlaneKind::SwingFrame, _) => PLATE_MARGIN.min(fw / 4.0).min(fh / 4.0),
        (_, Face::Plate) => 0.0,
        _ => PLATE_MARGIN.min(fw / 4.0).min(fh / 4.0),
    };
    let room = e.face_room(base);
    let distance = match kind {
        PlaneKind::Plate => PLANE_DISTANCE.min(room / 2.0),
        PlaneKind::Partition | PlaneKind::Barrier => (room - PLATE_THICKNESS) / 2.0,
        PlaneKind::SwingFrame => (e.depth - e.wall() - e.mounting_z() - SWING_FRAME_SETBACK).max(room / 2.0),
    };
    let mut pl = MountingPlane { kind, base, x: m, y: m, w: fw - 2.0 * m, h: fh - 2.0 * m, distance, thickness: PLATE_THICKNESS, ..Default::default() };
    // A partition or a barrier reaches the walls, the mounting plate and the door round
    // it: it divides the cabinet into compartments (`super::separation`).
    if let Some(inside) = kind.separates().then(|| super::separation::inside(e)).flatten() {
        let fit = plane_over(e, kind, base, inside);
        (pl.x, pl.y, pl.w, pl.h) = (fit.x, fit.y, fit.w, fit.h);
    }
    normalize_plane(&mut pl);
    pl
}

/// A plane of `kind` parallel to `base` whose sheet is the box `lo`–`hi` (enclosure
/// coordinates): its rectangle and distance on that face and its thickness.
pub fn plane_over(e: &Enclosure, kind: PlaneKind, base: Face, (lo, hi): (V3, V3)) -> MountingPlane {
    let (mut a, mut b) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for c in 0..8 {
        let q = [if c & 1 == 0 { lo[0] } else { hi[0] }, if c & 2 == 0 { lo[1] } else { hi[1] }, if c & 4 == 0 { lo[2] } else { hi[2] }];
        let f = super::point_on_face(e, base, q);
        for k in 0..3 {
            a[k] = a[k].min(f[k]);
            b[k] = b[k].max(f[k]);
        }
    }
    let mut pl = MountingPlane { kind, base, x: a[0], y: a[1], w: b[0] - a[0], h: b[1] - a[1], distance: a[2], thickness: b[2] - a[2], ..Default::default() };
    normalize_plane(&mut pl);
    pl
}

/// The first name of a plane of `kind` no plane of the cabinet has (`Plate 2`).
fn free_name(e: &Enclosure, kind: PlaneKind) -> String {
    (1..)
        .map(|n| match kind {
            PlaneKind::Plate => tr_fmt!("Plate {}", n),
            PlaneKind::Partition => tr_fmt!("Partition {}", n),
            PlaneKind::SwingFrame => tr_fmt!("Swing frame {}", n),
            PlaneKind::Barrier => tr_fmt!("Barrier {}", n),
        })
        .find(|name| e.planes.iter().all(|x| &x.name != name))
        .unwrap_or_default()
}

/// Adds a plane to a cabinet (its id; a missing name is given). Refused for rooms and
/// open assemblies: they have no inside to divide.
pub fn add_plane(prj: &mut Project, enc: usize, mut pl: MountingPlane) -> Result<u64, String> {
    let e = prj.layout.enclosures.get(enc).ok_or_else(|| tr_fmt!("No enclosure {}", enc))?;
    if e.is_room() || e.is_assembly() {
        return Err(tr_fmt!("{} is no cabinet: only cabinets have mounting planes", e.name));
    }
    normalize_plane(&mut pl);
    if pl.name.trim().is_empty() {
        pl.name = free_name(e, pl.kind);
    } else if e.planes.iter().any(|x| x.name == pl.name) {
        return Err(tr_fmt!("{} already has a mounting plane {}", e.name, pl.name));
    }
    pl.id = prj.new_id();
    let id = pl.id;
    prj.layout.enclosures[enc].planes.push(pl);
    Ok(id)
}

/// Removes a plane with everything mounted on it; false for a plane the enclosure does
/// not have.
pub fn remove_plane(e: &mut Enclosure, id: u64) -> bool {
    let n = e.planes.len();
    e.planes.retain(|x| x.id != id);
    if e.planes.len() == n {
        return false;
    }
    let gone: Vec<u64> = e.items.iter().filter(|i| matches!(i.face, Face::Plane(p, _) if p == id)).map(|i| i.id).collect();
    super::remove_items(e, &gone);
    e.face_dimensions.retain(|d| !matches!(d.face, Face::Plane(p, _) if p == id));
    true
}

/// A plane of a cabinet by its name or its number (`1` is the first), as on the
/// command line.
pub fn find_plane(e: &Enclosure, what: &str) -> Option<u64> {
    let what = what.trim();
    e.planes.iter().find(|x| x.name == what).or_else(|| e.planes.get(what.parse::<usize>().ok()?.checked_sub(1)?)).map(|x| x.id)
}

/// Where the stand-offs of a plate stand on its base face (base face coordinates):
/// near its corners and along its edges no further apart than [`STANDOFF_PITCH`]. None
/// for partitions, swing frames and a plate lying on its base face.
pub fn standoff_points(pl: &MountingPlane) -> Vec<P> {
    if pl.kind != PlaneKind::Plate || pl.distance < 1.0 {
        return Vec::new();
    }
    let i = STANDOFF_INSET.min(pl.w / 4.0).min(pl.h / 4.0);
    let along = |len: f32| -> Vec<f32> {
        let span = len - 2.0 * i;
        let n = (span / STANDOFF_PITCH).ceil().max(1.0) as usize;
        (0..=n).map(|k| i + span * k as f32 / n as f32).collect()
    };
    let (xs, ys) = (along(pl.w), along(pl.h));
    let mut v = Vec::new();
    for (yi, y) in ys.iter().enumerate() {
        for (xi, x) in xs.iter().enumerate() {
            let edge = yi == 0 || yi + 1 == ys.len() || xi == 0 || xi + 1 == xs.len();
            if edge {
                v.push(p(pl.x + x, pl.y + y));
            }
        }
    }
    v
}

/// The part of the stand-offs of a plate: the one set for it, otherwise the stand-off
/// of the catalog as long as its distance (none where the catalog has no such length).
pub fn standoff_part(pl: &MountingPlane) -> String {
    if pl.standoff.is_empty() {
        crate::parts::mechanics::plate_standoff_number(pl.distance).unwrap_or_default()
    } else {
        pl.standoff.clone()
    }
}

/// The stand-offs of a plate as boxes in enclosure coordinates, from the surface of
/// its base face to the sheet.
pub fn standoff_boxes(e: &Enclosure, pl: &MountingPlane) -> Vec<(V3, V3)> {
    let frame = face_frame(e, base_of(pl));
    let r = STANDOFF_SIZE / 2.0;
    standoff_points(pl)
        .into_iter()
        .map(|c| {
            let (a, b) = (in_frame(&frame, [c.x - r, c.y - r, 0.0]), in_frame(&frame, [c.x + r, c.y + r, pl.distance]));
            (std::array::from_fn(|k| a[k].min(b[k])), std::array::from_fn(|k| a[k].max(b[k])))
        })
        .collect()
}

/// A wire of a swing frame crosses to the cabinet at its hinge: the point beside the
/// hinge edge of the frame's sheet, in the middle of the gap to the side wall, at this
/// height (`y` in enclosure coordinates) and in the plane of the sheet.
pub fn hinge_point(e: &Enclosure, pl: &MountingPlane, y: f32) -> V3 {
    let (lo, hi) = sheet_box(e, pl);
    let t = e.wall();
    let x = if pl.hinge == DoorHinge::Right { (hi[0] + e.width - t) / 2.0 } else { (lo[0] + t) / 2.0 };
    [x, y.clamp(lo[1], hi[1]), (lo[2] + hi[2]) / 2.0]
}

/// What on the back of a swing frame keeps it from swinging out: the frame turns about
/// its hinge edge towards the door, so its far rear corner comes nearer to the side of
/// the cabinet opposite the hinge than the frame is wide. The items on its back whose
/// far rear corner would hit that side (or the frame itself, id 0, where it is too wide
/// for its place).
pub fn swing_blockers(e: &Enclosure, pl: &MountingPlane) -> Vec<u64> {
    if pl.kind != PlaneKind::SwingFrame {
        return Vec::new();
    }
    let (lo, hi) = sheet_box(e, pl);
    let t = e.wall();
    let right = pl.hinge == DoorHinge::Right;
    // The hinge line at the front of the sheet, and the room to the other side.
    let (hx, hz) = (if right { hi[0] } else { lo[0] }, hi[2]);
    let room = if right { hx - t } else { e.width - t - hx };
    let reach = |x: f32, z: f32| ((x - hx).abs().powi(2) + (hz - z).max(0.0).powi(2)).sqrt();
    let far = if right { lo[0] } else { hi[0] };
    let mut v = Vec::new();
    if reach(far, lo[2]) > room + 0.01 {
        v.push(0);
    }
    for it in e.items.iter().filter(|i| i.face == Face::Plane(pl.id, 1) && i.kind != ItemKind::Cutout) {
        let (a, b) = item_box(e, it);
        if reach(if right { a[0] } else { b[0] }, a[2]) > room + 0.01 {
            v.push(it.id);
        }
    }
    v
}

/// The planes of a cabinet with items of another face reaching into their sheets
/// (plane and item id). A device on a busbar system (`on_bars`) passes through a
/// partition or a barrier: the opening is closed by its housing.
pub fn pierced(e: &Enclosure, on_bars: &std::collections::BTreeSet<u64>) -> Vec<(u64, u64)> {
    let eps = 0.01;
    let mut v = Vec::new();
    for pl in &e.planes {
        let (lo, hi) = sheet_box(e, pl);
        let passes = |i: &super::PanelItem| pl.kind.separates() && on_bars.contains(&i.id);
        for it in e.items.iter().filter(|i| i.kind != ItemKind::Cutout && !matches!(i.face, Face::Plane(id, _) if id == pl.id) && !passes(i)) {
            let (a, b) = item_box(e, it);
            if (0..3).all(|k| a[k] < hi[k] - eps && lo[k] < b[k] - eps) {
                v.push((pl.id, it.id));
            }
        }
    }
    v
}

/// Checks of the planes of a cabinet: sheets that leave the inside of the cabinet or
/// run into each other, and items of other faces that reach into a sheet.
pub fn check(prj: &Project, e: &Enclosure, push: &mut impl FnMut(CheckKind, Severity, Vec<u64>, String)) {
    let t = e.wall();
    let eps = 0.01;
    let boxes: Vec<(V3, V3)> = e.planes.iter().map(|x| sheet_box(e, x)).collect();
    for (k, pl) in e.planes.iter().enumerate() {
        let (lo, hi) = boxes[k];
        let inside = lo[0] >= t - eps && lo[1] >= t - eps && lo[2] >= t - eps && hi[0] <= e.width - t + eps && hi[1] <= e.height - t + eps && hi[2] <= e.depth - t + eps;
        if !inside {
            push(CheckKind::Outside, Severity::Warning, Vec::new(), tr_fmt!("{}: mounting plane {} reaches outside the enclosure", e.name, pl.name));
        }
        for (j, other) in e.planes.iter().enumerate().skip(k + 1) {
            let (a, b) = boxes[j];
            if (0..3).all(|i| a[i] < hi[i] - eps && lo[i] < b[i] - eps) {
                push(CheckKind::Collision, Severity::Warning, Vec::new(), tr_fmt!("{}: mounting planes {} and {} run into each other", e.name, pl.name, other.name));
            }
        }
    }
    for (id, item) in pierced(e, &super::busbars::on_bars(prj, e)) {
        let name = plane(e, id).map(|x| x.name.clone()).unwrap_or_default();
        push(CheckKind::Collision, Severity::Warning, vec![item], tr_fmt!("{}: {} reaches into mounting plane {}", e.name, item_name(e, item), name));
    }
    for pl in &e.planes {
        for id in swing_blockers(e, pl) {
            if id == 0 {
                push(CheckKind::Collision, Severity::Warning, Vec::new(), tr_fmt!("{}: swing frame {} cannot swing out: its free edge would hit the side of the cabinet", e.name, pl.name));
            } else {
                push(CheckKind::Collision, Severity::Warning, vec![id], tr_fmt!("{}: swing frame {} cannot swing out: {} on its back would hit the side of the cabinet", e.name, pl.name, item_name(e, id)));
            }
        }
    }
}

#[cfg(test)]
mod tests;
