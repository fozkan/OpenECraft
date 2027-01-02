use openecraft_core::field::*;
use openecraft_core::model::ReportKind;
use openecraft_core::sample::demo_project;

use openecraft_core::model::Project;

fn node(prj: &mut Project, name: &str, x: f32, y: f32, z: f32) -> u64 {
    let id = prj.new_id();
    prj.field.nodes.push(Node { id, name: name.into(), x, y, z });
    id
}

fn segment(prj: &mut Project, name: &str, a: u64, b: u64, kind: SegmentKind) -> u64 {
    let id = prj.new_id();
    prj.field.segments.push(Segment { id, name: name.into(), a, b, kind, ..Default::default() });
    id
}

/// Demo with a plant layout: +CAB1 at the origin, a tray to a junction 10 m away and
/// a free run up to the motor -M1 (2 m higher, drop 1 m); a detour over a ladder.
fn plant() -> (Project, [u64; 4], [u64; 4]) {
    let mut prj = demo_project();
    let cab = node(&mut prj, "CAB", 0.0, 0.0, 0.0);
    let j = node(&mut prj, "J1", 10.0, 0.0, 0.0);
    let m = node(&mut prj, "M", 10.0, 0.0, 2.0);
    let d = node(&mut prj, "D", 0.0, 10.0, 0.0);
    let t1 = segment(&mut prj, "T1", cab, j, SegmentKind::Tray);
    let f1 = segment(&mut prj, "F1", j, m, SegmentKind::Free);
    let l1 = segment(&mut prj, "L1", cab, d, SegmentKind::Ladder);
    let l2 = segment(&mut prj, "L2", d, j, SegmentKind::Ladder);
    prj.field.places.push(Place { tag: "+CAB1".into(), node: cab, drop: 0.0, ..Default::default() });
    prj.field.places.push(Place { tag: "-M1".into(), node: m, drop: 1.0, ..Default::default() });
    (prj, [cab, j, m, d], [t1, f1, l1, l2])
}

fn planned(prj: &Project) -> Plan {
    openecraft_analysis::checked_analysis(prj).field
}

#[test]
fn bonding_points_and_conductors() {
    let (mut prj, _, s) = plant();
    let outline = prj.new_id();
    prj.field.outlines.push(Outline { id: outline, name: "+M1".into(), points: vec![[8.0, -2.0], [12.0, -2.0], [12.0, 2.0], [8.0, 2.0]], conductive: true, ..Default::default() });
    let names: Vec<String> = bonding::names(&prj).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, vec!["MET", "+CAB1", "+M1", "T1", "L1", "L2"]);
    // Not checked before any bonding is planned.
    assert!(bonding::problems(&prj).is_empty());
    prj.field.bonds.push(Bond { id: 1, a: "MET".into(), b: "+CAB1".into(), kind: BondKind::Main, cross_section: "16".into(), length: 3.0, part: "H07V-K 16".into() });
    prj.field.bonds.push(Bond { id: 2, a: "+CAB1".into(), b: "T1".into(), kind: BondKind::Main, cross_section: "4".into(), ..Default::default() });
    let pts = bonding::points(&prj);
    // T1 meets L1 and L2 at nodes: tray continuity bonds the ladders.
    assert!(pts.iter().filter(|p| p.name != "+M1").all(|p| p.bonded));
    let msgs: Vec<String> = bonding::problems(&prj).into_iter().map(|i| i.message()).collect();
    assert_eq!(msgs.len(), 2, "{msgs:?}");
    assert!(msgs.iter().any(|m| m.contains("4 mm²") && m.contains("6 mm²")));
    assert!(msgs.iter().any(|m| m.contains("+M1")));
    prj.field.rules.continuity = false;
    assert!(!bonding::points(&prj).iter().find(|p| p.name == "L1").unwrap().bonded);
    prj.field.rules.continuity = true;
    prj.field.bonds.push(Bond { id: 3, a: "+M1".into(), b: "L9".into(), kind: BondKind::Supplementary, cross_section: "2.5".into(), ..Default::default() });
    assert!(bonding::problems(&prj).iter().any(|i| i.message().contains("L9")));
    let report = &openecraft_analysis::checked_analysis(&prj).report(&prj, ReportKind::Bonding).unwrap();
    assert_eq!(report.rows.len(), 3 + names.len());
    assert!(material(&prj).iter().any(|(p, q, _)| p == "H07V-K 16" && *q == 3.0));
    let _ = s;
}

