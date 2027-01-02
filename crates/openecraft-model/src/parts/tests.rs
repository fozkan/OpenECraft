use super::*;
use crate::model::SymbolInst;

#[test]
fn a_function_keeps_the_template_of_its_designations() {
    let mut prj = Project::default();
    let part = Part {
        number: "T.K1".into(),
        functions: vec![FunctionTemplate::new(FnKind::No, "13 14"), FunctionTemplate::new(FnKind::No, "23 24"), FunctionTemplate::new(FnKind::No, "33 34")],
        ..Default::default()
    };
    prj.parts.push(part);
    prj.devices.entry("-K1".into()).or_default().parts.push(PartRef { number: "T.K1".into(), count: 1, total: false, ..Default::default() });
    let no = |id: u64, x: f32, pins: &[&str]| SymbolInst { id, sym: "no".into(), tag: "-K1".into(), pos: crate::geom::p(x, 0.0), pins: pins.iter().map(|p| p.to_string()).collect(), ..Default::default() };
    // The left contact has no designations, the right one those of the second template.
    prj.pages[0].symbols.extend([no(7, 10.0, &[]), no(8, 20.0, &["23", "24"])]);
    let pairing = pair_templates(&prj, None, "-K1");
    let pins: Vec<(u64, &str)> = pairing.pairs.iter().map(|(f, t)| (f.id, t.pins.as_str())).collect();
    assert_eq!(pins, vec![(7, "13 14"), (8, "23 24")]);
    assert_eq!(pairing.open, vec![FunctionTemplate::new(FnKind::No, "33 34")]);
    assert!(pairing.unpaired.is_empty());
    assert_eq!(apply_designations(&mut prj, None, "-K1"), 1);
    let pins = |id: u64| prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().pins.join(" ");
    assert_eq!((pins(7), pins(8)), ("13 14".to_string(), "23 24".to_string()));
    assert_eq!(apply_designations(&mut prj, None, "-K1"), 0);
}

/// Roadmap 2.22, decision 10: the template a function keeps goes before the designations and the
/// order of the places; a project with such a function is written in the newest file format.
#[test]
fn a_function_keeps_its_template_before_its_designations() {
    let mut prj = Project::default();
    let part = Part {
        number: "T.K1".into(),
        functions: vec![FunctionTemplate::new(FnKind::No, "13 14"), FunctionTemplate::new(FnKind::No, "23 24"), FunctionTemplate::new(FnKind::No, "33 34")],
        ..Default::default()
    };
    prj.parts.push(part);
    prj.devices.entry("-K1".into()).or_default().parts.push(PartRef { number: "T.K1".into(), count: 1, total: false, ..Default::default() });
    let no = |id: u64, x: f32, pins: &[&str]| SymbolInst { id, sym: "no".into(), tag: "-K1".into(), pos: crate::geom::p(x, 0.0), pins: pins.iter().map(|p| p.to_string()).collect(), ..Default::default() };
    prj.pages[0].symbols.extend([no(7, 10.0, &["13", "14"]), no(8, 20.0, &[])]);
    assert_eq!(keep_templates(&mut prj, None, "-K1"), 2);
    let kept: Vec<u32> = prj.pages[0].symbols.iter().map(|s| s.template).collect();
    assert_eq!(kept, [1, 2]);
    // The second contact, without designations, keeps the third template: the order of the places does not decide.
    prj.pages[0].symbols[1].template = 3;
    let pairing = pair_templates(&prj, None, "-K1");
    let pins: Vec<(u64, &str)> = pairing.pairs.iter().map(|(f, t)| (f.id, t.pins.as_str())).collect();
    assert_eq!(pins, vec![(7, "13 14"), (8, "33 34")]);
    assert_eq!(open_templates(&prj, None, "-K1"), vec![(2, FunctionTemplate::new(FnKind::No, "23 24"))]);
    assert!(unpaired_functions(&prj, None, "-K1").is_empty());
    // Designations that name another template of its kind go before a kept template (its number
    // shifts when the parts change): applying the designations leaves them.
    prj.pages[0].symbols[1].pins = vec!["23".into(), "24".into()];
    assert_eq!(apply_designations(&mut prj, None, "-K1"), 0);
    assert_eq!(pair_templates(&prj, None, "-K1").pairs[1].1.pins, "23 24");
    // A template that is no longer there, or of another kind, is passed over.
    prj.pages[0].symbols[1].pins.clear();
    prj.pages[0].symbols[1].template = 9;
    assert_eq!(pair_templates(&prj, None, "-K1").pairs[1].1.pins, "23 24");
    let text = serde_json::to_string(&prj.pages[0].symbols[1]).unwrap();
    assert!(text.contains("\"template\":9"));
    prj.pages[0].symbols[1].template = 0;
    assert!(!serde_json::to_string(&prj.pages[0].symbols[1]).unwrap().contains("template"));
}

#[test]
fn a_part_brings_its_assembly_into_the_project() {
    let mut db = PartsDb::default();
    let part = |number: &str, of: &[&str]| Part { number: number.into(), components: of.iter().map(|n| Component { number: n.to_string(), quantity: 2.0 }).collect(), ..Default::default() };
    // A cycle (T.C names T.A again) ends where a part is already there.
    for p in [part("T.A", &["T.B"]), part("T.B", &["T.C"]), part("T.C", &["T.A"]), part("T.OTHER", &[])] {
        db.upsert(p);
    }
    let mut prj = Project::default();
    ensure_in_project(&mut prj, &db, "T.A");
    let numbers: Vec<&str> = prj.parts.iter().map(|p| p.number.as_str()).collect();
    assert_eq!(numbers, vec!["T.A", "T.B", "T.C"]);
    assert_eq!(assembly_components(&prj, "T.A", 1.0), vec![("T.B".to_string(), 2.0), ("T.C".to_string(), 4.0)]);
}

