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

/// A contactor (coil, NO contact) and a project with a drawn coil, a drawn contact and one with three points.
fn contactor() -> (Project, crate::parts::Part) {
    use crate::parts::FunctionTemplate;
    use crate::symlib::{UserPin, UserSymbol};
    let mut prj = Project::default();
    for (key, pins) in [("user:coil", &["A2", "A1"][..]), ("user:no", &["13", "14"]), ("user:three", &["1", "2", "3"])] {
        let pins = pins.iter().map(|l| UserPin { label: (*l).into(), ..Default::default() }).collect();
        prj.symbols.push(UserSymbol { key: key.into(), pins, ..Default::default() });
    }
    let functions = vec![FunctionTemplate::new(FnKind::Coil, "A1 A2"), FunctionTemplate::new(FnKind::No, "23 24")];
    (prj, crate::parts::Part { number: "T.K".into(), functions, ..Default::default() })
}

/// The symbol the editor and `place_part` place the part with, and its connection points.
fn placed(prj: &Project, part: &crate::parts::Part) -> (&'static str, String) {
    use crate::symlib::ema;
    let mut work = prj.clone();
    let found = ema::part_symbol(&mut work, part, None);
    // What is asked without a change is the same.
    match ema::part_symbol_ready(prj, part, None) {
        ema::Ready::Symbol(s) => assert_eq!(s, found),
        ema::Ready::NeedsInstall => assert_eq!(ema::part_symbol_ready(&work, part, None), ema::Ready::Symbol(found.clone())),
    }
    let (key, pins) = found.or_else(|| part_symbol(part)).expect("a symbol");
    (key, pins.join(" "))
}

#[test]
fn a_part_is_placed_with_its_default_function_and_the_symbol_it_names() {
    let (prj, mut part) = contactor();
    assert_eq!(placed(&prj, &part), ("coil", "A1 A2".into()), "as before");
    part.set_default_function(Some(1));
    assert_eq!(placed(&prj, &part), ("no", "23 24".into()), "the built-in symbol of its kind");
    // A project symbol of other designations takes those of the function, one of the same keeps its order.
    part.functions[1].symbol = "user:no".into();
    assert_eq!(placed(&prj, &part), ("user:no", "23 24".into()));
    part.set_default_function(None);
    part.functions[0].symbol = "user:coil".into();
    assert_eq!(placed(&prj, &part), ("user:coil", "A2 A1".into()), "without a mark the first function");
    // Another built-in one.
    let other = crate::parts::function_symbols(&prj).into_iter().find(|s| s.kind == FnKind::Coil && s.points == 2 && s.key != "coil").expect("another coil").key;
    part.functions[0].symbol = other.into();
    assert_eq!(placed(&prj, &part), (other, "A1 A2".into()));
}

#[test]
fn a_symbol_that_is_missing_or_does_not_fit_gives_way_to_the_built_in_one() {
    use crate::parts::check_function_symbol;
    let (prj, mut part) = contactor();
    for (key, why) in [("user:gone", Mismatch::Unknown), ("user:three", Mismatch::Pins(vec!["1".into(), "2".into(), "3".into()]))] {
        part.functions[0].symbol = key.into();
        assert_eq!(placed(&prj, &part), ("coil", "A1 A2".into()), "{key}");
        assert_eq!(check_function_symbol(&prj, &part, &part.functions[0]), Err(why));
    }
    // So it does for the symbol of the whole part, which stands for that of the default function.
    part.functions[0].symbol.clear();
    part.symbol = "user:gone".into();
    assert_eq!(placed(&prj, &part), ("coil", "A1 A2".into()));
    part.symbol = "user:no".into();
    part.set_default_function(Some(1));
    assert_eq!(placed(&prj, &part), ("user:no", "23 24".into()));
    part.functions[1].symbol = "no".into();
    assert_eq!(placed(&prj, &part), ("no", "23 24".into()), "the function's own goes first");
}

