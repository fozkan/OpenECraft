use super::*;
use crate::geom::p;
use crate::index::Index;
use crate::macros::MacroExt;
use crate::ops::{self, PlaceCtx};
use crate::parts::{FunctionTemplate, Part};
use std::collections::BTreeSet;

/// Places a pin as the editor does: with the tag given and the designation it gets.
fn place(prj: &mut Project, key: &str, x: f32, tag: &str) -> u64 {
    let def = prj.symbol(key).unwrap();
    let ctx = PlaceCtx { last_plug: Some(tag.into()), tag_given: true, ..Default::default() };
    let s = ops::new_symbol(prj, 0, &ctx, &def, p(x, 100.0), 0, false);
    let id = s.id;
    assert_eq!(s.tag, tag);
    prj.pages[0].symbols.push(s);
    prj.sync_device_ids();
    id
}

fn label(prj: &Project, id: u64) -> &str {
    &prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.id == id).unwrap().label
}

/// A housing with pins of the designations `pins`, of the side `gender`.
fn housing(number: &str, pins: &[&str], gender: &str) -> Part {
    Part { number: number.into(), functions: pins.iter().map(|l| FunctionTemplate::new(FnKind::PlugPin, l)).collect(), tech_data: format!("Gender: {gender}"), ..Default::default() }
}

fn db() -> PartsDb {
    PartsDb::new(vec![Part { number: "T.PIN".into(), ..Default::default() }, Part { number: "T.PE".into(), ..Default::default() }])
}

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

/// `-X10`, a female housing with the pins 1 to 3, contacts on 1, 2 and PE: nothing is placed.
fn defined_plug() -> Project {
    let mut prj = Project::default();
    prj.parts.push(housing("T.HOUSING", &["1", "2", "", "PE"], "female"));
    define(&mut prj, "-X10", Definition { kind: Some(PlugKind::Coupling), text: Some("Sensor".into()), ..Default::default() }).unwrap();
    parts::add_to_device(&mut prj, &db(), "-X10", "T.HOUSING", 1);
    assert_eq!(add_part_pins(&mut prj, "-X10"), Ok(4));
    set_contacts(&mut prj, &db(), "-X10", &names(&["1", "2"]), &names(&["T.PIN"]), None).unwrap();
    set_contacts(&mut prj, &db(), "-X10", &names(&["PE"]), &names(&["T.PE"]), None).unwrap();
    prj
}

fn bill(prj: &Project) -> Vec<(String, String, f32)> {
    crate::bill::bill_of_parts(prj, &Index::build(prj), crate::bill::Scope::Project).into_iter().map(|r| (r.tag, r.part, r.quantity)).collect()
}

fn row(part: &str, n: f32) -> (String, String, f32) {
    ("-X10".into(), part.into(), n)
}

fn row_labels(prj: &Project, plug: &str) -> Vec<(String, bool)> {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    rows(prj, plug, &nl, &open).into_iter().map(|r| (r.label, r.pins.is_empty())).collect()
}

#[test]
fn a_plug_exists_with_its_definition_alone() {
    let prj = defined_plug();
    assert_eq!(plug_tags(&prj), ["-X10"]);
    assert!(prj.device_id("-X10").is_some() && prj.unplaced_tags().any(|t| t == "-X10"));
    let def = definition(&prj, "-X10").unwrap();
    assert_eq!((def.kind, def.side), (PlugKind::Coupling, PinKind::Female));
    assert_eq!(def.pins.keys().collect::<Vec<_>>(), ["1", "2", "3", "PE"], "the pin without a designation has its place as its number");
    assert_eq!(open_pins(&prj, "-X10").len(), 4);
    assert!(row_labels(&prj, "-X10").iter().all(|(_, open)| *open));
    assert_eq!(crate::properties::get(&prj, &crate::properties::Object::Device("-X10".into()), "device.function_text"), "Sensor");
    let mut renamed = prj.clone();
    crate::properties::set(&mut renamed, &crate::properties::Object::Device("-X10".into()), "device.function_text", "Valve").unwrap();
    assert_eq!(definition(&renamed, "-X10").unwrap().text, "Valve");
    assert!(problems(&prj).is_empty());
    // It is found again in the file, which other plugs leave as it was.
    let saved = serde_json::to_string(&prj.plugs).unwrap();
    assert_eq!(serde_json::from_str::<crate::model::by_device::ByDevice<PlugData>>(&saved).unwrap(), prj.plugs);
    assert_eq!(serde_json::to_string(&PlugData { mate: Some(5), ..Default::default() }).unwrap(), r#"{"mate":5}"#);
}

#[test]
fn a_tag_of_something_else_cannot_be_defined() {
    let mut prj = Project::default();
    ops::add_strip(&mut prj, "-X1").unwrap();
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), tag: "-K1".into(), ..Default::default() });
    for tag in ["-X1", "-K1", "X 1", ""] {
        assert!(define(&mut prj, tag, Definition::default()).is_err(), "{tag}");
    }
    assert!(prj.plugs.is_empty());
}

