use super::*;
use crate::model::panel::{MountingPlane, PanelItem};

fn point(x: f32, slant: bool) -> ControlPoint {
    ControlPoint { enclosure: 1, at: [x, 0.0, 0.0], on: Some(Surface::Face(Face::Plate)), slant, auto: false, joint: None }
}

fn led(key: &str, xs: &[f32], follow: Option<&str>) -> RouteControl {
    RouteControl { key: key.into(), points: xs.iter().map(|x| point(*x, false)).collect(), follow: follow.map(Into::into), ..Default::default() }
}

fn layout(controls: Vec<RouteControl>) -> Layout {
    let mut l = Layout::default();
    controls.into_iter().zip(1..).for_each(|(c, id)| l.set_control(c, id));
    l
}

fn xs(h: &Hand) -> Vec<f32> {
    h.points.iter().map(|p| p.at[0]).collect()
}

#[test]
fn routes_laid_by_hand_come_in_the_order_they_were_laid_in() {
    // -C first, then -A, which -D follows, then -B.
    let l = layout(vec![led("-C", &[1.0], None), led("-A", &[2.0], None), led("-D", &[], Some("-A")), led("-B", &[3.0], None)]);
    let h = hands(&l, &|_| true);
    let keys = ["-X", "-A", "-B", "-C", "-D"];
    let laid = |h: &BTreeMap<String, Hand>| order(&keys, h).into_iter().map(|i| keys[i]).collect::<Vec<_>>();
    assert_eq!(laid(&h), ["-C", "-A", "-D", "-B", "-X"]);
    // One that follows a younger one waits for it.
    let l = layout(vec![led("-C", &[], Some("-B")), led("-A", &[2.0], None), led("-B", &[3.0], None)]);
    assert_eq!(laid(&hands(&l, &|_| true)), ["-A", "-B", "-C", "-X", "-D"]);
}

/// A cabinet 600 x 800 x 250 with a cable duct 40 x 60 across its plate at y 300.
fn cabinet() -> Project {
    let mut prj = Project::default();
    let e = panel::new_enclosure(&mut prj, panel::ENCLOSURE_PART, "+CAB1");
    prj.layout.enclosures.push(e);
    let id = prj.new_id();
    prj.layout.enclosures[0].items.push(PanelItem { id, kind: ItemKind::Duct, face: Face::Plate, x: 20.0, y: 300.0, w: 400.0, h: 40.0, d: 60.0, ..Default::default() });
    prj
}

#[test]
fn the_first_follower_takes_over_the_points_of_a_route_that_is_gone() {
    let l = layout(vec![led("-A", &[1.0, 2.0], None), led("-B", &[9.0], Some("-A")), led("-C", &[], Some("-A")), led("-D", &[], Some("-C"))]);
    let all = hands(&l, &|_| true);
    assert_eq!((all["-B"].leader.as_deref(), all["-C"].leader.as_deref(), all["-D"].leader.as_deref()), (Some("-A"), Some("-A"), Some("-C")));
    // -A is deleted: its points lead -B, the others follow -B.
    let left = hands(&l, &|k| k != "-A");
    assert_eq!((xs(&left["-B"]), left["-B"].inherited, left["-B"].leader.clone()), (vec![1.0, 2.0], true, None));
    assert_eq!((left["-C"].leader.as_deref(), left["-D"].leader.as_deref()), (Some("-B"), Some("-C")));
    // With no points of -A left: those -B kept for it.
    let l = layout(vec![led("-B", &[9.0], Some("-A"))]);
    assert_eq!(xs(&hands(&l, &|k| k != "-A")["-B"]), vec![9.0]);
    // -C gone in the middle: -D follows the one -C followed.
    let l = layout(vec![led("-A", &[1.0], None), led("-C", &[], Some("-A")), led("-D", &[], Some("-C"))]);
    assert_eq!(hands(&l, &|k| k != "-C")["-D"].leader.as_deref(), Some("-A"));
}

#[test]
fn routes_that_follow_each_other_in_a_circle_are_led_by_their_own_points() {
    let l = layout(vec![led("-A", &[1.0], Some("-B")), led("-B", &[2.0], Some("-A"))]);
    let h = hands(&l, &|_| true);
    // One of them is let go, the other one still follows it.
    let free: Vec<&String> = h.iter().filter(|(_, h)| h.leader.is_none()).map(|(k, _)| k).collect();
    assert_eq!(free.len(), 1, "{h:?}");
}

#[test]
fn routes_are_laid_after_the_one_they_follow() {
    let l = layout(vec![led("-A", &[1.0], None), led("-B", &[], Some("-C")), led("-C", &[], Some("-A"))]);
    let h = hands(&l, &|_| true);
    let keys = ["-X", "-B", "-Y", "-C", "-A"];
    assert_eq!(order(&keys, &h).into_iter().map(|i| keys[i]).collect::<Vec<_>>(), ["-A", "-C", "-B", "-X", "-Y"]);
    // Nothing by hand: as given.
    assert_eq!(order(&keys, &BTreeMap::new()), [0, 1, 2, 3, 4]);
    // Points free in space alone are led as they always were.
    let free = RouteControl { key: "-A".into(), points: vec![ControlPoint::default()], ..Default::default() };
    assert_eq!(by_hand(&hands(&layout(vec![free]), &|_| true)).count(), 0);
}

#[test]
fn a_point_lies_in_front_of_what_is_there() {
    let mut prj = cabinet();
    let id = prj.new_id();
    prj.layout.enclosures[0].items.push(PanelItem { id, kind: ItemKind::Device, face: Face::Plate, x: 100.0, y: 100.0, w: 50.0, h: 80.0, z: 7.5, d: 90.0, ..Default::default() });
    let e = &prj.layout.enclosures[0];
    let depth = |x: f32, y: f32| rest_depth(e, Face::Plate, x, y, 2.0, 5.0);
    assert_eq!(depth(300.0, 500.0), 3.0);
    assert_eq!(depth(120.0, 140.0), 97.5 + 5.0 + 3.0);
    // On the floor of the cable duct (its base is 2 mm thick).
    assert_eq!(depth(200.0, 320.0), 2.0 + 3.0);
}

