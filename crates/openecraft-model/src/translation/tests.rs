use super::*;
use crate::model::properties::{ObjectClass, PropDef};
use crate::model::{Page, PageKind, SymbolInst};

fn project() -> Project {
    let mut prj = Project { pages: Default::default(), ..Project::default() };
    prj.languages.targets = vec!["de".into(), "fr".into()];
    let mut pg = Page::new(7, "1", "Motor", PageKind::Schematic);
    pg.symbols.push(SymbolInst { id: 3, function_text: "Motor\nPump 1".into(), ..Default::default() });
    pg.symbols[0].values.insert("user.note".into(), "Keep dry".into());
    pg.symbols[0].values.insert("user.code".into(), "AB".into());
    prj.pages.push(pg);
    prj.property_db.properties.push(PropDef { key: "user.note".into(), name: "Note".into(), class: ObjectClass::Function, translate: true, ..Default::default() });
    prj.property_db.properties.push(PropDef { key: "user.code".into(), name: "Code".into(), class: ObjectClass::Function, ..Default::default() });
    set(&mut prj, "Motor", "de", "Motor");
    prj
}

#[test]
fn the_missing_words_of_each_language_are_the_lines_without_a_translation_with_their_places() {
    let prj = project();
    let de = missing_words(&prj, "de");
    assert_eq!(de.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["Keep dry", "Pump 1"], "Motor has a German translation, a value without the Translate flag is no text");
    assert_eq!(de[0].places, [Place { kind: "symbol", page: Some(7), object: "3".into(), field: "user.note".into() }]);
    let fr = missing_words(&prj, "fr");
    let motor = fr.iter().find(|m| m.text == "Motor").unwrap();
    assert_eq!(motor.places.iter().map(|p| (p.kind, p.field.as_str())).collect::<Vec<_>>(), [("page", "description"), ("symbol", "function_text")]);
    assert!(missing_words(&prj, "en").is_empty(), "the source language misses nothing");
    assert_eq!(missing(&prj, "fr"), fr.iter().map(|m| m.text.clone()).collect::<Vec<_>>());
}

#[test]
fn the_texts_of_the_structure_identifiers_are_translated_like_the_others() {
    use crate::structure::Aspect;
    let mut prj = project();
    prj.structures.define(Aspect::Function, "A1", "Conveyor");
    prj.structures.set_supplement(Aspect::Function, "A1", "First floor");
    prj.structures.define_code("document", "EFS", "Circuit diagrams", None);
    prj.structures.code_mut("document", "EFS").unwrap().supplement = "All circuits".into();
    let de = missing_words(&prj, "de");
    let at = |text: &str| de.iter().find(|m| m.text == text).unwrap().places.iter().map(|p| (p.kind, p.object.clone(), p.field.clone())).collect::<Vec<_>>();
    assert_eq!(at("Conveyor"), [("identifier", "=A1".to_string(), "description".to_string())]);
    assert_eq!(at("First floor"), [("identifier", "=A1".to_string(), "supplement".to_string())]);
    assert_eq!(at("Circuit diagrams"), [("identifier", "EFS".to_string(), "description".to_string())]);
    assert_eq!(at("All circuits"), [("identifier", "EFS".to_string(), "supplement".to_string())]);
    set(&mut prj, "Conveyor", "de", "Förderer");
    with_language(&prj, "de", |p| assert_eq!(p.structures.description(Aspect::Function, "A1"), "Förderer"));
    assert_eq!(prj.structures.description(Aspect::Function, "A1"), "Conveyor");
}

#[test]
fn the_missing_words_follow_an_edit_of_a_text_and_of_the_dictionary() {
    let mut prj = project();
    prj.pages[0].symbols[0].function_text = "Motor\nPump 2".into();
    assert!(missing_words(&prj, "de").iter().any(|m| m.text == "Pump 2"));
    assert!(!missing_words(&prj, "de").iter().any(|m| m.text == "Pump 1"));
    set(&mut prj, "Pump 2", "de", "Pumpe 2");
    assert!(!missing_words(&prj, "de").iter().any(|m| m.text == "Pump 2"));
}

