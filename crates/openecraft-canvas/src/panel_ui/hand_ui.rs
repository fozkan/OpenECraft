//! Laying wires, cables and tubes by hand in the panel layout: the tool that sets control
//! points one after the other on the surfaces of the enclosure, the tool that lets a route
//! follow another one, the control point selected (moved with the arrow keys) and the rays
//! along the axes of the space that go out from a control point and catch the pointer.

use super::routing_ui::{self, ControlDrag, Handle};
use super::{PanelUi, Tool, View};
use crate::commands::Cmd;
use crate::shortcuts::Action;
use egui::{Color32, Key, Painter, Pos2, Rect, Shape, Stroke};
use openecraft_core::analysis::Analysis;
use openecraft_core::engine::CopyOnWrite;
use openecraft_core::geom::{p, P};
use openecraft_core::model::routing3d::{ControlPoint, HandWay, Joint, RouteControl, Surface};
use openecraft_core::model::Project;
use openecraft_core::panel::{self, Face, SitePose};
use openecraft_core::parts::vec3::{dot, sub, V3};
use openecraft_core::routing3d::{self, manual, RoutedItem, RouteKind};
use openecraft_i18n::{tr, tr_fmt};

/// How near (pixels) the pointer is caught by a ray, and how far from the control point the
/// rays begin to catch it.
const CATCH: f32 = 8.0;
const CATCH_FROM: f32 = 14.0;
/// From which angle on (radians) control points are set on the door, and how deep what is mounted
/// on it reaches, mm.
const DOOR_AJAR: f32 = 0.1;
const DOOR_REACH: f32 = 200.0;
/// How far a ray reaches, mm.
const RAY: f32 = 4000.0;
/// Colours of the rays along x, y and z.
const AXES: [Color32; 3] = [Color32::from_rgb(214, 70, 60), Color32::from_rgb(60, 160, 70), Color32::from_rgb(60, 110, 225)];
/// How many steps of the grid an arrow key moves a control point, and with Shift.
const STEP: f32 = 1.0;
const JUMP: f32 = 5.0;
/// How near (mm) to the wall of a cable duct a point on a ray lies in it.
const DUCT_REACH: f32 = 5.0;

/// What the ribbon asked for, done where the project can be changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    Slant,
    Automatic,
}

/// The state of laying routes by hand.
#[derive(Clone, Debug, Default)]
pub(super) struct Hand {
    /// The control point of the route selected that is selected.
    pub marker: Option<usize>,
    /// The next control points go before it: the route is laid from its end.
    back: bool,
    /// The control point selected is the first one set since the tool was chosen: from which end of its stretch the
    /// route is laid follows from it.
    first: bool,
    /// Where the route starts and goes then ([`PanelUi::start_and_target`]).
    from_to: Option<String>,
    /// [`Tool::RouteByHand`] is chosen.
    laying: bool,
    /// The routes laid by hand, and whether from their end: their control points are counted from there, as they were set.
    from_end: std::collections::BTreeMap<String, bool>,
    /// The next stretches run slanted.
    slant: bool,
    /// The points that keep the way the automatic routing gave the route round one added on it
    /// ([`manual::insert_near`]): it is not led on through them from a new one.
    pub kept: Vec<ControlPoint>,
    /// The route last laid by hand or followed, offered to follow.
    leader: Option<String>,
    /// The route that is to follow the one clicked next ([`Tool::FollowRoute`]).
    pub follower: Option<String>,
    /// What the tool that lets routes follow others has done so far.
    pub(super) following: super::follow_ui::Following,
    ask: Option<Ask>,
    /// The points clicked last, for Backspace.
    clicks: Vec<Click>,
}

/// A control point clicked: the points of the route before and after it, with the one selected and the end it was laid
/// from.
#[derive(Clone, Debug)]
struct Click {
    was: (RouteControl, Option<usize>, bool, bool),
    way: Option<HandWay>,
    is: (RouteControl, Option<usize>),
}

/// What a frame of the 3D view gives the tools: how view coordinates come from layout
/// coordinates and the screen from those.
pub(super) struct Space3d<'a> {
    /// Layout to view coordinates, through the enclosure of the control point the rays go out
    /// from.
    pub to_view: &'a dyn Fn(V3) -> V3,
    /// The same through an enclosure, or (`None`) the one shown that the point lies in, and
    /// where it lies on a leaf of its door, with that.
    pub through: &'a dyn Fn(Option<usize>, Option<usize>, V3) -> V3,
    /// How far the doors stand open.
    pub door_angle: f32,
    /// The enclosures shown and where they stand in the view.
    pub shown: &'a [(usize, SitePose)],
    pub screen: &'a dyn Fn(V3) -> Option<(Pos2, f32)>,
    pub eye: V3,
    /// The direction the pointer looks in.
    pub toward: V3,
}

/// How many rays, one per axis, lead out of a control point.
fn rays(on_door: bool) -> usize {
    if on_door { 2 } else { 3 }
}

