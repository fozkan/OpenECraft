use super::*;
use openecraft_core::model::{Cable, CableLengthUnit};
use openecraft_core::panel::{Enclosure, PanelItem};
use openecraft_core::parts::Part;

fn cable(id: u64, part: &str, ty: &str, cores: &str, cs: &str, length: f32) -> Cable {
    Cable { id, tag: format!("-W{id}"), part: part.into(), cable_type: ty.into(), cores: cores.into(), cross_section: cs.into(), length, ..Default::default() }
}

#[test]
fn cable_lengths_are_summed_per_part_and_type() {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "CAB-5G2.5".into(), type_number: "ÖLFLEX 5G2.5".into(), quantity_unit: "m".into(), ..Default::default() });
    prj.cables = vec![
        cable(1, "CAB-5G2.5", "", "1 2 3 4 GNYE", "2.5", 12.5),
        cable(2, "CAB-5G2.5", "", "1 2 3 4 GNYE", "2.5", 7.0),
        cable(3, "", "H05VV-F 3G1.5", "BN BU GNYE", "1.5", 4.0),
        cable(4, "", "H05VV-F 3G1.5", "BN BU GNYE", "1.5", 0.0),
        cable(5, "", "LIYCY 2x0.75", "WH BN", "0.75", 3.0),
    ];
    let t = cable_totals(&prj);
    assert_eq!(t.header_texts(), ["Part number", "Type", "Cores × cross-section", "Cables", "Total length (m)", "Longest cable (m)", "Drum length (m)", "Drums needed"]);
    let rows: Vec<Vec<&str>> = t.rows.iter().map(|r| r.iter().map(String::as_str).collect()).collect();
    assert_eq!(
        rows,
        [
            ["CAB-5G2.5", "ÖLFLEX 5G2.5", "5 × 2.5", "2", "19.5", "12.5", "–", "–"],
            ["", "H05VV-F 3G1.5", "3 × 1.5", "2", "4.0 + ?", "4.0", "–", "–"],
            ["", "LIYCY 2x0.75", "2 × 0.75", "1", "3.0", "3.0", "–", "–"],
            ["", "", "Total", "5", "26.5 + ?", "", "", ""],
        ]
    );
    prj.cables[3].length = 1.0;
    assert_eq!(cable_totals(&prj).rows.last().unwrap()[4], "27.5");
    assert!(cable_totals(&Project::default()).rows.is_empty());
}

/// F09.10: the totals in feet; what has no length stays open.
#[test]
fn the_totals_are_given_in_the_unit_of_the_project() {
    let mut prj = Project::default();
    prj.wire_settings.cable_length_unit = CableLengthUnit::Foot;
    prj.cables = [30.48, 60.96, 0.0].iter().enumerate().map(|(i, l)| cable(i as u64 + 1, "CAB", "", "1 2", "1.5", *l)).collect();
    let t = cable_totals(&prj);
    assert_eq!(t.header_texts()[4..], ["Total length (ft)", "Longest cable (ft)", "Drum length (ft)", "Drums needed"]);
    assert_eq!((t.rows[0][4].as_str(), t.rows[1][4].as_str()), ("300.0 + ?", "300.0 + ?"));
    // The drums are counted the same way, whatever unit they are shown in.
    prj.parts.push(Part { number: "CAB".into(), quantity_unit: "m".into(), tech_data: "Stock length: 91.44 m".into(), ..Default::default() });
    assert_eq!(cable_totals(&prj).rows[0][5..], ["200.0", "300.0", "1 + ?"]);
}

/// F09.11: 120 m of a part sold on drums of 100 m are two drums, and three cables of 40 m on drums of 70 m
/// are three, as no cable is made of two pieces.
#[test]
fn the_drums_to_order_are_counted_from_the_single_cables() {
    let drums = |data: &str, lengths: &[f32]| {
        let mut prj = Project::default();
        prj.parts.push(Part { number: "CAB".into(), quantity_unit: "m".into(), tech_data: data.into(), ..Default::default() });
        prj.cables = lengths.iter().enumerate().map(|(i, l)| cable(i as u64 + 1, "CAB", "", "1 2", "1.5", *l)).collect();
        cable_totals(&prj).rows[0][5..].to_vec()
    };
    assert_eq!(drums("Stock length: 100 m", &[60.0, 60.0]), ["60.0", "100.0", "2"]);
    assert_eq!(drums("Stock length: 70", &[40.0, 40.0, 40.0]), ["40.0", "70.0", "3"]);
    assert_eq!(drums("Stock length: 100000 mm", &[40.0, 60.0]), ["60.0", "100.0", "1"]);
    assert_eq!(drums("Stock length: 0,5 km", &[60.0, 0.0]), ["60.0", "500.0", "1 + ?"], "a cable without a length is no zero");
    assert_eq!(drums("Stock length: 100 m", &[0.0]), ["?", "100.0", "0 + ?"]);
    assert_eq!(drums("Stock length: 100 m", &[120.0]), ["120.0", "100.0", "2 (a cable is longer than the drum)"]);
    assert_eq!(drums("Stock length: 100 m", &[60.0, 40.0005])[2], "2", "half a millimetre too long for one drum");
    assert_eq!(drums("Stock length: 100 ft", &[60.0]), ["60.0", "–", "–"]);
}

