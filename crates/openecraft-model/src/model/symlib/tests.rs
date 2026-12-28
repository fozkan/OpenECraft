use super::*;

fn sym(key: &str, name: &str, library: &str) -> UserSymbol {
    UserSymbol { key: key.into(), name: name.into(), library: library.into(), ..Default::default() }
}

fn names(list: &SymbolList, library: &str) -> Vec<String> {
    list.library_order(library).into_iter().map(|i| list[i].name.clone()).collect()
}

#[test]
fn a_moved_symbol_keeps_its_place_in_its_library_and_the_others_keep_their_keys() {
    let mut list = SymbolList::default();
    list.extend([sym("user:c", "C", "L"), sym("user:x", "X", "Other"), sym("user:a", "A", "L"), sym("user:b", "B10", "L"), sym("user:b2", "B9", "L")]);
    assert_eq!(names(&list, "L"), ["A", "B9", "B10", "C"], "by name until moved");
    list.move_symbol("user:c", Some("user:a")).unwrap();
    assert_eq!(names(&list, "L"), ["C", "A", "B9", "B10"]);
    assert!(list[1].sort_key.is_empty(), "another library stays");
    let keys: Vec<String> = list.iter().map(|s| s.sort_key.clone()).collect();
    list.move_symbol("user:a", None).unwrap();
    assert_eq!(names(&list, "L"), ["C", "B9", "B10", "A"]);
    let changed = list.iter().zip(&keys).filter(|(s, k)| s.sort_key != **k).count();
    assert_eq!(changed, 1, "only the moved symbol got a new key");
    // A symbol added since comes after the keyed ones.
    list.push(sym("user:aa", "AA", "L"));
    assert_eq!(names(&list, "L"), ["C", "B9", "B10", "A", "AA"]);
    let json = serde_json::to_value(&list[1]).unwrap();
    assert!(json.get("sort_key").is_none(), "no key, nothing written");
}

#[test]
fn a_move_names_symbols_of_the_project_and_of_one_library() {
    let mut list = SymbolList::default();
    list.extend([sym("user:a", "A", "L"), sym("user:x", "X", "Other")]);
    assert!(list.move_symbol("user:none", None).unwrap_err().contains("user:none"));
    assert!(list.move_symbol("user:a", Some("user:x")).unwrap_err().contains("user:x"));
    assert!(list.iter().all(|s| s.sort_key.is_empty()), "a refused move changes nothing");
}

#[test]
fn a_step_among_the_shown_symbols_passes_only_the_shown_one() {
    let mut list = SymbolList::default();
    list.extend(["A1", "B", "A2", "C", "D"].map(|n| sym(&format!("user:{n}"), n, "L")));
    for key in ["user:A1", "user:B", "user:A2", "user:C", "user:D"] {
        list.move_symbol(key, None).unwrap();
    }
    // A search shows A1 and A2 only: down goes right after A2, not to the end.
    let shown = ["user:A1", "user:A2"];
    let (key, before) = list.move_step("user:A1", &shown, false).unwrap();
    assert_eq!(before.as_deref(), Some("user:C"));
    list.move_symbol(&key, before.as_deref()).unwrap();
    assert_eq!(names(&list, "L"), ["B", "A2", "A1", "C", "D"]);
    let shown = ["user:A2", "user:A1"];
    assert_eq!(list.move_step("user:A1", &shown, true), Some(("user:A1".into(), Some("user:A2".into()))));
    assert_eq!(list.move_step("user:A1", &shown, false), None);
    assert_eq!(list.move_step("user:A2", &shown, true), None);
    // Below the last symbol of the library: the end.
    assert_eq!(list.move_step("user:C", &["user:C", "user:D"], false), Some(("user:C".into(), None)));
}

#[test]
fn a_retired_symbol_is_marked_in_the_file_and_stays_retired_when_its_definition_is_read_again() {
    let mut old = sym("user:a", "A", "L");
    assert!(serde_json::to_value(&old).unwrap().get("retired").is_none(), "left out of the file when it is not");
    let edited = crate::symlib::fingerprint(std::slice::from_ref(&old));
    old.retired = true;
    assert_eq!(serde_json::from_value::<UserSymbol>(serde_json::to_value(&old).unwrap()).unwrap(), old);
    assert_eq!(crate::symlib::fingerprint(std::slice::from_ref(&old)), edited, "its drawing is not edited: an import still refreshes it");
    old.replace_with(sym("user:a", "A 2", "L"));
    assert_eq!((old.name.as_str(), old.retired), ("A 2", true));
}

#[test]
fn a_symbol_retired_in_a_standard_in_front_is_retired_in_the_project() {
    let mut prj = crate::model::Project::default();
    prj.symbols.push(sym("user:a", "A", "L"));
    let mut own = crate::model::standards::Library::default();
    own.symbol.push(UserSymbol { retired: true, ..sym("user:a", "A", "L") });
    own.symbol.push(UserSymbol { retired: true, ..sym("coil", "Coil", "L") });
    prj.standards.libraries.insert("acme".into(), own);
    assert!(crate::symlib::retired_keys(&prj).is_empty(), "a standard not in the list draws nothing");
    prj.standards.order = vec!["acme".into()];
    assert_eq!(crate::symlib::retired_keys(&prj), ["user:a", "coil"].into());
}

#[test]
fn a_retired_channel_of_a_card_is_not_the_next_one_to_place() {
    let mut prj = crate::model::Project::default();
    for i in 0..2 {
        let channel = crate::symbols::PlcChannel { family: "F".into(), input: true, index: i, designation: String::new(), address: String::new(), function_text: String::new(), analog: None, digital_terminal: None };
        prj.symbols.push(UserSymbol { func: Func::Plc, plc_channel: Some(channel), ..sym(&format!("user:c{i}"), "C", "L") });
    }
    assert_eq!(prj.next_picker_symbol("user:c1"), Some("user:c0"));
    prj.symbols[0].retired = true;
    assert_eq!(prj.next_picker_symbol("user:c1"), Some("user:c1"));
}
