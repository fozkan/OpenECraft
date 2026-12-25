//! Cables and wires on the door: they are led there as in the cabinet.

use openecraft_core::analysis::{Analysis, QueryDb};
use openecraft_core::model::connection::ConnectionKey;
use openecraft_core::model::line::Core;
use openecraft_core::model::routing3d::{ControlPoint, Joint, Surface};
use openecraft_core::model::{Cable, Project};
use openecraft_core::panel::{self, doors, Face, ItemKind, PanelItem};
use openecraft_core::parts::vec3::{dist, V3};
use openecraft_core::routing3d::{grid, manual, RoutedItem};
use openecraft_core::sample::demo_project;

const CABLE: &str = "-W9";
/// Wires of the demo from a push button on the door to the cabinet.
const LEAD: &str = "-S3:14|-Q1:21";
const OTHER: &str = "-S3:13|-K1:13";

/// The demo with the connections between two of its devices in a cable.
fn with_cable(from: &str, to: &str) -> Project {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let tag = |p: openecraft_core::netlist::PinRef| prj.pages[p.page].symbols[p.sym].tag.to_string();
    let pin = |p: openecraft_core::netlist::PinRef| (prj.pages[p.page].symbols[p.sym].id, p.pin);
    let keys: Vec<ConnectionKey> = an.connections.iter().filter(|c| [tag(c.a), tag(c.b)] == [from, to] || [tag(c.b), tag(c.a)] == [from, to]).map(|c| ConnectionKey::new(pin(c.a), pin(c.b))).collect();
    assert!(!keys.is_empty(), "no connection {from} – {to}");
    let names = ["BN", "BU", "BK", "GY"];
    let core_rows = keys.into_iter().zip(names).enumerate().map(|(n, (key, name))| Core { id: 987_001 + n as u64, name: name.into(), connection: Some(key), ..Default::default() }).collect();
    prj.cables.push(Cable { id: 987_000, tag: CABLE.into(), cores: names.join(" "), cross_section: "0.75 mm²".into(), core_rows, ..Default::default() });
    prj
}

fn door(prj: &Project, x: f32, y: f32) -> ControlPoint {
    ControlPoint { enclosure: prj.layout.enclosures[0].id, at: [x, y, 0.0], on: Some(Surface::Face(Face::Door)), slant: false, joint: None }
}

fn lay(prj: &mut Project, key: &str, points: Vec<ControlPoint>) -> Analysis {
    let an = Analysis::build(prj);
    manual::lay(prj, &an.routing, key, points, false).unwrap();
    Analysis::build(prj)
}

fn way(prj: &Project, it: &RoutedItem) -> Vec<V3> {
    it.ways(&prj.layout, &panel::positions(&prj.layout)).into_iter().flat_map(|w| w.points).collect()
}

/// What of its way lies on the door.
fn on_door(prj: &Project, it: &RoutedItem) -> Vec<V3> {
    it.ways(&prj.layout, &panel::positions(&prj.layout)).into_iter().filter(|w| w.door.is_some()).flat_map(|w| w.points).collect()
}

fn off(way: &[V3], q: V3) -> f32 {
    way.windows(2).map(|s| grid::dist_to_segment(q, s[0], s[1])).fold(f32::INFINITY, f32::min)
}

fn passes_its_points(prj: &Project, it: &RoutedItem, count: usize) {
    assert!(it.control_error.is_none() && it.missed.is_empty(), "{:?}", it.control_error);
    assert_eq!(it.controls.len(), count);
    let way = way(prj, it);
    // (Seen from the front: how deep it lies on the door the points do not say.)
    let flat = |q: &V3| [q[0], q[1], 0.0];
    let seen: Vec<V3> = way.iter().map(flat).collect();
    assert!(it.controls.iter().all(|q| off(&seen, flat(q)) < 0.6), "{:?} {way:?}", it.controls);
}

fn duct(prj: &Project, of: impl Fn(&PanelItem) -> bool) -> &PanelItem {
    prj.layout.enclosures[0].items.iter().find(|i| i.kind == ItemKind::Duct && i.face == Face::Door && of(i)).unwrap()
}

