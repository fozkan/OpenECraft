use super::*;
use crate::sample::demo_project;

#[test]
fn plc_channels_without_symbol() {
    let prj = demo_project();
    let channels = plc_channels(&prj);
    let a1: Vec<&Unplaced> = channels.iter().filter(|c| c.tag == "-A1").collect();
    assert!(!a1.is_empty(), "the 16 inputs of -A1 are not all placed");
    assert!(a1.iter().all(|c| c.symbol == "plc_in"));
    assert!(!a1.iter().any(|c| c.label == "I0.0" || c.label == "I0.2"), "placed channels are left out");
    assert!(a1.iter().any(|c| c.label == "I0.3"));
    assert!(channels.iter().any(|c| c.tag == "-A2" && c.symbol == "plc_out"));
}

#[test]
fn part_functions_not_used_yet() {
    let prj = demo_project();
    let funcs = device_functions(&prj, None);
    // -K1 has an auxiliary contact block (2 NO + 2 NC) of which not all contacts are drawn.
    let k1: Vec<&Unplaced> = funcs.iter().filter(|f| f.tag == "-K1").collect();
    assert!(!k1.is_empty(), "{funcs:?}");
    assert!(k1.iter().all(|f| crate::symbols::builtin(f.symbol).is_some()));
    assert!(!funcs.iter().any(|f| f.tag == "-A1" || f.tag == "-X1"), "PLC points and terminals are listed elsewhere");
    assert_eq!(symbol_for(FnKind::No), Some("no"));
    assert_eq!(symbol_for(FnKind::Coil), Some("coil"));
}

#[test]
fn defined_potentials_without_a_connection_point_are_unplaced() {
    let mut prj = crate::sample::demo_project();
    for pg in &mut prj.pages {
        pg.symbols.retain(|s| s.label != "L2");
    }
    prj.potentials.retain(|p| p.name != "L2");
    let before = potentials(&prj).len();
    prj.potentials.push(crate::model::potentials::PotentialDef { name: "L2".into(), description: "Phase 2".into(), ..Default::default() });
    prj.potentials.push(crate::model::potentials::PotentialDef { name: "+48V".into(), ..Default::default() });
    let list = potentials(&prj);
    assert_eq!(list.len(), before + 2);
    let l2 = list.iter().find(|u| u.label == "L2").unwrap();
    assert_eq!((l2.symbol, l2.title.as_str()), ("pot_l2", "L2  Phase 2"));
    assert_eq!(list.iter().find(|u| u.label == "+48V").unwrap().symbol, "pot");
}

#[test]
fn parts_are_placed_with_the_symbol_of_their_main_function() {
    let parts = crate::parts::default_catalog();
    let get = |n: &str| parts.iter().find(|p| p.number == n).unwrap();
    let (sym, pins) = part_symbol(get("GEN.LMP-GN-24")).expect("lamp");
    assert_eq!(crate::parts::kind_of_symbol(sym), Some(FnKind::Signal));
    assert_eq!(pins, vec!["X1".to_string(), "X2".to_string()]);
    assert_eq!(part_symbol(&crate::parts::Part::default()), None);
}

#[test]
fn generic_functions_are_placed_as_black_boxes_not_as_earth_electrodes() {
    // A drive from an EDZ without a usable macro: its connection points are generic functions.
    let generic = |pins: &str| crate::parts::FunctionTemplate::new(FnKind::Generic, pins);
    let mut drive = crate::parts::Part { number: "SIE.DRIVE".into(), functions: vec![generic("L1 L1"), generic("L2 L2")], ..Default::default() };
    let (sym, pins) = part_symbol(&drive).unwrap();
    assert_eq!((sym, pins), ("box1", vec!["L1".to_string(), "L1".to_string()]));
    assert_eq!(crate::parts::kind_of_symbol(sym), Some(FnKind::Generic), "the box uses the generic function");
    drive.functions[0] = generic("X136.1 X136.2 X136.3");
    assert_eq!(part_symbol(&drive).unwrap().0, "box2");
    drive.functions[0] = generic("1 2 3 4 5 6 7 8 9");
    assert_eq!(part_symbol(&drive).unwrap().0, "box4");
    assert_ne!(symbol_for(FnKind::Generic), Some("earth_electrode"));
}