impl Space3d<'_> {
    /// The enclosure the view point `v` lies in, of those the route `it` runs through and
    /// their line-ups (a cabinet before the room it stands in, otherwise the nearest one),
    /// the point in layout coordinates (door closed), and whether it lies on the open door.
    pub fn hit(&self, prj: &Project, it: &RoutedItem, v: V3) -> Option<(usize, V3, bool)> {
        // (A route that stays on a door runs through none: those of its ends.)
        let own = it.enclosures.iter().copied().chain(it.ends.iter().filter_map(|e| e.enclosure));
        let near: Vec<usize> = own.flat_map(|k| panel::lineup_of(&prj.layout, k).into_iter().chain([k])).collect();
        // How far it lies out of the box; on its outside is in it.
        let out = |l: V3, lo: V3, hi: V3| Some((0..3).map(|a| (lo[a] - l[a]).max(l[a] - hi[a]).max(0.0)).sum::<f32>()).filter(|d| *d >= 1.0).unwrap_or(0.0);
        let of = self.shown.iter().filter(|s| near.contains(&s.0)).flat_map(|&(k, pose)| {
            let (e, l) = (&prj.layout.enclosures[k], pose.local(v));
            let inside = (out(l, [0.0; 3], [e.width, e.height, e.depth]), e.is_room(), false, k, l);
            // The leaves of the door turned back with what is mounted on them.
            let open = self.door_angle > DOOR_AJAR && !e.is_room();
            let leaves = if open { panel::doors::leaves(e) } else { Vec::new() };
            let on_door = leaves.into_iter().map(move |leaf| {
                let l = super::door_unswing(e, &leaf, self.door_angle, l);
                (out(l, [leaf.x, 0.0, e.depth - DOOR_REACH], [leaf.x + leaf.w, e.height, e.depth + DOOR_REACH]), false, true, k, l)
            });
            std::iter::once(inside).chain(on_door)
        });
        let (_, _, door, k, l) = of.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)))?;
        let at = panel::positions(&prj.layout)[k];
        Some((k, [at[0] + l[0], at[1] + prj.layout.enclosures[k].height - l[1], at[2] + l[2]], door))
    }

    /// The control point of the route `it` on the surface at the view point `v`.
    fn surface(&self, prj: &Project, it: &RoutedItem, v: V3) -> Option<ControlPoint> {
        let (k, q, door) = self.hit(prj, it, v)?;
        Some(if door { manual::door_point(prj, k, q) } else { manual::surface_point(prj, k, it.diameter / 2.0, q) })
    }

    /// The control point of the route `it` at `at` (layout coordinates, door closed) on a ray from
    /// one on the leaf `leaf` of the door of the enclosure `k`, where that runs past the hinge of
    /// the open door into the cabinet.
    fn past_hinge(&self, prj: &Project, it: &RoutedItem, (k, leaf): (usize, usize), at: V3) -> Option<ControlPoint> {
        let leaves = panel::doors::leaves(&prj.layout.enclosures[k]);
        let l = leaves.get(leaf).filter(|_| self.door_angle > DOOR_AJAR)?;
        let x = at[0] - panel::positions(&prj.layout)[k][0];
        let beyond = if l.hinge.is_left() { x < l.x } else { x > l.x + l.w };
        let (k, q, _) = self.hit(prj, it, (self.through)(Some(k), Some(leaf), at)).filter(|h| beyond && !h.2)?;
        Some(manual::point_at(prj, k, q, it.diameter / 2.0, manual::ON_SURFACE))
    }

    /// The control point of the route `it` on the open door under the pointer (`under`), where
    /// a ray from one inside the enclosure `k` only meets the air before it (`at`).
    fn onto_door(&self, prj: &Project, it: &RoutedItem, k: usize, at: V3, under: Option<V3>) -> Option<ControlPoint> {
        let (e, l) = (prj.layout.enclosures.get(k)?, sub(at, panel::positions(&prj.layout)[k]));
        let out = (0..3).any(|a| l[a] < -1.0 || l[a] > [e.width, e.height, e.depth][a] + 1.0);
        self.surface(prj, it, under.filter(|_| out && self.door_angle > DOOR_AJAR)?).filter(|p| p.on_door())
    }

    /// The ray along `axis` from `from` as drawn: as far to both sides as it is in front of
    /// the eye.
    fn ray(&self, from: V3, axis: usize, reach: f32) -> Option<[Pos2; 2]> {
        let end = |sign: f32| {
            let mut by = reach;
            while by > 1.0 {
                let mut q = from;
                q[axis] += sign * by;
                if let Some(s) = (self.screen)((self.to_view)(q)) {
                    return Some(s.0);
                }
                by *= 0.6;
            }
            None
        };
        Some([end(-1.0)?, end(1.0)?])
    }

    /// The ray from `from` that catches the pointer: its axis and the point on it nearest
    /// to where the pointer looks. (`on_door`: a control point stays on the face of the door,
    /// no ray leads out of it.)
    pub fn caught(&self, from: V3, on_door: bool, ptr: Pos2) -> Option<(usize, V3)> {
        let origin = (self.screen)((self.to_view)(from))?.0;
        if origin.distance(ptr) < CATCH_FROM {
            return None;
        }
        let near = |axis: usize| {
            let [a, b] = self.ray(from, axis, RAY)?;
            // An axis that looks at the eye has no length on the screen.
            (a.distance(b) > 60.0).then(|| openecraft_core::geom::dist_to_segment(p(ptr.x, ptr.y), p(a.x, a.y), p(b.x, b.y)))
        };
        let (axis, _) = (0..rays(on_door)).filter_map(|k| near(k).filter(|d| *d <= CATCH).map(|d| (k, d))).min_by(|a, b| a.1.total_cmp(&b.1))?;
        let o = (self.to_view)(from);
        let mut q = from;
        q[axis] += 1.0;
        let u = sub((self.to_view)(q), o);
        let w = sub(o, self.eye);
        let b = dot(u, self.toward);
        let along = 1.0 - b * b;
        if along < 1e-3 {
            return None;
        }
        let t = (b * dot(self.toward, w) - dot(u, w)) / along;
        let mut at = from;
        at[axis] += t;
        Some((axis, at))
    }

    fn draw(&self, painter: &Painter, from: V3, on_door: bool, caught: Option<usize>, reach: f32) {
        for (axis, color) in AXES.into_iter().take(rays(on_door)).enumerate() {
            if let Some(ends) = self.ray(from, axis, reach) {
                draw_ray(painter, ends, color, caught == Some(axis));
            }
        }
    }
}

fn draw_ray(painter: &Painter, ends: [Pos2; 2], color: Color32, caught: bool) {
    match caught {
        true => {
            painter.line_segment(ends, Stroke::new(2.0, color));
        }
        false => painter.extend(Shape::dashed_line(&ends, Stroke::new(1.0, color.gamma_multiply(0.6)), 6.0, 5.0)),
    }
}

/// The ray along x (0) or y (1) of the face shown from `from` that catches the pointer (on
/// the screen).
fn caught_2d(from: Pos2, ptr: Pos2) -> Option<usize> {
    let d = ptr - from;
    if d.length() < CATCH_FROM {
        None
    } else if d.y.abs() <= CATCH && d.x.abs() > d.y.abs() {
        Some(0)
    } else if d.x.abs() <= CATCH {
        Some(1)
    } else {
        None
    }
}

/// The axes of a face in which a control point goes onto the grid: along the ray it is on,
/// otherwise both.
fn grid_axes(ray: Option<usize>) -> [bool; 2] {
    [ray != Some(1), ray != Some(0)]
}

/// The front view as the tools need it.
pub(super) struct Front<'a> {
    pub ei: usize,
    pub rect: Rect,
    pub to_plate: &'a dyn Fn(Pos2) -> P,
    pub to_screen: &'a dyn Fn(P) -> Pos2,
}

impl PanelUi {
    /// One of the tools that lay routes by hand is chosen.
    pub(super) fn hand_tool(&self) -> bool {
        matches!(self.tool, Tool::RouteByHand | Tool::FollowRoute | Tool::LayUnder)
    }

    /// The 3D view needs what is under the pointer for a control point.
    pub(super) fn hand_needs_faces(&self) -> bool {
        self.tool == Tool::RouteByHand || self.control_drag.is_some()
    }

    /// Lets the stretch to the control point selected, while laying by hand the next ones, run
    /// slanted, or in right angles again (Layout space › Routing).
    pub fn slant_route(&mut self) {
        self.hand.ask = Some(Ask::Slant);
    }

    /// The route selected is laid by the automatic routing again (Layout space › Routing).
    pub fn route_automatically(&mut self) {
        self.hand.ask = Some(Ask::Automatic);
    }

    /// The ribbon asked for a change that the next frame of the view makes.
    pub fn hand_asks(&self) -> bool {
        self.hand.ask.is_some()
    }

    /// The next stretches laid by hand run slanted.
    pub fn slanting(&self) -> bool {
        self.hand.slant
    }

    /// A wire, cable or tube is selected.
    pub fn route_selected(&self) -> bool {
        self.selected_route.is_some() || self.selected_wire.is_some()
    }

