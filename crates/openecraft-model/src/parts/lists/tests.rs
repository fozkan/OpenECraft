use super::*;

fn acc(number: &str) -> Part {
    Part { number: number.into(), accessory: true, ..Default::default() }
}

fn component(number: &str, quantity: f32) -> Component {
    Component { number: number.into(), quantity }
}

/// Two main parts that require the same list, which holds two of `A`.
fn project(complete: bool) -> (Project, String) {
    let mut prj = Project::default();
    prj.parts.extend([Part { number: "M1".into(), ..Default::default() }, Part { number: "M2".into(), ..Default::default() }, acc("A"), acc("B"), acc("C")]);
    let edit = ListEdit { name: Some("Contacts".into()), parts: Some(vec![component("A", 2.0)]), complete: Some(complete) };
    let key = set_accessory_list(&mut prj, &PartsDb::default(), None, edit).unwrap();
    for main in ["M1", "M2"] {
        set_part_accessory(&mut prj, &PartsDb::default(), main, &key, Some(true)).unwrap();
    }
    (prj, key)
}

fn rows(prj: &Project, tag: &str) -> Vec<(String, u32)> {
    prj.devices[tag].parts.iter().map(|r| (r.number.clone(), r.count)).collect()
}

fn row(number: &str, count: u32) -> (String, u32) {
    (number.into(), count)
}

#[test]
fn a_list_two_parts_share_is_edited_once() {
    let (mut prj, key) = project(true);
    let db = PartsDb::default();
    assign_part(&mut prj, &db, "-K1", "M1", 1).unwrap();
    assert_eq!(rows(&prj, "-K1"), [row("M1", 1), row("A", 2)]);
    set_accessory_list(&mut prj, &db, Some(&key), ListEdit { parts: Some(vec![component("A", 2.0), component("B", 1.0)]), ..Default::default() }).unwrap();
    for (tag, main) in [("-K2", "M1"), ("-K3", "M2")] {
        assign_part(&mut prj, &db, tag, main, 1).unwrap();
        assert_eq!(rows(&prj, tag), [row(main, 1), row("A", 2), row("B", 1)]);
        assert_eq!(prj.devices[tag].parts[2].accessory_of, prj.devices[tag].parts[0].id);
        assert!(missing_required_accessories(&prj, None, tag).is_empty());
    }
    // The device there before gets nothing by itself; what it lacks is known.
    assert_eq!(rows(&prj, "-K1").len(), 2);
    assert_eq!(missing_required_accessories(&prj, None, "-K1")[0].number, "B");
}

/// A contact on three pins of a plug is there three times (roadmap F08.15), and so is what it requires.
#[test]
fn a_contact_lacks_its_accessories_once_for_each_pin() {
    let (mut prj, _) = project(true);
    let contact = PartRef { number: "M1".into(), role: PartRole::Further, pins: vec!["1".into(), "2".into(), "3".into()], ..Default::default() };
    prj.devices.entry("-X10".into()).or_default().parts.push(contact);
    prj.settle_part_refs();
    let missing = missing_required_accessories(&prj, None, "-X10");
    assert_eq!(missing.iter().map(|m| (m.number.as_str(), m.count)).collect::<Vec<_>>(), [("A", 6)]);
}

#[test]
fn of_a_required_list_to_choose_from_one_accessory_is_enough() {
    let (mut prj, key) = project(false);
    let db = PartsDb::default();
    set_accessory_list(&mut prj, &db, Some(&key), ListEdit { parts: Some(vec![component("A", 1.0), component("B", 1.0)]), ..Default::default() }).unwrap();
    assign_part(&mut prj, &db, "-K1", "M1", 1).unwrap();
    assert_eq!(rows(&prj, "-K1"), [row("M1", 1)], "none is chosen for the user");
    let missing = missing_required_accessories(&prj, None, "-K1");
    assert_eq!(missing.iter().map(|m| (m.number.as_str(), m.choose)).collect::<Vec<_>>(), [(key.as_str(), true)]);
    let offered: Vec<String> = accessory_choices(&prj, None, "-K1").into_iter().map(|(p, _)| p.number).collect();
    assert_eq!(offered, [key.as_str(), "A", "B"]);
    super::super::add_accessory(&mut prj, &db, "-K1", "B", 1).unwrap();
    assert!(missing_required_accessories(&prj, None, "-K1").is_empty());
    // The whole list adds what is not there yet.
    super::super::add_accessory(&mut prj, &db, "-K1", &key, 1).unwrap();
    assert_eq!(rows(&prj, "-K1"), [row("M1", 1), row("B", 1), row("A", 1)]);
    assert!(accessory_choices(&prj, None, "-K1").is_empty());
}