#[test]
fn a_point_lies_on_the_mounting_plate_placed_there() {
    let mut prj = cabinet();
    let id = prj.new_id();
    prj.layout.enclosures[0].items.push(PanelItem { id, kind: ItemKind::MountingPlate, face: Face::Plate, x: 100.0, y: 450.0, w: 300.0, h: 100.0, d: 2.5, ..Default::default() });
    let e = &prj.layout.enclosures[0];
    let depth = |x: f32, y: f32| rest_depth(e, Face::Plate, x, y, 2.0, 5.0);
    assert_eq!([depth(300.0, 500.0), depth(300.0, 600.0)], [2.5 + 3.0, 3.0]);
    // Half of the route lies on it at its edge.
    assert_eq!(depth(401.0, 500.0), 2.5 + 3.0);
}

#[test]
fn a_point_clicked_in_a_duct_lies_in_its_middle() {
    let prj = cabinet();
    let floor = shown_at(&prj, &point_in(&prj, [200.0, 320.0, 0.0]), 2.0).unwrap();
    let p = surface_point(&prj, 0, 2.0, floor);
    assert_eq!((p.on, p.at), (Some(Surface::Face(Face::Plate)), [201.0, 321.0, 25.0]));
    // On the outer side of a wall: a slot of it, but not where the side of the enclosure is close.
    let mut prj = prj;
    let duct = PanelItem { x: 400.0, y: 20.0, w: 40.0, h: 400.0, id: 90, ..prj.layout.enclosures[0].items[0].clone() };
    let plate = panel::point_on_face(&prj.layout.enclosures[0], Face::Plate, [prj.layout.enclosures[0].width, 0.0, 0.0])[0];
    let by_side = PanelItem { x: plate - 60.0, id: 91, ..duct.clone() };
    prj.layout.enclosures[0].items = vec![duct, by_side.clone()];
    let clicked = |x: f32| surface_point(&prj, 0, 2.0, add(panel::face_point(&prj.layout.enclosures[0], Face::Plate, [x, 200.0, 30.0]), panel::positions(&prj.layout)[0])).on;
    assert_eq!([clicked(440.0), clicked(by_side.x + 40.0)], [Some(Surface::Duct(90, 1)), Some(Surface::Face(Face::Plate))]);
    // Beside it on the plate.
    let q = shown_at(&prj, &point_in(&prj, [200.0, 500.0, 0.0]), 2.0).unwrap();
    assert_eq!(surface_point(&prj, 0, 2.0, q).at, [201.0, 501.0, 0.0]);
}

/// Beside a side of the enclosure too: the side is nearer to the cover there than the plate.
#[test]
fn a_point_clicked_on_the_cover_of_a_duct_lies_in_it() {
    let mut prj = cabinet();
    let like = prj.layout.enclosures[0].items[0].clone();
    let (w, h) = prj.layout.enclosures[0].face_size(Face::Plate);
    for [x, y, w, h] in [[0.0, 0.0, 40.0, h], [w - 40.0, 0.0, 40.0, h], [0.0, 0.0, w, 40.0], [0.0, h - 40.0, w, 40.0]] {
        let duct = PanelItem { x, y, w, h, ..like.clone() };
        prj.layout.enclosures[0].items = vec![duct.clone()];
        for share in [0.01, 0.3, 0.5, 0.7, 0.99] {
            let cover = panel::face_point(&prj.layout.enclosures[0], Face::Plate, [x + share * w, y + share * h, duct.z + duct.d]);
            let p = surface_point(&prj, 0, 2.0, add(cover, panel::positions(&prj.layout)[0]));
            let inside = p.at[0] > x && p.at[0] < x + w && p.at[1] > y && p.at[1] < y + h && p.at[2] > 5.0;
            assert!(p.on == Some(Surface::Face(Face::Plate)) && inside, "{x} {y} {share}: {p:?}");
        }
    }
}

#[test]
fn a_point_goes_with_the_duct_and_is_gone_with_it() {
    let mut prj = cabinet();
    let duct = prj.layout.enclosures[0].items[0].id;
    let p = face_marker(&prj, 0, Face::Plate, [200.0, 303.0], 6.0);
    assert_eq!(p.on, Some(Surface::Duct(duct, 0)));
    let before = shown_at(&prj, &p, 2.0).unwrap();
    prj.layout.enclosures[0].items[0].y += 50.0;
    let after = shown_at(&prj, &p, 2.0).unwrap();
    assert!((after[1] - before[1] - 50.0).abs() < 1e-3 && (after[0] - before[0]).abs() < 1e-3);
    // Between the rim and the cover, whatever height is asked for.
    let low = ControlPoint { at: [p.at[0], 0.0, 0.0], ..p };
    let (rim, _, _) = panel::duct_walls(&prj.layout.enclosures[0].items[0]);
    let plate = shown_at(&prj, &point_in(&prj, [0.0, 0.0, 0.0]), 0.0).unwrap()[2];
    assert!((shown_at(&prj, &low, 2.0).unwrap()[2] - plate + LAID_GAP - rim - 2.0).abs() < 1e-3);
    prj.layout.enclosures[0].items.clear();
    assert_eq!(shown_at(&prj, &p, 2.0), None);
}

fn point_in(prj: &Project, at: V3) -> ControlPoint {
    ControlPoint { enclosure: prj.layout.enclosures[0].id, at, on: Some(Surface::Face(Face::Plate)), ..Default::default() }
}