#[test]
fn empty_field_plans_nothing() {
    let prj = demo_project();
    let plan = planned(&prj);
    assert!(plan.cables.is_empty() && plan.issues.is_empty());
    assert!(openecraft_analysis::checked_analysis(&prj).report(&prj, ReportKind::FieldRouting).unwrap().rows.is_empty());
}

#[test]
fn field_routing_report_lists_the_cables() {
    let (prj, _, _) = plant();
    let t = &openecraft_analysis::checked_analysis(&prj).report(&prj, ReportKind::FieldRouting).unwrap();
    assert_eq!(t.rows.len(), 1);
    assert_eq!(t.rows[0][0], "-W1");
    assert!(t.rows[0][4].contains("T1") && t.rows[0][4].contains("F1"));
    assert_eq!(t.rows[0][7], "15.5");
}

#[test]
fn lengths_are_taken_over_and_material_counted() {
    let (mut prj, _, s) = plant();
    prj.field.segments.iter_mut().find(|x| x.id == s[0]).unwrap().part = "TRAY-100".into();
    let plan = planned(&prj);
    assert_eq!(apply_lengths(&mut prj, &plan), 1);
    assert_eq!(prj.cable("-W1").unwrap().length, 15.5);
    assert_eq!(apply_lengths(&mut prj, &plan), 0);
    let m = material(&prj);
    assert_eq!(m, vec![("TRAY-100".to_string(), 10.0, vec!["T1".to_string()])]);
    let bom = &openecraft_analysis::checked_analysis(&prj).report(&prj, ReportKind::BillOfMaterials).unwrap();
    assert!(bom.rows.iter().any(|r| r[3] == "TRAY-100" && r[1] == "10"));
}

/// F09.13: a length marked as known is not written over, and one too short for the route is a finding.
#[test]
fn a_known_length_stays_and_is_compared_with_the_route() {
    let (mut prj, _, _) = plant();
    let about = |prj: &Project| -> Vec<String> { planned(prj).issues.iter().map(|i| i.message()).filter(|m| m.starts_with("Cable -W1: ")).collect() };
    let set = |prj: &mut Project, length: f32| prj.cables.iter_mut().find(|c| c.tag == "-W1").unwrap().length = length;
    set(&mut prj, 5.0);
    assert!(about(&prj).is_empty(), "a length nobody marked says nothing about the route");
    prj.put_cable_value("-W1", openecraft_core::model::Cable::FIXED_LENGTH, "true");
    let plan = planned(&prj);
    let route = plan.cable("-W1").unwrap().length;
    assert_eq!(apply_lengths(&mut prj, &plan), 0);
    assert_eq!(prj.cable("-W1").unwrap().length, 5.0);
    assert!(plan.cable("-W1").unwrap().status_text().contains("5 m stays"));
    assert_eq!(about(&prj), [format!("Cable -W1: the known length of 5.0 m is shorter than the {route:.1} m of its planned route")]);
    // The length the route needs is enough, without the rounding of the cut.
    set(&mut prj, route);
    assert!(about(&prj).is_empty());
    set(&mut prj, 0.0);
    assert_eq!(about(&prj), ["Cable -W1: its length is marked as known, but none is entered"]);
    prj.put_cable_value("-W1", openecraft_core::model::Cable::FIXED_LENGTH, "");
    let plan = planned(&prj);
    assert_eq!(apply_lengths(&mut prj, &plan), 1);
}