fn profile(id: u64, kind: ItemKind, part: &str, length: f32) -> PanelItem {
    PanelItem { id, kind, part: part.into(), w: length, h: 40.0, ..Default::default() }
}

#[test]
fn ducts_and_rails_are_summed_per_part_with_the_bars_to_order() {
    let mut prj = Project::default();
    prj.layout.checks.stock_length = 1000.0;
    prj.parts.push(Part { number: "DUCT".into(), description: "Duct 40 x 60".into(), tech_data: "Stock length: 2000 mm".into(), ..Default::default() });
    let cab = |name: &str, items| Enclosure { name: name.into(), no_implicit_plate: true, items, ..Default::default() };
    prj.layout.enclosures = vec![
        cab("+CAB1", vec![profile(1, ItemKind::Duct, "DUCT", 1200.0), profile(2, ItemKind::Duct, "DUCT", 900.0), profile(3, ItemKind::Rail, "RAIL", 450.0), profile(4, ItemKind::Device, "DUCT", 900.0)]),
        cab("+CAB2", vec![profile(5, ItemKind::Duct, "DUCT", 700.0), profile(6, ItemKind::Rail, "RAIL", 2300.0), profile(7, ItemKind::Duct, "", 500.0)]),
    ].into();
    let t = ducts_rails_totals(&prj);
    assert_eq!(t.header_texts(), ["Part number", "Description", "Pieces", "Total length (mm)", "Stock length (mm)", "Bars needed"]);
    let rows: Vec<Vec<&str>> = t.rows.iter().map(|r| r.iter().map(String::as_str).collect()).collect();
    // 1200 + 700 on one bar, 900 on the second; the rail of 2300 takes two whole bars
    // and its rest of 300 shares the third with the piece of 450.
    assert_eq!(rows, [["DUCT", "Duct 40 x 60", "3", "2800", "2000", "2"], ["RAIL", "", "2", "2750", "1000", "3"]]);
    prj.layout.enclosures[0].items[0].bom_excluded = true;
    assert_eq!(ducts_rails_totals(&prj).rows[0][2..], ["2", "1600", "2000", "1"]);
}

#[test]
fn the_generic_ducts_come_in_bars_of_their_length() {
    let mut prj = Project::default();
    prj.layout.enclosures = vec![Enclosure { name: "+CAB1".into(), no_implicit_plate: true, items: vec![profile(1, ItemKind::Duct, panel::DUCT_PART, 1500.0), profile(2, ItemKind::Rail, panel::RAIL_PART, 600.0)], ..Default::default() }].into();
    let t = ducts_rails_totals(&prj);
    assert_eq!((t.rows[0][0].as_str(), t.rows[0][4].as_str(), t.rows[0][5].as_str()), (panel::DUCT_PART, "2000", "1"));
    // Rails sold by the metre: the stock length of the panel rules.
    assert_eq!((t.rows[1][0].as_str(), t.rows[1][4].as_str()), (panel::RAIL_PART, "2000"));
}

#[test]
fn busbar_systems_are_listed_when_the_panel_rules_say_so() {
    let mut prj = Project::default();
    let items = vec![profile(1, ItemKind::Busbar, "BUSBAR", 900.0), profile(2, ItemKind::Rail, "RAIL", 600.0), profile(3, ItemKind::Duct, "DUCT", 800.0)];
    prj.layout.enclosures = vec![Enclosure { name: "+CAB1".into(), no_implicit_plate: true, items, ..Default::default() }].into();
    let parts = |prj: &Project| ducts_rails_totals(prj).rows.into_iter().map(|r| r[0].clone()).collect::<Vec<_>>();
    assert_eq!(parts(&prj), ["DUCT", "RAIL"]);
    prj.layout.checks.busbars_in_totals = true;
    assert_eq!(parts(&prj), ["DUCT", "RAIL", "BUSBAR"]);
}