#[test]
fn reserve_contacts_are_the_templates_no_function_takes() {
    let mut prj = Project::default();
    let functions = vec![FunctionTemplate::new(FnKind::No, ""), FunctionTemplate::new(FnKind::No, "13 14"), FunctionTemplate::new(FnKind::Nc, "21 22"), FunctionTemplate::new(FnKind::No, "33 34")];
    prj.parts.push(Part { number: "T.K1".into(), functions, ..Default::default() });
    prj.devices.entry("-K1".into()).or_default().parts.push(PartRef { number: "T.K1".into(), count: 1, total: false, ..Default::default() });
    let no = |id: u64, x: f32| SymbolInst { id, sym: "no".into(), tag: "-K1".into(), pos: crate::geom::p(x, 0.0), ..Default::default() };
    // Contacts without designations take the templates with as many designations as
    // their connection points first, in the order of their places; a template without
    // designations is the last choice of its kind.
    prj.pages[0].symbols.extend([no(7, 30.0), no(8, 10.0), no(9, 20.0)]);
    let pairing = pair_templates(&prj, None, "-K1");
    let pins: Vec<(u64, &str)> = pairing.pairs.iter().map(|(f, t)| (f.id, t.pins.as_str())).collect();
    assert_eq!(pins, vec![(8, "13 14"), (9, "33 34"), (7, "")]);
    assert_eq!(reserve_functions(&prj, None, "-K1"), vec![FunctionTemplate::new(FnKind::Nc, "21 22")]);
    // A fourth contact finds no template; the NC template stays in reserve.
    prj.pages[0].symbols.push(no(10, 40.0));
    let pairing = pair_templates(&prj, None, "-K1");
    assert_eq!(pairing.unpaired, vec![PlacedFn { id: 10, channel: None }]);
    assert_eq!(reserve_functions(&prj, None, "-K1"), vec![FunctionTemplate::new(FnKind::Nc, "21 22")]);
}

#[test]
fn symbols_of_the_project_fill_the_functions_of_a_part() {
    use crate::symbols::ContactKind;
    use crate::symlib::{UserPin, UserSymbol};
    let mut prj = Project::default();
    let user = |key: &str, func: Func, based_on: &str, points: usize| UserSymbol { key: key.into(), func, based_on: based_on.into(), pins: vec![UserPin::default(); points], ..Default::default() };
    let coil = prj.symbol("coil").unwrap().func;
    prj.symbols.extend([
        user("user:coil", coil, "coil", 2),
        user("user:coil2", coil, "user:coil", 2),
        user("user:no", Func::Aux(ContactKind::No), "", 2),
        user("user:poles", Func::Aux(ContactKind::MainNo), "", 6),
        // Changed into another function, a copy of itself, and one that names its kind.
        user("user:nc", Func::Aux(ContactKind::Nc), "no", 2),
        user("user:loop", Func::Main { mirror: false }, "user:loop", 2),
        UserSymbol { function_kind: Some(FnKind::Heater), ..user("user:heater", Func::Main { mirror: false }, "", 2) },
    ]);
    let kinds = ["coil", "user:coil2@2", "user:no", "user:poles", "user:nc", "user:loop", "user:heater", "user:gone"].map(|key| prj.symbol_kind(key));
    assert_eq!(kinds, [Some(FnKind::Coil), Some(FnKind::Coil), Some(FnKind::No), Some(FnKind::MainContacts3), Some(FnKind::Nc), None, Some(FnKind::Heater), None]);

    let of = |prj: &Project, sym: &str| crate::functions::kind_of(prj, &SymbolInst { sym: sym.into(), ..Default::default() });
    assert_eq!([of(&prj, "user:coil2"), of(&prj, "user:heater"), of(&prj, "user:loop")], [Some(FnKind::Coil), Some(FnKind::Heater), None]);
    // Another kind of the symbol counts at once.
    let mut changed = prj.clone();
    changed.symbols.iter_mut().find(|u| u.key == "user:heater").unwrap().function_kind = Some(FnKind::Signal);
    assert_eq!((of(&changed, "user:heater@2"), of(&prj, "user:heater@2")), (Some(FnKind::Signal), Some(FnKind::Heater)));

    let functions = [(FnKind::Coil, "A1 A2"), (FnKind::No, "13 14"), (FnKind::No, "33 34"), (FnKind::Nc, "21 22")].map(|(kind, pins)| FunctionTemplate::new(kind, pins));
    prj.parts.push(Part { number: "T.K1".into(), functions: functions.to_vec(), ..Default::default() });
    prj.devices.entry("-K1".into()).or_default().parts.push(PartRef { number: "T.K1".into(), count: 1, total: false, ..Default::default() });
    let placed = |id: u64, sym: &str| SymbolInst { id, sym: sym.into(), tag: "-K1".into(), pos: crate::geom::p(id as f32, 0.0), pins: vec!["x".into(), "y".into()], ..Default::default() };
    prj.pages[0].symbols.extend([placed(1, "user:coil"), placed(2, "user:no")]);
    assert_eq!(main_kind(&prj, "-K1"), Some(FnKind::Coil));
    assert_eq!(reserve_functions(&prj, None, "-K1"), functions[2..], "what is placed is no reserve");
    assert_eq!(apply_designations(&mut prj, None, "-K1"), 2);
    assert_eq!(prj.pages[0].symbols.iter().map(|s| s.pins.join(" ")).collect::<Vec<_>>(), ["A1 A2", "13 14"]);
}

#[test]
fn a_copy_of_a_plc_input_counts_by_the_point_it_was_made() {
    use crate::symbols::PlcPoint;
    use crate::symlib::{UserPin, UserSymbol};
    let mut prj = Project::default();
    let kinds = [
        (PlcPoint::DigitalInput, FnKind::PlcInput),
        (PlcPoint::DigitalOutput, FnKind::PlcOutput),
        (PlcPoint::AnalogInput, FnKind::PlcAnalogInput),
        (PlcPoint::AnalogOutput, FnKind::PlcAnalogOutput),
    ];
    for (i, (point, kind)) in kinds.into_iter().enumerate() {
        let key = format!("user:point{i}");
        prj.symbols.push(UserSymbol { key: key.clone(), func: Func::Plc, based_on: "plc_in".into(), plc_point: Some(point), pins: vec![UserPin::default()], ..Default::default() });
        assert_eq!(prj.symbol_kind(&key), Some(kind));
    }
}

