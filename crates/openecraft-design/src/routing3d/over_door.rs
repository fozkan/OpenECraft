//! Cables from and to a device on the door: along the door and over its hinge, as the wires
//! run there ([`panel::wire_connections`]). What is routed through the space is their way from
//! behind the hinge on; between two places on one leaf they stay on the door.

use super::{add, grid, manual, sub, Class, End, Job, RouteKind, RoutedItem, RoutedWire, V3};
use crate::geom::P;
use crate::model::routing3d::{HandWay, RouteControl};
use crate::model::Project;
use crate::netlist::{Connection, Netlist};
use crate::panel::{self, doors, Carried, Crosser, Enclosure, Face, Layout, Networks, Route};
use std::collections::BTreeMap;

/// An end of a cable, or of a core of one, on the door.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DoorWay {
    /// Where it ends there (enclosure coordinates, door closed).
    pub at: V3,
    /// The direction it leaves its connection points in.
    pub axis: Option<V3>,
    /// Its way along the door, from there to the hinge or to its other end.
    pub route: Route,
    /// It runs on this leaf to its other end and turns with it, instead of over the hinge.
    pub stays: bool,
}

impl End {
    /// Where it ends (layout coordinates): on the door there, not where it comes into the cabinet.
    pub fn place(&self, pos: &[V3]) -> Option<V3> {
        match self.enclosure.zip(self.door.as_ref()) {
            Some((k, d)) => Some(add(d.at, pos[k])),
            None => self.point,
        }
    }
}

impl DoorWay {
    /// Its way on the door from its end there to the hinge (enclosure coordinates, door closed);
    /// empty where it stays on the leaf.
    pub fn to_hinge(&self, e: &Enclosure) -> Vec<V3> {
        if self.stays {
            return Vec::new();
        }
        panel::door_path(e, self.at, self.axis, &self.route, [0.0; 3]).into_iter().take_while(|q| q.1 > 0.5).map(|q| q.0).collect()
    }
}

impl super::RoutedItem {
    /// Its way with its parts on the door (layout coordinates, door closed), first end first, and
    /// how many points at its start and at its end lie on the door.
    pub fn whole_way(&self, layout: &Layout, pos: &[V3]) -> (Vec<V3>, [usize; 2]) {
        let [a, b] = [0, 1].map(|i| self.on_door(layout, pos, i));
        let counts = [a.len(), b.len()];
        (a.into_iter().chain(self.points.iter().copied()).chain(b.into_iter().rev()).collect(), counts)
    }

    /// The part of its way at its end `i` that lies on the door before it crosses the hinge
    /// (layout coordinates, door closed), from that end on.
    pub fn on_door(&self, layout: &Layout, pos: &[V3], i: usize) -> Vec<V3> {
        let end = &self.ends[i];
        let Some((k, d)) = end.enclosure.zip(end.door.as_ref()) else { return Vec::new() };
        d.to_hinge(&layout.enclosures[k]).into_iter().map(|q| add(q, pos[k])).collect()
    }
}

/// A stretch of the whole way of a route, its parts on a door with it.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// The enclosure it starts in, as [`super::RoutedItem::stretches`] has it.
    pub leg: Option<usize>,
    /// It lies on a door and turns with it: the enclosure and its leaf.
    pub door: Option<(usize, usize)>,
    /// Layout coordinates, door closed.
    pub points: Vec<V3>,
}

impl super::RoutedItem {
    /// It is routed from the second end of its wire to the first one: the control points go from
    /// the first one on.
    pub(super) fn turned_round(&self) -> bool {
        let tag = |at: &str| crate::model::device_ref::point_tag(at).to_string();
        let Some((from, _)) = self.key.split_once('|').filter(|_| self.wire.is_some()) else { return false };
        tag(from) != tag(&self.ends[0].tag) && tag(from) == tag(&self.ends[1].tag)
    }

    /// The end its control points begin at (0) or end at (1).
    pub fn end_of_points(&self, end: usize) -> &End {
        &self.ends[if self.turned_round() { 1 - end } else { end }]
    }

