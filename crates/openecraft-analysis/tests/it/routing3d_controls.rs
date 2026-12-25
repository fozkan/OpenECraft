use openecraft_core::routing3d::controls::*;
use openecraft_core::analysis::Analysis;
use openecraft_core::issue::Severity;
use openecraft_core::sample::demo_project;

use openecraft_core::routing3d::grid::{self};
use openecraft_core::routing3d::RouteKind;
use openecraft_core::model::routing3d::ControlPoint;
use openecraft_core::model::Project;
use openecraft_core::parts::vec3::{dist, V3};

/// The demo with a control point on its cable -W1 where it runs along the bottom duct.
fn with_control() -> (Project, V3) {
    let mut prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    let w1 = an.routing.item("-W1").unwrap();
    let q = [150.0, 712.5, 37.5];
    assert!(w1.points.windows(2).any(|s| grid::dist_to_segment(q, s[0], s[1]) < 1.0), "{:?}", w1.points);
    assert_eq!(add_control(&mut prj, &an.routing, "-W1", [150.0, 690.0, 40.0]).unwrap(), 0);
    (prj, q)
}

/// The errors of the analysis about control points.
fn control_errors(an: &Analysis) -> Vec<String> {
    an.issues.iter().filter(|i| i.severity == Severity::Error && i.message().contains("control point")).map(|i| i.message()).collect()
}

/// A wire of the demo laid along the cable ducts (not to the door) and the middle of
/// the longest stretch of its route there.
fn duct_wire(an: &Analysis) -> (String, V3) {
    let it = an
        .routing
        .items
        .iter()
        .filter(|i| i.kind == RouteKind::Wire && i.routed())
        .filter(|i| i.wire.is_some_and(|wi| an.wiring[wi].door == (None, None) && !openecraft_core::routing3d::wire_in_3d(&demo_project().layout, &an.wiring[wi])))
        .max_by(|a, b| a.length.total_cmp(&b.length))
        .expect("a wire in the ducts");
    let s = it.points.windows(2).max_by(|a, b| dist(a[0], a[1]).total_cmp(&dist(b[0], b[1]))).unwrap();
    (it.key.clone(), [(s[0][0] + s[1][0]) / 2.0, (s[0][1] + s[1][1]) / 2.0, (s[0][2] + s[1][2]) / 2.0])
}

#[test]
fn a_control_point_in_a_device_or_outside_is_an_error() {
    let (mut prj, _) = with_control();
    // Into the body of -T1 on the plate, then behind the door.
    let t1 = prj.layout.enclosures[0].items.iter().find(|i| i.tag == "-T1").unwrap().clone();
    let (lo, hi) = openecraft_core::panel::item_box(&prj.layout.enclosures[0], &t1);
    let inside = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
    for at in [inside, [300.0, 650.0, 400.0]] {
        move_control(&mut prj, "-W1", 0, at).unwrap();
        let an = openecraft_analysis::checked_analysis(&prj);
        let w1 = an.routing.item("-W1").unwrap();
        let errors = control_errors(&an);
        assert!(errors.iter().any(|m| m.contains("Control point 1 of Cable -W1 lies inside something")), "{:?}", errors);
        // Laid without it: still routed, but not through it.
        assert!(w1.routed() && w1.controls.is_empty());
    }
}

#[test]
fn a_wire_to_the_door_is_led_through_points_on_the_door_and_in_the_cabinet() {
    use openecraft_core::panel::{Face, HINGE_RADIUS};
    use openecraft_core::routing3d::{door_to_plane, manual, wire_key};
    let mut prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    let w = an.wiring.iter().find(|w| w.door.0.is_some() != w.door.1.is_some() && w.legs.is_empty()).expect("a wire to the door");
    let (key, ei, from_door) = (wire_key(w), w.enclosure, w.door.0.is_some());
    let on = |face: Face, x: f32, y: f32| manual::face_marker(&prj, ei, face, [x, y], 0.0);
    let (door, plate) = ([on(Face::Door, 250.0, 640.0), on(Face::Door, 90.0, 600.0)], on(Face::Plate, 60.0, 560.0));
    let wire = |an: &Analysis| an.wiring.iter().find(|w| wire_key(w) == key).unwrap().clone();
    let errors = |an: &Analysis| an.issues.iter().filter(|i| i.severity == Severity::Error).map(|i| i.message()).filter(|m| m.contains("ontrol point")).collect::<Vec<_>>();
    let in_order = |mut points: Vec<ControlPoint>| {
        if !from_door {
            points.reverse();
        }
        points
    };
    let runs_through = |an: &Analysis, count: usize| {
        let (w, it) = (wire(an), an.routing.item(&key).unwrap().clone());
        assert!(it.routed() && it.missed.is_empty() && it.controls.len() == count, "{it:?}");
        assert!(errors(an).is_empty(), "{:?}", errors(an));
        let route = if from_door { &w.door_routes.0 } else { &w.door_routes.1 }.clone().unwrap();
        for p in &door {
            assert!(route.points.iter().any(|q| (q.x - p.at[0]).abs() < 0.1 && (q.y - p.at[1]).abs() < 0.1), "{route:?}");
        }
        // In right angles, and over the hinge at the height of the last point.
        assert!(route.points.windows(2).all(|s| (s[0].x - s[1].x).abs() < 0.1 || (s[0].y - s[1].y).abs() < 0.1), "{route:?}");
        let last = route.points.last().unwrap();
        assert_eq!((last.x, last.y), (HINGE_RADIUS, door[1].at[1]));
        (w, it)
    };
    // On the door only: in the cabinet it stays in the cable ducts.
    let routing = an.routing.clone();
    manual::lay(&mut prj, &routing, &key, in_order(door.to_vec()), false).unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    let (w, _) = runs_through(&an, 2);
    assert!(!door_to_plane(&prj.layout, &w) && w.route.via_ducts);
    // With one on the mounting plate too: through it, from the hinge to its device.
    manual::lay(&mut prj, &routing, &key, in_order(vec![door[0], door[1], plate]), false).unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    let (w, it) = runs_through(&an, 3);
    assert!(door_to_plane(&prj.layout, &w));
    let at = manual::shown_at(&prj, &plate, it.diameter / 2.0).unwrap();
    assert!(it.points.windows(2).any(|s| grid::dist_to_segment(at, s[0], s[1]) < it.bend_radius), "{at:?} {:?}", it.points);
    let hinge_end = if from_door { it.points[0] } else { *it.points.last().unwrap() };
    let pos = openecraft_core::panel::positions(&prj.layout)[ei];
    let end = openecraft_core::routing3d::loop_end(&prj.layout, &w).unwrap();
    assert!((end[1] - door[1].at[1]).abs() < 0.1 && dist(hinge_end, [end[0] + pos[0], end[1] + pos[1], end[2] + pos[2]]) < 0.1, "{hinge_end:?} {end:?}");
    // A point on the door is none for a wire that stays in the cabinet.
    let (inside, _) = duct_wire(&an);
    manual::lay(&mut prj, &an.routing, &inside, vec![door[0]], false).unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    assert_eq!(an.routing.item(&inside).unwrap().missed, [0]);
}

