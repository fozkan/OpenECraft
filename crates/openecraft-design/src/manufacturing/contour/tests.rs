use super::*;
use std::f32::consts::TAU;

fn opening(w: f32, h: f32, angle: f32, radius: f32) -> Opening {
    Opening { item: 1, center: p(200.0, 300.0), w, h, round: false, shape: Default::default(), angle, radius, points: Vec::new() }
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
        let path = path(&o, 6.0).unwrap();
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
    let path = path(&opening(80.0, 40.0, 90.0, 0.0), 10.0).unwrap();
    assert!(path.len() == 5 && path.iter().all(|m| m.centre.is_none()));
    assert!((length(&path) - 2.0 * (70.0 + 30.0)).abs() < 0.01);
    // Turned by 90 degrees it is 40 wide and 80 high.
    let x: Vec<f32> = path.iter().map(|m| m.to.x).collect();
    assert!((x.iter().copied().fold(f32::MIN, f32::max) - 215.0).abs() < 1e-3);
}

#[test]
fn round_ends_leave_two_runs_and_the_arcs() {
    // The radius is half the height: no straight run at the ends.
    let path = path(&opening(60.0, 20.0, 0.0, 10.0), 6.0).unwrap();
    assert!((length(&path) - (2.0 * 40.0 + TAU * 7.0)).abs() < 0.01, "{}", length(&path));
    assert_eq!(path.iter().filter(|m| m.centre.is_none()).count(), 3);
}

#[test]
fn it_runs_counter_clockwise() {
    // From the lower left to the right: y points down on a sheet.
    let path = path(&opening(80.0, 40.0, 0.0, 10.0), 6.0).unwrap();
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
            let path = path(&o, 6.0).unwrap();
            assert_eq!(path.len(), sides + 1);
            // The perimeter of the same shape 6 mm smaller across its flats.
            let side = 34.0 * (std::f32::consts::PI / sides as f32).tan();
            assert!((length(&path) - side * sides as f32).abs() < 0.01, "{shape:?}: {}", length(&path));
            let off = o.outline().iter().map(|q| q.dist(o.center)).fold(0.0, f32::max);
            assert!(path.iter().all(|m| m.to.dist(o.center) < off - 3.0));
        }
    }
}

/// An L with one corner that points inwards, 80 x 60 mm with arms 30 mm wide.
fn angle_piece(angle: f32) -> Opening {
    let points = vec![[-40.0, -30.0], [40.0, -30.0], [40.0, 0.0], [-10.0, 0.0], [-10.0, 30.0], [-40.0, 30.0]];
    Opening { shape: crate::production::CutoutShape::Free, points, ..opening(80.0, 60.0, angle, 0.0) }
}

#[test]
fn the_tool_rolls_round_a_corner_that_points_inwards() {
    for angle in [0.0, 25.0] {
        let o = angle_piece(angle);
        let path = path(&o, 10.0).unwrap();
        // Six sides, and a quarter circle the other way round.
        assert_eq!((path.len(), path.iter().filter(|m| m.clockwise).count()), (8, 1));
        let expected = (70.0 + 20.0 + 45.0 + 25.0 + 20.0 + 50.0) + TAU / 4.0 * 5.0;
        assert!((length(&path) - expected).abs() < 0.01, "{} instead of {expected}", length(&path));
        let corners = o.outline();
        let off = |q: P| (0..6).map(|i| crate::geom::dist_to_segment(q, corners[i], corners[(i + 1) % 6])).fold(f32::MAX, f32::min);
        assert!(hits(&path, 1.0).into_iter().all(|q| (off(q) - 5.0).abs() < 1e-2 && crate::geom::inside_polygon(&corners, q)));
    }
}

#[test]
fn a_tool_too_thick_for_a_narrow_place_gets_no_path() {
    assert!(path(&angle_piece(0.0), 28.0).is_some());
    assert!(path(&angle_piece(0.0), 32.0).is_none());
    // Two rooms joined by a neck 8 mm wide.
    let points = vec![[-40.0, -20.0], [-10.0, -20.0], [-10.0, -4.0], [10.0, -4.0], [10.0, -20.0], [40.0, -20.0], [40.0, 20.0], [10.0, 20.0], [10.0, 4.0], [-10.0, 4.0], [-10.0, 20.0], [-40.0, 20.0]];
    let o = Opening { shape: crate::production::CutoutShape::Free, points, ..opening(80.0, 40.0, 0.0, 0.0) };
    assert!(path(&o, 6.0).is_some() && path(&o, 10.0).is_none());
}

