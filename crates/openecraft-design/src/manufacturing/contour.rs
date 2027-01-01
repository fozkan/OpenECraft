//! The path of a round tool along the inside of a cutout: straight runs and the arcs of its corners, for turned
//! cutouts and those with rounded corners, and the holding tabs on the paths of all milled cutouts.

use crate::geom::{p, P};
use crate::model::manufacturing::{ContourMove, OpKind, Operation};
use crate::production::Opening;

type Point = [f64; 2];

/// Shorter than this is no move, mm.
const SMALL: f64 = 1e-3;

/// A move of the path: its end, the centre of its arc and whether that runs clockwise.
type Move = (Point, Option<Point>, bool);

/// The path of the centre of a tool of radius `tool` along the inside of an outline. `corners` run
/// counter-clockwise (y up) and are rounded with `radius`; the path runs the same way round, from behind the first
/// corner on and back to there. A corner sharper than the tool keeps the radius of the tool, and the tool rolls round
/// a corner that points inwards (which is not rounded).
fn inside(corners: &[Point], radius: f64, tool: f64) -> Vec<Move> {
    let n = corners.len();
    let unit = |a: Point, b: Point| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0].hypot(d[1]).max(1e-9);
        [d[0] / l, d[1] / l]
    };
    let rest = (radius - tool).max(0.0);
    // The way into each corner, its centre, the way out and whether it points inwards.
    let turns: Vec<([Point; 3], bool)> = (0..n)
        .map(|i| {
            let (from, at, to) = (corners[(i + n - 1) % n], corners[i], corners[(i + 1) % n]);
            let (come, go) = (unit(from, at), unit(at, to));
            let left = |d: Point, r: f64, c: Point| [c[0] - d[1] * r, c[1] + d[0] * r];
            let turn = come[0] * go[1] - come[1] * go[0];
            if turn < -1e-9 {
                return ([left(come, tool, at), at, left(go, tool, at)], true);
            }
            let half = [go[0] - come[0], go[1] - come[1]];
            // |half| is twice the cosine of half the corner's angle, the cross product the sine of all of it.
            let long = half[0].hypot(half[1]);
            if long < 1e-6 {
                // Straight on.
                let q = left(go, tool, at);
                return ([q, q, q], false);
            }
            let far = radius.max(tool) / (turn / long).max(1e-9) / long;
            let centre = [at[0] + half[0] * far, at[1] + half[1] * far];
            ([left(come, -rest, centre), centre, left(go, -rest, centre)], false)
        })
        .collect();
    let mut path: Vec<Move> = vec![(turns[0].0[2], None, false)];
    let mut go = |to: Point, centre: Option<Point>, clockwise: bool| {
        let last = path[path.len() - 1].0;
        if (to[0] - last[0]).hypot(to[1] - last[1]) > SMALL {
            path.push((to, centre, clockwise));
        }
    };
    for i in 1..=n {
        let ([come, centre, out], inwards) = turns[i % n];
        go(come, None, false);
        go(out, Some(centre), inwards);
    }
    path
}

/// A tool may come this much nearer to a free outline than its radius, mm.
const CLOSE: f32 = 0.01;

fn sides(corners: &[P]) -> impl Iterator<Item = (P, P)> + '_ {
    corners.iter().enumerate().map(|(i, a)| (*a, corners[(i + 1) % corners.len()]))
}

/// Whether a point `q` within a free outline is at least `off` away from its sides.
fn within(corners: &[P], q: P, off: f32) -> bool {
    crate::geom::inside_polygon(corners, q) && sides(corners).all(|(a, b)| crate::geom::dist_to_segment(q, a, b) > off)
}

/// Whether the centre of a tool of radius `tool` may be at `q` within a free outline.
fn clear(corners: &[P], q: P, tool: f32) -> bool {
    within(corners, q, tool - CLOSE)
}