    /// Its whole way, on the doors too, in the order of its control points.
    pub fn ways(&self, layout: &Layout, pos: &[V3]) -> Vec<Way> {
        let leaf = |i: usize| {
            let (k, d) = self.ends[i].enclosure.zip(self.ends[i].door.as_ref())?;
            Some((k, doors::leaf_index(layout.enclosures.get(k)?, d.at[0]), d))
        };
        let on = [leaf(0), leaf(1)];
        let mut out: Vec<Way> = match on {
            [Some((k, l, a)), Some((_, _, b))] if a.stays => {
                let points = match self.points.is_empty() {
                    true => panel::door_jumper_path(&layout.enclosures[k], a.at, b.at, (a.axis, b.axis), &a.route).into_iter().map(|q| add(q, pos[k])).collect(),
                    false => self.points.clone(),
                };
                vec![Way { leg: None, door: Some((k, l)), points }]
            }
            _ => {
                let door = |i: usize| on[i].map(|(k, l, _)| Way { leg: None, door: Some((k, l)), points: self.on_door(layout, pos, i) });
                let last = door(1).map(|mut w| {
                    w.points.reverse();
                    w
                });
                let inside = self.stretches().into_iter().map(|(leg, points)| Way { leg, door: None, points: points.to_vec() });
                door(0).into_iter().chain(inside).chain(last).collect()
            }
        };
        out.retain(|w| !w.points.is_empty());
        if self.turned_round() {
            out.reverse();
            out.iter_mut().for_each(|w| w.points.reverse());
        }
        out
    }

    /// Where its whole way begins and ends, in the order of its control points.
    pub fn whole_ends(&self, layout: &Layout, pos: &[V3]) -> Option<[V3; 2]> {
        let ways = self.ways(layout, pos);
        Some([*ways.first()?.points.first()?, *ways.last()?.points.last()?])
    }
}

/// The ways on the door of the wire `w` for the ends of its route.
pub(super) fn of_wire(w: &RoutedWire, ends: &mut [End; 2]) {
    let stays = w.on_door();
    let way = |at: Option<V3>, axis, route: &Option<Route>| Some(Box::new(DoorWay { at: at?, axis, route: route.clone()?, stays }));
    let mut doors = [way(w.door.0, w.axes.0, &w.door_routes.0), way(w.door.1, w.axes.1, &w.door_routes.1)];
    if stays {
        // (Its way is that of its first end.)
        doors[1] = doors[0].as_ref().zip(w.door.1).map(|(d, at)| Box::new(DoorWay { at, axis: w.axes.1, ..(**d).clone() }));
    }
    let tag = |at: &str| crate::model::device_ref::point_tag(at).to_string();
    if tag(&ends[0].tag) != tag(&w.from) && tag(&ends[1].tag) == tag(&w.from) {
        doors.reverse();
    }
    for (end, door) in ends.iter_mut().zip(doors) {
        end.door = door;
    }
}

