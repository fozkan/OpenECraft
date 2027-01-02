use openecraft_core::production::*;
// uses of the module
use openecraft_core::panel::EnclosureExt;
use openecraft_core::geom::p;
use openecraft_core::model::Project;
use openecraft_core::panel::{Enclosure, Face, ItemKind, PanelItem, PanelRotation, Sheet};
use openecraft_core::parts::{Cutout, Part, PlacedCutout};
use openecraft_core::model::panel::{FerruleCode, Termination};
use openecraft_core::panel::collisions;
use openecraft_core::analysis::Analysis;
use openecraft_core::sample::demo_project;

#[test]
fn explicit_rotations_turn_asymmetric_drilling_without_scaling_hole_spacing() {
    let part=Part {number:"ROTATED".into(),width:20.,height:40.,tech_data:"Mounting holes: M5: 3,7".into(),..Default::default()};
    for (angle,expected) in [(0,p(103.,207.)),(90,p(133.,203.)),(180,p(117.,233.)),(270,p(107.,217.))] {
        let mut dev=item(1,ItemKind::Device,100.,200.,80.,80.);
        dev.part=part.number.clone();dev.rotation=openecraft_core::panel::PanelRotation::from_degrees(angle);
        let holes=item_holes(&dev, &with(std::slice::from_ref(&part)));
        assert_eq!(holes.len(),1);assert_eq!(holes[0].pos,expected);assert_eq!(holes[0].thread,"M5");
    }
}

/// A project with these parts, to drill items of no project.
fn with(parts: &[Part]) -> Project {
    Project { parts: parts.to_vec(), ..Default::default() }
}

/// A variant states only what differs from its base: it is drilled as the base.
#[test]
fn a_variant_is_drilled_with_the_mounting_data_of_its_base() {
    let mut base = Part { number: "X.BASE".into(), width: 90.0, height: 150.0, ..Default::default() };
    let hole = |at: [f32; 2]| PlacedCutout { offset: at, ..PlacedCutout::centered(Cutout::Round { d: 12.0 }) };
    base.mounting_data.hole_thread = "M5".into();
    base.mounting_data.holes = vec![[15.0, 10.0], [75.0, 140.0]];
    base.mounting_data.patterns = vec![openecraft_core::parts::DrillingPattern { name: "REAR".into(), holes: vec![[20.0, 30.0]], cutouts: vec![hole([0.0, 0.0])], ..Default::default() }];
    base.mounting_data.front_cutouts = vec![hole([5.0, 5.0])];
    let variant = Part { number: "X.BASE-RED".into(), variant_of: "X.BASE".into(), description: "Red".into(), ..Default::default() };
    let prj = with(&[variant, base]);
    for pattern in ["", "REAR"] {
        let drilled = |part: &str| {
            let dev = PanelItem { part: part.into(), pattern: pattern.into(), tag: "-Q1".into(), ..item(1, ItemKind::Device, 100.0, 200.0, 90.0, 150.0) };
            let e = Enclosure { width: 600.0, height: 800.0, depth: 300.0, items: vec![dev.clone()], ..Default::default() };
            let holes: Vec<_> = item_holes(&dev, &prj).into_iter().map(|h| (h.pos, h.thread)).collect();
            let cutouts = [Face::Plate, Face::Door].map(|face| openings(&e, &prj, face).iter().map(|o| (o.center, o.w)).collect::<Vec<_>>());
            (holes, cutouts)
        };
        let (holes, cutouts) = drilled("X.BASE");
        assert_eq!((holes.len(), cutouts[0].len(), cutouts[1].len()), if pattern.is_empty() { (2, 0, 1) } else { (1, 1, 1) });
        assert_eq!(drilled("X.BASE-RED"), (holes, cutouts), "{pattern}");
    }
}

fn item(id: u64, kind: ItemKind, x: f32, y: f32, w: f32, h: f32) -> PanelItem {
    PanelItem { id, kind, x, y, w, h, d: 40.0, ..Default::default() }
}

#[test]
fn drill_diameters() {
    assert_eq!(drill_diameter("M5"), Some(4.2));
    assert_eq!(drill_diameter("m4"), Some(3.3));
    assert_eq!(drill_diameter("Ø4.5"), Some(4.5));
    assert_eq!(drill_diameter("6,6"), Some(6.6));
    assert_eq!(drill_diameter("M7"), None);
}

#[test]
fn holes_along_profiles() {
    let v = line_positions(1000.0, 12.5, 200.0);
    assert_eq!(v.len(), 6);
    assert_eq!((v[0], v[5]), (12.5, 987.5));
    assert!(v.windows(2).all(|w| w[1] - w[0] <= 200.0 + 1e-3));
    assert_eq!(line_positions(20.0, 12.5, 200.0), vec![10.0]);
    // A horizontal rail: M5 holes on its centre line.
    let rail = item(1, ItemKind::Rail, 10.0, 100.0, 400.0, 35.0);
    let hs = item_holes(&rail, &Project::default());
    assert!(hs.iter().all(|h| h.pos.y == 117.5 && h.thread == "M5" && h.diameter == 4.2));
    assert_eq!(hs.first().unwrap().pos.x, 22.5);
    // Busbar systems: a pair of holder holes per position.
    let bb = item(2, ItemKind::Busbar, 0.0, 300.0, 500.0, 75.0);
    let hs = item_holes(&bb, &Project::default());
    assert_eq!(hs.len(), 2 * line_positions(500.0, 25.0, 250.0).len());
    assert!(hs.iter().all(|h| h.thread == "M6"));
    let e = Enclosure { items: vec![bb], ..Default::default() };
    assert_eq!(busbar_holders(&e), 3);
}

#[test]
fn device_holes_from_part_data() {
    let mut part = Part { number: "T".into(), width: 78.0, height: 84.0, ..Default::default() };
    // Devices on rails need no holes, devices on the plate two by default.
    let mut dev = PanelItem { id: 1, kind: ItemKind::Device, part: "T".into(), x: 100.0, y: 50.0, w: 78.0, h: 84.0, z: 7.5, ..Default::default() };
    assert!(item_holes(&dev, &with(std::slice::from_ref(&part))).is_empty());
    dev.z = 0.0;
    let hs = item_holes(&dev, &with(std::slice::from_ref(&part)));
    assert_eq!(hs.iter().map(|h| h.pos).collect::<Vec<_>>(), vec![p(105.0, 55.0), p(173.0, 129.0)]);
    part.tech_data = "Mounting holes: M5: 9,12; 69,72".into();
    let hs = item_holes(&dev, &with(std::slice::from_ref(&part)));
    assert_eq!(hs.iter().map(|h| h.pos).collect::<Vec<_>>(), vec![p(109.0, 62.0), p(169.0, 122.0)]);
    assert!(hs.iter().all(|h| h.thread == "M5"));
    // Turned by 90°: the pattern turns with the device.
    dev.w = 84.0;
    dev.h = 78.0;
    let hs = item_holes(&dev, &with(std::slice::from_ref(&part)));
    assert_eq!(hs.iter().map(|h| h.pos).collect::<Vec<_>>(), vec![p(100.0 + 84.0 - 12.0, 59.0), p(100.0 + 84.0 - 72.0, 119.0)]);
    for h in &hs {
        assert!(dev.rect().contains(h.pos));
    }
}

#[test]
fn a_device_is_drilled_with_the_pattern_it_is_fitted_with() {
    // A circuit breaker for front connection (two fixing holes), rear connection (four
    // fixing holes and three stud holes) and turned (one hole of its own size).
    let mut part = Part { number: "X.CB".into(), width: 90.0, height: 150.0, ..Default::default() };
    part.mounting_data.hole_thread = "Ø5.5".into();
    part.mounting_data.holes = vec![[15.0, 10.0], [75.0, 140.0]];
    let stud = |x: f32| PlacedCutout { offset: [x, 0.0], ..PlacedCutout::centered(Cutout::Round { d: 12.0 }) };
    part.mounting_data.patterns = vec![
        openecraft_core::parts::DrillingPattern { name: "REAR".into(), holes: vec![[15.0, 10.0], [75.0, 10.0], [15.0, 140.0], [75.0, 140.0]], cutouts: vec![stud(-30.0), stud(0.0), stud(30.0)], ..Default::default() },
        openecraft_core::parts::DrillingPattern { name: "TURNED".into(), hole_thread: "M5".into(), holes: vec![[10.0, 75.0]], ..Default::default() },
    ];
    let parts = with(&[part]);
    let mut dev = PanelItem { part: "X.CB".into(), tag: "-Q1".into(), ..item(1, ItemKind::Device, 100.0, 200.0, 90.0, 150.0) };
    let at = |dev: &PanelItem| item_holes(dev, &parts).iter().map(|h| h.pos).collect::<Vec<_>>();
    let plate = |dev: &PanelItem| openings(&Enclosure { items: vec![dev.clone()], ..Default::default() }, &parts, dev.face).iter().map(|o| (o.center, o.w)).collect::<Vec<_>>();
    // The part's own pattern, also for a name the part does not have.
    assert_eq!(at(&dev), [p(115.0, 210.0), p(175.0, 340.0)]);
    dev.pattern = "FRONT".into();
    assert_eq!(at(&dev), [p(115.0, 210.0), p(175.0, 340.0)]);
    assert!(plate(&dev).is_empty());
    // Rear connection: the fixing holes of the part's size and the stud holes.
    dev.pattern = "REAR".into();
    let hs = item_holes(&dev, &parts);
    assert_eq!(hs.iter().map(|h| h.pos).collect::<Vec<_>>(), [p(115.0, 210.0), p(175.0, 210.0), p(115.0, 340.0), p(175.0, 340.0)]);
    assert!(hs.iter().all(|h| h.thread_size.is_empty() && (h.diameter - 5.5).abs() < 1e-3), "{hs:?}");
    assert_eq!(plate(&dev), [(p(115.0, 275.0), 12.0), (p(145.0, 275.0), 12.0), (p(175.0, 275.0), 12.0)]);
    // Turned: its own hole size, no cutouts.
    dev.pattern = "TURNED".into();
    let hs = item_holes(&dev, &parts);
    assert_eq!((hs.len(), hs[0].pos, hs[0].thread_size.as_str()), (1, p(110.0, 275.0), "M5"));
    assert!(plate(&dev).is_empty());
    // In the door a pattern without cutouts keeps the device's door cutout.
    dev.face = Face::Door;
    assert_eq!(plate(&dev), [(p(145.0, 275.0), 86.0)]);
    dev.pattern = "REAR".into();
    assert_eq!(plate(&dev).len(), 3);
}