#[test]
fn a_cable_runs_along_the_door_and_over_its_hinge() {
    let prj = with_cable("-K1", "-P1");
    let an = Analysis::build(&prj);
    let it = an.routing.item(CABLE).unwrap();
    assert!(it.routed(), "{:?}", it.status);
    let e = &prj.layout.enclosures[0];
    let along = on_door(&prj, it);
    let device = e.items.iter().find(|i| i.tag == "-P1").unwrap();
    let ends = it.whole_ends(&prj.layout, &panel::positions(&prj.layout)).unwrap();
    let at = usize::from(it.ends[1].tag == "-P1");
    assert!((device.x - 5.0..=device.x + device.w + 5.0).contains(&ends[at][0]), "it ends at the device: {ends:?}");
    // From the hinge on it runs in the cabinet, and nowhere through its air to the device.
    assert!(along.len() > 2 && along.iter().any(|q| q[0] <= panel::HINGE_RADIUS + 0.1), "{along:?}");
    let inside = if at == 1 { it.points[it.points.len() - 1] } else { it.points[0] };
    assert!(inside[0] < e.width / 4.0, "behind the hinge: {inside:?}");
    assert!(it.length > grid::length(&it.points) + grid::length(&along), "with its way there");
    // It fills the cable ducts there as the wires do.
    let fill = |an: &Analysis| an.duct_fill.iter().filter(|f| e.item(f.duct).is_some_and(|i| i.face == Face::Door)).map(|f| f.percent).fold(0.0, f32::max);
    let runs = openecraft_core::routing3d::duct_contents(&prj, &an.routing);
    assert!(runs.iter().any(|r| r.runs.iter().any(|r| e.item(r.duct).is_some_and(|d| d.face == Face::Door))));
    assert!(fill(&an) > 0.0);
}

#[test]
fn a_cable_and_a_wire_are_led_through_points_on_the_door() {
    for key in [CABLE, LEAD] {
        let mut prj = with_cable("-K1", "-P1");
        let points = [door(&prj, 120.0, 520.0), door(&prj, 300.0, 600.0)];
        let last = Analysis::build(&prj).routing.item(key).unwrap().ends[1].tag == "-P1";
        let points = if last { points.to_vec() } else { vec![points[1], points[0]] };
        let an = lay(&mut prj, key, points);
        let it = an.routing.item(key).unwrap();
        passes_its_points(&prj, it, 2);
        // One more where it runs between them goes there, on the door.
        let at = manual::shown_at(&prj, &door(&prj, 120.0, 560.0), 0.0).unwrap();
        let n = manual::insert_near(&mut prj, &an.routing, key, at).unwrap();
        let c = manual::control(&prj.layout, key).unwrap();
        assert!(n == 1 && c.points.len() == 3 && c.points[1].on_door(), "{key}: {n} {:?}", c.points);
        let an = Analysis::build(&prj);
        passes_its_points(&prj, an.routing.item(key).unwrap(), 3);
        // Moved it stays on the door.
        manual::insert_near(&mut prj, &an.routing, key, at).unwrap();
        openecraft_core::routing3d::move_control(&mut prj, key, 1, [200.0, 400.0, at[2]]).unwrap();
        assert!(manual::control(&prj.layout, key).unwrap().points[1].on_door());
    }
}

#[test]
fn the_way_between_two_points_on_the_door_does_not_turn_back() {
    let e = demo_project().layout.enclosures[0].clone();
    let p = openecraft_core::geom::p;
    let r = panel::route_door_through(&e, p(400.0, 200.0), true, &[(p(300.0, 600.0), false), (p(300.0, 640.0), false), (p(200.0, 500.0), false)], 0.0);
    for w in r.points.windows(3) {
        let (a, b) = ((w[1].x - w[0].x, w[1].y - w[0].y), (w[2].x - w[1].x, w[2].y - w[1].y));
        assert!(a.0 * b.0 + a.1 * b.1 > -0.1, "{:?}", r.points);
    }
}

#[test]
fn points_a_little_off_a_line_make_no_hook_on_the_door() {
    let e = demo_project().layout.enclosures[0].clone();
    let p = openecraft_core::geom::p;
    let way = |points: &[(f32, f32)]| {
        let through: Vec<_> = points.iter().map(|q| (p(q.0, q.1), false)).collect();
        panel::route_door_through(&e, p(300.0, 140.0), true, &through, 9.5).points
    };
    // Where two cable ducts meet: the second point a few millimetres higher and aside, or the
    // third one back by them.
    for corner in [&[(150.0, 190.0), (56.0, 186.0), (50.0, 400.0)], &[(150.0, 190.0), (50.0, 190.0), (54.0, 400.0)], &[(150.0, 190.0), (47.0, 194.0), (50.0, 400.0)]] {
        let line = way(corner);
        assert!(corner.iter().all(|q| line.contains(&p(q.0, q.1))), "{line:?}");
        // Right along the one, then down along the other: nowhere up or back to the right.
        let corner = line.iter().position(|q| *q == p(150.0, 190.0)).unwrap();
        assert!(line[corner..].windows(2).all(|s| s[1].x <= s[0].x + 4.1 && s[1].y >= s[0].y - 4.1), "{line:?}");
        let hooks = line.windows(4).filter(|w| (w[1].x - w[2].x).hypot(w[1].y - w[2].y) < 19.0 && (w[1].x - w[0].x) * (w[3].x - w[2].x) + (w[1].y - w[0].y) * (w[3].y - w[2].y) < 0.0);
        assert_eq!(hooks.count(), 0, "{line:?}");
    }
    // With room for the bends it stays in right angles.
    let line = way(&[(150.0, 190.0), (50.0, 230.0), (120.0, 400.0)]);
    assert!(line.windows(2).all(|s| (s[0].x - s[1].x).abs() < 0.1 || (s[0].y - s[1].y).abs() < 0.1), "{line:?}");
}

