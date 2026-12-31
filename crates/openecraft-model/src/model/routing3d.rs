//! Data of `crate::routing3d` that the project file holds (see `docs/architecture.md`).

use serde::{Deserialize, Serialize};
use openecraft_parts::vec3::V3;
use openecraft_i18n::tr;
use openecraft_i18n::{tr_fmt, tr_const};

/// Ends at which the shield of a cable is connected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShieldEnds {
    #[default]
    Both,
    First,
    Second,
    None,
}

/// A routing reservation: a box of an enclosure (enclosure coordinates).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reservation {
    pub id: u64,
    pub name: String,
    pub min: V3,
    pub max: V3,
    pub mode: ReserveMode,
}

/// What a reservation keeps the space for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReserveMode {
    /// Nothing is routed through it (room for later devices, the swing of the door).
    #[default]
    Keepout,
    /// Only this class is routed through it.
    For(Class),
}

/// Segregation class of what is routed: classes that must keep apart avoid each
/// other's neighbourhood ([`RoutingRules::segregation`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Class {
    /// Mains and motor circuits (phase, neutral, PE, more than 50 V AC / 120 V DC).
    Power,
    /// Control circuits (24 V DC …).
    #[default]
    Control,
    /// Signals, analogue values, bus and network cables, shielded cables.
    Signal,
    /// Hoses and pipes.
    Fluid,
}

/// Rules of the 3D routing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutingRules {
    /// Edge length of the routing grid, mm.
    pub grid: f32,
    /// Distance of the lines the control points of all routes snap to, mm; 0: none.
    pub point_grid: f32,
    /// Distance routes keep from devices, rails and busbars, mm.
    pub clearance: f32,
    /// A way through free air costs this many times the way in a duct or path.
    pub free_factor: f32,
    /// Distance between classes that keep apart (power – signal, power – fluid), mm.
    pub segregation: f32,
    /// A way closer than the segregation distance costs this many times more.
    pub segregation_factor: f32,
    /// Wires are routed in 3D as well (otherwise through the cable ducts on the plate).
    pub wires_3d: bool,
    /// Opt in to retaining impossible ahead searches when channel fill changes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reuse_failed_searches: bool,
    /// The cable ducts are filled from their floor up; otherwise the wires lie in them as
    /// high as they come through the walls.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fill_from_floor: bool,
    /// Wires to the door run straight out of their connection points there and in a loop
    /// round the hinge as long as the way round it; otherwise the loop is taken as 150 mm.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hinge_loop: bool,
    /// Wires between two connection points of one device are laid through the cable ducts like all
    /// others; otherwise they run from point to point at the device.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub jumpers_in_ducts: bool,
    /// Smallest bend radius as a multiple of the outer diameter: wires, cables, tubes.
    pub bend_wire: f32,
    pub bend_cable: f32,
    pub bend_tube: f32,
    /// Cut lengths are rounded up to these steps (mm): wires, cables, tubes.
    pub cut_wire: f32,
    pub cut_cable: f32,
    pub cut_tube: f32,
    /// Length added to each cable end in the enclosure (stripping, connection), mm.
    pub cable_reserve: f32,
    /// Length of a shield pigtail where there is no shield clamp, mm.
    pub pigtail: f32,
    /// How cables, wires and tubes are laid in rooms unless set for one of them
    /// ([`super::panel::Layout::laying`]).
    #[serde(skip_serializing_if = "Laying::is_surface")]
    pub laying: Laying,
    /// Depth of the slots cut into the walls for flush-mounted lines: the line lies this
    /// deep behind the surface of the wall (its middle half its thickness less), mm.
    pub slot_depth: f32,
    /// Depth of the lines laid in the floor below its surface (in the screed or on the
    /// raw floor below it), mm.
    pub floor_depth: f32,
    /// The installation zones flush-mounted lines run in (by default those of DIN
    /// 18015-3).
    pub zones: Vec<InstallationZone>,
}

/// How a cable, wire or tube is laid in a room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Laying {
    /// On the walls, the ceiling and the floor, in cable ducts and along pipe runs.
    #[default]
    Surface,
    /// Flush-mounted in slots in the walls, along the installation zones.
    Wall,
    /// Flush-mounted in the floor, down and up the walls in the vertical zones.
    Floor,
}

impl Laying {
    pub fn is_surface(&self) -> bool {
        *self == Laying::Surface
    }
}

/// Where an installation zone lies in a room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ZoneKind {
    /// Along the walls, from `from` to `to` above the floor.
    #[default]
    AboveFloor,
    /// Along the walls, from `from` to `to` below the ceiling.
    BelowCeiling,
    /// Up the walls, from `from` to `to` beside the corners of the room.
    BesideCorners,
    /// Up the walls, from `from` to `to` beside the doors.
    BesideDoors,
    /// Up the walls, from `from` to `to` beside the windows.
    BesideWindows,
    /// In the floor along the walls, from `from` to `to` away from them.
    Floor,
    /// In the ceiling along the walls, from `from` to `to` away from them (shown, not
    /// routed through).
    Ceiling,
}

/// An installation zone: a band of the walls, the floor or the ceiling of a room in
/// which flush-mounted lines run (DIN 18015-3).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InstallationZone {
    /// Short name, e.g. "ZW-u".
    pub name: String,
    pub kind: ZoneKind,
    /// The band from `from` to `to` (see [`ZoneKind`]), mm.
    pub from: f32,
    pub to: f32,
    /// Lines run in it (the middle zone of kitchens only where it is switched on).
    pub on: bool,
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

