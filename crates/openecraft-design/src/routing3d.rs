//! 3D routing of the panel layout: wires, cables and tubes through the line-ups of
//! enclosures, in cable ducts, along routing paths or freely through the air around
//! the devices, with segregation of classes (power, control, signal, fluid), routing
//! reservations, bend radii, cable bundles and their branches, shield handling and a
//! recalculation that keeps routes frozen for production as long as they are valid.
//!
//! Wires are routed through the cable ducts by [`crate::panel::virtual_wiring`]; with
//! [`RoutingRules::wires_3d`] they are routed in 3D like cables and tubes, and so are
//! always the wires of a room and of a cabinet without cable ducts on its mounting
//! plate, from connection point to connection point ([`between_points`]): there is no
//! duct to lay them in, they keep clear of everything like a cable, and one that
//! finds no way is an error. Without a duct, thin wires and cables that go the same
//! way are tied into bundles with cable ties ([`runs_freely`], [`Bundle::ties`]) and
//! kept to the back and the sides of their cabinet; the others keep apart from each
//! other. All routes are polylines in layout
//! coordinates ([`crate::panel::positions`]: enclosure coordinates of the whole layout,
//! x right, y down, z from the rear walls).

use crate::panel::EnclosureExt;
use crate::model::{Cable, Project};
use crate::netlist::{Connection, Netlist, PinRef};
use crate::panel::route_rules::{Places, Step};
use crate::panel::{self, ItemKind, Layout, PanelItem, RoutedWire, DUCT_PROFILE};
use crate::parts::vec3::{add, dist, dot, manhattan, norm, scale, sub, V3};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

pub mod bundles;
pub mod controls;
pub mod flush;
pub mod glands;
pub mod grid;
pub mod manual;
pub mod over_door;
pub mod queries;
pub mod room;
mod sheath;
pub mod shield;
mod steps;
pub use bundles::{Branch, Bundle};
pub use over_door::DoorWay;
pub use controls::{add_control, control_points, move_control, remove_control};
pub use shield::{is_shielded, ShieldEnd, ShieldInfo, Termination};
pub use crate::model::routing3d::ShieldEnds;
pub use crate::panel::network::{class_of_cable, class_of_net};
pub use crate::model::routing3d::{Class, ControlPoint, DoorCrossing, FrozenLeg, FrozenRoute, HandLeg, HandWay, InstallationZone, Laying, PathKind, Reservation, ReserveMode, RouteControl, RouteKind, RouteRule, RouteStep, RuleTarget, Surface, Take, RoutingPath, RoutingRules, ZoneKind};
pub use crate::model::routing3d::german_zones;

// ---------------------------------------------------------------------- rules

// ---------------------------------------------------------------------- results

/// An end of a route.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct End {
    /// Device tag, or the cable gland / "field".
    pub tag: String,
    /// Enclosure (index) the end is in; `None` in the field.
    pub enclosure: Option<usize>,
    /// The end point in layout coordinates.
    pub point: Option<V3>,
    /// Item the route ends at (device, cable gland).
    pub item: Option<u64>,
    /// The parts of the item the route (its cores) ends at, where the item has parts a
    /// route may not pass through (the terminals of a strip across the bars,
    /// [`part_id`]); empty: the whole item.
    pub parts: Vec<u64>,
    /// The connection points the cores land on where they part at the end (layout
    /// coordinates; `point` is their middle); empty for one.
    pub cores: Vec<V3>,
    /// The direction each of the cores leaves its connection point in.
    pub exits: Vec<V3>,
    /// The designation of each of those connection points (`-X1:3`).
    pub pins: Vec<String>,
    /// The connection points of the cores of a cable that go to another device at this end and
    /// are not laid there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apart: Vec<String>,
    /// The end of the nozzle of the device a tube ends at (layout coordinates): the
    /// route comes to `point` straight out of it and goes on into it.
    pub nozzle: Option<V3>,
    /// The direction the route leaves `point` in, where known (a unit vector): out of
    /// the nozzle, away from the wall of a cable gland, the way the cores leave their
    /// connection points or away from the face a device is mounted on.
    pub leave: Option<V3>,
    /// A cable or a core of one ends on the door here: `point` is where it comes into the
    /// cabinet behind the hinge, or where it ends if it stays on the door.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub door: Option<Box<DoorWay>>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Status {
    Routed,
    /// Kept from the frozen route.
    Frozen,
    /// The frozen route was no longer possible and was routed again.
    Rerouted,
    /// Not routed, with the reason.
    Unrouted(String),
}

/// What keeps a route from finding a way.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Obstacle {
    /// The bend radius a way exists with, mm: the radius is the problem, not an item.
    pub radius: Option<f32>,
    /// The item that leaves too little room (tag, else part number) and its id.
    pub item: Option<(String, u64)>,
    /// The enclosure and the narrowest place in it (from its corner), mm.
    pub at: Option<(String, V3)>,
    /// The route laid before that is in the way at `at` (its label).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// The end of the route (its tag) it is in the way at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    /// There is a way without that route alone; else it is the first of several in the way.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alone: bool,
    /// Stripping the sheath of the cable at that end may make room.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strip: bool,
}

impl Obstacle {
    fn of(prj: &Project, found: grid::NoWay, enclosure: usize, origin: V3) -> Obstacle {
        let named = |id: u64| {
            let it = prj.layout.enclosures.iter().flat_map(|e| &e.items).find(|i| i.id == id)?;
            Some((if it.tag.is_empty() { it.part.clone() } else { it.tag.clone() }, id))
        };
        let name = prj.layout.enclosures.get(enclosure).map(|e| e.name.clone()).unwrap_or_default();
        Obstacle { radius: found.radius, item: found.item.and_then(named), at: found.at.map(|q| (name, sub(q, origin))), ..Default::default() }
    }

    /// What it says to the user, a sentence of its own.
    fn text(&self) -> Option<String> {
        if let Some(r) = self.radius {
            return Some(tr_fmt!("With a bend radius of {} mm there is a way.", format!("{r:.0}")));
        }
        let (enclosure, q) = self.at.as_ref()?;
        let at = format!("{:.0} / {:.0} / {:.0}", q[0], q[1], q[2]);
        if let Some(route) = &self.route {
            return Some(match (&self.end, self.alone) {
                (Some(end), true) if self.strip => tr_fmt!("{} is in its way at its end {}, at {} mm in {}: strip the sheath of the cable before this end (strip_cable with a point) or lay {} another way.", route, end, at, enclosure, route),
                (Some(end), true) => tr_fmt!("{} is in its way at its end {}, at {} mm in {}.", route, end, at, enclosure),
                (None, true) => tr_fmt!("{} is in its way at {} mm in {}.", route, at, enclosure),
                (_, false) => tr_fmt!("Several routes laid before it are in its way, the first is {} at {} mm in {}.", route, at, enclosure),
            });
        }
        Some(match &self.item {
            Some((item, _)) => tr_fmt!("{} leaves too little room at {} mm in {}.", item, at, enclosure),
            None => tr_fmt!("The way is narrowest at {} mm in {}.", at, enclosure),
        })
    }
}

/// A routed wire, cable or tube.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RoutedItem {
    pub kind: RouteKind,
    /// Stable key across recalculations: wires `from|to`, cables their tag, tubes
    /// `hose:from|to`.
    pub key: String,
    pub label: String,
    pub class: Class,
    pub ends: [End; 2],
    /// Enclosures the route runs through, in order.
    pub enclosures: Vec<usize>,
    pub points: Vec<V3>,
    /// Bend radius of each corner of `points` (0 at the ends of the legs): the bend
    /// radius, smaller where the bend would not keep clear of what is around it.
    pub radii: Vec<f32>,
    /// A route through a room into its cabinets runs in legs (one per line-up or
    /// room, `points` is their concatenation); empty for routes in one line-up.
    pub legs: Vec<RouteLeg>,
    /// Length in the panel layout including the reserves, mm.
    pub length: f32,
    /// Cut length (rounded up), mm.
    pub cut: f32,
    /// Outer diameter, mm.
    pub diameter: f32,
    /// The least bend radius of the route (from its thickness and the rules), mm.
    pub bend_radius: f32,
    /// Length outside ducts and routing paths, mm.
    pub free: f32,
    pub bends: usize,
    pub shielded: bool,
    pub status: Status,
    /// Laid only to the cable entries of its enclosures, which stand in no common room: the way
    /// between them is not part of the layout, and `length` and `cut` are those of the known part.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub partial: bool,
    /// Index into the routed wires (wires only).
    pub wire: Option<usize>,
    /// How it is laid in rooms (its stretches through rooms run in the walls or the
    /// floor where flush-mounted).
    pub laying: Laying,
    /// Where the route passes its control points ([`RouteControl`], layout coordinates),
    /// in order; empty where it has none or was laid without them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<V3>,
    /// Why it was laid without its control points (the first error about them), for
    /// the views to show where the points are edited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control_error: Option<String>,
    /// What keeps a route without a way from one, where known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obstacle: Option<Obstacle>,
    /// The stretches of a route laid by hand ([`manual`]) that the automatic routing had to
    /// lay: by the control point each leads to (from 0), the number of control points for
    /// the one to its end.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub automatic: Vec<usize>,
    /// The control points it leaves out: they lie in something, or what they lay on is gone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missed: Vec<usize>,
    /// The route it runs beside ([`RouteControl::follow`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<String>,
    /// A core of a cable, from where its sheath ends to its connection point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core: Option<CoreOf>,
    /// What the general routing rules made of a cable ([`panel::route_rules`]).
    #[serde(default, skip_serializing_if = "panel::Ruled::is_empty")]
    pub ruled: panel::Ruled,
    /// Cables: how much of the sheath is stripped at both ends (0: the cores part at the
    /// device), mm; part of the length.
    #[serde(default)]
    pub stripped: [f32; 2],
    /// Laid by hand: what [`manual::remember`] keeps of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub way: Option<HandWay>,
}

/// Which core of which cable a route is ([`RouteControl::strip`]).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CoreOf {
    pub cable: String,
    /// The core as the cable names it.
    pub core: String,
    /// The colour its connection is set to.
    #[serde(default)]
    pub color: String,
    /// The end of the cable (0 or 1).
    pub end: usize,
}

/// A stretch of a route in one line-up or room.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RouteLeg {
    /// Enclosure (index) the stretch starts in: a cabinet of the line-up, or the room.
    pub enclosure: usize,
    pub points: Vec<V3>,
    /// Bend radius of each corner (see [`RoutedItem::radii`]).
    pub radii: Vec<f32>,
}

impl RoutedItem {
    pub fn routed(&self) -> bool {
        !matches!(self.status, Status::Unrouted(_))
    }

    /// Routed from end to end: `length` and `cut` are those of the whole wire, cable or tube.
    pub fn whole(&self) -> bool {
        self.routed() && !self.partial
    }

    /// The stretches of the route with the enclosure each starts in: its legs, or all
    /// of its points (`None`). No segment joins two legs: their points are relative to
    /// different places of the layout.
    pub fn stretches(&self) -> Vec<(Option<usize>, &[V3])> {
        if self.legs.is_empty() {
            vec![(None, self.points.as_slice())]
        } else {
            self.legs.iter().map(|l| (Some(l.enclosure), l.points.as_slice())).collect()
        }
    }

    /// The bend radii of the corners of each of [`RoutedItem::stretches`].
    pub fn stretch_radii(&self) -> Vec<&[f32]> {
        if self.legs.is_empty() {
            vec![self.radii.as_slice()]
        } else {
            self.legs.iter().map(|l| l.radii.as_slice()).collect()
        }
    }

    /// The stretches of the route in the line-up of enclosure `ei` (what its plate view
    /// shows): legs through rooms and other line-ups are left out.
    pub fn stretches_in_lineup(&self, layout: &Layout, ei: usize) -> Vec<&[V3]> {
        let lineup = panel::lineup_of(layout, ei);
        self.stretches().into_iter().filter(|(leg, _)| leg.is_none_or(|k| lineup.contains(&k))).map(|(_, points)| points).collect()
    }

    pub fn status_text(&self) -> String {
        match &self.status {
            _ if self.routed() && self.partial => tr_fmt!("partly routed: {} mm to the cable entries", format!("{:.0}", self.length)),
            Status::Routed if self.kind == RouteKind::Wire && self.free == 0.0 => tr("in the cable ducts").to_string(),
            Status::Routed => tr("routed").to_string(),
            Status::Frozen => tr("frozen").to_string(),
            Status::Rerouted => tr("rerouted (frozen route no longer possible)").to_string(),
            Status::Unrouted(reason) => tr_fmt!("not routed: {}", reason),
        }
    }
}

/// Use of a routing path.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PathUse {
    pub enclosure: usize,
    pub path: u64,
    pub items: usize,
    /// Cross-section of the contents, mm².
    pub area: f32,
    /// Usable cross-section, mm².
    pub capacity: f32,
}

/// Length of a frozen route against its current length.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Change {
    pub key: String,
    pub label: String,
    pub before: f32,
    /// `None`: the item no longer exists.
    pub after: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Level {
    Error,
    Warning,
    Info,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Problem {
    pub level: Level,
    pub message: String,
    /// Page and symbol of what the problem is about (a connection point of the cable,
    /// tube or wire), where known: the messages pane jumps there.
    pub target: Option<(usize, u64)>,
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Routing {
    pub items: Vec<RoutedItem>,
    pub bundles: Vec<Bundle>,
    pub branches: Vec<Branch>,
    pub shields: Vec<ShieldInfo>,
    pub paths: Vec<PathUse>,
    pub changes: Vec<Change>,
    pub problems: Vec<Problem>,
    /// The routes searched again for a routing that stands in for the whole one until it
    /// is done ([`rerouted`]: those whose control points changed); empty for a whole one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rerouted: Vec<String>,
}

impl Routing {
    pub fn item(&self, key: &str) -> Option<&RoutedItem> {
        self.items.iter().find(|i| i.key == key)
    }

    /// How the routes laid by hand run, to be kept ([`crate::model::routing3d::RouteRule::way`]): not those searched ahead of the
    /// whole routing among the others where they lay, which it may lay otherwise.
    pub fn hand_ways(&self) -> impl Iterator<Item = (&str, &HandWay)> {
        self.items.iter().filter(|i| !self.rerouted.contains(&i.key)).filter_map(|i| Some((i.key.as_str(), i.way.as_ref()?)))
    }

    /// The one of the route `key` of [`Routing::hand_ways`].
    pub fn hand_way(&self, key: &str) -> Option<&HandWay> {
        self.hand_ways().find(|w| w.0 == key).map(|w| w.1)
    }

    /// The length of the route of item `key` (mm) where it is routed from end to end.
    pub fn routed_length(&self, key: &str) -> Option<f32> {
        self.item(key).filter(|i| i.whole()).map(|i| i.length)
    }

    /// The hoses of the project (`open`: netlist with the terminal sides apart) with the length and
    /// the bends of their 3D route where they have one from device to device (one to a device that is
    /// not placed ends at the cable gland), otherwise as [`crate::fluid::hoses`] routes them.
    pub fn hoses(&self, prj: &Project, open: &Netlist) -> Vec<crate::fluid::Hose> {
        use crate::fluid::{hoses_by, route, TubeRoute};
        let tubes: HashMap<&str, &RoutedItem> = self.items.iter().filter(|i| i.kind == RouteKind::Tube && i.whole()).map(|i| (i.key.as_str(), i)).collect();
        let placed = |p: PinRef| panel::locate(prj, &prj.pages[p.page].symbols[p.sym].tag).is_some();
        let names = |item: &RoutedItem| item.enclosures.iter().filter_map(|&k| prj.layout.enclosures.get(k)).map(|e| e.name.as_str()).collect::<Vec<_>>().join(" / ");
        hoses_by(prj, open, |a, b, key| match tubes.get(key).filter(|_| placed(a) && placed(b)) {
            // The cut length of the hose adds the allowance, which the length of the item has already.
            Some(item) => Some(TubeRoute { enclosure: names(item), length: (item.length - 2.0 * prj.fluid.allowance) / 1000.0, bends: item.bends }),
            None => route(prj, a, b),
        })
    }

    /// Bundles an item runs in.
    pub fn bundles_of(&self, item: usize) -> Vec<usize> {
        (0..self.bundles.len()).filter(|&b| self.bundles[b].items.contains(&item)).collect()
    }

    /// What of this routing, of an earlier state of a project with `enclosures`
    /// enclosures, is shown until the routing of the current state is ready: the cables
    /// and tubes in enclosures that still exist. Wires (their indices may have changed),
    /// bundles and branches are left out.
    pub fn interim(&self, enclosures: usize) -> Routing {
        let fits = |k: usize| k < enclosures;
        let kept = |i: &&RoutedItem| {
            i.kind != RouteKind::Wire && i.enclosures.iter().all(|&k| fits(k)) && i.legs.iter().all(|l| fits(l.enclosure)) && i.ends.iter().all(|e| e.enclosure.is_none_or(fits))
        };
        Routing {
            items: self.items.iter().filter(kept).cloned().collect(),
            paths: self.paths.iter().filter(|p| fits(p.enclosure)).cloned().collect(),
            shields: self.shields.clone(),
            changes: self.changes.clone(),
            problems: self.problems.clone(),
            ..Routing::default()
        }
    }
}

// ---------------------------------------------------------------------- analysis

/// Key of a routed wire.
pub fn wire_key(w: &RoutedWire) -> String {
    format!("{}|{}", w.from, w.to)
}

/// The ends of the wire `key` at the connection points of its devices, however it is laid (a
/// wire along the ducts of the mounting plate has its ends on the plate).
pub fn wire_ends(prj: &Project, conns: &[Connection], key: &str) -> Option<[End; 2]> {
    let named = |c: &&Connection| {
        let [a, b] = [c.a, c.b].map(|p| crate::netlist::pin_designation(prj, p));
        key.split_once('|').is_some_and(|k| k == (&a, &b) || k == (&b, &a))
    };
    let c = conns.iter().find(named)?;
    let pos = panel::positions(&prj.layout);
    Some([c.a, c.b].map(|p| device_end(prj, &pos, &prj.pages[p.page].symbols[p.sym].tag, &[p])))
}

/// The wire is routed in 3D (instead of along the cable ducts of the mounting plate):
/// every wire with [`RoutingRules::wires_3d`], the wires of a room and of a cabinet
/// without cable ducts always ([`between_points`]) and a wire with control points
/// (it is led through them), never a wire to the door. A wire led by routing rules keeps to
/// the ducts and paths they name. One in the bundle of a harness is drawn along it.
pub fn wire_in_3d(layout: &Layout, w: &RoutedWire) -> bool {
    w.bundled.is_some() || (between_points(layout, w) || !w.ruled.led && (layout.routing.wires_3d || has_controls(layout, w))) && w.door == (None, None) && !w.links_one_device()
}

/// Where a route with these ends crosses the hinge of a swing frame: one of its ends
/// is on the frame and the other is not (on the mounting plate, a wall, another plane
/// or outside the cabinet). The enclosure of the frame, the point beside its hinge edge
/// at the height of the end on it (layout coordinates, `pos`: [`panel::positions`]) and
/// the name of the frame.
fn swing_crossing(prj: &Project, pos: &[V3], ends: &[End; 2]) -> Option<(usize, V3, String)> {
    let frame = |end: &End| -> Option<(usize, u64)> {
        let k = end.enclosure?;
        let e = prj.layout.enclosures.get(k)?;
        let pl = panel::plane_of(e, e.item(end.item?)?.face)?;
        (pl.kind == panel::PlaneKind::SwingFrame).then_some((k, pl.id))
    };
    let (a, b) = (frame(&ends[0]), frame(&ends[1]));
    if a == b {
        return None;
    }
    let (on, (k, id)) = match (a, b) {
        (Some(f), _) => (&ends[0], f),
        (None, Some(f)) => (&ends[1], f),
        (None, None) => return None,
    };
    let e = &prj.layout.enclosures[k];
    let pl = panel::plane(e, id)?;
    let y = on.point.map_or(e.height / 2.0, |q| q[1] - pos[k][1]);
    Some((k, add(panel::planes::hinge_point(e, pl, y), pos[k]), pl.name.clone()))
}

/// The wire has control points: it is routed in 3D through them from connection point
/// to connection point. Those of a wire led by routing rules are not used.
pub fn has_controls(layout: &Layout, w: &RoutedWire) -> bool {
    !w.ruled.led && layout.lays_by_hand() && manual::in_cabinet(layout, &wire_key(w), [w.door.0.is_some(), w.door.1.is_some()])
}

/// The wire runs from connection point to connection point through the space (not
/// down to the mounting plate and along it): in a room (it has no mounting plate, the
/// wires run between the devices on its walls like cables), and in a cabinet without
/// cable ducts on its mounting plate (at either end of the wire): without ducts to lay
/// them in, wires laid along the plate would run through the devices and each other.
pub fn between_points(layout: &Layout, w: &RoutedWire) -> bool {
    panel::route_rules::runs_between_points(layout, (w.enclosure, w.last_enclosure()), w.items)
}

/// A wire from a device on the door to one on a mounting plane of the same cabinet: it
/// runs along the door and over its hinge like every wire of the door, and from where
/// it comes onto the mounting plate through the space to the plane, like the other
/// wires of the plane ([`on_plane`]); one with control points in the cabinet through them
/// from where its loop round the hinge ends ([`loop_end`]). Its route in the routing is that second part.
pub fn door_to_plane(layout: &Layout, w: &RoutedWire) -> bool {
    w.legs.is_empty() && (w.door.0.is_some() != w.door.1.is_some()) && (on_plane(layout, w) || has_controls(layout, w))
}

/// The route in the cabinet of a wire from the door ([`door_to_plane`]) begins at the door;
/// one led by hand runs in the order of the wire.
pub fn from_the_door(layout: &Layout, w: &RoutedWire) -> bool {
    w.door.0.is_some() || !has_controls(layout, w)
}

/// Where the loop round the hinge of a wire from the door ends that is led through control
/// points in the cabinet (enclosure coordinates): there its route in the cabinet starts.
pub fn loop_end(layout: &Layout, w: &RoutedWire) -> Option<V3> {
    if !door_to_plane(layout, w) || !has_controls(layout, w) {
        return None;
    }
    let (at, route) = if w.door.0.is_some() { (w.door.0, &w.door_routes.0) } else { (w.door.1, &w.door_routes.1) };
    panel::loop_end(layout.enclosures.get(w.enclosure)?, at?, route.as_ref()?)
}

/// What a wire from the door to a mounting plane ([`door_to_plane`]) is longer than its
/// way in the cabinet: along the door and over its hinge, with the reserve (what was
/// estimated for its way up to the plane is the way that is routed).
fn door_side(prj: &Project, w: &RoutedWire) -> f32 {
    let e = &prj.layout.enclosures[w.enclosure];
    let up = [w.terminals.0, w.terminals.1].into_iter().flatten().map(|t| panel::way_to_plate(e, t).1).sum::<f32>();
    w.length - w.plate_length() - up
}

/// An end of the wire is on a mounting plane: the wire runs through the space from the
/// plane to its other end (over the edge of the sheet or through a cutout in it, in the
/// cable ducts of the plane and of the mounting plate), not along the mounting plate
/// only.
pub fn on_plane(layout: &Layout, w: &RoutedWire) -> bool {
    panel::route_rules::on_plane(layout, w.items)
}

/// Wires and cables run freely through the enclosure: it has no open cable duct to lay
/// them in (a cabinet: on its mounting plate; a room: on none of its faces), no routing
/// path for them and is no rack with cable ways of its own. There they are tied into
/// bundles where they run the same way, and in a cabinet they keep to its back and its
/// sides ([`grid::Space::mark_loose`]).
pub fn runs_freely(e: &panel::Enclosure) -> bool {
    let duct = |i: &PanelItem| i.is_open_duct() && e.routes_in_ducts_of(i.face);
    let path = |p: &RoutingPath| !p.closed && (p.kind.accepts(RouteKind::Wire) || p.kind.accepts(RouteKind::Cable));
    !e.items.iter().any(duct) && !e.paths.iter().any(path) && !panel::is_rack(e)
}

/// A wire or cable `diameter` mm thick is tied into bundles with others in the
/// enclosure: it runs freely there ([`runs_freely`]) and is thin enough for it (a
/// quarter of a cell of the routing there, [`grid::tied_thickness`]: a thicker one is
/// laid on a way of its own). Tubes are tied to nothing.
pub fn ties_in(layout: &Layout, e: &panel::Enclosure, kind: RouteKind, diameter: f32) -> bool {
    let cell = layout.routing.grid.max(if e.is_room() { room::ROOM_GRID } else { 5.0 });
    kind != RouteKind::Tube && runs_freely(e) && diameter <= grid::tied_thickness(cell)
}

/// Outer diameter of a cable: as set, otherwise from its cores and cross-section.
pub fn cable_diameter(c: &Cable) -> f32 {
    if c.diameter > 0.0 {
        return c.diameter;
    }
    let n = c.core_list().len().max(2) as f32;
    let core = crate::harness::outer_diameter(&c.cross_section);
    // Cores laid up round, plus the sheath (and the shield).
    core * (1.0 + 0.5 * n).sqrt() * 1.2 + 2.0 + if is_shielded(c) { 1.0 } else { 0.0 }
}

/// Outer diameter of a tube from its nominal size ("8 mm", "DN25").
pub fn tube_diameter(size: &str) -> f32 {
    let digits: String = size.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',').collect();
    digits.replace(',', ".").parse::<f32>().ok().filter(|v| *v > 0.0).unwrap_or(8.0)
}

fn in_subgroup(prj: &Project, number: &str, subgroup: &str) -> bool {
    crate::parts::find_part(prj, None, number).is_some_and(|p| p.subgroup == subgroup)
}

/// Items of a subgroup (accessories) in an enclosure.
pub fn accessories<'a>(prj: &'a Project, ei: usize, subgroup: &str) -> Vec<&'a PanelItem> {
    prj.layout.enclosures[ei].items.iter().filter(|i| i.kind == ItemKind::Accessory && in_subgroup(prj, &i.part, subgroup)).collect()
}

