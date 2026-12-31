//! Cables and wires on the door: they are led there as in the cabinet.

use openecraft_core::analysis::{Analysis, QueryDb};
use openecraft_core::model::connection::ConnectionKey;
use openecraft_core::model::line::Core;
use openecraft_core::model::routing3d::{Class, ControlPoint, DoorCrossing, Joint, PathKind, RouteRule, RouteStep, RuleTarget, Surface, Take};
use openecraft_core::model::{Cable, Project};
use openecraft_core::panel::{self, doors, Face, ItemKind, PanelItem};
use openecraft_core::parts::vec3::{dist, sub, V3};
use openecraft_core::routing3d::{grid, manual, remove_control, RoutedItem};
use openecraft_core::sample::demo_project;

const CABLE: &str = "-W9";
/// Wires of the demo from a push button on the door to the cabinet.
const LEAD: &str = "-S3:14|-Q1:21";
const OTHER: &str = "-S3:13|-K1:13";

/// The demo with the connections between two of its devices in a cable.
fn with_cable(from: &str, to: &str) -> Project {
    let mut prj = demo_project();
    add_cable(&mut prj, CABLE, 987_000, from, to);
    prj
}

fn add_cable(prj: &mut Project, cable: &str, id: u64, from: &str, to: &str) {
    let an = Analysis::build(prj);
    let tag = |p: openecraft_core::netlist::PinRef| prj.pages[p.page].symbols[p.sym].tag.to_string();
    let pin = |p: openecraft_core::netlist::PinRef| (prj.pages[p.page].symbols[p.sym].id, p.pin);
    let keys: Vec<ConnectionKey> = an.connections.iter().filter(|c| [tag(c.a), tag(c.b)] == [from, to] || [tag(c.b), tag(c.a)] == [from, to]).map(|c| ConnectionKey::new(pin(c.a), pin(c.b))).collect();
    assert!(!keys.is_empty(), "no connection {from} – {to}");
    let names = ["BN", "BU", "BK", "GY"];
    let core_rows = keys.into_iter().zip(names).enumerate().map(|(n, (key, name))| Core { id: id + 1 + n as u64, name: name.into(), connection: Some(key), ..Default::default() }).collect();
    prj.cables.push(Cable { id, tag: cable.into(), cores: names.join(" "), cross_section: "0.75 mm²".into(), core_rows, ..Default::default() });
}