#[test]
fn plain_holes_are_listed_as_through_holes() {
    let mut prj = demo_project();
    let plain = Part { number: "X.PLAIN".into(), width: 60.0, height: 100.0, tech_data: "Mounting holes: Ø6: 10,10; 50,90".into(), ..Default::default() };
    let tapped = Part { number: "X.TAPPED".into(), tech_data: "Mounting holes: M4: 10,10; 50,90".into(), ..plain.clone() };
    prj.parts.extend([plain, tapped]);
    let e = &mut prj.layout.enclosures[0];
    e.items.push(PanelItem { part: "X.PLAIN".into(), tag: "-X91".into(), ..item(9101, ItemKind::Device, 400.0, 600.0, 60.0, 100.0) });
    e.items.push(PanelItem { part: "X.TAPPED".into(), tag: "-X92".into(), ..item(9102, ItemKind::Device, 500.0, 600.0, 60.0, 100.0) });
    let faces = drilling(&prj.layout.enclosures[0], &prj);
    let plate = faces.iter().find(|f| f.face == Face::Plate).unwrap();
    let kind_of = |id: u64| &plate.kinds[plate.features.iter().find(|x| x.item == id).unwrap().kind];
    let plain = kind_of(9101);
    assert_eq!((plain.size().as_str(), plain.thread().as_str(), plain.operation()), ("Ø6", "", "Through hole"));
    let tapped = kind_of(9102);
    assert_eq!((tapped.thread().as_str(), tapped.operation()), ("M4", "Tapped hole"));
    // The NC data only drill it.
    let csv = nc_csv(&prj, 0, Face::Plate);
    let ops = |tag: &str| csv.lines().filter(|l| l.split(';').nth(2) == Some(tag)).map(|l| l.split(';').nth(3).unwrap_or("").to_string()).collect::<Vec<_>>();
    assert_eq!((ops("-X91"), ops("-X92")), (vec!["Drill".to_string(); 2], vec!["Drill + tap".to_string(); 2]), "{csv}");
    // The configurator is not asked to tap it either.
    let config = openecraft_core::manufacturing::configurator::export(&prj, 0);
    let fastening = |tag: &str| {
        csv.lines().filter(|l| l.split(';').nth(2) == Some(tag)).map(|l| {
            let c: Vec<f64> = l.split(';').skip(4).take(2).map(|v| v.parse().unwrap()).collect();
            let near = |m: &serde_json::Value, k: &str, v: f64| (m[k].as_f64().unwrap() - v).abs() < 0.1;
            let m = config["machining"].as_array().unwrap().iter().find(|m| m["face"] == "plate" && m["kind"] == "hole" && near(m, "x", c[0]) && near(m, "y", c[1])).unwrap();
            m["fastening"].as_str().unwrap().to_string()
        }).collect::<Vec<_>>()
    };
    assert_eq!((fastening("-X91"), fastening("-X92")), (vec!["through".to_string(); 2], vec!["tapped".to_string(); 2]));
}

#[test]
fn nothing_is_mounted_over_a_cutout() {
    let mut cut = item(1, ItemKind::Cutout, 100.0, 100.0, 50.0, 50.0);
    cut.z = -3.0;
    cut.d = 3.0;
    let on_plate = PanelItem { z: 0.0, ..item(2, ItemKind::Duct, 120.0, 0.0, 40.0, 300.0) };
    let above = PanelItem { z: 7.5, ..item(3, ItemKind::Device, 100.0, 100.0, 45.0, 70.0) };
    let e = Enclosure { items: vec![cut, on_plate, above], ..Default::default() };
    assert_eq!(collisions(&e, &[]), vec![(1, 2), (2, 3)]);
}

#[test]
fn nc_export() {
    let mut prj = demo_project();
    let e = &mut prj.layout.enclosures[0];
    let id = 9999;
    e.items.push(PanelItem { id, kind: ItemKind::Cutout, x: 400.0, y: 600.0, w: 22.5, h: 22.5, round: true, ..Default::default() });
    let (_, ph) = e.plate_size();
    let csv = nc_csv(&prj, 0, Face::Plate);
    let lines: Vec<&str> = csv.lines().collect();
    let n_holes = holes(&prj.layout.enclosures[0], &prj).len();
    assert!(n_holes > 0);
    assert_eq!(lines.len(), 1 + n_holes + 1);
    // Coordinates from the bottom left corner of the plate.
    let cut = lines.last().unwrap();
    assert!(cut.contains("Cutout round"), "{cut}");
    assert!(cut.contains(&format!(";{:.1};", ph - 611.25)), "{cut}");
    let dxf = nc_dxf(&prj, 0, Face::Plate);
    assert!(dxf.contains("\nHOLE_D4.2\n") || dxf.contains("\nHOLE_D3.3\n"));
    assert!(dxf.contains("\nCUTOUT\n"));
    assert!(dxf.contains("\nPLATE\n"));
    assert!(dxf.ends_with("EOF\n"));
    assert_eq!(dxf.matches("0\nCIRCLE\n").count(), n_holes + holes(&prj.layout.enclosures[0], &prj).iter().filter(|h| !h.thread.is_empty()).count() + 1);
}

#[test]
fn wire_end_treatment() {
    assert_eq!(cross_section_mm2("1.5 mm²"), Some(1.5));
    assert_eq!(cross_section_mm2("2,5mm2"), Some(2.5));
    // The cross-section of a conductor, not their number.
    for (text, mm2) in [("5G1.5", Some(1.5)), ("3x1.5 mm²", Some(1.5)), ("2 x 35 mm²", Some(35.0)), ("4 × 2,5", Some(2.5)), ("3x120+70", None), ("2x3x1.5", None), ("5G", None)] {
        assert_eq!(cross_section_mm2(text), mm2, "{text}");
    }
    let t = end_treatment("1.5 mm²", true, FerruleCode::Din).unwrap();
    assert_eq!((t.strip, t.ferrule.unwrap().color, t.ferrule.unwrap().part), (8.0, "black", "GEN.FER-1.5"));
    assert_eq!(end_treatment("6 mm²", false, FerruleCode::Din).unwrap(), EndTreatment { kind: Termination::Bare, strip: 10.0, ferrule: None, crimp: None, shared: false });
    // Cross-sections between the sizes get the next larger ferrule, too large ones none.
    assert_eq!(end_treatment("1.2", true, FerruleCode::Din).unwrap().ferrule.unwrap().part, "GEN.FER-1.5");
    assert_eq!(end_treatment("3 mm²", true, FerruleCode::Din).unwrap().ferrule.unwrap().part, "GEN.FER-4");
    let none = end_treatment("70 mm²", true, FerruleCode::Din).unwrap();
    assert!(none.missing() && none.part().is_empty(), "{none:?}");
    assert_eq!((none.kind, none.strip), (Termination::Ferrule, 12.0));
    assert!(!end_treatment("70 mm²", false, FerruleCode::Din).unwrap().missing());
    assert!(end_treatment("", true, FerruleCode::Din).is_none());
    // Every ferrule and twin ferrule of every colour code is in the catalog.
    let catalog = openecraft_core::parts::catalog();
    for code in FerruleCode::ALL {
        for f in code.ferrules() {
            for part in [f.part, f.twin].into_iter().filter(|p| !p.is_empty()) {
                assert!(catalog.iter().any(|p| p.number == part), "{part}");
                assert_eq!(FerruleCode::of_part(part).map(|(c, _)| c), Some(code));
            }
        }
        assert!(code.ferrules().windows(2).all(|w| w[0].cross_section < w[1].cross_section));
        assert!(code.ferrules().iter().all(|f| f.rgb() != [128, 128, 128]), "{code:?}");
    }
}

#[test]
fn american_wire_sizes() {
    let mm2 = |s: &str| cross_section_mm2(s).map(|v| (v * 100.0).round() / 100.0);
    assert_eq!(mm2("14 AWG"), Some(2.08));
    assert_eq!(mm2("AWG 14"), Some(2.08));
    assert_eq!(mm2("AWG14"), Some(2.08));
    assert_eq!(mm2("#18 AWG"), Some(0.82));
    assert_eq!(mm2("1/0 AWG"), Some(53.48));
    assert_eq!(mm2("AWG 4/0"), Some(107.22));
    assert_eq!(mm2("0000 AWG"), Some(107.22));
    assert_eq!(mm2("250 kcmil"), Some(126.68));
    assert_eq!(mm2("250 MCM"), Some(126.68));
    assert_eq!(mm2("AWG"), None);
    assert_eq!(mm2("AWG x"), None);
    // AWG wires get the ferrule made for them (UL 486F pairs the sizes).
    let part = |cs: &str| end_treatment(cs, true, FerruleCode::Din).unwrap().ferrule.map(|f| f.part);
    for (awg, fer) in [
        ("26 AWG", "GEN.FER-0.14"),
        ("24 AWG", "GEN.FER-0.25"),
        ("22 AWG", "GEN.FER-0.34"),
        ("20 AWG", "GEN.FER-0.5"),
        ("18 AWG", "GEN.FER-0.75"),
        ("16 AWG", "GEN.FER-1.5"),
        ("14 AWG", "GEN.FER-2.5"),
        ("12 AWG", "GEN.FER-4"),
        ("10 AWG", "GEN.FER-6"),
        ("8 AWG", "GEN.FER-10"),
        ("6 AWG", "GEN.FER-16"),
        ("4 AWG", "GEN.FER-25"),
        ("2 AWG", "GEN.FER-35"),
        ("1/0 AWG", "GEN.FER-50"),
    ] {
        assert_eq!(part(awg), Some(fer), "{awg}");
    }
    // The metric equivalents of the issue: 2.08 and 1.31 mm².
    assert_eq!(part("2.08 mm²"), Some("GEN.FER-2.5"));
    assert_eq!(part("1.31 mm²"), Some("GEN.FER-1.5"));
    assert_eq!(part("2/0 AWG"), None);
}