#[test]
fn what_follows_on_the_door_runs_beside_it() {
    for (leader, key) in [(LEAD, OTHER), (LEAD, CABLE), (CABLE, OTHER)] {
        let mut prj = with_cable("-K1", "-P1");
        let points = vec![door(&prj, 300.0, 560.0), door(&prj, 120.0, 560.0)];
        let last = Analysis::build(&prj).routing.item(leader).unwrap().ends[1].tag == "-P1";
        let an = lay(&mut prj, leader, if last { points.into_iter().rev().collect() } else { points });
        manual::follow(&mut prj, &an.routing, &an.wiring, key, leader).unwrap();
        let an = Analysis::build(&prj);
        let [a, b] = [leader, key].map(|k| an.routing.item(k).unwrap());
        let middle = manual::shown_at(&prj, &door(&prj, 200.0, 560.0), 0.0).unwrap();
        let level = |it: &RoutedItem| on_door(&prj, it).windows(2).filter(|s| (s[0][1] - s[1][1]).abs() < 0.1 && s[0][0].min(s[1][0]) < 200.0 && s[0][0].max(s[1][0]) > 200.0).map(|s| s[0][1]).min_by(|a, b| (a - middle[1]).abs().total_cmp(&(b - middle[1]).abs())).unwrap();
        let apart = (level(a) - level(b)).abs();
        let touch = (a.diameter + b.diameter) / 2.0;
        assert!(apart > touch - 0.1 && apart < touch + 12.0, "{key} beside {leader}: {apart} mm, {touch}");
        // Let go it keeps its way on the door as points of its own.
        let was = on_door(&prj, b);
        assert!(manual::settle(&mut prj, &an.routing, key));
        let c = manual::control(&prj.layout, key).unwrap();
        assert!(c.follow.is_none() && c.points.iter().any(|p| p.on_door()), "{key}: {:?}", c.points);
        let an = Analysis::build(&prj);
        let now = on_door(&prj, an.routing.item(key).unwrap());
        // (Without the corners close to its end it may lean over a small offset there.)
        assert!(now.iter().all(|q| off(&was, *q) < 8.0), "{key}: {was:?} {now:?}");
    }
}

/// The screws of a push button are on its rear: what ends there comes to them from behind, not
/// through its housing.
#[test]
fn a_way_to_the_rear_of_a_door_device_runs_behind_it() {
    let prj = with_cable("-K1", "-P1");
    let an = Analysis::build(&prj);
    let e = &prj.layout.enclosures[0];
    let origin = panel::positions(&prj.layout)[0];
    let mut seen = 0;
    for it in an.routing.items.iter().filter(|it| it.routed()) {
        let along: Vec<V3> = on_door(&prj, it).iter().map(|q| std::array::from_fn(|k| q[k] - origin[k])).collect();
        for i in e.items.iter().filter(|i| i.kind == ItemKind::Device && i.face == Face::Door && it.ends.iter().any(|x| x.tag.split(':').next() == Some(i.tag.as_str()))) {
            let (lo, hi) = panel::item_box(e, i);
            for s in along.windows(2) {
                let n = dist(s[0], s[1]).ceil().max(1.0);
                for t in 0..=n as usize {
                    let q: V3 = std::array::from_fn(|k| s[0][k] + (s[1][k] - s[0][k]) * t as f32 / n);
                    assert!(!(0..3).all(|k| q[k] > lo[k] + 1.0 && q[k] < hi[k] - 1.0), "{} through {}: {along:?} {lo:?} {hi:?}", it.key, i.tag);
                }
            }
            seen += 1;
        }
    }
    assert!(seen > 10, "{seen}");
}