#[test]
fn a_part_of_the_database_brings_its_lists_with_their_accessories() {
    let (prj, key) = project(true);
    let mut db = PartsDb::default();
    prj.parts.iter().for_each(|p| db.upsert(p.clone()));
    let mut new = Project::default();
    assign_part(&mut new, &db, "-K1", "M1", 1).unwrap();
    assert_eq!(rows(&new, "-K1"), [row("M1", 1), row("A", 2)]);
    assert!(new.parts.iter().any(|p| p.number == key && p.is_accessory_list()));
    // A second unit of the part adds no further accessories.
    assign_part(&mut new, &db, "-K1", "M1", 1).unwrap();
    assert_eq!(rows(&new, "-K1").len(), 2);
    // Nor does it bring back one that was taken off.
    new.devices.get_mut("-K1").unwrap().parts.pop();
    assign_part(&mut new, &db, "-K1", "M1", 1).unwrap();
    assert_eq!(rows(&new, "-K1"), [row("M1", 3)]);
    crate::settings::set(&mut new, crate::settings::SKIP_REQUIRED_ACCESSORIES, "true").unwrap();
    assign_part(&mut new, &db, "-K2", "M1", 1).unwrap();
    assert_eq!(rows(&new, "-K2"), [row("M1", 1)]);
}

#[test]
fn what_no_list_or_accessory_can_hold_is_refused() {
    let (mut prj, key) = project(true);
    let db = PartsDb::default();
    let before = prj.clone();
    let named = |name: &str, parts: &[&str]| ListEdit { name: Some(name.into()), parts: Some(parts.iter().map(|n| component(n, 1.0)).collect()), complete: None };
    assert!(set_accessory_list(&mut prj, &db, None, named(" contacts", &[])).is_err(), "the name is taken");
    assert!(set_accessory_list(&mut prj, &db, None, named("", &[])).is_err());
    assert!(set_accessory_list(&mut prj, &db, None, named("Other", &["M1"])).is_err(), "no accessory");
    assert!(set_accessory_list(&mut prj, &db, None, named("Other", &["NONE"])).is_err());
    assert!(set_accessory_list(&mut prj, &db, Some("M1"), named("Other", &[])).is_err());
    assert!(set_part_accessory(&mut prj, &db, "A", "B", None).is_err(), "an accessory holds none");
    assert!(set_part_accessory(&mut prj, &db, &key, "B", None).is_err());
    assert!(assign_part(&mut prj, &db, "-K1", &key, 1).is_err(), "a list is no part of a device");
    assert!(remove_part_accessory(&mut prj, "M1", "B").is_err());
    assert_eq!(prj, before);
    remove_part_accessory(&mut prj, "M1", &key).unwrap();
    assert!(prj.parts[0].accessories.is_empty() && prj.parts[0].required_accessories.is_empty());
}

#[test]
fn the_required_accessories_come_for_every_unit_of_the_part() {
    let (mut prj, _) = project(true);
    set_part_accessory(&mut prj, &PartsDb::default(), "M1", "C", Some(true)).unwrap();
    assign_part(&mut prj, &PartsDb::default(), "-K1", "M1", 3).unwrap();
    assert_eq!(rows(&prj, "-K1"), [row("M1", 3), row("A", 6), row("C", 3)]);
}

#[test]
fn what_a_part_needs_and_no_parts_list_has_is_named() {
    let (mut prj, _) = project(true);
    let db = PartsDb::default();
    assert!(unknown_accessories(&prj, &db, "M1").is_empty());
    let main = &mut prj.parts[0];
    main.accessories.extend(["T.OPTIONAL".to_string(), "LIST.GONE".into()]);
    main.required_accessories.push("T.GONE".into());
    prj.parts.retain(|p| p.number != "A");
    assert_eq!(unknown_accessories(&prj, &db, "M1"), ["A", "LIST.GONE", "T.GONE"]);
    assert_eq!(unknown_accessories(&prj, &db, "M2"), ["A"], "the accessory in the list");
}