#[test]
fn ferrule_colour_codes() {
    let fer = |cs: &str, code| treatment(cs, Termination::Ferrule, code).unwrap().ferrule.unwrap();
    assert_eq!((fer("2.5 mm²", FerruleCode::Din).color, fer("2.5 mm²", FerruleCode::French).color, fer("2.5 mm²", FerruleCode::Special).color), ("blue", "grey", "blue"));
    assert_eq!((fer("0.75", FerruleCode::Din).color, fer("0.75", FerruleCode::French).color, fer("0.75", FerruleCode::Special).color), ("grey", "blue", "white"));
    assert_eq!(fer("16 mm²", FerruleCode::French).part, "GEN.FERF-16");
    assert_eq!(treatment("1.5 mm²", Termination::TwinFerrule, FerruleCode::Special).unwrap().part(), "GEN.FER2S-1.5");
    // The French code starts at 0.34 mm²: a 0.25 mm² wire takes that one.
    assert_eq!(fer("0.25", FerruleCode::French).part, "GEN.FERF-0.34");
    // No twin ferrules above 16 mm²: the end has none.
    let t = treatment("25 mm²", Termination::TwinFerrule, FerruleCode::Din).unwrap();
    assert!(t.missing(), "{t:?}");
    for code in FerruleCode::ALL {
        assert_eq!(FerruleCode::from_key(code.key()), Some(code));
    }
    // The project setting reaches the ends, the default is not written to the file.
    let mut prj = demo_project();
    assert_eq!(Ends::default().end(&prj, "-X9:1", "-X9:2", "1.5 mm²").unwrap().part(), "GEN.FER-1.5");
    assert!(!serde_json::to_string(&prj.layout).unwrap().contains("ferrule_code"));
    prj.layout.ferrule_code = FerruleCode::French;
    assert_eq!(Ends::default().end(&prj, "-X9:1", "-X9:2", "1.5 mm²").unwrap().part(), "GEN.FERF-1.5");
    assert!(serde_json::to_string(&prj.layout).unwrap().contains("\"ferrule_code\":\"french\""));
}

#[test]
fn wire_ends_seen_in_3d() {
    let outer = openecraft_core::harness::outer_diameter("1.5 mm²");
    // With a ferrule: its metal sleeve at the tip, then its collar (black for 1.5 mm²)
    // over the insulation.
    let p = end_treatment("1.5 mm²", true, FerruleCode::Din).unwrap().pieces("1.5 mm²", outer);
    assert_eq!(p.len(), 2);
    assert_eq!((p[0].length, p[0].color), (8.0, SLEEVE_RGB));
    assert!(p[0].diameter < outer && p[1].diameter > outer, "{p:?}");
    assert_eq!((p[1].length, p[1].color), (6.0, [35, 35, 38]));
    // Every ferrule colour is known.
    assert!(FERRULES.iter().all(|f| f.rgb() != [128, 128, 128]));
    // Without one: the bare copper as long as it is stripped, thinner than the insulation.
    let p = end_treatment("1.5 mm²", false, FerruleCode::Din).unwrap().pieces("1.5 mm²", outer);
    assert_eq!(p.len(), 1);
    assert_eq!((p[0].length, p[0].color), (8.0, COPPER_RGB));
    assert!(p[0].diameter > 1.3 && p[0].diameter < outer, "{p:?}");
}

#[test]
fn terminations_keep_the_wire_end_straight() {
    let outer = openecraft_core::harness::outer_diameter("1.5 mm²");
    // The ferrule with its collar, the terminal with its sleeve; a bare conductor bends.
    assert_eq!(end_treatment("1.5 mm²", true, FerruleCode::Din).unwrap().straight("1.5 mm²", outer), 14.0);
    assert_eq!(end_treatment("1.5 mm²", false, FerruleCode::Din).unwrap().straight("1.5 mm²", outer), 0.0);
    for kind in [Termination::Ring, Termination::Fork, Termination::Pin, Termination::Blade, Termination::Receptacle] {
        let t = treatment("1.5 mm²", kind, FerruleCode::Din).unwrap();
        let all: f32 = t.pieces("1.5 mm²", outer).iter().map(|p| p.length).sum();
        assert!(t.straight("1.5 mm²", outer) == all && all > 10.0, "{kind:?}: {all}");
    }
    // The conductor of a wire sharing the twin ferrule of the other one lies in it.
    let shared = EndTreatment { shared: true, ..treatment("1.5 mm²", Termination::TwinFerrule, FerruleCode::Din).unwrap() };
    assert_eq!(shared.straight("1.5 mm²", outer), 8.0);
}

#[test]
fn door_cutouts_and_nc_data() {
    let prj = demo_project();
    let e = &prj.layout.enclosures[0];
    let door = openings(e, &prj, Face::Door);
    // One cutout per door device: Ø22.5 for command and signal devices.
    assert_eq!(door.len(), 6);
    assert!(door.iter().all(|o| o.round && o.w == 22.5));
    // The door has no drilling pattern of the plate and vice versa.
    assert!(openings(e, &prj, Face::Plate).is_empty());
    let csv = nc_csv(&prj, 0, Face::Door);
    assert_eq!(csv.lines().count(), 1 + 6);
    assert!(csv.lines().skip(1).all(|l| l.contains(";Door;") && l.contains("Cutout round")));
    let dxf = nc_dxf(&prj, 0, Face::Door);
    assert!(dxf.contains("\nDOOR\n") && !dxf.contains("HOLE_D"));
    assert_eq!(dxf.matches("0\nCIRCLE\n").count(), 6);
    // Part data overrides the default: rectangular cutout.
    let part = Part { number: "D".into(), tech_data: "Door cutout: 92 x 68 mm".into(), ..Default::default() };
    let it = item(1, ItemKind::Device, 0.0, 0.0, 96.0, 72.0);
    let shapes = |part: Option<&Part>| door_cutouts(part, &it).iter().map(|c| c.shape).collect::<Vec<_>>();
    assert_eq!(shapes(Some(&part)), [Cutout::Rect { w: 92.0, h: 68.0 }]);
    let part = Part { number: "D".into(), tech_data: "Door cutout: Ø30.5".into(), ..Default::default() };
    assert_eq!(shapes(Some(&part)), [Cutout::Round { d: 30.5 }]);
    assert_eq!(shapes(None), [Cutout::Rect { w: 92.0, h: 68.0 }]);
}

#[test]
fn devices_on_the_plate_get_their_front_cutouts_in_the_door() {
    // A circuit breaker on the mounting plate whose part has a front cutout 10 mm above
    // its middle: the door in front of it gets the cutout, the plate does not.
    let mut prj = demo_project();
    let cutout = PlacedCutout { shape: Cutout::Rect { w: 95.0, h: 77.0 }, offset: [0.0, -10.0], angle: 0.0, radius: 0.0 };
    let mut part = Part { number: "X.MCCB".into(), width: 105.0, height: 161.0, depth: 86.0, ..Default::default() };
    part.mounting_data.front_cutouts = vec![cutout];
    prj.parts.push(part);
    // A door device (a meter with its door cutout, typed and in the technical data) put
    // on the plate cuts nothing in the door.
    let mut meter = Part { number: "X.METER".into(), width: 96.0, height: 96.0, tech_data: "Door cutout: 92 x 92 mm".into(), ..Default::default() };
    meter.mounting_data.door_cutouts = vec![PlacedCutout { shape: Cutout::Rect { w: 92.0, h: 92.0 }, ..cutout }];
    prj.parts.push(Part { number: "X.METER2".into(), mounting_data: Default::default(), ..meter.clone() });
    prj.parts.push(meter);
    let mut e = prj.layout.enclosures[0].clone();
    let before = openings(&e, &prj, Face::Door).len();
    e.items.push(PanelItem { part: "X.METER".into(), tag: "-P9".into(), ..item(9002, ItemKind::Device, 300.0, 200.0, 96.0, 96.0) });
    e.items.push(PanelItem { part: "X.METER2".into(), tag: "-P8".into(), ..item(9003, ItemKind::Device, 300.0, 400.0, 96.0, 96.0) });
    assert_eq!(openings(&e, &prj, Face::Door).len(), before, "no door cutouts for door devices on the plate");
    e.items.push(PanelItem { part: "X.MCCB".into(), tag: "-Q9".into(), ..item(9001, ItemKind::Device, 100.0, 200.0, 105.0, 161.0) });
    let door = openings(&e, &prj, Face::Door);
    assert_eq!(door.len(), before + 1);
    let o = door.iter().find(|o| o.item == 9001).unwrap();
    let plate = e.face_offset(Face::Plate);
    assert_eq!((o.center, o.w, o.h, o.round), (p(152.5 + plate.x, 270.5 + plate.y), 95.0, 77.0, false));
    assert!(!openings(&e, &prj, Face::Plate).iter().any(|o| o.item == 9001));
    prj.layout.enclosures[0] = e;
    // Within the front of the breaker: no warning that it reaches beyond it.
    let findings = openecraft_core::panel::validate(&prj, &prj.layout.enclosures[0]);
    assert!(!findings.iter().any(|f| f.items.contains(&9001) && f.message.contains("beyond its front")), "{:?}", findings.iter().map(|f| &f.message).collect::<Vec<_>>());
}

