//! Routes laid by hand ([`RouteControl`]): through control points that lie on a surface
//! of the enclosure, or beside another route.
//!
//! From one control point to the next a route runs in right angles with two bends at
//! most, or straight at any angle ([`ControlPoint::slant`]); it is worked out from the
//! points and the solids themselves, not on the grid of the automatic routing
//! ([`super::grid`]). Where a stretch finds no way like that, the automatic routing lays
//! this stretch only and the routing says so. A route that follows another one
//! ([`RouteControl::follow`]) goes over to it, runs beside it on a lane of its own and
//! leaves it near its own end, or from and to where control points of its own say
//! ([`ControlPoint::joint`]); it is laid after it, so that it goes along when the other
//! one changes. Where the route followed is gone, the control points it had lead the
//! first of the routes that followed it, and the others follow that one.
//!
//! Control points that all lie free in space and ask for nothing else are led as before
//! ([`super::controls::route_through`]).

use super::grid::{self, Request, Space, Way, PASSED};
use super::over_door::DoorLine;
use super::{RoutedItem, RouteKind, Routing, RoutingRules};
use crate::geom::p;
use crate::issue::Issue;
use crate::model::routing3d::{joint_stretches, ControlPoint, DoorLane, HandLeg, HandWay, Joint, RouteControl, Surface};
use crate::model::{Layout, Project};
use crate::netlist::Connection;
use crate::panel::{OpenWire, RoutedWire};
use crate::panel::{self, Enclosure, EnclosureExt, Face, ItemKind, PanelItem};
use crate::parts::Exit;
use crate::parts::vec3::{add, cross, dist, dot, length, norm, scale, sub, V3};
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet};

/// Air (mm) between a route and the surface or the route it is laid along.
pub const LAID_GAP: f32 = 1.0;
/// What a right-angled bend costs, as so many mm of way.
const BEND_COST: f32 = 30.0;
/// What a stretch costs that runs through others in a cable duct, and each cell of the way
/// out of a connection point of another route it runs through.
const SHARED_COST: f32 = 60.0;

/// How far (mm) a route may run inside another one outside of the cable ducts, close to where that is allowed.
const INSIDE_MOST: f32 = 20.0;
const WAY_OUT_COST: f32 = 8.0;
/// What a bend costs that has no room for its radius: no more than this is gone round.
pub(super) const TIGHT_COST: f32 = 400.0;
/// A way that crosses itself at a control point.
const CROSS_COST: f32 = 60.0;
/// What it costs to run back over the way it came to a control point: that looks like a loop there.
const OVER_COST: f32 = 150.0;
/// How much (mm) of a route may run in a loop or steeply aslant before it is bent tighter for that.
const LOOPED: f32 = 50.0;
/// From which slope on a way looks aslant, and from which on at first sight.
const SLOPE: f32 = 0.1;
const STEEP: f32 = 0.25;
/// How far (mm) aside a gentle slope may lead outside of the cable ducts before the way looks askew.
const ASKEW: f32 = 15.0;
/// What a way of the automatic routing costs more that does not keep the rules here yet.
const UNFIT_COST: f32 = 1e6;
/// How much farther (mm) than needed a route may run straight out of its ends to get past
/// what is beside it.
const FARTHER_OUT: [f32; 5] = [0.0, 6.0, 14.0, 25.0, 40.0];
/// How many lanes out from the route followed a place is looked for, and how many places
/// to join it.
const RINGS: usize = 4;
const JOINS: usize = 8;
/// How many of these lanes are compared at most.
const LANES: usize = 6;
/// What it costs per mm to run outside of the cable ducts where there is a way in them.
const OUT_COST: f32 = 4.0;
/// What a slant between a connection point and the cable duct costs where bends in right angles have no room.
const ASLANT_COST: f32 = 300.0;
/// What it costs to go over to the other side of the route it follows, half of it to run over or under it instead.
const SIDE_COST: f32 = 400.0;
/// What each lane farther out costs, each mm it does not run beside the route followed
/// though it could, and leaving right angles to join it.
const FARTHER_COST: f32 = 40.0;
const APART_COST: f32 = 2.0;
/// The same where the place it goes over at or leaves at is set: there it runs beside it.
const SET_COST: f32 = 12.0;
const SLANT_COST: f32 = 40.0;
/// What each mm of a loop of the route followed costs that a route beside it leaves out.
const LOOP_COST: f32 = 1.5;
/// Places (mm) apart that are the same one for a way kept ([`remember`]).
const SAME: f32 = 0.1;
/// Pieces (mm) the lane beside a route followed is checked in.
const PIECE: f32 = 25.0;

// ---------------------------------------------------------------------- what is asked for

/// How a route is laid by hand, worked out from its [`RouteControl`] and those of the
/// routes it follows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hand {
    pub points: Vec<ControlPoint>,
    pub slant_end: bool,
    pub auto_end: bool,
    /// The route it runs beside: all its way without `points`, otherwise between those with a
    /// joint.
    pub leader: Option<String>,
    /// The points are those of a route that is gone ([`RouteControl::follow`]).
    pub inherited: bool,
    /// The routes it runs beside further on ([`RouteControl::then`]); `None` where one is gone, or would lead it
    /// round in a circle: the places of that stretch lead it as control points of its own.
    pub then: Vec<Option<String>>,
    /// The ID of the rule it is laid by, which it got with its first control point: the older ones stay where they are.
    pub since: u64,
    /// The lanes beside others on a door that it keeps when one of them is changed ([`remember`]).
    pub kept: Vec<DoorLane>,
    /// Those it has now, of its further stretches ([`further_on_door`]).
    pub lanes: Vec<DoorLane>,
}

/// The lane of the stretch `stretch` beside another route, `back`: against that one; how far beside it, on its other side, how
/// far over the ducts.
fn lane(stretch: usize, back: bool, (pitch, other, lift): (f32, bool, f32)) -> DoorLane {
    DoorLane { stretch, by: if other != back { -pitch } else { pitch }, lift }
}

impl Hand {
    /// The lane it keeps on the stretch `stretch`: how far beside the route followed and over the ducts ([`lane`]).
    fn lane(&self, stretch: usize, back: bool) -> Option<(f32, f32)> {
        self.kept.iter().find(|l| l.stretch == stretch).map(|l| (if back { -l.by } else { l.by }, l.lift))
    }

    /// The routes it runs beside, in order.
    pub fn leaders(&self) -> impl Iterator<Item = &String> {
        self.leader.iter().chain(self.then.iter().flatten())
    }

    /// Its points alone, where some of them are not those of `before` ([`further_on_door`]).
    pub(super) fn own_on_door(&self, before: &Hand) -> Option<RouteControl> {
        (self.points != before.points).then(|| RouteControl { points: self.points.clone(), slant_end: self.slant_end, auto_end: self.auto_end, lanes: self.lanes.clone(), ..Default::default() })
    }

    /// The stretch to point `n` (their number: the one to its end) is one the automatic routing lays, and
    /// no other route or pair of points set by hand leads it: before the first point, behind the last
    /// one, and between two stretches beside other routes.
    pub fn is_open(&self, n: usize) -> bool {
        let joint = |p: Option<&ControlPoint>| p.and_then(|p| p.joint);
        let before = self.points[..n].iter().rev().find_map(|p| p.joint);
        let next = self.points[n..].iter().find_map(|p| p.joint);
        let beside = before == Some(Joint::From) || next == Some(Joint::To) || (self.leader.is_some() && before.or(next).is_none());
        let set = n > 0 && n < self.points.len() && joint(self.points.get(n - 1)).is_none() && joint(self.points.get(n)).is_none();
        !beside && !set && self.points.get(n).map_or(self.auto_end, |p| p.auto)
    }

    /// The points alone are led by the automatic routing, as control points free in space
    /// always were.
    fn is_free(&self) -> bool {
        self.leader.is_none() && !self.inherited && !self.slant_end && !self.auto_end && self.points.iter().all(|p| p.on.is_none() && !p.slant && !p.auto)
    }
}

pub fn control(layout: &Layout, key: &str) -> Option<RouteControl> {
    layout.control(key)
}

/// The route `key` is led through the space by control points (those on a door lead it
/// along the door only): its own, or those of the routes it follows (one that follows a wire
/// laid along the cable ducts takes the same ducts, [`follow_ducts`]).
pub fn in_space(layout: &Layout, key: &str) -> bool {
    in_cabinet(layout, key, [false; 2])
}

/// [`in_space`] for a wire that starts or ends (`door`) at a device on the door.
pub(super) fn in_cabinet(layout: &Layout, key: &str, door: [bool; 2]) -> bool {
    if !layout.lays_by_hand() {
        return false;
    }
    let mut seen: Vec<String> = Vec::new();
    let mut at = control(layout, key);
    while let Some(c) = at.filter(|c| !seen.iter().any(|k| c.key == *k)) {
        if c.points.iter().any(|p| !p.on_door()) {
            return true;
        }
        if seen.is_empty() && !follows_inside(&c.points, door) {
            return false;
        }
        seen.push(c.key.to_string());
        at = c.follow.as_ref().and_then(|f| control(layout, f));
    }
    false
}

/// What is set by hand for the wire leads it in the cabinet or along its cable ducts, not on the
/// door only: routing rules that lead it take the place of that.
fn leads_inside(layout: &Layout, w: &RoutedWire) -> bool {
    let (key, door) = (super::wire_key(w), [w.door.0.is_some(), w.door.1.is_some()]);
    in_cabinet(layout, &key, door) || control(layout, &key).is_some_and(|c| c.follow.is_some() && follows_inside(&c.points, door))
}

/// The problems of the routing rules ([`panel::route_rules::problems`], [`crate::harness::rules::problems`]).
pub fn rule_problems(prj: &Project, an: &dyn crate::harness::Wired) -> Vec<Issue> {
    if prj.layout.route_rules.is_empty() {
        return Vec::new();
    }
    let (wiring, routing, bundled) = (an.wiring(), an.routing(), crate::harness::rules::bundled(prj, an));
    let cables: Vec<_> = routing.items.iter().filter(|i| i.kind == super::RouteKind::Cable).map(|i| panel::route_rules::RuledCable { tag: &i.key, class: i.class, enclosures: &i.enclosures, ruled: &i.ruled }).collect();
    let mut out = panel::route_rules::problems(prj, wiring, &cables, &|w| leads_inside(&prj.layout, w), &|key| bundled.iter().any(|(k, _)| crate::model::routing3d::same_wire(k, key)));
    out.extend(panel::route_rules::laid_problems(&prj.layout, &|k| routing.item(k).is_some() || wiring.iter().any(|w| super::wire_key(w) == k)));
    out.extend(crate::harness::rules::problems(prj, an, &bundled));
    out
}

/// A wire that starts or ends (`door`) at a device on the door and follows another route
/// between the joints of `points` follows it in the cabinet, not on the door only.
pub(super) fn follows_inside(points: &[ControlPoint], door: [bool; 2]) -> bool {
    let on_door = |j: Joint| points.iter().any(|p| p.joint == Some(j) && p.on_door());
    !(door[0] && on_door(Joint::To) || door[1] && on_door(Joint::From))
}

/// How the routes of `layout` with something set by hand are laid; `exists`: there is a
/// route of this key.
pub fn hands(layout: &Layout, exists: &dyn Fn(&str) -> bool) -> BTreeMap<String, Hand> {
    let mut out: BTreeMap<String, Hand> = BTreeMap::new();
    // The routes that take over the points of one that is gone, by its key.
    let mut heirs: BTreeMap<&str, String> = BTreeMap::new();
    // In the order of their keys.
    let laid = layout.laid();
    for c in laid.iter().filter(|c| exists(&c.key)) {
        let mut seen = vec![c.key.as_str()];
        let mut at = c;
        let mut hand = Hand::default();
        let own = Hand { points: c.points.clone(), slant_end: c.slant_end, auto_end: c.auto_end, ..Default::default() };
        loop {
            // Between its own points: they lead it also where the other route is gone.
            if let Some(f) = c.follow.as_ref().filter(|_| c.joined()) {
                let leader = Some(f.to_string()).filter(|f| exists(f) && *f != c.key.as_str());
                let then = c.then.iter().map(|t| Some(t.to_string()).filter(|t| exists(t) && *t != c.key.as_str())).collect();
                hand = Hand { inherited: leader.is_none(), leader, then, ..own.clone() };
                break;
            }
            let Some(f) = at.follow.as_ref().filter(|f| !seen.contains(&f.as_str())) else {
                // The end of the chain: the points of a route that is gone, or its own.
                if at.key != c.key && !at.points.is_empty() {
                    match heirs.get(at.key.as_str()) {
                        Some(heir) => hand.leader = Some(heir.clone()),
                        None => {
                            heirs.insert(at.key.as_str(), c.key.to_string());
                            hand = Hand { points: at.points.clone(), slant_end: at.slant_end, auto_end: at.auto_end, inherited: true, ..Default::default() };
                        }
                    }
                } else {
                    hand = Hand { inherited: c.follow.is_some(), ..own.clone() };
                }
                break;
            };
            if exists(f) {
                hand.leader = Some(f.to_string());
                break;
            }
            seen.push(f.as_str());
            match laid.iter().find(|c| c.key == *f) {
                Some(next) => at = next,
                None => {
                    hand = Hand { inherited: true, ..own.clone() };
                    break;
                }
            }
        }
        if hand.leader.is_some() || !hand.points.is_empty() {
            out.insert(c.key.to_string(), hand);
        }
    }
    // Routes that follow each other in a circle are led by their own points.
    let keys: Vec<String> = out.keys().cloned().collect();
    for k in keys {
        let mut seen = vec![k.clone()];
        while let Some(l) = seen.last().and_then(|x| out.get(x)).and_then(|h| h.leader.clone()) {
            if seen.contains(&l) {
                if let Some(h) = out.get_mut(&k) {
                    h.leader = None;
                    if let Some(c) = control(layout, &k) {
                        (h.points, h.slant_end, h.auto_end) = (c.points.clone(), c.slant_end, c.auto_end);
                    }
                }
                break;
            }
            seen.push(l);
        }
    }
    // A further route it runs beside that leads round to it is left out.
    let keys: Vec<String> = out.iter().filter(|(_, h)| !h.then.is_empty()).map(|(k, _)| k.clone()).collect();
    for k in keys {
        for n in 0..out[&k].then.len() {
            if out[&k].then[n].as_ref().is_some_and(|l| reaches(&out, l, &k)) {
                out.get_mut(&k).into_iter().for_each(|h| h.then[n] = None);
            }
        }
    }
    out.retain(|_, h| h.leader.is_some() || !h.points.is_empty());
    for r in layout.route_rules.iter().rev().filter(|r| r.lays()) {
        if let Some(h) = r.route().and_then(|k| out.get_mut(k.as_str())) {
            h.since = r.id;
            h.kept = r.way.as_ref().filter(|w| !w.lanes.is_empty() && w.laid_by == r.laying()).map(|w| w.lanes.clone()).unwrap_or_default();
        }
    }
    out
}

/// The route `from` runs beside `to`, or beside one that does, and so on.
fn reaches(hands: &BTreeMap<String, Hand>, from: &str, to: &str) -> bool {
    let mut next = vec![from.to_string()];
    let mut seen: Vec<String> = Vec::new();
    while let Some(k) = next.pop() {
        if k == to {
            return true;
        }
        if !seen.contains(&k) {
            next.extend(hands.get(&k).into_iter().flat_map(|h| h.leaders().cloned()));
            seen.push(k);
        }
    }
    false
}

/// The routes laid by the rules of this module (not those led through points free in space).
pub fn by_hand(hands: &BTreeMap<String, Hand>) -> impl Iterator<Item = (&String, &Hand)> {
    hands.iter().filter(|(_, h)| !h.is_free())
}

/// The order `keys` are laid in: those laid by hand first, so that the others keep clear
/// of them, in the order they were laid in, so that a new one gives way to those there, and
/// each after the route it follows; otherwise as given.
pub fn order(keys: &[&str], hands: &BTreeMap<String, Hand>) -> Vec<usize> {
    order_by(keys, hands, &|h| (false, h.since))
}

/// [`order`] of the routes on the doors: those that keep their lanes come first, the ones changed give way to them.
pub(super) fn order_on_doors(keys: &[&str], hands: &BTreeMap<String, Hand>) -> Vec<usize> {
    order_by(keys, hands, &|h| (h.kept.is_empty(), h.since))
}

fn order_by(keys: &[&str], hands: &BTreeMap<String, Hand>, turn: &dyn Fn(&Hand) -> (bool, u64)) -> Vec<usize> {
    let mine: BTreeMap<&str, &Hand> = by_hand(hands).map(|(k, h)| (k.as_str(), h)).collect();
    let mut followers: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    // The routes each one runs beside, which are laid before it.
    let mut leads: Vec<Vec<usize>> = vec![Vec::new(); keys.len()];
    for (i, k) in keys.iter().enumerate() {
        for l in mine.get(k).into_iter().flat_map(|h| h.leaders()) {
            if let Some(n) = keys.iter().position(|k| k == l).filter(|n| *n != i && !leads[i].contains(n)) {
                followers.entry(keys[n]).or_default().push(i);
                leads[i].push(n);
            }
        }
    }
    let since = |i: usize| (mine.get(keys[i]).map_or((false, 0), |h| turn(h)), i);
    let mut done = vec![false; keys.len()];
    let mut out = Vec::with_capacity(keys.len());
    let mut ready: BTreeSet<((bool, u64), usize)> = (0..keys.len()).filter(|&i| mine.contains_key(keys[i]) && leads[i].is_empty()).map(since).collect();
    let mut rest = (0..keys.len()).filter(|&i| !mine.contains_key(keys[i]));
    while let Some(i) = ready.pop_first().map(|(_, i)| i).or_else(|| rest.next()) {
        done[i] = true;
        out.push(i);
        ready.extend(followers.get(keys[i]).into_iter().flatten().filter(|&&f| leads[f].iter().all(|&l| done[l])).map(|&f| since(f)));
    }
    // (Those that would wait for each other in a circle, which [`hands`] leaves out.)
    out.extend((0..keys.len()).filter(|&i| !done[i]));
    out
}

/// What a stretch of a cable duct costs a wire that follows another one through other ducts
/// ([`follow_ducts`]).
const OTHER_DUCT: f32 = 6.0;

/// The wires that follow another one laid along the cable ducts of the plate
/// (`RouteControl::follow`) take the ducts it takes, as far as they lead them on. A wire
/// that follows one which follows another comes after it; one led by routing rules keeps to them.
pub fn follow_ducts(prj: &Project, routed: &mut [RoutedWire], ends: &[(panel::WireEnd, panel::WireEnd)]) {
    let layout = &prj.layout;
    if !layout.follows() {
        return;
    }
    let keys: Vec<String> = routed.iter().map(super::wire_key).collect();
    let hands = hands(layout, &|k| keys.iter().any(|x| x == k));
    let order = order(&keys.iter().map(String::as_str).collect::<Vec<_>>(), &hands);
    let on_plate = |w: &RoutedWire| !w.on_door() && w.legs.is_empty() && !super::wire_in_3d(layout, w);
    for i in order {
        let Some(l) = hands.get(&keys[i]).and_then(|h| h.leader.as_ref()).and_then(|l| keys.iter().position(|k| k == l)) else { continue };
        if routed[i].ruled.led || !on_plate(&routed[i]) || !on_plate(&routed[l]) || routed[i].enclosure != routed[l].enclosure {
            continue;
        }
        let taken = routed[l].route.runs.clone();
        let cost = |duct: u64, s: f32, t: f32| if taken.iter().any(|r| r.duct == duct && r.from < t + 1.0 && r.to > s - 1.0) { 1.0 } else { OTHER_DUCT };
        let r = panel::route_weighted(&layout.enclosures[routed[i].enclosure], ends[i].0, ends[i].1, &cost);
        let w = &mut routed[i];
        w.length += r.plate_length - w.route.plate_length;
        w.route = r;
    }
}

/// One of `hands` follows the route `key`.
pub(super) fn followed(hands: &BTreeMap<String, Hand>, key: &str) -> bool {
    hands.values().any(|h| h.leaders().any(|l| l == key))
}

/// The wires that follow another one along the same leaf of a door run beside it there, from
/// and to where their joints say, each on a lane of its own (`wired`: the wiring of `conns`,
/// [`panel::wire_connections`]).
pub fn follow_doors(prj: &Project, conns: &[Connection], cables: &panel::crossings::CableClasses, wired: &mut panel::Wired) {
    let layout = &prj.layout;
    if !layout.follows() {
        return;
    }
    let keys: Vec<String> = wired.routed.iter().map(super::wire_key).collect();
    let hands = hands(layout, &|k| keys.iter().any(|x| x == k));
    let order = order_on_doors(&keys.iter().map(String::as_str).collect::<Vec<_>>(), &hands);
    let leader = |i: usize| hands.get(&keys[i])?.leader.as_ref().and_then(|l| keys.iter().position(|k| k == l));
    let mut lanes = Lanes::default();
    for i in (0..keys.len()).filter(|&i| leader(i).is_none() && (hands.contains_key(&keys[i]) || followed(&hands, &keys[i]))) {
        lanes.add(&DoorLine::of_wire(&wired.routed[i]));
    }
    for i in order {
        let Some(h) = hands.get(&keys[i]).filter(|_| wired.routed[i].bundled.is_none()) else { continue };
        let Some(l) = leader(i) else { continue };
        let mine = DoorLine::of_wire(&wired.routed[i]);
        let h = &further_on_door(layout, &mine, h, &lanes, &mut |key, with| {
            if let Some(l) = keys.iter().position(|k| k == key) {
                with(&DoorLine::of_wire(&wired.routed[l]));
            }
        });
        let control = beside_on_door(layout, &mine, &DoorLine::of_wire(&wired.routed[l]), h, &lanes);
        if let Some(control) = control.or_else(|| h.own_on_door(&hands[&keys[i]])) {
            let panel::Wired { mut routed, mut ends, .. } = panel::wire_led(prj, &conns[wired.routed_at[i]], &control, cables);
            if let (Some(w), Some(e)) = (routed.pop(), ends.pop()) {
                (wired.routed[i], wired.ends[i]) = (w, e);
            }
        }
        lanes.add(&DoorLine::of_wire(&wired.routed[i]));
    }
}

/// What runs on the doors already, laid by hand, beside other routes or as one that is followed: enclosure, way there,
/// half the thickness and [`panel::Route::lift`].
#[derive(Default)]
pub(super) struct Lanes(Vec<(usize, Vec<V3>, f32, f32)>);

impl Lanes {
    pub fn add(&mut self, w: &DoorLine) {
        for (k, _, route) in &w.ends {
            if let Some(r) = route {
                self.0.push((*k, grid::simplify(r.points.iter().map(|q| [q.x, q.y, 0.0]).collect()), w.half, r.lift));
            }
        }
    }

    /// `line` on the door of the enclosure `k`, `half` thick and `lift` over the middle of the ducts, runs in none of them.
    fn clear(&self, k: usize, line: &[V3], half: f32, lift: f32) -> bool {
        // (However short in front of the hinge: they go on side by side over it.)
        let hinge = |a: &[V3], b: &[V3]| a.last().zip(b.last()).is_some_and(|(p, q)| (p[0] - q[0]).abs() < 0.5);
        // How far apart two stretches run beside each other for longer than `least`, slanted ones too.
        let along = |a: V3, b: V3, c: V3, d: V3, least: f32| {
            let on = norm(sub(b, a));
            let [p, q] = [c, d].map(|e| sub(e, a)).map(|e| (dot(e, on), on[0] * e[1] - on[1] * e[0]));
            let (start, end) = (p.0.min(q.0).max(0.0), p.0.max(q.0).min(dist(a, b)));
            let off = |at: f32| p.1 + (q.1 - p.1) * (at - p.0) / (q.0 - p.0);
            (end - start > least && (off(start) - off(end)).abs() < 1.0).then(|| off(start).abs().min(off(end).abs()))
        };
        self.0.iter().filter(|o| o.0 == k).all(|(_, other, h, l)| {
            let least = |n: usize, m: usize| if n + 2 == line.len() && m + 2 == other.len() && hinge(line, other) { 1.0 } else { MET };
            line.windows(2).enumerate().all(|(n, s)| other.windows(2).enumerate().all(|(m, t)| along(s[0], s[1], t[0], t[1], least(n, m)).is_none_or(|gap| gap.hypot(lift - l) > half + h + LAID_GAP - 0.05)))
        })
    }

    /// The lane `kept` (how far on the side `side` and over the route it follows) as [`Lanes::next`] gives one, where it is still free.
    fn again(&self, k: usize, piece: &[V3], side: V3, half: f32, room: [f32; 2], kept: Option<(f32, f32)>) -> Option<(f32, bool, f32)> {
        let (by, lift) = kept?;
        let fits = by.abs() <= room[usize::from(by < 0.0)] - half + 0.05 && offset(piece, scale(side, by)).is_some_and(|line| self.clear(k, &line, half, lift));
        fits.then_some((by.abs(), by < 0.0, lift))
    }

    /// How far from the middle of the route `lead` thick, along `piece` on the door of the enclosure `k`, the next one,
    /// `half` thick, runs beside it, and whether on its other side: on the side it comes from (`other`) as long as
    /// there is `room` in the cable duct, then on the one with room left, then over those that lie there: how far, as far
    /// as the duct has room up to `deep`.
    fn next(&self, k: usize, piece: &[V3], side: V3, [lead, half]: [f32; 2], other: bool, (room, deep): ([f32; 2], f32)) -> (f32, bool, f32) {
        // (Where there is no cable duct: not farther out than so many cables lie.)
        const FARTHEST: f32 = 150.0;
        let least = lead + LAID_GAP + half;
        let place = |other: bool, from: f32, lift: f32| {
            let most = (room[usize::from(other)] - half).min(least + FARTHEST);
            let by = |a: f32| if other { -a } else { a };
            (0..).map(|n| from + n as f32 * 0.5).take_while(|a| *a <= most).find(|a| offset(piece, scale(side, by(*a))).is_some_and(|line| self.clear(k, &line, half, lift))).map(|a| (a, other, lift))
        };
        let over = || (1..).map(|n| n as f32).take_while(|l| *l <= deep - half).find_map(|l| place(other, 0.0, l).or_else(|| place(!other, 0.0, l)));
        place(other, least, 0.0).or_else(|| place(!other, least, 0.0)).or_else(over).unwrap_or_else(|| (least.min((room[usize::from(other)] - half).max(0.0)), other, 0.0))
    }
}

/// How far (mm) over the middle of the cable ducts on the door there is room in them.
fn duct_depth(e: &Enclosure) -> f32 {
    e.items.iter().filter(|i| i.kind == ItemKind::Duct && i.face == Face::Door).map(|i| i.d / 2.0).reduce(f32::min).unwrap_or_default()
}

/// The room (mm) in the cable ducts on the door on either side of `line` along them.
fn duct_room(e: &Enclosure, line: &[V3]) -> [f32; 2] {
    let mut room = [f32::INFINITY; 2];
    for s in line.windows(2) {
        let (a, b) = (s[0], s[1]);
        let side = cross(norm(sub(b, a)), [0.0, 0.0, 1.0]);
        for d in e.items.iter().filter(|i| i.kind == ItemKind::Duct && i.face == Face::Door) {
            let c = usize::from(d.w >= d.h);
            let (lo, size) = if c == 1 { (d.y, d.h) } else { (d.x, d.w) };
            let (from, len) = if c == 1 { (d.x, d.w) } else { (d.y, d.h) };
            let along = a[1 - c].max(b[1 - c]).min(from + len) - a[1 - c].min(b[1 - c]).max(from);
            if (a[c] - b[c]).abs() < 0.5 && a[c] > lo && a[c] < lo + size && along > size {
                let (down, up) = (a[c] - lo, lo + size - a[c]);
                let walls = if side[c] > 0.0 { [up, down] } else { [down, up] };
                room = [room[0].min(walls[0]), room[1].min(walls[1])];
            }
        }
    }
    room
}

/// The control points that lead the wire or cable `w` along the door beside `lead` (`hand`: how it
/// follows it; `lanes`: what runs there already). `None`: it does not follow it on the
/// door.
pub(super) fn beside_on_door(layout: &Layout, w: &DoorLine, lead: &DoorLine, hand: &Hand, lanes: &Lanes) -> Option<RouteControl> {
    // Seen from its device on the door on.
    let last = w.ends[0].1.is_none();
    // Beside the first route; what runs beside further ones is its own points already ([`further_on_door`]).
    let joints = joint_stretches(&hand.points);
    let points = hand.points.iter().zip(joints).map(|(p, k)| ControlPoint { joint: p.joint.filter(|_| k == Some(0)), ..*p }).collect();
    let mut own = RouteControl { points, slant_end: hand.slant_end, auto_end: hand.auto_end, ..Default::default() };
    if last {
        own.turn();
    }
    let (k, at, route) = w.ends[usize::from(last)];
    let (at, route) = (at?, route?);
    let e = &layout.enclosures[k];
    let leaf = panel::doors::leaf_index(e, at[0]);
    let line = lead.ends.into_iter().find_map(|(n, q, r)| r.filter(|_| n == k && q.is_some_and(|q| panel::doors::leaf_index(e, q[0]) == leaf)))?;
    let flat = |r: &panel::Route| grid::simplify(r.points.iter().map(|q| [q.x, q.y, 0.0]).collect());
    let (line, mine) = (flat(line), flat(route));
    let (first, end) = (*mine.first()?, *mine.last()?);
    let joint = |j: Joint| own.points.iter().position(|p| p.joint == Some(j));
    let (from, to) = (joint(Joint::From), joint(Joint::To));
    // Joined to it in the cabinet only.
    if line.len() < 2 || from.is_some_and(|n| !own.points[n].on_door()) {
        return None;
    }
    let place = |n: usize| [own.points[n].at[0], own.points[n].at[1], 0.0];
    let on_door = |n: &usize| own.points[*n].on_door();
    let before: Vec<ControlPoint> = own.points[..from.unwrap_or(0)].iter().filter(|p| p.on_door()).copied().collect();
    let after: Vec<ControlPoint> = to.map_or(&[][..], |n| &own.points[n + 1..]).iter().filter(|p| p.on_door()).copied().collect();
    let start = before.last().map_or(first, |p| [p.at[0], p.at[1], 0.0]);
    // What the automatic routing lays to it and on from it.
    // (Not far round through other cable ducts to a place near by.)
    let on = after.first().map_or(end, |p| [p.at[0], p.at[1], 0.0]);
    let auto = [
        from.is_some_and(|n| own.points[n].auto && !far_round(e, start, place(n))),
        to.filter(on_door).is_some_and(|n| own.points.get(n + 1).map_or(own.auto_end, |p| p.auto) && !far_round(e, on, place(n))),
    ];
    let s0 = from.map_or_else(|| join_on_door(e, &line, start), |n| nearest_along(&line, place(n)));
    let s1 = match to.filter(on_door) {
        Some(n) => nearest_along(&line, place(n)),
        // To the hinge with it.
        None if !w.whole && !lead.whole => grid::length(&line),
        None => join_on_door(e, &line, end),
    };
    // (Over the hinge at the height of the last place on the door, as laid by hand.)
    let further = auto[1] && (w.whole || !after.is_empty());
    let (s0, s1) = where_met(e, &line, (s0, s1), [auto[0].then_some(start), further.then_some(on)], to.filter(on_door).is_none() && !w.whole && !lead.whole);
    // Both of its ends come to it at the same place: there is nothing to run beside.
    if (s1 - s0).abs() < 1.0 {
        return Some(RouteControl { points: hand.points.clone(), slant_end: hand.slant_end, auto_end: hand.auto_end, lanes: hand.lanes.clone(), ..Default::default() });
    }
    let mut piece = between(&line, s0.min(s1), s0.max(s1));
    if s1 < s0 {
        piece.reverse();
    }
    if piece.len() < 2 {
        return None;
    }
    let side = cross(norm(sub(piece[1], piece[0])), [0.0, 0.0, 1.0]);
    let room = duct_room(e, &piece);
    let next = || lanes.next(k, &piece, side, [lead.half, w.half], dot(sub(start, piece[0]), side) < 0.0, (room, duct_depth(e)));
    let (pitch, other_side, lift) = lanes.again(k, &piece, side, w.half, room, hand.lane(0, s1 < s0)).unwrap_or_else(next);
    let mut on_lanes = hand.lanes.clone();
    on_lanes.push(lane(0, s1 < s0, (pitch, other_side, lift)));
    let beside = offset(&piece, scale(side, if other_side { -pitch } else { pitch })).unwrap_or(piece);
    let on_face = |(n, q): (usize, &V3)| ControlPoint { enclosure: e.id, at: [q[0].clamp(0.0, e.width), q[1].clamp(0.0, e.height), 0.0], on: Some(Surface::Face(Face::Door)), slant: n > 0, ..Default::default() };
    let over = |a: V3, b: V3| over_to(e, a, b).1.iter().map(|q| on_face((0, q))).collect::<Vec<_>>();
    let joins = if before.is_empty() && !auto[0] { over(start, beside[0]) } else { Vec::new() };
    let mut leaves = if (w.whole || lead.whole) && after.is_empty() && !auto[1] { over(end, beside[beside.len() - 1]) } else { Vec::new() };
    // (On to the hinge it runs level from its last point.)
    leaves.retain(|p| w.whole || (p.at[0] - end[0]).abs() > 0.5);
    leaves.reverse();
    let mut c = RouteControl { points: before, slant_end: own.slant_end && !after.is_empty(), auto_end: if after.is_empty() { auto[1] } else { own.auto_end }, lift, lanes: on_lanes, ..Default::default() };
    c.points.extend(joins);
    c.points.extend(beside.iter().enumerate().map(on_face).enumerate().map(|(n, p)| ControlPoint { auto: n == 0 && auto[0], ..p }));
    c.points.extend(leaves);
    c.points.extend(after);
    if last {
        c.turn();
    }
    Some(c)
}