#[test]
fn a_pin_placed_with_the_tag_takes_the_open_pins_and_then_joins_with_its_own() {
    let mut prj = defined_plug();
    let first = place(&mut prj, "plug_f", 100.0, "-X10");
    assert_eq!(label(&prj, first), "1");
    // A pin has no place among the sockets of the definition: it is one more.
    let male = place(&mut prj, "plug_m", 120.0, "-X10");
    assert_eq!(label(&prj, male), "4");
    let ids: Vec<u64> = (0..3).map(|i| place(&mut prj, "plug_f", 140.0 + 20.0 * i as f32, "-X10")).collect();
    assert_eq!(ids.iter().map(|id| label(&prj, *id)).collect::<Vec<_>>(), ["2", "3", "PE"]);
    assert!(open_pins(&prj, "-X10").is_empty());
    let more = place(&mut prj, "plug_f", 220.0, "-X10");
    assert_eq!(label(&prj, more), "4");
    assert_eq!(plug_tags(&prj), ["-X10"]);
}

#[test]
fn both_halves_of_a_pin_are_placed_apart_or_together() {
    let mut prj = Project::default();
    define(&mut prj, "-X1", Definition { side: Some(PinKind::Pair), ..Default::default() }).unwrap();
    add_pins(&mut prj, "-X1", &names(&["1", "2"]), None).unwrap();
    place(&mut prj, "plug_m", 100.0, "-X1");
    assert_eq!(open_pins(&prj, "-X1"), [("1".to_string(), PinKind::Female), ("2".to_string(), PinKind::Pair)]);
    place(&mut prj, "plug_f", 100.0, "-X1");
    place(&mut prj, "plug_pair", 120.0, "-X1");
    assert!(open_pins(&prj, "-X1").is_empty());
    assert_eq!(designations(&prj, "-X1"), ["1", "2"]);
}

/// The definition takes over what is placed, and the side it is of; a plug nobody defined stays as
/// it is, with the unused pins of its part as spares.
#[test]
fn placed_pins_are_taken_over() {
    let mut prj = Project::default();
    prj.parts.push(housing("T.H", &["1", "2", "3"], "male"));
    for x in [100.0, 120.0] {
        place(&mut prj, "plug_m", x, "-X1");
    }
    parts::add_to_device(&mut prj, &db(), "-X1", "T.H", 1);
    assert_eq!(row_labels(&prj, "-X1"), [("1".to_string(), false), ("2".to_string(), false), ("3".to_string(), true)]);
    assert!(definition(&prj, "-X1").is_none() && open_pins(&prj, "-X1").is_empty() && prj.plugs.is_empty());
    define(&mut prj, "-X1", Definition::default()).unwrap();
    let def = definition(&prj, "-X1").unwrap();
    assert_eq!((def.side, def.pins.len()), (PinKind::Male, 2));
    assert_eq!(add_part_pins(&mut prj, "-X1"), Ok(1));
    assert_eq!(open_pins(&prj, "-X1"), [("3".to_string(), PinKind::Male)]);
    // Another side goes to the pins that had the one before.
    define(&mut prj, "-X1", Definition { side: Some(PinKind::Female), ..Default::default() }).unwrap();
    assert!(definition(&prj, "-X1").unwrap().pins.values().all(|k| *k == PinKind::Female));
}