#[test]
fn an_assembly_has_no_door_to_cut_for_front_cutouts() {
    let mut part = Part { number: "X.MCCB".into(), width: 105.0, height: 161.0, depth: 86.0, ..Default::default() };
    part.mounting_data.front_cutouts = vec![PlacedCutout::centered(Cutout::Rect { w: 95.0, h: 77.0 })];
    let parts = [part];
    let breaker = PanelItem { part: "X.MCCB".into(), ..item(1, ItemKind::Device, 100.0, 200.0, 105.0, 161.0) };
    let mut e = Enclosure { items: vec![breaker], ..Default::default() };
    assert_eq!(openings(&e, &with(&parts), Face::Door).len(), 1);
    assert!(drilling(&e, &with(&parts)).iter().any(|d| d.face == Face::Door));
    e.kind = openecraft_core::panel::EnclosureKind::Assembly;
    assert!(openings(&e, &with(&parts), Face::Door).is_empty());
    assert!(!drilling(&e, &with(&parts)).iter().any(|d| d.face == Face::Door));
    let mut prj = demo_project();
    prj.parts.extend(parts);
    prj.layout.enclosures = vec![e].into();
    let programs = openecraft_core::manufacturing::handoff::programs(&prj, 0).unwrap();
    assert!(!programs.iter().any(|p| p.face == Some(Face::Door)), "{:?}", programs.iter().map(|p| &p.name).collect::<Vec<_>>());
}

#[test]
fn the_leaves_of_a_double_door_are_drilled_apart() {
    let mut e = Enclosure { width: 800.0, height: 1000.0, ..Default::default() };
    openecraft_core::panel::doors::split(&mut e, Some(300.0));
    let lamp = Part { number: "LAMP".into(), group: "Signal devices".into(), ..Default::default() };
    for (id, x) in [(1, 100.0), (2, 500.0), (3, 600.0)] {
        e.items.push(PanelItem { part: "LAMP".into(), face: Face::Door, ..item(id, ItemKind::Device, x, 200.0, 30.0, 30.0) });
    }
    let parts = &with(std::slice::from_ref(&lamp));
    // A sheet for each leaf instead of the door.
    let all = sheets(&e);
    let door: Vec<Sheet> = all.iter().copied().filter(|s| s.face == Face::Door).collect();
    assert_eq!(all.len(), Face::ALL.len() + 1);
    assert_eq!(door, [Sheet { face: Face::Door, leaf: Some(0) }, Sheet { face: Face::Door, leaf: Some(1) }]);
    assert_eq!((door[0].key(&e), door[1].key(&e)), ("door_left".to_string(), "door_right".to_string()));
    assert_eq!((door[0].size(&e), door[1].size(&e)), ((300.0, 1000.0), (500.0, 1000.0)));
    assert_eq!((sheet_from_key(&e, "door_right"), sheet_from_key(&e, "door")), (Some(door[1]), Some(Face::Door.into())));
    assert_eq!(sheet_from_key(&e, "door_3"), None);
    // Every cutout on the leaf it is in, measured from the leaf's left edge.
    let xs = |s: Sheet| sheet_openings(&e, parts, s).iter().map(|o| o.center.x).collect::<Vec<_>>();
    assert_eq!((xs(door[0]), xs(door[1])), (vec![115.0], vec![215.0, 315.0]));
    assert_eq!(xs(Face::Door.into()).len(), 3, "the whole door");
    let pattern = drilling(&e, parts);
    assert_eq!(pattern.iter().map(|f| (f.face, f.leaf, f.size)).collect::<Vec<_>>(), [(Face::Door, Some(0), (300.0, 1000.0)), (Face::Door, Some(1), (500.0, 1000.0))]);
    assert_eq!(pattern[1].features.iter().map(|x| (x.x, x.y)).collect::<Vec<_>>(), [(215.0, 785.0), (315.0, 785.0)]);
    // The NC data of a leaf: its outline and its cutouts.
    let mut prj = Project::new_default();
    prj.parts.push(lamp.clone());
    prj.layout.enclosures = vec![e].into();
    let csv = nc_csv(&prj, 0, door[1]);
    assert_eq!(csv.lines().count(), 1 + 2);
    assert!(csv.lines().skip(1).all(|l| l.contains(";Right door leaf;")) && csv.contains(";215.0;785.0;22.5;"), "{csv}");
    let dxf = nc_dxf(&prj, 0, door[0]);
    assert!(dxf.contains("\nDOOR_LEFT\n") && dxf.contains("\n10\n300.000\n"), "{dxf}");
    assert_eq!(dxf.matches("0\nCIRCLE\n").count(), 1);
}

#[test]
fn a_cutout_over_the_joint_of_the_leaves_is_cut_on_each_leaf() {
    let mut e = Enclosure { width: 800.0, height: 1000.0, ..Default::default() };
    openecraft_core::panel::doors::split(&mut e, Some(300.0));
    // Straight from 260 to 340, round around 300, turned around 300.
    e.items.push(PanelItem { face: Face::Door, ..item(1, ItemKind::Cutout, 260.0, 100.0, 80.0, 40.0) });
    e.items.push(PanelItem { face: Face::Door, round: true, ..item(2, ItemKind::Cutout, 290.0, 300.0, 30.0, 30.0) });
    let (left, right) = (Sheet { face: Face::Door, leaf: Some(0) }, Sheet { face: Face::Door, leaf: Some(1) });
    let cut = |s: Sheet| sheet_openings(&e, &Project::default(), s).iter().map(|o| (o.item, o.center.x, o.w)).collect::<Vec<_>>();
    // The round one on the right leaf (its middle at 305), over the edge.
    assert_eq!(cut(left), [(1, 280.0, 40.0)]);
    assert_eq!(cut(right), [(1, 20.0, 40.0), (2, 5.0, 30.0)]);
    let o = sheet_openings(&e, &Project::default(), right);
    assert!(!over_edge(&o[0], 500.0) && over_edge(&o[1], 500.0));
    // The machine leaves the round one to the hand.
    let mut prj = Project::new_default();
    prj.layout.enclosures = vec![e].into();
    let m = openecraft_core::manufacturing::machines::get(&prj, openecraft_core::manufacturing::machines::DEFAULT_SHEET).unwrap();
    let plan = openecraft_core::manufacturing::strategy::plan(&prj, 0, right, &m, &Default::default());
    assert!(plan.problems.iter().any(|p| p.contains("reaches over the joint")), "{:?}", plan.problems);
    assert!(plan.ops.iter().any(|o| o.item == 2 && o.tool.is_none()));
    assert!(plan.ops.iter().any(|o| o.item == 1 && o.tool.is_some()));
}

