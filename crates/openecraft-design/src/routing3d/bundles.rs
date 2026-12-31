//! Cable bundles and their branches: stretches that several routed items share. The
//! routes are traced through a grid; where the same items run along consecutive
//! cells they form one bundle, and where items join or leave there is a branch. Ways
//! running together lie side by side, each on a lane of its own ([`spread_ways`]);
//! where they still run inside or through each other they are pushed apart
//! ([`separate`]). A bundle of wires and cables that run freely is held by cable ties
//! ([`tie_points`]); its ways lie in a square of as many lanes as run through it at
//! once and keep their places round its corners.

use super::grid::INTO_WALL;
use super::{Class, RoutedItem};
use crate::parts::vec3::{add, cross, dist, dot, fillet_each, length, norm, segment_in_box, segments_closest, sub, V3};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

/// Stretch shared by two or more routed items.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Bundle {
    /// Indices into the routed items.
    pub items: Vec<usize>,
    pub points: Vec<V3>,
    pub length: f32,
    /// Outer diameter of the bundle, mm.
    pub diameter: f32,
    pub classes: Vec<Class>,
    /// Where cable ties hold it together (layout coordinates): along a bundle of
    /// wires and cables that run freely, in no cable duct or routing path
    /// ([`tie_points`]); none elsewhere.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ties: Vec<V3>,
}

/// Where items join or leave bundles.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Branch {
    pub at: V3,
    /// Bundles that meet there (indices).
    pub bundles: Vec<usize>,
    /// Items passing through the branch point.
    pub items: usize,
}

type Key = [i32; 3];

/// Diameter of a bundle of items with the given outer diameters (packed round, 15 %
/// gaps).
pub fn diameter(d: impl Iterator<Item = f32>) -> f32 {
    d.map(|x| x * x).sum::<f32>().sqrt() * 1.15
}

type Edge = (Key, Key);

fn key_of(q: V3, cell: f32) -> Key {
    [0, 1, 2].map(|i| (q[i] / cell).round() as i32)
}

/// The cells a stretch runs through, in order.
fn keys_along(points: &[V3], cell: f32) -> Vec<Key> {
    let mut keys: Vec<Key> = Vec::new();
    for s in points.windows(2) {
        let len = ((s[1][0] - s[0][0]).powi(2) + (s[1][1] - s[0][1]).powi(2) + (s[1][2] - s[0][2]).powi(2)).sqrt();
        let steps = (len / (cell * 0.5)).ceil().max(1.0) as usize;
        for k in 0..=steps {
            let t = k as f32 / steps as f32;
            let q = key_of([0, 1, 2].map(|j| s[0][j] + (s[1][j] - s[0][j]) * t), cell);
            if keys.last() != Some(&q) {
                keys.push(q);
            }
        }
    }
    keys
}

/// The edges between neighbouring cells along the keys (only neighbours along one
/// axis: no jumps).
fn edges_along(keys: &[Key]) -> impl Iterator<Item = Edge> + '_ {
    keys.windows(2).filter(|w| (0..3).map(|j| (w[0][j] - w[1][j]).abs()).sum::<i32>() == 1).map(|w| (w[0].min(w[1]), w[0].max(w[1])))
}

/// The edges between consecutive cells with what runs along them (the owners of the
/// `stretches`), and the chains of edges two or more share (the nodes, the owners).
#[allow(clippy::type_complexity)]
fn chains(stretches: &[(usize, &[V3])], cell: f32) -> (BTreeMap<Edge, BTreeSet<usize>>, Vec<(Vec<Key>, Vec<usize>)>) {
    let mut edges: BTreeMap<Edge, BTreeSet<usize>> = BTreeMap::new();
    for &(owner, points) in stretches {
        for e in edges_along(&keys_along(points, cell)) {
            edges.entry(e).or_default().insert(owner);
        }
    }
    let shared: BTreeMap<Edge, &BTreeSet<usize>> = edges.iter().filter(|(_, s)| s.len() >= 2).map(|(k, s)| (*k, s)).collect();
    let mut at: BTreeMap<Key, Vec<Edge>> = BTreeMap::new();
    for e in edges.keys() {
        at.entry(e.0).or_default().push(*e);
        at.entry(e.1).or_default().push(*e);
    }
    // A node in the middle of a bundle has two edges with the same items.
    let through = |n: Key| -> bool {
        let list = &at[&n];
        list.len() == 2 && edges[&list[0]] == edges[&list[1]]
    };
    let mut out = Vec::new();
    let mut seen: BTreeSet<Edge> = BTreeSet::new();
    for (&e, set) in &shared {
        if seen.contains(&e) {
            continue;
        }
        seen.insert(e);
        let mut chain: Vec<Key> = vec![e.0, e.1];
        // Extend at both ends while the next node continues the same bundle.
        for front in [false, true] {
            loop {
                let (end, before) = if front { (chain[0], chain[1]) } else { (chain[chain.len() - 1], chain[chain.len() - 2]) };
                if !through(end) {
                    break;
                }
                let Some(next) = at[&end].iter().find(|x| **x != (before.min(end), before.max(end))).copied() else { break };
                if seen.contains(&next) {
                    break;
                }
                seen.insert(next);
                let other = if next.0 == end { next.1 } else { next.0 };
                if front {
                    chain.insert(0, other);
                } else {
                    chain.push(other);
                }
            }
        }
        out.push((chain, set.iter().copied().collect()));
    }
    (edges, out)
}

/// Bundles and branches of the routed items (`cell`: grid edge length).
pub fn find(items: &[RoutedItem], cell: f32) -> (Vec<Bundle>, Vec<Branch>) {
    let centre = |k: Key| -> V3 { [0, 1, 2].map(|i| k[i] as f32 * cell) };
    let stretches: Vec<(usize, &[V3])> = items.iter().enumerate().filter(|(_, it)| it.routed()).flat_map(|(i, it)| it.stretches().into_iter().map(move |(_, p)| (i, p))).collect();
    let (edges, chains) = chains(&stretches, cell);
    let shared: BTreeMap<Edge, &BTreeSet<usize>> = edges.iter().filter(|(_, s)| s.len() >= 2).map(|(k, s)| (*k, s)).collect();
    let mut at: BTreeMap<Key, Vec<Edge>> = BTreeMap::new();
    for e in edges.keys() {
        at.entry(e.0).or_default().push(*e);
        at.entry(e.1).or_default().push(*e);
    }
    let through = |n: Key| -> bool {
        let list = &at[&n];
        list.len() == 2 && edges[&list[0]] == edges[&list[1]]
    };
    let mut bundles: Vec<Bundle> = Vec::new();
    for (chain, members) in chains {
        let points = super::grid::simplify(chain.iter().map(|k| centre(*k)).collect());
        let mut classes: Vec<Class> = members.iter().map(|&i| items[i].class).collect();
        classes.sort();
        classes.dedup();
        bundles.push(Bundle {
            length: (chain.len() - 1) as f32 * cell,
            diameter: diameter(members.iter().map(|&i| items[i].diameter)),
            items: members,
            points,
            classes,
            ties: Vec::new(),
        });
    }
    // Branches: nodes where bundles end and items go different ways.
    let mut branches = Vec::new();
    for (&n, list) in &at {
        if through(n) || list.len() < 2 || !list.iter().any(|e| shared.contains_key(e)) {
            continue;
        }
        let c = centre(n);
        let touching: Vec<usize> = (0..bundles.len()).filter(|&b| bundles[b].points.first().is_some_and(|q| same(*q, c)) || bundles[b].points.last().is_some_and(|q| same(*q, c))).collect();
        let passing: BTreeSet<usize> = list.iter().flat_map(|e| edges[e].iter().copied()).collect();
        if !touching.is_empty() && passing.len() >= 2 {
            branches.push(Branch { at: c, bundles: touching, items: passing.len() });
        }
    }
    (bundles, branches)
}

/// The way of a bundle as its first item was routed (the points of the bundle itself
/// lie on the cells it was traced through, `cell` wide, up to half a cell beside it):
/// the points of that item in those cells, and the enclosure the stretch of the item
/// they are of starts in ([`RoutedItem::stretches`]).
pub fn way_of(bundle: &Bundle, items: &[RoutedItem], cell: f32) -> (Option<usize>, Vec<V3>) {
    let Some(it) = bundle.items.first().and_then(|&i| items.get(i)) else { return (None, Vec::new()) };
    let on: BTreeSet<Key> = keys_along(&bundle.points, cell).into_iter().collect();
    let mut best: (Option<usize>, Vec<V3>) = (None, Vec::new());
    for (leg, points) in it.stretches() {
        let mut run: Vec<V3> = Vec::new();
        let mut keep = |run: &mut Vec<V3>| {
            if super::grid::length(run) > super::grid::length(&best.1) {
                best = (leg.or(it.enclosures.first().copied()), std::mem::take(run));
            }
            run.clear();
        };
        for s in points.windows(2) {
            let steps = (dist(s[0], s[1]) / (cell * 0.5)).ceil().max(1.0) as usize;
            for k in 0..=steps {
                let q = add(s[0], scale(sub(s[1], s[0]), k as f32 / steps as f32));
                if on.contains(&key_of(q, cell)) {
                    run.push(q);
                } else {
                    keep(&mut run);
                }
            }
        }
        keep(&mut run);
    }
    (best.0, super::grid::simplify(best.1))
}

/// Where cable ties hold a bundle that runs along `way`: on its straight stretches,
/// `margin` mm from their ends (where its routes bend, join and leave) and no further
/// than `pitch` mm apart; one in the middle of a stretch just long enough.
pub fn tie_points(way: &[V3], margin: f32, pitch: f32) -> Vec<V3> {
    let mut ties = Vec::new();
    for s in way.windows(2) {
        let room = dist(s[0], s[1]) - 2.0 * margin;
        if room < 0.0 || pitch <= 0.0 {
            continue;
        }
        let n = (room / pitch).ceil() as usize + 1;
        let along = norm(sub(s[1], s[0]));
        for k in 0..n {
            let t = if n == 1 { room / 2.0 } else { room * k as f32 / (n - 1) as f32 };
            ties.push(add(s[0], scale(along, margin + t)));
        }
    }
    ties
}

/// The inside of a cable duct the ways may run along: its box and the direction away
/// from the surface it stands on (its base).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Channel {
    pub inside: (V3, V3),
    pub floor: V3,
    /// Height above the floor of its inside up to which its walls are closed (the rim
    /// below the slots of a cable duct): a way crosses them above it.
    pub rim: f32,
    /// Thickness of its side walls (0: open, a cable tray): the strands keep out of
    /// them but where they cross them.
    pub wall: f32,
    /// It is filled from its floor up ([`crate::model::routing3d::RoutingRules::fill_from_floor`]);
    /// otherwise its ways lie as high as they were routed, over the rim of its walls.
    pub from_floor: bool,
}

/// A polyline laid out with others by [`spread_ways`]: its corners, their bend radii, its
/// outer diameter, and the surface it runs along (the mounting plate): the direction
/// away from it (none: free) and how far it may come nearer to it.
pub struct Way<'a> {
    pub points: &'a [V3],
    pub radii: &'a [f32],
    pub diameter: f32,
    pub rest: V3,
    pub below: f32,
    /// Points per quarter turn of its bends where [`lay_out`] bends it round its corners.
    pub steps: usize,
    /// Laid as it is (the cores of a cable where they part): the others keep off it.
    pub held: bool,
    /// Tied into a bundle with the ways it runs together with (a wire or cable where
    /// there is no cable duct): their lanes form a square in the order the ways come to
    /// the bundle and leave it, not rows as deep as they lie in front of the surface.
    pub tied: bool,
    /// Its layer in the channels: under the ways of higher ones ([`crate::model::routing3d::RouteControl::layer`]).
    pub layer: i32,
    /// The direction it leaves its first and its last point in, where known (a
    /// connection point, a cable gland; none: zero): it runs straight out of them. As
    /// long as the cells of the routing there are wide.
    pub leave: [V3; 2],
    /// How far it runs straight out of its first and its last point before it bends
    /// (a ferrule or terminal there), mm.
    pub straight: [f32; 2],
}

