use super::*;

fn cutout(round: bool) -> PanelItem {
    PanelItem { kind: ItemKind::Cutout, x: 10.0, y: 20.0, w: 30.0, h: if round { 30.0 } else { 15.0 }, round, ..Default::default() }
}

#[test]
fn a_cutout_is_resized_at_its_corners_and_edges() {
    let from = cutout(false);
    assert_eq!(item_grips(&from).len(), 8);
    let mut it = from.clone();
    drag_item(&mut it, &from, Grip::Frame(1, 1), p(60.0, 50.0));
    assert_eq!((it.x, it.y, it.w, it.h), (10.0, 20.0, 50.0, 30.0));
    drag_item(&mut it, &from, Grip::Frame(-1, 0), p(0.0, 99.0));
    assert_eq!((it.x, it.y, it.w, it.h), (0.0, 20.0, 40.0, 15.0));
    // Devices take the size of their part.
    assert!(item_grips(&PanelItem { kind: ItemKind::Device, w: 10.0, h: 10.0, ..Default::default() }).is_empty());
}

#[test]
fn a_round_cutout_stays_round() {
    let from = cutout(true);
    assert_eq!(item_grips(&from).len(), 4, "corners only");
    let mut it = from.clone();
    drag_item(&mut it, &from, Grip::Frame(1, 1), p(60.0, 55.0));
    assert_eq!((it.x, it.y, it.w, it.h), (10.0, 20.0, 50.0, 50.0));
}

#[test]
fn reservations_keep_their_depth_and_paths_their_height() {
    let from = Reservation { id: 1, name: "R1".into(), min: [10.0, 10.0, 5.0], max: [100.0, 50.0, 200.0], ..Default::default() };
    let mut r = from.clone();
    drag_reservation(&mut r, &from, Grip::Frame(1, -1), p(150.0, 0.0));
    assert_eq!((r.min, r.max), ([10.0, 0.0, 5.0], [150.0, 50.0, 200.0]));
    // Not thinner than 10 mm.
    drag_reservation(&mut r, &from, Grip::Frame(0, 1), p(0.0, -40.0));
    assert_eq!((r.min[1], r.max[1]), (10.0, 20.0));

    let mut path = RoutingPath { id: 2, points: vec![[0.0, 0.0, 40.0], [100.0, 0.0, 40.0]], ..Default::default() };
    assert_eq!(path_grips(&path)[1], (Grip::Point(1), p(100.0, 0.0)));
    drag_path_corner(&mut path, 1, p(100.0, 60.0));
    assert_eq!(path.points[1], [100.0, 60.0, 40.0]);
}

#[test]
fn a_hexagon_keeps_its_shape_and_a_turned_cutout_has_no_grips() {
    use crate::model::panel::{CutoutForm, CutoutShape};
    let mut from = cutout(false);
    from.set_cutout_shape(Some(CutoutShape::Hexagon));
    assert_eq!(item_grips(&from).len(), 4, "corners only");
    let mut it = from.clone();
    drag_item(&mut it, &from, Grip::Frame(1, 1), p(80.0, 80.0));
    assert!((it.w / it.h - from.w / from.h).abs() < 1e-3 && it.h > from.h);
    // The corner radius follows a cutout that gets smaller.
    let from = PanelItem { cutout: CutoutForm { radius: 7.0, ..Default::default() }, ..cutout(false) };
    let mut it = from.clone();
    drag_item(&mut it, &from, Grip::Frame(0, 1), p(0.0, 28.0));
    assert_eq!((it.h, it.cutout.radius), (8.0, 4.0));
    let turned = PanelItem { cutout: CutoutForm { angle: 30.0, ..Default::default() }, ..cutout(false) };
    assert!(item_grips(&turned).is_empty());
}