/// What is done with a route on the door.
type WithLine<'r, 'a> = &'r mut dyn FnMut(&DoorLine<'a>);

/// `hand` with the places where the wire or cable `w` runs beside further routes on the door
/// ([`RouteControl::then`]) as its own points there, each on a lane of its own; `lead`: the route
/// of that key, `lanes`: what runs there already.
pub(super) fn further_on_door<'a>(layout: &Layout, w: &DoorLine, hand: &Hand, lanes: &Lanes, lead: &mut dyn FnMut(&str, WithLine<'_, 'a>)) -> Hand {
    let mut out = hand.clone();
    for (n, key) in hand.then.iter().enumerate().rev().filter_map(|(n, k)| Some((n + 1, k.as_ref()?))) {
        let joints = joint_stretches(&hand.points);
        let joint = |j: Joint| hand.points.iter().zip(&joints).position(|(p, k)| p.joint == Some(j) && *k == Some(n));
        let (Some(from), to) = (joint(Joint::From), joint(Joint::To)) else { continue };
        lead(key, &mut |line| {
            let flat = |p: &ControlPoint| p.on_door().then_some([p.at[0], p.at[1], 0.0]);
            let came = from.checked_sub(1).map_or(w.ends[0].1, |n| flat(&hand.points[n]));
            let on = to.and_then(|n| hand.points.get(n + 1).map_or(w.ends[1].1, flat));
            if let Some((points, lane)) = piece_on_door(layout, w, line, hand, n, (from, to), [came, on], lanes) {
                out.lanes.push(lane);
                // (Behind it first: the numbers of those before stay.)
                let end = to.filter(|n| hand.points[*n].on_door()).unwrap_or(from) + 1;
                let start = if hand.points[from].on_door() { from } else { from + 1 };
                out.points.splice(start..end.max(start), points);
            }
        });
    }
    out
}

/// The points beside `lead` on the door on the stretch `n` of `hand`, from its point `from` to `to`, on the next free lane,
/// and that; a point that is not on the door: from or to its hinge. `came`, `on`: where it comes from and goes on to on the door.
#[allow(clippy::too_many_arguments)]
fn piece_on_door(layout: &Layout, w: &DoorLine, lead: &DoorLine, hand: &Hand, n: usize, (from, to): (usize, Option<usize>), [came, on]: [Option<V3>; 2], lanes: &Lanes) -> Option<(Vec<ControlPoint>, DoorLane)> {
    let (from, to) = (&hand.points[from], to.map(|n| &hand.points[n]));
    let at = [Some(from), to].into_iter().flatten().find(|p| p.on_door())?;
    let k = layout.enclosures.iter().position(|e| e.id == at.enclosure)?;
    let e = &layout.enclosures[k];
    let leaf = panel::doors::leaf_index(e, at.at[0]);
    let route = lead.ends.into_iter().find_map(|(n, q, r)| r.filter(|_| n == k && q.is_some_and(|q| panel::doors::leaf_index(e, q[0]) == leaf)))?;
    let line = grid::simplify(route.points.iter().map(|q| [q.x, q.y, 0.0]).collect());
    if line.len() < 2 {
        return None;
    }
    let place = |p: Option<&ControlPoint>| match p.filter(|p| p.on_door()) {
        Some(p) => Some(nearest_along(&line, [p.at[0], p.at[1], 0.0])),
        None => (!lead.whole).then(|| grid::length(&line)),
    };
    let (s0, s1) = where_met(e, &line, (place(Some(from))?, place(to)?), [came.filter(|_| from.auto && from.on_door()), on.filter(|_| to.is_some_and(|p| p.on_door()))], to.is_none_or(|p| !p.on_door()));
    let mut piece = between(&line, s0.min(s1), s0.max(s1));
    if s1 < s0 {
        piece.reverse();
    }
    if piece.len() < 2 || (s1 - s0).abs() < 1.0 {
        return None;
    }
    let side = cross(norm(sub(piece[1], piece[0])), [0.0, 0.0, 1.0]);
    let room = duct_room(e, &piece);
    let next = || lanes.next(k, &piece, side, [lead.half, w.half], false, (room, 0.0));
    let (pitch, other, _) = lanes.again(k, &piece, side, w.half, room, hand.lane(n, s1 < s0)).unwrap_or_else(next);
    let lane = lane(n, s1 < s0, (pitch, other, 0.0));
    let beside = offset(&piece, scale(side, if other { -pitch } else { pitch })).unwrap_or(piece);
    Some((beside.iter().enumerate().map(|(n, q)| ControlPoint { enclosure: e.id, at: [q[0].clamp(0.0, e.width), q[1].clamp(0.0, e.height), 0.0], on: Some(Surface::Face(Face::Door)), slant: n > 0, auto: n == 0 && from.auto, joint: None }).collect(), lane))
}

/// How near (mm) to another route one comes to go over to it: in the same cable duct.
const MET: f32 = 15.0;

/// The automatic routing leads from `a` to `b` on the door a long way round through the cable ducts.
fn far_round(e: &Enclosure, a: V3, b: V3) -> bool {
    let way: Vec<V3> = panel::route_door(e, p(a[0], a[1]), p(b[0], b[1])).points.iter().map(|q| [q.x, q.y, 0.0]).collect();
    grid::length(&way) > 3.0 * square(a, b)
}

/// The stretch `(s0, s1)` along `line` on the door without what the automatic routing would run beside it on its way to
/// its start and back again, or past its end and back (`ends`: where it lays it from and to): it goes over where it
/// meets it first. `on`: beside it over the hinge, too, so that little of it may be left on the door.
fn where_met(e: &Enclosure, line: &[V3], (s0, s1): (f32, f32), ends: [Option<V3>; 2], on: bool) -> (f32, f32) {
    let met = |s0: f32, s1: f32, q: V3| {
        let (piece, at) = (between(line, s0.min(s1), s0.max(s1)), between(line, s0, s0)[0]);
        let way: Vec<V3> = panel::route_door(e, p(q[0], q[1]), p(at[0], at[1])).points.iter().map(|q| [q.x, q.y, 0.0]).collect();
        let total = grid::length(&way);
        let first = (0..).map(|k| k as f32 * MET / 3.0).take_while(|s| *s < total).filter_map(|s| between(&way, s, s).first().copied()).find(|q| dist(nearest_on(&piece, *q), *q) < MET)?;
        let s = nearest_along(&piece, first) + s0.min(s1);
        ((s - s0).abs() > 2.0 * MET && (s1 - s).abs() > if on { MET } else { 0.5 * (s1 - s0).abs() }).then_some(s)
    };
    if (s1 - s0).abs() < 1.0 {
        return (s0, s1);
    }
    let s0 = ends[0].and_then(|q| met(s0, s1, q)).unwrap_or(s0);
    (s0, ends[1].and_then(|q| met(s1, s0, q)).unwrap_or(s1))
}

/// What a device in the way counts for what follows another route on the door: more than any way
/// round there is long (mm).
const THROUGH: f32 = 10_000.0;
/// How far (mm) from the devices on the door what follows another route there goes round them.
const ROUND: f32 = 15.0;

/// Where a route from `q` on the door goes over to `line` along it: by the shortest way that
/// keeps clear of the other devices there.
fn join_on_door(e: &Enclosure, line: &[V3], q: V3) -> f32 {
    let nearest = |s: &[V3]| vec![nearest_along(s, q), 0.0, dist(s[0], s[1])];
    // Before and behind the devices it runs past: at its end it lies in one.
    let beside_devices = |s: &[V3]| {
        let k = usize::from((s[1][1] - s[0][1]).abs() > (s[1][0] - s[0][0]).abs());
        let devices = e.items.iter().filter(|i| i.kind == ItemKind::Device && i.face == Face::Door);
        let edges = devices.flat_map(|i| if k == 0 { [i.x - ROUND, i.x + i.w + ROUND] } else { [i.y - ROUND, i.y + i.h + ROUND] });
        edges.map(|v| (v - s[0][k]) * (s[1][k] - s[0][k]).signum()).filter(|t| (0.0..dist(s[0], s[1])).contains(t)).collect()
    };
    let best = |places: &dyn Fn(&[V3]) -> Vec<f32>| {
        let mut best = (f32::INFINITY, 0.0);
        let mut before = 0.0;
        for s in line.windows(2) {
            for t in places(s) {
                let cost = over_to(e, q, between(s, t, t).first().copied().unwrap_or(s[0])).0;
                if cost < best.0 - 1e-3 {
                    best = (cost, before + t);
                }
            }
            before += dist(s[0], s[1]);
        }
        best
    };
    let first = best(&nearest);
    if first.0 < THROUGH / 2.0 {
        return first.1;
    }
    let other = best(&beside_devices);
    if other.0 < first.0 { other.1 } else { first.1 }
}

/// The way in right angles from `q` on the door to `to`, clear of the devices `q` is not on
/// where it can be: how much it costs and its corners. Where a device is in the way of both ways
/// with one corner it goes round above or below the devices, or beside them.
fn over_to(e: &Enclosure, q: V3, to: V3) -> (f32, Vec<V3>) {
    let on = |i: &&PanelItem| i.kind == ItemKind::Device && i.face == Face::Door;
    let holds = |i: &PanelItem| (i.x..=i.x + i.w).contains(&q[0]) && (i.y..=i.y + i.h).contains(&q[1]);
    let others: Vec<&PanelItem> = e.items.iter().filter(on).filter(|i| !holds(i)).collect();
    let hits = |a: V3, b: V3| {
        let within = |i: &PanelItem| a[0].min(b[0]) < i.x + i.w && a[0].max(b[0]) > i.x && a[1].min(b[1]) < i.y + i.h && a[1].max(b[1]) > i.y;
        others.iter().filter(|i| within(i)).count() as f32
    };
    let cost = |corners: &[V3]| {
        let line: Vec<V3> = std::iter::once(q).chain(corners.iter().copied()).chain([to]).collect();
        line.windows(2).map(|s| dist(s[0], s[1]) + THROUGH * hits(s[0], s[1])).sum::<f32>()
    };
    let (up, along) = (vec![[q[0], to[1], 0.0]], vec![[to[0], q[1], 0.0]]);
    let mut best = if cost(&along) < cost(&up) - 0.1 { (cost(&along), along) } else { (cost(&up), up) };
    if best.0 >= THROUGH {
        let level = |y: f32| (y > 0.0 && y < e.height).then(|| vec![[q[0], y, 0.0], [to[0], y, 0.0]]);
        let beside = |x: f32| (x > 0.0 && x < e.width).then(|| vec![[x, q[1], 0.0], [x, to[1], 0.0]]);
        let round = others.iter().flat_map(|i| [level(i.y - ROUND), level(i.y + i.h + ROUND), beside(i.x - ROUND), beside(i.x + i.w + ROUND)]);
        for corners in round.flatten() {
            // (Only where there is no way with one corner.)
            let c = cost(&corners) + THROUGH / 2.0;
            if c < best.0 - 0.1 {
                best = (c, corners);
            }
        }
    }
    best.1.retain(|c| dist(q, *c) > 0.5 && dist(*c, to) > 0.5);
    best
}

/// The virtual wiring ([`panel::virtual_wiring`]) with the wires that follow another one.
pub fn wiring(prj: &Project, conns: &[Connection]) -> (Vec<RoutedWire>, Vec<OpenWire>) {
    let cables = panel::crossings::CableClasses::of(prj, conns);
    let mut wired = panel::wire_connections_of(prj, conns, &cables, &crate::harness::routes::all(prj, conns));
    follow_doors(prj, conns, &cables, &mut wired);
    let panel::Wired { mut routed, ends, open, .. } = wired;
    panel::reroute_overfull(prj, &mut routed, &ends);
    follow_ducts(prj, &mut routed, &ends);
    (routed, open)
}

// ---------------------------------------------------------------------- where a point lies

/// How far (mm) the middle of a route of half thickness `half` lies in front of the face
/// at the face point `x`, `y`: on the surface or the mounting plate there, on the floor of a cable duct there, in
/// front of a device or a rail there.
pub fn rest_depth(e: &Enclosure, face: Face, x: f32, y: f32, half: f32, clearance: f32) -> f32 {
    if face == Face::Door {
        let in_duct = e.items.iter().any(|i| i.kind == ItemKind::Duct && i.face == face && x > i.x && x < i.x + i.w && y > i.y && y < i.y + i.h);
        return e.depth - panel::door_bundle(e, in_duct);
    }
    let over = |i: &&panel::PanelItem, by: f32| i.face == face && x > i.x - by && x < i.x + i.w + by && y > i.y - by && y < i.y + i.h + by;
    if e.routes_in_ducts_of(face) {
        if let Some(d) = e.items.iter().filter(|i| i.kind == ItemKind::Duct).find(|i| over(i, 0.0)) {
            let (_, top, base) = panel::duct_walls(d);
            return d.z + (base + half + LAID_GAP).min(top - half).max(base + half);
        }
    }
    let by = half + clearance;
    let plate = e.items.iter().filter(|i| i.kind == ItemKind::MountingPlate && over(i, half)).map(|i| i.z + i.d).fold(0.0, f32::max);
    let front = e.items.iter().filter(|i| matches!(i.kind, ItemKind::Device | ItemKind::Rail | ItemKind::Busbar | ItemKind::Accessory)).filter(|i| over(i, by)).map(|i| i.z + i.d + clearance).fold(plate, f32::max);
    front + half + LAID_GAP
}

/// The device or what else stands on the face at the control point `p`, in front of which a
/// route of half thickness `half` passes it instead of on the face.
pub fn stands_at<'a>(e: &'a Enclosure, p: &ControlPoint, half: f32, clearance: f32) -> Option<&'a panel::PanelItem> {
    let Some(Surface::Face(face)) = p.on.filter(|_| p.at[2] <= 0.0) else { return None };
    let bare = half + LAID_GAP;
    let [x, y, _] = p.at;
    if face == Face::Door || rest_depth(e, face, x, y, half, clearance) <= bare {
        return None;
    }
    let by = half + clearance;
    let over = |i: &&panel::PanelItem| i.face == face && x > i.x - by && x < i.x + i.w + by && y > i.y - by && y < i.y + i.h + by;
    e.items.iter().filter(|i| matches!(i.kind, ItemKind::Device | ItemKind::Busbar | ItemKind::Accessory)).filter(over).max_by(|a, b| (a.z + a.d).total_cmp(&(b.z + b.d)))
}

/// Where the duct marker `at` (along the duct, height above its base) on the side wall
/// `side` of the duct lies on the duct's face: face x, y and z.
fn on_duct_wall(d: &panel::PanelItem, side: u8, at: V3) -> V3 {
    let along = at[0].clamp(0.0, d.w.max(d.h));
    let across = if side == 0 { 0.0 } else { d.w.min(d.h) };
    let (x, y) = if d.w >= d.h { (along, across) } else { (across, along) };
    [d.x + x, d.y + y, d.z + at[1]]
}

/// The face exists on the enclosure.
fn has_face(e: &Enclosure, face: Face) -> bool {
    match face {
        Face::Plane(..) => panel::plane_of(e, face).is_some(),
        Face::Wall(_) | Face::Inner(..) | Face::Outside(_) | Face::RoofTop => e.is_room(),
        Face::Door => !e.is_room(),
        _ => true,
    }
}

/// Where the middle of a route of half thickness `half` passes the control point
/// (enclosure coordinates); `None` where what it lies on is gone.
pub fn place(e: &Enclosure, p: &ControlPoint, half: f32, clearance: f32) -> Option<V3> {
    match p.on {
        None => Some(p.at),
        Some(Surface::Face(face)) => {
            let z = rest_depth(e, face, p.at[0], p.at[1], half, clearance) + p.at[2];
            has_face(e, face).then(|| panel::face_point(e, face, [p.at[0], p.at[1], z]))
        }
        Some(Surface::Duct(id, side)) => {
            let d = e.item(id).filter(|i| i.kind == ItemKind::Duct)?;
            let (rim, top, _) = panel::duct_walls(d);
            let height = p.at[1].min(top - half).max(rim + half);
            Some(panel::face_point(e, d.face, on_duct_wall(d, side, [p.at[0], height, 0.0])))
        }
    }
}

/// The faces of an enclosure control points lie on.
pub fn faces(e: &Enclosure) -> Vec<Face> {
    if e.is_room() {
        return panel::room_faces(e).into_iter().filter(|f| !panel::rooms::is_outside(*f)).collect();
    }
    let own = if e.no_implicit_plate { Face::Rear } else { Face::Plate };
    [own, Face::Left, Face::Right, Face::Roof, Face::Bottom].into_iter().chain(panel::plane_faces(e)).chain([Face::Door]).collect()
}

/// The control point on the surface of the enclosure `e` nearest to `q` (enclosure
/// coordinates): on the side wall of a cable duct where it lies on one between its rim and
/// its cover (at the slot there), otherwise on a face, in front of which it lies as deep as
/// the program works out.
pub fn on_surface(e: &Enclosure, q: V3) -> ControlPoint {
    let mut best: Option<(f32, ControlPoint)> = None;
    for d in e.items.iter().filter(|i| i.kind == ItemKind::Duct && e.routes_in_ducts_of(i.face) && !e.is_room()) {
        let v = panel::point_on_face(e, d.face, q);
        let (along, across) = if d.w >= d.h { (v[0] - d.x, v[1] - d.y) } else { (v[1] - d.y, v[0] - d.x) };
        let (rim, top, _) = panel::duct_walls(d);
        let (len, width, height) = (d.w.max(d.h), d.w.min(d.h), v[2] - d.z);
        if along < 0.0 || along > len || height < rim || height > top {
            continue;
        }
        for (side, wall) in [(0u8, 0.0), (1, width)] {
            let off = (across - wall).abs();
            if off <= DUCT_WALL && best.as_ref().is_none_or(|b| off < b.0) {
                best = Some((off, ControlPoint { enclosure: e.id, at: [slot_near(len, along), height, 0.0], on: Some(Surface::Duct(d.id, side)), ..Default::default() }));
            }
        }
    }
    best.map_or_else(|| before_face(e, q), |b| b.1)
}

/// The control point on the face of `e` nearest to `q` (enclosure coordinates).
fn before_face(e: &Enclosure, q: V3) -> ControlPoint {
    let near = faces(e).into_iter().filter(|f| *f != Face::Door).map(|f| (f, panel::point_on_face(e, f, q))).filter(|(f, v)| v[2] > -1.0 && on_sheet(e, *f, *v)).min_by(|a, b| in_front(e, a).total_cmp(&in_front(e, b)));
    match near {
        Some((f, v)) => ControlPoint { enclosure: e.id, at: [v[0], v[1], 0.0], on: Some(Surface::Face(f)), ..Default::default() },
        None => ControlPoint { enclosure: e.id, at: q, ..Default::default() },
    }
}

/// How near (mm) to where it would lie on its surface a control point moved lies on it.
pub const ON_SURFACE: f32 = 2.5;
/// How near (mm) to the wall of a cable duct a point lies on it.
const DUCT_WALL: f32 = 4.0;

/// How far in front of the face (or of what stands on it there) the point `v` of it lies.
fn in_front(e: &Enclosure, (f, v): &(Face, V3)) -> f32 {
    (v[2] - rest_depth(e, *f, v[0], v[1], 0.0, 0.0)).max(0.0).min(v[2])
}

/// The point lies on the sheet of a mounting plane (every other face takes any point).
fn on_sheet(e: &Enclosure, face: Face, v: V3) -> bool {
    panel::plane_of(e, face).is_none() || {
        let (w, h) = e.face_size(face);
        v[0] >= 0.0 && v[1] >= 0.0 && v[0] <= w && v[1] <= h
    }
}

/// The middle of the slot between two fingers of the side wall of a cable duct `len` mm
/// long nearest to `along` ([`panel::duct_boxes`]).
pub fn slot_near(len: f32, along: f32) -> f32 {
    let (finger, step) = panel::duct_fingers(len);
    if step <= 0.0 {
        return along.clamp(0.0, len);
    }
    let slots = ((len - finger) / step).round().max(1.0);
    let k = ((along - finger - (step - finger) / 2.0) / step).round().clamp(0.0, slots - 1.0);
    k * step + finger + (step - finger) / 2.0
}

// ---------------------------------------------------------------------- laying a route

/// A control point on a leg: its number along the route, where the route passes it, and
/// whether the stretch to it runs slanted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    pub number: usize,
    pub at: V3,
    pub slant: bool,
    /// The automatic routing lays the stretch to it.
    pub auto: bool,
    /// Where it goes over to the route it follows or leaves it.
    pub joint: Option<Joint>,
}

/// The route a leg runs beside.
#[derive(Clone, Debug)]
pub struct Beside {
    pub line: Vec<V3>,
    pub half: f32,
    /// The control points of the leg from this number on come after the stretch beside it.
    pub before: usize,
    /// Where it goes over to it and where it leaves it (nearest to the ends of the stretch
    /// without).
    pub from: Option<V3>,
    pub to: Option<V3>,
    /// The automatic routing lays the way to it and on from it.
    pub auto: [bool; 2],
}

impl Beside {
    /// Whether a leg from `a` to `b` has anything of the other route to run beside: not where it is joined where that
    /// begins or ends.
    pub fn runs(&self, a: V3, b: V3) -> bool {
        let [from, to] = [self.from.unwrap_or(a), self.to.unwrap_or(b)].map(|q| nearest_along(&self.line, q));
        (from - to).abs() > 1.0
    }

    /// How a leg with the control points `stops` runs beside the route `lead` of its stretch `stretch` beside another
    /// one ([`joint_stretches`]); those that join it to it are taken out of them. `legs`: whether it follows it from
    /// the start of the leg on, and up to its end, without a joint on it.
    pub fn of(lead: &Laid, hand: &Hand, stretch: usize, stops: &mut Vec<Stop>, legs: [bool; 2]) -> Option<Beside> {
        let joints = joint_stretches(&hand.points);
        let mine = |n: usize| joints.get(n).copied().flatten() == Some(stretch);
        let number = |j: Joint| hand.points.iter().enumerate().position(|(n, p)| p.joint == Some(j) && mine(n));
        let at = |j: Joint| stops.iter().find(|s| s.joint == Some(j) && mine(s.number)).map(|s| nearest_on(&lead.points, s.at));
        let (from, to) = (at(Joint::From), at(Joint::To));
        stops.retain(|s| s.joint.is_none() || !mine(s.number));
        if (from.is_none() && !legs[0]) || (to.is_none() && !legs[1]) {
            return None;
        }
        let before = number(Joint::To).or(number(Joint::From)).map_or(0, |n| n + 1);
        let auto = [number(Joint::From).map(|n| hand.points[n].auto), number(Joint::To).map(|n| hand.points.get(n + 1).map_or(hand.auto_end, |p| p.auto))];
        // At an end without a joint as at the one that is set.
        let auto = [auto[0].or(auto[1]), auto[1].or(auto[0])].map(|a| a == Some(true));
        Some(Beside { line: lead.points.clone(), half: lead.half, before, from, to, auto })
    }
}

impl Beside {
    /// How long the way from `a` to it, along it and on to `b` is at least.
    fn length(&self, a: V3, b: V3) -> f32 {
        let places = [self.from.unwrap_or(a), self.to.unwrap_or(b)].map(|q| nearest_along(&self.line, q));
        square(a, nearest_on(&self.line, self.from.unwrap_or(a))) + (places[1] - places[0]).abs() + square(nearest_on(&self.line, self.to.unwrap_or(b)), b)
    }
}

/// How far it is from `p` to `q` in right angles.
fn square(p: V3, q: V3) -> f32 {
    sub(q, p).iter().map(|v| v.abs()).sum()
}

/// Which of the `legs` (their line-ups) a route follows another one on, by where its joints
/// lie (`stops`, with their line-ups): whether it does so from the start of each leg and up to
/// its end where no joint lies on it.
pub fn followed_legs(legs: &[usize], stops: &[(usize, Stop)]) -> Vec<[bool; 2]> {
    let leg = |j: Joint| stops.iter().find(|s| s.1.joint == Some(j)).and_then(|s| legs.iter().position(|l| *l == s.0));
    let (from, to) = (leg(Joint::From), leg(Joint::To));
    (0..legs.len()).map(|i| [from.is_none_or(|n| i > n) && to.is_none_or(|n| i <= n), to.is_none_or(|n| i < n) && from.is_none_or(|n| i >= n)]).collect()
}

/// A route laid already that one laid by hand keeps apart from: its middle line, half its
/// thickness.
#[derive(Clone, Debug)]
pub struct Laid {
    pub points: Vec<V3>,
    pub half: f32,
}

/// A leg laid by hand.
#[derive(Clone, Debug)]
pub struct Led {
    pub way: Way,
    /// The stretches (each by the control point it leads to, the number after the last one
    /// for the stretch to the end) the automatic routing had to lay.
    pub automatic: Vec<usize>,
    /// The control points that lie in something: the route leaves them out.
    pub missed: Vec<usize>,
    /// The control points where it has no room for its bend radius.
    pub tight: Vec<usize>,
    /// It runs beside the route it follows.
    pub beside: bool,
    /// One of its stretches goes a long way round, or turns back on the spot: its bends have no
    /// room on the short one.
    pub round: bool,
    /// It comes to a device aslant from the cable ducts: right angles have no room there.
    pub leans: bool,
    /// The stretches (as in `automatic`) that go a long way round though there is a short one:
    /// the bends at their control points have no room on that.
    pub detours: Vec<usize>,
}

/// The directions a stretch leaves and arrives in, whether it has room for a right-angled bend at
/// each end, and whether it runs along an axis there (in a cable duct).
type StretchClass = ([i8; 2], [bool; 2], [bool; 2]);

/// The free part of a lane beside a route: its line and length, and how much (mm) of the
/// way along the route is not free.
struct Lane {
    shared: Vec<V3>,
    free: f32,
    apart: f32,
    /// What each millimetre of [`Lane::apart`] costs.
    leave_out: f32,
    auto: [bool; 2],
    /// The end without a place on the other route, at its device: through the cable ducts as the automatic routing
    /// goes on, where that finds a way.
    open: [bool; 2],
    /// The way to it and on from it without the slants of the automatic routing, where it can be.
    neat: bool,
}

impl Lane {
    /// What a way from `a` to `b` on it costs at least.
    fn at_least(&self, a: V3, b: V3) -> f32 {
        let off = |q: V3| self.shared.windows(2).map(|s| grid::dist_to_segment(q, s[0], s[1])).fold(f32::INFINITY, f32::min);
        self.free + self.leave_out * self.apart + off(a) + off(b)
    }
}

/// What a leg is laid with: the space, what is laid, its bend radius and the routes it
/// keeps apart from.
pub struct Laying<'a> {
    pub space: &'a Space,
    pub req: &'a Request<'a>,
    pub radius: f32,
    pub rules: &'a RoutingRules,
    /// Those the automatic routing lays the stretches by that ask for it.
    pub automatic: &'a RoutingRules,
    pub others: &'a [Laid],
    /// The way of a wire through the network of the cable ducts, as one without control points
    /// takes it, from one place to another.
    pub ducts: Option<&'a DuctWay<'a>>,
    /// It comes to its first and to its second end over the hinge of a door.
    pub door: [bool; 2],
}

/// The direction on the mounting plate a wire leaves in along `d`; `None`: away from it, or any.
pub fn exit_along(d: V3) -> Option<Exit> {
    if d[0].abs().max(d[1].abs()) < 0.7 {
        return None;
    }
    Some(if d[0].abs() > d[1].abs() { if d[0] > 0.0 { Exit::Right } else { Exit::Left } } else if d[1] > 0.0 { Exit::Down } else { Exit::Up })
}

/// An end of a way through the cable ducts ([`Laying::ducts`]).
#[derive(Clone, Copy)]
pub struct DuctEnd {
    pub at: V3,
    /// The direction it leaves there in, into the next duct ahead (zero: any).
    pub leave: V3,
    /// The direction it runs on in along the duct it is in (zero: any).
    pub on: V3,
}

impl DuctEnd {
    /// How many times its length a stretch of the duct `it`, between `from` and `to` along it,
    /// costs where it runs back from this end (`at` on the mounting plate).
    pub fn back(&self, at: crate::geom::P, it: &PanelItem, from: f32, to: f32) -> f32 {
        const BACK: f32 = 20.0;
        let (s, t) = it.center_line();
        let (along, own, aside) = if it.horizontal() { (self.on[0], at.x, (at.y - s.y).abs() <= it.h / 2.0) } else { (self.on[1], at.y, (at.x - s.x).abs() <= it.w / 2.0) };
        let (lo, hi) = if it.horizontal() { (s.x, t.x) } else { (s.y, t.y) };
        let back = along > 0.7 && to <= own + 0.5 || along < -0.7 && from >= own - 0.5;
        if aside && (lo..=hi).contains(&own) && back { BACK } else { 1.0 }
    }
}

pub type DuctWay<'a> = dyn Fn([DuctEnd; 2]) -> Option<Vec<V3>> + 'a;

/// The rules for the stretches of a wire that the automatic routing lays between its control
/// points: it runs on the plate through the cable ducts wherever they lead, as without points.
pub fn through_ducts(rules: &RoutingRules) -> RoutingRules {
    RoutingRules { free_factor: rules.free_factor.max(panel::THROUGH_DUCTS), ..rules.clone() }
}

/// The shares of its bend radius a route is laid with, one after the other, where its control
/// points leave no room for bends of the whole radius: laid and told rather than not laid.
pub const TIGHTER: [f32; 3] = [0.75, 0.5, 0.25];
/// How many times as long as the way of the automatic routing one with two bends may be.
pub const DETOUR: f32 = 1.5;
/// How far (mm) a route goes over to the one it follows outside of the cable ducts at most
/// where they lead there too, and how much longer the way through them, with that
/// beside the other route, may be.
pub const FAR_OUTSIDE: f32 = 150.0;
const LONGER_IN_DUCTS: f32 = 1.25;
/// What a way from one place in a cable duct to another costs more outside of it, by its length.
const OUTSIDE_COST: f32 = 0.5;

/// A way from one stop to the next.
#[derive(Clone, Debug)]
struct Stretch {
    points: Vec<V3>,
    cost: f32,
    automatic: bool,
    /// Aslant between a device and the cable ducts: right angles have no room there.
    leans: bool,
}

/// Which way `d` mostly goes: the axis (1 to 3), negative against it.
fn heading(d: V3) -> i8 {
    let k = (0..3).max_by(|a, b| d[*a].abs().total_cmp(&d[*b].abs())).unwrap_or(0);
    (k as i8 + 1) * if d[k] < 0.0 { -1 } else { 1 }
}

/// How far it turns from the stretch `a` into `b` (radians).
fn turn_at(a: &Stretch, b: &Stretch) -> f32 {
    match (a.points.as_slice(), b.points.as_slice()) {
        ([.., x, y], [p, q, ..]) => angle(sub(*y, *x), sub(*q, *p)),
        _ => 0.0,
    }
}

/// How much (mm) of the polyline runs aslant, along no axis: by more than `slope`.
fn aslant(points: &[V3], slope: f32) -> f32 {
    let off = |s: &[V3]| {
        let mut d = sub(s[1], s[0]).map(f32::abs);
        d.sort_by(f32::total_cmp);
        d[1] > 6.0 && d[1] > slope * d[2]
    };
    points.windows(2).filter(|s| off(s)).map(|s| dist(s[0], s[1])).sum()
}

/// The polylines with one of the steps in `points` taken out: a piece of it between two bends moved level with
/// what comes before or after it.
fn levelled(points: &[V3]) -> Vec<Vec<V3>> {
    let n = points.len();
    let mut out = Vec::new();
    for k in 0..3 {
        let mut i = 1;
        while i + 1 < n {
            let j = (i..n - 1).take_while(|&j| (points[j][k] - points[i][k]).abs() < 0.5).last().unwrap_or(i);
            for level in [points[i - 1][k], points[j + 1][k]] {
                let mut line = points.to_vec();
                line[i..=j].iter_mut().for_each(|q| q[k] = level);
                out.push(line);
            }
            i = j + 1;
        }
    }
    out
}

