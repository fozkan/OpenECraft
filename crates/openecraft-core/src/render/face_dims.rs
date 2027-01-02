//! The dimensions of the views placed by hand on a mounting layout page: between the page and the face, and what a
//! point of them snaps to.

use super::{view_part, Draw, Ink};
use crate::geom::{p, P, R};
use crate::graphics;
use crate::model::{DimEnd, DimKind, DimLook, DimRef, DimSide, Dimension, FaceDim, FaceView, OverallDim, Page, Project, VAnchor};
use crate::graphics::SnapKind;
use crate::symbols::Anchor;
use crate::text::TextStyle;
use crate::panel::{Enclosure, EnclosureExt};

/// How far the lines of a dimension made without a place stand from its points, mm on the page.
pub const OFFSET: f32 = 8.0;

/// A view placed by hand, as its dimensions need it.
pub struct Placed<'a> {
    pub view: FaceView,
    e: &'a Enclosure,
    part: R,
    /// The view with what it leaves to its page filled in.
    shown: FaceView,
    /// The top left corner of the view on the page.
    corner: P,
    /// The room its title and the dimensions of the layout take above it: what is dimensioned above the view stands
    /// above that.
    title: f32,
    /// The room the dimensions of the layout take beside the view, mm on the page: left and above in `min`, right and
    /// below in `max`.
    beside: R,
    units: crate::panel::LayoutUnits,
}

/// The room a title takes above its view beside its own height, mm, and the height reckoned for one made to fit.
const TITLE_ROOM: f32 = 4.0;
const TITLE_HEIGHT: f32 = 3.0;

/// View `n` of the mounting layout page `page_i`.
pub fn placed(prj: &Project, page_i: usize, n: usize) -> Option<Placed<'_>> {
    all_placed(prj, page_i).into_iter().nth(n).flatten()
}

/// The views of the mounting layout page `page_i`; none for one whose enclosure is gone.
pub fn all_placed(prj: &Project, page_i: usize) -> Vec<Option<Placed<'_>>> {
    let Some(page) = prj.pages.get(page_i) else { return Vec::new() };
    let views = super::mounting_views(prj, page_i);
    let rects = super::view_rects(prj, page_i, &views);
    let titles = super::face_views::Titles::of_page(prj, page, &views);
    let one = |(view, r): (FaceView, R)| {
        let e = super::view_enclosure(prj, page.kind, &view)?;
        Some(Placed::new(prj, view, e, r.min, page, &titles))
    };
    views.into_iter().zip(rects).map(one).collect()
}

