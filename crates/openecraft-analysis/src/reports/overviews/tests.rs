use super::*;
use crate::reports::{table, Analysis};
use openecraft_core::parts::Part;
use openecraft_core::sample::{demo_project, EXAMPLES};
use std::collections::{BTreeMap, BTreeSet};

fn report(prj: &Project, kind: ReportKind) -> Table {
    table(prj, &Analysis::build(prj), kind)
}

fn cell<'a>(t: &'a Table, row: usize, header: &str) -> &'a str {
    &t.rows[row][t.column(header).unwrap()]
}

#[test]
fn an_empty_project_gives_headers_only() {
    for kind in [ReportKind::AssemblyOverview, ReportKind::PlcCardOverview, ReportKind::PlacedMacros] {
        let t = report(&Project::default(), kind);
        assert!(!t.headers.is_empty() && t.rows.is_empty(), "{kind:?}: {:?}", t.rows);
    }
}

#[test]
fn the_assembly_overview_lists_the_components_at_any_depth() {
    use openecraft_core::parts::Component;
    let mut prj = demo_project();
    let part = |number: &str, components: &[(&str, f32)]| Part { number: number.into(), description: format!("About {number}"), components: components.iter().map(|(n, q)| Component { number: (*n).into(), quantity: *q }).collect(), ..Default::default() };
    prj.parts.extend([part("SET", &[("INNER", 2.0), ("SCREW", 4.0)]), part("INNER", &[("SCREW", 3.0)]), part("SCREW", &[])]);
    for tag in ["-M1", "-K1"] {
        prj.devices.get_mut(tag).unwrap().parts.push(openecraft_core::model::PartRef { number: "SET".into(), ..Default::default() });
    }
    let t = report(&prj, ReportKind::AssemblyOverview);
    assert_eq!(t.header_texts(), ["Assembly part", "Nesting level", "Part number", "Qty per assembly", "Total quantity", "Description", "Manufacturer", "Order number", "Devices"]);
    let shown: Vec<Vec<&str>> = t.rows.iter().filter(|r| r[0] == "SET").map(|r| [1, 2, 3, 4, 8].map(|c| r[c].as_str()).to_vec()).collect();
    assert_eq!(shown, [["0", "SET", "", "2", "-K1, -M1"], ["1", "INNER", "2", "4", ""], ["2", "SCREW", "6", "12", ""], ["1", "SCREW", "4", "8", ""]]);
    assert!(t.targets.iter().all(Option::is_some));
    // A part without components is no assembly.
    assert!(!t.rows.iter().any(|r| r[0] == "SCREW" || r[0] == "INNER"));
}

#[test]
fn the_plc_card_overview_has_every_card_with_its_use_and_addresses() {
    use openecraft_core::model::plc_hw::{Scheme, Station};
    let mut prj = demo_project();
    let t = report(&prj, ReportKind::PlcCardOverview);
    let tags: Vec<&str> = t.rows.iter().map(|r| r[0].as_str()).collect();
    assert_eq!(tags, plc::cards(&prj));
    let used = plc_hw::used(&prj, "-A1");
    let of = |t: &Table, header: &str| cell(t, t.rows.iter().position(|r| r[0] == "-A1").unwrap(), header).to_string();
    assert!(used.0 > 0 && of(&t, "Inputs used") == used.0.to_string() && !of(&t, "Part number").is_empty() && !of(&t, "Page").is_empty());

    let station = prj.new_id();
    prj.plc.stations.push(Station { id: station, name: "PLC1".into(), ..Default::default() });
    let card = PlcCard { start_byte: 4, station, slot: "2".into(), cpu: true, description: "Inputs of the hall".into(), areas: AddressArea::parse_list("I4:16, I8:8, Q3:8").unwrap(), ..Default::default() };
    prj.plc_cards.insert("-A1".into(), card);
    let t = report(&prj, ReportKind::PlcCardOverview);
    assert_eq!(t.rows[0][0], "-A1", "cards of no station last");
    assert_eq!(["Station", "Slot number", "Role", "Description", "Input bytes", "Output bytes"].map(|h| of(&t, h)), ["PLC1", "2", "CPU", "Inputs of the hall", "4-5, 8", "3"]);
    prj.plc.stations[0].scheme = Scheme::Rockwell;
    assert_eq!(of(&report(&prj, ReportKind::PlcCardOverview), "Input bytes"), "");
}