#[test]
fn a_function_names_a_symbol_variant_which_comes_into_the_project() {
    use crate::parts::check_function_symbol;
    use crate::symlib::ema;
    let xml = r#"<EplanPxfRoot Name="Relay" Type="WindowMacro">
        <MacroVariant MacroFuncType="1" VariantId="0" ReferencePoint="0/0/0"><ESymLib ID="0" Name="SPECIAL"/><O4><O26><O17 A1261="0" A1262="13" A1263="0" A1381="300" A1382="3" A1383="7" A185="A1"><S61x183 A1061="1"/><S40x1201 A762="8/0"/></O17></O26></O4></MacroVariant>
        <MacroVariant MacroFuncType="1" VariantId="1" ReferencePoint="0/0/0"><ESymLib ID="0" Name="SPECIAL"/><O4><O26><O17 A1261="0" A1262="13" A1263="0" A1381="300" A1382="3" A1383="7" A185="B1"><S61x183 A1061="1"/><S40x1201 A762="8/0"/></O17></O26></O4></MacroVariant></EplanPxfRoot>"#;
    let variants = ema::decode(xml).unwrap();
    let [first, second]: [&'static str; 2] = [0, 1].map(|i: usize| &*variants[i].symbol.key.clone().leak());
    let (prj, mut part) = contactor();
    part.eplan_variants = variants.iter().map(|v| serde_json::to_value(v).unwrap().into()).collect();
    part.functions[0].pins = "A1".into();
    part.functions[1].pins = "14".into();
    assert_eq!(placed(&prj, &part), (first, "A1".into()), "as before");
    part.functions[1].symbol = second.into();
    assert_eq!(check_function_symbol(&prj, &part, &part.functions[1]), Ok(()), "the part brings it");
    // It comes with the first function, so that the open contact can be placed with it.
    let mut work = prj.clone();
    ema::part_symbol(&mut work, &part, None).unwrap();
    assert_eq!(template_symbol(&work, &part.functions[1]), Some((second, vec!["14".to_string()])));
    part.set_default_function(Some(1));
    assert_eq!(placed(&prj, &part), (second, "14".into()));
    // Marked without a symbol: the built-in one, not the main function of the import.
    part.functions[1].symbol.clear();
    assert_eq!(placed(&prj, &part).0, "no");
    part.functions[1].symbol = second.into();
    part.functions[1].pins = "13 14".into();
    assert_eq!(check_function_symbol(&prj, &part, &part.functions[1]), Err(Mismatch::Pins(vec!["B1".into()])));
    assert_eq!(placed(&prj, &part), ("no", "13 14".into()));
}

#[test]
fn an_open_function_is_offered_with_the_symbol_it_names() {
    let (mut prj, mut part) = contactor();
    part.functions[1].symbol = "user:no".into();
    prj.parts.push(part);
    prj.devices.entry("-K1".into()).or_default().parts.push(crate::parts::PartRef { number: "T.K".into(), count: 1, ..Default::default() });
    let offered = |prj: &Project| device_functions(prj, None).into_iter().map(|u| (u.symbol, u.pins.join(" "))).collect::<Vec<_>>();
    assert_eq!(offered(&prj), [("coil", "A1 A2".to_string()), ("user:no", "23 24".to_string())]);
    prj.symbols.clear();
    assert_eq!(offered(&prj)[1].0, "no");
}

#[test]
fn the_part_editor_offers_the_built_in_symbols_and_those_of_the_project_by_kind() {
    let (mut prj, _) = contactor();
    prj.symbols[0].function_kind = Some(FnKind::Coil);
    prj.symbols[1].function_kind = Some(FnKind::No);
    prj.symbols[1].retired = true;
    let offered = crate::parts::function_symbols(&prj);
    let of = |key: &str| offered.iter().find(|s| s.key == key).map(|s| (s.kind, s.points));
    assert_eq!((of("coil"), of("user:coil"), of("user:no")), (Some((FnKind::Coil, 2)), Some((FnKind::Coil, 2)), None));
}

/// A breaker whose imported symbol draws only its device connection, issue #2767.
fn breaker_without_poles() -> crate::parts::Part {
    let variant = serde_json::json!({
        "function_type": 1, "variant_id": 0, "description": "", "warnings": [],
        "symbol": { "key": "user:ema:T.Q:1:0", "name": "T.Q", "pins": [{ "label": "CT", "pos": { "x": 0, "y": 0 } }] }
    });
    let functions = vec![crate::parts::FunctionTemplate::new(FnKind::Breaker3, "1 3 5 2 4 6"), crate::parts::FunctionTemplate::new(FnKind::Generic, "CT")];
    crate::parts::Part { number: "T.Q".into(), functions, eplan_variants: vec![variant.into()], ..Default::default() }
}

#[test]
fn an_imported_symbol_without_the_poles_of_a_breaker_is_told() {
    let mut part = breaker_without_poles();
    let all = ["1", "3", "5", "2", "4", "6"].map(String::from).to_vec();
    assert_eq!(lacks_poles(&part), Some(LacksPoles { missing: all.clone(), symbol: "cb3", pins: all }));
    // Points without a designation may be the poles; another variant may draw them.
    let with = |labels: &[&str]| {
        let mut v = breaker_without_poles().eplan_variants[0].as_ref().clone();
        v["symbol"]["pins"] = labels.iter().map(|l| serde_json::json!({ "label": l })).collect();
        v
    };
    let poles = ["1", "2", "3", "4", "5", "6"];
    part.eplan_variants = vec![with(&["CT", "", "", "", "", "", ""]).into()];
    assert_eq!(lacks_poles(&part), None);
    part.eplan_variants = vec![with(&["CT"]).into(), with(&poles).into()];
    assert_eq!(lacks_poles(&part), None);
    part.eplan_variants = vec![with(&poles[..4]).into()];
    assert_eq!(lacks_poles(&part).unwrap().missing, ["5", "6"]);
    // The coil of a contactor is no symbol without poles, and a chosen symbol is no question.
    part.functions[0].kind = FnKind::MainContacts3;
    assert_eq!(lacks_poles(&part), None);
    let mut part = breaker_without_poles();
    assert!(part.set_default_eplan_variant("user:ema:T.Q:1:0"));
    assert_eq!(lacks_poles(&part), None);
    let mut part = breaker_without_poles();
    part.set_default_function(Some(0));
    assert_eq!(lacks_poles(&part), None);
}

fn create(prj: &mut Project, tag: &str, count: u32, part: &str) -> Result<Vec<String>, String> {
    let new = NewDevices { first: tag.into(), count, description: "Pump".into(), part: part.into() };
    create_devices(prj, &PartsDb::new(crate::parts::default_catalog()), &new, true)
}

#[test]
fn devices_without_a_symbol_are_listed_until_they_are_placed() {
    let mut prj = demo_project();
    let listed = |prj: &Project| devices(prj, &Index::build(prj)).into_iter().cloned().collect::<Vec<_>>();
    let before = listed(&prj);
    assert_eq!(create(&mut prj, "-Q90", 2, "GEN.LMP-GN-24").unwrap(), ["-Q90", "-Q91"]);
    let mut now = listed(&prj);
    now.retain(|t| !before.contains(t));
    assert_eq!(now, ["-Q90", "-Q91"]);
    assert_eq!((prj.devices["-Q91"].description.as_str(), prj.devices["-Q91"].parts[0].number.as_str()), ("Pump", "GEN.LMP-GN-24"));
    let first = &open_functions(&prj, None, "-Q90")[0];
    assert_eq!((first.tag.as_str(), first.pins.len()), ("-Q90", 2));
    // A symbol with the tag, on any page, takes it off the list; without it the device is back with its data.
    let mut s = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.tag == "-K1").unwrap().clone();
    s.id = prj.new_id();
    s.set_tag("-Q90");
    let id = s.id;
    prj.pages[0].symbols.push(s);
    assert!(!listed(&prj).contains(&"-Q90".to_string()));
    prj.pages[0].symbols.retain(|s| s.id != id);
    assert!(listed(&prj).contains(&"-Q90".to_string()));
}