#[test]
fn a_project_symbol_stands_for_a_part_with_the_same_connection_points() {
    use crate::symlib::{UserPin, UserSymbol};
    let mut prj = Project::default();
    let pin = |label: &str| UserPin { label: label.into(), ..Default::default() };
    for (key, pins) in [("user:cb", vec![pin("2"), pin("1")]), ("user:three", vec![pin("1"), pin("2"), pin("3")]), ("user:blank", vec![pin(""), pin("")])] {
        prj.symbols.push(UserSymbol { key: key.into(), pins, ..Default::default() });
    }
    let mut part = crate::parts::catalog().iter().find(|p| p.number == "GEN.MCB-1P-C6").unwrap().clone();
    assert_eq!(part_symbol_as(&prj, &part, "user:cb"), Ok(("user:cb", vec!["2".to_string(), "1".to_string()])), "in any order, as the symbol names them");
    assert_eq!(part_symbol_as(&prj, &part, "user:blank").unwrap().1, ["1", "2"], "unnamed points take the function's designations");
    assert_eq!(part_symbol_as(&prj, &part, "user:three"), Err(Mismatch::Pins(vec!["1".into(), "2".into(), "3".into()])));
    assert_eq!(part_symbol_as(&prj, &part, "user:none"), Err(Mismatch::Unknown));
    part.functions.clear();
    assert!(part_symbol_as(&prj, &part, "user:three").is_ok(), "a part without connection points takes any symbol");
}

/// The channels of each card in a project with the symbols of that card alone.
fn channels_card_by_card(prj: &Project) -> Vec<Unplaced> {
    crate::plc::cards(prj)
        .into_iter()
        .flat_map(|card| {
            let mut alone = prj.clone();
            for pg in &mut alone.pages {
                pg.symbols.retain(|s| s.tag == card);
            }
            plc_channels(&alone).into_iter().filter(move |u| u.tag == card).collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn the_channels_of_a_card_do_not_depend_on_the_other_cards() {
    let samples = std::iter::once(demo_project()).chain(crate::sample::EXAMPLES.iter().map(|e| (e.build)()));
    let mut found = 0;
    for (i, prj) in samples.enumerate() {
        let channels = plc_channels(&prj);
        found += channels.len();
        assert_eq!(channels, channels_card_by_card(&prj), "sample {i}");
    }
    assert!(found > 5, "{found}");
}

#[test]
fn the_time_for_the_channels_grows_with_the_number_of_cards_only() {
    let prj = crate::sample::bench_project(2000, 2026);
    let start = std::time::Instant::now();
    assert!(plc_channels(&prj).len() > 50_000);
    assert!(start.elapsed() < openecraft_base::timing::limit(std::time::Duration::from_secs(3)), "{:?}", start.elapsed());
}

/// The pins of a plug's definition are unplaced functions until a symbol shows them; the plug is no
/// leftover of the data check, and goes with its device alone.
#[test]
fn defined_pins_are_unplaced_functions_and_the_plug_is_kept() {
    use crate::plugs::{add_pins, define, Definition};
    let mut prj = demo_project();
    let (before, issues) = (plug_pins(&prj), crate::verify::verify_data(&prj).findings.len());
    assert!(before.is_empty(), "plugs without a definition have none");
    define(&mut prj, "-X90", Definition { side: Some(crate::symbols::PinKind::Male), ..Default::default() }).unwrap();
    add_pins(&mut prj, "-X90", &["1".into(), "10".into(), "2".into()], None).unwrap();
    prj.devices.entry("-X90".into()).or_default().description = "Motor".into();
    prj.sync_device_ids();
    let list = plug_pins(&prj);
    assert_eq!(list.iter().map(|u| (u.tag.as_str(), u.symbol, u.label.as_str())).collect::<Vec<_>>(), [("-X90", "plug_m", "1"), ("-X90", "plug_m", "2"), ("-X90", "plug_m", "10")]);
    let found = crate::verify::verify_data(&prj).findings;
    assert_eq!(found.len(), issues, "{:?}", found.iter().map(|f| &f.message).collect::<Vec<_>>());
    crate::verify::repair(&mut prj);
    assert!(prj.plugs.contains_key("-X90") && prj.devices.contains_key("-X90"));
    crate::cross_select::delete_device(&mut prj, "-X90");
    assert!(!prj.plugs.contains_key("-X90") && !prj.devices.contains_key("-X90"));
    assert!(plug_pins(&prj).is_empty());
}