#[test]
fn a_value_with_the_translate_flag_is_put_out_in_the_language() {
    let mut prj = project();
    set(&mut prj, "Keep dry", "de", "Trocken halten");
    assert_eq!(translated(&prj, "de").pages[0].symbols[0].values["user.note"], "Trocken halten");
    assert_eq!(translated(&prj, "de").pages[0].symbols[0].values["user.code"], "AB");
}

#[test]
fn the_missing_words_name_what_the_system_dictionary_has_and_take_system_copies_it() {
    let system = dictionary_from_csv("en\tde_DE\tfr_FR\nPump 1\tPumpe 1\t\nKeep dry\t\tGarder au sec\n").unwrap();
    assert_eq!(system["Pump 1"]["de-de"], "Pumpe 1", "codes with a region are read as such");
    let mut prj = project();
    with_system_dictionary(system.clone(), || {
        let de = missing_words(&prj, "de");
        assert_eq!(de.iter().map(|m| (m.text.as_str(), m.system.as_deref())).collect::<Vec<_>>(), [("Keep dry", None), ("Pump 1", Some("Pumpe 1"))], "a line stays missing until the project has it");
        assert_eq!(take_system(&mut prj), 2, "Pump 1 into German, Keep dry into French");
        assert_eq!(missing(&prj, "de"), ["Keep dry"]);
        assert_eq!(prj.languages.lookup("Keep dry", "fr").as_deref(), Some("Garder au sec"));
    });
    assert!(missing_words(&prj, "de")[0].system.is_none(), "without the dictionary installed there is none");
    assert_eq!(dictionary_from_csv(&dictionary_to_csv(&system, "en")).unwrap(), system);
}

#[test]
fn the_system_dictionary_keeps_the_language_of_its_lines_and_serves_only_that_source() {
    let system = dictionary_from_csv("de;en;fr\nGift;Poison;Poison\nMotor;Motor;Moteur\n").unwrap();
    assert_eq!(system["Gift"]["de"], "Gift", "the language of the first column stays with the line");
    assert!(dictionary_to_csv(&system, "source").starts_with("source;de;en;fr\n"), "and in the file");
    assert_eq!(suggestion(&system, "Gift", "en", "fr"), None, "an English line spelt like a German one");
    assert_eq!(suggestion(&system, "Gift", "de", "fr").as_deref(), Some("Poison"));
    assert_eq!(suggestion(&system, "Motor", "en", "fr").as_deref(), Some("Moteur"), "the line is English too");
    let unnamed = dictionary_from_csv("source;fr\nGift;Cadeau\n").unwrap();
    assert_eq!(suggestion(&unnamed, "Gift", "en", "fr").as_deref(), Some("Cadeau"), "a file without the language of its lines serves every one");
    let mut dict = Dictionary::new();
    assert_eq!(merge(&mut dict, system), Ok(2), "lines, not columns");
    assert_eq!(merge(&mut dict, dictionary_from_csv("en;de\nPump;\n").unwrap()), Ok(0));
    assert!(!dict.contains_key("Pump"), "a line without a translation is left out");
}

#[test]
fn a_fill_takes_only_missing_lines_marks_them_machine_made_and_a_person_clears_the_mark() {
    let mut prj = project();
    set(&mut prj, "Motor", "de", "Motor");
    let made = BTreeMap::from([("Motor".to_string(), "Maschine".to_string()), ("Pump 1".to_string(), "Pumpe 1".to_string()), ("Keep dry".to_string(), " ".to_string())]);
    assert_eq!(fill(&mut prj, "de", &made), (1, 2), "a translation of a person and an empty one are skipped");
    assert_eq!(prj.languages.lookup("Motor", "de").as_deref(), Some("Motor"));
    assert!(prj.languages.is_machine("Pump 1", "de") && !prj.languages.is_machine("Motor", "de"));
    let json = serde_json::to_value(&prj.languages).unwrap();
    assert_eq!(json["machine"], serde_json::json!({ "Pump 1": ["de"] }));
    assert_eq!(serde_json::from_value::<Languages>(json).unwrap(), prj.languages);
    set(&mut prj, "Pump 1", "de", "Pumpe 1");
    assert!(prj.languages.machine.is_empty(), "set again by a person");
    assert!(serde_json::to_value(&prj.languages).unwrap().get("machine").is_none(), "left out of the file when empty");
    fill(&mut prj, "fr", &BTreeMap::from([("Gone".to_string(), "Parti".to_string())]));
    remove_unused(&mut prj);
    assert!(prj.languages.machine.is_empty(), "the mark goes with its entry");
}

