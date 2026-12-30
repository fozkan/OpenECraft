use super::*;
use crate::panel::{validate, Enclosure, Finding, PanelItem};
use crate::parts::Part;

fn item(id: u64, kind: ItemKind, x: f32, y: f32, w: f32, h: f32) -> PanelItem {
    PanelItem { id, kind, x, y, w, h, d: 10.0, ..Default::default() }
}

fn findings(prj: &Project) -> Vec<Finding> {
    validate(prj, &prj.layout.enclosures[0]).into_iter().filter(|f| f.kind == CheckKind::Manufacturing).collect()
}

/// Devices of this part are screwed onto the plate.
const SCREWED: &str = "BOX";

fn project(items: Vec<PanelItem>) -> Project {
    let mut prj = Project::new_default();
    prj.parts.push(Part { number: SCREWED.into(), mounting: "Screw mounting".into(), ..Default::default() });
    prj.layout.enclosures.push(Enclosure { items, ..Default::default() });
    prj
}

#[test]
fn holes_near_the_edge_and_each_other() {
    // Screwed devices: M4 holes 5 mm inside two corners.
    let mut prj = project(vec![PanelItem { part: SCREWED.into(), ..item(1, ItemKind::Device, 0.0, 100.0, 40.0, 40.0) }]);
    assert!(findings(&prj).is_empty(), "Ø3.3 hole 3.35 mm from the edge");
    prj.layout.checks.hole_edge = 5.0;
    let f = findings(&prj);
    assert_eq!(f.len(), 1, "{f:#?}");
    assert_eq!(f[0].items, vec![1]);
    prj.layout.enclosures[0].items[0].x = 10.0;
    assert!(findings(&prj).is_empty());
    // A second device overlapping its corner: holes 5.7 mm apart.
    prj.layout.enclosures[0].items.push(PanelItem { part: SCREWED.into(), ..item(2, ItemKind::Device, 44.0, 126.0, 40.0, 40.0) });
    let f = findings(&prj);
    assert!(f.iter().any(|f| f.items.contains(&1) && f.items.contains(&2)), "{f:#?}");
}

#[test]
fn a_drilling_pattern_the_part_does_not_have() {
    let mut prj = project(vec![PanelItem { part: SCREWED.into(), pattern: "REAR".into(), ..item(1, ItemKind::Device, 100.0, 100.0, 40.0, 40.0) }]);
    let f = findings(&prj);
    assert!(f.len() == 1 && f[0].items == [1] && f[0].message.contains("REAR"), "{f:#?}");
    prj.parts[0].mounting_data.patterns.push(crate::parts::DrillingPattern { name: "REAR".into(), holes: vec![[20.0, 20.0]], ..Default::default() });
    assert!(findings(&prj).is_empty());
}

#[test]
fn cutouts_and_holes() {
    let mut cut = item(1, ItemKind::Cutout, 100.0, 100.0, 50.0, 50.0);
    cut.round = true;
    let mut prj = project(vec![cut, item(2, ItemKind::Cutout, 152.0, 100.0, 40.0, 40.0)]);
    let f = findings(&prj);
    assert!(f.iter().any(|f| f.items == vec![1, 2]), "2 mm web: {f:#?}");
    prj.layout.enclosures[0].items[1].x = 300.0;
    assert!(findings(&prj).is_empty());
    // A screwed device whose hole lands in the cutout.
    prj.layout.enclosures[0].items.push(PanelItem { part: SCREWED.into(), ..item(3, ItemKind::Device, 140.0, 140.0, 40.0, 40.0) });
    let f = findings(&prj);
    assert!(f.iter().any(|f| f.items == vec![3, 1]), "{f:#?}");
}

