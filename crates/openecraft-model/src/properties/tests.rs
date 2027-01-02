use super::*;
use crate::model::{DeviceData, Page, PageKind, PartRef};

/// Two pages with the functions of -K1 and -K2, -K1 with a part of the project.
fn project() -> Project {
    let mut prj = Project { pages: vec![Page::new(1, "1", "", PageKind::Schematic), Page::new(2, "2", "", PageKind::Schematic)].into(), ..Project::default() };
    for (page, id, tag) in [(0, 10, "-K1"), (1, 11, "-K1"), (1, 12, "-K2")] {
        prj.pages[page].symbols.push(SymbolInst { id, sym: "coil".into(), tag: tag.into(), function_text: format!("Text {id}"), ..Default::default() });
    }
    prj.parts.push(Part { number: "P1".into(), type_number: "T1".into(), ..Default::default() });
    prj.devices.insert("-K1".into(), DeviceData { parts: vec![PartRef { number: "P1".into(), count: 1, ..Default::default() }], ..Default::default() });
    prj
}

/// Every built-in property of the devices of `prj` and whether they exist, with the reads that
/// went through all symbols.
fn read_all(prj: &Project) -> (Vec<String>, usize) {
    let before = WALKS.with(|n| n.get());
    let keys: Vec<&PropDef> = builtin().iter().filter(|d| crate::schema::applies(d, ObjectClass::Device)).collect();
    let mut values = Vec::new();
    for tag in ["-K1", "-K2", "-K9"] {
        let device = Object::Device(tag.into());
        values.push(device.exists(prj).to_string());
        values.extend(keys.iter().map(|d| get(prj, &device, &d.key)));
        values.push(crate::structure::type_designation(prj, tag).unwrap_or_default());
    }
    (values, WALKS.with(|n| n.get()) - before)
}

#[test]
fn no_property_of_a_device_walks_the_project_while_its_symbols_are_kept() {
    let prj = project();
    let (plain, walks) = read_all(&prj);
    assert!(walks > 0, "without them a read goes through the pages");
    let kept = keep_device_symbols(&prj);
    let again = keep_device_symbols(&prj);
    assert_eq!(read_all(&prj), (plain.clone(), 0));
    drop(again);
    assert_eq!(read_all(&prj), (plain.clone(), 0), "kept by the outer one still");
    drop(kept);
    assert!(read_all(&prj).1 > 0);
    assert!(plain.contains(&"%T1".to_string()));
}

#[test]
fn the_functions_of_a_device_are_found_on_its_pages_while_its_symbols_are_kept() {
    let mut prj = project();
    prj.parts[0].functions = vec![crate::parts::FunctionTemplate::new(crate::parts::FnKind::Coil, "A1 A2"), crate::parts::FunctionTemplate::new(crate::parts::FnKind::No, "13 14")];
    let read = || {
        let before = WALKS.with(|n| n.get());
        let read: Vec<_> = ["-K1", "-K2", "-K9"].iter().map(|tag| (crate::parts::placed_functions(&prj, tag), crate::parts::pair_templates(&prj, None, tag))).collect();
        (read, WALKS.with(|n| n.get()) - before)
    };
    let (plain, walks) = read();
    assert!(walks > 0 && plain[0].0.len() == 2 && !plain[0].1.open.is_empty());
    let _kept = keep_device_symbols(&prj);
    assert_eq!(read(), (plain, 0));
}

#[test]
fn no_channel_of_a_plc_card_walks_the_project_while_its_symbols_are_kept() {
    use crate::model::plc_hw::{bindings, ChannelBinding};
    let mut prj = project();
    let channel = |i: u16| crate::symbols::PlcChannelDef { key: format!("ch{i}"), index: i + 4, input: Some(true), ..Default::default() };
    prj.symbols.push(crate::symlib::UserSymbol { key: "user:card".into(), func: Func::Plc, plc_channels: vec![channel(0), channel(1)], ..Default::default() });
    // Channel 1 is shown on both pages, linked; the second representation holds the address.
    for (page, id) in [(0, 20), (1, 21)] {
        let mut s = SymbolInst { id, sym: "user:card".into(), tag: "-A1".into(), ..Default::default() };
        s.plc_bindings.insert(1, ChannelBinding { group: "a".into(), primary: page == 1, ..Default::default() });
        prj.pages[page].symbols.push(s);
    }
    bindings::set_value(&mut prj.pages[1].symbols[2], "address", 1, "I0.5");
    let read = || {
        let before = WALKS.with(|n| n.get());
        let values: Vec<_> = [20, 21].into_iter().flat_map(|id| [0, 1].map(|i| (bindings::index(&prj, id, i), bindings::value(&prj, id, i, "address"), bindings::references(&prj, id, 1)))).collect();
        (values, WALKS.with(|n| n.get()) - before)
    };
    let (plain, walks) = read();
    assert!(walks > 0, "without them a read goes through the pages");
    assert_eq!(plain[1], (Some(5), Some("I0.5".into()), vec![(1, 2, 1), (0, 1, 1)]));
    let _kept = keep_device_symbols(&prj);
    assert_eq!(read(), (plain, 0));
}

