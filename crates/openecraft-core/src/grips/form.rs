//! Grips of the elements of title blocks and drawn report forms: the corners and edge
//! middles of rectangles and images, the corners of QR codes (they stay square), the
//! ends of lines. Lines turn about their middle, texts about their position.

use super::{frame, normal_angle, reframe, reframe_keeping_aspect, Grip, MIN_SIZE};
use crate::geom::{p, P, R};
use crate::graphics::turn_about;
use crate::model::forms::FormItem;

/// The rectangle of a rectangle, image or QR code and that around a filled area.
pub fn rect(item: &FormItem) -> Option<R> {
    match item {
        FormItem::Rect { a, b, .. } | FormItem::Image { a, b, .. } => Some(R::from_points(*a, *b)),
        FormItem::Qr { a, size, .. } => Some(R { min: *a, max: *a + p(*size, *size) }),
        FormItem::Area { pts, .. } if !pts.is_empty() => {
            let mut r = R::nothing();
            pts.iter().for_each(|q| r.extend(*q));
            Some(r)
        }
        _ => None,
    }
}

/// Gives a rectangle, image or QR code the rectangle `r` (a QR code its width).
fn set_rect(item: &mut FormItem, r: R) {
    let was = rect(item);
    match item {
        FormItem::Rect { a, b, .. } | FormItem::Image { a, b, .. } => (*a, *b) = (r.min, r.max),
        FormItem::Qr { a, size, .. } => (*a, *size) = (r.min, r.width()),
        FormItem::Area { pts, holes, .. } => {
            let Some(was) = was.filter(|w| w.width() > 0.0 && w.height() > 0.0) else { return };
            let k = p(r.width() / was.width(), r.height() / was.height());
            for q in pts.iter_mut().chain(holes.iter_mut().flatten()) {
                *q = r.min + p((q.x - was.min.x) * k.x, (q.y - was.min.y) * k.y);
            }
        }
        _ => {}
    }
}

/// The grips of `item` with their places; none for texts.
pub fn grips(item: &FormItem) -> Vec<(Grip, P)> {
    match item {
        FormItem::Line { a, b, .. } => vec![(Grip::Point(0), *a), (Grip::Point(1), *b)],
        FormItem::Qr { .. } => rect(item).map(|r| frame(r, false)).unwrap_or_default(),
        FormItem::Rect { .. } | FormItem::Image { .. } | FormItem::Area { .. } => rect(item).map(|r| frame(r, true)).unwrap_or_default(),
        FormItem::Text { .. } => Vec::new(),
    }
}

/// A grip of an element being dragged: the element at the start of the drag.
#[derive(Clone, Debug, PartialEq)]
pub struct Grab {
    pub grip: Grip,
    from: FormItem,
}

/// Takes grip `grip` of `item`; none if it has no such grip.
pub fn grab(item: &FormItem, grip: Grip) -> Option<Grab> {
    grips(item).iter().any(|(g, _)| *g == grip).then(|| Grab { grip, from: item.clone() })
}

/// Moves the grip of `g` to `to`: `item` takes the shape it had at the start of the
/// drag, changed by the grip.
pub fn drag(item: &mut FormItem, g: &Grab, to: P) {
    let mut n = g.from.clone();
    match (&mut n, g.grip, rect(&g.from)) {
        (FormItem::Line { a, .. }, Grip::Point(0), _) => *a = to,
        (FormItem::Line { b, .. }, Grip::Point(_), _) => *b = to,
        (FormItem::Qr { .. }, Grip::Frame(x, y), Some(r)) => {
            let r = reframe_keeping_aspect(r, (x, y), to, MIN_SIZE);
            set_rect(&mut n, r);
        }
        (FormItem::Rect { .. } | FormItem::Image { .. } | FormItem::Area { .. }, Grip::Frame(x, y), Some(r)) => {
            let r = reframe(r, (x, y), to, MIN_SIZE / 2.0);
            set_rect(&mut n, r);
        }
        _ => return,
    }
    *item = n;
}

/// Width and height of a rectangle or image; its top left corner stays.
pub fn set_size(item: &mut FormItem, w: f32, h: f32) {
    if let Some(r) = rect(item).filter(|_| !matches!(item, FormItem::Qr { .. })) {
        set_rect(item, R { min: r.min, max: r.min + p(w.max(0.01), h.max(0.01)) });
    }
}

/// Length of a line; its start stays.
pub fn set_length(item: &mut FormItem, l: f32) {
    if let FormItem::Line { a, b, .. } = item {
        let now = a.dist(*b);
        if now > 0.0 && l > 0.0 {
            *b = *a + (*b - *a) * (l / now);
        }
    }
}

/// The middle an element turns about and the point the turning handle grows from;
/// only lines and texts turn.
pub fn turn_handle(item: &FormItem) -> Option<(P, P)> {
    match item {
        FormItem::Line { a, b, .. } => {
            let r = R::from_points(*a, *b);
            Some((r.center(), p(r.center().x, r.min.y)))
        }
        FormItem::Text { pos, size, angle, .. } => Some((*pos, *pos + p(0.0, -1.5 * size.max(1.0)).turned(*angle))),
        _ => None,
    }
}

/// An element being turned: the middle it turns about and the element as it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Turning {
    pub pivot: P,
    from: FormItem,
}

/// Starts turning `item`; none for elements that do not turn.
pub fn start_turn(item: &FormItem) -> Option<Turning> {
    let (pivot, _) = turn_handle(item)?;
    Some(Turning { pivot, from: item.clone() })
}

/// Turns the element of `t` by `deg` degrees counter-clockwise from where it was at the
/// start: a line its ends about its middle, a text its angle.
pub fn turn(item: &mut FormItem, t: &Turning, deg: f32) {
    let mut n = t.from.clone();
    match &mut n {
        FormItem::Line { a, b, .. } => {
            *a = turn_about(t.pivot, *a, deg);
            *b = turn_about(t.pivot, *b, deg);
        }
        FormItem::Text { angle, .. } => *angle = normal_angle(*angle + deg),
        _ => return,
    }
    *item = n;
}

#[cfg(test)]
mod tests;