#[test]
fn profile_lengths_and_rails() {
    let mut prj = project(vec![item(1, ItemKind::Rail, 50.0, 100.0, 30.0, 35.0), item(2, ItemKind::Duct, 0.0, 300.0, 550.0, 40.0)]);
    prj.layout.checks.stock_length = 500.0;
    let f = findings(&prj);
    assert!(f.iter().any(|f| f.items == vec![1] && f.severity == Severity::Warning), "too short: {f:#?}");
    assert!(f.iter().any(|f| f.items == vec![2] && f.severity == Severity::Info), "longer than stock: {f:#?}");
    // A device on the rail overhanging its end.
    prj.layout.enclosures[0].items[0].w = 300.0;
    prj.layout.enclosures[0].items.push(PanelItem { z: 7.5, ..item(3, ItemKind::Device, 320.0, 80.0, 45.0, 75.0) });
    let f = findings(&prj);
    assert!(f.iter().any(|f| f.items == vec![3, 1]), "{f:#?}");
    // A rail device directly on the plate.
    prj.parts.push(Part { number: "MCB".into(), mounting: "Mounting rail 35 mm".into(), ..Default::default() });
    prj.layout.enclosures[0].items.push(PanelItem { part: "MCB".into(), z: 0.0, ..item(4, ItemKind::Device, 100.0, 400.0, 18.0, 90.0) });
    let f = findings(&prj);
    assert!(f.iter().any(|f| f.items == vec![4]), "{f:#?}");
}

#[test]
fn plate_load() {
    let mut prj = project(vec![PanelItem { tag: "-T1".into(), ..item(1, ItemKind::Device, 100.0, 100.0, 60.0, 100.0) }]);
    prj.parts.push(Part { number: "ENC".into(), tech_data: "Plate load: 10 kg".into(), ..Default::default() });
    prj.parts.push(Part { number: "TR".into(), weight: 12.0, ..Default::default() });
    prj.layout.enclosures[0].part = "ENC".into();
    prj.devices.insert("-T1".into(), crate::model::DeviceData { parts: vec![crate::parts::PartRef { number: "TR".into(), count: 1, total:false, ..Default::default() }], ..Default::default() });
    let f = findings(&prj);
    assert!(f.iter().any(|f| f.message.contains("12.0 kg")), "{f:#?}");
    // 12 kg are too much for 20 lb and fine for 0.02 t; a load in an unknown unit is not checked and says so.
    let mut messages = |load: &str| {
        prj.parts[1].tech_data = format!("Plate load: {load}");
        findings(&prj).into_iter().map(|f| f.message).filter(|m| m.contains("load")).collect::<Vec<_>>()
    };
    assert!(messages("20 lb")[0].contains("12.0 kg"));
    assert!(messages("0.02 t").is_empty() && messages("20").is_empty() && messages("see data sheet").is_empty());
    let unknown = messages("13 daN");
    assert!(unknown.len() == 1 && unknown[0].contains("not checked") && unknown[0].contains("13 daN"), "{unknown:?}");
}

#[test]
fn cutouts_beyond_the_front_or_in_the_door_edge() {
    use crate::parts::{Cutout, PlacedCutout};
    let mut prj = project(Vec::new());
    let mut part = Part { number: "HMI".into(), width: 214.0, height: 158.0, depth: 36.0, ..Default::default() };
    part.mounting_data.cutouts = vec![PlacedCutout { offset: [0.0, -6.5], ..PlacedCutout::centered(Cutout::Rect { w: 197.0, h: 141.0 }) }];
    prj.parts.push(part);
    let e = &mut prj.layout.enclosures[0];
    (e.width, e.height) = (800.0, 1000.0);
    e.items.push(PanelItem { part: "HMI".into(), face: Face::Door, ..item(1, ItemKind::Device, 200.0, 300.0, 214.0, 158.0) });
    let messages = |prj: &Project| findings(prj).iter().map(|f| f.message.clone()).collect::<Vec<_>>();
    assert!(messages(&prj).is_empty(), "{:?}", messages(&prj));
    // Moved further off the middle, the cutout leaves the front of the panel.
    prj.parts[1].mounting_data.cutouts[0].offset = [0.0, -12.0];
    let m = messages(&prj);
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(m[0].contains("reaches 3.5 mm beyond its front"), "{m:?}");
    prj.parts[1].mounting_data.cutouts[0].offset = [0.0, -6.5];
    // Near the hinge side the door's free edge takes no cutout.
    prj.layout.enclosures[0].items[0].x = 0.0;
    let m = messages(&prj);
    assert!(m.iter().any(|m| m.contains("from the edge, at least 20.0 mm required")), "{m:?}");
}