/// The ways drawn apart from those they run together with, with the bend radius of each
/// corner. Straight stretches along the same axis that overlap and lie closer than
/// their thicknesses together (or to one that does) form a group with a lane for each,
/// the lanes side by side around the middle of the group as far apart as its thickest
/// way, so that no two ways run inside each other. Along a surface (the mounting plate)
/// the lanes lie in rows away from it as far as the ways may move towards it and away
/// (as deep as they lie in front of it), each row side by side along the surface;
/// elsewhere they form a square turned like the bundles round their corners (traced
/// through a grid of `cell`). In one of the `channels` (along it) they lie in it as
/// [`crate::panel::duct_lanes`] packs them. Elsewhere the lanes keep out of the
/// `obstacles` (boxes) a way did not run through before and in the `insides` (boxes,
/// the cabinets) it ran in: centred on the group, otherwise all to one side of it (or a
/// corner), otherwise (along a surface) in one stack away from it; where none of them
/// does, the group stays as it is. Its ends stay where they are; from them, and from
/// lane to lane at its corners, a way runs on slanting pieces ([`lay`]).
pub fn spread_ways(ways: &[Way], cell: f32, obstacles: &[(V3, V3)], channels: &[Channel], insides: &[(V3, V3)]) -> Vec<(Vec<V3>, Vec<f32>)> {
    let stretches: Vec<(usize, &[V3])> = ways.iter().enumerate().filter(|(_, w)| !w.held).map(|(i, w)| (i, w.points)).collect();
    let (_, chains) = chains(&stretches, cell);
    let across = turned(&chains);
    let runs = runs_of(ways);
    let channels = &layered(ways, &runs, channels)[..];
    let groups = groups(ways, &runs);
    // The move of each run onto its lane, across its axis.
    let mut moves: HashMap<(usize, usize), V3> = HashMap::new();
    // The bundles of ways tied together last, the largest first, and once more: each
    // of their ways takes its lane by where it lies on the bundles before and after.
    let all_tied = |members: &Vec<usize>| members.iter().all(|&r| ways[runs[r].0].tied);
    let members = sharing(&runs, groups, channels);
    let mut order: Vec<&Vec<usize>> = members.iter().collect();
    order.sort_by_key(|m| (all_tied(m), std::cmp::Reverse(if all_tied(m) { m.len() } else { 0 })));
    let again: Vec<&Vec<usize>> = order.iter().copied().filter(|m| all_tied(m)).collect();
    // The stretches that run with others.
    let together: std::collections::HashSet<(usize, usize)> = order.iter().flat_map(|m| m.iter().map(|&r| (runs[r].0, runs[r].1))).collect();
    for members in order.into_iter().chain(again) {
        let axis = runs[members[0]].2;
        let stacked = channel_of(&runs, members, channels);
        let middle = if stacked.is_some() { middle(&runs, members) } else { scale(members.iter().fold([0.0; 3], |m, &r| add(m, runs[r].5)), 1.0 / members.len() as f32) };
        let line = (axis, {
            let mut k = key_of(middle, cell);
            k[axis] = 0;
            k
        });
        // In a duct along it: packed into it.
        if let Some(c) = stacked.map(|c| &channels[c]).or_else(|| channels.iter().find(|c| inside(c, middle) && along(c, axis))) {
            let at: Vec<(V3, f32)> = members.iter().map(|&r| (runs[r].5, ways[runs[r].0].diameter)).collect();
            // In the order of the sides the ways come into the channel from (or leave it
            // to), so that they do not cross each other there.
            let up = (0..3).find(|&k| k != axis && c.floor[k].abs() > 0.5).unwrap_or((axis + 1) % 3);
            let across_axis = 3 - axis - up;
            let approach = |m: usize| -> f32 {
                let (i, j, ..) = runs[members[m]];
                let pts = ways[i].points;
                let at = pts[j];
                [j.checked_sub(1).map(|k| pts[k]), pts.get(j + 2).copied()].into_iter().flatten().map(|q| q[across_axis] - at[across_axis]).find(|v| v.abs() > 1e-3).unwrap_or(0.0)
            };
            let mut order: Vec<usize> = (0..members.len()).collect();
            let layers: Vec<i32> = members.iter().map(|&r| ways[runs[r].0].layer).collect();
            order.sort_by(|&a, &b| layers[a].cmp(&layers[b]).then(approach(a).total_cmp(&approach(b))).then(a.cmp(&b)));
            for (&r, to) in members.iter().zip(packed(c, axis, &at, &order, &layers)) {
                moves.insert((runs[r].0, runs[r].1), to);
            }
            continue;
        }
        // Across a duct (the short way from one duct into the next at a junction): the
        // runs stay where they are, between their lanes in the ducts.
        if channels.iter().any(|c| inside(c, middle)) {
            continue;
        }
        let gap = members.iter().map(|&r| ways[runs[r].0].diameter).fold(0.0, f32::max) + 1.0;
        // Tied together: as many lanes as ways run through the bundle at once.
        let tied = all_tied(members);
        let spans: Vec<(f32, f32)> = members.iter().map(|&r| (runs[r].3, runs[r].4)).collect();
        let lanes = if tied { lanes_at_once(&spans).len() } else { members.len() };
        // The surface the ways run along, across their axis.
        let rest = members.iter().map(|&r| ways[runs[r].0].rest).find(|n| *n != [0.0; 3]).map(|mut n| {
            n[axis] = 0.0;
            n
        });
        let rest = rest.filter(|n| dot(*n, *n) > 0.25).map(norm);
        let (u, v, cols, rows) = match rest {
            Some(n) => {
                let below = members.iter().map(|&r| ways[runs[r].0].below).fold(f32::INFINITY, f32::min).max(0.0);
                let square = lanes.div_ceil((lanes as f32).sqrt().ceil() as usize);
                let rows = ((2.0 * below / gap).floor() as usize + 1).min(if tied { square } else { lanes });
                (norm(cross(unit(axis), n)), n, lanes.div_ceil(rows), rows)
            }
            None => {
                let (u, v) = across.get(&line).copied().unwrap_or((unit((axis + 1) % 3), unit((axis + 2) % 3)));
                let cols = (lanes as f32).sqrt().ceil() as usize;
                (u, v, cols, lanes.div_ceil(cols))
            }
        };
        // The lane of each way: tied together, the one nearest to where it wants to lie.
        let lane: Vec<usize> = if tied {
            let places: Vec<V3> = (0..cols * rows).map(|k| add(scale(u, ((k % cols) as f32 - (cols - 1) as f32 / 2.0) * gap), scale(v, ((k / cols) as f32 - (rows - 1) as f32 / 2.0) * gap))).collect();
            let wants: Vec<V3> = members.iter().map(|&r| wanted(ways, (runs[r].0, runs[r].1), axis, &moves, &together, gap, cols.max(rows) as f32 * gap)).collect();
            tied_lanes(&wants, &spans, &places)
        } else {
            (0..members.len()).collect()
        };
        // The moves of the members onto lanes of `cols` × `rows` around the middle,
        // shifted by `aside` lanes along `u` and `v`, away from the surface where they
        // come too near to it.
        let layout = |cols: usize, rows: usize, aside: (f32, f32)| -> Vec<V3> {
            let mut tos: Vec<V3> = members
                .iter()
                .enumerate()
                .map(|(m, &r)| {
                    let k = lane[m];
                    let (c, row) = ((k % cols) as f32 - (cols - 1) as f32 / 2.0 + aside.0, (k / cols) as f32 - (rows - 1) as f32 / 2.0 + aside.1);
                    let mut to = sub(add(middle, add(scale(u, c * gap), scale(v, row * gap))), runs[r].5);
                    to[axis] = 0.0;
                    to
                })
                .collect();
            if let Some(n) = rest {
                let shift = members.iter().zip(&tos).map(|(&r, to)| -ways[runs[r].0].below - dot(*to, n)).fold(0.0, f32::max);
                for to in &mut tos {
                    *to = add(*to, scale(n, shift));
                }
            }
            tos
        };
        // Moved, no run enters an obstacle it did not run through before or comes further
        // out of an inside it ran in. Its ends go along it with the stretches before and
        // after it that are on their lanes already (a stretch lifted off the plate lengthens
        // the one coming down from it): it is checked as far as it then runs.
        let clear = |tos: &[V3]| {
            members.iter().zip(tos).all(|(&r, to)| {
                let (i, j, axis, from, till, at) = runs[r];
                let (mut a, mut b) = (at, at);
                (a[axis], b[axis]) = (from, till);
                let half = ways[i].diameter / 2.0;
                let kept = |o: V3, (lo, hi): (V3, V3)| {
                    let q = add(o, *to);
                    !within(o, (lo, hi)) || (0..3).all(|k| q[k] >= (lo[k] + half).min(o[k]) - 1e-3 && q[k] <= (hi[k] - half).max(o[k]) + 1e-3)
                };
                let neighbour = |k: Option<usize>| k.and_then(|k| moves.get(&(i, k))).map_or(0.0, |m| m[axis]);
                let (mut p, mut q) = (add(ways[i].points[j], *to), add(ways[i].points[j + 1], *to));
                p[axis] += neighbour(j.checked_sub(1));
                q[axis] += neighbour(Some(j + 1));
                insides.iter().all(|inside| kept(a, *inside) && kept(b, *inside))
                    && obstacles.iter().all(|(lo, hi)| {
                        let bx = (lo.map(|x| x - half), hi.map(|x| x + half));
                        segment_in_box(p, q, bx).is_none() || segment_in_box(a, b, bx).is_some()
                    })
            })
        };
        let (su, sv) = ((cols - 1) as f32 / 2.0, (rows - 1) as f32 / 2.0);
        let mut tries = vec![(cols, rows, (0.0, 0.0))];
        for (a, b) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            let aside = (a * su, b * sv);
            if aside != (0.0, 0.0) && !tries.iter().any(|t| t.2 == aside) {
                tries.push((cols, rows, aside));
            }
        }
        if cols > 1 && rest.is_some() {
            tries.push((1, if tied { cols * rows } else { members.len() }, (0.0, 0.0)));
        }
        let chosen = tries.into_iter().map(|(c, r, aside)| layout(c, r, aside)).find(|tos| clear(tos));
        if let Some(tos) = chosen {
            for (&r, to) in members.iter().zip(tos) {
                moves.insert((runs[r].0, runs[r].1), to);
            }
        }
    }
    on_lanes(ways, &moves, channels)
}

/// The points, bend radii and passages over the walls of a way on its lanes.
type Laid = (Vec<V3>, Vec<f32>, Vec<Option<Passage>>);

/// The ways with their runs moved onto their lanes (`moves`, by way and stretch), over
/// the walls of the channels and over one another there.
fn on_lanes(ways: &[Way], moves: &HashMap<(usize, usize), V3>, channels: &[Channel]) -> Vec<(Vec<V3>, Vec<f32>)> {
    let mut laid: Vec<Laid> = ways
        .iter()
        .enumerate()
        .map(|(i, way)| {
            if way.held {
                return (way.points.to_vec(), way.radii.to_vec(), vec![None; way.points.len()]);
            }
            let offsets: Vec<V3> = (0..way.points.len().saturating_sub(1)).map(|j| moves.get(&(i, j)).copied().unwrap_or([0.0; 3])).collect();
            // (The stretches on a lane of a bundle of ways tied together.)
            let tied: Vec<bool> = (0..offsets.len()).map(|j| way.tied && moves.contains_key(&(i, j))).collect();
            let (points, radii) = lay(way.points, way.radii, &offsets, &tied, way.leave, way.straight);
            let (points, passages) = passages(&points, way.diameter / 2.0, channels);
            (points, radii, passages)
        })
        .collect();
    let half: Vec<f32> = ways.iter().map(|w| w.diameter / 2.0).collect();
    over_one_another(&mut laid, &half, channels);
    let from_floor = channels.iter().any(|c| c.from_floor);
    laid.into_iter()
        .zip(ways)
        .map(|((points, radii, passages), way)| {
            if way.held {
                return (points, radii);
            }
            let (mut points, radii) = in_ducts(points, radii, way.diameter / 2.0, channels, &passages);
            // Over the wall of a channel filled from its floor it rises from its end, which stays.
            if !from_floor {
                return (points, radii);
            }
            if let (Some(q), Some(end)) = (points.first_mut(), way.points.first().filter(|_| way.leave[0] != [0.0; 3])) {
                *q = *end;
            }
            if let (Some(q), Some(end)) = (points.last_mut(), way.points.last().filter(|_| way.leave[1] != [0.0; 3])) {
                *q = *end;
            }
            (points, radii)
        })
        .collect()
}

/// How much (mm) of the segment from `a` to `b` of a way `half` as thick runs inside the stretches `lain`: all of what runs
/// in the middle of one, less the nearer it comes to only touching it.
fn run_inside(a: V3, b: V3, half: f32, lain: &[(V3, V3, f32)]) -> f32 {
    let d = sub(b, a);
    let in_one = |t: &(V3, V3, f32)| {
        let (r, on) = (half + t.2 - 0.1, norm(sub(t.1, t.0)));
        let Some((from, to)) = super::grid::beside_segment(a, d, sub(t.0, scale(on, r)), add(t.1, scale(on, r)), r) else { return 0.0 };
        // (One less the square of how far aside it lies, over the way there.)
        let w = sub(a, t.0);
        let (w, d) = (sub(w, scale(on, dot(w, on))), sub(d, scale(on, dot(d, on))));
        let whole = |t: f32| t - (dot(w, w) * t + dot(w, d) * t * t + dot(d, d) * t * t * t / 3.0) / (r * r);
        (whole(to) - whole(from)).max(0.0)
    };
    lain.iter().map(in_one).sum::<f32>() * length(d)
}

/// Whether the stretch from `a` to `b` of a way `half` as thick runs along the cable duct `c` in one of its side walls.
fn in_side_wall(c: &Channel, a: V3, b: V3, half: f32) -> bool {
    let d = norm(sub(b, a));
    let side = |k: usize| c.floor[k].abs() < 0.5 && d[k].abs() < 0.5;
    let reaches = |q: V3, k: usize| (q[k] + half - c.inside.1[k]).max(c.inside.0[k] - (q[k] - half));
    dist(a, b) > 4.0 * c.wall && (0..3).any(|k| side(k) && [a, b].iter().all(|q| (INTO_WALL..c.wall + 2.0 * half).contains(&reaches(*q, k))))
}

/// How much (mm) of the way `p`, `half` as thick, runs along one of the cable ducts `channels` in a side wall of it.
pub(super) fn along_walls(channels: &[Channel], p: &[V3], half: f32) -> f32 {
    let there = |c: &Channel, x: V3| (0..3).all(|k| x[k] >= c.inside.0[k] - c.wall - 1.0 && x[k] <= c.inside.1[k] + c.wall + 1.0);
    let walled = |s: &&[V3]| channels.iter().any(|c| there(c, scale(add(s[0], s[1]), 0.5)) && in_side_wall(c, s[0], s[1], half));
    p.windows(2).filter(walled).map(|s| dist(s[0], s[1])).sum()
}

/// The lanes in the cable duct `c` for the stretch from `a` to `b` of a way `half` as thick: how far beside its place each lies,
/// and what it costs with what of it runs inside the stretches `lain`.
fn lanes_in(c: &Channel, a: V3, b: V3, half: f32, lain: &[(V3, V3, f32)]) -> Vec<(V3, f32)> {
    // Lanes to a side and up or down at most.
    const ASIDE: i32 = 4;
    const ROWS: i32 = 2;
    let d = norm(sub(b, a));
    let up = if dot(d, c.floor).abs() < 0.7 { c.floor } else { unit((0..3).max_by(|a, b| (c.inside.1[*a] - c.inside.0[*a]).total_cmp(&(c.inside.1[*b] - c.inside.0[*b]))).unwrap_or(0)) };
    let up = norm(sub(up, scale(d, dot(up, d))));
    let side = cross(d, up);
    let gap = half + lain.iter().filter(|t| super::grid::segment_gap(a, b, t.0, t.1).0 < 4.0 * half + t.2).map(|t| t.2).fold(half, f32::max) + 0.3;
    let fits = |q: V3, to: V3| (0..3).all(|k| (q[k] + to[k] >= (c.inside.0[k] + half).min(q[k])) && (q[k] + to[k] <= (c.inside.1[k] - half).max(q[k])));
    (-ASIDE..=ASIDE)
        .flat_map(|x| (-ROWS..=ROWS).map(move |y| (x as f32 * gap, y as f32 * gap)))
        .map(|(x, y)| (add(scale(side, x), scale(up, y)), x.abs() + 1.5 * y.abs()))
        .filter(|(to, _)| fits(a, *to) && fits(b, *to))
        .map(|(to, far)| (to, far + 10.0 * run_inside(add(a, to), add(b, to), half, lain)))
        .collect()
}

