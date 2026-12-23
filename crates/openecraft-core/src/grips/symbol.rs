//! Grips of the elements of a symbol in the symbol editor, like those of the shapes on
//! a page: the corners and edge middles of rectangles (also turned ones), the corners
//! of images (their aspect ratio is kept), the ends and corner points of lines and
//! polylines, the radius of circles. Graphics and images are turned about their middle,
//! texts, fields and attribute blocks about their position.

use super::{normal_angle, reframe_turned, Grip, MIN_SIZE};
use crate::geom::{p, P, R};
use crate::graphics::turn_about;
use crate::symbols::Prim;

/// A rectangle of an element: the rectangle before its angle and the angle,
/// counter-clockwise about its middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub r: R,
    pub angle: f32,
}

/// The corners of a rectangle in their order (four points, the sides at right angles).
fn rect_frame(pts: &[P]) -> Option<Frame> {
    let [a, b, c, d] = pts else { return None };
    let (e1, e2) = (*b - *a, *c - *b);
    let (l1, l2) = (e1.len(), e2.len());
    if l1 < 1e-4 || l2 < 1e-4 || (e1.x * e2.x + e1.y * e2.y).abs() > 1e-3 * l1 * l2 || d.dist(*a + e2) > 1e-3 * (l1 + l2) {
        return None;
    }
    // Of the four directions of the sides the one nearest to the page's axes.
    let mut angle = (-e1.y).atan2(e1.x).to_degrees().rem_euclid(90.0);
    if angle > 45.0 {
        angle -= 90.0;
    }
    if angle.abs() < 1e-3 {
        angle = 0.0;
    }
    let mid = (*a + *c) * 0.5;
    let mut r = R::nothing();
    for q in pts {
        r.extend(turn_about(mid, *q, -angle));
    }
    Some(Frame { r, angle })
}

/// The rectangle of a rectangle drawn as a closed polyline or of an image; none for
/// other elements.
pub fn frame(prim: &Prim) -> Option<Frame> {
    match prim.plain() {
        Prim::Poly { pts, closed: true, .. } | Prim::Path { pts, closed: true, .. } => rect_frame(pts),
        Prim::Image { corners, .. } | Prim::PartPicture { corners, .. } => rect_frame(corners),
        _ => None,
    }
}

/// `q` of the rectangle `from` at the same place in the rectangle `to` (both before
/// the angle, turned about their middles).
fn map_point(q: P, from: R, to: R, angle: f32) -> P {
    let l = turn_about(from.center(), q, -angle);
    let fx = if from.width() > 0.0 { (l.x - from.min.x) / from.width() } else { 0.5 };
    let fy = if from.height() > 0.0 { (l.y - from.min.y) / from.height() } else { 0.5 };
    turn_about(to.center(), p(to.min.x + fx * to.width(), to.min.y + fy * to.height()), angle)
}

fn points_mut(prim: &mut Prim) -> Option<&mut [P]> {
    match prim.plain_mut() {
        Prim::Poly { pts, .. } | Prim::Path { pts, .. } => Some(pts),
        Prim::Image { corners, .. } | Prim::PartPicture { corners, .. } => Some(corners),
        _ => None,
    }
}

/// Gives the rectangle of `prim` the rectangle `to` (before its angle); nothing for
/// elements without a rectangle.
pub fn set_frame(prim: &mut Prim, to: R) {
    let Some(f) = frame(prim) else { return };
    if let Some(pts) = points_mut(prim) {
        for q in pts {
            *q = map_point(*q, f.r, to, f.angle);
        }
    }
}

/// Width and height of a rectangle or image: a turned one keeps its middle, the other
/// its top left corner.
pub fn set_frame_size(prim: &mut Prim, w: f32, h: f32) {
    let Some(f) = frame(prim) else { return };
    let size = p(w.max(0.01), h.max(0.01));
    let min = if f.angle == 0.0 { f.r.min } else { f.r.center() - size * 0.5 };
    set_frame(prim, R { min, max: min + size });
}

/// Length of a line; its start stays.
pub fn set_length(prim: &mut Prim, l: f32) {
    if let Prim::Line { a, b, .. } = prim.plain_mut() {
        let now = a.dist(*b);
        if now > 0.0 && l > 0.0 {
            *b = *a + (*b - *a) * (l / now);
        }
    }
}

fn frame_grips(f: Frame, edges: bool) -> Vec<(Grip, P)> {
    super::turned(super::frame(f.r, edges), f.r, f.angle)
}

/// The grips of `prim` with their places; none for texts, fields and attribute blocks.
pub fn grips(prim: &Prim) -> Vec<(Grip, P)> {
    if let Some(f) = frame(prim) {
        return frame_grips(f, !matches!(prim.plain(), Prim::Image { .. }));
    }
    match prim.plain() {
        Prim::Line { a, b, .. } => vec![(Grip::Point(0), *a), (Grip::Point(1), *b)],
        Prim::Poly { pts, .. } | Prim::Path { pts, .. } => pts.iter().enumerate().map(|(i, q)| (Grip::Point(i), *q)).collect(),
        Prim::Circle { c, r, .. } => [p(*r, 0.0), p(0.0, *r), p(-*r, 0.0), p(0.0, -*r)].into_iter().enumerate().map(|(i, d)| (Grip::Radius(i as u8), *c + d)).collect(),
        _ => Vec::new(),
    }
}