/// F09.13: carriers are ordered in pieces of the length they are sold in (E-09-080).
#[test]
fn carriers_are_ordered_in_pieces_of_their_stock_length() {
    use openecraft_core::model::Part;
    let (mut prj, _, s) = plant();
    for (id, length) in [(s[0], 7.3), (s[2], 5.0), (s[3], 5.5)] {
        let seg = prj.field.segments.iter_mut().find(|x| x.id == id).unwrap();
        (seg.length, seg.part) = (length, if id == s[0] { "TRAY-3" } else { "TRAY-2" }.into());
    }
    // A part the project does not have: metres, and no pieces.
    assert!(carriers(&prj).iter().all(|c| c.stock.is_none() && c.pieces().is_none()));
    assert_eq!(material(&prj).iter().find(|m| m.0 == "TRAY-3").unwrap().1, 7.3);

    let part = |number: &str, unit: &str, stock: &str| Part { number: number.into(), description: "Tray".into(), quantity_unit: unit.into(), tech_data: stock.into(), ..Default::default() };
    prj.parts.push(part("TRAY-3", "pcs", "Stock length: 3 m"));
    prj.parts.push(part("TRAY-2", "m", "Stock length: 2000"));
    let quantity = |prj: &Project, number: &str| material(prj).into_iter().find(|m| m.0 == number).unwrap().1;
    // 7.3 m in pieces of 3 m are 3; a part sold by the metre keeps its metres.
    assert_eq!((quantity(&prj, "TRAY-3"), quantity(&prj, "TRAY-2")), (3.0, 10.5));
    let an = openecraft_analysis::checked_analysis(&prj);
    let bom = an.report(&prj, ReportKind::BillOfMaterials).unwrap();
    assert!(bom.rows.iter().any(|r| r[3] == "TRAY-3" && r[1] == "3" && r[7] == "T1"));
    let totals = an.report(&prj, ReportKind::DuctsRailsTotals).unwrap();
    let row = |number: &str| totals.rows.iter().find(|r| r[0] == number).unwrap()[1..].to_vec();
    assert_eq!(row("TRAY-3"), ["Tray", "1", "7300", "3000", "3"]);
    // 5 m and 5.5 m: two whole pieces each, the rests of 1 m and 1.5 m one more each.
    assert_eq!(row("TRAY-2"), ["Tray", "2", "10500", "2000", "6"]);
    // Without a stock length nothing is guessed.
    prj.parts.iter_mut().find(|p| p.number == "TRAY-3").unwrap().tech_data.clear();
    assert_eq!(quantity(&prj, "TRAY-3"), 7.3);
    let an = openecraft_analysis::checked_analysis(&prj);
    assert_eq!(an.report(&prj, ReportKind::DuctsRailsTotals).unwrap().rows.iter().find(|r| r[0] == "TRAY-3").unwrap()[4..], ["–", "–"]);
}

#[test]
fn a_device_adds_its_extra_length_to_the_field_cables_that_end_at_it() {
    use openecraft_core::field::EXTRA_LENGTH;
    use openecraft_core::properties::{set, Object};
    let (mut prj, _, _) = plant();
    let before = planned(&prj).cable("-W1").unwrap().clone();
    assert_eq!(before.extra, [0.0; 2]);
    let motor = Object::Device("-M1".into());
    set(&mut prj, &motor, EXTRA_LENGTH, "150 cm").unwrap();
    let after = planned(&prj).cable("-W1").unwrap().clone();
    let at = after.ends.iter().position(|e| e == "-M1").unwrap();
    assert_eq!((after.extra[at], after.extra[1 - at]), (1.5, 0.0));
    assert!((after.length - before.length - 1.5).abs() < 1e-3 && after.cut >= after.length - 1e-3);
    assert_eq!((after.network, &after.segments), (before.network, &before.segments));
    // The other end adds its own; a device without a field cable adds nothing.
    set(&mut prj, &Object::Device(after.ends[1 - at].clone()), EXTRA_LENGTH, "0.5").unwrap();
    assert!((planned(&prj).cable("-W1").unwrap().length - before.length - 2.0).abs() < 1e-3);
    // A negative length is reported and shortens nothing.
    prj.put_device_value("-M1", EXTRA_LENGTH, "-3");
    let plan = planned(&prj);
    assert!((plan.cable("-W1").unwrap().length - before.length - 0.5).abs() < 1e-3);
    assert_eq!(plan.issues.iter().filter(|i| i.message().starts_with("-M1: the extra length")).count(), 1);
}