/// A routing path drawn in an enclosure: a channel through free space (cable tray,
/// cable clamp rail, tube guide) that routes prefer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutingPath {
    pub id: u64,
    pub name: String,
    pub kind: PathKind,
    /// Corner points in enclosure coordinates (x right, y down from the top left
    /// front corner, z from the rear wall).
    pub points: Vec<V3>,
    /// Width of the path: diameter of the space its contents may take, mm.
    pub width: f32,
    /// Classes allowed on the path; empty: all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<Class>,
    /// Share of the capacity kept free for later additions, percent.
    pub reserve: f32,
    /// The face of a room the path runs along (pipe runs, see
    /// `crate::panel::add_pipe_run`); `None` for paths through an enclosure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face: Option<super::panel::Face>,
    /// Nothing is routed along it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// The routing takes a longer way along it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub preferred: bool,
    /// Length counted for what runs along it, mm; 0: as drawn.
    #[serde(skip_serializing_if = "is_zero")]
    pub length: f32,
}

/// A place where wires, cables and tubes cross from a door leaf to the cabinet, over the
/// hinge of the leaf (roadmap 2.27).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DoorCrossing {
    pub id: u64,
    pub name: String,
    /// Index of its leaf from the left (`crate::panel::doors::leaves`); the leaf may be gone.
    pub leaf: usize,
    /// Its middle at the hinge, down from the top edge of the door, mm.
    pub y: f32,
    /// Width along the hinge, mm.
    pub width: f32,
    /// Length of the loop round the hinge, mm; 0: as without a crossing (worked out or
    /// 150 mm, [`RoutingRules::hinge_loop`]).
    #[serde(skip_serializing_if = "is_zero")]
    pub length: f32,
    pub kind: PathKind,
    /// Classes it admits; empty: all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub classes: Vec<Class>,
}

/// What a routing path or a door crossing is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PathKind {
    #[default]
    Any,
    Wires,
    Cables,
    Tubes,
}

/// A route frozen for production: the recalculation keeps it while it is still
/// possible and its ends have not moved.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrozenRoute {
    /// Key of the route (`crate::routing3d::RoutedItem::key`), bound to its devices or cable by id in memory.
    pub key: super::device_ref::RouteText,
    pub kind: RouteKind,
    /// Id of the enclosure the points are relative to.
    pub enclosure: u64,
    /// Corner points relative to that enclosure.
    pub points: Vec<V3>,
    /// Length when it was frozen, mm.
    pub length: f32,
    /// A route through a room into its cabinets: its legs, each relative to its own
    /// enclosure (`points` is then empty).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub legs: Vec<FrozenLeg>,
}

/// A leg of a frozen route (see [`FrozenRoute::legs`]).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrozenLeg {
    /// Id of the enclosure (cabinet or room) the points are relative to.
    pub enclosure: u64,
    pub points: Vec<V3>,
}

/// How a wire, cable or tube is laid by hand, as the routing reads it: put together from the
/// routing rule that lays it ([`RouteRule::lays`]) and its [`RouteSetting`]
/// ([`super::panel::Layout::control`]); one without it is laid by the automatic
/// routing. Either it is led through control points (added on its route or placed one
/// after the other in the panel layout), in order from its start to its end, or it
/// follows another route side by side. It keeps its bend radius and clear of everything.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RouteControl {
    /// Key of the route (`crate::routing3d::RoutedItem::key`), bound to its devices or cable by id in memory.
    pub key: super::device_ref::RouteText,
    pub points: Vec<ControlPoint>,
    /// The stretch from the last control point to the end runs straight, at any angle.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub slant_end: bool,
    /// The automatic routing lays that stretch ([`ControlPoint::auto`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub auto_end: bool,
    /// Key of the route this one runs beside: all its way, or from and to where its own
    /// `points` say ([`ControlPoint::joint`]); those before and after lead it there. Without
    /// such a point its own ones lead it only where that route is gone and had no control
    /// points it could take over.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow: Option<super::device_ref::RouteText>,
    /// The routes it runs beside further on, after `follow`, in order: each between the next pair of joints of
    /// `points` ([`joint_stretches`]); the automatic routing lays the way between two of these stretches.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub then: Vec<super::device_ref::RouteText>,
    /// Its layer in the cable ducts: it lies under the routes of higher layers and over those
    /// of lower ones. 0: that of all routes nothing is set for.
    #[serde(skip_serializing_if = "super::is_zero")]
    pub layer: i32,
    /// Cables: where the sheath ends at the first and at the second end. From there on the
    /// cores run one by one, each a route of its own; without it they part at the device.
    #[serde(skip_serializing_if = "unstripped")]
    pub strip: [Option<ControlPoint>; 2],
    /// How far (mm) it runs over the middle of the cable ducts on the door, away from that: worked out
    /// for one that runs beside another route there, not kept in the project.
    #[serde(skip)]
    pub lift: f32,
    /// The lanes it runs on there, worked out like [`Self::lift`].
    #[serde(skip)]
    pub lanes: Vec<DoorLane>,
}

fn unstripped(strip: &[Option<ControlPoint>; 2]) -> bool {
    *strip == [None; 2]
}

/// What is set for one route beside the routing rules: nothing of it leads the route.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RouteSetting {
    pub key: super::device_ref::RouteText,
    /// [`RouteControl::layer`].
    #[serde(skip_serializing_if = "super::is_zero")]
    pub layer: i32,
    /// [`RouteControl::strip`].
    #[serde(skip_serializing_if = "unstripped")]
    pub strip: [Option<ControlPoint>; 2],
    /// The points of files before format 2026.12.24, steps of a rule since ([`points_to_rules`]).
    #[serde(skip_serializing)]
    pub(crate) points: Vec<ControlPoint>,
    #[serde(skip_serializing)]
    pub(crate) slant_end: bool,
    #[serde(skip_serializing)]
    pub(crate) follow: Option<super::device_ref::RouteText>,
}

impl RouteSetting {
    fn is_idle(&self) -> bool {
        self.layer == 0 && unstripped(&self.strip) && !self.holds_points()
    }