/// What runs along a door, for one that follows it there.
pub(super) struct DoorLine<'a> {
    /// Enclosure, place on the door and way there of both ends.
    pub ends: [(usize, Option<V3>, Option<&'a Route>); 2],
    /// It stays on the door.
    pub whole: bool,
    pub half: f32,
}

impl<'a> DoorLine<'a> {
    pub fn of_wire(w: &'a RoutedWire) -> Self {
        let ends = [(w.enclosure, w.door.0, w.door_routes.0.as_ref()), (w.last_enclosure(), w.door.1, w.door_routes.1.as_ref())];
        DoorLine { ends, whole: w.on_door(), half: crate::harness::outer_diameter(&w.cross_section) / 2.0 }
    }

    fn of_job(j: &'a Job) -> Self {
        Self::of_ends(&j.ends, j.diameter)
    }

    fn of_ends(ends: &'a [End; 2], diameter: f32) -> Self {
        let whole = stay(ends);
        let ends = ends.each_ref().map(|e| (e.enclosure.unwrap_or_default(), e.door.as_ref().map(|d| d.at), e.door.as_ref().map(|d| &d.route).filter(|r| !r.points.is_empty())));
        DoorLine { ends, whole, half: diameter / 2.0 }
    }
}

/// The job runs beside the route `lead`, one of `jobs` or `around` them, on the door, as `hand` says: where
/// that one stays there or its stretch followed ends there, nothing in the cabinet could be followed.
pub(super) fn beside_there(prj: &Project, wiring: &[RoutedWire], jobs: &[Job], around: &[RoutedItem], job: &Job, lead: &str, hand: &manual::Hand) -> bool {
    let line = |wire: Option<usize>, ends, diameter| wire.and_then(|w| wiring.get(w)).map_or_else(|| DoorLine::of_ends(ends, diameter), DoorLine::of_wire);
    let in_jobs = jobs.iter().find(|j| j.key == lead).map(|j| line(j.wire, &j.ends, j.diameter));
    let leader = in_jobs.or_else(|| around.iter().find(|i| i.key == lead).map(|i| line(i.wire, &i.ends, i.diameter)));
    let mine = line(job.wire, &job.ends, job.diameter);
    if leader.as_ref().is_some_and(|l| side_by_side(&mine, l)) {
        return true;
    }
    let led = leader.filter(|l| l.whole).and_then(|l| manual::beside_on_door(&prj.layout, &mine, &l, hand, &manual::Lanes::default()));
    // (Its own points: both of its ends come to the other one at the same place.)
    led.is_some_and(|c| c.points != hand.points)
}

/// Both run over the hinge, and beside each other on the door before it.
fn side_by_side(a: &DoorLine, b: &DoorLine) -> bool {
    // How far apart (mm) their sides may lie and how long they run so.
    const APART: f32 = 12.0;
    const FOR: f32 = 20.0;
    let on = |l: &DoorLine, k: usize| l.ends.iter().filter(|e| e.0 == k).filter_map(|e| e.2).flat_map(|r| r.points.windows(2).map(|s| [s[0], s[1]])).collect::<Vec<_>>();
    let near = APART + a.half + b.half;
    !a.whole && !b.whole && a.ends.iter().filter(|e| e.2.is_some()).any(|e| {
        let theirs = on(b, e.0);
        on(a, e.0).iter().any(|[p, q]| {
            theirs.iter().any(|[r, s]| {
                let run = |p: f32, q: f32, r: f32, s: f32| p.max(q).min(r.max(s)) - p.min(q).max(r.min(s));
                let level = |u: f32, v: f32| (u - v).abs() < 0.5;
                level(p.y, q.y) && level(r.y, s.y) && (p.y - r.y).abs() <= near && run(p.x, q.x, r.x, s.x) >= FOR || level(p.x, q.x) && level(r.x, s.x) && (p.x - r.x).abs() <= near && run(p.y, q.y, r.y, s.y) >= FOR
            })
        })
    })
}

/// The lanes of `job` beside the routes it follows on a door ([`manual::remember`]).
pub(super) fn kept_lanes(prj: &Project, wiring: &[RoutedWire], job: &Job, bend_radius: f32) -> Option<HandWay> {
    let line = job.wire.and_then(|w| wiring.get(w)).map_or_else(|| DoorLine::of_job(job), DoorLine::of_wire);
    let lanes = line.ends.iter().find_map(|e| e.2.filter(|r| !r.lanes.is_empty())).map(|r| r.lanes.clone())?;
    let rule = prj.layout.laying_rule(&job.key)?;
    Some(HandWay { laid_by: rule.laying(), diameter: job.diameter, bend_radius, lanes, ..Default::default() })
}

/// The route stays on a leaf of the door.
fn stay(ends: &[End; 2]) -> bool {
    ends.iter().any(|e| e.door.as_ref().is_some_and(|d| d.stays))
}

/// The end of the job runs over the hinge of a door.
pub(super) fn over_hinge(end: &End) -> bool {
    end.door.as_ref().is_some_and(|d| !d.stays)
}

/// Where the ends of a route lie on a door: the enclosure and the place in it.
type OnDoor = [Option<(usize, V3)>; 2];

/// Where the ends of a job lie on the door of an enclosure (enclosure coordinates).
fn places(prj: &Project, pos: &[V3], j: &Job, stripped: [bool; 2]) -> OnDoor {
    [0, 1].map(|i| {
        let end = &j.ends[i];
        let k = end.enclosure.filter(|&k| !prj.layout.enclosures[k].is_room())?;
        // Where a sheath is stripped it ends at the place set for it, not at the device.
        let mark = match &j.core {
            Some(c) if i == 0 => Some((c.cable.as_str(), c.end)),
            None if stripped[i] => Some((j.key.as_str(), i)),
            _ => None,
        };
        let on_door = match mark {
            Some((cable, end)) => manual::control(&prj.layout, cable).and_then(|c| c.strip[end]).is_some_and(|m| m.on_door()),
            None => prj.layout.enclosures[k].item(end.item?).is_some_and(|it| it.face == Face::Door),
        };
        end.point.filter(|_| on_door).map(|q| (k, sub(q, pos[k])))
    })
}

/// The way of a cable of this class between two points on the door of the enclosure `k`, over the network there.
fn on_door(networks: &Networks, class: Class, k: usize, from: P, to: P) -> Route {
    networks.along_door(k, from, to, Some(Carried { kind: RouteKind::Cable, class }))
}

/// Leads the ends of the job on the door along it, where no points lead it over the network of the door.
fn lead(prj: &Project, pos: &[V3], networks: &Networks, j: &mut Job, on: OnDoor, control: Option<&RouteControl>) {
    let class = j.class;
    let looped = prj.layout.routing.hinge_loop || control.is_some_and(|c| !c.points.is_empty() || c.follow.is_some());
    let (_, radius) = j.area_radius(&prj.layout.routing);
    // Out of the connection points; from the end of a sheath the way its cores need not go.
    let axis = |j: &Job, i: usize| j.ends[i].leave;
    if let [Some((k, a)), Some((l, b))] = on {
        let e = &prj.layout.enclosures[k];
        if k == l && doors::leaf_index(e, a[0]) == doors::leaf_index(e, b[0]) {
            let axes = [axis(j, 0), axis(j, 1)];
            let mut route = Route { points: Vec::new(), plate_length: 0.0, via_ducts: false, runs: Vec::new(), space: Vec::new(), looped, lift: 0.0, lanes: Vec::new() };
            // (From the end of a sheath in no duct a core finds its way through the space.)
            if j.core.is_none() || control.is_some_and(|c| c.points.iter().any(|q| q.on_door())) {
                route = panel::route_along_door(e, [(a, axes[0]), (b, axes[1])], control, looped, radius, &|s, t| on_door(networks, class, k, s, t));
                // The length of a fixed way is that of its points: what the lengths set for its
                // paths add to it is counted here.
                if !route.space.is_empty() && e.paths.iter().any(|x| !x.closed && x.length > 0.0) {
                    j.extra += route.plate_length - crate::parts::vec3::path_length(&route.space);
                }
                let way = panel::door_jumper_path(e, a, b, (axes[0], axes[1]), &route);
                j.fixed = Some(grid::simplify(way.into_iter().map(|q| add(q, pos[k])).collect()));
            }
            let none = Route { points: Vec::new(), runs: Vec::new(), ..route.clone() };
            j.ends[0].door = Some(Box::new(DoorWay { at: a, axis: axes[0], route, stays: true }));
            j.ends[1].door = Some(Box::new(DoorWay { at: b, axis: axes[1], route: none, stays: true }));
            return;
        }
    }
    for (i, place) in on.into_iter().enumerate() {
        let Some((k, at)) = place else { continue };
        let axis = axis(j, i);
        let who = Crosser { carried: Carried { kind: RouteKind::Cable, class }, steps: &j.crossing };
        let (route, inside, length, by) = panel::cable_over_door(&prj.layout.enclosures[k], at, axis, (control, i == 1, who), looped, radius, &|s, t| on_door(networks, class, k, s, t));
        j.crossed.add(by);
        j.extra += length;
        let end = &mut j.ends[i];
        (end.point, end.leave) = (Some(add(inside, pos[k])), None);
        end.door = Some(Box::new(DoorWay { at, axis, route, stays: false }));
    }
}

/// The points the cores of a cable run through whose sheath ends at `from` in a cable duct on the
/// door of `e`: along the ducts the way to the middle `to` of their connection points, so that
/// they leave them through the slots beside their device and not through the cover. `at`: the
/// connection point of the core. `None`: the sheath ends in no duct, or its wall.
fn through_ducts(e: &Enclosure, from: V3, to: V3, at: V3, on_door: &dyn Fn(P, P) -> Route) -> Option<Vec<crate::model::routing3d::ControlPoint>> {
    use crate::model::routing3d::{ControlPoint, Surface};
    const WALL: f32 = 4.0;
    let inside = |d: &panel::PanelItem| (d.x + WALL..=d.x + d.w - WALL).contains(&from[0]) && (d.y + WALL..=d.y + d.h - WALL).contains(&from[1]);
    e.items.iter().find(|d| d.kind == panel::ItemKind::Duct && d.face == Face::Door && inside(d))?;
    let way = panel::route_along_door(e, [(from, None), (to, None)], None, false, 0.0, on_door).points;
    let mut corners: Vec<[f32; 2]> = way.get(1..way.len().checked_sub(1)?)?.iter().map(|q| [q.x, q.y]).collect();
    // The last one beside the own connection point of the core.
    if let Some((last, end)) = corners.last_mut().zip(way.last()) {
        let across = usize::from((end.y - last[1]).abs() < (end.x - last[0]).abs());
        last[across] = at[across];
    }
    // (The first ones lead from the place in the duct to its middle.)
    let corners = corners.into_iter().skip_while(|q| (q[0] - from[0]).hypot(q[1] - from[1]) < 2.0 * WALL);
    Some(corners.map(|q| ControlPoint { enclosure: e.id, at: [q[0], q[1], 0.0], on: Some(Surface::Face(Face::Door)), ..Default::default() }).collect())
}

/// Leads the cables and their cores that end on a door along it and over its hinge, those that
/// follow another route there beside it.
pub(super) fn lead_jobs(prj: &Project, pos: &[V3], wiring: &[RoutedWire], jobs: &mut [Job]) {
    let stripped: Vec<(String, usize)> = jobs.iter().filter_map(|j| j.core.as_ref().map(|c| (c.cable.clone(), c.end))).collect();
    let networks = Networks::new(&prj.layout);
    // Where the connection points of the cores that part at an end lie on average.
    let mut middles: BTreeMap<(String, usize), V3> = BTreeMap::new();
    for key in &stripped {
        let at: Vec<V3> = jobs.iter().filter(|j| j.core.as_ref().is_some_and(|c| (&c.cable, c.end) == (&key.0, key.1))).filter_map(|j| j.ends[1].point).collect();
        if let Some(sum) = at.iter().copied().reduce(add) {
            middles.insert(key.clone(), sum.map(|v| v / at.len() as f32));
        }
    }
    let mut plain: BTreeMap<usize, (Job, OnDoor)> = BTreeMap::new();
    for (n, j) in jobs.iter_mut().enumerate().filter(|(_, j)| j.kind == RouteKind::Cable || j.core.is_some()) {
        let on = places(prj, pos, j, [0, 1].map(|i| j.core.is_none() && stripped.contains(&(j.key.clone(), i))));
        if on != [None; 2] {
            plain.insert(n, (j.clone(), on));
            let mut control = manual::control(&prj.layout, &j.key);
            if let (Some(c), [Some((k, a)), Some((l, b))], false) = (&j.core, on, control.as_ref().is_some_and(|c| c.points.iter().any(|q| q.on_door()))) {
                let middle = middles.get(&(c.cable.clone(), c.end)).map_or(b, |m| sub(*m, pos[k]));
                if let Some(points) = through_ducts(&prj.layout.enclosures[k], a, middle, b, &|s, t| on_door(&networks, j.class, k, s, t)).filter(|_| k == l) {
                    control = Some(RouteControl { points, ..control.unwrap_or_default() });
                }
            }
            lead(prj, pos, &networks, j, on, control.as_ref());
        }
    }
    if plain.is_empty() || !prj.layout.follows() {
        return;
    }
    let hands = manual::hands(&prj.layout, &|k| jobs.iter().any(|j| j.key == k));
    let order = manual::order_on_doors(&jobs.iter().map(|j| j.key.as_str()).collect::<Vec<_>>(), &hands);
    let line = |jobs: &[Job], j: usize, lanes: &mut manual::Lanes| lanes.add(&DoorLine::of_job(&jobs[j]));
    // (The cables first: the wires beside them keep clear of them, [`wires_beside_cables`].)
    let mut lanes = manual::Lanes::default();
    for n in (0..jobs.len()).filter(|n| jobs[*n].kind == RouteKind::Cable) {
        if hands.get(&jobs[n].key).map_or_else(|| manual::followed(&hands, &jobs[n].key), |h| h.leader.is_none()) {
            line(jobs, n, &mut lanes);
        }
    }
    for n in order {
        let (Some((job, on)), Some(h)) = (plain.get(&n), hands.get(&jobs[n].key)) else { continue };
        let Some(l) = h.leader.as_ref().and_then(|l| jobs.iter().position(|j| j.key == *l)) else { continue };
        let of = |j: &'_ Job| j.wire.and_then(|w| wiring.get(w)).map(DoorLine::of_wire);
        let led = manual::further_on_door(&prj.layout, &DoorLine::of_job(&jobs[n]), h, &lanes, &mut |key, with| {
            if let Some(j) = jobs.iter().find(|j| j.key == key) {
                with(&of(j).unwrap_or_else(|| DoorLine::of_job(j)));
            }
        });
        let leader = of(&jobs[l]).unwrap_or_else(|| DoorLine::of_job(&jobs[l]));
        let beside = manual::beside_on_door(&prj.layout, &DoorLine::of_job(&jobs[n]), &leader, &led, &lanes);
        if let Some(control) = beside.or_else(|| led.own_on_door(h)) {
            let mut again = job.clone();
            lead(prj, pos, &networks, &mut again, *on, Some(&control));
            jobs[n] = again;
        }
        line(jobs, n, &mut lanes);
    }
}

/// The wires that follow a cable along a leaf of a door run beside it there, and those that
/// follow such a wire beside that one (the ones that follow wires only do already,
/// [`manual::follow_doors`]).
pub fn wires_beside_cables(prj: &Project, wiring: &mut [RoutedWire], conns: &[Connection], open: &Netlist) {
    let follows = |c: &RouteControl| c.follow.as_ref().is_some_and(|f| prj.cable(f).is_some());
    if !prj.layout.laid().iter().any(follows) {
        return;
    }
    let jobs = super::jobs(prj, wiring, conns, open);
    let hands = manual::hands(&prj.layout, &|k| jobs.iter().any(|j| j.key == k));
    let at = |key: &str| jobs.iter().position(|j| j.key == key);
    let cables = panel::crossings::CableClasses::of(prj, conns);
    let mut moved: Vec<usize> = Vec::new();
    let mut lanes = manual::Lanes::default();
    for j in jobs.iter().filter(|j| hands.contains_key(&j.key) || manual::followed(&hands, &j.key)) {
        match j.wire.and_then(|w| wiring.get(w)) {
            None if j.kind == RouteKind::Cable => lanes.add(&DoorLine::of_job(j)),
            // (Those that go beside a cable below have no place yet.)
            Some(w) if hands.get(&j.key).is_none_or(|h| h.leader.is_none()) => lanes.add(&DoorLine::of_wire(w)),
            _ => {}
        }
    }
    for n in manual::order_on_doors(&jobs.iter().map(|j| j.key.as_str()).collect::<Vec<_>>(), &hands) {
        let Some((i, h)) = jobs[n].wire.zip(hands.get(&jobs[n].key)).filter(|(i, _)| wiring[*i].bundled.is_none()) else { continue };
        let Some(l) = h.leader.as_deref().and_then(at) else { continue };
        let leader = match jobs[l].wire {
            Some(w) if moved.contains(&w) => DoorLine::of_wire(&wiring[w]),
            None if jobs[l].kind == RouteKind::Cable => DoorLine::of_job(&jobs[l]),
            _ => {
                lanes.add(&DoorLine::of_wire(&wiring[i]));
                continue;
            }
        };
        let led = manual::further_on_door(&prj.layout, &DoorLine::of_wire(&wiring[i]), h, &lanes, &mut |key, with| {
            if let Some(j) = jobs.iter().find(|j| j.key == key) {
                with(&j.wire.and_then(|w| wiring.get(w)).map_or_else(|| DoorLine::of_job(j), DoorLine::of_wire));
            }
        });
        let beside = manual::beside_on_door(&prj.layout, &DoorLine::of_wire(&wiring[i]), &leader, &led, &lanes);
        let Some(control) = beside.or_else(|| led.own_on_door(h)) else {
            lanes.add(&DoorLine::of_wire(&wiring[i]));
            continue;
        };
        let ends = (&wiring[i].from, &wiring[i].to);
        let name = |p| crate::netlist::pin_designation(prj, p);
        let Some(conn) = conns.iter().find(|c| name(c.a) == *ends.0 && name(c.b) == *ends.1) else { continue };
        if let Some(w) = panel::wire_led(prj, conn, &control, &cables).routed.pop() {
            wiring[i] = w;
            moved.push(i);
        }
        lanes.add(&DoorLine::of_wire(&wiring[i]));
    }
}