/// The way `p` of a route laid by hand, its bend radii `radii`, that runs inside those laid before it (their stretches
/// `lain`) or back inside itself in one of the `channels`: there it takes the nearest lane free, its ends where they are, and
/// what lies on the way `before` stays. `clear`: a stretch, and whether it begins or ends the way, runs into nothing else.
/// `None`: all of it stays as it is.
pub(super) fn on_free_lanes(p: &[V3], before: &[V3], radii: &[f32], half: f32, lain: &[(V3, V3, f32)], channels: &[Channel], clear: &dyn Fn(&[V3], [bool; 2]) -> bool) -> Option<(Vec<V3>, Vec<f32>)> {
    // How many lanes of a stretch are weighed against those of the next one.
    const WEIGHED: usize = 12;
    let n = p.len().checked_sub(2)? + 1;
    // (One in the wall of a cable duct is in it too.)
    let walled = |c: &Channel| Channel { inside: (c.inside.0.map(|v| v - c.wall), c.inside.1.map(|v| v + c.wall)), ..*c };
    let channel = |j: usize| {
        let middle = scale(add(p[j], p[j + 1]), 0.5);
        channels.iter().find(|c| inside(c, middle)).or_else(|| channels.iter().find(|c| inside(&walled(c), middle)))
    };
    let along = |j: usize| norm(sub(p[j + 1], p[j]));
    let back = |j: usize, k: usize| dot(along(j), along(k)) < -0.9;
    // What a stretch keeps clear of: with its own stretches before `up_to` that it comes back beside, or once more after
    // that, on their lanes `to`.
    let beside = |j: usize, up_to: usize, to: &[V3]| -> Vec<(V3, V3, f32)> {
        let own = (0..up_to.min(j.saturating_sub(1))).filter(|k| back(*k, j) || (*k + 1..j).any(|i| back(i, *k) && back(i, j)));
        lain.iter().copied().chain(own.map(|k| (add(p[k], to[k]), add(p[k + 1], to[k]), half))).collect()
    };
    let lay_there = |q: V3| before.windows(2).any(|s| super::grid::dist_to_segment(q, s[0], s[1]) < 0.1);
    let kept: Vec<bool> = (0..n).map(|j| lay_there(p[j]) && lay_there(p[j + 1]) && lay_there(scale(add(p[j], p[j + 1]), 0.5))).collect();
    if !(0..n).any(|j| !kept[j] && channel(j).is_some() && run_inside(p[j], p[j + 1], half, &beside(j, n, &vec![[0.0; 3]; n])) > 0.0) {
        return None;
    }
    let onto = |j: usize, aside: f32| (LANE_CHANGE * aside).min(dist(p[j], p[j + 1]) / 2.0);
    let one_way = |j: usize| dot(along(j - 1), along(j)).abs() > 0.97;
    // Where a way that goes straight on at the corner `j` has come from the lane `a` onto `b`.
    let across = |j: usize, a: V3, b: V3| add(add(p[j], b), scale(along(j), onto(j, dist(a, b))));
    // Where the lanes `a` and `b` of the stretches before and after the corner `j` meet, and how far they miss each other.
    let corner = |j: usize, a: V3, b: V3| -> (V3, f32) {
        let (d, e) = (along(j - 1), along(j));
        if one_way(j) {
            return (add(p[j], scale(add(a, b), 0.5)), 4.0 * dist(a, b));
        }
        let (v, c) = (sub(a, b), dot(d, e));
        let (t, s) = ((c * dot(e, v) - dot(d, v)) / (1.0 - c * c), (dot(e, v) - c * dot(d, v)) / (1.0 - c * c));
        let (q, r) = (add(a, scale(d, t)), add(b, scale(e, s)));
        // (The longer one stays on its lane.)
        let on = if dist(p[j - 1], p[j]) > dist(p[j], p[j + 1]) { q } else { r };
        (add(p[j], on), 3.0 * dist(q, r))
    };
    // The lanes of each stretch: how far aside, and what they cost.
    let lanes_of = |j: usize, lain: &[(V3, V3, f32)]| -> Vec<(V3, f32)> {
        let stays = vec![([0.0; 3], 10.0 * run_inside(p[j], p[j + 1], half, lain))];
        let Some(c) = channel(j).filter(|_| !kept[j] && dist(p[j], p[j + 1]) > 1e-3) else { return stays };
        let d = along(j);
        let mut all = lanes_in(c, p[j], p[j + 1], half, lain);
        let ends = [j == 0, j + 1 == n];
        let ways = |to: V3| {
            let (mut a, mut b) = (add(p[j], to), add(p[j + 1], to));
            let on = onto(j, length(to));
            let mut way = Vec::new();
            if ends[0] {
                a = add(a, scale(d, on));
                way.push(p[j]);
            }
            if ends[1] {
                b = sub(b, scale(d, on));
            }
            way.extend([a, b]);
            way.extend(ends[1].then_some(p[n]));
            way
        };
        // (With the pieces onto it at the ends of the way.)
        for l in all.iter_mut().filter(|l| l.0 != [0.0; 3] && (ends[0] || ends[1])) {
            let way = ways(l.0);
            let over = [ends[0].then(|| (way[0], way[1])), ends[1].then(|| (way[way.len() - 2], way[way.len() - 1]))];
            l.1 += over.into_iter().flatten().map(|(a, b)| 10.0 * run_inside(a, b, half, lain)).sum::<f32>();
        }
        all.sort_by(|a, b| a.1.total_cmp(&b.1));
        let all: Vec<(V3, f32)> = all.into_iter().filter(|l| l.0 == [0.0; 3] || clear(&ways(l.0), ends)).take(WEIGHED).collect();
        if all.is_empty() { stays } else { all }
    };
    // The cheapest lanes one after the other: how they meet, and that none runs into the others at the corner.
    let reach = 12.0 * half;
    let cheapest = |lanes: &[Vec<(V3, f32)>], lain: &[Vec<(V3, V3, f32)>], strict: bool| -> Option<(f32, Vec<V3>)> {
        let mut steps: Vec<Vec<(f32, usize)>> = vec![lanes[0].iter().map(|l| (l.1, 0)).collect()];
        for j in 1..n {
            let short = |q: V3, to: V3| add(q, scale(norm(sub(to, q)), reach.min(dist(q, to))));
            let step = |b: &(V3, f32)| {
                let from = lanes[j - 1].iter().zip(&steps[j - 1]).enumerate().map(|(k, (a, before))| {
                    let (q, missed) = corner(j, a.0, b.0);
                    let (from, on) = (short(q, add(p[j - 1], a.0)), short(q, add(p[j + 1], b.0)));
                    let meets = if one_way(j) && dist(a.0, b.0) > 1e-3 {
                        run_inside(add(p[j], a.0), across(j, a.0, b.0), half, &lain[j])
                    } else {
                        run_inside(q, from, half, &lain[j - 1]) + run_inside(q, on, half, &lain[j])
                    };
                    let through = strict && (a.0 != [0.0; 3] || b.0 != [0.0; 3]) && !clear(&[from, q, on], [false; 2]);
                    (before.0 + b.1 + missed + 10.0 * meets + if through { f32::INFINITY } else { 0.0 }, k)
                });
                from.min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or_default()
            };
            let next = lanes[j].iter().map(step).collect();
            steps.push(next);
        }
        let mut k = (0..lanes[n - 1].len()).min_by(|a, b| steps[n - 1][*a].0.total_cmp(&steps[n - 1][*b].0))?;
        let cost = steps[n - 1][k].0;
        let mut to = vec![[0.0; 3]; n];
        for j in (0..n).rev() {
            to[j] = lanes[j][k].0;
            k = steps[j][k].1;
        }
        Some((cost, to))
    };
    let choose = |strict: bool| -> Option<Vec<V3>> {
        let mut lain: Vec<Vec<(V3, V3, f32)>> = (0..n).map(|j| beside(j, 0, &[])).collect();
        let mut lanes: Vec<Vec<(V3, f32)>> = (0..n).map(|j| lanes_of(j, &lain[j])).collect();
        let (mut cost, mut to) = cheapest(&lanes, &lain, strict)?;
        // Where it comes back inside itself, what lies up to the turn stays on its lanes, and it goes on beside that.
        for j in 2..n {
            let itself = beside(j, j - 1, &to);
            if run_inside(add(p[j], to[j]), add(p[j + 1], to[j]), half, &itself) > run_inside(add(p[j], to[j]), add(p[j + 1], to[j]), half, &lain[j]) {
                for (k, lanes) in lanes.iter_mut().enumerate().take(j - 1) {
                    lanes.retain(|l| l.0 == to[k]);
                }
                for k in j - 1..n {
                    lain[k] = beside(k, j - 1, &to);
                    lanes[k] = lanes_of(k, &lain[k]);
                }
                (cost, to) = cheapest(&lanes, &lain, strict)?;
            }
        }
        // What a stretch between two others that run beside each other has left behind the bends at its ends.
        let spare = |j: usize| dist(p[j], p[j + 1]) - radii.get(j).zip(radii.get(j + 1)).map_or(0.0, |(a, b)| a + b);
        let nearer = |j: usize, before: V3, after: V3| dot(sub(before, after), along(j)) - spare(j).max(0.0) > 0.1;
        let tight: Vec<usize> = (1..n - 1).filter(|j| dot(along(j - 1), along(j + 1)).abs() > 0.9 && !one_way(*j) && nearer(*j, to[j - 1], to[j + 1])).collect();
        // Where they came too near to each other for these: each only half as far, unless that is worse than a tight bend.
        if !tight.is_empty() {
            for j in tight {
                let (d, most) = (along(j), spare(j).max(0.0) / 2.0 + 0.1);
                lanes[j - 1].retain(|l| dot(l.0, d) <= most);
                lanes[j + 1].retain(|l| -dot(l.0, d) <= most);
            }
            let wider = if lanes.iter().any(Vec::is_empty) { None } else { cheapest(&lanes, &lain, strict) };
            if let Some((_, wider)) = wider.filter(|w| w.0 < cost + super::manual::TIGHT_COST) {
                to = wider;
            }
        }
        Some(to).filter(|to| to.iter().any(|t| *t != [0.0; 3]))
    };
    // Its ends stay: from them, and from lane to lane on one way, it comes over on a slanting piece.
    let bend = radii.iter().copied().fold(0.0, f32::max);
    let radius = |j: usize| radii.get(j).copied().unwrap_or(0.0);
    let lay = |to: Vec<V3>| -> (Vec<V3>, Vec<f32>) {
        let mut laid: Vec<(V3, f32)> = vec![(p[0], radius(0))];
        if to[0] != [0.0; 3] {
            laid.push((add(add(p[0], to[0]), scale(along(0), onto(0, length(to[0])))), bend));
        }
        for j in 1..n {
            if one_way(j) && dist(to[j - 1], to[j]) > 1e-3 {
                laid.extend([(add(p[j], to[j - 1]), bend), (across(j, to[j - 1], to[j]), bend)]);
            } else {
                laid.push((corner(j, to[j - 1], to[j]).0, radius(j)));
            }
        }
        if to[n - 1] != [0.0; 3] {
            laid.push((sub(add(p[n], to[n - 1]), scale(along(n - 1), onto(n - 1, length(to[n - 1])))), bend));
        }
        laid.push((p[n], radius(n)));
        laid.into_iter().unzip()
    };
    // Where a corner of it would lie in something, it takes the cheapest lanes that meet clear of everything.
    let way = lay(choose(false)?);
    if clear(&way.0, [true; 2]) { Some(way) } else { choose(true).map(lay) }
}

/// Across each line of the grid the directions of the bundles (`chains`) on it, turned
/// with them round their corners.
fn turned(chains: &[(Vec<Key>, Vec<usize>)]) -> BTreeMap<Line, (V3, V3)> {
    let line_of = |e: &Edge| -> Line {
        let axis = (0..3).find(|&k| e.0[k] != e.1[k]).unwrap_or(0);
        let mut at = e.0;
        at[axis] = 0;
        (axis, at)
    };
    let mut across: BTreeMap<Line, (V3, V3)> = BTreeMap::new();
    for (chain, _) in chains {
        let dir = |j: usize| -> V3 { [0, 1, 2].map(|k| (chain[j + 1][k] - chain[j][k]) as f32) };
        let first = dir(0);
        let axis = (0..3).find(|&k| first[k] != 0.0).unwrap_or(0);
        let (mut u, mut v) = (unit((axis + 1) % 3), unit((axis + 2) % 3));
        for j in 0..chain.len() - 1 {
            let d = dir(j);
            if j > 0 && d != dir(j - 1) {
                // What pointed along the bundle now points along the new way, what
                // pointed the new way now points back.
                let (before, w) = (dir(j - 1), cross(dir(j - 1), d));
                let turn = |x: V3| add(add(scale(d, dot(x, before)), scale(before, -dot(x, d))), scale(w, dot(x, w)));
                (u, v) = (turn(u), turn(v));
            }
            across.entry(line_of(&(chain[j].min(chain[j + 1]), chain[j].max(chain[j + 1])))).or_insert((u, v));
        }
    }
    across
}

/// Where the stretch `j` of the way `i`, tied into a bundle along `axis`, wants to lie
/// across the middle of the bundle: on its lane on the stretch round the corner before
/// and after it (`moves`; what lies inside a bend stays inside: the bundle turns as
/// one); at the edge (`reach` away) on the side it comes from or leaves to on a way of
/// its own; a little to that side where it turns with others not laid yet (`together`).
fn wanted(ways: &[Way], (i, j): (usize, usize), axis: usize, moves: &HashMap<(usize, usize), V3>, together: &std::collections::HashSet<(usize, usize)>, gap: f32, reach: f32) -> V3 {
    let pts = ways[i].points;
    let d = norm(sub(pts[j + 1], pts[j]));
    let mut want = [0.0; 3];
    for (stretch, corner, far) in [(j.checked_sub(1), j, j.checked_sub(1)), (Some(j + 1), j + 1, Some(j + 2))] {
        let (Some(stretch), Some(far)) = (stretch, far.and_then(|f| pts.get(f))) else { continue };
        let side = norm(sub(*far, pts[corner]));
        match moves.get(&(i, stretch)) {
            Some(o) => {
                let a = norm(sub(pts[stretch + 1], pts[stretch]));
                let w = cross(a, d);
                want = add(want, add(scale(a, -dot(*o, d)), scale(w, dot(*o, w))));
            }
            None if together.contains(&(i, stretch)) => want = add(want, scale(side, 0.25 * gap)),
            None => want = add(want, scale(side, reach)),
        }
    }
    want[axis] = 0.0;
    want
}

/// The lane (of `places` across the bundle) of each way tied into a bundle, of where
/// they want to lie (`wants`) and what they run along of it (`spans`): each takes the
/// free lane nearest to where it wants to lie, then two that run along each other
/// change lanes, or one takes a free lane, as long as that brings them nearer to it.
fn tied_lanes(wants: &[V3], spans: &[(f32, f32)], places: &[V3]) -> Vec<usize> {
    let off = |m: usize, k: usize| dist(places[k], wants[m]).powi(2);
    let mut free: Vec<f32> = vec![f32::NEG_INFINITY; places.len()];
    let mut lane = vec![0; spans.len()];
    for m in by_start(spans) {
        let k = (0..free.len()).filter(|&k| free[k] + FOLLOW <= spans[m].0).min_by(|&a, &b| off(m, a).total_cmp(&off(m, b)).then(a.cmp(&b))).unwrap_or(0);
        (lane[m], free[k]) = (k, spans[m].1);
    }
    let along = |a: usize, b: usize| spans[a].0 < spans[b].1 + FOLLOW && spans[b].0 < spans[a].1 + FOLLOW;
    // The lane `k` is free along the run `m`, but for the run `but`.
    let free_for = |lane: &[usize], m: usize, k: usize, but: usize| (0..lane.len()).all(|o| o == m || o == but || lane[o] != k || !along(m, o));
    for _ in 0..4 {
        let mut better = false;
        for m in 0..spans.len() {
            if let Some(k) = (0..places.len()).filter(|&k| off(m, k) + 1e-3 < off(m, lane[m]) && free_for(&lane, m, k, m)).min_by(|&a, &b| off(m, a).total_cmp(&off(m, b))) {
                (lane[m], better) = (k, true);
            }
            for o in m + 1..spans.len() {
                let (km, ko) = (lane[m], lane[o]);
                if km != ko && along(m, o) && off(m, ko) + off(o, km) + 1e-3 < off(m, km) + off(o, ko) && free_for(&lane, m, ko, o) && free_for(&lane, o, km, m) {
                    (lane[m], lane[o], better) = (ko, km, true);
                }
            }
        }
        if !better {
            break;
        }
    }
    lane
}

/// How far (mm) behind a way that left a bundle of ways tied together the next one
/// follows on its lane ([`lanes_at_once`]): the first has come off the lane by then.
const FOLLOW: f32 = 50.0;