#[test]
fn deleting_the_last_placed_pin_leaves_the_plug() {
    let mut prj = defined_plug();
    let (before, parts) = (prj.plugs.clone(), prj.devices.clone());
    let id = place(&mut prj, "plug_f", 100.0, "-X10");
    ops::delete(&mut prj.pages[0], &BTreeSet::from([id]));
    prj.sync_device_ids();
    assert_eq!((&prj.plugs, &prj.devices), (&before, &parts));
    assert_eq!(open_pins(&prj, "-X10").len(), 4);
}

#[test]
fn housing_and_contacts_count_once_placed_or_not() {
    let mut prj = defined_plug();
    let all = [row("T.HOUSING", 1.0), row("T.PIN", 2.0), row("T.PE", 1.0)];
    assert_eq!(bill(&prj), all);
    place(&mut prj, "plug_f", 100.0, "-X10");
    place(&mut prj, "plug_f", 120.0, "-X10");
    assert_eq!(bill(&prj), all);
    // The housing is the main part; a contact is none, also when it is alone, and joins no part of the device.
    let main = |prj: &Project| prj.devices["-X10"].parts.iter().filter(|r| r.role == parts::PartRole::Main).map(|r| r.number.clone()).collect::<Vec<_>>();
    assert_eq!(main(&prj), ["T.HOUSING"]);
    parts::add_to_device(&mut prj, &db(), "-X10", "T.PIN", 3);
    assert_eq!(bill(&prj).iter().map(|r| r.2).collect::<Vec<_>>(), [1.0, 3.0, 2.0, 1.0], "before the contacts");
    prj.devices.get_mut("-X10").unwrap().parts.retain(|r| !r.of_device());
    prj.settle_part_refs();
    assert!(main(&prj).is_empty());
}

#[test]
fn contacts_follow_their_pins() {
    let mut prj = defined_plug();
    assert_eq!(contacts(&prj, "-X10", "2"), ["T.PIN"]);
    // Two contacts on one pin, then none.
    set_contacts(&mut prj, &db(), "-X10", &names(&["2"]), &names(&["T.PIN", "T.PE"]), None).unwrap();
    assert_eq!(contacts(&prj, "-X10", "2"), ["T.PIN", "T.PE"]);
    set_contacts(&mut prj, &db(), "-X10", &names(&["2"]), &[], None).unwrap();
    assert_eq!(bill(&prj), [row("T.HOUSING", 1.0), row("T.PIN", 1.0), row("T.PE", 1.0)]);
    // The last pin takes the row along: it would be a part of the whole plug.
    remove_pins(&mut prj, "-X10", &names(&["1"])).unwrap();
    assert_eq!(bill(&prj), [row("T.HOUSING", 1.0), row("T.PE", 1.0)]);
    assert!(set_contacts(&mut prj, &db(), "-X10", &names(&["1"]), &names(&["T.PIN"]), None).is_err());
    assert!(set_contacts(&mut prj, &db(), "-X10", &names(&["2"]), &names(&["T.NONE"]), None).is_err());
    assert!(add_pins(&mut prj, "-X10", &names(&["2"]), None).is_err());
}

