use super::*;
use crate::model::routing3d::PathKind;

const WIRE: Carried = Carried { kind: RouteKind::Wire, class: Class::Control };

/// Two ducts across the plate, 400 mm apart, with nothing between them.
fn apart() -> Enclosure {
    let duct = |id, y| PanelItem { id, kind: ItemKind::Duct, y, w: 600.0, h: 40.0, d: 60.0, ..Default::default() };
    Enclosure { width: 700.0, height: 700.0, items: vec![duct(1, 100.0), duct(2, 500.0)], ..Default::default() }
}

/// A path over the plate of [`apart`] with these corners, `height` above the plate.
fn path(e: &Enclosure, id: u64, points: &[(f32, f32)], height: f32) -> RoutingPath {
    RoutingPath { id, points: points.iter().map(|&(x, y)| e.plate_point(p(x, y), height)).collect(), width: 40.0, ..Default::default() }
}

/// From above the upper duct to below the lower one.
fn way(e: &Enclosure, carried: Option<Carried>) -> Route {
    Network::new(e).route(WireEnd::at(p(100.0, 80.0)), WireEnd::at(p(100.0, 560.0)), carried, &|_, _, _| 1.0)
}

#[test]
fn a_path_joins_the_ducts_it_lies_in() {
    let mut e = apart();
    assert!(!way(&e, Some(WIRE)).via_ducts, "no way from one duct to the other");
    e.paths.push(path(&e, 9, &[(300.0, 120.0), (300.0, 520.0)], 50.0));
    let r = way(&e, Some(WIRE));
    assert!(r.via_ducts);
    assert_eq!(r.runs, vec![DuctRun { duct: 1, from: 100.0, to: 300.0 }, DuctRun { duct: 2, from: 100.0, to: 300.0 }]);
    assert_eq!(r.points, vec![p(100.0, 80.0), p(100.0, 120.0), p(300.0, 120.0), p(300.0, 520.0), p(100.0, 520.0), p(100.0, 560.0)]);
    assert!((r.plate_length - 880.0).abs() < 0.01, "{}", r.plate_length);
    // In space at half the depth of the ducts, then at the height of the path.
    assert!(r.space.contains(&[300.0, 120.0, 30.0]) && r.space.contains(&[300.0, 520.0, 50.0]), "{:?}", r.space);
    assert_eq!(way(&e, None).points, way(&apart(), None).points, "through the ducts only");
}

#[test]
fn a_path_joins_within_five_millimetres_only() {
    for (gap, joined) in [(4.0, true), (6.0, false)] {
        let mut e = apart();
        e.paths.push(path(&e, 9, &[(300.0, 140.0 + gap), (300.0, 500.0 - gap)], 50.0));
        assert_eq!(way(&e, Some(WIRE)).via_ducts, joined, "{gap} mm beside the ducts");
    }
    // Across in front of the ducts, 60 mm deep.
    let mut e = apart();
    e.paths.push(path(&e, 9, &[(300.0, 50.0), (300.0, 600.0)], 80.0));
    assert!(!way(&e, Some(WIRE)).via_ducts);
}

#[test]
fn a_path_takes_what_it_is_for() {
    let with = |change: &dyn Fn(&mut RoutingPath)| {
        let mut e = apart();
        let mut x = path(&e, 9, &[(300.0, 120.0), (300.0, 520.0)], 50.0);
        change(&mut x);
        e.paths.push(x);
        [WIRE, Carried { class: Class::Power, ..WIRE }, Carried { kind: RouteKind::Cable, ..WIRE }, Carried::TUBE].map(|c| way(&e, Some(c)).via_ducts)
    };
    assert_eq!(with(&|_| {}), [true; 4]);
    assert_eq!(with(&|x| x.closed = true), [false; 4]);
    assert_eq!(with(&|x| x.kind = PathKind::Wires), [true, true, false, false]);
    assert_eq!(with(&|x| x.kind = PathKind::Tubes), [false, false, false, true]);
    assert_eq!(with(&|x| x.classes = vec![Class::Power]), [false, true, false, false]);
}

#[test]
fn a_set_length_counts_in_the_way_and_in_the_choice() {
    let mut e = apart();
    e.paths.push(path(&e, 9, &[(300.0, 120.0), (300.0, 520.0)], 50.0));
    e.paths.push(path(&e, 10, &[(400.0, 120.0), (400.0, 520.0)], 50.0));
    assert!((way(&e, Some(WIRE)).plate_length - 880.0).abs() < 0.01);
    e.paths[0].length = 500.0;
    let r = way(&e, Some(WIRE));
    assert!((r.plate_length - 980.0).abs() < 0.01 && r.points.contains(&p(300.0, 120.0)), "100 mm more, still the shorter way: {r:?}");
    e.paths[0].length = 700.0;
    assert!(way(&e, Some(WIRE)).points.contains(&p(400.0, 120.0)), "the other path is shorter now");
}

#[test]
fn paths_run_as_drawn_and_join_each_other() {
    let mut e = apart();
    // Slanting to the middle, on from there by a second path that meets it on its way.
    e.paths.push(path(&e, 9, &[(100.0, 120.0), (400.0, 420.0)], 50.0));
    e.paths.push(path(&e, 10, &[(300.0, 300.0), (300.0, 520.0)], 50.0));
    let r = way(&e, Some(WIRE));
    assert!(r.via_ducts);
    let at = |x: f32, y: f32| r.points.iter().position(|q| q.dist(p(x, y)) < 0.1).unwrap_or_else(|| panic!("{x} {y} in {:?}", r.points));
    // No right angle put into the slanting stretch.
    assert!(r.points[at(100.0, 120.0)..=at(300.0, 320.0)].iter().all(|q| (q.x - q.y + 20.0).abs() < 0.1), "{:?}", r.points);
    assert!((r.plate_length - (40.0 + 80_000f32.sqrt() + 200.0 + 200.0 + 40.0)).abs() < 0.5, "{}", r.plate_length);
    e.paths[1].closed = true;
    assert!(!way(&e, Some(WIRE)).via_ducts);
}

