//! The views of a mounting layout or 3D model view page under the mouse: dragged with their
//! enclosure, dimensioned, cropped, enlarged. A page with automatic places takes the first
//! change as views placed by hand.

use super::{CopyOnWrite, Editor, Tool};
use crate::align::{aligned, around, Guide, On, Pair};
use egui::{CursorIcon, Key, PointerButton, Rect};
use openecraft_core::geom::{p, P, R};
use openecraft_core::graphics::{self, SnapKind};
use openecraft_core::model::{DimRef, DimSide, Dimension, FaceDim, FaceView, PageKind, Project, ViewDir, ViewPlace};
use openecraft_core::render::{self, face_dims, model_dims, model_views};

/// How far inside the drawing area a group lines up with its edges: room for titles and dimensions.
const PAGE_MARGIN: f32 = 10.0;
/// Size of the top-left move handle tab on screen in logical pixels.
const HANDLE_W: f32 = 22.0;
const HANDLE_H: f32 = 16.0;

/// An in-progress drag of a view (or its group) on a mounting layout or 3D model view page.
/// Kept out of the project while dragging so the retained page scene stays cached; committed on drop.
#[derive(Clone, Debug)]
pub(super) struct ViewDrag {
    pub page: u64,
    pub view: usize,
    /// World point where the pointer grabbed the view.
    pub grab_origin: P,
    /// Offset from the grabbed view's center to `grab_origin`.
    pub grabbed: P,
    /// Original `at` position of `view` in page mm.
    pub from: [f32; 2],
    /// Current target `at` position of `view` in page mm (snapped).
    pub to: [f32; 2],
    /// Whether the pointer moved past the 0.5 mm threshold (so a micro-jiggle does not write).
    pub moved_far: bool,
    /// Last Shift (move alone) state.
    pub alone: bool,
    /// Last Alt (no snapping) state.
    pub free: bool,
    /// Snapshot of all view rectangles on the page when the drag started.
    pub rects: Vec<R>,
    /// Snapshot of each view's group membership when the drag started.
    pub groups: Vec<Vec<usize>>,
    /// Snapshot of the page drawing area when the drag started.
    pub area: R,
    /// Original rectangles of the views currently moving (either `[view]` or the whole group).
    pub moving_rects: Vec<R>,
}

/// World-space rectangle of the top-left move handle tab of a view.
pub(super) fn handle_rect_world(r: R, zoom: f32) -> R {
    let z = zoom.max(0.01);
    let (w, h) = (HANDLE_W / z, HANDLE_H / z);
    R::from_points(p(r.min.x, r.min.y - h), p(r.min.x + w, r.min.y))
}

/// World-space rectangle of the title/handle strip directly above a view.
fn title_band_world(r: R, zoom: f32) -> R {
    let z = zoom.max(0.01);
    let w = HANDLE_W / z;
    let h = 6.0_f32.max(HANDLE_H / z);
    R::from_points(p(r.min.x, r.min.y - h), p(r.max.x.max(r.min.x + w), r.min.y))
}

fn is_views_page(kind: PageKind) -> bool {
    matches!(kind, PageKind::Mounting(_) | PageKind::Model(_))
}

/// The views of a mounting layout page to change, those of the automatic places as they stand now.
fn views_mut<'a>(prj: &'a mut CopyOnWrite<'_>, page_i: usize) -> &'a mut Vec<FaceView> {
    if prj.pages[page_i].mounting_views.is_empty() {
        let views = render::mounting_views(prj, page_i);
        prj.write().pages[page_i].mounting_views = views;
    }
    &mut prj.write().pages[page_i].mounting_views
}

/// The views of a 3D model view page to change, those of the automatic places as they stand now.
fn model_views_mut<'a>(prj: &'a mut CopyOnWrite<'_>, page_i: usize) -> &'a mut Vec<ViewPlace> {
    if prj.pages[page_i].model.placed.is_empty() {
        let views = model_views::model_views(prj, page_i);
        prj.write().pages[page_i].model.placed = views;
    }
    &mut prj.write().pages[page_i].model.placed
}

enum PlacedDim<'a> {
    Face(face_dims::Placed<'a>),
    Model(model_dims::Placed),
}