#[test]
fn cutouts_sit_where_the_part_has_them_and_turn_with_the_item() {
    // A panel 214 x 158 with its cutout 6.5 mm above the middle, and a second round one.
    let mut part = Part { number: "HMI".into(), width: 214.0, height: 158.0, depth: 36.0, ..Default::default() };
    part.mounting_data.cutouts = vec![
        PlacedCutout { shape: Cutout::Rect { w: 197.0, h: 141.0 }, offset: [0.0, -6.5], angle: 0.0, radius: 3.0 },
        PlacedCutout { offset: [80.0, 60.0], ..PlacedCutout::centered(Cutout::Round { d: 16.0 }) },
    ];
    let mut e = Enclosure { width: 800.0, height: 1000.0, ..Default::default() };
    e.items.push(PanelItem { part: "HMI".into(), face: Face::Door, ..item(1, ItemKind::Device, 100.0, 100.0, 214.0, 158.0) });
    let parts = &with(std::slice::from_ref(&part));
    let o = openings(&e, parts, Face::Door);
    assert_eq!(o.len(), 2, "both cutouts of the part");
    assert_eq!((o[0].center, o[0].w, o[0].h, o[0].radius), (p(207.0, 172.5), 197.0, 141.0, 3.0));
    assert_eq!((o[1].center, o[1].round), (p(287.0, 239.0), true));
    // Turned a quarter (clockwise): the panel stands, its cutout 6.5 mm to the right.
    e.items[0] = PanelItem { rotation: Some(PanelRotation::Deg90), ..e.items[0].clone() };
    e.items[0].w = 158.0;
    e.items[0].h = 214.0;
    let o = openings(&e, parts, Face::Door);
    assert_eq!((o[0].center, o[0].w, o[0].h, o[0].angle), (p(185.5, 207.0), 141.0, 197.0, 0.0));
    // A cutout turned by its own angle keeps it on the face.
    part.mounting_data.cutouts[0].angle = 30.0;
    e.items[0] = PanelItem { rotation: None, w: 214.0, h: 158.0, ..e.items[0].clone() };
    let o = openings(&e, &with(std::slice::from_ref(&part)), Face::Door);
    assert_eq!((o[0].w, o[0].h, o[0].angle), (197.0, 141.0, 30.0));
    let b = o[0].bounds();
    assert!(b.width() > 197.0 && b.height() > 141.0, "the turned outline is wider: {b:?}");
    // The NC data carry the turn and the corner radius, the DXF the outline.
    let mut prj = Project::new_default();
    prj.parts.push(part.clone());
    prj.layout.enclosures = vec![e].into();
    let csv = nc_csv(&prj, 0, Face::Door);
    assert!(csv.lines().next().unwrap().ends_with(";Angle;Radius"));
    assert!(csv.lines().any(|l| l.contains("Cutout rectangular") && l.ends_with(";30.0;3.0")), "{csv}");
    assert!(nc_dxf(&prj, 0, Face::Door).contains("
CUTOUT
66
1
"), "a polyline");
}

#[test]
fn rounded_outlines_stay_inside_their_rectangle() {
    let o = Opening { item: 1, center: p(0.0, 0.0), w: 40.0, h: 20.0, round: false, shape: Default::default(), angle: 0.0, radius: 5.0, points: Vec::new() };
    let pts = o.outline();
    assert_eq!(pts.len(), 4 * 7);
    assert!(pts.iter().all(|q| q.x.abs() <= 20.0 + 1e-4 && q.y.abs() <= 10.0 + 1e-4));
    assert!(!pts.iter().any(|q| (q.x.abs() - 20.0).abs() < 1e-4 && (q.y.abs() - 10.0).abs() < 1e-4), "no sharp corner");
    let turned = Opening { angle: 90.0, radius: 0.0, ..o };
    let b = turned.bounds();
    assert!((b.width() - 20.0).abs() < 1e-3 && (b.height() - 40.0).abs() < 1e-3);
    assert!((turned.local(p(0.0, -15.0)).x - 15.0).abs() < 1e-4, "along the width, which now points up");
}

#[test]
fn bars_sit_at_their_centre_distance() {
    let parts = openecraft_core::parts::catalog();
    // 185 mm apart in the middle of the 400 mm wide system.
    assert_eq!(bar_centres(parts, "GEN.BB-3X30X10-185", 400.0), vec![15.0, 200.0, 385.0]);
    assert_eq!(bar_centres(parts, "GEN.BB-3X30X10-60", 150.0), vec![15.0, 75.0, 135.0]);
    // A centre distance the system is too narrow for: evenly spaced.
    assert_eq!(bar_centres(parts, "GEN.BB-3X30X10-185", 300.0), vec![50.0, 150.0, 250.0]);
}

#[test]
fn every_busbar_system_of_the_catalog_fits_its_centre_distance() {
    // At their own width the bars of each system sit at the centre distance it is sold
    // for, as the devices made for it expect.
    let parts = openecraft_core::parts::catalog();
    let systems: Vec<&Part> = parts.iter().filter(|p| p.subgroup == "Busbar system" && bar_count(parts, &p.number) > 1).collect();
    assert!(systems.len() >= 6);
    for p in systems {
        let distance: f32 = p.tech_value("Centre distance").unwrap_or_else(|| panic!("{}: no centre distance", p.number)).trim_end_matches("mm").trim().parse().unwrap();
        let centres = bar_centres(parts, &p.number, p.height);
        assert!(centres.windows(2).all(|w| (w[1] - w[0] - distance).abs() < 0.01), "{}: {centres:?} in {} mm", p.number, p.height);
    }
}

#[test]
fn terminations_are_chosen_per_wire_end() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let w = an.wiring.iter().find(|w| openecraft_core::production::cross_section_mm2(&w.cross_section).is_some()).expect("a routed wire").clone();
    let cs = w.cross_section.clone();
    // Without a choice: the layout setting.
    assert_eq!(termination_of(&prj, &w.from, &w.to), None);
    assert_eq!(Ends::default().end(&prj, &w.from, &w.to, &cs).unwrap().kind, Termination::Ferrule);
    // For the device, for the connection point, for the one wire: the nearest counts.
    let device = w.from.rsplit_once(':').unwrap().0.to_string();
    set_termination(&mut prj, &device, "", Some(Termination::Pin));
    assert_eq!(termination_of(&prj, &w.from, &w.to), Some(Termination::Pin));
    set_termination(&mut prj, &w.from, "", Some(Termination::Fork));
    assert_eq!(termination_of(&prj, &w.from, &w.to), Some(Termination::Fork));
    set_termination(&mut prj, &w.from, &w.to, Some(Termination::Ring));
    assert_eq!(termination_of(&prj, &w.from, &w.to), Some(Termination::Ring));
    assert_eq!(termination_of(&prj, &w.from, "-Z9:1"), Some(Termination::Fork), "another wire at the same point");
    assert_eq!(termination_of(&prj, &w.to, &w.from), None, "the other end keeps the setting");
    // Choosing again replaces, None goes back.
    set_termination(&mut prj, &w.from, &w.to, Some(Termination::Blade));
    assert_eq!(prj.layout.terminations.iter().filter(|t| t.at == w.from && t.to == w.to).count(), 1);
    set_termination(&mut prj, &w.from, &w.to, None);
    assert_eq!(termination_of(&prj, &w.from, &w.to), Some(Termination::Fork));
    // Renaming the device keeps them.
    openecraft_core::ops::rename_device(&mut prj, &device, "-Q77");
    let renamed = format!("-Q77:{}", w.from.rsplit_once(':').unwrap().1);
    assert_eq!(termination_of(&prj, &renamed, &w.to), Some(Termination::Fork));
    assert!(prj.layout.terminations.iter().any(|t| t.at == "-Q77"));
    // Keys round trip, the file keeps them.
    for t in Termination::ALL {
        assert_eq!(Termination::from_key(t.key()), Some(t));
    }
    assert_eq!(Termination::from_key("Twin ferrule"), Some(Termination::TwinFerrule));
    let json = serde_json::to_string(&prj.layout.terminations).unwrap();
    assert!(json.contains("\"fork\""), "{json}");
}

#[test]
fn crimp_terminals_by_cross_section() {
    let part = |cs: &str, kind| treatment(cs, kind, FerruleCode::Din).unwrap().part();
    assert_eq!(part("0.75 mm²", Termination::Ring), "GEN.RING-R");
    assert_eq!(part("1.5 mm²", Termination::Fork), "GEN.FORK-B");
    assert_eq!(part("6 mm²", Termination::Receptacle), "GEN.REC-Y");
    assert_eq!(part("16 mm²", Termination::Ring), "GEN.LUG-16");
    assert_eq!(part("1.5 mm²", Termination::TwinFerrule), "GEN.FER2-1.5");
    assert_eq!(part("1.5 mm²", Termination::Bare), "");
    // No flat plug for 16 mm²: stripped, no part, said so.
    let t = treatment("16 mm²", Termination::Blade, FerruleCode::Din).unwrap();
    assert_eq!((t.crimp, t.part().as_str()), (None, ""));
    assert!(t.describe().contains(Termination::Blade.title()));
    // The crimp barrel sets the stripping length.
    assert_eq!(treatment("2.5 mm²", Termination::Pin, FerruleCode::Din).unwrap().strip, 7.0);
    // Every part is in the catalog.
    let catalog = openecraft_core::parts::catalog();
    for cs in ["0.5", "1", "1.5", "2.5", "4", "6", "10", "16", "25", "35", "50", "70", "95", "120", "150", "185", "240"] {
        for kind in Termination::ALL {
            let Some(t) = treatment(&format!("{cs} mm²"), kind, FerruleCode::Din) else { continue };
            let p = t.part();
            assert!(p.is_empty() || catalog.iter().any(|c| c.number == p), "{p} for {cs} mm²");
        }
    }
}

#[test]
fn terminals_seen_in_3d() {
    let outer = openecraft_core::harness::outer_diameter("1.5 mm²");
    let (tip, dir, up) = ([0.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]);
    for kind in Termination::ALL {
        let p = treatment("1.5 mm²", kind, FerruleCode::Din).unwrap().pieces("1.5 mm²", outer);
        assert!(!p.is_empty() && p.iter().all(|q| q.length > 0.0 && q.diameter > 0.0), "{kind:?}: {p:?}");
        // Flat pieces have their triangles, near the tip and as thick as they are.
        for q in p.iter().filter(|q| q.shape != EndShape::Round) {
            let tris = q.mesh(tip, dir, up);
            assert!(!tris.is_empty(), "{kind:?}");
            let reach = q.length + q.diameter;
            assert!(tris.iter().flatten().all(|v| v.iter().map(|c| c.abs()).fold(0.0, f32::max) <= reach), "{kind:?}");
            assert!(tris.iter().flatten().all(|v| v[2].abs() <= 1.6), "{kind:?} lies flat");
        }
    }
    // A ring terminal: the ring round the tip, then the blue insulated sleeve over the
    // insulation.
    let p = treatment("1.5 mm²", Termination::Ring, FerruleCode::Din).unwrap().pieces("1.5 mm²", outer);
    assert!(matches!(p[0].shape, EndShape::Ring { hole, .. } if (hole - 4.3).abs() < 1e-3));
    assert_eq!(p[1].color, [40, 90, 200]);
    assert!(p[1].diameter > outer);
    // The ring's triangles face outwards: those on top look up.
    let tris = p[0].mesh(tip, dir, up);
    let top: Vec<_> = tris.iter().filter(|t| t.iter().all(|v| (v[2] - 0.4).abs() < 1e-3)).collect();
    assert!(!top.is_empty());
    for t in top {
        let n = openecraft_core::parts::vec3::cross(openecraft_core::parts::vec3::sub(t[1], t[0]), openecraft_core::parts::vec3::sub(t[2], t[0]));
        assert!(n[2] > 0.0, "{t:?}");
    }
}

#[test]
fn twin_ferrules_are_shared_by_the_two_wires_at_a_point() {
    let mut prj = Project::default();
    let wire = |a: &str, b: &str, cs: &str| (a.to_string(), b.to_string(), cs.to_string());
    let ends = Ends::of([wire("-X1:1", "-K2:13", "1.5 mm²"), wire("-X1:1", "-K1:13", "1.5 mm²"), wire("-X1:2", "-K3:1", "2.5 mm²"), wire("-X2:1", "-K4:1", "1.5 mm²"), wire("-X2:1", "-K5:1", "2.5 mm²")]);
    assert_eq!(ends.wires_at("-X1:1").iter().map(|w| w.0.as_str()).collect::<Vec<_>>(), ["-K1:13", "-K2:13"]);
    // Chosen for one wire, the twin ferrule is chosen for the other one at the point too.
    choose_termination(&mut prj, &ends, "-X1:1", "-K2:13", Some(Termination::TwinFerrule));
    assert_eq!(ends.kind(&prj, "-X1:1", "-K1:13"), Termination::TwinFerrule);
    let first = ends.twin(&prj, "-X1:1", "-K1:13").unwrap();
    let second = ends.twin(&prj, "-X1:1", "-K2:13").unwrap();
    assert_eq!((first.with.as_str(), first.first, second.with.as_str(), second.first), ("-K2:13", true, "-K1:13", false));
    let (a, b) = (ends.end(&prj, "-X1:1", "-K1:13", "1.5 mm²").unwrap(), ends.end(&prj, "-X1:1", "-K2:13", "1.5 mm²").unwrap());
    assert_eq!((a.part(), a.shared, b.part(), b.shared), ("GEN.FER2-1.5".to_string(), false, "GEN.FER2-1.5".to_string(), true));
    // The second wire shows only its conductor, inside the ferrule of the first one.
    assert_eq!(b.pieces("1.5 mm²", 3.0).iter().map(|p| p.color).collect::<Vec<_>>(), [COPPER_RGB]);
    assert!(a.pieces("1.5 mm²", 3.0).iter().any(|p| p.color == SLEEVE_RGB));
    // Something else for one of them takes the twin ferrule from both.
    choose_termination(&mut prj, &ends, "-X1:1", "-K2:13", Some(Termination::Pin));
    assert_eq!(ends.kind(&prj, "-X1:1", "-K1:13"), Termination::Ferrule);
    assert_eq!(ends.twin(&prj, "-X1:1", "-K2:13"), None);
    // Two cross-sections: the ferrule for the larger one at both.
    choose_termination(&mut prj, &ends, "-X2:1", "-K4:1", Some(Termination::TwinFerrule));
    assert_eq!(ends.end(&prj, "-X2:1", "-K4:1", "1.5 mm²").unwrap().part(), "GEN.FER2-2.5");
    assert_eq!(ends.end(&prj, "-X2:1", "-K5:1", "2.5 mm²").unwrap().part(), "GEN.FER2-2.5");
    // Alone at its point, a twin ferrule has nobody to share it with.
    choose_termination(&mut prj, &ends, "-X1:2", "-K3:1", Some(Termination::TwinFerrule));
    assert_eq!(ends.twin(&prj, "-X1:2", "-K3:1"), None);
    assert!(!ends.end(&prj, "-X1:2", "-K3:1", "2.5 mm²").unwrap().shared);
}

#[test]
fn twin_ferrules_by_default_where_two_wires_meet() {
    let mut prj = Project::default();
    prj.layout.twin_ferrules = true;
    let wire = |a: &str, b: &str| (a.to_string(), b.to_string(), "1.5 mm²".to_string());
    let ends = Ends::of([wire("-X1:1", "-K1:13"), wire("-X1:1", "-K2:13"), wire("-X1:2", "-K3:1"), wire("-X1:3", "-K4:1"), wire("-X1:3", "-K5:1"), wire("-X1:3", "-K6:1")]);
    assert_eq!(ends.kind(&prj, "-X1:1", "-K1:13"), Termination::TwinFerrule);
    assert_eq!(ends.kind(&prj, "-K1:13", "-X1:1"), Termination::Ferrule, "one wire");
    assert_eq!(ends.kind(&prj, "-X1:3", "-K4:1"), Termination::Ferrule, "three wires");
    // A choice for one of the two wires leaves the other one an ordinary ferrule.
    choose_termination(&mut prj, &ends, "-X1:1", "-K1:13", Some(Termination::Ring));
    assert_eq!(ends.kind(&prj, "-X1:1", "-K2:13"), Termination::Ferrule);
    assert_eq!(ends.default_kind(&prj, "-X1:1", "-K1:13"), Termination::TwinFerrule, "back to the default, both share one");
    // Without ferrules, no twin ferrules either.
    prj.layout.ferrules = false;
    assert_eq!(ends.kind(&prj, "-X1:1", "-K2:13"), Termination::Bare);
}

#[test]
fn a_busbar_system_variant_has_the_bars_and_the_profile_of_its_base() {
    // Roadmap 2.22: the variant stores only what differs; its base is in the catalog.
    let parts = vec![Part { number: "X.BB-185".into(), variant_of: "GEN.BB-3X30X10-185".into(), description: "Busbar system, tin-plated".into(), ..Default::default() }];
    assert_eq!(bar_count(&parts, "X.BB-185"), 3);
    assert_eq!(bar_centres(&parts, "X.BB-185", 400.0), vec![15.0, 200.0, 385.0]);
    // A section 215 mm long of the 400 mm wide system lies along its bars.
    let bar = PanelItem { kind: ItemKind::Busbar, part: "X.BB-185".into(), w: 215.0, h: 400.0, ..Default::default() };
    assert!(openecraft_core::panel::bars_along_x(&parts, &bar));
}

#[test]
fn a_ferrule_is_chosen_for_the_opening_it_goes_into() {
    use openecraft_core::production::{set_sleeve, Ends, FerruleCodeExt};
    let part = |cs: &str, depth: f32| {
        let f = FerruleCode::Din.ferrule_for(cross_section_mm2(cs).unwrap(), false).unwrap();
        f.fitting(false, depth)
    };
    // The longest one that goes in, the shortest where none does, 8 mm where it is not known.
    assert_eq!([0.0, 7.0, 10.0, 12.0, 15.0, 30.0].map(|d| part("1.5", d)), [8.0, 8.0, 10.0, 12.0, 12.0, 18.0]);
    assert_eq!([0.0, 6.0, 12.0].map(|d| part("4", d)), [10.0, 10.0, 12.0]);
    // As sold it is the part it was: the length of the opening not known is the usual one.
    for code in FerruleCode::ALL {
        for f in code.ferrules() {
            assert_eq!(f.fitting(false, 0.0), f.length, "{}", f.part);
            for l in f.lengths(false).into_iter().filter(|l| *l != f.length) {
                let part = format!("{}-{l}", f.part);
                assert!(openecraft_core::parts::catalog().iter().any(|p| p.number == part), "{part}");
                assert_eq!(FerruleCode::of_part(&part).map(|(c, x)| (c, x.cross_section, x.length)), Some((code, f.cross_section, l)));
            }
        }
    }
    // The part of the device tells the depth: for every wire that ends there.
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let w = an.wiring.iter().find(|w| w.from.starts_with("-K1:") && cross_section_mm2(&w.cross_section) == Some(1.5)).or_else(|| an.wiring.iter().find(|w| w.from.starts_with("-K1:"))).unwrap().clone();
    let mut p = openecraft_core::panel::part_by_number(&prj, &prj.layout.enclosures[0].items.iter().find(|i| i.tag == "-K1").unwrap().part.clone()).unwrap().into_owned();
    p.connection_points = openecraft_core::parts::default_connection_points(&p);
    p.connection_points.iter_mut().for_each(|c| c.depth = 12.5);
    prj.parts.retain(|x| x.number != p.number);
    prj.parts.push(p);
    let an = Analysis::build(&prj);
    let ends: &Ends = &an.ends;
    assert_eq!((ends.depth(&w.from), ends.depth(&w.to)), (12.5, 0.0));
    let end = |prj: &openecraft_core::model::Project| ends.end(prj, &w.from, &w.to, "1.5 mm²").unwrap();
    assert_eq!((end(&prj).part(), end(&prj).strip), ("GEN.FER-1.5-12".to_string(), 12.0));
    // Another length, shortened, and the fitting one again.
    let set = |prj: &mut openecraft_core::model::Project, sleeve, cut| set_sleeve(prj, ends, &w.from, &w.to, "1.5 mm²", sleeve, cut);
    set(&mut prj, 18.0, 0.0).unwrap();
    assert_eq!((end(&prj).part(), end(&prj).looks_out(12.5)), ("GEN.FER-1.5-18".to_string(), 5.5));
    set(&mut prj, 18.0, 12.0).unwrap();
    assert_eq!((end(&prj).part(), end(&prj).strip, end(&prj).looks_out(12.5)), ("GEN.FER-1.5-18".to_string(), 12.0, 0.0));
    assert!(end(&prj).describe().contains("shortened to 12 mm"), "{}", end(&prj).describe());
    assert!(set(&mut prj, 9.0, 0.0).unwrap_err().contains("8, 10, 12, 18"));
    assert!(set(&mut prj, 0.0, 1.0).is_err());
    set(&mut prj, 0.0, 0.0).unwrap();
    assert_eq!(end(&prj).part(), "GEN.FER-1.5-12");
    assert!(prj.layout.terminations.is_empty(), "{:?}", prj.layout.terminations);
}

/// F06.15: a part tells how far a conductor is stripped for its clamp and how the clamp is tightened. A bare conductor is
/// stripped as it says, a ferrule as long as it fits in.
#[test]
fn a_clamp_says_how_far_a_conductor_is_stripped() {
    use openecraft_core::production::choose_termination;
    let mut prj = demo_project();
    prj.layout.ferrules = false;
    let w = Analysis::build(&prj).wiring.iter().find(|w| w.from.starts_with("-K1:")).unwrap().clone();
    let mut p = openecraft_core::panel::part_by_number(&prj, &prj.layout.enclosures[0].items.iter().find(|i| i.tag == "-K1").unwrap().part.clone()).unwrap().into_owned();
    p.connection_points = openecraft_core::parts::default_connection_points(&p);
    p.connection_points.iter_mut().for_each(|c| (c.strip, c.min_torque, c.max_torque) = (10.0, 0.8, 1.2));
    prj.parts.retain(|x| x.number != p.number);
    prj.parts.push(p);
    let end = |prj: &openecraft_core::model::Project| Analysis::build(prj).ends.end(prj, &w.from, &w.to, "1.5 mm²").unwrap();
    let ends = Analysis::build(&prj).ends;
    assert_eq!((ends.clamp(&w.from).torque_text(), ends.clamp(&w.to).torque_text()), ("0.8 – 1.2".to_string(), String::new()));
    assert_eq!((end(&prj).kind, end(&prj).strip), (Termination::Bare, 10.0));
    assert_eq!(ends.end(&prj, &w.to, &w.from, "1.5 mm²").unwrap().strip, 8.0, "nothing is known of the other end");
    // The ferrule that goes in as far.
    choose_termination(&mut prj, &ends, &w.from, &w.to, Some(Termination::Ferrule));
    assert_eq!((end(&prj).part(), end(&prj).strip), ("GEN.FER-1.5-10".to_string(), 10.0));
    choose_termination(&mut prj, &ends, &w.from, &w.to, Some(Termination::Bare));
    assert_eq!(end(&prj).strip, 10.0);
}

#[test]
fn the_cutout_of_a_resized_accessory_follows_its_size() {
    let fan = |w, h| PanelItem { id: 1, kind: ItemKind::Accessory, part: "GEN.FAN-OUTLET-120".into(), face: Face::Door, x: 100.0, y: 100.0, w, h, ..Default::default() };
    let cutout = |it: PanelItem| {
        let found = openings(&Enclosure { items: vec![it], ..Default::default() }, &Project::default(), Face::Door);
        assert_eq!(found.len(), 1);
        (found[0].w, found[0].h)
    };
    assert_eq!(cutout(fan(204.0, 204.0)), (177.0, 177.0));
    let (w, h) = cutout(fan(250.0, 100.0));
    assert!((w - 177.0 * 250.0 / 204.0).abs() < 0.1 && (h - 177.0 * 100.0 / 204.0).abs() < 0.1, "{w} x {h}");
}

/// The opening of a cutout item has its shape, its turn and its corners.
#[test]
fn cutout_items_have_shapes() {
    let cut = |shape, w, h, angle, radius| PanelItem { cutout: CutoutForm { shape, angle, radius }, ..item(1, ItemKind::Cutout, 100.0, 200.0, w, h) };
    let text = |it: &PanelItem| item_opening(it).size_text();
    assert_eq!(text(&cut(CutoutShape::Rect, 60.0, 40.0, 0.0, 0.0)), "60 x 40");
    assert_eq!(text(&cut(CutoutShape::Rect, 60.0, 40.0, 30.0, 5.0)), "60 x 40 R5 30°");
    // A quarter turn is a rectangle of the swapped size.
    assert_eq!(text(&cut(CutoutShape::Rect, 60.0, 40.0, 90.0, 0.0)), "40 x 60");
    assert_eq!(text(&cut(CutoutShape::Slot, 60.0, 20.0, 0.0, 0.0)), "60 x 20 R10");
    let (w, h) = CutoutShape::Hexagon.size(30.0);
    let hexagon = cut(CutoutShape::Hexagon, w, h, 0.0, 0.0);
    assert_eq!((text(&hexagon), text(&cut(CutoutShape::Octagon, 40.0, 40.0, 0.0, 0.0))), ("HEX 30".to_string(), "OCT 40".to_string()));
    // All sides of the regular shapes are as long.
    for it in [&hexagon, &cut(CutoutShape::Octagon, 40.0, 40.0, 15.0, 0.0)] {
        let pts = item_opening(it).outline();
        let sides: Vec<f32> = (0..pts.len()).map(|i| pts[i].dist(pts[(i + 1) % pts.len()])).collect();
        assert!(sides.iter().all(|s| (s - sides[0]).abs() < 0.01), "{sides:?}");
    }
    let b = item_opening(&hexagon).bounds();
    assert!((b.width() - w).abs() < 0.01 && (b.height() - 30.0).abs() < 0.01);

    let refused = |it: &PanelItem| check_cutout(it).unwrap_err();
    check_cutout(&hexagon).unwrap();
    assert!(refused(&cut(CutoutShape::Rect, 60.0, 40.0, 0.0, 21.0)).contains("20 mm"));
    assert!(refused(&cut(CutoutShape::Slot, 60.0, 40.0, 0.0, 5.0)).contains("rectangular"));
    assert!(refused(&PanelItem { round: true, ..cut(CutoutShape::Rect, 40.0, 40.0, 10.0, 0.0) }).contains("round"));
    assert!(check_cutout(&cut(CutoutShape::Rect, 60.0, 40.0, f32::NAN, 0.0)).is_err());
}

/// The shapes reach the drilling list, the DXF and the program of the machine.
#[test]
fn shapes_reach_the_nc_data_and_the_program() {
    let mut prj = Project::default();
    let (w, h) = CutoutShape::Hexagon.size(30.0);
    let cut = |id, x, shape, w, h, angle| PanelItem { cutout: CutoutForm { shape, angle, radius: 0.0 }, ..item(id, ItemKind::Cutout, x, 300.0, w, h) };
    let items = vec![cut(1, 100.0, CutoutShape::Hexagon, w, h, 0.0), cut(2, 200.0, CutoutShape::Octagon, 40.0, 40.0, 0.0), cut(3, 300.0, CutoutShape::Slot, 60.0, 20.0, 45.0)];
    prj.layout.enclosures.push(Enclosure { items, ..Default::default() });
    let csv = nc_csv(&prj, 0, Face::Plate);
    assert!(csv.contains(";Cutout hexagonal;") && csv.contains(";Cutout octagonal;") && csv.contains(";45.0;10.0"), "{csv}");
    let dxf = nc_dxf(&prj, 0, Face::Plate);
    // The outline of the plate, 6 + 8 corners and the slot with two arcs at each end.
    assert_eq!(dxf.matches("0\nVERTEX\n").count(), 4 + 6 + 8 + 6);
    let m = openecraft_core::manufacturing::machines::builtin().remove(0);
    let plan = openecraft_core::manufacturing::strategy::plan(&prj, 0, Face::Plate, &m, &Default::default());
    assert_eq!((plan.count("mill_contour"), plan.ops.len()), (3, 3), "{:?}", plan.problems);
    let d = drilling(&prj.layout.enclosures[0], &prj);
    let sizes: Vec<String> = d[0].kinds.iter().map(|k| k.size()).collect();
    assert_eq!(sizes, ["HEX 30", "OCT 40", "60 x 20 R10 45°"]);
}

/// A free outline reaches the NC data and the program, and one that cannot be cut is refused.
#[test]
fn a_free_outline_is_cut_along_its_corners() {
    let corners = |v: &[(f32, f32)]| v.iter().map(|(x, y)| p(*x, *y)).collect::<Vec<_>>();
    let cut = |v: &[(f32, f32)]| {
        let mut it = item(1, ItemKind::Cutout, 100.0, 200.0, 40.0, 40.0);
        it.set_cutout_outline(&corners(v));
        it
    };
    // An L, y down; its middle stays where the cutout was.
    let shape = cut(&[(0.0, 0.0), (80.0, 0.0), (80.0, 30.0), (30.0, 30.0), (30.0, 60.0), (0.0, 60.0)]);
    check_cutout(&shape).unwrap();
    assert_eq!((shape.w, shape.h, shape.center()), (80.0, 60.0, p(120.0, 220.0)));
    let o = item_opening(&shape);
    assert_eq!(o.size_text(), "OUTLINE 80 x 60");
    for (x, y) in [(80.0, 190.0), (160.0, 190.0), (160.0, 220.0), (110.0, 220.0), (110.0, 250.0), (80.0, 250.0)] {
        assert!(o.outline().iter().any(|q| q.dist(p(x, y)) < 1e-3), "{x} {y}: {:?}", o.outline());
    }
    let mut prj = Project::default();
    prj.layout.enclosures.push(Enclosure { items: vec![shape.clone()], ..Default::default() });
    assert!(nc_csv(&prj, 0, Face::Plate).contains(";Cutout outline;"));
    assert_eq!(nc_dxf(&prj, 0, Face::Plate).matches("0\nVERTEX\n").count(), 4 + 6);
    let m = openecraft_core::manufacturing::machines::builtin().remove(0);
    let plan = openecraft_core::manufacturing::strategy::plan(&prj, 0, Face::Plate, &m, &Default::default());
    assert_eq!((plan.count("mill_contour"), plan.problems.len()), (1, 0), "{:?}", plan.problems);
    let program = openecraft_core::manufacturing::post::program(&plan, &m);
    assert_eq!(program.matches("\nG2 X").count(), 1, "{program}");
    // A neck no tool gets through is left to the hand, and the plan says so.
    prj.layout.enclosures[0].items = vec![cut(&[(0.0, 0.0), (30.0, 0.0), (30.0, 18.0), (60.0, 18.0), (60.0, 0.0), (90.0, 0.0), (90.0, 40.0), (60.0, 40.0), (60.0, 21.0), (30.0, 21.0), (30.0, 40.0), (0.0, 40.0)])];
    let plan = openecraft_core::manufacturing::strategy::plan(&prj, 0, Face::Plate, &m, &Default::default());
    assert_eq!((plan.count("manual"), plan.problems.len()), (1, 1), "{:?}", plan.problems);

    for bad in [&[(0.0, 0.0), (10.0, 0.0)][..], &[(0.0, 0.0), (10.0, 0.0), (20.0, 0.0)], &[(0.0, 0.0), (20.0, 20.0), (20.0, 0.0), (0.0, 20.0)], &[(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (20.0, 0.0), (0.0, 20.0)], &[(0.0, 0.0), (40.0, 0.0), (40.0, 40.0), (40.0, 20.0), (0.0, 20.0)]] {
        assert!(check_cutout(&cut(bad)).is_err(), "{bad:?}");
    }
}

#[test]
fn an_item_that_is_not_machined_leaves_the_program_but_keeps_its_screws() {
    use openecraft_core::panel::fastening::fastening_material;
    let part = Part { number: "BOX".into(), width: 80.0, height: 80.0, tech_data: "Mounting holes: M4: 5,5; 75,75".into(), ..Default::default() };
    let device = |id: u64, x: f32| PanelItem { part: "BOX".into(), tag: format!("-T{id}"), ..item(id, ItemKind::Device, x, 100.0, 80.0, 80.0) };
    let mut prj = Project::default();
    prj.parts.push(part);
    let items = vec![device(1, 100.0), device(2, 300.0), item(3, ItemKind::Cutout, 100.0, 300.0, 50.0, 50.0)];
    prj.layout.enclosures.push(Enclosure { name: "+CAB1".into(), width: 600.0, height: 800.0, items, ..Default::default() });
    let made = |prj: &Project| {
        let e = &prj.layout.enclosures[0];
        (holes(e, prj).len(), openings(e, prj, Face::Plate).len())
    };
    let screws = fastening_material(&prj);
    assert_eq!(made(&prj), (4, 1));
    for i in [1, 2] {
        prj.layout.enclosures[0].items[i].not_machined = Some(true);
    }
    assert_eq!(made(&prj), (2, 0));
    assert!(!screws.is_empty());
    assert_eq!(fastening_material(&prj), screws);
    let e = &prj.layout.enclosures[0];
    assert_eq!(unsure(e, &prj, Face::Plate), Unsure { assumed: vec![], left_out: vec![2, 3] });
    assert!(drilling(e, &prj)[0].features.iter().all(|f| f.item == 1));
}

/// F26.1: the surface says what the machine makes, and the switch of an item wins over it.
#[test]
fn the_surface_presets_what_is_machined() {
    use openecraft_core::manufacturing::strategy::Surface;
    let part = Part { number: "CLIP".into(), width: 80.0, height: 80.0, tech_data: "Mounting holes: M4: 5,5; 75,75\nFront cutout: 46 x 46".into(), ..Default::default() };
    let device = |id: u64, x: f32| PanelItem { part: "CLIP".into(), ..item(id, ItemKind::Device, x, 200.0, 80.0, 80.0) };
    let mut prj = with(&[part]);
    prj.layout.enclosures.push(Enclosure { name: "+CAB1".into(), width: 600.0, height: 800.0, items: vec![device(1, 100.0), device(2, 300.0)], ..Default::default() });
    let items = |prj: &Project, face: Face| {
        let e = &prj.layout.enclosures[0];
        let mut v: Vec<u64> = holes_on(e, prj, face).iter().map(|h| h.item).chain(openings(e, prj, face).iter().map(|o| o.item)).collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    assert_eq!((items(&prj, Face::Plate), items(&prj, Face::Door)), (vec![1, 2], vec![1, 2]));
    let screws = openecraft_core::panel::fastening::fastening_material(&prj);
    // The cutout in front of a device of the plate is in the door, and made as the door is.
    prj.layout.manufacturing.strategy.by_hand = [Surface::MountingPlate].into();
    assert_eq!((items(&prj, Face::Plate), items(&prj, Face::Door)), (vec![], vec![1, 2]));
    assert_eq!(unsure(&prj.layout.enclosures[0], &prj, Face::Plate).left_out, [1, 2]);
    assert_eq!(openecraft_core::panel::fastening::fastening_material(&prj), screws);
    prj.layout.manufacturing.strategy.by_hand = [Surface::Door].into();
    assert_eq!((items(&prj, Face::Plate), items(&prj, Face::Door)), (vec![1, 2], vec![]));
    // The switch of the item, both ways.
    prj.layout.enclosures[0].items[0].not_machined = Some(false);
    prj.layout.enclosures[0].items[1].not_machined = Some(true);
    assert_eq!((items(&prj, Face::Plate), items(&prj, Face::Door)), (vec![1], vec![1]));
}

/// The switch was true or left out before it could say that the machine makes an item all the same.
#[test]
fn the_machining_switch_reads_as_it_was_stored() {
    let read = |text: &str| serde_json::from_str::<PanelItem>(text).unwrap().not_machined;
    assert_eq!((read(r#"{"not_machined":true}"#), read("{}"), read(r#"{"not_machined":false}"#)), (Some(true), None, Some(false)));
    assert!(!serde_json::to_string(&PanelItem::default()).unwrap().contains("not_machined"));
    let s = serde_json::to_string(&openecraft_core::manufacturing::Strategy::default()).unwrap();
    assert!(!s.contains("by_hand") && !s.contains("holes_from"), "{s}");
}

/// F26.1: the holes of rails and ducts keep their spacing from the side of the project.
#[test]
fn holes_of_rails_and_ducts_are_counted_from_the_side_of_the_project() {
    use openecraft_core::manufacturing::strategy::HolesFrom;
    // Not perforated: no slot moves a hole.
    let of = |x: HolesFrom, y: HolesFrom| {
        let mut prj = with(&[Part { number: "SOLID".into(), ..Default::default() }]);
        (prj.layout.manufacturing.strategy.holes_from_x, prj.layout.manufacturing.strategy.holes_from_y) = (x, y);
        prj
    };
    let along = |it: &PanelItem, prj: &Project| {
        let mut v: Vec<f32> = item_holes(it, prj).iter().map(|h| if it.horizontal() { h.pos.x - it.x } else { h.pos.y - it.y }).collect();
        v.sort_by(f32::total_cmp);
        v
    };
    let near = |a: &[f32], b: &[f32]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
    let expected = [
        (ItemKind::Rail, [12.5, 188.75, 365.0, 541.25, 717.5].to_vec(), [12.5, 212.5, 412.5, 612.5, 717.5].to_vec()),
        (ItemKind::Duct, [20.0, 250.0, 480.0, 710.0].to_vec(), [20.0, 320.0, 620.0, 710.0].to_vec()),
    ];
    for (kind, even, counted) in expected {
        let lying = PanelItem { part: "SOLID".into(), ..item(1, kind, 100.0, 300.0, 730.0, 35.0) };
        let upright = PanelItem { part: "SOLID".into(), ..item(2, kind, 100.0, 300.0, 35.0, 730.0) };
        let turned: Vec<f32> = counted.iter().rev().map(|t| 730.0 - t).collect();
        for (x, y, lies, stands) in [
            (HolesFrom::Even, HolesFrom::Even, &even, &even),
            (HolesFrom::Start, HolesFrom::End, &counted, &turned),
            (HolesFrom::End, HolesFrom::Start, &turned, &counted),
        ] {
            let prj = of(x, y);
            let (a, b) = (along(&lying, &prj), along(&upright, &prj));
            assert!(near(&a, lies) && near(&b, stands), "{x:?} {y:?}: {a:?} {b:?}");
        }
    }
}

/// The sheet has the holes all the same: a machined one too close to them is still found.
#[test]
fn holes_made_by_hand_still_keep_their_distance() {
    let found = |not_machined: bool| {
        let duct = |id: u64, y: f32| item(id, ItemKind::Duct, 100.0, y, 300.0, 40.0);
        let mut prj = Project::default();
        let items = vec![duct(1, 100.0), PanelItem { not_machined: Some(not_machined), ..duct(2, 105.0) }];
        prj.layout.enclosures.push(Enclosure { name: "+CAB1".into(), width: 600.0, height: 800.0, items, ..Default::default() });
        let e = &prj.layout.enclosures[0];
        openecraft_core::panel::validate(&prj, e).iter().filter(|f| f.kind == openecraft_core::panel::CheckKind::Manufacturing && f.items == [1, 2]).count()
    };
    assert_eq!((found(false), found(true)), (1, 1));
}

#[test]
fn a_front_cutout_that_is_not_machined_is_named_at_the_door() {
    let part = Part { number: "CLIP".into(), width: 80.0, height: 80.0, tech_data: "Fastening: clip\nFront cutout: 46 x 46".into(), ..Default::default() };
    let device = PanelItem { part: "CLIP".into(), ..item(1, ItemKind::Device, 200.0, 200.0, 80.0, 80.0) };
    let mut e = Enclosure { name: "+CAB1".into(), width: 600.0, height: 800.0, items: vec![device], ..Default::default() };
    let parts = with(&[part]);
    assert_eq!((openings(&e, &parts, Face::Door).len(), unsure(&e, &parts, Face::Door)), (1, Unsure::default()));
    e.items[0].not_machined = Some(true);
    assert_eq!((openings(&e, &parts, Face::Door).len(), unsure(&e, &parts, Face::Door).left_out), (0, vec![1]));
    assert_eq!(unsure(&e, &parts, Face::Plate), Unsure::default());
}

#[test]
fn items_without_drilling_data_are_reported() {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "BOX".into(), width: 80.0, height: 80.0, ..Default::default() });
    let device = |id: u64, face: Face| PanelItem { part: "BOX".into(), tag: format!("-T{id}"), face, ..item(id, ItemKind::Device, 100.0 * id as f32, 100.0, 80.0, 80.0) };
    // Screwed onto the plate, in the door, and one on a rail, which needs no hole.
    let rail = PanelItem { d: 7.5, ..item(9, ItemKind::Rail, 50.0, 400.0, 400.0, 35.0) };
    let mut clipped = device(3, Face::Plate);
    clipped.seat_on(&rail);
    prj.layout.enclosures.push(Enclosure { name: "+CAB1".into(), width: 600.0, height: 800.0, items: vec![device(1, Face::Plate), device(2, Face::Door), rail, clipped], ..Default::default() });
    let found: Vec<String> = openecraft_core::panel::drilling_problems(&prj).iter().map(|i| i.message()).collect();
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().any(|m| m.ends_with("-T1")) && found.iter().any(|m| m.ends_with("-T2")), "{found:?}");
    // The maker's holes, or drilled by hand: nothing is assumed any more.
    prj.parts[0].tech_data = "Mounting holes: M4: 5,5; 75,75".into();
    prj.layout.enclosures[0].items[1].not_machined = Some(true);
    assert!(openecraft_core::panel::drilling_problems(&prj).is_empty());
}