/// A grip of an element being dragged: the element at the start of the drag.
#[derive(Clone, Debug, PartialEq)]
pub struct Grab {
    pub grip: Grip,
    from: Prim,
}

impl Grab {
    /// The angle of the rectangle of the element, else 0.
    pub fn angle(&self) -> f32 {
        frame(&self.from).map_or(0.0, |f| f.angle)
    }
}

/// Takes grip `grip` of `prim`; none if it has no such grip.
pub fn grab(prim: &Prim, grip: Grip) -> Option<Grab> {
    grips(prim).iter().any(|(g, _)| *g == grip).then(|| Grab { grip, from: prim.clone() })
}

/// Moves the grip of `g` to `to`: `prim` takes the shape it had at the start of the
/// drag, changed by the grip.
pub fn drag(prim: &mut Prim, g: &Grab, to: P) {
    let mut n = g.from.clone();
    match (frame(&g.from), g.grip, n.plain_mut()) {
        (Some(f), Grip::Frame(x, y), _) => {
            let keep_aspect = matches!(g.from.plain(), Prim::Image { .. });
            set_frame(&mut n, reframe_turned(f.r, f.angle, (x, y), to, MIN_SIZE / 2.0, keep_aspect));
        }
        (None, Grip::Point(0), Prim::Line { a, .. }) => *a = to,
        (None, Grip::Point(_), Prim::Line { b, .. }) => *b = to,
        (None, Grip::Point(i), Prim::Poly { pts, .. } | Prim::Path { pts, .. }) if i < pts.len() => pts[i] = to,
        (None, Grip::Radius(_), Prim::Circle { c, r, .. }) => *r = c.dist(to).max(MIN_SIZE / 4.0),
        _ => return,
    }
    *prim = n;
}

/// The middle an element turns about and the point the turning handle grows from
/// (towards its top); none for circles.
pub fn turn_handle(prim: &Prim) -> Option<(P, P)> {
    let top = |r: R| p(r.center().x, r.min.y);
    if let Some(f) = frame(prim) {
        return Some((f.r.center(), turn_about(f.r.center(), top(f.r), f.angle)));
    }
    match prim.plain() {
        Prim::Line { a, b, .. } => Some(((*a + *b) * 0.5, top(R::from_points(*a, *b)))),
        Prim::Poly { pts, .. } | Prim::Path { pts, .. } => {
            let mut r = R::nothing();
            pts.iter().for_each(|q| r.extend(*q));
            r.is_valid().then(|| (r.center(), top(r)))
        }
        Prim::Circle { .. } | Prim::Image { .. } | Prim::PartPicture { .. } => None,
        Prim::Text { pos, size, angle, .. } | Prim::Field { pos, size, angle, .. } => Some((*pos, *pos + p(0.0, -1.5 * size.max(1.0)).turned(angle.unwrap_or_default()))),
        Prim::PropertyBlock(b) => Some((b.pos, b.pos + p(0.0, -1.5 * b.size.max(1.0)).turned(b.angle))),
        Prim::When { .. } => None,
    }
}

/// An element being turned: the middle it turns about and the element as it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Turning {
    pub pivot: P,
    from: Prim,
}

/// Starts turning `prim`; none for elements that do not turn.
pub fn start_turn(prim: &Prim) -> Option<Turning> {
    let (pivot, _) = turn_handle(prim)?;
    Some(Turning { pivot, from: prim.clone() })
}

/// Turns the element of `t` by `deg` degrees counter-clockwise from where it was at
/// the start: texts, fields and attribute blocks take an angle, the graphics turn
/// their points about the middle.
pub fn turn(prim: &mut Prim, t: &Turning, deg: f32) {
    let mut n = t.from.clone();
    match n.plain_mut() {
        Prim::Line { a, b, .. } => {
            *a = turn_about(t.pivot, *a, deg);
            *b = turn_about(t.pivot, *b, deg);
        }
        Prim::Poly { pts, .. } | Prim::Path { pts, .. } => pts.iter_mut().for_each(|q| *q = turn_about(t.pivot, *q, deg)),
        Prim::Image { corners, .. } | Prim::PartPicture { corners, .. } => corners.iter_mut().for_each(|q| *q = turn_about(t.pivot, *q, deg)),
        Prim::Text { angle, .. } | Prim::Field { angle, .. } => {
            let a = normal_angle(angle.unwrap_or_default() + deg);
            *angle = (a != 0.0).then_some(a);
        }
        Prim::PropertyBlock(b) => b.angle = normal_angle(b.angle + deg),
        Prim::Circle { .. } | Prim::When { .. } => return,
    }
    *prim = n;
}

#[cfg(test)]
mod tests;
