//! The 2D front view of a part drawn from its 3D model: the edges of the mesh seen from
//! the front (+z towards the viewer, y up, as the 3D panel view fits a model into the
//! mounting data), without the hidden ones and without the edges between the triangles
//! of one face.

use crate::bvh::Bvh;
use crate::graphics::{Mesh3d, Model2d, Prim2d, MAX_TRIANGLES};
use crate::vec3::{add, cross, dist, dot, norm, sub, V3};
use std::collections::HashMap;

/// Most points of a front view; a mesh that needs more is no drawing (a scan, say).
pub const MAX_POINTS: usize = 50_000;
/// Most visible edges that are joined to lines.
const MAX_EDGES: usize = 150_000;
/// Faces that meet at a larger angle have an edge between them: a cylinder of twelve sides has none (cosine of 35°).
const CREASE: f32 = 0.819;
/// Vertices closer than this are one, and a triangle flatter than twice this has no direction, mm.
const WELD: f32 = 0.01;
/// Pixels of the longer side of the buffer that tells what is hidden.
const PIXELS: f32 = 1500.0;
/// How far a face must lie in front of an edge to hide it, mm.
const IN_FRONT: f32 = 0.05;
/// Shorter lines are left out, mm.
const SHORTEST: f32 = 0.1;

type P2 = [f32; 2];

/// Why a mesh gives no front view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoFrontView {
    /// It has no faces, or no width or height.
    Empty,
    /// It has more edges than a drawing can hold.
    TooFine,
}

/// The front view of `mesh`, as large as the mesh is wide and high.
pub fn front_view(mesh: &Mesh3d) -> Result<Model2d, NoFrontView> {
    let (min, max) = mesh.bounds();
    let [width, height, _] = mesh.size();
    if !(width > 0.0 && height > 0.0 && width.max(height) < 1e6) {
        return Err(NoFrontView::Empty);
    }
    if mesh.triangles.len() > MAX_TRIANGLES {
        return Err(NoFrontView::TooFine);
    }
    let surface = Surface::of(mesh, min);
    if surface.slivers.iter().all(|s| *s) {
        return Err(NoFrontView::Empty);
    }
    let pixel = width.max(height) / PIXELS;
    let mut buffer = Buffer::new([width, height], pixel);
    for t in &surface.faces {
        buffer.cover(t.map(|v| surface.points[v as usize]));
    }
    let mut seen = Vec::new();
    for [a, b] in surface.drawn_edges() {
        buffer.visible(a, b, &mut seen);
        if seen.len() > MAX_EDGES {
            return Err(NoFrontView::TooFine);
        }
    }
    // An edge just behind an outline is not told from it by the buffer: one line of both.
    let lines = joined(&without_doubles(seen, 1.5 * pixel));
    let top = max[1] - min[1];
    let mut prims = Vec::new();
    let mut points = 0;
    for (line, closed) in lines {
        let long: f32 = line.windows(2).map(|w| length(w[0], w[1])).sum();
        if long < SHORTEST.max(1.5 * pixel) {
            continue;
        }
        let pts: Vec<P2> = simplified(line, closed, (0.25 * pixel).max(0.005)).into_iter().map(|[x, y]| [x, top - y].map(|v| (v * 1000.0).round() / 1000.0)).collect();
        points += pts.len();
        if points > MAX_POINTS {
            return Err(NoFrontView::TooFine);
        }
        prims.push(match pts[..] {
            [a, b] => Prim2d::Line { a, b },
            _ => Prim2d::Polyline { closed: closed && pts.len() > 2, pts, fill: false },
        });
    }
    if prims.is_empty() {
        return Err(NoFrontView::Empty);
    }
    Ok(Model2d { width, height, prims })
}

