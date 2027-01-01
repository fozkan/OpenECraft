use super::*;

fn list(changes: &[(&str, &str)]) -> Manufacturers {
    let mut m = Manufacturers::default();
    for (code, name) in changes {
        let old = m.name(code).is_some().then_some(*code);
        m.set(old, code, name).unwrap();
    }
    m
}

#[test]
fn without_changes_it_is_the_built_in_table() {
    let m = Manufacturers::default();
    assert!(m.is_built_in() && m.entries().eq(MANUFACTURERS.iter().copied()));
    assert_eq!((m.name("sie"), m.known("SIE"), m.code("Eaton"), m.shown("SIE"), m.shown("ACME")), (Some("Siemens"), Some("Siemens"), Some("MOE"), "Siemens", "ACME"));
}

#[test]
fn an_added_entry_is_known_by_both_names() {
    let m = list(&[("ACME", "Acme Controls")]);
    assert_eq!((m.shown("acme"), m.shown(" ACME ")), ("Acme Controls", "Acme Controls"));
    assert_eq!((m.code("ACME-CONTROLS"), m.known("acme"), m.other("acme controls")), (Some("ACME"), Some("Acme Controls"), Some("ACME")));
    assert_eq!(m.entries().count(), MANUFACTURERS.len() + 1);
}

#[test]
fn an_entry_needs_both_names_and_a_short_name_of_its_own() {
    let mut m = list(&[("Äcm", "Acme")]);
    assert_eq!(m.set(None, "  ", "Acme"), Err(Refused::NoCode));
    assert_eq!(m.set(None, "X", " "), Err(Refused::NoName));
    assert_eq!(m.set(None, " sie ", "Other"), Err(Refused::Taken("Siemens".into())));
    assert_eq!(m.set(None, "äCM", "Other"), Err(Refused::Taken("Acme".into())));
    assert_eq!(m.set(Some("Äcm"), "SIE", "Other"), Err(Refused::Taken("Siemens".into())));
    assert_eq!(m, list(&[("Äcm", "Acme")]), "a refused entry changes nothing");
    // Its own short name written differently, and the spaces around the texts go.
    m.set(Some("Äcm"), " ÄCM ", " Acme Ltd ").unwrap();
    assert_eq!((m.name("äcm"), m.changes.len()), (Some("Acme Ltd"), 1));
}

#[test]
fn a_renamed_entry_still_means_the_parts_with_the_built_in_name() {
    let m = list(&[("SIE", "Siemens AG"), ("SE", "Schneider Electric SE")]);
    for text in ["SIE", "Siemens", "siemens", "Siemens AG"] {
        assert_eq!((m.shown(text), m.code(text), m.known(text)), ("Siemens AG", Some("SIE"), Some("Siemens AG")), "{text}");
    }
    assert_eq!(m.known("Schneider"), Some("Schneider Electric SE"), "another spelling");
}

#[test]
fn a_short_name_given_to_another_manufacturer_no_longer_means_the_built_in_one() {
    let m = list(&[("SE", "Sample Cables")]);
    assert_eq!((m.shown("SE"), m.shown("Schneider Electric")), ("Sample Cables", "Schneider Electric"));
    assert_eq!((m.code("Schneider Electric"), m.code("Schneider"), m.other("Schneider Electric")), (None, None, None));
}

#[test]
fn a_removed_entry_is_not_known_and_comes_back_when_it_is_added() {
    let mut m = list(&[("ACME", "Acme")]);
    m.remove("acme");
    assert!(m.is_built_in(), "nothing is left of an entry of the user");
    m.remove("sie");
    assert_eq!((m.shown("SIE"), m.known("SIE"), m.code("Siemens"), m.other("Siemens")), ("SIE", None, None, None));
    assert!(m.entries().all(|(c, _)| c != "SIE"));
    m.set(None, "SIE", "Siemens").unwrap();
    assert!(m.is_built_in(), "as the built-in entry: no change to store");
}

#[test]
fn only_the_changes_are_stored() {
    let mut m = list(&[("ACME", "Acme"), ("SIE", "Siemens AG")]);
    m.remove("GE");
    let json = serde_json::to_string(&m).unwrap();
    assert_eq!(json, r#"{"ACME":"Acme","GE":null,"SIE":"Siemens AG"}"#);
    assert_eq!(serde_json::from_str::<Manufacturers>(&json).unwrap(), m);
    // A file edited by hand.
    let m: Manufacturers = serde_json::from_str(r#"{" ACME ":" Acme ","":"X","Y":" ","acme":"Acme 2"}"#).unwrap();
    assert_eq!(m, list(&[("acme", "Acme 2")]));
}

#[test]
fn changes_of_two_editors_are_both_kept() {
    let before = list(&[("A1", "One"), ("A2", "Two")]);
    let (mut mine, mut theirs) = (before.clone(), before.clone());
    mine.set(None, "B1", "Mine").unwrap();
    mine.remove("A1");
    mine.set(Some("A2"), "a2", "Two").unwrap();
    theirs.set(None, "B2", "Theirs").unwrap();
    theirs.take_changes(&before, &mine);
    assert_eq!(theirs, list(&[("B1", "Mine"), ("B2", "Theirs"), ("a2", "Two")]));
    theirs.take_changes(&mine, &Manufacturers::default());
    assert_eq!(theirs, list(&[("B2", "Theirs")]));
}

#[test]
fn a_change_sent_to_a_server_holds_only_what_changed() {
    use crate::api::ManufacturersChange;
    let before = list(&[("ACME", "Acme"), ("OLD", "Old Ltd"), ("SIE", "Siemens AG")]);
    let mut after = before.clone();
    after.remove("OLD");
    after.set(Some("SIE"), "SIE", "Siemens").unwrap();
    after.set(None, "NEW", "New Ltd").unwrap();
    let sent = ManufacturersChange::new(&before, &after);
    assert_eq!(serde_json::to_value(&sent).unwrap(), serde_json::json!({ "before": { "OLD": "Old Ltd", "SIE": "Siemens AG" }, "after": { "NEW": "New Ltd" } }));
    // Another user added an entry meanwhile: it stays.
    let mut server = before;
    server.set(None, "ELSE", "Someone Else").unwrap();
    server.take_changes(&sent.before, &sent.after);
    assert_eq!(server, list(&[("ACME", "Acme"), ("NEW", "New Ltd"), ("ELSE", "Someone Else")]));
}

#[test]
fn a_server_keeps_no_endless_list() {
    let many = |n: usize| Manufacturers::from((0..n).map(|i| (format!("M{i}"), Some(format!("Maker {i}")))).collect::<Changes>());
    assert!(many(MAX_CHANGES).storable() && !many(MAX_CHANGES + 1).storable());
    assert!(list(&[("A1", &"x".repeat(MAX_NAME))]).storable());
    assert!(!list(&[("A1", &"x".repeat(MAX_NAME + 1))]).storable() && !list(&[(&"x".repeat(MAX_NAME + 1), "A")]).storable());
    assert!(!list(&[("A1", "two\nlines")]).storable());
}