/// A rounded box with a half round notch in a side: where the straight side meets the notch, the first pieces of its
/// arc are shorter than the tool needs.
fn notched() -> Opening {
    let mut points = vec![[-60.0, -30.0], [60.0, -30.0], [60.0, 30.0], [15.0, 30.0]];
    points.extend((1..36).map(|k| (-5.0 * f64::from(k)).to_radians()).map(|a| [15.0 * a.cos(), 30.0 + 15.0 * a.sin()]));
    points.extend([[-15.0, 30.0], [-60.0, 30.0]]);
    Opening { shape: crate::production::CutoutShape::Free, points, ..opening(120.0, 60.0, 20.0, 0.0) }
}

#[test]
fn a_curve_of_short_sides_is_followed() {
    let o = notched();
    let corners = o.outline();
    for d in [3.0, 6.0, 10.0] {
        let path = path(&o, d).unwrap();
        assert!(path[0].to.dist(path[path.len() - 1].to) < 0.06);
        let on = hits(&path, 0.5);
        assert!(on.iter().all(|q| clear(&corners, *q, d / 2.0)), "{d}: too near");
        // Nowhere farther off than its radius, so nothing is left but in the corners.
        let off = |q: P| sides(&corners).map(|(a, b)| crate::geom::dist_to_segment(q, a, b)).fold(f32::MAX, f32::min);
        assert!(on.iter().all(|q| off(*q) < d / 2.0 + 0.02), "{d}: off the outline");
        assert!(left_over(&o, &path, d) < d * 0.22, "{d}: {}", left_over(&o, &path, d));
    }
}

#[test]
fn what_no_tool_reaches_is_told() {
    // A slit 2 mm wide and 20 mm deep in the side of a box.
    let points = vec![[-30.0, -20.0], [30.0, -20.0], [30.0, 0.0], [1.0, 0.0], [1.0, 20.0], [-1.0, 20.0], [-1.0, 0.0], [-30.0, 0.0]];
    let o = Opening { shape: crate::production::CutoutShape::Free, points, ..opening(60.0, 40.0, 0.0, 0.0) };
    let path = path(&o, 6.0).unwrap();
    assert!(hits(&path, 0.5).into_iter().all(|q| clear(&o.outline(), q, 3.0)));
    assert!((18.0..21.0).contains(&left_over(&o, &path, 6.0)), "{}", left_over(&o, &path, 6.0));
}

/// A cutout template as drawn by a device maker: rounded corners, a tab and a half round notch, its arcs in short sides.
#[test]
fn a_template_with_curves_in_and_out_is_followed() {
    let mut points: Vec<[f64; 2]> = Vec::new();
    let mut arc = |c: [f64; 2], r: f64, from: i32, to: i32| {
        let n = (to - from).abs() / 5;
        points.extend((0..=n).map(|k| f64::from(from + (to - from).signum() * 5 * k).to_radians()).map(|a| [c[0] + r * a.cos() - 60.0, c[1] + r * a.sin() - 22.5]));
    };
    arc([10.0, 10.0], 10.0, 180, 270);
    for corner in [[40.0, 0.0], [40.0, -15.0], [70.0, -15.0], [70.0, 0.0]] {
        arc(corner, 0.0, 0, 0);
    }
    arc([110.0, 10.0], 10.0, 270, 360);
    arc([110.0, 50.0], 10.0, 0, 90);
    arc([60.0, 60.0], 15.0, 0, -180);
    arc([10.0, 50.0], 10.0, 90, 180);
    let o = Opening { shape: crate::production::CutoutShape::Free, points, ..opening(120.0, 75.0, 35.0, 0.0) };
    let path = path(&o, 10.0).expect("a path");
    assert!(hits(&path, 0.5).into_iter().all(|q| clear(&o.outline(), q, 5.0)) && left_over(&o, &path, 10.0) < 2.2);
}

