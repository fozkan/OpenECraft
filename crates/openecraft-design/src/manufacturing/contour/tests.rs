use super::*;
use std::f32::consts::TAU;

fn opening(w: f32, h: f32, angle: f32, radius: f32) -> Opening {
    Opening { item: 1, center: p(200.0, 300.0), w, h, round: false, shape: Default::default(), angle, radius }
}

/// How far a point is from the outline of the opening: the sides and the arcs of its corners, inside positive.
fn inset(o: &Opening, q: P) -> f32 {
    let l = o.local(q);
    let r = o.radius;
    let d = p(l.x.abs() - (o.w / 2.0 - r), l.y.abs() - (o.h / 2.0 - r));
    let out = p(d.x.max(0.0), d.y.max(0.0));
    r - out.dist(p(0.0, 0.0)) - d.x.max(d.y).min(0.0)
}

#[test]
fn the_tool_touches_the_whole_outline_of_a_turned_rounded_cutout() {
    for angle in [0.0, 30.0, -47.0] {
        let o = opening(80.0, 40.0, angle, 10.0);
        let path = path(&o, 6.0);
        // Four straight runs and four arcs, and back to the start.
        assert_eq!((path.len(), path.iter().filter(|m| m.centre.is_some()).count()), (9, 4));
        assert!(path[0].to.dist(path[8].to) < 1e-3 && path[0].centre.is_none());
        // Its centre stays a tool radius off the outline, on the arcs too.
        for q in hits(&path, 1.0) {
            assert!((inset(&o, q) - 3.0).abs() < 1e-3, "{angle}: {q:?} is {} off", inset(&o, q));
        }
        assert!((length(&path) - (2.0 * (60.0 + 20.0) + TAU * 7.0)).abs() < 0.01, "{}", length(&path));
    }
}

#[test]
fn a_sharp_corner_keeps_the_radius_of_the_tool() {
    let path = path(&opening(80.0, 40.0, 90.0, 0.0), 10.0);
    assert!(path.len() == 5 && path.iter().all(|m| m.centre.is_none()));
    assert!((length(&path) - 2.0 * (70.0 + 30.0)).abs() < 0.01);
    // Turned by 90 degrees it is 40 wide and 80 high.
    let x: Vec<f32> = path.iter().map(|m| m.to.x).collect();
    assert!((x.iter().copied().fold(f32::MIN, f32::max) - 215.0).abs() < 1e-3);
}

#[test]
fn round_ends_leave_two_runs_and_the_arcs() {
    // The radius is half the height: no straight run at the ends.
    let path = path(&opening(60.0, 20.0, 0.0, 10.0), 6.0);
    assert!((length(&path) - (2.0 * 40.0 + TAU * 7.0)).abs() < 0.01, "{}", length(&path));
    assert_eq!(path.iter().filter(|m| m.centre.is_none()).count(), 3);
}

#[test]
fn it_runs_counter_clockwise() {
    // From the lower left to the right: y points down on a sheet.
    let path = path(&opening(80.0, 40.0, 0.0, 10.0), 6.0);
    assert!((path[0].to.x - 170.0).abs() < 1e-3 && (path[0].to.y - 317.0).abs() < 1e-3, "{:?}", path[0]);
    assert!((path[1].to.x - 230.0).abs() < 1e-3 && (path[1].to.y - 317.0).abs() < 1e-3, "{:?}", path[1]);
    assert!((path[2].to.x - 237.0).abs() < 1e-3 && (path[2].to.y - 310.0).abs() < 1e-3, "{:?}", path[2]);
}

/// A regular shape 40 mm across its flats: the tool stays its radius off every side.
#[test]
fn a_hexagon_and_an_octagon_are_followed_side_by_side() {
    use crate::production::CutoutShape;
    for (shape, sides) in [(CutoutShape::Hexagon, 6), (CutoutShape::Octagon, 8)] {
        let (w, h) = shape.size(40.0);
        for angle in [0.0, 20.0] {
            let o = Opening { shape, ..opening(w, h, angle, 0.0) };
            let path = path(&o, 6.0);
            assert_eq!(path.len(), sides + 1);
            // The perimeter of the same shape 6 mm smaller across its flats.
            let side = 34.0 * (std::f32::consts::PI / sides as f32).tan();
            assert!((length(&path) - side * sides as f32).abs() < 0.01, "{shape:?}: {}", length(&path));
            let off = o.outline().iter().map(|q| q.dist(o.center)).fold(0.0, f32::max);
            assert!(path.iter().all(|m| m.to.dist(o.center) < off - 3.0));
        }
    }
}