impl<'a> Placed<'a> {
    /// The view with its top left corner at `corner` of the page.
    pub(super) fn new(prj: &Project, view: FaceView, e: &'a Enclosure, corner: P, page: &Page, titles: &super::face_views::Titles) -> Placed<'a> {
        let part = view_part(e, &view);
        let shown = page.mounting_defaults.applied(&view);
        let extent = super::part_extent(prj, e, view.face, part);
        let k = 1.0 / view.scale.max(0.1);
        let beside = R { min: (part.min - extent.min) * k, max: (extent.max - part.max) * k };
        let title = beside.min.y + if titles.title(e, &shown).is_empty() { 0.0 } else { TITLE_ROOM + shown.title_height.filter(|h| *h > 0.0).unwrap_or(TITLE_HEIGHT) };
        Placed { view, e, part, shown, corner, title, beside, units: prj.layout.units }
    }

    pub(super) fn beside(&self) -> R {
        self.beside
    }

    /// Where a dimension line whose place is `q` is drawn: one above the view stands above its title too.
    fn over_title(&self, q: P) -> P {
        if q.y < self.corner.y - 0.01 { q - p(0.0, self.title) } else { q }
    }

    /// The place of a line drawn at `q`; one drawn over the title stands right above it.
    fn below_title(&self, q: P) -> P {
        let top = self.corner.y;
        if q.y < top - 0.01 { p(q.x, (q.y + self.title).min(top - 0.5)) } else { q }
    }

    fn k(&self) -> f32 {
        1.0 / self.view.scale.max(0.1)
    }

    /// The point of the face under `q` of the page.
    pub fn to_face(&self, q: P) -> [f32; 2] {
        let r = (q - self.corner) * (1.0 / self.k()) + self.part.min;
        [r.x, r.y]
    }

    pub fn to_page(&self, q: [f32; 2]) -> P {
        self.corner + (p(q[0], q[1]) - self.part.min) * self.k()
    }

    /// The point of the face `q` of the page means, and what it is: a corner, the middle of an edge or the centre of an
    /// item or of what is shown within `tol` mm of the page, else the edges and centre lines near it, else the point
    /// itself in whole millimetres; held to what is shown.
    pub fn snap(&self, q: P, tol: f32) -> ([f32; 2], Option<SnapKind>) {
        let [x, y] = self.to_face(q);
        let (at, tol) = (p(x, y), tol / self.k());
        let inside = self.view.face == crate::panel::Face::Door && self.view.door_inside;
        let vw = self.e.view_size(self.view.face).0;
        let m = self.e.face_offset(self.view.face);
        let items = self.e.items.iter().filter(|i| i.face == self.view.face).map(|i| {
            if inside {
                R::from_points(p(vw - (i.x + m.x + i.w), i.y + m.y), p(vw - (i.x + m.x), i.y + m.y + i.h))
            } else {
                R::from_points(p(i.x + m.x, i.y + m.y), p(i.x + m.x + i.w, i.y + m.y + i.h))
            }
        });
        let rects: Vec<R> = items.chain([self.part]).collect();
        let points = rects.iter().flat_map(|r| {
            let c = r.center();
            let corners = [r.min, p(r.max.x, r.min.y), r.max, p(r.min.x, r.max.y)].map(|q| (q, SnapKind::Endpoint));
            let middles = [p(c.x, r.min.y), p(r.max.x, c.y), p(c.x, r.max.y), p(r.min.x, c.y)].map(|q| (q, SnapKind::Midpoint));
            corners.into_iter().chain(middles).chain([(c, SnapKind::Centre)])
        });
        let near = points.filter(|(c, _)| self.part.contains(*c)).map(|(c, kind)| (c.dist(at), c, kind)).filter(|(d, ..)| *d <= tol).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, c, kind)) = near {
            return ([c.x, c.y], Some(kind));
        }
        let line = |v: f32, of: &dyn Fn(&R) -> Option<[f32; 3]>| {
            let near = rects.iter().filter_map(of).flatten().filter(|e| (e - v).abs() <= tol).min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()));
            near.unwrap_or_else(|| v.round())
        };
        let x = line(at.x, &|r| (at.y >= r.min.y - tol && at.y <= r.max.y + tol).then(|| [r.min.x, r.max.x, r.center().x]));
        let y = line(at.y, &|r| (at.x >= r.min.x - tol && at.x <= r.max.x + tol).then(|| [r.min.y, r.max.y, r.center().y]));
        ([x.clamp(self.part.min.x, self.part.max.x), y.clamp(self.part.min.y, self.part.max.y)], None)
    }

    /// The dimension between `a` and `b` whose line goes through `q` of the page: a pointer above or below the points
    /// measures the width, one beside them the height.
    pub fn through(&self, a: [f32; 2], b: [f32; 2], q: P) -> FaceDim {
        let (pa, pb) = (self.to_page(a), self.to_page(b));
        let r = R::from_points(pa, pb);
        let out = |v: f32, lo: f32, hi: f32| (lo - v).max(v - hi).max(0.0);
        let kind = if r.width() < 0.01 {
            DimKind::Vertical
        } else if r.height() < 0.01 || out(q.y, r.min.y, r.max.y) >= out(q.x, r.min.x, r.max.x) {
            DimKind::Horizontal
        } else {
            DimKind::Vertical
        };
        let mut dim = FaceDim { kind, a, b, ..FaceDim::default() };
        dim.offset = (graphics::dim_offset_through(&self.plain(&dim), self.line_place(kind, q)) * 2.0).round() / 2.0;
        dim
    }

    /// The place of the line of a dimension drawn at `q`; only a horizontal one can stand above the title.
    fn line_place(&self, kind: DimKind, q: P) -> P {
        if kind == DimKind::Horizontal { self.below_title(q) } else { q }
    }

    /// The dimension with its line where its distance puts it.
    fn plain(&self, dim: &FaceDim) -> Dimension {
        on_page(&self.view, &self.part, self.corner, dim)
    }

    /// The dimension as the page draws it.
    pub fn dimension(&self, dim: &FaceDim) -> Dimension {
        let mut dm = self.plain(dim);
        if dim.kind == DimKind::Horizontal {
            let line = graphics::dim_geom(&dm).line.0;
            dm.offset = graphics::dim_offset_through(&dm, self.over_title(line));
        }
        dm
    }

    /// The dimensions the view shows: the overall ones, then its own.
    pub fn dims(&self) -> Vec<(DimRef, FaceDim)> {
        let (r, v) = (self.part, &self.shown);
        let mut out = Vec::new();
        for (which, of, a, b) in [(DimRef::Width, &v.overall_width, r.min, p(r.max.x, r.min.y)), (DimRef::Height, &v.overall_height, r.min, p(r.min.x, r.max.y))] {
            let side = of.side.unwrap_or_default();
            // At its usual distance it stands outside the dimensions of the layout; above the view it is lifted anyway.
            let taken = match (which == DimRef::Width, side == DimSide::Far) {
                (true, true) => 0.0,
                (true, false) => self.beside.max.y,
                (false, true) => self.beside.max.x,
                (false, false) => self.beside.min.x,
            };
            let offset = of.offset.unwrap_or(OverallDim::OFFSET + taken);
            if !v.overall || side == DimSide::None {
                continue;
            }
            // The points of the edge the line lies beside.
            let (wide, far) = (which == DimRef::Width, side == DimSide::Far);
            let to = if wide && !far { p(0.0, r.height()) } else if !wide && far { p(r.width(), 0.0) } else { p(0.0, 0.0) };
            let (a, b) = (a + to, b + to);
            let kind = if wide { DimKind::Horizontal } else { DimKind::Vertical };
            let mut dim = FaceDim { kind, a: [a.x, a.y], b: [b.x, b.y], offset: 0.0, look: of.look.clone() };
            let by = match (wide, far) {
                (true, false) => p(0.0, offset),
                (true, true) => p(0.0, -offset),
                (false, false) => p(-offset, 0.0),
                (false, true) => p(offset, 0.0),
            };
            let q = self.to_page(dim.a) + by;
            dim.offset = graphics::dim_offset_through(&self.plain(&dim), q);
            out.push((which, dim));
        }
        out.extend(v.dims.iter().enumerate().filter(|(_, d)| shown(&self.part, d)).map(|(n, d)| (DimRef::Own(n), d.clone())));
        out
    }

    /// The room its dimensions take below the view, in mm on the page.
    pub(super) fn room_below(&self) -> f32 {
        let bottom = self.corner.y + self.part.height() * self.k();
        self.dims().iter().fold(self.beside.max.y, |under, (_, dim)| {
            let dm = self.dimension(dim);
            let line = graphics::dim_geom(&dm).line;
            let (at, angle) = text_place(&dm, &dim.look);
            let half = if angle == 0.0 { text_height(&dim.look) * 0.5 } else { 0.0 };
            under.max(line.0.y.max(line.1.y).max(at.y + half) - bottom)
        })
    }

    /// The dimension of the view whose line or text is under `q` of the page.
    pub fn hit(&self, q: P, tol: f32) -> Option<DimRef> {
        let on = |dim: &FaceDim| {
            let dm = self.dimension(dim);
            let line = graphics::dim_geom(&dm).line;
            crate::geom::dist_to_segment(q, line.0, line.1) <= tol || text_place(&dm, &dim.look).0.dist(q) <= text_height(&dim.look)
        };
        self.dims().iter().rfind(|(_, dim)| on(dim)).map(|(which, _)| *which)
    }

    /// Moves the line of a dimension of `view`, this view, to `q` of the page; an overall one changes its side with it.
    pub fn move_line(&self, view: &mut FaceView, which: DimRef, q: P) {
        let half = |v: f32| (v * 2.0).round() / 2.0;
        let (from, to) = (self.to_page([self.part.min.x, self.part.min.y]), self.to_page([self.part.max.x, self.part.max.y]));
        let beside = |of: &mut OverallDim, near: f32, far: f32| {
            let (side, offset) = if near >= far { (DimSide::Near, near) } else { (DimSide::Far, far) };
            (of.side, of.offset) = (Some(side), Some(half(offset).max(1.0)));
        };
        match which {
            DimRef::Width => beside(&mut view.overall_width, q.y - to.y, from.y - self.title - q.y),
            DimRef::Height => beside(&mut view.overall_height, from.x - q.x, q.x - to.x),
            DimRef::Own(n) => {
                if let Some(dim) = view.dims.get_mut(n) {
                    dim.offset = half(graphics::dim_offset_through(&self.plain(dim), self.line_place(dim.kind, q)));
                }
            }
        }
    }

    /// Moves an end of the view's own dimension `n` (the first one or the other) to the point `to` of the face; its line
    /// stays.
    pub fn move_end(&self, view: &mut FaceView, n: usize, second: bool, to: [f32; 2]) {
        let Some(dim) = view.dims.get_mut(n) else { return };
        let line = graphics::dim_geom(&self.plain(dim)).line.0;
        let before = dim.clone();
        *(if second { &mut dim.b } else { &mut dim.a }) = to;
        if length(dim) < 0.1 {
            *dim = before;
            return;
        }
        dim.offset = (graphics::dim_offset_through(&self.plain(dim), line) * 2.0).round() / 2.0;
    }
}

