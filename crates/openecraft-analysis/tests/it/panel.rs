use openecraft_core::panel::*;
use openecraft_core::sample::demo_project;


#[test]
fn layout_material_in_bom() {
    let prj = demo_project();
    let material = layout_material(&prj);
    let get = |n: &str| material.iter().find(|m| m.0 == n).map(|m| m.1);
    assert_eq!(get(ENCLOSURE_PART), Some(1.0));
    // Three rails of 430 mm, sold per metre
    assert_eq!(get(RAIL_PART), Some(1.29));
    // 3380 mm of duct in 2 m pieces
    assert_eq!(get(DUCT_PART), Some(2.0));
    let an = openecraft_analysis::checked_analysis(&prj);
    let bom = &an.report(&prj, openecraft_core::model::ReportKind::BillOfMaterials).unwrap();
    let rail = bom.rows.iter().find(|r| r[3] == RAIL_PART).unwrap();
    assert_eq!((rail[1].as_str(), rail[2].as_str()), ("1.29", "m"));
    // Below each profile the pieces to cut, without a part number of their own.
    let below = |part: &str| {
        let at = bom.rows.iter().position(|r| r[3] == part).unwrap();
        bom.rows[at + 1..].iter().take_while(|r| r[3].is_empty() && r[0].contains('.')).map(|r| (r[0].clone(), r[1].clone(), r[6].clone(), r[7].clone())).collect::<Vec<_>>()
    };
    let rails = below(RAIL_PART);
    assert_eq!(rails.len(), 1, "{rails:?}");
    assert!(rails[0].0.ends_with(".1") && rails[0].1 == "3" && rails[0].2 == "Cut length 430 mm" && rails[0].3 == "+CAB1", "{rails:?}");
    let ducts: Vec<(String, String)> = below(DUCT_PART).into_iter().map(|r| (r.1, r.2)).collect();
    assert_eq!(ducts, [("2", "Cut length 670 mm"), ("2", "Cut length 550 mm"), ("2", "Cut length 470 mm")].map(|(n, t)| (n.to_string(), t.to_string())));
    // Integration exports do not count the pieces as material of their own.
    let lines = openecraft_integration::integration::bom(&prj, &an);
    assert_eq!(lines.iter().filter(|l| l.part == RAIL_PART).count(), 1);
}

#[test]
fn wire_list_shows_the_number_of_open_wires() {
    // #465: a wire not routed (device not placed) lost its wire number in the wire list.
    let mut prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    openecraft_core::wirenum::renumber(&mut prj, &an.open, &an.netlist, true);
    let an = openecraft_analysis::checked_analysis(&prj);
    for w in an.open_wires.iter() {
        let c = an.connections.iter().find(|c| openecraft_core::netlist::pin_designation(&prj, c.a) == w.from && openecraft_core::netlist::pin_designation(&prj, c.b) == w.to).unwrap();
        assert_eq!(w.number, c.number, "{} - {}", w.from, w.to);
    }
    assert!(an.open_wires.iter().any(|w| !w.number.is_empty()));
    let report = an.report(&prj, openecraft_core::model::ReportKind::PanelWiring).unwrap();
    let open: Vec<&str> = report.rows.iter().skip(report.rows.len() - an.open_wires.len()).map(|r| r[1].as_str()).collect();
    assert_eq!(open, an.open_wires.iter().map(|w| w.number.as_str()).collect::<Vec<_>>());
}

#[test]
fn virtual_wiring_of_demo() {
    let prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(!an.wiring.is_empty());
    for w in &an.wiring {
        // Wires between door devices stay on the door, a link of one device at the device.
        assert_eq!(w.route.via_ducts, !w.on_door() && !w.links_one_device(), "{} - {}", w.from, w.to);
        assert!(w.length > prj.layout.wire_reserve);
    }
    // Q1 feeds the main contacts of K1 inside the cabinet.
    assert!(an.wiring.iter().any(|w| w.from.starts_with("-Q1") && w.to.starts_with("-K1")));
    // The motor is in the field: its connections stay open.
    let report = &an.report(&prj, openecraft_core::model::ReportKind::PanelWiring).unwrap();
    assert!(report.rows.iter().any(|r| r[3].starts_with("-M1") && r[8] == "device not placed"));
    // Plate ends know their connection point: above the start of the route on the plate.
    let w = an.wiring.iter().find(|w| w.door.0.is_none() && !w.route.points.is_empty()).expect("plate wire");
    let (t, q) = (w.terminals.0.expect("terminal"), w.route.points[0]);
    assert!((t[0] - PLATE_MARGIN - q.x).abs() < 0.01 && (t[1] - PLATE_MARGIN - q.y).abs() < 0.01 && t[2] > PLATE_Z, "{t:?} {q:?}");
}

#[test]
fn the_panel_wiring_lists_a_link_between_two_points_of_one_device() {
    // The conveyor feeds the auxiliary contacts -K1:53 and -K1:83 from 24 V.
    let prj = openecraft_core::sample::example("conveyor").unwrap();
    let an = openecraft_analysis::checked_analysis(&prj);
    let report = an.report(&prj, openecraft_core::model::ReportKind::PanelWiring).unwrap();
    assert!(report.rows.iter().any(|r| r.iter().any(|c| c == "-K1:53") && r.iter().any(|c| c == "-K1:83")));
}