#[test]
fn what_follows_on_the_door_keeps_clear_of_the_other_devices() {
    let mut prj = with_cable("-K1", "-P1");
    // Along the upper cable duct of the door and down beside the hinge.
    let points = vec![door(&prj, 255.0, 190.0), door(&prj, 50.0, 190.0), door(&prj, 50.0, 400.0)];
    let mut an = lay(&mut prj, LEAD, points);
    let keys: Vec<String> = an.routing.items.iter().filter(|it| it.key != LEAD && !on_door(&prj, it).is_empty()).map(|it| it.key.clone()).collect();
    assert!(keys.len() > 8 && keys.iter().any(|k| k == CABLE), "{keys:?}");
    for key in &keys {
        manual::follow(&mut prj, &an.routing, &an.wiring, key, LEAD).unwrap();
    }
    let alone = an.routing.items.iter().map(|it| (it.key.clone(), it.length)).collect::<std::collections::BTreeMap<_, _>>();
    an = Analysis::build(&prj);
    let e = &prj.layout.enclosures[0];
    let origin = panel::positions(&prj.layout)[0];
    for key in &keys {
        let it = an.routing.item(key).unwrap();
        let along: Vec<V3> = on_door(&prj, it).iter().map(|q| [q[0] - origin[0], q[1] - origin[1], 0.0]).collect();
        let own = |i: &PanelItem| it.ends.iter().any(|x| x.tag == i.tag || x.tag.starts_with(&format!("{}:", i.tag)));
        for i in e.items.iter().filter(|i| i.kind == ItemKind::Device && i.face == Face::Door && !own(i)) {
            let through = |s: &[V3]| s[0][0].min(s[1][0]) < i.x + i.w && s[0][0].max(s[1][0]) > i.x && s[0][1].min(s[1][1]) < i.y + i.h && s[0][1].max(s[1][1]) > i.y;
            assert!(!along.windows(2).any(through), "{key} through {}: {along:?}", i.tag);
        }
    }
    // In the cable duct with it, whatever their number.
    let duct = duct(&prj, |i| i.w > i.h && (i.y..i.y + i.h).contains(&190.0));
    for key in keys.iter().filter(|k| !["-P1:X2|-P2:X2", "-S2:12|-S3:13", "-S1:12|-S2:11"].contains(&k.as_str())) {
        let along: Vec<V3> = on_door(&prj, an.routing.item(key).unwrap()).iter().map(|q| [q[0] - origin[0], q[1] - origin[1], 0.0]).collect();
        let level = along.windows(2).filter(|s| (s[0][1] - s[1][1]).abs() < 0.1 && s[0][0].min(s[1][0]) < 150.0 && s[0][0].max(s[1][0]) > 150.0).map(|s| s[0][1]).next();
        assert!(level.is_some_and(|y| y > duct.y && y < duct.y + duct.h), "{key}: {along:?}");
    }
    // Between two devices that come to it at the same place there is nothing to follow.
    let jumper = "-P1:X2|-P2:X2";
    let l = an.routing.item(jumper).unwrap().length;
    assert!(l < 1.5 * alone[jumper], "{l} {}", alone[jumper]);
}

/// In a row of devices with one between it and the route it goes over to it goes round that one.
#[test]
fn what_follows_on_the_door_goes_round_a_device_in_its_row() {
    let mut prj = (openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == "mounting_planes").unwrap().build)();
    let (key, leader) = ("-S2:13|-K1:13", "-P1:X2|-P2:X2");
    let an = Analysis::build(&prj);
    let lead = on_door(&prj, an.routing.item(leader).unwrap());
    let middle = std::array::from_fn(|k| (lead[0][k] + lead[lead.len() - 1][k]) / 2.0);
    manual::follow(&mut prj, &an.routing, &an.wiring, key, leader).unwrap();
    let place = manual::joint_at(&prj, &an.routing, leader, middle).unwrap();
    manual::join(&mut prj, &an.routing, key, Joint::From, Some(place), 0).unwrap();
    let an = Analysis::build(&prj);
    let it = an.routing.item(key).unwrap();
    let origin = panel::positions(&prj.layout)[it.ends.iter().find(|e| e.door.is_some()).unwrap().enclosure.unwrap()];
    let along: Vec<V3> = on_door(&prj, it).iter().map(|q| [q[0] - origin[0], q[1] - origin[1], 0.0]).collect();
    for i in prj.layout.enclosures.iter().flat_map(|e| &e.items).filter(|i| i.kind == ItemKind::Device && i.face == Face::Door && !it.ends.iter().any(|x| x.tag.split(':').next() == Some(i.tag.as_str()))) {
        let through = |s: &[V3]| s[0][0].min(s[1][0]) < i.x + i.w && s[0][0].max(s[1][0]) > i.x && s[0][1].min(s[1][1]) < i.y + i.h && s[0][1].max(s[1][1]) > i.y;
        assert!(!along.windows(2).any(through), "through {}: {along:?}", i.tag);
    }
}