#[test]
fn renaming_keeps_plug_pins_and_contacts_together() {
    let mut prj = defined_plug();
    let id = place(&mut prj, "plug_f", 100.0, "-X10");
    rename_pin(&mut prj, "-X10", "1", "A").unwrap();
    assert_eq!((label(&prj, id), contacts(&prj, "-X10", "A")), ("A", vec!["T.PIN"]));
    assert!(rename_pin(&mut prj, "-X10", "A", "2").is_err() && rename_pin(&mut prj, "-X10", "A", " ").is_err());
    // The designation of the symbol, given in the properties.
    crate::properties::set(&mut prj, &crate::properties::Object::Function(id), "function.label", "B").unwrap();
    assert_eq!(contacts(&prj, "-X10", "B"), ["T.PIN"]);
    assert_eq!(open_pins(&prj, "-X10").len(), 3);
    // Taking the designation of another pin makes the symbol that pin; the one before is open again.
    crate::properties::set(&mut prj, &crate::properties::Object::Function(id), "function.label", "2").unwrap();
    assert_eq!(open_pins(&prj, "-X10").iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["3", "B", "PE"]);
    // Another tag of the plug takes all of it along, its hidden id stays.
    let device = prj.device_id("-X10");
    ops::rename_device(&mut prj, "-X10", "-X20");
    assert_eq!((plug_tags(&prj), prj.device_id("-X20")), (vec!["-X20".to_string()], device));
    assert_eq!((definition(&prj, "-X20").unwrap().pins.len(), contacts(&prj, "-X20", "B")), (4, vec!["T.PIN"]));
    // A single pin given another tag leaves the plug and its parts.
    crate::placement_ops::retag(&mut prj, id, "-X30").unwrap();
    assert_eq!(plug_tags(&prj), ["-X20", "-X30"]);
    assert_eq!((open_pins(&prj, "-X20").len(), prj.devices["-X20"].parts.len()), (4, 3));
    assert!(prj.devices.get("-X30").is_none_or(|d| d.parts.is_empty()));
    // And joins the plug of the tag it gets back.
    crate::placement_ops::retag(&mut prj, id, "-X20").unwrap();
    assert_eq!(plug_tags(&prj), ["-X20"]);
}

#[test]
fn a_copy_is_a_plug_of_its_own_and_a_cut_pin_comes_back() {
    let mut prj = defined_plug();
    let id = place(&mut prj, "plug_f", 100.0, "-X10");
    place(&mut prj, "plug_f", 120.0, "-X10");
    let sel = BTreeSet::from([id]);
    let copy = ops::copy_with_data(&prj, 0, &sel);
    ops::paste(&mut prj, 0, &copy, p(100.0, 160.0));
    assert_eq!(plug_tags(&prj), ["-X10", "-X11"]);
    assert_eq!((designations(&prj, "-X11"), definition(&prj, "-X11")), (vec!["1".to_string()], definition(&prj, "-X10")));
    let count = |prj: &Project, tag: &str| prj.devices[tag].parts.iter().map(|r| r.quantity()).sum::<u32>();
    assert_eq!((count(&prj, "-X10"), count(&prj, "-X11")), (4, 4));
    // Cut and pasted: the pin fills its place again, nothing is doubled.
    let before = (prj.plugs.clone(), prj.devices.clone());
    let cut = ops::cut_with_data(&prj, 0, &sel);
    ops::delete(&mut prj.pages[0], &sel);
    ops::paste(&mut prj, 0, &cut, p(100.0, 200.0));
    assert_eq!(designations(&prj, "-X10"), ["1", "2"]);
    assert_eq!((&prj.plugs, &prj.devices), (&before.0, &before.1));
    // Into another project the definition comes along.
    let mut other = Project::default();
    ops::paste(&mut other, 0, &copy, p(100.0, 100.0));
    assert_eq!((plug_tags(&other), definition(&other, "-X10")), (vec!["-X10".to_string()], definition(&prj, "-X10")));
}

#[test]
fn a_macro_brings_the_definition_with_its_placeholders_filled() {
    let mut prj = defined_plug();
    define(&mut prj, "-X10", Definition { text: Some("{Text}".into()), ..Default::default() }).unwrap();
    let id = place(&mut prj, "plug_f", 100.0, "-X10");
    let m = crate::macros::Macro { clip: ops::copy_with_data(&prj, 0, &BTreeSet::from([id])), ..Default::default() };
    let clip = m.resolve(&std::collections::BTreeMap::from([("Text".to_string(), "Valve".to_string())]));
    let mut other = Project::default();
    ops::paste(&mut other, 0, &clip, p(100.0, 100.0));
    let def = definition(&other, "-X10").unwrap();
    assert_eq!((def.text.as_str(), def.pins.len()), ("Valve", 4));
}