#[test]
fn suggestions_match_the_typed_text_in_both_dictionaries_beginnings_first() {
    let mut prj = project();
    set(&mut prj, "Main motor", "fr", "Moteur principal");
    set(&mut prj, "Pump 1", "de", "Pumpe 1");
    prj.languages.dictionary.insert("Motor brake".into(), BTreeMap::new());
    let system = dictionary_from_csv("en;de;fr;es\nMotor;Motor;Moteur;Motor\nMotor cover;Motorhaube;;\nValve;Ventil;Vanne;\n").unwrap();
    with_system_dictionary(system, || {
        let all = suggestions(&prj, " MOT", 10);
        let texts: Vec<&str> = all.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["Motor", "Motor cover", "Main motor"], "beginnings first, case ignored; a line without a translation is none");
        assert_eq!(all[0].translations, BTreeMap::from([("de".into(), "Motor".into()), ("fr".into(), "Moteur".into())]), "the project's German, the system's French, no Spanish target");
        assert!(!all[0].system && all[1].system && !all[2].system);
        assert_eq!(suggestions(&prj, "mot", 2).len(), 2, "the limit");
        assert!(suggestions(&prj, "  ", 10).is_empty());
        let mut taken = prj.languages.clone();
        assert_eq!(take(&mut taken, &all[0]), 1, "only the French one is new");
        assert_eq!(taken.lookup("Motor", "fr").as_deref(), Some("Moteur"));
        assert_eq!(take(&mut taken, &all[0]), 0);
    });
}

#[test]
fn a_longer_typed_text_is_matched_among_the_lines_the_shorter_one_found() {
    let mut prj = project();
    set(&mut prj, "Main motor", "de", "Hauptmotor");
    set(&mut prj, "Pump 1", "de", "Pumpe 1");
    let system = dictionary_from_csv("en;de\nMotor cover;Motorhaube\nValve;Ventil\n").unwrap();
    with_system_dictionary(system, || {
        let (all, lines) = suggestions_within(&prj, "mo", 10, None);
        assert_eq!(lines, ["Main motor", "Motor", "Motor cover"], "the lines of both dictionaries that match, without the others");
        assert_eq!(all, suggestions(&prj, "mo", 10));
        let (narrow, fewer) = suggestions_within(&prj, "motor c", 10, Some(lines.as_slice()));
        assert_eq!(narrow, suggestions(&prj, "motor c", 10), "the same as a search of the whole dictionaries");
        assert_eq!(fewer, ["Motor cover"]);
        assert!(suggestions_within(&prj, "pump", 10, Some(lines.as_slice())).0.is_empty(), "only the lines given are read");
    });
}

/// A project with the function texts `lines`, German and French as its targets.
fn texts(lines: &str) -> Project {
    let mut prj = Project { pages: vec![Page::new(7, "1", "", PageKind::Schematic)].into(), ..Project::default() };
    prj.languages.targets = vec!["de".into(), "fr".into()];
    prj.pages[0].symbols.push(SymbolInst { id: 3, function_text: lines.into(), ..Default::default() });
    prj
}

#[test]
fn one_entry_with_a_placeholder_translates_every_numbered_text_and_none_of_them_is_missing() {
    let mut prj = texts("Motor 1\nMotor 40\nMotor A");
    set(&mut prj, "Motor %0", "de", "Antrieb %0");
    assert_eq!(translated(&prj, "de").pages[0].symbols[0].function_text, "Antrieb 1\nAntrieb 40\nMotor A");
    assert_eq!(missing(&prj, "de"), ["Motor A"]);
    assert_eq!(missing_words(&prj, "de").len(), 1);
    assert_eq!(missing(&prj, "fr"), ["Motor %0", "Motor A"]);
    assert_eq!(collect(&mut prj), 1, "Motor %0 is there already");
    prj.languages.dictionary.retain(|line, _| line == "Motor %0");
    set(&mut prj, "Motor %0", "fr", "Moteur %0");
    assert_eq!(collect(&mut prj), 1, "only Motor A needs an entry");
    set(&mut prj, "Pump %0", "de", "Pumpe %0");
    assert_eq!(remove_unused(&mut prj), 1);
    assert_eq!(prj.languages.dictionary.keys().collect::<Vec<_>>(), ["Motor %0", "Motor A"]);
    let mut other = texts("Motor 1");
    from_csv(&mut other, &to_csv(&prj)).unwrap();
    assert_eq!(other.languages.dictionary["Motor %0"], prj.languages.dictionary["Motor %0"]);
}