/// Beside a wire that stays on the door there is nothing to follow in the cabinet: that is no
/// lack of room. A wire that does not come to the door is laid on its own and says so.
#[test]
fn what_follows_a_wire_that_stays_on_the_door_has_room_beside_it() {
    let base = (openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == "mounting_planes").unwrap().build)();
    let leader = "-S1:12|-S2:13";
    let mut cache = QueryDb::default();
    let an = cache.analyse(&base);
    let length_alone = |key: &str| an.routing.item(key).unwrap().length;
    let told = |key: &str| {
        let mut prj = base.clone();
        manual::follow(&mut prj, &an.routing, &an.wiring, key, leader).unwrap();
        // Until the whole routing is done: with the other route where it lies.
        let interim = cache.clone().analyse_kept(&prj, &an.routing);
        assert!(interim.routes_pending && interim.routing.rerouted == [key]);
        let an = Analysis::build(&prj);
        let it = an.routing.item(key).unwrap();
        assert_eq!(it.follows.as_deref(), Some(leader));
        assert_eq!(interim.routing.item(key).unwrap().control_error, it.control_error);
        (it.length - length_alone(key), it.control_error.clone().unwrap_or_default())
    };
    let (longer, message) = told("-S2:13|-K1:13");
    assert!(longer > 10.0 && message.is_empty(), "{longer} {message}");
    assert!(told("-F1:1|-K1:53").1.contains("finds no free place beside"));
}

#[test]
fn a_cable_is_stripped_on_the_door() {
    let mut prj = with_cable("-K1", "-P1");
    let an = Analysis::build(&prj);
    let end = usize::from(an.routing.item(CABLE).unwrap().ends[1].tag == "-P1");
    let mark = door(&prj, 300.0, 400.0);
    manual::strip(&mut prj, &an.routing, CABLE, end, Some(mark)).unwrap();
    let an = Analysis::build(&prj);
    let e = &prj.layout.enclosures[0];
    let cores: Vec<&RoutedItem> = an.routing.items.iter().filter(|i| i.core.is_some()).collect();
    assert_eq!(cores.len(), 2);
    let from = manual::shown_at(&prj, &mark, 0.0).unwrap();
    for c in &cores {
        assert!(c.routed() && c.points.iter().all(|q| q[2] > e.depth / 2.0), "on the door: {:?}", c.points);
        assert!(dist([c.points[0][0], c.points[0][1], 0.0], [from[0], from[1], 0.0]) < 10.0, "{:?}", c.points);
    }
    assert!(an.routing.item(CABLE).unwrap().stripped[end] > 0.0);
    // Its cores are nearest to that end of it.
    assert_eq!(manual::end_near(&prj, an.routing.item(CABLE).unwrap(), from), end);
}

/// The cores of a sheath that ends in a cable duct on the door run on in it and leave it beside
/// their device, not through its cover.
#[test]
fn the_cores_of_a_cable_stripped_in_a_duct_on_the_door_stay_under_its_cover() {
    let base = with_cable("-K1", "-P1");
    let an = Analysis::build(&base);
    let end = usize::from(an.routing.item(CABLE).unwrap().ends[1].tag == "-P1");
    let ducts: Vec<_> = base.layout.enclosures[0].items.iter().filter(|i| i.kind == ItemKind::Duct && i.face == Face::Door).map(|i| panel::item_box(&base.layout.enclosures[0], i)).collect();
    let below = duct(&base, |d| d.w > d.h && d.y > 250.0).clone();
    let ways = |prj: &Project| -> Vec<(String, Vec<V3>)> {
        let an = Analysis::build(prj);
        let cores = an.routing.items.iter().filter(|i| i.core.is_some());
        cores.inspect(|i| assert!(i.routed() && i.control_error.is_none(), "{:?}", i.control_error)).map(|i| (i.key.clone(), on_door(prj, i))).collect()
    };
    for x in [80.0, 220.0, 312.0] {
        let mut prj = base.clone();
        let mark = door(&prj, x, below.y + below.h / 2.0 + 1.0);
        manual::strip(&mut prj, &an.routing, CABLE, end, Some(mark)).unwrap();
        let laid = ways(&prj);
        assert_eq!(laid.len(), 2);
        for (key, way) in &laid {
            let along = way.windows(2).flat_map(|s| (0..=20).map(move |n| std::array::from_fn::<f32, 3, _>(|k| s[0][k] + n as f32 / 20.0 * (s[1][k] - s[0][k]))));
            for q in along {
                let over = |(lo, hi): &(V3, V3)| (0..2).all(|k| q[k] > lo[k] + 0.5 && q[k] < hi[k] - 0.5) && q[2] < lo[2];
                assert!(!ducts.iter().any(over), "{key} at {q:?}: {way:?}");
            }
            // Not round by the other duct either.
            assert!(way.iter().all(|q| q[0] >= x - 0.5 && q[1] > 220.0), "{way:?}");
        }
        // A control point on one of them leaves it where it is.
        let an = Analysis::build(&prj);
        let (key, way) = &laid[0];
        manual::insert_near(&mut prj, &an.routing, key, std::array::from_fn(|k| (way[0][k] + way[1][k]) / 2.0)).unwrap();
        let after = ways(&prj);
        assert!(way.iter().all(|q| off(&after.iter().find(|w| w.0 == *key).unwrap().1, *q) < 1.5), "{way:?} {after:?}");
    }
}