/// Waves of many widths and depths: a thin tool always gets round, and never nearer than its radius.
#[test]
fn wavy_outlines_of_every_kind_are_followed() {
    for waves in 2..9 {
        for depth in [2.0, 5.0, 9.0] {
            for count in [40, 97, 240] {
                let point = |k: i32| {
                    let a = std::f64::consts::TAU * f64::from(k) / f64::from(count);
                    let r = 50.0 + depth * (a * f64::from(waves)).sin();
                    [r * a.cos(), r * a.sin()]
                };
                let o = Opening { shape: crate::production::CutoutShape::Free, points: (0..count).map(point).collect(), ..opening(120.0, 120.0, 13.0, 0.0) };
                for d in [3.0, 6.0] {
                    let path = path(&o, d).unwrap_or_else(|| panic!("no path: {waves} waves, {depth} mm, {count} corners, tool {d}"));
                    let corners = o.outline();
                    assert!(hits(&path, 0.7).into_iter().all(|q| clear(&corners, q, d / 2.0)), "{waves} {depth} {count} {d}");
                    assert!(left_over(&o, &path, d) < 0.22 * d, "{waves} {depth} {count} {d}: {}", left_over(&o, &path, d));
                }
            }
        }
    }
}

fn milled(kind: OpKind) -> Operation {
    Operation { seq: 1, item: 1, tool: Some(1), pos: p(500.0, 500.0), kind, tabs: Vec::new(), rework: false }
}

fn free(points: Vec<[f64; 2]>, angle: f32) -> Opening {
    Opening { shape: crate::production::CutoutShape::Free, points, ..opening(300.0, 200.0, angle, 0.0) }
}

const FROM: [f32; 3] = [100.0, 400.0, 800.0];

/// The number of tabs of 2 mm with a tool of 6 mm; none: they cannot hold the piece.
fn count(path: &[ContourMove], from: [f32; 3]) -> Option<usize> {
    tabs(path, 6.0, 2.0, from).map(|t| t.len())
}

fn rect(w: f32, h: f32) -> Vec<ContourMove> {
    tool_path(&milled(OpKind::MillRect { w, h }), 6.0).unwrap()
}

fn circle(diameter: f32) -> Vec<ContourMove> {
    tool_path(&milled(OpKind::MillCircle { diameter }), 6.0).unwrap()
}

fn lengths(path: &[ContourMove], tool: f32) -> Vec<f32> {
    edges(path, tool, side(&polyline(path))).iter().map(|e| e.long).collect()
}

fn close(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.5)
}

#[test]
fn a_long_edge_gets_more_tabs() {
    let of = |w, h| count(&rect(w, h), FROM).unwrap();
    assert_eq!((of(99.0, 99.0), of(400.0, 100.0), of(800.0, 50.0)), (0, 6, 6));
    // Two edges alone get two each, or the piece would tilt.
    assert_eq!((of(100.0, 99.0), of(399.0, 50.0)), (4, 4));
    // A circle has four edges, each a quarter of it: 94 and 102 mm.
    assert_eq!((count(&circle(120.0), FROM), count(&circle(130.0), FROM)), (Some(0), Some(4)));
    // Fewer where they have no room, and none is told.
    assert_eq!((count(&rect(30.0, 30.0), [10.0; 3]), count(&rect(14.0, 14.0), [10.0; 3])), (Some(8), None));
}

/// The straight side between two rounded corners counts, a corner sharper than the tool does not shorten it.
#[test]
fn an_edge_is_as_long_as_that_of_the_cutout() {
    let arc = TAU / 4.0 * 20.0;
    let of = |o: &Opening, d: f32| lengths(&path(o, d).unwrap(), d / 2.0);
    assert!(close(&of(&opening(300.0, 150.0, 30.0, 20.0), 6.0), &[260.0, arc, 110.0, arc, 260.0, arc, 110.0, arc]));
    assert!(close(&of(&opening(300.0, 150.0, 30.0, 0.0), 10.0), &[300.0, 150.0, 300.0, 150.0]));
    let hexagon = crate::production::CutoutShape::Hexagon;
    let (w, h) = hexagon.size(173.2);
    assert!(close(&of(&Opening { shape: hexagon, ..opening(w, h, 0.0, 0.0) }, 10.0), &[100.0; 6]));
    // A circle of short sides has four edges too.
    let round = (0..72).map(|k| f64::from(5 * k).to_radians()).map(|a| [100.0 * a.cos(), 100.0 * a.sin()]).collect();
    assert!(close(&of(&free(round, 7.0), 6.0), &[157.0; 4]));
}