fn door(prj: &Project, x: f32, y: f32) -> ControlPoint {
    ControlPoint { enclosure: prj.layout.enclosures[0].id, at: [x, y, 0.0], on: Some(Surface::Face(Face::Door)), slant: false, auto: false, joint: None }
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
    let r = panel::route_door_through(&e, p(400.0, 200.0), true, &[(300.0, 600.0), (300.0, 640.0), (200.0, 500.0)].map(|(x, y)| panel::DoorStep { to: p(x, y), slant: false, auto: false }), 0.0);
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
        let through: Vec<_> = points.iter().map(|q| panel::DoorStep { to: p(q.0, q.1), slant: false, auto: false }).collect();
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

/// One of the wires beside another one on the door lets go of it: the others keep their lanes, and it gets a free one
/// when it follows again.
#[test]
fn what_follows_on_the_door_keeps_its_lane_when_another_one_lets_go() {
    let leader = "-S1:12|-S2:11";
    let keys = ["-S2:12|-S3:13", "-A2:Q0.1|-P2:X1", "-S4:14|-A1:I0.1"];
    let mut prj = demo_project();
    let points = vec![door(&prj, 300.0, 300.0), door(&prj, 300.0, 190.0)];
    let mut an = lay(&mut prj, leader, points);
    for key in keys {
        manual::follow(&mut prj, &an.routing, &an.wiring, key, leader).unwrap();
        an = Analysis::build(&prj);
    }
    let was = keys.map(|key| on_door(&prj, an.routing.item(key).unwrap()));
    let same = |prj: &Project, an: &Analysis, n: usize| {
        let now = on_door(prj, an.routing.item(keys[n]).unwrap());
        assert!(now.len() > 1 && now.iter().all(|q| off(&was[n], *q) < 0.1), "{}: {:?} {now:?}", keys[n], was[n]);
    };
    manual::remember(&mut prj, &an.routing);
    remove_control(&mut prj, keys[0], None).unwrap();
    an = Analysis::build(&prj);
    (1..3).for_each(|n| same(&prj, &an, n));
    manual::follow(&mut prj, &an.routing, &an.wiring, keys[0], leader).unwrap();
    an = Analysis::build(&prj);
    (1..3).for_each(|n| same(&prj, &an, n));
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
fn a_cable_runs_through_no_closed_duct_on_the_door() {
    let mut prj = with_cable("-K1", "-P1");
    let used = |prj: &Project| -> Vec<u64> {
        let an = Analysis::build(prj);
        let it = an.routing.item(CABLE).unwrap();
        assert!(it.routed(), "{:?}", it.status);
        it.ends.iter().filter_map(|e| e.door.as_ref()).flat_map(|d| &d.route.runs).map(|r| r.duct).collect()
    };
    let before = used(&prj);
    assert!(!before.is_empty());
    prj.layout.enclosures[0].items.iter_mut().filter(|i| before.contains(&i.id)).for_each(|i| i.closed = true);
    let after = used(&prj);
    assert!(before.iter().all(|id| !after.contains(id)), "{before:?} {after:?}");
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

/// Where the sheath ends between the duct on the door and the hinge, the cores go on to the hinge
/// and not back into the duct first.
#[test]
fn the_cores_of_a_cable_stripped_beside_the_hinge_do_not_turn_back() {
    let mut prj = with_cable("-K1", "-P1");
    let an = Analysis::build(&prj);
    let it = an.routing.item(CABLE).unwrap();
    let end = usize::from(it.ends[1].tag == "-K1");
    let hinge = on_door(&prj, it).into_iter().min_by(|a, b| a[0].total_cmp(&b[0])).unwrap();
    let mark = manual::joint_at(&prj, &an.routing, CABLE, [hinge[0] + 20.0, hinge[1], hinge[2]]).unwrap();
    manual::strip(&mut prj, &an.routing, CABLE, end, Some(mark)).unwrap();
    let an = Analysis::build(&prj);
    let cores: Vec<Vec<V3>> = an.routing.items.iter().filter(|i| i.core.is_some()).map(|i| on_door(&prj, i)).collect();
    assert_eq!(cores.len(), 2);
    for way in &cores {
        assert!(way.windows(2).all(|s| s[1][0] <= s[0][0] + 0.5), "{way:?}");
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

/// What follows a cable over the hinge stays on the side of it it has on the door, side by side with it in the cabinet, and
/// comes to its device in right angles, bent no tighter than it may.
#[test]
fn a_cable_that_follows_another_one_over_the_hinge_stays_on_its_side() {
    const NEXT: &str = "-W8";
    let mut prj = with_cable("-K1", "-P1");
    add_cable(&mut prj, NEXT, 988_000, "-S3", "-Q1");
    // Both above the lower cable duct.
    for (tag, x) in [("-K1", 340.0), ("-Q1", 260.0)] {
        let it = prj.layout.enclosures[0].items.iter_mut().find(|i| i.kind == ItemKind::Device && i.tag == tag).unwrap();
        (it.x, it.y) = (x, 578.0);
    }
    let mut points = vec![door(&prj, 50.0, 366.0), door(&prj, 50.0, 724.0)];
    let an = Analysis::build(&prj);
    if an.routing.item(CABLE).unwrap().ends[1].tag == "-P1" {
        points.reverse();
    }
    manual::lay(&mut prj, &an.routing, CABLE, points, false).unwrap();
    prj.edit_control(CABLE, |c| {
        c.auto_end = true;
        c.points.iter_mut().for_each(|p| p.auto = true);
    });
    let an = Analysis::build(&prj);
    manual::follow(&mut prj, &an.routing, &an.wiring, NEXT, CABLE).unwrap();
    let an = Analysis::build(&prj);
    let [lead, next] = [CABLE, NEXT].map(|k| an.routing.item(k).unwrap());
    assert!(next.control_error.is_none() && next.bend_radius == lead.bend_radius, "{:?}", next.control_error);
    let hinge = |it: &RoutedItem| if on_door(&prj, it).is_empty() { panic!("{} is not on the door", it.key) } else { it.points.iter().copied().max_by(|a, b| a[2].total_cmp(&b[2])).unwrap() };
    let (from, to) = (hinge(lead), hinge(next));
    let pitch = (lead.diameter + next.diameter) / 2.0;
    // As far apart behind the hinge as in front of it, down to the cable duct.
    let level = |it: &RoutedItem, z: f32| it.points.windows(2).find(|s| (s[0][2] - z) * (s[1][2] - z) < 0.0).map(|s| s[0][1] + (s[1][1] - s[0][1]) * (z - s[0][2]) / (s[1][2] - s[0][2])).unwrap();
    for z in [200.0, 150.0, 100.0] {
        let apart = level(next, z) - level(lead, z);
        assert!((apart - (to[1] - from[1])).abs() < 1.0, "{apart} at {z}, {} on the door: {:?} {:?}", to[1] - from[1], lead.points, next.points);
    }
    // Never in each other, and beside it as long as both run along the cable duct.
    let steps = |it: &RoutedItem| it.points.windows(2).flat_map(|s| (0..20).map(|n| [0, 1, 2].map(|k| s[0][k] + (s[1][k] - s[0][k]) * n as f32 / 20.0)).collect::<Vec<V3>>()).collect::<Vec<V3>>();
    let gaps: Vec<f32> = steps(next).iter().map(|q| off(&lead.points, *q)).collect();
    assert!(gaps.iter().all(|g| *g > pitch - 0.1), "{gaps:?}");
    assert!(steps(next).iter().filter(|q| q[1] > 760.0 && q[0] < 340.0).all(|q| off(&lead.points, *q) < 2.0 * pitch), "{:?} {:?}", lead.points, next.points);
}

/// A wire follows another one that follows a cable itself: from the cabinet it goes over the hinge at the place set on
/// that, not where that would go over it without the cable.
#[test]
fn a_wire_from_the_cabinet_goes_over_to_its_leader_on_the_door_at_the_place_set() {
    const FIRST: &str = "-S3:14|-Q1:21";
    const NEXT: &str = "-A2:Q0.1|-P2:X1";
    let mut prj = with_cable("-K1", "-P1");
    let an = Analysis::build(&prj);
    let mut points = vec![door(&prj, 50.0, 366.0), door(&prj, 50.0, 724.0)];
    if an.routing.item(CABLE).unwrap().ends[1].tag == "-P1" {
        points.reverse();
    }
    let mut an = lay(&mut prj, CABLE, points);
    for (key, leader, y) in [(FIRST, CABLE, 516.0), (NEXT, FIRST, 700.0)] {
        let place = on_door(&prj, an.routing.item(leader).unwrap()).windows(2).find(|s| s[0][0] < 65.0 && (s[0][0] - s[1][0]).abs() < 1.0 && (s[0][1] - y) * (s[1][1] - y) < 0.0).map(|s| [s[0][0], y, s[0][2]]).unwrap();
        manual::follow_along(&mut prj, &an.routing, &an.wiring, key, None, &[manual::Along { leader: leader.into(), from: Some(place), to: None }]).unwrap();
        an = Analysis::build(&prj);
        let it = an.routing.item(key).unwrap();
        let on = on_door(&prj, it);
        assert!(it.control_error.is_none() && off(&on, place) < 25.0, "{key} {:?} {place:?} {on:?}", it.control_error);
    }
}

/// Over the hinge at the height of its device, where the cable duct its point lies in would be a long way round.
#[test]
fn a_cable_led_into_a_cable_duct_goes_on_through_it_wherever_it_crosses_the_hinge() {
    for y in [560.0, 580.0, 600.0] {
        let mut prj = with_cable("-K1", "-P1");
        let contactor = prj.layout.enclosures[0].items.iter_mut().find(|i| i.kind == ItemKind::Device && i.tag == "-K1").unwrap();
        (contactor.x, contactor.y) = (240.0, 578.0);
        let an = Analysis::build(&prj);
        let in_duct = ControlPoint { at: [171.0, 741.0, 23.0], on: Some(Surface::Face(Face::Plate)), ..door(&prj, 0.0, 0.0) };
        let mut points = vec![door(&prj, 50.0, y), in_duct];
        if an.routing.item(CABLE).unwrap().ends[1].tag == "-P1" {
            points.reverse();
        }
        manual::lay(&mut prj, &an.routing, CABLE, points, false).unwrap();
        prj.edit_control(CABLE, |c| {
            c.auto_end = true;
            c.points.iter_mut().for_each(|p| p.auto = true);
        });
        let an = Analysis::build(&prj);
        let it = an.routing.item(CABLE).unwrap();
        // Down in the cable duct on the left (x 25 to 65), not beside it.
        let down = it.points.windows(2).any(|s| s.iter().all(|q| (25.0..65.0).contains(&q[0]) && q[2] < 80.0) && (s[0][1] - s[1][1]).abs() > 50.0);
        // From the hinge into it in right angles: there is less room between them than its whole bends take.
        let square = it.points.windows(2).filter(|s| s.iter().any(|q| q[0] < 25.0)).all(|s| (0..3).filter(|k| (s[0][*k] - s[1][*k]).abs() > 5.0).count() < 2);
        assert!(it.missed.is_empty() && it.automatic.is_empty() && down && square, "{y}: {:?} {:?}", it.control_error, it.points);
        // Its device is close above a cable duct: in right angles there, bent a little tighter, not aslant.
        let device = it.points.windows(2).filter(|s| s.iter().all(|q| q[0] > 200.0 && q[1] < 760.0));
        assert!(it.radii.iter().all(|r| *r == 0.0 || *r > 20.0) && device.clone().count() > 1 && device.clone().all(|s| (0..3).filter(|&k| (s[0][k] - s[1][k]).abs() > 1.0).count() == 1), "{y}: {:?} {:?}", it.radii, it.points);
    }
}

/// Over the hinge a little beside the lane in the cable duct of the cabinet: that is made up for on its way down to
/// it, the bends keep the whole radius.
#[test]
fn a_cable_that_crosses_the_hinge_a_little_beside_a_cable_duct_keeps_its_bend_radius() {
    let mut prj = with_cable("-K1", "-P1");
    let contactor = prj.layout.enclosures[0].items.iter_mut().find(|i| i.kind == ItemKind::Device && i.tag == "-K1").unwrap();
    (contactor.x, contactor.y) = (320.0, 578.0);
    let an = Analysis::build(&prj);
    let point = door(&prj, 50.0, 700.0);
    manual::lay(&mut prj, &an.routing, CABLE, vec![point], false).unwrap();
    prj.edit_control(CABLE, |c| {
        c.auto_end = true;
        c.points.iter_mut().for_each(|p| p.auto = true);
    });
    let an = Analysis::build(&prj);
    let it = an.routing.item(CABLE).unwrap();
    // In the cable duct at the bottom (y 735 to 775).
    let along: f32 = it.points.windows(2).filter(|s| s.iter().all(|q| (735.0..775.0).contains(&q[1]) && q[2] < 80.0)).map(|s| (s[0][0] - s[1][0]).abs()).sum();
    assert!(it.control_error.is_none() && along > 200.0, "{:?} {along} {:?}", it.control_error, it.points);
}

/// Over the hinge half way between two cable ducts of the cabinet: through one of them, though that is a long way round for
/// what is left there, and not across in front of the plate.
#[test]
fn a_cable_that_crosses_the_hinge_between_two_cable_ducts_goes_on_through_one_of_them() {
    for (y, x) in [(580.0, 180.0), (600.0, 180.0), (620.0, 240.0), (640.0, 240.0), (660.0, 180.0)] {
        let mut prj = with_cable("-K1", "-P1");
        let contactor = prj.layout.enclosures[0].items.iter_mut().find(|i| i.kind == ItemKind::Device && i.tag == "-K1").unwrap();
        (contactor.x, contactor.y) = (x, 560.0);
        let an = Analysis::build(&prj);
        let point = door(&prj, 50.0, y);
        manual::lay(&mut prj, &an.routing, CABLE, vec![point], false).unwrap();
        prj.edit_control(CABLE, |c| {
            c.auto_end = true;
            c.points.iter_mut().for_each(|p| p.auto = true);
        });
        let an = Analysis::build(&prj);
        let it = an.routing.item(CABLE).unwrap();
        // Right in the cabinet at the height of the ducts (z 20 to 80) only, up to in front of the device.
        let across = |s: &[V3]| (s[0][0] - s[1][0]).abs() > 100.0 && s.iter().all(|q| q[2] > 80.0);
        let inside: Vec<V3> = it.ways(&prj.layout, &panel::positions(&prj.layout)).into_iter().filter(|w| w.door.is_none()).flat_map(|w| w.points.to_vec()).collect();
        assert!(it.control_error.is_none() && !inside.windows(2).any(across), "{y}: {:?} {inside:?}", it.control_error);
    }
}

/// Where the hinge is crossed so low that no bend of the whole radius leads into them, too.
#[test]
fn a_cable_led_down_the_door_goes_on_through_the_cable_ducts_of_the_cabinet() {
    let mut prj = with_cable("-K1", "-P1");
    let contactor = prj.layout.enclosures[0].items.iter_mut().find(|i| i.kind == ItemKind::Device && i.tag == "-K1").unwrap();
    (contactor.x, contactor.y) = (340.0, 578.0);
    let an = Analysis::build(&prj);
    let mut points = vec![door(&prj, 56.0, 366.0), door(&prj, 56.0, 690.0)];
    if an.routing.item(CABLE).unwrap().ends[1].tag == "-P1" {
        points.reverse();
    }
    manual::lay(&mut prj, &an.routing, CABLE, points, false).unwrap();
    prj.edit_control(CABLE, |c| {
        c.auto_end = true;
        c.points.iter_mut().for_each(|p| p.auto = true);
    });
    let an = Analysis::build(&prj);
    let it = an.routing.item(CABLE).unwrap();
    assert!(it.missed.is_empty() && it.free < 400.0, "{} mm of {} outside of the cable ducts", it.free, it.length);
}

/// Level with two points on the door beside each other over the hinge, not a bend above or below them.
#[test]
fn a_cable_crosses_the_hinge_level_with_the_two_points_it_comes_through() {
    for y in [88.0, 660.0] {
        let mut prj = with_cable("-K1", "-P1");
        let an = Analysis::build(&prj);
        let mut points = vec![door(&prj, 368.0, y), door(&prj, 50.0, y)];
        if an.routing.item(CABLE).unwrap().ends[1].tag == "-P1" {
            points.reverse();
        }
        manual::lay(&mut prj, &an.routing, CABLE, points, false).unwrap();
        prj.edit_control(CABLE, |c| {
            c.auto_end = true;
            c.points.iter_mut().for_each(|p| p.auto = true);
        });
        let an = Analysis::build(&prj);
        let way = on_door(&prj, an.routing.item(CABLE).unwrap());
        let near: Vec<f32> = way.iter().filter(|q| q[0] < 60.0).map(|q| q[1]).collect();
        assert!(!near.is_empty() && near.iter().all(|v| (v - y).abs() < 1.0), "{y}: {near:?} {way:?}");
    }
}

/// The sheath cut in the cable duct beyond the last point: the cable stays in the duct and comes to it in right
/// angles, bent tighter, as before it was cut, not aslant across.
#[test]
fn a_cable_led_over_the_hinge_comes_to_the_end_of_its_sheath_in_right_angles() {
    let mut prj = with_cable("-K1", "-P1");
    let side = ControlPoint { on: Some(Surface::Face(Face::Left)), ..door(&prj, 80.0, 636.0) };
    let mut points = vec![side, door(&prj, 62.5, 603.5)];
    let end = Analysis::build(&prj).routing.item(CABLE).unwrap().ends.iter().position(|e| e.tag == "-K1").unwrap();
    if end == 1 {
        points.reverse();
    }
    lay(&mut prj, CABLE, points);
    prj.edit_control(CABLE, |c| {
        c.auto_end = true;
        c.points.iter_mut().for_each(|p| p.auto = true);
    });
    let an = Analysis::build(&prj);
    for y in [545.0, 580.0] {
        let mut prj = prj.clone();
        let cut = ControlPoint { on: None, at: [45.0, y, 50.0], ..side };
        manual::strip(&mut prj, &an.routing, CABLE, end, Some(cut)).unwrap();
        let an = Analysis::build(&prj);
        let it = an.routing.item(CABLE).unwrap();
        let mut way = way(&prj, it);
        if end == 1 {
            way.reverse();
        }
        let d = sub(way[1], way[0]);
        assert!(it.missed.is_empty() && d[0].abs() < 1.0 && d[1] > 40.0, "{y}: {way:?}");
    }
}

/// From the hinge of the door into the cable duct beside it, where there is no room for the whole bend radius: in right
/// angles, bent tighter, and not aslant.
#[test]
fn a_cable_runs_from_the_hinge_into_the_cable_duct_in_right_angles() {
    let mut prj = with_cable("-K1", "-P1");
    let on_plate = ControlPoint { on: Some(Surface::Face(Face::Plate)), at: [27.0, 397.0, 24.0], ..door(&prj, 0.0, 0.0) };
    let mut points: Vec<ControlPoint> = [on_plate, door(&prj, 62.5, 300.0)].map(|p| ControlPoint { auto: true, ..p }).into();
    let an = Analysis::build(&prj);
    if an.routing.item(CABLE).unwrap().ends[0].tag == "-P1" {
        points.reverse();
    }
    manual::lay(&mut prj, &an.routing, CABLE, points, false).unwrap();
    prj.edit_control(CABLE, |c| c.auto_end = true);
    let an = Analysis::build(&prj);
    let ways = an.routing.item(CABLE).unwrap().ways(&prj.layout, &panel::positions(&prj.layout));
    let inside = ways.iter().filter(|w| w.door.is_none()).flat_map(|w| w.points.windows(2));
    let aslant: Vec<&[V3]> = inside.filter(|s| (0..3).filter(|k| (s[1][*k] - s[0][*k]).abs() > 5.0).count() > 1).collect();
    assert!(aslant.is_empty(), "{aslant:?}");
}

/// The sheath cut before points it was led through: they do not lead it there and back, the nearest one goes onto the
/// cable behind the cut, which stays where it was laid.
#[test]
fn a_cable_stays_on_its_way_up_to_a_sheath_cut_before_its_points() {
    for (from, to) in [("-K1", "-P1"), ("-P1", "-K1")] {
        let mut prj = with_cable(from, to);
        let inside = |x: f32, y: f32| ControlPoint { on: None, at: [x, y, 50.0], ..door(&prj, 0.0, 0.0) };
        let (cut, mut points) = (inside(180.0, 765.0), vec![inside(360.0, 765.0), inside(300.0, 765.0), door(&prj, 62.5, 603.5)]);
        let end = Analysis::build(&prj).routing.item(CABLE).unwrap().ends.iter().position(|e| e.tag == "-K1").unwrap();
        if end == 1 {
            points.reverse();
        }
        let an = lay(&mut prj, CABLE, points);
        let before = way(&prj, an.routing.item(CABLE).unwrap());
        manual::strip(&mut prj, &an.routing, CABLE, end, Some(cut)).unwrap();
        let points = manual::control(&prj.layout, CABLE).unwrap().points;
        assert_eq!(points.iter().map(|p| p.on_door()).collect::<Vec<_>>(), [end == 1, end == 0], "{points:?}");
        let an = Analysis::build(&prj);
        let it = an.routing.item(CABLE).unwrap();
        let now = way(&prj, it);
        assert!(it.missed.is_empty() && now.iter().all(|q| dist(*q, cut.at) < 3.0 || before.iter().any(|b| dist(*b, *q) < 3.0)), "{before:?} {now:?}");
    }
}

/// To a point beside the cable duct on the door and back into it: in a bow, not back on the line it came on.
#[test]
fn a_wire_led_to_a_point_beside_the_cable_duct_on_the_door_does_not_turn_back_on_the_spot() {
    let key = "-P1:X2|-P2:X2";
    for (x, y) in [(398.0, 370.0), (340.0, 370.0), (398.0, 250.0)] {
        let mut prj = demo_project();
        let an = Analysis::build(&prj);
        let point = door(&prj, x, y);
        manual::place_beside(&mut prj, &an.routing, key, point, None, &[]).unwrap();
        let an = Analysis::build(&prj);
        let it = an.routing.item(key).unwrap();
        let mut way = on_door(&prj, it);
        way.dedup_by(|a, b| dist(*a, *b) < 0.5);
        let back = |s: &[V3]| {
            let (u, v) = (sub(s[1], s[0]), sub(s[2], s[1]));
            (0..3).map(|k| u[k] * v[k]).sum::<f32>() < -0.9 * dist(s[0], s[1]) * dist(s[1], s[2])
        };
        assert!(it.control_error.is_none() && !way.windows(3).any(back), "{x} {y}: {:?} {way:?}", it.control_error);
    }
}

/// A crossing of the one leaf of the demo's door, 40 mm wide.
fn crossing(prj: &mut Project, y: f32, kind: PathKind, length: f32) {
    let id = prj.new_id();
    prj.layout.enclosures[0].door_crossings.push(DoorCrossing { id, name: format!("C{id}"), y, width: 40.0, length, kind, ..Default::default() });
}

/// How high the wire crosses the hinge, and its length.
fn crosses(an: &Analysis, key: &str) -> (f32, f32) {
    let w = an.wiring.iter().find(|w| openecraft_core::routing3d::wire_key(w) == key).unwrap();
    let route = w.door_routes.0.as_ref().or(w.door_routes.1.as_ref()).unwrap();
    (route.points.last().unwrap().y, w.length)
}

/// A route: its key, its length and its points.
type LaidRoute = (String, f32, Vec<V3>);

/// The wires and routes as lists show them.
fn laid(an: &Analysis) -> (Vec<openecraft_core::panel::RoutedWire>, Vec<LaidRoute>) {
    (an.wiring.to_vec(), an.routing.items.iter().map(|i| (i.key.clone(), i.length, i.points.clone())).collect())
}

#[test]
fn cables_and_wires_take_the_crossing_of_the_door_meant_for_them() {
    for looped in [false, true] {
        let mut prj = with_cable("-K1", "-P1");
        prj.layout.routing.hinge_loop = looped;
        let height = prj.layout.enclosures[0].height;
        let (low, middle) = (height - 60.0, height / 2.0);
        crossing(&mut prj, low, PathKind::Cables, 0.0);
        crossing(&mut prj, middle, PathKind::Wires, 0.0);
        let an = Analysis::build(&prj);
        let cable = an.routing.item(CABLE).unwrap();
        assert!(cable.routed(), "{:?}", cable.status);
        let hinge = |it: &RoutedItem| if it.ends[0].door.is_some() { on_door(&prj, it).last().copied() } else { on_door(&prj, it).first().copied() }.unwrap();
        assert!((hinge(cable)[1] - low).abs() <= 20.1, "the cable at the bottom: {:?}", hinge(cable));
        // In the cabinet it goes on from there.
        let inside = if cable.ends[0].door.is_some() { cable.points[0] } else { *cable.points.last().unwrap() };
        assert!((inside[1] - hinge(cable)[1]).abs() < 0.1, "{inside:?}");
        for key in [LEAD, OTHER] {
            let (y, _) = crosses(&an, key);
            assert!((y - middle).abs() <= 20.1, "{key} in the middle: {y}");
        }
    }
}

#[test]
fn the_loop_set_at_a_crossing_counts_in_wires_cables_and_hoses() {
    let lengths = |looped: bool, length: f32| {
        let mut prj = with_cable("-K1", "-P1");
        prj.layout.routing.hinge_loop = looped;
        crossing(&mut prj, 500.0, PathKind::Any, length);
        let an = Analysis::build(&prj);
        let c = an.connections.iter().find(|c| [c.a, c.b].iter().any(|p| prj.pages[p.page].symbols[p.sym].tag.as_str() == "-S3") && [c.a, c.b].iter().any(|p| prj.pages[p.page].symbols[p.sym].tag.as_str() == "-K1")).unwrap();
        let hose = openecraft_core::fluid::route(&prj, c.a, c.b).unwrap().length * 1000.0;
        [crosses(&an, OTHER).1, an.routing.item(CABLE).unwrap().length, hose]
    };
    let apart = |a: [f32; 3], b: [f32; 3]| [0, 1, 2].map(|i| b[i] - a[i]);
    // Without the loop worked out it counts as 150 mm.
    assert!(apart(lengths(false, 0.0), lengths(false, 400.0)).iter().all(|d| (d - 250.0).abs() < 0.5));
    let looped = [0.0, 400.0, 500.0].map(|l| lengths(true, l));
    assert!(apart(looped[1], looped[2]).iter().all(|d| (d - 100.0).abs() < 0.5));
    assert!(apart(looped[0], looped[1]).iter().all(|d| d.abs() > 1.0), "worked out otherwise: {looped:?}");
}

#[test]
fn a_crossing_that_admits_nothing_there_changes_nothing_and_one_taken_away_leaves_the_old_way() {
    let base = with_cable("-K1", "-P1");
    let mut cache = QueryDb::default();
    let before = laid(&cache.analyse(&base));
    let mut prj = base.clone();
    crossing(&mut prj, 600.0, PathKind::Tubes, 300.0);
    prj.layout.enclosures[0].door_crossings[0].classes = vec![Class::Fluid];
    assert!(laid(&cache.analyse(&prj)) == before, "for hoses alone");
    // One more edit of the crossing alone reaches the wires, also in the results kept.
    let c = &mut prj.layout.enclosures[0].door_crossings[0];
    (c.kind, c.classes, c.width) = (PathKind::Any, Vec::new(), 40.0);
    let an = cache.analyse(&prj);
    assert!((crosses(&an, LEAD).0 - 600.0).abs() <= 20.1);
    assert!(laid(&an) != before && laid(&an) == laid(&Analysis::build(&prj)));
    prj.layout.enclosures[0].door_crossings.clear();
    assert!(laid(&cache.analyse(&prj)) == before);
}

#[test]
fn a_wire_led_by_hand_on_the_door_crosses_where_its_last_point_says() {
    let mut prj = demo_project();
    let points = vec![door(&prj, 300.0, 560.0), door(&prj, 120.0, 560.0)];
    lay(&mut prj, LEAD, points);
    let alone = crosses(&Analysis::build(&prj), LEAD);
    assert!((alone.0 - 560.0).abs() < 0.5, "{alone:?}");
    crossing(&mut prj, 300.0, PathKind::Any, 700.0);
    assert_eq!(crosses(&Analysis::build(&prj), LEAD), alone, "past the crossing");
    // In the crossing its loop counts.
    prj.layout.enclosures[0].door_crossings[0].y = 550.0;
    let through = crosses(&Analysis::build(&prj), LEAD);
    assert!(through.0 == alone.0 && through.1 > alone.1 + 100.0, "{through:?} {alone:?}");
}

#[test]
fn the_cores_of_a_mixed_cable_take_the_crossing_of_the_cable() {
    use openecraft_core::model::potentials::{PotentialDef, PotentialKind};
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let name = |p| openecraft_core::netlist::pin_designation(&prj, p);
    let pin = |p: openecraft_core::netlist::PinRef| (prj.pages[p.page].symbols[p.sym].id, p.pin);
    let cores: Vec<(ConnectionKey, String)> = [OTHER, LEAD]
        .map(|key| an.connections.iter().find(|c| format!("{}|{}", name(c.a), name(c.b)) == key).unwrap())
        .map(|c| (ConnectionKey::new(pin(c.a), pin(c.b)), c.net.clone()))
        .into();
    assert_ne!(cores[0].1, cores[1].1, "on two nets");
    let core_rows = cores.iter().zip(["BN", "BU"]).enumerate().map(|(n, ((key, _), name))| Core { id: 987_001 + n as u64, name: name.into(), connection: Some(*key), ..Default::default() }).collect();
    prj.cables.push(Cable { id: 987_000, tag: CABLE.into(), cores: "BN BU".into(), cross_section: "0.75 mm²".into(), core_rows, ..Default::default() });
    for ((_, net), kind) in cores.iter().zip([PotentialKind::L, PotentialKind::Signal]) {
        prj.potentials.retain(|p| p.name != *net);
        prj.potentials.push(PotentialDef { name: net.clone(), kind, ..Default::default() });
    }
    let height = prj.layout.enclosures[0].height;
    for (y, class) in [(height / 2.0, Class::Power), (height - 60.0, Class::Signal)] {
        crossing(&mut prj, y, PathKind::Any, 0.0);
        prj.layout.enclosures[0].door_crossings.last_mut().unwrap().classes = vec![class];
    }
    let an = Analysis::build(&prj);
    let classes: Vec<Class> = cores.iter().map(|(_, net)| openecraft_core::routing3d::class_of_net(&prj, net)).collect();
    assert_eq!(classes, [Class::Power, Class::Signal]);
    assert_eq!(an.routing.item(CABLE).unwrap().class, Class::Power);
    for key in [OTHER, LEAD] {
        assert_eq!(an.wiring.iter().find(|w| openecraft_core::routing3d::wire_key(w) == key).unwrap().cable, CABLE);
        let (y, _) = crosses(&an, key);
        assert!((y - height / 2.0).abs() <= 20.1, "{key} with its cable: {y}");
    }
    assert!(laid(&QueryDb::default().analyse(&prj)) == laid(&an));
    // Without the cable the wire of the signal goes to its own crossing.
    prj.cables.clear();
    assert!((crosses(&Analysis::build(&prj), LEAD).0 - (height - 60.0)).abs() <= 20.1);
}

/// A rule with one step for the crossing `n` of the door, at the end of the list.
fn rule(prj: &mut Project, applies_to: RuleTarget, take: Take, n: usize) -> u64 {
    let (id, object) = (prj.new_id(), prj.layout.enclosures[0].door_crossings[n].id);
    prj.layout.route_rules.push(RouteRule { id, applies_to, steps: vec![RouteStep::Object { take, object }], ..Default::default() });
    id
}

#[test]
fn routing_rules_lead_wires_and_cables_through_the_crossings_they_name() {
    let mut prj = with_cable("-K1", "-P1");
    let height = prj.layout.enclosures[0].height;
    let (low, high) = (height - 60.0, 60.0);
    crossing(&mut prj, low, PathKind::Any, 0.0);
    crossing(&mut prj, high, PathKind::Any, 0.0);
    let mut cache = QueryDb::default();
    let plain = laid(&cache.analyse(&prj));
    let hinge = |an: &Analysis| {
        let it = an.routing.item(CABLE).unwrap();
        if it.ends[0].door.is_some() { on_door(&prj, it).last().copied() } else { on_door(&prj, it).first().copied() }.unwrap()[1]
    };
    let near = |y: f32, at: f32| (y - at).abs() <= 20.1;
    let cores = |an: &Analysis| an.wiring.iter().filter(|w| w.cable == CABLE).map(|w| crosses(an, &openecraft_core::routing3d::wire_key(w)).0).collect::<Vec<_>>();
    let mut led = prj.clone();
    for (n, at) in [(0, low), (1, high)] {
        led.layout.route_rules.clear();
        rule(&mut led, RuleTarget::Route(LEAD.into()), Take::Through, n);
        rule(&mut led, RuleTarget::Cables, Take::Through, n);
        rule(&mut led, RuleTarget::Wires, Take::Avoid, n);
        let an = cache.analyse(&led);
        assert!(laid(&an) == laid(&Analysis::build(&led)), "the results kept are those of a new analysis");
        assert!(near(crosses(&an, LEAD).0, at) && near(hinge(&an), at), "{} {}", crosses(&an, LEAD).0, hinge(&an));
        assert!(!cores(&an).is_empty() && cores(&an).iter().all(|y| near(*y, at)), "with their cable: {:?}", cores(&an));
        // The general rule holds for the others, the wire has its own one above it.
        assert!(near(crosses(&an, OTHER).0, if n == 0 { high } else { low }));
        let told: Vec<String> = manual::rule_problems(&led, &an).iter().map(|i| i.message()).collect();
        assert!(told.len() == 1 && told[0].starts_with("Routing rule 3: step 1 is overruled by routing rule 1"), "{told:?}");
        // No rule for ducts: its way in the cabinet is laid as without one.
        assert!(an.wiring.iter().all(|w| !w.ruled.led));
    }
    led.layout.route_rules.clear();
    assert!(laid(&cache.analyse(&led)) == plain);
    // What the crossing does not admit goes elsewhere, and the rule says so.
    led.layout.enclosures[0].door_crossings[0].kind = PathKind::Wires;
    rule(&mut led, RuleTarget::Cables, Take::Through, 0);
    let an = cache.analyse(&led);
    assert!(near(hinge(&an), high));
    let told: Vec<String> = manual::rule_problems(&led, &an).iter().map(|i| i.message()).collect();
    assert!(told.len() == 1 && told[0].contains("does not admit them, step 1 is skipped for -W9"), "{told:?}");
}

/// What the check of the routing rules says.
fn told(prj: &Project) -> Vec<String> {
    let an = Analysis::build(prj);
    manual::rule_problems(prj, &an).iter().map(|i| i.message()).collect()
}

#[test]
fn a_rule_of_a_wire_between_points_says_that_its_crossing_is_gone() {
    let mut prj = demo_project();
    // Without cable ducts on the mounting plate wires are laid from connection point to connection point.
    prj.layout.enclosures[0].items.retain(|i| i.kind != ItemKind::Duct || i.face != Face::Plate);
    crossing(&mut prj, 100.0, PathKind::Any, 0.0);
    rule(&mut prj, RuleTarget::Route(LEAD.into()), Take::Through, 0);
    assert!((crosses(&Analysis::build(&prj), LEAD).0 - 100.0).abs() <= 20.1);
    assert_eq!(told(&prj), Vec::<String>::new());
    prj.layout.enclosures[0].door_crossings.clear();
    assert_eq!(told(&prj), ["Routing rule 1: the cable duct, routing path or door crossing of step 1 is gone, the step is skipped"]);
}

#[test]
fn a_rule_leads_a_wire_through_a_crossing_and_a_segment_of_its_harness() {
    use openecraft_core::harness::{joined, topology, wires};
    let mut prj = demo_project();
    // Laid from connection point to connection point: no step for a duct could hold.
    prj.layout.enclosures[0].items.retain(|i| i.kind != ItemKind::Duct || i.face != Face::Plate);
    crossing(&mut prj, 100.0, PathKind::Any, 0.0);
    let an = Analysis::build(&prj);
    topology::store(&mut prj, &an, "-WH1").unwrap();
    let (from, to) = LEAD.split_once('|').unwrap();
    let ends = |w: &openecraft_core::harness::HarnessWire| [joined(&w.from), joined(&w.to)];
    let wire = wires(&prj, &an, "-WH1").iter().position(|w| ends(w) == [from, to] || ends(w) == [to, from]).unwrap();
    let t = topology::of(&prj, &an, "-WH1").unwrap();
    let segment = t.segments.iter().find(|s| s.wires.contains(&wire)).unwrap().id;
    rule(&mut prj, RuleTarget::Route(LEAD.into()), Take::Through, 0);
    prj.layout.route_rules[0].steps.insert(0, RouteStep::Segment { take: Take::Through, segment });
    assert!((crosses(&Analysis::build(&prj), LEAD).0 - 100.0).abs() <= 20.1);
    assert_eq!(told(&prj), Vec::<String>::new());
    // The segment alone asks for no way through the ducts either.
    let both = prj.layout.route_rules[0].clone();
    prj.layout.route_rules[0].steps.pop();
    assert_eq!(told(&prj), Vec::<String>::new());
    prj.layout.route_rules[0] = both;
    prj.layout.enclosures[0].door_crossings.clear();
    assert_eq!(told(&prj), ["Routing rule 1: the cable duct, routing path or door crossing of step 2 is gone, the step is skipped"]);
}

#[test]
fn a_general_rule_says_that_nothing_runs_over_the_hinge_of_its_crossing() {
    let mut prj = with_cable("-K1", "-P1");
    assert!(doors::set(&mut prj.layout.enclosures[0], "2"));
    let e = &prj.layout.enclosures[0];
    let there = doors::leaf_index(e, e.items.iter().find(|i| i.tag == "-P1").unwrap().center().x);
    let name = e.name.clone();
    crossing(&mut prj, 100.0, PathKind::Any, 0.0);
    let id = prj.layout.enclosures[0].door_crossings[0].id;
    rule(&mut prj, RuleTarget::Cables, Take::Through, 0);
    prj.layout.enclosures[0].door_crossings[0].leaf = there;
    assert_eq!(told(&prj), Vec::<String>::new());
    prj.layout.enclosures[0].door_crossings[0].leaf = 1 - there;
    assert_eq!(told(&prj), [format!("Routing rule 1: nothing it applies to runs over the door hinge of the door crossing C{id} ({name}), step 1 is skipped")]);
    // To keep off it there is nothing to say.
    prj.layout.route_rules.clear();
    rule(&mut prj, RuleTarget::Cables, Take::Avoid, 0);
    assert_eq!(told(&prj), Vec::<String>::new());
}

#[test]
fn a_wire_that_follows_a_cable_over_the_door_crosses_with_it_whatever_a_rule_says() {
    let mut prj = with_cable("-K1", "-P1");
    let points = vec![door(&prj, 300.0, 560.0), door(&prj, 120.0, 560.0)];
    let last = Analysis::build(&prj).routing.item(CABLE).unwrap().ends[1].tag == "-P1";
    let an = lay(&mut prj, CABLE, if last { points.into_iter().rev().collect() } else { points });
    manual::follow(&mut prj, &an.routing, &an.wiring, OTHER, CABLE).unwrap();
    let beside = crosses(&Analysis::build(&prj), OTHER);
    crossing(&mut prj, 100.0, PathKind::Any, 0.0);
    rule(&mut prj, RuleTarget::Route(OTHER.into()), Take::Through, 0);
    let an = Analysis::build(&prj);
    assert_eq!(crosses(&an, OTHER), beside, "where the cable does");
    let w = an.wiring.iter().find(|w| openecraft_core::routing3d::wire_key(w) == OTHER).unwrap();
    assert!(w.ruled.crossings.is_empty() && w.ruled.skipped.len() == 1, "told once: {:?}", w.ruled);
    let said = told(&prj);
    assert!(said.iter().filter(|m| m.contains("finds no way through the door crossing")).count() == 1, "{said:?}");
}

#[test]
fn a_frozen_cable_gets_the_length_of_a_crossing_at_its_place_and_is_laid_again_for_one_elsewhere() {
    use openecraft_core::routing3d::{freeze, Status};
    let mut prj = with_cable("-K1", "-P1");
    let an = Analysis::build(&prj);
    let before = an.routing.item(CABLE).unwrap().clone();
    let along = on_door(&prj, &before);
    let hinge = if before.ends[0].door.is_some() { along[along.len() - 1] } else { along[0] };
    assert_eq!(freeze(&mut prj, &an.routing, &[CABLE.to_string()]), 1);
    // Where it crosses already: the same way, with the loop set there instead of 150 mm.
    crossing(&mut prj, hinge[1], PathKind::Cables, 400.0);
    let an = Analysis::build(&prj);
    let same = an.routing.item(CABLE).unwrap();
    assert!(same.status == Status::Frozen && same.points == before.points, "{:?}", same.status);
    assert!((same.length - before.length - 250.0).abs() < 0.5, "{} {}", same.length, before.length);
    let change = an.routing.changes.iter().find(|c| c.key == CABLE).expect("told against the length it was frozen with");
    assert!(change.before == before.length && change.after == Some(same.length));
    // Elsewhere: the frozen way starts at another place, so it is routed again, and that is told.
    let height = prj.layout.enclosures[0].height;
    let y = if hinge[1] > height / 2.0 { 100.0 } else { height - 100.0 };
    prj.layout.enclosures[0].door_crossings[0].y = y;
    let an = Analysis::build(&prj);
    let moved = an.routing.item(CABLE).unwrap();
    assert!(moved.status == Status::Rerouted && moved.points != before.points, "{:?}", moved.status);
}