#[test]
fn a_slot_of_a_duct_on_the_door_goes_along_with_its_device_and_the_duct() {
    let mut prj = with_cable("-K1", "-P1");
    let d = duct(&prj, |d| d.w > d.h && d.y > 250.0).clone();
    let e = prj.layout.enclosures[0].clone();
    let step = panel::duct_fingers(d.w).1;
    let slot = manual::in_door_duct(&e, &d, 0, 300.0);
    // At the wall it is caught by the slot and leaves it by no grid.
    let near = manual::shown_at(&prj, &door(&prj, slot.at[0] + 1.0, slot.at[1] + 1.5), 0.0).unwrap();
    assert_eq!(manual::door_point(&prj, 0, near), slot);
    // The arrow keys move it from slot to slot and across to the other wall.
    let next = manual::nudged(&prj, &slot, [1.0, 0.0]);
    assert!((next.at[0] - slot.at[0] - step).abs() < 0.1 && next.at[1] == slot.at[1], "{next:?}");
    assert_eq!(manual::nudged(&prj, &slot, [0.0, 1.0]).at, [slot.at[0], d.y + d.h, 0.0]);
    let an = lay(&mut prj, CABLE, vec![slot]);
    let at = |prj: &Project| manual::control(&prj.layout, CABLE).unwrap().points[0].at;
    let before = manual::Before::of(&prj, 0).unwrap();
    let shift = |prj: &mut Project, id: u64, x: f32, y: f32| {
        let i = prj.layout.enclosures[0].items.iter_mut().find(|i| i.id == id).unwrap();
        (i.x, i.y) = (i.x + x, i.y + y);
    };
    let device = e.items.iter().find(|i| i.tag == "-P1").unwrap().id;
    shift(&mut prj, device, -3.0 * step, 0.0);
    manual::go_along(&mut prj, &an.routing, &before);
    assert!((at(&prj)[0] - slot.at[0] + 3.0 * step).abs() < 0.1 && at(&prj)[1] == slot.at[1], "{:?} {:?}", slot.at, at(&prj));
    let before = manual::Before::of(&prj, 0).unwrap();
    let was = at(&prj);
    shift(&mut prj, d.id, 0.0, 12.0);
    manual::go_along(&mut prj, &an.routing, &before);
    assert!((at(&prj)[1] - was[1] - 12.0).abs() < 0.1 && at(&prj)[0] == was[0], "{was:?} {:?}", at(&prj));
}

#[test]
fn a_cable_between_two_devices_on_a_leaf_stays_on_it() {
    let mut prj = with_cable("-S2", "-S3");
    let an = Analysis::build(&prj);
    let it = an.routing.item(CABLE).unwrap();
    let e = prj.layout.enclosures[0].clone();
    assert!(it.routed() && it.points.iter().all(|q| q[2] > e.depth / 2.0), "{:?}", it.points);
    let point = door(&prj, 220.0, 400.0);
    let an = lay(&mut prj, CABLE, vec![point]);
    passes_its_points(&prj, an.routing.item(CABLE).unwrap(), 1);
    // The wire does too, and takes points where it runs.
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let w = an.wiring.iter().find(|w| w.on_door()).unwrap();
    let key = openecraft_core::routing3d::wire_key(w);
    let line = way(&prj, an.routing.item(&key).unwrap());
    let q = line[line.len() / 2];
    manual::insert_near(&mut prj, &an.routing, &key, q).unwrap();
    let an = Analysis::build(&prj);
    passes_its_points(&prj, an.routing.item(&key).unwrap(), manual::control(&prj.layout, &key).unwrap().points.len());
}