#[test]
fn the_channels_of_a_plc_card_pair_by_their_index() {
    let mut prj = Project::default();
    let ch = |index: u16| crate::symbols::PlcChannelDef { key: format!("ch{index}"), index, input: Some(true), data_type: "Bool".into(), ..Default::default() };
    prj.symbols.push(crate::symlib::UserSymbol { key: "user:card".into(), func: Func::Plc, plc_channels: vec![ch(0), ch(1)], ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 5, sym: "user:card".into(), tag: "-A1".into(), ..Default::default() });
    prj.parts.push(Part { number: "T.A1".into(), functions: vec![FunctionTemplate::new(FnKind::PlcInput, "")], ..Default::default() });
    prj.devices.entry("-A1".into()).or_default().parts.push(PartRef { number: "T.A1".into(), count: 1, total: false, ..Default::default() });
    let pairing = pair_templates(&prj, None, "-A1");
    let paired: Vec<PlacedFn> = pairing.pairs.iter().map(|(f, _)| *f).collect();
    assert_eq!(paired, vec![PlacedFn { id: 5, channel: Some(0) }]);
    assert_eq!(pairing.unpaired, vec![PlacedFn { id: 5, channel: Some(1) }]);
}

#[test]
fn a_part_already_in_the_project_still_brings_its_assembly() {
    let mut db = PartsDb::default();
    let part = |number: &str, of: &[&str]| Part { number: number.into(), components: of.iter().map(|n| Component { number: n.to_string(), quantity: 2.0 }).collect(), ..Default::default() };
    for p in [part("T.B", &["T.C"]), part("T.C", &[])] {
        db.upsert(p);
    }
    let mut prj = Project::default();
    prj.parts.push(part("T.A", &["T.B"]));
    ensure_in_project(&mut prj, &db, "T.A");
    let numbers: Vec<&str> = prj.parts.iter().map(|p| p.number.as_str()).collect();
    assert_eq!(numbers, vec!["T.A", "T.B", "T.C"]);
    assert_eq!(assembly_components(&prj, "T.A", 1.0), vec![("T.B".to_string(), 2.0), ("T.C".to_string(), 4.0)]);
}

#[test]
fn selecting_a_part_skips_accessories_known_only_to_the_database() {
    let mut db = PartsDb::default();
    db.upsert(Part { number: "T.AUX".into(), accessory: true, ..Default::default() });
    db.upsert(Part { number: "T.NEW".into(), ..Default::default() });
    let mut prj = Project::default();
    prj.parts.push(Part { number: "T.OLD".into(), ..Default::default() });
    // An older file: the accessory is assigned, but its data is not in the project.
    let refs = &mut prj.devices.entry("-K1".into()).or_default().parts;
    refs.push(PartRef { number: "T.AUX".into(), count: 1, total: false, ..Default::default() });
    refs.push(PartRef { number: "T.OLD".into(), count: 2, total: false, ..Default::default() });
    select_part(&mut prj, &db, "-K1", "T.NEW", true).unwrap();
    let refs: Vec<(&str, u32)> = prj.devices["-K1"].parts.iter().map(|r| (r.number.as_str(), r.count)).collect();
    assert_eq!(refs, vec![("T.AUX", 1), ("T.NEW", 2)]);
}

#[test]
fn selecting_a_part_the_device_has_already_does_not_assign_it_twice() {
    let db = PartsDb::default();
    let mut prj = Project::default();
    prj.parts.extend([Part { number: "T.A".into(), ..Default::default() }, Part { number: "T.B".into(), ..Default::default() }]);
    let refs = &mut prj.devices.entry("-Q1".into()).or_default().parts;
    refs.push(PartRef { number: "T.A".into(), count: 2, total: false, ..Default::default() });
    refs.push(PartRef { number: "T.B".into(), count: 1, total: false, ..Default::default() });
    select_part(&mut prj, &db, "-Q1", "T.B", true).unwrap();
    let refs: Vec<(&str, u32)> = prj.devices["-Q1"].parts.iter().map(|r| (r.number.as_str(), r.count)).collect();
    assert_eq!(refs, vec![("T.B", 2)]);
}

#[test]
fn a_replaced_part_keeps_its_place_quantity_and_functions() {
    let mut db = PartsDb::default();
    db.upsert(Part { number: "T.NEW".into(), ..Default::default() });
    let mut prj = Project::default();
    prj.parts.extend([Part { number: "T.OLD".into(), ..Default::default() }, Part { number: "T.AUX".into(), ..Default::default() }]);
    let refs = &mut prj.devices.entry("-K1".into()).or_default().parts;
    refs.push(PartRef { number: "T.AUX".into(), count: 1, total: false, ..Default::default() });
    refs.push(PartRef { number: "T.OLD".into(), count: 3, total: true, ..Default::default() });
    let mut no = SymbolInst { id: 7, sym: "no".into(), tag: "-K1".into(), pins: vec!["13".into(), "14".into()], ..Default::default() };
    no.values.insert("function.part_number".into(), "T.OLD".into());
    prj.pages[0].symbols.push(no);
    replace_part(&mut prj, &db, "-K1", "T.OLD", "T.NEW", true).unwrap();
    let refs: Vec<(&str, u32, bool)> = prj.devices["-K1"].parts.iter().map(|r| (r.number.as_str(), r.count, r.total)).collect();
    assert_eq!(refs, vec![("T.AUX", 1, false), ("T.NEW", 3, true)]);
    assert!(prj.parts.iter().any(|p| p.number == "T.NEW"));
    let s = &prj.pages[0].symbols[0];
    assert_eq!((s.values["function.part_number"].as_str(), s.pins.join(" ")), ("T.NEW", "13 14".to_string()));
}

#[test]
fn replacing_a_part_by_one_the_device_has_adds_up_the_quantities() {
    let db = PartsDb::default();
    let mut prj = Project::default();
    prj.parts.extend([Part { number: "T.A".into(), ..Default::default() }, Part { number: "T.B".into(), ..Default::default() }]);
    let refs = &mut prj.devices.entry("-Q1".into()).or_default().parts;
    refs.push(PartRef { number: "T.A".into(), count: 2, total: false, ..Default::default() });
    refs.push(PartRef { number: "T.B".into(), count: 1, total: false, ..Default::default() });
    replace_part(&mut prj, &db, "-Q1", "T.B", "T.A", true).unwrap();
    let refs: Vec<(&str, u32)> = prj.devices["-Q1"].parts.iter().map(|r| (r.number.as_str(), r.count)).collect();
    assert_eq!(refs, vec![("T.A", 3)]);
}