#[test]
fn front_cutouts_in_an_empty_door_are_checked() {
    use crate::parts::{Cutout, PlacedCutout};
    // Two breakers side by side on the plate, nothing in the door: their front cutouts
    // in the door are 2 mm apart.
    let mut part = Part { number: "MCCB".into(), width: 100.0, height: 160.0, ..Default::default() };
    part.mounting_data.front_cutouts = vec![PlacedCutout::centered(Cutout::Rect { w: 98.0, h: 77.0 })];
    let breaker = |id, x| PanelItem { part: "MCCB".into(), ..item(id, ItemKind::Device, x, 200.0, 100.0, 160.0) };
    let mut prj = project(vec![breaker(1, 100.0), breaker(2, 200.0)]);
    prj.parts.push(part);
    assert!(!prj.layout.enclosures[0].items.iter().any(|i| i.face == Face::Door));
    let f = findings(&prj);
    assert!(f.iter().any(|f| f.items == vec![1, 2] && f.message.contains("cutouts of") && f.message.contains("too close")), "{f:#?}");
    // Moved apart: no warning.
    prj.layout.enclosures[0].items[1].x = 220.0;
    let f = findings(&prj);
    assert!(!f.iter().any(|f| f.message.contains("cutouts of")), "{f:#?}");
}

#[test]
fn restricted_areas_of_the_enclosure() {
    use crate::parts::{RestrictedArea, Restriction};
    let mut prj = project(vec![item(1, ItemKind::Cutout, 100.0, 100.0, 50.0, 50.0), PanelItem { part: SCREWED.into(), ..item(2, ItemKind::Device, 300.0, 100.0, 40.0, 40.0) }]);
    let mut enclosure = Part { number: "ENC".into(), ..Default::default() };
    let area = |kind, x: f32, y: f32, w: f32, h: f32| RestrictedArea { kind, face: "plate".into(), x, y, w, h };
    // A cut-out area under the cutout, one touching the device's edge only, a placing
    // area under the device and areas of other faces.
    enclosure.mounting_data.restricted = vec![
        area(Restriction::Cutout, 120.0, 120.0, 10.0, 10.0),
        area(Restriction::Cutout, 340.0, 0.0, 10.0, 400.0),
        area(Restriction::Placing, 310.0, 110.0, 5.0, 5.0),
        RestrictedArea { face: "door".into(), ..area(Restriction::Placing, 0.0, 0.0, 1000.0, 1000.0) },
    ];
    prj.parts.push(enclosure);
    prj.layout.enclosures[0].part = "ENC".into();
    let all = validate(&prj, &prj.layout.enclosures[0]);
    let restricted: Vec<(CheckKind, Vec<u64>)> = all.iter().filter(|f| f.message.contains("restricted")).map(|f| (f.kind, f.items.clone())).collect();
    assert_eq!(restricted, [(CheckKind::Outside, vec![2]), (CheckKind::Manufacturing, vec![1])], "{all:#?}");
    // The device's holes (5 mm inside its corners) in a cut-out area.
    prj.parts.last_mut().unwrap().mounting_data.restricted.push(area(Restriction::Cutout, 300.0, 100.0, 10.0, 10.0));
    let f = findings(&prj);
    assert!(f.iter().any(|f| f.items == vec![2] && f.message.contains("hole")), "{f:#?}");
}
