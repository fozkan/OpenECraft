use openecraft_core::analysis::{Analysis, QueryDb};
use openecraft_core::model::routing3d::{ControlPoint, Joint, RouteKind, Surface};
use openecraft_core::model::Project;
use openecraft_core::panel::{self, EnclosureExt, Face};
use openecraft_core::parts::vec3::{add, dist, scale, sub, V3};
use openecraft_core::routing3d::{controls, grid, manual, RoutedItem};
use openecraft_core::sample::demo_project;

const LEAD: &str = "-K1:2|-X1:1";
const FIRST: &str = "-K1:4|-X1:2";
const SECOND: &str = "-K1:6|-X1:3";

fn plate(prj: &Project, x: f32, y: f32) -> ControlPoint {
    ControlPoint { enclosure: prj.layout.enclosures[0].id, at: [x, y, 0.0], on: Some(Surface::Face(Face::Plate)), slant: false, auto: false, joint: None }
}

fn lay(prj: &mut Project, key: &str, points: &[(f32, f32)]) {
    let an = Analysis::build(prj);
    for (n, (x, y)) in points.iter().enumerate() {
        let p = plate(prj, *x, *y);
        manual::insert(prj, &an.routing, key, n, p).unwrap();
    }
}

/// While a device is dragged it is moved many times: its slot is as far along as the device in
/// all, not as far as each step rounds to. The slot of a core at the end of its sheath stays.
#[test]
fn a_slot_goes_along_from_where_it_was_when_the_device_began_to_move() {
    let mut prj = demo_project();
    let duct = prj.layout.enclosures[0].items.iter().find(|i| i.kind == panel::ItemKind::Duct && i.w > i.h && i.y > 400.0).unwrap().clone();
    let slot = |x: f32| ControlPoint { enclosure: prj.layout.enclosures[0].id, at: [manual::slot_near(duct.w, x), 30.0, 0.0], on: Some(Surface::Duct(duct.id, 0)), slant: false, auto: false, joint: None };
    let points = [slot(80.0), slot(280.0)];
    let an = Analysis::build(&prj);
    manual::lay(&mut prj, &an.routing, LEAD, points.to_vec(), false).unwrap();
    let an = Analysis::build(&prj);
    let step = panel::duct_fingers(duct.w).1;
    let before = manual::Before::of(&prj, 0).unwrap();
    let at = |prj: &Project| manual::control(&prj.layout, LEAD).unwrap().points.iter().map(|p| p.at[0]).collect::<Vec<_>>();
    let start = at(&prj);
    for _ in 0..20 {
        prj.layout.enclosures[0].items.iter_mut().find(|i| i.tag == "-K1").unwrap().x += step / 5.0;
        manual::go_along(&mut prj, &an.routing, &before);
    }
    let end = at(&prj);
    assert!((end[0] - start[0] - 4.0 * step).abs() < 0.1 && end[1] == start[1], "{start:?} {end:?}");
    prj.layout.enclosures[0].items.iter_mut().find(|i| i.tag == "-K1").unwrap().x -= 4.0 * step;
    manual::go_along(&mut prj, &an.routing, &before);
    assert_eq!(at(&prj), start);
}

/// However far a device is moved, the slot beside its connection point stays beside it: where the
/// way of the device ends between two slots, it is not the farther one of them.
#[test]
fn a_slot_beside_a_connection_point_is_beside_it_after_the_device_was_moved() {
    let mut prj = demo_project();
    let e = prj.layout.enclosures[0].clone();
    let duct = e.items.iter().find(|i| i.kind == panel::ItemKind::Duct && i.w > i.h && i.y > 400.0).unwrap().clone();
    let device = e.items.iter().find(|i| i.tag == "-K1").unwrap().clone();
    let pin = |prj: &Project| {
        let item = prj.layout.enclosures[0].items.iter().find(|i| i.tag == "-K1").unwrap();
        panel::device_points(prj, item).into_iter().find(|p| p.pin == "2").unwrap().pos[0] - duct.x
    };
    let step = panel::duct_fingers(duct.w).1;
    let slot = |x: f32| ControlPoint { enclosure: e.id, at: [manual::slot_near(duct.w, x), 30.0, 0.0], on: Some(Surface::Duct(duct.id, 0)), slant: false, auto: false, joint: None };
    let put = |prj: &mut Project, x: f32| prj.layout.enclosures[0].items.iter_mut().find(|i| i.tag == "-K1").unwrap().x = x;
    let an = Analysis::build(&prj);
    for start in 0..13 {
        put(&mut prj, device.x + start as f32);
        let points = vec![slot(pin(&prj)), slot(280.0)];
        manual::lay(&mut prj, &an.routing, LEAD, points, false).unwrap();
        for by in 1..=40 {
            let mut prj = prj.clone();
            let before = manual::Before::of(&prj, 0).unwrap();
            put(&mut prj, device.x + (start + by) as f32);
            manual::go_along(&mut prj, &an.routing, &before);
            let off = manual::control(&prj.layout, LEAD).unwrap().points[0].at[0] - pin(&prj);
            assert!(off.abs() <= 0.76 * step, "from {start} by {by} mm: the slot is {off} mm beside the connection point");
        }
    }
}

/// The demo with a wire laid round a corner of the plate and two that follow it.
fn followed() -> Project {
    let mut prj = demo_project();
    lay(&mut prj, LEAD, &[(140.0, 460.0), (300.0, 460.0), (300.0, 560.0)]);
    let an = Analysis::build(&prj);
    manual::follow(&mut prj, &an.routing, &an.wiring, FIRST, LEAD).unwrap();
    manual::follow(&mut prj, &an.routing, &an.wiring, SECOND, FIRST).unwrap();
    prj
}

fn passes(it: &RoutedItem, q: V3) -> bool {
    it.points.windows(2).any(|s| grid::dist_to_segment(q, s[0], s[1]) < 0.1)
}

/// How much of the way of `it` (share) runs within `by` mm of `other`.
fn beside(it: &RoutedItem, other: &RoutedItem, by: f32) -> f32 {
    let (mut near, mut all) = (0, 0);
    for s in it.points.windows(2) {
        for k in 0..20 {
            let q: V3 = std::array::from_fn(|i| s[0][i] + (s[1][i] - s[0][i]) * k as f32 / 20.0);
            let d = other.points.windows(2).map(|o| grid::dist_to_segment(q, o[0], o[1])).fold(f32::INFINITY, f32::min);
            let weight = dist(s[0], s[1]) as usize;
            all += weight;
            near += if d <= by { weight } else { 0 };
        }
    }
    near as f32 / all.max(1) as f32
}

#[test]
fn a_wire_is_led_over_the_plate_and_through_a_duct_wall() {
    let mut prj = demo_project();
    lay(&mut prj, LEAD, &[(140.0, 460.0), (300.0, 460.0), (300.0, 560.0)]);
    let an = openecraft_analysis::checked_analysis(&prj);
    let it = an.routing.item(LEAD).unwrap();
    assert!(it.control_error.is_none() && it.automatic.is_empty() && it.missed.is_empty(), "{:?}", it.control_error);
    assert_eq!(it.controls.len(), 3);
    assert!(it.controls.iter().all(|q| passes(it, *q)), "{:?}", it.points);
    // On the plate where nothing is in the way, over the rim of the duct walls between the
    // last two points.
    let plate_z = prj.layout.enclosures[0].mounting_z();
    let lowest = it.points.iter().map(|q| q[2]).fold(f32::INFINITY, f32::min);
    assert!((lowest - plate_z - it.diameter / 2.0 - manual::LAID_GAP).abs() < 0.1, "{lowest}");
    // The project file keeps it.
    let back: panel::Layout = serde_json::from_str(&serde_json::to_string(&prj.layout).unwrap()).unwrap();
    assert_eq!(back.laid(), prj.layout.laid());
}