#[test]
fn a_point_goes_with_its_mounting_plane() {
    let mut prj = cabinet();
    let id = panel::add_plane(&mut prj, 0, MountingPlane { x: 20.0, y: 20.0, w: 300.0, h: 300.0, distance: 80.0, ..Default::default() }).unwrap();
    let e = &prj.layout.enclosures[0];
    let face = panel::plane_faces(e).into_iter().find(|f| matches!(f, Face::Plane(p, _) if *p == id)).unwrap();
    let p = ControlPoint { on: Some(Surface::Face(face)), ..point_in(&prj, [50.0, 60.0, 0.0]) };
    assert!(shown_at(&prj, &p, 2.0).is_some());
    panel::remove_plane(&mut prj.layout.enclosures[0], id);
    assert_eq!(shown_at(&prj, &p, 2.0), None);
}

#[test]
fn a_moved_point_stays_on_its_face_and_a_nudged_one_too() {
    let prj = cabinet();
    let p = point_in(&prj, [300.0, 500.0, 0.0]);
    let at = shown_at(&prj, &p, 2.0).unwrap();
    // Along the face, and off it.
    assert_eq!(moved_to(&prj, &p, [at[0] + 10.0, at[1], at[2]], 2.0).at, [310.0, 500.0, 0.0]);
    let off = moved_to(&prj, &p, [at[0], at[1], at[2] + 40.0], 2.0);
    assert!((off.at[2] - 40.0).abs() < 1e-3 && off.on == p.on);
    // To the next line of the grid, which counts from the enclosure.
    assert_eq!(nudged(&prj, &p, [-1.0, 0.0]).at, [299.0, 500.0, 0.0]);
    // In the wall of a cable duct: from slot to slot, not past its end.
    let wall = face_marker(&prj, 0, Face::Plate, [200.0, 300.0], 6.0);
    let (_, step) = panel::duct_fingers(400.0);
    assert!((nudged(&prj, &wall, [5.0, 0.0]).at[0] - wall.at[0] - step).abs() < 1e-3);
    assert!(nudged(&prj, &wall, [9999.0, 0.0]).at[0] < 400.0);
    assert!(matches!(nudged(&prj, &wall, [0.0, 5.0]).on, Some(Surface::Duct(_, 1))));
}

#[test]
fn a_place_in_space_finds_the_surface_it_lies_on() {
    let prj = cabinet();
    let e = &prj.layout.enclosures[0];
    let on = |face, v| on_surface(e, panel::face_point(e, face, v)).on;
    assert_eq!(on(Face::Plate, [300.0, 500.0, 1.0]), Some(Surface::Face(Face::Plate)));
    assert_eq!(on(Face::Left, [100.0, 500.0, 1.0]), Some(Surface::Face(Face::Left)));
    // On the side wall of the cable duct.
    assert_eq!(on(Face::Plate, [200.0, 340.0, 40.0]), Some(Surface::Duct(e.items[0].id, 1)));
}

#[test]
fn from_point_to_point_there_are_two_bends_at_most() {
    let (p, q) = ([0.0, 0.0, 0.0], [200.0, 100.0, 80.0]);
    let ways = corners(p, q, 10.0);
    assert!(ways.len() >= 6);
    for w in &ways {
        assert!(w.len() <= 2, "{w:?}");
        let line: Vec<V3> = std::iter::once(p).chain(w.iter().copied()).chain([q]).collect();
        // Every stretch along one axis.
        assert!(line.windows(2).all(|s| (0..3).filter(|&k| (s[1][k] - s[0][k]).abs() > 1e-3).count() <= 1), "{line:?}");
    }
    assert!(corners(p, [200.0, 0.0, 0.0], 10.0).contains(&Vec::new()), "straight");
    // An offset too small for two bends leans the stretch instead.
    assert!(corners(p, [200.0, 6.0, 0.0], 10.0).contains(&Vec::new()));
    assert!(!corners(p, [200.0, 60.0, 0.0], 10.0).contains(&Vec::new()));
}

#[test]
fn a_lane_stays_beside_the_route_round_its_corners() {
    let line = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 100.0, 0.0], [100.0, 100.0, 80.0]];
    for aside in [[0.0, 5.0, 0.0], [0.0, -5.0, 0.0], [0.0, 0.0, 5.0], [0.0, 5.0, 5.0]] {
        let lane = offset(&line, aside).unwrap();
        let want = length(aside);
        for s in lane.windows(2) {
            let mid = scale(add(s[0], s[1]), 0.5);
            let d = line.windows(2).map(|l| grid::dist_to_segment(mid, l[0], l[1])).fold(f32::INFINITY, f32::min);
            assert!((d - want).abs() < 0.8 * want, "{aside:?}: {d}");
            assert!((0..3).filter(|&k| (s[1][k] - s[0][k]).abs() > 1e-2).count() == 1, "{lane:?}");
        }
        for (a, b) in lane.iter().zip(&line) {
            assert!(dist(*a, *b) >= want - 1e-3);
        }
    }
    // Back in itself: there is no lane.
    assert_eq!(offset(&[[0.0; 3], [100.0, 0.0, 0.0], [10.0, 1.0, 0.0]], [0.0, 0.0, 5.0]), None);
}

#[test]
fn parts_of_a_polyline_are_measured_along_it() {
    let line = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 50.0, 0.0]];
    assert_eq!(nearest_along(&line, [98.0, 20.0, 0.0]), 120.0);
    let point = [[7.0, 752.0, 0.0]; 2];
    assert_eq!(nearest_on(&point, [251.0, 752.0, 0.0]), point[0], "seen from the front, a stretch into the depth is a point");
    assert_eq!(between(&line, 50.0, 120.0), vec![[50.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 20.0, 0.0]]);
}