/// How far the polyline turns, in right angles.
fn bends(points: &[V3]) -> f32 {
    points.windows(3).map(|w| angle(sub(w[1], w[0]), sub(w[2], w[1]))).sum::<f32>() / std::f32::consts::FRAC_PI_2
}

/// How much less (in right angles) the polyline turns because it runs a little aslant than one along the axes does.
fn saved_aslant(points: &[V3]) -> f32 {
    let run = |p: V3, q: V3| along_axis(sub(q, p));
    points.windows(3).map(|w| angle(run(w[0], w[1]), run(w[1], w[2]))).sum::<f32>() / std::f32::consts::FRAC_PI_2 - bends(points)
}

/// The direction `d`, along its axis where it runs aslant by no more than [`SLOPE`].
fn along_axis(d: V3) -> V3 {
    let most = d.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    d.map(|v| if v.abs() <= SLOPE * most { 0.0 } else { v })
}

/// How much (mm) of the polyline leans over gently, but far, in the stretches `counted`.
fn leaning(points: &[V3], counted: impl Fn(&[V3]) -> bool) -> f32 {
    let leans = |s: &&[V3]| {
        let mut d = sub(s[1], s[0]).map(f32::abs);
        d.sort_by(f32::total_cmp);
        d[1] > ASKEW && d[1] <= SLOPE * d[2] && counted(s)
    };
    points.windows(2).filter(leans).map(|s| dist(s[0], s[1])).sum()
}

/// How the angle (radians) between two directions turns.
fn angle(u: V3, v: V3) -> f32 {
    dot(norm(u), norm(v)).clamp(-1.0, 1.0).acos()
}

/// How far (mm) a route bent with `radius` or tighter ([`TIGHTER`]) runs straight out of an end
/// at least.
pub fn least_out(radius: f32) -> f32 {
    (radius * TIGHTER[TIGHTER.len() - 1]).max(5.0) + 0.1
}

/// The place `q` lies too near the end `i` of a route bent with `radius` to come to from its
/// way out.
pub fn beside_end(req: &Request, i: usize, radius: f32, q: V3) -> bool {
    let (d, out) = (sub(q, req.at[i]), req.leave[i]);
    let along = dot(d, out);
    out != [0.0; 3] && length(d) < req.straight[i] + radius && !(along > 0.0 && length(sub(d, scale(out, along))) < 1.0)
}