/// The path within a free outline (counter-clockwise from the front, y down) where the tool is wider than some of its
/// sides: every side moved in by the radius of the tool and an arc round every corner that points inwards, cut where
/// they cross, and of the pieces those the tool may be on. None where they are not one closed path: the tool
/// does not get from one part of the outline to another.
fn offset(corners: &[P], tool: f32) -> Option<Vec<ContourMove>> {
    // Degrees of a piece of an arc: at a radius of 20 mm it is off by 0.005 mm.
    const STEP: f32 = 2.5;
    let n = corners.len();
    // To the left of the way with y up.
    let normal = |i: usize| {
        let d = corners[(i + 1) % n] - corners[i];
        let l = d.x.hypot(d.y).max(1e-6);
        p(d.y / l * tool, -d.x / l * tool)
    };
    // Each piece with the part of it that counts: a side ends where the next one crosses it.
    let mut raw: Vec<(P, P, [f32; 2])> = Vec::new();
    // What a piece of an arc is nearer to its middle than the arc, and what rounding needs.
    const ROUNDING: f32 = 0.002;
    let bent = tool * (1.0 - (STEP / 2.0).to_radians().cos()) + ROUNDING;
    let moved = |i: usize| (corners[i] + normal(i), corners[(i + 1) % n] + normal(i));
    // Where along the side `i` the side `j` beside it crosses.
    let crossed = |i: usize, j: usize| {
        let ((a, b), (c, d)) = (moved(i), moved(j));
        crate::geom::segment_crossing(a, b, c, d)
    };
    for (i, &at) in corners.iter().enumerate() {
        let (before, here) = (normal((i + n - 1) % n), normal(i));
        // Negative with y down: the way turns right there, round a corner that points inwards.
        if before.x * here.y - before.y * here.x > 1e-6 {
            let arc = ContourMove { to: at + here, centre: Some(at), clockwise: true };
            let turn = sweep(at + before, &arc, at);
            let steps = (turn.abs().to_degrees() / STEP).ceil().max(1.0) as usize;
            let point = |k: usize| {
                let (s, c) = (turn * k as f32 / steps as f32).sin_cos();
                at + p(before.x * c + before.y * s, before.y * c - before.x * s)
            };
            raw.extend((0..steps).map(|k| (point(k), point(k + 1), [0.0, 1.0])));
        }
        let (a, b) = moved(i);
        raw.push((a, b, [crossed(i, (i + n - 1) % n).unwrap_or(0.0), crossed(i, (i + 1) % n).unwrap_or(1.0)]));
    }
    // The pieces between the crossings that the tool may be on, joined to runs.
    let mut runs: Vec<Vec<P>> = Vec::new();
    for (i, &(a, b, [first, last])) in raw.iter().enumerate() {
        let mut cuts = vec![first, last];
        let crossings = raw.iter().enumerate().filter(|(j, _)| *j != i).filter_map(|(_, &(c, d, _))| crate::geom::segment_crossing(a, b, c, d));
        cuts.extend(crossings.filter(|t| first < *t && *t < last));
        cuts.sort_by(f32::total_cmp);
        for w in cuts.windows(2) {
            let (from, to) = (a + (b - a) * w[0], a + (b - a) * w[1]);
            if first >= last || from.dist(to) < 1e-4 || !within(corners, (from + to) * 0.5, tool - bent) {
                continue;
            }
            match runs.last_mut().filter(|r| r[r.len() - 1].dist(from) < CLOSE) {
                Some(r) => r.push(to),
                None => runs.push(vec![from, to]),
            }
        }
    }
    let long = |r: &[P]| r.windows(2).map(|w| w[0].dist(w[1])).sum::<f32>();
    runs.retain(|r| long(r) > 4.0 * CLOSE);
    let mut path = (!runs.is_empty()).then(|| runs.remove(0))?;
    while !runs.is_empty() {
        let end = path[path.len() - 1];
        let next = runs.iter().position(|r| r[0].dist(end) < 5.0 * CLOSE)?;
        path.extend(runs.remove(next).into_iter().skip(1));
    }
    let start = path[0];
    if path[path.len() - 1].dist(start) > 5.0 * CLOSE {
        return None;
    }
    path.push(start);
    path.dedup_by(|a, b| a.dist(*b) < 1e-3);
    // Straight on is one move.
    let mut moves: Vec<P> = Vec::new();
    for q in path {
        while moves.len() > 1 && crate::geom::dist_to_segment(moves[moves.len() - 1], moves[moves.len() - 2], q) < 1e-4 {
            moves.pop();
        }
        moves.push(q);
    }
    Some(moves.into_iter().map(|to| ContourMove { to, centre: None, clockwise: false }).collect())
}

/// How far, mm, a tool of diameter `d` on `path` stays off the outline of `o` where it leaves most.
pub fn left_over(o: &Opening, path: &[ContourMove], d: f32) -> f32 {
    gaps(o, path, d).into_iter().fold(0.0, f32::max)
}

