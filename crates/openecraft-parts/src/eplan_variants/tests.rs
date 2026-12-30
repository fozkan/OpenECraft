use super::*;
use crate::merge::merge_imported;
use crate::variant::resolve;
use serde_json::json;

fn entry(key: &str, kind: u64, name: &str) -> Value {
    json!({ "function_type": kind, "variant_id": 0, "description": "", "symbol": { "key": key, "name": name, "pins": [{ "label": "1" }] }, "warnings": [] })
}

/// A part as an EDZ brings it: main function `m1` and `m2`, an overview and a macro that was not read.
fn imported(name: &str) -> Part {
    let note = json!({ "source": "x_3D.ema", "error": "Missing EMA x_3D.ema" });
    let entries = [entry("m1", 1, name), entry("m2", 1, name), entry("o", 4, name), note];
    Part { number: "P.1".into(), eplan_variants: entries.into_iter().map(Into::into).collect(), ..Default::default() }
}

fn keys(part: &Part) -> Vec<String> {
    list(part).into_iter().map(|v| v.key.into_owned()).collect()
}

fn default(part: &Part) -> Option<String> {
    list(part).into_iter().find(|v| v.default).map(|v| v.key.into_owned())
}

#[test]
fn the_list_shows_every_entry() {
    let mut part = imported("A");
    let unresolved = json!([{ "master": "LIB/1/0" }]);
    part.eplan_variants[1].make_mut()["unresolved"] = unresolved.clone();
    part.eplan_variants[1].make_mut()["warnings"] = json!(["arc"]);
    part.eplan_variants[1].make_mut()["symbol"]["plc_channel"] = json!({ "designation": "DI1" });
    let list = list(&part);
    assert_eq!(list.iter().map(|v| (v.function_type, v.placeable, v.error.is_some())).collect::<Vec<_>>(), [(Some(1), true, false), (Some(1), true, false), (Some(4), true, false), (None, false, true)]);
    assert_eq!((list[1].plc_channel, &list[1].warnings[..], list[1].unresolved), (Some("DI1"), &["arc"][..], &unresolved.as_array().unwrap()[..]));
    // Without a choice a PLC channel goes before the first main function.
    assert_eq!(default(&part).as_deref(), Some("m2"));
}

#[test]
fn any_variant_that_can_be_placed_becomes_the_default() {
    let mut part = imported("A");
    assert_eq!((default(&part).as_deref(), part.chosen_eplan_variant()), (Some("m1"), None));
    let before = part.eplan_variants.clone();
    assert!(part.set_default_eplan_variant("o"));
    assert_eq!(default(&part).as_deref(), Some("o"));
    assert_eq!(part.eplan_variants, before, "the maker's data stays");
    let note = keys(&part)[3].clone();
    assert!(!part.set_default_eplan_variant("none") && !part.set_default_eplan_variant(&note));
    assert_eq!(part.eplan_choices.default, "o");
}

#[test]
fn a_window_with_devices_is_the_default_when_the_main_function_has_no_plain_symbol() {
    let mut part = imported("A");
    part.eplan_variants[0].make_mut()["devices"] = json!([{ "tag": "-K1" }]);
    assert_eq!(default(&part).as_deref(), Some("m2"));
    part.remove_eplan_variant("m2");
    assert_eq!(default(&part).as_deref(), Some("m1"));
}

#[test]
fn a_removed_variant_is_gone_and_no_longer_the_default() {
    let mut part = imported("A");
    part.set_default_eplan_variant("m2");
    assert!(part.remove_eplan_variant("m2") && !part.remove_eplan_variant("m2"));
    assert_eq!((default(&part).as_deref(), part.eplan_choices.default.as_str(), keys(&part).len()), (Some("m1"), "", 3));
    // A note on a file that was not read can be taken away too.
    let note = keys(&part)[2].clone();
    assert!(part.remove_eplan_variant(&note));
    assert_eq!(keys(&part), ["m1", "o"]);
}

#[test]
fn another_import_brings_new_graphics_and_keeps_the_choices() {
    let mut known = imported("Old");
    known.set_default_eplan_variant("o");
    known.remove_eplan_variant("m1");
    let out = merge_imported(vec![imported("New")], &[known.clone()]).parts.remove(0);
    assert_eq!((keys(&out)[..2].to_vec(), default(&out).as_deref()), (vec!["m2".to_string(), "o".to_string()], Some("o")));
    assert!(list(&out).iter().filter(|v| v.error.is_none()).all(|v| v.name == "New"));
    assert_eq!(out.eplan_choices, known.eplan_choices);
    // A default the import lacks is not forgotten: the part is placed with its main function until it is back.
    let mut less = imported("New");
    less.eplan_variants.remove(2);
    let out = merge_imported(vec![less], &[known]).parts.remove(0);
    assert_eq!((default(&out).as_deref(), out.eplan_choices.default.as_str()), (Some("m2"), "o"));
}

#[test]
fn an_update_from_the_parts_server_keeps_the_choices() {
    use crate::portal::{apply_updates, check_updates};
    let mut known = imported("Old");
    known.set_default_eplan_variant("o");
    known.remove_eplan_variant("m1");
    // The same data on the server, without the choices, is no update.
    let mut local = vec![known.clone()];
    assert!(check_updates(&local, &[imported("Old")]).is_empty());
    let remote = vec![Part { revision: 1, price: 5.0, ..imported("New") }];
    let updates = check_updates(&local, &remote);
    assert_eq!(apply_updates(&mut local, &remote, &updates), 1);
    // So does a download into the database.
    let mut db = crate::PartsDb::new(vec![known.clone()]);
    assert_eq!(db.merge(remote.clone()), (0, 1));
    assert_eq!(db.merge(remote), (0, 0));
    for part in [&local[0], db.get("P.1").unwrap()] {
        assert_eq!((part.price, &part.eplan_choices, default(part).as_deref()), (5.0, &known.eplan_choices, Some("o")));
        assert_eq!((keys(part)[..2].to_vec(), list(part)[0].name), (vec!["m2".to_string(), "o".to_string()], "New"));
    }
}