#[test]
fn shared_properties_are_those_of_every_object_with_the_value_all_have() {
    let mut prj = Project::default();
    prj.pages[0].symbols = vec![
        SymbolInst { id: 1, sym: "coil".into(), tag: "-K1".into(), ..Default::default() },
        SymbolInst { id: 2, sym: "term".into(), tag: "-X1".into(), label: "1".into(), ..Default::default() },
    ];
    let def = |key: &str, class| PropDef { key: key.into(), name: key.into(), class, ..Default::default() };
    define(&mut prj, def("user.bay", ObjectClass::Function)).unwrap();
    define(&mut prj, def("user.clamp", ObjectClass::Terminal)).unwrap();
    define(&mut prj, PropDef { default: "Hall".into(), ..def("user.place", ObjectClass::Function) }).unwrap();
    let objects = [Object::Function(1), Object::Function(2)];
    let row = |prj: &Project, key: &str| shared(prj, &objects).into_iter().find(|s| s.key == key).map(|s| (s.own, s.any, s.shown));
    let text = |t: &str| Some(t.to_string());
    assert_eq!(row(&prj, "user.bay"), Some((text(""), false, text(""))), "none has one yet");
    assert_eq!(row(&prj, "user.clamp"), None, "only terminals have it");
    assert_eq!(row(&prj, "user.place"), Some((text(""), false, text("Hall"))), "the default is no value of their own");
    set(&mut prj, &objects[0], "user.bay", "B1").unwrap();
    assert_eq!(row(&prj, "user.bay"), Some((None, true, None)), "it differs");
    set(&mut prj, &objects[1], "user.bay", "B1").unwrap();
    assert_eq!(row(&prj, "user.bay"), Some((text("B1"), true, text("B1"))));
    // A value of its own that is the inherited one of the other: the same is shown, but not the same is stored.
    set(&mut prj, &objects[0], "user.place", "Hall").unwrap();
    assert_eq!(row(&prj, "user.place"), Some((None, true, text("Hall"))));
    assert!(shared(&prj, &[]).is_empty());
}

#[test]
fn what_names_one_object_is_not_shared() {
    for key in NAMING {
        assert!(builtin().iter().any(|d| d.key == key), "{key}");
    }
    let mut prj = Project::default();
    prj.pages[0].symbols = [(1, "I0.0"), (2, "I0.1")].map(|(id, label)| SymbolInst { id, sym: "plc_in".into(), tag: "-A1".into(), label: label.into(), ..Default::default() }).to_vec();
    let keys: Vec<String> = shared(&prj, &[Object::Function(1), Object::Function(2)]).into_iter().map(|s| s.def.key.clone()).collect();
    assert!(keys.iter().any(|k| k == "function.function_text") && keys.iter().any(|k| k == "plc.data_type"), "{keys:?}");
    assert!(NAMING.iter().all(|n| !keys.iter().any(|k| k == n)), "{keys:?}");
}

#[test]
fn a_device_without_a_symbol_has_the_definition_of_its_part() {
    let mut prj = project();
    prj.parts.push(Part { number: "VFD".into(), group: "Drives".into(), subgroup: "Frequency converter".into(), ..Default::default() });
    let part = |number: &str| PartRef { number: number.into(), count: 1, ..Default::default() };
    prj.devices.insert("-T1".into(), DeviceData { parts: vec![part("VFD")], ..Default::default() });
    prj.devices.get_mut("-K1").unwrap().parts = vec![part("VFD")];
    let of = |tag: &str| function_def(&prj, &Object::Device(tag.into())).map(|d| d.key.as_str());
    // The symbol of a device goes before its part.
    assert_eq!((of("-T1"), of("-K1"), of("-K9")), (Some("fn.vfd"), Some("fn.coil"), None));
    // So does a function of it that is on no page.
    let mut coil = prj.pages.iter().flat_map(|pg| &pg.symbols).find(|s| functions::of_symbol(&prj, s).is_some_and(|d| d.key == "fn.coil")).unwrap().clone();
    coil.tag = "-T1".into();
    prj.keep_unplaced(coil, 0);
    assert_eq!(function_def(&prj, &Object::Device("-T1".into())).map(|d| d.key.as_str()), Some("fn.coil"));
}