    /// The keys of routes it holds.
    pub(crate) fn keys_mut(&mut self) -> impl Iterator<Item = &mut super::device_ref::RouteText> {
        std::iter::once(&mut self.key).chain(&mut self.follow)
    }

    /// It is of an older file and says how the route is laid.
    pub fn holds_points(&self) -> bool {
        !self.points.is_empty() || self.follow.is_some()
    }
}

/// The points and routes to run beside of older files become rules at the head of the list, in the order of their
/// keys (`id`: the ID of the rule for a route). The rules a wire has of its own come before the one that lays it, as they
/// did; not where points on a door alone lead it, as the general rules hold for it too and keep their order with its own.
pub fn points_to_rules(settings: &mut Vec<RouteSetting>, rules: &mut Vec<RouteRule>, id: &mut dyn FnMut(&super::device_ref::RouteText) -> u64) {
    let mut old: Vec<RouteSetting> = settings.iter().filter(|s| s.holds_points()).cloned().collect();
    old.sort_by(|a, b| a.key.as_str().cmp(b.key.as_str()));
    let mut head = Vec::new();
    for s in old {
        let mut rule = RouteRule { id: id(&s.key), applies_to: RuleTarget::Route(s.key.clone()), ..Default::default() };
        rule.lay(s.points, s.slant_end, s.follow, Vec::new());
        if rule.stands_alone() {
            let (own, others) = std::mem::take(rules).into_iter().partition(|r| r.wire().is_some_and(|k| same_wire(k.as_str(), s.key.as_str())));
            head.extend::<Vec<RouteRule>>(own);
            *rules = others;
        }
        head.push(rule);
    }
    rules.splice(0..0, head);
    for s in settings.iter_mut() {
        (s.points, s.slant_end, s.follow) = (Vec::new(), false, None);
    }
    settings.retain(|s| !s.is_idle());
}

impl super::panel::Layout {
    /// The rule that lays the route `key` by hand.
    pub fn laying_rule(&self, key: &str) -> Option<&RouteRule> {
        self.route_rules.iter().find(|r| r.lays() && r.route().is_some_and(|k| *k == *key))
    }

    /// How the route `key` is laid by hand and what else is set for it; `None`: nothing.
    pub fn control(&self, key: &str) -> Option<RouteControl> {
        self.put_together(self.laying_rule(key), self.controls.iter().find(|c| c.key == *key))
    }

    /// [`Layout::control`](super::panel::Layout::control) of every route that has something set, in the order of their keys.
    pub fn laid(&self) -> Vec<RouteControl> {
        let settings: std::collections::BTreeMap<&str, &RouteSetting> = self.controls.iter().map(|c| (c.key.as_str(), c)).collect();
        let mut rules: std::collections::BTreeMap<&str, &RouteRule> = Default::default();
        for r in self.route_rules.iter().filter(|r| r.lays()) {
            if let Some(k) = r.route() {
                rules.entry(k.as_str()).or_insert(r);
            }
        }
        let keys: std::collections::BTreeSet<&str> = settings.keys().chain(rules.keys()).copied().collect();
        keys.into_iter().filter_map(|k| self.put_together(rules.get(k).copied(), settings.get(k).copied())).collect()
    }

    fn put_together(&self, rule: Option<&RouteRule>, setting: Option<&RouteSetting>) -> Option<RouteControl> {
        let key = rule.and_then(|r| r.route()).or(setting.map(|s| &s.key))?.clone();
        let (points, slant_end, follow) = rule.map(RouteRule::laid).unwrap_or_default();
        let auto_end = rule.is_some_and(|r| r.auto_end);
        let then = rule.map_or(Vec::new(), |r| r.leaders().skip(1).cloned().collect());
        let (layer, strip) = setting.map_or((0, [None; 2]), |s| (s.layer, s.strip));
        Some(RouteControl { key, points, slant_end, auto_end, follow, then, layer, strip, lift: 0.0, lanes: Vec::new() })
    }

    /// A fingerprint of what stands in the enclosures.
    pub fn standing(&self) -> u32 {
        fingerprint(&self.enclosures).max(1)
    }

    /// Whether a route is laid by hand at all.
    pub fn lays_by_hand(&self) -> bool {
        self.route_rules.iter().any(RouteRule::lays)
    }

    /// Whether a route is laid beside another one.
    pub fn follows(&self) -> bool {
        self.route_rules.iter().flat_map(|r| &r.steps).any(|s| matches!(s, RouteStep::Beside { .. }))
    }

    /// Sets how a route is laid by hand and what else is set for it. A route laid by hand for the first time gets a rule
    /// of the ID `id`: at the head of the list, but below the rules of cable ducts the same wire has, which lead it before
    /// its points do.
    pub fn set_control(&mut self, c: RouteControl, id: u64) {
        let setting = RouteSetting { key: c.key.clone(), layer: c.layer, strip: c.strip, ..Default::default() };
        let at = self.controls.iter().position(|s| s.key == c.key);
        match (at, setting.is_idle()) {
            (Some(n), true) => drop(self.controls.remove(n)),
            (Some(n), false) => self.controls[n] = setting,
            (None, true) => {}
            (None, false) => {
                let n = self.controls.partition_point(|s| s.key.as_str() < setting.key.as_str());
                self.controls.insert(n, setting);
            }
        }
        let at = self.route_rules.iter().position(|r| r.lays() && r.route().is_some_and(|k| *k == c.key));
        let leads = c.leads();
        let mut rule = match at {
            Some(n) => self.route_rules[n].clone(),
            None if leads => RouteRule { id, applies_to: RuleTarget::Route(c.key.clone()), ..Default::default() },
            None => return,
        };
        let stood_alone = rule.stands_alone();
        rule.lay(c.points, c.slant_end, c.follow, c.then);
        rule.auto_end = c.auto_end;
        let laying = rule.laying();
        rule.way = rule.way.filter(|w| w.laid_by == laying);
        if at.is_some() && !leads && rule.steps.is_empty() {
            self.route_rules.remove(at.unwrap_or(0));
            return;
        }
        let below = |rules: &[RouteRule]| rules.iter().rposition(|r| r.wire().is_some_and(|k| same_wire(k.as_str(), c.key.as_str()))).map_or(0, |n| n + 1);
        match at {
            // With points on a door alone its place did not count.
            Some(n) if rule.stands_alone() && !stood_alone && below(&self.route_rules) > n => {
                let to = below(&self.route_rules) - 1;
                self.route_rules.remove(n);
                self.route_rules.insert(to, rule);
            }
            Some(n) => self.route_rules[n] = rule,
            None => self.route_rules.insert(below(&self.route_rules), rule),
        }
    }