impl<'a> PlacedDim<'a> {
    fn all(prj: &'a Project, page_i: usize) -> Vec<Option<PlacedDim<'a>>> {
        match prj.pages.get(page_i).map(|p| p.kind) {
            Some(PageKind::Mounting(_)) => face_dims::all_placed(prj, page_i).into_iter().map(|v| v.map(PlacedDim::Face)).collect(),
            Some(PageKind::Model(_)) => model_dims::all_placed(prj, page_i).into_iter().map(|v| v.map(PlacedDim::Model)).collect(),
            _ => Vec::new(),
        }
    }

    fn one(prj: &'a Project, page_i: usize, n: usize) -> Option<PlacedDim<'a>> {
        match prj.pages.get(page_i).map(|p| p.kind) {
            Some(PageKind::Mounting(_)) => face_dims::placed(prj, page_i, n).map(PlacedDim::Face),
            Some(PageKind::Model(_)) => model_dims::placed(prj, page_i, n).map(PlacedDim::Model),
            _ => None,
        }
    }

    fn to_page(&self, q: [f32; 2]) -> P {
        match self {
            PlacedDim::Face(v) => v.to_page(q),
            PlacedDim::Model(v) => v.to_page(q),
        }
    }

    fn snap(&self, q: P, tol: f32) -> ([f32; 2], Option<SnapKind>) {
        match self {
            PlacedDim::Face(v) => v.snap(q, tol),
            PlacedDim::Model(v) => v.snap(q, tol),
        }
    }

    fn through(&self, a: [f32; 2], b: [f32; 2], q: P) -> FaceDim {
        match self {
            PlacedDim::Face(v) => v.through(a, b, q),
            PlacedDim::Model(v) => v.through(a, b, q),
        }
    }

    fn dimension(&self, dim: &FaceDim) -> Dimension {
        match self {
            PlacedDim::Face(v) => v.dimension(dim),
            PlacedDim::Model(v) => v.dimension(dim),
        }
    }

    fn dims(&self) -> Vec<(DimRef, FaceDim)> {
        match self {
            PlacedDim::Face(v) => v.dims(),
            PlacedDim::Model(v) => v.dims(),
        }
    }

    fn hit(&self, q: P, tol: f32) -> Option<DimRef> {
        match self {
            PlacedDim::Face(v) => v.hit(q, tol),
            PlacedDim::Model(v) => v.hit(q, tol),
        }
    }

    fn own_dim(&self, i: usize) -> Option<&FaceDim> {
        match self {
            PlacedDim::Face(v) => v.view.dims.get(i),
            PlacedDim::Model(v) => v.view.dims.get(i),
        }
    }
}

enum DimEdit {
    Face(usize, FaceView),
    Model(usize, ViewPlace),
}

fn outline(r: R) -> Vec<P> {
    vec![r.min, p(r.max.x, r.min.y), r.max, p(r.min.x, r.max.y), r.min]
}

impl Editor {
    /// The views of a mounting layout or 3D model view page are dragged with the select tool
    /// in whole millimetres, those of an enclosure together, with Shift one alone, with Alt
    /// without lining up. The view under the pointer is outlined.
    pub(super) fn placed_views(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect, prj: &mut CopyOnWrite<'_>, page_i: usize, world: Option<P>) {
        self.view_guides.clear();
        self.view_snap = None;
        self.view_cursor = None;
        self.view_handles.clear();
        let page = &prj.pages[page_i];
        let (id, open) = (page.id, is_views_page(page.kind) && !page.locked && !self.read_only && self.tool == Tool::Select);
        let down = ui.input(|i| i.pointer.button_down(PointerButton::Primary));
        let esc = ui.input(|i| i.key_pressed(Key::Escape));
        if !open || self.view_drag.as_ref().is_some_and(|d| d.page != id) {
            (self.view_drag, self.legend_drag) = (None, None);
        } else if esc && self.view_drag.is_some() {
            self.view_drag = None;
            self.mark_views(prj, page_i, None, world, None);
            return;
        } else if !down {
            self.legend_drag = None;
            if let Some(mut drag) = self.view_drag.take() {
                if drag.view < drag.rects.len() {
                    if let Some(q) = world {
                        self.update_view_drag(ui, &mut drag, q);
                    }
                    self.commit_view_drag(prj, page_i, &drag);
                }
                self.view_guides.clear();
            }
        } else if let Some(mut drag) = self.view_drag.take() {
            // Active drag fast path: update the ghost frame purely from the drag snapshot without
            // re-querying project geometry, view rects or dimension caches on every pointer move.
            self.view_cursor = Some(CursorIcon::Grabbing);
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if drag.view < drag.rects.len() {
                if let Some(q) = world {
                    self.update_view_drag(ui, &mut drag, q);
                }
                self.view_drag = Some(drag);
            }
            return;
        }
        if !open || self.selected_view(prj, page_i).is_none() {
            (self.view_measure, self.view_dim_drag, self.view_dim_end, self.view_region) = (None, None, None, None);
        }
        if !open {
            return;
        }
        if self.view_measure.is_some() {
            self.take_view_dimension(ui, resp, rect, prj, page_i, world);
            return;
        }
        if self.view_region.is_some() {
            self.draw_region(ui, resp, rect, prj, page_i, world);
            return;
        }
        // A text or a graphic over the views comes first, and what is dragged of it stays.
        let pressed = ui.input(|i| i.pointer.press_origin()).map(|s| self.s2w(rect, s));
        let starts = resp.drag_started_by(PointerButton::Primary);
        let clicks = resp.clicked_by(PointerButton::Primary) || resp.secondary_clicked();
        let free = self.view_drag.is_none() && self.legend_drag.is_none() && self.view_dim_drag.is_none() && self.view_dim_end.is_none();
        let drawn = |q: P| self.hit_for_action(prj, page_i, q).is_some() || self.grip_hit(prj, page_i, q).is_some() || self.turn_handle(prj, page_i, rect).is_some_and(|(_, h, _)| h.distance(self.w2s(rect, q)) <= super::TURN_HANDLE_HIT);
        let on = if starts { pressed.or(world) } else { world };
        if free && (!matches!(self.drag, super::Drag::None) || on.is_some_and(drawn)) {
            if starts || clicks {
                self.select_view(None);
            }
            self.mark_views(prj, page_i, None, world, None);
            return;
        }
        if self.view_dimensions(ui, resp, rect, prj, page_i, world) {
            self.mark_views(prj, page_i, None, world, None);
            return;
        }
        let rects = render::placed_view_rects(prj, page_i);
        let selected_now = self.selected_view(prj, page_i);
        let zoom = self.zoom;
        // The last one is drawn on top; a view body wins over another view's title/handle strip.
        let at = |q: P| {
            rects
                .iter()
                .rposition(|r| r.contains(q))
                .or_else(|| selected_now.filter(|&n| n < rects.len() && handle_rect_world(rects[n], zoom).contains(q)))
                .or_else(|| rects.iter().rposition(|r| title_band_world(*r, zoom).contains(q)))
        };
        if starts {
            if let Some((n, origin)) = pressed.or(world).and_then(|q| at(q).map(|n| (n, q))) {
                let is_model = matches!(prj.pages[page_i].kind, PageKind::Model(_));
                let (from, groups): ([f32; 2], Vec<Vec<usize>>) = if is_model {
                    let views = model_views::model_views(prj, page_i);
                    let groups = (0..views.len()).map(|i| ViewPlace::group(&views, i)).collect();
                    (views[n].at_value(), groups)
                } else {
                    let views = render::mounting_views(prj, page_i);
                    let groups = (0..views.len()).map(|i| FaceView::group(&views, i)).collect();
                    (views[n].at, groups)
                };
                let (alone, no_snap) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt));
                let moved = if alone { vec![n] } else { groups[n].clone() };
                let moving_rects = moved.iter().map(|&i| rects[i]).collect();
                let area = openecraft_core::frame::of_page(prj, page_i).area();
                self.view_drag = Some(ViewDrag {
                    page: id,
                    view: n,
                    grab_origin: origin,
                    grabbed: origin - rects[n].center(),
                    from,
                    to: from,
                    moved_far: false,
                    alone,
                    free: no_snap,
                    rects: rects.clone(),
                    groups,
                    area,
                    moving_rects,
                });
                self.select_view(Some((id, n)));
            }
        }
        if self.view_drag.is_none() && self.drag_legend(ui, resp, rect, prj, page_i, world, &rects) {
            self.mark_views(prj, page_i, None, world, Some(&rects));
            return;
        }
        if clicks {
            let more = ui.input(|i| i.modifiers.command) && resp.clicked_by(PointerButton::Primary);
            match world.and_then(at) {
                Some(n) if more => self.toggle_item(prj, page_i, (n, None)),
                None if more => {}
                // The context menu is for all of them.
                Some(n) if resp.secondary_clicked() && self.selected_items(prj, page_i).contains(&(n, None)) => {}
                on => self.select_view(on.map(|n| (id, n))),
            }
        }
        let shown = if let Some(mut drag) = self.view_drag.take() {
            if drag.view < drag.rects.len() {
                self.view_cursor = Some(CursorIcon::Grabbing);
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                if let Some(q) = world {
                    self.update_view_drag(ui, &mut drag, q);
                }
                let n = drag.view;
                self.view_drag = Some(drag);
                Some(n)
            } else {
                None
            }
        } else if let Some(q) = world {
            at(q).inspect(|_| {
                let icon = if down && pressed.and_then(at).is_some() { CursorIcon::Grabbing } else { CursorIcon::Grab };
                self.view_cursor = Some(icon);
                ui.ctx().set_cursor_icon(icon);
            })
        } else {
            None
        };
        self.mark_views(prj, page_i, shown, world, Some(&rects));
    }