#[test]
fn a_slot_lies_between_two_fingers() {
    let (finger, step) = panel::duct_fingers(400.0);
    for along in [0.0, 3.0, 199.0, 400.0] {
        let s = slot_near(400.0, along);
        let k = ((s - finger) / step).floor();
        assert!((s - k * step - finger - (step - finger) / 2.0).abs() < 1e-2 && s > 0.0 && s < 400.0, "{along}: {s}");
    }
}

#[test]
fn small_jogs_are_no_corners_of_a_route() {
    let line = [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 40.0, 0.0], [100.0, 45.0, 10.0], [100.0, 60.0, 10.0], [100.0, 65.0, 0.0], [100.0, 100.0, 0.0]];
    assert_eq!(main_corners(&line, 15.0), vec![line[0], line[1], line[6]]);
    assert_eq!(main_corners(&line, 0.01).len(), 7);
    assert!(main_corners(&[], 1.0).is_empty());
}

#[test]
fn all_faces_of_an_enclosure_have_the_same_grid() {
    let prj = cabinet();
    let e = &prj.layout.enclosures[0];
    let lines = |q: V3, k: usize| (q[k] / 2.0 - (q[k] / 2.0).round()).abs() < 1e-3;
    for face in faces(e) {
        let p = ControlPoint { on: Some(Surface::Face(face)), ..point_in(&prj, [101.3, 203.9, 7.0]) };
        let on = on_grid(&prj, p, [true; 2]);
        let q = panel::face_point(e, face, [on.at[0], on.at[1], 0.0]);
        assert!((0..3).filter(|k| lines(q, *k)).count() >= 2, "{face:?} {q:?}");
        assert!((on.at[0] - 101.3).abs() <= 1.01 && (on.at[1] - 203.9).abs() <= 1.01 && on.at[2] == 7.0);
        // On a ray only along it.
        assert_eq!(on_grid(&prj, p, [true, false]).at[1], 203.9);
    }
    // Beside the grid the first step goes to the next line (`x`: from the edge of the
    // enclosure, where the lines start).
    let edge = panel::face_point(e, Face::Plate, [0.0; 3])[0];
    let off = point_in(&prj, [321.0 - edge, 500.0, 0.0]);
    let x = |prj: &Project, by: f32| nudged(prj, &off, [by, 0.0]).at[0] + edge;
    let laid = |prj: &Project| on_grid(prj, off, [true; 2]).at[0] + edge;
    assert_eq!((x(&prj, 1.0), x(&prj, -1.0), x(&prj, 5.0)), (322.0, 320.0, 330.0));
    // Another grid holds for all routes at once; none leaves the points where they are.
    let mut prj = prj;
    prj.layout.routing.point_grid = 10.0;
    assert_eq!((laid(&prj), x(&prj, 1.0), x(&prj, -1.0)), (320.0, 330.0, 320.0));
    prj.layout.routing.point_grid = 0.0;
    assert_eq!((laid(&prj), x(&prj, 1.0)), (321.0, 322.0));
}

/// A cabinet 1600 x 700 x 400 with five cable ducts round a terminal block.
fn duct_frame() -> Project {
    let mut prj = Project::default();
    let mut e = panel::new_enclosure(&mut prj, "", "+CAB1");
    (e.width, e.height, e.depth) = (1600.0, 700.0, 400.0);
    (e.mounting_origin, e.mounting_size) = (Some([15.0, 36.0, 20.0]), Some([1570.0, 630.0]));
    let ducts = [(302.5, 348.0, 279.8, 31.0), (261.9, 217.5, 320.4, 31.0), (28.0, 523.5, 1520.0, 66.4), (256.3, 248.5, 46.2, 275.0), (582.3, 55.5, 46.2, 468.0)];
    for (n, (x, y, w, h)) in ducts.into_iter().enumerate() {
        e.items.push(PanelItem { id: 101 + n as u64, kind: ItemKind::Duct, x, y, z: 2.5, w, h, d: 83.2, ..Default::default() });
    }
    e.items.push(PanelItem { id: 200, kind: ItemKind::Device, tag: "-K1".into(), x: 315.0, y: 266.9, z: 17.5, w: 47.2, h: 72.2, d: 35.3, ..Default::default() });
    prj.layout.enclosures.push(e);
    prj
}

fn laid(ends: [V3; 2], leave: [V3; 2], straight: f32, half: f32, radius: f32, stops: &[V3]) -> (Led, f32) {
    laid_in(&duct_frame(), ends, leave, straight, half, radius, stops, None)
}

fn laid_beside(ends: [V3; 2], leave: [V3; 2], straight: f32, half: f32, radius: f32, stops: &[V3], beside: Option<&Beside>) -> (Led, f32) {
    let mut prj = duct_frame();
    if beside.is_some() {
        // Devices up to the door between the ducts.
        for (n, (x, y, w, h)) in [(80.0, 40.0, 170.0, 475.0), (310.0, 395.0, 130.0, 120.0), (482.0, 395.0, 90.0, 120.0), (310.0, 255.0, 260.0, 85.0)].into_iter().enumerate() {
            prj.layout.enclosures[0].items.push(PanelItem { id: 300 + n as u64, kind: ItemKind::Device, x, y, z: 2.5, w, h, d: 330.0, ..Default::default() });
        }
    }
    laid_in(&prj, ends, leave, straight, half, radius, stops, beside)
}

#[allow(clippy::too_many_arguments)]
fn laid_in(prj: &Project, ends: [V3; 2], leave: [V3; 2], straight: f32, half: f32, radius: f32, stops: &[V3], beside: Option<&Beside>) -> (Led, f32) {
    let rules = RoutingRules::default();
    let mut space = Space::build(prj, &[0], &panel::positions(&prj.layout), &rules);
    let req = Request { kind: RouteKind::Wire, class: Default::default(), ignore: &[200], at: ends, leave, out: [0.0; 2], straight: [0.0, straight], area: 9.6, turn: radius, half, avoid: &[] };
    space.keep_ways_out(ends[0], ends[1], &req);
    let stops: Vec<Stop> = stops.iter().enumerate().map(|(number, at)| Stop { number, at: *at, slant: false, auto: false, joint: None }).collect();
    let others: Vec<Laid> = beside.iter().map(|b| Laid { points: b.line.clone(), half: b.half }).collect();
    Laying { space: &space, req: &req, radius, rules: &rules, automatic: &rules, others: &others, ducts: None, door: [false; 2] }.best_through(ends[0], ends[1], &stops, [false; 2], beside.map_or(&[][..], std::slice::from_ref)).unwrap()
}