#[test]
fn plugs_of_one_side_do_not_mate() {
    let mut prj = Project::default();
    for (tag, side) in [("-X1", PinKind::Male), ("-X2", PinKind::Female), ("-X3", PinKind::Male)] {
        define(&mut prj, tag, Definition { side: Some(side), ..Default::default() }).unwrap();
    }
    assert!(couple(&mut prj, "-X1", "-X3").is_err());
    couple(&mut prj, "-X1", "-X2").unwrap();
    assert_eq!(coupled(&prj), [("-X1".to_string(), "-X2".to_string())]);
    assert!(problems(&prj).is_empty());
    // Defined so afterwards: the check says it.
    define(&mut prj, "-X2", Definition { side: Some(PinKind::Male), ..Default::default() }).unwrap();
    assert_eq!(problems(&prj).len(), 1);
    // Uncoupling keeps the definition.
    uncouple(&mut prj, "-X1");
    assert!(definition(&prj, "-X1").is_some() && definition(&prj, "-X2").is_some());
}

#[test]
fn more_pins_than_the_housing_has_are_reported_once() {
    let mut prj = defined_plug();
    add_pins(&mut prj, "-X10", &names(&["5"]), None).unwrap();
    assert_eq!(problems(&prj).iter().map(|x| x.0.clone()).collect::<Vec<_>>(), ["-X10: 5 pins defined, the plug parts have 4"]);
    // A contact with a pin function is no housing.
    prj.parts.iter_mut().find(|x| x.number == "T.PIN").unwrap().functions = (1..=9).map(|i| FunctionTemplate::new(FnKind::PlugPin, &i.to_string())).collect();
    assert_eq!(capacity(&prj, "-X10"), Some(4));
}

/// A pin beyond the definition, and one placed with the other side, were cut with the rest: all come
/// back to their plug instead of making a second one with its housing and contacts.
#[test]
fn cut_pins_beyond_the_definition_come_back_too() {
    let mut prj = defined_plug();
    let ids: Vec<u64> = (0..5).map(|i| place(&mut prj, "plug_f", 100.0 + 20.0 * i as f32, "-X10")).collect();
    assert_eq!(label(&prj, ids[4]), "4");
    prj.pages[0].symbols.iter_mut().find(|s| s.id == ids[2]).unwrap().sym = "plug_m".into();
    let (labels, before) = (designations(&prj, "-X10"), (prj.plugs.clone(), prj.devices.clone()));
    // All of them, then some while the others stay.
    for gone in [&["1", "2", "3", "PE", "4"][..], &["PE", "4"]] {
        let sel: BTreeSet<u64> = prj.pages[0].symbols.iter().filter(|s| gone.contains(&s.label.as_str())).map(|s| s.id).collect();
        assert_eq!(sel.len(), gone.len());
        let cut = ops::cut_with_data(&prj, 0, &sel);
        ops::delete(&mut prj.pages[0], &sel);
        ops::paste(&mut prj, 0, &cut, p(100.0, 200.0));
        assert_eq!((plug_tags(&prj), designations(&prj, "-X10")), (vec!["-X10".to_string()], labels.clone()));
        assert_eq!((&prj.plugs, &prj.devices), (&before.0, &before.1));
    }
    // A copy of the pin beyond the definition is still a plug of its own.
    let extra = prj.pages[0].symbols.iter().find(|s| s.label == "4").unwrap().id;
    let copy = ops::copy_with_data(&prj, 0, &BTreeSet::from([extra]));
    ops::paste(&mut prj, 0, &copy, p(100.0, 250.0));
    assert_eq!(plug_tags(&prj), ["-X10", "-X11"]);
}