#[test]
fn choices_of_an_import_are_joined() {
    let choices = |default: &str, removed: &[&str]| EplanChoices { default: default.into(), removed: removed.iter().map(|k| k.to_string()).collect() };
    assert_eq!(choices("a", &["b"]).over(&choices("c", &["d"])), choices("a", &["b", "d"]));
    assert_eq!(choices("", &[]).over(&choices("c", &[])), choices("c", &[]));
    assert_eq!(choices("", &["c"]).over(&choices("c", &[])), choices("", &["c"]));
}

#[test]
fn a_part_file_without_choices_reads_and_is_written_as_before() {
    let old = json!({ "number": "P.1", "eplan_variants": [entry("m1", 1, "A")] });
    let mut part: Part = serde_json::from_value(old).unwrap();
    assert!(part.eplan_choices.is_empty() && default(&part).as_deref() == Some("m1"));
    assert!(serde_json::to_value(&part).unwrap().get("eplan_choices").is_none());
    part.remove_eplan_variant("m1");
    let again: Part = serde_json::from_str(&serde_json::to_string(&part).unwrap()).unwrap();
    assert_eq!(again, part);
}

#[test]
fn a_variant_that_inherits_its_symbols_takes_some_away_for_itself() {
    let base = imported("A");
    let mut own = Part { number: "P.2".into(), variant_of: "P.1".into(), ..Default::default() };
    own.eplan_choices.removed.insert("m1".into());
    let whole = resolve(&own, &|n| (n == "P.1").then_some(&base)).into_owned();
    assert_eq!(keys(&whole)[..2], ["m2", "o"]);
    assert_eq!(keys(&base).len(), 4);
}

/// [`imported`] with a function for each of two connection points, `1` and `2`.
fn with_functions(name: &str) -> Part {
    Part { functions: vec![FunctionTemplate::new(crate::FnKind::Coil, "1"), FunctionTemplate::new(crate::FnKind::No, "2")], ..imported(name) }
}

#[test]
fn the_marked_function_goes_before_the_symbol_variants_and_they_before_one_without_a_mark() {
    let mut part = with_functions("A");
    assert_eq!((part.chosen_function(), default(&part).as_deref()), (None, Some("m1")), "as before");
    part.functions[1].symbol = "o".into();
    assert_eq!(part.chosen_function(), None, "only the first function is placed without a mark");
    part.functions[0].symbol = "m2".into();
    assert_eq!(default(&part).as_deref(), Some("m2"));
    part.set_default_eplan_variant("m1");
    assert_eq!(default(&part).as_deref(), Some("m1"));
    part.set_default_function(Some(1));
    assert_eq!(default(&part).as_deref(), Some("o"));
    // A function that names no variant of the part leaves none for it.
    part.functions[1].symbol.clear();
    assert_eq!((default(&part), part.chosen_eplan_variant()), (None, None));
    // The last choice counts: a variant made the default takes the mark away.
    part.set_default_eplan_variant("m1");
    assert_eq!((default(&part).as_deref(), part.functions.iter().any(|f| f.default)), (Some("m1"), false));
}

#[test]
fn a_function_takes_a_variant_with_as_many_connection_points_and_no_window() {
    let mut part = with_functions("A");
    part.functions[0].symbol = "m1".into();
    assert!(part.function_variant(&part.functions[0]).is_some());
    let more = FunctionTemplate { pins: "1 2".into(), ..part.functions[0].clone() };
    assert!(part.function_variant(&more).is_none());
    part.eplan_variants[0].make_mut()["devices"] = json!([{ "tag": "-K1" }]);
    assert!(part.function_variant(&part.functions[0]).is_none());
}

#[test]
fn an_import_and_the_parts_server_keep_the_symbols_and_the_mark_of_the_functions() {
    use crate::portal::{apply_updates, check_updates};
    let mut known = with_functions("Old");
    known.functions[1].symbol = "user:contact".into();
    known.set_default_function(Some(1));
    // The function moved, and one is new.
    let mut new = Part { revision: 1, ..with_functions("New") };
    new.functions.insert(0, FunctionTemplate::new(crate::FnKind::Nc, "3"));
    let imported = merge_imported(vec![new.clone()], std::slice::from_ref(&known)).parts.remove(0);
    let mut local = vec![known.clone()];
    assert!(check_updates(&local, &[with_functions("Old")]).is_empty(), "the same data without the choices is no update");
    let updates = check_updates(&local, std::slice::from_ref(&new));
    assert_eq!(apply_updates(&mut local, std::slice::from_ref(&new), &updates), 1);
    let mut db = crate::PartsDb::new(vec![known]);
    db.merge(vec![new]);
    for part in [&imported, &local[0], db.get("P.1").unwrap()] {
        assert_eq!(part.functions.iter().map(|f| (f.pins.as_str(), f.symbol.as_str(), f.default)).collect::<Vec<_>>(), [("3", "", false), ("1", "", false), ("2", "user:contact", true)]);
    }
}