#[test]
fn a_slanted_stretch_runs_straight_at_an_angle() {
    let mut prj = demo_project();
    lay(&mut prj, LEAD, &[(300.0, 440.0), (400.0, 470.0)]);
    let an = Analysis::build(&prj);
    let before = an.routing.item(LEAD).unwrap().clone();
    assert!(!before.points.windows(2).any(|s| dist(s[0], before.controls[0]) < 0.1 && dist(s[1], before.controls[1]) < 0.1));
    manual::set_slant(&mut prj, &an.routing, LEAD, 1, true).unwrap();
    let an = Analysis::build(&prj);
    let it = an.routing.item(LEAD).unwrap();
    assert!(it.points.windows(2).any(|s| dist(s[0], it.controls[0]) < 0.1 && dist(s[1], it.controls[1]) < 0.1), "{:?}", it.points);
    assert!(manual::set_slant(&mut prj, &an.routing, LEAD, 5, true).is_err());
}

#[test]
fn a_route_that_follows_nestles_against_the_other_one_and_goes_along() {
    let mut prj = followed();
    let an = openecraft_analysis::checked_analysis(&prj);
    let item = |k: &str| an.routing.item(k).unwrap();
    for (k, l) in [(FIRST, LEAD), (SECOND, FIRST)] {
        let it = item(k);
        assert!(it.follows.as_deref() == Some(l) && it.control_error.is_none(), "{k}: {:?}", it.control_error);
        let pitch = (it.diameter + item(l).diameter) / 2.0 + manual::LAID_GAP;
        assert!(beside(it, item(l), pitch * 1.6) > 0.7, "{k} beside {l}: {}", beside(it, item(l), pitch * 1.6));
        // Side by side, not in each other, away from the devices.
        let far = |q: &V3| [&it.points, &item(l).points].iter().all(|p| dist(*q, p[0]) > 60.0 && dist(*q, p[p.len() - 1]) > 60.0);
        for q in it.points.iter().filter(|q| far(q)) {
            let d = item(l).points.windows(2).map(|s| grid::dist_to_segment(*q, s[0], s[1])).fold(f32::INFINITY, f32::min);
            assert!(d >= (it.diameter + item(l).diameter) / 2.0 - 0.1, "{d}");
        }
    }
    // The first one is moved: both go along.
    let right = |an: &Analysis, k: &str| an.routing.item(k).unwrap().points.iter().map(|q| q[0]).fold(0.0, f32::max);
    let before = [FIRST, SECOND].map(|k| right(&an, k));
    let point = plate(&prj, 400.0, 460.0);
    manual::put(&mut prj, &an.routing, LEAD, 1, point).unwrap();
    manual::put(&mut prj, &an.routing, LEAD, 2, ControlPoint { at: [400.0, 560.0, 0.0], ..point }).unwrap();
    let an = Analysis::build(&prj);
    for (k, x) in [FIRST, SECOND].iter().zip(before) {
        assert!((right(&an, k) - x - 100.0).abs() < 10.0, "{k}: {x} {}", right(&an, k));
    }
    // Neither can follow the one that follows it.
    assert!(manual::follow(&mut prj, &an.routing, &an.wiring, LEAD, SECOND).is_err());
    assert!(manual::follow(&mut prj, &an.routing, &an.wiring, LEAD, LEAD).is_err());
}

#[test]
fn the_wire_that_followed_takes_over_the_points_of_a_deleted_one() {
    let mut prj = followed();
    // The wire is gone from the schematic, its control points stay with the project.
    prj.layout.route_rules.iter_mut().flat_map(|r| r.keys_mut()).filter(|k| **k == *LEAD).for_each(|k| *k = "-OLD:1|-OLD:2".into());
    let kept = prj.layout.laid();
    let an = Analysis::build(&prj);
    let (a, b) = (an.routing.item(FIRST).unwrap(), an.routing.item(SECOND).unwrap());
    assert!(a.follows.is_none() && a.controls.len() == 3 && a.controls.iter().all(|q| passes(a, *q)), "{:?}", a.controls);
    assert_eq!(b.follows.as_deref(), Some(FIRST));
    assert_eq!(prj.layout.laid(), kept, "nothing is written: undo brings it back");
    // Edited, they are its own, and the other one still follows it.
    manual::settle(&mut prj, &an.routing, FIRST);
    let c = manual::control(&prj.layout, FIRST).unwrap();
    assert_eq!((c.points.len(), c.follow.clone()), (3, None));
}

#[test]
fn a_route_that_follows_gets_its_way_as_points_when_it_gets_one_of_its_own() {
    let mut prj = followed();
    let an = Analysis::build(&prj);
    let it = an.routing.item(SECOND).unwrap();
    let longest = it.points.windows(2).max_by(|a, b| dist(a[0], a[1]).total_cmp(&dist(b[0], b[1]))).unwrap();
    let mid: V3 = std::array::from_fn(|k| (longest[0][k] + longest[1][k]) / 2.0);
    manual::insert_near(&mut prj, &an.routing, SECOND, mid).unwrap();
    let after = Analysis::build(&prj);
    let now = after.routing.item(SECOND).unwrap();
    assert!(now.follows.is_none() && now.controls.len() >= 3);
    assert!(beside(now, it, 12.0) > 0.8, "it runs as it did: {}", beside(now, it, 12.0));
    // Removed, the automatic routing lays it again and it follows nothing.
    controls::remove_control(&mut prj, SECOND, None).unwrap();
    assert!(manual::control(&prj.layout, SECOND).is_none());
}

#[test]
fn only_the_routes_that_change_are_laid_again_and_as_from_scratch() {
    let mut prj = followed();
    let mut db = QueryDb::default();
    let an = db.analyse(&prj);
    let p = plate(&prj, 350.0, 460.0);
    manual::put(&mut prj, &an.routing, LEAD, 1, p).unwrap();
    // The routing shown at once has the one moved and those that follow it.
    let quick = db.analyse_kept(&prj, &an.routing);
    for k in [LEAD, FIRST, SECOND] {
        assert!(quick.routing.rerouted.iter().any(|r| r == k), "{k}: {:?}", quick.routing.rerouted);
    }
    let (kept, fresh) = (db.analyse(&prj), Analysis::build(&prj));
    for it in &fresh.routing.items {
        assert_eq!(kept.routing.item(&it.key).map(|i| &i.points), Some(&it.points), "{}", it.key);
    }
}

#[test]
fn a_point_in_a_device_is_left_out_and_told() {
    let mut prj = demo_project();
    lay(&mut prj, LEAD, &[(300.0, 460.0)]);
    let an = Analysis::build(&prj);
    // Pushed down into the plate.
    let p = ControlPoint { at: [300.0, 460.0, -30.0], ..plate(&prj, 0.0, 0.0) };
    manual::put(&mut prj, &an.routing, LEAD, 0, p).unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    let it = an.routing.item(LEAD).unwrap();
    assert!(it.routed() && it.missed == [0], "{:?}", it.missed);
    assert!(an.issues.iter().any(|i| i.message().contains("Control point 1 of Wire")), "{:?}", it.control_error);
}

