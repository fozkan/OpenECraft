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