/// One corner without room makes the others of a cable no tighter.
#[test]
fn a_corner_keeps_as_much_of_the_bend_radius_as_it_has_room_for() {
    let prj = duct_frame();
    let space = Space::build(&prj, &[0], &panel::positions(&prj.layout), &RoutingRules::default());
    let radii = |way: &[V3]| {
        let req = Request { kind: RouteKind::Cable, class: Default::default(), ignore: &[], at: [way[0], way[way.len() - 1]], leave: [[0.0; 3]; 2], out: [0.0; 2], straight: [0.0; 2], area: 9.6, turn: 8.0, half: 1.5, avoid: &[] };
        space.bend_radii(way, 8.0, 40.0, &req)
    };
    let free = [[100.0, 100.0, 300.0], [500.0, 100.0, 300.0], [500.0, 130.0, 300.0], [800.0, 130.0, 300.0], [800.0, 400.0, 300.0]];
    assert_eq!(radii(&free), [0.0, 20.0, 8.0, 40.0, 0.0]);
    // Close round the device.
    let round = radii(&[[200.0, 295.0, 60.0], [385.0, 295.0, 60.0], [385.0, 380.0, 60.0]]);
    assert!((8.0..40.0).contains(&round[1]), "{round:?}");
}

/// From a slot to a terminal beside it: where the bend has no room for its radius behind the
/// ferrule it is bent tighter, not led past the terminal and back.
#[test]
fn a_long_wire_goes_no_long_way_round_from_its_last_point_to_its_terminal() {
    for h in 66..82 {
        let (l, radius) = laid([[15.0, 277.9, 368.0], [582.5, 367.7, 72.8]], [[0.0; 3], [0.0, 0.0, 1.0]], 15.0, 1.5, 11.8, &[[535.0, 394.0, 85.0], [587.8, 384.0, 22.5 + h as f32]]);
        assert!(!l.round && l.way.points.iter().rev().take(4).all(|q| q[1] > 367.0), "{h}: {:?}", l.way.points);
        assert!(radius >= 0.75 * 11.8 - 0.01, "{h}: {radius}");
    }
}

/// The bend before a slot takes as much of the short stretch to it as the one behind leaves.
#[test]
fn a_wire_runs_straight_through_the_duct_to_a_slot_beside_its_terminal() {
    for z in [78.0, 82.0, 87.0, 88.0, 96.0] {
        let (l, _) = laid([[294.0, 346.0, 96.0], [347.3, 367.7, 72.8]], [[0.0; 3], [0.0, 0.0, 1.0]], 0.0, 1.75, 14.0, &[[299.0, 368.0, z], [299.0, 402.0, z], [354.0, 402.0, z], [353.1, 384.0, z]]);
        assert!(l.way.points.iter().all(|q| q[1] < 402.1), "z {z}: {:?}", l.way.points);
        assert!(l.tight.is_empty() && l.missed.is_empty(), "z {z}: {l:?}");
    }
}

/// The other one begins between the devices outside of the ducts: the wire comes to it in the
/// duct, not out of that to its start and back, and stays beside it up to its own end.
#[test]
fn a_wire_joins_the_one_it_follows_in_the_duct() {
    let line = [[472.0, 446.0, 68.0], [472.0, 420.0, 68.0], [470.0, 396.0, 68.0], [536.0, 396.0, 69.0], [624.0, 396.0, 70.0], [624.0, 101.0, 70.0], [597.0, 101.0, 70.0], [467.0, 100.0, 70.0]];
    for (half, leave) in [(1.0, [0.0; 3]), (1.25, [0.0; 3]), (1.25, [0.0, 0.0, 1.0]), (1.5, [0.0, 0.0, 1.0]), (2.0, [0.0; 3])] {
        let beside = Beside { line: line.to_vec(), half, before: 0, from: None, to: None, auto: [false; 2] };
        let (l, r) = laid_beside([[68.0, 483.0, 168.0], [467.0, 100.0, 90.0]], [[0.0, 0.0, 1.0], leave], 0.0, half, 8.0 * half, &[], Some(&beside));
        let points = &l.way.points;
        assert!(l.beside && r == 8.0 * half, "{half}: {l:?}");
        let first = points.iter().position(|q| q[0] > 318.0 && q[1] > 384.0 && q[1] < 415.0).unwrap();
        assert!(points[first..].iter().all(|q| q[1] < 416.0), "{half}: {points:?}");
        assert!(points.windows(3).all(|p| angle(sub(p[1], p[0]), sub(p[2], p[1])) < 2.36), "{half}: {points:?}");
        let along = nearest_along(points, [624.0, 396.0, 70.0])..nearest_along(points, [624.0, 101.0, 70.0]);
        assert!(between(points, along.start, along.end).iter().all(|q| q[0] > 600.0), "{half}: {points:?}");
    }
}

/// A slot that goes along with a device to about the middle of two slots takes the one beside
/// the terminal, not the one a finger farther on.
#[test]
fn a_slot_between_two_goes_to_the_one_beside_the_connection_point() {
    let (len, step) = (279.8, panel::duct_fingers(279.8).1);
    let slot = |k: f32| slot_near(len, 35.6 + k * step);
    assert_eq!(slot_beside(len, 55.6, None), slot(2.0));
    assert_eq!(slot_beside(len, 55.6, Some(49.8)), slot(1.0));
    assert_eq!(slot_beside(len, 55.6, Some(62.0)), slot(2.0));
    // As near to the one as to the other.
    assert_eq!(slot_beside(len, 55.6, Some(55.0)), slot(2.0));
    // Near to a slot it stays that.
    assert_eq!(slot_beside(len, slot(2.0) - 1.0, Some(49.8)), slot(2.0));
}