impl Laying<'_> {
    /// How far (mm) the route can run straight out of its end `i` where that is not far enough
    /// to bend with its radius after it; `None` where it is.
    pub fn no_way_out(&self, i: usize) -> Option<f32> {
        let (q, leave) = (self.req.at[i], self.req.leave[i]);
        let need = self.req.straight[i] + self.radius;
        let clear = |far: f32| self.space.line_clear(&[q, add(q, scale(leave, far))], [true, false], self.req);
        if leave == [0.0; 3] || clear(need) {
            return None;
        }
        Some((1..need.ceil() as usize).map(|mm| mm as f32).take_while(|mm| clear(*mm)).last().unwrap_or(0.0))
    }

    /// The way of the automatic routing where those `found` from `p` to `q` are a long way
    /// round beside it (two bends have no room on the short one).
    fn shorter(&self, p: V3, q: V3, ends: [bool; 2], found: &[Stretch]) -> Option<Stretch> {
        let least = found.iter().map(|s| grid::length(&s.points)).fold(f32::INFINITY, f32::min);
        let direct = square(p, q);
        if least <= DETOUR * (direct + 4.0 * self.radius) {
            return None;
        }
        self.automatic(p, q, ends).filter(|s| least > DETOUR * grid::length(&s.points))
    }

    /// How much of the polyline runs outside of the cable ducts and routing paths.
    fn bare(&self, points: &[V3]) -> f32 {
        self.space.way_along(points.to_vec(), self.req).free
    }

    /// The length of the straight pieces a bend by `turn` takes on both of its sides.
    fn tangent(&self, turn: f32) -> f32 {
        self.radius * (turn / 2.0).tan()
    }

    /// The bends of the polyline and whether each has room for its radius (`straight`: how
    /// far it runs straight out of its start and its end, `None` at a control point).
    fn bends_fit(&self, points: &[V3], straight: [Option<f32>; 2]) -> bool {
        let n = points.len();
        let turns: Vec<f32> = (1..n - 1).map(|i| angle(sub(points[i], points[i - 1]), sub(points[i + 1], points[i]))).collect();
        if turns.iter().any(|t| *t > 2.36) {
            return false;
        }
        (0..n - 1).all(|i| {
            let before = if i == 0 { straight[0].unwrap_or(0.0) } else { self.tangent(turns[i - 1]) };
            let after = if i == n - 2 { straight[1].unwrap_or(0.0) } else { self.tangent(turns[i]) };
            before + after <= dist(points[i], points[i + 1]) + 0.1
        })
    }

    fn cost(&self, points: &[V3]) -> f32 {
        let along: f32 = points.windows(2).map(|s| sub(s[1], s[0]).iter().map(|v| v.abs()).sum::<f32>()).sum();
        along + BEND_COST * bends(points)
    }

    /// What it costs to run where the others are: nothing apart from them, a little beside
    /// them in a cable duct; `None` where it runs into one. Where both come up to their
    /// ends they converge.
    pub(super) fn beside(&self, points: &[V3]) -> Option<f32> {
        let zone = self.space.end_zone(self.req);
        // Over the hinge of a door they run close together: there one may touch another.
        let part = if self.door == [false; 2] { 1.0 } else { 0.5 };
        let mut shared = 0.0;
        for o in self.others {
            let (Some(first), Some(last)) = (o.points.first(), o.points.last()) else { continue };
            for s in points.windows(2) {
                for t in o.points.windows(2) {
                    let (gap, at, _) = grid::segment_gap(s[0], s[1], t[0], t[1]);
                    let reach = self.req.half + o.half - 0.05;
                    if gap >= reach {
                        continue;
                    }
                    let converge = |q: V3| self.req.at.iter().any(|e| dist(*e, q) <= zone) && (dist(q, *first) <= zone || dist(q, *last) <= zone);
                    // (On the floor of a cable duct its cell may be one of the mounting plate.)
                    let outside = |q: V3| !converge(q) && !self.space.in_channel(q, self.req) && !self.space.in_one_duct(q, q);
                    let q = add(s[0], scale(sub(s[1], s[0]), at));
                    // Where one runs along inside the other, that place may lie in a cable duct and the rest between two.
                    let n = (dist(s[0], s[1]) / 5.0).ceil().max(1.0);
                    let along = (0..=n as usize).map(|k| add(s[0], scale(sub(s[1], s[0]), k as f32 / n)));
                    let bare = along.filter(|q| grid::segment_gap(*q, *q, t[0], t[1]).0 < part * reach && outside(*q)).count() as f32 * dist(s[0], s[1]) / n;
                    if outside(q) || bare > INSIDE_MOST {
                        return None;
                    }
                    if !converge(q) {
                        shared = SHARED_COST;
                    }
                }
            }
        }
        Some(shared)
    }

    /// The stretch keeps clear of everything and leaves the ends of the route it has the way
    /// their connection points go, 60° aside at most.
    fn clear(&self, points: &[V3], ends: [bool; 2]) -> bool {
        let n = points.len();
        let out = |i: usize, from: V3, to: V3| !ends[i] || self.req.leave[i] == [0.0; 3] || dot(norm(sub(to, from)), self.req.leave[i]) >= 0.49;
        out(0, points[0], points[1]) && out(1, points[n - 1], points[n - 2]) && self.space.line_clear(points, ends, self.req)
    }

    /// The stretch along `points` where it keeps its bends and clear of everything.
    fn checked(&self, points: Vec<V3>, ends: [bool; 2]) -> Option<Stretch> {
        let points = grid::simplify(points);
        if points.len() < 2 {
            return None;
        }
        let straight = [0, 1].map(|i| ends[i].then_some(self.req.straight[i]));
        if !self.bends_fit(&points, straight) || !self.clear(&points, ends) {
            return None;
        }
        let shared = self.beside(&points)?;
        let in_duct = |q: V3| self.space.in_channel(q, self.req);
        let outside = if in_duct(points[0]) && in_duct(points[points.len() - 1]) { OUTSIDE_COST * self.space.way_along(points.clone(), self.req).free } else { 0.0 };
        let outside = outside + APART_COST * self.space.along_duct(&points);
        let cost = self.cost(&points) + shared + outside + WAY_OUT_COST * self.space.in_ways_out(&points, self.req) as f32;
        Some(Stretch { points, cost, automatic: false, leans: false })
    }

    /// Where a stretch out of the end `i` at `q` towards `to` may begin after it ran
    /// straight out of it: the points it runs through first.
    fn leads(&self, i: usize, q: V3, to: V3, slant: bool) -> Vec<Vec<V3>> {
        let leave = self.req.leave[i];
        if leave == [0.0; 3] {
            return vec![vec![q]];
        }
        let least = self.req.straight[i] + self.radius.max(5.0) + 0.1;
        let mut v: Vec<Vec<V3>> = FARTHER_OUT.iter().map(|by| vec![q, add(q, scale(leave, least + by))]).collect();
        // Slanted into a connection point: from in front of it, as far as 60° aside.
        if slant && dot(norm(sub(to, q)), leave) >= 0.5 {
            v.insert(0, vec![q]);
        }
        v
    }

    /// The ways from `p` to `q`; `ends`: they are the start and the end of the route.
    fn stretches(&self, p: V3, q: V3, slant: bool, ends: [bool; 2]) -> Vec<Stretch> {
        let starts = if ends[0] { self.leads(0, p, q, slant) } else { vec![vec![p]] };
        let goals = if ends[1] { self.leads(1, q, p, slant) } else { vec![vec![q]] };
        // Straight to it, or over what is in the way: the cheapest first.
        let mut ways: Vec<(f32, Vec<V3>)> = Vec::new();
        for a in &starts {
            for b in &goals {
                let (from, to) = (a[a.len() - 1], b[b.len() - 1]);
                let flat = if slant { vec![Vec::new()] } else { corners(from, to, self.radius) };
                let whole = |way: Vec<V3>| grid::simplify(a.iter().copied().chain(way).chain(b.iter().rev().copied()).collect());
                // A slanted one is straight where it can be.
                let over = if slant && self.checked(whole(Vec::new()), ends).is_some() { Vec::new() } else { self.lifted(from, to, &flat) };
                for points in over.into_iter().chain(flat).map(whole) {
                    ways.push((self.cost(&points), points));
                }
            }
        }
        ways.sort_by(|a, b| a.0.total_cmp(&b.0));
        ways.dedup();
        // The best ones of every direction it can leave and arrive in, for the bends at the
        // control points.
        let mut found: BTreeMap<StretchClass, usize> = BTreeMap::new();
        let in_duct = self.space.in_one_duct(p, q);
        let mut out: Vec<Stretch> = Vec::new();
        for (_, points) in ways.into_iter().filter(|w| w.1.len() >= 2) {
            let n = points.len();
            // Apart from those with room for a right-angled bend there, and in a cable duct those
            // in a right angle.
            let ends_with = [sub(points[1], points[0]), sub(points[n - 1], points[n - 2])];
            let room = ends_with.map(|d| length(d) >= 2.0 * self.radius);
            let square = ends_with.map(|d| in_duct && d.iter().filter(|v| v.abs() > 0.05 * length(d)).count() == 1);
            let class = (ends_with.map(heading), room, square);
            if found.get(&class).is_some_and(|n| *n >= 2) {
                continue;
            }
            if let Some(s) = self.checked(points, ends) {
                *found.entry(class).or_default() += 1;
                out.push(s);
            }
        }
        out
    }

    /// The ways from `p` to `q` with the corners `ways`, lifted over what stands between
    /// them: up to a level ([`Space::levels`]) in a slant or straight up, and down again.
    fn lifted(&self, p: V3, q: V3, ways: &[Vec<V3>]) -> Vec<Vec<V3>> {
        let mut out = Vec::new();
        for axis in 0..3 {
            let mut flat: Vec<Vec<V3>> = Vec::new();
            for w in ways {
                // The corners aside from the level, the same for ways that differ in it only.
                let mut line: Vec<V3> = std::iter::once(p).chain(w.iter().copied()).chain([q]).collect();
                line.iter_mut().for_each(|c| c[axis] = 0.0);
                let line = grid::simplify(line);
                if line.len() >= 2 && !flat.contains(&line) {
                    flat.push(line);
                }
            }
            // Out to a level past both of them only where they lie on a level: not there and
            // back again beside a stretch that goes that way.
            let level_with = (p[axis] - q[axis]).abs() < 2.0 * self.radius + 1.0;
            let between = p[axis].min(q[axis])..=p[axis].max(q[axis]);
            let levels = self.space.levels(p, q, axis, self.req.half).into_iter().filter(|l| level_with || between.contains(l));
            // Level with one of its ends, down or up to the other at last.
            let own = [p[axis], q[axis]].into_iter().filter(|_| level_with);
            for level in own.chain(levels) {
                // How far along a stretch the slant up to the level reaches.
                let run = |from: V3| {
                    let h = (level - from[axis]).abs();
                    h.max(1.1 * (h * self.radius).sqrt())
                };
                for line in &flat {
                    let n = line.len();
                    let line: Vec<V3> = line.iter().map(|c| { let mut c = *c; c[axis] = level; c }).collect();
                    let toward = |a: V3, b: V3, by: f32| (dist(a, b) > by).then(|| add(a, scale(norm(sub(b, a)), by)));
                    let ups = [toward(line[0], line[1], run(p)), Some(line[0])];
                    let downs = [toward(line[n - 1], line[n - 2], run(q)), Some(line[n - 1])];
                    for up in ups.iter().flatten() {
                        for down in downs.iter().flatten() {
                            out.push(std::iter::once(*up).chain(line[1..n - 1].iter().copied()).chain([*down]).collect());
                        }
                    }
                }
            }
        }
        out
    }

    /// The stretch along `points` the automatic routing found in its cells, straightened:
    /// parts of it replaced by ways of this module where they are clear.
    fn straightened(&self, points: Vec<V3>, ends: [bool; 2]) -> Stretch {
        const ROUNDS: usize = 8;
        let cost = |points: &[V3]| self.cost(points) + UNFIT_COST;
        // It stays in the cable ducts it runs through.
        let bare = self.bare(&points) + 2.0 * self.space.cell;
        let mut best = Stretch { cost: cost(&points), points, automatic: true, leans: false };
        for _ in 0..ROUNDS {
            let n = best.points.len();
            let mut better: Option<Stretch> = None;
            for i in 0..n - 1 {
                for j in i + 1..n {
                    for way in corners(best.points[i], best.points[j], self.radius) {
                        let points = grid::simplify(best.points[..=i].iter().copied().chain(way).chain(best.points[j..].iter().copied()).collect());
                        let at_most = better.as_ref().map_or(best.cost, |b| b.cost);
                        if self.cost(&points) >= at_most - 0.5 {
                            continue;
                        }
                        let new = self.checked(points.clone(), ends).map(|s| Stretch { automatic: true, ..s });
                        // Not all of it keeps its bends yet: better where this part is clear.
                        let new = new.or_else(|| (cost(&points) < at_most - 0.5 && points.len() >= 2 && self.clear(&points, ends) && self.beside(&points).is_some()).then(|| Stretch { cost: cost(&points), points, automatic: true, leans: false }));
                        if let Some(s) = new.filter(|s| s.cost < at_most - 0.5 && self.bare(&s.points) <= bare) {
                            better = Some(s);
                        }
                    }
                }
            }
            match better {
                Some(b) => best = b,
                None => break,
            }
        }
        // As good as one laid by hand: the bend out of an end of the route does not count.
        let most = 2.05 + ends.iter().filter(|e| **e).count() as f32;
        if best.cost < UNFIT_COST && bends(&best.points) <= most {
            best.automatic = false;
        }
        best
    }

    /// The stretch from `p` to `q` laid by the automatic routing.
    fn automatic(&self, p: V3, q: V3, ends: [bool; 2]) -> Option<Stretch> {
        self.automatic_on(p, q, ends, [[0.0; 3]; 2], self.rules)
    }

    /// [`Laying::automatic`] that goes straight on from the stretches before and after it:
    /// `leave`, the directions it leaves `p` and `q` in (along an axis; zero: any).
    fn automatic_on(&self, p: V3, q: V3, ends: [bool; 2], leave: [V3; 2], rules: &RoutingRules) -> Option<Stretch> {
        let r = self.req;
        let pick = |i: usize, own: V3, none: V3| if ends[i] { own } else { none };
        let part = Request {
            at: [pick(0, r.at[0], PASSED), pick(1, r.at[1], PASSED)],
            leave: [pick(0, r.leave[0], leave[0]), pick(1, r.leave[1], leave[1])],
            out: [0, 1].map(|i| if ends[i] { r.out[i] } else { 0.0 }),
            straight: [0, 1].map(|i| if ends[i] { r.straight[i] } else { 0.0 }),
            ..*r
        };
        let way = self.space.route_with(p, q, &part, rules, None).0?;
        let mut points = way.points;
        // From the points themselves, not from the middle of their cells.
        if points.first().is_some_and(|x| dist(*x, p) > 1e-3) {
            points.insert(0, p);
        }
        if points.last().is_some_and(|x| dist(*x, q) > 1e-3) {
            points.push(q);
        }
        Some(self.straightened(points, ends))
    }

    /// The stretch from `p` to `q` as a wire without control points runs through the cable ducts:
    /// straight out of the ends of the leg (`ends`), and straight on from the other places in the
    /// direction `leave`; on a lane of its own beside the routes laid already.
    fn in_duct_network(&self, p: V3, q: V3, ends: [bool; 2], leave: [V3; 2]) -> Option<Stretch> {
        self.in_ducts_round(p, q, ends, leave, DETOUR)
    }

    /// The same, from beside the ducts at most `most` times as far round as straight there.
    fn in_ducts_round(&self, p: V3, q: V3, ends: [bool; 2], leave: [V3; 2], most: f32) -> Option<Stretch> {
        let ducts = self.ducts?;
        let at = [p, q];
        let leave = [0, 1].map(|i| if ends[i] { self.req.leave[i] } else { leave[i] });
        let flat = |v: V3| [v[0], v[1], 0.0];
        let up = |i: usize| leave[i][2].abs() > 0.7;
        // In a cable duct it runs on along that; elsewhere into the next one ahead.
        let toward = |i: usize, q: V3| {
            let within = !ends[i] && self.space.in_channel(q, self.req);
            DuctEnd { at: q, leave: if up(i) || within { [0.0; 3] } else { leave[i] }, on: if within { leave[i] } else { [0.0; 3] } }
        };
        let middle = ducts([0, 1].map(|i| toward(i, at[i])))?.first()?[2];
        // (Not all round the enclosure only to run on in its direction.)
        let shortest = ducts([0, 1].map(|i| DuctEnd { on: [0.0; 3], ..toward(i, at[i]) })).map_or(0.0, |way| grid::length(&way));
        // Beside the ducts, on the way to them: no way round through them and back to it.
        let beside_ducts = (0..2).any(|i| !ends[i] && !self.space.in_channel(at[i], self.req));
        if beside_ducts && shortest > most * square(flat(p), flat(q)) {
            return None;
        }
        // From the hinge, in front of the ducts: down to the level in them there.
        let hinge = [0, 1].map(|i| ends[i] && leave[i] == [0.0; 3]);
        if (0..2).any(|i| hinge[i] && at[i][2] < middle + 4.0 * self.radius) {
            return None;
        }
        let pitch = 2.0 * self.req.half + LAID_GAP;
        let lanes = [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0].map(|n: f32| n * pitch);
        let mut asides: Vec<V3> = (0..lanes.len() * lanes.len() * 5).map(|n| [lanes[n / 5 % lanes.len()], lanes[n / 5 / lanes.len()], lanes[n % 5]]).collect();
        asides.sort_by(|a, b| length(*a).total_cmp(&length(*b)));
        let mut best: Option<(f32, Stretch)> = None;
        let mut within = None;
        for aside in asides {
            let mut level = middle + aside[2];
            // Down to the level in the ducts first where it runs on that way; along the plate it
            // keeps its own.
            let mut runs = [None; 2];
            for i in (0..2).filter(|&i| !ends[i] && leave[i] != [0.0; 3]) {
                if up(i) {
                    let out = add(at[i], scale(leave[i], ((level - at[i][2]) / leave[i][2]).max(self.radius + 1.0)));
                    level = out[2];
                    runs[i] = Some(out);
                } else {
                    level = at[i][2] + aside[2];
                }
            }
            for i in (0..2).filter(|&i| hinge[i]) {
                runs[i] = Some([at[i][0], at[i][1], level]);
            }
            let from = [0, 1].map(|i| runs[i].unwrap_or(at[i]));
            let way = ducts([0, 1].map(|i| toward(i, from[i]))).filter(|way| grid::length(way) <= DETOUR * (shortest + 4.0 * self.radius));
            let Some(way) = way else { continue };
            let mut line = unjogged(way, 2.0 * self.radius, ends, &|line| self.space.in_ducts(line));
            let n = line.len();
            if n < 2 {
                continue;
            }
            // In the duct at the height of the place it goes on from, where that fits in there.
            for i in (0..2).filter(|&i| !ends[i] && leave[i] == [0.0; 3] && n > 2) {
                let on = line[if i == 0 { 1 } else { n - 2 }];
                if self.space.in_channel([on[0], on[1], at[i][2]], self.req) {
                    level = at[i][2] + aside[2];
                }
            }
            for v in &mut line[1..n - 1] {
                // The legs out of its ends stay in line with them.
                for k in 0..2 {
                    if from.iter().all(|f| (f[k] - v[k]).abs() > 0.05) {
                        v[k] += aside[k];
                    }
                }
                v[2] = level;
            }
            for (i, v) in [(0, 0), (1, n - 1)] {
                line[v] = from[i];
            }
            // Straight into the duct at the height of the connection point, or down in front of it.
            // (Each with what it costs more.)
            let mut outs: [Vec<(Vec<V3>, f32)>; 2] = [vec![(Vec::new(), 0.0)], vec![(Vec::new(), 0.0)]];
            let mut before = None;
            for (i, next) in [(0, 1), (1, n - 2)] {
                if !ends[i] || n < 3 || leave[i] == [0.0; 3] {
                    continue;
                }
                let high = [line[next][0], line[next][1], at[i][2]];
                let on = line[if i == 0 { 2 } else { n - 3 }];
                if !up(i) && self.space.in_channel(high, self.req) && (level - at[i][2]).abs() <= 0.2 * dist(high, on) {
                    line[next] = high;
                } else {
                    // (Its bend there may turn by more than a right angle.)
                    let aslant = (vec![add(at[i], scale(leave[i], self.req.straight[i] + 1.8 * self.radius))], ASLANT_COST);
                    // Right behind the connection point in right angles, aslant where that has no room.
                    let out = add(at[i], scale(leave[i], self.req.straight[i] + self.radius + 0.1));
                    // A little too near for the four bends out of the duct, up, over and in: farther in the duct.
                    let lack = 4.12 * self.radius + 0.5 - dist([out[0], out[1], 0.0], [line[next][0], line[next][1], 0.0]);
                    if up(i) && n == 3 && lack > 0.0 && lack < self.radius {
                        let off = add(line[next], scale(norm(sub(line[next], [at[i][0], at[i][1], line[next][2]])), lack));
                        if self.space.in_channel(off, self.req) {
                            // (In line with the others up to near there.)
                            let from = line[if i == 0 { 2 } else { 0 }];
                            let run = (8.0 * lack).max(2.0 * self.radius);
                            before = (dist(from, line[next]) > run + 2.0 * self.radius).then(|| (if i == 0 { 2 } else { 1 }, add(line[next], scale(norm(sub(from, line[next])), run))));
                            line[next] = off;
                        }
                    }
                    outs[i] = if up(i) {
                        // Over to the duct in front of the devices: down beside the device, or into the duct from the front.
                        let high = if leave[i][2] > 0.0 { out[2].max(level + 2.0 * self.radius + 0.2) } else { out[2].min(level - 2.0 * self.radius - 0.2) };
                        let (from, to) = ([out[0], out[1], high], [line[next][0], line[next][1], high]);
                        let (all, least) = (dist(from, to), 2.0 * self.radius + 0.2);
                        let beside = [0.0, 0.25, 0.5, 1.0].map(|x| least + x * (all - 2.0 * least)).into_iter().filter(|_| all > 2.0 * least);
                        // (Past the device itself, not through it.)
                        let past = Request { ignore: &[], ..*self.req };
                        let down = beside.map(|x| add(from, scale(norm(sub(to, from)), x))).filter(|d| self.space.line_clear(&[*d, [d[0], d[1], level]], [false; 2], &past)).chain([to]);
                        down.map(|d| (vec![from, d, [d[0], d[1], level]], 0.0)).chain([aslant]).collect()
                    } else {
                        vec![(vec![out, [out[0], out[1], level]], 0.0), aslant]
                    };
                }
            }
            if let Some((k, q)) = before {
                line.insert(k, q);
            }
            let n = line.len();
            let own = |i: usize| runs[i].map(|_| at[i]);
            let straight = [0, 1].map(|i| ends[i].then_some(self.req.straight[i]));
            let on = |i: usize, x: V3, y: V3| ends[i] || leave[i] == [0.0; 3] || dot(norm(sub(y, x)), leave[i]) > 0.98;
            // From the hinge right beside a duct, with no room for two right angles: leaning into it.
            // (First on its way from the hinge down to the ducts, where only a short step is left there.)
            let leans: Vec<Vec<V3>> = [0.0, 1.0, 2.0, 3.0, 4.0].iter().filter(|x| **x == 0.0 || n > 2 && hinge.contains(&true)).map(|x| {
                let mut line = line.clone();
                if *x == 1.0 {
                    for (i, [out, k, on]) in [(0, [0, 1, 2]), (1, [n - 1, n - 2, n - 3])] {
                        let step = sub(line[on], line[k]);
                        if hinge[i] && n > 3 && length(step) < 2.0 * self.radius {
                            line[out] = add(line[out], step);
                            line[k] = line[on];
                        }
                    }
                    return line;
                }
                for (i, k, on) in [(0, 1, 2), (1, n.saturating_sub(2), n.saturating_sub(3))] {
                    if *x > 0.0 && hinge[i] {
                        line[k] = add(line[k], scale(norm(sub(line[on], line[k])), (x * self.radius).min(0.8 * dist(line[on], line[k]))));
                    }
                }
                line
            }).collect();
            let whole = |line: &[V3], a: &[V3], b: &[V3]| {
                let way = own(0).into_iter().chain([line[0]]).chain(a.iter().copied()).chain(line[1..n - 1].iter().copied());
                grid::simplify(way.chain(b.iter().rev().copied()).chain([line[n - 1]]).chain(own(1)).collect())
            };
            let fits = |points: &Vec<V3>| {
                let n = points.len();
                n > 1 && on(0, points[0], points[1]) && on(1, points[n - 1], points[n - 2]) && self.bends_fit(points, straight) && self.clear(points, ends)
            };
            let [first, last] = &outs;
            // A lane beside the ducts is none, however much room its bends have there.
            let within = *within.get_or_insert_with(|| self.bare(&whole(&line, &first[0].0, &last[0].0)));
            let ways = leans.iter().enumerate().flat_map(|(k, line)| first.iter().flat_map(move |a| last.iter().map(move |b| (line, a, b, if k > 0 { ASLANT_COST } else { 0.0 }))));
            let Some((points, more, leans)) = ways.map(|(line, a, b, lean)| (whole(line, &a.0, &b.0), a.1 + b.1 + lean, a.1 + b.1 > 0.0)).find(|w| fits(&w.0)) else { continue };
            let Some(shared) = self.beside(&points) else { continue };
            let cost = self.cost(&points) + shared + more;
            let out = OUT_COST * (self.bare(&points) - within - 2.0 * self.radius).max(0.0);
            if best.as_ref().is_none_or(|b| cost + out < b.0 - 0.5 * SHARED_COST) {
                best = Some((cost + out, Stretch { points, cost, automatic: false, leans }));
            }
            if shared + more + out == 0.0 {
                break;
            }
        }
        best.map(|b| b.1)
    }

    /// What going on from the stretch `a` into `b` costs: the bend at the control point,
    /// much where it has no room; and how much of each of them that bend takes. `taken`: what
    /// the bend at its other end takes of `a` where that is straight; `None`: not known, half
    /// of each straight one is left to that.
    fn joint(&self, a: &Stretch, b: &Stretch, taken: Option<f32>) -> (f32, f32) {
        if a.automatic || b.automatic {
            return (0.0, 0.0);
        }
        let (pa, pb) = (&a.points, &b.points);
        let n = pa.len();
        let (u, v) = (sub(pa[n - 1], pa[n - 2]), sub(pb[1], pb[0]));
        let turn = angle(u, v);
        let need = self.tangent(turn.min(2.8));
        // A straight stretch is shared by the bends at both of its ends.
        let room = |points: &[V3], at_end: bool| {
            let m = points.len();
            if m == 2 {
                let all = dist(points[0], points[1]);
                return taken.map_or(all / 2.0, |taken| if at_end { all - taken } else { all });
            }
            let (x, y, z) = if at_end { (points[m - 3], points[m - 2], points[m - 1]) } else { (points[2], points[1], points[0]) };
            dist(y, z) - self.tangent(angle(sub(y, x), sub(z, y)))
        };
        let tight = turn > 2.36 || need > room(pa, true).min(room(pb, false)) + 0.1;
        (BEND_COST * turn / std::f32::consts::FRAC_PI_2 + if tight { TIGHT_COST } else { 0.0 }, need)
    }

    /// The cheapest way through one stretch of each of `ways`, with the bends at the control
    /// points between them: the number of the stretch, and whether the bend it begins with has
    /// no room. One `asked` for of the automatic routing does not run back beside another.
    fn cheapest(&self, ways: &[Vec<Stretch>], asked: &dyn Fn(usize) -> bool) -> Vec<(usize, bool)> {
        struct Step {
            stretch: usize,
            from: usize,
            cost: f32,
            tight: bool,
            taken: f32,
        }
        let mut steps: Vec<Vec<Step>> = vec![ways[0].iter().enumerate().map(|(k, s)| Step { stretch: k, from: 0, cost: s.cost, tight: false, taken: 0.0 }).collect()];
        for i in 1..ways.len() {
            let mut row = Vec::new();
            let loops = |a: &Stretch, b: &Stretch| if self.back_over(a, b) { OVER_COST } else if self.crosses(a, b) { CROSS_COST } else { 0.0 };
            let back = |a: &Stretch, b: &Stretch| if asked(i - 1) || asked(i) { self.back_along(a, b) + loops(a, b) } else { 0.0 };
            for (k, s) in ways[i].iter().enumerate() {
                let onto = steps[i - 1].iter().enumerate().map(|(from, t)| {
                    let (joint, taken) = self.joint(&ways[i - 1][t.stretch], s, Some(t.taken));
                    Step { stretch: k, from, cost: t.cost + joint + s.cost + back(&ways[i - 1][t.stretch], s), tight: joint >= TIGHT_COST, taken }
                });
                // How much the next bend may take of a straight one depends on where it comes from.
                if s.points.len() == 2 {
                    row.extend(onto);
                } else {
                    row.extend(onto.min_by(|x, y| x.cost.total_cmp(&y.cost)));
                }
            }
            steps.push(row);
        }
        let mut at = steps.last().and_then(|row| (0..row.len()).min_by(|&x, &y| row[x].cost.total_cmp(&row[y].cost))).unwrap_or(0);
        let mut chosen = Vec::with_capacity(ways.len());
        for row in steps.iter().rev() {
            chosen.push((row[at].stretch, row[at].tight));
            at = row[at].from;
        }
        chosen.reverse();
        chosen
    }

    /// Two stretches beside other routes (`besides`, in order) with no control point of its own between them: a free place
    /// on the way the automatic routing takes from where it leaves the first one to where it goes over to the second,
    /// clear of the routes laid already, becomes one, so that each is a stretch of its own and the automatic routing lays the way between.
    pub fn apart(&self, besides: &mut [Beside], stops: &mut Vec<Stop>) {
        for n in 1..besides.len() {
            let stretch = |b: &Beside, stops: &[Stop]| stops.iter().filter(|s| s.number < b.before).count();
            let Some(to) = besides[n - 1].to.filter(|_| stretch(&besides[n - 1], stops) == stretch(&besides[n], stops)) else { continue };
            let from = besides[n].from.unwrap_or(to);
            // In the middle of its longest straight run: with room for the bends on both sides.
            let way = self.automatic_on(to, from, [false; 2], [[0.0; 3]; 2], self.by_ducts([false; 2]));
            let run = way.and_then(|w| w.points.windows(2).map(|s| (s[0], s[1])).max_by(|x, y| dist(x.0, x.1).total_cmp(&dist(y.0, y.1))));
            let (x, y) = run.unwrap_or((to, from));
            let mid = scale(add(x, y), 0.5);
            let pitch = 2.0 * self.req.half + LAID_GAP + self.others.iter().map(|o| o.half).fold(0.0, f32::max);
            let aside = (0..=RINGS * 2).flat_map(|ring| [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]].map(move |d| scale(d, pitch * ring as f32)));
            let free = |q: &V3| self.space.line_clear(&[*q, add(*q, [0.02, 0.02, 0.02])], [false; 2], self.req) && self.beside(&[*q, add(*q, [0.02, 0.02, 0.02])]).is_some_and(|c| c == 0.0);
            let Some(at) = aside.map(|d| add(mid, d)).find(free) else { continue };
            let number = besides[n - 1].before - 1;
            let k = stops.partition_point(|s| s.number < number);
            stops.insert(k, Stop { number, at, slant: false, auto: false, joint: None });
            besides[n - 1].before = number;
        }
    }

    /// [`Laying::through`] and the bend radius it is laid with: a tighter one where there is no
    /// way with its own, or only one a long way round, as a whole or from one point to the next.
    pub fn best_through(&self, a: V3, b: V3, stops: &[Stop], end: [bool; 2], beside: &[Beside]) -> Option<(Led, f32)> {
        // (Points laid with right angles alone keep the way they had.)
        let automatic = end[1] || stops.iter().any(|s| s.auto) || beside.iter().any(|b| b.auto != [false; 2]);
        self.roomy_through(a, b, stops, end, beside).map(|best| if stops.is_empty() || !automatic { best } else { self.tidier(best, a, b, stops, end, beside) })
    }

    /// The leg kept ([`remember`]) whose way was `was`, where its device moved: only the piece beside that end is laid
    /// anew, from the cable duct on. `None` where that has no room, or no end moved: all of it is laid anew.
    pub fn again(&self, leg: &HandLeg, was: &[V3], ends: [V3; 2], stops: &[Stop], end: [bool; 2]) -> Option<(Led, f32)> {
        let moved = [dist(*was.first()?, ends[0]), dist(*was.last()?, ends[1])];
        let (mut line, mut radius) = (was.to_vec(), leg.tighter.unwrap_or(self.radius));
        for i in (0..2).filter(|&i| moved[i] >= SAME) {
            let r;
            (line, r) = self.new_end(&line, i, ends[i], stops, end)?;
            radius = radius.min(r);
        }
        let most = grid::length(was) + 2.0 * (moved[0] + moved[1]) + 8.0 * self.radius;
        if moved.iter().all(|m| *m < SAME) || grid::length(&line) > most || !self.space.line_clear(&line, [true; 2], self.req) {
            return None;
        }
        let (automatic, missed, tight, detours) = (leg.automatic.clone(), leg.missed.clone(), leg.tight.clone(), leg.detours.clone());
        Some((Led { way: self.space.way_along(line, self.req), automatic, missed, tight, beside: leg.beside, round: false, leans: false, detours }, radius))
    }

    /// `line` with its end `i` at `to` instead, and the radius of the new piece ([`Laying::again`]).
    fn new_end(&self, line: &[V3], i: usize, to: V3, stops: &[Stop], end: [bool; 2]) -> Option<(Vec<V3>, f32)> {
        let whole = grid::length(line);
        // Measured from the other end.
        let from_other = |s: f32| if i == 1 { s } else { whole - s };
        // (Rounding may put its very end behind the line.)
        let place = |s: f32| between(line, from_other(s), from_other(s)).first().copied().unwrap_or(line[if from_other(s) > whole / 2.0 { line.len() - 1 } else { 0 }]);
        let on = |q: V3| from_other(nearest_along(line, q));
        let by = dist(line[if i == 1 { line.len() - 1 } else { 0 }], to);
        let out = (0..).map(|k| k as f32 * PIECE / 5.0).take_while(|d| *d < whole).find(|d| self.space.in_channel(place(whole - d), self.req)).unwrap_or(0.0);
        let mut at = whole - out - by - 4.0 * self.radius - 2.0 * PIECE;
        // A stretch set to run straight is laid from its control point on.
        let slanted = if i == 1 { stops.last().filter(|_| end[0]) } else { stops.first().filter(|s| s.slant) };
        if let Some(s) = slanted {
            at = at.min(on(s.at) - self.radius);
        }
        let corners = (1..line.len()).map(|k| from_other(grid::length(&line[..k])));
        let corners: Vec<f32> = corners.chain(stops.iter().map(|s| on(s.at))).collect();
        // Straight on for the room of a bend there.
        let run = 2.5 * self.radius;
        while at > run && corners.iter().any(|c| (at - run..at + 0.5 * self.radius).contains(c)) {
            at -= self.radius;
        }
        if at <= run {
            return None;
        }
        let (start, joint) = (place(at - run), Stop { number: usize::MAX, at: place(at), slant: true, auto: false, joint: None });
        let mut mine: Vec<Stop> = stops.iter().filter(|s| on(s.at) > at).copied().collect();
        let none = [0.0; 3];
        let mut points = if i == 1 {
            let req = Request { leave: [none, self.req.leave[1]], straight: [0.0, self.req.straight[1]], ..*self.req };
            mine.insert(0, joint);
            let (led, r) = Laying { req: &req, door: [false, self.door[1]], ..*self }.best_through(start, to, &mine, end, &[]).filter(|l| l.0.missed.is_empty())?;
            (between(line, 0.0, at - run).into_iter().chain(led.way.points).collect::<Vec<V3>>(), r)
        } else {
            let req = Request { leave: [self.req.leave[0], none], straight: [self.req.straight[0], 0.0], ..*self.req };
            let [slant, auto] = stops.get(mine.len()).map_or(end, |s| [s.slant, s.auto]);
            mine.push(Stop { slant, auto, ..joint });
            let (led, r) = Laying { req: &req, door: [self.door[0], false], ..*self }.best_through(to, start, &mine, [true, false], &[]).filter(|l| l.0.missed.is_empty())?;
            (led.way.points.into_iter().chain(between(line, from_other(at - run), whole)).collect::<Vec<V3>>(), r)
        };
        points.0 = grid::simplify(points.0);
        Some(points)
    }

    /// How much (mm) of the polyline looks laid without care: what runs aslant or in a loop.
    fn untidy(&self, points: &[V3]) -> f32 {
        aslant(points, SLOPE) + self.askew(points) + self.crooked(points)
    }

    /// How well a way lies, less is better: its length, outside of the cable ducts as many times that as the automatic
    /// routing counts it there, what runs aslant or in a loop, and bends without room for their radius.
    fn lies(&self, points: &[V3]) -> f32 {
        let tight = if self.bends_fit(points, [None; 2]) { 0.0 } else { TIGHT_COST };
        self.weighed(points) + self.untidy(points) + tight
    }

    /// How long a way counts for the automatic routing: outside of the cable ducts as many times as it does there.
    fn weighed(&self, points: &[V3]) -> f32 {
        grid::length(points) + (self.automatic.free_factor - 1.0) * self.bare(points)
    }

    /// How much (mm) of it leans over gently, but far, where no cable duct shows why: not by the hinge of a door.
    fn askew(&self, points: &[V3]) -> f32 {
        if self.door == [false; 2] { leaning(points, |s| self.bare(s) > dist(s[0], s[1]) / 2.0) } else { 0.0 }
    }

    /// The same without its gentle slopes, and by the hinge of a door without any: there it runs out of the arc over it.
    fn crooked(&self, points: &[V3]) -> f32 {
        let steep = if self.door == [false; 2] { aslant(points, STEEP) } else { 0.0 };
        steep + self.looped(points)
    }

    /// How much (mm) of the polyline runs back beside the way it came, and what it costs that it crosses itself,
    /// seen from the front.
    fn looped(&self, points: &[V3]) -> f32 {
        let runs: Vec<(V3, V3)> = points.windows(2).map(|s| (s[0], s[1])).filter(|(p, q)| dist(*p, *q) > 1.0).collect();
        let turned = |a: &(V3, V3), b: &(V3, V3)| if angle(sub(a.1, a.0), sub(b.1, b.0)) > 2.36 { dist(a.0, a.1).min(dist(b.0, b.1)) } else { 0.0 };
        let on_spot: f32 = runs.windows(2).map(|w| turned(&w[0], &w[1])).sum();
        let back: f32 = runs.windows(3).filter(|w| dist(w[1].0, w[1].1) < 6.0 * self.radius).map(|w| turned(&w[0], &w[2])).sum();
        let side = |p: V3, q: V3, r: V3| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
        let cross = |s: &(V3, V3), t: &(V3, V3)| side(s.0, s.1, t.0) * side(s.0, s.1, t.1) < 0.0 && side(t.0, t.1, s.0) * side(t.0, t.1, s.1) < 0.0;
        let crossings = (0..runs.len()).flat_map(|i| (i + 2..runs.len()).map(move |j| (i, j))).filter(|(i, j)| cross(&runs[*i], &runs[*j])).count();
        on_spot + back + CROSS_COST * crossings as f32
    }

    /// How much (mm) of the polyline runs back beside the way it came with more than one short piece between the two: what
    /// [`Laying::looped`] leaves out.
    fn back_in_steps(&self, points: &[V3]) -> f32 {
        let runs: Vec<V3> = points.windows(2).map(|s| sub(s[1], s[0])).filter(|d| length(*d) > 1.0).collect();
        let near = |i: usize, j: usize| runs[i + 1..j].iter().map(|d| length(*d)).sum::<f32>() < 6.0 * self.radius;
        let pairs = (0..runs.len()).flat_map(|i| (i + 3..runs.len()).map(move |j| (i, j)));
        pairs.filter(|(i, j)| near(*i, *j) && angle(runs[*i], runs[*j]) > 2.36).map(|(i, j)| length(runs[i]).min(length(runs[j]))).sum()
    }

    /// How much (mm) of it runs aslant between the hinge of a door, or the end of a sheath, where no device turns the
    /// cable, and the control point next to it.
    fn aslant_in(&self, points: &[V3], stops: &[Stop]) -> f32 {
        let (Some(first), Some(last)) = (stops.first(), stops.last()) else { return 0.0 };
        let up_to = |points: &[V3], stop: V3, i: usize| {
            if !self.door[i] && self.req.leave[i] != [0.0; 3] {
                return 0.0;
            }
            let far = nearest_along(points, stop);
            let n = (1..points.len()).find(|&n| grid::length(&points[..=n]) > far - 1.0).map_or(points.len(), |n| n + 1);
            // (By the hinge it runs out of the arc over it.)
            aslant(&points[usize::from(self.door[i]).min(n)..n], STEEP)
        };
        let back: Vec<V3> = points.iter().rev().copied().collect();
        up_to(points, first.at, 0) + up_to(&back, last.at, 1)
    }

    /// `best`, or bent tighter where that is clearly less of a loop ([`Laying::looped`]) and is no longer. A wire,
    /// which bends easily, is bent tighter against slants, too, a cable against those by the hinge of a door and to the
    /// end of its sheath: at right angles they are longer by as much as was cut off.
    fn tidier(&self, best: (Led, f32), a: V3, b: V3, stops: &[Stop], end: [bool; 2], beside: &[Beside]) -> (Led, f32) {
        let wire = self.req.kind == RouteKind::Wire;
        // (Those of a cable are short: they weigh twice.)
        let crooked = |points: &[V3]| if wire { self.crooked(points) } else { self.looped(points) + 2.0 * self.aslant_in(points, stops) };
        let was = crooked(&best.0.way.points);
        if was < LOOPED {
            return best;
        }
        let untidy = self.untidy(&best.0.way.points);
        // (Bent tighter, a cable loses all its slants.)
        let cut_off = if wire { was - self.looped(&best.0.way.points) } else { aslant(&best.0.way.points, STEEP) } / 2.0;
        let long = grid::length(&best.0.way.points) + cut_off + 2.0 * self.radius;
        let mut laid: Option<(f32, Led, f32)> = None;
        for radius in TIGHTER[..2].iter().map(|share| self.radius * share).filter(|radius| *radius < best.1) {
            // (No tighter than it takes: the next share only where it can be clearly better.)
            let least = LOOPED * self.radius / radius;
            if least >= laid.as_ref().map_or(was, |l| l.0 - LOOPED) {
                break;
            }
            let req = Request { turn: (self.space.cell * 0.5).max(radius), ..*self.req };
            let Some(led) = Laying { req: &req, radius, ..*self }.through(a, b, stops, end, beside) else { continue };
            let as_set = led.missed.len() <= best.0.missed.len() && led.beside == best.0.beside && (best.0.round || !led.round);
            let within = led.way.free <= best.0.way.free + cut_off + 4.0 * self.radius && grid::length(&led.way.points) <= long;
            let cost = crooked(&led.way.points) + least;
            let better = laid.as_ref().map_or(cost < was, |l| cost + LOOPED < l.0);
            // (Nor a thick cable in a loop instead of a slant.)
            let no_loop = wire || self.looped(&led.way.points) <= self.looped(&best.0.way.points) + 1.0;
            // (Nor where it only turns round in more steps.)
            let better = better && cost + self.back_in_steps(&led.way.points) < was + self.back_in_steps(&best.0.way.points);
            if as_set && within && better && no_loop && self.untidy(&led.way.points) < untidy {
                laid = Some((cost, led, radius));
            }
        }
        laid.map_or(best, |(_, led, radius)| (led, radius))
    }

    fn roomy_through(&self, a: V3, b: V3, stops: &[Stop], end: [bool; 2], beside: &[Beside]) -> Option<(Led, f32)> {
        let full = self.through(a, b, stops, end, beside);
        if full.is_none() && stops.is_empty() && !beside.is_empty() {
            return None;
        }
        let line: Vec<V3> = std::iter::once(a).chain(stops.iter().map(|s| s.at)).chain([b]).collect();
        let direct: f32 = line.windows(2).map(|s| square(s[0], s[1])).sum();
        // The way beside another route is as long as that one's.
        let direct = beside.iter().map(|l| l.length(a, b)).fold(direct, f32::max) + 4.0 * self.radius;
        let most = full.as_ref().map(|l| grid::length(&l.way.points));
        let round = full.as_ref().is_some_and(|l| l.round);
        // Aslant to a device only where bends down to half as wide have no room for right angles, either.
        let square = |f: &Led| {
            TIGHTER.iter().filter(|share| f.leans && **share >= 0.5).find_map(|share| {
                let radius = self.radius * share;
                let req = Request { turn: (self.space.cell * 0.5).max(radius), ..*self.req };
                let led = Laying { req: &req, radius, ..*self }.through(a, b, stops, end, beside)?;
                let as_set = led.missed == f.missed && led.beside == f.beside && !led.round && led.way.free <= f.way.free + FAR_OUTSIDE;
                let short = grid::length(&led.way.points) <= DETOUR * grid::length(&f.way.points);
                (as_set && short && !led.leans).then_some((led, radius))
            })
        };
        if !round && most.is_some_and(|l| l <= DETOUR * direct) {
            return full.map(|l| square(&l).unwrap_or((l, self.radius)));
        }
        // What the automatic routing lays may be as long as it takes through the cable ducts, but not
        // only for the room of a bend.
        let automatic = end[1] || stops.iter().any(|s| s.auto);
        let bare = full.as_ref().filter(|_| automatic && !round).map(|l| l.way.free + FAR_OUTSIDE);
        // Nor one beside another route where it is longer to run in the cable ducts.
        let in_ducts = full.as_ref().filter(|_| !beside.is_empty() && !round).map(|l| self.weighed(&l.way.points));
        let tighter = TIGHTER.iter().find_map(|share| {
            let radius = self.radius * share;
            let req = Request { turn: (self.space.cell * 0.5).max(radius), ..*self.req };
            let led = Laying { req: &req, radius, ..*self }.through(a, b, stops, end, beside)?;
            let better = most.map_or(stops.is_empty() || led.missed.len() < stops.len(), |l| l > DETOUR * grid::length(&led.way.points));
            if led.round && !round || bare.is_some_and(|free| led.way.free > free || led.missed.len() > full.as_ref().map_or(0, |f| f.missed.len())) {
                return None;
            }
            if in_ducts.is_some_and(|full| full <= self.weighed(&led.way.points)) {
                return None;
            }
            let direct = |f: &Led| round && !led.round && led.missed.len() <= f.missed.len() && grid::length(&led.way.points) < grid::length(&f.way.points);
            (better || full.as_ref().is_some_and(direct)).then_some((led, radius))
        });
        tighter.or_else(|| full.map(|l| if round { None } else { square(&l) }.unwrap_or((l, self.radius))))
    }

    /// The way from `a` to `b` through the network of the cable ducts and its bend radius, a tighter one where it has
    /// no room for its own within them.
    pub fn through_network(&self, a: V3, b: V3) -> Option<(super::grid::Way, f32)> {
        let ways = std::iter::once(1.0).chain(TIGHTER).filter_map(|share| {
            let radius = self.radius * share;
            let req = Request { turn: (self.space.cell * 0.5).max(radius), ..*self.req };
            let led = Laying { req: &req, radius, ..*self };
            let way = led.in_duct_network(a, b, [true; 2], [[0.0; 3]; 2])?;
            Some((self.space.way_along(way.points, &req), radius))
        });
        ways.reduce(|best, w| if w.0.free + FAR_OUTSIDE < best.0.free { w } else { best })
    }

    /// `best`, or bent tighter where that keeps what the automatic routing lays of it clearly
    /// better in the cable ducts, as without control points.
    pub fn into_ducts(&self, mut best: (Led, f32), a: V3, b: V3, stops: &[Stop], end: [bool; 2], beside: &[Beside]) -> (Led, f32) {
        if best.1 < self.radius || !(end[1] || stops.iter().any(|s| s.auto)) {
            return best;
        }
        let factor = self.automatic.free_factor;
        let cost = |l: &Led| grid::length(&l.way.points) + (factor - 1.0) * l.way.free;
        for share in TIGHTER {
            if best.0.way.free <= FAR_OUTSIDE {
                break;
            }
            let radius = self.radius * share;
            let req = Request { turn: (self.space.cell * 0.5).max(radius), ..*self.req };
            let Some(led) = (Laying { req: &req, radius, ..*self }).through(a, b, stops, end, beside) else { continue };
            let as_set = led.missed.len() <= best.0.missed.len() && led.beside == best.0.beside && !led.round;
            if as_set && led.way.free + FAR_OUTSIDE < best.0.way.free && cost(&led) < 0.8 * cost(&best.0) {
                best = (led, radius);
            }
        }
        best
    }

    /// [`Laying::core`], or that of the request `free` (its first end without a direction) where
    /// there is none or it is a long way round against that.
    pub fn core_or(&self, a: V3, b: V3, free: Option<&Request>) -> Option<(Led, f32)> {
        let straight = self.core(a, b);
        let Some(req) = free else { return straight };
        let long = |s: &(Led, f32), f: &(Led, f32)| grid::length(&s.0.way.points) > DETOUR * grid::length(&f.0.way.points) + 4.0 * self.radius;
        match (straight, Laying { req, ..*self }.core(a, b)) {
            (Some(s), Some(f)) if long(&s, &f) => Some(f),
            (s, f) => s.or(f),
        }
    }

    /// The way of a core from the end of its sheath at `a` to its connection point `b`, and the
    /// bend radius it is laid with. So short a one is bent tighter before the automatic
    /// routing leads it a long way round.
    pub fn core(&self, a: V3, b: V3) -> Option<(Led, f32)> {
        let slanted = super::grid::Space::axis_of(self.req.leave[0]).is_none();
        let mut least: Option<(Stretch, f32)> = None;
        for share in std::iter::once(1.0).chain(TIGHTER) {
            let radius = self.radius * share;
            let req = Request { turn: (self.space.cell * 0.5).max(radius), ..*self.req };
            let laying = Laying { req: &req, radius, ..*self };
            let mut ways = laying.stretches(a, b, false, [true; 2]);
            if slanted {
                ways.extend(laying.stretches(a, b, true, [true; 2]));
            }
            let Some(way) = ways.into_iter().min_by(|x, y| x.cost.total_cmp(&y.cost)) else { continue };
            // Tighter only where that is much shorter.
            let length = grid::length(&way.points);
            if least.as_ref().is_none_or(|l| grid::length(&l.0.points) > DETOUR * length) {
                least = Some((way, radius));
            }
            if length <= DETOUR * (square(a, b) + 4.0 * self.radius) {
                break;
            }
        }
        let Some((way, radius)) = least else { return self.best_through(a, b, &[], [false; 2], &[]) };
        // (The automatic routing leaves an end along the axes only.)
        let short = if slanted { None } else { self.shorter(a, b, [true; 2], std::slice::from_ref(&way)) };
        let (way, radius) = short.map_or((way, radius), |s| (s, self.radius));
        Some((Led { way: self.space.way_along(way.points, self.req), automatic: Vec::new(), missed: Vec::new(), tight: Vec::new(), beside: false, round: false, leans: false, detours: Vec::new() }, radius))
    }

    /// The ways from `p` to a point `q` between the walls of a cable duct, or from such a one,
    /// that run in the duct from the slot next to the other end.
    fn through_duct(&self, p: V3, q: V3, ends: [bool; 2]) -> Vec<Stretch> {
        let mut out = Vec::new();
        for (from, to, back) in [(p, q, false), (q, p, true)] {
            for ([before, behind], level) in self.space.duct_entries(from, to, self.req.half) {
                let ways = if back { self.stretches(before, from, false, [false, ends[1]]) } else { self.stretches(from, before, false, [ends[0], false]) };
                for way in ways {
                    for on in corners(behind, to, self.radius) {
                        let mut points = way.points.clone();
                        if back {
                            points.reverse();
                        }
                        points.push(behind);
                        points.extend(on);
                        points.push(to);
                        if back {
                            points.reverse();
                        }
                        // Along a wall of it only for the room of a bend.
                        let more = if level { 0.0 } else { SLANT_COST };
                        out.extend(self.checked(points, ends).map(|s| Stretch { cost: s.cost + more, ..s }));
                    }
                }
            }
        }
        out
    }

    /// The leg from `a` to `b` through its control points, stretches of it `beside` other
    /// routes; the automatic routing lays the stretches that ask for it and those that find no way
    /// (`end`: whether the last one runs slanted and whether that lays it). `None` where that finds
    /// none either, or where it has no control points and finds no place beside the other route.
    pub fn through(&self, a: V3, b: V3, stops: &[Stop], end: [bool; 2], beside: &[Beside]) -> Option<Led> {
        // Points that lie in something are left out, and those too near an end of the route
        // to come to from its way out.
        let free = |s: &&Stop| self.space.line_clear(&[s.at, add(s.at, [0.02, 0.02, 0.02])], [false; 2], self.req);
        let clear_of = |i: usize, s: &Stop| !beside_end(self.req, i, self.radius, s.at);
        let mut kept: Vec<Stop> = stops.iter().filter(free).filter(|s| clear_of(0, s) && clear_of(1, s)).copied().collect();
        let mut ways: Vec<Vec<Stretch>> = Vec::with_capacity(kept.len() + 1);
        let mut found_beside: Vec<usize> = Vec::new();
        while ways.len() <= kept.len() {
            let i = ways.len();
            let last = i == kept.len();
            let p = if i == 0 { a } else { kept[i - 1].at };
            let (q, [slant, auto]) = kept.get(i).map_or((b, end), |s| (s.at, [s.slant, s.auto]));
            let ends = [i == 0, last];
            let along = beside.iter().find(|b| i == kept.iter().filter(|s| s.number < b.before).count()).map(|l| self.beside_route(p, q, ends, l));
            if matches!(along, Some(Some(_))) {
                found_beside.push(i);
            }
            let mut found = match along.clone() {
                Some(Some(way)) => vec![way],
                Some(None) if stops.is_empty() => return None,
                _ => auto.then(|| self.automatic_on(p, q, ends, [[0.0; 3]; 2], self.by_ducts(ends))).flatten().map_or_else(|| self.stretches(p, q, slant, ends), |way| vec![way]),
            };
            let auto = auto && found.iter().any(|s| s.automatic);
            // Where one would run close beside the duct its point lies in: in that, too.
            if !slant && !auto && along.as_ref().is_none_or(|b| b.is_none()) && found.iter().any(|s| self.space.along_duct(&s.points) > 0.0) {
                found.extend(self.through_duct(p, q, ends));
            }
            if found.is_empty() {
                found.extend(self.automatic(p, q, ends));
            } else if !auto && along.is_none_or(|b| b.is_none()) {
                if let Some(short) = self.shorter(p, q, ends, &found) {
                    found = vec![short];
                }
            }
            if !found.is_empty() {
                ways.push(found);
            } else if last {
                // No way on from the last one: without it.
                kept.pop()?;
                ways.pop();
            } else {
                kept.remove(i);
            }
        }
        let missed: Vec<usize> = stops.iter().filter(|s| !kept.iter().any(|k| k.number == s.number)).map(|s| s.number).collect();
        // Asked for, and not beside another route.
        let asked = |i: usize| !found_beside.contains(&i) && kept.get(i).map_or(end[1], |s| s.auto);
        self.smooth(&mut ways, &asked);
        let mut steps = self.cheapest(&ways, &asked);
        // Still no room for the bend at a control point: with that room taken first.
        let short: Vec<usize> = (1..ways.len()).filter(|&i| steps[i].1).collect();
        if short.iter().any(|&i| asked(i - 1) || asked(i)) {
            let mut dearer = Vec::new();
            for &i in &short {
                for (k, at_end) in [(i - 1, true), (i, false)] {
                    if asked(k) {
                        // Not out of the cable ducts for that room, either, nor in a wall of them; one that leaves them is
                        // no better than that.
                        let channels = self.space.channels();
                        let walled = |s: &Stretch| super::bundles::along_walls(&channels, &s.points, self.req.half);
                        let least = ways[k].iter().map(|s| self.bare(&s.points)).fold(f32::INFINITY, f32::min);
                        let roomy = self.roomy(&ways[k][0].points, at_end, [k == 0, k + 1 == ways.len()]);
                        let most = roomy.iter().map(|(s, _)| walled(s)).fold(0.0, f32::max);
                        for (mut s, aslant) in roomy {
                            let outside = (self.bare(&s.points) - least).max(0.0);
                            let wall = if outside > 4.0 * self.radius { most } else { walled(&s) };
                            let more = aslant + OUT_COST * (outside + wall);
                            s.cost += more;
                            dearer.push((k, ways[k].len(), more));
                            ways[k].push(s);
                        }
                    }
                }
            }
            steps = self.cheapest(&ways, &asked);
            // Rather out of them than with no room.
            if short.iter().any(|&i| steps[i].1) {
                dearer.into_iter().for_each(|(k, n, more)| ways[k][n].cost -= more);
                steps = self.cheapest(&ways, &asked);
            }
        }
        let chosen: Vec<&Stretch> = ways.iter().zip(&steps).map(|(w, s)| &w[s.0]).collect();
        let leans = chosen.iter().any(|s| s.leans);
        let number = |i: usize| kept.get(i).map_or_else(|| stops.last().map_or(0, |s| s.number + 1), |s| s.number);
        let automatic = chosen.iter().enumerate().filter(|(i, s)| s.automatic && !asked(*i)).map(|(i, _)| number(i)).collect();
        let tight = (1..chosen.len()).filter(|&i| steps[i].1).map(|i| kept[i - 1].number).collect();
        let points = grid::simplify(chosen.iter().flat_map(|s| s.points.iter().copied()).collect());
        let far = |s: &Stretch| grid::length(&s.points) > DETOUR * (square(s.points[0], s.points[s.points.len() - 1]) + 4.0 * self.radius);
        // Or one of the automatic routing that turns back on the spot.
        let back = |s: &Stretch| s.automatic && s.points.windows(3).any(|p| angle(sub(p[1], p[0]), sub(p[2], p[1])) > 2.36);
        let round = chosen.iter().enumerate().any(|(i, s)| !found_beside.contains(&i) && !asked(i) && (far(s) || back(s)));
        // Or that turns back at a control point, where no bend has room.
        let round = round || chosen.windows(2).any(|w| turn_at(w[0], w[1]) > 2.36);
        // A short way there is, if only without the room its bends take.
        let short = |i: usize| {
            let (p, q) = (if i == 0 { a } else { kept[i - 1].at }, kept.get(i).map_or(b, |s| s.at));
            let slant = kept.get(i).map_or(end[0], |s| s.slant);
            let sharp = Laying { radius: 1.0, ..*self };
            ways[i].iter().any(|s| !s.automatic && !far(s)) || sharp.stretches(p, q, slant, [i == 0, i == kept.len()]).iter().any(|s| !far(s))
        };
        let round_about = |i: &usize| !found_beside.contains(i) && !asked(*i) && !chosen[*i].automatic && far(chosen[*i]) && short(*i);
        let detours = (0..chosen.len()).filter(round_about).map(number).collect();
        Some(Led { way: self.space.way_along(points, self.req), automatic, missed, tight, beside: !found_beside.is_empty(), round, leans, detours })
    }

    /// The rules the automatic routing lays a stretch by: through the cable ducts wherever they
    /// lead from and to the ends of the leg, from one control point to the next as set.
    fn by_ducts(&self, ends: [bool; 2]) -> &RoutingRules {
        if ends[0] || ends[1] { self.automatic } else { self.rules }
    }

    /// Whether the stretch `b` crosses the stretch `a` it goes on from, seen from the front.
    fn crosses(&self, a: &Stretch, b: &Stretch) -> bool {
        let side = |p: V3, q: V3, r: V3| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
        let last = a.points.len() - 1;
        a.points.windows(2).enumerate().any(|(i, s)| {
            b.points.windows(2).enumerate().any(|(j, t)| {
                (i + 1 < last || j > 0) && side(s[0], s[1], t[0]) * side(s[0], s[1], t[1]) < 0.0 && side(t[0], t[1], s[0]) * side(t[0], t[1], s[1]) < 0.0
            })
        })
    }

    /// Whether the stretch `b` runs back over the stretch `a` it goes on from right behind the control point between
    /// them, seen from the front. (Farther on it may lie in the cable duct it came through.)
    fn back_over(&self, a: &Stretch, b: &Stretch) -> bool {
        let flat = |q: &V3| [q[0], q[1], 0.0];
        let line: Vec<V3> = a.points.iter().map(flat).collect();
        let at = flat(&b.points[0]);
        let near = |v: V3| (self.radius..8.0 * self.radius).contains(&dist(v, at));
        b.points.windows(2).any(|s| {
            let (p, q) = (flat(&s[0]), flat(&s[1]));
            let n = (dist(p, q) / 5.0).ceil() as usize;
            (1..=n).map(|i| add(p, scale(sub(q, p), i as f32 / n as f32))).any(|v| near(v) && dist(nearest_on(&line, v), v) < self.req.half)
        })
    }

    /// How far the stretch `b` runs back beside the stretch `a` it goes on from.
    fn back_along(&self, a: &Stretch, b: &Stretch) -> f32 {
        let near = 2.0 * self.radius.max(self.req.half) + 1.0;
        let flat = |q: &V3| [q[0], q[1], 0.0];
        let line: Vec<V3> = a.points.iter().map(flat).collect();
        let mut run = 0.0;
        for s in b.points.windows(2) {
            let (p, q) = (flat(&s[0]), flat(&s[1]));
            let n = (dist(p, q) / 5.0).ceil().max(1.0);
            for i in 1..=n as usize {
                let at = add(p, scale(sub(q, p), i as f32 / n));
                if dist(nearest_on(&line, at), at) > near {
                    return (run - near).max(0.0);
                }
                run += dist(p, q) / n;
            }
        }
        (run - near).max(0.0)
    }

    /// The stretches `asked` for of the automatic routing leave the control points between them and
    /// the others, and come to them, in every direction they find a way in: which one their bends
    /// have room for there depends on the others ([`Laying::cheapest`]).
    fn smooth(&self, ways: &mut [Vec<Stretch>], asked: &dyn Fn(usize) -> bool) {
        let count = ways.len();
        for i in (0..count).filter(|&i| count > 1 && asked(i)) {
            let ends = [i == 0, i + 1 == count];
            let points = &ways[i][0].points;
            let (p, q) = (points[0], points[points.len() - 1]);
            // Up to the end of the leg as a wire without control points, straight on from the
            // stretch it goes on from.
            if ends[0] != ends[1] {
                let toward = |s: &Stretch| {
                    let n = s.points.len();
                    norm(if ends[1] { sub(s.points[n - 1], s.points[n - 2]) } else { sub(s.points[0], s.points[1]) })
                };
                let next = if ends[1] { i - 1 } else { i + 1 };
                let mut on: Vec<V3> = if ends[0] && asked(next) { vec![[0.0; 3]] } else { ways[next].iter().filter(|s| s.points.len() > 1).map(toward).collect() };
                on.dedup_by(|a, b| dist(*a, *b) < 0.01);
                // (From the hinge it comes a little aslant: straight down to the ducts from there.)
                let down = |d: V3| if d[2].abs() > 0.7 { [0.0, 0.0, d[2].signum()] } else { d };
                let into = |d: V3| self.in_duct_network(p, q, ends, if ends[1] { [down(d), [0.0; 3]] } else { [[0.0; 3], down(d)] });
                // (A control point it comes to from the front lies at the level it runs on in: it bends there.)
                // (One in front of the ducts lies where it comes straight out of them.)
                let other = |d: V3| if d == [0.0; 3] { into([0.0, 0.0, -1.0]) } else if d[2].abs() > 0.5 { into([0.0; 3]) } else { None };
                let through: Vec<Stretch> = on.into_iter().filter_map(|d| into(d).or_else(|| other(d))).collect();
                if !through.is_empty() {
                    ways[i] = through;
                    continue;
                }
            }
            let mut found = std::mem::take(&mut ways[i]);
            let points = &found[0].points;
            let long = DETOUR * (grid::length(points) + 4.0 * self.radius);
            let axes = (0..6).map(|k| std::array::from_fn(|a| if a == k / 2 { 1.0 - 2.0 * (k % 2) as f32 } else { 0.0 }));
            let ways_out = axes.flat_map(|d: V3| [(ends[0], [d, [0.0; 3]]), (ends[1], [[0.0; 3], d])]).filter(|w| !w.0);
            found.extend(ways_out.filter_map(|w| self.automatic_on(p, q, ends, w.1, self.by_ducts(ends))).filter(|s| grid::length(&s.points) <= long).collect::<Vec<_>>());
            // Where it takes no cable duct, one with two bends that is no longer is as good.
            if self.bare(&found[0].points) > 0.9 * grid::length(&found[0].points) {
                // (One with no room for its bends is no measure.)
                let shortest = found.iter().filter(|s| s.cost < UNFIT_COST).map(|s| grid::length(&s.points)).reduce(f32::min).map_or(long, |l| l + 4.0 * self.radius);
                found.extend(self.stretches(p, q, false, ends).into_iter().filter(|s| grid::length(&s.points) <= shortest));
            }
            found.extend(found.iter().filter_map(|s| self.neater(s, ends)).collect::<Vec<_>>());
            found.extend(found.iter().flat_map(|s| self.ramped(s, ends)).collect::<Vec<_>>());
            // Not out of the cable ducts for a shorter one.
            let least = found.iter().map(|s| self.bare(&s.points)).fold(f32::INFINITY, f32::min);
            // (Its bends at the control points count as those of the others do.)
            let most = if self.door == [false; 2] { f32::INFINITY } else { TIGHT_COST / 2.0 };
            for s in &mut found {
                (s.automatic, s.cost) = (false, s.cost + (self.untidy(&s.points) + leaning(&s.points, |s| self.bare(s) <= dist(s[0], s[1]) / 2.0)).min(most) + OUT_COST * (self.bare(&s.points) - least - 4.0 * self.radius).max(0.0));
            }
            found.dedup_by(|x, y| x.points == y.points);
            ways[i] = found;
        }
    }

    /// The stretch `s` the automatic routing found in its cells, without their steps and slants where it is clear
    /// without them; `None` where it has none.
    fn neater(&self, s: &Stretch, ends: [bool; 2]) -> Option<Stretch> {
        const ROUNDS: usize = 8;
        let cost = |points: &[V3]| self.cost(points) + self.untidy(points) + BEND_COST * saved_aslant(points).max(0.0);
        let bare = self.bare(&s.points) + self.radius;
        let mut best: Option<Stretch> = None;
        for _ in 0..ROUNDS {
            let points = best.as_ref().map_or(&s.points, |b| &b.points);
            let n = points.len();
            let cut = (0..n - 1).flat_map(|i| (i + 1..n).map(move |j| (i, j))).flat_map(|(i, j)| {
                corners(points[i], points[j], self.radius).into_iter().map(move |way| points[..=i].iter().copied().chain(way).chain(points[j..].iter().copied()).collect::<Vec<V3>>())
            });
            let mut lines: Vec<(f32, Vec<V3>)> = levelled(points).into_iter().chain(cut).map(grid::simplify).map(|line| (cost(&line), line)).collect();
            lines.sort_by(|a, b| a.0.total_cmp(&b.0));
            let was = cost(points);
            let fits = |line: Vec<V3>| self.checked(line, ends).filter(|s| self.bare(&s.points) <= bare);
            match lines.into_iter().take_while(|l| l.0 < was - 0.5).find_map(|l| fits(l.1)) {
                Some(b) => best = Some(b),
                None => break,
            }
        }
        best
    }

    /// Stretches between the ends of the one along `points` that leave its end (`at_end`: the last
    /// of them) straight for as long as a bend there takes, in every direction that is free, and what they cost more
    /// than others.
    fn roomy(&self, points: &[V3], at_end: bool, ends: [bool; 2]) -> Vec<(Stretch, f32)> {
        let (p, q) = (points[0], points[points.len() - 1]);
        let from = if at_end { q } else { p };
        let room = 2.0 * self.tangent(std::f32::consts::FRAC_PI_2) + 1.0;
        let axes = || (0..6).map(|k| -> V3 { std::array::from_fn(|a| if a == k / 2 { 1.0 - 2.0 * (k % 2) as f32 } else { 0.0 }) });
        // Straight on from there, or turned round in the cable duct: over to another lane of it, beside or below, and back on that.
        let on = axes().flat_map(|d| std::iter::once((d, d)).chain(axes().filter(move |e| ends[0] != ends[1] && dot(*e, d) == 0.0 && e[2] == 0.0).map(move |e| (d, e))));
        let found: Vec<(bool, Stretch)> = on.filter_map(|(d, e)| {
            let out = add(from, scale(d, room));
            if !self.space.line_clear(&[from, out], [false; 2], self.req) {
                return None;
            }
            let way = match (e == d, at_end) {
                (true, true) => self.automatic_on(p, out, ends, [[0.0; 3], d], self.by_ducts(ends)),
                (true, false) => self.automatic_on(out, q, ends, [d, [0.0; 3]], self.by_ducts(ends)),
                (false, _) if !self.space.in_channel(out, self.req) => None,
                (false, true) => self.in_duct_network(p, out, ends, [[0.0; 3], e]),
                (false, false) => self.in_duct_network(out, q, ends, [e, [0.0; 3]]),
            }?;
            let line = way.points.into_iter();
            let line = grid::simplify(if at_end { line.chain([q]).collect() } else { std::iter::once(p).chain(line).collect() });
            let turns = line.windows(3).any(|w| angle(sub(w[1], w[0]), sub(w[2], w[1])) > 2.36);
            (!turns).then_some((e != d, Stretch { cost: way.cost + room, points: line, automatic: false, leans: way.leans }))
        })
        .collect();
        // Aslant between the cells of the search, seen from the front, where the network of the cable ducts leads there, too.
        let square = found.iter().any(|(square, _)| *square);
        let leans = |s: &Stretch| aslant(&s.points.iter().map(|q| [q[0], q[1], 0.0]).collect::<Vec<V3>>(), 0.0) > 0.0;
        let more = |own: bool, s: &Stretch| if square && !own && leans(s) { ASLANT_COST } else { 0.0 };
        found.into_iter().map(|(own, s)| (more(own, &s), s)).map(|(aslant, s)| (s, aslant)).collect()
    }

    /// The stretch `s` with a slant up to its level, or down from it, at the control points it
    /// begins and ends at (not at `ends`, those of the leg), where the bends on both sides of a
    /// step there may have no room.
    fn ramped(&self, s: &Stretch, ends: [bool; 2]) -> Vec<Stretch> {
        let ramp = |points: &[V3]| {
            let (p, q, next) = (points[0], *points.get(1)?, *points.get(2)?);
            let (h, on) = (dist(p, q), dist(q, next));
            let run = h.max(1.1 * (h * self.radius).sqrt());
            let to = add(q, scale(sub(next, q), (run / on).min(1.0)));
            (h < 4.0 * self.radius && on > 1e-3).then(|| grid::simplify([p, to].into_iter().chain(points[2..].iter().copied()).collect()))
        };
        let at_start = |points: &[V3]| if ends[0] { None } else { ramp(points) };
        let at_end = |points: &[V3]| {
            let back: Vec<V3> = points.iter().rev().copied().collect();
            let on = if ends[1] { None } else { ramp(&back) };
            on.map(|v| v.into_iter().rev().collect::<Vec<V3>>())
        };
        let one = at_start(&s.points);
        let both = one.as_ref().and_then(|p| at_end(p));
        [one, at_end(&s.points), both].into_iter().flatten().filter(|p| p.len() > 1).filter_map(|p| self.checked(p, ends)).collect()
    }

    /// The stretch from `a` to `b` (`ends`: these are the ends of the leg) beside the route
    /// `leader`: over to it, along it on the nearest lane that is free, and off it. `None` where
    /// it finds no stretch to run along.
    fn beside_route(&self, a: V3, b: V3, ends: [bool; 2], leader: &Beside) -> Option<Stretch> {
        let half = leader.half;
        let mut line = grid::simplify(leader.line.clone());
        if line.len() < 2 {
            return None;
        }
        let out = |i: usize, q: V3| if ends[i] { self.leads(i, q, q, false)[0].last().copied().unwrap_or(q) } else { q };
        let (from, to) = (leader.from.unwrap_or_else(|| out(0, a)), leader.to.unwrap_or_else(|| out(1, b)));
        if nearest_along(&line, from) > nearest_along(&line, to) {
            line.reverse();
        }
        // Over to it where it runs nearest, or farther on where that is no way back.
        let places = |set: Option<V3>, q: V3, ahead: bool| -> Vec<(V3, f32)> { std::iter::once((q, 0.0)).chain(self.goes_over(&line, q, ahead).filter(|_| set.is_none()).map(|(d, left)| (d, left.max(FARTHER_COST)))).collect() };
        let (starts, goals) = (places(leader.from, from, true), places(leader.to, to, false));
        let first = norm(sub(line[1], line[0]));
        // Aside along the surface the route runs along, and away from it.
        let away = if first[2].abs() < 0.7 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
        let away = norm(sub(away, scale(first, dot(away, first))));
        let side = cross(first, away);
        let pitch = half + self.req.half + LAID_GAP;
        let leave_out = if leader.from.is_some() || leader.to.is_some() { SET_COST } else { APART_COST };
        let set = [leader.from.is_some(), leader.to.is_some()];
        let auto = [0, 1].map(|i| leader.auto[i] && set[i]);
        let open = [0, 1].map(|i| leader.auto[i] && !set[i] && ends[i] && !self.door[i]);
        let mut lanes: Vec<(f32, f32, usize, Lane)> = Vec::new();
        // The places it goes over at and leaves at, each with each: on the other route itself,
        // a lane may come nearer to an end of this one where that comes past it again.
        let on = |(q, more): (V3, f32)| (nearest_on(&line, q), more);
        let places: Vec<_> = starts.iter().flat_map(|s| goals.iter().map(move |g| (on(*s), on(*g)))).collect();
        // Where it lies beside the other one already (behind the hinge of a door): it stays on that side.
        let near = |q: V3| Some((q, nearest_on(&line, q))).filter(|(q, on)| (1.0..pitch * (RINGS + 1) as f32).contains(&dist(*q, *on)));
        let lies = [near(a).filter(|_| self.door[0]), near(b).filter(|_| self.door[1])];
        let changes = |l: &Lane| lies.iter().flatten().map(|(q, on)| 0.5 * (1.0 - dot(norm(sub(*q, *on)), norm(sub(nearest_on(&l.shared, *q), *on))))).sum::<f32>();
        // First as it comes over the hinge beside it: so all that follow one stay apart as they are on the door.
        let across = |d: V3, along: V3| sub(d, scale(along, dot(d, along)));
        let back: Vec<V3> = line.iter().rev().copied().collect();
        let mut asides: Vec<(V3, f32)> = Vec::new();
        for (q, on) in lies.iter().flatten() {
            let aside = if dist(*on, line[0]) < dist(*on, back[0]) {
                Some(across(sub(*q, *on), first))
            } else {
                offset(&back, across(sub(*q, *on), norm(sub(back[1], back[0])))).map(|l| across(sub(l[l.len() - 1], line[0]), first))
            };
            asides.extend(aside.map(|d| (d, 0.0)));
        }
        for ring in 1..=RINGS {
            for (u, v, more) in [(1.0, 0.0, 0.0), (-1.0, 0.0, 0.0), (0.0, 1.0, 1.0), (1.0, 1.0, 2.0), (-1.0, 1.0, 2.0), (0.0, -1.0, 3.0), (1.0, -1.0, 4.0), (-1.0, -1.0, 4.0)] {
                asides.push((scale(add(scale(side, u), scale(away, v)), pitch * ring as f32), more + FARTHER_COST * ring as f32));
            }
        }
        for (aside, more) in asides {
            for (n, &((from, x), (to, y))) in places.iter().enumerate() {
                if let Some(lane) = self.lane((from, to), &line, aside).map(|l| Lane { leave_out, auto, ..l }) {
                    // In the cable ducts the other one runs in, too: beside them where there is no room.
                    let with = self.space.in_ducts(&between(&line, nearest_along(&line, from), nearest_along(&line, to))).min(lane.free);
                    let out = (with - self.space.in_ducts(&lane.shared) - 0.05 * lane.free).max(0.0);
                    let more = more + x + y + OUT_COST * out + SIDE_COST * changes(&lane);
                    lanes.push((more + lane.at_least(a, b), more, n, lane));
                }
            }
        }
        // The most promising first, until none left can be better or enough are compared:
        // some for each of the places, a short lane may look better than it is.
        lanes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<(f32, Vec<V3>)> = None;
        let mut on = None;
        let mut found = vec![0; places.len()];
        for (k, (least, more, n, lane)) in lanes.iter().enumerate() {
            if best.as_ref().is_some_and(|b| *least >= b.0) {
                break;
            }
            if found[*n] == LANES {
                continue;
            }
            if let Some((cost, points)) = self.on_lane((a, b), ends, lane) {
                found[*n] += 1;
                if best.as_ref().is_none_or(|b| cost + more < b.0) {
                    (best, on) = (Some((cost + more, points)), Some(k));
                }
            }
        }
        // (On the lane chosen only: too slow to compare them.)
        let asked = open.contains(&true) || auto.contains(&true);
        let far = best.as_ref().is_some_and(|b| self.bare(&b.1) > FAR_OUTSIDE);
        if let Some(k) = on.filter(|_| asked || far && self.ducts.is_some()) {
            let (_, more, _, lane) = lanes.swap_remove(k);
            let anew = self.on_lane((a, b), ends, &Lane { open, neat: true, ..lane }).map(|(cost, points)| (cost + more, points));
            // (Not asked for: the one of both that lies better, but not so much longer that it would be bent tighter instead.)
            let direct = square(a, b).max(leader.length(a, b)) + 4.0 * self.radius;
            let better = |w: &[V3], b: &[V3]| self.lies(w) < self.lies(b) && grid::length(w) <= DETOUR * direct.max(grid::length(b));
            best = anew.filter(|w| asked || best.as_ref().is_none_or(|b| better(&w.1, &b.1))).or(best);
        }
        // In a cable duct with no lane left: with the others in it.
        let best = best.or_else(|| self.lane((nearest_on(&line, from), nearest_on(&line, to)), &line, [0.0; 3]).and_then(|l| self.on_lane((a, b), ends, &l)));
        best.map(|(cost, points)| Stretch { points, cost, automatic: false, leans: false })
    }

    /// Where a route from `q` goes over to `line` best: no way back along it to where it runs
    /// nearest to `q`; and what it costs to leave out the loop it makes up to there, if it does.
    /// `ahead`: it runs along it from there to the end of `line`, otherwise it comes along it
    /// from the start of `line`.
    fn goes_over(&self, line: &[V3], q: V3, ahead: bool) -> Option<(V3, f32)> {
        let total = grid::length(line);
        let n = (total / PIECE).ceil().max(1.0) as usize;
        let (nearest, own) = (nearest_on(line, q), nearest_along(line, q));
        let cost = |k: usize| {
            let s = total * k as f32 / n as f32;
            let at = between(line, s, total).first().copied()?;
            let left = LOOP_COST * ((s - own).abs() - dist(nearest, at)).max(0.0);
            Some((APART_COST * dist(at, q) + left + if ahead { total - s } else { s }, at, left))
        };
        (0..n).filter_map(cost).min_by(|a, b| a.0.total_cmp(&b.0)).map(|c| (c.1, c.2))
    }

    /// The lane `aside` of `line` where it is free, for a route that leaves its ends
    /// through `out`.
    fn lane(&self, out: (V3, V3), line: &[V3], aside: V3) -> Option<Lane> {
        let lane = offset(line, aside)?;
        // The longest stretch of the lane that is free between where both ends lie nearest.
        // (Looked for there only: the route may come past them again farther on, nearer to the
        // lane than it is there.)
        let (total, whole) = (grid::length(&lane), grid::length(line));
        let near = |q: V3| {
            let (s, reach) = (nearest_along(line, q) / whole * total, (total - whole).abs() + 4.0 * length(aside) + PIECE);
            let start = (s - reach).max(0.0);
            start + nearest_along(&between(&lane, start, (s + reach).min(total)), q)
        };
        let (s0, s1) = (near(out.0), near(out.1));
        let n = (total / PIECE).ceil().max(1.0) as usize;
        let step = total / n as f32;
        let mut run: Option<(f32, f32)> = None;
        let mut open: Option<f32> = None;
        for k in 0..=n {
            let s = k as f32 * step;
            let piece = (k < n && s + step > s0 && s < s1).then(|| between(&lane, s, s + step));
            let clear = piece.is_some_and(|p| self.space.line_clear(&p, [false; 2], self.req) && self.beside(&p).is_some());
            match (clear, open) {
                (true, None) => open = Some(s.max(s0)),
                (false, Some(o)) => {
                    let end = s.min(s1);
                    if run.is_none_or(|(x, y)| end - o > y - x) {
                        run = Some((o, end));
                    }
                    open = None;
                }
                _ => {}
            }
        }
        let wanted = s1 - s0;
        let (s0, s1) = run?;
        (s1 - s0 >= 2.0 * self.radius + 10.0).then(|| Lane { shared: between(&lane, s0, s1), free: s1 - s0, apart: (wanted - (s1 - s0)).max(0.0), leave_out: APART_COST, auto: [false; 2], open: [false; 2], neat: false })
    }

    /// The way from `a` to `b` on the lane, with its cost.
    fn on_lane(&self, (a, b): (V3, V3), ends: [bool; 2], lane: &Lane) -> Option<(f32, Vec<V3>)> {
        let Lane { shared, free, apart, leave_out, auto, open, neat } = lane;
        let room = free - 2.0 * self.radius - 10.0;
        let (cost_in, start, cut_in) = self.join(0, a, (ends[0], auto[0], open[0], *neat), shared, room)?;
        let back: Vec<V3> = shared.iter().rev().copied().collect();
        let (cost_out, end, cut_out) = self.join(1, b, (ends[1], auto[1], open[1], *neat), &back, room - cut_in)?;
        let middle = between(shared, cut_in, free - cut_out);
        let points = grid::simplify(start.into_iter().chain(middle).chain(end.into_iter().rev()).collect());
        let shared_cost = self.beside(&points)?;
        // Inside the corners of the other one the lane has less room for bends than that.
        let tight = if self.bends_fit(&points, [None; 2]) { 0.0 } else { TIGHT_COST };
        Some((cost_in + cost_out + free + shared_cost + tight + leave_out * apart + APART_COST * (cut_in + cut_out), points))
    }

    /// From the end `i` of the stretch at `q` (`end`: the end of the leg; `auto`: the automatic
    /// routing lays it; `open`: [`Lane::open`]; `neat`: [`Lane::neat`]) onto `lane` (which
    /// leads on from there): the way, its cost, and how far along the lane it joins it (at
    /// most `room`).
    fn join(&self, i: usize, q: V3, (end, auto, open, neat): (bool, bool, bool, bool), lane: &[V3], room: f32) -> Option<(f32, Vec<V3>, f32)> {
        let step = (self.radius * 0.75).max(8.0);
        let mut best: Option<(f32, Vec<V3>, f32)> = None;
        for k in 0..JOINS {
            let cut = step * k as f32;
            if cut > room.max(0.0) {
                break;
            }
            let at = between(lane, cut, grid::length(lane));
            let on = Stretch { points: at.clone(), cost: 0.0, automatic: false, leans: false };
            for slant in [false, true] {
                let least = dist(q, at[0]) + APART_COST * cut + if slant { SLANT_COST } else { 0.0 };
                if best.as_ref().is_some_and(|b| least >= b.0 + APART_COST * b.2) {
                    continue;
                }
                let ways = if i == 0 { self.stretches(q, at[0], slant, [end, false]) } else { self.stretches(at[0], q, slant, [false, end]) };
                for mut way in ways {
                    if i == 1 {
                        way.points.reverse();
                    }
                    let joint = self.joint(&way, &on, None).0;
                    let cost = way.cost + joint + if slant { SLANT_COST } else { 0.0 };
                    let better = |b: &(f32, Vec<V3>, f32)| cost + APART_COST * cut < b.0 + APART_COST * b.2;
                    if joint < TIGHT_COST && best.as_ref().is_none_or(better) {
                        best = Some((cost, way.points, cut));
                    }
                }
            }
        }
        // No way in right angles or slanted, or a long one in front of the devices though
        // there is a cable duct: the automatic routing brings it there.
        let bare = best.as_ref().map_or(f32::INFINITY, |b| self.bare(&b.1));
        if bare <= FAR_OUTSIDE && !auto && !open {
            return best;
        }
        let beside = grid::length(lane);
        // (Longer only as far as the automatic routing would go for what then runs in the ducts.)
        let length = |w: &(f32, Vec<V3>, f32)| grid::length(&w.1) + beside - w.2;
        // (With the rest of the lane: two that only join it at different places are the same way.)
        let weighed = |w: &(f32, Vec<V3>, f32)| self.weighed(&grid::simplify(w.1.iter().chain(&between(lane, w.2, beside)[1..]).copied().collect()));
        let direct = best.clone();
        let as_short = |w: &(f32, Vec<V3>, f32)| auto || direct.as_ref().is_none_or(|b| 2.0 * self.bare(&w.1) < bare && length(w) < LONGER_IN_DUCTS * (grid::length(&b.1) + beside) || weighed(w) < weighed(b));
        // Asked for, or a long way in front of the devices: as a wire without control points, straight on from where the lane begins.
        if (auto || open || neat && bare > FAR_OUTSIDE) && end {
            // (A little before that where its bend has no room there, or it runs into another one.)
            let mut best: Option<(f32, Vec<V3>, f32)> = None;
            // (Or where it comes into the cable ducts.)
            let farther = if auto || open { Vec::new() } else { self.duct_starts(lane) };
            let most = if auto || open { DETOUR } else { self.automatic.free_factor };
            for cut in (0..JOINS).map(|k| 0.5 * step * k as f32).chain(farther).filter(|cut| *cut <= room.max(0.0)) {
                let at = between(lane, cut, beside);
                // (From a slanted stretch any way: the cable ducts lead on at right angles.)
                let on = Some(norm(sub(at[0], at[1]))).filter(|on| auto || open || on.iter().any(|v| v.abs() > 0.98)).unwrap_or_default();
                let way = if i == 0 { self.in_ducts_round(q, at[0], [true, false], [[0.0; 3], on], most) } else { self.in_ducts_round(at[0], q, [false, true], [on, [0.0; 3]], most) };
                if let Some(mut way) = way {
                    if i == 1 {
                        way.points.reverse();
                    }
                    let clear = self.beside(&way.points) == Some(0.0);
                    // Not with less room for its bends than straight on: aslant to the device it would be bent tighter for hardly less outside.
                    let bent = grid::simplify(way.points.iter().chain(at.get(1)).copied().collect());
                    let roomy = self.bends_fit(&bent, [None; 2]) && !(way.leans && self.bare(&way.points) + FAR_OUTSIDE > bare);
                    if !(auto || open || direct.is_none() || roomy) {
                        continue;
                    }
                    if clear || best.is_none() {
                        best = Some((way.cost, way.points, cut));
                    }
                    if clear {
                        break;
                    }
                }
            }
            if let Some(way) = best.filter(|w| open || as_short(w)) {
                return Some(way);
            }
        }
        if bare <= FAR_OUTSIDE && !auto {
            return best;
        }
        // (Asked for, through the cable ducts wherever they lead on.)
        let laid = |on: V3| {
            let ends = if i == 0 { [end, false] } else { [false, end] };
            let (from, to) = if i == 0 { (q, on) } else { (on, q) };
            self.automatic_on(from, to, ends, [[0.0; 3]; 2], if auto { self.by_ducts(ends) } else { self.rules })
        };
        // Where the way to the beginning of the lane comes to it before: not beside it up to there and back again.
        let met = laid(lane[0]).filter(|_| auto).and_then(|mut way| {
            if i == 1 {
                way.points.reverse();
            }
            let total = grid::length(&way.points);
            let first = (0..).map(|k| k as f32 * PIECE / 2.0).take_while(|s| *s < total).filter_map(|s| between(&way.points, s, s).first().copied()).find(|q| dist(nearest_on(lane, *q), *q) < MET + self.radius)?;
            Some(nearest_along(lane, first)).filter(|s| *s > 2.0 * self.radius && *s < room.min(0.5 * beside))
        });
        // Onto it as every other way: with room for the bend there, not out to it and back
        // again beside itself.
        let onto = |cut: f32| {
            let on = Stretch { points: between(lane, cut, beside), cost: 0.0, automatic: false, leans: false };
            // (No bend where it begins on the lane already.)
            let joint = |way: &Stretch| if way.points.len() < 2 { 0.0 } else { self.joint(way, &on, None).0 };
            let turned = |mut way: Stretch| {
                if i == 1 {
                    way.points.reverse();
                }
                way
            };
            // How it lies together with the lane it leads onto.
            let untidy = |way: &Stretch| self.untidy(&grid::simplify(way.points.iter().chain(on.points.get(1)).copied().collect()));
            let raw = laid(on.points[0])?;
            let way = turned(Stretch { automatic: false, ..raw.clone() });
            let (at, slants) = (joint(&way), if neat { untidy(&way) } else { 0.0 });
            // Without its slants where that looks better: not where it turns back there.
            let neat = if slants > 0.0 && at < TIGHT_COST { self.neater(&raw, if i == 0 { [end, false] } else { [false, end] }) } else { None };
            let neat = neat.map(turned).map(|n| (joint(&n), untidy(&n), n)).filter(|n| n.0 < TIGHT_COST && n.1 < slants);
            let (at, slants, way) = neat.unwrap_or((at, slants, way));
            Some(((way.cost + at + slants, way.points, cut), at < TIGHT_COST))
        };
        // Where the lane begins, or where it comes into the cable ducts; farther on where
        // there is no room at either.
        let turns_back = |w: &(f32, Vec<V3>, f32)| {
            let (on, n) = (between(lane, w.2, beside), w.1.len());
            angle(sub(w.1[n - 1], w.1[n - 2]), sub(on[1], on[0])) > 2.36
        };
        // (What it leaves out of the lane it need not run.)
        let cheaper = |x: &(f32, Vec<V3>, f32), y: &(f32, Vec<V3>, f32)| (x.0 + (APART_COST - 1.0) * x.2).total_cmp(&(y.0 + (APART_COST - 1.0) * y.2));
        let starts = if met.is_some() { Vec::new() } else { self.duct_starts(lane) };
        let least = met.unwrap_or(0.0);
        let (fit, tight): (Vec<_>, Vec<_>) = std::iter::once(least).chain(starts).filter(|cut| *cut <= room.clamp(least, least + step * JOINS as f32)).filter_map(onto).partition(|w| w.1);
        let on = (1..JOINS).map(|k| least + step * k as f32).take_while(|cut| *cut <= room);
        let way = fit.into_iter().map(|w| w.0).min_by(cheaper);
        let way = way.or_else(|| on.filter_map(onto).find(|w| w.1).map(|w| w.0));
        // Back the way it came: it turns round on another lane of the cable duct, rather than a long way back in front of the devices.
        let way = if end && way.as_ref().is_none_or(|w| self.bare(&w.1) > FAR_OUTSIDE) {
            // (A little before the place asked for where there is no room for it.)
            let mut cuts = (0..if auto { JOINS } else { 1 }).map(|k| step * k as f32).take_while(|cut| *cut <= room.max(0.0));
            let turned = cuts.find_map(|cut| self.turned_round(i, q, &between(lane, cut, beside)).map(|way| (way.cost, way.points, cut)));
            let turned = turned.filter(|t| way.as_ref().is_none_or(|w| self.bare(&t.1) + FAR_OUTSIDE < self.bare(&w.1)));
            way.into_iter().chain(turned).min_by(|a, b| weighed(a).total_cmp(&weighed(b)))
        } else {
            way
        };
        let way = way.or_else(|| tight.into_iter().map(|w| w.0).filter(|w| best.is_none() || !turns_back(w)).min_by(cheaper));
        let way = way.filter(as_short).map(|(cost, points, cut)| (cost + if best.is_none() { TIGHT_COST } else { 0.0 } + if auto && end && self.ducts.is_some() { ASLANT_COST } else { 0.0 }, points, cut));
        // (Straight across the enclosure only where no lane is reached through the ducts.)
        way.or_else(|| best.map(|(cost, points, cut)| (cost + if auto && bare > FAR_OUTSIDE { TIGHT_COST } else { 0.0 }, points, cut)))
    }

    /// The way from the end `i` of the leg at `q` to where `lane` begins in a cable duct (to it, seen from the lane), for one
    /// that comes back along the duct there: straight on from the lane, and over to another lane of the duct.
    fn turned_round(&self, i: usize, q: V3, lane: &[V3]) -> Option<Stretch> {
        let (at, on) = (*lane.first()?, norm(sub(*lane.first()?, *lane.get(1)?)));
        // (Level, where the lane climbs a little on its way along the duct.)
        let on = if on[2].abs() < 0.2 { norm([on[0], on[1], 0.0]) } else { return None };
        let least = 2.0 * self.tangent(std::f32::consts::FRAC_PI_2) + 0.5;
        let out = add(at, scale(on, least));
        // (Behind or in front of itself only where there is no room at a side.)
        let aside = [[on[1], on[0], 0.0], [-on[1], -on[0], 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0]];
        let ways = aside.into_iter().filter(|e| dot(*e, on).abs() < 0.02).filter_map(|e| {
            let over = add(out, scale(e, least));
            let clear = [out, over].into_iter().all(|p| self.space.in_channel(p, self.req)) && self.space.line_clear(&[at, out, over], [false; 2], self.req);
            let back = scale(on, -1.0);
            let mut way = if !clear { None } else if i == 0 { self.in_duct_network(q, over, [true, false], [[0.0; 3], back]) } else { self.in_duct_network(over, q, [false, true], [back, [0.0; 3]]) }?;
            if i == 1 {
                way.points.reverse();
            }
            way.points.extend([out, at]);
            // (On the side where it does not cross the lane on its way back.)
            let whole = grid::simplify(way.points.iter().chain(&lane[1..]).copied().collect());
            Some((self.lies(&whole) + SLANT_COST * e[2].abs(), Stretch { cost: way.cost + 2.0 * least + SLANT_COST * e[2].abs(), ..way }))
        });
        ways.min_by(|a, b| a.0.total_cmp(&b.0)).map(|w| w.1)
    }

    /// How far along `lane`, which begins outside of the cable ducts, it comes into one, and
    /// where it runs along that behind its next corner.
    fn duct_starts(&self, lane: &[V3]) -> Vec<f32> {
        let inside = |s: f32| between(lane, s, s).first().is_some_and(|q| self.space.in_channel(*q, self.req));
        let n = (grid::length(lane) / PIECE) as usize;
        let Some(into) = (1..=n).map(|k| k as f32 * PIECE).find(|s| inside(*s)).filter(|_| !inside(0.0)) else { return Vec::new() };
        let corners = lane.windows(2).scan(0.0, |s, p| {
            *s += dist(p[0], p[1]);
            Some(*s)
        });
        let along = corners.filter(|s| *s > into).map(|s| s + self.radius);
        std::iter::once(into).chain(along.take(2)).collect()
    }
}

