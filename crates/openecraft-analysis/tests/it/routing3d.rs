use openecraft_core::routing3d::*;
use openecraft_core::model::ReportKind;
use openecraft_core::issue::Severity;
use openecraft_core::sample::demo_project;

use openecraft_core::model::Cable;
use openecraft_core::panel::Face;
use openecraft_core::parts::vec3::V3;
use openecraft_i18n::tr;

/// The end of a stretch of a route at the side of its cabinet: its last point, or its
/// first.
fn leg_end(leg: &RouteLeg, last: bool) -> V3 {
    if last {
        leg.points[leg.points.len() - 1]
    } else {
        leg.points[0]
    }
}

#[test]
fn a_cable_without_a_free_gland_is_reported() {
    // Two of the four cores of the demo's motor cable as a cable -W2 of its own: two
    // cables out of +CAB1 through its one gland. A gland takes one cable, so one of
    // them is not routed, with an error that names the cabinet; a second gland takes
    // the other.
    let mut prj = demo_project();
    let part = prj.parts.iter().find(|p| p.number == "GEN.CBL-4G1.5").unwrap().clone();
    let id = prj.new_id();
    prj.cables.push(Cable { id, tag: "-W2".into(), cable_type: part.type_number.clone(), cores: part.tech_value("Cores").unwrap_or_default().into(), cross_section: part.tech_value("Cross-section").unwrap_or_default().into(), length: 15.0, part: part.number.clone(), ..Default::default() });
    let page = prj.pages.iter().position(|p| p.name == "2").unwrap();
    let wires: std::collections::BTreeSet<u64> = prj.pages[page].wires.iter().filter(|w| w.cable == "-W1").map(|w| w.id).take(2).collect();
    assert_eq!(openecraft_core::ops::assign_cores(&mut prj, page, &wires, "-W2"), 2);
    // The rows follow the wires as an edit step makes them (plan 2.29): the cores are read from them.
    openecraft_core::line::sync(&mut prj);
    let an = openecraft_analysis::checked_analysis(&prj);
    let (w1, w2) = (an.routing.item("-W1").unwrap(), an.routing.item("-W2").unwrap());
    assert!(w1.routed() != w2.routed(), "{:?} {:?}", w1.status, w2.status);
    let left = if w1.routed() { w2 } else { w1 };
    assert_eq!(left.status, Status::Unrouted(tr("no free cable gland").to_string()));
    let p = an.routing.problems.iter().find(|p| p.level == Level::Error && p.message.contains(&left.label)).unwrap_or_else(|| panic!("{:?}", an.routing.problems));
    assert!(p.message.contains("every cable gland of +CAB1") && p.target.is_some(), "{}", p.message);
    assert!(an.issues.iter().any(|i| i.severity == Severity::Error && i.message() == p.message));
    openecraft_core::panel::place_accessory(&mut prj, 0, "GEN.GLAND-M25", Face::Bottom, openecraft_core::geom::p(160.0, 100.0)).unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(["-W1", "-W2"].iter().all(|k| an.routing.item(k).unwrap().routed()), "{:?}", an.routing.problems);
    assert!(an.routing.problems.iter().all(|p| !p.message.contains("every cable gland")), "{:?}", an.routing.problems);
}

#[test]
fn an_unroutable_cable_is_reported_at_its_connection_point() {
    // With half a metre of clearance nothing fits into the cabinet: the error names
    // the cable and points at a connection point of it, and so does the issue of the
    // project check.
    let mut prj = demo_project();
    prj.layout.routing.clearance = 500.0;
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(!an.routing.item("-W1").unwrap().routed());
    let p = an.routing.problems.iter().find(|p| p.level == Level::Error && p.message.contains("-W1")).unwrap_or_else(|| panic!("{:?}", an.routing.problems));
    let (page, id) = p.target.unwrap();
    let sym = prj.pages[page].symbols.iter().find(|s| s.id == id).unwrap();
    assert!(sym.tag == "-M1" || sym.tag == "-X1", "{}", sym.tag);
    assert!(an.issues.iter().any(|i| i.severity == Severity::Error && i.message() == p.message && i.target == p.target));
}

#[test]
fn cables_between_cabinets_in_no_room_run_to_their_entries() {
    let prj = openecraft_core::sample::example("pv_transformer_metering").unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    // The cable from the transformers to the test terminal block of the meter cabinet.
    let it = an.routing.item("=MS1-W2").unwrap();
    assert!(it.routed(), "{:?}", it.status);
    assert_eq!(it.legs.len(), 2);
    let hv = prj.layout.enclosures.iter().position(|e| e.name == "+HV").unwrap();
    let zs = prj.layout.enclosures.iter().position(|e| e.name == "+ZS1").unwrap();
    assert_eq!((it.legs[0].enclosure, it.legs[1].enclosure), (hv, zs));
    // Each stretch ends at a cable entry of its cabinet, in its bottom.
    let pos = openecraft_core::panel::positions(&prj.layout);
    for (leg, k, end) in [(&it.legs[0], hv, leg_end(&it.legs[0], true)), (&it.legs[1], zs, leg_end(&it.legs[1], false))] {
        let e = &prj.layout.enclosures[k];
        assert!((end[1] - pos[k][1] - e.height).abs() < 10.0, "{:?} of {}", leg.points, e.name);
    }
    assert!(an.issues.iter().any(|i| i.severity == Severity::Info && i.message().contains("=MS1-W2") && i.message().contains("cable entries")));
    let warnings: Vec<String> = an.issues.iter().filter(|i| i.severity <= Severity::Warning && !i.accepted).map(|i| i.message()).collect();
    assert!(warnings.is_empty(), "{warnings:?}");
    // Every cable through a cable entry of its own.
    let cables: Vec<&RoutedItem> = an.routing.items.iter().filter(|i| i.kind == RouteKind::Cable).collect();
    let through = |i: &RoutedItem| -> Vec<[i32; 3]> { i.ends.iter().filter(|e| e.tag.contains("GLAND")).filter_map(|e| e.point).chain(i.legs.iter().flat_map(|l| [l.points[0], l.points[l.points.len() - 1]])).map(|q| q.map(|v| v.round() as i32)).collect() };
    for (n, a) in cables.iter().enumerate() {
        for b in &cables[n + 1..] {
            assert!(!through(a).iter().any(|q| through(b).contains(q)), "{} and {} through one cable entry", a.label, b.label);
        }
    }
}