    /// Outlines the view selected and the one under the pointer, and collects their move handles.
    fn mark_views(&mut self, prj: &Project, page_i: usize, under: Option<usize>, world: Option<P>, known_rects: Option<&[R]>) {
        if self.view_drag.is_some() {
            return;
        }
        let selected = self.selected_view(prj, page_i).filter(|_| self.view_dim_selected.is_none());
        let owned;
        let rects = match known_rects {
            Some(r) => r,
            None => {
                owned = render::placed_view_rects(prj, page_i);
                &owned
            }
        };
        let others: Vec<_> = self.selected_items(prj, page_i).into_iter().skip(1).filter(|(_, dim)| dim.is_none()).map(|(n, _)| (Some(n), true)).collect();
        let under = under.filter(|n| Some(*n) != selected && !others.contains(&(Some(*n), true)));
        for (n, strong) in others.into_iter().chain([(selected, true), (under, false)]) {
            if let Some(r) = n.and_then(|n| rects.get(n)) {
                self.plan_marks.push((outline(*r), 0.0, strong));
                let hovered = world.is_some_and(|q| handle_rect_world(*r, self.zoom).contains(q));
                self.view_handles.push((*r, strong, hovered));
            }
        }
    }

    /// Updates the in-memory ghost position and alignment guides while dragging a view without writing the project.
    fn update_view_drag(&mut self, ui: &egui::Ui, drag: &mut ViewDrag, q: P) {
        let (alone, free) = ui.input(|i| (i.modifiers.shift, i.modifiers.alt));
        let len = drag.rects.len();
        let group = &drag.groups[drag.view];
        let moved: Vec<usize> = if alone { vec![drag.view] } else { group.clone() };
        let by = q - drag.grabbed - drag.rects[drag.view].center();
        let mut to = [(drag.from[0] + by.x).round(), (drag.from[1] + by.y).round()];
        let step = p(to[0] - drag.from[0], to[1] - drag.from[1]);
        let shifted = |r: R| R::from_points(r.min + step, r.max + step);
        let own = shifted(drag.rects[drag.view]);
        let boxed = around(moved.iter().map(|i| shifted(drag.rects[*i]))).unwrap_or(own);
        if !free {
            let mut pairs = Vec::new();
            if alone && group.len() > 1 {
                pairs.extend(around(group.iter().filter(|i| **i != drag.view).map(|i| drag.rects[*i])).map(|to| Pair { moving: own, to, on: On::Middle }));
            } else {
                let inset = p(PAGE_MARGIN, PAGE_MARGIN);
                pairs.push(Pair { moving: boxed, to: R::from_points(drag.area.min + inset, drag.area.max - inset), on: On::Inside });
            }
            for i in (0..len).filter(|i| !moved.contains(i)) {
                pairs.push(Pair { moving: own, to: drag.rects[i], on: On::All });
                let other = &drag.groups[i];
                if !alone && other[0] == i {
                    pairs.extend(around(other.iter().map(|i| drag.rects[*i])).map(|to| Pair { moving: boxed, to, on: On::Middle }));
                }
            }
            let (on, guides) = aligned(&pairs, 6.0 / self.zoom);
            to = [to[0] + on.x, to[1] + on.y].map(|v| (v * 100.0).round() / 100.0);
            self.view_guides = guides;
            if moved.len() > 1 {
                let c = outline(R::from_points(boxed.min + on, boxed.max + on));
                self.view_guides.extend(c.windows(2).map(|s| Guide { line: [s[0], s[1]], middle: true }));
            }
        }
        drag.alone = alone;
        drag.free = free;
        drag.moving_rects = moved.iter().map(|&i| drag.rects[i]).collect();
        if by.x.abs() >= 0.5 || by.y.abs() >= 0.5 {
            drag.moved_far = true;
        }
        drag.to = if drag.moved_far { to } else { drag.from };
    }