/// A path as straight pieces, its arcs finely.
fn polyline(path: &[ContourMove]) -> Vec<P> {
    let mut v: Vec<P> = Vec::new();
    for w in path.windows(2) {
        match w[1].centre {
            Some(_) => v.extend(hits(w, 0.5)),
            None => v.push(w[0].to),
        }
    }
    v.extend(path.last().map(|m| m.to));
    v
}

/// How far `q` is from a line of straight pieces.
fn away(line: &[P], q: P) -> f32 {
    line.windows(2).map(|w| crate::geom::dist_to_segment(q, w[0], w[1])).fold(f32::MAX, f32::min)
}

/// How far a tool of diameter `d` on `path` stays off the outline of `o`, at points spread evenly along each side.
fn gaps(o: &Opening, path: &[ContourMove], d: f32) -> Vec<f32> {
    let outline = o.outline();
    let round: f32 = sides(&outline).map(|(a, b)| a.dist(b)).sum();
    let pitch = (round / 2000.0).max(0.5);
    let line = polyline(path);
    let far = |q: P| away(&line, q) - d / 2.0;
    sides(&outline)
        .flat_map(|(a, b)| {
            let n = (a.dist(b) / pitch).ceil().max(1.0) as usize;
            (0..n).map(move |k| a + (b - a) * (k as f32 / n as f32))
        })
        .map(far)
        .collect()
}

/// The path of a round tool of diameter `d` along the inside of an opening with corners, in the coordinates of its
/// sheet; none where the tool does not get along a free outline.
pub fn path(o: &Opening, d: f32) -> Option<Vec<ContourMove>> {
    let (hw, hh) = (f64::from(o.w) / 2.0, f64::from(o.h) / 2.0);
    let (s, c) = f64::from(o.angle).to_radians().sin_cos();
    // Turned counter-clockwise, then from y up to y down.
    let place = |[x, y]: Point| p((f64::from(o.center.x) + c * x - s * y) as f32, (f64::from(o.center.y) - s * x - c * y) as f32);
    let radius = f64::from(o.radius).clamp(0.0, hw.min(hh));
    let corners = o.corners();
    let path: Vec<ContourMove> = inside(&corners, radius, f64::from(d) / 2.0).into_iter().map(|(to, centre, clockwise)| ContourMove { to: place(to), centre: centre.map(place), clockwise }).collect();
    if o.shape != crate::production::CutoutShape::Free {
        return Some(path);
    }
    // The simple path keeps its arcs; where a side is shorter than the tool needs it leaves the outline.
    let outline: Vec<P> = corners.into_iter().map(place).collect();
    if path.len() > 2 && hits(&path, 0.5).into_iter().all(|q| clear(&outline, q, d / 2.0)) {
        return Some(path);
    }
    // A tool that reaches less than half of the outline would only cut a hole somewhere within it.
    offset(&outline, d / 2.0).filter(|path| {
        let gaps = gaps(o, path, d);
        2 * gaps.iter().filter(|g| **g < 0.1).count() > gaps.len()
    })
}

/// The angle of the arc from `from` along `m`, counter-clockwise seen with y up (clockwise: negative).
fn sweep(from: P, m: &ContourMove, centre: P) -> f32 {
    let angle = |q: P| (centre.y - q.y).atan2(q.x - centre.x);
    let turn = angle(m.to) - angle(from);
    if m.clockwise { -(-turn).rem_euclid(std::f32::consts::TAU) } else { turn.rem_euclid(std::f32::consts::TAU) }
}

/// The length of a path, mm.
pub fn length(path: &[ContourMove]) -> f32 {
    path.windows(2)
        .map(|w| match w[1].centre {
            Some(c) => c.dist(w[1].to) * sweep(w[0].to, &w[1], c).abs(),
            None => w[0].to.dist(w[1].to),
        })
        .sum()
}

/// The point at the part `f` of the move `m` from `from`.
fn part(from: P, m: &ContourMove, f: f32) -> P {
    match m.centre {
        Some(c) => {
            let (s, cos) = (sweep(from, m, c) * f).sin_cos();
            let d = from - c;
            // Counter-clockwise with y down.
            p(c.x + d.x * cos + d.y * s, c.y + d.y * cos - d.x * s)
        }
        None => p(from.x + (m.to.x - from.x) * f, from.y + (m.to.y - from.y) * f),
    }
}