    /// The ID of the rule that lays each route by hand.
    pub fn route_ids(&self) -> std::collections::BTreeMap<String, u64> {
        self.route_rules.iter().rev().filter(|r| r.lays()).filter_map(|r| Some((r.route()?.to_string(), r.id))).collect()
    }

    /// Gives the rules that lay the routes of `ids` by hand these IDs: those of a project of its own (a snapshot of a
    /// revision), converted with other ones.
    pub fn take_route_ids(&mut self, ids: &std::collections::BTreeMap<String, u64>) {
        for r in self.route_rules.iter_mut().filter(|r| r.lays()) {
            if let Some(id) = r.route().and_then(|k| ids.get(k.as_str())) {
                r.id = *id;
            }
        }
    }

    /// The points of an older file become rules ([`points_to_rules`]).
    pub fn upgrade_points(&mut self, id: &mut dyn FnMut(&super::device_ref::RouteText) -> u64) {
        if self.controls.iter().any(RouteSetting::holds_points) {
            points_to_rules(&mut self.controls, &mut self.route_rules, id);
        }
    }
}

impl super::Project {
    /// Changes how the route `key` is laid by hand and what else is set for it.
    pub fn edit_control<T>(&mut self, key: &str, change: impl FnOnce(&mut RouteControl) -> T) -> T {
        let mut c = self.layout.control(key).unwrap_or_else(|| RouteControl { key: key.into(), ..Default::default() });
        let out = change(&mut c);
        let id = if c.leads() && self.layout.laying_rule(key).is_none() { self.new_id() } else { 0 };
        self.layout.set_control(c, id);
        out
    }

    /// The points laid by hand of files before format 2026.12.24 become routing rules, those of the revisions with the
    /// IDs of the rules for the same routes here, so that a comparison finds only what changed.
    pub fn upgrade_route_points(&mut self) {
        let mut layout = std::mem::take(&mut self.layout);
        layout.upgrade_points(&mut |_| self.new_id());
        // The merge driver leaves the rule of a route no side had converted without one.
        layout.route_rules.iter_mut().filter(|r| r.id == 0).for_each(|r| r.id = self.new_id());
        self.layout = layout;
        let ids = self.layout.route_ids();
        let mut revisions = std::mem::take(&mut self.revisions);
        for r in revisions.iter_mut().filter(|r| r.project.0.layout.controls.iter().any(RouteSetting::holds_points)) {
            std::sync::Arc::make_mut(&mut r.project.0).layout.upgrade_points(&mut |k| ids.get(k.as_str()).copied().unwrap_or_else(|| self.new_id()));
        }
        self.revisions = revisions;
    }
}

/// Two keys name the same wire, whichever end comes first.
pub fn same_wire(a: &str, b: &str) -> bool {
    a == b || a.split_once('|').zip(b.split_once('|')).is_some_and(|(x, y)| x == (y.1, y.0))
}

/// A rule of the ordered list of routing rules (`Layout::route_rules`, roadmap 2.27): the
/// cable ducts and routing paths what it applies to takes, in order, or avoids, or how one
/// route is laid by hand. The order of the list is the priority. A step that cannot be followed is skipped and reported
/// (`crate::panel::route_rules`); it stays here until it is removed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RouteRule {
    pub id: u64,
    pub applies_to: RuleTarget,
    pub steps: Vec<RouteStep>,
    /// The stretch from its last point to the end runs straight, at any angle.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub slant_end: bool,
    /// The automatic routing lays that stretch ([`ControlPoint::auto`]).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub auto_end: bool,
    /// How the route it lays by hand ran when another one was changed: it stays there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub way: Option<HandWay>,
}

/// The way of a route laid by hand, kept so that a change of another one does not move it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HandWay {
    /// [`RouteRule::laying`] of the rule it was laid by: it is laid anew once that says something else.
    pub laid_by: u32,
    pub diameter: f32,
    pub bend_radius: f32,
    /// Its legs, one per line-up or room.
    pub legs: Vec<HandLeg>,
    /// How they lay when it was laid, where something drove it away since: it goes back there once it can.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub home: Vec<HandLeg>,
    /// [`Layout::standing`](super::panel::Layout::standing) then, where it has something to tell (else 0): it is tried
    /// anew once something else stands there.
    #[serde(skip_serializing_if = "nothing_told")]
    pub standing: u32,
    /// Its lanes beside the routes it follows on a door.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<DoorLane>,
}

fn nothing_told(standing: &u32) -> bool {
    *standing == 0
}

fn fingerprint(of: &impl Serialize) -> u32 {
    let said = serde_json::to_vec(of).unwrap_or_default();
    said.iter().fold(0x811c_9dc5, |h, b| (h ^ u32::from(*b)).wrapping_mul(0x0100_0193))
}