/// A corner that points inwards parts two edges, whether the tool rolls round it on an arc or on short straight pieces.
#[test]
fn no_tab_lies_on_a_corner_that_points_inwards() {
    let points = angle_piece(0.0).points.iter().map(|[x, y]| [4.0 * x, 4.0 * y]).collect();
    let rolled = path(&free(points, 25.0), 10.0).unwrap();
    let mut pieces = vec![rolled[0]];
    for w in rolled.windows(2) {
        let n = if w[1].centre.is_some() { 36 } else { 1 };
        pieces.extend((1..=n).map(|k| ContourMove { to: part(w[0].to, &w[1], k as f32 / n as f32), centre: None, clockwise: false }));
    }
    for path in [rolled, pieces] {
        let long = lengths(&path, 5.0);
        assert!(close(&long, &[320.0, 120.0, 200.0, 120.0, 120.0, 240.0]), "{long:?}");
        assert_eq!(tabs(&path, 10.0, 2.0, [50.0, 999.0, 999.0]).unwrap().len(), 6);
    }
}

/// What the tool leaves on its way: each tab as wide as it is to be, and everything between the tabs cut.
#[test]
fn a_tab_keeps_its_width_and_the_rest_is_cut() {
    let oval = free((0..60).map(|k| f64::from(6 * k).to_radians()).map(|a| [150.0 * a.cos(), 100.0 * a.sin()]).collect(), 15.0);
    let kinds = [(rect(420.0, 150.0), 6), (circle(160.0), 4), (path(&opening(300.0, 150.0, 30.0, 20.0), 6.0).unwrap(), 4), (path(&oval, 6.0).unwrap(), 4)];
    for (i, (path, n)) in kinds.into_iter().enumerate() {
        for width in [1.5, 8.0] {
            let tabs = tabs(&path, 6.0, width, FROM).unwrap();
            let pieces = pieces(&path, &tabs);
            assert_eq!((tabs.len(), pieces.len()), (n, n), "{i}");
            let lifted: f32 = tabs.iter().map(|[a, b]| b - a).sum();
            let cut: f32 = pieces.iter().map(|p| length(p)).sum();
            assert!((cut + lifted - length(&path)).abs() < 0.05, "{i}: {cut} {lifted} {}", length(&path));
            let centres: Vec<P> = pieces.iter().flat_map(|p| hits(p, 0.05).into_iter().chain(p.last().map(|m| m.to))).collect();
            let near = |q: P| centres.iter().map(|c| c.dist(q)).fold(f32::MAX, f32::min);
            for [a, b] in &tabs {
                // The metal to both sides of the middle of the tab, never less than half its width.
                let half = near((along(&path, *a) + along(&path, *b)) * 0.5) - 3.0;
                assert!((-0.01..0.1).contains(&(half - width / 2.0)), "{i}: {half} instead of {}", width / 2.0);
            }
            // Every other point of the path is cut, its start too.
            for at in (0..length(&path) as usize).map(|k| k as f32) {
                let round = length(&path);
                if !tabs.iter().any(|[a, b]| (*a..*b).contains(&at) || (*a..*b).contains(&(at + round))) {
                    assert!(near(along(&path, at)) < 0.1, "{i} at {at}");
                }
            }
        }
    }
}

/// The path starts in the middle of a side of 150 mm, which is one edge with its tab there.
#[test]
fn an_edge_over_the_start_of_the_path_is_one() {
    let o = free(vec![[0.0, -50.0], [75.0, -50.0], [75.0, 50.0], [-75.0, 50.0], [-75.0, -50.0]], 0.0);
    let path = path(&o, 6.0).unwrap();
    assert!(close(&lengths(&path, 3.0), &[100.0, 150.0, 100.0, 150.0]));
    let tabs = tabs(&path, 6.0, 2.0, [140.0, 999.0, 999.0]).unwrap();
    assert_eq!(tabs.len(), 4);
    assert_eq!(count(&path, [90.0, 999.0, 999.0]), Some(4));
    let one = super::tabs(&path, 6.0, 2.0, [90.0, 999.0, 999.0]).unwrap();
    assert!(one.iter().any(|[a, b]| along(&path, (a + b) / 2.0).dist(path[0].to) < 0.01), "{one:?}");
    let cut = pieces(&path, &one);
    assert!(cut.iter().flatten().all(|m| m.to.dist(path[0].to) > 3.9) && cut.len() == 4, "{cut:?}");
}