    /// There is a route for the tools that lay them: the one selected, or the one being laid.
    pub fn can_lay(&self) -> bool {
        self.route_selected() || matches!(self.tool, Tool::RouteByHand | Tool::FollowRoute)
    }

    /// A control point is selected.
    pub(super) fn hand_marker(&self) -> bool {
        self.hand.marker.is_some()
    }

    /// Esc: ends the tool; without one the control point is no longer selected.
    pub(super) fn stop_hand(&mut self) {
        if self.hand_tool() {
            self.set_tool(Tool::Select);
        }
        self.hand.marker = None;
    }

    pub(super) fn hand_tool_chosen(&mut self) {
        self.hand.follower = None;
        self.hand.following = Default::default();
        // What was laid stays; laid on later it starts anew, or from the control point selected then.
        if std::mem::replace(&mut self.hand.laying, self.tool == Tool::RouteByHand) {
            self.hand.marker = None;
        }
        self.hand.first = false;
        self.hand.from_to = None;
        if self.tool == Tool::RouteByHand && self.hand.marker.is_none() {
            self.hand.slant = false;
        }
    }

    /// What the next click of the tool chosen does.
    pub(super) fn hand_help(&self, an: &Analysis) -> &'static str {
        match (&self.tool, self.control_key(an).is_some()) {
            (Tool::LayUnder, _) => tr("Click the wire, cable or tube it is to lie under in the cable duct · Esc: stop"),
            (Tool::FollowRoute, _) => self.follow_help(),
            (_, false) => tr("Click a wire, cable or tube"),
            _ if self.hand.marker.is_none() => tr("Click the first point"),
            _ => tr("Click the next point"),
        }
    }

    /// The same with where the route laid by hand starts and goes to.
    pub(super) fn hand_line(&self, an: &Analysis) -> String {
        self.hand.from_to.iter().map(String::as_str).chain([self.hand_help(an)]).collect::<Vec<_>>().join(" · ")
    }

    /// For the status bar: which route the tool lays, what is to be clicked next and its keys.
    /// `None`: another tool.
    pub fn routing_step(&self, an: &Analysis) -> Option<String> {
        let (route, keys) = match self.tool {
            Tool::RouteByHand => (
                match self.control_key(an).and_then(|k| an.routing.item(&k)) {
                    Some(it) => tr_fmt!("Route by hand: {}", it.label),
                    None => tr("Route by hand").to_string(),
                },
                tr("Arrow keys: move the point · Backspace: back · Enter or Esc: finish"),
            ),
            Tool::FollowRoute => (self.follow_title(an), tr("Ctrl+click: this one follows too · Backspace: back · Enter or Esc: finish")),
            _ => return None,
        };
        Some([route, self.hand_line(an), keys.to_string()].join(" · "))
    }

    /// The menu entries of a cable, or a core of it, for where its sheath ends.
    fn strip_menu(&mut self, ui: &mut egui::Ui, prj: &mut CopyOnWrite<'_>, an: &Analysis, menu: &routing_ui::RouteMenu) {
        let Some(it) = an.routing.item(&menu.key) else { return };
        let (cable, end) = match &it.core {
            Some(c) => (c.cable.clone(), c.end),
            None if it.kind == RouteKind::Cable => (it.key.clone(), manual::end_near(prj, it, menu.at)),
            None => return,
        };
        let set = manual::control(&prj.layout, &cable).is_some_and(|c| c.strip[end].is_some());
        let parts = set || an.routing.item(&cable).is_some_and(|c| manual::parts_at(c, end));
        let mut done = None;
        if ui.add_enabled(parts, egui::Button::new(tr("Strip the sheath from here"))).on_hover_text(tr("The cable ends here; from here on its cores run one by one to their connection points, through the slots of the cable ducts too")).clicked() {
            done = Some(manual::joint_at(prj, &an.routing, &menu.key, menu.at).and_then(|p| manual::strip(prj.write(), &an.routing, &cable, end, Some(p))));
        }
        if set && ui.button(tr("Sheath up to the device")).on_hover_text(tr("The cores part at the device again")).clicked() {
            done = Some(manual::strip(prj.write(), &an.routing, &cable, end, None));
        }
        if let Some(done) = done {
            match done {
                Ok(()) => {
                    self.select_key(an, &cable);
                    self.watch(an, &cable);
                }
                Err(e) => self.status = e,
            }
            ui.close();
        }
    }

    /// Selects the route `key` of the analysis: its wire, or the cable or tube.
    pub(super) fn select_key(&mut self, an: &Analysis, key: &str) {
        match an.routing.item(key).filter(|i| i.kind == RouteKind::Wire).and_then(|i| i.wire) {
            Some(wi) => self.select_wire(an.wiring[wi].key()),
            None => self.select_route(an, key),
        }
    }

    /// The control point selected of the route selected.
    pub(super) fn marker_selected(&self, prj: &Project, an: &Analysis) -> Option<(String, usize, ControlPoint)> {
        let n = self.hand.marker?;
        let key = self.control_key(an)?;
        let point = *manual::control(&prj.layout, &key)?.points.get(n)?;
        Some((key, n, point))
    }

    /// Where the rays of the control point selected go out from: the point and its
    /// enclosure.
    pub(super) fn ray_origin(&self, prj: &Project, an: &Analysis) -> Option<Handle> {
        let n = self.control_drag.as_ref().map(|d| d.index).or(self.hand.marker)?;
        self.control_handles(prj, an).into_iter().find(|h| h.index == n)
    }

    pub(super) fn watch(&mut self, an: &Analysis, key: &str) {
        self.control_watch = Some((key.to_string(), an.id));
        self.hand.leader = Some(key.to_string());
    }

    /// Does what the ribbon asked for; the tool that lets routes follow goes on from where undo left them.
    pub(super) fn hand_asked(&mut self, prj: &mut CopyOnWrite<'_>, an: &Analysis) {
        if self.tool == Tool::FollowRoute {
            self.hand.following.as_laid(prj);
        }
        match self.hand.ask.take() {
            None => {}
            Some(Ask::Slant) => match self.marker_selected(prj, an).filter(|_| self.tool != Tool::RouteByHand) {
                Some((key, n, point)) => self.set_slant(prj.write(), an, &key, n, !point.slant),
                None => self.hand.slant = !self.hand.slant,
            },
            Some(Ask::Automatic) => {
                if let Some(key) = self.control_key(an) {
                    self.lay_automatically(prj.write(), an, &key);
                }
            }
        }
    }

    fn lay_automatically(&mut self, prj: &mut Project, an: &Analysis, key: &str) {
        self.hand.marker = None;
        self.hand.from_end.remove(key);
        manual::remember(prj, &an.routing);
        self.status = match routing3d::remove_control(prj, key, None) {
            Ok(_) => {
                self.control_watch = Some((key.to_string(), an.id));
                tr_fmt!("{} is laid by the automatic routing again", key)
            }
            Err(e) => e,
        };
    }

    fn set_slant(&mut self, prj: &mut Project, an: &Analysis, key: &str, n: usize, slant: bool) {
        self.hand.slant = slant;
        match manual::set_slant(prj, &an.routing, key, n, slant) {
            Ok(()) => self.watch(an, key),
            Err(e) => self.status = e,
        }
    }

    /// The route `key` runs beside `leader` from now on.
    pub(super) fn follow(&mut self, prj: &mut Project, an: &Analysis, key: &str, leader: &str) {
        if self.tool == Tool::LayUnder {
            self.stack(prj, an, key, &manual::Place::Under(leader.to_string()));
            return;
        }
        self.status = match manual::follow(prj, &an.routing, &an.wiring, key, leader) {
            Ok(()) => {
                self.control_watch = Some((key.to_string(), an.id));
                self.hand.leader = Some(leader.to_string());
                self.hand.marker = None;
                tr_fmt!("{} follows {}: routing again…", key, leader)
            }
            Err(e) => e,
        };
    }

    /// Puts the route `key` under or over others in the cable ducts.
    fn stack(&mut self, prj: &mut Project, an: &Analysis, key: &str, place: &manual::Place) {
        self.status = match manual::stack(prj, &an.routing, key, place) {
            Ok(0) => tr_fmt!("{} is stacked automatically in the cable ducts", key),
            Ok(n) => tr_fmt!("{} lies in layer {} of the cable ducts", key, n),
            Err(e) => e,
        };
    }

    /// The menu entries that put the route right-clicked under or over the others in the
    /// cable ducts; one led through control points all its way lies where those are.
    fn stack_menu(&mut self, ui: &mut egui::Ui, prj: &mut CopyOnWrite<'_>, an: &Analysis, key: &str) {
        use manual::Place;
        let layer = manual::layer(&prj.layout, key);
        if !manual::stacks(&prj.layout, key) {
            let name = an.routing.item(key).map_or(key, |i| &i.label);
            ui.add_enabled(false, egui::Button::new(tr("Layer in the cable duct"))).on_disabled_hover_text(tr_fmt!("{} is laid by hand: its control points say where it lies in the cable ducts", name));
            return;
        }
        ui.menu_button(tr("Layer in the cable duct"), |ui| {
            let entry = |ui: &mut egui::Ui, on: bool, text: &str, hint: &str| ui.add_enabled(on, egui::Button::new(text)).on_hover_text(hint).clicked();
            let place = if entry(ui, true, tr("To the bottom"), tr("Under all other wires and cables, on the floor of the duct")) {
                Some(Place::Bottom)
            } else if entry(ui, true, tr("To the top"), tr("Over all other wires and cables")) {
                Some(Place::Top)
            } else if entry(ui, layer != 0, tr("Automatic"), tr("With the wires and cables nothing is set for")) {
                Some(Place::Automatic)
            } else {
                None
            };
            if let Some(place) = place {
                self.stack(prj.write(), an, key, &place);
                ui.close();
            }
            if entry(ui, true, tr("Under another one…"), tr("Click the wire, cable or tube it is to lie under")) {
                self.set_tool(Tool::LayUnder);
                self.hand.follower = Some(key.to_string());
                ui.close();
            }
        });
    }

    /// Sets the next control point of the route `key`: beside the one selected.
    fn set_marker(&mut self, prj: &mut Project, an: &Analysis, key: &str, point: ControlPoint) {
        let Some(it) = an.routing.item(key).filter(|i| i.routed()) else { return };
        let points = |prj: &Project| manual::control(&prj.layout, key).unwrap_or_else(|| RouteControl { key: key.into(), ..Default::default() });
        let was = (points(prj), self.hand.marker, self.hand.back, self.hand.first);
        self.start_from(prj, it);
        self.hand.from_to = None;
        let first = self.hand.marker.is_none();
        if first {
            // The points set before stay.
            self.hand.kept.clear();
        }
        let beside = self.hand.marker.map(|n| (n, self.hand.back));
        match manual::place_beside(prj, &an.routing, key, point, beside, &self.hand.kept) {
            Ok(n) => {
                // The stretch laid now: to the point, from the end of the route on.
                if self.hand.slant {
                    let _ = manual::set_slant(prj, &an.routing, key, if self.hand.back { n + 1 } else { n }, true);
                }
                self.hand.marker = Some(n);
                self.hand.first = first;
                self.hand.clicks.retain(|c| c.is.0.key == was.0.key);
                self.hand.clicks.push(Click { was, way: an.routing.hand_way(key).cloned(), is: (points(prj), Some(n)) });
                self.watch(an, key);
                self.status = tr_fmt!("Control point {} added to {}: routing again…", self.number_of(prj, an, key, n), key);
            }
            Err(e) => self.status = e,
        }
    }

    /// From which end of the stretch it lies on the route `it` is laid on from the first control point set.
    fn start_from(&mut self, prj: &Project, it: &RoutedItem) {
        let Some(n) = self.hand.marker.filter(|_| self.hand.first) else { return };
        self.hand.back = manual::laid_from_end(prj, it, n);
        if manual::control(&prj.layout, &it.key).is_some_and(|c| c.points.len() == 1) {
            self.hand.from_end.insert(it.key.clone(), self.hand.back);
        }
    }

    /// Between what the route `it` is laid now, once the first control point is set: where it starts and where it goes.
    pub(super) fn start_and_target(&mut self, prj: &Project, an: &Analysis, it: &RoutedItem) {
        let Some(n) = self.hand.marker.filter(|_| self.hand.first && self.tool == Tool::RouteByHand) else { return };
        self.start_from(prj, it);
        let count = manual::control(&prj.layout, &it.key).map_or(0, |c| c.points.len());
        let name = |end: usize| {
            let to = if end == 0 { n.checked_sub(1) } else { Some(n + 1).filter(|n| *n < count) };
            to.map_or_else(|| it.end_of_points(end).tag.clone(), |n| tr_fmt!("Control point {}", self.number_of(prj, an, &it.key, n)))
        };
        let back = usize::from(self.hand.back);
        self.hand.from_to = Some(tr_fmt!("Start: {}, target: {}", name(back), name(1 - back)));
    }

    /// Whether the control points of the route `key` are counted from its end.
    pub(super) fn counted_back(&self, prj: &Project, an: &Analysis, key: &str) -> bool {
        self.hand.from_end.get(key).copied().unwrap_or_else(|| an.routing.item(key).is_some_and(|it| manual::counted_from_end(prj, it)))
    }

    /// The number the control point `index` of the route `key` is shown with: from the device it is laid from.
    pub(super) fn number_of(&self, prj: &Project, an: &Analysis, key: &str, index: usize) -> usize {
        let count = manual::control(&prj.layout, key).map_or(0, |c| c.points.len());
        if self.counted_back(prj, an, key) { count.saturating_sub(index) } else { index + 1 }
    }

    /// Takes back the last point clicked where nothing changed since: the route is as it was before, with its other
    /// points in the order they had. False where that is not the one selected.
    fn unclick(&mut self, prj: &mut Project, an: &Analysis, key: &str) -> bool {
        let now = (manual::control(&prj.layout, key), self.hand.marker);
        let Some(last) = self.hand.clicks.pop_if(|c| now.0.as_ref() == Some(&c.is.0) && now.1 == c.is.1) else { return false };
        let (points, marker, back, first) = last.was;
        manual::remember(prj, &an.routing);
        prj.edit_control(key, |c| *c = points);
        manual::lie_as(prj, key, last.way.as_ref());
        (self.hand.marker, self.hand.back, self.hand.first) = (marker, back, first);
        self.hand.from_to = None;
        self.watch(an, key);
        true
    }

    /// Removes the control point selected; the one before it is selected then.
    fn remove_marker(&mut self, prj: &mut Project, an: &Analysis) {
        let Some((key, n, _)) = self.marker_selected(prj, an) else { return };
        manual::remember(prj, &an.routing);
        match routing3d::remove_control(prj, &key, Some(n)) {
            Ok(_) => {
                let left = manual::control(&prj.layout, &key).map_or(0, |c| c.points.len());
                let next = if self.hand.back { n } else { n.saturating_sub(1) };
                self.hand.marker = (left > 0).then(|| next.min(left - 1));
                self.hand.first = false;
                self.control_watch = Some((key, an.id));
            }
            Err(e) => self.status = e,
        }
    }

    /// The keys of the control point selected and of the tools: the arrows move it, Delete
    /// and Backspace remove it, Enter ends the tool. True where a key was taken.
    pub(super) fn hand_keys(&mut self, ui: &egui::Ui, prj: &mut CopyOnWrite<'_>, an: &Analysis) -> bool {
        let sc = crate::shortcuts::get(ui.ctx());
        let (by, delete, back, enter) = ui.input(|i| {
            let mut by = [0.0f32; 2];
            for (action, d) in [
                (Action::NudgeLeft, [-STEP, 0.0]),
                (Action::NudgeRight, [STEP, 0.0]),
                (Action::NudgeUp, [0.0, -STEP]),
                (Action::NudgeDown, [0.0, STEP]),
                (Action::JumpLeft, [-JUMP, 0.0]),
                (Action::JumpRight, [JUMP, 0.0]),
                (Action::JumpUp, [0.0, -JUMP]),
                (Action::JumpDown, [0.0, JUMP]),
            ] {
                if sc.action_pressed(i, action) {
                    by = [by[0] + d[0], by[1] + d[1]];
                }
            }
            (by, sc.cmd_pressed(i, Cmd::Delete), i.key_pressed(Key::Backspace), sc.action_pressed(i, Action::FinishPolyline))
        });
        if self.tool == Tool::FollowRoute && (back || delete) {
            return self.follow_back(prj, an);
        }
        if matches!(self.tool, Tool::RouteByHand | Tool::FollowRoute) && enter {
            self.set_tool(Tool::Select);
            return true;
        }
        let Some((key, n, point)) = self.marker_selected(prj, an) else { return false };
        if delete || (back && self.tool == Tool::RouteByHand) {
            // (Backspace is a key of Delete, too.)
            if !back || self.tool != Tool::RouteByHand || !self.unclick(prj.write(), an, &key) {
                self.remove_marker(prj.write(), an);
            }
            return true;
        }
        if by == [0.0; 2] {
            return false;
        }
        // The open door is seen from its inside.
        let by = if point.on_door() && self.view == View::ThreeD { [-by[0], by[1]] } else { by };
        let moved = manual::nudged(prj, &point, by);
        match manual::put(prj.write(), &an.routing, &key, n, moved) {
            Ok(()) => self.watch(an, &key),
            Err(e) => self.status = e,
        }
        true
    }

    /// The control point dragged ends where it was dropped: on the surface it was moved to.
    pub(super) fn drop_marker(&mut self, prj: &mut Project, an: &Analysis, d: &ControlDrag, point: ControlPoint) {
        self.select_marker(prj, an, &d.key, d.index);
        self.status = match manual::put_anew(prj, &an.routing, &d.key, d.index, point, &self.hand.kept) {
            Ok(n) => {
                self.hand.marker = Some(n);
                self.watch(an, &d.key);
                tr_fmt!("Control point {} of {} moved: routing again…", self.number_of(prj, an, &d.key, d.index), d.key)
            }
            Err(e) => e,
        };
    }

    // ------------------------------------------------------------------ front view

    /// The place on the face shown the pointer points at: on a ray of `from` where one
    /// catches it.
    fn aimed_2d(&self, f: &Front, from: Option<P>, ptr: Pos2) -> (P, Option<usize>) {
        let q = (f.to_plate)(ptr);
        let axis = from.and_then(|o| caught_2d((f.to_screen)(o), ptr));
        match (axis, from) {
            (Some(0), Some(o)) => (p(q.x, o.y), axis),
            (Some(_), Some(o)) => (p(o.x, q.y), axis),
            _ => (q, None),
        }
    }

    /// The control point at the place `q` aimed at ([`Self::aimed_2d`]), on the grid; on a ray
    /// (`axis`) it stays in line with the one the ray comes from.
    fn marker_2d(&self, prj: &Project, f: &Front, q: P, axis: Option<usize>) -> ControlPoint {
        let reach = if axis.is_some() { DUCT_REACH } else { 6.0 / self.zoom };
        manual::on_grid(prj, manual::face_marker(prj, f.ei, self.face, [q.x, q.y], reach), grid_axes(axis))
    }

    /// The control point dragged on the face shown follows the pointer.
    pub(super) fn drag_marker_2d(&mut self, prj: &Project, an: &Analysis, f: &Front, ptr: Pos2) {
        let Some(mut d) = self.control_drag.take() else { return };
        let pos = panel::positions(&prj.layout);
        let from = routing_ui::face_xy(prj, &pos, f.ei, self.face, d.from);
        let (q, axis) = self.aimed_2d(f, Some(from), ptr);
        let [x, y] = manual::face_grid(&prj.layout.enclosures[f.ei], self.face, [q.x, q.y], prj.layout.routing.point_grid, grid_axes(axis));
        let half = an.routing.item(&d.key).map_or(0.0, |i| i.diameter / 2.0);
        let old = manual::control(&prj.layout, &d.key).and_then(|c| c.points.get(d.index).copied());
        d.at = routing_ui::moved_on_face(prj, &pos, f.ei, self.face, d.from, p(x, y));
        // One on the face shown (or in a cable duct on it) moves on it.
        let here = |on: Surface| match on {
            Surface::Face(face) => face == self.face,
            Surface::Duct(id, _) => prj.layout.enclosures[f.ei].item(id).is_some_and(|i| i.face == self.face),
        };
        d.point = old.filter(|o| o.on.is_some_and(here)).map(|o| {
            let new = self.marker_2d(prj, f, q, axis);
            match (o.on, new.on) {
                (Some(Surface::Face(_)), Some(Surface::Face(_))) => ControlPoint { at: [new.at[0], new.at[1], o.at[2]], ..new },
                _ => new,
            }
        });
        if let Some(at) = d.point.and_then(|p| manual::shown_at(prj, &p, half)) {
            d.at = at;
        }
        let shift = routing_ui::face_xy(prj, &pos, f.ei, self.face, d.at) - from;
        self.status = format!("ΔX {}  ΔY {}", prj.layout.units.value(shift.x), prj.layout.units.length(shift.y));
        self.control_drag = Some(d);
    }

    /// The input of the tools that lay routes by hand, on the face shown.
    pub(super) fn hand_2d(&mut self, resp: &egui::Response, prj: &mut CopyOnWrite<'_>, an: &Analysis, f: &Front) {
        let Some(ptr) = resp.interact_pointer_pos().filter(|_| resp.clicked_by(egui::PointerButton::Primary)) else { return };
        let (q, tol) = ((f.to_plate)(ptr), 6.0 / self.zoom);
        if self.tool == Tool::FollowRoute {
            let more = resp.ctx.input(|i| i.modifiers.command || i.modifiers.shift);
            self.take_followers(prj, an);
            let open = self.open_leader().filter(|k| !more && self.route_point_2d(prj, an, f.ei, k, q).is_some_and(|(_, d)| d <= tol));
            let picked = open.or_else(|| self.other_route_2d(prj, an, f.ei, q, tol, &|k| !more && self.follows_now(k)));
            let on = picked.as_ref().and_then(|k| self.route_point_2d(prj, an, f.ei, k, q)).map(|(at, _)| at);
            self.follow_click(prj, an, picked.zip(on), more);
            return;
        }
        if self.tool == Tool::LayUnder {
            if self.hand.follower.is_none() {
                self.hand.follower = self.control_key(an);
            }
            match self.hand.follower.clone() {
                None => self.hand.follower = self.pick_route_2d(prj, an, f.ei, q, tol),
                Some(key) => {
                    if let Some(leader) = self.other_route_2d(prj, an, f.ei, q, tol, &|k| k == key) {
                        self.follow(prj.write(), an, &key, &leader);
                        self.set_tool(Tool::Select);
                    }
                }
            }
            return;
        }
        let Some(key) = self.control_key(an) else {
            self.hand.marker = None;
            self.pick_route_2d(prj, an, f.ei, q, tol);
            return;
        };
        let pos = panel::positions(&prj.layout);
        let from = self.ray_origin(prj, an).map(|h| routing_ui::face_xy(prj, &pos, f.ei, self.face, h.at));
        let (q, axis) = self.aimed_2d(f, from, ptr);
        let point = self.marker_2d(prj, f, q, axis);
        self.set_marker(prj.write(), an, &key, point);
    }

    /// A route drawn at the face point `q` other than those to `skip`, the nearest.
    fn other_route_2d(&self, prj: &Project, an: &Analysis, ei: usize, q: P, tol: f32, skip: &dyn Fn(&str) -> bool) -> Option<String> {
        let wires = if self.face == Face::Plate && self.show_wires { panel::wires_at(&an.wiring, ei, self.face, q, tol) } else { Vec::new() };
        let wires = wires.into_iter().map(|wi| routing3d::wire_key(&an.wiring[wi])).filter(|k| an.routing.item(k).is_some_and(|i| i.routed()));
        let others = self.cables_at(prj, an, ei, q, tol).into_iter().map(|i| an.routing.items[i].key.clone());
        wires.chain(others).find(|k| !skip(k))
    }

    /// Draws over the face shown: the stretches of the route selected the automatic routing
    /// laid, the rays of its control point and where the next one goes.
    pub(super) fn draw_hand_2d(&self, painter: &Painter, prj: &Project, an: &Analysis, f: &Front, ptr: Option<Pos2>) {
        let pos = panel::positions(&prj.layout);
        let flat = |q: &V3| (f.to_screen)(routing_ui::face_xy(prj, &pos, f.ei, self.face, *q));
        for way in self.automatic_ways(an) {
            painter.add(Shape::line(way.iter().map(flat).collect(), Stroke::new(3.0, crate::style::warning())));
        }
        self.draw_followers(an, prj, painter, &|q| flat(&q));
        if self.hand_tool() {
            painter.text(f.rect.left_bottom() + egui::vec2(10.0, -10.0), egui::Align2::LEFT_BOTTOM, self.hand_line(an), egui::FontId::proportional(12.0), painter.ctx().global_style().visuals.weak_text_color());
        }
        let from = match &self.control_drag {
            Some(d) => Some(routing_ui::face_xy(prj, &pos, f.ei, self.face, d.from)),
            None => self.ray_origin(prj, an).map(|h| routing_ui::face_xy(prj, &pos, f.ei, self.face, h.at)),
        };
        let laying = self.tool == Tool::RouteByHand && self.control_key(an).is_some();
        let active = laying || self.control_drag.is_some();
        let aim = ptr.filter(|_| active).map(|s| self.aimed_2d(f, from, s));
        if let Some(o) = from {
            let o = (f.to_screen)(o);
            let reach = if active { f.rect.width().max(f.rect.height()) } else { 45.0 };
            for (axis, by) in [egui::vec2(reach, 0.0), egui::vec2(0.0, reach)].into_iter().enumerate() {
                draw_ray(painter, [o - by, o + by], AXES[axis], aim.as_ref().is_some_and(|a| a.1 == Some(axis)));
            }
        }
        let half = self.control_key(an).and_then(|k| an.routing.item(&k)).map_or(0.0, |i| i.diameter / 2.0);
        let next = aim.filter(|_| laying && self.control_drag.is_none()).and_then(|(q, axis)| manual::shown_at(prj, &self.marker_2d(prj, f, q, axis), half));
        if let Some(at) = next {
            painter.circle_stroke(flat(&at), 5.0, Stroke::new(1.5, super::wire_highlight()));
        }
    }

    /// The parts of the route selected the automatic routing laid though it is laid by hand.
    fn automatic_ways(&self, an: &Analysis) -> Vec<Vec<V3>> {
        self.control_key(an).and_then(|k| an.routing.item(&k)).map(manual::automatic_ways).unwrap_or_default()
    }

    // ------------------------------------------------------------------ 3D view

    /// The control point dragged in the 3D view: along a ray that catches the pointer, over
    /// the surface under it (`under`, view coordinates), or, for one free in space, as deep as
    /// it was (`level`).
    pub(super) fn drag_marker_3d(&mut self, prj: &Project, an: &Analysis, space: &Space3d, ptr: Pos2, under: Option<V3>, level: Option<V3>) {
        let Some(mut d) = self.control_drag.take() else { return };
        let old = manual::control(&prj.layout, &d.key).and_then(|c| c.points.get(d.index).copied());
        if let (Some(it), Some(old)) = (an.routing.item(&d.key), old) {
            let half = it.diameter / 2.0;
            let k = prj.layout.enclosures.iter().position(|e| e.id == old.enclosure).unwrap_or(0);
            let on_ray = space.caught(d.from, old.on_door(), ptr).map(|(axis, at)| manual::axis_grid(prj, k, at, axis));
            d.point = None;
            match (on_ray, old.on, under, level) {
                (Some(at), Some(_), ..) => {
                    let over = match routing_ui::leaf_of(prj, &old) {
                        Some(l) => space.past_hinge(prj, it, (k, l), at),
                        None => space.onto_door(prj, it, k, at, under),
                    };
                    (d.at, d.point) = (at, Some(over.unwrap_or_else(|| manual::moved_to(prj, &old, at, half))));
                }
                (Some(at), None, ..) => d.at = at,
                (None, None, _, Some(at)) => d.at = (0..3).fold(at, |q, axis| manual::axis_grid(prj, k, q, axis)),
                // Behind the closed door: it stays on that.
                (None, Some(_), Some(v), _) if old.on_door() && space.door_angle <= DOOR_AJAR => d.point = space.hit(prj, it, v).map(|h| manual::door_point(prj, h.0, h.1)),
                (None, Some(_), Some(v), _) => d.point = space.surface(prj, it, v),
                _ => {}
            }
            if let Some(at) = d.point.and_then(|p| manual::shown_at(prj, &p, half)) {
                d.at = at;
            }
        }
        let shift = sub(d.at, d.from);
        self.status = format!("ΔX {:.0}  ΔY {:.0}  ΔZ {:.0} mm", shift[0], shift[1], shift[2]);
        self.control_drag = Some(d);
    }

    /// Where the next control point of the route selected goes in the 3D view: on a ray of
    /// the one selected that catches the pointer, otherwise on the surface under it.
    pub(super) fn aimed_3d(&self, prj: &Project, an: &Analysis, space: &Space3d, ptr: Pos2, under: Option<V3>) -> Option<(ControlPoint, V3)> {
        let it = self.control_key(an).and_then(|k| an.routing.item(&k)).filter(|i| i.routed())?;
        let half = it.diameter / 2.0;
        let on_ray = self.ray_origin(prj, an).and_then(|h| space.caught(h.at, h.leaf.is_some(), ptr).map(|(axis, at)| (manual::axis_grid(prj, h.enclosure, at, axis), h)));
        let point = match on_ray {
            Some((at, Handle { enclosure, leaf: Some(leaf), .. })) => space.past_hinge(prj, it, (enclosure, leaf), at).unwrap_or_else(|| manual::door_point(prj, enclosure, at)),
            Some((at, h)) => space.onto_door(prj, it, h.enclosure, at, under).unwrap_or_else(|| manual::point_at(prj, h.enclosure, at, half, manual::ON_SURFACE)),
            None => space.surface(prj, it, under?)?,
        };
        Some((point, manual::shown_at(prj, &point, half)?))
    }

    /// A click of the tool that lays a route by hand in the 3D view: the control point
    /// aimed at ([`Self::aimed_3d`]).
    pub(super) fn hand_3d(&mut self, prj: &mut CopyOnWrite<'_>, an: &Analysis, point: Option<ControlPoint>) {
        if let (Some(key), Some(point)) = (self.control_key(an), point) {
            self.set_marker(prj.write(), an, &key, point);
        }
    }

    /// What was clicked in the 3D view with the tool that lets a route follow another one
    /// (`picked`: the route selected by the click).
    pub(super) fn follow_3d(&mut self, prj: &mut CopyOnWrite<'_>, an: &Analysis, picked: Option<String>) {
        match (self.hand.follower.clone(), picked) {
            (None, Some(key)) => self.hand.follower = Some(key),
            (Some(key), Some(leader)) if key != leader => {
                self.follow(prj.write(), an, &key, &leader);
                self.set_tool(Tool::Select);
                self.select_kept(an, &key);
            }
            (Some(key), _) => self.select_kept(an, &key),
            _ => {}
        }
    }

    /// The route that is to follow the one clicked next: the one selected as the tool was
    /// chosen.
    pub(super) fn take_follower(&mut self, an: &Analysis) {
        if self.hand.follower.is_none() {
            self.hand.follower = self.control_key(an);
        }
    }

    /// Selects a route without telling its length in the status.
    pub(super) fn select_kept(&mut self, an: &Analysis, key: &str) {
        let status = std::mem::take(&mut self.status);
        self.select_key(an, key);
        self.status = status;
    }

    /// Draws over the 3D view: the stretches the automatic routing laid, the rays and where
    /// the next control point goes.
    pub(super) fn draw_hand_3d(&self, painter: &Painter, prj: &Project, an: &Analysis, space: &Space3d, hover: Option<Pos2>, under: Option<V3>) {
        for way in self.automatic_ways(an) {
            for s in way.windows(2) {
                if let (Some(a), Some(b)) = ((space.screen)((space.through)(None, None, s[0])), (space.screen)((space.through)(None, None, s[1]))) {
                    painter.line_segment([a.0, b.0], Stroke::new(3.0, crate::style::warning()));
                }
            }
        }
        let laying = self.tool == Tool::RouteByHand && self.control_drag.is_none();
        let dragged = self.control_drag.as_ref().and_then(|d| Some((d.from, manual::control(&prj.layout, &d.key)?.points.get(d.index)?.on_door())));
        let Some((from, on_door)) = dragged.or_else(|| self.ray_origin(prj, an).map(|h| (h.at, h.leaf.is_some()))) else {
            if let Some(aim) = hover.filter(|_| laying).and_then(|s| self.aimed_3d(prj, an, space, s, under)) {
                self.draw_aim(painter, prj, space, None, aim);
            }
            return;
        };
        let active = laying || self.control_drag.is_some();
        let caught = hover.filter(|_| active).and_then(|s| space.caught(from, on_door, s)).map(|c| c.0);
        space.draw(painter, from, on_door, caught, if active { RAY } else { 60.0 });
        if let Some(aim) = hover.filter(|_| laying).and_then(|s| self.aimed_3d(prj, an, space, s, under)) {
            self.draw_aim(painter, prj, space, Some(from), aim);
        }
    }

    fn draw_aim(&self, painter: &Painter, prj: &Project, space: &Space3d, from: Option<V3>, (point, at): (ControlPoint, V3)) {
        let k = prj.layout.enclosures.iter().position(|e| e.id == point.enclosure);
        let Some((s, _)) = (space.screen)((space.through)(k, routing_ui::leaf_of(prj, &point), at)) else { return };
        let color = super::wire_highlight();
        if let Some((o, _)) = from.and_then(|q| (space.screen)((space.to_view)(q))) {
            painter.extend(Shape::dashed_line(&[o, s], Stroke::new(1.5, color), 5.0, 4.0));
        }
        painter.circle_stroke(s, 5.0, Stroke::new(1.5, color));
    }

    // ------------------------------------------------------------------ menu

    /// The entries of the context menu of a route for laying it by hand: slanted stretches,
    /// following another route, the automatic routing.
    pub(super) fn hand_menu(&mut self, ui: &mut egui::Ui, prj: &mut CopyOnWrite<'_>, an: &Analysis, menu: &routing_ui::RouteMenu) {
        let Some(it) = an.routing.item(&menu.key).filter(|i| i.routed()) else { return };
        let (points, slant_end, follows) = manual::control(&prj.layout, &menu.key).map_or((Vec::new(), false, None), |c| (c.points.clone(), c.slant_end, c.follow.as_ref().map(|f| f.to_string())));
        if !points.is_empty() && follows.is_none() {
            let n = menu.handle.unwrap_or_else(|| manual::stretch_at(prj, it, menu.at)).min(points.len());
            let mut slant = points.get(n).map_or(slant_end, |p| p.slant);
            if ui.checkbox(&mut slant, tr("Slanted stretch")).on_hover_text(tr("This stretch runs straight at any angle instead of in right angles")).changed() {
                self.set_slant(prj.write(), an, &menu.key, n, slant);
                ui.close();
            }
        }
        if self.lay_entry(ui) {
            if let Some(n) = menu.handle {
                self.select_marker(prj, an, &menu.key, n);
            }
        }
        self.follow_menu(ui, prj, an, menu, follows.as_deref());
        self.strip_menu(ui, prj, an, menu);
        self.stack_menu(ui, prj, an, &menu.key);
        let any = !points.is_empty() || follows.is_some();
        if ui.add_enabled(any, egui::Button::new(tr("Route automatically"))).on_hover_text(tr("Remove its control points and what it follows: the automatic routing lays it again")).clicked() {
            self.lay_automatically(prj.write(), an, &menu.key);
            ui.close();
        }
    }

    /// The entry for laying by hand, ticked while the tool is on: starts it (true) or ends it.
    pub(super) fn lay_entry(&mut self, ui: &mut egui::Ui) -> bool {
        let mut on = self.tool == Tool::RouteByHand;
        if !ui.checkbox(&mut on, tr("Route by hand")).on_hover_text(tr("Set the control points of the route one after the other")).changed() {
            return false;
        }
        self.set_tool(if on { Tool::RouteByHand } else { Tool::Select });
        self.hand.marker = None;
        ui.close();
        on
    }

    /// The menu entries for following another route: all its way, or from and to where it was
    /// right-clicked.
    pub(super) fn follow_menu(&mut self, ui: &mut egui::Ui, prj: &mut CopyOnWrite<'_>, an: &Analysis, menu: &routing_ui::RouteMenu, follows: Option<&str>) {
        if let Some(leader) = self.hand.leader.clone().filter(|l| *l != menu.key && follows != Some(l) && an.routing.item(l).is_some()) {
            let label = an.routing.item(&leader).map(|i| i.label.clone()).unwrap_or_default();
            if ui.button(tr_fmt!("Follow {}", label)).on_hover_text(tr("Lay it beside this route: it goes along when that one changes")).clicked() {
                self.follow(prj.write(), an, &menu.key, &leader);
                ui.close();
            }
        }
        self.follow_entry(ui);
        let Some(leader) = follows else { return };
        let label = an.routing.item(leader).map_or(leader, |i| &i.label);
        ui.menu_button(tr_fmt!("Follows {}", label), |ui| self.joint_menu(ui, prj, an, menu, leader));
    }

    /// The entry for the tool that lets routes follow others, ticked while it is on: starts or ends it.
    pub(super) fn follow_entry(&mut self, ui: &mut egui::Ui) {
        let mut on = self.tool == Tool::FollowRoute;
        if ui.checkbox(&mut on, tr("Follow a route…")).on_hover_text(tr("Click the route it is laid beside: it goes along when that one changes")).changed() {
            self.set_tool(if on { Tool::FollowRoute } else { Tool::Select });
            ui.close();
        }
    }

    /// The entries for where the route right-clicked follows `leader`.
    fn joint_menu(&mut self, ui: &mut egui::Ui, prj: &mut CopyOnWrite<'_>, an: &Analysis, menu: &routing_ui::RouteMenu, leader: &str) {
        let entries = [
            (Joint::From, tr("Follow from here"), tr("It goes over to the other route here; before that it runs through control points of its own")),
            (Joint::To, tr("Follow up to here"), tr("It leaves this route here; the automatic routing lays the way on")),
        ];
        for (joint, text, hint) in entries {
            if ui.button(text).on_hover_text(hint).clicked() {
                self.join(prj.write(), an, &menu.key, leader, joint, menu.at);
                ui.close();
            }
        }
        if ui.button(tr("Stop following")).on_hover_text(tr("It keeps its way as control points of its own")).clicked() {
            if manual::settle(prj.write(), &an.routing, &menu.key) {
                self.watch(an, &menu.key);
            }
            ui.close();
        }
    }

    /// The route `key` goes over to `leader`, or leaves it, where that one runs nearest to `at`.
    fn join(&mut self, prj: &mut Project, an: &Analysis, key: &str, leader: &str, joint: Joint, at: V3) {
        let done = manual::joint_at(prj, &an.routing, leader, at).and_then(|p| manual::join(prj, &an.routing, key, joint, Some(p), 0));
        match done {
            Ok(()) => {
                self.hand.marker = manual::control(&prj.layout, key).and_then(|c| c.joint(joint));
                self.control_watch = Some((key.to_string(), an.id));
                self.status = tr_fmt!("{} follows {}: routing again…", key, leader);
            }
            Err(e) => self.status = e,
        }
    }

    /// Selects the control point `n` of the route `key`: laid on it goes on from there, the way its points are counted.
    pub(super) fn select_marker(&mut self, prj: &Project, an: &Analysis, key: &str, n: usize) {
        if self.hand.marker != Some(n) || self.tool != Tool::RouteByHand {
            self.hand.back = self.counted_back(prj, an, key);
            self.hand.first = false;
        }
        self.hand.marker = Some(n);
    }

    /// Selects the control point clicked; true where there was one.
    pub(super) fn click_marker(&mut self, h: Option<&Handle>, prj: &Project, an: &Analysis) -> bool {
        let Some(h) = h.filter(|_| self.shut.is_none()) else {
            if self.tool == Tool::Select {
                self.hand.marker = None;
            }
            return false;
        };
        if let Some(key) = self.control_key(an) {
            self.select_marker(prj, an, &key, h.index);
        }
        if let Some((_, _, point)) = self.marker_selected(prj, an) {
            self.hand.slant = point.slant;
        }
        self.status = tr_fmt!("Control point {}: the arrow keys move it, Del removes it", h.number);
        true
    }

    /// The tools lay routes on the face shown and in the 3D view.
    pub(super) fn hand_allowed(&self) -> bool {
        self.view == View::ThreeD || self.in_room || matches!(self.face, Face::Plate | Face::Plane(..))
    }
}

/// How a route laid by hand is laid, in its properties: what it follows, and what the
/// routing could not do as asked.
pub(super) fn hand_summary(ui: &mut egui::Ui, prj: &mut Project, an: &Analysis, it: &RoutedItem) {
    let Some(leader) = manual::control(&prj.layout, &it.key).and_then(|c| c.follow).map(|f| f.to_string()) else { return };
    let shown = an.routing.item(&leader).map(|i| i.label.clone());
    ui.horizontal(|ui| {
        match &shown {
            Some(l) => ui.label(tr_fmt!("Follows {}", l)),
            None => ui.label(tr_fmt!("Led by the control points of {}, which is gone", leader)),
        };
        if ui.small_button(tr("Stop following")).on_hover_text(tr("It keeps its way as control points of its own")).clicked() {
            manual::settle(prj, &an.routing, &it.key);
        }
    });
}

#[cfg(test)]
mod tests;