/// A mesh with its vertices merged by position.
struct Surface {
    points: Vec<V3>,
    faces: Vec<[u32; 3]>,
    colors: Vec<Option<[u8; 3]>>,
    /// Each edge (lower vertex first) with a face it belongs to, sorted.
    uses: Vec<([u32; 2], u32)>,
    /// The faces without a direction of their own.
    slivers: Vec<bool>,
}

/// What lies on one side of an edge.
enum Side {
    /// A face, by its corner opposite to the edge.
    Face { third: V3, color: Option<[u8; 3]> },
    Open,
    /// Another edge beside this one stands for it.
    Other,
}

fn edge(a: u32, b: u32) -> [u32; 2] {
    [a.min(b), a.max(b)]
}

fn edges_of([a, b, c]: [u32; 3]) -> [[u32; 2]; 3] {
    [edge(a, b), edge(b, c), edge(c, a)]
}

/// The cell of a coordinate; round measures lie inside a cell, not on the border of two.
fn cell(v: f32) -> i64 {
    (v / WELD + 0.37).floor() as i64
}

impl Surface {
    fn of(mesh: &Mesh3d, min: V3) -> Surface {
        let mut index: HashMap<[i64; 3], u32> = HashMap::new();
        let mut points = Vec::new();
        let merged: Vec<Option<u32>> = mesh.vertices.iter().map(|v| {
            let q = sub(*v, min);
            q.iter().all(|c| c.is_finite()).then(|| *index.entry(q.map(cell)).or_insert_with(|| {
                points.push(q);
                points.len() as u32 - 1
            }))
        }).collect();
        let vertex = |i: u32| merged.get(i as usize).copied().flatten();
        let mut faces: Vec<([u32; 3], Option<[u8; 3]>)> = mesh.triangles.iter().enumerate().filter_map(|(i, t)| {
            let mut t = [vertex(t[0])?, vertex(t[1])?, vertex(t[2])?];
            t.sort_unstable();
            (t[0] != t[1] && t[1] != t[2]).then(|| (t, mesh.color(i)))
        }).collect();
        // A sheet may have its triangles twice, one for each side.
        faces.sort_by_key(|f| f.0);
        faces.dedup_by_key(|f| f.0);
        let (faces, colors): (Vec<_>, Vec<_>) = faces.into_iter().unzip();
        let mut uses: Vec<([u32; 2], u32)> = faces.iter().enumerate().flat_map(|(i, t)| edges_of(*t).map(|e| (e, i as u32))).collect();
        uses.sort_unstable();
        let mut surface = Surface { points, faces, colors, uses, slivers: Vec::new() };
        surface.slivers = surface.faces.iter().map(|t| {
            let [a, b, c] = t.map(|v| surface.points[v as usize]);
            let n = cross(sub(b, a), sub(c, a));
            dot(n, n).sqrt() < 2.0 * WELD * dist(a, b).max(dist(b, c)).max(dist(c, a))
        }).collect();
        surface
    }

    fn length(&self, [a, b]: [u32; 2]) -> f32 {
        dist(self.points[a as usize], self.points[b as usize])
    }

    fn faces_at(&self, e: [u32; 2]) -> &[([u32; 2], u32)] {
        let from = self.uses.partition_point(|u| u.0 < e);
        let n = self.uses[from..].iter().take_while(|u| u.0 == e).count();
        &self.uses[from..from + n]
    }

    /// What the edge `e` has on the side of its face `face`: beyond a sliver the face behind it.
    fn side(&self, e: [u32; 2], face: u32) -> Side {
        let (mut via, mut face) = (e, face as usize);
        for hop in 0..8 {
            let t = self.faces[face];
            if !self.slivers[face] {
                let third = t.into_iter().find(|v| !via.contains(v)).unwrap_or(t[0]);
                return Side::Face { third: self.points[third as usize], color: self.colors[face] };
            }
            let long = edges_of(t).into_iter().filter(|x| *x != via).max_by(|a, b| self.length(*a).total_cmp(&self.length(*b))).unwrap_or(via);
            if hop == 0 && self.length(long) < self.length(e) {
                return Side::Other;
            }
            match self.faces_at(long) {
                [a, b] => face = if a.1 as usize == face { b.1 } else { a.1 } as usize,
                _ => return Side::Open,
            }
            via = long;
        }
        Side::Other
    }

