//! Planar faces of a triangle mesh for B-rep exports: neighbouring triangles of one plane
//! and one colour become one polygon face (an outer loop and its holes), and the faces
//! share the vertices and edges they meet at, so that a CAD program reads solids instead
//! of a face per triangle.

use super::{normal, Tri};
use openecraft_core::parts::vec3::{cross, dot};
use std::collections::{HashMap, VecDeque};

/// Cosine of the largest angle between triangles that are merged into one face.
const COPLANAR_COS: f32 = 1.0 - 1e-5;
/// Largest distance (mm) of a merged triangle's corners from the plane of its face.
const COPLANAR_DISTANCE: f32 = 1e-2;

/// A planar face: its unit normal, colour and boundary loops as indices into
/// [`Faces::points`], the outer loop first, each running counter-clockwise seen from
/// the side the normal points to (holes clockwise).
pub(super) struct Face {
    pub normal: [f32; 3],
    pub color: [u8; 3],
    pub loops: Vec<Vec<usize>>,
}

/// The faces of one connected piece of the mesh.
pub(super) struct Shell {
    pub faces: Vec<Face>,
    /// Every edge of the piece has a neighbour across it: the faces bound a solid.
    pub closed: bool,
}

pub(super) struct Faces {
    pub points: Vec<[f32; 3]>,
    /// The connected pieces: a part model is often several solids in one mesh.
    pub shells: Vec<Shell>,
}

/// The planar faces of `triangles`, `color(i)` being the colour of triangle `i`.
/// Corners closer than 0.001 mm are one vertex; degenerate triangles are left out.
pub(super) fn planar_faces(triangles: &[Tri], color: impl Fn(usize) -> [u8; 3]) -> Faces {
    let mut points = Vec::new();
    let mut index: HashMap<[i64; 3], usize> = HashMap::new();
    let mut tris: Vec<([usize; 3], [f32; 3], [u8; 3])> = Vec::with_capacity(triangles.len());
    for (i, t) in triangles.iter().enumerate() {
        let Some(n) = normal(t) else { continue };
        let v = t.map(|p| {
            *index.entry(p.map(|c| (c * 1000.0).round() as i64)).or_insert_with(|| {
                points.push(p);
                points.len() - 1
            })
        });
        if v[0] != v[1] && v[1] != v[2] && v[0] != v[2] {
            tris.push((v, n, color(i)));
        }
    }
    let mate = neighbours(&points, &tris);

    // Pieces: triangles joined through their neighbours; a piece is closed when every
    // edge of its triangles has a neighbour.
    let mut piece: Vec<usize> = (0..tris.len()).collect();
    fn root(piece: &mut [usize], mut i: usize) -> usize {
        while piece[i] != i {
            piece[i] = piece[piece[i]];
            i = piece[i];
        }
        i
    }
    for (t, m) in mate.iter().enumerate() {
        for u in m.iter().flatten() {
            let (a, b) = (root(&mut piece, t), root(&mut piece, *u));
            piece[a] = b;
        }
    }
    let mut shell_of: HashMap<usize, usize> = HashMap::new();
    let mut shells: Vec<Shell> = Vec::new();
    for (t, m) in mate.iter().enumerate() {
        let r = root(&mut piece, t);
        let shell = *shell_of.entry(r).or_insert_with(|| {
            shells.push(Shell { faces: Vec::new(), closed: true });
            shells.len() - 1
        });
        if m.contains(&None) {
            shells[shell].closed = false;
        }
    }

    // Regions: flood fill over neighbours, staying on the plane and the colour of the
    // first triangle so that gently curved surfaces do not drift.
    let mut region = vec![usize::MAX; tris.len()];
    let mut regions: Vec<Vec<usize>> = Vec::new();
    for seed in 0..tris.len() {
        if region[seed] != usize::MAX {
            continue;
        }
        let (sv, n0, c0) = tris[seed];
        let d0 = dot(n0, points[sv[0]]);
        let r = regions.len();
        let mut members = vec![seed];
        region[seed] = r;
        let mut queue = VecDeque::from([seed]);
        while let Some(t) = queue.pop_front() {
            for u in mate[t].into_iter().flatten() {
                let (uv, un, uc) = tris[u];
                if region[u] == usize::MAX && uc == c0 && dot(un, n0) > COPLANAR_COS && uv.iter().all(|&p| (dot(n0, points[p]) - d0).abs() < COPLANAR_DISTANCE) {
                    region[u] = r;
                    members.push(u);
                    queue.push_back(u);
                }
            }
        }
        regions.push(members);
    }

    for (r, members) in regions.iter().enumerate() {
        let (_, n, c) = tris[members[0]];
        // Boundary: the edges whose neighbour is not in the region.
        let mut next: HashMap<usize, Vec<usize>> = HashMap::new();
        for &t in members {
            let v = tris[t].0;
            for k in 0..3 {
                if !mate[t][k].is_some_and(|u| region[u] == r) {
                    next.entry(v[k]).or_default().push(v[(k + 1) % 3]);
                }
            }
        }
        let mut loops: Vec<(f32, Vec<usize>)> = Vec::new();
        while let Some(&start) = next.iter().find(|(_, to)| !to.is_empty()).map(|(from, _)| from) {
            let mut lp = vec![start];
            let mut at = start;
            let complete = loop {
                let Some(b) = next.get_mut(&at).and_then(Vec::pop) else { break false };
                if b == start {
                    break true;
                }
                lp.push(b);
                at = b;
            };
            if complete && lp.len() >= 3 {
                loops.push((area(&points, &lp, n), lp));
            }
        }
        loops.sort_by(|a, b| b.0.total_cmp(&a.0));
        if !loops.is_empty() {
            let shell = shell_of[&root(&mut piece, members[0])];
            shells[shell].faces.push(Face { normal: n, color: c, loops: loops.into_iter().map(|(_, lp)| lp).collect() });
        }
    }
    shells.retain(|s| !s.faces.is_empty());
    Faces { points, shells }
}