/// The way `line` in right angles without its steps aside shorter than `least`: what runs on
/// behind one is moved in line with what comes before it, or before it where that is its end.
/// `ends`: those of the leg, which it leaves as it does. `within`: how much of a way runs in the
/// cable ducts, which that does not lead it out of.
fn unjogged(line: Vec<V3>, least: f32, ends: [bool; 2], within: &dyn Fn(&[V3]) -> f32) -> Vec<V3> {
    let mut line = grid::simplify(line);
    for end in ends {
        // Aside right where it goes on from a place on its way: on in line with that.
        // (Not the first piece of a way that only comes into the middle of the duct behind it.)
        let on = line.len() > 3 && dist(line[1], line[2]) < least && dot(sub(line[1], line[0]), sub(line[3], line[2])) > 0.0;
        if !end && line.len() > 3 && !on && dist(line[0], line[1]) < least {
            let k = if (line[1][0] - line[0][0]).abs() > (line[1][1] - line[0][1]).abs() { 0 } else { 1 };
            line[2][k] = line[0][k];
            line.remove(1);
        }
        line.reverse();
    }
    let mut kept = 1;
    while let Some(i) = (kept..line.len().saturating_sub(2)).find(|&i| dist(line[i], line[i + 1]) < least && dot(sub(line[i], line[i - 1]), sub(line[i + 2], line[i + 1])) > 0.0) {
        let before = line.clone();
        let k = if (line[i + 1][0] - line[i][0]).abs() > (line[i + 1][1] - line[i][1]).abs() { 0 } else { 1 };
        if i + 2 < line.len() - 1 {
            let to = line[i][k];
            line[i + 1][k] = to;
            line[i + 2][k] = to;
        } else if i > 1 {
            let to = line[i + 1][k];
            line[i][k] = to;
            line[i - 1][k] = to;
        } else {
            break;
        }
        line = grid::simplify(line);
        if within(&line) < within(&before) - 2.0 * least {
            (line, kept) = (before, i + 1);
        }
    }
    line
}

