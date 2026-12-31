//! Alignment of what is dragged with what stays: edge to edge, middle to middle, with the guide lines that show it.

use openecraft_core::geom::{p, P, R};

/// What of a target the dragged rectangle lines up with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// Its edges from inside and outside, and its middle.
    All,
    Middle,
    /// Its edges from inside, and its middle: an area to stay in.
    Inside,
}

/// A rectangle dragged and one it may line up with.
#[derive(Clone, Copy, Debug)]
pub struct Pair {
    pub moving: R,
    pub to: R,
    pub on: On,
}

/// A line drawn while something is dragged.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub line: [P; 2],
    pub middle: bool,
}

/// How far what is dragged moves to line up with the nearest target at most `tol` away, in each direction by itself, and
/// the lines that show it.
pub fn aligned(pairs: &[Pair], tol: f32) -> (P, Vec<Guide>) {
    let axis = |of: fn(&R) -> [f32; 3]| {
        let lines = pairs.iter().enumerate().flat_map(|(n, pair)| {
            let ([a, m, b], [c, k, d]) = (of(&pair.moving), of(&pair.to));
            let inside = [(a, c), (b, d)];
            let outside = [(a, d), (b, c)];
            let edges = inside.into_iter().filter(|_| pair.on != On::Middle).chain(outside.into_iter().filter(|_| pair.on == On::All));
            // The middle first: it wins where both are as near.
            [(m, k, true)].into_iter().chain(edges.map(|(from, to)| (from, to, false))).map(move |(from, to, middle)| (to - from, to, middle, n)).collect::<Vec<_>>()
        });
        lines.filter(|(by, ..)| by.abs() <= tol).min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
    };
    let x = axis(|r| [r.min.x, r.center().x, r.max.x]);
    let y = axis(|r| [r.min.y, r.center().y, r.max.y]);
    let by = p(x.map_or(0.0, |x| x.0), y.map_or(0.0, |y| y.0));
    let mut guides = Vec::new();
    if let Some((_, at, middle, n)) = x {
        let Pair { moving, to, .. } = pairs[n];
        let (from, end) = ((moving.min.y + by.y).min(to.min.y), (moving.max.y + by.y).max(to.max.y));
        guides.push(Guide { line: [p(at, from), p(at, end)], middle });
    }
    if let Some((_, at, middle, n)) = y {
        let Pair { moving, to, .. } = pairs[n];
        let (from, end) = ((moving.min.x + by.x).min(to.min.x), (moving.max.x + by.x).max(to.max.x));
        guides.push(Guide { line: [p(from, at), p(end, at)], middle });
    }
    (by, guides)
}

/// The rectangle around `rects`; none for no rectangle.
pub fn around(rects: impl IntoIterator<Item = R>) -> Option<R> {
    rects.into_iter().reduce(|a, b| R::from_points(p(a.min.x.min(b.min.x), a.min.y.min(b.min.y)), p(a.max.x.max(b.max.x), a.max.y.max(b.max.y))))
}

#[cfg(test)]
mod tests;