/// The lane of a route beside one that it follows on a door.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DoorLane {
    /// Which of its stretches beside other routes runs there, from 0.
    pub stretch: usize,
    /// How far (mm) from the middle of that route, seen along it: below 0 on its other side.
    pub by: f32,
    /// How far over the middle of the cable ducts.
    pub lift: f32,
}

/// A leg of a [`HandWay`], relative to the first enclosure of its line-up.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HandLeg {
    pub points: Vec<V3>,
    /// Where the control points led it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stops: Vec<V3>,
    /// How the routes ran that it follows.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub leaders: Vec<Vec<V3>>,
    /// Its length outside the cable ducts and routing paths, mm.
    pub free: f32,
    /// It runs beside the route it follows.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub beside: bool,
    /// The least radius it is bent with where it has no room for its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tighter: Option<f32>,
    /// What is told about its stretches and control points, by their numbers.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub automatic: Vec<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missed: Vec<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tight: Vec<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub detours: Vec<usize>,
}

impl HandLeg {
    /// How much there is to tell about it: the points it misses, then where it has no room or goes a long way round.
    pub fn told(&self) -> (usize, usize) {
        (self.missed.len(), self.tight.len() + self.detours.len() + usize::from(self.tighter.is_some()))
    }
}

/// What a routing rule applies to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RuleTarget {
    /// One route by its key (`crate::routing3d::RoutedItem::key`): a wire by its two ends
    /// (`-K1:2|-X1:1`; its cable ducts hold either way round), a cable, a core of a stripped one or a tube.
    #[serde(alias = "Wire")]
    Route(super::device_ref::RouteText),
    /// Every wire of the potential (as the wiring shows it), and a cable all of whose cores carry it.
    Potential(String),
    /// Every wire and cable of the class.
    Class(Class),
    /// Every cable.
    Cables,
    /// Every wire that is no core of a cable.
    Wires,
}

impl Default for RuleTarget {
    fn default() -> Self {
        RuleTarget::Route(Default::default())
    }
}

impl RouteRule {
    /// The key of the one route it applies to, bound to its devices or cable by id in memory; `None` for a general rule.
    pub fn route(&self) -> Option<&super::device_ref::RouteText> {
        match &self.applies_to {
            RuleTarget::Route(key) => Some(key),
            _ => None,
        }
    }

    /// The key of the one wire whose cable ducts it names; `None` for a general rule and for one that lays a route by hand.
    pub fn wire(&self) -> Option<&super::device_ref::RouteText> {
        self.route().filter(|_| !self.lays())
    }

    /// The keys of routes it holds: that of the route it applies to and of those it leads it beside.
    pub fn keys(&self) -> impl Iterator<Item = &super::device_ref::RouteText> {
        self.route().into_iter().chain(self.steps.iter().filter_map(|s| match s {
            RouteStep::Beside { beside } => Some(&beside.route),
            _ => None,
        }))
    }

    pub fn keys_mut(&mut self) -> impl Iterator<Item = &mut super::device_ref::RouteText> {
        let own = match &mut self.applies_to {
            RuleTarget::Route(key) => Some(key),
            _ => None,
        };
        own.into_iter().chain(self.steps.iter_mut().filter_map(|s| match s {
            RouteStep::Beside { beside } => Some(&mut beside.route),
            _ => None,
        }))
    }

    /// The steps through and round cable ducts and routing paths, each with its place among the steps.
    pub fn objects(&self) -> impl DoubleEndedIterator<Item = (usize, Take, u64)> + '_ {
        self.steps.iter().enumerate().filter_map(|(n, s)| match s {
            RouteStep::Object { take, object } => Some((n, *take, *object)),
            _ => None,
        })
    }

    /// It lays a route by hand: through points or beside another one.
    pub fn lays(&self) -> bool {
        self.steps.iter().any(|s| matches!(s, RouteStep::Point { .. } | RouteStep::Beside { .. }))
    }

    /// A fingerprint of how it lays its route by hand, without the names of the routes: those change with their devices.
    pub fn laying(&self) -> u32 {
        let (points, ..) = self.laid();
        fingerprint(&(points, self.slant_end, self.auto_end, self.leaders().count()))
    }

    /// It says the whole way of its route: it has a point that is not on a door, or leads it beside another one.
    pub fn stands_alone(&self) -> bool {
        self.steps.iter().any(|s| match s {
            RouteStep::Point { point } => !point.on_door(),
            RouteStep::Beside { .. } => true,
            RouteStep::Object { .. } | RouteStep::Segment { .. } => false,
        })
    }

    /// The routes it runs beside, in order.
    pub fn leaders(&self) -> impl Iterator<Item = &super::device_ref::RouteText> {
        self.steps.iter().filter_map(|s| match s {
            RouteStep::Beside { beside } => Some(&beside.route),
            _ => None,
        })
    }

    /// Its points, numbered as they are shown (where it goes over to another route and leaves it count), whether the
    /// stretch to the end is slanted, and the first route it runs beside (the others: [`RouteRule::leaders`]).
    pub fn laid(&self) -> (Vec<ControlPoint>, bool, Option<super::device_ref::RouteText>) {
        let (mut points, mut follow) = (Vec::new(), None);
        for s in &self.steps {
            match s {
                RouteStep::Object { .. } | RouteStep::Segment { .. } => {}
                RouteStep::Point { point } => points.push(*point),
                RouteStep::Beside { beside } => {
                    points.extend(beside.from.map(|p| ControlPoint { joint: Some(Joint::From), ..p }));
                    points.extend(beside.to.map(|p| ControlPoint { joint: Some(Joint::To), ..p }));
                    follow.get_or_insert_with(|| beside.route.clone());
                }
            }
        }
        (points, self.slant_end, follow)
    }

    /// Lays its route through `points`, beside `follow` and further on beside the routes `then` from now on (the
    /// reverse of [`RouteRule::laid`]): each between its pair of joints ([`joint_stretches`]).
    pub fn lay(&mut self, points: Vec<ControlPoint>, slant_end: bool, follow: Option<super::device_ref::RouteText>, then: Vec<super::device_ref::RouteText>) {
        self.steps.retain(|s| matches!(s, RouteStep::Object { .. } | RouteStep::Segment { .. }));
        self.slant_end = slant_end;
        let leaders: Vec<super::device_ref::RouteText> = follow.into_iter().chain(then).collect();
        if leaders.is_empty() {
            self.steps.extend(points.into_iter().map(|p| RouteStep::Point { point: ControlPoint { joint: None, ..p } }));
            return;
        }
        let stretch = joint_stretches(&points);
        let joint = |k: usize, joint: Joint| points.iter().zip(&stretch).find(|(p, s)| p.joint == Some(joint) && **s == Some(k)).map(|(p, _)| ControlPoint { joint: None, ..*p });
        let mut placed = vec![false; leaders.len()];
        // Between where it goes over to a route and leaves it its own points do not lead it.
        let mut beside = false;
        for (p, k) in points.iter().zip(&stretch) {
            match (p.joint, *k) {
                (Some(j), Some(k)) if k < leaders.len() => {
                    if !placed[k] {
                        self.steps.push(RouteStep::Beside { beside: Beside { route: leaders[k].clone(), from: joint(k, Joint::From), to: joint(k, Joint::To) } });
                        placed[k] = true;
                    }
                    beside = j == Joint::From && joint(k, Joint::To).is_some();
                }
                (Some(_), _) => {}
                _ if beside => {}
                _ => self.steps.push(RouteStep::Point { point: *p }),
            }
        }
        // Without a place to go over at, its points lead it only where the other route is gone.
        for (route, _) in leaders.into_iter().zip(placed).filter(|(_, placed)| !placed) {
            self.steps.push(RouteStep::Beside { beside: Beside { route, from: None, to: None } });
        }
    }
}