pub(super) fn text_height(look: &DimLook) -> f32 {
    look.height.filter(|h| *h > 0.0).unwrap_or(super::TAG_SIZE)
}

/// Middle and angle of the text of a dimension: along its line, above it, read from below or from the right.
pub(super) fn text_place(dm: &Dimension, look: &DimLook) -> (P, f32) {
    let (a, b) = graphics::dim_geom(dm).line;
    let u = b - a;
    let mut angle = (-u.y.atan2(u.x).to_degrees() * 100.0).round() / 100.0;
    if angle <= -90.0 {
        angle += 180.0;
    } else if angle > 90.0 {
        angle -= 180.0;
    }
    let up = crate::text::rotate(p(0.0, -(text_height(look) * 0.5 + 0.7)), angle);
    ((a + b) * 0.5 + up, angle)
}

/// The lines of a dimension with the ends `look` gives them. Where two arrows do not fit between the extension lines
/// they point at them from outside.
pub(super) fn draw_lines(d: &mut dyn Draw, g: &graphics::DimGeom, look: &DimLook, ink: Ink) {
    let w = super::SYMBOL_W * 0.7;
    let (end, size) = (look.end.unwrap_or_default(), look.end_size.unwrap_or(DimLook::END_SIZE));
    let (a, b) = g.line;
    let len = a.dist(b);
    let u = if len > 1e-6 { (b - a) * (1.0 / len) } else { p(1.0, 0.0) };
    let n = p(-u.y, u.x);
    let outside = end.is_arrow() && len <= size * 1.5;
    // From the tip of an arrow along it.
    let back = if outside { u * -1.0 } else { u };
    let base = if matches!(end, DimEnd::Filled | DimEnd::Closed) { size } else { 0.0 };
    if outside {
        d.line(a, b, w, ink, false);
        d.line(a + back * base, a + back * (size * 2.0), w, ink, false);
        d.line(b - back * base, b - back * (size * 2.0), w, ink, false);
    } else {
        d.line(a + back * base, b - back * base, w, ink, false);
    }
    for &(from, to) in &g.ext {
        d.line(from, to, w, ink, false);
    }
    for (tip, back) in [(a, back), (b, back * -1.0)] {
        // As slender as the arrows of the other dimensions.
        draw_end(d, end, [tip, tip + back * size + n * (size * 0.24), tip + back * size - n * (size * 0.24)], u, size, w, ink);
    }
}