/// Over a double door each leaf has its own hinge.
#[test]
fn a_cable_crosses_the_hinge_of_the_leaf_its_device_is_on() {
    let mut prj = with_cable("-K1", "-P1");
    let e = &mut prj.layout.enclosures[0];
    let half = e.width / 2.0;
    e.door_leaves = vec![panel::DoorLeaf { x: 0.0, w: half, hinge: panel::DoorHinge::Left }, panel::DoorLeaf { x: half, w: half, hinge: panel::DoorHinge::Right }];
    let device = e.items.iter().find(|i| i.tag == "-P1").unwrap();
    assert_eq!(doors::leaf_of(e, device), 1);
    let width = e.width;
    let an = Analysis::build(&prj);
    let it = an.routing.item(CABLE).unwrap();
    let along = on_door(&prj, it);
    assert!(it.routed() && along.iter().all(|q| q[0] > half) && along.iter().any(|q| q[0] > width - panel::HINGE_RADIUS - 0.1), "{along:?}");
    // A point on the other leaf leads it nowhere.
    let point = door(&prj, 100.0, 500.0);
    let an = lay(&mut prj, CABLE, vec![point]);
    assert_eq!(an.routing.item(CABLE).unwrap().missed, vec![0]);
}

/// The first control point of a cable leaves it where it crosses the hinge.
#[test]
fn the_first_control_point_of_a_cable_leaves_its_height_at_the_hinge() {
    let mut prj = with_cable("-K1", "-S1");
    let an = Analysis::build(&prj);
    let height = |prj: &Project, an: &Analysis| on_door(prj, an.routing.item(CABLE).unwrap()).last().unwrap()[1];
    let before = height(&prj, &an);
    // In the cable duct on the door, 70 mm below that.
    let way = on_door(&prj, an.routing.item(CABLE).unwrap());
    let along = way.windows(2).max_by(|a, b| dist(a[0], a[1]).total_cmp(&dist(b[0], b[1]))).unwrap();
    assert!((along[0][1] - before).abs() > 60.0);
    manual::insert_near(&mut prj, &an.routing, CABLE, std::array::from_fn(|k| (along[0][k] + along[1][k]) / 2.0)).unwrap();
    let an = Analysis::build(&prj);
    assert!((height(&prj, &an) - before).abs() < 0.5, "{before}: {:?}", on_door(&prj, an.routing.item(CABLE).unwrap()));
    assert!(an.routing.item(CABLE).unwrap().control_error.is_none());
}

#[test]
fn a_wire_and_a_cable_between_two_leaves_run_through_the_cabinet() {
    let plain = demo_project();
    let an = Analysis::build(&plain);
    let w = an.wiring.iter().find(|w| w.on_door()).unwrap();
    let middle = |id: u64| plain.layout.enclosures[0].item(id).unwrap().center().x;
    let between = (middle(w.items.0) + middle(w.items.1)) / 2.0;
    let tag = |id: u64| plain.layout.enclosures[0].item(id).unwrap().tag.to_string();
    let (key, tags) = (openecraft_core::routing3d::wire_key(w), (tag(w.items.0), tag(w.items.1)));
    for (mut prj, key) in [(plain.clone(), key.as_str()), (with_cable(&tags.0, &tags.1), CABLE)] {
        let e = &mut prj.layout.enclosures[0];
        let width = e.width;
        e.door_leaves = vec![panel::DoorLeaf { x: 0.0, w: between, hinge: panel::DoorHinge::Left }, panel::DoorLeaf { x: between, w: width - between, hinge: panel::DoorHinge::Right }];
        let an = Analysis::build(&prj);
        let it = an.routing.item(key).unwrap();
        let ways = it.ways(&prj.layout, &panel::positions(&prj.layout));
        let leaves: Vec<usize> = ways.iter().filter_map(|w| w.door.map(|d| d.1)).collect();
        assert!(it.routed() && !it.points.is_empty(), "{key}: {:?}", it.status);
        assert!(leaves.len() == 2 && leaves[0] != leaves[1], "{key}: {ways:?}");
        for w in &ways {
            let Some((_, leaf)) = w.door else { continue };
            assert!(w.points.iter().all(|q| (q[0] < between) == (leaf == 0)), "{key}: {ways:?}");
        }
        assert!(it.length > width, "{key}: {}", it.length);
    }
}