/// The ways for cables into an enclosure: cable glands and cable entry flanges (a
/// membrane taking several large cables).
pub fn entries(prj: &Project, ei: usize) -> Vec<&PanelItem> {
    let mut v = accessories(prj, ei, "Cable gland");
    v.extend(accessories(prj, ei, "Cable entry"));
    v
}

/// The cable glands the cables routed so far go through (by item id), and where they
/// go through them; the places the cables and tubes took in the wall penetrations they
/// pass (by item id: how far beside and below the middle of the opening, and how thick).
#[derive(Default)]
pub struct Glands {
    taken: HashMap<u64, usize>,
    through: HashMap<u64, Vec<V3>>,
    passed: HashMap<u64, Vec<([f32; 2], f32)>>,
}

impl Glands {
    /// Where a cable of `diameter` goes through the entry `g` (`at`: a point of its
    /// face by the offset from its middle): a cable gland at its middle; a cable entry
    /// flange at a place of its own along its membrane (part data `Cutout`, the places
    /// the cable's thickness and a centimetre apart), the free one nearest to where the
    /// cable heads (`near`), the middle where none is free.
    pub fn slot(&mut self, prj: &Project, g: &PanelItem, diameter: f32, at: impl Fn([f32; 2]) -> V3, near: V3) -> V3 {
        let middle = at([0.0; 2]);
        let cutout = (in_subgroup(prj, &g.part, "Cable entry")).then(|| panel::part_by_number(prj, &g.part).and_then(|p| p.tech_value("Cutout").map(panel::busbars::numbers))).flatten().filter(|c| c.len() >= 2);
        let through = self.through.entry(g.id).or_default();
        let q = match cutout {
            Some(c) => {
                let (long, axis) = if c[0] >= c[1] { (c[0], 0) } else { (c[1], 1) };
                let pitch = diameter + 10.0;
                let n = ((long - diameter) / 2.0 / pitch).floor().max(0.0) as i32;
                let free = |q: &V3| through.iter().all(|t| dist(*t, *q) >= pitch - 1.0);
                (-n..=n)
                    .map(|k| {
                        let mut off = [0.0; 2];
                        off[axis] = k as f32 * pitch;
                        at(off)
                    })
                    .filter(free)
                    .min_by(|a, b| manhattan(*a, near).total_cmp(&manhattan(*b, near)))
                    .unwrap_or(middle)
            }
            None => middle,
        };
        through.push(q);
        q
    }

    /// The way through a wall penetration for a cable or tube of `diameter` that comes
    /// from `from` in the room before it and goes on to `to` in the room behind (room
    /// coordinates of each): at a place of its own in the opening, its thickness and a
    /// centimetre from the ones that went through before it, the free place nearest to
    /// the middle (in the middle row first, on the side its nearer end lies on: there
    /// it has the least room to pass the ones beside it before the wall); in the middle
    /// where none is free. Other ways between rooms as they are.
    pub fn through_wall(&mut self, prj: &Project, link: panel::WallLink, diameter: f32, from: V3, to: V3) -> panel::WallLink {
        if link.via != panel::Via::Wall {
            return link;
        }
        // The opening is an item of one of the two rooms: places count to the right
        // seen from inside that one.
        let item = |ri: usize| prj.layout.enclosures.get(ri).and_then(|e| e.item(link.item));
        let (it, side) = match (item(link.from), item(link.to)) {
            (Some(it), _) => (it, 1.0),
            (None, Some(it)) => (it, -1.0),
            (None, None) => return link,
        };
        // Along the wall, across the way through it: the same way seen from both rooms.
        let across = |leave: V3, by: f32| [-leave[2] * by, 0.0, leave[0] * by];
        let (ua, ub) = (across(link.leave[0], 1.0), across(link.leave[1], -1.0));
        let comes = if dist(from, link.a) <= dist(to, link.b) { dot(sub(from, link.a), ua) } else { dot(sub(to, link.b), ub) } * side;
        let pitch = diameter + 10.0;
        let most = |size: f32| ((size - diameter) / 2.0 / pitch).floor().max(0.0) as i32;
        let (n, m) = (most(it.w), most(it.h));
        let taken = self.passed.entry(link.item).or_default();
        let free = |off: [f32; 2]| taken.iter().all(|(t, d)| (t[0] - off[0]).hypot(t[1] - off[1]) >= (diameter + d) / 2.0 + 9.0);
        let off = (-m..=m)
            .flat_map(|j| (-n..=n).map(move |k| (j, k)))
            .filter(|&(j, k)| free([k as f32 * pitch, j as f32 * pitch]))
            .min_by_key(|&(j, k)| (j.abs(), k.abs(), k as f32 * comes < 0.0, j, k))
            .map_or([0.0; 2], |(j, k)| [k as f32 * pitch, j as f32 * pitch]);
        taken.push((off, diameter));
        let down = [0.0, off[1], 0.0];
        panel::WallLink { a: add(add(link.a, scale(ua, off[0] * side)), down), b: add(add(link.b, scale(ub, off[0] * side)), down), ..link }
    }

    /// The entry for a cable of `diameter` among the `candidates` (each with how far it
    /// is from where the cable heads): a cable gland takes one cable, a cable entry
    /// flange as many as have places along its membrane ([`Glands::slot`]). Of the free
    /// ones the nearest whose clamping range the diameter fits, otherwise the nearest
    /// free one; [`Entry::Taken`] where another cable took every one of them.
    pub fn pick<'a>(&mut self, prj: &Project, candidates: Vec<(&'a PanelItem, f32)>, diameter: f32) -> Entry<'a> {
        if candidates.is_empty() {
            return Entry::None;
        }
        let free = |g: &PanelItem| in_subgroup(prj, &g.part, "Cable entry") || !self.taken.contains_key(&g.id);
        let fits = |g: &PanelItem| panel::clamping_range(prj, &g.part).is_none_or(|(min, max)| diameter >= min && diameter <= max);
        let key = |g: &PanelItem, d: f32| (!fits(g), d);
        let Some(best) = candidates.into_iter().filter(|(g, _)| free(g)).min_by(|a, b| key(a.0, a.1).partial_cmp(&key(b.0, b.1)).unwrap_or(std::cmp::Ordering::Equal).then(a.0.id.cmp(&b.0.id))) else {
            return Entry::Taken;
        };
        *self.taken.entry(best.0.id).or_default() += 1;
        Entry::Through(best.0)
    }
}

/// Where a cable goes into an enclosure ([`Glands::pick`]).
pub enum Entry<'a> {
    /// Through this cable gland or entry flange.
    Through(&'a PanelItem),
    /// The enclosure has no cable entry.
    None,
    /// Another cable took every cable gland of the enclosure.
    Taken,
}

/// Where a device is reached (layout coordinates): the middle of the connection points
/// the schematic connection points `pins` (the cores of a cable) land on, the cores
/// parting there to each of them, otherwise the middle of its front; devices of a placed
/// valve terminal at the terminal ([`panel::locate`]).
pub fn device_end(prj: &Project, pos: &[V3], tag: &str, pins: &[PinRef]) -> End {
    let placement=if let Some(pin)=pins.first() {panel::locate_symbol(prj,&prj.pages[pin.page].symbols[pin.sym])} else {panel::locate(prj,tag)};
    match placement {
        Some((ei, it)) => {
            let e = &prj.layout.enclosures[ei];
            if let Some((q, into)) = e.is_room().then(|| panel::through_wall(e, it)).flatten() {
                // On the outside of a room: the way runs through the wall behind it.
                return End { tag: tag.into(), enclosure: Some(ei), point: Some(add(q, pos[ei])), item: Some(it.id), leave: Some(into), ..Default::default() };
            }
            let mut at: Vec<(V3, V3)> = Vec::new();
            let mut designations: Vec<String> = Vec::new();
            let mut owners=std::collections::BTreeSet::new();
            for pin in pins {
                let symbol=&prj.pages[pin.page].symbols[pin.sym];
                let Some((pi,item))=panel::locate_symbol(prj,symbol) else {return End {tag:tag.into(),..Default::default()};};
                if pi!=ei || item.face!=it.face {return End {tag:tag.into(),..Default::default()};}
                owners.insert(item.id);
                let placed=panel::device_points(prj,item);
                // The upper levels of a multi-level block share the point of the block
                // (see `panel::point_of`).
                if let Some(p)=panel::point_of(prj,&placed,symbol,pin.pin) {
                    if !at.iter().any(|a|a.0==p.pos) {at.push((p.pos,p.dir));designations.push(crate::netlist::pin_designation(prj,*pin));}
                }
            }
            let q = match at.len() {
                0 => [it.x + it.w / 2.0, it.y + it.h / 2.0, it.z + it.d],
                n => at.iter().fold([0.0; 3], |s, q| add(s, q.0)).map(|v| v / n as f32),
            };
            let in_layout = |q: V3| add(panel::face_point(e, it.face, q), pos[ei]);
            let direction = |x: V3| sub(in_layout(add(q, x)), in_layout(q));
            // The route leaves the way the cores leave (where they agree), otherwise
            // away from the face. Cores that come to packed terminals from the front
            // (see `panel::points::TIGHT_TERMINALS`) part from a cable that comes
            // along the strip like the other cores.
            let along = at.iter().filter(|p| p.1[2].abs() < 0.5).fold([0.0; 3], |s, p| add(s, p.1));
            let out = if at.len() > 1 && dist(along, [0.0; 3]) >= 0.5 { along } else { at.iter().fold([0.0; 3], |s, p| add(s, p.1)) };
            // (A cable comes along an axis to cores that leave at an angle.)
            let slanted = at.iter().any(|p| grid::Space::axis_of(p.1).is_none());
            let out = if slanted && at.len() > 1 && dist(out, [0.0; 3]) >= 0.5 { panel::nearest_exit(out).vector() } else { out };
            let leave = if at.is_empty() || dist(out, [0.0; 3]) < 0.5 { direction([0.0, 0.0, 1.0]) } else { direction(out) };
            // The terminals of a strip across the bars the points lie on: the route may
            // pass through those, not through the strip's other terminals.
            let mut parts: Vec<u64> = Vec::new();
            if owners.len()>1 {parts.extend(owners);}
            if let Some(places) = panel::busbars::terminals_on_bars(prj, it) {
                let inside = |sub: &PanelItem, p: V3| p[0] >= sub.x - 0.01 && p[0] <= sub.x + sub.w + 0.01 && p[1] >= sub.y - 0.01 && p[1] <= sub.y + sub.h + 0.01;
                for (k, (sub, ..)) in places.iter().enumerate() {
                    if at.iter().any(|(p, _)| inside(sub, *p)) || (at.is_empty() && inside(sub, q)) {
                        parts.push(part_id(it.id, k));
                    }
                }
            }
            let (cores, exits): (Vec<V3>, Vec<V3>) = if at.len() > 1 { at.into_iter().map(|(q, x)| (in_layout(q), sub(in_layout(add(q, x)), in_layout(q)))).unzip() } else { Default::default() };
            let pins = if cores.is_empty() { Vec::new() } else { designations };
            End { tag: tag.into(), enclosure: Some(ei), point: Some(in_layout(q)), item: Some(it.id), parts, cores, exits, pins, leave: Some(norm(leave)), ..Default::default() }
        }
        None => End { tag: tag.into(), ..Default::default() },
    }
}

/// The id of part `k` of the item `item` in the routing space (a terminal of a strip
/// across the bars): an id of its own, above the ids of the items.
pub fn part_id(item: u64, k: usize) -> u64 {
    item | (k as u64 + 1) << 48
}

/// The nozzles of the device at the end `end` of a tube (layout coordinates: their ends
/// and the directions out of them) and which of them is for its connection point `pin`.
fn end_nozzles(prj: &Project, pos: &[V3], end: &End, pin: PinRef) -> Option<(Vec<(V3, V3)>, usize)> {
    let s = &prj.pages[pin.page].symbols[pin.sym];
    let (ei, it) = panel::locate_symbol(prj, s).filter(|(_, it)| end.item == Some(it.id))?;
    let def = prj.symbol(&s.sym)?;
    let name = s.pins.get(pin.pin).map(String::as_str).or_else(|| def.pins.get(pin.pin).map(|d| d.label))?;
    let all = panel::nozzles(prj, it);
    let k = all.iter().position(|n| n.0 == name)?;
    let e = &prj.layout.enclosures[ei];
    let in_layout = |q: V3| add(panel::face_point(e, it.face, q), pos[ei]);
    let at = all.iter().map(|(_, at, dir)| (in_layout(*at), sub(in_layout(add(*at, *dir)), in_layout(*at)))).collect();
    Some((at, k))
}

/// The two nozzles at the ends of a fitting in a pipe (valve, meter): one opposite the other.
fn in_line(nozzles: &[(V3, V3)]) -> bool {
    nozzles.len() == 2 && crate::parts::vec3::dot(nozzles[0].1, nozzles[1].1) < -0.99
}

/// The fittings in a pipe (see [`in_line`]) that are mounted the other way round, each
/// pipe at the end it comes from (as near as possible to where its other end is): the
/// items at the ends of `hoses` that turned are that much nearer.
fn turned_fittings(prj: &Project, pos: &[V3], hoses: &[(crate::fluid::Hose, [End; 2])]) -> Vec<u64> {
    let mut ways: HashMap<u64, [f32; 2]> = HashMap::new();
    for (h, ends) in hoses {
        for (i, pin) in [h.a, h.b].into_iter().enumerate() {
            let (Some(item), Some(to)) = (ends[i].item, ends[1 - i].point) else { continue };
            let Some((at, k)) = end_nozzles(prj, pos, &ends[i], pin).filter(|(at, _)| in_line(at)) else { continue };
            let way = ways.entry(item).or_default();
            way[0] += dist(at[k].0, to);
            way[1] += dist(at[1 - k].0, to);
        }
    }
    let mut turned: Vec<u64> = ways.into_iter().filter(|(_, w)| w[1] + 1.0 < w[0]).map(|(id, _)| id).collect();
    turned.sort_unstable();
    turned
}

/// A tube at the end `end` at the connection point `pin` of its device ends at the nozzle
/// of the device's model for it (the other end of a fitting `turned` round), the route
/// coming to it from `out` mm straight out of it.
fn at_nozzle(prj: &Project, pos: &[V3], end: &mut End, pin: PinRef, out: f32, turned: &[u64]) {
    let Some((at, k)) = end_nozzles(prj, pos, end, pin) else { return };
    let k = if in_line(&at) && end.item.is_some_and(|id| turned.contains(&id)) { 1 - k } else { k };
    let (tip, dir) = at[k];
    end.nozzle = Some(tip);
    end.point = Some(add(tip, scale(dir, out)));
    end.leave = Some(norm(dir));
}

/// A wire at the end `end` whose connection point it leaves at an angle comes straight out of
/// it for `out` mm, as a tube out of its nozzle; true for such an end.
fn at_slant(end: &mut End, out: f32) -> bool {
    let (Some(tip), Some(dir)) = (end.point, end.leave) else { return false };
    if end.nozzle.is_some() || end.item.is_none() || !end.cores.is_empty() || grid::Space::axis_of(dir).is_some() {
        return false;
    }
    end.nozzle = Some(tip);
    end.point = Some(add(tip, scale(dir, out)));
    true
}

/// The schematic connection points of `cores` at the device `tag`.
fn pins_at(prj: &Project, cores: &[&Connection], tag: &str) -> Vec<PinRef> {
    let at = |p: &PinRef| prj.pages[p.page].symbols[p.sym].tag == tag;
    cores.iter().flat_map(|c| [c.a, c.b]).filter(at).collect()
}

/// Where a cable or tube from the field enters the enclosure: a cable gland
/// ([`Glands::pick`], through it where [`Glands::slot`] says), otherwise the middle of
/// the bottom.
fn entry_end(prj: &Project, pos: &[V3], ei: usize, near: V3, glands: &mut Glands, diameter: f32) -> End {
    let e = &prj.layout.enclosures[ei];
    let at = |it: &PanelItem, off: [f32; 2], depth: f32| add(panel::face_point(e, it.face, [it.x + it.w / 2.0 + off[0], it.y + it.h / 2.0 + off[1], depth]), pos[ei]);
    let candidates: Vec<(&PanelItem, f32)> = entries(prj, ei).into_iter().map(|g| (g, manhattan(at(g, [0.0; 2], 5.0), near))).collect();
    match glands.pick(prj, candidates, diameter) {
        Entry::Through(g) => {
            let point = glands.slot(prj, g, diameter, |off| at(g, off, 5.0), near);
            End { tag: g.part.clone(), enclosure: Some(ei), point: Some(point), item: Some(g.id), leave: Some(norm(sub(at(g, [0.0; 2], 6.0), at(g, [0.0; 2], 5.0)))), ..Default::default() }
        }
        // Through the middle of the bottom: where every gland is taken, an end that
        // the routing reports ([`gland_taken`]).
        Entry::None | Entry::Taken => {
            let q = [e.width / 2.0, e.height - e.wall() - 5.0, (e.mounting_z() + e.depth) / 2.0];
            End { tag: tr("Bottom").to_string(), enclosure: Some(ei), point: Some(add(q, pos[ei])), item: None, leave: Some([0.0, -1.0, 0.0]), ..Default::default() }
        }
    }
}