#[test]
fn a_piece_that_tabs_cannot_hold_gets_none() {
    // Nothing is left of a narrow cutout, so nothing comes loose.
    assert_eq!((count(&rect(40.0, 12.0), [10.0; 3]), count(&circle(12.0), [5.0; 3])), (Some(0), Some(0)));
    // All tabs on the one long side of a triangle.
    let triangle = path(&free(vec![[-60.0, -20.0], [60.0, -20.0], [0.0, 40.0]], 0.0), 6.0).unwrap();
    assert_eq!((count(&triangle, FROM), count(&triangle, [80.0, 999.0, 999.0])), (None, Some(3)));
    // Two rooms joined by a neck: the tool mills a neck of 10 mm away, and two pieces come loose.
    let rooms = |neck: f64| {
        let points = vec![[-110.0, -50.0], [-10.0, -50.0], [-10.0, -neck], [10.0, -neck], [10.0, -50.0], [110.0, -50.0], [110.0, 50.0], [10.0, 50.0], [10.0, neck], [-10.0, neck], [-10.0, 50.0], [-110.0, 50.0]];
        count(&path(&free(points, 0.0), 6.0).unwrap(), [50.0, 999.0, 999.0])
    };
    assert_eq!((rooms(5.0), rooms(20.0)), (None, Some(6)));
}

/// Of a slot 10 mm wide that runs out of a wide place nothing is left, so a tab there would hold nothing.
#[test]
fn no_tab_lies_where_the_piece_does_not_reach() {
    let o = free(vec![[-130.0, -30.0], [130.0, -30.0], [130.0, -20.0], [-70.0, -20.0], [-70.0, 30.0], [-130.0, 30.0]], 0.0);
    let path = path(&o, 6.0).unwrap();
    let tabs = tabs(&path, 6.0, 2.0, [45.0, 999.0, 999.0]).unwrap();
    assert_eq!(tabs.len(), 3);
    assert!(tabs.iter().all(|[a, b]| along(&path, (a + b) / 2.0).x < 200.0 - 70.0));
}

/// The tool goes down where the cut before the tab ended and comes up where the next one began, the same way round.
#[test]
fn a_rework_cuts_the_tabs_and_nothing_else() {
    let over_the_start = free(vec![[0.0, -50.0], [75.0, -50.0], [75.0, 50.0], [-75.0, 50.0], [-75.0, -50.0]], 0.0);
    let kinds = [rect(420.0, 150.0), circle(160.0), path(&opening(300.0, 150.0, 30.0, 20.0), 6.0).unwrap(), path(&over_the_start, 6.0).unwrap()];
    for (k, path) in kinds.into_iter().enumerate() {
        let tabs = tabs(&path, 6.0, 2.0, [90.0, 999.0, 999.0]).unwrap();
        let (cut, rework) = (pieces(&path, &tabs), tab_pieces(&path, &tabs));
        assert_eq!((tabs.len(), cut.len(), rework.len()), (4, 4, 4), "{k}");
        for (i, piece) in rework.iter().enumerate() {
            let (before, behind) = (&cut[(i + 3) % 4], &cut[i]);
            let (start, end) = (piece[0].to, piece[piece.len() - 1].to);
            assert!(start.dist(before[before.len() - 1].to) < 0.01 && end.dist(behind[0].to) < 0.01, "{k}: {piece:?}");
            // The tab and the radius of the tool to both sides of it.
            assert!((length(piece) - (tabs[i][1] - tabs[i][0])).abs() < 0.01 && start.dist(end) > 7.99, "{k}: {piece:?}");
            assert!(piece[1..].iter().all(|m| path[1..].iter().any(|o| (o.centre, o.clockwise) == (m.centre, m.clockwise))), "{k}: {piece:?}");
        }
    }
}

#[test]
fn a_path_without_tabs_stays_one_piece() {
    let path = path(&opening(80.0, 40.0, 30.0, 10.0), 6.0).unwrap();
    assert_eq!(pieces(&path, &[]), [path]);
}