/// The corners of the ways from `p` to `q` in right angles with two bends at most. An
/// offset too small for two bends of `radius` leans one of the other stretches.
fn corners(p: V3, q: V3, radius: f32) -> Vec<Vec<V3>> {
    let d = sub(q, p);
    let axes: Vec<usize> = (0..3).filter(|&k| d[k].abs() > 0.05).collect();
    let step = |from: V3, ks: &[usize], share: f32| {
        let mut v = from;
        for &k in ks {
            v[k] += d[k] * share;
        }
        v
    };
    let mut out: Vec<Vec<V3>> = Vec::new();
    // Every order of the stretches, each of them along the axes of its group.
    let mut groups: Vec<Vec<Vec<usize>>> = Vec::new();
    match axes[..] {
        [] | [_] => groups.push(vec![axes.clone()]),
        [a, b] => groups.extend([vec![vec![a], vec![b]], vec![vec![b], vec![a]]]),
        [a, b, c] => groups.extend([[a, b, c], [a, c, b], [b, a, c], [b, c, a], [c, a, b], [c, b, a]].map(|o| o.iter().map(|&k| vec![k]).collect())),
        _ => {}
    }
    let small = |k: usize| d[k].abs() < 2.0 * radius + 1.0;
    for &k in axes.iter().filter(|&&k| small(k)) {
        let rest: Vec<usize> = axes.iter().copied().filter(|&x| x != k).collect();
        let leans = |on: &[usize]| length(on.iter().fold([0.0; 3], |mut v, &x| { v[x] = d[x]; v })) * panel::MOST_LEAN >= d[k].abs();
        match rest[..] {
            [a] if leans(&[a]) => groups.push(vec![vec![a, k]]),
            [a, b] => {
                for (first, second) in [(a, b), (b, a)] {
                    if leans(&[first]) {
                        groups.push(vec![vec![first, k], vec![second]]);
                    }
                    if leans(&[second]) {
                        groups.push(vec![vec![first], vec![second, k]]);
                    }
                    if small(second) && leans(&[first]) && d[first].abs() * panel::MOST_LEAN >= d[second].abs() {
                        groups.push(vec![vec![first, second, k]]);
                    }
                }
            }
            _ => {}
        }
    }
    for g in groups {
        let mut at = p;
        let mut way = Vec::new();
        for ks in &g[..g.len() - 1] {
            at = step(at, ks, 1.0);
            way.push(at);
        }
        if !out.contains(&way) {
            out.push(way);
        }
    }
    // Part of the way, across, and on: past something in the way of both corners. A third
    // offset too small for bends leans the stretch across.
    let mut across: Vec<(usize, Vec<usize>)> = Vec::new();
    match axes[..] {
        [a, b] => across.extend([(a, vec![b]), (b, vec![a])]),
        [a, b, c] => {
            for (along, over, k) in [(a, b, c), (a, c, b), (b, a, c), (b, c, a), (c, a, b), (c, b, a)] {
                if small(k) && d[over].abs() * panel::MOST_LEAN >= d[k].abs() {
                    across.push((along, vec![over, k]));
                }
            }
        }
        _ => {}
    }
    for (along, over) in across {
        for share in 1..8 {
            let first = step(p, &[along], share as f32 / 8.0);
            out.push(vec![first, step(first, &over, 1.0)]);
        }
    }
    out
}

/// The point of the polyline nearest to `q`.
pub(super) fn nearest_on(line: &[V3], q: V3) -> V3 {
    let s = nearest_along(line, q);
    // (A line without length is a point.)
    between(line, s, s).first().or(line.first()).copied().unwrap_or(q)
}

/// The place on the polyline where a route set to go over to it or to leave it at `q` does so. Has it moved away from
/// there and comes past in two passes close together, that is where the route runs along more of it.
pub(super) fn joined_at(line: &[V3], q: V3, joint: Option<Joint>) -> V3 {
    let on = nearest_on(line, q);
    let far = dist(on, q);
    if far < PASSES {
        return on;
    }
    let mut passes = line.windows(2).map(|s| nearest_on(s, q)).filter(|p| dist(*p, q) < far + PASSES);
    if joint == Some(Joint::To) { passes.next_back() } else { passes.next() }.unwrap_or(on)
}

/// How far apart (mm) two passes of a route in one cable duct may lie.
const PASSES: f32 = 10.0;

/// How far along the polyline it comes nearest to `q`.
fn nearest_along(line: &[V3], q: V3) -> f32 {
    let mut best = (f32::INFINITY, 0.0);
    let mut before = 0.0;
    for s in line.windows(2) {
        let ab = sub(s[1], s[0]);
        let l2 = dot(ab, ab);
        let t = if l2 <= f32::EPSILON { 0.0 } else { (dot(sub(q, s[0]), ab) / l2).clamp(0.0, 1.0) };
        let d = dist(q, add(s[0], scale(ab, t)));
        if d < best.0 - 1e-3 {
            best = (d, before + t * l2.sqrt());
        }
        before += l2.sqrt();
    }
    best.1
}

/// The part of the polyline from `s0` to `s1` along it.
fn between(line: &[V3], s0: f32, s1: f32) -> Vec<V3> {
    let mut out: Vec<V3> = Vec::new();
    let mut before = 0.0;
    for s in line.windows(2) {
        let l = dist(s[0], s[1]);
        let (a, b) = ((s0 - before).max(0.0), (s1 - before).min(l));
        if l > 1e-6 && a <= b {
            let at = |x: f32| add(s[0], scale(sub(s[1], s[0]), x / l));
            for q in [at(a), at(b)] {
                if out.last().is_none_or(|p| dist(*p, q) > 1e-3) {
                    out.push(q);
                }
            }
        }
        before += l;
    }
    if out.len() == 1 {
        out.push(out[0]);
    }
    out
}

/// The polyline beside `line`: `aside` of its first stretch, turned with it round its
/// corners so that it stays as far from it. `None` where it turns back in itself.
fn offset(line: &[V3], aside: V3) -> Option<Vec<V3>> {
    let mut o = aside;
    let mut out = vec![add(line[0], o)];
    for w in line.windows(3) {
        let (u, v) = (norm(sub(w[1], w[0])), norm(sub(w[2], w[1])));
        let n = cross(u, v);
        if length(n) < 1e-3 {
            out.push(add(w[1], o));
            continue;
        }
        if dot(u, v) < -0.8 {
            return None;
        }
        let n = norm(n);
        let (l1, l2) = (cross(n, u), cross(n, v));
        let (a, c) = (dot(o, l1), dot(o, n));
        let corner = add(scale(add(l1, l2), a / (1.0 + dot(l1, l2))), scale(n, c));
        out.push(add(w[1], corner));
        o = add(scale(l2, a), scale(n, c));
    }
    out.push(add(line[line.len() - 1], o));
    // Inside a corner with short stretches the lane would run back: cut short there.
    let mut lane = vec![out[0]];
    for (k, q) in out.iter().enumerate().skip(1) {
        if dot(sub(*q, out[k - 1]), sub(line[k], line[k - 1])) > 0.0 {
            lane.push(*q);
        }
    }
    (lane.len() >= 2).then_some(lane)
}

// ---------------------------------------------------------------------- editing

/// How the route `key` of `routing` is laid by hand; `None`: by the automatic routing.
pub fn hand_of(prj: &Project, routing: &Routing, key: &str) -> Option<Hand> {
    if !prj.layout.lays_by_hand() {
        return None;
    }
    hands(&prj.layout, &|k| routing.item(k).is_some()).remove(key)
}

/// The control point where a route passes `q` (layout coordinates): on the surface nearest
/// to it, lifted off it as far as `q` lies in front of where the route would lie there
/// (`half` thick; no farther than `snap` from there: it lies on it).
pub fn point_at(prj: &Project, k: usize, q: V3, half: f32, snap: f32) -> ControlPoint {
    let e = &prj.layout.enclosures[k];
    let q = sub(q, panel::positions(&prj.layout)[k]);
    lifted(prj, e, q, on_surface(e, q), half, snap)
}

/// The control point on the way of a route laid already, where it is: on the face nearest to
/// it, not in a slot of a cable duct whose wall it runs along.
fn on_way(prj: &Project, k: usize, q: V3, half: f32) -> ControlPoint {
    let e = &prj.layout.enclosures[k];
    let q = sub(q, panel::positions(&prj.layout)[k]);
    lifted(prj, e, q, before_face(e, q), half, 0.0)
}

/// `p` on a face at `q` (enclosure coordinates) as far off it as [`point_at`] says.
fn lifted(prj: &Project, e: &Enclosure, q: V3, mut p: ControlPoint, half: f32, snap: f32) -> ControlPoint {
    if let Some(Surface::Face(face)) = p.on {
        let v = panel::point_on_face(e, face, q);
        let lift = v[2] - rest_depth(e, face, v[0], v[1], half, prj.layout.routing.clearance.max(0.0));
        p.at[2] = if lift <= snap { 0.0 } else { lift };
    }
    p
}

/// The route `key`: one that has a way, or one between two places in the layout the automatic
/// routing found none for.
fn known<'a>(routing: &'a Routing, key: &str) -> Result<&'a RoutedItem, String> {
    let placed = |i: &&RoutedItem| if i.routed() { laid(i) } else { i.ends.iter().all(|e| e.point.is_some()) };
    routing.item(key).filter(placed).ok_or_else(|| tr_fmt!("No routed wire, cable or tube {}", key))
}

/// [`known`], and it has a way.
fn routed<'a>(routing: &'a Routing, key: &str) -> Result<&'a RoutedItem, String> {
    routing.item(key).filter(|i| i.routed() && !i.points.is_empty()).ok_or_else(|| tr_fmt!("No routed wire, cable or tube {}", key))
}

/// Keeps how the routes laid by hand run now, before one of them is changed: the others stay there
/// ([`crate::model::routing3d::RouteRule::way`]). `routing` may be older than the change of one of them: its way there is left out.
pub fn remember(prj: &mut Project, routing: &Routing) {
    keep_ways(prj, routing, true);
}

/// [`remember`] for the routes that have no way kept yet, with a change that lays none of them.
pub fn remember_new(prj: &mut Project, routing: &Routing) {
    keep_ways(prj, routing, false);
}

fn keep_ways(prj: &mut Project, routing: &Routing, anew: bool) {
    if !prj.layout.lays_by_hand() {
        return;
    }
    let ways: std::collections::HashMap<&str, &HandWay> = routing.hand_ways().collect();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut kept: Vec<(usize, HandWay)> = Vec::new();
    for (n, r) in prj.layout.route_rules.iter().enumerate().filter(|(_, r)| r.lays()) {
        let Some(key) = r.route().map(|k| k.to_string()).filter(|k| seen.insert(k.clone())) else { continue };
        if !anew && r.way.as_ref().is_some_and(|w| w.laid_by == r.laying()) {
            continue;
        }
        kept.extend(ways.get(key.as_str()).filter(|w| r.way.as_ref() != Some(**w) && w.laid_by == r.laying()).map(|w| (n, (*w).clone())));
    }
    // (The layout is written only where there is something to keep.)
    for (n, way) in kept {
        prj.layout.route_rules[n].way = Some(way);
    }
}

/// The route `key`, laid as before again, runs as it did then, too.
pub fn lie_as(prj: &mut Project, key: &str, way: Option<&HandWay>) {
    let rule = prj.layout.route_rules.iter_mut().find(|r| r.lays() && r.route().is_some_and(|k| *k == *key));
    if let Some((r, way)) = rule.zip(way).filter(|(r, w)| r.laying() == w.laid_by) {
        r.way = Some(way.clone());
    }
}

/// Two ways through the same places.
pub(super) fn same_way(a: &[V3], b: &[V3]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| dist(*p, *q) < SAME)
}

/// A leg kept ([`remember`]) still joins its ends `ends`, clear of everything and as far in the cable ducts as it did.
pub(super) fn still_lies(space: &Space, leg: &HandLeg, origin: V3, ends: [V3; 2], req: &Request) -> bool {
    let points: Vec<V3> = leg.points.iter().map(|q| add(*q, origin)).collect();
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return false };
    points.len() > 1
        && dist(*first, ends[0]) < SAME
        && dist(*last, ends[1]) < SAME
        && (space.line_clear(&points, [true; 2], req) || space.still_free(&points, req))
        && space.way_along(points, req).free < leg.free + 1.0
}

/// It has a way, if only on a door.
fn laid(it: &RoutedItem) -> bool {
    !it.points.is_empty() || it.ends[0].door.as_ref().is_some_and(|d| d.stays)
}

/// The route can be led through `point`: one between two devices on one leaf of a door stays on
/// that.
fn takes(it: &RoutedItem, point: &ControlPoint) -> Result<(), String> {
    if it.ends[0].door.as_ref().is_some_and(|d| d.stays) && !point.on_door() {
        return Err(tr_fmt!("{} stays on the door: set its control points there", it.label));
    }
    Ok(())
}

/// [`routed`], or a wire between two devices on one leaf of a door.
pub(super) fn led<'a>(routing: &'a Routing, key: &str) -> Result<&'a RoutedItem, String> {
    routing.item(key).filter(|i| i.routed() && laid(i)).ok_or_else(|| tr_fmt!("No routed wire, cable or tube {}", key))
}

/// Where a route is to lie in the cable ducts ([`stack`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// Under all others, over all others.
    Bottom,
    Top,
    /// Under or over the route of this key.
    Under(String),
    Over(String),
    /// With all routes nothing is set for.
    Automatic,
}

/// The layer of the route `key` in the cable ducts ([`RouteControl::layer`]).
pub fn layer(layout: &Layout, key: &str) -> i32 {
    control(layout, key).map_or(0, |c| c.layer)
}

/// The route `key` has a stretch whose place in the cable ducts can be set: all of it, or those the
/// automatic routing lays ([`Hand::is_open`]).
pub fn stacks(layout: &Layout, key: &str) -> bool {
    !in_space(layout, key) || hands(layout, &|_| true).get(key).is_some_and(|h| (0..=h.points.len()).any(|n| h.is_open(n)))
}

/// Puts the route `key` where it is to lie in the cable ducts and returns its layer.
pub fn stack(prj: &mut Project, routing: &Routing, key: &str, place: &Place) -> Result<i32, String> {
    routed(routing, key)?;
    if *place != Place::Automatic && !stacks(&prj.layout, key) {
        return Err(tr_fmt!("{} is laid by hand: its control points say where it lies in the cable ducts", key));
    }
    let others = || prj.layout.controls.iter().filter(|c| c.key != key).map(|c| c.layer).chain([0]);
    let beside = |other: &str| match routed(routing, other) {
        Ok(_) if other == key => Err(tr("A route cannot lie under or over itself").to_string()),
        Ok(_) => Ok(layer(&prj.layout, other)),
        Err(e) => Err(e),
    };
    let to = match place {
        Place::Bottom => others().min().unwrap_or(0) - 1,
        Place::Top => others().max().unwrap_or(0) + 1,
        Place::Under(other) => beside(other)? - 1,
        Place::Over(other) => beside(other)? + 1,
        Place::Automatic => 0,
    };
    if to != 0 {
        prj.edit_control(key, |c| c.layer = to);
    } else if layer(&prj.layout, key) != 0 {
        prj.edit_control(key, |c| c.layer = 0);
    }
    Ok(to)
}

/// The corners of the polyline that make its shape: without them it would run more than
/// `off` mm elsewhere.
fn main_corners(line: &[V3], off: f32) -> Vec<V3> {
    let (Some(a), Some(b)) = (line.first(), line.last()) else { return Vec::new() };
    let far = |q: V3| grid::dist_to_segment(q, *a, *b);
    match (1..line.len().saturating_sub(1)).max_by(|i, j| far(line[*i]).total_cmp(&far(line[*j]))) {
        Some(i) if far(line[i]) > off => {
            let mut v = main_corners(&line[..=i], off);
            v.pop();
            v.extend(main_corners(&line[i..], off));
            v
        }
        _ => vec![*a, *b],
    }
}

/// How far (mm) the cells of the grid put a run beside the end it comes to, at most.
const IN_LINE: f32 = 4.0;

/// The control points that lead a route the way `it` runs: at its corners, but those of the
/// ways out of its ends and those it bends round at anyway (over the wall of a cable duct).
fn points_along(prj: &Project, it: &RoutedItem) -> (Vec<ControlPoint>, bool) {
    let (points, slant, _) = points_and_ends(prj, it);
    (points, slant)
}

/// [`points_along`], and how many corners beside its start and its end are left out.
fn points_and_ends(prj: &Project, it: &RoutedItem) -> (Vec<ControlPoint>, bool, [usize; 2]) {
    let pos = panel::positions(&prj.layout);
    let mut out: Vec<ControlPoint> = Vec::new();
    // How far the stretch from the last one kept runs in right angles and aslant.
    let mut runs = [0.0; 2];
    let mut left_out = [0; 2];
    let ends = it.whole_ends(&prj.layout, &pos);
    let near = (1.5 * it.bend_radius + 10.0).max(2.5 * it.bend_radius);
    // (Nor those beside the wall where it goes through a passage into the next enclosure: the one in it leads it there.)
    let passages: Vec<panel::Passage> = it.enclosures.iter().flat_map(|k| panel::passages(&prj.layout, &pos, *k)).collect();
    let wide = 2.0 * it.bend_radius + 10.0;
    let passes = |q: V3| passages.iter().any(|x| (1.0..wide).contains(&(q[0] - x.at[0]).abs()) && (q[1] - x.at[1]).abs() < x.half[0] + wide);
    // In line with the ends: there is no room for the bends of a small step to them.
    let in_line = |v: f32, k: usize| ends.iter().flatten().map(|e| e[k]).find(|e| (e - v).abs() < IN_LINE).unwrap_or(v);
    // The corner of the way `line` on a door just before the hinge, where its tip `i` of `points` is: it says how
    // high it crosses it, and is kept where there is room for the bends of the step to it.
    let at_hinge = |line: &[V3], points: &[V3], i: usize| -> Option<V3> {
        let (q, beside) = (points[i], if i == 0 { points.get(1)? } else { points.get(i - 1)? });
        let level = |c: &&V3| (c[1] - q[1]).abs() < 0.5;
        let c = if i == 0 { line.iter().take_while(level).last()? } else { line.iter().rev().take_while(level).last()? };
        let tip = (i == 0 || i + 1 == points.len()) && !ends.iter().flatten().any(|e| dist(*e, if i == 0 { line[0] } else { line[line.len() - 1] }) < 0.5);
        (tip && (c[0] - q[0]).abs() > 0.5 && (beside[1] - q[1]).abs() >= 2.0 * it.bend_radius).then_some([c[0], c[1], q[2]])
    };
    for way in it.ways(&prj.layout, &pos) {
        let Some(first) = way.leg.or(it.enclosures.first().copied()).or(way.door.map(|d| d.0)) else { continue };
        // (Seen from the front of a door: behind a device or in front of it leads it no other way.)
        let level = way.door.and(way.points.last()).map(|q| q[2]);
        let seen: Vec<V3> = way.points.iter().map(|q| [q[0], q[1], level.unwrap_or(q[2])]).collect();
        let points = main_corners(&grid::simplify(seen), 1.25 * it.bend_radius + 2.0);
        for (i, q) in points.iter().enumerate() {
            if i > 0 && !passes(*q) && !passes(points[i - 1]) {
                let at = |i: usize| way.door.and_then(|_| at_hinge(&way.points, &points, i)).unwrap_or(points[i]);
                let d = sub(at(i), at(i - 1));
                runs[usize::from((0..3).filter(|&k| d[k].abs() > 0.5).count() > 1)] += length(d);
            }
            // (Where it comes to the hinge of a door up or down says how high it crosses it.)
            let corner = way.door.and_then(|_| at_hinge(&way.points, &points, i));
            let q = corner.as_ref().unwrap_or(q);
            let tip = corner.is_none() && (i == 0 || i + 1 == points.len());
            let beside = if i == 0 { points.get(1) } else { points.get(i - 1) };
            let crosses = way.door.is_some() && beside.is_some_and(|b| (b[1] - q[1]).abs() > 2.0 * near);
            // (Nor on a door straight in front of an end, where it comes out of that.)
            let before = |e: V3| way.door.is_some() && (e[0] - q[0]).hypot(e[1] - q[1]) < 1.0;
            if tip && !crosses || passes(*q) || ends.iter().flatten().any(|e| dist(*e, *q) < near || before(*e)) {
                if !tip {
                    left_out[usize::from(!out.is_empty())] += 1;
                }
                continue;
            }
            let point = match way.door {
                Some((k, _)) => on_door(&prj.layout.enclosures[k], sub(*q, pos[k])),
                None => on_way(prj, super::controls::enclosure_at(prj, &pos, first, *q), std::array::from_fn(|k| in_line(q[k], k)), it.diameter / 2.0),
            };
            out.push(ControlPoint { slant: runs[1] > runs[0], ..point });
            runs = [0.0; 2];
            left_out[1] = 0;
        }
    }
    (out, runs[1] > runs[0], left_out)
}

/// The control point on the door of `e` in front of or behind `q` (enclosure coordinates, door
/// closed).
fn on_door(e: &Enclosure, q: V3) -> ControlPoint {
    let v = panel::point_on_face(e, Face::Door, q);
    // (Beside the door there is nothing to lie on.)
    ControlPoint { enclosure: e.id, at: [v[0].clamp(0.0, e.width), v[1].clamp(0.0, e.height), 0.0], on: Some(Surface::Face(Face::Door)), ..Default::default() }
}

/// The control point in the slot of the wall `side` (0 or 1) of the cable duct `d` on the door
/// of `e`, `along` mm from its start: a route is led along the door by points on it.
pub fn in_door_duct(e: &Enclosure, d: &PanelItem, side: u8, along: f32) -> ControlPoint {
    let along = slot_near(d.w.max(d.h), along);
    let across = if side == 0 { 0.0 } else { d.w.min(d.h) };
    let (x, y) = if d.w >= d.h { (along, across) } else { (across, along) };
    ControlPoint { enclosure: e.id, at: [d.x + x, d.y + y, 0.0], on: Some(Surface::Face(Face::Door)), ..Default::default() }
}

/// The control point on the door of the enclosure `k` at `q` (layout coordinates, door closed):
/// in the slot of a cable duct where it lies at one of its walls, otherwise on the grid.
pub fn door_point(prj: &Project, k: usize, q: V3) -> ControlPoint {
    let e = &prj.layout.enclosures[k];
    let p = on_door(e, sub(q, panel::positions(&prj.layout)[k]));
    let ducts = e.items.iter().filter(|i| i.kind == ItemKind::Duct && i.face == Face::Door && !e.is_room());
    let walls = ducts.flat_map(|d| {
        let (along, across) = if d.w >= d.h { (p.at[0] - d.x, p.at[1] - d.y) } else { (p.at[1] - d.y, p.at[0] - d.x) };
        [(0u8, 0.0), (1, d.w.min(d.h))].into_iter().filter(move |_| (0.0..=d.w.max(d.h)).contains(&along)).map(move |(side, wall)| ((across - wall).abs(), d, side, along))
    });
    match walls.filter(|w| w.0 <= DUCT_WALL).min_by(|a, b| a.0.total_cmp(&b.0)) {
        Some((_, d, side, along)) => in_door_duct(e, d, side, along),
        None => on_grid(prj, p, [true; 2]),
    }
}

/// Makes the points that lead the route now its own: those it took over from a route that
/// is gone, or, where it follows another one, points along the way it runs. The routes that
/// took them over with it follow it. Returns whether anything changed.
pub fn settle(prj: &mut Project, routing: &Routing, key: &str) -> bool {
    remember(prj, routing);
    let Some(hand) = hand_of(prj, routing, key) else { return false };
    if hand.leader.is_none() && !hand.inherited {
        return false;
    }
    let (points, end) = match (&hand.leader, routing.item(key).filter(|i| i.routed())) {
        (Some(_), Some(it)) => {
            let (points, slant) = points_along(prj, it);
            (points, [slant, false])
        }
        _ => (hand.points.clone(), [hand.slant_end, hand.auto_end]),
    };
    if hand.inherited {
        let with: Vec<String> = hands(&prj.layout, &|k| routing.item(k).is_some()).into_iter().filter(|(_, h)| h.leader.as_deref() == Some(key)).map(|(k, _)| k).collect();
        for k in with {
            prj.edit_control(&k, |c| c.follow = Some(key.into()));
        }
    }
    prj.edit_control(key, |c| (c.points, [c.slant_end, c.auto_end], c.follow, c.then) = (without_joints(points), end, None, Vec::new()));
    true
}

/// [`settle`] for a new control point on the way of the route `key`: one laid by the automatic
/// routing gets points along it too, so that it stays where it is but at the new one.
fn keep_way(prj: &mut Project, routing: &Routing, key: &str) -> bool {
    if control(&prj.layout, key).is_some_and(|c| !c.points.is_empty() || c.follow.is_some()) {
        return settle(prj, routing, key);
    }
    let Ok(it) = led(routing, key) else { return false };
    let (points, slant_end) = points_along(prj, it);
    if points.is_empty() {
        return false;
    }
    prj.edit_control(key, |c| (c.points, c.slant_end, c.auto_end) = (points, slant_end, false));
    true
}

/// Puts `point` into the route `key` before number `index`, among points that keep the way it
/// had (`kept`): those beside it with no room for two bends between them go. Returns its
/// number.
fn insert_among(prj: &mut Project, routing: &Routing, key: &str, index: usize, point: ControlPoint, kept: &[ControlPoint], left_out: [usize; 2]) -> Result<usize, String> {
    let it = known(routing, key)?;
    let half = it.diameter / 2.0;
    let at = shown_at(prj, &point, half);
    let points = control(&prj.layout, key).map_or(Vec::new(), |c| c.points);
    let index = index.min(points.len());
    let close = |p: &&ControlPoint| kept.contains(p) && at.zip(shown_at(prj, p, half)).is_some_and(|(a, b)| dist(a, b) < 2.0 * it.bend_radius);
    let from = index - points[..index].iter().rev().take_while(close).count();
    let to = index + points[index..].iter().take_while(close).count();
    let gone = [index - from, to - index];
    let last = to == points.len();
    prj.edit_control(key, |c| drop(c.points.drain(from..to)));
    let n = insert(prj, routing, key, from, point)?;
    let again = |side: usize| left_out[side] > 0 && left_out[side] + gone[side] > 1;
    if n == 0 && again(0) || last && again(1) {
        prj.edit_control(key, |c| {
            if n == 0 && again(0) {
                (c.points[n].slant, c.points[n].auto) = (false, true);
            }
            if last && again(1) {
                (c.slant_end, c.auto_end) = (false, true);
            }
        });
    }
    Ok(n)
}

fn without_joints(mut points: Vec<ControlPoint>) -> Vec<ControlPoint> {
    points.iter_mut().for_each(|p| p.joint = None);
    points
}

/// The route `key` follows another one only between control points of its own: a new one
/// before number `index` lies before or after that stretch, not on it.
pub(super) fn beside_joints(layout: &Layout, key: &str, index: usize) -> bool {
    let Some(c) = control(layout, key).filter(|c| c.joined()) else { return false };
    let stretches = joint_stretches(&c.points).into_iter().flatten().max().map_or(0, |k| k + 1);
    (0..stretches).all(|k| c.joint_in(k, Joint::From).is_some_and(|n| index <= n) || c.joint_in(k, Joint::To).is_some_and(|n| index > n))
}

/// Lets the route `key` go over to the route of its stretch `stretch` beside another one (`joint`: or leave it) where
/// that one comes nearest to `point`; without one at the place nearest to its own end. The control points before and
/// after are its own.
pub fn join(prj: &mut Project, routing: &Routing, key: &str, joint: Joint, point: Option<ControlPoint>, stretch: usize) -> Result<(), String> {
    remember(prj, routing);
    let it = led(routing, key)?;
    let mut c = control(&prj.layout, key).filter(|c| c.follow.is_some()).ok_or_else(|| tr_fmt!("{} follows no other route", key))?;
    if stretch > c.then.len() {
        return Err(tr_fmt!("Route {} has no stretch {} beside another route", key, stretch + 1));
    }
    // (Its place there is what tells it from the stretch before.)
    if stretch > 0 && joint == Joint::From && point.is_none() {
        return Err(tr("A further stretch beside another route needs the place where it goes over to it (from)").to_string());
    }
    // (And where it leaves it, what tells it from the stretch after.)
    if stretch < c.then.len() && joint == Joint::To && point.is_none() {
        let beside = c.leaders().nth(stretch).map(|l| l.to_string()).unwrap_or_default();
        return Err(tr_fmt!("{} runs beside {} up to its end: set where it leaves it first", key, beside));
    }
    if !c.joined() {
        // What led it where the other route is gone.
        c.points.clear();
        (c.slant_end, c.auto_end) = (false, false);
    }
    let at = c.joint_in(stretch, joint);
    match (point, at) {
        (Some(p), at) => {
            takes(it, &p)?;
            let p = ControlPoint { joint: Some(joint), slant: false, ..p };
            match (at, joint) {
                (Some(n), _) => c.points[n] = p,
                (None, Joint::From) => c.points.insert(c.joint_in(stretch, Joint::To).unwrap_or(0), p),
                (None, Joint::To) => {
                    let n = c.joint_in(stretch, Joint::From).map_or(0, |n| n + 1);
                    c.points.insert(n, p);
                    // On from there the automatic routing leads it.
                    c.auto_end |= n + 1 == c.points.len() && !c.slant_end;
                }
            }
            prj.edit_control(key, |own| *own = c);
        }
        (None, Some(n)) => {
            prj.edit_control(key, |own| *own = c);
            super::controls::remove_control(prj, key, Some(n))?;
        }
        (None, None) => prj.edit_control(key, |own| *own = c),
    }
    prj.layout.frozen.retain(|f| f.key != key);
    Ok(())
}

/// The control points of its own the route `key` had (`own`) before it was let follow others lead it to where it goes
/// over to them, between them and on from where it leaves them; those where it runs beside another one are gone. A slot
/// by the device at an end is its way into the cable ducts and stays where it follows in one.
pub fn keep_own(prj: &mut Project, routing: &Routing, key: &str, own: &RouteControl) {
    let Some(c) = control(&prj.layout, key).filter(|c| c.joined()) else { return };
    let Some(ends) = routing.item(key).filter(|i| i.routed()).and_then(|i| i.whole_ends(&prj.layout, &panel::positions(&prj.layout))) else { return };
    let placed = |points: &[ControlPoint], joints: bool| -> Vec<(ControlPoint, V3)> {
        points.iter().filter(|p| p.joint.is_some() == joints).filter_map(|p| Some((*p, shown_at(prj, p, 0.0)?))).collect()
    };
    let (kept, joints) = (placed(&own.points, false), placed(&c.points, true));
    let on = |k: &(ControlPoint, V3), what: fn(&Enclosure, &ControlPoint) -> bool| prj.layout.enclosures.iter().any(|e| e.id == k.0.enclosure && what(e, &k.0));
    let (slots, ducts) = (|k: &(ControlPoint, V3)| on(k, in_slot), |k: &(ControlPoint, V3)| on(k, over_duct));
    // (One slot alone belongs to the nearer end.)
    let near = |i: usize| square(ends[0], kept[i].1) <= square(kept[i].1, ends[1]);
    let first = kept.iter().position(slots).filter(|_| joints.first().is_some_and(|j| j.0.joint == Some(Joint::From) && ducts(j)));
    let last = kept.iter().rposition(slots).filter(|_| joints.last().is_some_and(|j| j.0.joint == Some(Joint::To) && ducts(j)));
    let from = first.filter(|i| last != Some(*i) || near(*i)).map_or(0, |i| i + 1);
    let to = last.filter(|i| *i >= from).unwrap_or(kept.len());
    let among = [from.checked_sub(1).map_or(ends[0], |i| kept[i].1), kept.get(to).map_or(ends[1], |k| k.1)];
    let [before, after] = [&kept[..from], &kept[to..]].map(|own| own.iter().map(|k| k.0).collect::<Vec<_>>());
    let points = [before, in_one_way(among, &kept[from..to], &joints), after].concat();
    let end = [own.slant_end, own.auto_end].map(|on| on && points.last().is_some_and(|p| p.joint != Some(Joint::From)));
    prj.edit_control(key, |c| (c.points, [c.slant_end, c.auto_end]) = (points, end));
}