/// What is to be routed.
#[derive(Clone, PartialEq)]
pub struct Job {
    pub kind: RouteKind,
    pub key: String,
    label: String,
    class: Class,
    pub ends: [End; 2],
    diameter: f32,
    shielded: bool,
    wire: Option<usize>,
    /// Route already known (wires through the cable ducts).
    fixed: Option<Vec<V3>>,
    /// Length to add (wires: from the connection points to the plate).
    extra: f32,
    /// Smallest bend radius in mm; 0: from the rules.
    bend: f32,
    /// How far it runs straight out of each end before it bends (the ferrule or
    /// terminal of a wire there), mm.
    straight: [f32; 2],
    /// Length set in the schematic (hoses), mm; 0: not set.
    set_length: f32,
    /// Page and symbol of a connection point of it, for the messages about it.
    target: Option<(usize, u64)>,
    /// How it is laid in rooms.
    laying: Laying,
    /// A core of a cable from where its sheath ends.
    core: Option<CoreOf>,
    /// The steps of the routing rules for it, in whichever line-up or room.
    steps: Vec<Step>,
    /// Those that name crossings of a door hinge; the cores of a cable have the ones of the cable.
    crossing: Vec<Step>,
    /// What the rules made of the crossings it takes.
    crossed: panel::Ruled,
}

impl Job {
    /// Cross-section (mm²) and smallest bend radius (mm).
    fn area_radius(&self, rules: &RoutingRules) -> (f32, f32) {
        let area = std::f32::consts::PI / 4.0 * self.diameter * self.diameter;
        (area, if self.bend > 0.0 { self.bend } else { rules.bend(self.kind) * self.diameter })
    }

    /// What is routed along a leg through `space` (passing the items `ignore`).
    fn request<'a>(&self, leg: &room::LegPlan, space: &grid::Space, ignore: &'a [u64], rules: &RoutingRules) -> grid::Request<'a> {
        let (area, radius) = self.area_radius(rules);
        let out = |i: usize| self.ends[i].nozzle.zip(self.ends[i].point).map_or(0.0, |(tip, q)| dist(tip, q));
        // Straight out of the ends of the route, not out of a wall it passes.
        let straight = |at: V3| self.ends.iter().zip(self.straight).find(|(e, _)| e.point.is_some_and(|q| dist(q, at) < 0.01)).map_or(0.0, |(_, s)| s);
        grid::Request {
            kind: self.kind,
            class: self.class,
            ignore,
            at: [leg.a, leg.b],
            leave: leg.leave,
            out: [out(0), out(1)],
            straight: [straight(leg.a), straight(leg.b)],
            area,
            turn: (space.cell * 0.5).max(radius),
            half: self.diameter / 2.0,
            avoid: &[],
        }
    }

    /// The items a leg may pass through: the devices at the ends, its cable glands.
    fn ignore(&self, leg: &room::LegPlan) -> Vec<u64> {
        let own = |e: &End| if e.parts.is_empty() { e.item.into_iter().collect() } else { e.parts.clone() };
        self.ends.iter().flat_map(own).chain(leg.ignore.iter().copied()).collect()
    }
}

/// The legs of a route, whether it enters a cabinet through its roof, the length through
/// the walls.
type LegsPlan = (Vec<room::LegPlan>, bool, f32);

/// Threads the searches of one class are spread over: each keeps arrays as large as the
/// largest space it searches.
pub const ROUTING_THREADS: usize = 4;
/// How far at least the route of a tube comes to the nozzle of its device straight out
/// of it, mm.
pub const NOZZLE_OUT: f32 = 30.0;
/// Bend radius of a pipe in diameters: a long-radius elbow.
const PIPE_ELBOW: f32 = 1.5;
/// How far apart at most (in cells of the routing: 150 mm in a cabinet, 300 mm in a
/// room) cable ties hold a bundle of wires and cables that run freely; the first one
/// sits a cell beyond the bends of its routes at its ends and corners.
const TIE_PITCH: f32 = 6.0;

/// The two end tags of a cable: the device most of its cores start at, and the one
/// most of them end at; of as many, the one of the core first in the cable's list of
/// cores (`cores`), then the first by name.
fn cable_ends(prj: &Project, cores: &[String], conns: &[&Connection]) -> Option<(String, String)> {
    let tag = |p: crate::netlist::PinRef| prj.pages[p.page].symbols[p.sym].tag.clone();
    let rank = |c: &Connection| cores.iter().position(|k| *k == c.core).unwrap_or(usize::MAX);
    let most = |tags: Vec<(String, usize)>| {
        let mut count: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for (t, r) in tags {
            let e = count.entry(t).or_insert((0, usize::MAX));
            e.0 += 1;
            e.1 = e.1.min(r);
        }
        count.into_iter().max_by(|a, b| a.1 .0.cmp(&b.1 .0).then(b.1 .1.cmp(&a.1 .1)).then(b.0.cmp(&a.0))).map(|x| x.0)
    };
    let a = most(conns.iter().map(|c| (tag(c.a), rank(c))).collect())?;
    let b = most(conns.iter().map(|c| (tag(c.b), rank(c))).filter(|t| t.0 != a).collect())?;
    Some((a, b))
}

/// The two end tags of a cable: its source and target when it names them (`cable.source`,
/// `cable.target`, devices its cores connect; the cables of the installation), else from
/// its cores, bus cables between the stations and devices of their bus connection.
pub fn cable_end_tags(prj: &Project, c: &Cable, cores: &[&Connection]) -> Option<(String, String)> {
    let named = |k: &str| c.own(prj, k).map(|t| t.into_owned());
    if let (Some(a), Some(b)) = (named("cable.source"), named("cable.target")) {
        let on = |t: &str| cores.iter().any(|x| [x.a, x.b].iter().any(|p| prj.pages[p.page].symbols[p.sym].tag == t));
        if a != b && on(&a) && on(&b) {
            return Some((a, b));
        }
    }
    let bus = || {
        let link = crate::plc_hw::cable_links(prj, &c.tag).into_iter().next()?;
        let tag = |p| crate::plc_hw::port_device(prj, p).map(String::from);
        Some((tag(&link.a)?, tag(&link.b)?))
    };
    cable_ends(prj, &c.core_list(), cores).or_else(bus)
}

/// Where a cable or tube from outside the building comes into room `ri`: the building
/// entry nearest to `near` (layout coordinates); `None` for a room without one.
fn building_entry(prj: &Project, pos: &[V3], ri: usize, near: V3) -> Option<End> {
    let e = &prj.layout.enclosures[ri];
    let at = |it: &PanelItem| panel::entry_point(e, it).map(|q| add(q, pos[ri]));
    let it = panel::entries(e).into_iter().filter(|it| at(it).is_some()).min_by(|a, b| manhattan(at(a).unwrap_or(near), near).total_cmp(&manhattan(at(b).unwrap_or(near), near)).then(a.id.cmp(&b.id)))?;
    Some(End { tag: tr("Building entry").to_string(), enclosure: Some(ri), point: at(it), item: Some(it.id), leave: panel::entry_direction(e, it), ..Default::default() })
}

/// A point `p` of enclosure `k` (layout coordinates) where it is in room `ri` (layout
/// coordinates of the room), by where the enclosure stands in the room.
pub(crate) fn room_point(prj: &Project, pos: &[V3], k: usize, ri: usize, p: V3) -> V3 {
    let poses = panel::site_poses(prj);
    let (e, r) = (&prj.layout.enclosures[k], &prj.layout.enclosures[ri]);
    // Layout coordinates have y down from the top, the site y up from the floor.
    let q = sub(p, pos[k]);
    let w = poses[ri].local(poses[k].apply([q[0], e.height - q[1], q[2]]));
    add([w[0], r.height - w[1], w[2]], pos[ri])
}

/// The location of a device tag (`=F1+LOC-K1` → `LOC`), empty without one.
pub(crate) fn location_of(tag: &str) -> &str {
    let structure = tag.split('-').next().unwrap_or_default();
    structure.rsplit_once('+').map_or("", |(_, loc)| loc)
}

/// A device outside the building: its location is none of the rooms and enclosures
/// of the layout.
fn outside(prj: &Project, tag: &str) -> bool {
    let loc = location_of(tag);
    !loc.is_empty() && !prj.layout.enclosures.iter().any(|e| e.name.trim_start_matches('+') == loc)
}

/// The ends of a cable or tube between two devices: placed devices, or the cable
/// entry of the enclosure the other end is in (the building entry of a room for a
/// device outside the building, also when that device's enclosure stands in the room:
/// the route then comes in through the building entry and on into the enclosure).
/// `None` if neither end is placed, or if the placed one is in a room and the other
/// one is not outside or the room has no building entry.
/// `pins`: the schematic connection points of the cores at `a` and `b`.
fn ends_between(prj: &Project, pos: &[V3], a: &str, b: &str, pins: [&[PinRef]; 2], glands: &mut Glands, diameter: f32) -> Option<[End; 2]> {
    let (ea, eb) = (device_end(prj, pos, a, pins[0]), device_end(prj, pos, b, pins[1]));
    let in_room = |e: &End| e.enclosure.is_some_and(|k| prj.layout.enclosures[k].is_room());
    let entry = |e: &End, p: V3, other: &str| -> Option<End> {
        let k = e.enclosure?;
        let ri = panel::room_of(&prj.layout, k).filter(|_| outside(prj, other))?;
        building_entry(prj, pos, ri, room_point(prj, pos, k, ri, p))
    };
    match (ea.point, eb.point) {
        (None, None) => None,
        (Some(p), None) if in_room(&ea) => outside(prj, b).then(|| building_entry(prj, pos, ea.enclosure?, p).map(|e| [ea.clone(), End { tag: b.into(), ..e }])).flatten(),
        (None, Some(p)) if in_room(&eb) => outside(prj, a).then(|| building_entry(prj, pos, eb.enclosure?, p).map(|e| [End { tag: a.into(), ..e }, eb.clone()])).flatten(),
        (Some(p), None) if entry(&ea, p, b).is_some() => entry(&ea, p, b).map(|e| [ea.clone(), End { tag: b.into(), ..e }]),
        (None, Some(p)) if entry(&eb, p, a).is_some() => entry(&eb, p, a).map(|e| [End { tag: a.into(), ..e }, eb.clone()]),
        // Both in one device group: part of its base.
        _ if ea.item.is_some() && ea.item == eb.item => None,
        (Some(p), None) => Some([ea.clone(), End { tag: b.into(), ..entry_end(prj, pos, ea.enclosure?, p, glands, diameter) }]),
        (None, Some(p)) => Some([End { tag: a.into(), ..entry_end(prj, pos, eb.enclosure?, p, glands, diameter) }, eb]),
        _ => Some([ea, eb]),
    }
}

/// The 3D route of a wire routed through the cable ducts: its stretches on the
/// plates at duct depth, joined through the cable passages.
fn wire_points(layout: &Layout, pos: &[V3], w: &RoutedWire) -> Vec<V3> {
    let mut v = Vec::new();
    for (ei, route, entry, exit) in w.stretch_passages() {
        let z = if route.via_ducts { DUCT_PROFILE.1 / 2.0 } else { 5.0 };
        v.extend(entry);
        v.extend(route.in_space(z).iter().map(|q| add(layout.enclosures[ei].plate_point(crate::geom::p(q[0], q[1]), q[2]), pos[ei])));
        v.extend(exit);
    }
    grid::simplify(v)
}

/// Routes everything of the panel layout in 3D: cables (as a whole, field cables to
/// their cable gland), tubes, and the wires (`wiring`; with
/// [`RoutingRules::wires_3d`] their routes are replaced by the 3D routes). Classes
/// are routed one after the other (power first), so that later ones keep their
/// distance; frozen routes are kept while they are still possible.
pub fn analyse(prj: &Project, wiring: &mut [RoutedWire], conns: &[Connection], open: &Netlist) -> Routing {
    analyse_with(prj, wiring, conns, open, &|_, _| {})
}

/// Like [`analyse`], telling `progress` how many of all routes are done before each.
pub fn analyse_with(prj: &Project, wiring: &mut [RoutedWire], conns: &[Connection], open: &Netlist, progress: &dyn Fn(usize, usize)) -> Routing {
    let listed = jobs(prj, wiring, conns, open);
    queries::RouteQueries::default().routing(prj, wiring, listed, progress)
}

/// What a routing keeps for the next one: its inputs and result, reused while they
/// stay the same (edits of the schematic that change no route).
#[derive(Clone, Default)]
pub struct Cache {
    /// Shared with the copies of this one, which are made for every edit.
    last: Option<Arc<Last>>,
    /// The project of `last` ([`without_drawn`]), or a later one it holds for too ([`reads_alike`]).
    project: Option<Arc<Project>>,
    /// What the jobs of `last` were made of.
    seen: Option<Seen>,
    /// How often the jobs were listed.
    listed: usize,
    /// A routing searched elsewhere, for the next search here ([`Cache::adopt`]).
    searched: Option<Box<Searched>>,
    /// The routing by components, for the routing that has to be searched ([`queries`]).
    queries: queries::RouteQueries,
}

/// A routing as it is handed from one build of a project to another: the language it
/// was searched in (none: it has no translated text and is of any language), the
/// wiring before and after it, and the routing.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Searched {
    lang: String,
    wiring: Vec<RoutedWire>,
    routed: Vec<RoutedWire>,
    routing: Routing,
}

impl Cache {
    /// How often the query of this name ran ([`queries`]); `route_jobs`: how often everything to be routed was
    /// listed ([`jobs`]) to tell whether the routing is still the one kept.
    pub fn recomputed(&self, name: &str) -> usize {
        if name == "route_jobs" { self.listed } else { self.queries.recomputed(name) }
    }

    /// The routing kept here as text, for [`Cache::adopt`] of a build of the same
    /// project elsewhere (another process, the worker of a web page); none before the
    /// first routing.
    pub fn searched(&self) -> Option<String> {
        let last = self.last.as_deref()?;
        let searched = Searched { lang: last.lang.code().to_string(), wiring: last.wiring.clone(), routed: last.routed.clone(), routing: last.routing.clone() };
        serde_json::to_string(&searched).ok()
    }

    /// Takes a routing searched elsewhere ([`Cache::searched`]): the next routing that
    /// would have to be searched is this one, if it is of the same wiring and language. Only the next
    /// [`analyse_cached`] takes it: one it has no use for is dropped, not kept for a later project.
    pub fn adopt(&mut self, searched: &str) -> Result<(), String> {
        self.searched = Some(Box::new(serde_json::from_str(searched).map_err(|e| e.to_string())?));
        Ok(())
    }

    /// A routing ([`Cache::searched`]) as one of any language, for a routing known to
    /// have no translated text (the same in several languages).
    pub fn for_any_language(searched: &str) -> Result<String, String> {
        let mut searched: Searched = serde_json::from_str(searched).map_err(|e| e.to_string())?;
        searched.lang.clear();
        serde_json::to_string(&searched).map_err(|e| e.to_string())
    }
}

/// What [`jobs`] reads beside the wiring and what [`Cache`] holds of the project. While it is as it was the jobs are the
/// same and are not listed again.
#[derive(Clone)]
struct Seen {
    pages: crate::model::PageList,
    conns: Arc<Vec<Connection>>,
    open: Arc<Netlist>,
}

impl Seen {
    fn new(prj: &Project, conns: &Arc<Vec<Connection>>, open: &Arc<Netlist>) -> Seen {
        Seen { pages: prj.pages.clone(), conns: conns.clone(), open: open.clone() }
    }

    /// The jobs read the devices of the symbols and the connections, not where a symbol is drawn. Only the hoses are read
    /// from the pages as they are drawn ([`crate::fluid::hoses`]), those their nets run over.
    fn holds(&self, prj: &Project, conns: &Arc<Vec<Connection>>, open: &Arc<Netlist>) -> bool {
        fn same<T: PartialEq>(a: &Arc<T>, b: &Arc<T>) -> bool {
            Arc::ptr_eq(a, b) || **a == **b
        }
        if self.pages.len() != prj.pages.len() || !same(&self.conns, conns) || !same(&self.open, open) {
            return false;
        }
        let pages = self.pages.as_arcs().iter().zip(prj.pages.as_arcs()).enumerate();
        let mut changed = pages.filter(|(_, (a, b))| !Arc::ptr_eq(a, b)).peekable();
        if changed.peek().is_none() {
            return true;
        }
        let hoses = open.nets.iter().filter(|n| n.fluid && !n.mixed);
        let drawn: HashSet<usize> = hoses.flat_map(|n| n.pins.iter().map(|p| p.page).chain(n.wires.iter().map(|w| w.0))).collect();
        changed.all(|(pi, (a, b))| if drawn.contains(&pi) { **a == **b } else { panel::same_devices(a, b) })
    }
}

#[derive(Clone)]
struct Last {
    lang: openecraft_i18n::Lang,
    jobs: Vec<Job>,
    /// The solids the routes keep clear of that come from the pages ([`strips_on_bars`]).
    strips: StripsOnBars,
    /// The wiring before and after the routing.
    wiring: Vec<RoutedWire>,
    routed: Vec<RoutedWire>,
    routing: Routing,
}

/// Like [`analyse_with`], taking the routing from `cache` when nothing it depends on
/// changed, and keeping this one there.
pub fn analyse_cached(prj: &Project, wiring: &mut [RoutedWire], conns: &Arc<Vec<Connection>>, open: &Arc<Netlist>, cache: &mut Cache, progress: &dyn Fn(usize, usize)) -> Routing {
    match lookup(prj, wiring, conns, open, cache) {
        Ok(routing) => {
            // One searched elsewhere is of this project: a later one of the same wiring would take it.
            cache.searched = None;
            routing
        }
        Err(listed) => {
            let lang = openecraft_i18n::lang();
            let jobs = listed.unwrap_or_else(|| {
                cache.listed += 1;
                jobs(prj, wiring, conns, open)
            });
            let before = wiring.to_vec();
            let routing = match cache.searched.take().filter(|s| (s.lang.is_empty() || s.lang == lang.code()) && s.wiring == before && s.routed.len() == before.len()) {
                Some(searched) => {
                    wiring.clone_from_slice(&searched.routed);
                    searched.routing
                }
                None => cache.queries.routing(prj, wiring, jobs.clone(), progress),
            };
            cache.project = Some(Arc::new(without_drawn(prj)));
            cache.last = Some(Arc::new(Last { lang, jobs, strips: strips_on_bars(prj), wiring: before, routed: wiring.to_vec(), routing: routing.clone() }));
            cache.seen = Some(Seen::new(prj, conns, open));
            routing
        }
    }
}

/// The routing kept in `cache` if nothing it depends on changed (`wiring` routed as
/// with it); `None` where it would have to be searched.
pub fn kept(prj: &Project, wiring: &mut [RoutedWire], conns: &Arc<Vec<Connection>>, open: &Arc<Netlist>, cache: &mut Cache) -> Option<Routing> {
    lookup(prj, wiring, conns, open, cache).ok()
}

/// The terminals of the strips across busbars by enclosure and item, each a solid of its own.
type StripsOnBars = Vec<HashMap<u64, Vec<PanelItem>>>;

/// What the router reads from the pages beside its jobs ([`grid::item_parts`]): a terminal stands on a bar whether or not
/// anything is connected to it.
fn strips_on_bars(prj: &Project) -> StripsOnBars {
    prj.layout.enclosures.iter().map(|e| grid::item_parts(prj, e)).collect()
}

/// The project as [`Cache`] holds it: without its pages, which the routing takes only through the jobs and the
/// [`strips_on_bars`], and its harnesses, which it does not read.
fn without_drawn(prj: &Project) -> Project {
    Project { pages: Default::default(), harnesses: Vec::new(), ..prj.clone() }
}

/// How the project `now` stands to `was`, the one the routing `last` was made of (both [`without_drawn`]).
#[derive(Clone, Copy, PartialEq)]
enum Reads {
    /// The same.
    Same,
    /// Other devices, or the counter of new ids: nothing the router reads. What is to be routed may be different.
    Alike,
    Other,
}

/// The router looks up the rows and the ids of devices by their tags only: those of the panel layout, of the fluid devices,
/// which stand where their group or the device they belong to stands, and of the ends of its jobs. Any other device may
/// come, go, change or get another tag. All other fields of the project count, so that a new one does too.
fn reads_alike(was: &Project, now: &mut Project, last: &Last) -> Reads {
    if *was == *now {
        return Reads::Same;
    }
    let (names, devices, next_id) = (now.names.clone(), now.devices.clone(), now.next_id);
    (now.names, now.devices, now.next_id) = (was.names.clone(), was.devices.clone(), was.next_id);
    let same = *was == *now;
    (now.names, now.devices, now.next_id) = (names, devices, next_id);
    if !same {
        return Reads::Other;
    }
    let placed = now.layout.enclosures.iter().flat_map(|e| [&e.device_tag, &e.owner_device].into_iter().chain(e.items.iter().flat_map(|i| [&i.tag, &i.owner_device]))).map(String::as_str);
    let groups = now.fluid.groups.iter().flat_map(|g| std::iter::once(&g.tag).chain(&g.members));
    let links = now.fluid.links.iter().flat_map(|(tag, linked)| std::iter::once(tag).chain(linked));
    let ends = last.jobs.iter().flat_map(|j| &j.ends).map(|e| e.tag.as_str());
    let read: HashSet<&str> = placed.chain(groups.chain(links).map(|t| t.as_str())).chain(ends).collect();
    if read.into_iter().all(|tag| was.names.get(tag) == now.names.get(tag) && was.devices.get(tag) == now.devices.get(tag)) { Reads::Alike } else { Reads::Other }
}

