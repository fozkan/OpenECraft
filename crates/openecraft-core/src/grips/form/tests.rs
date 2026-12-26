use super::*;
use crate::symbols::Anchor;

/// Drags grip `grip` of `item` to `to`.
fn pull(item: &mut FormItem, grip: Grip, to: P) {
    let g = grab(item, grip).unwrap();
    drag(item, &g, to);
}

#[test]
fn rectangles_and_images_are_resized_at_corners_and_edges() {
    let mut r = FormItem::rect(p(10.0, 10.0), p(30.0, 20.0), 0.25, false);
    assert_eq!(grips(&r).len(), 8);
    pull(&mut r, Grip::Frame(1, 1), p(40.0, 25.0));
    assert_eq!(rect(&r), Some(R::from_points(p(10.0, 10.0), p(40.0, 25.0))));
    pull(&mut r, Grip::Frame(0, -1), p(99.0, 5.0));
    assert_eq!(rect(&r), Some(R::from_points(p(10.0, 5.0), p(40.0, 25.0))));
    set_size(&mut r, 12.0, 6.0);
    assert_eq!(rect(&r), Some(R::from_points(p(10.0, 5.0), p(22.0, 11.0))));

    let mut img = FormItem::image(p(0.0, 0.0), p(20.0, 10.0), None);
    pull(&mut img, Grip::Frame(-1, 0), p(-5.0, 3.0));
    assert_eq!(rect(&img), Some(R::from_points(p(-5.0, 0.0), p(20.0, 10.0))));
}

#[test]
fn a_qr_code_stays_square() {
    let mut q = FormItem::qr(p(0.0, 0.0), 10.0, "{project}");
    assert_eq!(grips(&q).len(), 4, "corners only");
    pull(&mut q, Grip::Frame(1, 1), p(25.0, 12.0));
    assert!(matches!(q, FormItem::Qr { a, size, .. } if a == p(0.0, 0.0) && size == 25.0));
    // Its top left corner pulled in: the bottom right one stays.
    pull(&mut q, Grip::Frame(-1, -1), p(5.0, 5.0));
    assert!(matches!(q, FormItem::Qr { a, size, .. } if a == p(5.0, 5.0) && size == 20.0));
}

#[test]
fn lines_take_their_ends_and_turn_about_their_middle() {
    let mut l = FormItem::line(p(0.0, 0.0), p(10.0, 0.0), 0.35);
    pull(&mut l, Grip::Point(1), p(6.0, 8.0));
    set_length(&mut l, 5.0);
    assert!(matches!(l, FormItem::Line { a, b, .. } if a == p(0.0, 0.0) && b.dist(p(3.0, 4.0)) < 1e-4));

    let mut l = FormItem::line(p(-2.0, 0.0), p(2.0, 0.0), 0.35);
    let t = start_turn(&l).unwrap();
    turn(&mut l, &t, 90.0);
    assert!(matches!(l, FormItem::Line { a, b, .. } if a.dist(p(0.0, 2.0)) < 1e-4 && b.dist(p(0.0, -2.0)) < 1e-4));
}

#[test]
fn texts_turn_and_have_no_grips() {
    let mut t = FormItem::text(p(5.0, 5.0), "{page}", 2.0, Anchor::Left);
    assert!(grips(&t).is_empty());
    assert_eq!(turn_handle(&t), Some((p(5.0, 5.0), p(5.0, 2.0))));
    let turning = start_turn(&t).unwrap();
    turn(&mut t, &turning, -90.0);
    assert!(matches!(t, FormItem::Text { angle, pos, .. } if angle == 270.0 && pos == p(5.0, 5.0)));
    // Rectangles do not turn: the form has no angle for them.
    assert_eq!(start_turn(&FormItem::rect(p(0.0, 0.0), p(1.0, 1.0), 0.25, false)), None);
}

#[test]
fn a_filled_area_is_resized_with_its_holes() {
    let ring = |x: f32, y: f32, s: f32| vec![p(x, y), p(x + s, y), p(x, y + s)];
    let mut item = FormItem::Area { pts: ring(10.0, 10.0, 20.0), holes: vec![ring(12.0, 12.0, 4.0)], color: None, show: Default::default() };
    set_size(&mut item, 40.0, 20.0);
    let FormItem::Area { pts, holes, .. } = &item else { panic!() };
    assert_eq!(pts, &[p(10.0, 10.0), p(50.0, 10.0), p(10.0, 30.0)]);
    assert_eq!(holes[0], [p(14.0, 12.0), p(22.0, 12.0), p(14.0, 16.0)]);
}