#[test]
fn a_wire_in_the_ducts_follows_another_one_through_its_ducts() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let in_ducts: Vec<&RoutedItem> = an.routing.items.iter().filter(|i| i.kind == RouteKind::Wire && i.routed() && i.wire.is_some_and(|w| an.wiring[w].door == (None, None))).collect();
    let runs = |an: &Analysis, k: &str| {
        let w = an.routing.item(k).unwrap().wire.unwrap();
        an.wiring[w].route.runs.iter().map(|r| r.duct).collect::<Vec<_>>()
    };
    let (l, f) = (in_ducts[0].key.clone(), in_ducts[1].key.clone());
    manual::follow(&mut prj, &an.routing, &an.wiring, &f, &l).unwrap();
    assert!(manual::control(&prj.layout, &f).unwrap().points.is_empty(), "the ducts lead it");
    let after = Analysis::build(&prj);
    let it = after.routing.item(&f).unwrap();
    assert!(it.routed() && it.controls.is_empty() && !manual::in_space(&prj.layout, &f));
    let shared = runs(&after, &f).iter().filter(|d| runs(&after, &l).contains(d)).count();
    let before = runs(&an, &f).iter().filter(|d| runs(&an, &l).contains(d)).count();
    assert!(shared >= before, "{shared} {before}");
}

#[test]
fn a_hose_in_a_room_is_led_over_its_wall() {
    let (mut prj, r, _) = crate::design_crate::routing3d_room::pump_room();
    let an = Analysis::build(&prj);
    let key = an.routing.items.iter().find(|i| i.kind == RouteKind::Tube && !i.key.contains("-QM1")).unwrap().key.clone();
    let on = |x: f32, y: f32| ControlPoint { enclosure: prj.layout.enclosures[r].id, at: [x, y, 0.0], on: Some(Surface::Face(Face::Wall(1))), slant: false, auto: false, joint: None };
    let points = [on(1300.0, 700.0), on(2100.0, 700.0)];
    for (n, p) in points.into_iter().enumerate() {
        manual::insert(&mut prj, &an.routing, &key, n, p).unwrap();
    }
    let an = openecraft_analysis::checked_analysis(&prj);
    let it = an.routing.item(&key).unwrap();
    assert!(it.routed() && it.control_error.is_none() && it.missed.is_empty(), "{:?}", it.control_error);
    assert!(it.controls.len() == 2 && it.controls.iter().all(|q| passes(it, *q)), "{:?}", it.points);
}

/// The demo with the PE terminal of the cable -W1 on a strip of its own, `placed` beside -X1.
fn on_two_strips(placed: bool) -> Project {
    let mut prj = demo_project();
    for s in prj.pages.iter_mut().flat_map(|p| &mut p.symbols).filter(|s| s.tag == "-X1" && s.label == "PE") {
        s.tag = "-X2".into();
    }
    if placed {
        let items = &mut prj.layout.enclosures[0].items;
        let mut it = items.iter().find(|i| i.tag == "-X1").unwrap().clone();
        (it.id, it.tag, it.x) = (987_654, "-X2".into(), it.x + 120.0);
        items.push(it);
    }
    prj
}

#[test]
fn the_cores_of_a_cable_go_to_each_of_two_devices_at_its_end() {
    let mut prj = on_two_strips(true);
    let an = Analysis::build(&prj);
    let told = |an: &Analysis, text: &str| an.routing.problems.iter().filter(|p| p.message.contains(text)).count();
    let end = usize::from(an.routing.item("-W1").unwrap().ends[1].tag == "-X1");
    let w = an.routing.item("-W1").unwrap();
    assert_eq!((w.ends[end].tag.as_str(), w.ends[end].apart.clone()), ("-X1", vec!["-X2:PE".to_string()]));
    assert_eq!(told(&an, "its cores to -X2:PE are not laid. Strip its sheath"), 1, "{:?}", an.routing.problems);
    // Stripped, each core runs to its own device.
    let mark = ControlPoint { enclosure: prj.layout.enclosures[0].id, at: [100.0, 755.0, 40.0], on: None, slant: false, auto: false, joint: None };
    manual::strip(&mut prj, &an.routing, "-W1", end, Some(mark)).unwrap();
    let an = Analysis::build(&prj);
    let mut to: Vec<&str> = an.routing.items.iter().filter(|i| i.core.is_some() && i.routed()).map(|i| i.ends[1].tag.as_str()).collect();
    to.sort_unstable();
    assert_eq!(to, ["-X1", "-X1", "-X1", "-X2"]);
    assert_eq!(told(&an, "are not laid"), 0, "{:?}", an.routing.problems);
}

/// A core that goes to neither of the two devices its cable is named after: which of its
/// connection points lies at which end is told by where they are placed, whichever is first.
#[test]
fn a_core_between_two_other_devices_lies_at_the_end_its_device_is_placed_at() {
    for first in [false, true] {
        let mut prj = on_two_strips(true);
        let an = Analysis::build(&prj);
        // The core to -X2 goes on to a motor of its own, in the field too.
        let mut conns = an.connections.to_vec();
        let motor = conns.iter().find(|c| c.cable == "-W1").map(|c| c.a.page).unwrap();
        let (tag, mut other) = ("-M2", prj.pages[motor].symbols.iter().find(|s| s.tag == "-M1").unwrap().clone());
        (other.id, other.tag) = (987_655, tag.into());
        prj.pages[motor].symbols.push(other);
        let sym = prj.pages[motor].symbols.len() - 1;
        for c in conns.iter_mut().filter(|c| c.cable == "-W1") {
            let at = |p: openecraft_core::netlist::PinRef| prj.pages[p.page].symbols[p.sym].tag == "-X2";
            let (x2, far) = if at(c.a) { (c.a, c.b) } else if at(c.b) { (c.b, c.a) } else { continue };
            let far = openecraft_core::netlist::PinRef { sym, ..far };
            (c.a, c.b) = if first { (x2, far) } else { (far, x2) };
        }
        let jobs = openecraft_core::routing3d::jobs(&prj, &an.wiring, &conns, &an.open);
        let w = jobs.iter().find(|j| j.key == "-W1").unwrap();
        for end in &w.ends {
            let apart: &[String] = if end.tag == "-X1" { &["-X2:PE".to_string()] } else { &[] };
            assert_eq!(end.apart, apart, "{first} {}", end.tag);
        }
    }
}

#[test]
fn a_core_to_a_device_that_is_not_placed_is_told_where_the_sheath_is_stripped() {
    let mut prj = on_two_strips(false);
    let an = Analysis::build(&prj);
    let told = |an: &Analysis| an.routing.problems.iter().filter(|p| p.message.contains("are not laid")).map(|p| p.message.clone()).collect::<Vec<_>>();
    assert!(told(&an).is_empty(), "the check of the layout tells it: {:?}", told(&an));
    let end = usize::from(an.routing.item("-W1").unwrap().ends[1].tag == "-X1");
    let mark = ControlPoint { enclosure: prj.layout.enclosures[0].id, at: [100.0, 755.0, 40.0], on: None, slant: false, auto: false, joint: None };
    manual::strip(&mut prj, &an.routing, "-W1", end, Some(mark)).unwrap();
    let an = Analysis::build(&prj);
    assert!(told(&an).len() == 1 && told(&an)[0].contains("-X2:PE"), "{:?}", told(&an));
}

#[test]
fn a_hose_follows_another_one() {
    let ex = openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == "pump_room").unwrap();
    let mut prj = (ex.build)();
    let an = Analysis::build(&prj);
    let inside: Vec<&RoutedItem> = an.routing.items.iter().filter(|i| i.kind == RouteKind::Tube && i.routed() && i.enclosures.len() == 1).collect();
    let (lead, next) = (inside[0], inside[1]);
    manual::insert_near(&mut prj, &an.routing, &lead.key, lead.points[lead.points.len() / 2]).unwrap();
    manual::follow(&mut prj, &an.routing, &an.wiring, &next.key, &lead.key).unwrap();
    let after = Analysis::build(&prj);
    let (a, b) = (after.routing.item(&lead.key).unwrap(), after.routing.item(&next.key).unwrap());
    assert!(a.routed() && b.routed() && !a.controls.is_empty() && a.control_error.is_none(), "{:?}", a.control_error);
    assert!(b.follows.as_deref() == Some(lead.key.as_str()) && b.control_error.is_none(), "{:?}", b.control_error);
}