/// The kept routing, or the jobs where they had to be listed to tell that it is another one.
fn lookup(prj: &Project, wiring: &mut [RoutedWire], conns: &Arc<Vec<Connection>>, open: &Arc<Netlist>, cache: &mut Cache) -> Result<Routing, Option<Vec<Job>>> {
    let same = |l: &Arc<Last>| l.lang == openecraft_i18n::lang() && l.wiring == *wiring;
    let (Some(last), Some(was)) = (cache.last.clone().filter(same), cache.project.clone()) else { return Err(None) };
    let mut now = without_drawn(prj);
    let reads = reads_alike(&was, &mut now, &last);
    if reads == Reads::Other {
        return Err(None);
    }
    // The jobs and the strips on busbars read more devices than the router looks up, and the pages. Pages that hold the same
    // devices ([`Seen::holds`]) have the same terminals.
    if reads == Reads::Alike || !cache.seen.as_ref().is_some_and(|s| s.holds(prj, conns, open)) {
        if last.strips != strips_on_bars(prj) {
            return Err(None);
        }
        cache.listed += 1;
        let listed = jobs(prj, wiring, conns, open);
        if listed != last.jobs {
            return Err(Some(listed));
        }
        // Other inputs, the same jobs: the next edit is compared with these.
        cache.seen = Some(Seen::new(prj, conns, open));
        if reads == Reads::Alike {
            cache.project = Some(Arc::new(now));
        }
    }
    wiring.clone_from_slice(&last.routed);
    Ok(last.routing.clone())
}

/// The cores of the cable `c` between the devices `tags` that run on their own from where its
/// sheath ends ([`RouteControl::strip`]); the cable then ends there (`ends`).
fn core_jobs(prj: &Project, pos: &[V3], c: &Cable, cores: &[&Connection], tags: [&str; 2], ends: &mut [End; 2]) -> Vec<Job> {
    let mut jobs = Vec::new();
    let Some(set) = manual::control(&prj.layout, &c.tag) else { return jobs };
    let rules = &prj.layout.routing;
    for (i, end) in ends.iter_mut().enumerate() {
        let Some(mark) = set.strip[i].filter(|_| end.tag == tags[i] && end.point.is_some()) else { continue };
        let Some(k) = prj.layout.enclosures.iter().position(|e| e.id == mark.enclosure) else { continue };
        let Some(q) = manual::place(&prj.layout.enclosures[k], &mark, cable_diameter(c) / 2.0, rules.clearance.max(0.0)) else { continue };
        let from = End { tag: c.tag.clone(), enclosure: Some(k), point: Some(add(q, pos[k])), item: end.item, ..Default::default() };
        let before = jobs.len();
        let lineup = panel::lineup_of(&prj.layout, k);
        let mut apart = Vec::new();
        for x in cores {
            let Some((pin, far)) = core_pin(prj, x, tags, i) else { continue };
            let to = device_end(prj, pos, &prj.pages[pin.page].symbols[pin.sym].tag, &[pin]);
            if to.point.is_none() || !to.enclosure.is_some_and(|e| lineup.contains(&e)) {
                apart.push(crate::netlist::pin_designation(prj, pin));
                continue;
            }
            let name = [&x.core, &x.color].into_iter().find(|t| !t.is_empty()).cloned().unwrap_or_default();
            let section = if x.cross_section.is_empty() { &c.cross_section } else { &x.cross_section };
            jobs.push(Job {
                kind: RouteKind::Wire,
                key: format!("{}|{}", crate::netlist::pin_designation(prj, far), crate::netlist::pin_designation(prj, pin)),
                label: format!("{} {}", c.tag, name).trim_end().to_string(),
                class: class_of_cable(prj, c, cores),
                ends: [from.clone(), to],
                diameter: crate::harness::outer_diameter(section),
                shielded: false,
                wire: None,
                fixed: None,
                extra: prj.layout.wire_reserve,
                bend: 0.0,
                straight: [0.0; 2],
                set_length: 0.0,
                target: Some((pin.page, prj.pages[pin.page].symbols[pin.sym].id)),
                laying: Laying::Surface,
                core: Some(CoreOf { cable: c.tag.clone(), core: name, color: x.color.clone(), end: i }),
                steps: Vec::new(),
                crossing: Vec::new(),
                crossed: panel::Ruled::default(),
            });
        }
        if jobs.len() > before {
            *end = End { tag: end.tag.clone(), apart, ..from };
        }
    }
    jobs
}

/// The connection point of the core `x` at the end `end` of its cable between the devices `tags`,
/// and the one at its other end: at another device than that of the end where the core goes there.
/// A core to neither of them: the end it is at by where its devices are placed.
fn core_pin(prj: &Project, x: &Connection, tags: [&str; 2], end: usize) -> Option<(PinRef, PinRef)> {
    let tag = |p: PinRef| prj.pages[p.page].symbols[p.sym].tag.as_str();
    let (a, b) = (tag(x.a), tag(x.b));
    let turned = if [a, b].iter().any(|t| tags.contains(t)) {
        (a == tags[1] && b != tags[1]) || (b == tags[0] && a != tags[0])
    } else {
        let at = |t: &str| panel::locate(prj, t).map(|(k, _)| panel::lineup_of(&prj.layout, k));
        let (ends, pins) = (tags.map(at), [at(a), at(b)]);
        let fits = |p: usize, e: usize| usize::from(pins[p] == ends[e]);
        fits(1, 0) + fits(0, 1) > fits(0, 0) + fits(1, 1)
    };
    let pins = if turned { [x.b, x.a] } else { [x.a, x.b] };
    (tag(pins[end]) != tags[1 - end]).then_some((pins[end], pins[1 - end]))
}

/// The connection points of the cores of a cable between the devices `tags` that go to another
/// device in the line-up of its end `end` (`i`) than the one the cable ends at.
fn cores_apart(prj: &Project, pos: &[V3], cores: &[&Connection], tags: [&str; 2], i: usize, end: &End) -> Vec<String> {
    let Some(k) = end.enclosure.filter(|_| panel::locate(prj, tags[i]).is_some()) else { return Vec::new() };
    let lineup = panel::lineup_of(&prj.layout, k);
    let other = |p: &PinRef| {
        let tag = &prj.pages[p.page].symbols[p.sym].tag;
        *tag != tags[i] && {
            let to = device_end(prj, pos, tag, &[*p]);
            to.item != end.item && to.enclosure.is_some_and(|k| lineup.contains(&k))
        }
    };
    cores.iter().filter_map(|x| core_pin(prj, x, tags, i)).map(|(p, _)| p).filter(other).map(|p| crate::netlist::pin_designation(prj, p)).collect()
}

/// What is stripped of the cables: as far as the longest core of each end runs, its reserve
/// with it, rounded up like the wires. It belongs to the length of the cable.
fn stripped_lengths(items: &mut [RoutedItem], rules: &RoutingRules) {
    let round = |v: f32, kind: RouteKind| {
        let step = rules.cut(kind).max(1.0);
        (v / step).ceil() * step
    };
    let mut longest: HashMap<(String, usize), f32> = HashMap::new();
    for (it, c) in items.iter().filter(|i| i.routed()).filter_map(|i| i.core.as_ref().map(|c| (i, c))) {
        let at = longest.entry((c.cable.clone(), c.end)).or_default();
        *at = at.max(it.length);
    }
    for it in items.iter_mut().filter(|i| i.kind == RouteKind::Cable && i.routed()) {
        let now = [0, 1].map(|i| longest.get(&(it.key.clone(), i)).map_or(0.0, |v| round(*v, RouteKind::Wire)));
        if now != it.stripped {
            it.length += now[0] + now[1] - it.stripped[0] - it.stripped[1];
            it.cut = round(it.length, RouteKind::Cable);
            it.stripped = now;
        }
    }
}

/// The cables to be routed, the thickest first.
fn cable_jobs(prj: &Project, conns: &[Connection], pos: &[V3], glands: &mut Glands, jobs: &mut Vec<Job>) {
    let rules = panel::WireRules::new(&prj.layout);
    let mut cores_of: HashMap<&str, Vec<&Connection>> = HashMap::new();
    for x in conns {
        cores_of.entry(x.cable.as_str()).or_default().push(x);
    }
    let mut cables: Vec<&Cable> = prj.cables.iter().collect();
    cables.sort_by(|a, b| cable_diameter(b).total_cmp(&cable_diameter(a)).then(a.tag.cmp(&b.tag)));
    for c in cables {
        let cores = cores_of.get(c.tag.as_str()).cloned().unwrap_or_default();
        let Some((a, b)) = cable_end_tags(prj, c, &cores) else { continue };
        let Some(mut ends) = ends_between(prj, pos, &a, &b, [&pins_at(prj, &cores, &a), &pins_at(prj, &cores, &b)], glands, cable_diameter(c)) else { continue };
        for (i, end) in ends.iter_mut().enumerate() {
            end.apart = cores_apart(prj, pos, &cores, [&a, &b], i, end);
        }
        let class = class_of_cable(prj, c, &cores);
        let potential = panel::network::potential_of_cable(&cores);
        let steps = panel::route_rules::cable_steps(&prj.layout, &c.tag, potential, class);
        let crossing = rules.crossing_steps(panel::route_rules::Laying::Cable, potential, class);
        let shielded = is_shielded(c);
        let mut stripped = core_jobs(prj, pos, c, &cores, [&a, &b], &mut ends);
        stripped.iter_mut().for_each(|j| j.crossing.clone_from(&crossing));
        let whole = (0..2).filter(|i| !stripped.iter().any(|j| j.core.as_ref().is_some_and(|x| x.end == *i))).count();
        jobs.push(Job {
            kind: RouteKind::Cable,
            key: c.tag.clone(),
            label: c.tag.clone(),
            class,
            ends,
            diameter: cable_diameter(c),
            shielded,
            wire: None,
            fixed: None,
            // Where it is stripped its cores are as long as they are laid.
            extra: whole as f32 * prj.layout.routing.cable_reserve,
            bend: 0.0,
            straight: [0.0; 2],
            set_length: 0.0,
            target: cores.first().map(|c| (c.a.page, prj.pages[c.a.page].symbols[c.a.sym].id)),
            laying: Laying::Surface,
            core: None,
            steps,
            crossing,
            crossed: panel::Ruled::default(),
        });
        jobs.extend(stripped);
    }
}

/// The designation of a connection point ([`crate::netlist::pin_designation`]) up to its first colon: for a device that of
/// its tag, whatever its connection points are called.
fn device_of(designation: &str) -> &str {
    designation.split(':').next().unwrap_or_default()
}

/// The job of the wire `wire` of the wiring in the bundle of its harness: that leads it, nothing is searched.
fn bundled_job(w: &RoutedWire, wire: usize, b: &crate::harness::routes::Bundled, class: Class, target: Option<(usize, u64)>) -> Job {
    let end = |tag: &str, item: u64, q: Option<&V3>| End { tag: tag.into(), enclosure: Some(b.space), point: q.copied(), item: Some(item), ..Default::default() };
    Job {
        kind: RouteKind::Wire,
        key: wire_key(w),
        label: format!("{} – {}", w.from, w.to),
        class,
        ends: [end(&w.from, w.items.0, b.points.first()), end(&w.to, w.items.1, b.points.last())],
        diameter: crate::harness::outer_diameter(&w.cross_section),
        shielded: false,
        wire: Some(wire),
        fixed: Some(b.points.clone()),
        extra: 0.0,
        bend: 0.0,
        straight: [0.0; 2],
        set_length: 0.0,
        target,
        laying: Laying::Surface,
        core: None,
        steps: Vec::new(),
        crossing: Vec::new(),
        crossed: panel::Ruled::default(),
    }
}

/// What is to be routed: the cables, hoses and the wires that are no cores of a cable,
/// in the order they are routed (the cable glands of the line-ups taken, the thickest
/// cable first).
pub fn jobs(prj: &Project, wiring: &[RoutedWire], conns: &[Connection], open: &Netlist) -> Vec<Job> {
    let pos = panel::positions(&prj.layout);
    let mut jobs: Vec<Job> = Vec::new();
    let mut glands = Glands::default();
    let target = |p: &crate::netlist::PinRef| (p.page, prj.pages[p.page].symbols[p.sym].id);
    cable_jobs(prj, conns, &pos, &mut glands, &mut jobs);
    // Hoses, tubes and pipes with their configuration: bend radius, and the insertion
    // depth at both ends for the cut length. They end at the nozzles of their devices,
    // the routes coming to them twice as far straight out of them as they are thick.
    let tag = |p: crate::netlist::PinRef| prj.pages[p.page].symbols[p.sym].tag.clone();
    let hoses: Vec<(crate::fluid::Hose, [End; 2])> = crate::fluid::hoses(prj, open).into_iter().filter_map(|h| ends_between(prj, &pos, &tag(h.a), &tag(h.b), [&[], &[]], &mut glands, tube_diameter(&h.size)).map(|e| (h, e))).collect();
    let turned = turned_fittings(prj, &pos, &hoses);
    for (h, mut ends) in hoses {
        let diameter = tube_diameter(&h.size);
        let out = (2.0 * diameter).max(NOZZLE_OUT);
        for (end, pin) in ends.iter_mut().zip([h.a, h.b]) {
            at_nozzle(prj, &pos, end, pin, out, &turned);
        }
        // Nozzles facing each other closer than that: straight from one to the other,
        // the route from between them.
        if let (Some(ta), Some(tb), Some(da), Some(db)) = (ends[0].nozzle, ends[1].nozzle, ends[0].leave, ends[1].leave) {
            let gap = dist(ta, tb);
            if crate::parts::vec3::dot(da, db) < -0.99 && gap < 2.0 * out + 1.0 {
                let out = (gap / 2.0 - 1.0).max(0.0);
                ends[0].point = Some(add(ta, scale(da, out)));
                ends[1].point = Some(add(tb, scale(db, out)));
            }
        }
        let label = if h.number.is_empty() { format!("{} – {}", h.from, h.to) } else { h.number.clone() };
        jobs.push(Job {
            kind: RouteKind::Tube,
            key: crate::fluid::route_key(&h.from, &h.to),
            label,
            class: Class::Fluid,
            ends,
            diameter,
            shielded: false,
            wire: None,
            fixed: None,
            extra: 2.0 * prj.fluid.allowance,
            // Pipes are bent with elbows, the others with the bend radius of the rules.
            bend: if h.config.bend_radius > 0.0 { h.config.bend_radius } else if h.config.line == crate::model::fluid::LineType::Pipe { PIPE_ELBOW * diameter } else { 0.0 },
            straight: [0.0; 2],
            set_length: h.length * 1000.0,
            target: Some(target(&h.a)),
            laying: Laying::Surface,
            core: None,
            steps: Vec::new(),
            crossing: Vec::new(),
            crossed: panel::Ruled::default(),
        });
    }
    // Wires: cable cores run in their cable, links of one device are not laid.
    // Only the connections at the connection points of these wires are named, not those of the whole project.
    let devices: HashSet<&str> = wiring.iter().flat_map(|w| [device_of(&w.from), device_of(&w.to)]).collect();
    let wired = |p: PinRef| {
        let s = &prj.pages[p.page].symbols[p.sym];
        devices.contains(device_of(&s.tag)) || prj.symbol(&s.sym).is_none_or(|d| !d.func.has_tag())
    };
    let net_of: HashMap<(String, String), &Connection> = conns
        .iter()
        .filter(|c| wired(c.a) && wired(c.b))
        .map(|c| ((crate::netlist::pin_designation(prj, c.a), crate::netlist::pin_designation(prj, c.b)), c))
        .collect();
    // Read for the wires that run straight out of their connection points only.
    let wire_ends = std::cell::LazyCell::new(|| crate::production::Ends::new(prj, &conns.iter().filter(|c| wired(c.a) || wired(c.b)).cloned().collect::<Vec<_>>()));
    for (i, w) in wiring.iter().enumerate() {
        let conn = net_of.get(&(w.from.clone(), w.to.clone())).or_else(|| net_of.get(&(w.to.clone(), w.from.clone())));
        if conn.is_some_and(|c| !c.cable.is_empty()) || w.links_one_device() {
            continue;
        }
        let class = class_of_net(prj, &w.net);
        if let Some(b) = &w.bundled {
            jobs.push(bundled_job(w, i, b, class, conn.map(|c| target(&c.a))));
            continue;
        }
        let end = |tag: &str, ei: usize, item: u64, q: Option<&crate::geom::P>| End {
            tag: tag.into(),
            enclosure: Some(ei),
            point: q.map(|q| add(prj.layout.enclosures[ei].plate_point(*q, 5.0), pos[ei])),
            item: Some(item),
            ..Default::default()
        };
        let last = w.stretches().last().map(|s| s.1).unwrap_or(&w.route);
        // From the door to a mounting plane: the part in the cabinet is routed, from where
        // the wire comes onto the mounting plate to its connection point on the plane.
        let from_door = conn.filter(|_| door_to_plane(&prj.layout, w) && !w.route.points.is_empty());
        let free = (wire_in_3d(&prj.layout, w) || from_door.is_some()) && !w.route.points.is_empty();
        // In a room and in a cabinet without cable ducts from connection point to
        // connection point (there is no plate, or no duct on it, to come down to).
        let direct = free && from_door.is_none() && (between_points(&prj.layout, w) || has_controls(&prj.layout, w));
        let device = |p: &PinRef| device_end(prj, &pos, &prj.pages[p.page].symbols[p.sym].tag, std::slice::from_ref(p));
        let mut ends = match (from_door, direct, conn) {
            (Some(c), ..) => {
                let (door, mut on_plate) = match w.door.0 {
                    Some(_) => (w.items.0, end(&w.from, w.enclosure, w.items.0, w.route.points.first())),
                    None => (w.items.1, end(&w.to, w.last_enclosure(), w.items.1, last.points.last())),
                };
                if let Some(q) = loop_end(&prj.layout, w) {
                    on_plate.point = Some(add(q, pos[w.enclosure]));
                }
                let [a, b] = [c.a, c.b].map(|p| device(&p));
                let inside = if a.item == Some(door) { b } else { a };
                if from_the_door(&prj.layout, w) { [on_plate, inside] } else { [inside, on_plate] }
            }
            (None, true, Some(c)) => [c.a, c.b].map(|p| device(&p)),
            _ => [end(&w.from, w.enclosure, w.items.0, w.route.points.first()), end(&w.to, w.last_enclosure(), w.items.1, last.points.last())],
        };
        // The way from its loop to the plate is part of the route that is laid.
        let down = loop_end(&prj.layout, w).map_or(0.0, |q| q[2] - prj.layout.enclosures[w.enclosure].mounting_z());
        let door_side = from_door.map(|_| door_side(prj, w) - down);
        let fixed = (!free).then(|| wire_points(&prj.layout, &pos, w));
        // Straight out of its connection points as far as its ferrules or terminals go.
        let diameter = crate::harness::outer_diameter(&w.cross_section);
        let looped = [&w.door_routes.0, &w.door_routes.1].into_iter().flatten().any(|r| r.looped);
        let led_in = from_door.is_some() && looped;
        let mut straight = conn.filter(|_| direct || led_in).map_or([0.0; 2], |c| straight_out(prj, &wire_ends, w, c, direct, led_in));
        if direct || from_door.is_some() {
            for (end, straight) in ends.iter_mut().zip(&mut straight) {
                if at_slant(end, *straight + prj.layout.routing.bend_radius(RouteKind::Wire, diameter)) {
                    *straight = 0.0;
                }
            }
        }
        jobs.push(Job {
            kind: RouteKind::Wire,
            key: wire_key(w),
            label: format!("{} – {}", w.from, w.to),
            class,
            ends,
            diameter,
            shielded: false,
            wire: Some(i),
            fixed,
            // Laid from connection point to connection point it needs its reserve only,
            // along the plate also the ways from the connection points down to it.
            extra: door_side.unwrap_or(if direct { prj.layout.wire_reserve } else { w.length - w.plate_length() }),
            bend: 0.0,
            straight,
            set_length: 0.0,
            target: conn.map(|c| target(&c.a)),
            laying: Laying::Surface,
            core: None,
            steps: Vec::new(),
            crossing: Vec::new(),
            crossed: panel::Ruled::default(),
        });
    }
    over_door::lead_jobs(prj, &pos, wiring, &mut jobs);
    // The cables and tubes before the wires within a class, the thickest first within a
    // kind: they take the straightest ways, the thinner ones go round them more easily.
    // Of those as thick in the cabinets the shortest first: between devices side by
    // side the inner ones lie nearest to them, the outer ones go round them and cross
    // none. (On the walls of a room the long ones go first: they have fewer ways.)
    let order = |k: RouteKind| match k {
        RouteKind::Cable => 0,
        RouteKind::Tube => 1,
        RouteKind::Wire => 2,
    };
    let in_room = |e: &End| e.enclosure.is_some_and(|k| prj.layout.enclosures[k].is_room());
    let span = |j: &Job| match (j.ends[0].point, j.ends[1].point) {
        (Some(a), Some(b)) if !in_room(&j.ends[0]) && !in_room(&j.ends[1]) => dist(a, b),
        _ => f32::INFINITY,
    };
    // Flush-mounted or on the surface in rooms: as set for it, otherwise as the rules say.
    // A route from a swing frame to the cabinet gets a loop at the hinge of the frame.
    for j in &mut jobs {
        j.laying = prj.layout.laying.get(j.key.as_str()).copied().unwrap_or(prj.layout.routing.laying);
        if j.fixed.is_none() && swing_crossing(prj, &pos, &j.ends).is_some() {
            j.extra += panel::planes::SWING_LOOP;
        }
    }
    jobs.sort_by(|a, b| a.class.cmp(&b.class).then(order(a.kind).cmp(&order(b.kind))).then(b.diameter.total_cmp(&a.diameter)).then(span(a).total_cmp(&span(b))).then(a.key.cmp(&b.key)));
    jobs
}