/// The end of a dimension line along `u`: of the arrow head from its tip to its wings, `size` long.
pub(super) fn draw_end(d: &mut dyn Draw, end: DimEnd, head: [P; 3], u: P, size: f32, w: f32, ink: Ink) {
    let [tip, left, right] = head;
    match end {
        DimEnd::Filled => d.poly(&head, true, 0.0, ink, true),
        DimEnd::Closed => d.poly(&head, true, w, ink, false),
        DimEnd::Open => d.poly(&[left, tip, right], false, w, ink, false),
        DimEnd::Oblique => {
            // Rising to the right, whichever way the line runs.
            let half = p(1.0, -1.0) * (size * 0.5 * std::f32::consts::FRAC_1_SQRT_2);
            let half = if (u.x * half.y - u.y * half.x).abs() < size * 0.1 { p(half.x, -half.y) } else { half };
            d.line(tip - half, tip + half, w * 2.0, ink, false);
        }
        DimEnd::Dot => d.circle(tip, size * 0.2, 0.0, ink, true),
        DimEnd::None => {}
    }
}

/// Draws a placed dimension with `dm` and `dim` formatting.
pub(super) fn draw_dim(d: &mut dyn Draw, dm: &Dimension, dim: &FaceDim, units: crate::panel::LayoutUnits) {
    let ink = dim.look.color.map_or(Ink::Line, Ink::Color);
    let look = &dim.look;
    draw_lines(d, &graphics::dim_geom(dm), look, ink);
    let unit = look.unit.unwrap_or_default();
    let text = if !look.text.is_empty() {
        look.text.clone()
    } else if unit == crate::model::DimUnit::None && units != crate::panel::LayoutUnits::Millimetres {
        units.dimension(length(dim))
    } else {
        unit.text(length(dim), look.decimals.unwrap_or_default())
    };
    let (at, angle) = text_place(dm, &dim.look);
    let style = TextStyle { angle, ..TextStyle::plain(text_height(&dim.look), Anchor::Center, VAnchor::Middle) };
    d.styled_text(at, &text, &style, if ink == Ink::Line { Ink::Text } else { ink });
}