#[test]
fn a_csv_with_a_placeholder_its_line_lacks_is_refused_whole_but_one_of_today_is_read() {
    let mut prj = texts("Motor 1");
    let before = prj.languages.clone();
    let e = from_csv(&mut prj, "en;es\nPump;Bomba\nMotor %0;Motor %1\n").unwrap_err();
    assert!(e.contains("%1") && e.contains("Motor %0"), "{e}");
    assert_eq!(prj.languages, before);
    prj.languages.dictionary.insert("Load".into(), BTreeMap::from([("de".to_string(), "Last 100 %5".to_string())]));
    let csv = to_csv(&prj);
    assert_eq!(from_csv(&mut prj, &csv), Ok(1), "what the project has already is not refused");
    let mut system = dictionary_from_csv("en;de\nLoad;Last %5\nMotor %0;Motor %1\n").unwrap();
    assert_eq!(system.len(), 2, "the file of the system dictionary is read as it is");
    assert_eq!(suggestion(&system, "Load", "en", "de"), None);
    assert_eq!(suggestion(&system, "Motor 1", "en", "de"), None);
    let old = system.clone();
    assert!(merge(&mut system, dictionary_from_csv("en;de\nPump;Pumpe\nFan;L\u{fc}fter %0\n").unwrap()).is_err());
    assert_eq!(system, old);
}

#[test]
fn a_machine_fill_skips_a_placeholder_the_line_lacks_and_marks_the_entry_with_one() {
    let mut prj = texts("Motor 1\nPump 1");
    let made = BTreeMap::from([("Motor %0".to_string(), "Antrieb %0".to_string()), ("Pump 1".to_string(), "Pumpe %0".to_string())]);
    assert_eq!(fill(&mut prj, "de", &made), (1, 1));
    assert!(prj.languages.is_machine("Motor %0", "de"));
    assert_eq!(fill(&mut prj, "de", &BTreeMap::from([("Motor 1".to_string(), "x".to_string())])), (0, 1), "it has a translation");
    remove_unused(&mut prj);
    assert!(prj.languages.is_machine("Motor %0", "de"), "the mark stays with the entry in use");
    set(&mut prj, "Motor %0", "de", "Antrieb %0");
    assert!(prj.languages.machine.is_empty());
}

#[test]
fn the_system_dictionary_gives_its_entry_with_placeholders_once() {
    let mut prj = texts("Motor 1\nMotor 2\n1.3kw");
    prj.languages.targets = vec!["de".into()];
    let system = dictionary_from_csv("en;de-de\nMotor %0;Antrieb %0\n%0.%1kw;%0,%1 kW\n").unwrap();
    with_system_dictionary(system, || {
        let words: Vec<_> = missing_words(&prj, "de").into_iter().map(|m| m.system.unwrap()).collect();
        assert_eq!(words, ["1,3 kW", "Antrieb %0"]);
        assert!(suggestions(&prj, "mot", 10).is_empty(), "an entry with placeholders is no text for a project");
        let typed = suggestions(&prj, "Motor 3", 10);
        assert_eq!(typed, [Suggestion { text: "Motor 3".into(), translations: BTreeMap::from([("de".to_string(), "Antrieb 3".to_string())]), system: true }]);
        let mut taken = prj.languages.clone();
        assert_eq!(take(&mut taken, &typed[0]), 1);
        assert_eq!(taken.dictionary.keys().collect::<Vec<_>>(), ["Motor %0"]);
        assert_eq!(take_system(&mut prj), 2);
    });
    assert_eq!(prj.languages.dictionary.keys().collect::<Vec<_>>(), ["%0.%1kw", "Motor %0"]);
    assert!(missing(&prj, "de").is_empty());
}