/// Where the tool heads at the part `f` of the move `m` from `from`; the length says nothing.
fn heading(from: P, m: &ContourMove, f: f32) -> P {
    match m.centre {
        Some(c) => (part(from, m, f) - c).turned(if m.clockwise { -90.0 } else { 90.0 }),
        None => m.to - from,
    }
}

fn unit(d: P) -> P {
    d * (1.0 / d.len().max(1e-6))
}

/// The path of the centre of a milling tool of diameter `d` in an operation, as the programs run it; none for other
/// operations.
pub fn tool_path(o: &Operation, d: f32) -> Option<Vec<ContourMove>> {
    let line = |x: f32, y: f32| ContourMove { to: o.pos + p(x, y), centre: None, clockwise: false };
    match &o.kind {
        OpKind::MillCircle { diameter } => {
            let r = (diameter - d) / 2.0;
            let arc = |x: f32, y: f32| ContourMove { centre: Some(o.pos), clockwise: true, ..line(x, y) };
            Some(vec![line(r, 0.0), arc(0.0, r), arc(-r, 0.0), arc(0.0, -r), arc(r, 0.0)])
        }
        OpKind::MillRect { w, h } => {
            let (x, y) = ((w - d) / 2.0, (h - d) / 2.0);
            Some(vec![line(-x, y), line(x, y), line(x, -y), line(-x, -y), line(-x, y)])
        }
        OpKind::MillContour { path, .. } => Some(path.clone()),
        _ => None,
    }
}

/// An edge of a cutout.
#[derive(Clone, Copy)]
struct Edge {
    /// Where the tool runs along it, mm from the start of its path; past the end of the path: in the next round.
    run: [f32; 2],
    /// Its own length, mm.
    long: f32,
    /// The turn into it, degrees.
    turned: f32,
    arc: bool,
}

/// 1: the path runs counter-clockwise seen from the front, -1: clockwise.
fn side(line: &[P]) -> f32 {
    let area = |w: &[P]| {
        let (a, b) = (w[0] - line[0], w[1] - line[0]);
        a.y * b.x - a.x * b.y
    };
    line.windows(2).map(area).sum::<f32>().signum()
}

/// The edges of the cutout that a tool of radius `r` runs along on its closed path: a straight side, an arc, or short
/// sides that follow a curve, up to a quarter turn. An edge may run over the start of the path.
fn edges(path: &[ContourMove], r: f32, side: f32) -> Vec<Edge> {
    // A sharper turn between two sides is a corner, and a curve of less than a quarter turn one edge. Both a little
    // less than the round number, so that rounding does not decide about a regular polygon.
    const CORNER: f32 = 29.0;
    const QUARTER: f32 = 89.0;
    let moves: Vec<&[ContourMove]> = path.windows(2).collect();
    let n = moves.len();
    // The turn from one move to the next, degrees, positive away from the sheet.
    let bend = |k: usize| {
        let (a, b) = (moves[(k + n - 1) % n], moves[k % n]);
        let (a, b) = (heading(a[0].to, &a[1], 1.0), heading(b[0].to, &b[1], 0.0));
        side * (a.y * b.x - a.x * b.y).atan2(a.x * b.x + a.y * b.y).to_degrees()
    };
    // What a side of the cutout is longer than the move beside it, for the turn at one end.
    let beyond = |by: f32| r * (by / 2.0).clamp(-80.0, 80.0).to_radians().tan();
    let mut sides: Vec<Edge> = Vec::new();
    let (mut at, mut turned) = (0.0, 0.0);
    for (k, m) in moves.iter().enumerate() {
        let run = length(m);
        let swept = m[1].centre.map_or(0.0, |c| side * sweep(m[0].to, &m[1], c));
        let long = run + r * swept + beyond(bend(k)) + beyond(bend(k + 1));
        turned += bend(k);
        if long > 0.5 * run {
            sides.push(Edge { run: [at, at + run], long, turned, arc: m[1].centre.is_some() });
            turned = 0.0;
        } else {
            // The tool rolls round a corner that points inwards: no side of the cutout.
            turned += swept.to_degrees();
        }
        at += run;
    }
    let Some(first) = sides.first_mut() else { return Vec::new() };
    first.turned += turned;
    let count = sides.len();
    let corner = |i: usize| sides[i].arc || sides[(i + count - 1) % count].arc || sides[i].turned.abs() > CORNER;
    let first = (0..count).find(|i| corner(*i)).unwrap_or(0);
    let mut v: Vec<Edge> = Vec::new();
    let mut all: f32 = 0.0;
    for i in (first..count).chain(0..first) {
        let round = if i < first { at } else { 0.0 };
        let Edge { run: [from, to], long, turned, .. } = sides[i];
        match v.last_mut() {
            Some(edge) if !corner(i) && (all + turned).abs() <= QUARTER => {
                edge.run[1] = round + to;
                edge.long += long;
                all += turned;
            }
            _ => {
                v.push(Edge { run: [round + from, round + to], ..sides[i] });
                all = 0.0;
            }
        }
    }
    v
}