#[test]
fn a_row_that_joins_another_hands_it_its_accessories_and_main_role() {
    // Roadmap 2.22: the row of the replaced part drops out, what pointed at it follows the row it joins.
    let db = PartsDb::default();
    let mut prj = Project::default();
    prj.parts.extend([Part { number: "T.A".into(), ..Default::default() }, Part { number: "T.B".into(), ..Default::default() }]);
    prj.parts.push(Part { number: "T.AUX".into(), accessory: true, fits: vec!["T.A".into(), "T.B".into()], ..Default::default() });
    let row = |number: &str, id: u64, role: PartRole, accessory_of: u64| PartRef { number: number.into(), id, role, accessory_of, ..Default::default() };
    prj.devices.entry("-K1".into()).or_default().parts = vec![row("T.A", 1, PartRole::Further, 0), row("T.B", 2, PartRole::Main, 0), row("T.AUX", 3, PartRole::Accessory, 2)];
    replace_part(&mut prj, &db, "-K1", "T.B", "T.A", true).unwrap();
    let rows: Vec<(&str, u32, u64, PartRole, u64)> = prj.devices["-K1"].parts.iter().map(|r| (r.number.as_str(), r.count, r.id, r.role, r.accessory_of)).collect();
    assert_eq!(rows, vec![("T.A", 2, 1, PartRole::Main, 0), ("T.AUX", 1, 3, PartRole::Accessory, 1)]);
}

#[test]
fn a_row_replaced_by_its_id_keeps_its_id_and_moves_the_functions_bound_to_its_part() {
    let mut db = PartsDb::default();
    db.upsert(Part { number: "T.NEW".into(), ..Default::default() });
    let mut prj = Project::default();
    prj.parts.extend([Part { number: "T.OLD".into(), ..Default::default() }, Part { number: "T.AUX".into(), accessory: true, ..Default::default() }]);
    let aux = PartRef { number: "T.AUX".into(), id: 6, role: PartRole::Accessory, accessory_of: 5, ..Default::default() };
    prj.devices.entry("-K1".into()).or_default().parts = vec![PartRef { number: "T.OLD".into(), id: 5, count: 2, ..Default::default() }, aux];
    let mut no = SymbolInst { id: 7, sym: "no".into(), tag: "-K1".into(), ..Default::default() };
    no.values.insert("function.part_number".into(), "T.OLD".into());
    prj.pages[0].symbols.push(no);
    assert!(replace_row(&mut prj, &db, "-K1", 99, "T.NEW", true).is_err(), "no row 99");
    replace_row(&mut prj, &db, "-K1", 5, "T.NEW", true).unwrap();
    let rows = &prj.devices["-K1"].parts;
    assert_eq!((rows[0].id, rows[0].number.as_str(), rows[0].count, rows[1].accessory_of), (5, "T.NEW", 2, 5));
    assert!(prj.parts.iter().any(|p| p.number == "T.NEW"));
    assert_eq!(prj.pages[0].symbols[0].values["function.part_number"], "T.NEW");
    // An accessory row that gets a part that is no accessory accompanies no row any more.
    replace_row(&mut prj, &db, "-K1", 6, "T.OLD", true).unwrap();
    let rows = &prj.devices["-K1"].parts;
    assert_eq!((rows[1].number.as_str(), rows[1].role, rows[1].accessory_of), ("T.OLD", PartRole::Further, 0));
}

#[test]
fn a_part_the_device_lacks_or_an_accessory_for_a_part_is_not_replaced() {
    let mut db = PartsDb::default();
    db.upsert(Part { number: "T.AUX".into(), accessory: true, ..Default::default() });
    let mut prj = Project::default();
    prj.parts.push(Part { number: "T.A".into(), ..Default::default() });
    prj.devices.entry("-K1".into()).or_default().parts.push(PartRef { number: "T.A".into(), count: 1, total: false, ..Default::default() });
    let before = prj.devices.clone();
    assert!(replace_part(&mut prj, &db, "-K1", "T.GONE", "T.A", true).is_err());
    assert!(replace_part(&mut prj, &db, "-K1", "T.A", "T.NONE", true).is_err());
    assert!(replace_part(&mut prj, &db, "-K1", "T.A", "T.AUX", true).is_err());
    assert_eq!(prj.devices, before);
}

#[test]
fn selecting_a_part_lists_the_designations_it_replaced() {
    let db = PartsDb::default();
    let mut prj = Project::default();
    prj.parts.push(Part { number: "T.K1".into(), functions: vec![FunctionTemplate::new(FnKind::No, "13 14"), FunctionTemplate::new(FnKind::No, "23 24")], ..Default::default() });
    prj.devices.entry("-K1".into()).or_default();
    let no = |id: u64, x: f32, pins: &[&str]| SymbolInst { id, sym: "no".into(), tag: "-K1".into(), pos: crate::geom::p(x, 0.0), pins: pins.iter().map(|p| p.to_string()).collect(), ..Default::default() };
    // The first contact has designations the user typed, the second those of a template,
    // the third none.
    prj.pages[0].symbols.extend([no(7, 10.0, &["97", "98"]), no(8, 20.0, &["13", "14"]), no(9, 30.0, &[])]);
    let selection = select_part(&mut prj, &db, "-K1", "T.K1", true).unwrap();
    assert_eq!(selection.replaced, vec![(7, vec!["97".to_string(), "98".to_string()])]);
    let pins = |id: u64| prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().pins.join(" ");
    assert_eq!((pins(7), pins(8), pins(9)), ("23 24".to_string(), "13 14".to_string(), String::new()));
    assert_eq!(selection.pairing.unpaired, vec![PlacedFn { id: 9, channel: None }]);
}