#[test]
fn an_entry_with_a_placeholder_is_told_from_a_literal_one() {
    for line in ["Motor 1", "Load 50 %", "Load %05", "Load %100"] {
        assert!(!placeholders::has(line), "{line}");
    }
    // Also an entry of an older version that has "%0" as plain text.
    for line in ["Motor %0", "Load 100%0"] {
        assert!(placeholders::has(line), "{line}");
    }
}

#[test]
fn a_text_that_is_not_translated_stays_as_it_is_and_is_nowhere_asked_for() {
    let mut prj = texts("OEC-5\n  Siemens \nMotor");
    set(&mut prj, "Siemens", "de", "Falsch");
    assert_eq!(missing(&prj, "de"), ["Motor", "OEC-5"]);
    assert_eq!(prj.languages.add_keep("OEC-%0\n Siemens \n\n"), 2);
    assert_eq!(prj.languages.add_keep("Siemens"), 0, "it is on the list");
    set(&mut prj, "OEC-%0", "fr", "Faux %0");
    for lang in ["de", "fr"] {
        assert_eq!(translated(&prj, lang).pages[0].symbols[0].function_text, "OEC-5\n  Siemens \nMotor", "the list beats the dictionary");
        assert_eq!(missing(&prj, lang), ["Motor"]);
        assert_eq!(missing_words(&prj, lang).len(), 1);
    }
    assert_eq!(fill(&mut prj, "de", &BTreeMap::from([("OEC-5".to_string(), "x".to_string())])), (0, 1), "a machine is not asked");
    assert_eq!(collect(&mut prj), 1, "Motor");
    assert_eq!(to_csv(&prj), "en;de;fr\nMotor;;\n", "a translator does not get them");
    assert!(suggestions(&prj, "sie", 10).is_empty());
    let system = dictionary_from_csv("en;de\nOEC-5;x\nMotor;Antrieb\n").unwrap();
    with_system_dictionary(system, || assert_eq!(take_system(&mut prj.clone()), 1));
    assert_eq!(remove_unused(&mut prj), 0, "their entries stay");
    assert_eq!(prj.languages.remove_keep("OEC-5"), 0, "the entry is OEC-%0");
    assert_eq!(prj.languages.remove_keep("Siemens\nOEC-%0"), 2);
    assert_eq!(translated(&prj, "de").pages[0].symbols[0].function_text, "OEC-5\n  Falsch\nMotor", "the translation counts again");
    assert_eq!(missing(&prj, "de"), ["Motor", "OEC-5"]);
}

#[test]
fn the_list_of_texts_that_are_not_translated_is_left_out_of_the_file_when_empty() {
    let mut langs = texts("Siemens").languages;
    assert!(serde_json::to_value(&langs).unwrap().get("keep").is_none());
    langs.add_keep("Siemens");
    let json = serde_json::to_value(&langs).unwrap();
    assert_eq!(json["keep"], serde_json::json!({ "Siemens": {} }));
    assert_eq!(serde_json::from_value::<Languages>(json).unwrap(), langs);
}

#[test]
fn texts_that_differ_only_in_their_numbers_are_one_line_to_translate_with_all_their_places() {
    let mut prj = texts("");
    prj.pages[0].symbols = (1..=40).map(|n| SymbolInst { id: n, function_text: format!("Motor {n}"), ..Default::default() }).collect();
    prj.pages[0].description = "24 V DC\n7".into();
    let de = missing_words(&prj, "de");
    assert_eq!(de.iter().map(|m| (m.text.as_str(), m.places.len())).collect::<Vec<_>>(), [("24 V DC", 1), ("Motor %0", 40)], "a text alone is no pattern, digits are no word");
    assert_eq!(missing(&prj, "de"), ["24 V DC", "Motor %0"]);
    assert_eq!(missing_counts(&prj), [("de".to_string(), 2), ("fr".to_string(), 2)]);
    set(&mut prj, &de[1].text, "de", "Antrieb %0");
    assert_eq!(prj.languages.dictionary.keys().collect::<Vec<_>>(), ["Motor %0"]);
    assert_eq!(missing(&prj, "de"), ["24 V DC"]);
    assert_eq!(translated(&prj, "de").pages[0].symbols[39].function_text, "Antrieb 40");
}