/// Where every short way is too tight for its bends the long one is told too.
#[test]
fn a_long_way_round_beside_the_hinge_is_told() {
    let mut prj = with_cable("-K1", "-P1");
    prj.layout.enclosures[0].depth = 400.0;
    let cable = prj.cables.iter_mut().find(|c| c.tag == CABLE).unwrap();
    (cable.cores, cable.cross_section) = ("BN BU".into(), "1 mm²".into());
    let side = |x: f32| ControlPoint { on: Some(Surface::Face(Face::Left)), ..door(&prj, x, 668.0) };
    let (points, last) = ([side(80.0), side(376.0), door(&prj, 30.0, 668.0)], Analysis::build(&prj).routing.item(CABLE).unwrap().ends[1].tag == "-P1");
    let laid = |mut points: Vec<ControlPoint>| {
        if !last {
            points.reverse();
        }
        let it = lay(&mut prj.clone(), CABLE, points).routing.item(CABLE).unwrap().clone();
        (it.length, it.control_error.unwrap_or_default())
    };
    let (short, none) = laid(vec![points[0], points[2]]);
    let (long, told) = laid(points.to_vec());
    assert!(none.is_empty(), "{none}");
    assert!(long > short + 200.0 && told.contains("goes a long way round"), "{short} {long} {told}");
}

/// Led through one point in a cable duct on the door a wire comes to its push button along the
/// duct, not across the buttons beside it.
#[test]
fn a_way_through_a_point_on_the_door_keeps_clear_of_the_devices_there() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let from_door = |i: &&RoutedItem| i.wire.is_some() && i.ends.iter().filter(|e| e.door.is_some()).count() == 1;
    let keys: Vec<&str> = an.routing.items.iter().filter(from_door).map(|i| i.key.as_str()).collect();
    assert!(keys.len() > 5, "{keys:?}");
    let ducts: Vec<f32> = prj.layout.enclosures[0].items.iter().filter(|i| i.kind == ItemKind::Duct && i.face == Face::Door && i.w > i.h).map(|i| i.center().y).collect();
    assert_eq!(ducts.len(), 2);
    for (key, x, y) in keys.iter().flat_map(|k| [100.0, 176.0, 230.0].map(|x| (k, x))).flat_map(|(k, x)| ducts.iter().map(move |y| (*k, x, *y))) {
        let mut p = prj.clone();
        let an = lay(&mut p, key, vec![door(&prj, x, y)]);
        let it = an.routing.item(key).unwrap();
        let way = on_door(&p, it);
        for i in prj.layout.enclosures[0].items.iter().filter(|i| i.kind == ItemKind::Device && i.face == Face::Door && !it.ends.iter().any(|e| e.tag.split(':').next() == Some(i.tag.as_str()))) {
            let inside = |q: V3| q[0] > i.x && q[0] < i.x + i.w && q[1] > i.y && q[1] < i.y + i.h;
            let hit = way.windows(2).any(|s| (0..=100).any(|n| inside(std::array::from_fn(|k| s[0][k] + (s[1][k] - s[0][k]) * n as f32 / 100.0))));
            assert!(!hit, "{key} through a point at {x}, {y} runs through {}: {way:.0?}", i.tag);
        }
    }
}

/// A wire between two devices on the door goes over to another one, and leaves it, where it is
/// told to, as the wires into the cabinet do.
#[test]
fn a_wire_between_two_devices_on_the_door_joins_another_one_at_a_place() {
    let (key, leader) = ("-P1:X2|-P2:X2", "-A2:Q0.1|-P2:X1");
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    manual::follow(&mut prj, &an.routing, &an.wiring, key, leader).unwrap();
    let an = Analysis::build(&prj);
    let place = manual::joint_at(&prj, &an.routing, leader, [400.0, 190.0, 235.0]).unwrap();
    assert!(place.on_door());
    manual::join(&mut prj, &an.routing, key, Joint::From, Some(place), 0).unwrap();
    let an = Analysis::build(&prj);
    let it = an.routing.item(key).unwrap();
    assert!(it.routed() && it.control_error.is_none(), "{:?}", it.control_error);
    // Not in the cabinet: it stays on the door.
    let inside = ControlPoint { enclosure: prj.layout.enclosures[0].id, at: [20.0, 300.0, 20.0], ..Default::default() };
    assert!(manual::join(&mut prj, &an.routing, key, Joint::To, Some(inside), 0).is_err());
}