/// Roadmap 2.22, decision 9: a part put in place of another brings its required accessories too.
#[test]
fn a_replaced_part_brings_its_required_accessories() {
    let mut db = PartsDb::default();
    db.upsert(Part { number: "T.AUX".into(), accessory: true, fits: vec!["T.NEW".into()], ..Default::default() });
    db.upsert(Part { number: "T.NEW".into(), accessories: vec!["T.AUX".into()], required_accessories: vec!["T.AUX".into()], ..Default::default() });
    let mut prj = Project::default();
    prj.parts.push(Part { number: "T.OLD".into(), ..Default::default() });
    prj.devices.entry("-K1".into()).or_default().parts = vec![PartRef { number: "T.OLD".into(), id: 900, ..Default::default() }];
    replace_part(&mut prj, &db, "-K1", "T.OLD", "T.NEW", true).unwrap();
    let rows: Vec<(&str, PartRole, u64)> = prj.devices["-K1"].parts.iter().map(|r| (r.number.as_str(), r.role, r.accessory_of)).collect();
    assert_eq!(rows, vec![("T.NEW", PartRole::Main, 0), ("T.AUX", PartRole::Accessory, 900)]);
    assert!(prj.parts.iter().any(|p| p.number == "T.AUX"), "copied into the project");
    assert!(missing_required_accessories(&prj, Some(&db), "-K1").is_empty());
}

/// Roadmap 2.22, decision 9: a selected part brings its required accessories, as accessory rows of it.
#[test]
fn selecting_a_part_adds_its_required_accessories_unless_told_not_to() {
    let mut db = PartsDb::default();
    db.upsert(Part { number: "T.AUX".into(), accessory: true, fits: vec!["T.K".into()], ..Default::default() });
    db.upsert(Part { number: "T.K".into(), accessories: vec!["T.AUX".into()], required_accessories: vec!["T.AUX".into()], ..Default::default() });
    let mut prj = Project::default();
    select_part(&mut prj, &db, "-K1", "T.K", true).unwrap();
    let rows = prj.devices["-K1"].parts.clone();
    assert_eq!(rows.iter().map(|r| (r.number.as_str(), r.role)).collect::<Vec<_>>(), [("T.K", PartRole::Main), ("T.AUX", PartRole::Accessory)]);
    assert_eq!(rows[1].accessory_of, rows[0].id);
    assert!(prj.parts.iter().any(|p| p.number == "T.AUX"), "copied into the project");
    assert!(missing_required_accessories(&prj, Some(&db), "-K1").is_empty());
    // Selected again: nothing is added twice.
    select_part(&mut prj, &db, "-K1", "T.K", true).unwrap();
    assert_eq!(prj.devices["-K1"].parts, rows);
    // Without: the device lacks it, and adding the missing ones fills the gap.
    select_part(&mut prj, &db, "-K2", "T.K", false).unwrap();
    let main = prj.devices["-K2"].parts[0].id;
    assert_eq!(missing_required_accessories(&prj, Some(&db), "-K2"), [MissingAccessory { of: main, number: "T.AUX".into(), count: 1, choose: false }]);
    assert_eq!(add_required_accessories(&mut prj, &db, "-K2", None), ["T.AUX"]);
    assert!(add_required_accessories(&mut prj, &db, "-K2", None).is_empty());
}

/// Roadmap 2.22 PR 4: the components of an assembly at any depth, each with its way down.
#[test]
fn assembly_rows_name_the_assemblies_a_component_is_in() {
    let part = |number: &str, of: &[(&str, f32)]| Part { number: number.into(), components: of.iter().map(|(n, q)| Component { number: n.to_string(), quantity: *q }).collect(), ..Default::default() };
    let mut prj = Project::default();
    // Deeper than the eight levels the expansion used to stop at.
    for i in 0..12 {
        prj.parts.push(part(&format!("T.L{i}"), &[(&format!("T.L{}", i + 1), 1.0)]));
    }
    prj.parts.push(part("T.A", &[("T.B", 2.0), ("T.C", 1.0)]));
    prj.parts.push(part("T.B", &[("T.C", 3.0)]));
    let rows = assembly_rows(&prj, "T.A", 2.0);
    let path = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(rows, vec![(path(&["T.A"]), "T.B".to_string(), 4.0), (path(&["T.A", "T.B"]), "T.C".to_string(), 12.0), (path(&["T.A"]), "T.C".to_string(), 2.0)]);
    assert_eq!(assembly_components(&prj, "T.A", 2.0), vec![("T.B".to_string(), 4.0), ("T.C".to_string(), 14.0)]);
    let deep = assembly_rows(&prj, "T.L0", 1.0);
    assert_eq!(deep.last().map(|r| (r.0.len(), r.1.as_str())), Some((12, "T.L12")));
}

#[test]
fn an_assembly_that_contains_itself_names_its_way_back() {
    let table: BTreeMap<&str, Vec<&str>> = BTreeMap::from([("T.A", vec!["T.X", "T.B"]), ("T.B", vec!["T.C"]), ("T.C", vec!["T.A"]), ("T.X", vec![]), ("T.D", vec!["T.B"])]);
    let components = |n: &str| table.get(n).map(|c| c.iter().map(|s| s.to_string()).collect()).unwrap_or_default();
    assert_eq!(assembly_cycle("T.A", &components), Some(vec!["T.A".to_string(), "T.B".into(), "T.C".into()]));
    // T.D leads into the cycle but is not part of it.
    assert_eq!(assembly_cycle("T.D", &components), None);
    assert_eq!(assembly_cycle("T.X", &components), None);
    assert_eq!(assembly_cycle("T.SELF", &|_: &str| vec!["T.SELF".to_string()]), Some(vec!["T.SELF".to_string()]));
}

/// Roadmap 2.22 PR 5: a variant brings its base into the project and is resolved by `find_part`.
#[test]
fn a_variant_brings_its_base_and_is_resolved_on_read() {
    let mut db = PartsDb::default();
    db.upsert(Part { number: "T.BASE".into(), manufacturer: "Maker".into(), width: 45.0, ..Default::default() });
    db.upsert(Part { number: "T.24V".into(), variant_of: "T.BASE".into(), voltage: "24 V".into(), ..Default::default() });
    let mut prj = Project::default();
    ensure_in_project(&mut prj, &db, "T.24V");
    let numbers: Vec<&str> = prj.parts.iter().map(|p| p.number.as_str()).collect();
    assert_eq!(numbers, ["T.24V", "T.BASE"]);
    assert_eq!(prj.parts[0].manufacturer, "", "the project keeps the variant as it is stored");
    let v = find_part(&prj, None, "T.24V").unwrap();
    assert_eq!((v.manufacturer.as_str(), v.width, v.voltage.as_str()), ("Maker", 45.0, "24 V"));
    assert_eq!(stored_part(&prj, None, "T.24V").unwrap().width, 0.0);
}