/// The stretch beside another route each of `points` is a joint of (`None`: no joint): the first stretch is 0, and a
/// further one begins at the next joint that is a second one of its kind, or a place to go over at after one to leave
/// at.
pub fn joint_stretches(points: &[ControlPoint]) -> Vec<Option<usize>> {
    let (mut k, mut from, mut to) = (0, false, false);
    points
        .iter()
        .map(|p| {
            let j = p.joint?;
            if (j == Joint::From && (from || to)) || (j == Joint::To && to) {
                (k, from, to) = (k + 1, false, false);
            }
            if j == Joint::From {
                from = true;
            } else {
                to = true;
            }
            Some(k)
        })
        .collect()
}

/// A step of a routing rule.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RouteStep {
    /// Through a point laid by hand.
    Point { point: ControlPoint },
    /// Beside another route.
    Beside { beside: Beside },
    /// Through or round a cable duct or routing path.
    Object {
        #[serde(default)]
        take: Take,
        /// Id of the cable duct or routing path; it may outlive it.
        object: u64,
    },
    /// Through or round a segment of a harness (`crate::model::harness::Segment`), for the wires that run in the harness.
    Segment {
        #[serde(default)]
        take: Take,
        /// Id of the segment; it may outlive it.
        segment: u64,
    },
}

/// A stretch of a route laid beside another one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Beside {
    pub route: super::device_ref::RouteText,
    /// Where it goes over to that route: where that one comes nearest to this point; none: from its start.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<ControlPoint>,
    /// Where it leaves it; none: up to its end.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<ControlPoint>,
}

/// What a step does with its duct or path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Take {
    #[default]
    Through,
    Avoid,
}

/// A control point of a route (see [`RouteControl`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ControlPoint {
    /// Id of the enclosure (cabinet or room) the point is relative to.
    pub enclosure: u64,
    /// Free in space: enclosure coordinates. On a surface (`on`): where it lies on it and
    /// how far it is lifted off it (0: the route lies on the surface, over a device in
    /// front of it).
    pub at: V3,
    /// The surface it lies on; none: free in space.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<Surface>,
    /// The stretch that leads to it runs straight, at any angle, not in right angles.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub slant: bool,
    /// The automatic routing lays the stretch that leads to it, through the cable ducts where
    /// it takes them.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    /// The route goes over to the one it follows, or leaves it, where that one comes nearest
    /// to this point ([`RouteControl::follow`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub joint: Option<Joint>,
}

/// An end of the stretch a route follows another one on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Joint {
    /// It follows it from here on.
    From,
    /// It follows it up to here.
    To,
}

impl Joint {
    fn turned(self) -> Joint {
        match self {
            Joint::From => Joint::To,
            Joint::To => Joint::From,
        }
    }
}

impl ControlPoint {
    /// It lies on the door and turns with it.
    pub fn on_door(&self) -> bool {
        self.on == Some(Surface::Face(super::panel::Face::Door))
    }
}

/// What a control point lies on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Surface {
    /// A face of the enclosure: face x and y.
    Face(super::panel::Face),
    /// Side wall 0 or 1 of a cable duct (by item id), through whose slots the route passes
    /// there: along the duct from its start and the height above its base.
    Duct(u64, u8),
}

/// What is routed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RouteKind {
    #[default]
    Wire,
    Cable,
    Tube,
}

impl Default for RoutingRules {
    fn default() -> Self {
        RoutingRules {
            grid: 25.0,
            point_grid: 2.0,
            clearance: 5.0,
            free_factor: 2.0,
            segregation: 100.0,
            segregation_factor: 4.0,
            wires_3d: false,
            reuse_failed_searches: false,
            fill_from_floor: false,
            hinge_loop: false,
            jumpers_in_ducts: false,
            bend_wire: 4.0,
            bend_cable: 4.0,
            bend_tube: 5.0,
            cut_wire: 10.0,
            cut_cable: 100.0,
            cut_tube: 50.0,
            cable_reserve: 300.0,
            pigtail: 50.0,
            laying: Laying::Surface,
            slot_depth: 30.0,
            floor_depth: 60.0,
            zones: german_zones(),
        }
    }
}