/// Between two points in the same duct a wire stays in it: it does not go out through the wall
/// across from its slot and in again.
#[test]
fn a_wire_stays_in_the_duct_between_the_end_of_its_sheath_and_its_slot() {
    let bare = duct_frame();
    // A device beside the duct is nothing it has to get round.
    let mut with = duct_frame();
    with.layout.enclosures[0].items.push(PanelItem { id: 400, kind: ItemKind::Device, x: 310.0, y: 405.0, w: 130.0, h: 110.0, d: 100.0, ..Default::default() });
    for (prj, (slot, end)) in [&bare, &with].into_iter().flat_map(|prj| [(379.2, 372.5), (392.2, 382.9), (366.1, 362.1)].map(|x| (prj, x))) {
        let (l, r) = laid_in(prj, [[354.0, 400.0, 30.5], [end, 367.7, 72.8]], [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], 0.0, 1.75, 14.1, &[[slot, 384.0, 88.0]], None);
        assert!(l.missed.is_empty() && l.way.points.iter().all(|q| q[1] < 415.0), "{slot}: {l:?}");
        assert_eq!(r, 14.1, "{slot}: {l:?}");
    }
}

/// Close beside a cable duct is not in it, though its first cells reach out to there.
#[test]
fn a_way_beside_a_duct_runs_outside_of_it() {
    let prj = duct_frame();
    let space = Space::build(&prj, &[0], &panel::positions(&prj.layout), &RoutingRules::default());
    let req = Request { kind: RouteKind::Wire, class: Default::default(), ignore: &[], at: [[0.0; 3]; 2], leave: [[0.0; 3]; 2], out: [0.0; 2], straight: [0.0; 2], area: 9.6, turn: 11.8, half: 1.5, avoid: &[] };
    let outside = |y: f32| space.way_along(vec![[62.5, y, 56.1], [262.5, y, 56.1]], &req).free;
    assert_eq!([540.0, 550.0, 558.0].map(outside), [200.0; 3]);
    assert_eq!([561.0, 592.7, 624.0].map(outside), [0.0; 3]);
}

/// From a place exactly in the mouth of a slot a wire runs straight away from the cable duct, not along its wall.
#[test]
fn a_wire_runs_straight_out_of_the_mouth_of_a_slot() {
    let prj = duct_frame();
    let space = Space::build(&prj, &[0], &panel::positions(&prj.layout), &RoutingRules::default());
    let req = Request { kind: RouteKind::Wire, class: Default::default(), ignore: &[], at: [[0.0; 3]; 2], leave: [[0.0; 3]; 2], out: [0.0; 2], straight: [0.0; 2], area: 9.6, turn: 11.8, half: 1.5, avoid: &[] };
    let clear = |to: V3| space.line_clear(&[[800.0, 559.5, 70.0], to], [false; 2], &req);
    assert!(clear([800.0, 551.0, 70.0]) && clear([800.0, 500.0, 70.0]));
    assert!(!clear([900.0, 559.5, 70.0]));
}

/// To a point between the walls of a cable duct a wire runs in the duct, not close beside it to
/// where the point is.
#[test]
fn a_wire_to_a_point_in_a_duct_runs_in_the_duct() {
    let mut prj = duct_frame();
    prj.layout.enclosures[0].items.push(PanelItem { id: 200, kind: ItemKind::Device, x: 40.0, y: 331.0, z: 17.5, w: 210.0, h: 170.0, d: 136.0, ..Default::default() });
    for (x, y, z) in [(315.0, 592.7, 50.0), (250.0, 592.7, 80.0), (400.0, 580.0, 60.0)] {
        let start = [68.0, 482.7, 167.5];
        let (l, r) = laid_in(&prj, [start, [466.7, 100.0, 89.9]], [[0.0, 0.0, 1.0], [0.0; 3]], 0.0, 1.5, 11.8, &[[x, y, z]], None);
        let points = &l.way.points;
        let to = nearest_along(points, [x, y, z]);
        let beside: f32 = between(points, 0.0, to).windows(2).filter(|s| s.iter().all(|q| q[1] > 530.0 && q[1] < 559.5)).map(|s| (s[1][0] - s[0][0]).abs()).sum();
        assert!(l.missed.is_empty() && l.automatic.is_empty() && r == 11.8 && beside < 25.0, "{x} {y} {z}: {beside} {l:?}");
    }
}

/// From a point in a cable duct close to its open end a wire runs straight out of that to a
/// point behind it, not out and at once down beside the end.
#[test]
fn a_wire_runs_straight_out_of_the_end_of_a_duct() {
    let stops = [[304.0, 592.0, 60.0], [70.0, 592.0, 60.0], [4.0, 660.0, 80.0], [4.0, 660.0, 330.0]];
    let (l, _) = laid([[304.0, 396.0, 60.0], [110.0, 660.0, 330.0]], [[0.0; 3]; 2], 0.0, 1.5, 11.8, &stops);
    let bend = l.way.points.iter().find(|q| q[0] < 70.0).unwrap();
    assert!((bend[0] - 4.0).abs() < 0.1 && (bend[1] - 592.0).abs() < 0.1, "{:?}", l.way.points);
}