/// `req` for a route bent with a share of its bend radius.
fn bent<'a>(req: &grid::Request<'a>, share: f32, radius: f32, cell: f32) -> grid::Request<'a> {
    grid::Request { turn: (share * radius).max(cell * 0.5), ..*req }
}

/// The share of its bend radius a cable is laid with that leads it best through the cable ducts by the rules `ducts`,
/// and what that way costs: `share` where it is clearly better than `best`.
fn into_ducts(space: &grid::Space, leg: &room::LegPlan, req: &grid::Request, ducts: &RoutingRules, radius: f32, share: f32, best: Option<(f32, f32)>) -> Option<(f32, f32)> {
    let way = space.route_with(leg.a, leg.b, &bent(req, share, radius, space.cell), ducts, None).0;
    let cost = way.map(|w| ducts.free_factor * grid::length(&w.points) - (ducts.free_factor - 1.0) * space.in_ducts(&w.points));
    match (best, cost) {
        (Some(b), Some(c)) if c >= 0.8 * b.0 => Some(b),
        (_, Some(c)) => Some((c, share)),
        (b, None) => b,
    }
}

/// How far the wire runs straight out of its connection points: as far as its ferrules or
/// terminals go; `direct`: it runs from one to the other through the space, `from_door`: from
/// the door to the one in the cabinet.
fn straight_out(prj: &Project, wire_ends: &crate::production::Ends, w: &RoutedWire, c: &Connection, direct: bool, from_door: bool) -> [f32; 2] {
    let diameter = crate::harness::outer_diameter(&w.cross_section);
    let [a, b] = [c.a, c.b].map(|p| crate::netlist::pin_designation(prj, p));
    let reach = |at: &str, other: &str| wire_ends.end(prj, at, other, &w.cross_section).map_or(0.0, |e| e.straight(&w.cross_section, diameter));
    if direct {
        [reach(&a, &b), reach(&b, &a)]
    } else if from_door {
        [(&w.from, w.door.0), (&w.to, w.door.1)].map(|(at, door)| if door.is_some() { 0.0 } else { reach(at, if *at == a { &b } else { &a }) })
    } else {
        [0.0; 2]
    }
}

/// The enclosure an end of a route comes into through no cable gland although it has
/// some: every one of them is taken by another cable ([`Glands::pick`]).
fn gland_taken(prj: &Project, ends: &[End; 2]) -> Option<usize> {
    ends.iter().find_map(|e| e.enclosure.filter(|&ei| e.item.is_none() && e.point.is_some() && !prj.layout.enclosures[ei].is_room() && !entries(prj, ei).is_empty()))
}

type Ahead = (Option<grid::Way>, Vec<f32>, Option<grid::GoalCosts>);

pub fn finish_ahead(space:&grid::Space, req:&grid::Request, area:f32, reuse_failed:bool, entry:Option<Ahead>, search:impl FnOnce(Option<&grid::GoalCosts>)->Option<grid::Way>)->Option<grid::Way> {
    match entry {
        // Within one class, routing only fills paths and adds obstacles. An impossible
        // route cannot become possible, even when a path's fill state changed.
        Some((None,loads,_)) if reuse_failed || space.full_as(&loads,area)=>None,
        Some((Some(way),loads,_)) if space.full_as(&loads,area) && space.still_apart(&way.cells,req)=>Some(way),
        entry=>search(entry.as_ref().and_then(|e|e.2.as_ref())),
    }
}

/// [`route`], again where the straight ways out of the ends ([`Job::straight`]) may
/// have cost a route its way: the jobs at the items that route ends at do without them
/// then, and if that does not do, all.
pub fn route_straight_out(prj: &Project, wiring: &mut [RoutedWire], jobs: Vec<Job>, progress: &dyn Fn(usize, usize), workers: usize) -> Routing {
    route_straight_out_reach(prj, wiring, jobs, progress, workers, 0.0)
}

/// [`route_straight_out`] for some of the jobs of a project, which keep `reach` apart from
/// the routes after them, as the thickest of all of them does.
fn route_straight_out_reach(prj: &Project, wiring: &mut [RoutedWire], mut jobs: Vec<Job>, progress: &dyn Fn(usize, usize), workers: usize, reach: f32) -> Routing {
    let start = wiring.to_vec();
    loop {
        let routing = route_reaching(prj, wiring, jobs.clone(), Glands::default(), progress, workers, &[], reach);
        let stuck: Vec<u64> = routing.items.iter().filter(|i| !i.routed()).flat_map(|i| i.ends.iter().filter_map(|e| e.item)).collect();
        if stuck.is_empty() || jobs.iter().all(|j| j.straight == [0.0; 2]) {
            return routing;
        }
        let mut near = jobs.iter_mut().filter(|j| j.straight != [0.0; 2] && j.ends.iter().any(|e| e.item.is_some_and(|id| stuck.contains(&id)))).peekable();
        if near.peek().is_some() {
            near.for_each(|j| j.straight = [0.0; 2]);
        } else {
            jobs.iter_mut().for_each(|j| j.straight = [0.0; 2]);
        }
        wiring.clone_from_slice(&start);
    }
}

/// While the routing is searched again after control points were added, moved or
/// removed and nothing else changed since `cache` kept its routing: that routing with
/// only the routes whose control points changed searched again, among the others where
/// they lie (`wiring` as routed with it). Far quicker than the whole routing, which it
/// stands in for until that is done; `None` where more than control points changed.
pub fn rerouted(prj: &Project, wiring: &mut [RoutedWire], conns: &[Connection], open: &Netlist, cache: &Cache) -> Option<Routing> {
    let last = cache.last.as_deref().filter(|l| l.lang == openecraft_i18n::lang() && l.wiring.len() == wiring.len())?;
    let was = cache.project.as_deref()?;
    // (A layer in the ducts changes no way.)
    let set = |controls: &[RouteControl], key: &str| controls.iter().find(|c| c.key == key && (c.leads() || c.strip != [None; 2])).map(|c| RouteControl { layer: 0, ..c.clone() });
    let (now, then) = (&prj.layout.laid(), &was.layout.laid());
    let mut changed: Vec<String> = now.iter().chain(then).map(|c| c.key.to_string()).filter(|k| set(now, k) != set(then, k)).collect();
    changed.sort();
    changed.dedup();
    // Where a sheath is stripped the routes are others.
    let strip = |controls: &[RouteControl], key: &str| controls.iter().find(|c| c.key == key).map_or([None; 2], |c| c.strip);
    if changed.is_empty() || changed.iter().any(|k| strip(now, k) != strip(then, k)) {
        return None;
    }
    let mut layout = prj.layout.clone();
    // The rules of cable ducts and paths are the same, in the same order.
    if !layout.route_rules.iter().filter(|r| !r.lays()).eq(was.layout.route_rules.iter().filter(|r| !r.lays())) {
        return None;
    }
    layout.controls = was.layout.controls.clone();
    layout.route_rules = was.layout.route_rules.clone();
    // (The first point of a route makes a rule, which takes an ID.)
    if (Project { pages: Default::default(), harnesses: Vec::new(), layout, next_id: was.next_id, ..prj.clone() }) != *was {
        return None;
    }
    let all = jobs(prj, wiring, conns, open);
    // What follows them goes along, and the cores of a cable with it.
    let keys: std::collections::HashSet<&str> = all.iter().map(|j| j.key.as_str()).collect();
    let hands = manual::hands(&prj.layout, &|k| keys.contains(k));
    let mut n = 0;
    while n < changed.len() {
        let after = hands.iter().filter(|(_, h)| h.leaders().any(|l| *l == changed[n])).map(|(k, _)| k);
        let cores = all.iter().filter(|j| j.core.as_ref().is_some_and(|c| c.cable == changed[n])).map(|j| &j.key);
        let more: Vec<String> = after.chain(cores).filter(|k| !changed.contains(k)).cloned().collect();
        changed.extend(more);
        n += 1;
    }
    let mine: Vec<Job> = all.into_iter().filter(|j| changed.contains(&j.key)).collect();
    // The other wires as they were routed; those searched again from the wiring now.
    let fresh = wiring.to_vec();
    wiring.clone_from_slice(&last.routed);
    let bundled = (0..fresh.len()).filter(|&wi| fresh[wi].bundled.is_some() || last.routed[wi].bundled.is_some());
    for wi in mine.iter().filter_map(|j| j.wire).chain(bundled) {
        wiring[wi] = fresh[wi].clone();
    }
    let around: Vec<RoutedItem> = last.routing.items.iter().filter(|i| i.routed() && !changed.contains(&i.key)).cloned().collect();
    let targets: Vec<(Option<(usize, u64)>, String)> = mine.iter().map(|j| (j.target, j.label.clone())).collect();
    let part = route(prj, wiring, mine, Glands::default(), &|_, _| {}, 1, &around);
    let mut routing = last.routing.clone();
    routing.items.retain(|i| !changed.contains(&i.key));
    routing.items.extend(part.items);
    routing.problems.retain(|p| !targets.iter().any(|(target, label)| p.target == *target && p.message.contains(label.as_str())));
    routing.problems.extend(part.problems);
    stripped_lengths(&mut routing.items, &prj.layout.routing);
    routing.rerouted = changed;
    Some(routing)
}

/// A route of an earlier routing kept where it lies ([`rerouted`]): the routes searched
/// now keep apart from it in `space` (of the line-up of enclosure `ei`), up to `reach`
/// beyond its surface, and the cable ducts carry it.
fn keep_around(space: &mut grid::Space, prj: &Project, wiring: &[RoutedWire], ei: usize, it: &RoutedItem, reach: f32) {
    // A wire laid in the cable ducts of the plate takes no room (it is laid out with the
    // others in the 3D view).
    let along_plate = it.kind == RouteKind::Wire && it.wire.and_then(|wi| wiring.get(wi)).is_some_and(|w| !wire_in_3d(&prj.layout, w) && !door_to_plane(&prj.layout, w));
    let items: Vec<u64> = it.ends.iter().filter_map(|e| e.item).collect();
    let area = std::f32::consts::PI / 4.0 * it.diameter * it.diameter;
    for points in it.stretches_in_lineup(&prj.layout, ei).into_iter().filter(|p| p.len() > 1) {
        let cells = space.cells_along(points);
        space.load_ducts(&cells, area);
        if along_plate {
            continue;
        }
        space.occupy(&cells, it.class, area);
        let zone = (3.0 * space.cell).max(2.0 * it.bend_radius + space.cell) + it.diameter / 2.0;
        let ends = [(points[0], zone), (points[points.len() - 1], zone)];
        space.lay(grid::Laid { label: it.label.clone(), points: points.to_vec(), diameter: it.diameter, reach, ends, items: items.clone(), tied: it.kind != RouteKind::Tube });
    }
}

/// Routes the `jobs` one after the other, the searches of a class on up to `workers`
/// threads at the same time (with the same routes), among the routes `around` of an
/// earlier routing where they lie ([`rerouted`]).
#[allow(clippy::too_many_arguments)]
pub fn route(prj: &Project, wiring: &mut [RoutedWire], jobs: Vec<Job>, glands: Glands, progress: &dyn Fn(usize, usize), workers: usize, around: &[RoutedItem]) -> Routing {
    route_reaching(prj, wiring, jobs, glands, progress, workers, around, 0.0)
}

