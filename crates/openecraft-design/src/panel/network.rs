//! The routing network of the mounting plate of an enclosure (roadmap 2.27): its cable
//! ducts by themselves and the routing paths drawn between them, as a graph that is built
//! once and searched for every wire and hose. Nothing of it is stored.

use super::{closest_on_segment, direct_route, item_box, manhattan, DuctRun, Enclosure, EnclosureExt, Face, ItemKind, Layout, PanelItem, Route, WireEnd, DUCT_PROFILE};
use crate::geom::{p, P};
use crate::model::potentials::PotentialKind;
use crate::model::routing3d::{Class, RouteKind, RoutingPath};
use crate::model::Project;
use crate::parts::vec3::{add, dist, dot, path_length, scale, segment_in_box, segments_closest, sub, V3};
use crate::shortest::{self, reach, Length};
use std::cell::OnceCell;
use std::collections::HashMap;

/// A routing path joins a cable duct or another path it comes this near to, mm.
pub const JOIN: f32 = 5.0;

/// What is laid: it takes only the routing paths meant for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Carried {
    pub kind: RouteKind,
    pub class: Class,
}

impl Carried {
    pub const TUBE: Carried = Carried { kind: RouteKind::Tube, class: Class::Fluid };

    /// A wire on `net`, or a core of `cable`.
    pub fn laid(prj: &Project, cable: &str, net: &str) -> Carried {
        Carried { kind: if cable.is_empty() { RouteKind::Wire } else { RouteKind::Cable }, class: class_of_net(prj, net) }
    }

    fn may_use(self, path: &RoutingPath) -> bool {
        path.kind.accepts(self.kind) && (path.classes.is_empty() || path.classes.contains(&self.class))
    }
}

/// Class of a connection from its potential (kind and voltage).
pub fn class_of_net(prj: &Project, net: &str) -> Class {
    let Some(p) = prj.potential(net) else { return Class::Control };
    let volts: f32 = p.voltage.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>().parse().unwrap_or(0.0);
    let ac = p.voltage.to_ascii_uppercase().contains("AC");
    match p.kind {
        PotentialKind::L | PotentialKind::N | PotentialKind::Pe => Class::Power,
        PotentialKind::Signal => Class::Signal,
        _ if (ac && volts > 50.0) || volts > 120.0 => Class::Power,
        _ => Class::Control,
    }
}

/// A duct or path run along on the way: its nodes, each with the edge to it from the one before,
/// and where it was entered for each node it is left at.
struct Along {
    line: Vec<(usize, Way)>,
    entered: HashMap<usize, usize>,
}

/// What an edge runs along.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// Over the plate: into a duct, from one duct or path to another.
    Across,
    Duct(usize),
    /// A path, and the duct this stretch of it runs along inside: it fills that duct.
    Path(usize, Option<usize>),
}

#[derive(Clone, Copy, Debug)]
struct Edge {
    to: usize,
    len: f32,
    way: Way,
}

/// The ducts and open routing paths of an enclosure as a graph.
pub struct Network<'a> {
    enclosure: &'a Enclosure,
    ducts: Vec<&'a PanelItem>,
    paths: Vec<&'a RoutingPath>,
    /// Points on the centre lines; the first two stand for the ends of a wire.
    nodes: Vec<P>,
    /// Height of the nodes of paths above the plate.
    heights: Vec<Option<f32>>,
    edges: Vec<Vec<Edge>>,
    /// The nodes of each duct along its axis.
    on_duct: Vec<Vec<usize>>,
    /// The nodes of each path along it.
    on_path: Vec<Vec<usize>>,
}

/// The ducts and paths a way is led through, in order, and those it keeps out of, by id
/// ([`super::route_rules`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Steps {
    pub through: Vec<u64>,
    pub avoid: Vec<u64>,
}

/// The length of a way over the plate: weighted, which decides, and real.
#[derive(Clone, Copy, Debug)]
struct Span {
    weighted: f32,
    real: f32,
}

impl Length for Span {
    type Key = u32;
    const UNREACHED: Span = Span { weighted: f32::INFINITY, real: 0.0 };

