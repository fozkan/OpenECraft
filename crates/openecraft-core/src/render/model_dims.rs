//! The dimensions of the views on a 3D model view page: between the page and the projected
//! view, and what a point of them snaps to.

use super::face_dims;
use super::model_views::{self, cached_view, view_enclosure, view_part, CachedView, Titles};
use super::Draw;
use crate::geom::{p, P, R};
use crate::graphics::{self, SnapKind};
use crate::model::{DimKind, DimRef, DimSide, Dimension, FaceDim, OverallDim, Project, ViewDir, ViewPlace};
use crate::panel::Enclosure;
use std::sync::Arc;

/// The room a title takes above its view beside its own height, mm, and the height reckoned for one made to fit.
const TITLE_ROOM: f32 = 4.0;
const TITLE_HEIGHT: f32 = 3.0;

/// One 3D model view on the page, as its dimensions need it.
pub struct Placed {
    pub view: ViewPlace,
    part: R,
    shown: ViewPlace,
    corner: P,
    title: f32,
    snap_rects: Arc<Vec<R>>,
    units: crate::panel::LayoutUnits,
}

/// View `n` of the 3D model view page `page_i`.
pub fn placed(prj: &Project, page_i: usize, n: usize) -> Option<Placed> {
    all_placed(prj, page_i).into_iter().nth(n).flatten()
}

/// The views of the 3D model view page `page_i`; none for one whose enclosure is gone or empty.
pub fn all_placed(prj: &Project, page_i: usize) -> Vec<Option<Placed>> {
    let Some(page) = prj.pages.get(page_i) else { return Vec::new() };
    let views = model_views::model_views(prj, page_i);
    let rects = model_views::view_rects(prj, page_i, &views);
    let titles = Titles::of_page(prj, page, &views);
    views
        .into_iter()
        .zip(rects)
        .map(|(view, r)| {
            let e = view_enclosure(prj, page.kind, &view)?;
            let shown = page.model.defaults.applied_model(&view);
            let cached = cached_view(prj, e, &shown);
            if !cached.full.is_valid() {
                return None;
            }
            Some(Placed::new(prj, view, shown, e, &cached, r.min, &titles))
        })
        .collect()
}