/// [`route`] for some of the jobs of a project, keeping `reach_of_all` (at least) from the routes
/// after them.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
fn route_reaching(prj: &Project, wiring: &mut [RoutedWire], mut jobs: Vec<Job>, mut glands: Glands, progress: &dyn Fn(usize, usize), workers: usize, around: &[RoutedItem], reach_of_all: f32) -> Routing {
    let rules = &prj.layout.routing;
    // The wiring the routes kept around were routed with.
    let wiring_then: Vec<RoutedWire> = if around.is_empty() { Vec::new() } else { wiring.to_vec() };
    let pos = panel::positions(&prj.layout);
    let lineups = panel::lineups(&prj.layout);
    let lineup_of = |ei: usize| lineups.iter().position(|lu| lu.contains(&ei));
    let poses = panel::site_poses(prj);
    let networks = panel::Networks::new(&prj.layout);
    // The room an end is in: the room itself, or the room its cabinet stands in.
    let room_of_end = |ei: usize| if prj.layout.enclosures[ei].is_room() { Some(ei) } else { panel::room_of(&prj.layout, ei) };
    let is_room = |lu: usize| lineups[lu].len() == 1 && prj.layout.enclosures[lineups[lu][0]].is_room();
    // A leg through a room of a flush-mounted route runs in its walls or floor.
    let flush_leg = |job: &Job, leg: &room::LegPlan| job.laying != Laying::Surface && job.fixed.is_none() && is_room(leg.lineup);
    let links = panel::wall_links(prj);
    let mut spaces: HashMap<usize, grid::Space> = HashMap::new();
    // The class each space's segregation zones were last computed for.
    let mut zoned: HashMap<usize, Class> = HashMap::new();
    let frozen: HashMap<&str, &FrozenRoute> = prj.layout.frozen.iter().map(|f| (f.key.as_str(), f)).collect();
    // What is laid by hand goes first, and each route after the one it follows.
    let hands = {
        let known: std::collections::HashSet<&str> = jobs.iter().map(|j| j.key.as_str()).chain(around.iter().map(|i| i.key.as_str())).collect();
        manual::hands(&prj.layout, &|k| known.contains(k))
    };
    let order = manual::order(&jobs.iter().map(|j| j.key.as_str()).collect::<Vec<_>>(), &hands);
    let order = sheath::cables_first(&jobs, &order, &hands);
    if !hands.is_empty() {
        jobs = order.iter().map(|&i| jobs[i].clone()).collect();
    }
    let by_hand: HashMap<&str, &manual::Hand> = manual::by_hand(&hands).map(|(k, h)| (k.as_str(), h)).collect();
    let hand_of = |job: &Job| by_hand.get(job.key.as_str()).copied().filter(|_| job.fixed.is_none());
    // How one laid by hand lay when another route was changed, while the same still leads it.
    let standing = std::cell::OnceCell::new();
    let lay_there = |job: &Job| {
        let rule = hand_of(job).and_then(|_| prj.layout.laying_rule(&job.key))?;
        let radius = job.area_radius(rules).1;
        rule.way.as_ref().filter(|w| w.laid_by == rule.laying() && (w.diameter - job.diameter).abs() < 0.01 && (w.bend_radius - radius).abs() < 0.01)
    };
    // Those laid by hand so far, by line-up: the next ones keep apart from them.
    let mut laid: HashMap<usize, Vec<manual::Laid>> = HashMap::new();
    for it in around.iter().filter(|i| by_hand.contains_key(i.key.as_str())) {
        for (leg, points) in it.stretches() {
            if let Some(lu) = leg.or(it.enclosures.first().copied()).and_then(lineup_of) {
                laid.entry(lu).or_default().push(manual::Laid { points: points.to_vec(), half: it.diameter / 2.0 });
            }
        }
    }
    // The control points of the cables and tubes, numbered in the order of each route.
    let controls: HashMap<String, Vec<(usize, usize, V3)>> = controls::of_routes(prj, &pos, &lineup_of)
        .into_iter()
        .map(|(key, points)| (key, points.into_iter().enumerate().map(|(n, (lu, q))| (n, lu, q)).collect()))
        .collect();
    let controlled = |job: &Job| job.fixed.is_none() && (controls.contains_key(job.key.as_str()) || by_hand.contains_key(job.key.as_str()));
    // The ducts and paths the routing rules lead cables through or round.
    let places = Places::new(&prj.layout, jobs.iter().flat_map(|j| &j.steps).map(|s| s.object));
    // Where the routes between a swing frame and the cabinet cross at its hinge.
    let hinges: HashMap<&str, (usize, V3, String)> = jobs
        .iter()
        .filter(|job| job.fixed.is_none())
        .filter_map(|job| {
            let (k, at, frame) = swing_crossing(prj, &pos, &job.ends)?;
            Some((job.key.as_str(), (lineup_of(k)?, at, frame)))
        })
        .collect();
    // The control points of a job on a leg (in the line-up or room of the leg); a route
    // without any from a swing frame is led over the hinge of the frame.
    let vias = |job: &Job, leg: &room::LegPlan| -> Vec<(usize, V3)> {
        if hand_of(job).is_some() {
            return Vec::new();
        }
        if !controlled(job) {
            return hinges.get(job.key.as_str()).filter(|h| h.0 == leg.lineup).map(|h| vec![(usize::MAX, h.1)]).unwrap_or_default();
        }
        controls[job.key.as_str()].iter().filter(|c| c.1 == leg.lineup).map(|c| (c.0, c.2)).collect()
    };
    let mut items: Vec<RoutedItem> = Vec::new();
    let mut problems: Vec<Problem> = Vec::new();
    let mut roof_entries: Vec<String> = Vec::new();
    let total = jobs.len();
    // How far beyond its surface a cable or tube keeps the ones routed after it: half the
    // thickness of the thickest.
    let reach = jobs.iter().filter(|j| j.kind != RouteKind::Wire).map(|j| j.diameter / 2.0).fold(reach_of_all, f32::max);
    let make_space = |lu: usize| {
        let mut space = if is_room(lu) { room::room_space(prj, lineups[lu][0], &pos, &poses, rules) } else { grid::Space::build(prj, &lineups[lu], &pos, rules) };
        // Where the cores of the cables part at their ends (a core about half as thick as
        // its cable), whichever is routed first.
        for (j, e) in jobs.iter().flat_map(|j| j.ends.iter().map(move |e| (j, e))).filter(|(_, e)| e.enclosure.is_some_and(|ei| lineups[lu].contains(&ei))) {
            if let Some(q) = e.point.filter(|_| !over_door::over_hinge(e)) {
                space.take_cores(q, &e.cores, j.diameter / 4.0);
            }
        }
        for it in around {
            keep_around(&mut space, prj, &wiring_then, lineups[lu][0], it, reach.max(it.diameter / 2.0));
        }
        space
    };
    // The cable entries the ends of the jobs go through are taken: a route that leaves
    // its cabinet looks for another one.
    for end in jobs.iter().flat_map(|j| &j.ends).chain(around.iter().flat_map(|i| &i.ends)) {
        if let (Some(ei), Some(id)) = (end.enclosure, end.item) {
            if entries(prj, ei).iter().any(|g| g.id == id) {
                *glands.taken.entry(id).or_default() += 1;
                glands.through.entry(id).or_default().extend(end.point);
            }
        }
    }
    // Cables and tubes between line-ups that stand in no room (by key).
    let mut outside: Vec<String> = Vec::new();
    // The legs of each job: in one line-up (or room) at once, otherwise through the rooms
    // the ends are in and the wall penetrations between them (with whether it enters a
    // cabinet through its roof and the length through the walls); or why not (and the
    // enclosure whose cable glands are all taken, where that is why).
    let plans: Vec<Result<LegsPlan, (String, Option<usize>)>> = jobs
        .iter()
        .map(|job| {
            let known = job.fixed.is_some();
            let lu = job.ends.iter().find_map(|e| e.enclosure).and_then(lineup_of);
            let (Some(lu), Some(a), Some(b)) = (lu, job.ends[0].point.or(known.then_some([0.0; 3])), job.ends[1].point.or(known.then_some([0.0; 3]))) else {
                return Err((tr("not in the panel layout").to_string(), None));
            };
            if let Some(ei) = gland_taken(prj, &job.ends).filter(|_| !known && job.kind != RouteKind::Wire) {
                return Err((tr("no free cable gland").to_string(), Some(ei)));
            }
            if job.ends.iter().filter_map(|e| e.enclosure).all(|ei| lineup_of(ei) == Some(lu)) {
                let leave = [job.ends[0].leave.unwrap_or([0.0; 3]), job.ends[1].leave.unwrap_or([0.0; 3])];
                return Ok((vec![room::LegPlan { lineup: lu, a, b, leave, ignore: Vec::new() }], false, 0.0));
            }
            let rooms: Vec<Option<usize>> = job.ends.iter().map(|e| e.enclosure.and_then(room_of_end)).collect();
            match (rooms[0], rooms[1]) {
                (Some(r), Some(other)) if !known && job.kind != RouteKind::Wire => room::plan_legs(prj, &pos, &poses, &lineup_of, [r, other], &links, &job.ends, &mut glands, job.diameter).map_err(|taken| match taken {
                    Some(ei) => (tr("no free cable gland").to_string(), Some(ei)),
                    None => (if r != other { tr("no wall penetration leads from room to room") } else { tr("not in the same line-up or room") }.to_string(), None),
                }),
                // Between line-ups that stand in no room: in each of them to its cable
                // entry, the way between them is not part of the layout.
                (None, None) if !known && job.kind != RouteKind::Wire => {
                    let mut legs = Vec::new();
                    for (i, end) in job.ends.iter().enumerate() {
                        let (Some(ei), Some(q)) = (end.enclosure, end.point) else { return Err((tr("not in the panel layout").to_string(), None)) };
                        let entry = entry_end(prj, &pos, ei, q, &mut glands, job.diameter);
                        if entry.item.is_none() && !entries(prj, ei).is_empty() {
                            return Err((tr("no free cable gland").to_string(), Some(ei)));
                        }
                        let (Some(lineup), Some(at)) = (lineup_of(ei), entry.point) else { return Err((tr("not in the panel layout").to_string(), None)) };
                        let (own, through) = ((q, end.leave.unwrap_or([0.0; 3])), (at, entry.leave.unwrap_or([0.0; 3])));
                        let (a, b) = if i == 0 { (own, through) } else { (through, own) };
                        legs.push(room::LegPlan { lineup, a: a.0, b: b.0, leave: [a.1, b.1], ignore: entry.item.into_iter().collect() });
                    }
                    outside.push(job.key.clone());
                    Ok((legs, false, 0.0))
                }
                _ => Err((tr("not in the same line-up or room").to_string(), None)),
            }
        })
        .collect();
    // The legs of a frozen job as frozen, where the route is still the same (without the
    // ways into the nozzles, added to the route again).
    let thawed = |job: &Job, legs: &[room::LegPlan]| {
        let mut t = frozen.get(job.key.as_str()).filter(|_| !controlled(job)).and_then(|f| thaw(prj, &pos, f)).filter(|t| t.len() == legs.len()).unwrap_or_default();
        let near = |q: Option<&V3>, tip: Option<V3>| q.zip(tip).is_some_and(|(q, tip)| dist(*q, tip) < 0.5);
        if let Some(first) = t.first_mut().filter(|p| near(p.first(), job.ends[0].nozzle)) {
            first.remove(0);
        }
        if let Some(last) = t.last_mut().filter(|p| near(p.last(), job.ends[1].nozzle)) {
            last.pop();
        }
        t
    };
    let thawed_ok = |points: &[V3], leg: &room::LegPlan, space: &grid::Space, req: &grid::Request| {
        let near = |q: Option<&V3>, e: V3| q.is_some_and(|q| manhattan(*q, e) <= 2.0 * space.cell);
        near(points.first(), leg.a) && near(points.last(), leg.b) && space.still_free(points, req)
    };
    // The searches of a class run at the same time against the spaces as they are when
    // the class begins: within a class a route changes the next ones only through the
    // routing paths it fills, so a way found ahead is taken where none of the paths
    // became full for it since, otherwise it is searched again (the same routes as one
    // after the other).
    // A way found ahead with the use of the routing paths of its space then and the costs
    // to its goal (to search it again without working them out).
    let mut ahead: HashMap<(usize, usize), Ahead> = HashMap::new();
    // The legs (job, leg) searched at the same time against the spaces as they are.
    let search_ahead = |tasks: &[(usize, usize)], spaces: &HashMap<usize, grid::Space>| -> Vec<Ahead> {
        crate::parallel::par_map_n(tasks, workers, |&(k, i)| {
            let (job, leg) = (&jobs[k], &plans[k].as_ref().map(|p| &p.0[i]).expect("planned"));
            let space = &spaces[&leg.lineup];
            let ignore = job.ignore(leg);
            let req = job.request(leg, space, &ignore, rules);
            let (way, costs) = space.route_with(leg.a, leg.b, &req, rules, None);
            (way, space.loads(), costs)
        })
    };
    // The wires through the cable ducts fill them before anything is routed: cables and
    // tubes keep out of the stretches they would fill above the limit.
    for (job, plan) in jobs.iter().zip(&plans) {
        let (Some(points), Ok((legs, ..))) = (&job.fixed, plan) else { continue };
        for leg in legs {
            let space = spaces.entry(leg.lineup).or_insert_with(|| make_space(leg.lineup));
            let cells = space.cells_along(points);
            space.load_ducts(&cells, job.area_radius(rules).0);
        }
    }
    // The ways out of the ends of everything to be searched stay free for the routes that
    // end there, whichever is searched first.
    for (job, plan) in jobs.iter().zip(&plans) {
        let (None, Ok((legs, ..))) = (&job.fixed, plan) else { continue };
        for leg in legs.iter().filter(|leg| !flush_leg(job, leg)) {
            let space = spaces.entry(leg.lineup).or_insert_with(|| make_space(leg.lineup));
            let ignore = job.ignore(leg);
            let req = job.request(leg, space, &ignore, rules);
            space.keep_ways_out(leg.a, leg.b, &req);
        }
    }
    // Those laid by hand that stay where they lay come first (0), then those that go back to where they were laid or have
    // something to tell (1), then those whose device moved (2), each with what follows it: one that was changed gives way to them.
    let (turns, rank): (Vec<usize>, Vec<u8>) = {
        let at: HashMap<&str, usize> = jobs.iter().enumerate().map(|(n, j)| (j.key.as_str(), n)).collect();
        let mut rank: Vec<u8> = vec![3; jobs.len()];
        for (n, job) in jobs.iter().enumerate() {
            let (Some(way), Ok((legs, ..))) = (lay_there(job), &plans[n]) else { continue };
            let lies = |(leg, l): (&room::LegPlan, &HandLeg)| {
                let space = spaces.get(&leg.lineup).filter(|_| !flush_leg(job, leg));
                space.is_some_and(|space| manual::still_lies(space, l, pos[lineups[leg.lineup][0]], [leg.a, leg.b], &job.request(leg, space, &job.ignore(leg), rules)))
            };
            let lie = |kept: &[HandLeg]| legs.len() == kept.len() && legs.iter().zip(kept).all(lies);
            let own = match (lie(&way.legs), lie(&way.home)) {
                (true, false) if way.legs.iter().all(|l| l.told() == (0, 0)) => 0,
                (false, false) => 2,
                _ => 1,
            };
            let before = by_hand[job.key.as_str()].leaders().chain(job.core.as_ref().map(|c| &c.cable));
            rank[n] = before.map(|k| at.get(k.as_str()).map_or(3, |&k| rank[k])).fold(own, u8::max);
        }
        let mut turns: Vec<usize> = (0..jobs.len()).collect();
        turns.sort_by_key(|&n| rank[n]);
        (turns, rank)
    };
    for (turn, &n) in turns.iter().enumerate() {
        let job = &jobs[n];
        progress(turn, total);
        if workers > 1 && (n == 0 || jobs[n - 1].class != job.class) {
            let batch_end = jobs[n..].iter().position(|j| j.class != job.class).map_or(jobs.len(), |k| n + k);
            for leg in (n..batch_end).filter_map(|k| plans[k].as_ref().ok()).flat_map(|p| &p.0) {
                let space = spaces.entry(leg.lineup).or_insert_with(|| make_space(leg.lineup));
                if zoned.get(&leg.lineup) != Some(&job.class) {
                    space.update_zones(rules.segregation);
                    zoned.insert(leg.lineup, job.class);
                }
            }
            let mut tasks: Vec<(usize, usize)> = Vec::new();
            for k in (n..batch_end).filter(|&k| jobs[k].fixed.is_none() && jobs[k].core.is_none() && jobs[k].steps.is_empty()) {
                let Ok((legs, ..)) = &plans[k] else { continue };
                let frozen_legs = thawed(&jobs[k], legs);
                for (i, leg) in legs.iter().enumerate().filter(|(_, leg)| !flush_leg(&jobs[k], leg) && hand_of(&jobs[k]).is_none() && vias(&jobs[k], leg).is_empty()) {
                    let space = &spaces[&leg.lineup];
                    // Where wires and cables are tied into bundles each one is searched
                    // among the ones before it: they draw it to them.
                    if jobs[k].kind != RouteKind::Tube && space.ties() {
                        continue;
                    }
                    let ignore = jobs[k].ignore(leg);
                    if !frozen_legs.get(i).is_some_and(|p| thawed_ok(p, leg, space, &jobs[k].request(leg, space, &ignore, rules))) {
                        tasks.push((k, i));
                    }
                }
            }
            ahead = tasks.iter().copied().zip(search_ahead(&tasks, &spaces)).collect();
        }
        let mut ends = job.ends.clone();
        if let Some(w) = job.wire.and_then(|wi| wiring.get(wi)) {
            over_door::of_wire(w, &mut ends);
        }
        let mut item = RoutedItem {
            kind: job.kind,
            key: job.key.clone(),
            label: job.label.clone(),
            class: job.class,
            ends,
            enclosures: Vec::new(),
            points: Vec::new(),
            radii: Vec::new(),
            legs: Vec::new(),
            length: 0.0,
            cut: 0.0,
            diameter: job.diameter,
            bend_radius: job.area_radius(rules).1,
            free: 0.0,
            bends: 0,
            shielded: job.shielded,
            status: Status::Routed,
            partial: false,
            wire: job.wire,
            laying: job.laying,
            controls: Vec::new(),
            control_error: None,
            obstacle: None,
            automatic: Vec::new(),
            missed: Vec::new(),
            follows: by_hand.get(job.key.as_str()).and_then(|h| h.leader.clone()),
            core: job.core.clone(),
            ruled: job.crossed.clone(),
            stripped: [0.0; 2],
            way: over_door::kept_lanes(prj, wiring, job, job.area_radius(rules).1),
        };
        // Wires through the cable ducts are routed already (also those on the door).
        let known = job.fixed.is_some();
        let (legs, through_walls) = match &plans[n] {
            Ok((legs, roof, walls)) => {
                if *roof {
                    roof_entries.push(job.key.clone());
                }
                (legs, *walls)
            }
            Err((why, taken)) => {
                if let Some(ei) = taken {
                    problems.push(Problem { level: Level::Error, message: tr_fmt!("{} {} cannot be routed: every cable gland of {} is taken by another cable. Add a cable gland for it.", job.kind.title(), job.label, prj.layout.enclosures[*ei].name), target: job.target });
                }
                item.status = Status::Unrouted(why.clone());
                items.push(item);
                continue;
            }
        };
        // A core runs on the way its cable comes, which ends straight there.
        let along = job.core.as_ref().zip(legs.first()).filter(|_| !over_door::over_hinge(&job.ends[0])).and_then(|(c, leg)| {
            let space = spaces.entry(leg.lineup).or_insert_with(|| make_space(leg.lineup));
            let cable = items.iter().chain(around).find(|i| i.key == c.cable && i.routed())?;
            let on_door = cable.on_door(&prj.layout, &pos, c.end);
            sheath::direction(space, if on_door.len() > 1 { &on_door } else { &cable.points }, if on_door.len() > 1 { 0 } else { c.end })
        });
        if let (Some(d), Some(c)) = (along, &job.core) {
            items.iter_mut().filter(|i| i.key == c.cable).for_each(|i| i.ends[c.end].leave = Some(scale(d, -1.0)));
        }
        let on: Vec<room::LegPlan>;
        let legs = match along {
            Some(d) => {
                item.ends[0].leave = along;
                on = legs.iter().enumerate().map(|(i, l)| if i == 0 { room::LegPlan { leave: [d, l.leave[1]], ..l.clone() } } else { l.clone() }).collect();
                &on
            }
            None => legs,
        };
        let (area, radius) = job.area_radius(rules);
        let is_frozen = frozen.contains_key(job.key.as_str()) && !controlled(job);
        // The control points the route was led through, and those of its legs.
        let mut passed: Vec<(usize, V3)> = Vec::new();
        let mut on_legs: Vec<usize> = Vec::new();
        let thawed = thawed(job, legs);
        // Laid by hand: its control points (where it passes each) with their line-ups.
        let hand = hand_of(job);
        let mut stops: Vec<(usize, manual::Stop)> = Vec::new();
        if let Some(h) = hand {
            for (number, p) in h.points.iter().enumerate().filter(|(_, p)| !p.on_door()) {
                let Some(k) = prj.layout.enclosures.iter().position(|e| e.id == p.enclosure) else { continue };
                match (manual::place(&prj.layout.enclosures[k], p, job.diameter / 2.0, rules.clearance.max(0.0)), lineup_of(k)) {
                    (Some(q), Some(lu)) => stops.push((lu, manual::Stop { number, at: add(q, pos[k]), slant: p.slant, auto: p.auto, joint: p.joint })),
                    _ => item.missed.push(number),
                }
            }
        }
        // Those on the door lead the wire or cable along it ([`panel::wire_connections`],
        // [`over_door`]).
        let doors = match job.wire.and_then(|wi| wiring.get(wi)) {
            Some(w) => [(w.enclosure, w.door.0), (w.last_enclosure(), w.door.1)],
            None => job.ends.each_ref().map(|e| (e.enclosure.unwrap_or_default(), e.door.as_ref().map(|d| d.at))),
        };
        let mut on_door: Vec<(usize, V3)> = Vec::new();
        for (number, p) in hands.get(&job.key).into_iter().flat_map(|h| h.points.iter().enumerate()).filter(|(_, p)| p.on_door()) {
            let led = doors.iter().any(|(k, at)| at.is_some_and(|at| panel::on_leaf(&prj.layout.enclosures[*k], at[0], p)));
            match manual::shown_at(prj, p, job.diameter / 2.0).filter(|_| led) {
                Some(q) => on_door.push((number, q)),
                None => item.missed.push(number),
            }
        }
        // (Its end on the door is led there: up to the hinge as on to the next point after those here.)
        let mut end_run = [hand.is_some_and(|h| h.slant_end && !over_door::over_hinge(&job.ends[1])), hand.is_some_and(|h| h.auto_end)];
        if let (Some(h), Some(last), true) = (hand, stops.last(), over_door::over_hinge(&job.ends[1])) {
            end_run[1] = h.points.get(last.1.number + 1).map_or(h.auto_end, |p| p.auto);
        }
        // Those taken over from a route that ran the other way round.
        if let (Some(true), Some(first), Some(last), Some(a), Some(b)) = (hand.map(|h| h.inherited), stops.first(), stops.last(), job.ends[0].point, job.ends[1].point) {
            if dist(a, last.1.at) + dist(b, first.1.at) < dist(a, first.1.at) + dist(b, last.1.at) {
                let mut runs: Vec<[bool; 2]> = stops.iter().map(|s| [s.1.slant, s.1.auto]).chain([end_run]).collect();
                runs.reverse();
                stops.reverse();
                stops.iter_mut().zip(&runs).for_each(|(s, run)| [s.1.slant, s.1.auto] = *run);
                end_run = runs[runs.len() - 1];
            }
        }
        let aims = sheath::aims(&jobs, &job.key);
        let aims = [0, 1].map(|i| aims[i].filter(|_| !over_door::over_hinge(&job.ends[i])));
        let mut ways: Vec<(usize, Vec<V3>, f32, Vec<f32>)> = Vec::new();
        // What the set lengths of the routing paths add, and what the bends in them take off.
        let (mut set_length, mut set_bends) = (0.0, 0.0);
        let mut rerouted = false;
        let mut no_zone = false;
        let mut followed = false;
        let mut tight: Vec<usize> = Vec::new();
        let mut detours: Vec<usize> = Vec::new();
        // The least radius it is bent with where it has no room for its own; the ends it
        // cannot leave straight on far enough and how far it can.
        let mut tighter_bends: Option<f32> = None;
        // The slot of a cable duct it is too thick for.
        let mut slot: Option<f32> = None;
        let mut blocked: Vec<(usize, f32)> = Vec::new();
        // The routes it runs beside, one for each of its stretches beside another one (`None`: one that is gone), and
        // for each whether it does so in the cabinet and on which legs.
        let joints = hand.map_or(Vec::new(), |h| crate::model::routing3d::joint_stretches(&h.points));
        let leaders: Vec<Option<&String>> = hand.map_or(Vec::new(), |h| std::iter::once(h.leader.as_ref()).chain(h.then.iter().map(Option::as_ref)).collect());
        let lineups_of_legs: Vec<usize> = legs.iter().map(|l| l.lineup).collect();
        let mut beside_on: Vec<(bool, Vec<[bool; 2]>)> = Vec::new();
        let mut hand_legs: Vec<HandLeg> = Vec::new();
        if let Some(h) = hand {
            for (k, leader) in leaders.iter().enumerate() {
                let mine = |n: usize| joints.get(n).copied().flatten().is_none_or(|j| j == k);
                let points: Vec<_> = h.points.iter().enumerate().filter(|(n, _)| mine(*n)).map(|(_, p)| *p).collect();
                let stops: Vec<(usize, manual::Stop)> = stops.iter().filter(|s| mine(s.1.number)).copied().collect();
                beside_on.push((leader.is_some() && manual::follows_inside(&points, doors.map(|d| d.1.is_some())), manual::followed_legs(&lineups_of_legs, &stops)));
            }
        }
        for (i, leg) in legs.iter().enumerate() {
            // Flush-mounted through a room: along its installation zones, in its walls or
            // floor (apart from the routes through the room's air).
            if flush_leg(job, leg) {
                item.ruled.skipped.extend(places.on_way(&job.steps, leg.lineup, [leg.a, leg.b], &[]).into_iter().map(|s| (Step { at: 0.0, ..s }, None)));
                let ri = lineups[leg.lineup][0];
                match flush::route(prj, ri, sub(leg.a, pos[ri]), sub(leg.b, pos[ri]), job.laying, job.diameter, rules) {
                    Some(points) => {
                        let points: Vec<V3> = points.into_iter().map(|q| add(q, pos[ri])).collect();
                        let radii = grid::corner_radii(&points, radius);
                        ways.push((leg.lineup, points, 0.0, radii));
                        hand_legs.push(HandLeg::default());
                        continue;
                    }
                    None => {
                        no_zone = true;
                        ways.clear();
                        break;
                    }
                }
            }
            let space = spaces.entry(leg.lineup).or_insert_with(|| make_space(leg.lineup));
            // Classes that come later keep apart from those routed before them.
            if zoned.get(&leg.lineup) != Some(&job.class) {
                space.update_zones(rules.segregation);
                zoned.insert(leg.lineup, job.class);
            }
            let aims = [aims[0].filter(|_| i == 0), aims[1].filter(|_| i + 1 == legs.len())];
            let ignore = job.ignore(leg);
            let mut req = job.request(leg, space, &ignore, rules);
            // A core with no room to run on before its first bend, or led aside there by its
            // control points, leaves the sheath as it can.
            let free = grid::Request { leave: [[0.0; 3], req.leave[1]], ..req };
            if i == 0 && along.is_some() {
                let have = manual::Laying { space, req: &req, radius, rules, automatic: rules, others: &[], ducts: None, door: [false; 2] }.no_way_out(0).filter(|have| *have < manual::least_out(radius));
                let aside = stops.iter().find(|s| s.0 == leg.lineup).is_some_and(|s| manual::beside_end(&req, 0, radius, s.1.at));
                if have.is_some() || aside {
                    req = free;
                    item.ends[0].leave = None;
                }
                blocked.extend(have.map(|have| (0, have)));
            }
            // Led through its control points on the leg; without them where it cannot be.
            let vias = vias(job, leg);
            on_legs.extend(vias.iter().map(|v| v.0));
            // By the steps of the routing rules; a frozen route stays as it is.
            let kept = job.steps.is_empty() || thawed.get(i).is_some_and(|p| thawed_ok(p, leg, space, &req));
            let steps = if kept { Vec::new() } else { places.on_way(&job.steps, leg.lineup, [leg.a, leg.b], &[]) };
            // A rule above the one that lays it by hand leads it instead of its points; they still lead it where none does.
            let beside_rules = if steps.iter().any(|s| s.below) || panel::route_rules::by_hand(&prj.layout, &job.key).is_some() { &[][..] } else { &vias[..] };
            let (led, by) = panel::route_rules::follow_first(&steps, true, |s| {
                let way = steps::way(space, &places, [leg.a, leg.b], beside_rules, s, &req, rules)?;
                Some(steps::straight_in(space, &places, way, aims, s, &req))
            });
            item.ruled.led |= by.led;
            item.ruled.skipped.extend(by.skipped);
            rerouted |= is_frozen && led.is_some();
            // The routes followed, where they run through this line-up or room.
            let line = |l: &String| {
                let l = items.iter().chain(around).find(|i| i.key == *l && i.routed())?;
                let here = |(leg_of, _): &(Option<usize>, &[V3])| leg_of.or(l.enclosures.first().copied()).and_then(lineup_of) == Some(leg.lineup);
                l.stretches().into_iter().find(here).map(|(_, points)| manual::Laid { points: points.to_vec(), half: l.diameter / 2.0 })
            };
            let lines: Vec<Option<manual::Laid>> = leaders.iter().map(|l| l.and_then(line)).collect();
            let mut mine: Vec<manual::Stop> = stops.iter().filter(|s| s.0 == leg.lineup).map(|s| s.1).collect();
            // Where it goes over to another route and leaves it: on that one.
            for s in mine.iter_mut().filter(|s| s.joint.is_some()) {
                if let Some(Some(l)) = joints.get(s.number).copied().flatten().and_then(|k| lines.get(k)) {
                    *s = manual::Stop { at: manual::joined_at(&l.points, s.at, s.joint), ..*s };
                }
            }
            let origin = pos[lineups[leg.lineup][0]];
            let relative = |points: &[V3]| points.iter().map(|q| sub(*q, origin)).collect::<Vec<V3>>();
            let mut told = HandLeg { stops: mine.iter().map(|s| sub(s.at, origin)).collect(), leaders: lines.iter().flatten().map(|l| relative(&l.points)).collect(), ..Default::default() };
            let over = |n: usize| match job.wire.and_then(|w| wiring.get(w)) {
                Some(w) => !w.on_door() && if n == 0 { w.door.0 } else { w.door.1 }.is_some(),
                None => over_door::over_hinge(&job.ends[n]),
            };
            let door = [i == 0 && over(0), i + 1 == legs.len() && over(1)];
            // It stays where it lay when another route was changed, or goes back to where it was laid.
            let led_so = |l: &&HandLeg| {
                let same = l.leaders.len() == told.leaders.len() && l.leaders.iter().zip(&told.leaders).all(|(a, b)| manual::same_way(a, b));
                same && l.points.len() > 1 && manual::same_way(&l.stops, &told.stops)
            };
            let leg_of = |kept: fn(&HandWay) -> &Vec<HandLeg>| lay_there(job).map(kept).filter(|k| k.len() == legs.len()).map(|k| &k[i]).filter(led_so);
            let (home, lay) = (leg_of(|w| &w.home), leg_of(|w| &w.legs));
            let in_place = |l: &HandLeg| l.points.iter().map(|q| add(*q, origin)).collect::<Vec<V3>>();
            let lies = |l: &&HandLeg| {
                let others = laid.get(&leg.lineup).map_or(&[][..], |o| o);
                let apart = || manual::Laying { space, req: &req, radius, rules, automatic: rules, others, ducts: None, door }.beside(&in_place(l)).is_some();
                manual::still_lies(space, l, origin, [leg.a, leg.b], &req) && (rank[n] == 0 || apart())
            };
            let mut stays = false;
            let mut before = Vec::new();
            let stayed = home.into_iter().chain(lay).filter(lies).min_by_key(|l| l.told());
            let led_by_hand = hand.is_some() && led.is_none() && job.fixed.is_none();
            // What it had to tell is still so while nothing else stands there: no matter which routes went meanwhile.
            let as_told = |l: &&HandLeg| l.told() == (0, 0) || lay_there(job).is_some_and(|w| w.standing == *standing.get_or_init(|| prj.layout.standing()));
            let through = if led.is_some() {
                led
            } else if let Some(l) = stayed.filter(as_told) {
                (told, stays) = (l.clone(), true);
                on_legs.extend(mine.iter().map(|s| s.number));
                passed.extend(mine.iter().map(|s| (s.number, s.at)));
                Some(space.way_along(in_place(l), &req))
            } else if let Some(h) = hand {
                let others = laid.get(&leg.lineup).cloned().unwrap_or_default();
                let mut others = others;
                others.extend(lines.iter().flatten().cloned());
                // The way of one without control points through the cable ducts, for what the automatic routing lays of it.
                let wire = job.wire.and_then(|wi| wiring.get(wi)).map(|w| panel::Carried::laid(prj, &w.cable, &w.net));
                let network = |ends: [manual::DuctEnd; 2]| {
                    let within = |k: &usize| ends.iter().all(|x| (pos[*k][0]..=pos[*k][0] + prj.layout.enclosures[*k].width).contains(&x.at[0]));
                    let k = lineups[leg.lineup].iter().copied().find(within)?;
                    let e = &prj.layout.enclosures[k];
                    let [a, b] = ends.map(|x| panel::WireEnd { pos: e.over_plate(sub(x.at, pos[k])).0, exit: manual::exit_along(x.leave) });
                    let back = |duct: u64, from: f32, to: f32| e.item(duct).map_or(1.0, |it| ends[0].back(a.pos, it, from, to).max(ends[1].back(b.pos, it, from, to)));
                    let way = networks.of(k).route(a, b, wire, &back);
                    way.via_ducts.then(|| way.in_space(DUCT_PROFILE.1 / 2.0).iter().map(|q| add(e.plate_point(crate::geom::p(q[0], q[1]), q[2]), pos[k])).collect::<Vec<V3>>())
                };
                // What the automatic lays of a cable, through the cable ducts where they are no long way round
                // for all of it, with what lies on the door.
                let network_leads = job.kind == RouteKind::Cable && (h.auto_end || h.points.iter().any(|p| p.auto)) && {
                    let short = |a: V3, b: V3| {
                        let direct = (a[0] - b[0]).abs() + (a[1] - b[1]).abs();
                        network([a, b].map(|at| manual::DuctEnd { at, leave: [0.0; 3], on: [0.0; 3] })).is_some_and(|way| grid::length(&way) + job.extra <= manual::DETOUR * (direct + job.extra))
                    };
                    // From the points it is led through, too: they lead it there.
                    let mut here = stops.iter().filter(|s| s.0 == leg.lineup).map(|s| s.1.at);
                    let first = here.next();
                    let last = here.next_back().or(first);
                    short(leg.a, leg.b) || first.is_some_and(|q| short(leg.a, q)) || last.is_some_and(|q| short(q, leg.b))
                };
                let by_ducts = match job.kind {
                    RouteKind::Wire => !rules.wires_3d,
                    // A cable that runs through some without points, too; where the automatic leads it
                    // on from its last point behind the hinge, if need be bent tighter.
                    RouteKind::Cable => network_leads || {
                        let onward = h.auto_end && h.points.first().is_some_and(|p| p.auto) && !stops.iter().any(|s| s.0 == leg.lineup);
                        let through = |s: f32| space.route_with(leg.a, leg.b, &bent(&req, s, radius, space.cell), rules, None).0.map(|w| space.in_ducts(&w.points) > 0.25 * grid::length(&w.points));
                        let mut shares = std::iter::once(1.0).chain(manual::TIGHTER);
                        shares.find_map(|s| through(s).filter(|ducts| *ducts || !onward)).unwrap_or(false)
                    },
                    _ => false,
                };
                let by_ducts = by_ducts.then(|| manual::through_ducts(rules));
                // It is bent tighter there where that leads it into them.
                let bent_into = || by_ducts.as_ref().filter(|_| job.kind == RouteKind::Cable).and_then(|r| std::iter::once(1.0).chain(manual::TIGHTER).fold(None, |best, s| into_ducts(space, leg, &req, r, radius, s, best))).map_or(1.0, |b| b.1);
                let share = if network_leads { 1.0 } else { bent_into() };
                let hand_req = if share < 1.0 { bent(&req, share, radius, space.cell) } else { req };
                let ducts: Option<&manual::DuctWay> = if by_ducts.is_some() && (wire.is_some() || job.kind == RouteKind::Cable) { Some(&network) } else { None };
                let laying = manual::Laying { space, req: &hand_req, radius: share * radius, rules, automatic: by_ducts.as_ref().unwrap_or(rules), others: &others, ducts, door };
                let mut own = mine.clone();
                let mut beside: Vec<manual::Beside> = lines.iter().enumerate().filter_map(|(k, l)| l.as_ref().filter(|_| beside_on[k].0).and_then(|l| manual::Beside::of(l, h, k, &mut own, beside_on[k].1[i]).filter(|b| b.runs(leg.a, leg.b)))).collect();
                laying.apart(&mut beside, &mut own);
                let end = end_run.map(|on| on && i + 1 == legs.len());
                let again = home.or(lay).and_then(|l| laying.again(l, &in_place(l), [leg.a, leg.b], &mine, end));
                if again.is_some() {
                    before = home.or(lay).map(in_place).unwrap_or_default();
                }
                let led = if again.is_some() { again } else if own.is_empty() && beside.is_empty() && !end_run[0] { None } else {
                    let led = laying.best_through(leg.a, leg.b, &own, end, &beside);
                    if job.kind == RouteKind::Cable { led.map(|l| laying.into_ducts(l, leg.a, leg.b, &own, end, &beside)) } else { led }
                };
                let says = |(led, r): &(manual::Led, f32)| (led.missed.len(), led.tight.len() + led.detours.len() + usize::from(*r < radius));
                let stayed = stayed.filter(|l| led.as_ref().is_none_or(|led| says(led) >= l.told()));
                if led.is_none() && own.is_empty() && beside.is_empty() {
                    // Hardly anything of that one lies here: beside it on the door.
                    passed.extend(mine.iter().map(|s| (s.number, s.at)));
                }
                if stayed.is_none() && led.is_none() && !own.is_empty() {
                    // Told below why it finds none.
                    on_legs.extend(mine.iter().map(|s| s.number));
                    blocked.extend((0..2).filter_map(|i| laying.no_way_out(i).map(|have| (i, have))));
                }
                match (stayed, led) {
                    // Laid anew there would be as much to tell.
                    (Some(l), _) => {
                        (told, stays) = (l.clone(), true);
                        on_legs.extend(mine.iter().map(|s| s.number));
                        passed.extend(mine.iter().map(|s| (s.number, s.at)));
                        Some(space.way_along(in_place(l), &req))
                    }
                    (_, Some((led, r))) => {
                        on_legs.extend(mine.iter().map(|s| s.number));
                        passed.extend(mine.iter().map(|s| (s.number, s.at)));
                        told = HandLeg { beside: led.beside, tighter: (r < radius).then_some(r), automatic: led.automatic, missed: led.missed, tight: led.tight, detours: led.detours, ..told };
                        Some(led.way)
                    }
                    // Its points lie on the door only, or it finds no place beside the other route here:
                    // on through the cable ducts all the same.
                    (_, None) if own.is_empty() && job.fixed.is_none() => {
                        // As one laid by hand goes on from its last point.
                        let on = ducts.and_then(|_| laying.through_network(leg.a, leg.b));
                        let searched = || {
                            let share = bent_into();
                            let req = bent(&req, share, radius, space.cell);
                            let way = by_ducts.as_ref().and_then(|r| space.route_with(leg.a, leg.b, &req, r, None).0)?;
                            Some((sheath::straight_in(space, way, aims, &req), share * radius))
                        };
                        let way = match on {
                            // (A stiff one may find none of the entries of the network in reach.)
                            Some(on) if job.kind == RouteKind::Cable => Some(searched().filter(|w| w.0.free + manual::FAR_OUTSIDE < on.0.free).unwrap_or(on)),
                            on => on.or_else(searched),
                        };
                        told.tighter = way.as_ref().map(|w| w.1).filter(|r| *r < radius);
                        way.map(|w| w.0)
                    }
                    _ => None,
                }
            } else if vias.is_empty() {
                // The short cores of a cable the way one lays them by hand: the cells of the
                // automatic routing are too large for them.
                let others = laid.get(&leg.lineup).cloned().unwrap_or_default();
                let laying = manual::Laying { space, req: &req, radius, rules, automatic: rules, others: &others, ducts: None, door: [false; 2] };
                let led = job.core.as_ref().filter(|_| job.fixed.is_none() && thawed.get(i).is_none()).and_then(|_| laying.core_or(leg.a, leg.b, along.filter(|_| i == 0).map(|_| &free)));
                led.map(|(led, r)| {
                    if r < radius {
                        tighter_bends = Some(r);
                    }
                    led.way
                })
            } else {
                match controls::route_through(space, leg.a, leg.b, &vias, &req, rules) {
                    Ok((w, at)) => {
                        passed.extend(vias.iter().map(|v| v.0).zip(at));
                        Some(w)
                    }
                    // No way over the hinge of its swing frame: the shortest way.
                    Err(_) if !controlled(job) => {
                        let frame = hinges.get(job.key.as_str()).map(|h| h.2.as_str()).unwrap_or_default();
                        let message = tr_fmt!("{} {} finds no way over the hinge of swing frame {}: it is laid the shortest way and may be torn when the frame swings out. Leave room beside the hinge.", job.kind.title(), job.label, frame);
                        problems.push(Problem { level: Level::Warning, message, target: job.target });
                        None
                    }
                    Err(f) => {
                        let message = controls::message(f, job.kind, &job.label, radius);
                        item.control_error.get_or_insert_with(|| message.clone());
                        problems.push(Problem { level: Level::Error, message, target: job.target });
                        None
                    }
                }
            };
            let way = match (&job.fixed, thawed.get(i), through) {
                (_, _, Some(w)) => Some((w.points, w.cells, w.free)),
                (Some(points), _, None) => Some((points.clone(), space.cells_along(points), 0.0)),
                (None, Some(points), None) if thawed_ok(points, leg, space, &req) => Some((points.clone(), space.cells_along(points), 0.0)),
                (None, _, None) => {
                    rerouted |= is_frozen;
                    // Found ahead: taken where no routing path became full for it since and
                    // no route took its room (the same as searched now); otherwise searched
                    // again, with the costs to the goal worked out then where they still hold.
                    let entry = ahead.remove(&(n, i));
                    finish_ahead(space,&req,area,rules.reuse_failed_searches,entry,|costs|space.route_with(leg.a,leg.b,&req,rules,costs).0)
                    .or_else(|| along.filter(|_| i == 0).and_then(|_| space.route_with(leg.a, leg.b, &free, rules, None).0))
                    .or_else(|| {
                        // Bent tighter and told rather than not laid, as by hand; a tube would kink.
                        let ducts = manual::through_ducts(rules);
                        let tighter = manual::TIGHTER.into_iter().filter(|_| job.kind == RouteKind::Cable);
                        let share = tighter.fold(None, |best, s| into_ducts(space, leg, &req, &ducts, radius, s, best))?.1;
                        let way = space.route_with(leg.a, leg.b, &bent(&req, share, radius, space.cell), &ducts, None).0?;
                        tighter_bends = Some(tighter_bends.map_or(share * radius, |t: f32| t.min(share * radius)));
                        Some(way)
                    })
                    .map(|w| sheath::straight_in(space, w, aims, &req))
                    .map(|w| (w.points, w.cells, w.free))
                }
            };
            let Some((points, cells, free)) = way else {
                let first = lineups[leg.lineup][0];
                let why = space.why_none(leg.a, leg.b, &req, rules);
                let in_way = if why.radius.is_none() && why.item.is_none() { space.route_in_way(leg.a, leg.b, &req, rules) } else { None };
                let why = in_way.as_ref().map_or(why, |r| grid::NoWay { at: Some(r.at), ..Default::default() });
                let mut obstacle = Obstacle::of(prj, why, first, pos[first]);
                if let Some(r) = in_way {
                    let zone = space.end_zone(&req);
                    let end = if i == 0 && dist(leg.a, r.at) <= zone {
                        Some(0)
                    } else if i + 1 == legs.len() && dist(leg.b, r.at) <= zone {
                        Some(1)
                    } else {
                        None
                    };
                    obstacle.end = end.map(|k| item.ends[k].tag.clone()).filter(|t| !t.is_empty());
                    obstacle.strip = job.kind == RouteKind::Cable && job.core.is_none();
                    obstacle.alone = r.alone;
                    obstacle.route = Some(r.label);
                }
                item.obstacle = Some(obstacle);
                ways.clear();
                break;
            };
            // In the cable ducts it takes a lane of its own beside those laid by hand before it and where it comes back, and keeps that. (Not where
            // the 3D view lays what the automatic routing leads of it among the others.)
            let stacked = |h: &manual::Hand| (rules.fill_from_floor || manual::layer(&prj.layout, &job.key) != 0) && (0..=h.points.len()).any(|n| h.is_open(n));
            let others = laid.get(&leg.lineup).map_or(&[][..], |o| o);
            let aside = (!stays && led_by_hand && !hand.is_some_and(stacked)).then_some(others).and_then(|others| {
                let lain: Vec<(V3, V3, f32)> = others.iter().flat_map(|o| o.points.windows(2).map(|s| (s[0], s[1], o.half))).collect();
                let at: Vec<V3> = passed.iter().map(|q| q.1).collect();
                let clear = |way: &[V3], ends: [bool; 2]| (space.line_clear(way, ends, &req) || ends == [true; 2] && space.still_free(way, &req)) && space.keeps_to_slots(way, &points, &at, job.diameter / 2.0);
                let lane = bundles::on_free_lanes(&points, &before, &grid::corner_radii(&points, radius), job.diameter / 2.0, &lain, &space.channels(), &clear)?;
                Some(lane.0).filter(|l| clear(l, [true; 2]))
            });
            let (points, cells, free) = match aside {
                Some(lane) => {
                    for (_, q) in passed.iter_mut().filter(|q| dist(manual::nearest_on(&points, q.1), q.1) < 1.0) {
                        *q = manual::nearest_on(&lane, *q);
                    }
                    let w = space.way_along(lane, &req);
                    (w.points, w.cells, w.free)
                }
                None => (points, cells, free),
            };
            if hand.is_some() {
                if let Some(r) = told.tighter {
                    tighter_bends = Some(tighter_bends.map_or(r, |t: f32| t.min(r)));
                }
                item.automatic.extend(&told.automatic);
                item.missed.extend(&told.missed);
                tight.extend(&told.tight);
                detours.extend(&told.detours);
                followed |= told.beside;
                // One that stays keeps its free length too: a cable duct moved and moved back changes nothing of it.
                let free = if stays { told.free } else { space.way_along(points.clone(), &req).free };
                hand_legs.push(HandLeg { points: relative(&points), free, ..told });
            }
            let radii = match tighter_bends.filter(|_| hand.is_some()) {
                Some(least) => space.bend_radii(&points, least, radius, &req),
                None => grid::corner_radii(&points, radius),
            };
            space.occupy(&cells, job.class, area);
            if !known {
                space.load_ducts(&cells, area);
            }
            // The routes after it keep apart from it (not from the way of a wire along the
            // cable ducts of the plate: it is laid out with the others in the 3D view);
            // where there is no cable duct, wires and cables are tied to it.
            if job.fixed.is_none() {
                let zone = space.end_zone(&req);
                space.lay(grid::Laid {
                    label: job.label.clone(),
                    points: points.clone(),
                    diameter: job.diameter,
                    reach,
                    ends: [(leg.a, zone), (leg.b, zone)],
                    items: req.ignore.to_vec(),
                    tied: job.kind != RouteKind::Tube,
                });
            }
            if hand.is_some() {
                laid.entry(leg.lineup).or_default().push(manual::Laid { points: points.clone(), half: job.diameter / 2.0 });
            }
            if job.kind == RouteKind::Cable {
                slot = space.narrowest_slot(&points).filter(|w| *w < job.diameter).or(slot);
            }
            if !known {
                let (more, corners) = space.set_lengths(&points, &req);
                set_length += more;
                set_bends += corners.len() as f32 * rounded_off(radius, grid::bends(&points).1);
            }
            ways.push((leg.lineup, points, free, radii));
        }
        // Control points in no line-up or room the route is searched through; a wire to
        // the door keeps its way along the door.
        let count = if hand.is_some() { stops.len() } else if controlled(job) { controls[job.key.as_str()].len() } else { 0 };
        if let Some(h) = hand.or_else(|| hands.get(&job.key).filter(|_| !item.missed.is_empty())) {
            item.missed.sort_unstable();
            item.missed.dedup();
            // One laid by hand has at each corner as much of its bend radius as there is room for, however tight it was searched.
            let laid = || ways.iter().flat_map(|w| &w.3).copied().filter(|r| *r > 0.0 && *r < radius - 0.05).reduce(f32::min);
            let tighter = tighter_bends.and_then(|r| if hand.is_some() { laid() } else { Some(r) });
            let mut told: Vec<String> = tighter.map(|r| manual::tighter_message(job.kind, &job.label, r, radius)).into_iter().collect();
            told.extend(item.missed.iter().map(|&n| manual::missed_message(job.kind, &job.label, n)));
            told.extend(item.automatic.iter().map(|&n| manual::automatic_message(job.kind, &job.label, n, h.points.len())));
            told.extend(detours.iter().map(|&n| manual::detour_message(job.kind, &job.label, n, h.points.len(), radius)));
            told.extend(tight.iter().map(|&n| manual::tight_message(job.kind, &job.label, n, radius)));
            told.extend(blocked.iter().map(|&(i, have)| manual::blocked_message(job.kind, &job.label, &job.ends[i].tag, have, job.straight[i] + radius)));
            let alone = |l: &&String| beside_on.first().is_some_and(|b| b.0) && !followed && !item.ruled.led && !over_door::beside_there(prj, wiring, &jobs, around, job, l, h);
            if let Some(l) = h.leader.as_ref().filter(alone) {
                told.push(manual::alone_message(job.kind, &job.label, l));
            }
            item.control_error = (!told.is_empty()).then(|| told.join("\n"));
            problems.extend(told.into_iter().map(|message| Problem { level: Level::Warning, message, target: job.target }));
        } else if let Some(r) = tighter_bends {
            problems.push(Problem { level: Level::Warning, message: manual::tighter_message(job.kind, &job.label, r, radius), target: job.target });
        }
        if hand.is_none() {
            problems.extend(blocked.iter().map(|&(i, have)| Problem { level: Level::Warning, message: manual::blocked_message(job.kind, &job.label, &job.ends[i].tag, have, job.straight[i] + radius), target: job.target }));
        }
        // One led by a routing rule keeps to its ducts: the check of the rules says that its points are not used.
        // The check of the harnesses says it of one in a bundle.
        let ruled = job.wire.is_some_and(|wi| wiring[wi].ruled.led || wiring[wi].bundled.is_some());
        if known && !ruled && controls.get(job.key.as_str()).is_some_and(|c| !c.is_empty()) {
            let message = tr_fmt!("{} {} runs to the door: it cannot be led through its control points. Remove them.", job.kind.title(), job.label);
            item.control_error.get_or_insert_with(|| message.clone());
            problems.push(Problem { level: Level::Error, message, target: job.target });
        }
        for n in (0..count).filter(|n| (hand.is_none() || stops.iter().any(|s| s.1.number == *n)) && !on_legs.contains(n) && hand.is_none_or(|h| h.leader.is_none())) {
            let message = tr_fmt!("Control point {} of {} {} lies off its way: in no cabinet or room it is routed through. Move the control point onto its way.", n + 1, job.kind.title(), job.label);
            item.control_error.get_or_insert_with(|| message.clone());
            problems.push(Problem { level: Level::Error, message, target: job.target });
        }
        if passed.len() == count && count + on_door.len() > 0 {
            passed.extend(on_door);
            passed.sort_by_key(|p| p.0);
            item.controls = passed.into_iter().map(|p| p.1).collect();
        }
        if rerouted {
            item.status = Status::Rerouted;
            problems.push(Problem { level: Level::Warning, message: tr_fmt!("Frozen route of {} is no longer possible and was routed again", job.label), target: job.target });
        } else if is_frozen && !known {
            item.status = Status::Frozen;
        }
        if ways.is_empty() && no_zone {
            item.status = Status::Unrouted(tr("no way through the installation zones").to_string());
            problems.push(Problem { level: Level::Error, message: tr_fmt!("{} {} cannot be laid flush-mounted: the installation zones of the room do not join its ends", job.kind.title(), job.label), target: job.target });
            items.push(item);
            continue;
        }
        if ways.is_empty() {
            item.status = Status::Unrouted(tr("no way through the enclosure").to_string());
            let mut message = tr_fmt!("{} {} cannot be routed: no way that keeps half its thickness clear of everything and bends with its radius of {} mm. Move its ends or make room for it.", job.kind.title(), job.label, format!("{radius:.0}"));
            if let Some(why) = item.obstacle.as_ref().and_then(Obstacle::text) {
                message = format!("{message} {why}");
            }
            problems.push(Problem { level: Level::Error, message, target: job.target });
            items.push(item);
            continue;
        }
        if let Some(w) = slot {
            let message = tr_fmt!("Cable {} is {} mm thick, the slots of the cable duct it runs through are {} mm wide: strip its sheath in the duct, or break fingers out.", job.label, format!("{:.1}", job.diameter), format!("{w:.1}"));
            problems.push(Problem { level: Level::Info, message, target: job.target });
        }
        // (One a routing rule leads instead of its points has no way of its own.)
        if let Some(rule) = prj.layout.laying_rule(&job.key).filter(|_| hand.is_some() && !item.ruled.led && hand_legs.len() == legs.len()) {
            let was = lay_there(job).map(|w| if w.home.is_empty() { &w.legs } else { &w.home });
            let home = was.filter(|w| w.len() != hand_legs.len() || w.iter().zip(&hand_legs).any(|(a, b)| !manual::same_way(&a.points, &b.points))).cloned().unwrap_or_default();
            let tells = hand_legs.iter().any(|l| l.told() != (0, 0));
            let standing = if tells { *standing.get_or_init(|| prj.layout.standing()) } else { 0 };
            item.way = Some(HandWay { laid_by: rule.laying(), diameter: job.diameter, bend_radius: radius, legs: hand_legs, home, standing, lanes: item.way.take().map(|w| w.lanes).unwrap_or_default() });
        }
        let mut length = 0.0;
        for (_, points, free, _) in &ways {
            let (bends, shortest) = grid::bends(points);
            // Corners are rounded with the bend radius where the stretches allow it.
            let rounding = if bends > 0 { bends as f32 * radius.min(shortest / 2.0).max(0.0) * (2.0 - std::f32::consts::FRAC_PI_2) } else { 0.0 };
            length += grid::length(points) - rounding;
            item.bends += bends;
            item.free += if known { 0.0 } else { *free };
        }
        length += through_walls + set_length + set_bends;
        // Tubes go on straight into the nozzles of their devices.
        if let (Some(tip), Some((_, points, _, radii))) = (job.ends[0].nozzle, ways.first_mut()) {
            length += dist(tip, points[0]);
            points.insert(0, tip);
            radii.insert(0, 0.0);
            radii[1] = radius;
        }
        if let (Some(tip), Some((_, points, _, radii))) = (job.ends[1].nozzle, ways.last_mut()) {
            length += dist(tip, points[points.len() - 1]);
            points.push(tip);
            if let Some(r) = radii.last_mut() {
                *r = radius;
            }
            radii.push(0.0);
        }
        item.partial = outside.contains(&job.key);
        item.length = match (known, job.wire) {
            (true, Some(wi)) => wiring[wi].length,
            _ => length + job.extra,
        };
        // Stretches between bends need room for the arcs of both (the bend radius each);
        // the ways out of the nozzles count, the lane changes are left out.
        let close_bends = ways.iter().any(|(_, points, ..)| grid::close_bends(points, 2.0 * radius) > 0);
        if close_bends && job.kind != RouteKind::Wire && tighter_bends.is_none() {
            problems.push(Problem { level: Level::Warning, message: tr_fmt!("{} {}: bends closer than the bend radius ({} mm)", job.kind.title(), job.label, format!("{radius:.0}")), target: job.target });
        }
        // A hose with its length set in the schematic must reach along its route (the cutting
        // allowance is added to either).
        let laid = item.length - 2.0 * prj.fluid.allowance;
        if job.set_length > 0.0 && job.set_length + 0.5 < laid {
            let (set, routed) = (format!("{:.2}", job.set_length / 1000.0), format!("{:.2}", laid / 1000.0));
            problems.push(Problem { level: Level::Warning, message: tr_fmt!("Hose {}: length {} m shorter than its 3D route of {} m", job.label, set, routed), target: job.target });
        }
        let step = rules.cut(job.kind).max(1.0);
        item.cut = (item.length / step).ceil() * step;
        for (lu, points, _, radii) in &ways {
            let mut encs: Vec<usize> = Vec::new();
            for q in points {
                if let Some(k) = lineups[*lu].iter().copied().find(|&k| is_room(*lu) || (q[0] >= pos[k][0] - 0.5 && q[0] <= pos[k][0] + prj.layout.enclosures[k].width + 0.5)) {
                    if encs.last() != Some(&k) {
                        encs.push(k);
                    }
                }
            }
            if ways.len() > 1 {
                let enclosure = encs.first().copied().unwrap_or(lineups[*lu][0]);
                item.legs.push(RouteLeg { enclosure, points: points.clone(), radii: radii.clone() });
            }
            for k in encs {
                if item.enclosures.last() != Some(&k) {
                    item.enclosures.push(k);
                }
            }
            item.points.extend(points.iter().copied());
            item.radii.extend(radii.iter().copied());
        }
        if let (Some(wi), false) = (job.wire, known) {
            apply_to_wire(prj, &pos, &mut wiring[wi], &item.points, job.extra + set_length);
            item.length = wiring[wi].length;
            item.cut = (item.length / step).ceil() * step;
        }
        items.push(item);
    }
    // In the order the routes were asked for.
    if !hands.is_empty() {
        let mut slots: Vec<Option<RoutedItem>> = vec![None; order.len()];
        for (item, &n) in items.into_iter().zip(&turns) {
            slots[order[n]] = Some(item);
        }
        items = slots.into_iter().flatten().collect();
    }
    stripped_lengths(&mut items, rules);
    let (mut bundles, branches) = bundles::find(&items, rules.grid.max(5.0));
    // Cable ties hold the bundles of wires and cables that run freely: clear of where
    // their routes bend, join and leave.
    for b in &mut bundles {
        let (enclosure, way) = bundles::way_of(b, &items, rules.grid.max(5.0));
        let Some(space) = enclosure.and_then(lineup_of).and_then(|lu| spaces.get(&lu)).filter(|s| s.ties()) else { continue };
        let bend = b.items.iter().map(|&i| items[i].bend_radius).fold(0.0, f32::max);
        b.ties = bundles::tie_points(&way, bend + space.cell, TIE_PITCH * space.cell).into_iter().filter(|q| space.tied_at(*q)).collect();
    }
    // Classes that keep apart in one bundle; routes that end at the same device (the
    // power cable and the pipes of a heat pump) meet at it, where they leave it
    // ([`grid::Request::at`]) and come up to it.
    let at_common_end = |b: &Bundle| {
        let ends = |i: usize| items[i].ends.iter().filter_map(|e| e.item).collect::<Vec<u64>>();
        let first = b.items.first().map_or_else(Vec::new, |&i| ends(i));
        b.length <= 4.0 * rules.grid.max(5.0) && first.iter().any(|id| b.items.iter().all(|&i| ends(i).contains(id)))
    };
    for b in bundles.iter().filter(|b| !at_common_end(b)) {
        let classes: Vec<Class> = b.items.iter().map(|&i| items[i].class).collect();
        if classes.iter().any(|a| classes.iter().any(|c| a.keeps_apart(*c))) {
            // Shielded cables are reported with their shield.
            let labels: Vec<&str> = b.items.iter().filter(|&&i| items[i].kind != RouteKind::Wire && !items[i].shielded).map(|&i| items[i].label.as_str()).collect();
            if !labels.is_empty() {
                problems.push(Problem { level: Level::Warning, message: tr_fmt!("Segregation: {} run together with power conductors over {} mm", labels.join(", "), format!("{:.0}", b.length)), target: None });
            }
        }
    }
    let mut paths = Vec::new();
    for space in spaces.values() {
        for p in space.paths.iter().filter(|p| !p.implied) {
            paths.push(PathUse { enclosure: p.enclosure, path: p.id, items: p.items, area: p.used, capacity: p.capacity });
            if p.capacity > 0.0 && p.used > p.capacity {
                let e = &prj.layout.enclosures[p.enclosure];
                let name = e.paths.iter().find(|x| x.id == p.id).map(|x| x.name.clone()).unwrap_or_default();
                problems.push(Problem { level: Level::Warning, message: tr_fmt!("{}: routing path {} is full ({} % of its usable cross-section)", e.name, name, format!("{:.0}", p.used / p.capacity * 100.0)), target: None });
            }
        }
    }
    paths.sort_by(|a, b| a.enclosure.cmp(&b.enclosure).then(a.path.cmp(&b.path)));
    let (shields, shield_problems) = shield::analyse(prj, &items, &bundles);
    problems.extend(shield_problems);
    for it in items.iter().filter(|i| i.kind != RouteKind::Wire && i.ends.iter().any(|e| e.enclosure.is_some() && e.item.is_none())) {
        problems.push(Problem { level: Level::Info, message: tr_fmt!("{} {} enters through the bottom: no cable gland in the enclosure", it.kind.title(), it.label), target: None });
    }
    for (it, i) in items.iter().flat_map(|it| [(it, 0), (it, 1)]).filter(|(it, i)| it.kind == RouteKind::Cable && !it.ends[*i].apart.is_empty()) {
        let (end, stripped) = (&it.ends[i], items.iter().any(|x| x.core.as_ref().is_some_and(|c| c.cable == it.key && c.end == i)));
        let message = if stripped {
            tr_fmt!("Cable {}: its cores to {} are not laid, the devices are not in the enclosure its sheath ends in", it.label, end.apart.join(", "))
        } else {
            tr_fmt!("Cable {} ends at {}: its cores to {} are not laid. Strip its sheath at this end", it.label, end.tag, end.apart.join(", "))
        };
        problems.push(Problem { level: Level::Info, message, target: None });
    }
    for it in items.iter().filter(|i| i.partial) {
        problems.push(Problem { level: Level::Info, message: tr_fmt!("{} {} is routed to the cable entries of its enclosures: they stand in no common room, the way between them is not part of the layout", it.kind.title(), it.label), target: None });
    }
    for it in items.iter().filter(|i| roof_entries.contains(&i.key)) {
        problems.push(Problem { level: Level::Info, message: tr_fmt!("{} {} enters through the roof: no cable gland on the roof, sides or rear", it.kind.title(), it.label), target: None });
    }
    let mut changes = Vec::new();
    for f in &prj.layout.frozen {
        let now = items.iter().find(|i| i.key == f.key && i.routed());
        // The length of a part is none to compare with.
        if now.is_some_and(|i| i.partial) {
            continue;
        }
        // (Frozen without what is stripped of a cable, see `freeze`.)
        let after = now.map(|i| i.length - i.stripped[0] - i.stripped[1]);
        if after.is_none_or(|a| (a - f.length).abs() > 1.0) {
            let label = items.iter().find(|i| i.key == f.key).map(|i| i.label.clone()).unwrap_or_else(|| f.key.to_string());
            changes.push(Change { key: f.key.to_string(), label, before: f.length, after });
        }
    }
    grid::release_search();
    Routing { items, bundles, branches, shields, paths, changes, problems, rerouted: Vec::new() }
}

