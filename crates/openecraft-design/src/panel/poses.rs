//! Where panel items are in 3D (roadmap 2.26, `docs/architecture/layout-3d.md`): the pose of an
//! item in its enclosure, against what it is mounted on, and in the room its enclosure stands
//! in. Nothing of it is stored; it follows from the face, the place and the turn of the item.
//!
//! The coordinates are those of the 3D view and of [`SitePose`]: x to the right, y up from the
//! bottom of the enclosure, z from the rear wall towards the front, mm (right-handed). An item's
//! own are those of its part's model: from its left bottom rear corner x to the right, y up and
//! z to its front; a rail, duct or busbar has x along it.

use super::{constraints::turned, face_frame, item_rotation, part_by_number, support, Enclosure, Face, ItemKind, PanelItem, PanelRotation, SitePose};
use crate::model::Project;
use crate::parts::vec3::{add, cross, dot, quat_about_y, quat_back, quat_mul, quat_of_axes, quat_turn, scale, sub, Quat, V3};

/// A place and a turn: own coordinates of a thing in those of what it is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub at: V3,
    pub rotation: Quat,
}

impl Pose {
    pub fn apply(&self, v: V3) -> V3 {
        add(self.at, quat_turn(self.rotation, v))
    }

    /// The pose of something at `inner` in this one's coordinates.
    pub fn then(&self, inner: &Pose) -> Pose {
        Pose { at: self.apply(inner.at), rotation: quat_mul(self.rotation, inner.rotation) }
    }

    /// This pose as seen from `other`, both in the same coordinates.
    pub fn seen_from(&self, other: &Pose) -> Pose {
        let back = quat_back(other.rotation);
        Pose { at: quat_turn(back, sub(self.at, other.at)), rotation: quat_mul(back, self.rotation) }
    }
}

/// How an item is turned on its face, degrees; a device standing on the floor as its model does.
fn degrees(prj: &Project, it: &PanelItem, stands: bool) -> f32 {
    if !stands || it.rotation.is_some() {
        return turned(prj, it);
    }
    let part = part_by_number(prj, &it.part);
    let depth = part.as_deref().and_then(|p| p.model_3d.as_ref().map(|m| m.size()[2]).or_else(|| p.size().map(|s| s[2])));
    if item_rotation(it, depth.unwrap_or(it.h)) == PanelRotation::Deg90 { 270.0 } else { 0.0 }
}

/// The pose of an item in its enclosure and its size along its own axes. The box of that size is
/// the item's in the 3D view. On faces the 3D view draws models mirrored on ([`super::mirrors`])
/// top and front are those drawn, left and right those of the real thing.
pub fn pose(prj: &Project, e: &Enclosure, it: &PanelItem) -> (Pose, V3) {
    // On the floor devices stand up out of the face ([`super::place_mesh`]).
    let stands = it.face == Face::Bottom && matches!(it.kind, ItemKind::Device | ItemKind::Accessory);
    let (sin, cos) = match degrees(prj, it, stands) as i32 {
        90 => (1.0, 0.0),
        180 => (0.0, -1.0),
        270 => (-1.0, 0.0),
        _ => (0.0, 1.0),
    };
    // The axes of the part on the face (x to the right, y down, z away from it).
    let (right, down) = ([cos, sin, 0.0], [-sin, cos, 0.0]);
    let (up, front) = match it.face {
        _ if stands => ([0.0, 0.0, 1.0], down),
        // Door devices face outwards ([`super::to_enclosure`]).
        Face::Door => (scale(down, -1.0), [0.0, 0.0, -1.0]),
        _ => (scale(down, -1.0), [0.0, 0.0, 1.0]),
    };
    let [o, u, w, n] = face_frame(e, it.face).map(|v| [v[0], -v[1], v[2]]);
    let turn = |v: V3| add(add(scale(u, v[0]), scale(w, v[1])), scale(n, v[2]));
    let (y, z) = (turn(up), turn(front));
    let x = cross(y, z);
    let right = if dot(x, turn(right)) < 0.0 { scale(right, -1.0) } else { right };
    let (lo, dims) = ([it.x, it.y, it.z], [it.w, it.h, it.d]);
    let corner = [0, 1, 2].map(|k| if right[k] + up[k] + front[k] < 0.0 { lo[k] + dims[k] } else { lo[k] });
    let at = add([o[0], e.height + o[1], o[2]], turn(corner));
    let size = [right, up, front].map(|axis| dot(axis, dims).abs());
    (Pose { at, rotation: quat_of_axes([x, y, z]) }, size)
}

/// The pose of an item against what it is mounted on, with the ID of that; `None` for an item
/// on its face.
pub fn pose_on_support(prj: &Project, e: &Enclosure, it: &PanelItem) -> Option<(u64, Pose)> {
    let on = support(e, it)?;
    Some((on.id, pose(prj, e, it).0.seen_from(&pose(prj, e, on).0)))
}

/// The room the enclosure `ei` stands in, also as part of a line-up, and the pose of the
/// enclosure in it; `sites`: see [`super::site_poses`].
pub fn pose_in_room(prj: &Project, sites: &[SitePose], ei: usize) -> Option<(usize, Pose)> {
    let room = super::room_of(&prj.layout, ei)?;
    let (r, c) = (sites.get(room)?, sites.get(ei)?);
    Some((room, Pose { at: r.local(c.at), rotation: quat_about_y(c.angle - r.angle) }))
}

#[cfg(test)]
mod tests;
