#![allow(unused_imports)]
use openecraft_core::routing3d::controls::*;
// uses of the module
use openecraft_core::routing3d::grid::{self, Request, Space, Way, PASSED};
use openecraft_core::routing3d::{Routing, RouteKind, RoutingRules};
use openecraft_core::model::routing3d::{ControlPoint, RouteControl};
use openecraft_core::model::Project;
use openecraft_core::panel;
use openecraft_core::parts::vec3::{add, dist, scale, sub, V3};
use openecraft_i18n::tr_fmt;
use std::collections::HashMap;
use openecraft_core::analysis::Analysis;
use openecraft_core::issue::Severity;
use openecraft_core::sample::demo_project;

/// The demo with a control point on its cable -W1 where it runs along the bottom duct.
fn with_control() -> (Project, V3) {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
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

#[test]
fn a_control_point_is_added_on_the_route_and_passed() {
    let (prj, q) = with_control();
    // Put on the route where it runs nearest to the point given, relative to the cabinet.
    let c = &prj.layout.laid()[0];
    assert_eq!((c.key.as_str(), c.points.len(), c.points[0].enclosure), ("-W1", 1, prj.layout.enclosures[0].id));
    assert!(dist(control_points(&prj, "-W1")[0], q) < 1.0, "{:?}", control_points(&prj, "-W1"));
    let an = Analysis::build(&prj);
    let w1 = an.routing.item("-W1").unwrap();
    assert!(w1.routed() && control_errors(&an).is_empty(), "{:?}", control_errors(&an));
    assert_eq!(w1.controls.len(), 1);
    assert!(dist(w1.controls[0], q) <= prj.layout.routing.grid, "{:?}", w1.controls);
    assert!(w1.points.windows(2).any(|s| grid::dist_to_segment(w1.controls[0], s[0], s[1]) < 0.01));
    // The project file keeps it.
    let back: openecraft_core::panel::Layout = serde_json::from_str(&serde_json::to_string(&prj.layout).unwrap()).unwrap();
    assert_eq!(back.laid(), prj.layout.laid());
    assert!(!serde_json::to_string(&openecraft_core::panel::Layout::default()).unwrap().contains("controls"));
}

#[test]
fn a_moved_control_point_leads_the_route_through_free_space() {
    let (mut prj, _) = with_control();
    let before = Analysis::build(&prj).routing.item("-W1").unwrap().length;
    let to = [300.0, 650.0, 150.0];
    move_control(&mut prj, "-W1", 0, to).unwrap();
    let an = Analysis::build(&prj);
    let w1 = an.routing.item("-W1").unwrap();
    assert!(control_errors(&an).is_empty(), "{:?}", control_errors(&an));
    assert_eq!(w1.controls.len(), 1);
    assert!(dist(w1.controls[0], to) <= prj.layout.routing.grid, "{:?}", w1.controls);
    assert!(w1.points.windows(2).any(|s| grid::dist_to_segment(w1.controls[0], s[0], s[1]) < 0.01));
    assert!(w1.length > before + 200.0, "{} {}", w1.length, before);
    // It keeps its bend radius: no bends closer than it.
    assert_eq!(grid::close_bends(&w1.points, 2.0 * w1.bend_radius), 0, "{:?}", w1.points);
    // Removed, the route is laid as before.
    assert_eq!(remove_control(&mut prj, "-W1", None).unwrap(), 1);
    assert!(prj.layout.laid().is_empty());
    let an = Analysis::build(&prj);
    assert!((an.routing.item("-W1").unwrap().length - before).abs() < 0.5);
}

#[test]
fn editing_control_points_checks_the_route_and_numbers() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    assert!(add_control(&mut prj, &an.routing, "-NONE", [0.0; 3]).is_err());
    assert!(move_control(&mut prj, "-W1", 0, [0.0; 3]).is_err());
    assert!(remove_control(&mut prj, "-W1", Some(0)).is_err());
    assert_eq!(remove_control(&mut prj, "-W1", None).unwrap(), 0);
    // A frozen route is released: the control point leads it.
    openecraft_core::routing3d::freeze(&mut prj, &an.routing, &["-W1".to_string()]);
    let w1 = an.routing.item("-W1").unwrap();
    let (a, b) = (w1.points[2], w1.points[3]);
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0];
    add_control(&mut prj, &an.routing, "-W1", mid).unwrap();
    assert!(prj.layout.frozen.iter().all(|f| f.key != "-W1"));
    // A second point before the first along the route goes first; given on a corner of
    // the route it goes back along the stretch by the bend radius (no room for the
    // arcs on the corner).
    add_control(&mut prj, &an.routing, "-W1", w1.points[1]).unwrap();
    let pts = control_points(&prj, "-W1");
    assert_eq!(pts.len(), 2);
    let off = dist(pts[0], w1.points[1]);
    assert!(off > w1.bend_radius.min(dist(w1.points[0], w1.points[1]) / 2.0) - 1.0 && dist(pts[1], mid) < 1.0, "{:?} {off}", pts);
    assert!(w1.points.windows(2).take(2).any(|s| grid::dist_to_segment(pts[0], s[0], s[1]) < 0.5), "on the route: {:?}", pts[0]);
    assert_eq!(remove_control(&mut prj, "-W1", Some(1)).unwrap(), 1);
    assert_eq!(control_points(&prj, "-W1").len(), 1);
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
fn every_failure_has_a_message() {
    for f in [Failure::Blocked(0), Failure::NoWay(1), Failure::Tight, Failure::Itself] {
        let m = message(f, RouteKind::Cable, "-W1", 30.0);
        assert!(m.contains("-W1"), "{m}");
    }
    assert_eq!(arrival(&[[0.0; 3], [0.0, 10.0, 0.5]]), [0.0, 1.0, 0.0]);
    assert_eq!(arrival(&[[0.0; 3]]), [0.0; 3]);
}