#[test]
fn a_group_needs_two_different_texts_of_the_project_that_are_translated() {
    let mut prj = texts("Motor 1\nMotor 1\n1.3kw\n10.5kw");
    assert_eq!(missing(&prj, "de"), ["%0.%1kw", "Motor 1"]);
    prj = texts("Motor 1\nMotor 2\nMotor 3");
    set(&mut prj, "Motor 1", "de", "Hauptantrieb 1");
    set(&mut prj, "Motor 2", "de", "Antrieb 2");
    assert_eq!(missing(&prj, "de"), ["Motor %0"], "the translated ones count too: the line is the same in every language");
    assert_eq!(missing(&prj, "fr"), ["Motor %0"]);
    set(&mut prj, "Motor %0", "de", "Antrieb %0");
    assert_eq!(translated(&prj, "de").pages[0].symbols[0].function_text, "Hauptantrieb 1\nAntrieb 2\nAntrieb 3");
    prj = texts("Motor 1\nMotor 2");
    prj.languages.add_keep("Motor 1");
    assert_eq!(missing(&prj, "de"), ["Motor 2"], "a text that is not translated is none");
}

#[test]
fn collect_makes_one_entry_of_a_group_that_a_csv_brings_back_translated() {
    let mut prj = texts("Motor 1\nMotor 2\nMotor 3\nPump 1");
    prj.languages.dictionary.insert("Motor 1".into(), BTreeMap::new());
    set(&mut prj, "Motor 2", "de", "Antrieb 2");
    assert_eq!(collect(&mut prj), 2);
    assert_eq!(to_csv(&prj), "en;de;fr\nMotor %0;;\nMotor 2;Antrieb 2;\nPump 1;;\n", "the empty entry of Motor 1 is replaced, a translation stays");
    assert_eq!(collect(&mut prj), 0);
    from_csv(&mut prj, "en;de;fr\nMotor %0;Antrieb %0;Moteur %0\nPump 1;Pumpe 1;Pompe 1\n").unwrap();
    assert_eq!(missing_counts(&prj), [("de".to_string(), 0), ("fr".to_string(), 0)]);
    assert_eq!(remove_unused(&mut prj), 0);
}

#[test]
fn a_machine_that_loses_the_number_of_a_group_is_not_taken() {
    let mut prj = texts("Motor 1\nMotor 2");
    assert_eq!(fill(&mut prj, "de", &BTreeMap::from([("Motor %0".to_string(), "Antrieb % 0".to_string())])), (0, 1));
    assert_eq!(fill(&mut prj, "de", &BTreeMap::from([("Motor %0".to_string(), "Antrieb %0".to_string())])), (1, 0));
    assert!(missing(&prj, "de").is_empty() && prj.languages.is_machine("Motor %0", "de"));
}

#[test]
fn the_system_dictionary_gives_the_numbers_of_a_group_it_has() {
    let mut prj = texts("Motor 1\nMotor 2\nMotor 3");
    let system = dictionary_from_csv("en;de\nMotor 1;Hauptantrieb\n").unwrap();
    with_system_dictionary(system, || {
        assert_eq!(missing_words(&prj, "de")[0].system, None, "what it has for one number is none for all");
        assert_eq!(take_system(&mut prj), 1);
    });
    assert_eq!(prj.languages.lookup("Motor 1", "de").as_deref(), Some("Hauptantrieb"));
    assert_eq!(missing_words(&prj, "de")[0].places.len(), 2);
}

fn with_display(display: &[&str]) -> Languages {
    let mut langs = Languages { targets: vec!["de".into(), "fr".into()], display: display.iter().map(|l| l.to_string()).collect(), ..Default::default() };
    langs.set("Pump", "de", "Pumpe");
    langs.set("Pump", "fr", "Pompe");
    langs.set("Motor", "de", "Motor");
    langs.set("Fan", "fr", "Ventilateur");
    langs
}

#[test]
fn a_text_is_shown_in_the_display_languages_in_their_order() {
    assert_eq!(with_display(&[]).shown("Pump"), "Pump", "without display languages in the source language");
    assert_eq!(with_display(&["de", "fr"]).shown("Pump"), "Pumpe\nPompe");
    assert_eq!(with_display(&["fr", "en", "de"]).shown("Pump"), "Pompe\nPump\nPumpe");
    assert_eq!(with_display(&["de"]).shown("Pump"), "Pumpe");
}

