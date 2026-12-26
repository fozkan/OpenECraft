use super::*;
use crate::symbols::Anchor;

fn rect(a: P, b: P) -> Prim {
    Prim::Poly { pts: vec![a, p(b.x, a.y), b, p(a.x, b.y)], closed: true, fill: false, color: None, width: 0.0, dashed: false, paint: Default::default() }
}

fn pts(prim: &Prim) -> Vec<P> {
    match prim {
        Prim::Poly { pts, .. } | Prim::Path { pts, .. } => pts.clone(),
        Prim::Image { corners, .. } => corners.to_vec(),
        Prim::Line { a, b, .. } => vec![*a, *b],
        _ => Vec::new(),
    }
}

fn close(a: P, b: P) -> bool {
    a.dist(b) < 0.01
}

/// Drags grip `grip` of `prim` to `to`.
fn pull(prim: &mut Prim, grip: Grip, to: P) {
    let g = grab(prim, grip).unwrap();
    drag(prim, &g, to);
}

#[test]
fn a_rectangle_has_corner_and_edge_grips() {
    let r = rect(p(-4.0, -2.0), p(4.0, 2.0));
    assert_eq!(frame(&r), Some(Frame { r: R::from_points(p(-4.0, -2.0), p(4.0, 2.0)), angle: 0.0 }));
    let g = grips(&r);
    assert_eq!(g.len(), 8);
    assert!(g.contains(&(Grip::Frame(1, 1), p(4.0, 2.0))));
    assert!(g.contains(&(Grip::Frame(0, -1), p(0.0, -2.0))));
    // Its corners drawn the other way round give the same rectangle.
    let back = Prim::Poly { pts: vec![p(4.0, 2.0), p(-4.0, 2.0), p(-4.0, -2.0), p(4.0, -2.0)], closed: true, fill: false, color: None, width: 0.0, dashed: false, paint: Default::default() };
    assert_eq!(frame(&back).map(|f| (f.r, f.angle)), Some((R::from_points(p(-4.0, -2.0), p(4.0, 2.0)), 0.0)));
    // An open polyline or a triangle has its points as grips.
    let open = Prim::Poly { pts: pts(&r), closed: false, fill: false, color: None, width: 0.0, dashed: false, paint: Default::default() };
    assert_eq!(frame(&open), None);
    assert_eq!(grips(&open).len(), 4);
    let tri = Prim::Poly { pts: vec![p(0.0, 0.0), p(4.0, 0.0), p(2.0, 3.0)], closed: true, fill: false, color: None, width: 0.0, dashed: false, paint: Default::default() };
    assert_eq!(grips(&tri), vec![(Grip::Point(0), p(0.0, 0.0)), (Grip::Point(1), p(4.0, 0.0)), (Grip::Point(2), p(2.0, 3.0))]);
}

#[test]
fn a_corner_drag_resizes_a_rectangle_and_keeps_the_opposite_corner() {
    let mut r = rect(p(-4.0, -2.0), p(4.0, 2.0));
    pull(&mut r, Grip::Frame(1, 1), p(6.0, 5.0));
    assert_eq!(pts(&r), vec![p(-4.0, -2.0), p(6.0, -2.0), p(6.0, 5.0), p(-4.0, 5.0)]);
    // An edge middle moves its edge alone.
    pull(&mut r, Grip::Frame(-1, 0), p(-8.0, 30.0));
    assert_eq!(frame(&r).unwrap().r, R::from_points(p(-8.0, -2.0), p(6.0, 5.0)));
    // Pulled over the opposite edge it keeps a small width.
    pull(&mut r, Grip::Frame(1, 0), p(-20.0, 0.0));
    assert!((frame(&r).unwrap().r.width() - MIN_SIZE / 2.0).abs() < 1e-4);
}