/// How much shorter a way is for one of its corners rounded with the bend radius, between
/// stretches of which the shortest is `shortest` long.
fn rounded_off(radius: f32, shortest: f32) -> f32 {
    radius.min(shortest / 2.0).max(0.0) * (2.0 - std::f32::consts::FRAC_PI_2)
}

/// Replaces the route of a wire by its 3D route: the stretches per enclosure as
/// seen on the plates, the cable ducts it runs through, the cable passages, and its
/// length (`extra`: from the connection points to the plate, the reserve and what the set
/// lengths of routing paths add).
fn apply_to_wire(prj: &Project, pos: &[V3], w: &mut RoutedWire, points: &[V3], extra: f32) {
    let encs = &prj.layout.enclosures;
    let enclosure_at = |q: V3| (0..encs.len()).find(|&k| q[0] >= pos[k][0] - 0.5 && q[0] <= pos[k][0] + encs[k].width + 0.5);
    // Split at the boundaries between enclosures: with a point where a stretch crosses
    // the side of one (the cable passage it runs through).
    let mut cut: Vec<V3> = Vec::with_capacity(points.len());
    for s in points.windows(2) {
        cut.push(s[0]);
        let mut sides: Vec<f32> = (0..encs.len()).flat_map(|k| [pos[k][0], pos[k][0] + encs[k].width]).filter(|x| (x - s[0][0]) * (x - s[1][0]) < -1e-3).collect();
        sides.sort_by(|a, b| (a - s[0][0]).abs().total_cmp(&(b - s[0][0]).abs()));
        sides.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
        for x in sides {
            cut.push(add(s[0], scale(sub(s[1], s[0]), (x - s[0][0]) / (s[1][0] - s[0][0]))));
        }
    }
    cut.extend(points.last());
    let mut stretches: Vec<(usize, Vec<V3>, Option<V3>)> = Vec::new();
    for s in cut.windows(2) {
        let mid = [(s[0][0] + s[1][0]) / 2.0, (s[0][1] + s[1][1]) / 2.0, (s[0][2] + s[1][2]) / 2.0];
        let Some(k) = enclosure_at(mid) else { continue };
        match stretches.last_mut() {
            Some(last) if last.0 == k => last.1.push(s[1]),
            _ => {
                let entry = (!stretches.is_empty()).then_some(s[0]);
                stretches.push((k, vec![s[0], s[1]], entry));
            }
        }
    }
    let to_route = |k: usize, pts: &[V3]| {
        let e = &encs[k];
        let (pw, ph) = e.plate_size();
        let mut plate: Vec<crate::geom::P> = Vec::new();
        for q in pts {
            let (l, _) = e.over_plate(sub(*q, pos[k]));
            let pq = crate::geom::p(l.x.clamp(0.0, pw), l.y.clamp(0.0, ph));
            if plate.last().is_none_or(|x| !x.same(pq)) {
                plate.push(pq);
            }
        }
        let runs = duct_runs(e, &pts.iter().map(|q| sub(*q, pos[k])).collect::<Vec<_>>());
        panel::Route { points: plate, plate_length: grid::length(pts), via_ducts: !runs.is_empty(), runs, space: Vec::new(), looped: false, lift: 0.0, lanes: Vec::new() }
    };
    let mut it = stretches.into_iter();
    let Some((k0, p0, _)) = it.next() else { return };
    w.enclosure = k0;
    w.route = to_route(k0, &p0);
    w.legs = it.map(|(k, pts, entry)| panel::Leg { enclosure: k, route: to_route(k, &pts), passage: entry.unwrap_or(pts[0]), passage_length: 0.0 }).collect();
    w.length = w.plate_length() + extra;
}