#[test]
fn a_missing_translation_is_the_source_text_and_equal_texts_are_shown_once() {
    let langs = with_display(&["de", "en", "fr"]);
    assert_eq!(langs.shown("Motor"), "Motor", "the same word in every language");
    assert_eq!(langs.shown("Fan"), "Fan\nVentilateur", "no German translation: the source text stands for it, once");
    assert_eq!(langs.shown("Valve"), "Valve");
    assert_eq!(langs.shown(""), "");
}

#[test]
fn with_a_separator_each_line_has_its_languages_beside_it() {
    let langs = Languages { separator: " | ".into(), ..with_display(&["de", "fr"]) };
    assert_eq!(langs.shown("Pump\nMotor\nFan"), "Pumpe | Pompe\nMotor\nFan | Ventilateur");
    assert_eq!(with_display(&["de", "fr"]).shown("Pump\nFan"), "Pumpe\nFan\nPompe\nVentilateur", "one below the other whole texts are");
    assert_eq!(with_display(&["de", "fr"]).one_line(&|l| langs.translate("Pump", l)), "Pumpe / Pompe");
}

#[test]
fn a_text_limited_to_a_language_follows_a_variable_one() {
    let langs = with_display(&["fr", "de"]);
    let shown = |langs: &Languages, code: &str| langs.compose(&PropLanguages::One(code.into()), &|l| langs.translate("Pump", l));
    assert_eq!(shown(&langs, "de"), "Pumpe");
    assert_eq!(shown(&langs, "display1"), "Pompe");
    assert_eq!(shown(&langs, "display2"), "Pumpe");
    assert_eq!(shown(&langs, "display3"), "", "the project has two");
    assert_eq!(shown(&with_display(&[]), "display2"), "Pump", "without display languages the source language");
    let ui = openecraft_i18n::chosen_lang().code();
    assert_eq!(shown(&langs, DIALOG), langs.translate("Pump", ui), "the language of the user interface");
    // A text inside a limited one has its language.
    assert_eq!(langs.compose(&PropLanguages::One("de".into()), &|_| langs.shown("Pump")), "Pumpe");
}

#[test]
fn output_in_a_chosen_language_shows_that_one_alone_but_for_the_texts_limited_to_another() {
    let mut prj = project();
    prj.languages = with_display(&["de", "fr"]);
    let text = |id, languages| crate::model::TextItem { id, text: "Pump".into(), languages, ..Default::default() };
    prj.pages[0].texts = vec![text(20, PropLanguages::Source), text(21, PropLanguages::One("fr".into())), text(22, PropLanguages::One("display2".into()))];
    let de = translated(&prj, "de");
    assert!(de.languages.display.is_empty());
    let shown = |prj: &Project, i: usize| { let t = &prj.pages[0].texts[i]; prj.languages.compose(&t.languages, &|l| prj.languages.translate(&t.text, l)) };
    assert_eq!([shown(&de, 0), shown(&de, 1), shown(&de, 2)], ["Pumpe", "Pompe", "Pumpe"]);
    assert_eq!(shown(&translated(&prj, "en"), 0), "Pump", "the source language alone too");
}

#[test]
fn a_project_without_display_languages_is_saved_as_before() {
    let mut prj = project();
    prj.pages[0].texts.push(crate::model::TextItem { id: 20, text: "Pump".into(), ..Default::default() });
    let langs = serde_json::to_value(&prj.languages).unwrap();
    assert!(langs.get("display").is_none() && langs.get("separator").is_none());
    assert!(serde_json::to_value(&prj.pages[0].texts[0]).unwrap().get("languages").is_none());
    prj.languages.display = vec!["de".into(), "en".into()];
    prj.languages.targets.clear();
    prj.languages.retain_display();
    assert_eq!(prj.languages.display, ["en"], "a language the project no longer has is not shown");
}