/// What comes loose when a closed path is cut.
#[derive(Debug, PartialEq)]
enum Loose {
    /// Nothing: the tool mills all of it away.
    Nothing,
    Piece,
    /// The piece falls into parts at a narrow place.
    Parts,
}

/// Places up to 1 mm wide do not count: nothing holds there.
fn loose(path: &[ContourMove], line: &[P], r: f32, side: f32) -> Loose {
    let off = r + 0.5;
    // The rim of the piece beside each point of the path, where there is one.
    let rim: Vec<Option<P>> = path
        .windows(2)
        .flat_map(|w| {
            let n = (length(w) / 0.5).ceil().max(1.0) as usize;
            (0..n).map(move |k| {
                let f = k as f32 / n as f32;
                part(w[0].to, &w[1], f) + unit(heading(w[0].to, &w[1], f)).turned(90.0 * side) * off
            })
        })
        .map(|q| (away(line, q) > off - NEAR).then_some(q))
        .collect();
    let Some((start, mut last)) = rim.iter().enumerate().find_map(|(i, q)| q.map(|q| (i, q))) else { return Loose::Nothing };
    let mut gap = false;
    for k in 1..=rim.len() {
        match rim[(start + k) % rim.len()] {
            // At a corner the rim goes on where it ended.
            Some(q) if gap && q.dist(last) > 2.0 => return Loose::Parts,
            Some(q) => (last, gap) = (q, false),
            None => gap = true,
        }
    }
    Loose::Piece
}

/// Rounding in the distances from a path whose arcs are straight pieces, mm.
const NEAR: f32 = 0.05;

/// The point `at` mm along a closed path.
fn along(path: &[ContourMove], at: f32) -> P {
    let mut left = at.rem_euclid(length(path).max(1e-6));
    for w in path.windows(2) {
        let long = length(w);
        if left <= long {
            return part(w[0].to, &w[1], left / long.max(1e-6));
        }
        left -= long;
    }
    path.last().map_or(P::default(), |m| m.to)
}

/// Where a tool of diameter `d` is lifted on its closed path so that holding tabs of `width` stay, from and to in mm
/// along it: one, two or three spread evenly on each edge at least as long as `from` says, fewer where they have no
/// room. Less than three tabs, or all on one edge, let the piece tilt against the tool: then each of these edges gets one
/// more. None: an edge is long enough, but tabs cannot hold the piece. Empty too where nothing comes loose.
pub fn tabs(path: &[ContourMove], d: f32, width: f32, from: [f32; 3]) -> Option<Vec<[f32; 2]>> {
    let line = polyline(path);
    let side = side(&line);
    let edges: Vec<([f32; 2], usize)> = edges(path, d / 2.0, side)
        .into_iter()
        .map(|e| (e.run, from.iter().filter(|f| e.long >= **f - 0.01).count()))
        .filter(|(_, most)| *most > 0)
        .collect();
    if edges.is_empty() {
        return Some(Vec::new());
    }
    match loose(path, &line, d / 2.0, side) {
        Loose::Nothing => return Some(Vec::new()),
        Loose::Parts => return None,
        Loose::Piece => {}
    }
    [0, 1].into_iter().find_map(|more| {
        let held: Vec<Vec<[f32; 2]>> = edges.iter().map(|(run, most)| spread(path, *run, *most + more, d, width)).filter(|v| !v.is_empty()).collect();
        let v: Vec<[f32; 2]> = held.iter().flatten().copied().collect();
        (held.len() > 1 && v.len() > 2).then_some(v)
    })
}