    /// The edges a drawing shows, hidden or not: borders, creases, outlines and changes of colour.
    fn drawn_edges(&self) -> impl Iterator<Item = [V3; 2]> + '_ {
        self.uses.chunk_by(|a, b| a.0 == b.0).filter_map(|uses| {
            let e = uses[0].0;
            let ends = e.map(|v| self.points[v as usize]);
            self.is_drawn(e, ends, uses).then_some(ends)
        })
    }

    fn is_drawn(&self, e: [u32; 2], [a, b]: [V3; 2], uses: &[([u32; 2], u32)]) -> bool {
        let [(_, f), (_, g)] = uses else { return uses.len() != 1 || !matches!(self.side(e, uses[0].1), Side::Other) };
        let (f, g) = match (self.side(e, *f), self.side(e, *g)) {
            (Side::Other, _) | (_, Side::Other) => return false,
            (Side::Face { third: p, color: c }, Side::Face { third: q, color: d }) if c == d => (p, q),
            _ => return true,
        };
        // Turned about the edge, so that the winding of the triangles does not matter: opposite in a plane.
        let along = sub(b, a);
        let (n, m) = (norm(cross(along, sub(f, a))), norm(cross(along, sub(g, a))));
        let turned = |z: f32| if z.abs() < 0.01 { 0 } else { z.signum() as i32 };
        let (s, t) = (turned(n[2]), turned(m[2]));
        -dot(n, m) < CREASE || (s, t) != (0, 0) && s * t >= 0
    }
}

/// The nearest face at every pixel of the front view.
struct Buffer {
    pixel: f32,
    columns: usize,
    rows: usize,
    /// Its depth, and its plane as depth at the origin and slopes along x and y.
    depth: Vec<f32>,
    face: Vec<u32>,
    planes: Vec<V3>,
}

impl Buffer {
    /// Pixels over `size` with an empty border of one.
    fn new(size: P2, pixel: f32) -> Buffer {
        let [columns, rows] = size.map(|s| (s / pixel).ceil() as usize + 2);
        Buffer { pixel, columns, rows, depth: vec![f32::NEG_INFINITY; columns * rows], face: vec![0; columns * rows], planes: Vec::new() }
    }