/// The inserts of a modular plug carry pins of their own: all of them are pins of the plug.
#[test]
fn pins_of_several_inserts_are_no_problem() {
    let mut prj = Project::default();
    prj.parts.extend([housing("T.A", &["1", "2", "3"], "male"), housing("T.B", &["A1", "A2"], "male"), housing("T.C", &["1", "2", "3"], "female")]);
    for n in ["T.A", "T.B", "T.C"] {
        parts::add_to_device(&mut prj, &db(), "-X10", n, 1);
    }
    prj.sync_device_ids();
    assert_eq!(capacity(&prj, "-X10"), Some(3), "as it was without a definition");
    prj.plugs.entry("-X10".into()).or_default().definition = Some(PlugDef::default());
    assert_eq!(add_part_pins(&mut prj, "-X10"), Ok(5));
    assert_eq!((capacity(&prj, "-X10"), problems(&prj)), (Some(5), vec![]));
    add_pins(&mut prj, "-X10", &names(&["9"]), None).unwrap();
    assert_eq!(problems(&prj).len(), 1);
}

/// The side of the defined pins counts, not only the one the definition says.
#[test]
fn plugs_with_pins_of_one_side_do_not_mate() {
    let mut prj = Project::default();
    for tag in ["-X1", "-X2", "-X3"] {
        define(&mut prj, tag, Definition::default()).unwrap();
    }
    couple(&mut prj, "-X1", "-X2").unwrap();
    for (tag, kind) in [("-X1", PinKind::Male), ("-X2", PinKind::Male), ("-X3", PinKind::Female)] {
        add_pins(&mut prj, tag, &names(&["1", "2"]), Some(kind)).unwrap();
    }
    assert_eq!(problems(&prj).len(), 1);
    assert!(couple(&mut prj, "-X1", "-X2").is_err());
    couple(&mut prj, "-X1", "-X3").unwrap();
    assert!(problems(&prj).is_empty());
}

#[test]
fn contacts_have_no_place_in_the_panel() {
    let mut prj = defined_plug();
    let size = |prj: &mut Project, number: &str, w: f32| {
        let part = prj.parts.iter_mut().find(|p| p.number == number).unwrap();
        (part.width, part.height, part.depth) = (w, 10.0, 10.0);
    };
    size(&mut prj, "T.PIN", 3.0);
    assert!(crate::panel::device_size(&prj, "-X10").is_none());
    size(&mut prj, "T.HOUSING", 40.0);
    let found = crate::panel::device_size(&prj, "-X10").unwrap();
    assert_eq!((found.part.as_str(), found.w), ("T.HOUSING", 40.0));
}

/// The lines of `plug`: tag, pin, side, housings and contacts.
fn lines(prj: &Project, plug: &str) -> Vec<String> {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let line = |s: SideRow| format!("{}:{} {} [{}] [{}]", s.plug, s.label, s.side.name(), s.housing.join(","), s.contacts.join(","));
    pair_sides(prj, &nl, &open, plug).into_iter().map(line).collect()
}