#[test]
fn a_point_too_near_an_end_is_left_out_and_the_others_lead_on() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let it = an.routing.item(LEAD).unwrap();
    let (e, end) = (&prj.layout.enclosures[0], it.points[it.points.len() - 1]);
    let v = panel::point_on_face(e, Face::Plate, end);
    let near = ControlPoint { at: [v[0], v[1] - 6.0, 0.0], ..plate(&prj, 0.0, 0.0) };
    lay(&mut prj, LEAD, &[(300.0, 460.0), (300.0, 560.0)]);
    manual::insert(&mut prj, &an.routing, LEAD, 2, near).unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    let it = an.routing.item(LEAD).unwrap();
    assert_eq!(it.missed, [2], "{:?}", it.control_error);
    assert!(it.automatic.is_empty() && it.controls[..2].iter().all(|q| passes(it, *q)), "{:?}", it.points);
}

#[test]
fn a_wire_that_stays_on_the_door_takes_control_points_there_only() {
    let ex = openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == "mounting_planes").unwrap();
    let mut prj = (ex.build)();
    let an = Analysis::build(&prj);
    let jumper = an.routing.items.iter().find(|i| i.points.is_empty()).unwrap().key.clone();
    let p = plate(&prj, 100.0, 100.0);
    assert!(manual::insert(&mut prj, &an.routing, &jumper, 0, p).is_err());
    assert!(manual::lay(&mut prj, &an.routing, &jumper, vec![p], false).is_err());
    assert!(manual::control(&prj.layout, &jumper).is_none());
    manual::insert_near(&mut prj, &an.routing, &jumper, [100.0; 3]).unwrap();
    assert!(manual::control(&prj.layout, &jumper).unwrap().points[0].on_door());
}

#[test]
fn a_wire_follows_another_one_between_two_places_only() {
    let mut prj = followed();
    let an = Analysis::build(&prj);
    let whole = beside(an.routing.item(FIRST).unwrap(), an.routing.item(LEAD).unwrap(), 12.0);
    let from = manual::joint_at(&prj, &an.routing, LEAD, an.routing.item(LEAD).unwrap().controls[0]).unwrap();
    manual::join(&mut prj, &an.routing, FIRST, Joint::From, Some(from), 0).unwrap();
    let to = plate(&prj, 300.0, 470.0);
    manual::join(&mut prj, &an.routing, FIRST, Joint::To, Some(to), 0).unwrap();
    let an = Analysis::build(&prj);
    // A point of its own after it leaves the other one.
    let own = plate(&prj, 340.0, 540.0);
    assert_eq!(manual::insert(&mut prj, &an.routing, FIRST, 2, own), Ok(2));
    let an = openecraft_analysis::checked_analysis(&prj);
    let (it, lead) = (an.routing.item(FIRST).unwrap(), an.routing.item(LEAD).unwrap());
    assert_eq!((it.control_error.as_ref(), it.follows.as_deref(), it.controls.len()), (None, Some(LEAD), 3));
    assert!(passes(it, it.controls[2]), "{:?}", it.points);
    let part = beside(it, lead, 12.0);
    assert!(part > 0.2 && part < whole - 0.1, "{part} of {whole}");
    // The joints lie on the other route, also when it is laid another way.
    assert!(passes(lead, it.controls[0]) && passes(lead, it.controls[1]));
    lay(&mut prj, SECOND, &[]);
    let moved = plate(&prj, 300.0, 440.0);
    manual::put(&mut prj, &an.routing, LEAD, 1, moved).unwrap();
    let an = Analysis::build(&prj);
    let (it, lead) = (an.routing.item(FIRST).unwrap(), an.routing.item(LEAD).unwrap());
    assert!(passes(lead, it.controls[1]) && beside(it, lead, 12.0) > 0.2, "{:?}", it.points);
    // Without the other one its own points lead it; a point on the stretch beside it ends
    // the following.
    let mut alone = prj.clone();
    alone.layout.route_rules.retain(|r| r.route().is_none_or(|k| *k != *LEAD));
    let kept = manual::hands(&alone.layout, &|k| k != LEAD).remove(FIRST).unwrap();
    assert!(kept.leader.is_none() && kept.points.len() == 3);
    let mid = plate(&prj, 220.0, 450.0);
    manual::insert(&mut prj, &an.routing, FIRST, 1, mid).unwrap();
    let c = manual::control(&prj.layout, FIRST).unwrap();
    assert!(c.follow.is_none() && c.points.iter().all(|p| p.joint.is_none()));
}

#[test]
fn the_joints_of_a_route_go_with_it() {
    let mut prj = followed();
    let an = Analysis::build(&prj);
    assert!(manual::join(&mut prj, &an.routing, LEAD, Joint::From, None, 0).is_err(), "it follows none");
    let (a, b, own) = (plate(&prj, 200.0, 460.0), plate(&prj, 300.0, 500.0), plate(&prj, 100.0, 440.0));
    manual::join(&mut prj, &an.routing, FIRST, Joint::To, Some(b), 0).unwrap();
    manual::join(&mut prj, &an.routing, FIRST, Joint::From, Some(a), 0).unwrap();
    manual::insert(&mut prj, &an.routing, FIRST, 0, own).unwrap();
    let c = manual::control(&prj.layout, FIRST).unwrap().clone();
    assert_eq!(c.points.iter().map(|p| p.joint).collect::<Vec<_>>(), [None, Some(Joint::From), Some(Joint::To)]);
    // Turned round it goes over to the other one where it left it.
    let mut turned = c.clone();
    turned.turn();
    assert_eq!(turned.points.iter().map(|p| (p.joint, p.at)).collect::<Vec<_>>(), [(Some(Joint::From), b.at), (Some(Joint::To), a.at), (None, own.at)]);
    // Moved it stays what it is; without both it follows all its way again.
    manual::put(&mut prj, &an.routing, FIRST, 1, b).unwrap();
    assert_eq!(manual::control(&prj.layout, FIRST).unwrap().points[1].joint, Some(Joint::From));
    manual::join(&mut prj, &an.routing, FIRST, Joint::From, None, 0).unwrap();
    manual::join(&mut prj, &an.routing, FIRST, Joint::To, None, 0).unwrap();
    let c = manual::control(&prj.layout, FIRST).unwrap();
    assert!(c.points.is_empty() && c.follow.is_some());
}

#[test]
fn a_cable_too_stiff_for_its_room_is_laid_tighter_and_told() {
    let mut prj = demo_project();
    let told = |an: &Analysis| an.routing.problems.iter().any(|p| p.message.contains("-W1") && p.message.contains("it is laid with"));
    while !told(&Analysis::build(&prj)) {
        prj.layout.routing.bend_cable += 1.0;
        assert!(prj.layout.routing.bend_cable < 60.0);
    }
    let an = Analysis::build(&prj);
    let it = an.routing.item("-W1").unwrap();
    assert!(it.routed() && it.radii.iter().any(|r| *r < it.bend_radius), "{:?}", it.radii);
    let mid = manual::point_at(&prj, 0, it.points[it.points.len() / 2], 0.0, f32::INFINITY);
    assert_eq!(manual::insert(&mut prj, &an.routing, "-W1", 0, mid), Ok(0));
    let an = Analysis::build(&prj);
    let it = an.routing.item("-W1").unwrap();
    assert!(it.routed() && told(&an) && it.radii.iter().any(|r| *r < it.bend_radius), "{:?}", it.radii);
}