#[test]
fn the_title_page_has_the_data_of_the_project_and_no_settings() {
    let mut prj = demo_project();
    let set = |prj: &mut Project, key: &str, value: &str| properties::set(prj, &Object::Project, key, value).unwrap();
    set(&mut prj, "project.customer", "ACME");
    set(&mut prj, "project.mains_voltage", "400");
    set(&mut prj, "project.min_text_height", "2.5");
    prj.info.properties.insert("Hall".into(), "7".into());
    let t = report(&prj, ReportKind::TitlePage);
    assert_eq!(t.header_texts(), ["Property", "Value"]);
    let of = |name: &str| t.rows.iter().find(|r| r[0] == name).map(|r| r[1].as_str());
    assert_eq!((of("Project name"), of("Customer"), of("Hall")), (Some(prj.info.name.as_str()), Some("ACME"), Some("7")));
    assert_eq!(of("Number of pages"), Some(prj.pages.len().to_string().as_str()));
    assert!(t.rows.iter().any(|r| r[1] == "400 V"), "with its unit: {:?}", t.rows);
    assert!(t.rows.iter().all(|r| !r[1].trim().is_empty() && !r[1].starts_with("2.5")), "no setting: {:?}", t.rows);
    // What the examples show: data of the project alone.
    let names: BTreeSet<String> = EXAMPLES.iter().map(|e| (e.build)()).flat_map(|p| report(&p, ReportKind::TitlePage).rows).map(|r| r[0].clone()).collect();
    let shown = ["Company", "Created by", "Date", "Number of cables", "Number of devices", "Number of pages", "Project description", "Project name", "Project revision"];
    assert_eq!(names.iter().map(String::as_str).collect::<Vec<_>>(), shown);
}

#[test]
fn the_placed_macros_come_with_their_values_and_their_value_set() {
    let values = |of: &[(&str, &str)]| -> BTreeMap<String, String> { of.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() };
    let mut prj = demo_project();
    let i = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    let symbol = prj.pages[i].symbols[0].id;
    let placed = |id: u64, name: &str, variant: &str, v: &[(&str, &str)]| openecraft_core::model::macro_box::MacroBox { id, name: name.into(), variant: variant.into(), values: values(v), items: vec![symbol], ..Default::default() };
    prj.pages[i].macro_boxes = vec![placed(900_001, "Pump", "B", &[("KW", "1.5")]), placed(900_002, "Fan", "", &[("KW", "2"), ("U", "400")]), placed(900_003, "Pump", "", &[("KW", "7")])];
    // The project keeps the macros with parameters, no others.
    let sets = vec![openecraft_core::macros::ValueSet { name: "Small".into(), values: values(&[("KW", "1.5")]) }];
    prj.component_classes.push(openecraft_core::macros::Macro { name: "Pump".into(), description: "Pump drive".into(), value_sets: sets, ..Default::default() }.into());
    let t = report(&prj, ReportKind::PlacedMacros);
    let page = prj.page_full_name(&prj.pages[i]);
    let page = page.as_str();
    assert_eq!(t.header_texts(), ["Macro", "Description", "Variant", "Value set", "Values", "Page"]);
    assert_eq!(t.rows, [["Fan", "", "", "", "KW=2; U=400", page], ["Pump", "Pump drive", "B", "Small", "KW=1.5", page], ["Pump", "Pump drive", "", "", "KW=7", page]]);
    assert!(t.targets.iter().all(|t| *t == Some((i, symbol))));
}

/// The points of all cards are counted in one pass over the pages, with the result of counting them card by card.
#[test]
fn the_modules_of_all_cards_are_those_of_each_card() {
    for prj in std::iter::once(demo_project()).chain(openecraft_core::sample::EXAMPLES.iter().map(|e| (e.build)())) {
        let cards = plc::cards(&prj);
        let each: Vec<_> = cards.iter().map(|c| plc_hw::card_module(&prj, c)).collect();
        assert_eq!(plc_hw::card_modules(&prj, &cards), each);
    }
}