/// A route that begins on the lane already, with no room to join it farther on, has no way to
/// it that could bend.
#[test]
fn a_way_onto_a_lane_from_its_own_start_needs_no_bend() {
    let prj = duct_frame();
    let rules = RoutingRules::default();
    let space = Space::build(&prj, &[0], &panel::positions(&prj.layout), &rules);
    let (start, end) = ([1000.0, 300.0, 200.0], [1040.0, 300.0, 200.0]);
    let req = Request { kind: RouteKind::Wire, class: Default::default(), ignore: &[], at: [start, end], leave: [[0.0; 3]; 2], out: [0.0; 2], straight: [0.0; 2], area: 9.6, turn: 11.8, half: 1.5, avoid: &[] };
    let laying = Laying { space: &space, req: &req, radius: 11.8, rules: &rules, automatic: &rules, others: &[], ducts: None, door: [false; 2] };
    for i in [0, 1] {
        assert!(laying.join(i, start, (false, false, false, false), &[start, end], 0.0).is_none_or(|w| w.2 == 0.0));
    }
}

/// A step too short for two bends is left out where the way stays in the cable ducts, not where it would run across the
/// mounting plate beside them.
#[test]
fn a_step_down_into_a_cable_duct_is_kept() {
    // Ducts from x 25 to 65 and from y 735 to 775.
    let within = |line: &[V3]| line.windows(2).filter(|s| s.iter().all(|q| q[0] < 65.0) || s.iter().all(|q| q[1] > 735.0)).map(|s| dist(s[0], s[1])).sum::<f32>();
    let down = vec![[15.0, 702.0, 50.0], [45.0, 702.0, 50.0], [45.0, 755.0, 50.0], [363.0, 755.0, 50.0], [363.0, 640.0, 50.0]];
    assert_eq!(unjogged(down.clone(), 60.0, [true; 2], &within), down);
    let aside = vec![[45.0, 100.0, 50.0], [45.0, 755.0, 50.0], [200.0, 755.0, 50.0], [200.0, 745.0, 50.0], [363.0, 745.0, 50.0], [363.0, 640.0, 50.0]];
    assert_eq!(unjogged(aside, 60.0, [true; 2], &within), vec![[45.0, 100.0, 50.0], [45.0, 755.0, 50.0], [363.0, 755.0, 50.0], [363.0, 640.0, 50.0]]);
}

/// Clicked on another route with one place only, the automatic routing lays both of its ends; without a place none.
#[test]
fn an_end_beside_another_route_without_a_place_is_laid_as_the_one_with_a_place() {
    let lead = Laid { points: vec![[0.0; 3], [500.0, 0.0, 0.0]], half: 5.0 };
    let auto = |joint: Option<Joint>, end: bool| {
        let points: Vec<ControlPoint> = joint.map(|j| ControlPoint { joint: Some(j), auto: j == Joint::From && end, ..point(100.0, false) }).into_iter().collect();
        let mut stops: Vec<Stop> = points.iter().map(|p| Stop { number: 0, at: p.at, slant: false, auto: p.auto, joint: p.joint }).collect();
        let hand = Hand { points, leader: Some("-W1".into()), auto_end: joint == Some(Joint::To) && end, ..Default::default() };
        Beside::of(&lead, &hand, 0, &mut stops, [true; 2]).unwrap().auto
    };
    for joint in [Joint::From, Joint::To] {
        assert_eq!((auto(Some(joint), true), auto(Some(joint), false)), ([true; 2], [false; 2]), "{joint:?}");
    }
    assert_eq!(auto(None, true), [false; 2]);
}

/// Two routes that come together right in front of the hinge only go over it side by side all the same.
#[test]
fn a_lane_is_taken_however_short_it_is_in_front_of_the_hinge() {
    let lanes = Lanes(vec![(0, vec![[44.0, 295.0, 0.0], [44.0, 753.5, 0.0], [32.0, 753.5, 0.0]], 1.0, 0.0)]);
    let to_the_hinge = |x: f32| [[40.5, 753.5, 0.0], [x, 753.5, 0.0]];
    assert!(!lanes.clear(0, &to_the_hinge(32.0), 1.0, 0.0));
    // Past it for a moment within the door: that is no lane.
    assert!(lanes.clear(0, &to_the_hinge(36.0), 1.0, 0.0));
}

/// Open to the automatic routing are the ways before the first and behind the last point and those between
/// two stretches beside other routes; not those between two points set by hand or beside a route.
#[test]
fn the_ways_no_point_or_route_leads_are_open() {
    let point = |auto: bool, joint: Option<Joint>| ControlPoint { auto, joint, ..Default::default() };
    let open = |h: &Hand| (0..=h.points.len()).map(|n| h.is_open(n)).collect::<Vec<_>>();
    let set = Hand { points: vec![point(true, None), point(true, None)], auto_end: true, ..Default::default() };
    assert_eq!(open(&set), [true, false, true]);
    assert_eq!(open(&Hand { points: vec![point(false, None)], ..Default::default() }), [false, false]);
    let (from, to) = (Some(Joint::From), Some(Joint::To));
    let leader = Some("-W1".to_string());
    assert_eq!(open(&Hand { leader: leader.clone(), auto_end: true, ..Default::default() }), [false]);
    let twice = Hand { points: vec![point(true, from), point(false, to), point(true, from), point(false, to)], leader: leader.clone(), auto_end: true, ..Default::default() };
    assert_eq!(open(&twice), [true, false, true, false, true]);
    // Left open where it follows on to its end, or from its beginning.
    assert_eq!(open(&Hand { points: vec![point(true, from)], leader: leader.clone(), auto_end: true, ..Default::default() }), [true, false]);
    assert_eq!(open(&Hand { points: vec![point(true, to)], leader, auto_end: true, ..Default::default() }), [false, true]);
}