/// The runs of a bundle (from where to where along it each runs) in the order they
/// begin.
fn by_start(spans: &[(f32, f32)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by(|&a, &b| spans[a].0.total_cmp(&spans[b].0).then(a.cmp(&b)));
    order
}

/// The lanes the runs of a bundle of ways tied together need (where the last run on
/// each ends): as many as run through it at once, a run following another on its lane
/// [`FOLLOW`] mm behind it.
fn lanes_at_once(spans: &[(f32, f32)]) -> Vec<f32> {
    let mut lanes: Vec<f32> = Vec::new();
    for m in by_start(spans) {
        match lanes.iter_mut().find(|till| **till + FOLLOW <= spans[m].0) {
            Some(till) => *till = spans[m].1,
            None => lanes.push(spans[m].1),
        }
    }
    lanes
}

/// How far (mm) the lowest way in a channel lies off its floor.
const FLOOR_GAP: f32 = 0.5;

/// The axis away from a channel's floor, which way along it, and where the floor is.
fn floor_of(c: &Channel) -> (usize, f32, f32) {
    let up = (0..3).max_by(|&a, &b| c.floor[a].abs().total_cmp(&c.floor[b].abs())).unwrap_or(2);
    let sign = c.floor[up].signum();
    (up, sign, if sign > 0.0 { c.inside.0[up] } else { c.inside.1[up] })
}

/// How high a way has to lie along a stretch beside a corner lifted over a wall: at `top`
/// (along `up`, away from the floor by `sign`) for `flat` from that corner, then falling by
/// 1 in [`RAMP`]. The stretch begins `from` away from the corner and leads on from it or,
/// not `ahead`, towards it.
#[derive(Clone, Copy)]
struct Slope {
    up: usize,
    sign: f32,
    top: f32,
    from: f32,
    ahead: bool,
    flat: f32,
}

impl Slope {
    /// The height it asks for `t` along the stretch.
    fn at(&self, t: f32) -> f32 {
        let away = if self.ahead { self.from + t } else { self.from - t };
        self.top - (away - self.flat).max(0.0) / RAMP
    }

    /// Where along the stretch it begins to fall.
    fn bend(&self) -> f32 {
        if self.ahead { self.flat - self.from } else { self.from - self.flat }
    }
}

/// The polyline through `corners` (its points, lifted at the walls), between them on its
/// lane or, where the `slopes` of a stretch ask for it, higher.
fn lifted(points: &[V3], radii: &[f32], corners: &[V3], slopes: &[Vec<Slope>]) -> (Vec<V3>, Vec<f32>) {
    let mut out: Vec<(V3, f32)> = Vec::with_capacity(points.len() + 4);
    // `q` raised to what the slopes ask for `t` along their stretch.
    let raise = |mut q: V3, slopes: &[Slope], t: f32| {
        for s in slopes {
            q[s.up] = s.sign * (q[s.up] * s.sign).max(s.at(t));
        }
        q
    };
    for i in 0..points.len() {
        let radius = radii.get(i).copied().unwrap_or(0.0);
        let before = i.checked_sub(1).map(|b| (&slopes[b], dist(points[b], points[i])));
        let corner = before.map_or(corners[i], |(s, len)| raise(corners[i], s, len));
        out.push((raise(corner, &slopes[i], 0.0), radius));
        let Some(&next) = points.get(i + 1).filter(|_| !slopes[i].is_empty()) else { continue };
        let len = dist(points[i], next);
        let lane = |t: f32| add(points[i], scale(sub(next, points[i]), t / len));
        // Where the highest of the lines along the stretch may change.
        let mut at: Vec<f32> = slopes[i].iter().map(Slope::bend).collect();
        let lines: Vec<(f32, f32)> = slopes[i].iter().map(|s| (s.at(s.bend()) + s.bend() * if s.ahead { 1.0 } else { -1.0 } / RAMP, if s.ahead { -1.0 } else { 1.0 } / RAMP)).collect();
        let (up, sign) = (slopes[i][0].up, slopes[i][0].sign);
        let floor = (points[i][up] * sign, (next[up] - points[i][up]) * sign / len);
        for (k, a) in lines.iter().enumerate() {
            let others = lines[k + 1..].iter().copied().chain([floor]).chain(slopes[i].iter().map(|s| (s.top, 0.0)));
            at.extend(others.filter(|b| (a.1 - b.1).abs() > 1e-3).map(|b| (b.0 - a.0) / (a.1 - b.1)));
        }
        at.retain(|t| *t > 0.5 && *t < len - 0.5);
        at.sort_by(f32::total_cmp);
        let end = raise(raise(corners[i + 1], &slopes[i], len), slopes.get(i + 1).map_or(&[], |s| s), 0.0);
        for (k, &t) in at.iter().enumerate() {
            let (q, last) = (raise(lane(t), &slopes[i], t), out[out.len() - 1].0);
            // (None where the line goes on as it did.)
            let then = at[k + 1..].iter().find(|u| **u > t + 0.5).map_or(end, |&u| raise(lane(u), &slopes[i], u));
            let (a, b) = (sub(q, last), sub(then, q));
            if dist(last, q) > 0.5 && dist(norm(a), norm(b)) > 0.02 {
                out.push((q, radius.max(radii.get(i + 1).copied().unwrap_or(0.0))));
            }
        }
    }
    out.into_iter().unzip()
}

/// Within a channel, a millimetre beyond it at most.
fn inside(c: &Channel, x: V3) -> bool {
    (0..3).all(|k| x[k] >= c.inside.0[k] - 1.0 && x[k] <= c.inside.1[k] + 1.0)
}

/// The height of a point over the floor of a channel.
fn height(c: &Channel, x: V3) -> f32 {
    let (up, sign, base) = floor_of(c);
    (x[up] - base) * sign
}

/// The point at the height `h` over the floor of a channel.
fn at_height(c: &Channel, x: V3, h: f32) -> V3 {
    add(x, scale(c.floor, h - height(c, x)))
}

/// The band of heights above a channel's floor a way `half` as thick lies in at its walls:
/// over their rim (where it can) and under its cover, a millimetre clear of both.
fn band(c: &Channel, half: f32) -> (f32, f32) {
    let (up, ..) = floor_of(c);
    let depth = (c.inside.1[up] - c.inside.0[up]).abs();
    let hi = depth - half - 1.0;
    ((c.rim + half + 1.0).min(hi), hi.max(half))
}

/// Where a stretch goes through a side wall of the channel, not through its open ends.
fn through(c: &Channel, p: V3, q: V3) -> bool {
    let (up, ..) = floor_of(c);
    let size = sub(c.inside.1, c.inside.0);
    let across = (0..3).filter(|&k| k != up).min_by(|&a, &b| size[a].total_cmp(&size[b])).unwrap_or(0);
    inside(c, p) != inside(c, q) && {
        let out = if inside(c, p) { q } else { p };
        out[across] < c.inside.0[across] - 1.0 || out[across] > c.inside.1[across] + 1.0
    }
}

/// A corner of a way in a channel before one of its walls: the channel, where the corner
/// lies over the wall, and how high it may.
#[derive(Clone, Copy)]
struct Passage {
    channel: usize,
    top: V3,
    most: f32,
}

/// The corners of a way (its points on their lanes, `half` as thick) before the walls of
/// the channels, and its points: those on the lanes there, none under a floor.
fn passages(points: &[V3], half: f32, channels: &[Channel]) -> (Vec<V3>, Vec<Option<Passage>>) {
    let n = points.len();
    if n < 2 || channels.iter().all(|c| c.rim <= 0.0) {
        return (points.to_vec(), vec![None; n]);
    }
    let band = |c: &Channel| band(c, half);
    let lowest = half + FLOOR_GAP;
    // Beside the middle of a channel: within its sides, or over one of its walls.
    let beside = |c: &Channel, x: V3, by: f32| {
        let (up, ..) = floor_of(c);
        (0..3).all(|k| k == up || (x[k] >= c.inside.0[k] - by && x[k] <= c.inside.1[k] + by))
    };
    // No corner under the floor of a channel (moved there with an end point that lies
    // beside the grid) or in the rim of a wall it runs on.
    let points: Vec<V3> = (0..n)
        .map(|i| {
            let q = points[i];
            if i == 0 || i + 1 == n {
                return q;
            }
            if let Some(c) = channels.iter().filter(|c| c.rim > 0.0).find(|c| inside(c, q)).filter(|c| !c.from_floor) {
                let (lo, hi) = band(c);
                return at_height(c, q, height(c, q).clamp(lo, hi));
            }
            let c = channels.iter().filter(|c| c.rim > 0.0 && c.from_floor).find(|c| {
                let h = height(c, q);
                let least = if beside(c, q, 1.0) { lowest } else { band(c).0 };
                h > -c.rim && h < least && (beside(c, q, 1.0) || (h > c.rim && beside(c, q, c.wall + half)))
            });
            c.map_or(q, |c| at_height(c, q, if beside(c, q, 1.0) { lowest } else { band(c).0 }))
        })
        .collect();
    // The corners inside a channel before one of its walls (not the ends of the way) in
    // its band, each row of the channel as far over the rim as it lies over the floor:
    // side by side there as on their lanes. Elsewhere the way lies on its lane.
    // (Where two channels meet, by the one it has to lie higher for, under the covers of both.)
    let walled: Vec<Option<(&Channel, V3, V3)>> = (0..n)
        .map(|i| {
            if i == 0 || i + 1 == n {
                return None;
            }
            let over = channels.iter().filter(|c| c.rim > 0.0 && c.from_floor).filter(|c| inside(c, points[i]) && (through(c, points[i - 1], points[i]) || through(c, points[i], points[i + 1]))).map(|c| {
                let next = |k: &usize| *k > 0 && *k + 1 < n && inside(c, points[*k]) && !through(c, points[i], points[*k]);
                let lane = [i - 1, i + 1].into_iter().filter(next).map(|k| height(c, points[k])).fold(height(c, points[i]), f32::min);
                let (lo, hi) = band(c);
                let covers = channels.iter().filter(|c| c.rim > 0.0).filter(|d| dot(d.floor, c.floor) > 0.99 && [i - 1, i + 1].iter().any(|&k| inside(d, points[k])));
                let hi = covers.map(|d| height(c, at_height(d, points[i], band(d).1))).fold(hi, f32::min).max(lo);
                (c, at_height(c, points[i], lane), at_height(c, points[i], (lo + (lane - lowest).max(0.0)).min(hi)))
            });
            let rise = |t: &(&Channel, V3, V3)| dot(t.2, t.0.floor);
            over.max_by(|a, b| rise(a).total_cmp(&rise(b)))
        })
        .collect();
    // From one channel through the walls of both into the next all at the height of the
    // higher row of the two: it crosses the ways of the other rows there.
    let mut walled = walled;
    for k in (1..n).chain((1..n).rev()) {
        if let (Some((c, _, a)), Some((d, _, b))) = (walled[k - 1], walled[k]) {
            let same = dot(c.floor, d.floor) > 0.99 && (!inside(c, points[k]) || through(d, points[k - 1], points[k]));
            let (ha, hb) = (dot(a, c.floor), dot(b, c.floor));
            if same && (ha - hb).abs() > 1e-3 {
                let (lower, by, most) = if ha < hb { (k - 1, hb - ha, band(c).1 - height(c, a)) } else { (k, ha - hb, band(d).1 - height(d, b)) };
                if let Some(w) = &mut walled[lower] {
                    w.2 = add(w.2, scale(c.floor, by.min(most.max(0.0))));
                }
            }
        }
    }
    let lanes = (0..n).map(|i| walled[i].map_or(points[i], |w| w.1)).collect();
    let index = |c: &Channel| channels.iter().position(|d| std::ptr::eq(c, d));
    let passages = walled.iter().map(|w| w.as_ref().and_then(|(c, _, top)| Some(Passage { channel: index(c)?, top: *top, most: band(c).1 }))).collect();
    (lanes, passages)
}

/// Lets ways that cross each other at the walls of the channels pass over one another
/// there: the one from the lower row, then the thinner one, below. `ways`: their points,
/// bend radii and passages; `half`: half their thickness.
fn over_one_another(ways: &mut [Laid], half: &[f32], channels: &[Channel]) {
    struct Bridge {
        way: usize,
        corners: std::ops::Range<usize>,
        floor: V3,
        line: Vec<V3>,
        /// The box round its line.
        bounds: (V3, V3),
        height: f32,
    }
    let mut bridges: Vec<Bridge> = Vec::new();
    for (way, (points, radii, passages)) in ways.iter().enumerate() {
        let mut i = 0;
        while i < points.len() {
            let Some(first) = passages[i] else {
                i += 1;
                continue;
            };
            let floor = channels[first.channel].floor;
            let end = (i..points.len()).find(|&k| passages[k].is_none_or(|p| dot(channels[p.channel].floor, floor) < 0.99)).unwrap_or(points.len());
            // On both sides as far as it takes to come down.
            let part = |at: usize, to: usize| {
                let len = dist(points[at], points[to]).max(1e-3);
                let rise = dist(points[at], passages[at].map_or(points[at], |p| p.top));
                let reach = radii.get(at).copied().unwrap_or(0.0) + half[way] + RAMP * rise;
                add(points[at], scale(sub(points[to], points[at]), (reach / len).min(1.0)))
            };
            let mut line = vec![part(i, i - 1)];
            line.extend_from_slice(&points[i..end]);
            line.push(part(end - 1, end));
            let height = (i..end).filter_map(|k| passages[k]).map(|p| dot(p.top, floor)).fold(f32::NEG_INFINITY, f32::max);
            let bounds = line.iter().fold((line[0], line[0]), |(lo, hi): (V3, V3), q| (std::array::from_fn(|k| lo[k].min(q[k])), std::array::from_fn(|k| hi[k].max(q[k]))));
            bridges.push(Bridge { way, corners: i..end, floor, line, bounds, height });
            i = end;
        }
    }
    // (By their undersides: the thicker of two in one row over the thinner one.)
    bridges.sort_by(|a, b| (a.height - half[a.way]).total_cmp(&(b.height - half[b.way])).then(half[a.way].total_cmp(&half[b.way])).then(a.way.cmp(&b.way)));
    // Only those whose boxes meet can cross, seen along the floor's axis: heights do not count.
    let near = |a: &Bridge, b: &Bridge| {
        let up = (0..3).max_by(|&i, &j| b.floor[i].abs().total_cmp(&b.floor[j].abs())).unwrap_or(2);
        (0..3).all(|k| k == up || (a.bounds.0[k] <= b.bounds.1[k] && b.bounds.0[k] <= a.bounds.1[k]))
    };
    for k in 1..bridges.len() {
        let (below, rest) = bridges.split_at_mut(k);
        let own = &mut rest[0];
        let mut under: Vec<(f32, f32)> = below
            .iter()
            .filter(|b| b.way != own.way && dot(b.floor, own.floor) > 0.99 && near(b, own) && crossing(&b.line, &own.line, own.floor))
            .map(|b| (b.height - half[b.way], b.height + half[b.way]))
            .collect();
        under.sort_by(|a, b| a.0.total_cmp(&b.0));
        let r = half[own.way];
        // The lowest height from `from` on that none of them takes.
        let free = |from: f32| {
            under.iter().fold(from, |to, &(low, high)| if to + r + STRAND_GAP > low && to - r - STRAND_GAP < high { high + r + STRAND_GAP } else { to })
        };
        // (Without room under the cover: between them, from the rim up.)
        let corners = || ways[own.way].2[own.corners.clone()].iter().flatten();
        let at = |p: &Passage, h: f32| dot(at_height(&channels[p.channel], p.top, h), own.floor);
        let most = corners().map(|p| at(p, p.most)).fold(f32::INFINITY, f32::min);
        let rim = corners().map(|p| at(p, band(&channels[p.channel], r).0)).fold(f32::NEG_INFINITY, f32::max);
        let to = [free(own.height), free(rim)].into_iter().find(|h| *h <= most + 1e-3).unwrap_or(own.height);
        let by = to - own.height;
        if by.abs() > 1e-3 {
            for p in ways[own.way].2[own.corners.clone()].iter_mut().flatten() {
                let c = &channels[p.channel];
                p.top = at_height(c, p.top, (height(c, p.top) + by).min(p.most).max(band(c, r).0));
            }
            own.height = to;
        }
    }
}

/// Two polylines cross each other, seen along `up`.
fn crossing(a: &[V3], b: &[V3], up: V3) -> bool {
    let k = (0..3).max_by(|&i, &j| up[i].abs().total_cmp(&up[j].abs())).unwrap_or(2);
    let (u, v) = ((k + 1) % 3, (k + 2) % 3);
    let side = |p: V3, q: V3, x: V3| (q[u] - p[u]) * (x[v] - p[v]) - (q[v] - p[v]) * (x[u] - p[u]);
    a.windows(2).any(|s| b.windows(2).any(|t| side(s[0], s[1], t[0]) * side(s[0], s[1], t[1]) < 0.0 && side(t[0], t[1], s[0]) * side(t[0], t[1], s[1]) < 0.0))
}

/// The polyline with its ways into, out of and through a channel lifted over the closed
/// rim of the channel's walls: where it would cross a wall lower than the rim and half
/// its thickness (`half`), it rises to that height inside the channel at the corner
/// before the wall (or just before the wall, coming through the channel from wall to
/// wall) and runs across at it, down again behind the wall.
fn in_ducts(points: Vec<V3>, radii: Vec<f32>, half: f32, channels: &[Channel], passages: &[Option<Passage>]) -> (Vec<V3>, Vec<f32>) {
    let rimmed: Vec<&Channel> = channels.iter().filter(|c| c.rim > 0.0).collect();
    if rimmed.is_empty() || points.len() < 2 {
        return (points, radii);
    }
    let band = |c: &Channel| band(c, half);
    let n = points.len();
    // On both sides of such a corner it stays at that height as far as the bend goes (or
    // over the wall, into the open end of the next channel), then slants down onto its lane.
    let mut slopes: Vec<Vec<Slope>> = vec![Vec::new(); n];
    let mut corners = points.clone();
    for i in 0..n {
        let Some(Passage { channel, top, .. }) = passages.get(i).copied().flatten() else { continue };
        let c = &channels[channel];
        corners[i] = top;
        let (up, sign, _) = floor_of(c);
        if (corners[i][up] - points[i][up]) * sign < 0.5 {
            continue;
        }
        let bend = radii.get(i).copied().unwrap_or(0.0) + half;
        for ahead in [true, false] {
            let (mut at, mut gone, mut flat) = (i, 0.0, bend);
            while let Some(to) = if ahead { Some(at + 1).filter(|k| *k < n) } else { at.checked_sub(1) } {
                let (along, len) = (sub(points[to], points[at]), dist(points[at], points[to]));
                let on = rimmed.iter().any(|d| dot(d.floor, c.floor) > 0.99 && inside(d, points[to]) && !through(d, points[at], points[to]));
                if !on || along[up].abs() > 0.5 * len {
                    break;
                }
                if through(c, points[at], points[to]) {
                    let wall = segment_in_box(points[at], points[to], c.inside).map_or(0.0, |(_, t)| t * len);
                    flat = flat.max(gone + wall + 1.0 + bend);
                }
                // (Told from the first point of the stretch.)
                let slope = Slope { up, sign, top: corners[i][up] * sign, from: if ahead { gone } else { gone + len }, ahead, flat };
                slopes[at.min(to)].push(slope);
                (at, gone) = (to, gone + len);
                if slope.top - (gone - flat) / RAMP <= points[to][up] * sign {
                    break;
                }
            }
        }
    }
    let (points, radii) = lifted(&points, &radii, &corners, &slopes);
    let mut out: Vec<(V3, f32)> = Vec::with_capacity(points.len() + 4);
    for (&q, &r) in points.iter().zip(&radii) {
        let Some(&(p, rp)) = out.last() else {
            out.push((q, r));
            continue;
        };
        let (along, len) = (sub(q, p), dist(p, q));
        let mut q_held: Option<V3> = None;
        if len > 1e-3 {
            let step = scale(along, ((half + 1.0) / len).min(0.5));
            for c in &rimmed {
                let height = |x: V3| height(c, x);
                let (lo, hi) = band(c);
                let in_band = |h: f32| h >= lo - 1e-3 && h <= hi + 1e-3;
                match (inside(c, p), inside(c, q)) {
                    // (Out of or into its open end, as from one duct on into the next: no wall.)
                    (true, false) | (false, true) if c.from_floor && !through(c, p, q) => {}
                    (true, false) | (false, true) => {
                        // Where it crosses the wall: the end of the part inside, at the
                        // height of the corner inside (held in the band). Outside, the
                        // way runs on at that height for the bend radius of its corner
                        // there, so that its arc stays over the rim and under the cover.
                        let leaving = inside(c, p);
                        let t = segment_in_box(p, q, c.inside).map_or(0.5, |(t0, t1)| if leaving { t1 } else { t0 });
                        let cross = add(p, scale(along, t));
                        let radius = if leaving { rp } else { r };
                        // The corner outside: its arc stays off the wall, and the corner
                        // inside keeps two radii from it (the arcs of both fit between).
                        let from_inside = if leaving { dist(cross, p) } else { dist(cross, q) };
                        let beyond_len = (half + 1.0 + radius).max(2.0 * radius - from_inside);
                        let beyond = scale(along, (beyond_len / len).min(0.5));
                        // In its band there: the way may still leave or enter another
                        // channel on this stretch (from one duct into the next at a
                        // junction), whose band it must keep as well.
                        if in_band(height(cross)) {
                            continue;
                        }
                        // Without room for that corner between the wall and the corner
                        // outside, the corner outside itself is held at the height.
                        let room = beyond_len + from_inside < len;
                        if leaving {
                            let h = height(p).clamp(lo, hi);
                            if let Some(last) = out.last_mut() {
                                last.0 = at_height(c, p, h);
                            }
                            if room {
                                out.push((at_height(c, add(cross, beyond), h), rp));
                            } else {
                                q_held = Some(at_height(c, q, h));
                            }
                        } else {
                            let h = height(q).clamp(lo, hi);
                            if room {
                                out.push((at_height(c, sub(cross, beyond), h), r));
                            } else if let Some(last) = out.last_mut() {
                                last.0 = at_height(c, p, h);
                            }
                        }
                        break;
                    }
                    (false, false) => {
                        let Some((t0, t1)) = segment_in_box(p, q, c.inside).filter(|(t0, t1)| t1 - t0 > 1e-3) else { continue };
                        let (cross_in, cross_out) = (add(p, scale(along, t0)), add(p, scale(along, t1)));
                        if !in_band(height(cross_in)) || !in_band(height(cross_out)) {
                            let h = (height(cross_in).min(height(cross_out))).clamp(lo, hi);
                            out.push((at_height(c, sub(cross_in, step), h), rp));
                            out.push((at_height(c, add(cross_out, step), h), rp));
                        }
                        break;
                    }
                    (true, true) => {}
                }
            }
        }
        out.push((q_held.unwrap_or(q), r));
    }
    out.dedup_by(|a, b| dist(a.0, b.0) < 0.01);
    out.into_iter().unzip()
}

/// A way laid by hand, which stays where its control points lead it, over the closed rim of
/// the side walls of the channels it goes through: it rises (within [`RAMP`] times the height)
/// to the corner inside before the wall, runs across at that height and down again behind it.
pub fn over_walls(points: &[V3], radii: &[f32], half: f32, channels: &[Channel]) -> (Vec<V3>, Vec<f32>) {
    let inside = |c: &Channel, x: V3| (0..3).all(|k| x[k] >= c.inside.0[k] - 0.01 && x[k] <= c.inside.1[k] + 0.01);
    let height = |c: &Channel, x: V3| {
        let (up, sign, base) = floor_of(c);
        (x[up] - base) * sign
    };
    let at = |c: &Channel, x: V3, h: f32| add(x, scale(c.floor, h - height(c, x)));
    let over = |c: &Channel| {
        let (up, ..) = floor_of(c);
        (c.rim + half + 1.0).min(c.inside.1[up] - c.inside.0[up] - half - 1.0)
    };
    // Where the stretch goes through a side wall of the channel below its rim (not through
    // its open ends): from and to there, along the stretch.
    let through = |c: &Channel, p: V3, q: V3| -> Option<[Option<f32>; 2]> {
        let (t0, t1) = segment_in_box(p, q, c.inside).filter(|(a, b)| b - a > 1e-3)?;
        let (up, ..) = floor_of(c);
        let size = sub(c.inside.1, c.inside.0);
        let across = (0..3).filter(|&k| k != up).min_by(|&a, &b| size[a].total_cmp(&size[b]))?;
        let low = |t: f32, own: bool| {
            let x = add(p, scale(sub(q, p), t));
            let side = (x[across] - c.inside.0[across]).abs().min((x[across] - c.inside.1[across]).abs());
            (!own && side < 0.05 && height(c, x) < over(c) - 0.01).then_some(t)
        };
        let ways = [low(t0, inside(c, p)), low(t1, inside(c, q))];
        ways.iter().any(Option::is_some).then_some(ways)
    };
    let n = points.len();
    let rimmed: Vec<&Channel> = channels.iter().filter(|c| c.rim > 0.0).collect();
    // The corners inside lifted, with the channel.
    let mut lifted: Vec<Option<&Channel>> = vec![None; n];
    for i in 1..n {
        for c in &rimmed {
            let Some([into, out]) = through(c, points[i - 1], points[i]) else { continue };
            if into.is_some() && inside(c, points[i]) && i + 1 < n {
                lifted[i] = Some(c);
            }
            if out.is_some() && inside(c, points[i - 1]) && i > 1 {
                lifted[i - 1] = Some(c);
            }
        }
    }
    let radius = |i: usize| radii.get(i).copied().unwrap_or(0.0);
    let mut out: Vec<(V3, f32)> = Vec::with_capacity(n + 4);
    for i in 0..n {
        if i > 0 {
            let (p, q) = (points[i - 1], points[i]);
            let len = dist(p, q).max(1e-3);
            let on = |t: f32| add(p, scale(sub(q, p), t.clamp(0.0, 1.0)));
            let ramp = |c: &Channel, x: V3| (RAMP * (over(c) - height(c, x)) / len).min(0.5);
            if let Some(c) = lifted[i - 1].filter(|c| lifted[i].is_none() && through(c, p, q).is_none()) {
                out.push((on(ramp(c, p)), radius(i - 1)));
            }
            let mut walls: Vec<(f32, V3)> = Vec::new();
            for c in &rimmed {
                let Some([into, back]) = through(c, p, q) else { continue };
                let past = (half + 1.0 + c.wall) / len;
                walls.extend(into.map(|t| (t - past, at(c, on(t - past), over(c)))));
                walls.extend(back.map(|t| (t + past, at(c, on(t + past), over(c)))));
            }
            walls.sort_by(|a, b| a.0.total_cmp(&b.0));
            out.extend(walls.into_iter().filter(|w| w.0 > 0.0 && w.0 < 1.0).map(|w| (w.1, radius(i))));
            if let Some(c) = lifted[i].filter(|c| lifted[i - 1].is_none() && through(c, p, q).is_none()) {
                out.push((on(1.0 - ramp(c, q)), radius(i)));
            }
        }
        out.push((lifted[i].map_or(points[i], |c| at(c, points[i], over(c))), radius(i)));
    }
    out.into_iter().unzip()
}

/// How far a way rises before a wall, times the height it rises by ([`over_walls`]).
const RAMP: f32 = 3.0;

/// Least distance between two segments (for the tests).
#[cfg(test)]
pub(super) fn segment_gap_for_test(a: V3, b: V3, c: V3, d: V3) -> f32 {
    let (u, t) = segments_closest(a, sub(b, a), c, sub(d, c));
    dist(add(a, scale(sub(b, a), u)), add(c, scale(sub(d, c), t)))
}

/// A straight stretch of a way along an axis: way, stretch, axis, from, to, a point.
type Run = (usize, usize, usize, f32, f32, V3);

/// The straight stretches along an axis: way, stretch, axis, from, to, the point. The
/// stretches at the ends (from the connection points) too: they run from their lanes
/// to the end points, but where the way leaves its end in a direction of its own
/// (out of a nozzle, a terminal, a gland): there it stays in line with it.
fn runs_of(ways: &[Way]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    for (i, way) in ways.iter().enumerate().filter(|(_, w)| !w.held) {
        let n = way.points.len();
        // (The way out is the stretch at the end, with the one after it where it only
        // leads from the end point onto the grid of the routing.)
        let short = |j: usize| dist(way.points[j], way.points[j + 1]) <= DOGLEG && (0..3).filter(|&k| (way.points[j][k] - way.points[j + 1][k]).abs() > 1e-3).count() > 1;
        // (Tied into bundles, the way out lies on a lane like every stretch along an
        // axis: the ways out of a row of connection points run together from there.)
        let own = |end: usize| way.leave[end] != [0.0; 3] && !way.tied;
        let out = usize::from(own(0)) + usize::from(own(0) && n > 2 && short(0));
        let back = usize::from(own(1)) + usize::from(own(1) && n > 2 && short(n - 2));
        for (j, s) in way.points.windows(2).enumerate() {
            if j < out || j + 1 + back >= n {
                continue;
            }
            let moving: Vec<usize> = (0..3).filter(|&k| (s[0][k] - s[1][k]).abs() > 1e-3).collect();
            if let [axis] = moving[..] {
                runs.push((i, j, axis, s[0][axis].min(s[1][axis]), s[0][axis].max(s[1][axis]), s[0]));
            }
        }
    }
    runs
}

/// Groups of runs that lie inside each other (joined, through the ones in between).
fn groups(ways: &[Way], runs: &[Run]) -> BTreeMap<usize, Vec<usize>> {
    let mut root: Vec<usize> = (0..runs.len()).collect();
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    let thickest = ways.iter().map(|w| w.diameter).fold(0.0, f32::max);
    let mut order: Vec<usize> = (0..runs.len()).collect();
    let side = |r: &Run| r.5[(r.2 + 1) % 3];
    order.sort_by(|&a, &b| runs[a].2.cmp(&runs[b].2).then(side(&runs[a]).total_cmp(&side(&runs[b]))));
    for (n, &a) in order.iter().enumerate() {
        let ra = runs[a];
        for &b in &order[n + 1..] {
            let rb = runs[b];
            if rb.2 != ra.2 || side(&rb) - side(&ra) > thickest + 1.0 {
                break;
            }
            let reach = (ways[ra.0].diameter + ways[rb.0].diameter) / 2.0;
            let apart = (0..3).filter(|&k| k != ra.2).map(|k| (ra.5[k] - rb.5[k]).powi(2)).sum::<f32>().sqrt();
            if ra.0 != rb.0 && apart < reach && ra.4.min(rb.4) - ra.3.max(rb.3) > 1.0 {
                let (x, y) = (find(&mut root, a), find(&mut root, b));
                root[x] = y;
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for r in 0..runs.len() {
        let g = find(&mut root, r);
        groups.entry(g).or_default().push(r);
    }
    groups
}

/// The middle of the middles of the runs `members`.
fn middle(runs: &[Run], members: &[usize]) -> V3 {
    let sum = members.iter().fold([0.0; 3], |m, &r| {
        let (_, _, axis, from, till, mut q) = runs[r];
        q[axis] = (from + till) / 2.0;
        add(m, q)
    });
    scale(sum, 1.0 / members.len() as f32)
}

/// The channels, those a way has a layer in filled from their floor up too.
fn layered(ways: &[Way], runs: &[Run], channels: &[Channel]) -> Vec<Channel> {
    let in_layers = |c: &Channel| (0..runs.len()).any(|r| ways[runs[r].0].layer != 0 && inside(c, middle(runs, &[r])));
    channels.iter().map(|c| Channel { from_floor: c.from_floor || in_layers(c), ..*c }).collect()
}

/// The channel leads along `axis`.
fn along(c: &Channel, axis: usize) -> bool {
    (0..3).all(|k| c.inside.1[axis] - c.inside.0[axis] >= c.inside.1[k] - c.inside.0[k])
}

/// The channel filled from its floor up along the runs `members` they lie in.
fn channel_of(runs: &[Run], members: &[usize], channels: &[Channel]) -> Option<usize> {
    let (axis, at) = (runs[members[0]].2, middle(runs, members));
    channels.iter().position(|c| c.from_floor && inside(c, at) && along(c, axis))
}

/// The runs laid side by side: the `groups` of at least two and, in a channel, all that
/// run beside each other in it, also those apart from each other (they share its lanes) and
/// one alone (it lies on its floor).
fn sharing(runs: &[Run], groups: BTreeMap<usize, Vec<usize>>, channels: &[Channel]) -> Vec<Vec<usize>> {
    let mut in_channels: BTreeMap<(usize, usize), Vec<Vec<usize>>> = BTreeMap::new();
    let mut out: Vec<Vec<usize>> = Vec::new();
    for m in groups.into_values() {
        match channel_of(runs, &m, channels) {
            Some(c) => in_channels.entry((c, runs[m[0]].2)).or_default().push(m),
            None if m.len() >= 2 => out.push(m),
            None => {}
        }
    }
    let extent = |m: &[usize]| m.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), &r| (a.min(runs[r].3), b.max(runs[r].4)));
    for mut list in in_channels.into_values() {
        list.sort_by(|a, b| extent(a).0.total_cmp(&extent(b).0));
        let mut end = f32::NEG_INFINITY;
        for m in list {
            let (from, till) = extent(&m);
            match out.last_mut().filter(|_| from < end) {
                Some(last) => last.extend(m),
                None => out.push(m),
            }
            end = if from < end { end.max(till) } else { till };
        }
    }
    out
}

/// The moves of ways along `axis` (where they are, their diameter) into the lanes of
/// the channel `c` (across it), in the given `order` across it. In a channel too full
/// for its lanes the rows lie closer together than the ways are thick: every way stays
/// inside it, between its floor and its cover (the fill of the duct tells it is over-full).
/// Each of the `layers` begins a row of its own, where there is room for that. The rows
/// lie on its floor or, not [`Channel::from_floor`], as high as the ways were routed.
fn packed(c: &Channel, axis: usize, ways: &[(V3, f32)], order: &[usize], layers: &[i32]) -> Vec<V3> {
    let up = (0..3).find(|&k| k != axis && c.floor[k].abs() > 0.5).unwrap_or((axis + 1) % 3);
    let across = 3 - axis - up;
    let (lo, hi) = c.inside;
    let diameters: Vec<f32> = ways.iter().map(|w| w.1).collect();
    let (width, height) = (hi[across] - lo[across], hi[up] - lo[up]);
    let lanes = match crate::panel::duct_lanes_in_layers(width, height, &diameters, order, layers) {
        (lanes, true) if c.from_floor => lanes,
        _ => crate::panel::duct_lanes_in_order(width, height, &diameters, order).0,
    };
    // Rows stacked up from its floor, under its cover (where a way crosses a wall of the
    // duct it rises over the rim: [`in_ducts`]).
    let (sign, base) = if c.floor[up] > 0.0 { (1.0, lo[up]) } else { (-1.0, hi[up]) };
    let depth = hi[up] - lo[up];
    let thickest = diameters.iter().fold(0.0f32, |m, d| m.max(*d));
    let (lowest, highest) = lanes.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), l| (a.min(l[1]), b.max(l[1])));
    // The rows from the bottom of their lowest way to the top of their highest one.
    let (bottom, top) = lanes.iter().zip(&diameters).fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), (l, d)| (a.min(l[1] - d / 2.0), b.max(l[1] + d / 2.0)));
    // (Rows higher than the channel is deep drawn together into it.)
    let over = top - bottom > depth;
    let room = (depth - thickest).max(0.0);
    let squeeze = if over && highest - lowest > room { room / (highest - lowest) } else { 1.0 };
    // The highest the lowest middle may lie with the top of the rows under the cover.
    let ceiling = if over { (depth - thickest / 2.0 - (highest - lowest) * squeeze).max(thickest / 2.0) } else { (depth - (top - lowest)).max(lowest - bottom) };
    let routed = || ways.iter().map(|w| (w.0[up] - base) * sign).fold(f32::INFINITY, f32::min).max(c.rim + thickest / 2.0);
    let floor_row = if c.from_floor { lowest - bottom + FLOOR_GAP } else { routed() }.min(ceiling);
    ways.iter()
        .zip(lanes)
        .map(|(&(at, diameter), [x, y])| {
            let mut lane = at;
            let side = ((hi[across] - lo[across] - diameter) / 2.0).max(0.0);
            lane[across] = (lo[across] + hi[across]) / 2.0 + x.clamp(-side, side);
            lane[up] = base + sign * (floor_row + (y - lowest) * squeeze);
            let mut to = sub(lane, at);
            to[axis] = 0.0;
            to
        })
        .collect()
}