#[test]
fn a_variant_fills_its_functions_with_the_templates_of_its_base() {
    let mut db = PartsDb::default();
    db.upsert(Part { number: "T.K".into(), functions: vec![FunctionTemplate::new(FnKind::No, "13 14"), FunctionTemplate::new(FnKind::Nc, "21 22")], ..Default::default() });
    db.upsert(Part { number: "T.K.24V".into(), variant_of: "T.K".into(), voltage: "24 V".into(), ..Default::default() });
    let mut prj = Project::default();
    add_to_device(&mut prj, &db, "-K1", "T.K.24V", 1);
    assert!(prj.parts.iter().find(|p| p.number == "T.K.24V").unwrap().functions.is_empty(), "kept as it is stored");
    assert_eq!(available_functions(&prj, None, "-K1"), [FunctionTemplate::new(FnKind::No, "13 14"), FunctionTemplate::new(FnKind::Nc, "21 22")]);
    let no = SymbolInst { id: 7, sym: "no".into(), tag: "-K1".into(), ..Default::default() };
    prj.pages[0].symbols.push(no);
    let pairing = pair_templates(&prj, None, "-K1");
    assert_eq!(pairing.pairs.iter().map(|(f, t)| (f.id, t.pins.as_str())).collect::<Vec<_>>(), [(7, "13 14")]);
    assert_eq!(pairing.open, [FunctionTemplate::new(FnKind::Nc, "21 22")]);
}

#[test]
fn copying_a_variant_keeps_it_sparse_and_brings_its_bases() {
    let source = [
        Part { number: "T.A".into(), manufacturer: "Maker".into(), ..Default::default() },
        Part { number: "T.B".into(), variant_of: "T.A".into(), width: 45.0, ..Default::default() },
        Part { number: "T.C".into(), variant_of: "T.B".into(), voltage: "24 V".into(), ..Default::default() },
        Part { number: "T.X".into(), variant_of: "T.Y".into(), ..Default::default() },
        Part { number: "T.Y".into(), variant_of: "T.X".into(), ..Default::default() },
    ];
    let find = |n: &str| source.iter().find(|p| p.number == n).cloned();
    let mut prj = Project::default();
    copy_with_bases(&mut prj, "T.C", &find);
    assert_eq!(prj.parts, source[..3].iter().rev().cloned().collect::<Vec<_>>(), "each as it is stored");
    let c = find_part(&prj, None, "T.C").unwrap();
    assert_eq!((c.manufacturer.as_str(), c.width, c.voltage.as_str()), ("Maker", 45.0, "24 V"));
    // A part already there stays as it is; a missing base of it comes along.
    let mut prj = Project::default();
    prj.parts.push(Part { number: "T.B".into(), variant_of: "T.A".into(), width: 50.0, ..Default::default() });
    copy_with_bases(&mut prj, "T.B", &find);
    assert_eq!(prj.parts.iter().map(|p| (p.number.as_str(), p.width)).collect::<Vec<_>>(), [("T.B", 50.0), ("T.A", 0.0)]);
    // A cycle ends; an unknown part copies nothing.
    let mut prj = Project::default();
    copy_with_bases(&mut prj, "T.X", &find);
    assert_eq!(prj.parts.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["T.X", "T.Y"]);
    copy_with_bases(&mut prj, "T.NONE", &find);
    assert_eq!(prj.parts.len(), 2);
}

/// Roadmap 2.22 PR 5: a variant of an accessory that stores only what differs is an accessory: its
/// row accompanies the part it fits, and it is reported where it fits none.
#[test]
fn a_variant_of_an_accessory_is_an_accessory() {
    let mut db = PartsDb::default();
    db.upsert(Part { number: "T.K".into(), ..Default::default() });
    db.upsert(Part { number: "T.AUX".into(), accessory: true, fits: vec!["T.K".into()], ..Default::default() });
    db.upsert(Part { number: "T.AUX.24V".into(), variant_of: "T.AUX".into(), voltage: "24 V".into(), ..Default::default() });
    let mut prj = Project::default();
    select_part(&mut prj, &db, "-K1", "T.K", false).unwrap();
    assert_eq!(add_accessory(&mut prj, &db, "-K1", "T.AUX.24V", 1).unwrap(), "T.K");
    let rows = prj.devices["-K1"].parts.clone();
    assert_eq!(rows.iter().map(|r| (r.number.as_str(), r.role)).collect::<Vec<_>>(), [("T.K", PartRole::Main), ("T.AUX.24V", PartRole::Accessory)]);
    assert_eq!(rows[1].accessory_of, rows[0].id);
    assert!(loose_accessories(&prj).is_empty());
    prj.parts.push(Part { number: "T.X".into(), ..Default::default() });
    let row = |number: &str, id: u64, role: PartRole| PartRef { number: number.into(), count: 1, id, role, ..Default::default() };
    prj.devices.entry("-K2".into()).or_default().parts = vec![row("T.X", 900, PartRole::Main), row("T.AUX.24V", 901, PartRole::Accessory)];
    assert_eq!(loose_accessories(&prj), [("-K2".to_string(), "T.AUX.24V".to_string())]);
}

#[test]
fn the_base_of_a_used_variant_is_no_unused_part() {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "T.BASE".into(), ..Default::default() });
    prj.parts.push(Part { number: "T.VAR".into(), variant_of: "T.BASE".into(), ..Default::default() });
    prj.parts.push(Part { number: "T.LOOSE".into(), variant_of: "T.BASE".into(), ..Default::default() });
    prj.devices.entry("-K1".into()).or_default().parts.push(PartRef { number: "T.VAR".into(), count: 1, ..Default::default() });
    assert_eq!(unused(&prj), ["T.LOOSE"]);
    assert_eq!(purge_unused(&mut prj), 1);
    assert_eq!(find_part(&prj, None, "T.VAR").unwrap().variant_of, "T.BASE");
    assert!(prj.parts.iter().any(|p| p.number == "T.BASE"));
}