#[test]
fn a_point_close_beside_a_connection_leads_no_wire_across_the_cabinet() {
    let mut prj = demo_project();
    prj.layout.routing.bend_wire = 12.0;
    let an = Analysis::build(&prj);
    let start = an.routing.item(LEAD).unwrap().ends[0].point.unwrap();
    let mut long = Vec::new();
    for (dx, dy) in [(15.0, 0.0), (30.0, 0.0), (45.0, 0.0), (15.0, 60.0), (30.0, 60.0), (-15.0, 60.0), (-30.0, 0.0), (0.0, 80.0)] {
        let mut prj = prj.clone();
        let p = manual::point_at(&prj, 0, [start[0] + dx, start[1] + dy, start[2]], 0.0, 0.0);
        manual::insert(&mut prj, &an.routing, LEAD, 0, p).unwrap();
        let an = Analysis::build(&prj);
        let it = an.routing.item(LEAD).unwrap();
        let to: f32 = it.points.windows(2).take_while(|s| dist(s[0], it.controls[0]) > 0.1).map(|s| dist(s[0], s[1])).sum();
        if it.missed.is_empty() && to > 300.0 {
            long.push((dx, dy, to));
        }
    }
    assert!(long.is_empty(), "{long:?}");
}

#[test]
fn a_wire_that_follows_makes_no_way_back_to_the_start_of_the_other_one() {
    let (lead, key) = ("-T1:M|-K1:A2", "-F1:2|-T1:L");
    let mut prj = demo_project();
    // From -K1 down, to the right below -F1 and up again to -T1: it starts nearer to -F1:2
    // than it passes it.
    lay(&mut prj, lead, &[(235.0, 540.0), (100.0, 540.0)]);
    let an = Analysis::build(&prj);
    manual::follow(&mut prj, &an.routing, &an.wiring, key, lead).unwrap();
    let an = Analysis::build(&prj);
    let it = an.routing.item(key).unwrap();
    let start = it.ends[0].point.unwrap();
    let back = it.points.iter().map(|q| q[0]).fold(f32::INFINITY, f32::min);
    assert!(it.follows.is_some() && back > start[0] - 45.0, "from {start:?}: {:?}", it.points);
}

/// Out of the terminal strip to a point below its connections: the cable is bent tighter to get
/// round the strip, and that is told; it does not turn back on the spot and run through it.
#[test]
fn a_cable_does_not_turn_back_through_the_strip_it_comes_from() {
    let mut prj = demo_project();
    lay(&mut prj, "-W1", &[(200.0, 570.0), (400.0, 570.0)]);
    let an = openecraft_analysis::checked_analysis(&prj);
    let it = an.routing.item("-W1").unwrap();
    let back = |p: &[V3]| { let (u, v): (V3, V3) = (std::array::from_fn(|k| p[1][k] - p[0][k]), std::array::from_fn(|k| p[2][k] - p[1][k])); (0..3).map(|k| u[k] * v[k]).sum::<f32>() / (dist(p[0], p[1]) * dist(p[1], p[2])) < -0.7 };
    assert!(!it.points.windows(3).any(back), "{:?}", it.points);
    assert!(it.control_error.as_ref().is_some_and(|m| m.contains("it is laid with 16 mm")), "{:?}", it.control_error);
}

/// A cable over a mounting rail between two points close to it: its bends have no room there, it
/// goes round the end of the rail, and that is told. Along the rail there is nothing to tell.
#[test]
fn a_detour_for_the_bends_at_the_control_points_is_told() {
    let told = |points: [(f32, f32); 2]| {
        let mut prj = demo_project();
        lay(&mut prj, "-W1", &points);
        let an = openecraft_analysis::checked_analysis(&prj);
        an.routing.item("-W1").unwrap().control_error.clone().unwrap_or_default()
    };
    let message = told([(300.0, 560.0), (300.0, 680.0)]);
    assert!(message.contains("control point 2 goes a long way round") && message.contains("33 mm"), "{message}");
    assert_eq!(told([(200.0, 690.0), (400.0, 690.0)]), "");
}

/// Laid by hand another way than the short one, the other route is led round: the wire that
/// follows it goes round with it, level as well as upright, and does not take the short way.
#[test]
fn a_wire_that_follows_goes_the_long_way_of_the_other_one() {
    for points in [[(140.0, 456.0), (400.0, 456.0)], [(300.0, 320.0), (300.0, 456.0)], [(300.0, 310.0), (300.0, 570.0)]] {
        let mut prj = demo_project();
        lay(&mut prj, LEAD, &points);
        let an = Analysis::build(&prj);
        manual::follow(&mut prj, &an.routing, &an.wiring, FIRST, LEAD).unwrap();
        let an = openecraft_analysis::checked_analysis(&prj);
        let (it, lead) = (an.routing.item(FIRST).unwrap(), an.routing.item(LEAD).unwrap());
        assert!(beside(lead, it, 25.0) > 0.9, "{points:?}: {:?} beside {:?}", it.points, lead.points);
        // Nowhere back in itself.
        let turns = |p: &[V3]| { let (u, v): (V3, V3) = (std::array::from_fn(|k| p[1][k] - p[0][k]), std::array::from_fn(|k| p[2][k] - p[1][k])); (0..3).map(|k| u[k] * v[k]).sum::<f32>() / (dist(p[0], p[1]) * dist(p[1], p[2])) };
        assert!(it.points.windows(3).all(|p| turns(p) > -0.8), "{points:?}: {:?}", it.points);
    }
}

#[test]
fn a_wire_that_follows_leaves_the_other_one_through_the_cable_ducts() {
    let (lead, key) = ("-K1:2|-X1:1", "-X1:PE|-T1:PE");
    let mut prj = demo_project();
    lay(&mut prj, lead, &[(300.0, 460.0), (300.0, 560.0)]);
    let an = Analysis::build(&prj);
    manual::follow(&mut prj, &an.routing, &an.wiring, key, lead).unwrap();
    let an = Analysis::build(&prj);
    let it = an.routing.item(key).unwrap();
    // No long stretch in front of the devices.
    let in_front: f32 = it.points.windows(2).filter(|s| s[0][2].min(s[1][2]) > 90.0).map(|s| dist(s[0], s[1])).sum();
    assert!(it.follows.is_some() && in_front < 100.0, "{in_front}: {:?}", it.points);
}

/// The wires of the demo and their lengths (mm) before routes could be laid by hand.
const DEMO_BEFORE: [(&str, f32); 26] = [
    ("-Q1:1|-F1:1", 768.8),
    ("-X1:PE|-T1:PE", 1049.2),
    ("-Q1:2|-K1:1", 340.5),
    ("-Q1:4|-K1:3", 346.5),
    ("-Q1:6|-K1:5", 352.5),
    ("-K1:2|-X1:1", 326.0),
    ("-K1:4|-X1:2", 329.8),
    ("-K1:6|-X1:3", 333.6),
    ("-F1:2|-T1:L", 1062.2),
    ("-T1:L+|-S1:11", 1421.0),
    ("-S1:11|-K1:53", 1412.1),
    ("-K1:53|-K1:83", 516.8),
    ("-K1:83|-S4:13", 1283.4),
    ("-T1:M|-K1:A2", 775.2),
    ("-K1:A2|-P1:X2", 1436.7),
    ("-P1:X2|-P2:X2", 305.0),
    ("-S1:12|-S2:11", 377.5),
    ("-S2:12|-S3:13", 705.0),
    ("-S3:13|-K1:13", 1147.7),
    ("-S3:14|-Q1:21", 1250.8),
    ("-Q1:21|-K1:14", 953.5),
    ("-Q1:22|-K1:A1", 328.5),
    ("-K1:54|-P1:X1", 1539.6),
    ("-K1:84|-A1:I0.2", 494.8),
    ("-S4:14|-A1:I0.1", 1498.6),
    ("-A2:Q0.1|-P2:X1", 1678.6),
];

