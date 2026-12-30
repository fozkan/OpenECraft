//! 3D topology of a harness: nodes (connector positions, branch points) and the
//! segments between them with their centre curves, the way of every wire through the
//! segments and the bundle diameter of each segment. A topology stored in the harness
//! (edited by the user) takes precedence; otherwise it is derived from the 3D routes of
//! the panel layout, and connectors outside the layout are placed around the common
//! node like on the nailboard (branch lengths fitted to the wire lengths).

use super::rules::{self, WireSteps};
use super::{bundle_diameter, space, HarnessWire};
use crate::harness::Wired;
use crate::model::harness::{Harness, Node as StoredNode, Place, Segment as StoredSegment};
use crate::model::{natural_cmp, Project};
use crate::panel::network::Steps;
use crate::panel::route_rules::{follow, Ruled, Step};
use crate::shortest::{reach, Edge, Reached};
use openecraft_parts::vec3::{add, dist, norm, sub, V3};
use std::collections::{BTreeMap, BTreeSet};

/// Branch length used when no wire of a connector has a length, mm.
pub const DEFAULT_BRANCH: f32 = 300.0;
/// Shortest branch, mm.
const MIN_BRANCH: f32 = 50.0;

/// Branch lengths `b` with `b[i] + b[j]` close to the length of every wire between
/// connectors `i` and `j` (least squares, by Gauss-Seidel iteration); connectors
/// without lengths get [`DEFAULT_BRANCH`].
pub fn branch_lengths(n: usize, wires: &[(usize, usize, f32)]) -> Vec<(f32, bool)> {
    let known: Vec<&(usize, usize, f32)> = wires.iter().filter(|w| w.2 > 0.0 && w.0 != w.1).collect();
    let mut b: Vec<f32> = (0..n)
        .map(|i| {
            let l: Vec<f32> = known.iter().filter(|w| w.0 == i || w.1 == i).map(|w| w.2 / 2.0).collect();
            if l.is_empty() { DEFAULT_BRANCH } else { l.iter().sum::<f32>() / l.len() as f32 }
        })
        .collect();
    for _ in 0..200 {
        for i in 0..n {
            let est: Vec<f32> = known.iter().filter_map(|w| if w.0 == i { Some(w.2 - b[w.1]) } else if w.1 == i { Some(w.2 - b[w.0]) } else { None }).collect();
            if !est.is_empty() {
                b[i] = (est.iter().sum::<f32>() / est.len() as f32).max(MIN_BRANCH);
            }
        }
    }
    (0..n).map(|i| (b[i], !known.iter().any(|w| w.0 == i || w.1 == i))).collect()
}

/// Where a topology comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Stored in the harness.
    Stored,
    /// Derived from the 3D routes of the panel layout (connectors outside it placed
    /// around the common node).
    Layout,
    /// Generated as a star around the common node (no connector in the layout).
    Generated,
}