    /// Commits a finished view drag to the project once on pointer release.
    fn commit_view_drag(&mut self, prj: &mut CopyOnWrite<'_>, page_i: usize, drag: &ViewDrag) {
        if !drag.moved_far || drag.to == drag.from {
            return;
        }
        let delta = [drag.to[0] - drag.from[0], drag.to[1] - drag.from[1]];
        if matches!(prj.pages[page_i].kind, PageKind::Model(_)) {
            let defaults = prj.pages[page_i].model.defaults.clone();
            let views = model_views_mut(prj, page_i);
            if drag.view < views.len() {
                if drag.alone {
                    ViewPlace::move_alone(&defaults, views, drag.view, drag.to);
                } else {
                    ViewPlace::move_by(views, drag.view, delta);
                }
            }
        } else {
            let defaults = prj.pages[page_i].mounting_defaults.clone();
            let views = views_mut(prj, page_i);
            if drag.view < views.len() {
                if drag.alone {
                    FaceView::move_alone(&defaults, views, drag.view, drag.to);
                } else {
                    FaceView::move_by(views, drag.view, delta);
                }
            }
        }
    }

    /// Moves the selected view by `step` mm via keyboard arrow keys (with its group, or alone with Shift).
    pub(super) fn nudge_selected_view(&mut self, prj: &mut CopyOnWrite<'_>, page_i: usize, step: P, alone: bool) {
        if step.x == 0.0 && step.y == 0.0 {
            return;
        }
        let Some(n) = self.selected_view(prj, page_i) else { return };
        if matches!(prj.pages[page_i].kind, PageKind::Model(_)) {
            let defaults = prj.pages[page_i].model.defaults.clone();
            let views = model_views_mut(prj, page_i);
            if n < views.len() {
                let from = views[n].at_value();
                if alone {
                    ViewPlace::move_alone(&defaults, views, n, [from[0] + step.x, from[1] + step.y]);
                } else {
                    ViewPlace::move_by(views, n, [step.x, step.y]);
                }
            }
        } else {
            let defaults = prj.pages[page_i].mounting_defaults.clone();
            let views = views_mut(prj, page_i);
            if n < views.len() {
                let from = views[n].at;
                if alone {
                    FaceView::move_alone(&defaults, views, n, [from[0] + step.x, from[1] + step.y]);
                } else {
                    FaceView::move_by(views, n, [step.x, step.y]);
                }
            }
        }
    }