/// Contacts put on one side of a pin that has both stay there and are counted once each; those of the other
/// side stay, and one whose side nobody names stands on the first line alone.
#[test]
fn each_side_of_a_pin_has_contacts_of_its_own() {
    let mut prj = Project::default();
    prj.parts.extend([housing("T.HM", &["1", "2"], "male"), housing("T.HF", &["1", "2"], "female")]);
    let socket = Part { number: "T.SOCKET".into(), tech_data: "Gender: female".into(), ..Default::default() };
    let db = PartsDb::new(vec![socket, Part { number: "T.PIN".into(), ..Default::default() }, Part { number: "T.SEAL".into(), ..Default::default() }]);
    define(&mut prj, "-X1", Definition { side: Some(PinKind::Pair), ..Default::default() }).unwrap();
    for h in ["T.HM", "T.HF"] {
        parts::add_to_device(&mut prj, &db, "-X1", h, 1);
    }
    add_pins(&mut prj, "-X1", &names(&["1", "2"]), None).unwrap();
    set_contacts(&mut prj, &db, "-X1", &names(&["1", "2"]), &names(&["T.PIN", "T.SOCKET"]), None).unwrap();
    assert_eq!(lines(&prj, "-X1"), ["-X1:1 male [T.HM] [T.PIN]", "-X1:1 female [T.HF] [T.SOCKET]", "-X1:2 male [T.HM] [T.PIN]", "-X1:2 female [T.HF] [T.SOCKET]"]);
    // Several on one side, one of them the part of the other side too.
    set_contacts(&mut prj, &db, "-X1", &names(&["1"]), &names(&["T.PIN", "T.SEAL"]), Some(PinSide::Female)).unwrap();
    assert_eq!(lines(&prj, "-X1")[..2], ["-X1:1 male [T.HM] [T.PIN]", "-X1:1 female [T.HF] [T.PIN,T.SEAL]"]);
    let count = |part: &str| bill(&prj).into_iter().filter(|r| r.1 == part).map(|r| r.2).sum::<f32>();
    assert_eq!([count("T.PIN"), count("T.SEAL"), count("T.SOCKET"), count("T.HM")], [3.0, 1.0, 1.0, 1.0]);
    // Taking those of one side off leaves the other.
    set_contacts(&mut prj, &db, "-X1", &names(&["1"]), &[], Some(PinSide::Male)).unwrap();
    assert_eq!(lines(&prj, "-X1")[..2], ["-X1:1 male [T.HM] []", "-X1:1 female [T.HF] [T.PIN,T.SEAL]"]);
    // A pin that lost its other side shows all of its contacts, and takes none there.
    define(&mut prj, "-X1", Definition { side: Some(PinKind::Male), ..Default::default() }).unwrap();
    assert_eq!(lines(&prj, "-X1")[0], "-X1:1 male [T.HM,T.HF] [T.PIN,T.SEAL]");
    assert!(set_contacts(&mut prj, &db, "-X1", &names(&["1"]), &names(&["T.PIN"]), Some(PinSide::Female)).unwrap_err().contains("other side"));
    let saved = serde_json::to_value(&prj.devices).unwrap().to_string();
    assert!(saved.contains(r#""side":"female""#) && !saved.contains(r#""side":null"#), "{saved}");
}

/// Two tags coupled as one connector, with pins only one of them has: the lines of one designation stand together.
#[test]
fn the_lines_of_a_coupled_pair_stand_together() {
    let mut prj = Project::default();
    for (tag, side, pins) in [("-X1", PinKind::Male, &["1", "2", "10"][..]), ("-X2", PinKind::Female, &["1", "10", "PE"][..])] {
        define(&mut prj, tag, Definition { side: Some(side), ..Default::default() }).unwrap();
        add_pins(&mut prj, tag, &names(pins), None).unwrap();
    }
    assert_eq!(lines(&prj, "-X1").len(), 3, "not coupled");
    couple(&mut prj, "-X1", "-X2").unwrap();
    assert_eq!(lines(&prj, "-X1"), ["-X1:1 male [] []", "-X2:1 female [] []", "-X1:2 male [] []", "-X1:10 male [] []", "-X2:10 female [] []", "-X2:PE female [] []"]);
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let all = sides(&prj, &nl, &open, |_| true);
    assert_eq!((all.len(), all[0].counterpart.as_deref(), all[3].counterpart.as_deref()), (6, Some("-X2"), Some("-X1")), "each plug once in the list of all");
}

/// A plug nobody defined has the sides its symbols show; an unused pin of its part has them too.
#[test]
fn a_plug_without_a_definition_has_the_sides_of_its_symbols() {
    let mut prj = Project::default();
    prj.parts.push(housing("T.H", &["1", "2", "3"], ""));
    place(&mut prj, "plug_m", 100.0, "-X1");
    let id = place(&mut prj, "plug_pair", 120.0, "-X1");
    parts::add_to_device(&mut prj, &db(), "-X1", "T.H", 1);
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let found = pair_sides(&prj, &nl, &open, "-X1");
    let shown: Vec<(&str, &str, bool, bool)> = found.iter().map(|s| (s.label.as_str(), s.side.name(), s.pins.is_empty(), s.defined)).collect();
    assert_eq!(shown, [("1", "male", false, false), ("2", "male", false, false), ("2", "female", false, false), ("3", "male", true, false), ("3", "female", true, false)]);
    assert!(found[1].pins[0].id == id && found[2].pins[0].id == id && found.iter().all(|s| s.open.is_none()));
}