/// A line of the grid: its axis and the cell across it (the axis left at 0).
type Line = (usize, Key);

fn unit(k: usize) -> V3 {
    [0, 1, 2].map(|i| if i == k { 1.0 } else { 0.0 })
}

fn scale(a: V3, f: f32) -> V3 {
    [a[0] * f, a[1] * f, a[2] * f]
}

/// Longest slanting stretch (mm) that only joins the stretches before and after it
/// ([`lay`]): from an end point onto the grid of the routing (the cells of a room are
/// 50 mm wide), through a cable gland beside the others in it.
const DOGLEG: f32 = 90.0;

/// Length (per mm aside) of the slanting piece on which a way comes onto its lane
/// ([`lay`]): slanting by less than a corner must turn to be bent round
/// ([`crate::parts::vec3::fillet`]).
const LANE_CHANGE: f32 = 5.5;

/// How far a stretch may lean over (aside per length) between a corner moved with an
/// end point and one that is not ([`lay`]).
const TILT: f32 = 0.25;

/// Corners of a way moved with an end point at most ([`lay`]).
const MOVED: usize = 3;

/// How far (mm) beside the line of its first stretch an end point may lie to run
/// straight out along a line of its own ([`lay`]), where the cells of the routing are
/// not known: within them along that stretch.
const IN_LINE: f32 = 12.5;

