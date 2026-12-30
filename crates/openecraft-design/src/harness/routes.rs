//! The ways of the wires of a harness laid out in an enclosure ([`Harness::space`], roadmap 2.42): each single wire runs
//! from its connection point straight to the node of its device, along the segments and straight to the other connection
//! point. The panel wiring takes these ways and lengths ([`crate::panel::RoutedWire::bundled`]). They are worked out from the
//! harness, the connections, the placements and the routing rules, never from the wiring. A wire without such a way (an end at
//! no node or out of reach, no way through the segments) and the cores of cables are laid by the panel.

use super::space::{self, Places};
use super::{listed, rules, topology, Harness};
use crate::model::Project;
use crate::netlist::{Connection, ConnectionKey};
use crate::panel::{self, doors::leaf_index, DuctRun, Face, Layout};
use openecraft_parts::vec3::{dist, sub, V3};
use std::collections::{BTreeMap, HashMap};

/// The way of a wire along the bundle of its harness.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Bundled {
    pub harness: String,
    /// The enclosure (index) the harness is laid out in.
    pub space: usize,
    /// From the first to the second connection point, layout coordinates.
    pub points: Vec<V3>,
    /// With the set lengths of the segments and the loops at the door hinge, without the reserve.
    pub length: f32,
    /// The stretches of cable ducts its segments lie in, each with its enclosure.
    pub runs: Vec<(usize, DuctRun)>,
}

/// The wires of harnesses that run in their bundles, by their connections.
pub type Routes = BTreeMap<ConnectionKey, Bundled>;

/// How far (mm) from the door leaf a node mounted on nothing belongs to the door.
const ON_DOOR: f32 = 2.0 * panel::DOOR_BUNDLE;

/// The door leaf something is on: its enclosure and number; `None`: it is not on a door.
type Leaf = Option<(usize, usize)>;

fn leaf_of_item(layout: &Layout, id: u64) -> Leaf {
    let (ei, it) = space::item(layout, id).filter(|(_, it)| it.face == Face::Door)?;
    Some((ei, leaf_index(&layout.enclosures[ei], it.center().x)))
}

fn leaf_at(layout: &Layout, pos: &[V3], lineup: &[usize], q: V3) -> Leaf {
    lineup.iter().find_map(|&ei| {
        let (e, [x, _, z]) = (&layout.enclosures[ei], sub(q, pos[ei]));
        (!e.is_room() && x >= 0.0 && x <= e.width && e.depth - z <= ON_DOOR).then(|| (ei, leaf_index(e, x)))
    })
}

/// The loops at the hinges between two places.
fn loops(a: Leaf, b: Leaf) -> f32 {
    if a == b { 0.0 } else { panel::DOOR_LOOP * [a, b].iter().flatten().count() as f32 }
}

/// The harness is laid out in an enclosure: its bundle gives the ways and lengths of its wires.
pub fn designed(h: &Harness) -> bool {
    h.space != 0 && !h.nodes.is_empty() && !h.tag.is_empty()
}

/// The ways of the wires of the harness `h` along its bundle; `conns`: the connections of the project.
pub fn of(prj: &Project, conns: &[Connection], h: &Harness) -> Routes {
    let layout = &prj.layout;
    let Some(space) = space::space_of(layout, h).filter(|_| designed(h)) else { return Routes::new() };
    let own: Vec<&Connection> = conns.iter().filter(|c| c.harness == h.tag && c.cable.is_empty() && c.joint.is_empty()).collect();
    let ends: HashMap<ConnectionKey, &Connection> = own.iter().map(|c| (c.key, *c)).collect();
    let places = Places::new(prj, conns, &h.tag, space);
    let laid = places.laid(h);
    let wires = listed(prj, own.iter().copied(), &|_, _| None);
    let t = topology::stored(&laid, &wires, &rules::steps(prj, h, &wires));
    let lineup = panel::lineup_of(layout, space);
    let leaves: Vec<Leaf> = laid.nodes.iter().map(|n| if space::item(layout, n.item).is_some() { leaf_of_item(layout, n.item) } else { leaf_at(layout, &places.pos, &lineup, n.pos) }).collect();
    let set = |id: u64| h.segments.iter().any(|s| s.id == id && s.length > 0.0);
    // Of each segment its length with the loops, and the ducts it lies in.
    let segments: Vec<(f32, Vec<(usize, DuctRun)>)> = t
        .segments
        .iter()
        .map(|s| {
            let length = s.length + if set(s.id) { 0.0 } else { loops(leaves[s.start], leaves[s.end]) };
            let within = |&ei: &usize| s.points.iter().map(|q| sub(*q, places.pos[ei])).collect::<Vec<_>>();
            let runs = lineup.iter().flat_map(|ei| crate::routing3d::duct_runs(&layout.enclosures[*ei], &within(ei)).into_iter().map(move |r| (*ei, r)));
            (length, runs.collect())
        })
        .collect();
    let mut out = Routes::new();
    for (w, route) in wires.iter().zip(&t.routes) {
        let (Some(route), Some(c)) = (route, ends.get(&w.key)) else { continue };
        let (Some(mut node), Some(last)) = (t.node_of(&w.from.0), t.node_of(&w.to.0)) else { continue };
        let (Some((from, on_from)), Some((to, on_to))) = (places.pin(c.a), places.pin(c.b)) else { continue };
        let mut points = vec![from, t.nodes[node].pos];
        let mut length = dist(from, points[1]) + loops(leaf_of_item(layout, on_from), leaves[node]);
        let mut runs = Vec::new();
        for &i in route {
            let s = &t.segments[i];
            if s.start == node {
                points.extend(&s.points[1..]);
                node = s.end;
            } else {
                points.extend(s.points.iter().rev().skip(1));
                node = s.start;
            }
            length += segments[i].0;
            runs.extend_from_slice(&segments[i].1);
        }
        length += dist(t.nodes[last].pos, to) + loops(leaves[last], leaf_of_item(layout, on_to));
        points.push(to);
        points.dedup_by(|a, b| dist(*a, *b) < 1e-3);
        out.insert(w.key, Bundled { harness: h.tag.clone(), space, points, length, runs });
    }
    out
}

/// The ways of the wires of all harnesses laid out in an enclosure.
pub fn all(prj: &Project, conns: &[Connection]) -> Routes {
    prj.harnesses.iter().filter(|h| designed(h)).flat_map(|h| of(prj, conns, h)).collect()
}

#[cfg(test)]
mod tests;