#[test]
fn a_turned_rectangle_keeps_its_fixed_edges() {
    let mut r = rect(p(-4.0, -2.0), p(4.0, 2.0));
    let t = start_turn(&r).unwrap();
    assert_eq!(t.pivot, p(0.0, 0.0));
    turn(&mut r, &t, 30.0);
    let f = frame(&r).unwrap();
    assert!((f.angle - 30.0).abs() < 1e-3);
    assert!(close(f.r.min, p(-4.0, -2.0)) && close(f.r.max, p(4.0, 2.0)));
    // The right edge middle pulled out along its side: the left edge stays.
    let left = turn_about(p(0.0, 0.0), p(-4.0, 0.0), 30.0);
    let to = turn_about(p(0.0, 0.0), p(8.0, 0.0), 30.0);
    pull(&mut r, Grip::Frame(1, 0), to);
    let f = frame(&r).unwrap();
    assert!((f.r.width() - 12.0).abs() < 1e-3 && (f.r.height() - 4.0).abs() < 1e-3);
    let g = grips(&r);
    assert!(g.iter().any(|(grip, q)| *grip == Grip::Frame(-1, 0) && close(*q, left)));
    assert!(g.iter().any(|(grip, q)| *grip == Grip::Frame(1, 0) && close(*q, to)));
    // Turned on by 60° it stands upright again: a rectangle on the page's axes.
    let t = start_turn(&r).unwrap();
    turn(&mut r, &t, 60.0);
    let f = frame(&r).unwrap();
    assert_eq!(f.angle, 0.0);
    assert!((f.r.width() - 4.0).abs() < 1e-3 && (f.r.height() - 12.0).abs() < 1e-3);
}

#[test]
fn width_and_height_of_a_rectangle_and_the_length_of_a_line() {
    let mut r = rect(p(-4.0, -2.0), p(4.0, 2.0));
    set_frame_size(&mut r, 10.0, 6.0);
    assert_eq!(frame(&r).unwrap().r, R::from_points(p(-4.0, -2.0), p(6.0, 4.0)));
    // A turned rectangle keeps its middle.
    let t = start_turn(&r).unwrap();
    turn(&mut r, &t, 45.0);
    let mid = frame(&r).unwrap().r.center();
    set_frame_size(&mut r, 2.0, 2.0);
    let f = frame(&r).unwrap();
    assert!(close(f.r.center(), mid) && (f.angle - 45.0).abs() < 1e-3 && (f.r.width() - 2.0).abs() < 1e-3);

    let mut l = Prim::Line { a: p(0.0, 0.0), b: p(3.0, 4.0), dashed: false, color: None, width: 0.0 };
    set_length(&mut l, 10.0);
    assert_eq!(pts(&l), vec![p(0.0, 0.0), p(6.0, 8.0)]);
}

#[test]
fn lines_polylines_and_circles_take_their_points() {
    let mut l = Prim::Line { a: p(0.0, 0.0), b: p(4.0, 0.0), dashed: true, color: None, width: 0.0 };
    pull(&mut l, Grip::Point(0), p(-2.0, 1.0));
    pull(&mut l, Grip::Point(1), p(5.0, 3.0));
    assert_eq!(l, Prim::Line { a: p(-2.0, 1.0), b: p(5.0, 3.0), dashed: true, color: None, width: 0.0 });

    let mut poly = Prim::Path { pts: vec![p(0.0, 0.0), p(4.0, 0.0), p(2.0, 3.0)], closed: false, fill: false, color: None, width: 0.35, dashed: false, paint: Default::default() };
    pull(&mut poly, Grip::Point(2), p(2.0, 6.0));
    assert_eq!(pts(&poly)[2], p(2.0, 6.0));

    let mut c = Prim::Circle { c: p(1.0, 1.0), r: 2.0, fill: false, color: None, width: 0.0, dashed: false, paint: Default::default() };
    assert_eq!(grips(&c)[0], (Grip::Radius(0), p(3.0, 1.0)));
    pull(&mut c, Grip::Radius(3), p(1.0, -4.0));
    assert_eq!(c, Prim::Circle { c: p(1.0, 1.0), r: 5.0, fill: false, color: None, width: 0.0, dashed: false, paint: Default::default() });
    assert_eq!(turn_handle(&c), None);
    assert_eq!(grab(&c, Grip::Point(0)), None);
}

#[test]
fn an_image_keeps_its_aspect_ratio() {
    let mut img = Prim::Image { name: "logo.png".into(), data: Default::default(), corners: [p(0.0, 0.0), p(4.0, 0.0), p(4.0, 2.0), p(0.0, 2.0)] };
    let g = grips(&img);
    assert_eq!(g.len(), 4, "corners only");
    pull(&mut img, Grip::Frame(1, 1), p(8.0, 2.0));
    assert_eq!(pts(&img), vec![p(0.0, 0.0), p(8.0, 0.0), p(8.0, 4.0), p(0.0, 4.0)]);
}