impl Placed {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        prj: &Project,
        view: ViewPlace,
        shown: ViewPlace,
        e: &Enclosure,
        cached: &CachedView,
        corner: P,
        titles: &Titles,
    ) -> Placed {
        let part = view_part(cached.full, &shown);
        let title = if titles.title(e, &shown).is_empty() {
            0.0
        } else {
            TITLE_ROOM + shown.title_height.filter(|h| *h > 0.0).unwrap_or(TITLE_HEIGHT)
        };
        Placed { view, part, shown, corner, title, snap_rects: Arc::clone(&cached.snap_rects), units: prj.layout.units }
    }

    fn k(&self) -> f32 {
        1.0 / self.view.scale_value()
    }

    fn over_title(&self, q: P) -> P {
        if q.y < self.corner.y - 0.01 { q - p(0.0, self.title) } else { q }
    }

    fn below_title(&self, q: P) -> P {
        let top = self.corner.y;
        if q.y < top - 0.01 { p(q.x, (q.y + self.title).min(top - 0.5)) } else { q }
    }

    /// The point in view-local mm under `q` of the page.
    pub fn to_view(&self, q: P) -> [f32; 2] {
        let r = (q - self.corner) * (1.0 / self.k()) + self.part.min;
        [r.x, r.y]
    }

    pub fn to_page(&self, q: [f32; 2]) -> P {
        self.corner + (p(q[0], q[1]) - self.part.min) * self.k()
    }

    /// The point of the projected view `q` of the page means, snapping to corners, midpoints,
    /// centres and alignment lines of the projected solids and view boundary.
    pub fn snap(&self, q: P, tol: f32) -> ([f32; 2], Option<SnapKind>) {
        let [x, y] = self.to_view(q);
        let (at, tol) = (p(x, y), tol / self.k());
        let rects = self.snap_rects.iter().copied().chain(std::iter::once(self.part));
        let points = rects.clone().flat_map(|r| {
            let c = r.center();
            let corners = [r.min, p(r.max.x, r.min.y), r.max, p(r.min.x, r.max.y)].map(|q| (q, SnapKind::Endpoint));
            let middles = [p(c.x, r.min.y), p(r.max.x, c.y), p(c.x, r.max.y), p(r.min.x, c.y)].map(|q| (q, SnapKind::Midpoint));
            corners.into_iter().chain(middles).chain([(c, SnapKind::Centre)])
        });
        let near = points
            .filter(|(c, _)| self.part.contains(*c))
            .map(|(c, kind)| (c.dist(at), c, kind))
            .filter(|(d, ..)| *d <= tol)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, c, kind)) = near {
            return ([c.x, c.y], Some(kind));
        }
        let line = |v: f32, of: &dyn Fn(&R) -> Option<[f32; 3]>| {
            let near = rects
                .clone()
                .filter_map(|r| of(&r))
                .flatten()
                .filter(|e| (e - v).abs() <= tol)
                .min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs()));
            near.unwrap_or_else(|| v.round())
        };
        let x = line(at.x, &|r| (at.y >= r.min.y - tol && at.y <= r.max.y + tol).then(|| [r.min.x, r.max.x, r.center().x]));
        let y = line(at.y, &|r| (at.x >= r.min.x - tol && at.x <= r.max.x + tol).then(|| [r.min.y, r.max.y, r.center().y]));
        ([x.clamp(self.part.min.x, self.part.max.x), y.clamp(self.part.min.y, self.part.max.y)], None)
    }

    /// The dimension between `a` and `b` whose line goes through `q` of the page.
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

    fn line_place(&self, kind: DimKind, q: P) -> P {
        if kind == DimKind::Horizontal { self.below_title(q) } else { q }
    }

    fn plain(&self, dim: &FaceDim) -> Dimension {
        let scale = self.view.scale_value();
        let at = |q: [f32; 2]| self.corner + (p(q[0], q[1]) - self.part.min) * (1.0 / scale);
        let real = (face_dims::length(dim) * 10.0).round() / 10.0;
        Dimension { kind: dim.kind, a: at(dim.a), b: at(dim.b), offset: dim.offset, scale, text: real.to_string(), ..Dimension::default() }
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

    /// The dimensions the view shows: the overall ones (along axes, not isometric), then its own.
    pub fn dims(&self) -> Vec<(DimRef, FaceDim)> {
        let (r, v) = (self.part, &self.shown);
        let mut out = Vec::new();
        if v.overall && v.dir != ViewDir::Iso && r.width() > 0.01 && r.height() > 0.01 {
            for (which, of, a, b) in [
                (DimRef::Width, &v.overall_width, r.min, p(r.max.x, r.min.y)),
                (DimRef::Height, &v.overall_height, r.min, p(r.min.x, r.max.y)),
            ] {
                let side = of.side.unwrap_or_default();
                if side == DimSide::None {
                    continue;
                }
                let offset = of.offset.unwrap_or(OverallDim::OFFSET);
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
        }
        out.extend(v.dims.iter().enumerate().filter(|(_, d)| face_dims::shown(&self.part, d)).map(|(n, d)| (DimRef::Own(n), d.clone())));
        out
    }

    /// The room its dimensions take below the view, in mm on the page.
    pub(super) fn room_below(&self) -> f32 {
        let bottom = self.corner.y + self.part.height() * self.k();
        self.dims().iter().fold(0.0f32, |under, (_, dim)| {
            let dm = self.dimension(dim);
            let line = graphics::dim_geom(&dm).line;
            let (at, angle) = face_dims::text_place(&dm, &dim.look);
            let half = if angle == 0.0 { face_dims::text_height(&dim.look) * 0.5 } else { 0.0 };
            under.max(line.0.y.max(line.1.y).max(at.y + half) - bottom)
        })
    }

    /// The dimension of the view whose line or text is under `q` of the page.
    pub fn hit(&self, q: P, tol: f32) -> Option<DimRef> {
        let on = |dim: &FaceDim| {
            let dm = self.dimension(dim);
            let line = graphics::dim_geom(&dm).line;
            crate::geom::dist_to_segment(q, line.0, line.1) <= tol
                || face_dims::text_place(&dm, &dim.look).0.dist(q) <= face_dims::text_height(&dim.look)
        };
        self.dims().iter().rfind(|(_, dim)| on(dim)).map(|(which, _)| *which)
    }

    /// Moves the line of a dimension of `view` to `q` of the page; an overall one changes its side with it.
    pub fn move_line(&self, view: &mut ViewPlace, which: DimRef, q: P) {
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

    /// Moves an end of the view's own dimension `n` to the point `to` of the view; its line stays.
    pub fn move_end(&self, view: &mut ViewPlace, n: usize, second: bool, to: [f32; 2]) {
        let Some(dim) = view.dims.get_mut(n) else { return };
        let line = graphics::dim_geom(&self.plain(dim)).line.0;
        let before = dim.clone();
        *(if second { &mut dim.b } else { &mut dim.a }) = to;
        if face_dims::length(dim) < 0.1 {
            *dim = before;
            return;
        }
        dim.offset = (graphics::dim_offset_through(&self.plain(dim), line) * 2.0).round() / 2.0;
    }
}

/// Draws a dimension of a view of a 3D model view page.
pub(super) fn draw(d: &mut dyn Draw, view: &Placed, dim: &FaceDim) {
    face_dims::draw_dim(d, &view.dimension(dim), dim, view.units);
}

#[cfg(test)]
mod tests;