impl RoutingRules {
    pub fn is_default(&self) -> bool {
        *self == RoutingRules::default()
    }

    /// Smallest bend radius (mm) of a route of `kind` with the outer `diameter`.
    pub fn bend_radius(&self, kind: RouteKind, diameter: f32) -> f32 {
        self.bend(kind) * diameter
    }

    pub fn bend(&self, kind: RouteKind) -> f32 {
        match kind {
            RouteKind::Wire => self.bend_wire,
            RouteKind::Cable => self.bend_cable,
            RouteKind::Tube => self.bend_tube,
        }
    }

    pub fn cut(&self, kind: RouteKind) -> f32 {
        match kind {
            RouteKind::Wire => self.cut_wire,
            RouteKind::Cable => self.cut_cable,
            RouteKind::Tube => self.cut_tube,
        }
    }
}

impl ShieldEnds {
    pub const ALL: [ShieldEnds; 4] = [ShieldEnds::Both, ShieldEnds::First, ShieldEnds::Second, ShieldEnds::None];

    pub fn is_both(&self) -> bool {
        *self == ShieldEnds::Both
    }

    pub fn title(self) -> &'static str {
        match self {
            ShieldEnds::Both => tr("Both ends"),
            ShieldEnds::First => tr("First end only"),
            ShieldEnds::Second => tr("Second end only"),
            ShieldEnds::None => tr("Not connected"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ShieldEnds::Both => "both",
            ShieldEnds::First => "first",
            ShieldEnds::Second => "second",
            ShieldEnds::None => "none",
        }
    }

    pub fn from_key(key: &str) -> Option<ShieldEnds> {
        ShieldEnds::ALL.into_iter().find(|k| k.key() == key.trim().to_ascii_lowercase())
    }

    /// The shield is connected at end 0 or 1.
    pub fn connects(self, end: usize) -> bool {
        matches!((self, end), (ShieldEnds::Both, _) | (ShieldEnds::First, 0) | (ShieldEnds::Second, 1))
    }
}

/// The installation zones of DIN 18015-3:2016 for the walls (horizontal 15 - 45 cm above
/// the floor and below the ceiling, the middle one 100 - 130 cm above the floor for
/// rooms with worktops, switched off; vertical 10 - 30 cm beside doors, windows and
/// corners) and the ceiling (20 - 50 cm from the walls), and a zone in the floor like
/// the one of the ceiling (the standard has none in the floor).
pub fn german_zones() -> Vec<InstallationZone> {
    let z = |name: &str, kind: ZoneKind, from: f32, to: f32, on: bool| InstallationZone { name: name.into(), kind, from, to, on };
    vec![
        z("ZW-o", ZoneKind::BelowCeiling, 150.0, 450.0, true),
        z("ZW-m", ZoneKind::AboveFloor, 1000.0, 1300.0, false),
        z("ZW-u", ZoneKind::AboveFloor, 150.0, 450.0, true),
        z("ZS-t", ZoneKind::BesideDoors, 100.0, 300.0, true),
        z("ZS-f", ZoneKind::BesideWindows, 100.0, 300.0, true),
        z("ZS-e", ZoneKind::BesideCorners, 100.0, 300.0, true),
        z("ZD-r", ZoneKind::Ceiling, 200.0, 500.0, true),
        z("ZF", ZoneKind::Floor, 200.0, 500.0, true),
    ]
}

impl ZoneKind {
    pub const ALL: [ZoneKind; 7] = [ZoneKind::AboveFloor, ZoneKind::BelowCeiling, ZoneKind::BesideCorners, ZoneKind::BesideDoors, ZoneKind::BesideWindows, ZoneKind::Floor, ZoneKind::Ceiling];

    pub fn key(&self) -> &'static str {
        match self {
            ZoneKind::AboveFloor => "above_floor",
            ZoneKind::BelowCeiling => "below_ceiling",
            ZoneKind::BesideCorners => "beside_corners",
            ZoneKind::BesideDoors => "beside_doors",
            ZoneKind::BesideWindows => "beside_windows",
            ZoneKind::Floor => "floor",
            ZoneKind::Ceiling => "ceiling",
        }
    }

    pub fn from_key(key: &str) -> Option<ZoneKind> {
        Self::ALL.into_iter().find(|k| k.key().eq_ignore_ascii_case(key.trim()))
    }

    /// Untranslated title (`tr` where shown).
    pub fn title(&self) -> &'static str {
        match self {
            ZoneKind::AboveFloor => tr_const!("Horizontal, above the floor"),
            ZoneKind::BelowCeiling => tr_const!("Horizontal, below the ceiling"),
            ZoneKind::BesideCorners => tr_const!("Vertical, beside the corners"),
            ZoneKind::BesideDoors => tr_const!("Vertical, beside the doors"),
            ZoneKind::BesideWindows => tr_const!("Vertical, beside the windows"),
            ZoneKind::Floor => tr_const!("In the floor, along the walls"),
            ZoneKind::Ceiling => tr_const!("In the ceiling, along the walls"),
        }
    }
}

impl ReserveMode {
    pub fn title(self) -> String {
        match self {
            ReserveMode::Keepout => tr("Keep free").to_string(),
            ReserveMode::For(c) => tr_fmt!("Only {}", c.title()),
        }
    }
}

impl RoutingPath {
    /// Usable cross-section in mm² (without the reserve).
    pub fn capacity(&self) -> f32 {
        std::f32::consts::PI / 4.0 * self.width * self.width * (1.0 - self.reserve.clamp(0.0, 100.0) / 100.0)
    }
}