    fn plus(self, step: Span) -> Span {
        Span { weighted: self.weighted + step.weighted, real: self.real + step.real }
    }

    /// Not negative: the bits order as the numbers do.
    fn key(self) -> u32 {
        self.weighted.to_bits()
    }
}

/// A stretch of the network between two of its nodes ([`Network::drawn`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    /// The cable duct or routing path it is of.
    pub object: u64,
    pub path: bool,
    /// Its ends, enclosure coordinates: a duct's at half its depth.
    pub ends: [V3; 2],
    /// Of a duct: the stretch along its axis ([`DuctRun`]).
    pub span: (f32, f32),
}

type Reached = shortest::Reached<Span, Way>;

fn axis(duct: &PanelItem, q: P) -> f32 {
    if duct.horizontal() { q.x } else { q.y }
}

/// The stretch of `duct` from `a` to `b` along its axis, the lower end first.
fn stretch(duct: &PanelItem, a: P, b: P) -> (f32, f32) {
    let (s, t) = duct.center_line();
    let (s, t) = (axis(duct, s), axis(duct, t));
    let (a, b) = (axis(duct, a), axis(duct, b));
    (a.min(b).max(s.min(t)), a.max(b).min(s.max(t)))
}

/// The nodes of the way found in `parts`, with the way to each: from the end back to the start,
/// between two parts along the duct or path between them.
fn trace(parts: &[Reached], runs_along: &[Along]) -> Option<Vec<(usize, Way)>> {
    let mut path = vec![(1usize, Way::Across)];
    for (k, part) in parts.iter().enumerate().rev() {
        loop {
            let last = path.len() - 1;
            let Some((before, way)) = part.before[path[last].0] else { break };
            path[last].1 = way;
            path.push((before, Way::Across));
        }
        let Some(Along { line, entered }) = k.checked_sub(1).map(|h| &runs_along[h]) else { break };
        // Back along the duct or path to where it was entered.
        let left = path[path.len() - 1].0;
        let mut j = line.iter().position(|x| x.0 == left)?;
        let i = *entered.get(&j)?;
        while j != i {
            let last = path.len() - 1;
            path[last].1 = line[if j > i { j } else { j + 1 }].1;
            j = if j > i { j - 1 } else { j + 1 };
            path.push((line[j].0, Way::Across));
        }
    }
    path.reverse();
    Some(path)
}

impl Way {
    /// It runs along the duct or path `other`, a duct also on a path inside it.
    fn along(self, other: Way) -> bool {
        match (self, other) {
            (Way::Duct(a) | Way::Path(_, Some(a)), Way::Duct(b)) => a == b,
            (Way::Path(a, _), Way::Path(b, _)) => a == b,
            _ => false,
        }
    }
}