/// The polyline with its straight stretches moved by `offsets` (one per stretch) onto
/// their lanes, the ends kept. A corner lies where the moved stretches meet, where they
/// do not meet (moved differently across both) midway between them: never a step at
/// the corner. From there a way comes onto its lane on a slanting piece
/// ([`LANE_CHANGE`] times as long as it lies aside, behind the bend of the corner); a
/// stretch too short for that runs straight from corner to corner, the stretches at the
/// ends from the end point to their corner (which lies on the lane of the stretch after
/// it).
///
/// A short slanting stretch ([`DOGLEG`]) has no lane: it joins the stretches before and
/// after it where they end. At an end (from the connection point onto the grid of the
/// routing) it is no stretch of its own: the way leaves its end straight on in
/// the direction `leave` (for the first and the last point; unknown: zero, then that of
/// the stretch after it where that runs on the same way). Its corners from there are
/// moved with it, as the end point lies beside the grid, up to the first stretch that
/// takes that up (it comes back onto its lane or leans over by no more than [`TILT`],
/// the bends of its corners fit on it; [`MOVED`] corners at most); between the corners
/// moved with one end and those moved with the other the longest stretch runs straight. Where the end point lies
/// further aside (the way straight out of it was barred, [`IN_LINE`]), the way comes
/// onto the line of its first stretch as the routing left room for ([`onto_lane`]),
/// straight out of the end point for `straight` first (for the first and the last).
/// A stretch on a lane of a bundle of ways tied together (`tied`, one per stretch;
/// none: no stretch) is not moved with an end point where it is long enough for the
/// way to come onto it on a slanting piece ([`slant_onto`]): the ways out of a row of
/// connection points that run together would all be laid on one line.
#[allow(clippy::too_many_lines)]
fn lay(points: &[V3], radii: &[f32], offsets: &[V3], tied: &[bool], leave: [V3; 2], straight: [f32; 2]) -> (Vec<V3>, Vec<f32>) {
    let n = points.len();
    let radius = |j: usize| radii.get(j).copied().unwrap_or(0.0);
    let dir = |j: usize| norm(sub(points[j + 1], points[j]));
    let axial = |j: usize| (0..3).filter(|&k| (points[j][k] - points[j + 1][k]).abs() > 1e-3).count() == 1;
    if n < 3 {
        return (points.to_vec(), radii.to_vec());
    }
    // The slanting stretch `end` at an end (`next`: the stretch after it, where there is
    // one): the direction the way runs along it (`out`: where known), and whether the
    // stretch after it is part of that way out of the end. Where it runs straight out
    // of the end first (`straight`), also one that only runs aside onto the grid.
    let lead = |end: usize, next: Option<usize>, out: V3, straight: f32| -> Option<(V3, bool)> {
        if axial(end) || dist(points[end], points[end + 1]) > DOGLEG {
            return None;
        }
        let on = |j: usize, d: V3| axial(j) && dot(dir(j), d) > 0.99;
        if dot(out, out) > 0.25 {
            let out = norm(out);
            let ahead = if straight > 0.0 { -1e-3 } else { 0.0 };
            return (dot(dir(end), out) > ahead).then(|| (out, next.is_some_and(|j| on(j, out))));
        }
        let j = next.filter(|&j| axial(j) && dot(dir(end), dir(j)) > 0.5 && dist(points[end], points[end + 1]) <= dist(points[j], points[j + 1]))?;
        Some((dir(j), true))
    };
    let start = lead(0, (n > 2).then_some(1), leave[0], straight[0]);
    let first = usize::from(start.is_some_and(|l| l.1));
    let end = lead(n - 2, (n >= 4 + first).then(|| n - 3), scale(leave[1], -1.0), straight[1]);
    let last = n - 1 - usize::from(end.is_some_and(|l| l.1));
    if start.is_none() && end.is_none() && offsets.iter().all(|o| *o == [0.0; 3]) {
        return (points.to_vec(), radii.to_vec());
    }
    // The lanes of the stretches: a point on each and its direction; the way out of an
    // end that is no stretch of its own along the cells of the routing.
    let mut lanes: Vec<(V3, V3)> = (first..last).map(|j| (add(points[j], offsets.get(j).copied().unwrap_or([0.0; 3])), dir(j))).collect();
    if let Some((d, false)) = start {
        lanes[0] = (points[1], d);
    }
    if let (Some((d, false)), Some(lane)) = (end, lanes.last_mut()) {
        *lane = (points[n - 2], d);
    }
    let m = lanes.len();
    let bend = radii.iter().copied().fold(0.0, f32::max);
    // The stretches that only join their neighbours.
    let mut loose: Vec<bool> = (first..last).map(|j| !axial(j) && dist(points[j], points[j + 1]) <= DOGLEG).collect();
    if matches!(start, Some((_, false))) {
        loose[0] = false;
    }
    if matches!(end, Some((_, false))) {
        loose[m - 1] = false;
    }
    let moved = |j: usize| offsets.get(j).copied().unwrap_or([0.0; 3]);
    // The nodes: the end points and the corners between the lanes.
    let mut nodes: Vec<(V3, f32)> = vec![(points[0], 0.0)];
    for (k, pair) in lanes.windows(2).enumerate() {
        let ((a, d1), (b, d2)) = (pair[0], pair[1]);
        if loose[k] || loose[k + 1] {
            let j = first + k + 1;
            nodes.push((add(points[j], add(moved(j - 1), moved(j))), radius(j)));
            continue;
        }
        let (w, along) = (sub(a, b), dot(d1, d2));
        let free = 1.0 - along * along;
        // (Lanes running on nearly the same way meet where the second one begins.)
        let (p, q) = if free > 0.03 {
            let (d, e) = (dot(d1, w), dot(d2, w));
            let (t, s) = ((along * e - d) / free, (e - along * d) / free);
            (add(a, scale(d1, t)), add(b, scale(d2, s)))
        } else {
            (add(a, scale(d1, dot(sub(b, a), d1))), b)
        };
        // The stretch at an end takes all of it: the corner lies on the other lane.
        let share = match (k == 0, k + 2 == m) {
            (true, false) => 1.0,
            (false, true) => 0.0,
            _ => 0.5,
        };
        nodes.push((add(scale(p, 1.0 - share), scale(q, share)), radius(first + k + 1)));
    }
    nodes.push((points[n - 1], 0.0));
    // How far the end points lie beside the lines out of them.
    let beside = |at: V3, (a, d): (V3, V3)| {
        let off = sub(at, a);
        sub(off, scale(d, dot(off, d)))
    };
    // (In the cells along that line: no further beside it than half a cell.)
    let in_line = |v: V3, out: V3| {
        let half = if dot(out, out) > 0.25 { dot(out, out).sqrt() / 2.0 } else { IN_LINE };
        dot(v, v) > 0.0025 && v.iter().all(|c| c.abs() <= half + 0.01)
    };
    // How far the bend of each node reaches along its stretches: its radius at a right
    // angle, nothing where the way runs straight on.
    let reach: Vec<f32> = (0..=m)
        .map(|k| {
            if k == 0 || k == m {
                return 0.0;
            }
            let turn = dot(lanes[k - 1].1, lanes[k].1).clamp(-1.0, 1.0).acos();
            nodes[k].1 * (turn.min(FRAC_PI_2) / 2.0).tan()
        })
        .collect();
    // Onto a lane of a bundle of ways tied together a way comes from its end point on a
    // slanting piece, where the stretch is long enough for it ([`slant_onto`]): the
    // lane is not moved with the end point then. (Both ends on one stretch: half each.)
    let on_bundle = |k: usize| tied.get(first + k).copied().unwrap_or(false);
    let other = |k: usize| if m == 1 { scale(add(nodes[0].0, nodes[1].0), 0.5) } else { nodes[k].0 };
    let slant_in = (start.is_some() && on_bundle(0)).then_some(lanes[0]).and_then(|lane| slant_onto(points[0], lane, other(1), bend, reach[1], straight[0]));
    let slant_out = (end.is_some() && on_bundle(m - 1)).then_some(lanes[m - 1]).and_then(|lane| slant_onto(points[n - 1], lane, other(m - 1), bend, reach[m - 1], straight[1]));
    let from_start = start.map(|_| beside(points[0], lanes[0])).filter(|v| in_line(*v, leave[0]) && slant_in.is_none());
    let from_end = end.map(|_| beside(points[n - 1], lanes[m - 1])).filter(|v| in_line(*v, leave[1]) && slant_out.is_none());
    // The stretch `k` comes onto its lane between its nodes at `from` and `to`.
    let onto = |lanes: &[(V3, V3)], k: usize, from: V3, to: V3| {
        let (a, d) = lanes[k];
        let (t0, t1) = (dot(sub(from, a), d), dot(sub(to, a), d));
        let aside = |q: V3, t: f32| dist(q, add(a, scale(d, t)));
        (t0 + reach[k] + LANE_CHANGE * aside(from, t0), t1 - reach[k + 1] - LANE_CHANGE * aside(to, t1))
    };
    // The corners moved with the start (up to `with_start`) and with the end (from
    // `with_end`).
    // The stretch `k` takes it up that one of its nodes is moved (`from` or `to`: where
    // they are then): the bends of its corners still fit on it, and it comes onto its
    // lane between them or leans over by no more than [`TILT`].
    let takes = |k: usize, from: V3, to: V3| {
        let length = dist(from, to);
        let (a, d) = lanes[k];
        let aside = |q: V3| dist(q, add(a, scale(d, dot(sub(q, a), d))));
        let (on, off) = onto(&lanes, k, from, to);
        !loose[k] && length >= reach[k] + reach[k + 1] + 1.0 && (on <= off || (aside(from) - aside(to)).abs() <= TILT * length)
    };
    // The corners moved with the start (up to `with_start`) and with the end (from
    // `with_end`): [`MOVED`] at most.
    let (mut with_start, mut with_end) = (0, m);
    if let Some(v) = from_start.filter(|_| m > 1) {
        with_start = 1;
        while with_start < (m - 1).min(MOVED) && !takes(with_start, add(nodes[with_start].0, v), nodes[with_start + 1].0) {
            with_start += 1;
        }
    }
    if let Some(v) = from_end.filter(|_| m > 1) {
        with_end = m - 1;
        while with_end > 1.max(m.saturating_sub(MOVED)) && !takes(with_end - 1, nodes[with_end - 1].0, add(nodes[with_end].0, v)) {
            with_end -= 1;
        }
    }
    if with_start >= with_end {
        // The longest stretch between them (not the way out of an end, where there is
        // another) runs from the corners of one to the other's.
        let length = |k: usize| dist(nodes[k].0, nodes[k + 1].0);
        let between = with_end.saturating_sub(1)..=with_start.min(m - 1);
        let inner = |k: &usize| *k > 0 && *k + 1 < m;
        let longest = |it: &mut dyn Iterator<Item = usize>| it.max_by(|&a, &b| length(a).total_cmp(&length(b)));
        let split = longest(&mut between.clone().filter(inner)).or_else(|| longest(&mut between.clone())).unwrap_or(with_start);
        (with_start, with_end) = (split, split + 1);
    }
    for (k, node) in nodes.iter_mut().enumerate().take(m).skip(1) {
        if let Some(v) = from_start.filter(|_| k <= with_start) {
            node.0 = add(node.0, v);
        } else if let Some(v) = from_end.filter(|_| k >= with_end) {
            node.0 = add(node.0, v);
        }
    }
    for (k, lane) in lanes.iter_mut().enumerate() {
        if let Some(v) = from_start.filter(|_| k < with_start) {
            lane.0 = add(lane.0, v);
        } else if let Some(v) = from_end.filter(|_| k >= with_end) {
            lane.0 = add(lane.0, v);
        }
    }
    let mut out: Vec<(V3, f32)> = Vec::with_capacity(3 * nodes.len());
    for (k, &(a, d)) in lanes.iter().enumerate() {
        let ((from, r0), (to, r1)) = (nodes[k], nodes[k + 1]);
        out.push((from, r0));
        // From an end point beside its line onto it.
        if k == 0 && start.is_some() && from_start.is_none() {
            out.extend(slant_in.unwrap_or_else(|| onto_lane(from, (a, d), to, bend, r1, straight[0])).map(|q| (q, bend)));
        }
        if k + 1 == m && end.is_some() && from_end.is_none() {
            let [p, q] = slant_out.unwrap_or_else(|| onto_lane(to, (a, d), from, bend, r0, straight[1]));
            out.extend([(q, bend), (p, bend)]);
        }
        // Onto its lane behind the bends of its corners (their radius: a right angle);
        // the stretches at the ends run straight from the end point to their corner.
        let (on, off) = onto(&lanes, k, from, to);
        let aside = |q: V3| dist(q, add(a, scale(d, dot(sub(q, a), d))));
        if on <= off && k > 0 && k + 1 < m && !loose[k] {
            let r = r0.max(r1);
            if aside(from) > 0.05 {
                out.push((add(a, scale(d, on)), r));
            }
            if aside(to) > 0.05 {
                out.push((add(a, scale(d, off)), r));
            }
        }
    }
    out.push(nodes[nodes.len() - 1]);
    out.dedup_by(|a, b| dot(sub(a.0, b.0), sub(a.0, b.0)) < 0.0025);
    out.into_iter().unzip()
}

/// How far the bend of a corner of a slanting piece ([`slant_onto`]) reaches along
/// it, in bend radii: it turns by a ninth of a right angle.
const SLANT_BEND: f32 = 0.1;

/// The corners of the slanting piece on which a way with the bend radius `bend` comes
/// from its end point `at` onto its lane `lane` (a point and its direction) in a bundle
/// of ways tied together, which it runs along to `to` (a corner whose bend reaches
/// `corner` along it): straight out of `at`, in line with it, for `straight` and the
/// bend behind that, then over to the lane, [`LANE_CHANGE`] times as far as it lies
/// aside. `None` where the lane passes through `at` or the stretch is too short.
fn slant_onto(at: V3, lane: (V3, V3), to: V3, bend: f32, corner: f32, straight: f32) -> Option<[V3; 2]> {
    let d = scale(lane.1, dot(sub(to, at), lane.1).signum());
    let off = sub(lane.0, at);
    let across = sub(off, scale(d, dot(off, d)));
    let (aside, length) = (dot(across, across).sqrt(), dot(sub(to, at), d));
    let (out, slant) = (straight + SLANT_BEND * bend + 1.0, LANE_CHANGE * aside);
    (aside >= 0.05 && out + slant + SLANT_BEND * bend + corner + 1.0 <= length).then(|| [add(at, scale(d, out)), add(add(at, scale(d, out + slant)), across)])
}

/// The corners of the S-bend on which a way with the bend radius `bend` comes from its
/// end point `at` onto the line `lane` (a point and its direction) it runs along to
/// `to`, a corner with a bend of `corner` (0: none): out of the end along the line,
/// across onto it and on. Where leaning over to the line by [`super::grid::LEAN`] takes
/// no longer than that, the point it comes onto the line at (twice). Twice `at` (no
/// corners) where the line passes through it, the way reaches `to` before, or there is
/// no room for the S-bend before the bend at `to`: the way then runs straight to `to`.
/// Where it runs `straight` out of `at` first (a ferrule or terminal there), it does
/// not lean over and its S-bend begins behind that.
fn onto_lane(at: V3, lane: (V3, V3), to: V3, bend: f32, corner: f32, straight: f32) -> [V3; 2] {
    let d = scale(lane.1, dot(sub(to, at), lane.1).signum());
    let off = sub(lane.0, at);
    let across = sub(off, scale(d, dot(off, d)));
    let (aside, length) = (dot(across, across).sqrt(), dot(sub(to, at), d));
    let (run, lean) = (super::grid::onto_line(aside, bend), aside / super::grid::LEAN);
    if aside < 0.5 || bend <= 0.0 {
        return [at; 2];
    }
    // Leaning over to it where that takes no longer than the S-bend and its bend.
    if lean <= run + bend && straight <= 0.0 {
        return if lean < length - 1.0 { [add(add(at, scale(d, lean)), across); 2] } else { [at; 2] };
    }
    // (The arcs of the S-bend share the stretch across.)
    let out = if straight > 0.0 { (run / 2.0).max(straight + bend.min(aside / 2.0)) } else { run / 2.0 };
    if out + run / 2.0 + corner > length + 1.0 {
        return [at; 2];
    }
    let turn = add(at, scale(d, out));
    [turn, add(turn, across)]
}

fn same(a: V3, b: V3) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-3)
}

/// A wire, cable or tube drawn apart from the others by [`separate`]: its points (bent
/// round its corners), its outer diameter, the surface it runs along (as [`Way`]) and
/// how long the stretches at its ends are (with their bends): where its end point lies
/// as close to another one's end as their thicknesses (wires on one terminal, terminals
/// closer than the wires are thick) they converge, and the stretch stays as it is.
pub struct Strand<'a> {
    pub points: &'a [V3],
    pub diameter: f32,
    pub rest: V3,
    pub below: f32,
    pub tails: [f32; 2],
    /// Stays as it is: the others keep off it.
    pub held: bool,
}

/// Overlap (mm) of two strands [`separate`] leaves (lanes touch).
pub const STRAND_GAP: f32 = 0.05;

/// Rounds of [`separate`] at most.
pub const ROUNDS: usize = 250;

/// How far (mm) the drawn bends of the ways lie inside their arcs at most ([`lay_out`]).
const ARC_SAG: f32 = 0.25;

/// Half the turn (radians) of a way that runs back on itself: a little less than a right
/// angle, whose tangent is no number to go on with.
const TURNED_BACK: f32 = 1.5;

/// Overlap (mm) [`separate`] leaves more with every round.
const SLACK_GROWTH: f32 = 0.002;

/// The cosine of the turn from which a strand pushed aside has a spike there (60°).
const SPIKE: f32 = 0.5;

/// Overlap (mm) of two strands up to which one is drawn out straight beside the other.
const MOST_OVERLAP: f32 = 1.0;

/// Rounds at most in which [`separate`] draws the spikes out.
const SMOOTH_ROUNDS: usize = 100;

/// Parts the segments of a round of [`separate`] are searched in (on the threads there are).
const PUSH_PARTS: usize = 16;

/// The shares of its bend radius [`lay_out`] tries to bend a way with behind its ferrule.
const BENDS: [f32; 3] = [1.0, 0.5, 0.25];

/// How far a strand is pushed from where it was routed at most ([`separate`]): this many
/// times its thickness and [`MOST_MOVE_EXTRA`] mm more.
const MOST_MOVE: f32 = 4.0;
const MOST_MOVE_EXTRA: f32 = 20.0;