impl PathKind {
    pub const ALL: [PathKind; 4] = [PathKind::Any, PathKind::Wires, PathKind::Cables, PathKind::Tubes];

    pub fn title(self) -> &'static str {
        match self {
            PathKind::Any => tr("Wires, cables and tubes"),
            PathKind::Wires => tr("Wires"),
            PathKind::Cables => tr("Cables"),
            PathKind::Tubes => tr("Tubes"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            PathKind::Any => "any",
            PathKind::Wires => "wires",
            PathKind::Cables => "cables",
            PathKind::Tubes => "tubes",
        }
    }

    pub fn from_key(key: &str) -> Option<PathKind> {
        PathKind::ALL.into_iter().find(|k| k.key() == key.trim().to_ascii_lowercase())
    }

    pub fn accepts(self, kind: RouteKind) -> bool {
        matches!((self, kind), (PathKind::Any, _) | (PathKind::Wires, RouteKind::Wire) | (PathKind::Cables, RouteKind::Cable) | (PathKind::Tubes, RouteKind::Tube))
    }
}

impl RouteKind {
    pub fn title(self) -> &'static str {
        match self {
            RouteKind::Wire => tr("Wire"),
            RouteKind::Cable => tr("Cable"),
            RouteKind::Tube => tr("Tube"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            RouteKind::Wire => "wire",
            RouteKind::Cable => "cable",
            RouteKind::Tube => "tube",
        }
    }
}

impl Class {
    pub const ALL: [Class; 4] = [Class::Power, Class::Control, Class::Signal, Class::Fluid];

    pub fn title(self) -> &'static str {
        match self {
            Class::Power => tr("Power"),
            Class::Control => tr("Control"),
            Class::Signal => tr("Signal"),
            Class::Fluid => tr("Fluid"),
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Class::Power => "power",
            Class::Control => "control",
            Class::Signal => "signal",
            Class::Fluid => "fluid",
        }
    }

    pub fn from_key(key: &str) -> Option<Class> {
        Class::ALL.into_iter().find(|c| c.key() == key.trim().to_ascii_lowercase())
    }

    pub fn bit(self) -> u8 {
        1 << self as u8
    }

    /// The two classes must be kept apart: power from signals and from fluids.
    pub fn keeps_apart(self, other: Class) -> bool {
        matches!((self, other), (Class::Power, Class::Signal) | (Class::Signal, Class::Power) | (Class::Power, Class::Fluid) | (Class::Fluid, Class::Power))
    }

    /// Bits of the classes this one keeps apart from.
    pub fn apart_bits(self) -> u8 {
        Class::ALL.into_iter().filter(|c| self.keeps_apart(*c)).fold(0, |m, c| m | c.bit())
    }
}

impl Laying {
    pub const ALL: [Laying; 3] = [Laying::Surface, Laying::Wall, Laying::Floor];

    pub fn key(&self) -> &'static str {
        match self {
            Laying::Surface => "surface",
            Laying::Wall => "wall",
            Laying::Floor => "floor",
        }
    }

    pub fn from_key(key: &str) -> Option<Laying> {
        Self::ALL.into_iter().find(|l| l.key().eq_ignore_ascii_case(key.trim()))
    }

    /// Untranslated title (`tr` where shown).
    pub fn title(&self) -> &'static str {
        match self {
            Laying::Surface => tr_const!("Surface-mounted"),
            Laying::Wall => tr_const!("Flush-mounted in the wall"),
            Laying::Floor => tr_const!("Flush-mounted in the floor"),
        }
    }
}

impl RouteControl {
    /// It leads the route: through control points of its own or beside another one.
    pub fn leads(&self) -> bool {
        !self.points.is_empty() || self.follow.is_some()
    }

    /// Nothing is set for the route.
    pub fn is_idle(&self) -> bool {
        !self.leads() && self.layer == 0 && unstripped(&self.strip)
    }

    /// It follows another route from or to a point of its own, not all its way.
    pub fn joined(&self) -> bool {
        self.follow.is_some() && self.points.iter().any(|p| p.joint.is_some())
    }

    /// The number of the control point where it goes over to the route it follows, or where
    /// it leaves it.
    pub fn joint(&self, joint: Joint) -> Option<usize> {
        self.points.iter().position(|p| p.joint == Some(joint))
    }

    /// The number of the control point where it goes over to the route of its stretch `k` beside another one
    /// ([`joint_stretches`]), or where it leaves it.
    pub fn joint_in(&self, k: usize, joint: Joint) -> Option<usize> {
        joint_stretches(&self.points).iter().zip(&self.points).position(|(s, p)| *s == Some(k) && p.joint == Some(joint))
    }

    /// The routes it runs beside, in order.
    pub fn leaders(&self) -> impl Iterator<Item = &super::device_ref::RouteText> {
        self.follow.iter().chain(&self.then)
    }

    /// Turned round: the last control point first, each stretch as it ran.
    pub fn turn(&mut self) {
        let mut runs: Vec<(bool, bool)> = self.points.iter().map(|p| (p.slant, p.auto)).collect();
        runs.push((self.slant_end, self.auto_end));
        runs.reverse();
        self.points.reverse();
        for (p, run) in self.points.iter_mut().zip(&runs) {
            (p.slant, p.auto) = *run;
            p.joint = p.joint.map(Joint::turned);
        }
        (self.slant_end, self.auto_end) = runs[runs.len() - 1];
        self.strip.swap(0, 1);
        // The routes it runs beside come the other way round too.
        if !self.then.is_empty() {
            let mut all: Vec<_> = self.follow.take().into_iter().chain(std::mem::take(&mut self.then)).collect();
            all.reverse();
            let mut all = all.into_iter();
            (self.follow, self.then) = (all.next(), all.collect());
        }
    }
}

#[cfg(test)]
mod tests;