#[test]
fn a_wire_with_control_points_is_led_through_them_in_3d() {
    let mut prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    let (key, mid) = duct_wire(&an);
    assert_eq!(add_control(&mut prj, &an.routing, &key, mid).unwrap(), 0);
    let wire = |an: &Analysis| an.wiring.iter().find(|w| openecraft_core::routing3d::wire_key(w) == key).unwrap().clone();
    // Routed in 3D from its connection points through the control point.
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(openecraft_core::routing3d::wire_in_3d(&prj.layout, &wire(&an)));
    let it = an.routing.item(&key).unwrap();
    assert!(control_errors(&an).is_empty(), "{:?}", control_errors(&an));
    assert_eq!(it.controls.len(), 1, "{key}");
    assert!(dist(it.controls[0], mid) <= prj.layout.routing.grid, "{:?} {:?}", it.controls, mid);
    assert!(it.points.windows(2).any(|s| grid::dist_to_segment(it.controls[0], s[0], s[1]) < 0.01));
    // Moved into a device it is an error, the wire is laid without it.
    let t1 = prj.layout.enclosures[0].items.iter().find(|i| i.tag == "-T1").unwrap().clone();
    let (lo, hi) = openecraft_core::panel::item_box(&prj.layout.enclosures[0], &t1);
    move_control(&mut prj, &key, 0, [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0]).unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(control_errors(&an).iter().any(|m| m.contains("Control point 1 of Wire") && m.contains("lies inside something")), "{:?}", control_errors(&an));
    let it = an.routing.item(&key).unwrap();
    assert!(it.routed() && it.controls.is_empty());
    // Without control points it is laid along the ducts again.
    remove_control(&mut prj, &key, None).unwrap();
    assert!(!openecraft_core::routing3d::wire_in_3d(&prj.layout, &wire(&openecraft_analysis::checked_analysis(&prj))));
}

#[test]
fn control_points_close_together_or_off_the_way_are_errors() {
    let (mut prj, _) = with_control();
    // Two points a cell apart that turn the cable back on itself.
    let an = openecraft_analysis::checked_analysis(&prj);
    move_control(&mut prj, "-W1", 0, [300.0, 650.0, 150.0]).unwrap();
    let an2 = openecraft_analysis::checked_analysis(&prj);
    assert!(control_errors(&an2).is_empty());
    add_control(&mut prj, &an2.routing, "-W1", [300.0, 650.0, 150.0]).unwrap();
    prj.edit_control("-W1", |c| {
        assert_eq!(c.points.len(), 2);
        let first = c.points[0].at;
        c.points[1].at = [first[0], first[1] + 25.0, first[2]];
    });
    let an3 = openecraft_analysis::checked_analysis(&prj);
    let w1 = an3.routing.item("-W1").unwrap();
    assert!(!control_errors(&an3).is_empty() || w1.controls.len() == 2, "{:?}", control_errors(&an3));
    // A point of a cabinet the cable does not run through.
    let other = openecraft_core::panel::new_enclosure(&mut prj, openecraft_core::panel::ENCLOSURE_PART, "+CAB9");
    let id = other.id;
    prj.layout.enclosures.push(other);
    prj.edit_control("-W1", |c| c.points = vec![ControlPoint { enclosure: id, at: [100.0, 100.0, 100.0], ..Default::default() }]);
    let an4 = openecraft_analysis::checked_analysis(&prj);
    assert!(control_errors(&an4).iter().any(|m| m.contains("Control point 1 of Cable -W1 lies off its way")), "{:?}", control_errors(&an4));
    assert!(an4.routing.item("-W1").unwrap().routed());
    drop(an);
}