#[test]
fn a_path_along_a_duct_is_left_at_either_end() {
    let mut e = apart();
    // Down, then along the lower duct inside it.
    e.paths.push(path(&e, 9, &[(500.0, 120.0), (500.0, 520.0), (50.0, 520.0)], 50.0));
    let r = way(&e, Some(WIRE));
    assert_eq!(r.runs, vec![DuctRun { duct: 1, from: 100.0, to: 500.0 }, DuctRun { duct: 2, from: 100.0, to: 500.0 }]);
    assert!((r.plate_length - (40.0 + 400.0 + 400.0 + 400.0 + 40.0)).abs() < 0.01, "{}", r.plate_length);
}

/// What lies on a path inside a duct lies in the duct: it counts for its fill, whichever way the path was drawn
/// and also when the duct is full, which must not be passed by on the path in it.
#[test]
fn a_wire_on_a_path_in_a_duct_fills_the_duct() {
    let mut corners = [(50.0, 520.0), (500.0, 520.0), (500.0, 120.0)];
    for _ in 0..2 {
        let mut e = apart();
        e.paths.push(path(&e, 9, &corners, 50.0));
        for full in [1.0, 10.0] {
            let r = Network::new(&e).route(WireEnd::at(p(20.0, 560.0)), WireEnd::at(p(100.0, 80.0)), Some(WIRE), &|duct, _, _| if duct == 2 { full } else { 1.0 });
            let runs: Vec<_> = r.runs.iter().map(|d| (d.duct, d.from.round(), d.to.round())).collect();
            assert_eq!(runs, [(2, 20.0, 500.0), (1, 100.0, 500.0)], "{corners:?}, {full}");
        }
        corners.reverse();
    }
}

#[test]
fn a_path_that_touches_no_duct_changes_no_wire() {
    let mut e = apart();
    e.items.push(PanelItem { id: 3, kind: ItemKind::Duct, x: 560.0, y: 100.0, w: 40.0, h: 440.0, d: 60.0, ..Default::default() });
    let before = way(&e, Some(WIRE));
    e.paths.push(path(&e, 9, &[(100.0, 200.0), (100.0, 400.0)], 50.0));
    assert_eq!(way(&e, Some(WIRE)), before);
}

/// The case of the plan of 2.27: 2,000 items with 100 ducts and 500 wires in one cabinet.
#[test]
fn a_large_cabinet_is_wired_in_time() {
    let duct = |id, x, y, w, h| PanelItem { id, kind: ItemKind::Duct, x, y, w, h, d: 60.0, ..Default::default() };
    let mut e = Enclosure { width: 4000.0, height: 4000.0, ..Default::default() };
    e.items.extend((0..20).map(|k| duct(k + 1, 200.0 * k as f32, 0.0, 40.0, 3900.0)));
    e.items.extend((0..80).map(|k| duct(k + 101, 0.0, 48.0 * k as f32, 3900.0, 40.0)));
    e.items.extend((0..1900).map(|k| PanelItem { id: k + 1001, kind: ItemKind::Device, x: (k % 100) as f32 * 39.0, y: (k / 100) as f32 * 200.0, w: 18.0, h: 8.0, ..Default::default() }));
    e.paths.push(path(&e, 9, &[(100.0, 20.0), (3500.0, 3700.0)], 30.0));
    let start = std::time::Instant::now();
    let net = Network::new(&e);
    let at = |k: usize, a: usize, b: usize| WireEnd::at(p((k * a % 3900) as f32, (k * b % 3900) as f32));
    let routed = (0..500).filter(|&k| net.route(at(k, 7, 13), at(k, 31, 5), Some(WIRE), &|_, _, _| 1.0).via_ducts).count();
    let took = start.elapsed();
    println!("500 wires in 100 ducts: {took:?}");
    assert_eq!(routed, 500);
    // The target is 200 ms; the test machines are slower and busy.
    assert!(took < openecraft_base::timing::limit(std::time::Duration::from_secs(2)), "{took:?}");
}

#[test]
fn the_network_is_drawn_with_its_junctions_and_the_way_of_a_wire() {
    let mut e = apart();
    let ducts: Vec<u64> = e.items.iter().map(|i| i.id).collect();
    let (lines, junctions) = Network::new(&e).drawn();
    assert!(ducts.iter().all(|d| lines.iter().any(|l| l.object == *d && !l.path)) && junctions.is_empty(), "{junctions:?}");
    let route = way(&e, Some(WIRE));
    assert!(lines.iter().all(|l| !l.path));
    let (from, to) = (e.items[0].center(), e.items[1].center());
    e.paths = vec![path(&e, 9, &[(from.x, from.y), (to.x, to.y)], 20.0)];
    let net = Network::new(&e);
    let (lines, junctions) = net.drawn();
    assert!(junctions.len() >= 2, "{junctions:?}");
    let on_path = |r: &Route| lines.iter().any(|l| l.path && l.object == 9 && net.carries(l, r));
    assert!(!on_path(&route), "over the plate, not along the path");
    let led = way(&e, Some(WIRE));
    assert!(on_path(&led));
    assert!(lines.iter().any(|l| !l.path && net.carries(l, &led)));
    // Closed, it is no part of the network.
    e.paths[0].closed = true;
    assert!(Network::new(&e).drawn().0.iter().all(|l| !l.path));
}