    fn cover(&mut self, t: [V3; 3]) {
        let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        // Seen edge-on.
        if n[2].abs() <= 1e-4 * dot(n, n).sqrt() {
            return;
        }
        let slope = [-n[0] / n[2], -n[1] / n[2]];
        let plane = [t[0][2] - slope[0] * t[0][0] - slope[1] * t[0][1], slope[0], slope[1]];
        let id = self.planes.len() as u32;
        self.planes.push(plane);
        let centre = |i: usize| (i as f32 - 0.5) * self.pixel;
        let first = |v: f32| ((v / self.pixel + 0.5).ceil().max(1.0)) as usize;
        let low = t.iter().map(|q| q[1]).fold(f32::INFINITY, f32::min);
        let high = t.iter().map(|q| q[1]).fold(f32::NEG_INFINITY, f32::max);
        for row in first(low)..self.rows - 1 {
            let y = centre(row);
            if y > high {
                break;
            }
            let (mut left, mut right) = (f32::INFINITY, f32::NEG_INFINITY);
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                if a[1].min(b[1]) <= y && y <= a[1].max(b[1]) && a[1] != b[1] {
                    let x = a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]);
                    (left, right) = (left.min(x), right.max(x));
                }
            }
            if left > right {
                continue;
            }
            for column in first(left)..self.columns - 1 {
                let x = centre(column);
                if x > right {
                    break;
                }
                let (at, z) = (row * self.columns + column, plane[0] + plane[1] * x + plane[2] * y);
                if z > self.depth[at] {
                    (self.depth[at], self.face[at]) = (z, id);
                }
            }
        }
    }

    /// Whether a face lies in front of `q` at every pixel around it, each taken in its own plane.
    fn hides(&self, q: V3) -> bool {
        let at = |v: f32, n: usize| ((v / self.pixel + 1.0).floor().max(1.0) as usize).min(n - 2);
        let (column, row) = (at(q[0], self.columns), at(q[1], self.rows));
        (row - 1..=row + 1).all(|r| {
            (column - 1..=column + 1).all(|c| {
                let i = r * self.columns + c;
                self.depth[i] > f32::NEG_INFINITY && dot(self.planes[self.face[i] as usize], [1.0, q[0], q[1]]) > q[2] + IN_FRONT
            })
        })
    }

    /// Adds the visible stretches of the edge from `a` to `b`.
    fn visible(&self, a: V3, b: V3, out: &mut Vec<[P2; 2]>) {
        let along = sub(b, a);
        let n = (along[0].hypot(along[1]) / self.pixel).ceil().max(1.0) as usize;
        let at = |i: f32| {
            let t = i / n as f32;
            add(a, along.map(|v| v * t))
        };
        let mut from = None;
        for i in 0..=n {
            let shown = i < n && !self.hides(at(i as f32 + 0.5));
            match (shown, from) {
                (true, None) => from = Some(i),
                (false, Some(k)) => {
                    // The pixels around a point show it one early where it comes out, one long where it goes in.
                    let (k, i) = if i - k > 3 { (k + usize::from(k > 0), i - usize::from(i < n)) } else { (k, i) };
                    let end = |i: usize| if i == n { b } else { at(i as f32) };
                    let ([x, y, _], [u, v, _]) = (end(k), end(i));
                    out.push([[x, y], [u, v]]);
                    from = None;
                }
                _ => {}
            }
        }
    }
}

fn minus(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn length(a: P2, b: P2) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn turn(a: P2, b: P2) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}

fn direction([a, b]: [P2; 2]) -> P2 {
    let l = length(a, b).max(1e-6);
    minus(b, a).map(|v| v / l)
}

fn node(q: P2) -> [i64; 2] {
    q.map(cell)
}

/// The stretches without what lies within `near` along a longer one.
fn without_doubles(mut all: Vec<[P2; 2]>, near: f32) -> Vec<[P2; 2]> {
    all.retain(|[a, b]| node(*a) != node(*b));
    all.sort_by(|s, t| length(t[0], t[1]).total_cmp(&length(s[0], s[1])));
    let mut known = std::collections::HashSet::new();
    all.retain(|[a, b]| known.insert([node(*a).min(node(*b)), node(*a).max(node(*b))]));
    let boxes: Vec<(V3, V3)> = all.iter().map(|[a, b]| ([a[0].min(b[0]) - near, a[1].min(b[1]) - near, 0.0], [a[0].max(b[0]) + near, a[1].max(b[1]) + near, 0.0])).collect();
    let tree = Bvh::build(&boxes);
    let (mut around, mut out) = (Vec::new(), Vec::new());
    for (i, &s) in all.iter().enumerate() {
        let (long, along) = (length(s[0], s[1]), direction(s));
        // Where longer ones run along it: from, to and the points there.
        let mut covered: Vec<(f32, P2, f32, P2)> = Vec::new();
        tree.overlapping(&boxes[i], &mut around);
        for &k in around.iter().take_while(|k| **k < i) {
            let l = all[k];
            if turn(direction(l), along).abs() > 0.2 {
                continue;
            }
            let at = |q: P2| (minus(q, s[0])[0] * along[0] + minus(q, s[0])[1] * along[1], q);
            let (mut from, mut to) = (at(l[0]), at(l[1]));
            if from.0 > to.0 {
                (from, to) = (to, from);
            }
            if from.0 < WELD {
                from = (0.0, s[0]);
            }
            if to.0 > long - WELD {
                to = (long, s[1]);
            }
            let off = |t: f32| turn(direction(l), minus([s[0][0] + along[0] * t, s[0][1] + along[1] * t], l[0])).abs();
            if to.0 - from.0 > WELD && off(from.0) <= near && off(to.0) <= near {
                covered.push((from.0, from.1, to.0, to.1));
            }
        }
        covered.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut open = (0.0, s[0]);
        for (from, p, to, q) in covered {
            if from > open.0 {
                out.push([open.1, p]);
            }
            if to > open.0 {
                open = (to, q);
            }
        }
        if open.0 < long {
            out.push([open.1, s[1]]);
        }
    }
    out.retain(|[a, b]| node(*a) != node(*b));
    out
}