#[test]
fn a_control_point_is_passed_or_its_error_is_told_wherever_it_is_moved() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let (wire, mid) = duct_wire(&an);
    add_control(&mut prj, &an.routing, &wire, mid).unwrap();
    let w1 = an.routing.item("-W1").unwrap().points[2];
    add_control(&mut prj, &an.routing, "-W1", w1).unwrap();
    let e = &prj.layout.enclosures[0];
    let (w, h, d) = (e.width, e.height, e.depth);
    let mut silent = Vec::new();
    for (key, at) in [(wire.as_str(), 0usize), ("-W1", 0usize)] {
        for fx in [0.1, 0.3, 0.5, 0.7, 0.9] {
            for fy in [0.15, 0.5, 0.85] {
                for fz in [0.2, 0.5, 0.8] {
                    let q = [fx * w, fy * h, fz * d];
                    move_control(&mut prj, key, at, q).unwrap();
                    let an = Analysis::build(&prj);
                    let it = an.routing.item(key).unwrap();
                    if it.controls.is_empty() && it.control_error.is_none() {
                        silent.push((key.to_string(), q));
                    }
                    if !it.controls.is_empty() {
                        assert!(it.control_error.is_none(), "{key} {q:?}: {:?}", it.control_error);
                    }
                }
            }
        }
    }
    assert!(silent.is_empty(), "laid without its control point and no error: {silent:?}");
}

#[test]
fn a_wire_with_control_points_runs_from_its_connection_points() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let (key, mid) = duct_wire(&an);
    let before = an.routing.item(&key).unwrap().clone();
    add_control(&mut prj, &an.routing, &key, mid).unwrap();
    let an = Analysis::build(&prj);
    let it = an.routing.item(&key).unwrap();
    // Not from the plate behind its devices: from their connection points, where a wire
    // routed between points starts.
    let plate = openecraft_core::panel::positions(&prj.layout)[0][2] + openecraft_core::panel::PLATE_Z + 5.0;
    for (k, end) in it.ends.iter().enumerate() {
        let q = end.point.unwrap();
        assert!(q[2] > plate + 1.0, "end {k} of {key} on the plate: {q:?} (before {:?})", before.ends[k].point);
        let at = if k == 0 { it.points[0] } else { *it.points.last().unwrap() };
        assert!(dist(at, q) < 30.0, "{at:?} {q:?}");
    }
}

#[test]
fn a_long_detour_through_a_control_point_does_not_run_into_itself() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let (key, mid) = duct_wire(&an);
    add_control(&mut prj, &an.routing, &key, mid).unwrap();
    let e = &prj.layout.enclosures[0];
    // To the corners of the cabinet and back: the way back keeps clear of the way there
    // (it may cross it in a cable duct).
    for q in [[0.05 * e.width, 0.05 * e.height, 0.8 * e.depth], [0.95 * e.width, 0.95 * e.height, 0.2 * e.depth]] {
        move_control(&mut prj, &key, 0, q).unwrap();
        let an = Analysis::build(&prj);
        let it = an.routing.item(&key).unwrap();
        assert!(it.controls.len() == 1 && it.control_error.is_none(), "{q:?}: {:?}", it.control_error);
    }
}

#[test]
fn a_changed_control_point_is_routed_at_once_among_the_other_routes() {
    let prj = demo_project();
    let mut cache = openecraft_core::analysis::QueryDb::default();
    let an = cache.analyse(&prj);
    let mut moved = prj.clone();
    add_control(&mut moved, &an.routing, "-W1", an.routing.item("-W1").unwrap().points[2]).unwrap();
    move_control(&mut moved, "-W1", 0, [300.0, 650.0, 150.0]).unwrap();
    // Until the whole routing is searched again: the route of -W1 searched now, the
    // others where they were.
    let quick = cache.clone().analyse_kept(&moved, &an.routing);
    assert!(quick.routes_pending);
    assert_eq!(quick.routing.rerouted, vec!["-W1".to_string()]);
    let full = cache.clone().analyse(&moved);
    assert!(full.routing.rerouted.is_empty());
    let (q, f) = (quick.routing.item("-W1").unwrap(), full.routing.item("-W1").unwrap());
    assert_eq!((q.controls.len(), q.points.clone(), q.control_error.clone()), (f.controls.len(), f.points.clone(), f.control_error.clone()));
    assert_eq!(quick.routing.items.len(), an.routing.items.len());
    for it in quick.routing.items.iter().filter(|i| i.key != "-W1") {
        assert_eq!(Some(&it.points), an.routing.item(&it.key).map(|i| &i.points), "{}", it.key);
    }
    // More than control points changed: the routing before stands in for it.
    let mut other = moved.clone();
    other.layout.routing.grid += 5.0;
    let interim = cache.clone().analyse_kept(&other, &an.routing);
    assert!(interim.routes_pending && interim.routing.rerouted.is_empty());
}