/// Two stretches beside other routes among four points of its own: the one a stretch runs past is gone.
#[test]
fn own_points_stay_before_between_and_after_the_stretches_beside_others() {
    let at = |x: f32, joint: Option<Joint>| (ControlPoint { joint, ..point(x, false) }, [x, 0.0, 0.0]);
    let own = [at(100.0, None), at(300.0, None), at(500.0, None), at(900.0, None)];
    let joints = [at(200.0, Some(Joint::From)), at(400.0, Some(Joint::To)), at(600.0, Some(Joint::From)), at(800.0, Some(Joint::To))];
    let order = |own: &[(ControlPoint, V3)], joints: &[(ControlPoint, V3)]| in_one_way([[0.0; 3], [1000.0, 0.0, 0.0]], own, joints).iter().map(|p| p.at[0]).collect::<Vec<_>>();
    assert_eq!(order(&own, &joints), [100.0, 200.0, 400.0, 500.0, 600.0, 800.0, 900.0]);
    // From a place on, and up to one.
    assert_eq!(order(&own, &joints[..1]), [100.0, 200.0]);
    assert_eq!(order(&own, &joints[1..2]), [400.0, 500.0, 900.0]);
    // At the same place it stays.
    assert_eq!(order(&[at(200.0, None), at(400.0, None)], &joints[..2]), [200.0, 200.0, 400.0, 400.0]);
}

#[test]
fn a_lane_beside_a_slanted_one_on_the_door_is_taken_too() {
    let (from, to) = ([0.0, 0.0, 0.0], [300.0, 150.0, 0.0]);
    let side = norm([-150.0, 300.0, 0.0]);
    let beside = |by: f32| [add(from, scale(side, by)), add(to, scale(side, by))];
    let lanes = Lanes(vec![(0, vec![from, to], 1.5, 0.0)]);
    for by in [0.0, 2.0, -3.5] {
        assert!(!lanes.clear(0, &beside(by), 1.5, 0.0), "{by}");
    }
    assert!(lanes.clear(0, &beside(4.0), 1.5, 0.0) && lanes.clear(0, &beside(-4.0), 1.5, 0.0));
    // One that only crosses it.
    assert!(lanes.clear(0, &[[0.0, 150.0, 0.0], [300.0, 0.0, 0.0]], 1.5, 0.0));
}

/// Told to have no room for a bend is only what has none, the same at the start of a wire as at its end.
#[test]
fn a_bend_beside_the_start_of_a_wire_needs_no_more_room_than_one_at_its_end() {
    let way = [[300.0, 100.0, 300.0], [330.0, 100.0, 300.0], [330.0, 100.0, 150.0]];
    let leave = |i: usize| if i == 0 { [1.0, 0.0, 0.0] } else { [0.0; 3] };
    for turned in [false, true] {
        let order = if turned { [2, 0] } else { [0, 2] };
        for (radius, tight) in [(20.0, false), (32.0, true)] {
            let prj = duct_frame();
            let rules = RoutingRules::default();
            let space = Space::build(&prj, &[0], &panel::positions(&prj.layout), &rules);
            let straight = order.map(|i| if i == 0 { 20.0 } else { 0.0 });
            let req = Request { kind: RouteKind::Wire, class: Default::default(), ignore: &[], at: order.map(|i| way[i]), leave: order.map(leave), out: [0.0; 2], straight, area: 9.6, turn: radius, half: 2.45, avoid: &[] };
            let stop = Stop { number: 0, at: way[1], slant: true, auto: false, joint: None };
            let (l, _) = Laying { space: &space, req: &req, radius, rules: &rules, automatic: &rules, others: &[], ducts: None, door: [false; 2] }.best_through(req.at[0], req.at[1], &[stop], [true, false], &[]).unwrap();
            assert_eq!((l.tight.is_empty(), l.way.points.len()), (!tight, 3), "{turned} {radius}: {l:?}");
        }
    }
}

/// A wire led aslant through a cable duct right under its terminal, another duct above that: it runs straight from
/// point to point whichever end it begins at, not round the terminal for the straight piece out of its first end.
#[test]
fn a_slanted_wire_runs_the_same_way_from_either_end() {
    let mut prj = duct_frame();
    let item = |id: u64, kind: ItemKind, z: f32, [x, y, w, h, d]: [f32; 5]| PanelItem { id, kind, x, y, z, w, h, d, ..Default::default() };
    let e = &mut prj.layout.enclosures[0];
    (e.mounting_origin, e.mounting_size) = (None, None);
    let ducts = [(3, 300.0), (4, 170.0)].map(|(id, y)| item(id, ItemKind::Duct, 0.0, [100.0, y, 300.0, 40.0, 80.0]));
    e.items = ducts.into_iter().chain([item(23, ItemKind::Device, 15.0, [130.0, 220.0, 50.0, 70.0, 35.0])]).collect();
    let way = [[155.0, 285.0, 50.0], [150.0, 300.0, 80.0], [150.0, 340.0, 40.0], [155.0, 370.0, 60.0]];
    let rules = RoutingRules::default();
    let space = Space::build(&prj, &[0], &panel::positions(&prj.layout), &rules);
    for order in [[0, 1, 2, 3], [3, 2, 1, 0]] {
        let leave = |i: usize| if i == 0 { [0.0, 0.0, 1.0] } else { [0.0, -1.0, 0.0] };
        let req = Request { kind: RouteKind::Wire, class: Default::default(), ignore: &[23], at: [way[order[0]], way[order[3]]], leave: [leave(order[0]), leave(order[3])], out: [0.0; 2], straight: [15.0; 2], area: 9.6, turn: 14.0, half: 1.75, avoid: &[] };
        let stops = [1, 2].map(|k| Stop { number: k - 1, at: way[order[k]], slant: true, auto: false, joint: None });
        let (l, radius) = Laying { space: &space, req: &req, radius: 14.0, rules: &rules, automatic: &rules, others: &[], ducts: None, door: [false; 2] }.best_through(req.at[0], req.at[1], &stops, [true, false], &[]).unwrap();
        assert_eq!((radius, l.way.points), (14.0, order.map(|i| way[i]).to_vec()), "{order:?}");
    }
}