impl<'a> Network<'a> {
    pub fn new(e: &'a Enclosure) -> Network<'a> {
        let ducts: Vec<&PanelItem> = e.items.iter().filter(|i| i.kind == ItemKind::Duct && i.face == Face::Plate).collect();
        let paths = if ducts.is_empty() { Vec::new() } else { e.paths.iter().filter(|x| !x.closed && x.points.len() > 1).collect() };
        let mut net = Network { enclosure: e, on_duct: vec![Vec::new(); ducts.len()], on_path: Vec::new(), ducts, paths, nodes: vec![P::default(); 2], heights: vec![None; 2], edges: vec![Vec::new(); 2] };
        for di in 0..net.ducts.len() {
            let (s, t) = net.ducts[di].center_line();
            net.duct_node(di, s);
            net.duct_node(di, t);
        }
        net.join_ducts();
        net.join_paths();
        for di in 0..net.ducts.len() {
            let duct = net.ducts[di];
            let mut list = std::mem::take(&mut net.on_duct[di]);
            list.sort_by(|&x, &y| axis(duct, net.nodes[x]).total_cmp(&axis(duct, net.nodes[y])));
            for w in list.windows(2) {
                net.edge(w[0], w[1], net.nodes[w[0]].dist(net.nodes[w[1]]), Way::Duct(di));
            }
            net.on_duct[di] = list;
        }
        net
    }

    fn node(&mut self, q: P, height: Option<f32>) -> usize {
        self.nodes.push(q);
        self.heights.push(height);
        self.edges.push(Vec::new());
        self.nodes.len() - 1
    }

    fn duct_node(&mut self, di: usize, q: P) -> usize {
        let n = self.node(q, None);
        self.on_duct[di].push(n);
        n
    }

    fn edge(&mut self, a: usize, b: usize, len: f32, way: Way) {
        self.edges[a].push(Edge { to: b, len, way });
        self.edges[b].push(Edge { to: a, len, way });
    }

    /// Junctions between ducts (crossing, T or touching at the ends).
    fn join_ducts(&mut self) {
        for i in 0..self.ducts.len() {
            for j in i + 1..self.ducts.len() {
                let (ra, rb) = (self.ducts[i].rect().expand(1.0), self.ducts[j].rect().expand(1.0));
                let overlap = ra.min.x <= rb.max.x && rb.min.x <= ra.max.x && ra.min.y <= rb.max.y && rb.min.y <= ra.max.y;
                if !overlap {
                    continue;
                }
                let (ai, aj) = (self.ducts[i].center_line(), self.ducts[j].center_line());
                // Closest pair of points between the two centre lines (good enough for
                // axis parallel ducts).
                let candidates = [aj.0, aj.1, closest_on_segment(ai.0, aj.0, aj.1), closest_on_segment(ai.1, aj.0, aj.1)];
                let mut best: Option<(P, P, f32)> = None;
                for c in candidates {
                    let on_i = closest_on_segment(c, ai.0, ai.1);
                    let on_j = closest_on_segment(on_i, aj.0, aj.1);
                    let dist = manhattan(on_i, on_j);
                    if best.map(|bst| dist < bst.2).unwrap_or(true) {
                        best = Some((on_i, on_j, dist));
                    }
                }
                if let Some((pi, pj, dist)) = best {
                    let (ni, nj) = (self.duct_node(i, pi), self.duct_node(j, pj));
                    self.edge(ni, nj, dist, Way::Across);
                }
            }
        }
    }

    /// The paths with their corners, joined where they lie in a duct (or beside it by less
    /// than [`JOIN`]) and where they meet each other.
    fn join_paths(&mut self) {
        let e = self.enclosure;
        let boxes: Vec<(V3, V3)> = self.ducts.iter().map(|d| item_box(e, d)).map(|(lo, hi)| (lo.map(|v| v - JOIN), hi.map(|v| v + JOIN))).collect();
        // Of each path the stretches that run along a duct inside it, by their way along the path.
        let mut inside: Vec<Vec<(f32, f32, usize)>> = vec![Vec::new(); self.paths.len()];
        // Of each path its nodes with their way along it.
        let mut stops: Vec<Vec<(f32, usize)>> = vec![Vec::new(); self.paths.len()];
        let starts: Vec<Vec<f32>> = self.paths.iter().map(|x| x.points.windows(2).scan(0.0, |at, s| { let start = *at; *at += dist(s[0], s[1]); Some(start) }).collect()).collect();
        for pi in 0..self.paths.len() {
            let points = &self.paths[pi].points;
            for (k, s) in points.windows(2).enumerate() {
                let (a, d) = (s[0], sub(s[1], s[0]));
                let len = dist(s[0], s[1]);
                let corner = self.path_node(a);
                stops[pi].push((starts[pi][k], corner));
                for (di, bx) in boxes.iter().enumerate() {
                    let Some((t0, t1)) = segment_in_box(s[0], s[1], *bx) else { continue };
                    let (c0, c1) = self.ducts[di].center_line();
                    let flat = |q: V3| { let q = e.over_plate(q).0; [q.x, q.y, 0.0] };
                    let (fa, fb) = (flat(s[0]), flat(s[1]));
                    let nearest = segments_closest(fa, sub(fb, fa), [c0.x, c0.y, 0.0], [c1.x - c0.x, c1.y - c0.y, 0.0]).0.clamp(t0, t1);
                    // Along the duct it can be left at either end of the stretch.
                    let mut joined: Vec<P> = Vec::new();
                    for t in [nearest, t0, t1] {
                        let q = add(a, scale(d, t));
                        let on_duct = closest_on_segment(e.over_plate(q).0, c0, c1);
                        if joined.iter().any(|x| x.same(on_duct)) {
                            continue;
                        }
                        joined.push(on_duct);
                        let (np, nd) = (self.path_node(q), self.duct_node(di, on_duct));
                        stops[pi].push((starts[pi][k] + t * len, np));
                        self.edge(np, nd, manhattan(self.nodes[np], on_duct), Way::Across);
                    }
                    let on = |t: f32| closest_on_segment(e.over_plate(add(a, scale(d, t))).0, c0, c1);
                    if let Some((t0, t1)) = segment_in_box(s[0], s[1], item_box(e, self.ducts[di])).filter(|&(t0, t1)| !on(t0).same(on(t1))) {
                        inside[pi].push((starts[pi][k] + t0 * len, starts[pi][k] + t1 * len, di));
                    }
                }
                for pj in 0..pi {
                    for (l, o) in self.paths[pj].points.windows(2).enumerate() {
                        let other = sub(o[1], o[0]);
                        let (t, u) = segments_closest(a, d, o[0], other);
                        let (q, r) = (add(a, scale(d, t)), add(o[0], scale(other, u)));
                        let gap = dist(q, r);
                        if gap < JOIN {
                            let (nq, nr) = (self.path_node(q), self.path_node(r));
                            stops[pi].push((starts[pi][k] + t * len, nq));
                            stops[pj].push((starts[pj][l] + u * dist(o[0], o[1]), nr));
                            self.edge(nq, nr, gap, Way::Across);
                        }
                    }
                }
            }
            let last = self.path_node(points[points.len() - 1]);
            stops[pi].push((path_length(points), last));
        }
        for (pi, mut list) in stops.into_iter().enumerate() {
            let drawn = path_length(&self.paths[pi].points);
            let factor = if self.paths[pi].length > 0.0 && drawn > 0.0 { self.paths[pi].length / drawn } else { 1.0 };
            list.sort_by(|x, y| x.0.total_cmp(&y.0));
            for w in list.windows(2) {
                let middle = (w[0].0 + w[1].0) / 2.0;
                let duct = inside[pi].iter().find(|x| x.0 <= middle && middle <= x.1).map(|x| x.2);
                self.edge(w[0].1, w[1].1, (w[1].0 - w[0].0) * factor, Way::Path(pi, duct));
            }
            self.on_path.push(list.into_iter().map(|x| x.1).collect());
        }
    }

    fn path_node(&mut self, q: V3) -> usize {
        let (q, above) = self.enclosure.over_plate(q);
        self.node(q, Some(above))
    }

    /// The network as it is drawn: its stretches and its junctions (enclosure coordinates).
    pub fn drawn(&self) -> (Vec<Drawn>, Vec<V3>) {
        let mut depth: Vec<Option<f32>> = vec![None; self.nodes.len()];
        for (di, on) in self.on_duct.iter().enumerate() {
            let (lo, hi) = item_box(self.enclosure, self.ducts[di]);
            on.iter().for_each(|&n| depth[n] = Some((lo[2] + hi[2]) / 2.0));
        }
        let at = |n: usize| {
            let q = self.enclosure.plate_point(self.nodes[n], self.heights[n].unwrap_or(0.0));
            [q[0], q[1], depth[n].unwrap_or(q[2])]
        };
        let (mut lines, mut junctions): (Vec<Drawn>, Vec<V3>) = Default::default();
        for (a, edges) in self.edges.iter().enumerate() {
            for e in edges.iter().filter(|e| e.to > a) {
                let ends = [at(a), at(e.to)];
                match e.way {
                    Way::Across => ends.into_iter().for_each(|q| {
                        if junctions.iter().all(|j| dist(*j, q) > 1.0) {
                            junctions.push(q);
                        }
                    }),
                    _ if dist(ends[0], ends[1]) < 0.01 => {}
                    Way::Duct(di) => lines.push(Drawn { object: self.ducts[di].id, path: false, ends, span: stretch(self.ducts[di], self.nodes[a], self.nodes[e.to]) }),
                    Way::Path(pi, _) => lines.push(Drawn { object: self.paths[pi].id, path: true, ends, span: (0.0, 0.0) }),
                }
            }
        }
        (lines, junctions)
    }

    /// The way `route` runs along the stretch `s`.
    pub fn carries(&self, s: &Drawn, route: &Route) -> bool {
        if !s.path {
            return route.runs.iter().any(|r| r.duct == s.object && r.to.min(s.span.1) - r.from.max(s.span.0) > 1.0);
        }
        let on_way = |t: f32| {
            let (q, above) = self.enclosure.over_plate(add(s.ends[0], scale(sub(s.ends[1], s.ends[0]), t)));
            let q = [q.x, q.y, above];
            route.space.windows(2).any(|w| {
                let d = sub(w[1], w[0]);
                let t = (dot(sub(q, w[0]), d) / dot(d, d).max(1e-6)).clamp(0.0, 1.0);
                dist(q, add(w[0], scale(d, t))) < JOIN
            })
        };
        [0.25, 0.5, 0.75].into_iter().all(on_way)
    }

    /// The shortest way from `from` to `to` for what is `carried` (`None`: through the
    /// ducts only), see [`super::route_weighted`].
    pub fn route(&self, from: WireEnd, to: WireEnd, carried: Option<Carried>, cost: &dyn Fn(u64, f32, f32) -> f32) -> Route {
        self.search(from, to, carried, cost, &Steps::default()).unwrap_or_else(|| direct_route(self.enclosure, from, to))
    }

    /// Like [`Network::route`], led by `steps`; `None` when they leave no way that there is
    /// without them. Each duct or path to take is run along once, [`JOIN`] at least, and not
    /// used just before or after that, so that a wire does not only dip into it.
    pub fn led(&self, from: WireEnd, to: WireEnd, carried: Option<Carried>, cost: &dyn Fn(u64, f32, f32) -> f32, steps: &Steps) -> Option<Route> {
        match self.search(from, to, carried, cost, steps) {
            None if steps.through.is_empty() => self.search(from, to, carried, cost, &Steps::default()).is_none().then(|| direct_route(self.enclosure, from, to)),
            r => r,
        }
    }

    /// The duct or path `id` can be run along (a path by what it admits).
    pub fn holds(&self, id: u64, carried: Option<Carried>) -> bool {
        self.way_of(id, carried).is_some()
    }

    fn way_of(&self, id: u64, carried: Option<Carried>) -> Option<Way> {
        let duct = self.ducts.iter().position(|d| d.id == id).map(Way::Duct);
        duct.or_else(|| self.paths.iter().position(|x| x.id == id && carried.is_some_and(|c| c.may_use(x))).map(|pi| Way::Path(pi, None)))
    }

    fn search(&self, from: WireEnd, to: WireEnd, carried: Option<Carried>, cost: &dyn Fn(u64, f32, f32) -> f32, steps: &Steps) -> Option<Route> {
        let through: Vec<Way> = steps.through.iter().map(|&id| self.way_of(id, carried)).collect::<Option<_>>()?;
        let shut = |di: usize| steps.avoid.contains(&self.ducts[di].id);
        if (0..self.ducts.len()).all(shut) {
            return None;
        }
        let base = self.nodes.len();
        // Entries: a wire leaves its device into the nearest duct in its direction (not
        // across the plate to some farther duct).
        let mut entries: Vec<P> = Vec::new();
        let mut chains: Vec<(usize, Vec<usize>)> = Vec::new();
        let mut own: HashMap<usize, Vec<Edge>> = HashMap::new();
        let mut link = |a: usize, b: usize, len: f32, way: Way| {
            own.entry(a).or_default().push(Edge { to: b, len, way });
            own.entry(b).or_default().push(Edge { to: a, len, way });
        };
        for (end, w) in [(0usize, from), (1usize, to)] {
            let all: Vec<(usize, P, f32)> = self
                .ducts
                .iter()
                .enumerate()
                .filter(|&(di, _)| !shut(di))
                .map(|(di, d)| {
                    let (s, t) = d.center_line();
                    let c = closest_on_segment(w.pos, s, t);
                    (di, c, manhattan(w.pos, c))
                })
                .collect();
            let ahead: Vec<(usize, P, f32)> = all.iter().copied().filter(|e| w.ahead(e.1)).collect();
            let near = if ahead.is_empty() { all } else { ahead };
            let nearest = near.iter().map(|e| e.2).fold(f32::INFINITY, f32::min);
            for (di, c, dist) in near.into_iter().filter(|e| e.2 <= nearest + 1.0) {
                let n = base + entries.len();
                entries.push(c);
                link(end, n, dist, Way::Across);
                let k = chains.iter().position(|x| x.0 == di).unwrap_or_else(|| {
                    chains.push((di, self.on_duct[di].clone()));
                    chains.len() - 1
                });
                let at = axis(self.ducts[di], c);
                let place = |i: usize| axis(self.ducts[di], if i < base { self.nodes[i] } else { entries[i - base] });
                let behind = chains[k].1.partition_point(|&i| place(i).total_cmp(&at).is_le());
                chains[k].1.insert(behind, n);
            }
        }
        let pos = |i: usize| match i {
            0 => from.pos,
            1 => to.pos,
            i if i < base => self.nodes[i],
            i => entries[i - base],
        };
        // The ducts entered are chained anew, their edges in the network left out.
        for (di, list) in &chains {
            for w in list.windows(2) {
                link(w[0], w[1], pos(w[0]).dist(pos(w[1])), Way::Duct(*di));
            }
        }
        let open = |way: Way| match way {
            Way::Across => true,
            Way::Duct(di) => !chains.iter().any(|c| c.0 == di) && !shut(di),
            Way::Path(pi, duct) => carried.is_some_and(|c| c.may_use(self.paths[pi])) && !steps.avoid.contains(&self.paths[pi].id) && !duct.is_some_and(shut),
        };
        let n = base + entries.len();
        let weight = |u: usize, e: &Edge| match e.way {
            Way::Duct(di) | Way::Path(_, Some(di)) => {
                let (from, to) = stretch(self.ducts[di], pos(u), pos(e.to));
                e.len * cost(self.ducts[di].id, from, to).max(1.0)
            }
            _ => e.len,
        };
        let edges = |u: usize| {
            let fixed = self.edges.get(u).into_iter().flatten().filter(|e| open(e.way));
            fixed.chain(own.get(&u).into_iter().flatten())
        };
        // The shortest by the weighted length, of equal ways the one found first. `bars` are not
        // run along, and no way leads through an end.
        let part = |seeds: &[(usize, Span)], bars: &[Way], last: bool| {
            let from = |u: usize| {
                let on = edges(u).filter(move |e| u != 1 && e.to != 0 && !bars.iter().any(|b| e.way.along(*b)));
                on.map(move |e| shortest::Edge { to: e.to, length: Span { weighted: weight(u, e), real: e.len }, by: e.way })
            };
            reach(n, seeds, last.then_some(1), from, |_, _| false)
        };
        // One part up to each duct or path to take and one after the last; between two parts
        // the way runs along it, from the node it is entered at to the one it is left at.
        let mut parts = vec![part(&[(0, Span { weighted: 0.0, real: 0.0 })], through.first().map_or(&[], std::slice::from_ref), through.is_empty())];
        let mut runs_along: Vec<Along> = Vec::new();
        for (k, &way) in through.iter().enumerate() {
            let list: &[usize] = match way {
                Way::Duct(di) => chains.iter().find(|c| c.0 == di).map_or(&self.on_duct[di], |c| &c.1),
                Way::Path(pi, _) => &self.on_path[pi],
                Way::Across => &[],
            };
            // Each node with the edge to it from the one before; how far along it lies, weighted
            // and real, in which piece.
            let mut line: Vec<(usize, Way)> = Vec::new();
            let mut at: Vec<(f32, f32, usize)> = Vec::new();
            let mut piece = 0;
            for (i, &node) in list.iter().enumerate() {
                let edge = i.checked_sub(1).and_then(|h| edges(list[h]).find(|e| e.to == node && e.way.along(way)).map(|e| (h, e)));
                let (on, before) = match edge {
                    Some((h, e)) => (e.way, (at[h].0 + weight(list[h], e), at[h].1 + e.len)),
                    // Cut here (a stretch in a duct to avoid): out of reach of the nodes before.
                    None => (way, (0.0, 0.0)),
                };
                piece += usize::from(edge.is_none());
                line.push((node, on));
                at.push((before.0, before.1, piece));
            }
            let before = &parts[k];
            let mut seeds = Vec::new();
            let mut entered = HashMap::new();
            for j in 0..list.len() {
                let best = (0..list.len())
                    .filter(|&i| before.length[list[i]].weighted.is_finite() && at[i].2 == at[j].2 && (at[i].1 - at[j].1).abs() > JOIN)
                    .map(|i| (i, before.length[list[i]].weighted + (at[i].0 - at[j].0).abs()))
                    .min_by(|x, y| x.1.total_cmp(&y.1));
                if let Some((i, dist)) = best {
                    seeds.push((list[j], Span { weighted: dist, real: before.length[list[i]].real + (at[i].1 - at[j].1).abs() }));
                    entered.insert(j, i);
                }
            }
            let bars: Vec<Way> = std::iter::once(way).chain(through.get(k + 1).copied()).collect();
            parts.push(part(&seeds, &bars, k + 1 == through.len()));
            runs_along.push(Along { line, entered });
        }
        let end = parts[parts.len() - 1].length[1];
        if !end.weighted.is_finite() {
            return None;
        }
        let path = trace(&parts, &runs_along)?;
        Some(self.laid(&path, &pos, end.real))
    }

    /// The route along the nodes of `path`, each with the way to it, at the places `pos` gives.
    fn laid(&self, path: &[(usize, Way)], pos: &dyn Fn(usize) -> P, plate_length: f32) -> Route {
        let mut runs: Vec<DuctRun> = Vec::new();
        for w in path.windows(2) {
            let (Way::Duct(di) | Way::Path(_, Some(di))) = w[1].1 else { continue };
            let (from, to) = stretch(self.ducts[di], pos(w[0].0), pos(w[1].0));
            let run = DuctRun { duct: self.ducts[di].id, from, to };
            match runs.last_mut() {
                Some(last) if last.duct == run.duct && (last.to - run.from).abs() < 0.01 => last.to = run.to,
                Some(last) if last.duct == run.duct && (run.to - last.from).abs() < 0.01 => last.from = run.from,
                _ => runs.push(run),
            }
        }
        let mut points: Vec<P> = Vec::new();
        let mut space: Vec<V3> = Vec::new();
        for &(i, way) in path {
            let q = pos(i);
            let height = self.heights.get(i).copied().flatten().unwrap_or(DUCT_PROFILE.1 / 2.0);
            if let (Some(&last), Some(&low)) = (points.last(), space.last()) {
                // Orthogonal legs for the way into / out of the duct.
                if !matches!(way, Way::Path(..)) && last.x != q.x && last.y != q.y {
                    points.push(p(q.x, last.y));
                    space.push([q.x, last.y, low[2]]);
                }
            }
            if points.last().map(|l: &P| !l.same(q)).unwrap_or(true) {
                points.push(q);
            }
            if space.last().is_none_or(|l| crate::parts::vec3::dist(*l, [q.x, q.y, height]) > 0.01) {
                space.push([q.x, q.y, height]);
            }
        }
        if !path.iter().any(|s| matches!(s.1, Way::Path(..))) {
            space.clear();
        }
        Route { points, plate_length, via_ducts: true, runs, space, looped: false }
    }
}

/// The networks of the enclosures of a layout, each built when it is first asked for.
pub struct Networks<'a> {
    pub layout: &'a Layout,
    of: Vec<OnceCell<Network<'a>>>,
}

impl<'a> Networks<'a> {
    pub fn new(layout: &'a Layout) -> Networks<'a> {
        Networks { layout, of: layout.enclosures.iter().map(|_| OnceCell::new()).collect() }
    }

    pub fn of(&self, enclosure: usize) -> &Network<'a> {
        self.of[enclosure].get_or_init(|| Network::new(&self.layout.enclosures[enclosure]))
    }
}

#[cfg(test)]
mod tests;