#[test]
fn a_project_without_the_new_settings_keeps_its_routes_and_lengths() {
    let mut prj = demo_project();
    let rules = &prj.layout.routing;
    assert!(!rules.fill_from_floor && !rules.hinge_loop, "off by default");
    let lengths = |prj: &Project| -> Vec<(String, f32)> { Analysis::build(prj).wiring.iter().map(|w| (openecraft_core::routing3d::wire_key(w), w.length)).collect() };
    let same = |now: &[(String, f32)]| now.len() == DEMO_BEFORE.len() && now.iter().zip(DEMO_BEFORE).all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 0.1);
    let before = lengths(&prj);
    assert!(same(&before), "{before:?}");
    // Filled from their floor the ducts carry the same wires as long as before.
    prj.layout.routing.fill_from_floor = true;
    assert_eq!(lengths(&prj), before);
    // With the loop worked out only wires with an end on the door change.
    prj.layout.routing.hinge_loop = true;
    let on_door: Vec<bool> = Analysis::build(&prj).wiring.iter().map(|w| w.door != (None, None)).collect();
    let looped = lengths(&prj);
    assert!(looped.iter().zip(&before).zip(&on_door).all(|((a, b), door)| *door || a == b), "{looped:?}");
    assert!(looped != before);
}

/// The cores of a stripped cable run on the way it comes: they are laid again with it.
#[test]
fn the_cores_of_a_cable_go_along_when_its_way_changes() {
    let mut prj = demo_project();
    let first = Analysis::build(&prj);
    let it = first.routing.item("-W1").unwrap();
    let end = it.ends.iter().position(|e| e.cores.len() > 1).unwrap();
    let strip = manual::way(&prj, it)[3].0;
    manual::strip(&mut prj, &first.routing, "-W1", end, Some(strip)).unwrap();
    let mut db = QueryDb::default();
    let before = db.analyse(&prj);
    let cores: Vec<String> = before.routing.items.iter().filter(|i| i.core.is_some()).map(|i| i.key.clone()).collect();
    assert!(!cores.is_empty());
    let at = before.routing.item("-W1").unwrap().points[1];
    manual::insert_near(&mut prj, &before.routing, "-W1", at).unwrap();
    let quick = db.analyse_kept(&prj, &before.routing);
    assert!(cores.iter().all(|k| quick.routing.rerouted.contains(k)), "{cores:?}: {:?}", quick.routing.rerouted);
    let (kept, fresh) = (db.analyse(&prj), Analysis::build(&prj));
    for k in &cores {
        assert_eq!(kept.routing.item(k).map(|i| &i.points), fresh.routing.item(k).map(|i| &i.points), "{k}");
    }
}

/// How far the way `line` of a route runs beside `other`, both seen along `axis`.
fn strays(line: &[V3], other: &[V3], axis: usize) -> f32 {
    let flat = |q: &V3| std::array::from_fn(|k| if k == axis { 0.0 } else { q[k] });
    let other: Vec<V3> = other.iter().map(flat).collect();
    let steps = line.windows(2).flat_map(|s| (0..=20).map(|k| add(s[0], scale(sub(s[1], s[0]), k as f32 / 20.0))));
    steps.map(|q| other.windows(2).map(|s| grid::dist_to_segment(flat(&q), s[0], s[1])).fold(f32::INFINITY, f32::min)).fold(0.0, f32::max)
}

/// The first control point changes the way of an automatic route only where it is: it stays in
/// the cable ducts and runs round the devices as before, in the cabinet and on the door.
#[test]
fn the_first_control_point_leaves_the_rest_of_the_way_as_it_was() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let pos = panel::positions(&prj.layout);
    let way = |it: &RoutedItem| it.ways(&prj.layout, &pos).into_iter().flat_map(|w| w.points).collect::<Vec<V3>>();
    // A wire in the ducts, one over the hinge along the door, one on the door, the cable.
    for key in ["-K1:84|-A1:I0.2", "-S3:14|-Q1:21", "-K1:83|-S4:13", "-W1"] {
        let it = an.routing.item(key).unwrap();
        let was = way(it);
        let mut stretches: Vec<&[V3]> = was.windows(2).collect();
        stretches.sort_by(|a, b| dist(b[0], b[1]).total_cmp(&dist(a[0], a[1])));
        for s in &stretches[..3] {
            let mut prj = prj.clone();
            let at = add(s[0], scale(sub(s[1], s[0]), 0.4));
            let n = manual::insert_near(&mut prj, &an.routing, key, at).unwrap();
            let after = Analysis::build(&prj);
            let now = after.routing.item(key).unwrap();
            assert!(!now.controls.is_empty() && now.control_error.is_none(), "{key}: {:?}", now.control_error);
            assert!(strays(&[now.controls[n]; 2], &[at; 2], 2) < 2.5 * it.bend_radius, "{key}: {:?} {at:?}", now.controls[n]);
            let (now, off) = (way(now), 3.0 * it.bend_radius);
            assert!(strays(&now, &was, 2) < off && strays(&was, &now, 2) < off, "{key} at {at:?}: {was:?} {now:?}");
            // Removed, they all go.
            controls::remove_control(&mut prj, key, None).unwrap();
            assert_eq!(way(Analysis::build(&prj).routing.item(key).unwrap()), was);
        }
    }
}

/// So does one through the passage between two cabinets, and a thick cable that ends a little
/// beside its run: they have room for their bends.
#[test]
fn the_first_control_point_leaves_the_way_through_a_passage_and_to_a_gland() {
    let prj = (openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == "cabinet_lineup").unwrap().build)();
    let an = Analysis::build(&prj);
    let pos = panel::positions(&prj.layout);
    for key in ["=P1+CAB1-Q2:13|=P2+CAB2-T1:11", "=PLC+CAB1-A1:I0.3|=P2+CAB2-T1:14", "=P2-W1"] {
        let it = an.routing.item(key).unwrap();
        let way = |it: &RoutedItem| it.ways(&prj.layout, &pos).into_iter().flat_map(|w| w.points).collect::<Vec<V3>>();
        let was = way(it);
        let longest = was.windows(2).max_by(|a, b| dist(a[0], a[1]).total_cmp(&dist(b[0], b[1]))).unwrap();
        let mut prj = prj.clone();
        manual::insert_near(&mut prj, &an.routing, key, add(longest[0], scale(sub(longest[1], longest[0]), 0.45))).unwrap();
        let after = Analysis::build(&prj);
        let now = after.routing.item(key).unwrap();
        assert!(now.routed() && now.control_error.is_none(), "{key}: {:?}", now.control_error);
        let (now, off) = (way(now), 3.5 * it.bend_radius);
        assert!(strays(&now, &was, 2) < off && strays(&was, &now, 2) < off, "{key}: {} {} {was:?} {now:?}", strays(&now, &was, 2), strays(&was, &now, 2));
    }
}