/// The tabs of an edge, at most `most`.
fn spread(path: &[ContourMove], [start, end]: [f32; 2], most: usize, d: f32, width: f32) -> Vec<[f32; 2]> {
    // At least this much is cut between two tabs, mm.
    const CUT: f32 = 1.0;
    let found = (1..=most).rev().find_map(|n| {
        let share = (end - start) / n as f32;
        // The tool takes its own width of what it is lifted for; on a curve the straight way across counts.
        let lifted = |k: usize| {
            let middle = start + share * (k as f32 + 0.5);
            let mut half = (width + d) / 2.0;
            while 2.0 * half + CUT <= share {
                let gap = [middle - half, middle + half];
                if along(path, gap[0]).dist(along(path, gap[1])) >= width + d - 1e-3 {
                    return Some(gap).filter(|gap| holds(path, *gap, d, width));
                }
                half += 0.05;
            }
            None
        };
        (0..n).map(lifted).collect::<Option<Vec<_>>>()
    });
    found.unwrap_or_default()
}

/// Whether a tab joins the sheet to the piece, both at least as wide as itself there: the rest of the path does not
/// cut into it.
fn holds(path: &[ContourMove], [from, to]: [f32; 2], d: f32, width: f32) -> bool {
    let rest = polyline(&stretch(path, to, from + length(path)));
    let (a, b) = (along(path, from), along(path, to));
    let across = unit(b - a).turned(90.0);
    // The tool and half of the tab: as far off the middle of the tab as the sheet and the piece begin.
    let reach = (d + width) / 2.0;
    let n = (reach / 0.5).ceil() as i32;
    (-n..=n).all(|k| away(&rest, (a + b) * 0.5 + across * (reach * k as f32 / n as f32)) > reach - NEAR)
}

/// The part of a closed path between two places, mm from its start; the first move is the start. `to` may be in the
/// round after that of `from`.
fn stretch(path: &[ContourMove], from: f32, to: f32) -> Vec<ContourMove> {
    let around = length(path).max(1e-6);
    let back = (from / around).floor() * around;
    let (from, to) = (from - back, to - back);
    let mut v: Vec<ContourMove> = Vec::new();
    for round in [0.0, around] {
        let mut at = round;
        for w in path.windows(2) {
            let (start, end) = (at, at + length(w));
            at = end;
            let (a, b) = (from.max(start), to.min(end));
            // Too short for a move: an arc that ends where it starts would be a full circle.
            if b - a < 0.005 {
                continue;
            }
            let here = |s: f32| part(w[0].to, &w[1], (s - start) / (end - start));
            if v.is_empty() {
                v.push(ContourMove { to: here(a), centre: None, clockwise: false });
            }
            v.push(ContourMove { to: if b < end { here(b) } else { w[1].to }, ..w[1] });
        }
    }
    v
}

/// What the tool cuts of a closed path with the tabs `tabs`: each piece begins with its start, the first one behind the
/// first tab. Without tabs the path as it is.
pub fn pieces(path: &[ContourMove], tabs: &[[f32; 2]]) -> Vec<Vec<ContourMove>> {
    if path.is_empty() {
        return Vec::new();
    }
    let Some(first) = tabs.first() else { return vec![path.to_vec()] };
    let ends = tabs[1..].iter().map(|t| t[0]).chain([first[0] + length(path)]);
    tabs.iter().zip(ends).map(|(tab, end)| stretch(path, tab[1], end)).filter(|piece| !piece.is_empty()).collect()
}

/// What the tool cuts to take the holding tabs `tabs` away: from where the cut before a tab ended to where the next one
/// began, so that it goes down and comes up in the open slot.
pub fn tab_pieces(path: &[ContourMove], tabs: &[[f32; 2]]) -> Vec<Vec<ContourMove>> {
    tabs.iter().map(|[from, to]| stretch(path, *from, *to)).filter(|piece| !piece.is_empty()).collect()
}

/// Hits of a punch along a path, at most `pitch` apart.
pub fn hits(path: &[ContourMove], pitch: f32) -> Vec<P> {
    let mut v = Vec::new();
    for w in path.windows(2) {
        let n = (length(w) / pitch).ceil().max(1.0) as usize;
        v.extend((0..n).map(|k| part(w[0].to, &w[1], k as f32 / n as f32)));
    }
    if v.is_empty() {
        v.extend(path.first().map(|m| m.to));
    }
    v
}

#[cfg(test)]
mod tests;