#[test]
fn field_cable_runs_to_its_gland() {
    // Without the gland in the bottom of +CAB1 the motor cable enters through the
    // middle of the bottom, which is reported; with it, through the gland.
    let mut bare = demo_project();
    let glands: Vec<u64> = entries(&bare, 0).iter().map(|g| g.id).collect();
    assert_eq!(glands.len(), 1);
    bare.layout.enclosures[0].items.retain(|i| !glands.contains(&i.id));
    let an = openecraft_analysis::checked_analysis(&bare);
    let w1 = an.routing.item("-W1").expect("motor cable");
    assert_eq!((w1.kind, w1.class), (RouteKind::Cable, Class::Power));
    assert!(w1.routed(), "{:?}", w1.status);
    assert_eq!(w1.ends[0].tag, "-X1");
    assert!(an.issues.iter().any(|i| i.message().contains("no cable gland")));
    let an = openecraft_analysis::checked_analysis(&demo_project());
    let w1 = an.routing.item("-W1").unwrap();
    assert_eq!(w1.ends[1].tag, "-M1");
    assert!(w1.ends[1].item.is_some());
    assert!(!an.issues.iter().any(|i| i.message().contains("no cable gland")));
    // Length with both cable end reserves, cut length in steps of 100 mm.
    let rules = RoutingRules::default();
    assert!(w1.length > 2.0 * rules.cable_reserve);
    assert_eq!(w1.cut % rules.cut_cable, 0.0);
    assert!(w1.cut >= w1.length && w1.cut < w1.length + rules.cut_cable);
    assert_eq!(w1.enclosures, vec![0]);
}

#[test]
fn frozen_routes_survive_recalculation_until_invalid() {
    let mut prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    let n = freeze(&mut prj, &an.routing, &[]);
    // Wires that stay on the door have no route in the enclosure to freeze.
    assert_eq!(n, an.routing.items.iter().filter(|i| i.routed() && !i.enclosures.is_empty()).count());
    let an = openecraft_analysis::checked_analysis(&prj);
    assert_eq!(an.routing.item("-W1").unwrap().status, Status::Frozen);
    assert!(an.routing.changes.is_empty(), "{:?}", an.routing.changes);
    // A keep-out across the frozen cable route: routed again, and reported.
    let w1 = an.routing.item("-W1").unwrap().clone();
    let mid = w1.points[w1.points.len() / 2];
    prj.layout.enclosures[0].reservations.push(Reservation { id: 1, min: [mid[0] - 30.0, mid[1] - 30.0, 0.0], max: [mid[0] + 30.0, mid[1] + 30.0, 500.0], ..Default::default() });
    let an = openecraft_analysis::checked_analysis(&prj);
    let again = an.routing.item("-W1").unwrap();
    assert!(matches!(again.status, Status::Rerouted | Status::Unrouted(_)), "{:?}", again.status);
    assert!(an.issues.iter().any(|i| i.message().contains("Frozen route of -W1")));
    // Moving the terminal strip changes the length of its wires: a change against the
    // frozen length.
    prj.layout.enclosures[0].reservations.clear();
    let x1 = prj.layout.enclosures[0].items.iter().position(|i| i.tag == "-X1").unwrap();
    prj.layout.enclosures[0].items[x1].x += 200.0;
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(!an.routing.changes.is_empty());
    assert!(an.issues.iter().any(|i| i.message().contains("frozen routes changed")));
    // Released routes are calculated afresh.
    assert_eq!(release(&mut prj, &["-W1".to_string()]), 1);
    assert!(prj.layout.frozen.iter().all(|f| f.key != "-W1"));
    let all = prj.layout.frozen.len();
    assert_eq!(release(&mut prj, &[]), all);
    assert!(prj.layout.frozen.is_empty());
}

#[test]
fn wires_in_ducts_form_bundles_with_branches() {
    let prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    let wires: Vec<&RoutedItem> = an.routing.items.iter().filter(|i| i.kind == RouteKind::Wire).collect();
    assert!(!wires.is_empty());
    // Cores of -W1 are routed with their cable, not as wires.
    assert!(!wires.iter().any(|w| w.label.contains("-M1")));
    for w in &wires {
        let rw = &an.wiring[w.wire.unwrap()];
        assert_eq!(w.length, rw.length);
        assert_eq!(w.free, 0.0);
    }
    assert!(an.routing.bundles.iter().any(|b| b.items.len() >= 3));
    assert!(!an.routing.branches.is_empty());
    let report = &an.report(&prj, ReportKind::RoutingList).unwrap();
    assert_eq!(report.rows.len(), an.routing.items.len());
    assert_eq!(an.report(&prj, ReportKind::BundleList).unwrap().rows.len(), an.routing.bundles.len());
}
