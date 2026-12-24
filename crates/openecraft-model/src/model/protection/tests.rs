use super::*;
use crate::model::{Page, SymbolInst};

#[test]
fn protections_are_written_only_when_there_are_some_and_read_back() {
    let none = Protections::default();
    assert_eq!(serde_json::to_string(&none).unwrap(), "{}");
    let mut p = Protections::default();
    p.objects.insert(7, Source::Manual);
    p.devices.insert(9, Source::Automatic);
    let text = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<Protections>(&text).unwrap(), p);
    // A source of a newer version is kept as protected.
    let newer: Protections = serde_json::from_str(r#"{"objects":{"3":"by_rule"}}"#).unwrap();
    assert_eq!(newer.objects.get(&3), Some(&Source::Unknown));
}

#[test]
fn a_protected_function_may_not_change_and_the_protections_only_by_their_command() {
    let before = Project {
        pages: vec![Page { id: 1, name: "1".into(), symbols: vec![SymbolInst { id: 5, ..Default::default() }], ..Default::default() }].into(),
        protection: Protections { objects: [(5, Source::Manual)].into(), ..Default::default() },
        ..Default::default()
    };
    let mut moved = before.clone();
    moved.pages[0].symbols[0].pos.x += 10.0;
    assert!(refused(&before, &moved, "move_items").is_some());
    let mut other = before.clone();
    other.pages[0].name = "2".into();
    assert!(refused(&before, &other, "set_page").is_none());
    let mut lifted = before.clone();
    lifted.protection.objects.clear();
    assert!(refused(&before, &lifted, "compress_project").is_some());
    assert!(refused(&before, &lifted, SET_PROTECTION).is_none());
}

#[test]
fn a_function_of_a_protected_device_may_not_change_its_device() {
    let mut before = Project { pages: vec![Page { id: 1, name: "1".into(), symbols: vec![SymbolInst { id: 5, ..Default::default() }], ..Default::default() }].into(), ..Default::default() };
    before.names.insert("-K1".into(), 40);
    before.names.insert("-K2".into(), 41);
    before.pages[0].symbols[0].device = crate::model::device_ref::DeviceRef(40);
    before.protection.devices.insert(40, Source::Manual);
    let mut retagged = before.clone();
    retagged.pages[0].symbols[0].device = crate::model::device_ref::DeviceRef(41);
    assert!(refused(&before, &retagged, "update_symbol").unwrap().contains("-K1"));
    let mut deleted = before.clone();
    deleted.pages[0].symbols.clear();
    assert!(refused(&before, &deleted, "delete_items").is_some());
}

#[test]
fn a_refusal_names_the_page_or_the_function_in_one_sentence() {
    let mut before = Project { pages: vec![Page { id: 1, name: "1".into(), symbols: vec![SymbolInst { id: 5, ..Default::default() }], ..Default::default() }].into(), ..Default::default() };
    before.names.insert("-K1".into(), 40);
    before.pages[0].symbols[0].device = crate::model::device_ref::DeviceRef(40);
    before.protection.objects.insert(1, Source::Manual);
    let mut renamed = before.clone();
    renamed.pages[0].name = "2".into();
    let page = refused(&before, &renamed, "set_page").unwrap();
    assert!(page.contains("Page 1 is protected"), "{page}");
    before.protection.objects = [(5, Source::Manual)].into();
    let mut moved = before.clone();
    moved.pages[0].symbols[0].pos.x += 10.0;
    let function = refused(&before, &moved, "move_items").unwrap();
    assert!(function.contains("A function of -K1 is protected"), "{function}");
}