/// Laid click by click only the places clicked lead a route: the automatic routing lays it anew between them and
/// on from the last one, not back along the way it had.
#[test]
fn a_route_laid_click_by_click_is_led_by_the_places_clicked_alone() {
    let mut prj = demo_project();
    let key = "-K1:84|-A1:I0.2";
    let place = |prj: &mut Project, x: f32, y: f32, beside: Option<usize>| {
        let an = Analysis::build(prj);
        let p = plate(prj, x, y);
        manual::place_beside(prj, &an.routing, key, p, beside.map(|n| (n, false)), &[]).unwrap()
    };
    let an = Analysis::build(&prj);
    let v = panel::point_on_face(&prj.layout.enclosures[0], Face::Plate, *an.routing.item(key).unwrap().points.last().unwrap());
    let first = place(&mut prj, 60.0, 470.0, None);
    let second = place(&mut prj, v[0], v[1] + 70.0, Some(first));
    let c = manual::control(&prj.layout, key).unwrap();
    assert!((first, second, c.points.len()) == (0, 1, 2) && c.auto_end && c.points.iter().all(|p| p.auto), "{c:?}");
    let an = Analysis::build(&prj);
    let it = an.routing.item(key).unwrap();
    assert!(it.control_error.is_none() && it.missed.is_empty(), "{:?}", it.control_error);
    // From the last one straight to its end.
    let off = |s: &[V3], q: V3| (0..=20).map(|n| dist(add(s[0], scale(sub(s[1], s[0]), n as f32 / 20.0)), q)).fold(f32::INFINITY, f32::min);
    let i = (1..it.points.len()).min_by(|x, y| off(&it.points[x - 1..=*x], it.controls[1]).total_cmp(&off(&it.points[y - 1..=*y], it.controls[1]))).unwrap();
    let left = dist(it.controls[1], it.points[i]) + it.points[i..].windows(2).map(|s| dist(s[0], s[1])).sum::<f32>();
    assert!(left < 3.0 * dist(it.controls[1], *it.points.last().unwrap()), "{left} {:?}", it.points);
}

/// From the last point in the cabinet the automatic routing leads a wire to the hinge through the cable ducts, whichever
/// of its ends is on the door.
#[test]
fn a_wire_to_the_door_runs_on_to_the_hinge_through_the_ducts() {
    let mut prj = demo_project();
    for key in ["-T1:L+|-S1:11", "-K1:83|-S4:13"] {
        let an = Analysis::build(&prj);
        let p = ControlPoint { at: [554.0, 200.0, 25.0], ..plate(&prj, 0.0, 0.0) };
        manual::place_beside(&mut prj, &an.routing, key, p, None, &[]).unwrap();
        let an = Analysis::build(&prj);
        let it = an.routing.item(key).unwrap();
        let (last, q) = (it.points.len() - 1, manual::shown_at(&prj, &p, it.diameter / 2.0).unwrap());
        // (All its way in the cabinet: from the point on it leaves their depth at the hinge only.)
        let n = (0..last).min_by(|x, y| dist(it.points[*x], q).total_cmp(&dist(it.points[*y], q))).unwrap();
        let out = it.points[n..].iter().filter(|v| v[0] - q[0] > -480.0 && v[2] - q[2] > 40.0).count();
        assert!(it.control_error.is_none() && out == 0, "{key} {:?} {:?}", it.control_error, it.points);
    }
}

/// What the automatic routing lays of a wire led by hand runs as one without control points: straight out of
/// its connection point and through the cable ducts, not aslant to the point over their walls. A connection point
/// higher than the ducts (-A2) is left in right angles.
#[test]
fn a_wire_led_by_hand_runs_straight_out_of_its_device_and_in_the_ducts() {
    for key in ["-K1:A2|-P1:X2", "-A2:Q0.1|-P2:X1"] {
        let mut prj = demo_project();
        let an = Analysis::build(&prj);
        let p = ControlPoint { at: [20.0, 375.0, 30.0], auto: true, ..plate(&prj, 0.0, 0.0) };
        manual::place_beside(&mut prj, &an.routing, key, p, None, &[]).unwrap();
        let an = Analysis::build(&prj);
        let it = an.routing.item(key).unwrap();
        let way = it.stretches()[0].1.to_vec();
        let square = |s: &[V3]| sub(s[1], s[0]).iter().any(|v| v.abs() > 0.98 * dist(s[0], s[1]));
        assert!(it.control_error.is_none() && way[1][1] - way[0][1] > 0.98 * dist(way[0], way[1]) && way.windows(2).all(square), "{key} {:?} {way:?}", it.control_error);
        let e = &prj.layout.enclosures[0];
        let pos = panel::positions(&prj.layout)[0];
        let ducts: Vec<_> = e.items.iter().filter(|i| i.kind == panel::ItemKind::Duct && i.face == Face::Plate).map(|i| i.rect()).collect();
        let bare = |s: &[V3]| (0..50).filter(|n| !ducts.iter().any(|r| r.contains(e.over_plate(sub(add(s[0], scale(sub(s[1], s[0]), *n as f32 / 50.0)), pos)).0))).count() as f32 / 50.0 * dist(s[0], s[1]);
        // From the device into the duct below it only, up to where it leaves for the hinge.
        let on = way.windows(2).position(|s| dist(s[0], it.controls[0]) + dist(it.controls[0], s[1]) < dist(s[0], s[1]) + 0.5).unwrap();
        let bare: f32 = way[..=on].iter().copied().chain([it.controls[0]]).collect::<Vec<_>>().windows(2).map(bare).sum();
        assert!(bare < 90.0, "{key} {bare} {way:?}");
    }
}

/// Its point lies in the lower corner, both of its ends are above that: it turns round there on two lanes of the duct
/// on the left, and does not leave the ducts for the room its bends take.
#[test]
fn a_wire_turns_round_at_a_point_within_the_cable_ducts() {
    const KEY: &str = "-A2:Q0.1|-P2:X1";
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let points = vec![ControlPoint { at: [13.0, 741.0, 25.8], auto: true, ..plate(&prj, 0.0, 0.0) }, ControlPoint { on: Some(Surface::Face(Face::Door)), at: [37.5, 578.0, 0.0], auto: true, ..plate(&prj, 0.0, 0.0) }];
    manual::lay(&mut prj, &an.routing, KEY, points, false).unwrap();
    prj.edit_control(KEY, |c| {
        c.auto_end = true;
        c.points.iter_mut().for_each(|p| p.auto = true);
    });
    let an = Analysis::build(&prj);
    let it = an.routing.item(KEY).unwrap();
    let way = it.stretches()[0].1.to_vec();
    // From the duct below the device on only in the ducts on the left and at the bottom.
    let across = |s: &[V3]| s[0][0].min(s[1][0]) > 70.0 && (s[0][1] - s[1][1]).abs() > 80.0;
    assert!(it.control_error.is_none() && !way.windows(2).any(across), "{:?} {way:?}", it.control_error);
}

/// A stiff cable is bent tighter where that leads it on through the cable ducts: no loop in front of them.
#[test]
fn a_cable_goes_on_from_a_point_through_the_ducts_without_a_loop() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let p = ControlPoint { at: [20.0, 667.0, 22.9], auto: true, ..plate(&prj, 0.0, 0.0) };
    manual::place_beside(&mut prj, &an.routing, "-W1", p, None, &[]).unwrap();
    let an = Analysis::build(&prj);
    let it = an.routing.item("-W1").unwrap();
    // (Its strip is above the duct and its gland below: nothing leads it higher than the strip.)
    let highest = it.points.iter().map(|q| q[1]).fold(f32::INFINITY, f32::min);
    let ends = it.points[0][1].min(it.points[it.points.len() - 1][1]);
    assert!(it.control_error.is_none() && highest > ends - 5.0, "{:?} {:?}", it.control_error, it.points);
}