#[test]
fn the_reserve_of_all_devices_reads_the_pages_a_fixed_number_of_times() {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "T.K".into(), functions: vec![FunctionTemplate::new(FnKind::No, "13 14"), FunctionTemplate::new(FnKind::Nc, "21 22")], ..Default::default() });
    let walks = |prj: &Project| {
        let before = WALKS.with(|n| n.get());
        let all = all_reserve_functions(prj, None);
        let walks = WALKS.with(|n| n.get()) - before;
        let each: Vec<_> = prj.devices.keys().map(|tag| (tag.as_str(), reserve_functions(prj, None, tag))).collect();
        assert_eq!(all, each);
        walks
    };
    let add = |prj: &mut Project, i: u64| {
        let tag = format!("-K{i}");
        prj.devices.entry(tag.clone()).or_default().parts.push(PartRef { number: "T.K".into(), count: 1, ..Default::default() });
        prj.pages[0].symbols.push(SymbolInst { id: i, sym: "no".into(), tag, pos: crate::geom::p(i as f32, 0.0), ..Default::default() });
    };
    add(&mut prj, 1);
    let one = walks(&prj);
    assert_eq!(one, 1);
    for i in 2..12 {
        add(&mut prj, i);
    }
    assert_eq!(walks(&prj), one);
    assert_eq!(all_reserve_functions(&prj, None)[4].1, vec![FunctionTemplate::new(FnKind::Nc, "21 22")]);
}

/// A contact on pins of a plug (roadmap F08.15) is no main part: the housing chosen gets a row of its own.
#[test]
fn selecting_a_part_leaves_the_contacts_on_pins() {
    let db = PartsDb::default();
    let mut prj = Project::default();
    let pin = Part { number: "T.PIN".into(), functions: vec![FunctionTemplate::new(FnKind::PlugPin, "1")], ..Default::default() };
    prj.parts.extend([pin, Part { number: "T.HOUSING".into(), ..Default::default() }, Part { number: "T.LID".into(), ..Default::default() }]);
    let contact = PartRef { number: "T.PIN".into(), role: PartRole::Further, pins: vec!["1".into(), "2".into()], ..Default::default() };
    prj.devices.entry("-X10".into()).or_default().parts.push(contact);
    prj.settle_part_refs();
    let rows = |prj: &Project| prj.devices["-X10"].parts.iter().map(|r| (r.number.clone(), r.role, r.pins.len())).collect::<Vec<_>>();
    assert_eq!(main_part(&prj, None, "-X10"), None);
    assert!(available_functions(&prj, None, "-X10").is_empty(), "a contact brings no functions");
    select_part(&mut prj, &db, "-X10", "T.HOUSING", true).unwrap();
    let contact = ("T.PIN".to_string(), PartRole::Further, 2);
    assert_eq!(rows(&prj), [("T.HOUSING".to_string(), PartRole::Main, 0), contact.clone()]);
    assert_eq!(main_part(&prj, None, "-X10"), Some("T.HOUSING"));
    // The part of the contacts as the main part takes no contact away, and a further part comes before them.
    select_part(&mut prj, &db, "-X10", "T.PIN", true).unwrap();
    add_to_device(&mut prj, &db, "-X10", "T.LID", 1);
    assert_eq!(rows(&prj), [("T.PIN".to_string(), PartRole::Main, 0), ("T.LID".to_string(), PartRole::Further, 0), contact]);
}

/// Roadmap 4.4: the variants chosen by rule and their base come together, so that the rules can be followed later.
#[test]
fn the_variants_chosen_by_rule_come_with_their_base_and_stay() {
    let variant = |n: &str, rule: &str| Part { number: n.into(), variant_of: "T.K".into(), variant: n.into(), variant_rule: rule.into(), ..Default::default() };
    let mut db = PartsDb::default();
    for p in [Part { number: "T.K".into(), ..Default::default() }, variant("T.K-A", "true"), variant("T.K-B", "false"), variant("T.K-H", "")] {
        db.upsert(p);
    }
    for start in ["T.K", "T.K-B"] {
        let mut prj = Project::default();
        add_to_device(&mut prj, &db, "-K1", start, 1);
        let mut numbers: Vec<&str> = prj.parts.iter().map(|p| p.number.as_str()).collect();
        numbers.sort();
        assert_eq!(numbers, ["T.K", "T.K-A", "T.K-B"], "{start}");
        assert!(unused(&prj).is_empty(), "{start}");
        let done = crate::variant_rules::select_variants(&mut prj, &PartsDb::default(), &["-K1".to_string()], false);
        assert_eq!((done.changed.len(), done.problems.len(), prj.devices["-K1"].parts[0].number.as_str()), (1, 0, "T.K-A"));
    }
    // A base that is known nowhere is named, the variant stays.
    let mut prj = Project::default();
    prj.parts.push(variant("T.K-B", "false"));
    add_to_device(&mut prj, &PartsDb::default(), "-K1", "T.K-B", 1);
    let done = crate::variant_rules::select_variants(&mut prj, &PartsDb::default(), &["-K1".to_string()], false);
    assert!(done.changed.is_empty() && done.problems.len() == 1 && done.problems[0].contains("T.K"), "{done:?}");
}

/// Roadmap 4.4: a price given to a variant that stores only what differs keeps its currency.
#[test]
fn a_price_of_a_sparse_variant_keeps_its_currency() {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "T.K".into(), description: "Contactor".into(), price: 9.0, currency: "USD".into(), ..Default::default() });
    prj.parts.push(Part { number: "T.K-A".into(), variant_of: "T.K".into(), ..Default::default() });
    part_to_edit(&mut prj, "T.K-A").unwrap().set_price_in("EUR", 5.0);
    let part = find_part(&prj, None, "T.K-A").unwrap();
    assert_eq!((part.price_in("EUR").map(|p| p.price), part.price_in("USD").map(|p| p.price)), (Some(5.0), Some(9.0)));
}