#[test]
fn graphics_turn_their_points_and_texts_take_an_angle() {
    let mut l = Prim::Line { a: p(-2.0, 0.0), b: p(2.0, 0.0), dashed: false, color: None, width: 0.0 };
    let t = start_turn(&l).unwrap();
    turn(&mut l, &t, 45.0);
    // From where it was at the start, not adding up.
    turn(&mut l, &t, 90.0);
    let q = pts(&l);
    assert!(close(q[0], p(0.0, 2.0)) && close(q[1], p(0.0, -2.0)), "{q:?}");

    let mut text = Prim::Text { pos: p(1.0, 1.0), text: "A".into(), size: 2.0, anchor: Anchor::Left, angle: None, color: None, width_factor: 1.0 };
    let (pivot, base) = turn_handle(&text).unwrap();
    assert_eq!((pivot, base), (p(1.0, 1.0), p(1.0, -2.0)));
    let t = start_turn(&text).unwrap();
    turn(&mut text, &t, -90.0);
    assert!(matches!(text, Prim::Text { pos, angle: Some(a), .. } if pos == p(1.0, 1.0) && a == 270.0));
    turn(&mut text, &t, 0.0);
    assert!(matches!(text, Prim::Text { angle: None, .. }));
    assert!(grips(&text).is_empty());
}

fn open_line(pts: Vec<P>) -> Prim {
    Prim::Poly { pts, closed: false, fill: false, color: None, width: 0.0, dashed: false, paint: Default::default() }
}

#[test]
fn an_arc_runs_through_its_three_points_on_either_side() {
    for via in [p(0.0, 5.0), p(0.0, -5.0), p(3.0, 4.0), p(-3.0, -4.0)] {
        let arc = arc_through(p(-5.0, 0.0), via, p(5.0, 0.0)).unwrap();
        assert_eq!((arc[0], arc[arc.len() - 1]), (p(-5.0, 0.0), p(5.0, 0.0)));
        assert!(arc.iter().all(|q| (q.len() - 5.0).abs() < 1e-3), "{arc:?}");
        assert!(arc[1..arc.len() - 1].iter().all(|q| q.y * via.y > 0.0), "{via:?}: {arc:?}");
    }
    // More than a half circle.
    let most = arc_through(p(3.0, 4.0), p(-5.0, 0.0), p(3.0, -4.0)).unwrap();
    assert!(most.iter().any(|q| q.x < -4.9) && most.iter().all(|q| q.x < 3.01));
    assert!(arc_through(p(0.0, 0.0), p(1.0, 0.0), p(2.0, 0.0)).is_none());
    assert!(arc_through(p(0.0, 0.0), p(1.0, 1.0), p(0.0, 0.0)).is_none());
}

#[test]
fn a_half_circle_lies_on_the_side_of_the_pointer() {
    for x in [-0.1, -9.0, 0.1, 9.0] {
        let arc = half_circle(p(0.0, -2.0), p(x, 1.0), p(0.0, 2.0)).unwrap();
        assert!(close(arc[arc.len() / 2], p(2.0 * x.signum(), 0.0)), "{x}: {arc:?}");
    }
    assert!(half_circle(p(1.0, 1.0), p(3.0, 3.0), p(1.0, 1.0)).is_none());
}

#[test]
fn an_arc_has_grips_at_its_ends_and_middle_and_stays_an_arc() {
    let mut arc = open_line(half_circle(p(-2.0, 0.0), p(0.0, 1.0), p(2.0, 0.0)).unwrap());
    let at: Vec<P> = grips(&arc).into_iter().map(|(_, q)| q).collect();
    assert_eq!(at.len(), 3);
    assert!(close(at[1], p(0.0, 2.0)));
    pull(&mut arc, Grip::Point(1), p(0.0, 1.0));
    let r = p(0.0, -1.5);
    assert!(pts(&arc).iter().all(|q| (q.dist(r) - 2.5).abs() < 1e-3), "{arc:?}");
    assert_eq!(grips(&arc).len(), 3);
    // Onto the line between its ends: it stays as it was.
    let before = arc.clone();
    pull(&mut arc, Grip::Point(1), p(0.0, 0.0));
    assert_eq!(arc, before);
    // The arcs of the shipped symbols are such arcs, a polyline with corners is none.
    let main = crate::symbols::builtin("main1").unwrap();
    assert_eq!(main.prims.iter().filter(|prim| matches!(prim, Prim::Poly { .. })).map(|prim| grips(prim).len()).collect::<Vec<_>>(), [3]);
    assert_eq!(grips(&open_line(vec![p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0), p(0.0, 4.0), p(0.0, 1.0)])).len(), 5);
}