impl Source {
    pub fn key(self) -> &'static str {
        match self {
            Source::Stored => "stored",
            Source::Layout => "layout",
            Source::Generated => "generated",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// The ID of the stored node; 0: of a derived topology.
    pub id: u64,
    pub name: String,
    pub pos: V3,
    /// Device tags of the connectors at the node.
    pub connectors: Vec<String>,
    pub bend_radius: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    /// The ID of the stored segment; 0: of a derived topology.
    pub id: u64,
    pub name: String,
    /// Node indices.
    pub start: usize,
    pub end: usize,
    /// No wire is laid through it.
    pub closed: bool,
    /// Centre curve from the start node to the end node, mm.
    pub points: Vec<V3>,
    /// Length of the centre curve, mm.
    pub physical: f32,
    /// Formboard length, mm.
    pub length: f32,
    /// Indices into the harness wires running through the segment.
    pub wires: Vec<usize>,
    /// Bundle diameter, mm.
    pub diameter: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Topology {
    pub source: Source,
    pub nodes: Vec<Node>,
    pub segments: Vec<Segment>,
    /// Per harness wire the segments from its first to its second end; `None`: the
    /// wire cannot be routed (an end has no node, the nodes are not connected).
    pub routes: Vec<Option<Vec<usize>>>,
    /// The steps of routing rules a wire (by its index) does not follow, with the rule that overrules one (`None`: there
    /// is no such way).
    pub skipped: Vec<(usize, Step, Option<u64>)>,
}

impl Topology {
    pub fn node_of(&self, device: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.connectors.iter().any(|c| c == device))
    }

    pub fn node_index(&self, node: &Place) -> Option<usize> {
        node.find(self.nodes.iter().map(|n| (n.id, n.name.as_str())))
    }

    pub fn segment_index(&self, segment: &Place) -> Option<usize> {
        segment.find(self.segments.iter().map(|s| (s.id, s.name.as_str())))
    }

    /// The indices of the segments a protection on `segment` covers: all of them when it names none.
    pub fn covered(&self, segment: &Place) -> Vec<usize> {
        if *segment == Place::Unset { (0..self.segments.len()).collect() } else { self.segment_index(segment).into_iter().collect() }
    }

    /// The name of what `node` names.
    pub fn node_name(&self, node: &Place) -> String {
        node.shown(self.nodes.iter().map(|n| (n.id, n.name.as_str())))
    }

    /// The name of what `segment` names.
    pub fn segment_name(&self, segment: &Place) -> String {
        segment.shown(self.segments.iter().map(|s| (s.id, s.name.as_str())))
    }

    /// Length of a wire along its segments, mm.
    pub fn wire_length(&self, wire: usize) -> Option<f32> {
        self.routes.get(wire)?.as_ref().map(|r| r.iter().map(|&s| self.segments[s].length).sum())
    }

    /// Sum of all segment lengths, mm.
    pub fn length(&self) -> f32 {
        self.segments.iter().map(|s| s.length).sum()
    }

    /// Unit vector of the centre curve at the start and at the end of a segment.
    pub fn vectors(&self, seg: usize) -> (V3, V3) {
        let p = &self.segments[seg].points;
        let dir = |a: V3, b: V3| if dist(a, b) < 1e-6 { [1.0, 0.0, 0.0] } else { norm(sub(b, a)) };
        match p.len() {
            0 | 1 => ([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            n => (dir(p[0], p[1]), dir(p[n - 2], p[n - 1])),
        }
    }

    /// Smallest and largest coordinates of all points.
    pub fn bounds(&self) -> (V3, V3) {
        let mut min = [f32::MAX; 3];
        let mut max = [f32::MIN; 3];
        for q in self.nodes.iter().map(|n| n.pos).chain(self.segments.iter().flat_map(|s| s.points.iter().copied())) {
            for k in 0..3 {
                min[k] = min[k].min(q[k]);
                max[k] = max[k].max(q[k]);
            }
        }
        if min[0] > max[0] { ([0.0; 3], [0.0; 3]) } else { (min, max) }
    }
}

/// Length of a polyline.
pub fn polyline_length(points: &[V3]) -> f32 {
    points.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// Point at the fraction `t` (0 … 1) of the length of a polyline.
pub fn point_at(points: &[V3], t: f32) -> V3 {
    let total = polyline_length(points);
    let mut rest = t.clamp(0.0, 1.0) * total;
    for w in points.windows(2) {
        let l = dist(w[0], w[1]);
        if rest <= l && l > 0.0 {
            return add(w[0], sub(w[1], w[0]).map(|c| c * rest / l));
        }
        rest -= l;
    }
    points.last().copied().unwrap_or([0.0; 3])
}

/// The topology of a harness: stored, or derived from the layout and generated.
pub fn of(prj: &Project, an: &dyn Wired, tag: &str) -> Option<Topology> {
    let h = prj.harnesses.iter().find(|h| h.tag == tag)?;
    let ws = super::wires(prj, an, tag);
    Some(build(prj, an, h, &ws))
}

pub fn build(prj: &Project, an: &dyn Wired, h: &Harness, wires: &[HarnessWire]) -> Topology {
    if h.nodes.is_empty() { derive(prj, an, wires) } else { stored(&space::in_layout(prj, an, h), wires, &rules::steps(prj, h, wires)) }
}

/// Stores the derived topology in the harness for editing; returns the number of
/// nodes and segments (`None`: no harness with the tag). Over a stored one, a node with the same connectors, a branch
/// point at the same place or between the same nodes, and a segment between the same nodes keep their IDs and names. One
/// laid out in an enclosure stays there; `an` is then of the project with it in none ([`Harness::space`] 0), or it would be
/// derived from its own bundle.
pub fn store(prj: &mut Project, an: &dyn Wired, tag: &str) -> Option<(usize, usize)> {
    let ws = super::wires(prj, an, tag);
    let t = derive(prj, an, &ws);
    let at = prj.harnesses.iter().position(|h| h.tag == tag)?;
    let laid_out = space::space_of(&prj.layout, &prj.harnesses[at]);
    space::release(prj, an, tag);
    let (old_nodes, old_segments) = (prj.harnesses[at].nodes.clone(), prj.harnesses[at].segments.clone());
    let kept = same_nodes(&old_nodes, &old_segments, &t);
    let mut nodes: Vec<StoredNode> = Vec::new();
    for (n, kept) in t.nodes.iter().zip(&kept) {
        let id = kept.map_or_else(|| prj.new_id(), |k| old_nodes[k].id);
        let name = kept.map(|k| old_nodes[k].name.clone()).unwrap_or_default();
        nodes.push(StoredNode { id, name, pos: n.pos.map(round), connectors: n.connectors.iter().map(|d| d.as_str().into()).collect(), bend_radius: n.bend_radius, ..Default::default() });
    }
    let taken: Vec<Option<String>> = nodes.iter().map(|n| (!n.name.is_empty()).then(|| n.name.clone())).collect();
    nodes.iter_mut().zip(free_names("N", t.nodes.iter().map(|n| &n.name), &taken)).for_each(|(n, name)| n.name = name);
    let mut left: Vec<&StoredSegment> = old_segments.iter().collect();
    let mut segments: Vec<StoredSegment> = Vec::new();
    for s in &t.segments {
        let (start, end) = (nodes[s.start].id, nodes[s.end].id);
        let mut new = StoredSegment { id: 0, start: Place::Id(start), end: Place::Id(end), points: s.points[1..s.points.len() - 1].iter().map(|q| q.map(round)).collect(), ..Default::default() };
        // Of several between the same nodes the one of the length nearest to it.
        let length = |old: &StoredSegment| {
            let pos = |p: &Place| p.find(old_nodes.iter().map(|n| (n.id, n.name.as_str()))).map(|i| old_nodes[i].pos);
            let points: Vec<V3> = pos(&old.start).into_iter().chain(old.points.iter().copied()).chain(pos(&old.end)).collect();
            (polyline_length(&points) - s.physical).abs()
        };
        let joins = |old: &StoredSegment, a: u64, b: u64| old.start == Place::Id(a) && old.end == Place::Id(b);
        let same = (0..left.len()).filter(|&i| joins(left[i], start, end) || joins(left[i], end, start)).min_by(|&a, &b| length(left[a]).total_cmp(&length(left[b])));
        match same.map(|i| left.remove(i)) {
            Some(old) => {
                (new.id, new.name, new.closed) = (old.id, old.name.clone(), old.closed);
                // It keeps its direction: a place along it is measured from its start.
                if !joins(old, start, end) {
                    std::mem::swap(&mut new.start, &mut new.end);
                    new.points.reverse();
                }
            }
            None => new.id = prj.new_id(),
        }
        segments.push(new);
    }
    let taken: Vec<Option<String>> = segments.iter().map(|s| (!s.name.is_empty()).then(|| s.name.clone())).collect();
    segments.iter_mut().zip(free_names("S", t.segments.iter().map(|s| &s.name), &taken)).for_each(|(s, name)| s.name = name);
    let h = &mut prj.harnesses[at];
    (h.nodes, h.segments) = (nodes, segments);
    h.bind_places();
    let stored = (h.nodes.len(), h.segments.len());
    if let Some(enclosure) = laid_out {
        space::place(prj, an, tag, enclosure);
    }
    Some(stored)
}

/// The stored node each node of the derived topology `t` is: the one with the same connectors, for a branch point the
/// one at the same place, else the one joined to the same nodes.
fn same_nodes(nodes: &[StoredNode], segments: &[StoredSegment], t: &Topology) -> Vec<Option<usize>> {
    let sorted = |mut v: Vec<String>| {
        v.sort();
        v
    };
    let connectors: Vec<Vec<String>> = nodes.iter().map(|n| sorted(n.connectors.iter().map(|c| c.to_string()).collect())).collect();
    let mut kept: Vec<Option<usize>> = vec![None; t.nodes.len()];
    let free = |kept: &[Option<usize>], i: usize| nodes[i].id != 0 && !kept.contains(&Some(i));
    for (k, n) in t.nodes.iter().enumerate() {
        let own = sorted(n.connectors.clone());
        let found = (0..nodes.len()).find(|&i| free(&kept, i) && connectors[i] == own && (!own.is_empty() || dist(nodes[i].pos, n.pos.map(round)) < 0.15));
        kept[k] = found;
    }
    // A branch point the user moved: its neighbours, all of them found above, tell it (a segment of it may be gone).
    let at = |p: &Place| p.find(nodes.iter().map(|n| (n.id, n.name.as_str())));
    let joined = |i: usize| -> BTreeSet<Option<usize>> { segments.iter().filter_map(|s| Some((at(&s.start)?, at(&s.end)?))).filter(|(a, b)| *a == i || *b == i).map(|(a, b)| Some(if a == i { b } else { a })).collect() };
    let found: Vec<(usize, usize)> = (0..t.nodes.len())
        .filter(|&k| kept[k].is_none() && t.nodes[k].connectors.is_empty())
        .filter_map(|k| {
            let around: BTreeSet<Option<usize>> = t.segments.iter().filter(|s| s.start == k || s.end == k).map(|s| kept[if s.start == k { s.end } else { s.start }]).collect();
            let mut same = (0..nodes.len()).filter(|&i| free(&kept, i) && connectors[i].is_empty() && !around.contains(&None) && !joined(i).is_empty() && joined(i).is_subset(&around));
            Some((k, same.next().filter(|_| same.next().is_none())?))
        })
        .collect();
    for (k, i) in found {
        if !kept.contains(&Some(i)) {
            kept[k] = Some(i);
        }
    }
    kept
}

/// The names of the records: those that have one (`taken`) keep it, the others get theirs of the derived topology or,
/// where it is taken, the next free number.
fn free_names<'a>(prefix: &str, derived: impl Iterator<Item = &'a String>, taken: &[Option<String>]) -> Vec<String> {
    let mut used: BTreeSet<String> = taken.iter().flatten().cloned().collect();
    let names = derived.zip(taken).map(|(name, own)| {
        own.clone().unwrap_or_else(|| {
            let name = std::iter::once(name.clone()).chain((1..).map(|i| format!("{prefix}{i}"))).find(|n| !used.contains(n)).unwrap_or_default();
            used.insert(name.clone());
            name
        })
    });
    names.collect()
}

fn round(v: f32) -> f32 {
    (v * 10.0).round() / 10.0
}

/// Drops the stored topology (the derived one is used again); the harness is laid out in no enclosure any more.
pub fn clear(prj: &mut Project, tag: &str) -> bool {
    match prj.harnesses.iter_mut().find(|h| h.tag == tag) {
        Some(h) => {
            let had = !h.nodes.is_empty() || !h.segments.is_empty();
            h.drop_topology();
            had
        }
        None => false,
    }
}

fn finish(source: Source, nodes: Vec<Node>, mut segments: Vec<Segment>, routes: Vec<Option<Vec<usize>>>, wires: &[HarnessWire]) -> Topology {
    for (i, s) in segments.iter_mut().enumerate() {
        s.wires = (0..wires.len()).filter(|&w| routes[w].as_ref().is_some_and(|r| r.contains(&i))).collect();
        let own: Vec<HarnessWire> = s.wires.iter().map(|&w| wires[w].clone()).collect();
        s.diameter = if own.is_empty() { 0.0 } else { bundle_diameter(&own) };
    }
    Topology { source, nodes, segments, routes, skipped: Vec::new() }
}

/// `h`: in layout coordinates ([`space::in_layout`]); `steps`: of the routing rules for each wire ([`rules::steps`]).
pub(super) fn stored(h: &Harness, wires: &[HarnessWire], steps: &[WireSteps]) -> Topology {
    let nodes: Vec<Node> = h.nodes.iter().map(|n| Node { id: n.id, name: n.name.clone(), pos: n.pos, connectors: n.connectors.iter().map(|d| d.to_string()).collect(), bend_radius: n.bend_radius }).collect();
    let at = |node: &Place| node.find(nodes.iter().map(|n| (n.id, n.name.as_str())));
    let segments: Vec<Segment> = h
        .segments
        .iter()
        .filter_map(|s| {
            let (a, b) = (at(&s.start)?, at(&s.end)?);
            let points: Vec<V3> = std::iter::once(nodes[a].pos).chain(s.points.iter().copied()).chain(std::iter::once(nodes[b].pos)).collect();
            let physical = polyline_length(&points);
            Some(Segment { id: s.id, name: s.name.clone(), start: a, end: b, closed: s.closed, physical, length: if s.length > 0.0 { s.length } else { physical }, points, wires: Vec::new(), diameter: 0.0 })
        })
        .collect();
    let node_of = |dev: &str| nodes.iter().position(|n| n.connectors.iter().any(|c| c == dev));
    let bundle = Bundle::new(nodes.len(), &segments);
    let (mut routes, mut skipped) = (Vec::new(), Vec::new());
    for (i, w) in wires.iter().enumerate() {
        let (route, ruled) = match (node_of(&w.from.0), node_of(&w.to.0)) {
            (Some(a), Some(b)) => bundle.led(a, b, steps.get(i)),
            _ => (None, Ruled::default()),
        };
        routes.push(route);
        skipped.extend(ruled.skipped.into_iter().map(|(step, by)| (i, step, by)));
    }
    Topology { skipped, ..finish(Source::Stored, nodes, segments, routes, wires) }
}

/// Whole micrometres: ways of the same length are equal in whatever order they are added up.
fn micrometres(length: f32) -> u64 {
    (f64::from(length.max(0.0)) * 1000.0).round() as u64
}

/// The segments as a network with `nodes` nodes ([`crate::shortest`]).
pub struct Bundle<'a> {
    segments: &'a [Segment],
    /// The segments at each node.
    at: Vec<Vec<usize>>,
}

impl<'a> Bundle<'a> {
    pub fn new(nodes: usize, segments: &'a [Segment]) -> Bundle<'a> {
        let mut at = vec![Vec::new(); nodes];
        for (i, s) in segments.iter().enumerate().filter(|(_, s)| !s.closed) {
            at[s.start].push(i);
            at[s.end].push(i);
        }
        Bundle { segments, at }
    }

    fn other_end(&self, segment: usize, node: usize) -> usize {
        let s = &self.segments[segment];
        if s.start == node { s.end } else { s.start }
    }

    fn reach(&self, seeds: &[(usize, u64)], stop: Option<usize>, without: &[usize]) -> Reached<u64, usize> {
        let edges = |node: usize| self.at[node].iter().filter(move |i| !without.contains(i)).map(move |&i| Edge { to: self.other_end(i, node), length: micrometres(self.segments[i].length), by: i });
        // Of two equal ways the one of the segment listed first. Not by the IDs: those given to an older file on reading are
        // in no order, and its wires would change over to another segment.
        reach(self.at.len(), seeds, stop, edges, |new, old| new < old)
    }

    /// The segments of the shortest way between two nodes that is led through and round the segments `steps` names by ID,
    /// and its length, µm; `None`: there is none that runs through no segment twice.
    pub fn way(&self, from: usize, to: usize, steps: &Steps) -> Option<(Vec<usize>, u64)> {
        let index = |id: &u64| self.segments.iter().position(|s| s.id == *id);
        let through: Vec<usize> = steps.through.iter().map(|id| index(id).filter(|&i| !self.segments[i].closed)).collect::<Option<_>>()?;
        // No other stretch of the way may use up a segment it is led through.
        let without: Vec<usize> = steps.avoid.iter().filter_map(index).chain(through.iter().copied()).collect();
        let mut seeds = vec![(from, 0)];
        let mut legs = Vec::new();
        for &i in &through {
            let r = self.reach(&seeds, None, &without);
            let (s, length) = (&self.segments[i], micrometres(self.segments[i].length));
            seeds = [(s.end, s.start), (s.start, s.end)].into_iter().filter(|(_, near)| r.length[*near] != u64::MAX).map(|(far, near)| (far, r.length[near].saturating_add(length))).collect();
            legs.push((r, i));
        }
        let last = self.reach(&seeds, Some(to), &without);
        let length = Some(last.length[to]).filter(|l| *l != u64::MAX)?;
        let (mut route, mut node) = (Vec::new(), to);
        let back = |r: &Reached<u64, usize>, node: &mut usize, route: &mut Vec<usize>| {
            while let Some((before, segment)) = r.before[*node] {
                route.push(segment);
                *node = before;
            }
        };
        back(&last, &mut node, &mut route);
        for (r, i) in legs.iter().rev() {
            route.push(*i);
            node = self.other_end(*i, node);
            back(r, &mut node, &mut route);
        }
        route.reverse();
        let mut once = BTreeSet::new();
        route.iter().all(|i| once.insert(*i)).then_some((route, length))
    }

    /// The way of a wire by the rules for it, else the shortest, and the steps it does not keep.
    fn led(&self, from: usize, to: usize, by: Option<&WireSteps>) -> (Option<Vec<usize>>, Ruled) {
        let Some(by) = by.filter(|by| !by.steps.is_empty()) else { return (self.way(from, to, &Steps::default()).map(|w| w.0), Ruled::default()) };
        let (led, ruled) = follow(&by.steps, true, |s| {
            let turned = Steps { through: s.through.iter().rev().copied().collect(), avoid: s.avoid.clone() };
            let turned = if by.either_way && s.through.len() > 1 { self.way(from, to, &turned) } else { None };
            self.way(from, to, s).into_iter().chain(turned).min_by_key(|w| w.1).map(|w| w.0)
        });
        (led.or_else(|| self.way(from, to, &Steps::default()).map(|w| w.0)), ruled)
    }
}

/// The 3D route of a harness wire in the panel layout, from its first to its second
/// end (cable cores: the route of their cable).
fn layout_points(an: &dyn Wired, w: &HarnessWire) -> Option<Vec<V3>> {
    if w.cable.is_empty() {
        let (a, b) = (super::joined(&w.from), super::joined(&w.to));
        let i = an.wiring().iter().position(|rw| (rw.from == a && rw.to == b) || (rw.from == b && rw.to == a))?;
        points_of(an, w, Some(i), an.routing().items.iter().position(|it| it.wire == Some(i) && it.routed())?)
    } else {
        points_of(an, w, None, an.routing().items.iter().position(|it| it.wire.is_none() && it.key == w.cable && it.routed())?)
    }
}

/// The points of the route `item` of the 3D routing from the first to the second end of the harness wire `w`, which is
/// the wire `wire` of the panel wiring or a core of the cable of the route.
pub(super) fn points_of(an: &dyn Wired, w: &HarnessWire, wire: Option<usize>, item: usize) -> Option<Vec<V3>> {
    let it = &an.routing().items[item];
    let turned = match wire {
        Some(i) => an.wiring()[i].from != super::joined(&w.from),
        None => it.ends[0].tag != w.from.0,
    };
    let mut points = it.points.clone();
    if turned {
        points.reverse();
    }
    (points.len() >= 2).then_some(points)
}

type Key = [i32; 3];

/// Keys of the grid cells along a polyline. Each stretch is sampled from its smaller
/// end, so that wires on the same line hit the same cells in either direction.
pub fn cells(points: &[V3], cell: f32) -> Vec<Key> {
    let key = |q: V3| -> Key { [0, 1, 2].map(|i| (q[i] / cell).round() as i32) };
    let mut out: Vec<Key> = Vec::new();
    for s in points.windows(2) {
        let flip = s[1] < s[0];
        let (a, b) = if flip { (s[1], s[0]) } else { (s[0], s[1]) };
        let steps = (dist(a, b) / (cell * 0.5)).ceil().max(1.0) as usize;
        let mut v: Vec<Key> = (0..=steps).map(|k| key(add(a, sub(b, a).map(|c| c * k as f32 / steps as f32)))).collect();
        if flip {
            v.reverse();
        }
        for k in v {
            if out.last() != Some(&k) {
                out.push(k);
            }
        }
    }
    out
}

/// Positions of the connectors: averaged route ends in the layout, the others around
/// the common node at their fitted branch length.
fn connector_positions(devices: &[String], wires: &[HarnessWire], polys: &[Option<Vec<V3>>]) -> (Vec<Option<V3>>, V3, bool) {
    let mut sums: Vec<(V3, usize)> = vec![([0.0; 3], 0); devices.len()];
    let at = |d: &str| devices.iter().position(|x| x == d).unwrap_or(0);
    for (w, p) in wires.iter().zip(polys) {
        if let Some(p) = p {
            for (dev, q) in [(&w.from.0, p[0]), (&w.to.0, p[p.len() - 1])] {
                let s = &mut sums[at(dev)];
                s.0 = add(s.0, q);
                s.1 += 1;
            }
        }
    }
    let placed: Vec<Option<V3>> = sums.iter().map(|(s, n)| (*n > 0).then(|| s.map(|c| c / *n as f32))).collect();
    let known: Vec<V3> = placed.iter().flatten().copied().collect();
    let hub = if known.is_empty() { [0.0; 3] } else { known.iter().fold([0.0; 3], |a, q| add(a, *q)).map(|c| c / known.len() as f32) };
    (placed, hub, !known.is_empty())
}

pub fn derive(prj: &Project, an: &dyn Wired, wires: &[HarnessWire]) -> Topology {
    let ways: Vec<Option<Vec<V3>>> = wires.iter().map(|w| layout_points(an, w)).collect();
    along(prj.layout.routing.grid, &ways, wires)
}

/// The topology along the 3D routes `polys` of the wires in a layout with the routing grid `grid` ([`derive`]).
pub(super) fn along(grid: f32, polys: &[Option<Vec<V3>>], wires: &[HarnessWire]) -> Topology {
    let mut devices: Vec<String> = wires.iter().flat_map(|w| [w.from.0.clone(), w.to.0.clone()]).collect();
    devices.sort_by(|a, b| natural_cmp(a, b));
    devices.dedup();
    let at = |d: &str| devices.iter().position(|x| x == d).unwrap_or(0);
    let (placed, hub, in_layout) = connector_positions(&devices, wires, polys);
    // Connectors outside the layout: around the common node, as on the nailboard.
    let pairs: Vec<(usize, usize, f32)> = wires.iter().map(|w| (at(&w.from.0), at(&w.to.0), w.length)).collect();
    let lengths = branch_lengths(devices.len(), &pairs);
    let free: Vec<usize> = (0..devices.len()).filter(|&i| placed[i].is_none()).collect();
    let pos: Vec<V3> = (0..devices.len())
        .map(|i| {
            placed[i].unwrap_or_else(|| {
                let k = free.iter().position(|&f| f == i).unwrap_or(0);
                let angle = if free.len() == 2 && !in_layout { if k == 0 { 180.0f32 } else { 0.0 } } else { 180.0 - 360.0 * k as f32 / free.len() as f32 };
                let a = angle.to_radians();
                add(hub, [a.cos() * lengths[i].0, -a.sin() * lengths[i].0, 0.0])
            })
        })
        .collect();
    if !in_layout {
        return star(&devices, &pos, hub, wires);
    }
    let lines: Vec<Vec<V3>> = wires
        .iter()
        .zip(polys)
        .map(|(w, p)| {
            let (a, b) = (pos[at(&w.from.0)], pos[at(&w.to.0)]);
            match p {
                Some(p) => std::iter::once(a).chain(p[1..p.len() - 1].iter().copied()).chain(std::iter::once(b)).collect(),
                None if placed[at(&w.from.0)].is_some() && placed[at(&w.to.0)].is_some() => vec![a, b],
                None => vec![a, hub, b],
            }
        })
        .collect();
    let cell = grid.max(5.0);
    let key = |q: V3| -> Key { [0, 1, 2].map(|i| (q[i] / cell).round() as i32) };
    let keys: Vec<Vec<Key>> = lines.iter().map(|l| cells(l, cell)).collect();
    // Edges between neighbouring cells and the wires along them.
    let mut edges: BTreeMap<(Key, Key), BTreeSet<usize>> = BTreeMap::new();
    let mut adj: BTreeMap<Key, BTreeSet<Key>> = BTreeMap::new();
    for (i, k) in keys.iter().enumerate() {
        for e in k.windows(2) {
            edges.entry((e[0].min(e[1]), e[0].max(e[1]))).or_default().insert(i);
            adj.entry(e[0]).or_default().insert(e[1]);
            adj.entry(e[1]).or_default().insert(e[0]);
        }
    }
    let edge = |a: Key, b: Key| (a.min(b), a.max(b));
    // Nodes: connectors, branch points and where the wires along the bundle change.
    let mut node_at: BTreeMap<Key, usize> = BTreeMap::new();
    let mut nodes: Vec<Node> = Vec::new();
    for (i, d) in devices.iter().enumerate() {
        let k = key(pos[i]);
        match node_at.get(&k) {
            Some(&n) => nodes[n].connectors.push(d.clone()),
            None => {
                node_at.insert(k, nodes.len());
                nodes.push(Node { id: 0, name: String::new(), pos: pos[i], connectors: vec![d.clone()], bend_radius: 0.0 });
            }
        }
    }
    for (k, nb) in &adj {
        let n: Vec<&Key> = nb.iter().collect();
        let through = n.len() == 2 && edges[&edge(*k, *n[0])] == edges[&edge(*k, *n[1])];
        if !through && !node_at.contains_key(k) {
            node_at.insert(*k, nodes.len());
            nodes.push(Node { id: 0, name: String::new(), pos: k.map(|c| c as f32 * cell), connectors: Vec::new(), bend_radius: 0.0 });
        }
    }
    for (i, n) in nodes.iter_mut().enumerate() {
        n.name = format!("N{}", i + 1);
    }
    // Segments: the chains of cells between two nodes.
    let mut seg_of: BTreeMap<(Key, Key), usize> = BTreeMap::new();
    let mut segments: Vec<Segment> = Vec::new();
    let starts: Vec<(Key, usize)> = node_at.iter().map(|(k, n)| (*k, *n)).collect();
    let mut by_node: Vec<(Key, usize)> = starts;
    by_node.sort_by_key(|(_, n)| *n);
    for (k, n) in by_node {
        for next in adj.get(&k).cloned().unwrap_or_default() {
            if seg_of.contains_key(&edge(k, next)) {
                continue;
            }
            let mut chain = vec![k, next];
            while !node_at.contains_key(chain.last().unwrap()) {
                let (last, before) = (chain[chain.len() - 1], chain[chain.len() - 2]);
                let Some(&step) = adj[&last].iter().find(|x| **x != before) else { break };
                if seg_of.contains_key(&edge(last, step)) {
                    break;
                }
                chain.push(step);
            }
            let Some(&end) = node_at.get(chain.last().unwrap()) else { continue };
            let si = segments.len();
            for e in chain.windows(2) {
                seg_of.insert(edge(e[0], e[1]), si);
            }
            let inner = chain[1..chain.len() - 1].iter().map(|c| c.map(|v| v as f32 * cell));
            let points = simplify(std::iter::once(nodes[n].pos).chain(inner).chain(std::iter::once(nodes[end].pos)).collect());
            let physical = polyline_length(&points);
            segments.push(Segment { id: 0, name: format!("S{}", si + 1), start: n, end, points, closed: false, physical, length: physical, wires: Vec::new(), diameter: 0.0 });
        }
    }
    let routes = keys
        .iter()
        .map(|k| {
            let mut r: Vec<usize> = Vec::new();
            for e in k.windows(2) {
                let s = *seg_of.get(&edge(e[0], e[1]))?;
                if r.last() != Some(&s) {
                    r.push(s);
                }
            }
            Some(r)
        })
        .collect();
    let (nodes, segments, routes) = merge_short(nodes, segments, routes, 1.5 * cell);
    finish(Source::Layout, nodes, segments, routes, wires)
}

/// The star of the nailboard: a branch from the common node to every connector.
fn star(devices: &[String], pos: &[V3], hub: V3, wires: &[HarnessWire]) -> Topology {
    let mut nodes: Vec<Node> = devices.iter().zip(pos).map(|(d, p)| Node { id: 0, name: String::new(), pos: *p, connectors: vec![d.clone()], bend_radius: 0.0 }).collect();
    let common = devices.len();
    nodes.push(Node { id: 0, name: String::new(), pos: hub, connectors: Vec::new(), bend_radius: 0.0 });
    for (i, n) in nodes.iter_mut().enumerate() {
        n.name = format!("N{}", i + 1);
    }
    let segments: Vec<Segment> = (0..devices.len())
        .map(|i| {
            let points = vec![hub, pos[i]];
            let physical = polyline_length(&points);
            Segment { id: 0, name: format!("S{}", i + 1), start: common, end: i, points, closed: false, physical, length: physical, wires: Vec::new(), diameter: 0.0 }
        })
        .collect();
    let at = |d: &str| devices.iter().position(|x| x == d).unwrap_or(0);
    let routes = wires.iter().map(|w| Some(if w.from.0 == w.to.0 { Vec::new() } else { vec![at(&w.from.0), at(&w.to.0)] })).collect();
    finish(Source::Generated, nodes, segments, routes, wires)
}

type Parts = (Vec<Node>, Vec<Segment>, Vec<Option<Vec<usize>>>);

/// Removes segments shorter than `min` that end at a node without connectors: that
/// node is merged into the other end (cells next to a branch point or a connector).
fn merge_short(mut nodes: Vec<Node>, mut segments: Vec<Segment>, mut routes: Vec<Option<Vec<usize>>>, min: f32) -> Parts {
    loop {
        let found = segments.iter().position(|s| s.start == s.end || (s.physical < min && (nodes[s.start].connectors.is_empty() || nodes[s.end].connectors.is_empty())));
        let Some(si) = found else { break };
        let s = segments.remove(si);
        for r in routes.iter_mut().flatten() {
            r.retain(|&x| x != si);
            for x in r.iter_mut() {
                if *x > si {
                    *x -= 1;
                }
            }
            r.dedup();
        }
        if s.start == s.end {
            continue;
        }
        let (keep, drop) = if nodes[s.start].connectors.is_empty() { (s.end, s.start) } else { (s.start, s.end) };
        let at = nodes[keep].pos;
        let moved = std::mem::take(&mut nodes[drop].connectors);
        nodes[keep].connectors.extend(moved);
        nodes.remove(drop);
        let fix = |n: usize| if n == drop { if keep > drop { keep - 1 } else { keep } } else if n > drop { n - 1 } else { n };
        for t in segments.iter_mut() {
            if t.start == drop {
                t.points[0] = at;
            }
            if t.end == drop {
                let last = t.points.len() - 1;
                t.points[last] = at;
            }
            t.start = fix(t.start);
            t.end = fix(t.end);
            t.points = simplify(std::mem::take(&mut t.points));
            if t.points.len() < 2 {
                t.points = vec![at, at];
            }
            t.physical = polyline_length(&t.points);
            t.length = t.physical;
        }
    }
    for (i, n) in nodes.iter_mut().enumerate() {
        n.name = format!("N{}", i + 1);
    }
    for (i, s) in segments.iter_mut().enumerate() {
        s.name = format!("S{}", i + 1);
    }
    (nodes, segments, routes)
}

/// Drops points on a straight line between their neighbours.
pub fn simplify(points: Vec<V3>) -> Vec<V3> {
    let mut out: Vec<V3> = Vec::with_capacity(points.len());
    for q in points {
        if out.last().is_some_and(|l| dist(*l, q) < 1e-3) {
            continue;
        }
        if out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let (u, v) = (sub(b, a), sub(q, b));
            let c = openecraft_parts::vec3::cross(u, v);
            if c.iter().all(|x| x.abs() < 1e-3 * (1.0 + dist(a, q))) && openecraft_parts::vec3::dot(u, v) > 0.0 {
                out.pop();
            }
        }
        out.push(q);
    }
    out
}

/// A problem of a stored topology or of the parts on its segments.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// Two nodes, segments, protections or fixings have the same name.
    DuplicateId(String),
    /// A segment ends at a node that does not exist: (segment, node).
    UnknownNode(String, String),
    /// A protection or fixing lies on a segment that does not exist: (id, segment).
    UnknownSegment(String, String),
    /// A location along a segment is outside 0 … 1: (id).
    OutOfRange(String),
    /// A connector of the harness is at no node.
    ConnectorWithoutNode(String),
    /// A wire cannot be routed through the segments: (wire number, from, to).
    NotRouted(String, String, String),
    /// The bend radius of a node is below the smallest bend radius of its bundle:
    /// (node, radius, smallest), mm.
    BendRadius(String, f32, f32),
    /// The enclosure the harness is laid out in is gone.
    SpaceGone,
    /// The item a node is mounted on is gone: (node).
    ItemGone(String),
    /// A connector stands in an enclosure the harness cannot reach from its own.
    OutOfReach(String),
    /// A cable of a harness laid out in an enclosure is laid and measured on its own, not along the bundle.
    CableApart(String),
    /// What is laid by hand of a wire in the bundle is not used: (from, to).
    ByHand(String, String),
}

/// Problems of the stored topology of a harness and of its protections and fixings.
pub fn problems(prj: &Project, an: &dyn Wired, h: &Harness) -> Vec<Problem> {
    let ws = super::wires(prj, an, &h.tag);
    problems_in(prj, h, &ws, &build(prj, an, h, &ws))
}

/// [`problems`] for the wires and the topology of the harness.
pub fn problems_in(prj: &Project, h: &Harness, ws: &[HarnessWire], t: &Topology) -> Vec<Problem> {
    let mut v = Vec::new();
    let mut ids: BTreeSet<&str> = BTreeSet::new();
    for id in h.nodes.iter().map(|n| &n.name).chain(h.segments.iter().map(|s| &s.name)).chain(h.protections.iter().map(|p| &p.name)).chain(h.fixings.iter().map(|f| &f.name)) {
        if !id.is_empty() && !ids.insert(id) {
            v.push(Problem::DuplicateId(id.clone()));
        }
    }
    for s in &h.segments {
        for n in [&s.start, &s.end] {
            let nodes = || h.nodes.iter().map(|x| (x.id, x.name.as_str()));
            if n.find(nodes()).is_none() {
                v.push(Problem::UnknownNode(s.name.clone(), n.shown(nodes())));
            }
        }
    }
    let on_segment = h.protections.iter().map(|p| (&p.name, &p.segment, vec![p.start, p.end])).chain(h.fixings.iter().map(|f| (&f.name, &f.segment, vec![f.location])));
    for (id, seg, at) in on_segment {
        if *seg != Place::Unset && t.segment_index(seg).is_none() {
            v.push(Problem::UnknownSegment(id.clone(), t.segment_name(seg)));
        }
        if at.iter().any(|x| !(0.0..=1.0).contains(x)) {
            v.push(Problem::OutOfRange(id.clone()));
        }
    }
    if t.source == Source::Stored {
        let mut devices: Vec<&String> = ws.iter().flat_map(|w| [&w.from.0, &w.to.0]).collect();
        devices.sort_by(|a, b| natural_cmp(a, b));
        devices.dedup();
        match space::space_of(&prj.layout, h) {
            Some(own) => {
                v.extend(h.nodes.iter().filter(|n| n.item != 0 && space::item(&prj.layout, n.item).is_none()).map(|n| Problem::ItemGone(n.name.clone())));
                let out = |d: &&&String| crate::panel::locate(prj, d).is_some_and(|(ei, _)| !space::reaches(&prj.layout, own, ei));
                v.extend(devices.iter().filter(out).map(|d| Problem::OutOfReach(d.to_string())));
                let cables: BTreeSet<&String> = ws.iter().map(|w| &w.cable).filter(|c| !c.is_empty()).collect();
                v.extend(cables.into_iter().map(|c| Problem::CableApart(c.clone())));
                let by_hand = |w: &&HarnessWire| {
                    let (a, b) = (super::joined(&w.from), super::joined(&w.to));
                    let key = format!("{a}|{b}");
                    prj.layout.control(&key).is_some_and(|c| c.leads()) || prj.layout.frozen.iter().any(|f| f.key == *key)
                };
                v.extend(ws.iter().filter(|w| w.bundled).filter(by_hand).map(|w| Problem::ByHand(super::joined(&w.from), super::joined(&w.to))));
            }
            None if h.space != 0 => v.push(Problem::SpaceGone),
            None => {}
        }
        for d in devices.into_iter().filter(|d| t.node_of(d).is_none()) {
            v.push(Problem::ConnectorWithoutNode(d.clone()));
        }
        for (w, r) in ws.iter().zip(&t.routes) {
            if r.is_none() && t.node_of(&w.from.0).is_some() && t.node_of(&w.to.0).is_some() {
                v.push(Problem::NotRouted(w.number.clone(), super::joined(&w.from), super::joined(&w.to)));
            }
        }
    }
    let factor = prj.layout.routing.bend_wire;
    for (i, n) in t.nodes.iter().enumerate().filter(|(_, n)| n.bend_radius > 0.0) {
        let d = t.segments.iter().filter(|s| s.start == i || s.end == i).map(|s| s.diameter).fold(0.0, f32::max);
        if n.bend_radius + 1e-3 < factor * d {
            v.push(Problem::BendRadius(n.name.clone(), n.bend_radius, factor * d));
        }
    }
    v
}