/// Whether the control point lies in a slot of a cable duct.
fn in_slot(e: &Enclosure, p: &ControlPoint) -> bool {
    matches!(p.on, Some(Surface::Duct(..))) || in_door_wall(&e.items, p).is_some()
}

/// Whether the control point lies on its face where a cable duct is.
fn over_duct(e: &Enclosure, p: &ControlPoint) -> bool {
    let Some(Surface::Face(face)) = p.on else { return false };
    let over = |d: &PanelItem| (d.x..=d.x + d.w).contains(&p.at[0]) && (d.y..=d.y + d.h).contains(&p.at[1]);
    e.items.iter().any(|i| i.kind == ItemKind::Duct && i.face == face && over(i))
}

/// The `joints` of a route among its `own` points, both in their order, so that the way from end to end past all of
/// them is the shortest; without the own points between a joint where it goes over to another route and the one where
/// it leaves that. In doubt a point stays.
fn in_one_way([start, end]: [V3; 2], own: &[(ControlPoint, V3)], joints: &[(ControlPoint, V3)]) -> Vec<ControlPoint> {
    // Beside another route behind the first `n` joints.
    let beside = |n: usize| match n.checked_sub(1) {
        Some(last) => joints[last].0.joint == Some(Joint::From),
        None => joints.first().is_some_and(|j| j.0.joint == Some(Joint::To)),
    };
    // The shortest way past the first points and joints of a number each, which ends at one of its own (0) or a joint (1).
    type Way = (f32, V3, Vec<ControlPoint>);
    let mut ways: BTreeMap<[usize; 2], [Option<Way>; 2]> = BTreeMap::from([([0, 0], [Some((0.0, start, Vec::new())), None])]);
    for i in 0..=own.len() {
        for n in 0..=joints.len() {
            let on = |from: Option<[usize; 2]>, (p, at): &(ControlPoint, V3), gone: bool| {
                let before = ways.get(&from?)?.iter().flatten().map(|w| (w.0 + square(w.1, *at), w));
                let (length, way) = before.min_by(|a, b| a.0.total_cmp(&b.0))?;
                let points = way.2.iter().copied().chain((!gone).then_some(*p)).collect();
                Some((length + if gone { 1.0 } else { 0.0 }, *at, points))
            };
            let next = [
                i.checked_sub(1).and_then(|k| on(Some([k, n]), &own[k], beside(n))),
                n.checked_sub(1).and_then(|k| on(Some([i, k]), &joints[k], false)),
            ];
            if [i, n] != [0, 0] {
                ways.insert([i, n], next);
            }
        }
    }
    let last = ways.remove(&[own.len(), joints.len()]).into_iter().flatten().flatten();
    last.min_by(|a, b| (a.0 + square(a.1, end)).total_cmp(&(b.0 + square(b.1, end)))).map(|w| w.2).unwrap_or_default()
}

/// The sheath of the cable `key` ends at `point` at its end `end` (0 or 1) from now on: its
/// cores run on one by one. `None`: they part at the device again.
pub fn strip(prj: &mut Project, routing: &Routing, key: &str, end: usize, point: Option<ControlPoint>) -> Result<(), String> {
    remember(prj, routing);
    let it = known(routing, key)?;
    if it.kind != RouteKind::Cable {
        return Err(tr_fmt!("{} is no cable: only cables have a sheath", key));
    }
    let set = control(&prj.layout, key).is_some_and(|c| c.strip[end].is_some());
    if point.is_some() && !set && !parts_at(it, end) {
        return Err(tr_fmt!("The cores of {} do not part at a device at this end", key));
    }
    if point.is_none() && !set {
        return Ok(());
    }
    if let Some(at) = point.as_ref().and_then(|p| shown_at(prj, p, it.diameter / 2.0)) {
        // (A place in front of the closed door would lead the cable out through that.)
        let home = point.as_ref().and_then(|p| prj.layout.enclosures.iter().position(|e| e.id == p.enclosure));
        if let Some((e, stands)) = home.map(|k| (&prj.layout.enclosures[k], panel::positions(&prj.layout)[k])) {
            let inside = (0..3).all(|i| (-0.5..=[e.width, e.height, e.depth][i] + 0.5).contains(&(at[i] - stands[i])));
            if !inside {
                return Err(tr_fmt!("The sheath of {} would end outside of {}: set the place where it ends inside of it", key, e.name));
            }
        }
        // Room for the cores to leave their connection points straight and to bend.
        let section = prj.cables.iter().find(|c| c.tag == key).map_or("", |c| c.cross_section.as_str());
        let rules = &prj.layout.routing;
        let need = rules.grid + rules.bend_radius(RouteKind::Wire, crate::harness::outer_diameter(section));
        let pos = panel::positions(&prj.layout);
        let tag = &it.ends[end].tag;
        let device = panel::locate(prj, tag).map(|(k, i)| add(panel::face_point(&prj.layout.enclosures[k], i.face, [i.x + i.w / 2.0, i.y + i.h / 2.0, i.z]), pos[k]));
        let cores: Vec<V3> = routing.items.iter().filter(|i| i.core.as_ref().is_some_and(|c| c.cable == key && c.end == end)).filter_map(|i| i.ends[1].place(&pos)).chain(it.ends[end].cores.iter().copied()).collect();
        let near = cores.iter().chain(device.iter().filter(|_| cores.is_empty())).map(|q| dist(*q, at)).fold(f32::INFINITY, f32::min);
        if near < need {
            return Err(tr_fmt!("The sheath of {} ends {} mm before {}: its cores need {} mm to bend to their connection points", key, format!("{near:.0}"), tag, format!("{need:.0}")));
        }
        if let Some(led) = led_to_sheath(prj, it, end, at) {
            prj.edit_control(key, |c| *c = led);
        }
    }
    prj.edit_control(key, |c| c.strip[end] = point.map(|p| ControlPoint { slant: false, auto: false, joint: None, ..p }));
    // Its cores begin elsewhere now, or are no routes of their own any more.
    let gone = |k: &str| routing.item(k).and_then(|i| i.core.as_ref()).is_some_and(|c| c.cable == key && c.end == end);
    if point.is_none() {
        for k in prj.layout.laid().iter().map(|c| c.key.to_string()).filter(|k| gone(k)).collect::<Vec<_>>() {
            prj.edit_control(&k, |c| *c = RouteControl { key: c.key.clone(), ..Default::default() });
        }
    }
    prj.layout.frozen.retain(|f| f.key != key && !gone(&f.key));
    Ok(())
}

/// The control points of the cable `it` for a sheath that ends at `at` on its way, at its end `end`: beyond that place
/// they would lead it there and back. The one nearest to it goes onto the way of the cable behind it, which so stays
/// where it is, the others go. `None`: none lies beyond.
fn led_to_sheath(prj: &Project, it: &RoutedItem, end: usize, at: V3) -> Option<RouteControl> {
    let mut c = control(&prj.layout, &it.key).filter(|c| !c.points.is_empty())?;
    let half = it.diameter / 2.0;
    // Its stretches in the cabinet and on the door from the end of the sheath on, and how far along them a place lies.
    let mut ways = it.ways(&prj.layout, &panel::positions(&prj.layout));
    ways.retain(|w| w.points.len() > 1);
    if end == 1 {
        ways.reverse();
        ways.iter_mut().for_each(|w| w.points.reverse());
    }
    let along = |q: V3| {
        let near = ways.iter().enumerate().map(|(n, w)| (dist(nearest_on(&w.points, q), q), (n, nearest_along(&w.points, q))));
        near.min_by(|a, b| a.0.total_cmp(&b.0))
    };
    let (_, cut) = along(at).filter(|a| a.0 <= it.diameter.max(5.0))?;
    let place = |n: usize| shown_at(prj, &c.points[n], half).and_then(along).map(|a| a.1);
    let beyond: Vec<usize> = (0..c.points.len()).filter(|n| !it.missed.contains(n) && place(*n).is_some_and(|p| p < cut)).collect();
    let last = *beyond.iter().max_by_key(|n| place(**n).map(|p| (p.0, p.1 as i32)))?;
    if beyond.iter().any(|n| c.points[*n].joint.is_some()) {
        return None;
    }
    let way = &ways[cut.0];
    let left = grid::length(&way.points) - cut.1;
    let to = cut.1 + (2.0 * it.bend_radius).min(left / 2.0);
    // (Where the next one is as near, that holds it.)
    let held = (0..c.points.len()).filter(|n| !beyond.contains(n)).filter_map(place).any(|p| p.0 == cut.0 && p.1 <= to);
    // The stretch the sheath ends on runs as it did.
    let next = if end == 0 { c.points.get(last + 1).map_or([c.slant_end, c.auto_end], |p| [p.slant, p.auto]) } else { [c.points[last].slant, c.points[last].auto] };
    let q = between(&way.points, to, to).first().copied()?;
    let pos = panel::positions(&prj.layout);
    let point = match way.door {
        Some((k, _)) => on_door(&prj.layout.enclosures[k], sub(q, pos[k])),
        None => on_way(prj, super::controls::enclosure_at(prj, &pos, way.leg.or(it.enclosures.first().copied()).unwrap_or(0), q), q, half),
    };
    c.points[last] = ControlPoint { slant: next[0], auto: next[1], ..point };
    if end == 1 {
        [c.slant_end, c.auto_end] = next;
    }
    let mut n = 0..;
    c.points.retain(|_| n.next().is_some_and(|n| !beyond.contains(&n) || n == last && !held));
    Some(c)
}

/// Whether the cores of the cable `it` part at a device at its end `end` (0 or 1).
pub fn parts_at(it: &RoutedItem, end: usize) -> bool {
    !it.ends[end].cores.is_empty() || !it.ends[end].apart.is_empty()
}

/// How the items of an enclosure stood and the routes were laid by hand before something was
/// moved ([`go_along`]).
#[derive(Clone)]
pub struct Before {
    enclosure: u64,
    items: Vec<PanelItem>,
    controls: Vec<RouteControl>,
    /// How the routes ran then, by their keys.
    ways: std::cell::OnceCell<Vec<(String, HandWay)>>,
}

impl Before {
    /// `None`: no route is laid by hand, nothing can go along.
    pub fn of(prj: &Project, ei: usize) -> Option<Before> {
        let e = prj.layout.enclosures.get(ei).filter(|_| prj.layout.lays_by_hand())?;
        Some(Before { enclosure: e.id, items: e.items.clone(), controls: prj.layout.laid(), ways: Default::default() })
    }

    /// Whether an item stands elsewhere now or has another size.
    pub fn moved(&self, prj: &Project) -> bool {
        let e = prj.layout.enclosures.iter().find(|e| e.id == self.enclosure);
        e.is_some_and(|e| self.items.iter().any(|o| e.item(o.id).is_some_and(|n| [n.x, n.y, n.w, n.h] != [o.x, o.y, o.w, o.h])))
    }
}

/// The routes laid by hand go along with the devices moved since `before`: the slot a route
/// enters the cable duct through next to the device it ends at is as far along the duct from
/// where it was then as the device is; the rest of its way stays. `routing`: the routes before that, at least the
/// first time for this `before`. Returns how many control points this moves.
pub fn go_along(prj: &mut Project, routing: &Routing, before: &Before) -> usize {
    for (key, way) in before.ways.get_or_init(|| routing.hand_ways().map(|(k, w)| (k.to_string(), w.clone())).collect()) {
        lie_as(prj, key, Some(way));
    }
    let Some(e) = prj.layout.enclosures.iter().find(|e| e.id == before.enclosure) else { return 0 };
    let was = |id: u64| before.items.iter().find(|i| i.id == id);
    let middle = |i: &PanelItem| [i.x + i.w / 2.0, i.y + i.h / 2.0];
    let mut moves: Vec<(String, usize, f32)> = Vec::new();
    let mut on_door: BTreeMap<(String, usize), (u64, u8)> = BTreeMap::new();
    for c in before.controls.iter().filter(|c| !c.points.is_empty()) {
        // Those in the wall of a cable duct on the door lie on the door, and go along with it.
        for (n, p) in c.points.iter().enumerate().filter(|(_, p)| p.on_door() && p.enclosure == e.id) {
            if let Some((id, side, along)) = in_door_wall(&before.items, p) {
                on_door.insert((c.key.to_string(), n), (id, side));
                moves.push((c.key.to_string(), n, along));
            }
        }
        let Some(it) = routing.item(&c.key) else { continue };
        // At the end of its sheath a cable and its cores end at no device.
        let device = |end: usize| it.ends[end].item.filter(|_| c.strip[end].is_none() && (it.core.is_none() || end == 1));
        let last = c.points.len() - 1;
        let first = usize::from(it.turned_round());
        for (end, n) in [(first, 0), (1 - first, last)] {
            let door = in_door_wall(&before.items, &c.points[n]);
            let id = match c.points[n].on.filter(|_| c.points[n].enclosure == e.id) {
                Some(Surface::Duct(id, _)) => id,
                Some(_) if door.is_some() => door.map_or(0, |d| d.0),
                _ => continue,
            };
            let (Some(duct), Some(stood)) = (e.item(id), was(id)) else { continue };
            let axis = usize::from(duct.h > duct.w);
            let along = door.map_or(c.points[n].at[0], |d| d.2);
            let at = [stood.x, stood.y][axis] + along;
            let off = |end: usize| device(end).and_then(was).map_or(f32::INFINITY, |i| (middle(i)[axis] - at).abs());
            // A single point belongs to the device nearer to it.
            if last == 0 && (off(end) > off(1 - end) || end != first && off(1) == off(0)) {
                continue;
            }
            let Some((now, then)) = device(end).and_then(|id| Some((e.item(id)?, was(id)?))).filter(|(now, then)| now.face == duct.face && then.face == now.face) else { continue };
            let went = middle(now)[axis] - middle(then)[axis];
            let by = went - [duct.x - stood.x, duct.y - stood.y][axis];
            let to = || {
                let lands = lands_at(prj, now, &it.key, end, &it.ends[end].tag).map(|q| q[axis] - [duct.x, duct.y][axis]);
                slot_beside(duct.w.max(duct.h), along + by, lands)
            };
            moves.push((c.key.to_string(), n, if went.abs() > 0.01 && by.abs() > 0.01 { to() } else { along }));
        }
    }
    let mut changed = 0;
    let encs = &prj.layout.enclosures;
    let walls: BTreeMap<(String, usize), V3> = moves
        .iter()
        .filter_map(|(key, n, along)| {
            let &(id, side) = on_door.get(&(key.clone(), *n))?;
            let e = encs.iter().find(|e| e.id == before.enclosure)?;
            Some(((key.clone(), *n), in_door_duct(e, e.item(id)?, side, *along).at))
        })
        .collect();
    for (key, n, along) in moves {
        if on_door.contains_key(&(key.clone(), n)) {
            continue;
        }
        if control(&prj.layout, &key).is_some_and(|c| c.points.get(n).is_some_and(|p| p.at[0] != along)) {
            prj.edit_control(&key, |c| c.points[n].at[0] = along);
            changed += 1;
        }
    }
    for ((key, n), at) in walls {
        if control(&prj.layout, &key).is_some_and(|c| c.points.get(n).is_some_and(|p| dist(p.at, at) > 0.01)) {
            prj.edit_control(&key, |c| c.points[n] = ControlPoint { at, ..c.points[n] });
            changed += 1;
        }
    }
    changed
}

/// The cable duct on the door in whose wall the control point `p` lies ([`in_door_duct`]), which
/// of its walls and how far along it.
fn in_door_wall(items: &[PanelItem], p: &ControlPoint) -> Option<(u64, u8, f32)> {
    items.iter().filter(|i| p.on_door() && i.kind == ItemKind::Duct && i.face == Face::Door).find_map(|d| {
        let (along, across) = if d.w >= d.h { (p.at[0] - d.x, p.at[1] - d.y) } else { (p.at[1] - d.y, p.at[0] - d.x) };
        let side = [0.0, d.w.min(d.h)].iter().position(|wall| (across - wall).abs() < 0.5)?;
        (0.0..=d.w.max(d.h)).contains(&along).then_some((d.id, side as u8, along))
    })
}

/// Where the wire `key` lands with its end `end` (`tag`: the device, or its connection point) on
/// the device that stands as `item` (coordinates of its face).
fn lands_at(prj: &Project, item: &PanelItem, key: &str, end: usize, tag: &str) -> Option<V3> {
    let mut pins = key.split('|').filter(|e| e.strip_prefix(tag).is_some_and(|rest| rest.is_empty() || rest.starts_with(':')));
    let first = pins.next()?;
    // (A link within a device ends at it twice.)
    let pin = pins.next().filter(|_| end == 1).unwrap_or(first);
    let pin = pin.strip_prefix(item.tag.as_str()).and_then(|p| p.strip_prefix(':')).or_else(|| Some(pin.rsplit_once(':')?.1))?;
    // A terminal may have its level (`3@2`) or a designation of the connection point (`3:a`) with it.
    let terminal = |t: &str| pin.strip_prefix(t).is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '@']));
    panel::device_points(prj, item).into_iter().find(|p| if p.terminal.is_empty() { p.pin == pin } else { terminal(&p.terminal) }).map(|p| p.pos)
}

/// The slot nearest to `along` ([`slot_near`]); where that lies about in the middle of two, the
/// one clearly nearer to the connection point the wire comes to (`lands`, along the duct).
fn slot_beside(len: f32, along: f32, lands: Option<f32>) -> f32 {
    let (near, step) = (slot_near(len, along), panel::duct_fingers(len).1);
    let Some(lands) = lands.filter(|_| (along - near).abs() > 0.25 * step) else { return near };
    let other = slot_near(len, near + step * (along - near).signum());
    if (other - lands).abs() + 0.25 * step < (near - lands).abs() { other } else { near }
}

/// The end (0 or 1) of the route `it` nearest to `at` along it.
pub fn end_near(prj: &Project, it: &RoutedItem, at: V3) -> usize {
    let (way, _) = it.whole_way(&prj.layout, &panel::positions(&prj.layout));
    usize::from(nearest_along(&way, at) > grid::length(&way) / 2.0)
}

/// Whether the route `it` is laid on from the end of the stretch its control point `n` lies on, where that is the first
/// one set there. The stretch runs from the control point or device before it to the one behind it: from the end on the
/// same side of the door as the point, and where both are on one side, from the one it comes to the point from the
/// shorter way.
pub fn laid_from_end(prj: &Project, it: &RoutedItem, n: usize) -> bool {
    let points = control(&prj.layout, &it.key).map_or(Vec::new(), |c| c.points);
    let Some(point) = points.get(n) else { return false };
    let ways = it.ways(&prj.layout, &panel::positions(&prj.layout));
    let on_door = |w: Option<&super::over_door::Way>| w.is_some_and(|w| w.door.is_some());
    let ends = [n.checked_sub(1).and_then(|n| points.get(n)), points.get(n + 1)];
    let sides = [ends[0].map_or_else(|| on_door(ways.first()), |p| p.on_door()), ends[1].map_or_else(|| on_door(ways.last()), |p| p.on_door())];
    if sides[0] != sides[1] {
        return sides[1] == point.on_door();
    }
    // How far along the way a point lies. (Over the hinge of a door: as far as it is from one stretch to the next.)
    let (mut total, mut last, mut at) = (0.0, None, Vec::new());
    for way in ways.iter().filter(|w| !w.points.is_empty()) {
        total += last.map_or(0.0, |l| dist(l, way.points[0]));
        at.push((total, way));
        total += grid::length(&way.points);
        last = way.points.last().copied();
    }
    let along = |p: &ControlPoint| {
        let q = shown_at(prj, p, it.diameter / 2.0)?;
        let near = at.iter().map(|(from, w)| (dist(nearest_on(&w.points, q), q), from + nearest_along(&w.points, q)));
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
    };
    let Some(here) = along(point) else { return false };
    let [from, to] = [ends[0].map_or(Some(0.0), along), ends[1].map_or(Some(total), along)];
    to.unwrap_or(total) - here < here - from.unwrap_or(0.0)
}

/// Whether the control points of the route `it` are counted from its end where nobody knows from where it was laid:
/// from the device on the door where one of them lies on it, otherwise from the one in the cabinet.
pub fn counted_from_end(prj: &Project, it: &RoutedItem) -> bool {
    let ways = it.ways(&prj.layout, &panel::positions(&prj.layout));
    let sides = [ways.first(), ways.last()].map(|w| w.is_some_and(|w| w.door.is_some()));
    sides[0] != sides[1] && control(&prj.layout, &it.key).is_some_and(|c| !c.points.is_empty() && sides[1] == c.points.iter().any(|p| p.on_door()))
}

/// The place on the route `leader` nearest to `at` (layout coordinates), for [`join`].
pub fn joint_at(prj: &Project, routing: &Routing, leader: &str, at: V3) -> Result<ControlPoint, String> {
    joint_beside(prj, routing, leader, at, None)
}

/// [`joint_at`] for a place on the door (`door`) or not: on the same side of its hinge where `leader` runs there, not
/// behind the closed door.
fn joint_beside(prj: &Project, routing: &Routing, leader: &str, at: V3, door: Option<bool>) -> Result<ControlPoint, String> {
    let it = led(routing, leader)?;
    let pos = panel::positions(&prj.layout);
    let ways = it.ways(&prj.layout, &pos);
    let there = |w: &&super::over_door::Way| w.points.len() > 1 && door.is_none_or(|d| d == w.door.is_some());
    let any = ways.iter().any(|w| there(&w));
    let on = ways.iter().filter(|w| if any { there(w) } else { w.points.len() > 1 }).map(|w| (w, nearest_on(&w.points, at)));
    let (way, q) = on.min_by(|a, b| dist(a.1, at).total_cmp(&dist(b.1, at))).ok_or_else(|| tr_fmt!("No routed wire, cable or tube {}", leader))?;
    if let Some((k, _)) = way.door {
        return Ok(on_door(&prj.layout.enclosures[k], sub(q, pos[k])));
    }
    let first = way.leg.or(it.enclosures.first().copied()).unwrap_or(0);
    let k = super::controls::enclosure_at(prj, &pos, first, q);
    Ok(point_at(prj, k, q, it.diameter / 2.0, ON_SURFACE))
}

/// Where a route that runs beside `leader` from the place `from` on leaves it for `next`: where the whole way there is
/// shortest, as far along as that allows. (With each place: whether it is on the door.)
fn leaves_towards(prj: &Project, routing: &Routing, leader: &str, from: (V3, Option<bool>), next: (V3, Option<bool>)) -> Result<ControlPoint, String> {
    // What a millimetre beside the other route costs against one on its own.
    const BESIDE: f32 = 0.95;
    let ways = led(routing, leader)?.ways(&prj.layout, &panel::positions(&prj.layout));
    let (mut places, mut total): (Vec<(f32, V3, bool)>, f32) = (Vec::new(), 0.0);
    for way in ways.iter().filter(|w| w.points.len() > 1) {
        let length = grid::length(&way.points);
        let n = (length / PIECE).ceil().max(1.0) as usize;
        let at = |k: usize| length * k as f32 / n as f32;
        places.extend((0..=n).filter_map(|k| Some((total + at(k), between(&way.points, at(k), at(k)).first().copied()?, way.door.is_some()))));
        total += length;
    }
    let there = |p: &&(f32, V3, bool), side: Option<bool>| side.is_none_or(|d| d == p.2);
    let near = |a: &&(f32, V3, bool), b: &&(f32, V3, bool)| dist(a.1, from.0).total_cmp(&dist(b.1, from.0));
    let start = places.iter().filter(|p| there(p, from.1)).min_by(near).map(|p| p.0);
    let way = |p: &(f32, V3, bool), start: f32| BESIDE * (p.0 - start).abs() + square(p.1, next.0);
    let leaves = start.and_then(|s| places.iter().filter(|p| there(p, next.1)).min_by(|a, b| way(a, s).total_cmp(&way(b, s))));
    let (at, door) = leaves.map_or(next, |p| (p.1, Some(p.2)));
    joint_beside(prj, routing, leader, at, door)
}

/// Puts a control point into the route `key` before the one of number `index`, at the end
/// where there is none. Returns its number. The route is no longer frozen and stops
/// following another one ([`settle`]) where the point lies on the stretch beside it.
pub fn insert(prj: &mut Project, routing: &Routing, key: &str, index: usize, point: ControlPoint) -> Result<usize, String> {
    remember(prj, routing);
    takes(known(routing, key)?, &point)?;
    let count = control(&prj.layout, key).map_or(0, |c| c.points.len());
    if !beside_joints(&prj.layout, key, index.min(count)) {
        settle(prj, routing, key);
    }
    let index = prj.edit_control(key, |c| {
        let index = index.min(c.points.len());
        // The new point divides a stretch: both of its parts run as it did.
        let (slant, auto) = c.points.get(index).map_or((c.slant_end, c.auto_end), |p| (p.slant, p.auto));
        c.points.insert(index, ControlPoint { slant: point.slant || slant, auto: point.auto || auto, ..point });
        index
    });
    prj.layout.frozen.retain(|f| f.key != key);
    Ok(index)
}

/// Lays the route `key` through `points` alone, in this order; those it had go and it
/// follows no other route.
pub fn lay(prj: &mut Project, routing: &Routing, key: &str, points: Vec<ControlPoint>, slant_end: bool) -> Result<(), String> {
    remember(prj, routing);
    let it = known(routing, key)?;
    points.iter().try_for_each(|p| takes(it, p))?;
    prj.edit_control(key, |c| (c.points, [c.slant_end, c.auto_end], c.follow, c.then) = (points, [slant_end, false], None, Vec::new()));
    prj.layout.frozen.retain(|f| f.key != key);
    Ok(())
}

/// The corners of the route `it` from end to end, each as the control point that lies there
/// (its ends, at the connection points, as points in space) and where it is in the enclosure
/// of it.
pub fn way(prj: &Project, it: &RoutedItem) -> Vec<(ControlPoint, V3)> {
    let pos = panel::positions(&prj.layout);
    let first = it.enclosures.first().copied().unwrap_or(0);
    let corners = it.stretches().into_iter().flat_map(|(leg, points)| points.iter().map(move |q| (leg.unwrap_or(first), *q)));
    let last = corners.clone().count().saturating_sub(1);
    corners
        .enumerate()
        .map(|(n, (k, q))| {
            let k = if prj.layout.enclosures[k].is_room() { k } else { super::controls::enclosure_at(prj, &pos, k, q) };
            let at = sub(q, pos[k]);
            let point = if n == 0 || n == last { ControlPoint { enclosure: prj.layout.enclosures[k].id, at, ..Default::default() } } else { point_at(prj, k, q, it.diameter / 2.0, ON_SURFACE) };
            (point, at)
        })
        .collect()
}

/// Adds a control point where the route `key` runs nearest to `at` (layout coordinates), on
/// the surface there; the rest of it stays where it is ([`keep_way`]). Returns its number.
pub fn insert_near(prj: &mut Project, routing: &Routing, key: &str, at: V3) -> Result<usize, String> {
    remember(prj, routing);
    let it = led(routing, key)?;
    let mut place = super::controls::place_on(prj, it, at)?;
    // (More corners beside an end than one bend makes up for: what the points left out led the
    // automatic routing lays again.)
    let left_out = match control(&prj.layout, key) {
        Some(c) if !c.points.is_empty() || c.follow.is_some() => [0; 2],
        _ => points_and_ends(prj, it).2,
    };
    let kept = !beside_joints(&prj.layout, key, place.index) && keep_way(prj, routing, key);
    if kept {
        place = super::controls::place_on(prj, it, at)?;
    }
    let held = if kept { control(&prj.layout, key).map_or(Vec::new(), |c| c.points.clone()) } else { Vec::new() };
    // On the way it had it stays where it is, not down on the surface or on the grid.
    let stays = kept || it.follows.is_some();
    if place.door {
        let point = match stays {
            true => on_door(&prj.layout.enclosures[place.enclosure], sub(place.at, panel::positions(&prj.layout)[place.enclosure])),
            false => door_point(prj, place.enclosure, place.at),
        };
        return insert_among(prj, routing, key, place.index, point, &held, left_out);
    }
    let half = it.diameter / 2.0;
    let mut point = match stays {
        true => on_way(prj, place.enclosure, place.at, half),
        false => point_at(prj, place.enclosure, place.at, half, f32::INFINITY),
    };
    if !stays {
        // On the grid, but in line with the points beside it: no jog between them.
        let points = control(&prj.layout, key).map_or(Vec::new(), |c| c.points);
        let beside = |n: Option<usize>, end: Option<&V3>| n.and_then(|n| points.get(n)).map_or(end.copied(), |p| shown_at(prj, p, half));
        let near = [beside(place.index.checked_sub(1), it.points.first()), beside(Some(place.index), it.points.last())];
        let (e, pos) = (&prj.layout.enclosures[place.enclosure], panel::positions(&prj.layout)[place.enclosure]);
        if let Some(Surface::Face(face)) = point.on {
            let near = near.map(|q| q.map(|q| panel::point_on_face(e, face, sub(q, pos))));
            let axes = [0, 1].map(|k| near.iter().flatten().all(|v| (v[k] - point.at[k]).abs() > (prj.layout.routing.point_grid / 2.0).max(0.5)));
            point = on_grid(prj, point, axes);
        }
    }
    insert_among(prj, routing, key, place.index, point, &held, left_out)
}

/// Moves control point `index` of the route `key` to `point` (its stretch runs as it did).
pub fn put(prj: &mut Project, routing: &Routing, key: &str, index: usize, point: ControlPoint) -> Result<(), String> {
    remember(prj, routing);
    if let Some(it) = routing.item(key) {
        takes(it, &point)?;
    }
    if !control(&prj.layout, key).is_some_and(|c| c.joined()) {
        settle(prj, routing, key);
    }
    control(&prj.layout, key).filter(|c| index < c.points.len()).ok_or_else(|| tr_fmt!("Route {} has no control point {}", key, index + 1))?;
    prj.edit_control(key, |c| c.points[index] = ControlPoint { slant: c.points[index].slant, auto: c.points[index].auto, joint: c.points[index].joint, ..point });
    Ok(())
}

/// [`put`] of a point beside others that only hold the way the route had (`kept`, [`insert_near`]):
/// they go, the automatic routing lays the stretches they held anew. Returns its number.
pub fn put_anew(prj: &mut Project, routing: &Routing, key: &str, index: usize, point: ControlPoint, kept: &[ControlPoint]) -> Result<usize, String> {
    put(prj, routing, key, index, point)?;
    Ok(prj.edit_control(key, |c| {
        let points = std::mem::take(&mut c.points);
        let (mut at, mut held) = (0, false);
        for (n, mut p) in points.into_iter().enumerate() {
            if n != index && kept.contains(&p) {
                held = true;
                continue;
            }
            if n == index {
                at = c.points.len();
            }
            if std::mem::take(&mut held) {
                (p.slant, p.auto) = (false, true);
            }
            c.points.push(p);
        }
        if held {
            (c.slant_end, c.auto_end) = (false, true);
        }
        at
    }))
}

/// Lets the stretch `n` of the route `key` (the one to control point `n`, from 0; the number
/// of its points: the one to its end) run slanted, or in right angles.
pub fn set_slant(prj: &mut Project, routing: &Routing, key: &str, n: usize, slant: bool) -> Result<(), String> {
    remember(prj, routing);
    known(routing, key)?;
    if !control(&prj.layout, key).is_some_and(|c| c.joined()) {
        settle(prj, routing, key);
    }
    let len = control(&prj.layout, key).map_or(0, |c| c.points.len());
    if n > len || len == 0 {
        return Err(tr_fmt!("Route {} has no control point {}", key, n + 1));
    }
    prj.edit_control(key, |c| match c.points.get_mut(n) {
        Some(p) => (p.slant, p.auto) = (slant, p.auto && !slant),
        None => (c.slant_end, c.auto_end) = (slant, c.auto_end && !slant),
    });
    prj.layout.frozen.retain(|f| f.key != key);
    Ok(())
}