    /// Drags the legend of the page where no view covers it; whether the pointer is on it.
    #[allow(clippy::too_many_arguments)]
    fn drag_legend(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect, prj: &mut CopyOnWrite<'_>, page_i: usize, world: Option<P>, views: &[R]) -> bool {
        let Some(q) = world.filter(|q| self.legend_drag.is_some() || !views.iter().any(|r| r.contains(*q))) else { return false };
        let Some((at, area)) = render::placed_legend(prj, page_i) else { return false };
        if resp.drag_started_by(PointerButton::Primary) {
            let pressed = ui.input(|i| i.pointer.press_origin()).map_or(q, |s| self.s2w(rect, s));
            self.legend_drag = area.contains(pressed).then_some(pressed - area.min);
        }
        if self.legend_drag.is_none() && !area.contains(q) {
            return false;
        }
        let icon = if self.legend_drag.is_some() { CursorIcon::Grabbing } else { CursorIcon::Grab };
        self.view_cursor = Some(icon);
        ui.ctx().set_cursor_icon(icon);
        self.plan_marks.push((outline(area), 0.0, false));
        if let Some(grabbed) = self.legend_drag.filter(|_| resp.dragged_by(PointerButton::Primary)) {
            let by = q - grabbed - area.min;
            let to = [(at[0] + by.x).round().max(0.0), (at[1] + by.y).round().max(0.0)];
            if (by.x.abs() >= 0.5 || by.y.abs() >= 0.5) && to != at {
                prj.write().pages[page_i].tag_legend_at = Some(to);
            }
        }
        true
    }

    /// Selects a dimension by a click, drags its line or, once selected, its ends; whether the pointer is on one.
    fn view_dimensions(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect, prj: &mut CopyOnWrite<'_>, page_i: usize, world: Option<P>) -> bool {
        if !ui.input(|i| i.pointer.button_down(PointerButton::Primary)) {
            (self.view_dim_drag, self.view_dim_end) = (None, None);
        }
        if self.view_drag.is_some() || self.legend_drag.is_some() {
            return false;
        }
        let pressed = ui.input(|i| i.pointer.press_origin()).map(|s| self.s2w(rect, s));
        let (tol, free) = (6.0 / self.zoom, ui.input(|i| i.modifiers.alt));
        let id = prj.pages[page_i].id;
        let changed: Option<DimEdit> = {
            let placed = PlacedDim::all(prj, page_i);
            let hit = |q: P| placed.iter().enumerate().rev().find_map(|(n, v)| v.as_ref()?.hit(q, tol).map(|dim| (n, dim)));
            let end = |of: Option<(usize, DimRef)>, q: P| {
                let (n, DimRef::Own(i)) = of? else { return None };
                let view = placed.get(n)?.as_ref()?;
                let dim = view.own_dim(i)?;
                [dim.a, dim.b].iter().position(|a| view.to_page(*a).dist(q) <= tol).map(|second| (i, second == 1))
            };
            let mut selected = self.selected_dimension(prj, page_i);
            if let (true, Some(q)) = (resp.drag_started_by(PointerButton::Primary), pressed.or(world)) {
                self.view_dim_end = end(selected, q);
                if let (None, Some((n, dim))) = (self.view_dim_end, hit(q)) {
                    self.select_view(Some((id, n)));
                    (self.view_dim_selected, self.view_dim_drag) = (Some(dim), Some(dim));
                }
            }
            let under = world.and_then(hit);
            if resp.clicked_by(PointerButton::Primary) || resp.secondary_clicked() {
                let more = ui.input(|i| i.modifiers.command) && resp.clicked_by(PointerButton::Primary);
                match under {
                    Some((n, dim)) if more => self.toggle_item(prj, page_i, (n, Some(dim))),
                    Some((n, dim)) if resp.secondary_clicked() && self.selected_items(prj, page_i).contains(&(n, Some(dim))) => {}
                    Some((n, dim)) => {
                        self.select_view(Some((id, n)));
                        self.view_dim_selected = Some(dim);
                    }
                    None if more => {}
                    None => self.view_dim_selected = None,
                }
            }
            selected = self.selected_dimension(prj, page_i).or(selected.filter(|_| self.view_dim_end.is_some()));
            let others: Vec<_> = self.selected_items(prj, page_i).into_iter().skip(1).filter_map(|(n, dim)| Some((Some((n, dim?)), true))).collect();
            for (of, strong) in others.into_iter().chain([(selected, true), (under.filter(|u| Some(*u) != selected), false)]) {
                let Some((view, (_, dim))) = of.and_then(|(n, dim)| {
                    let v = placed.get(n)?.as_ref()?;
                    Some((v, view_dim(v, dim)?))
                }) else {
                    continue;
                };
                let line = graphics::dim_geom(&view.dimension(&dim)).line;
                self.plan_marks.push((vec![line.0, line.1], 0.0, strong));
                if strong && matches!(of, Some((_, DimRef::Own(_)))) {
                    self.plan_marks.extend([dim.a, dim.b].map(|a| (vec![view.to_page(a)], 0.0, true)));
                }
            }
            let on_end = world.and_then(|q| end(selected, q)).is_some();
            let busy = self.view_dim_drag.is_some() || self.view_dim_end.is_some();
            if !busy && under.is_none() && !on_end {
                return false;
            }
            let icon = if on_end || self.view_dim_end.is_some() { CursorIcon::Crosshair } else { CursorIcon::Move };
            self.view_cursor = Some(icon);
            ui.ctx().set_cursor_icon(icon);
            let (Some((n, _)), Some(q), true) = (selected, world, busy && resp.dragged_by(PointerButton::Primary)) else { return true };
            let Some(view) = placed.get(n).and_then(Option::as_ref) else { return true };
            match view {
                PlacedDim::Face(v) => {
                    let mut next = v.view.clone();
                    if let Some((i, second)) = self.view_dim_end {
                        let (to, kind) = v.snap(q, if free { 0.0 } else { tol });
                        self.view_snap = kind.map(|kind| (v.to_page(to), kind));
                        v.move_end(&mut next, i, second, to);
                    } else if let Some(dim) = self.view_dim_drag {
                        v.move_line(&mut next, dim, q);
                    }
                    (next != v.view).then_some(DimEdit::Face(n, next))
                }
                PlacedDim::Model(v) => {
                    let mut next = v.view.clone();
                    if let Some((i, second)) = self.view_dim_end {
                        let (to, kind) = v.snap(q, if free { 0.0 } else { tol });
                        self.view_snap = kind.map(|kind| (v.to_page(to), kind));
                        v.move_end(&mut next, i, second, to);
                    } else if let Some(dim) = self.view_dim_drag {
                        v.move_line(&mut next, dim, q);
                    }
                    (next != v.view).then_some(DimEdit::Model(n, next))
                }
            }
        };
        match changed {
            Some(DimEdit::Face(n, next)) => views_mut(prj, page_i)[n] = next,
            Some(DimEdit::Model(n, next)) => model_views_mut(prj, page_i)[n] = next,
            None => {}
        }
        true
    }