#[test]
fn a_row_of_tags_counts_on_the_last_number_and_keeps_its_zeros() {
    let prj = demo_project();
    assert_eq!(new_tags(&prj, "=A1-K08", 3).unwrap(), ["=A1-K08", "=A1-K09", "=A1-K10"]);
    assert_eq!(new_tags(&prj, " -MAIN ", 1).unwrap(), ["-MAIN"]);
    for (tag, count) in [("-MAIN", 2), ("K90", 1), ("-K90", 0), ("-K90", MAX_NEW + 1), ("-K4294967295", 2), ("-K99999999999", 2)] {
        assert!(new_tags(&prj, tag, count).is_err(), "{tag} x {count}");
    }
}

#[test]
fn nothing_is_created_when_a_tag_or_the_part_does_not_fit() {
    let mut prj = demo_project();
    let before = prj.to_json();
    // -K1 is placed: a row that meets it is refused as a whole.
    assert!(create(&mut prj, "-K0", 2, "").unwrap_err().contains("-K1"));
    assert!(create(&mut prj, "-K90", 1, "NO.SUCH.PART").is_err());
    assert_eq!(prj.to_json(), before);
}

#[test]
fn a_function_kept_unplaced_stands_for_its_template_and_goes_with_its_device() {
    let mut prj = demo_project();
    let open = |prj: &Project| device_functions(prj, None).into_iter().filter(|u| u.tag == "-K1").count();
    let before = (open(&prj), device_functions(&prj, None).len());
    let first = device_functions(&prj, None).into_iter().find(|u| u.tag == "-K1").unwrap();
    let id = crate::placement_ops::create_unplaced(&mut prj, "-K1", first.symbol, &first.pins, "").unwrap();
    assert_eq!((open(&prj), device_functions(&prj, None).len()), (before.0 - 1, before.1 - 1), "listed once, not as a function of the part too");
    assert_eq!(stored(&prj).iter().map(|u| (u.id, u.pins.clone())).collect::<Vec<_>>(), [(id, first.pins)]);
    // The kept functions go with their device.
    crate::placement_ops::create_unplaced(&mut prj, "-K90", "coil", &[], "").unwrap();
    assert!(prj.unplaced_functions().any(|s| s.tag == "-K90"));
    crate::cross_select::delete_device(&mut prj, "-K90");
    assert!(prj.unplaced_functions().all(|s| s.tag != "-K90") && !prj.devices.contains_key("-K90"));
}