#[test]
fn a_list_is_shown_by_its_name_among_the_accessories_of_a_part() {
    let (mut prj, _) = project(true);
    set_part_accessory(&mut prj, &PartsDb::default(), "M1", "C", None).unwrap();
    let shown = crate::properties::part_value(&prj, &crate::properties::Object::Part("M1".into()), "part.accessories");
    assert_eq!(shown, "Contacts, C");
}

#[test]
fn a_list_is_no_part_to_select_or_to_put_in_place_of_another() {
    let (mut prj, key) = project(true);
    let db = PartsDb::default();
    assign_part(&mut prj, &db, "-K1", "M1", 1).unwrap();
    let before = prj.clone();
    assert!(super::super::select_part(&mut prj, &db, "-K1", &key, true).is_err());
    assert!(super::super::replace_part(&mut prj, &db, "-K1", "M1", &key, true).is_err());
    let row = prj.devices["-K1"].parts[0].id;
    assert!(super::super::replace_row(&mut prj, &db, "-K1", row, &key, true).is_err());
    assert_eq!(prj, before);
}

#[test]
fn an_accessory_of_a_list_goes_to_the_part_that_refers_to_the_list() {
    let (mut prj, _) = project(false);
    let db = PartsDb::default();
    prj.parts.push(Part { number: "M0".into(), ..Default::default() });
    assign_part(&mut prj, &db, "-K1", "M0", 1).unwrap();
    assign_part(&mut prj, &db, "-K1", "M1", 1).unwrap();
    assert_eq!(super::super::add_accessory(&mut prj, &db, "-K1", "A", 1).unwrap(), "M1");
    let parts = &prj.devices["-K1"].parts;
    assert_eq!(parts[2].accessory_of, parts[1].id);
}

#[test]
fn an_update_from_the_database_brings_a_list_the_part_got_later() {
    let (prj, key) = project(true);
    let mut db = PartsDb::default();
    prj.parts.iter().for_each(|p| db.upsert(p.clone()));
    let mut old = Project::default();
    old.parts.push(Part { number: "M1".into(), ..Default::default() });
    assign_part(&mut old, &PartsDb::default(), "-K1", "M1", 1).unwrap();
    super::super::sync_with_db(&mut old, &db, |_, _| true);
    assert!([key.as_str(), "A"].iter().all(|n| old.parts.iter().any(|p| p.number == *n)));
    assert_eq!(rows(&old, "-K1"), [row("M1", 1)], "the device gains no part");
}

/// A card linked when a project is opened stays without its accessories; one placed now brings them.
#[test]
fn a_card_linked_on_opening_brings_no_accessories() {
    use crate::model::SymbolInst;
    use crate::symbols::{Func, PlcChannel};
    use crate::symlib::UserSymbol;
    let (mut prj, _) = project(true);
    let key = "user:ema:test:0".to_string();
    prj.parts[0].eplan_variants.push(serde_json::json!({ "symbol": { "key": key } }).into());
    let channel = PlcChannel { family: "test".into(), input: true, index: 0, designation: "U1".into(), address: String::new(), function_text: String::new(), analog: None, digital_terminal: None };
    prj.symbols.push(UserSymbol { key: key.clone(), func: Func::Plc, plc_channel: Some(channel), ..Default::default() });
    let mut page = crate::model::Page::default();
    page.symbols.push(SymbolInst { id: 900, sym: key, tag: "-A3".into(), ..Default::default() });
    prj.pages.push(page);
    let mut placed = prj.clone();
    super::super::link_unassigned_plc_parts(&mut prj, &PartsDb::default(), None);
    assert_eq!(rows(&prj, "-A3"), [row("M1", 1)]);
    super::super::link_unassigned_plc_parts(&mut placed, &PartsDb::default(), Some("-A3"));
    assert_eq!(rows(&placed, "-A3"), [row("M1", 1), row("A", 2)]);
}