/// Draws a dimension of a view of a mounting layout page.
pub(super) fn draw(d: &mut dyn Draw, view: &Placed, dim: &FaceDim) {
    draw_dim(d, &view.dimension(dim), dim, view.units);
}

/// The dimension between `a` and `b` along the longer way, its line at `offset` mm from `a`.
pub fn between(a: [f32; 2], b: [f32; 2], offset: f32) -> FaceDim {
    let kind = if (b[0] - a[0]).abs() >= (b[1] - a[1]).abs() { DimKind::Horizontal } else { DimKind::Vertical };
    FaceDim { kind, a, b, offset, look: DimLook::default() }
}

/// The real length a dimension states.
pub fn length(dim: &FaceDim) -> f32 {
    let (x, y) = (dim.b[0] - dim.a[0], dim.b[1] - dim.a[1]);
    match dim.kind {
        DimKind::Horizontal => x.abs(),
        DimKind::Vertical => y.abs(),
        _ => x.hypot(y),
    }
}

/// Whether both points lie in the part of the face shown.
pub(super) fn shown(part: &R, dim: &FaceDim) -> bool {
    [dim.a, dim.b].iter().all(|q| q[0] >= part.min.x - 0.1 && q[0] <= part.max.x + 0.1 && q[1] >= part.min.y - 0.1 && q[1] <= part.max.y + 0.1)
}

pub(super) fn on_page(v: &FaceView, part: &R, corner: P, dim: &FaceDim) -> Dimension {
    let scale = v.scale.max(0.1);
    let at = |q: [f32; 2]| corner + (p(q[0], q[1]) - part.min) * (1.0 / scale);
    // The text is the real length, not the length on the page times the scale.
    let real = (length(dim) * 10.0).round() / 10.0;
    Dimension { kind: dim.kind, a: at(dim.a), b: at(dim.b), offset: dim.offset, scale, text: real.to_string(), ..Dimension::default() }
}

#[cfg(test)]
mod tests;