/// The ways as the 3D view draws them: laid side by side ([`spread_ways`] on a grid of
/// `cell`), straight out of their ends as far as [`Way::straight`] ([`straight_out`], the
/// corners moved only at the ends they leave in a direction of their own, [`Way::leave`]),
/// bent round their corners ([`Way::steps`] points per quarter turn) and pushed apart
/// ([`separate`]); `progress` as for [`separate_with`].
pub fn lay_out(ways: &[Way], cell: f32, obstacles: &[(V3, V3)], channels: &[Channel], insides: &[(V3, V3)], progress: &dyn Fn(usize, usize) -> bool) -> Option<Vec<Vec<V3>>> {
    let channels = &layered(ways, &runs_of(ways), channels)[..];
    let mut laid = spread_ways(ways, cell, obstacles, channels, insides);
    for (w, (points, radii)) in ways.iter().zip(&mut laid).filter(|(w, _)| !w.held) {
        radii.resize(points.len(), 0.0);
        // (Where the routing planned the straight way out of the end, without turning
        // back and into nothing it did not run into before: no obstacle, and neither the
        // inside of a channel nor its wall, where it would stand up through the ways laid
        // in the channel.)
        let hits = |p: &[V3]| -> Vec<usize> {
            let r = w.diameter / 2.0;
            let grown = |(lo, hi): (V3, V3), g: f32| (lo.map(|v| v - g), hi.map(|v| v + g));
            let boxes = obstacles.iter().map(|b| grown(*b, r)).chain(channels.iter().map(|c| grown(c.inside, c.wall + r)));
            boxes.enumerate().filter(|(_, b)| p.windows(2).take(2).any(|s| segment_in_box(s[0], s[1], *b).is_some())).map(|(o, _)| o).collect()
        };
        // (Not the slant out of a sheath, which may lead back a little already.)
        let back = |p: &[V3]| -> Vec<usize> { p.windows(3).take(2).enumerate().filter(|(_, s)| dot(sub(s[1], s[0]), sub(s[2], s[1])) < -1e-3).map(|(k, _)| k).collect() };
        for k in 0..2 {
            let (before, turned) = (hits(points), back(points));
            // Less wide where there is no room for the whole bend behind what does not bend (but
            // not where it turns back there, into itself).
            let moved = BENDS.iter().filter(|share| w.leave[k] != [0.0; 3] && (**share == 1.0 || turned.is_empty())).find_map(|share| {
                let (mut p, mut r) = (points.clone(), radii.clone());
                r.iter_mut().skip(1).take(1).for_each(|r| *r *= share);
                straight_out(&mut p, &mut r, w.straight[k], true);
                (back(&p).iter().all(|k| turned.contains(k)) && hits(&p).iter().all(|o| before.contains(o))).then_some((p, r))
            });
            (*points, *radii) = moved.unwrap_or_else(|| {
                let (mut p, mut r) = (points.clone(), radii.clone());
                straight_out(&mut p, &mut r, w.straight[k], false);
                (p, r)
            });
            points.reverse();
            radii.reverse();
        }
    }
    let bent: Vec<Vec<V3>> = ways
        .iter()
        .zip(&laid)
        .map(|(w, (points, radii))| {
            // Bends fine enough to lie no further than [`ARC_SAG`] inside their arcs: ways
            // side by side round a corner do not meet where their arcs are drawn.
            let widest = radii.iter().copied().fold(0.0, f32::max);
            let steps = if widest > ARC_SAG { (FRAC_PI_4 / (1.0 - ARC_SAG / widest).acos()).ceil() as usize } else { 0 };
            let mut bent = fillet_each(points, radii, steps.clamp(w.steps.max(4), 24));
            // Bent, it comes no nearer to the surface it runs along than its lowest corner.
            if w.rest != [0.0; 3] {
                let least = points.iter().map(|q| dot(*q, w.rest)).fold(f32::INFINITY, f32::min);
                for q in &mut bent {
                    let h = dot(*q, w.rest);
                    if h < least {
                        *q = add(*q, scale(w.rest, least - h));
                    }
                }
            }
            bent
        })
        .collect();
    let tails = |points: &[V3], radii: &[f32]| -> [f32; 2] {
        let n = points.len();
        let r = |i: usize| radii.get(i).copied().unwrap_or(0.0);
        if n < 2 {
            return [0.0; 2];
        }
        [dist(points[0], points[1]) + r(1), dist(points[n - 2], points[n - 1]) + r(n - 2)]
    };
    let strands: Vec<Strand> = ways.iter().zip(&laid).zip(&bent).map(|((w, (points, radii)), bent)| Strand { points: bent, diameter: w.diameter, rest: w.rest, below: w.below, tails: tails(points, radii), held: w.held }).collect();
    separate_with(&strands, obstacles, channels, insides, progress)
}

/// A way (its corners and their bend radii, one per point) that runs straight out of its
/// first point for `straight` mm (a ferrule or terminal there, which does not bend)
/// before the bend at its first corner begins: where `moves`, the corner moves on along
/// the first stretch where that is shorter than this and the bend (the point after it
/// as far, where the stretch to it runs across: the way goes on as before beside where
/// it went), otherwise the bend there is tightened where it would begin before.
pub fn straight_out(points: &mut [V3], radii: &mut [f32], straight: f32, moves: bool) {
    if points.len() < 3 || straight <= 0.0 {
        return;
    }
    let (d, first) = (norm(sub(points[1], points[0])), dist(points[0], points[1]));
    if first < 1e-3 {
        return;
    }
    // (Far enough for the bend with its radius behind it.)
    let half = dot(d, norm(sub(points[2], points[1]))).clamp(-1.0, 1.0).acos() / 2.0;
    let bend = if half > 1e-3 { radii.get(1).copied().unwrap_or(0.0) * half.min(FRAC_PI_4).tan() } else { 0.0 };
    let short = straight + bend.max(0.5) - first;
    if short > 0.0 && moves {
        let across = dot(norm(sub(points[2], points[1])), d).abs() < 0.1;
        let moved = scale(d, short);
        points[1] = add(points[1], moved);
        if across && points.len() > 3 {
            points[2] = add(points[2], moved);
        }
    }
    let (first, on) = (dist(points[0], points[1]), norm(sub(points[2], points[1])));
    let half = dot(d, on).clamp(-1.0, 1.0).acos() / 2.0;
    if let Some(r) = radii.get_mut(1).filter(|_| half > 1e-3) {
        *r = r.min((first - straight).max(0.0) / half.min(TURNED_BACK).tan());
    }
}

/// Where a drawn way bends tighter than with `radius`: the places (the middle of each,
/// one per bend) and the radius it bends with there. Along no stretch of it does it
/// turn by more than its length over the radius; ripples smaller than a fiftieth of
/// the radius (half a millimetre at most) are not counted, nor is what a bend drawn
/// that roughly may turn in one point.
pub fn tight_bends(points: &[V3], radius: f32) -> Vec<(V3, f32)> {
    if radius <= 0.0 {
        return Vec::new();
    }
    let rough = (radius / 50.0).clamp(0.05, 0.5);
    let pts = straighten(points, rough);
    if pts.len() < 3 {
        return Vec::new();
    }
    let turn: Vec<f32> = (1..pts.len() - 1).map(|i| dot(norm(sub(pts[i], pts[i - 1])), norm(sub(pts[i + 1], pts[i]))).clamp(-1.0, 1.0).acos()).collect();
    let allow = 2.2 * (1.0 - rough / radius).acos() + 0.1;
    let mut out: Vec<(V3, f32)> = Vec::new();
    let mut i = 0;
    while i < turn.len() {
        let (mut turned, mut along, mut worst) = (0.0, 0.0, None::<(usize, f32)>);
        for j in i..turn.len() {
            if j > i {
                along += dist(pts[j], pts[j + 1]);
            }
            if along > 3.0 * radius {
                break;
            }
            turned += turn[j];
            let over = turned - allow;
            if over > along / (0.9 * radius) + 1e-3 {
                let r = along / over;
                if worst.is_none_or(|w| r < w.1) {
                    worst = Some((j, r));
                }
            }
        }
        match worst {
            Some((j, r)) => {
                out.push((scale(add(pts[i + 1], pts[j + 1]), 0.5), r));
                i = j + 1;
            }
            None => i += 1,
        }
    }
    out
}

/// The strands pushed apart where they still run inside or through each other: sampled
/// along their length, each piece moved off the others by its share of their overlap
/// (one over the other where they cross) and the move spread along the strand, round
/// after round until none overlap (or [`ROUNDS`]). Their ends (twice their thickness
/// from the connection points, the stretches at the ends where they converge with
/// others: [`Strand::tails`]) and what lies inside one of the `obstacles` stay; none
/// moves further than [`MOST_MOVE`] times its thickness from where it was, no sample enters an obstacle it kept out of, comes further out of a channel's inside or
/// one of the `insides` (the cabinets) it was in, or nearer to the surface it runs along
/// than `below`. Straight where they did not move.
pub fn separate(strands: &[Strand], obstacles: &[(V3, V3)], channels: &[Channel], insides: &[(V3, V3)]) -> Vec<Vec<V3>> {
    separate_with(strands, obstacles, channels, insides, &|_, _| true).unwrap_or_default()
}

