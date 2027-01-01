//! Grips of the front view of the panel layout: the corners and edge middles of cutouts
//! and openings (a round cutout, a hexagon and an octagon have the corners of their area only and stay so) and of routing
//! reservations, the corners of routing paths. Positions are face coordinates of the
//! item (cutouts) or enclosure coordinates (reservations and paths, x and y).

use super::{frame, polygon, reframe, reframe_keeping_aspect, Grip, MIN_SIZE};
use crate::geom::{p, P, R};
use crate::model::panel::{ItemKind, PanelItem};
use crate::model::routing3d::{Reservation, RoutingPath};

/// Smallest width and depth a grip gives a reservation, mm.
const MIN_RESERVATION: f32 = 10.0;

fn item_rect(it: &PanelItem) -> R {
    R { min: p(it.x, it.y), max: p(it.x + it.w, it.y + it.h) }
}

/// Round, hexagon and octagon stay so.
fn keeps_aspect(it: &PanelItem) -> bool {
    it.round || it.cutout.shape.is_regular()
}

/// The grips of a cutout; none for other items (they take the size of their part).
pub fn item_grips(it: &PanelItem) -> Vec<(Grip, P)> {
    // The grips lie on the width and height: a turned one takes its size in its properties.
    if it.kind == ItemKind::Cutout && it.cutout.angle == 0.0 { frame(item_rect(it), !keeps_aspect(it)) } else { Vec::new() }
}

/// Moves grip `grip` of the cutout `from` (as it was at the start of the drag) to `to`.
pub fn drag_item(it: &mut PanelItem, from: &PanelItem, grip: Grip, to: P) {
    let Grip::Frame(x, y) = grip else { return };
    if from.kind != ItemKind::Cutout {
        return;
    }
    let r = if keeps_aspect(from) { reframe_keeping_aspect(item_rect(from), (x, y), to, MIN_SIZE) } else { reframe(item_rect(from), (x, y), to, MIN_SIZE) };
    (it.x, it.y, it.w, it.h) = (r.min.x, r.min.y, r.width(), r.height());
    it.cutout.radius = it.cutout.radius.min(it.w.min(it.h) / 2.0);
}

fn reservation_rect(r: &Reservation) -> R {
    R::from_points(p(r.min[0], r.min[1]), p(r.max[0], r.max[1]))
}

/// The grips of a reservation seen from the front.
pub fn reservation_grips(r: &Reservation) -> Vec<(Grip, P)> {
    frame(reservation_rect(r), true)
}

/// Moves grip `grip` of the reservation `from` (as it was at the start of the drag) to
/// `to`; its depth stays.
pub fn drag_reservation(r: &mut Reservation, from: &Reservation, grip: Grip, to: P) {
    let Grip::Frame(x, y) = grip else { return };
    let n = reframe(reservation_rect(from), (x, y), to, MIN_RESERVATION);
    (r.min[0], r.min[1], r.max[0], r.max[1]) = (n.min.x, n.min.y, n.max.x, n.max.y);
}

/// The corners of a routing path seen from the front.
pub fn path_grips(path: &RoutingPath) -> Vec<(Grip, P)> {
    polygon::grips(&path.points.iter().map(|q| p(q[0], q[1])).collect::<Vec<_>>())
}

/// Moves corner `i` of a routing path to `to`; its height stays.
pub fn drag_path_corner(path: &mut RoutingPath, i: usize, to: P) {
    if let Some(q) = path.points.get_mut(i) {
        (q[0], q[1]) = (to.x, to.y);
    }
}

#[cfg(test)]
mod tests;