/// Roadmap 4.4: the properties of a device and its parts have the chosen currency; without a price of every part
/// in it there is no total.
#[test]
fn the_price_properties_are_in_the_chosen_currency_or_empty() {
    use crate::properties::{get, Object};
    let mut prj = Project::default();
    for (number, price) in [("A", 5.0), ("B", 7.0)] {
        prj.parts.push(Part { number: number.into(), price, ..Default::default() });
        add_to_device(&mut prj, &PartsDb::default(), "-K1", number, 2);
    }
    prj.parts[0].prices.insert("CHF".into(), ListPrice { price: 60.0, price_unit: 10 });
    let device = Object::Device("-K1".into());
    let part = |prj: &Project, n: &str, key: &str| get(prj, &Object::Part(n.into()), key);
    assert_eq!(get(&prj, &device, "device.price"), "24");
    prj.info.properties.insert(crate::settings::PART_CURRENCY.into(), "CHF".into());
    assert_eq!((part(&prj, "A", "part.price").as_str(), part(&prj, "A", "part.price_unit").as_str(), part(&prj, "B", "part.price").as_str()), ("60", "10", ""));
    assert_eq!(get(&prj, &device, "device.price"), "", "B has no price in it");
    prj.parts[1].prices.insert("CHF".into(), ListPrice { price: 1.0, price_unit: 1 });
    assert_eq!(get(&prj, &device, "device.price"), "14");
}

/// A file may hold any count: the list of a device ends, and adding to the count does not overflow (#2794).
#[test]
fn an_absurd_count_of_a_file_lists_functions_up_to_a_limit() {
    let mut db = PartsDb::default();
    db.upsert(Part { number: "T.K".into(), functions: vec![FunctionTemplate::new(FnKind::No, "13 14")], ..Default::default() });
    db.upsert(Part { number: "T.BARE".into(), ..Default::default() });
    let mut prj = Project::default();
    add_to_device(&mut prj, &db, "-K1", "T.BARE", u32::MAX);
    add_to_device(&mut prj, &db, "-K1", "T.K", u32::MAX);
    add_to_device(&mut prj, &db, "-K1", "T.K", 1);
    assert_eq!(prj.devices["-K1"].parts[1].count, u32::MAX);
    assert_eq!(available_functions(&prj, None, "-K1").len(), MAX_FUNCTIONS);
}

/// #2790: brackets, plates and jumpers have no function templates, as many imported terminals.
#[test]
fn a_part_without_templates_is_a_terminal_unless_its_group_or_a_terminal_says_otherwise() {
    let mut prj = Project::default();
    prj.parts.push(Part { number: "T.TB".into(), functions: vec![FunctionTemplate::new(FnKind::Terminal, "")], tech_data: "End plate: T.PLATE\nJumper: T.J2, T.J3".into(), ..Default::default() });
    let plain = |number: &str, group: &str, subgroup: &str| Part { number: number.into(), group: group.into(), subgroup: subgroup.into(), ..Default::default() };
    for (group, subgroup) in [("", ""), ("Terminals", ""), ("Terminals", "Terminal"), ("Terminals", "PE terminal"), ("General", "General"), ("Klemmen", "Reihenklemme")] {
        assert_eq!(refuse_no_terminal(&prj, &plain("T.X", group, subgroup)), Ok(()), "{group} / {subgroup}");
    }
    for (group, subgroup) in [("Terminals", "End bracket"), ("Terminals", "End clamp"), ("", "end bracket"), ("Terminals", "Accessories"), ("Terminals", "Jumper"), ("Terminals", "Cross-connector"), ("Terminals", "Partition"), ("Motors", "")] {
        assert!(refuse_no_terminal(&prj, &plain("T.X", group, subgroup)).unwrap_err().contains("T.X"), "{group} / {subgroup}");
    }
    for number in ["T.PLATE", "T.J2", "T.J3"] {
        assert!(refuse_no_terminal(&prj, &plain(number, "", "")).is_err(), "{number}");
    }
}

/// #2790: the position of the part among those of the device sets the same as `set_terminal_part`.
#[test]
fn a_terminal_does_not_select_an_end_bracket_by_its_position() {
    use crate::properties::{get, set, Object};
    let mut prj = Project::default();
    for number in ["GEN.TB-2.5", "GEN.EB-35", "GEN.TB-35"] {
        add_to_device(&mut prj, &PartsDb::default(), "-X1", number, 1);
    }
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: "term".into(), tag: "-X1".into(), label: "1".into(), ..Default::default() });
    let terminal = Object::Function(7);
    assert!(set(&mut prj, &terminal, "function.part_index", "2").unwrap_err().contains("GEN.EB-35"));
    assert_eq!(get(&prj, &terminal, "function.part_number"), "GEN.TB-2.5");
    set(&mut prj, &terminal, "function.part_index", "3").unwrap();
    assert_eq!(get(&prj, &terminal, "function.part_number"), "GEN.TB-35");
}

#[test]
fn the_comparison_with_a_database_names_changed_missing_and_own_parts() {
    let part = |number: &str, description: &str, current: &str| Part { number: number.into(), description: description.into(), current: current.into(), ..Default::default() };
    let mut prj = Project { parts: vec![part("A.1", "Mine", "10 A"), part("OWN.1", "", "")], ..Default::default() };
    prj.devices.insert("-K1".into(), crate::model::DeviceData { parts: vec![PartRef { number: "B.1".into(), count: 1, ..Default::default() }], ..Default::default() });
    let db = PartsDb::new(vec![part("A.1", "Theirs", "12 A"), part("B.1", "New", ""), part("C.1", "", "")]);
    let found = compare_with_db(&prj, &db);
    assert_eq!(found.changes.iter().map(|c| (c.number.as_str(), c.fields.len(), c.missing)).collect::<Vec<_>>(), [("A.1", 2, false), ("B.1", 0, true)]);
    assert_eq!(found.only_in_project, ["OWN.1"]);
    assert_eq!(sync_with_db(&mut prj, &db, |_, field| field != "description"), ["A.1", "B.1"]);
    let a = prj.parts.iter().find(|p| p.number == "A.1").unwrap();
    assert_eq!((a.description.as_str(), a.current.as_str()), ("Mine", "12 A"));
    assert!(prj.parts.iter().any(|p| p.number == "B.1"));
    assert_eq!(compare_with_db(&prj, &db).changes.len(), 1, "the description still differs");
}