/// Like [`separate`], telling `progress` how many of at most [`ROUNDS`] rounds are done
/// before each; `None` when it answers false (stopped).
#[allow(clippy::too_many_lines)]
pub fn separate_with(strands: &[Strand], obstacles: &[(V3, V3)], channels: &[Channel], insides: &[(V3, V3)], progress: &dyn Fn(usize, usize) -> bool) -> Option<Vec<Vec<V3>>> {
    let radius: Vec<f32> = strands.iter().map(|s| s.diameter.max(0.0) / 2.0).collect();
    // How flat two strands may cross to pass one over the other (the square of the sine):
    // rising from the floor of a channel they do at flatter angles.
    let flat = if channels.iter().any(|c| c.from_floor) { 0.05 } else { 0.2 };
    let Samples { mut at, owner, mut fixed, arc, spans } = samples(strands, obstacles);
    let was = at.clone();
    let stays = fixed.clone();
    // The boxes a sample stays in (where it was in one) and those it keeps out of, by the
    // cells of a grid they reach into (the obstacles grown by the thickest strand).
    let walls: Vec<(V3, V3)> = channels.iter().map(|c| c.inside).chain(insides.iter().copied()).collect();
    let thickest = radius.iter().fold(0.0f32, |m, r| m.max(*r));
    let grown: Vec<(V3, V3)> = obstacles.iter().map(|(lo, hi)| (lo.map(|v| v - thickest), hi.map(|v| v + thickest))).collect();
    // Over the closed rim of a channel's walls a sample stays, in the channel and up to
    // its thickness outside it: the axis away from the floor, which way, the floor, the
    // rim.
    let rimmed: Vec<&Channel> = channels.iter().filter(|c| c.rim > 0.0).collect();
    // The side walls of the channels (along their length, from the floor to the top of
    // the inside): a sample keeps out of them, unless it was in one (crossing it).
    let fences: Vec<(V3, V3)> = channels
        .iter()
        .filter(|c| c.wall > 0.0)
        .flat_map(|c| {
            let (up, ..) = floor_of(c);
            let (lo, hi) = c.inside;
            let along = (0..3).filter(|&k| k != up).max_by(|&a, &b| (hi[a] - lo[a]).abs().total_cmp(&(hi[b] - lo[b]).abs())).unwrap_or(0);
            let across = 3 - up - along;
            let side = |a: f32, b: f32| {
                let (mut l, mut h) = (lo, hi);
                (l[across], h[across]) = (a.min(b), a.max(b));
                (l, h)
            };
            [side(lo[across] - c.wall, lo[across]), side(hi[across], hi[across] + c.wall)]
        })
        .collect();
    let rims: Vec<(usize, f32, f32, f32, f32)> = rimmed
        .iter()
        .map(|c| {
            let (up, sign, floor) = floor_of(c);
            (up, sign, floor, c.rim, (c.inside.1[up] - c.inside.0[up]).abs())
        })
        .collect();
    // Reaching beyond the ends of the channel too, so that a strand leaving it at a
    // junction rises only two thicknesses on.
    let rim_boxes: Vec<(V3, V3)> = rimmed.iter().map(|c| (c.inside.0.map(|v| v - 3.0 * thickest - 1.0), c.inside.1.map(|v| v + 3.0 * thickest + 1.0))).collect();
    let fence_grown: Vec<(V3, V3)> = fences.iter().map(|(lo, hi)| (lo.map(|v| v - thickest), hi.map(|v| v + thickest))).collect();
    let (wall_cells, obstacle_cells, rim_cells, fence_cells) = (BoxGrid::new(&walls), BoxGrid::new(&grown), BoxGrid::new(&rim_boxes), BoxGrid::new(&fence_grown));
    let keep = |i: usize, mut p: V3| -> V3 {
        let (o, r, st) = (was[i], radius[owner[i]], &strands[owner[i]]);
        // Never further than a few times its thickness from where it was routed.
        let (moved, most) = (sub(p, o), MOST_MOVE * st.diameter + MOST_MOVE_EXTRA);
        let far = dot(moved, moved).sqrt();
        if far > most {
            p = add(o, scale(moved, most / far));
        }
        if st.rest != [0.0; 3] {
            let (h, least) = (dot(sub(p, o), st.rest), -st.below.max(0.0));
            if h < least {
                p = add(p, scale(st.rest, least - h));
            }
        }
        for b in wall_cells.at(o).iter().map(|&w| walls[w as usize]).filter(|b| within(o, *b)) {
            for k in 0..3 {
                p[k] = p[k].clamp((b.0[k] + r).min(o[k]), (b.1[k] - r).max(o[k]));
            }
        }
        for w in rim_cells.at(o).iter().map(|&w| w as usize).filter(|&w| within(o, rim_boxes[w])) {
            let (up, sign, floor, rim, depth) = rims[w];
            let least = floor + sign * (rim + r);
            if (o[up] - least) * sign >= -0.01 && (p[up] - least) * sign < 0.0 {
                p[up] = least;
            }
            // And under its cover.
            let most = floor + sign * (depth - r - 1.0);
            if (o[up] - most) * sign <= 0.01 && (p[up] - most) * sign > 0.0 {
                p[up] = most;
            }
        }
        let out_of = |p: &mut V3, lo: V3, hi: V3| {
            // Out the nearest side.
            let (k, low) = (0..3).flat_map(|k| [(k, true), (k, false)]).min_by(|a, b| {
                let depth = |(k, low): (usize, bool)| if low { p[k] - lo[k] } else { hi[k] - p[k] };
                depth(*a).total_cmp(&depth(*b))
            }).unwrap_or((0, true));
            p[k] = if low { lo[k] - 0.01 } else { hi[k] + 0.01 };
        };
        for &(lo, hi) in fence_cells.at(p).iter().map(|&b| &fences[b as usize]) {
            let (glo, ghi) = (lo.map(|v| v - r), hi.map(|v| v + r));
            if within(p, (glo, ghi)) && !within(o, (lo, hi)) {
                out_of(&mut p, glo, ghi);
            }
        }
        for &(lo, hi) in obstacle_cells.at(p).iter().map(|&b| &obstacles[b as usize]) {
            let (lo, hi) = (lo.map(|v| v - r), hi.map(|v| v + r));
            if within(p, (lo, hi)) && !within(o, (lo, hi)) {
                out_of(&mut p, lo, hi);
            }
        }
        p
    };
    // Segments (by their first sample) in every cell of a grid they come within their
    // thickness of: the thin ones in small cells, the others in cells as large as the
    // thickest.
    let thin = 4.0f32;
    let coarse = (2.0 * thickest).max(2.0 * thin);
    let level = |r: f32| usize::from(r > thin);
    let size = [2.0 * thin, coarse];
    let reach = |l: usize, a: V3, b: V3, r: f32| -> ([i32; 3], [i32; 3]) {
        let key = |v: f32| (v / size[l]).floor() as i32;
        ([0, 1, 2].map(|k| key(a[k].min(b[k]) - r)), [0, 1, 2].map(|k| key(a[k].max(b[k]) + r)))
    };
    let mut grids: [HashMap<[i32; 3], Vec<u32>>; 2] = [HashMap::new(), HashMap::new()];
    let segment = |i: usize| i + 1 < owner.len() && owner[i] == owner[i + 1];
    let mut placed: Vec<([i32; 3], [i32; 3])> = vec![([0; 3], [-1; 3]); at.len()];
    for i in (0..at.len()).filter(|&i| segment(i)) {
        let r = radius[owner[i]];
        placed[i] = reach(level(r), at[i], at[i + 1], r);
        for c in cells(placed[i]) {
            grids[level(r)].entry(c).or_default().push(i as u32);
        }
    }
    // The grid follows the segments of a sample that moved.
    let follow = |grids: &mut [HashMap<[i32; 3], Vec<u32>>; 2], placed: &mut [([i32; 3], [i32; 3])], at: &[V3], i: usize| {
        for j in [i.wrapping_sub(1), i] {
            if j == usize::MAX || !segment(j) {
                continue;
            }
            let r = radius[owner[j]];
            let l = level(r);
            let now = reach(l, at[j], at[j + 1], r);
            if now != placed[j] {
                for c in cells(placed[j]) {
                    if let Some(list) = grids[l].get_mut(&c) {
                        list.retain(|&x| x as usize != j);
                    }
                }
                for c in cells(now) {
                    grids[l].entry(c).or_default().push(j as u32);
                }
                placed[j] = now;
            }
        }
    };
    // Sums of the pushes and moves of each sample in a round (and which have one).
    let mut pushes: Vec<(V3, f32)> = vec![([0.0; 3], 0.0); at.len()];
    let mut spread: Vec<(V3, f32)> = vec![([0.0; 3], 0.0); at.len()];
    let (mut pushed, mut moved): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
    let add_to = |sums: &mut [(V3, f32)], touched: &mut Vec<usize>, k: usize, v: V3, w: f32| {
        if sums[k].1 == 0.0 {
            touched.push(k);
        }
        sums[k] = (add(sums[k].0, scale(v, w)), sums[k].1 + w);
    };
    // A move is refused where the segment to a neighbouring sample would come to cut
    // an obstacle (grown by the strand's radius) it is clear of: the samples are
    // apart, a corner of a box fits between them.
    let cuts = |at: &[V3], k: usize, to: V3| -> bool {
        let (span, r) = (&spans[owner[k]], radius[owner[k]]);
        [k.wrapping_sub(1), k + 1].into_iter().filter(|&n| n != usize::MAX && span.contains(&n)).any(|n| {
            let q = at[n];
            let boxes = obstacle_cells.at(to).iter().chain(obstacle_cells.at(q)).map(|&b| obstacles[b as usize]);
            let fenced = fence_cells.at(to).iter().chain(fence_cells.at(q)).map(|&b| fences[b as usize]);
            boxes.chain(fenced).any(|(lo, hi)| {
                let (lo, hi) = (lo.map(|v| v - r), hi.map(|v| v + r));
                !segment_meets_box(q, at[k], lo, hi) && segment_meets_box(q, to, lo, hi)
            })
        })
    };
    // How often a sample was kept from moving: six times, and it stays (the others give
    // way).
    let mut stuck = vec![0u8; at.len()];
    let mut active: Vec<usize> = (0..at.len()).filter(|&i| !fixed[i]).collect();
    for round in 0..ROUNDS {
        if !progress(round, ROUNDS) {
            return None;
        }
        // Each segment off the segments of the others it overlaps: by half the overlap
        // (all of it off one that stays), its ends as far as they are near.
        let mut segments: Vec<usize> = active.iter().flat_map(|&i| [i.wrapping_sub(1), i]).filter(|&i| i != usize::MAX && segment(i)).collect();
        segments.dedup();
        let mut searched = vec![false; at.len()];
        for &i in &segments {
            searched[i] = true;
        }
        // The overlap left grows a little with every round, so that they come to rest.
        let slack = STRAND_GAP + SLACK_GROWTH * round as f32;
        // Searched in parts on the threads there are, added up in order.
        let parts: Vec<&[usize]> = segments.chunks(segments.len().div_ceil(PUSH_PARTS).max(64)).collect();
        let found = crate::parallel::par_map(&parts, |part| {
            let mut out: Vec<(usize, V3, f32)> = Vec::new();
            let mut seen: Vec<usize> = Vec::new();
            for &i in *part {
                let (a, b, s) = (at[i], at[i + 1], owner[i]);
                seen.clear();
                for (l, grid) in grids.iter().enumerate() {
                    for c in cells(reach(l, a, b, radius[s])) {
                        for &j in grid.get(&c).map(Vec::as_slice).unwrap_or(&[]) {
                            let j = j as usize;
                            if owner[j] == s || seen.contains(&j) {
                                continue;
                            }
                            seen.push(j);
                            let need = radius[s] + radius[owner[j]];
                            let (own, other) = (sub(b, a), sub(at[j + 1], at[j]));
                            let (u, t) = segments_closest(a, own, at[j], other);
                            let (p, q) = (add(a, scale(own, u)), add(at[j], scale(other, t)));
                            let d = dist(p, q);
                            if d >= need - slack {
                                continue;
                            }
                            // Across each other: one over the other (along both), otherwise
                            // apart.
                            let over = cross(own, other);
                            let crossing = dot(over, over) > flat * dot(own, own) * dot(other, other);
                            let (away, gap) = if crossing {
                                let n = norm(over);
                                let h = dot(sub(p, q), n);
                                // Neither over the other yet: the strand of lower index goes
                                // along the rest direction, or across it towards positive
                                // coordinates (both strands must agree on the way).
                                let up = if h.abs() > 1e-3 {
                                    h > 0.0
                                } else {
                                    let lean = dot(n, strands[s.min(owner[j])].rest);
                                    let along = if lean.abs() > 1e-3 { lean > 0.0 } else { n.into_iter().find(|v| v.abs() > 1e-3).is_some_and(|v| v > 0.0) };
                                    along == (s < owner[j])
                                };
                                (scale(n, if up { 1.0 } else { -1.0 }), h.abs())
                            } else if d > 1e-4 {
                                (scale(sub(p, q), 1.0 / d), d)
                            } else {
                                (aside(other, strands[s].rest, s < owner[j]), 0.0)
                            };
                            let share = if fixed[j] && fixed[j + 1] { 1.0 } else { 0.5 };
                            let push = scale(away, (need - gap).max(0.0) * share);
                            // A segment at rest is pushed back by this one here (it does
                            // not look for overlaps itself any more).
                            if !searched[j] {
                                let back = scale(away, -(need - gap).max(0.0) * if fixed[i] && fixed[i + 1] { 1.0 } else { 0.5 });
                                out.extend([(j, back, 1.0 - t), (j + 1, back, t)]);
                            }
                            out.extend([(i, push, 1.0 - u), (i + 1, push, u)]);
                        }
                    }
                }
            }
            out
        });
        for (k, push, w) in found.into_iter().flatten() {
            add_to(&mut pushes, &mut pushed, k, push, w);
        }
        pushed.sort_unstable();
        pushed.dedup();
        let moves: Vec<(usize, V3)> = pushed.iter().map(|&k| (k, pushes[k])).filter(|(k, (_, w))| !fixed[*k] && *w > 1e-3).map(|(k, (sum, w))| (k, scale(sum, 1.0 / w.max(0.5)))).collect();
        for k in pushed.drain(..) {
            pushes[k] = ([0.0; 3], 0.0);
        }
        if moves.is_empty() {
            break;
        }
        // Each move spread along its strand, fading out over three times its thickness
        // (so that it bends away); where moves meet, their mean.
        for (i, m) in moves {
            let (span, reach) = (spans[owner[i]].clone(), 3.0 * strands[owner[i]].diameter + 10.0);
            let near = |k: &usize| (arc[*k] - arc[i]).abs() < reach;
            for k in (span.start..i).rev().take_while(near).chain((i..span.end).take_while(near)).filter(|&k| !fixed[k]) {
                add_to(&mut spread, &mut moved, k, m, 1.0 - (arc[k] - arc[i]).abs() / reach);
            }
        }
        moved.sort_unstable();
        moved.dedup();
        let mut changed: Vec<usize> = Vec::new();
        for k in moved.drain(..) {
            let (sum, w) = std::mem::replace(&mut spread[k], ([0.0; 3], 0.0));
            let want = scale(sum, 1.0 / w.max(1.0));
            let to = keep(k, add(at[k], want));
            let to = if cuts(&at, k, to) { at[k] } else { to };
            if dist(to, at[k]) < 0.5 * dot(want, want).sqrt() {
                stuck[k] += 1;
                fixed[k] |= stuck[k] >= 6;
            }
            if dist(to, at[k]) > 0.01 {
                at[k] = to;
                changed.push(k);
            }
        }
        // The grid follows the segments that moved; their samples and those next to
        // them are checked again.
        let mut next: Vec<usize> = Vec::new();
        for &i in &changed {
            follow(&mut grids, &mut placed, &at, i);
            next.extend([i.wrapping_sub(1), i, i + 1].into_iter().filter(|&m| m < at.len() && owner[m] == owner[i] && !fixed[m]));
        }
        next.sort_unstable();
        next.dedup();
        active = next;
    }
    // Where one sample stuck and the next was pushed on, the strand has a spike: it is drawn out
    // straight again, over what is left to push apart there.
    // How far the segment `a`-`b` of strand `s` lies in each of the others.
    let overlaps = |grids: &[HashMap<[i32; 3], Vec<u32>>; 2], at: &[V3], s: usize, a: V3, b: V3| -> Vec<(usize, f32)> {
        let near = grids.iter().enumerate().flat_map(|(l, grid)| cells(reach(l, a, b, radius[s])).filter_map(|c| grid.get(&c)).flatten());
        near.map(|&j| j as usize)
            .filter(|&j| owner[j] != s)
            .map(|j| {
                let (own, other) = (sub(b, a), sub(at[j + 1], at[j]));
                let (u, t) = segments_closest(a, own, at[j], other);
                (owner[j], radius[s] + radius[owner[j]] - dist(add(a, scale(own, u)), add(at[j], scale(other, t))))
            })
            .collect()
    };
    for (s, span) in spans.iter().enumerate().filter(|(s, _)| !strands[*s].held) {
        for _ in 0..SMOOTH_ROUNDS {
            let sharp = spikes(&at[span.clone()], &was[span.clone()], 2.0 * strands[s].diameter);
            let mut eased = false;
            for k in sharp.into_iter().map(|k| k + span.start).filter(|&k| !stays[k]) {
                let t = (arc[k] - arc[k - 1]) / (arc[k + 1] - arc[k - 1]).max(1e-6);
                let to = keep(k, add(at[k - 1], scale(sub(at[k + 1], at[k - 1]), t)));
                if dist(to, at[k]) <= 0.01 || cuts(&at, k, to) {
                    continue;
                }
                // (Not into another strand.)
                let over = |q: V3| [overlaps(&grids, &at, s, at[k - 1], q), overlaps(&grids, &at, s, q, at[k + 1])].concat();
                let was_in = over(at[k]);
                let before = |other: usize| was_in.iter().filter(|o| o.0 == other).map(|o| o.1).fold(MOST_OVERLAP, f32::max);
                if over(to).iter().any(|&(other, by)| by > before(other)) {
                    continue;
                }
                at[k] = to;
                eased = true;
                follow(&mut grids, &mut placed, &at, k);
            }
            if !eased {
                break;
            }
        }
    }
    Some(spans.into_iter().map(|span| straighten(&at[span], 0.05)).collect())
}

/// The samples (not the first and the last) of the strand `at` where it turns within `reach` by
/// more than [`SPIKE`], and by more than it did as `was`.
fn spikes(at: &[V3], was: &[V3], reach: f32) -> Vec<usize> {
    let way = |p: &[V3], i: usize| norm(sub(p[i + 1], p[i]));
    let mut out = vec![false; at.len()];
    for i in 0..at.len().saturating_sub(2) {
        let mut along = 0.0;
        for j in i + 1..at.len() - 1 {
            let turn = |p: &[V3]| dot(way(p, i), way(p, j));
            if turn(at) < SPIKE && turn(at) < turn(was) - 0.1 {
                out[i + 1..=j].fill(true);
            }
            along += dist(at[j], at[j + 1]);
            if along > reach {
                break;
            }
        }
    }
    (0..at.len()).filter(|&k| out[k]).collect()
}

/// Boxes by the cells of a grid they reach into, to find those around a point.
struct BoxGrid {
    cells: HashMap<[i32; 3], Vec<u32>>,
}

/// Edge (mm) of the cells of a [`BoxGrid`].
const BOX_CELL: f32 = 100.0;

impl BoxGrid {
    fn new(boxes: &[(V3, V3)]) -> BoxGrid {
        let mut cells: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (i, (lo, hi)) in boxes.iter().enumerate() {
            for c in cells_of(*lo, *hi) {
                cells.entry(c).or_default().push(i as u32);
            }
        }
        BoxGrid { cells }
    }

    /// The boxes reaching into the cell of `p` (all that may contain it).
    fn at(&self, p: V3) -> &[u32] {
        self.cells.get(&p.map(|v| (v / BOX_CELL).floor() as i32)).map_or(&[], Vec::as_slice)
    }
}

/// The cells of a [`BoxGrid`] a box reaches into.
fn cells_of(lo: V3, hi: V3) -> impl Iterator<Item = [i32; 3]> {
    let key = |v: f32| (v / BOX_CELL).floor() as i32;
    cells((lo.map(key), hi.map(key)))
}

/// The points of the strands for [`separate`], every three quarters of their thickness
/// (at least 3 mm): where they are, their strand, whether they stay (near the ends, at
/// an end converging with others, or inside an obstacle), how far along their strand,
/// the samples of each strand.
struct Samples {
    at: Vec<V3>,
    owner: Vec<usize>,
    fixed: Vec<bool>,
    arc: Vec<f32>,
    spans: Vec<std::ops::Range<usize>>,
}

fn samples(strands: &[Strand], obstacles: &[(V3, V3)]) -> Samples {
    let mut out = Samples { at: Vec::new(), owner: Vec::new(), fixed: Vec::new(), arc: Vec::new(), spans: Vec::new() };
    // The ends that lie as close to an end of another strand as their thicknesses.
    let ends: Vec<(usize, V3)> = strands.iter().enumerate().flat_map(|(s, st)| st.points.first().into_iter().chain(st.points.last()).map(move |q| (s, *q))).collect();
    let crowded = |s: usize, q: V3| ends.iter().any(|&(t, e)| t != s && !strands[t].held && dist(q, e) < (strands[s].diameter + strands[t].diameter) / 2.0);
    let grid = BoxGrid::new(obstacles);
    for (s, st) in strands.iter().enumerate() {
        let start = out.at.len();
        let step = (st.diameter * 0.75).max(3.0);
        let ends = 2.0 * st.diameter + 10.0;
        let total: f32 = st.points.windows(2).map(|w| dist(w[0], w[1])).sum();
        let held = [st.points.first(), st.points.last()].map(|q| q.is_some_and(|q| crowded(s, *q)));
        let hold = [0, 1].map(|e| if held[e] { st.tails[e].max(ends) } else { ends });
        let mut run = 0.0;
        for (k, &q) in st.points.iter().enumerate() {
            let a = if k == 0 { q } else { st.points[k - 1] };
            let len = dist(a, q);
            let n = if k == 0 { 1 } else { (len / step).ceil().max(1.0) as usize };
            for i in 1..=n {
                let t = i as f32 / n as f32;
                let p = add(a, scale(sub(q, a), t));
                let along = run + len * t;
                let inside = grid.at(p).iter().any(|&b| within(p, obstacles[b as usize]));
                out.at.push(p);
                out.owner.push(s);
                out.arc.push(along);
                out.fixed.push(st.held || along < hold[0] || total - along < hold[1] || inside);
            }
            run += len;
        }
        out.spans.push(start..out.at.len());
    }
    out
}

/// The cells of a grid from `lo` to `hi`.
fn cells((lo, hi): ([i32; 3], [i32; 3])) -> impl Iterator<Item = [i32; 3]> {
    (lo[0]..=hi[0]).flat_map(move |x| (lo[1]..=hi[1]).flat_map(move |y| (lo[2]..=hi[2]).map(move |z| [x, y, z])))
}

/// Inside the box `b`.
/// The segment `a`-`b` meets the box `lo`-`hi` (its ends included).
fn segment_meets_box(a: V3, b: V3, lo: V3, hi: V3) -> bool {
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for k in 0..3 {
        let d = b[k] - a[k];
        if d.abs() < 1e-9 {
            if a[k] < lo[k] || a[k] > hi[k] {
                return false;
            }
            continue;
        }
        let (ta, tb) = ((lo[k] - a[k]) / d, (hi[k] - a[k]) / d);
        t0 = t0.max(ta.min(tb));
        t1 = t1.min(ta.max(tb));
        if t0 > t1 {
            return false;
        }
    }
    true
}

fn within(p: V3, b: (V3, V3)) -> bool {
    (0..3).all(|k| p[k] >= b.0[k] && p[k] <= b.1[k])
}

/// Across the segment `along` lying on another one: along the surface the strand runs
/// on (or across the axis it runs least along), to one side or the other.
fn aside(along: V3, rest: V3, first: bool) -> V3 {
    let least = (0..3).min_by(|&a, &b| along[a].abs().total_cmp(&along[b].abs())).unwrap_or(0);
    let mut d = cross(along, if rest != [0.0; 3] { rest } else { unit(least) });
    if dot(d, d) < 1e-8 {
        d = cross(along, unit((least + 1) % 3));
    }
    scale(norm(d), if first { 1.0 } else { -1.0 })
}

/// The points without those that lie within `tolerance` of the line through their
/// neighbours kept (Douglas–Peucker).
fn straighten(points: &[V3], tolerance: f32) -> Vec<V3> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    let (first, last) = (0, points.len() - 1);
    keep[first] = true;
    keep[last] = true;
    let mut stack = vec![(first, last)];
    while let Some((a, b)) = stack.pop() {
        let ab = sub(points[b], points[a]);
        let l2 = dot(ab, ab);
        let off = |q: V3| {
            let t = if l2 > 0.0 { (dot(sub(q, points[a]), ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
            dist(q, add(points[a], scale(ab, t)))
        };
        if let Some((m, d)) = (a + 1..b).map(|m| (m, off(points[m]))).max_by(|x, y| x.1.total_cmp(&y.1)) {
            if d > tolerance {
                keep[m] = true;
                stack.extend([(a, m), (m, b)]);
            }
        }
    }
    points.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

#[cfg(test)]
mod tests;