    /// Starts to draw a region of the view selected, for a detail (`detail`) or for the view itself, or ends it.
    pub fn pick_region(&mut self, prj: &Project, page_i: usize, detail: bool) {
        let starts = self.view_region.is_none_or(|(of, _)| of != detail) && self.selected_view(prj, page_i).is_some();
        self.view_region = starts.then_some((detail, None));
        self.view_measure = None;
    }

    /// Whether a region is drawn now: for a detail (true) or for the view itself.
    pub fn picks_region(&self) -> Option<bool> {
        self.view_region.map(|(detail, _)| detail)
    }

    /// Takes a region of the view selected, dragged from corner to corner.
    fn draw_region(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect, prj: &mut CopyOnWrite<'_>, page_i: usize, world: Option<P>) {
        let (Some(n), Some((detail, mut from))) = (self.selected_view(prj, page_i), self.view_region) else { return };
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.view_region = None;
            return;
        }
        let tol = if ui.input(|i| i.modifiers.alt) { 0.0 } else { 6.0 / self.zoom };
        let pressed = ui.input(|i| i.pointer.press_origin()).map(|s| self.s2w(rect, s));
        let mut made = None;
        {
            let Some(view) = PlacedDim::one(prj, page_i, n) else { return };
            self.view_cursor = Some(CursorIcon::Crosshair);
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            if resp.drag_started_by(PointerButton::Primary) {
                from = pressed.or(world).map(|q| view.snap(q, tol).0);
            }
            if let Some(q) = world {
                let (b, kind) = view.snap(q, tol);
                self.view_snap = kind.map(|kind| (view.to_page(b), kind));
                if let Some(a) = from {
                    let r = R::from_points(view.to_page(a), view.to_page(b));
                    self.plan_marks.push((outline(r), 0.0, true));
                    if resp.drag_stopped_by(PointerButton::Primary) {
                        // A slip of the pointer is no region.
                        if r.width() >= 2.0 && r.height() >= 2.0 {
                            made = Some([a[0].min(b[0]), a[1].min(b[1]), (a[0] - b[0]).abs(), (a[1] - b[1]).abs()]);
                        }
                        from = None;
                    }
                }
            }
        }
        self.view_region = Some((detail, from));
        let Some(region) = made else { return };
        self.view_region = None;
        if matches!(prj.pages[page_i].kind, PageKind::Model(_)) {
            if !detail {
                model_views_mut(prj, page_i)[n].region = Some(region);
            } else if let Some(view) = model_views::detail_view(prj, page_i, n, region) {
                let views = model_views_mut(prj, page_i);
                views.push(view);
                let last = views.len() - 1;
                self.select_view(Some((prj.pages[page_i].id, last)));
            }
        } else if !detail {
            views_mut(prj, page_i)[n].region = Some(region);
        } else if let Some(view) = render::detail_view(prj, page_i, n, region) {
            let views = views_mut(prj, page_i);
            views.push(view);
            let last = views.len() - 1;
            self.select_view(Some((prj.pages[page_i].id, last)));
        }
    }

    /// Starts to dimension the view selected on the mounting layout or 3D model view page `page_i`, or ends it.
    pub fn measure_view(&mut self, prj: &Project, page_i: usize) {
        self.view_measure = (self.view_measure.is_none() && self.selected_view(prj, page_i).is_some()).then(Vec::new);
        (self.view_region, self.view_dim_selected) = (None, None);
    }

    /// Whether a view gets dimensions now.
    pub fn measures_view(&self) -> bool {
        self.view_measure.is_some()
    }

    /// Takes the points of a dimension, by clicks or by dragging from one to the other, then the place of its line.
    fn take_view_dimension(&mut self, ui: &egui::Ui, resp: &egui::Response, rect: Rect, prj: &mut CopyOnWrite<'_>, page_i: usize, world: Option<P>) {
        let Some(n) = self.selected_view(prj, page_i) else { return };
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            // The first one drops the points taken, the next one ends it.
            self.view_measure = self.view_measure.take().filter(|taken| !taken.is_empty()).map(|_| Vec::new());
            return;
        }
        let tol = if ui.input(|i| i.modifiers.alt) { 0.0 } else { 8.0 / self.zoom };
        let pressed = ui.input(|i| i.pointer.press_origin()).map(|s| self.s2w(rect, s));
        let mut made = None;
        {
            let Some(view) = PlacedDim::one(prj, page_i, n) else { return };
            let Some(taken) = &mut self.view_measure else { return };
            if resp.drag_started_by(PointerButton::Primary) && taken.is_empty() {
                taken.extend(pressed.or(world).map(|q| view.snap(q, tol).0));
            }
            let Some(q) = world else { return };
            self.view_cursor = Some(CursorIcon::Crosshair);
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            let (at, kind) = view.snap(q, tol);
            match taken[..] {
                [a, b] => {
                    let dim = view.through(a, b, q);
                    let g = graphics::dim_geom(&view.dimension(&dim));
                    self.plan_marks.push((vec![g.line.0, g.line.1], 0.0, true));
                    self.plan_marks.extend(g.ext.into_iter().map(|(a, b)| (vec![a, b], 0.0, false)));
                    if resp.clicked_by(PointerButton::Primary) || resp.drag_stopped_by(PointerButton::Primary) {
                        made = Some(dim);
                    }
                }
                _ => {
                    match kind {
                        Some(kind) => self.view_snap = Some((view.to_page(at), kind)),
                        None => self.plan_marks.push((vec![view.to_page(at)], 0.0, true)),
                    }
                    if let Some(a) = taken.first() {
                        self.plan_marks.push((vec![view.to_page(*a), view.to_page(at)], 0.0, false));
                    }
                    let ends = resp.clicked_by(PointerButton::Primary) || resp.drag_stopped_by(PointerButton::Primary);
                    if ends && taken.first() != Some(&at) {
                        taken.push(at);
                    }
                }
            }
        }
        if let Some(dim) = made {
            if matches!(prj.pages[page_i].kind, PageKind::Model(_)) {
                model_views_mut(prj, page_i)[n].dims.push(dim);
            } else {
                views_mut(prj, page_i)[n].dims.push(dim);
            }
            self.view_measure = Some(Vec::new());
        }
    }

    /// Selects a view (page id and number) or none; no dimension is selected then.
    pub fn select_view(&mut self, view: Option<(u64, usize)>) {
        if view.is_some() {
            self.selection.clear();
        }
        (self.view_selected, self.view_dim_selected) = (view, None);
        self.view_more.clear();
    }

    /// Selects views, or dimensions with the numbers of their views, of the page `page`; the first is the one whose
    /// settings are shown.
    pub fn select_view_items(&mut self, page: u64, items: &[(usize, Option<DimRef>)]) {
        self.select_view(items.first().map(|(n, _)| (page, *n)));
        self.view_dim_selected = items.first().and_then(|(_, dim)| *dim);
        self.view_more = items.iter().skip(1).copied().collect();
    }

    /// Takes a view or a dimension into the selection, as its first, or out of it. Views and dimensions are not
    /// selected together.
    fn toggle_item(&mut self, prj: &Project, page_i: usize, item: (usize, Option<DimRef>)) {
        let mut items = self.selected_items(prj, page_i);
        items.retain(|i| i.1.is_some() == item.1.is_some());
        match items.iter().position(|i| *i == item) {
            Some(at) => {
                items.remove(at);
            }
            None => items.insert(0, item),
        }
        self.select_view_items(prj.pages[page_i].id, &items);
    }

    /// The views, or the dimensions with the numbers of their views, selected on the mounting layout
    /// or 3D model view page `page_i`; the one clicked last comes first.
    pub fn selected_items(&self, prj: &Project, page_i: usize) -> Vec<(usize, Option<DimRef>)> {
        let Some(n) = self.selected_view(prj, page_i) else { return Vec::new() };
        let main = (n, self.selected_dimension(prj, page_i).map(|(_, dim)| dim));
        if self.view_more.is_empty() {
            return vec![main];
        }
        if matches!(prj.pages[page_i].kind, PageKind::Model(_)) {
            let (views, page) = (model_views::model_views(prj, page_i), &prj.pages[page_i].model.defaults);
            let there = |(n, dim): &(usize, Option<DimRef>)| {
                dim.is_some() == main.1.is_some() && views.get(*n).is_some_and(|v| dim.is_none_or(|dim| has_model_dim(&page.applied_model(v), dim)))
            };
            return std::iter::once(main).chain(self.view_more.iter().copied().filter(there)).collect();
        }
        let (views, page) = (render::mounting_views(prj, page_i), &prj.pages[page_i].mounting_defaults);
        let there = |(n, dim): &(usize, Option<DimRef>)| {
            dim.is_some() == main.1.is_some() && views.get(*n).is_some_and(|v| dim.is_none_or(|dim| has_dim(&page.applied(v), dim)))
        };
        std::iter::once(main).chain(self.view_more.iter().copied().filter(there)).collect()
    }

    /// The number of the view selected on the mounting layout or 3D model view page `page_i`.
    pub fn selected_view(&self, prj: &Project, page_i: usize) -> Option<usize> {
        let page = prj.pages.get(page_i)?;
        let (_, n) = self.view_selected.filter(|(of, _)| *of == page.id && is_views_page(page.kind))?;
        let there = match page.kind {
            PageKind::Mounting(_) => {
                if page.mounting_views.is_empty() { render::mounting_views(prj, page_i).len() } else { page.mounting_views.len() }
            }
            PageKind::Model(_) => {
                if page.model.placed.is_empty() { model_views::model_views(prj, page_i).len() } else { page.model.placed.len() }
            }
            _ => 0,
        };
        (n < there).then_some(n)
    }

    /// The dimension selected on the mounting layout or 3D model view page `page_i`, with the number of its view.
    pub fn selected_dimension(&self, prj: &Project, page_i: usize) -> Option<(usize, DimRef)> {
        let (n, dim) = (self.selected_view(prj, page_i)?, self.view_dim_selected?);
        if matches!(prj.pages[page_i].kind, PageKind::Model(_)) {
            let view = prj.pages[page_i].model.defaults.applied_model(&model_views::model_views(prj, page_i).swap_remove(n));
            return has_model_dim(&view, dim).then_some((n, dim));
        }
        let view = prj.pages[page_i].mounting_defaults.applied(&render::mounting_views(prj, page_i).swap_remove(n));
        has_dim(&view, dim).then_some((n, dim))
    }

    /// The views of the mounting layout page `page_i` without the dimensions or the views selected; none where nothing of them is
    /// selected. Without a view the page has its automatic places again.
    pub fn views_without_selected(&self, prj: &Project, page_i: usize) -> Option<Vec<FaceView>> {
        if !matches!(prj.pages.get(page_i).map(|p| p.kind), Some(PageKind::Mounting(_))) {
            return None;
        }
        let mut items = self.selected_items(prj, page_i);
        if items.is_empty() {
            return None;
        }
        let mut views = render::mounting_views(prj, page_i);
        // From the last one, so that the numbers of the others stay.
        items.sort_by_key(|(n, dim)| std::cmp::Reverse((*n, if let Some(DimRef::Own(i)) = dim { *i } else { 0 })));
        for (n, dim) in items {
            match dim {
                Some(dim) => views[n].remove_dim(dim),
                None => {
                    views.remove(n);
                }
            }
        }
        Some(views)
    }

    /// The views of the 3D model view page `page_i` without the dimensions or the views selected; none where nothing of them is
    /// selected. Without a view the page has its automatic places again.
    pub fn model_views_without_selected(&self, prj: &Project, page_i: usize) -> Option<Vec<ViewPlace>> {
        if !matches!(prj.pages.get(page_i).map(|p| p.kind), Some(PageKind::Model(_))) {
            return None;
        }
        let mut items = self.selected_items(prj, page_i);
        if items.is_empty() {
            return None;
        }
        let mut views = model_views::model_views(prj, page_i);
        items.sort_by_key(|(n, dim)| std::cmp::Reverse((*n, if let Some(DimRef::Own(i)) = dim { *i } else { 0 })));
        for (n, dim) in items {
            match dim {
                Some(dim) => views[n].remove_dim(dim),
                None => {
                    views.remove(n);
                }
            }
        }
        Some(views)
    }

    /// Deletes the dimension or the view selected; whether there was one.
    pub(super) fn delete_of_views(&mut self, prj: &mut CopyOnWrite<'_>, page_i: usize) -> bool {
        if let Some(views) = self.model_views_without_selected(prj, page_i) {
            prj.write().pages[page_i].model.placed = views;
            self.after_view_deleted();
            return true;
        }
        let Some(views) = self.views_without_selected(prj, page_i) else { return false };
        prj.write().pages[page_i].mounting_views = views;
        self.after_view_deleted();
        true
    }

    /// Selects what is left after the dimension or the view selected is gone.
    pub fn after_view_deleted(&mut self) {
        self.view_more.clear();
        if self.view_dim_selected.take().is_none() {
            self.view_selected = None;
        }
    }
}

/// Whether a mounting layout view, its settings filled in, has the dimension.
fn has_dim(view: &FaceView, dim: DimRef) -> bool {
    match dim {
        DimRef::Width => view.overall && view.overall_width.side != Some(DimSide::None),
        DimRef::Height => view.overall && view.overall_height.side != Some(DimSide::None),
        DimRef::Own(i) => i < view.dims.len(),
    }
}

/// Whether a 3D model view, its settings filled in, has the dimension.
fn has_model_dim(view: &ViewPlace, dim: DimRef) -> bool {
    match dim {
        DimRef::Width => view.overall && view.dir != ViewDir::Iso && view.overall_width.side != Some(DimSide::None),
        DimRef::Height => view.overall && view.dir != ViewDir::Iso && view.overall_height.side != Some(DimSide::None),
        DimRef::Own(i) => i < view.dims.len(),
    }
}

/// Dimension `which` of a view as it is drawn.
fn view_dim(view: &PlacedDim<'_>, which: DimRef) -> Option<(DimRef, FaceDim)> {
    view.dims().into_iter().find(|(of, _)| *of == which)
}