/// The stretches joined end to end, each line with whether it is closed.
fn joined(all: &[[P2; 2]]) -> Vec<(Vec<P2>, bool)> {
    let mut at: HashMap<[i64; 2], Vec<usize>> = HashMap::new();
    for (i, s) in all.iter().enumerate() {
        s.iter().for_each(|q| at.entry(node(*q)).or_default().push(i));
    }
    let mut used = vec![false; all.len()];
    let mut out = Vec::new();
    for i in 0..all.len() {
        if std::mem::replace(&mut used[i], true) {
            continue;
        }
        let mut line = all[i].to_vec();
        for _ in 0..2 {
            line.reverse();
            while let [.., before, last] = line[..] {
                let here = &at[&node(last)];
                let next = |k: usize| if node(all[k][0]) == node(last) { all[k][1] } else { all[k][0] };
                // Where several lines meet, only the one straight on.
                let straight = |k: usize| {
                    let (u, v) = (direction([before, last]), direction([last, next(k)]));
                    u[0] * v[0] + u[1] * v[1]
                };
                let best = here.iter().copied().filter(|k| !used[*k]).max_by(|a, b| straight(*a).total_cmp(&straight(*b)));
                let Some(k) = best.filter(|k| here.len() == 2 || straight(*k) > 0.99) else { break };
                used[k] = true;
                line.push(next(k));
            }
        }
        let closed = line.len() > 3 && node(line[0]) == node(line[line.len() - 1]);
        out.push((line, closed));
    }
    out
}

/// The line without the points that lie within `tolerance` of it; a closed one without its end.
fn simplified(mut line: Vec<P2>, closed: bool, tolerance: f32) -> Vec<P2> {
    if closed {
        // From a corner, which stays.
        line.pop();
        let middle = [0, 1].map(|k| line.iter().map(|q| q[k]).sum::<f32>() / line.len() as f32);
        let corner = (0..line.len()).max_by(|a, b| length(line[*a], middle).total_cmp(&length(line[*b], middle))).unwrap_or(0);
        line.rotate_left(corner);
        line.push(line[0]);
    }
    let mut keep = vec![false; line.len()];
    let mut open = vec![(0, line.len() - 1)];
    while let Some((from, to)) = open.pop() {
        (keep[from], keep[to]) = (true, true);
        let (a, b) = (line[from], line[to]);
        let (long, along) = (length(a, b), direction([a, b]));
        // From the stretch between both, not from the endless line: a hairpin keeps its end.
        let off = |q: P2| {
            let d = minus(q, a);
            let t = (d[0] * along[0] + d[1] * along[1]).clamp(0.0, long);
            length(d, along.map(|v| v * t))
        };
        if let Some(far) = (from + 1..to).max_by(|i, k| off(line[*i]).total_cmp(&off(line[*k]))).filter(|i| off(line[*i]) > tolerance) {
            open.extend([(from, far), (far, to)]);
        }
    }
    if closed {
        keep.pop();
    }
    line.into_iter().zip(keep).filter_map(|(q, kept)| kept.then_some(q)).collect()
}

#[cfg(test)]
mod tests;