/// The neighbour of every triangle across each of its edges (edge `k` runs from corner
/// `k` to `k + 1`). Where more than two triangles meet at an edge, such as boxes touching
/// along it, a triangle's neighbour is the first one met turning from it around the edge
/// into the solid behind it, the way CAD programs pair the faces of non-manifold edges.
fn neighbours(points: &[[f32; 3]], tris: &[([usize; 3], [f32; 3], [u8; 3])]) -> Vec<[Option<usize>; 3]> {
    let mut users: HashMap<(usize, usize), Vec<(usize, usize)>> = HashMap::new();
    for (t, (v, ..)) in tris.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (v[k], v[(k + 1) % 3]);
            users.entry((a.min(b), a.max(b))).or_default().push((t, k));
        }
    }
    let mut mate = vec![[None; 3]; tris.len()];
    for (&(lo, hi), u) in &users {
        // Only triangles running along the edge in opposite directions can be neighbours.
        let forward = |&(t, k): &(usize, usize)| tris[t].0[k] == lo;
        match &u[..] {
            [] | [_] => {}
            [a, b] => {
                if forward(a) != forward(b) {
                    mate[a.0][a.1] = Some(b.0);
                    mate[b.0][b.1] = Some(a.0);
                }
            }
            _ => {
                let axis = sub(points[hi], points[lo]);
                let first = sub(points[third(tris[u[0].0].0, lo, hi)], points[lo]);
                let x = unit(reject(first, axis));
                let y = unit(cross(axis, x));
                // Angle of each triangle's wing around the axis.
                let angle = |t: usize| {
                    let w = sub(points[third(tris[t].0, lo, hi)], points[lo]);
                    dot(w, y).atan2(dot(w, x)).rem_euclid(std::f32::consts::TAU)
                };
                let mut chosen: HashMap<usize, usize> = HashMap::new();
                for a in u {
                    let (t, n) = (a.0, tris[a.0].1);
                    let w = sub(points[third(tris[t].0, lo, hi)], points[lo]);
                    // The solid lies behind the face: turn the way that leads away from its normal.
                    let turn = if dot(cross(axis, w), n) < 0.0 { 1.0 } else { -1.0 };
                    let from = angle(t);
                    let best = u
                        .iter()
                        .filter(|b| b.0 != t && forward(b) != forward(a))
                        .map(|b| (((angle(b.0) - from) * turn).rem_euclid(std::f32::consts::TAU), b))
                        .map(|(d, b)| (if d < 1e-6 { std::f32::consts::TAU } else { d }, b))
                        .min_by(|p, q| p.0.total_cmp(&q.0));
                    if let Some((_, b)) = best {
                        chosen.insert(t, b.0);
                    }
                }
                // Keep the pairs both triangles chose.
                for a in u {
                    if let Some(&b) = chosen.get(&a.0) {
                        if chosen.get(&b) == Some(&a.0) {
                            mate[a.0][a.1] = Some(b);
                        }
                    }
                }
            }
        }
    }
    mate
}

/// The corner of `v` that is neither `a` nor `b`.
fn third(v: [usize; 3], a: usize, b: usize) -> usize {
    v.into_iter().find(|&c| c != a && c != b).unwrap_or(v[0])
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn unit(a: [f32; 3]) -> [f32; 3] {
    let l = dot(a, a).sqrt().max(f32::MIN_POSITIVE);
    a.map(|c| c / l)
}

/// `a` without its part along `axis`.
fn reject(a: [f32; 3], axis: [f32; 3]) -> [f32; 3] {
    let k = dot(a, axis) / dot(axis, axis).max(f32::MIN_POSITIVE);
    [a[0] - k * axis[0], a[1] - k * axis[1], a[2] - k * axis[2]]
}

/// Area of a loop along `n` (Newell), positive counter-clockwise seen from `n`.
fn area(points: &[[f32; 3]], lp: &[usize], n: [f32; 3]) -> f32 {
    let mut sum = [0.0f32; 3];
    for (i, &a) in lp.iter().enumerate() {
        let b = lp[(i + 1) % lp.len()];
        let c = cross(points[a], points[b]);
        sum = [sum[0] + c[0], sum[1] + c[1], sum[2] + c[2]];
    }
    dot(sum, n) / 2.0
}

#[cfg(test)]
mod tests;