/// The first point is on the door: a wire is laid from the device there through the first and the second point
/// and over the hinge from that. Laid the other way round it runs back through the cable ducts, not over the open door.
#[test]
fn a_wire_from_the_door_runs_through_its_points_as_they_were_set_and_in_the_ducts() {
    const KEY: &str = "-K1:83|-S4:13";
    let on_door = |prj: &Project, y: f32| ControlPoint { on: Some(Surface::Face(Face::Door)), at: [50.0, y, 0.0], auto: true, ..plate(prj, 0.0, 0.0) };
    let ducts: Vec<_> = demo_project().layout.enclosures[0].items.iter().filter(|i| i.kind == panel::ItemKind::Duct && i.face == Face::Door).cloned().collect();
    for back in [true, false] {
        let mut prj = demo_project();
        let (first, second) = (on_door(&prj, 352.0), on_door(&prj, 730.0));
        let an = Analysis::build(&prj);
        manual::place_beside(&mut prj, &an.routing, KEY, first, None, &[]).unwrap();
        prj.edit_control(KEY, |c| c.auto_end = true);
        let an = Analysis::build(&prj);
        assert!(manual::laid_from_end(&prj, an.routing.item(KEY).unwrap(), 0));
        manual::place_beside(&mut prj, &an.routing, KEY, second, Some((0, back)), &[]).unwrap();
        prj.edit_control(KEY, |c| c.auto_end = true);
        let points = manual::control(&prj.layout, KEY).unwrap().points;
        assert_eq!(points[usize::from(back)].at, first.at);
        let an = Analysis::build(&prj);
        let it = an.routing.item(KEY).unwrap();
        let pos = panel::positions(&prj.layout);
        let way = it.ways(&prj.layout, &pos).into_iter().find(|w| w.door.is_some()).unwrap().points.to_vec();
        // (Beside the ducts only from the device into them and on to the hinge.)
        let within = |q: &[f32; 3]| ducts.iter().any(|d| (d.x - 0.5..=d.x + d.w + 0.5).contains(&(q[0] - pos[0][0])) && (d.y - 0.5..=d.y + d.h + 0.5).contains(&(q[1] - pos[0][1])));
        let outside: f32 = way.windows(2).filter(|s| !(within(&s[0]) && within(&s[1]))).map(|s| dist(s[0], s[1])).sum();
        assert!(outside < 200.0, "{back} {outside} {way:?}");
        assert!([352.0, 730.0].iter().all(|y| way.iter().any(|q| dist(*q, [pos[0][0] + 50.0, pos[0][1] + y, q[2]]) < 1.0)), "{back} {way:?}");
    }
}

/// A wire follows one route out of a full duct, the automatic routing takes over, and further on it follows a second
/// one (#1518): one rule with two stretches beside other routes, the way between them laid by the automatic routing.
#[test]
fn a_wire_follows_one_route_and_further_on_another_one() {
    let mut prj = demo_project();
    lay(&mut prj, LEAD, &[(140.0, 460.0), (300.0, 460.0), (300.0, 560.0)]);
    lay(&mut prj, SECOND, &[(420.0, 460.0), (420.0, 560.0)]);
    let an = Analysis::build(&prj);
    manual::follow(&mut prj, &an.routing, &an.wiring, FIRST, LEAD).unwrap();
    let an = Analysis::build(&prj);
    let lead = an.routing.item(LEAD).unwrap();
    let (from, to) = (manual::joint_at(&prj, &an.routing, LEAD, lead.controls[0]).unwrap(), manual::joint_at(&prj, &an.routing, LEAD, lead.controls[1]).unwrap());
    // Beside the second one only once it leaves the first one somewhere.
    let second = an.routing.item(SECOND).unwrap();
    let (on, off) = (manual::joint_at(&prj, &an.routing, SECOND, second.controls[0]).unwrap(), manual::joint_at(&prj, &an.routing, SECOND, second.controls[1]).unwrap());
    assert!(manual::follow_further(&mut prj, &an.routing, &an.wiring, FIRST, SECOND, on, Some(off)).unwrap_err().contains("up to its end"));
    manual::join(&mut prj, &an.routing, FIRST, Joint::From, Some(from), 0).unwrap();
    manual::join(&mut prj, &an.routing, FIRST, Joint::To, Some(to), 0).unwrap();
    let an = Analysis::build(&prj);
    assert_eq!(manual::follow_further(&mut prj, &an.routing, &an.wiring, FIRST, SECOND, on, Some(off)), Ok(1));
    let rule = prj.layout.laying_rule(FIRST).unwrap();
    assert_eq!(rule.leaders().map(|l| l.as_str()).collect::<Vec<_>>(), [LEAD, SECOND]);
    let an = openecraft_analysis::checked_analysis(&prj);
    let item = |k: &str| an.routing.item(k).unwrap();
    let it = item(FIRST);
    assert!(it.control_error.is_none() && it.missed.is_empty() && it.follows.as_deref() == Some(LEAD), "{:?} {:?}", it.control_error, it.missed);
    let near = |other: &RoutedItem| beside(it, other, (it.diameter + other.diameter) / 2.0 + 1.6 * manual::LAID_GAP + 1.0);
    // (It goes over to the second one where it comes out of the cable duct, not at its very beginning.)
    assert!(near(item(LEAD)) > 0.1 && near(item(SECOND)) > 0.05, "{} {} {:?}", near(item(LEAD)), near(item(SECOND)), it.points);
    // The second one goes along when it is laid another way.
    let right = |an: &Analysis| an.routing.item(FIRST).unwrap().points.iter().map(|q| q[0]).fold(0.0, f32::max);
    let before = right(&an);
    let mut db = QueryDb::default();
    let earlier = db.analyse(&prj);
    for (n, y) in [(0, 460.0), (1, 560.0)] {
        let p = plate(&prj, 460.0, y);
        manual::put(&mut prj, &an.routing, SECOND, n, p).unwrap();
    }
    // Also where only what changed is routed again.
    let quick = db.analyse_kept(&prj, &earlier.routing);
    assert!(quick.routing.rerouted.iter().any(|k| k == FIRST), "{:?}", quick.routing.rerouted);
    let an = Analysis::build(&prj);
    // (It may change over to the other side of that one.)
    assert!((right(&an) - before - 40.0).abs() < 15.0, "{before} {}", right(&an));
    // They cannot follow each other; the further stretch can go again.
    assert!(manual::follow(&mut prj, &an.routing, &an.wiring, SECOND, FIRST).unwrap_err().contains("cannot follow each other"));
    // Without the place where it leaves the first one only the second one is left, with its own places.
    let mut left = prj.clone();
    assert!(manual::join(&mut left, &an.routing, FIRST, Joint::To, None, 0).unwrap_err().contains("up to its end"));
    assert_eq!(controls::remove_control(&mut left, FIRST, Some(1)), Ok(2));
    let c = manual::control(&left.layout, FIRST).unwrap();
    assert!(c.then.is_empty() && c.points.len() == 2 && c.follow.as_deref() == Some(SECOND), "{c:?}");
    // Another route for the first stretch leaves the further one.
    let mut other = prj.clone();
    manual::lead_stretch(&mut other, &an.routing, &an.wiring, FIRST, 0, Some(SECOND)).unwrap();
    let c = manual::control(&other.layout, FIRST).unwrap();
    assert!(c.then.len() == 1 && c.points.len() == 4 && c.follow.as_deref() == Some(SECOND), "{c:?}");
    manual::lead_stretch(&mut prj, &an.routing, &an.wiring, FIRST, 1, None).unwrap();
    let c = manual::control(&prj.layout, FIRST).unwrap();
    assert!(c.then.is_empty() && c.points.len() == 2 && c.follow.as_deref() == Some(LEAD), "{c:?}");
}