/// Stretches of the ducts a 3D route (enclosure coordinates) runs through: on the
/// mounting plate of a cabinet, on every face of a room. Every segment counts with the
/// part of it inside the duct, also one that runs on beyond the duct (into the crossing
/// duct at a corner, past its end).
pub fn duct_runs(e: &panel::Enclosure, pts: &[V3]) -> Vec<panel::DuctRun> {
    let mut runs: Vec<panel::DuctRun> = Vec::new();
    for s in pts.windows(2) {
        let (a, b) = (s[0], s[1]);
        let dir = sub(b, a);
        for d in e.items.iter().filter(|i| i.kind == ItemKind::Duct && e.routes_in_ducts_of(i.face)) {
            let (lo, hi) = panel::item_box(e, d);
            let (mut t0, mut t1) = (0.0f32, 1.0f32);
            for i in 0..3 {
                let (l, h) = (lo[i] - 1.0, hi[i] + 1.0);
                if dir[i].abs() < 1e-6 {
                    if a[i] < l || a[i] > h {
                        t1 = -1.0;
                    }
                    continue;
                }
                let (u, v) = ((l - a[i]) / dir[i], (h - a[i]) / dir[i]);
                t0 = t0.max(u.min(v));
                t1 = t1.min(u.max(v));
            }
            if t1 < t0 {
                continue;
            }
            // Along the duct in the coordinates of its face.
            let [o, u, w, _] = panel::face_frame(e, d.face);
            let along = if d.horizontal() { u } else { w };
            let at = |t: f32| dot(sub(add(a, scale(dir, t)), o), along) / dot(along, along);
            let (s0, s1) = (at(t0), at(t1));
            if (s1 - s0).abs() > 0.01 {
                runs.push(panel::DuctRun { duct: d.id, from: s0.min(s1), to: s0.max(s1) });
            }
        }
    }
    runs
}

/// The cables, cores of stripped cables and tubes of a routing that run through cable
/// ducts, for their fill levels (the wires are counted with their routes).
pub fn duct_contents(prj: &Project, routing: &Routing) -> Vec<panel::DuctContent> {
    let pos = panel::positions(&prj.layout);
    let mut out = Vec::new();
    for it in routing.items.iter().filter(|i| (i.kind != RouteKind::Wire || i.core.is_some()) && i.routed()) {
        // Along the door as the wires there.
        for (k, d) in it.ends.iter().filter_map(|e| e.enclosure.zip(e.door.as_ref())).filter(|(_, d)| !d.route.runs.is_empty()) {
            out.push(panel::DuctContent { enclosure: k, runs: d.route.runs.clone(), diameter: it.diameter });
        }
        for (leg, pts) in it.stretches().into_iter().filter(|_| !it.ends[0].door.as_ref().is_some_and(|d| d.stays)) {
            let Some(start) = leg.or(it.enclosures.first().copied()) else { continue };
            for k in panel::lineup_of(&prj.layout, start) {
                let runs = duct_runs(&prj.layout.enclosures[k], &pts.iter().map(|q| sub(*q, pos[k])).collect::<Vec<_>>());
                if !runs.is_empty() {
                    out.push(panel::DuctContent { enclosure: k, runs, diameter: it.diameter });
                }
            }
        }
    }
    out
}

/// Freezes the routes of the given keys (all routed items without keys) for
/// production. Returns how many.
pub fn freeze(prj: &mut Project, routing: &Routing, keys: &[String]) -> usize {
    let pos = panel::positions(&prj.layout);
    let mut n = 0;
    for it in routing.items.iter().filter(|i| i.routed() && (keys.is_empty() || keys.contains(&i.key))) {
        let Some(&k) = it.enclosures.first() else { continue };
        let encs = &prj.layout.enclosures;
        // What is stripped follows from the cores each time.
        let length = it.length - it.stripped[0] - it.stripped[1];
        let relative = |k: usize, pts: &[V3]| pts.iter().map(|q| sub(*q, pos[k])).collect::<Vec<V3>>();
        let f = if it.legs.is_empty() {
            FrozenRoute { key: it.key.as_str().into(), kind: it.kind, enclosure: encs[k].id, points: relative(k, &it.points), length, legs: Vec::new() }
        } else {
            let legs = it.legs.iter().map(|l| FrozenLeg { enclosure: encs[l.enclosure].id, points: relative(l.enclosure, &l.points) }).collect();
            FrozenRoute { key: it.key.as_str().into(), kind: it.kind, enclosure: encs[k].id, points: Vec::new(), length, legs }
        };
        prj.layout.frozen.retain(|x| x.key != it.key);
        prj.layout.frozen.push(f);
        n += 1;
    }
    prj.layout.frozen.sort_by(|a, b| a.key.cmp(&b.key));
    n
}

/// The points of a frozen route in layout coordinates, leg by leg (one leg for routes
/// in one line-up); `None` if an enclosure it is relative to no longer exists.
fn thaw(prj: &Project, pos: &[V3], f: &FrozenRoute) -> Option<Vec<Vec<V3>>> {
    let at = |id: u64| prj.layout.enclosures.iter().position(|e| e.id == id).map(|k| pos[k]);
    let shift = |id: u64, pts: &[V3]| at(id).map(|o| pts.iter().map(|q| add(*q, o)).collect::<Vec<V3>>());
    if f.legs.is_empty() {
        return Some(vec![shift(f.enclosure, &f.points)?]);
    }
    f.legs.iter().map(|l| shift(l.enclosure, &l.points)).collect()
}

/// Releases frozen routes (all without keys). Returns how many.
pub fn release(prj: &mut Project, keys: &[String]) -> usize {
    let before = prj.layout.frozen.len();
    prj.layout.frozen.retain(|f| !keys.is_empty() && !keys.iter().any(|k| *k == f.key));
    before - prj.layout.frozen.len()
}

/// Behaviour of [`RoutingPath`] that needs more than the model.
pub trait RoutingPathExt {
    fn length(&self) -> f32;
}

impl RoutingPathExt for RoutingPath {
    fn length(&self) -> f32 {
        grid::length(&self.points)
    }
}