#[test]
fn a_placed_property_limited_to_a_language_keeps_it_in_output_in_another() {
    let mut prj = project();
    prj.languages = with_display(&[]);
    prj.pages[0].symbols[0].function_text = "Pump\n  Fan".into();
    let shown = |prj: &Project, languages| {
        let pp = crate::model::PlacedProp { key: "function.function_text".into(), format: crate::model::PropFormat { languages, ..Default::default() }, ..Default::default() };
        crate::props::text(prj, 0, &prj.pages[0].symbols[0], &pp)
    };
    let de = translated(&prj, "de");
    assert_eq!(shown(&de, PropLanguages::One("fr".into())), "Pompe\n  Ventilateur");
    assert_eq!(shown(&de, PropLanguages::One("en".into())), "Pump\n  Fan");
    assert_eq!(shown(&de, PropLanguages::One("display1".into())), "Pumpe\n  Fan", "a display language is the one of the output");
    assert_eq!(shown(&de, PropLanguages::Source), "Pumpe\n  Fan");
    assert!(serde_json::to_value(&de.languages).unwrap().get("origin").is_none());
}

/// Roadmap 4.4: an output in another language takes the texts the parts have in it.
#[test]
fn the_parts_of_a_translated_project_show_their_own_texts() {
    use crate::parts::Part;
    let part = |number: &str, texts: &[(&str, &str)]| Part { number: number.into(), description: "Contactor".into(), descriptions: texts.iter().map(|(l, t)| (l.to_string(), t.to_string())).collect(), ..Default::default() };
    let mut prj = Project::default();
    prj.languages.source = "de".into();
    prj.parts = vec![part("A", &[("de", "Schütz"), ("fr", "Contacteur")]), part("B", &[("de", "Schütz")]), part("C", &[])];
    let shown = |prj: &Project| ["A", "B", "C"].map(|n| crate::parts::shown_part(prj, n).unwrap().description.clone());
    assert_eq!(shown(&prj), ["Schütz", "Schütz", "Contactor"]);
    assert_eq!(shown(&translated(&prj, "fr")), ["Contacteur", "Schütz", "Contactor"], "without one that of the source language");
}

/// F22.3 with roadmap 4.4: the display languages show the texts of the part itself, before those of the dictionary.
#[test]
fn a_part_text_at_a_symbol_is_the_one_the_part_has_in_each_display_language() {
    use crate::parts::Part;
    let texts = |t: &[(&str, &str)]| t.iter().map(|(l, t)| (l.to_string(), t.to_string())).collect();
    let mut prj = project();
    prj.languages = with_display(&["de", "fr", "en"]);
    prj.languages.set("Motor", "de", "WRONG");
    // The German text is a source line of the dictionary too.
    prj.parts = vec![Part { number: "A".into(), description: "Drive".into(), descriptions: texts(&[("de", "Motor"), ("fr", "Moteur")]), note: "Fan".into(), ..Default::default() }];
    prj.pages[0].symbols[0].tag = "-M1".into();
    prj.devices.entry("-M1".into()).or_default().parts = vec![crate::model::PartRef { number: "A".into(), count: 1, ..Default::default() }];
    let shown = |prj: &Project, key: &str, languages| {
        let pp = crate::model::PlacedProp { key: key.into(), format: crate::model::PropFormat { languages, ..Default::default() }, ..Default::default() };
        crate::props::text(prj, 0, &prj.pages[0].symbols[0], &pp)
    };
    let one = |code: &str| PropLanguages::One(code.into());
    assert_eq!(shown(&prj, "part.description", PropLanguages::Source), "Motor\nMoteur\nDrive");
    assert_eq!(shown(&prj, "part.description", one("display2")), "Moteur");
    assert_eq!(shown(&prj, "part.note", PropLanguages::Source), "Fan\nVentilateur", "without a text of its own that of the dictionary");
    assert_eq!(crate::props::symbol_property_text(&prj, 0, &prj.pages[0].symbols[0], "part.description"), "Motor\nMoteur\nDrive");
    let de = translated(&prj, "de");
    assert_eq!([PropLanguages::Source, one("fr"), one("en"), one("de")].map(|l| shown(&de, "part.description", l)), ["Motor", "Moteur", "Drive", "Motor"], "a text limited to a language keeps it");
    prj.languages.display.clear();
    assert_eq!(shown(&prj, "part.description", PropLanguages::Source), "Drive");
}