/// Which stretch of the route `it` (as [`set_slant`] counts them) comes nearest to `at`.
pub fn stretch_at(prj: &Project, it: &RoutedItem, at: V3) -> usize {
    super::controls::passed_before(prj, it, at)
}

/// The route `key` runs beside the route `leader` from now on. A wire that follows a wire
/// laid along the cable ducts takes the same ducts. Refused where they would follow each
/// other in a circle.
pub fn follow(prj: &mut Project, routing: &Routing, wiring: &[RoutedWire], key: &str, leader: &str) -> Result<(), String> {
    remember(prj, routing);
    let it = led(routing, key)?;
    let lead = led(routing, leader)?;
    let wire = |i: &RoutedItem| i.wire.and_then(|wi| wiring.get(wi));
    may_follow(prj, routing, wiring, key, leader)?;
    let along_ducts = |i: &RoutedItem| wire(i).is_some_and(|w| !super::wire_in_3d(&prj.layout, w) && !super::door_to_plane(&prj.layout, w));
    // What leads it where the route it follows is gone.
    let (mut points, end) = match control(&prj.layout, leader).filter(|c| !c.points.is_empty()) {
        Some(c) => (c.points, [c.slant_end, c.auto_end]),
        None if it.kind == RouteKind::Wire && along_ducts(lead) => Default::default(),
        None => {
            let (points, slant) = points_along(prj, lead);
            (points, [slant, false])
        }
    };
    // A straight one has no corners: the middle of it, so that the wire leaves the cable ducts.
    if points.is_empty() && it.kind == RouteKind::Wire && !along_ducts(lead) {
        let middle = grid::length(&lead.points) / 2.0;
        if let (Some(q), Some(first)) = (between(&lead.points, middle, middle).first().copied(), lead.enclosures.first().copied()) {
            let k = super::controls::enclosure_at(prj, &panel::positions(&prj.layout), first, q);
            points.push(point_at(prj, k, q, lead.diameter / 2.0, 0.0));
        }
    }
    prj.edit_control(key, |c| (c.points, [c.slant_end, c.auto_end], c.follow, c.then) = (without_joints(points), end, Some(leader.into()), Vec::new()));
    prj.layout.frozen.retain(|f| f.key != key);
    Ok(())
}

/// The route `key` may run beside `leader`: both have a way, neither is a wire from the door into another enclosure,
/// and they would not follow each other in a circle.
fn may_follow(prj: &Project, routing: &Routing, wiring: &[RoutedWire], key: &str, leader: &str) -> Result<(), String> {
    let (it, lead) = (led(routing, key)?, led(routing, leader)?);
    if key == leader {
        return Err(tr("A route cannot follow itself").to_string());
    }
    let wire = |i: &RoutedItem| i.wire.and_then(|wi| wiring.get(wi));
    if [it, lead].into_iter().filter_map(wire).any(|w| w.door != (None, None) && !w.legs.is_empty()) {
        return Err(tr("Wires from the door into another enclosure cannot follow a route or be followed").to_string());
    }
    if reaches(&hands(&prj.layout, &|k| routing.item(k).is_some()), leader, key) {
        return Err(tr_fmt!("{} follows {} already: two routes cannot follow each other", leader, key));
    }
    Ok(())
}

/// The route `key`, which runs beside another one up to a place, runs beside `leader` too, from where that comes
/// nearest to `from` up to where it comes nearest to `to` (`None`: on to its end): a further stretch beside a route
/// ([`RouteControl::then`]); the automatic routing lays the way between the two. Returns its number (from 0).
pub fn follow_further(prj: &mut Project, routing: &Routing, wiring: &[RoutedWire], key: &str, leader: &str, from: ControlPoint, to: Option<ControlPoint>) -> Result<usize, String> {
    remember(prj, routing);
    may_follow(prj, routing, wiring, key, leader)?;
    let mut c = control(&prj.layout, key).filter(|c| c.follow.is_some()).ok_or_else(|| tr_fmt!("{} follows no other route", key))?;
    let k = c.then.len() + 1;
    let before = c.leaders().last().map(|l| l.to_string()).unwrap_or_default();
    let last = c.joint_in(k - 1, Joint::To).ok_or_else(|| tr_fmt!("{} runs beside {} up to its end: set where it leaves it first", key, before))?;
    // Behind where it leaves the route before, among its own points by where it goes over.
    let it = led(routing, key)?;
    let along = shown_at(prj, &from, 0.0).and_then(|q| super::controls::place_on(prj, it, q).ok()).map_or(c.points.len(), |p| p.index);
    let at = along.clamp(last + 1, c.points.len());
    c.points.insert(at, ControlPoint { joint: Some(Joint::From), slant: false, ..from });
    if let Some(to) = to {
        c.points.insert(at + 1, ControlPoint { joint: Some(Joint::To), slant: false, ..to });
    }
    c.then.push(leader.into());
    prj.edit_control(key, |own| *own = c);
    prj.layout.frozen.retain(|f| f.key != key);
    Ok(k)
}

/// A stretch beside the route `leader` as it is clicked on that: `from` where the route goes over
/// to it, `to` where it leaves it (layout coordinates).
#[derive(Clone, Debug, PartialEq)]
pub struct Along {
    pub leader: String,
    pub from: Option<V3>,
    pub to: Option<V3>,
}

/// The route `key`, laid as `own` before, runs beside the routes `along` from now on, one after the
/// other, and the automatic routing lays the ways to them, between them and on from the last one.
/// They are taken from the end of the route and each run along in the direction that make the way shorter. A
/// place not set: the first one is reached and the last one left where that is nearest to the end
/// of the route, one before another is left where the next one is nearest.
pub fn follow_along(prj: &mut Project, routing: &Routing, wiring: &[RoutedWire], key: &str, own: Option<&RouteControl>, along: &[Along]) -> Result<(), String> {
    remember(prj, routing);
    let restore = |prj: &mut Project| prj.edit_control(key, |c| *c = own.cloned().unwrap_or_else(|| RouteControl { key: c.key.clone(), ..Default::default() }));
    restore(prj);
    let laid = follow_in_order(prj, routing, wiring, key, own, along);
    if laid.is_err() {
        restore(prj);
    }
    prj.layout.frozen.retain(|f| f.key != key);
    laid
}

/// A place on the way of a leader, and whether it lies on the door (`None`: not known).
type OnLeader = (V3, Option<bool>);

fn follow_in_order(prj: &mut Project, routing: &Routing, wiring: &[RoutedWire], key: &str, own: Option<&RouteControl>, along: &[Along]) -> Result<(), String> {
    let Some(first) = along.first() else { return Ok(()) };
    let it = led(routing, key)?;
    let [start, end] = it.whole_ends(&prj.layout, &panel::positions(&prj.layout)).ok_or_else(|| tr_fmt!("No routed wire, cable or tube {}", key))?;
    // Between the door and the cabinet over the hinge, where the route goes over it.
    let ways = it.ways(&prj.layout, &panel::positions(&prj.layout));
    let sides = [ways.first(), ways.last()].map(|w| w.is_some_and(|w| w.door.is_some()));
    let hinge = ways.windows(2).find(|w| w[0].door.is_some() != w[1].door.is_some()).and_then(|w| {
        let (a, b) = (*w[0].points.last()?, *w[1].points.first()?);
        Some(if w[0].door.is_some() { [b, a] } else { [a, b] })
    });
    let side = |leader: &str, at: V3| joint_at(prj, routing, leader, at).is_ok_and(|p| p.on_door());
    let apart = |(p, on): (V3, bool), (q, over): (V3, bool)| match hinge.filter(|_| on != over) {
        Some(h) => square(p, h[usize::from(on)]) + square(h[usize::from(over)], q),
        None => square(p, q),
    };
    let through = |along: &[Along]| {
        let set = along.iter().flat_map(|a| [a.from, a.to].into_iter().flatten().map(|q| (q, side(&a.leader, q))));
        let line: Vec<(V3, bool)> = std::iter::once((start, sides[0])).chain(set).chain([(end, sides[1])]).collect();
        line.windows(2).map(|s| apart(s[0], s[1])).sum::<f32>()
    };
    let turned = |a: &Along| Along { leader: a.leader.clone(), from: a.to, to: a.from };
    // Each stretch between two places is run along in the direction that makes the whole way shorter.
    let mut ways = vec![along.to_vec(), along.iter().rev().map(turned).collect::<Vec<_>>()];
    for n in (0..along.len()).filter(|_| along.len() < 7) {
        let more: Vec<Vec<Along>> = ways.iter().filter(|w| w[n].from.is_some() && w[n].to.is_some()).cloned().map(|mut w| { w[n] = turned(&w[n]); w }).collect();
        ways.extend(more);
    }
    let along = ways.into_iter().min_by(|a, b| through(a).total_cmp(&through(b))).unwrap_or_default();
    debug_assert!(along.iter().any(|a| a.leader == first.leader));
    let place = |prj: &Project, leader: &str, at: Option<OnLeader>| at.map(|(at, door)| joint_beside(prj, routing, leader, at, door)).transpose();
    let set: Vec<[Option<OnLeader>; 2]> = along.iter().map(|a| [a.from, a.to].map(|q| q.map(|q| (q, Some(side(&a.leader, q)))))).collect();
    for (n, a) in along.iter().enumerate() {
        let next = set.get(n + 1).and_then(|b| b[0].or(b[1]));
        let last = n.checked_sub(1).and_then(|n| set[n][1].or(set[n][0]));
        let from = place(prj, &a.leader, set[n][0].or(last))?;
        let to = match (set[n], next) {
            ([Some(q), None], Some(next)) => Some(leaves_towards(prj, routing, &a.leader, q, next)?),
            ([_, to], _) => place(prj, &a.leader, to.or(next))?,
        };
        if n == 0 {
            follow(prj, routing, wiring, key, &a.leader)?;
            for (joint, p) in [(Joint::From, from), (Joint::To, to)] {
                if p.is_some() {
                    join(prj, routing, key, joint, p, 0)?;
                }
            }
        } else {
            let from = from.ok_or_else(|| tr("A further stretch beside another route needs the place where it goes over to it (from)").to_string())?;
            follow_further(prj, routing, wiring, key, &a.leader, from, to)?;
        }
    }
    if let Some(own) = own.filter(|c| c.follow.is_none() && !c.points.is_empty()) {
        keep_own(prj, routing, key, own);
    }
    prj.edit_control(key, |c| {
        c.points.iter_mut().filter(|p| p.joint == Some(Joint::From)).for_each(|p| p.auto = true);
        c.auto_end |= c.points.last().is_some_and(|p| p.joint == Some(Joint::To));
    });
    Ok(())
}

/// The route `key` runs beside `leader` on its stretch `stretch` beside another one (0: the first one, from 1:
/// [`follow_further`]) from now on; `None`: no longer, the stretch (a further one) is gone.
pub fn lead_stretch(prj: &mut Project, routing: &Routing, wiring: &[RoutedWire], key: &str, stretch: usize, leader: Option<&str>) -> Result<(), String> {
    remember(prj, routing);
    let mut c = control(&prj.layout, key).filter(|c| stretch <= c.then.len() && c.follow.is_some() && (stretch > 0 || leader.is_some())).ok_or_else(|| tr_fmt!("Route {} has no stretch {} beside another route", key, stretch + 1))?;
    match leader {
        Some(leader) => {
            may_follow(prj, routing, wiring, key, leader)?;
            if stretch == 0 {
                c.follow = Some(leader.into());
            } else {
                c.then[stretch - 1] = leader.into();
            }
        }
        None => {
            let joints = joint_stretches(&c.points);
            c.points = c.points.iter().zip(joints).filter(|(_, k)| *k != Some(stretch)).map(|(p, _)| *p).collect();
            c.then.remove(stretch - 1);
        }
    }
    prj.edit_control(key, |own| *own = c);
    prj.layout.frozen.retain(|f| f.key != key);
    Ok(())
}

// ---------------------------------------------------------------------- markers in the views

/// Where the coordinate along `axis` of a face with origin `o` starts on the grid of control
/// points: lines every [`RoutingRules::point_grid`] mm of the enclosure, the same for all of its faces. An
/// axis at an angle to the enclosure has its own lines, from the origin of the face.
fn grid_origin(o: V3, axis: V3) -> f32 {
    if axis.iter().any(|a| a.abs() > 0.9999) { dot(o, axis) } else { 0.0 }
}

fn snap(v: f32, grid: f32) -> f32 {
    if grid > 0.0 { (v / grid).round() * grid } else { v }
}

/// The face point `at` on the grid (its lines `grid` mm apart) of the enclosure, in the face
/// axes asked for.
pub fn face_grid(e: &Enclosure, face: Face, at: [f32; 2], grid: f32, axes: [bool; 2]) -> [f32; 2] {
    let [o, u, w, _] = panel::face_frame(e, face);
    let on = |v: f32, axis: V3, ask: bool| {
        let from = grid_origin(o, axis);
        if ask { snap(v + from, grid) - from } else { v }
    };
    [on(at[0], u, axes[0]), on(at[1], w, axes[1])]
}

/// The control point on the grid of its enclosure, in the axes of its face asked for; one in
/// the wall of a cable duct stays in its slot, at a depth on the grid.
pub fn on_grid(prj: &Project, p: ControlPoint, axes: [bool; 2]) -> ControlPoint {
    let Some(e) = prj.layout.enclosures.iter().find(|e| e.id == p.enclosure) else { return p };
    let grid = prj.layout.routing.point_grid;
    let at = match p.on {
        None => p.at.map(|v| snap(v, grid)),
        // In a slot of a cable duct there.
        Some(Surface::Face(Face::Door)) if in_door_wall(&e.items, &p).is_some() => p.at,
        Some(Surface::Face(face)) => {
            let [x, y] = face_grid(e, face, [p.at[0], p.at[1]], grid, axes);
            [x, y, p.at[2]]
        }
        Some(Surface::Duct(id, _)) => match e.item(id) {
            Some(d) => {
                let [o, _, _, n] = panel::face_frame(e, d.face);
                let from = grid_origin(o, n) + d.z;
                [p.at[0], snap(p.at[1] + from, grid) - from, p.at[2]]
            }
            None => p.at,
        },
    };
    ControlPoint { at, ..p }
}

/// `q` (layout coordinates) moved along `axis` onto the grid of the enclosure `k`.
pub fn axis_grid(prj: &Project, k: usize, mut q: V3, axis: usize) -> V3 {
    let from = panel::positions(&prj.layout)[k][axis];
    q[axis] = snap(q[axis] - from, prj.layout.routing.point_grid) + from;
    q
}

/// Where the control point lies (layout coordinates) for a route `half` thick; `None` where
/// its enclosure or what it lies on is gone.
pub fn shown_at(prj: &Project, p: &ControlPoint, half: f32) -> Option<V3> {
    let k = prj.layout.enclosures.iter().position(|e| e.id == p.enclosure)?;
    let q = place(&prj.layout.enclosures[k], p, half, prj.layout.routing.clearance.max(0.0))?;
    Some(add(q, panel::positions(&prj.layout)[k]))
}

/// The control point of a route (its half thickness `half`) on the surface of the enclosure `k`
/// at `q` (layout coordinates), on the grid: not lifted off it, but in the middle of an open cable duct, where the
/// routes in it run, as on the door.
pub fn surface_point(prj: &Project, k: usize, half: f32, q: V3) -> ControlPoint {
    let inside = prj.layout.enclosures.get(k).and_then(|e| {
        let q = sub(q, panel::positions(&prj.layout)[k]);
        within_duct(e, q).or_else(|| on_cover(e, q))
    });
    let (point, axes) = inside.unwrap_or_else(|| (point_at(prj, k, q, half, f32::INFINITY), [true; 2]));
    let mut p = on_grid(prj, point, axes);
    let Some(Surface::Face(face)) = p.on.filter(|s| *s != Surface::Face(Face::Door)) else { return p };
    if let Some(e) = prj.layout.enclosures.iter().find(|e| e.id == p.enclosure && !e.is_room() && e.routes_in_ducts_of(face)) {
        let duct = e.items.iter().find(|i| i.kind == ItemKind::Duct && i.face == face && p.at[0] > i.x && p.at[0] < i.x + i.w && p.at[1] > i.y && p.at[1] < i.y + i.h);
        if let Some(d) = duct {
            p.at[2] = (d.z + d.d / 2.0 - rest_depth(e, face, p.at[0], p.at[1], half, prj.layout.routing.clearance.max(0.0))).max(0.0);
        }
    }
    p
}

/// The control point in the cable duct whose cover `q` (enclosure coordinates) lies on: who clicks there means the
/// duct, however near the side of the enclosure is.
fn on_cover(e: &Enclosure, q: V3) -> Option<(ControlPoint, [bool; 2])> {
    /// Clear of its walls by this much (mm), so that it stays in the duct on the grid.
    const CLEAR: f32 = 5.0;
    e.items.iter().filter(|i| i.kind == ItemKind::Duct && e.routes_in_ducts_of(i.face) && !e.is_room()).find_map(|d| {
        let v = panel::point_on_face(e, d.face, q);
        let on = v[0] >= d.x && v[0] <= d.x + d.w && v[1] >= d.y && v[1] <= d.y + d.h && (v[2] - d.z - d.d).abs() < 3.0;
        let clear = |v: f32, from: f32, size: f32| v.clamp(from + CLEAR.min(size / 2.0), from + size - CLEAR.min(size / 2.0));
        let at = [clear(v[0], d.x, d.w), clear(v[1], d.y, d.h), 0.0];
        on.then_some((ControlPoint { enclosure: e.id, at, on: Some(Surface::Face(d.face)), ..Default::default() }, [true; 2]))
    })
}

/// The room beside the wall of a cable duct a route needs to leave it through a slot.
const LEAVES_DUCT: f32 = 40.0;

/// The control point in the middle of the cable duct whose side wall `q` (enclosure coordinates) lies on from
/// within: who looks aslant into an open duct sees the wall behind and means the duct, not a slot of that wall. The
/// same for a wall close to the side of the enclosure, where no route leaves the duct. And which axes of it the grid
/// may move.
fn within_duct(e: &Enclosure, q: V3) -> Option<(ControlPoint, [bool; 2])> {
    e.items.iter().filter(|i| i.kind == ItemKind::Duct && e.routes_in_ducts_of(i.face) && !e.is_room()).find_map(|d| {
        let v = panel::point_on_face(e, d.face, q);
        let ((_, _, wall), level) = (panel::duct_walls(d), d.w >= d.h);
        let (along, across) = if level { (v[0] - d.x, v[1] - d.y) } else { (v[1] - d.y, v[0] - d.x) };
        let (len, width) = (d.w.max(d.h), d.w.min(d.h));
        let off = across.min(width - across);
        let mut out = v;
        out[usize::from(level)] += if across > width / 2.0 { LEAVES_DUCT } else { -LEAVES_DUCT };
        let out = panel::face_point(e, d.face, out);
        let closed = !(0.0..=e.width).contains(&out[0]) || !(0.0..=e.height).contains(&out[1]) || !(0.0..=e.depth).contains(&out[2]);
        let on_wall = (off > 0.5 * wall || closed && off > -0.5 * wall) && off <= DUCT_WALL && (0.0..=len).contains(&along) && v[2] > d.z + wall && v[2] < d.z + d.d;
        let at = if level { [v[0], d.y + width / 2.0, 0.0] } else { [d.x + width / 2.0, v[1], 0.0] };
        on_wall.then_some((ControlPoint { enclosure: e.id, at, on: Some(Surface::Face(d.face)), ..Default::default() }, [level, !level]))
    })
}

/// The control point at `x`, `y` of the face shown of the enclosure `k` or of its
/// neighbour in the line-up there: in the slot of a cable duct where it is `reach` near one
/// of its side walls, otherwise on the face.
pub fn face_marker(prj: &Project, k: usize, face: Face, at: [f32; 2], reach: f32) -> ControlPoint {
    let pos = panel::positions(&prj.layout);
    let q = add(panel::face_point(&prj.layout.enclosures[k], face, [at[0], at[1], 0.0]), pos[k]);
    let k = if prj.layout.enclosures[k].is_room() { k } else { super::controls::enclosure_at(prj, &pos, k, q) };
    let e = &prj.layout.enclosures[k];
    let v = panel::point_on_face(e, face, sub(q, pos[k]));
    let ducts = e.items.iter().filter(|i| i.kind == ItemKind::Duct && i.face == face && e.routes_in_ducts_of(face));
    let walls = ducts.flat_map(|d| {
        let (along, across) = if d.w >= d.h { (v[0] - d.x, v[1] - d.y) } else { (v[1] - d.y, v[0] - d.x) };
        let len = d.w.max(d.h);
        [(0u8, 0.0), (1, d.w.min(d.h))].into_iter().filter(move |_| (0.0..=len).contains(&along)).map(move |(side, wall)| ((across - wall).abs(), d, side, along))
    });
    let wall = walls.filter(|w| w.0 <= reach.min(12.0)).min_by(|a, b| a.0.total_cmp(&b.0));
    match wall {
        Some((_, d, side, along)) => {
            let (rim, top, _) = panel::duct_walls(d);
            ControlPoint { enclosure: e.id, at: [slot_near(d.w.max(d.h), along), (rim + top) / 2.0, 0.0], on: Some(Surface::Duct(d.id, side)), ..Default::default() }
        }
        None => ControlPoint { enclosure: e.id, at: [v[0], v[1], 0.0], on: Some(Surface::Face(face)), ..Default::default() },
    }
}

/// The control point `p` moved to `q` (layout coordinates): it stays on its face, lifted
/// off it as far as `q` lies in front of where a route `half` thick would lie there.
pub fn moved_to(prj: &Project, p: &ControlPoint, q: V3, half: f32) -> ControlPoint {
    let Some(k) = prj.layout.enclosures.iter().position(|e| e.id == p.enclosure) else { return *p };
    let e = &prj.layout.enclosures[k];
    let local = sub(q, panel::positions(&prj.layout)[k]);
    match p.on {
        None => ControlPoint { at: local, ..*p },
        Some(Surface::Face(face)) => {
            let v = panel::point_on_face(e, face, local);
            if face == Face::Door {
                return ControlPoint { at: on_door(e, local).at, ..*p };
            }
            let lift = v[2] - rest_depth(e, face, v[0], v[1], half, prj.layout.routing.clearance.max(0.0));
            ControlPoint { at: [v[0], v[1], if lift < ON_SURFACE { 0.0 } else { lift }], ..*p }
        }
        Some(Surface::Duct(..)) => ControlPoint { slant: p.slant, auto: p.auto, joint: p.joint, ..point_at(prj, k, q, half, 0.5) },
    }
}

/// The control point `p` as many `steps` of the grid (of 1 mm without one) to the right and
/// down on its face: one beside the grid goes to the next line first. In the wall of a cable
/// duct to the next slot, across the duct to its other wall.
pub fn nudged(prj: &Project, p: &ControlPoint, steps: [f32; 2]) -> ControlPoint {
    // In the wall of a cable duct on the door as in one in the cabinet.
    let e = prj.layout.enclosures.iter().find(|e| e.id == p.enclosure);
    if let Some((e, d, side, along)) = e.and_then(|e| in_door_wall(&e.items, p).and_then(|(id, side, along)| Some((e, e.item(id)?, side, along)))) {
        let in_wall = ControlPoint { at: [along, 0.0, 0.0], on: Some(Surface::Duct(d.id, side)), ..*p };
        let to = nudged(prj, &in_wall, steps);
        let side = if let Some(Surface::Duct(_, side)) = to.on { side } else { side };
        return ControlPoint { slant: p.slant, auto: p.auto, joint: p.joint, ..in_door_duct(e, d, side, to.at[0]) };
    }
    let mut p = *p;
    let grid = prj.layout.routing.point_grid;
    let by = steps.map(|s| s * if grid > 0.0 { grid } else { 1.0 });
    let duct = match p.on {
        Some(Surface::Duct(id, side)) => prj.layout.enclosures.iter().find(|e| e.id == p.enclosure).and_then(|e| e.item(id)).map(|d| (d.w, d.h, side)),
        _ => None,
    };
    match duct {
        Some((w, h, side)) => {
            let (len, along, across) = if w >= h { (w, by[0], by[1]) } else { (h, by[1], by[0]) };
            if along != 0.0 {
                let step = panel::duct_fingers(len).1.max(1.0);
                p.at[0] = slot_near(len, p.at[0] + along.signum() * along.abs().max(step));
            }
            let side = if across == 0.0 { side } else { u8::from(across > 0.0) };
            if let Some(Surface::Duct(_, s)) = &mut p.on {
                *s = side;
            }
        }
        None => {
            let e = prj.layout.enclosures.iter().find(|e| e.id == p.enclosure);
            let frame = match (p.on, e) {
                (Some(Surface::Face(face)), Some(e)) => panel::face_frame(e, face),
                _ => [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            };
            for k in (0..2).filter(|k| by[*k] != 0.0) {
                if grid <= 0.0 {
                    p.at[k] += by[k];
                    continue;
                }
                let from = grid_origin(frame[0], frame[k + 1]);
                let lines = (p.at[k] + from + by[k]) / grid;
                let line = if by[k] > 0.0 { (lines + 1e-2).floor() } else { (lines - 1e-2).ceil() };
                p.at[k] = line * grid - from;
            }
        }
    }
    p
}

/// Leads the route `key` through `point`: next to the control point of number `beside.0` (before
/// it where `beside.1`: the route is laid from its end), otherwise into the stretch that runs
/// nearest to it. Returns its number. The automatic routing lays the stretches on both sides of
/// it anew: the way the route had does not lead it, nor do the points `kept` that hold that way
/// ([`insert_near`]) on from there.
pub fn place_beside(prj: &mut Project, routing: &Routing, key: &str, point: ControlPoint, beside: Option<(usize, bool)>, kept: &[ControlPoint]) -> Result<usize, String> {
    remember(prj, routing);
    let it = known(routing, key)?;
    takes(it, &point)?;
    let near = |prj: &Project| {
        let count = control(&prj.layout, key).map_or(0, |c| c.points.len());
        if count == 0 { 0 } else { shown_at(prj, &point, it.diameter / 2.0).and_then(|q| super::controls::place_on(prj, it, q).ok()).map_or(count, |p| p.index) }
    };
    if control(&prj.layout, key).is_some_and(|c| c.joined()) {
        let index = beside.map_or_else(|| near(prj), |(n, before)| n + usize::from(!before));
        if beside_joints(&prj.layout, key, index) {
            return insert(prj, routing, key, index, point);
        }
    }
    // Beside another route all its way: from now on its own point leads it.
    let followed = hand_of(prj, routing, key).is_some_and(|h| h.leader.is_some());
    settle(prj, routing, key);
    if followed {
        prj.edit_control(key, |c| c.points.clear());
    }
    let count = control(&prj.layout, key).map_or(0, |c| c.points.len());
    let beside = beside.filter(|b| b.0 < count);
    let index = beside.map_or_else(|| near(prj), |(n, before)| n + usize::from(!before));
    let index = prj.edit_control(key, |c| {
        let after = c.points.split_off(index.min(c.points.len()));
        let old = |p: &ControlPoint| !kept.contains(p);
        let (first, last) = match beside {
            Some((_, false)) => (std::mem::take(&mut c.points), after.into_iter().filter(old).collect()),
            Some((_, true)) => (std::mem::take(&mut c.points).into_iter().filter(old).collect(), after),
            None => (std::mem::take(&mut c.points), after),
        };
        let index = first.len();
        c.points = first;
        c.points.push(ControlPoint { slant: false, auto: true, ..point });
        c.points.extend(last);
        match c.points.get_mut(index + 1) {
            Some(next) => (next.slant, next.auto) = (false, true),
            None => (c.slant_end, c.auto_end) = (false, true),
        }
        index
    });
    prj.layout.frozen.retain(|f| f.key != key);
    Ok(index)
}

/// The parts of the way of `it` that the automatic routing laid ([`RoutedItem::automatic`]).
pub fn automatic_ways(it: &RoutedItem) -> Vec<Vec<V3>> {
    if it.automatic.is_empty() {
        return Vec::new();
    }
    stretch_ways(it, &|_| 1.0, &|n| it.automatic.contains(&n))
}

/// The parts of the way of `it`, laid as `hand` says, that lie in the cable ducts as those of the
/// automatic routing do ([`Hand::is_open`]).
pub fn open_ways(it: &RoutedItem, hand: &Hand) -> Vec<Vec<V3>> {
    if it.controls.len() != hand.points.len() {
        return Vec::new();
    }
    // (It goes over to another route and leaves it on a lane beside the place set on that one.)
    stretch_ways(it, &|n| if hand.points[n].joint.is_some() { BESIDE_JOINT } else { 1.0 }, &|n| hand.is_open(n))
}

/// How far (mm) beside the place set on another route one that follows it may run there.
const BESIDE_JOINT: f32 = 50.0;

/// The parts of the way of `it` that lead to the control points `wanted` (from 0, their number for
/// the one to its end); a control point lies on it at most as far away as `reach` says.
fn stretch_ways(it: &RoutedItem, reach: &dyn Fn(usize) -> f32, wanted: &dyn Fn(usize) -> bool) -> Vec<Vec<V3>> {
    if it.points.len() < 2 {
        return Vec::new();
    }
    let total = grid::length(&it.points);
    let mut from = 0.0;
    let mut out = Vec::new();
    for n in 0..=it.controls.len() {
        if it.missed.contains(&n) {
            continue;
        }
        // (Those on a door lie on no part of `points`.)
        if it.controls.get(n).is_some_and(|q| dist(nearest_on(&it.points, *q), *q) > reach(n)) {
            continue;
        }
        let to = match it.controls.get(n) {
            Some(q) => from + nearest_along(&between(&it.points, from, total), *q),
            None => total,
        };
        if wanted(n) {
            out.push(between(&it.points, from, to));
        }
        from = to;
    }
    out
}

// ---------------------------------------------------------------------- messages

/// The message about stretch `n` (from 0, of `count` control points) that the automatic
/// routing had to lay.
pub fn automatic_message(kind: RouteKind, label: &str, n: usize, count: usize) -> String {
    if n >= count {
        return tr_fmt!("{} {}: the stretch to its end finds no free way with two bends at most: the automatic routing lays it. Add or move a control point, or let the stretch run slanted.", kind.title(), label);
    }
    tr_fmt!("{} {}: the stretch to control point {} finds no free way with two bends at most: the automatic routing lays it. Add or move a control point, or let the stretch run slanted.", kind.title(), label, n + 1)
}

/// What is told of a stretch that goes a long way round for its bends ([`Led::detours`]).
pub fn detour_message(kind: RouteKind, label: &str, n: usize, count: usize, radius: f32) -> String {
    let radius = format!("{radius:.0}");
    if n >= count {
        return tr_fmt!("{} {}: the stretch to its end goes a long way round: on the short one the bend at its control point has no room for the bend radius of {} mm. Move the control point or add one.", kind.title(), label, radius);
    }
    tr_fmt!("{} {}: the stretch to control point {} goes a long way round: on the short one the bends at its ends have no room for the bend radius of {} mm. Move the control point or add one.", kind.title(), label, n + 1, radius)
}

/// What is told of a control point where the route has no room for its bend radius.
pub fn tight_message(kind: RouteKind, label: &str, n: usize, radius: f32) -> String {
    tr_fmt!("{} {} has no room for its bend radius of {} mm at control point {}: move it or the control points beside it.", kind.title(), label, format!("{radius:.0}"), n + 1)
}

pub fn missed_message(kind: RouteKind, label: &str, n: usize) -> String {
    tr_fmt!("Control point {} of {} {} cannot be reached: it lies in something, too near an end of the route, or what it lay on is gone. The route leaves it out. Move or remove it.", n + 1, kind.title(), label)
}

pub fn tighter_message(kind: RouteKind, label: &str, r: f32, radius: f32) -> String {
    tr_fmt!("{} {} has no room for its bend radius of {} mm: it is laid with {} mm. Move its control points or its ends, or let a stretch run slanted.", kind.title(), label, format!("{radius:.0}"), format!("{r:.0}"))
}

pub fn blocked_message(kind: RouteKind, label: &str, end: &str, have: f32, need: f32) -> String {
    tr_fmt!("{} {} has {} mm to run straight out of {}, for its bend radius it needs {} mm. Make room in front of the connection points.", kind.title(), label, format!("{have:.0}"), end, format!("{need:.0}"))
}

pub fn alone_message(kind: RouteKind, label: &str, leader: &str) -> String {
    tr_fmt!("{} {} finds no free place beside {}: it is laid on its own. Make room beside it, or stop following it.", kind.title(), label, leader)
}

#[cfg(test)]
mod tests;
