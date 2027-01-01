//! The path of a round tool along the inside of a cutout: straight runs and the arcs of its corners, for turned
//! cutouts and those with rounded corners.

use crate::geom::{p, P};
use crate::model::manufacturing::ContourMove;
use crate::production::Opening;

type Point = [f64; 2];

/// Shorter than this is no move, mm.
const SMALL: f64 = 1e-3;

/// The path of the centre of a tool of radius `tool` along the inside of a convex outline. `corners` run
/// counter-clockwise (y up) and are rounded with `radius`; the path runs the same way round, from the middle of the
/// first corner on and back to there. A corner sharper than the tool keeps the radius of the tool.
fn inside(corners: &[Point], radius: f64, tool: f64) -> Vec<(Point, Option<Point>)> {
    let n = corners.len();
    let unit = |a: Point, b: Point| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = d[0].hypot(d[1]).max(1e-9);
        [d[0] / l, d[1] / l]
    };
    let rest = (radius - tool).max(0.0);
    // The way into each corner, its centre and the way out.
    let turns: Vec<[Point; 3]> = (0..n)
        .map(|i| {
            let (from, at, to) = (corners[(i + n - 1) % n], corners[i], corners[(i + 1) % n]);
            let (come, go) = (unit(from, at), unit(at, to));
            let half = [go[0] - come[0], go[1] - come[1]];
            // |half| is twice the cosine of half the corner's angle, the cross product the sine of all of it.
            let long = half[0].hypot(half[1]).max(1e-9);
            let sine = ((come[0] * go[1] - come[1] * go[0]) / long).max(1e-9);
            let far = radius.max(tool) / sine / long;
            let centre = [at[0] + half[0] * far, at[1] + half[1] * far];
            let side = |d: Point| [centre[0] + d[1] * rest, centre[1] - d[0] * rest];
            [side(come), centre, side(go)]
        })
        .collect();
    let mut path = vec![(turns[0][2], None)];
    let mut go = |to: Point, centre: Option<Point>| {
        let last = path[path.len() - 1].0;
        if (to[0] - last[0]).hypot(to[1] - last[1]) > SMALL {
            path.push((to, centre));
        }
    };
    for i in 1..=n {
        let [come, centre, out] = turns[i % n];
        go(come, None);
        go(out, Some(centre));
    }
    path
}

/// The path of a round tool of diameter `d` along the inside of an opening with corners, in the coordinates of its sheet.
pub fn path(o: &Opening, d: f32) -> Vec<ContourMove> {
    let (hw, hh) = (f64::from(o.w) / 2.0, f64::from(o.h) / 2.0);
    let (s, c) = f64::from(o.angle).to_radians().sin_cos();
    // Turned counter-clockwise, then from y up to y down.
    let place = |[x, y]: Point| p((f64::from(o.center.x) + c * x - s * y) as f32, (f64::from(o.center.y) - s * x - c * y) as f32);
    let radius = f64::from(o.radius).clamp(0.0, hw.min(hh));
    inside(&o.corners(), radius, f64::from(d) / 2.0).into_iter().map(|(to, centre)| ContourMove { to: place(to), centre: centre.map(place) }).collect()
}

/// The angle of an arc that ends at `to`, counter-clockwise seen with y up.
fn sweep(from: P, to: P, centre: P) -> f32 {
    let angle = |q: P| (centre.y - q.y).atan2(q.x - centre.x);
    (angle(to) - angle(from)).rem_euclid(std::f32::consts::TAU)
}

/// The length of a path, mm.
pub fn length(path: &[ContourMove]) -> f32 {
    path.windows(2)
        .map(|w| match w[1].centre {
            Some(c) => c.dist(w[1].to) * sweep(w[0].to, w[1].to, c),
            None => w[0].to.dist(w[1].to),
        })
        .sum()
}

/// Hits of a punch along a path, at most `pitch` apart.
pub fn hits(path: &[ContourMove], pitch: f32) -> Vec<P> {
    let mut v = Vec::new();
    for w in path.windows(2) {
        let (from, to) = (w[0].to, w[1].to);
        let n = (length(w) / pitch).ceil().max(1.0) as usize;
        for k in 0..n {
            let f = k as f32 / n as f32;
            v.push(match w[1].centre {
                Some(c) => {
                    let (s, cos) = (sweep(from, to, c) * f).sin_cos();
                    let d = from - c;
                    // Counter-clockwise with y down.
                    p(c.x + d.x * cos + d.y * s, c.y + d.y * cos - d.x * s)
                }
                None => p(from.x + (to.x - from.x) * f, from.y + (to.y - from.y) * f),
            });
        }
    }
    if v.is_empty() {
        v.extend(path.first().map(|m| m.to));
    }
    v
}

#[cfg(test)]
mod tests;
