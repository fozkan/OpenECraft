use super::*;
use crate::builtin::testing::*;

fn demo() -> Session {
    let mut s = demo_session();
    s.project_mut().unwrap().info.name = "Demo".into();
    s
}

#[test]
fn languages_and_dictionary() {
    let mut s = demo();
    let v = run(&mut s, "set_project_languages", json!({ "source": "EN", "targets": "de pl en" })).unwrap();
    assert_eq!(v["source"], "en");
    assert_eq!(v["targets"].as_array().unwrap().len(), 2);
    assert!(run(&mut s, "set_project_languages", json!({ "targets": "deutsch" })).unwrap_err().contains("deutsch"));
    let c = run(&mut s, "collect_texts", json!({})).unwrap();
    let n = c["added"].as_u64().unwrap();
    assert!(n > 0);
    assert_eq!(c["targets"][0]["untranslated"].as_u64(), Some(n));
    run(&mut s, "set_translation", json!({ "text": "Power supply conveyor motor", "language": "de", "translation": "Einspeisung Förderbandmotor" })).unwrap();
    assert!(run(&mut s, "set_translation", json!({ "text": "x", "language": "en", "translation": "y" })).is_err());
    let missing = run(&mut s, "list_dictionary", json!({ "missing": "de" })).unwrap();
    assert_eq!(missing.as_array().unwrap().len() as u64, n - 1);
    let found = run(&mut s, "list_dictionary", json!({ "query": "förderband" })).unwrap();
    assert_eq!(found[0]["translations"]["de"], "Einspeisung Förderbandmotor");
}

#[test]
fn the_language_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "set_project_languages", json!({ "source": "en", "targets": "de pl" }), true, &[]);
    let prj = step(&p, &prj, "collect_texts", json!({}), true, &[]);
    step(&p, &prj, "set_translation", json!({ "text": "Power supply conveyor motor", "language": "fr", "translation": "Alimentation" }), true, &[]);
}

#[test]
fn missing_words_lists_the_untranslated_texts_of_each_language_and_follows_an_edit() {
    let mut s = demo();
    run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de fr" })).unwrap();
    run(&mut s, "define_property", json!({ "key": "user.note", "name": "Note", "class": "project", "translate": true })).unwrap();
    assert!(run(&mut s, "define_property", json!({ "key": "user.count", "name": "Count", "class": "project", "type": "integer", "translate": true })).unwrap_err().contains("user.count"));
    run(&mut s, "set_properties", json!({ "object": "project", "values": { "user.note": "Keep dry" } })).unwrap();
    let words = |s: &mut Session, lang: &str| -> Vec<Value> {
        let v = run(s, "missing_words", json!({ "language": lang })).unwrap();
        assert_eq!(v.as_array().unwrap().len(), 1);
        assert_eq!(v[0]["language"], lang);
        v[0]["words"].as_array().unwrap().clone()
    };
    let de = words(&mut s, "de");
    let note = de.iter().find(|w| w["text"] == "Keep dry").expect("a value with the Translate flag is a text");
    assert_eq!(note["places"], json!([{ "kind": "project", "page": null, "object": "", "field": "user.note" }]));
    assert!(de.iter().any(|w| w["text"] == "Power supply conveyor motor" && w["places"][0]["kind"] == "page"));
    assert_eq!(run(&mut s, "missing_words", json!({})).unwrap().as_array().unwrap().len(), 2, "one list for each target language");
    run(&mut s, "set_translation", json!({ "text": "Keep dry", "language": "de", "translation": "Trocken halten" })).unwrap();
    assert!(!words(&mut s, "de").iter().any(|w| w["text"] == "Keep dry"));
    assert!(words(&mut s, "fr").iter().any(|w| w["text"] == "Keep dry"));
    run(&mut s, "set_properties", json!({ "object": "project", "values": { "user.note": "Keep cool" } })).unwrap();
    assert!(words(&mut s, "de").iter().any(|w| w["text"] == "Keep cool"));
}

#[test]
fn the_system_dictionary_is_named_by_missing_words_and_taken_in_one_step() {
    let mut s = demo();
    run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de" })).unwrap();
    let system = translation::dictionary_from_csv("en;de_DE\nPower supply conveyor motor;Einspeisung Förderbandmotor\n").unwrap();
    translation::with_system_dictionary(system, || {
        let v = run(&mut s, "missing_words", json!({ "language": "de" })).unwrap();
        let line = v[0]["words"].as_array().unwrap().iter().find(|w| w["text"] == "Power supply conveyor motor").unwrap().clone();
        assert_eq!(line["system"], "Einspeisung Förderbandmotor");
        let before = translation::missing(s.project().unwrap(), "de").len();
        assert_eq!(run(&mut s, "take_system_translations", json!({})).unwrap()["taken"], 1);
        assert_eq!(translation::missing(s.project().unwrap(), "de").len(), before - 1);
        assert_eq!(s.project().unwrap().languages.lookup("Power supply conveyor motor", "de").as_deref(), Some("Einspeisung Förderbandmotor"));
    });
}

#[test]
fn a_machine_fills_the_missing_words_in_one_step_marked_until_a_person_sets_them() {
    let mut s = demo();
    run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de" })).unwrap();
    run(&mut s, "set_translation", json!({ "text": "Power supply conveyor motor", "language": "de", "translation": "Einspeisung Förderbandmotor" })).unwrap();
    let words: Vec<String> = run(&mut s, "missing_words", json!({ "language": "de" })).unwrap()[0]["words"].as_array().unwrap().iter().map(|w| w["text"].as_str().unwrap().to_string()).collect();
    assert!(words.len() >= 2);
    let mut made: Map<String, Value> = words.iter().map(|w| (w.clone(), Value::String(format!("[de] {w}")))).collect();
    made.insert("Power supply conveyor motor".into(), "Maschine".into());
    let v = run(&mut s, "fill_translations", json!({ "language": "de", "translations": made })).unwrap();
    assert_eq!((v["filled"].as_u64(), v["skipped"].as_u64()), (Some(words.len() as u64), Some(1)), "a translation of a person stays");
    assert_eq!(v["targets"][0]["untranslated"], 0);
    let marked = run(&mut s, "list_dictionary", json!({ "machine": "de" })).unwrap();
    assert_eq!(marked.as_array().unwrap().len(), words.len());
    assert_eq!(marked[0]["machine"], json!(["de"]));
    run(&mut s, "set_translation", json!({ "text": words[0], "language": "de", "translation": "Geprüft" })).unwrap();
    assert_eq!(run(&mut s, "list_dictionary", json!({ "machine": "de" })).unwrap().as_array().unwrap().len(), words.len() - 1, "reviewed by a person");
    assert!(run(&mut s, "fill_translations", json!({ "language": "en", "translations": {} })).unwrap_err().contains("source"));
    assert!(run(&mut s, "fill_translations", json!({ "language": "de", "translations": { "Motor": 1 } })).is_err());
}

#[test]
fn a_fill_is_a_typed_step_that_undoes() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "set_project_languages", json!({ "source": "en", "targets": "de" }), true, &[]);
    step(&p, &prj, "fill_translations", json!({ "language": "de", "translations": { "Power supply conveyor motor": "Einspeisung" } }), true, &[]);
}

/// A plugin with a translator that writes `[<target>] <line>` and gives none for lines starting with `?`.
struct Brackets;

impl Plugin for Brackets {
    fn info(&self) -> Info {
        Info { id: "brackets".into(), name: crate::Text::Owned("Brackets".into()), version: "1".into(), description: crate::Text::Owned(String::new()) }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.translator("brackets", "Brackets", "Test translator", |lines, source, target| {
            assert_eq!(source, "en");
            Ok(lines.iter().map(|l| (!l.starts_with('?')).then(|| format!("[{target}] {l}"))).collect())
        });
        Ok(())
    }
}

#[test]
fn machine_translate_fills_the_missing_lines_with_a_translator_of_a_plugin() {
    let mut s = demo();
    assert!(run(&mut s, "machine_translate", json!({ "language": "de" })).unwrap_err().contains("translator"), "no translator yet");
    s.plugins.add(&Brackets, crate::Origin::External("brackets".into())).unwrap();
    assert_eq!(s.plugins.translators().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["brackets"]);
    run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de" })).unwrap();
    run(&mut s, "set_translation", json!({ "text": "Power supply conveyor motor", "language": "de", "translation": "Einspeisung Förderbandmotor" })).unwrap();
    let missing = translation::missing(s.project().unwrap(), "de");
    assert!(!missing.is_empty());
    assert!(run(&mut s, "machine_translate", json!({ "language": "de", "translator": "deepl" })).unwrap_err().contains("deepl"));
    assert!(run(&mut s, "machine_translate", json!({ "language": "en" })).unwrap_err().contains("source"));
    let v = run(&mut s, "machine_translate", json!({ "language": "de" })).unwrap();
    assert_eq!((v["translator"].as_str(), v["filled"].as_u64()), (Some("brackets"), Some(missing.len() as u64)));
    assert_eq!(v["targets"][0]["untranslated"], 0);
    let prj = s.project().unwrap();
    assert_eq!(prj.languages.lookup(&missing[0], "de").as_deref(), Some(format!("[de] {}", missing[0]).as_str()));
    assert!(prj.languages.is_machine(&missing[0], "de"));
    assert_eq!(prj.languages.lookup("Power supply conveyor motor", "de").as_deref(), Some("Einspeisung Förderbandmotor"), "a translation of a person stays");
    assert_eq!(run(&mut s, "machine_translate", json!({ "language": "de" })).unwrap()["filled"], 0, "nothing left to send");
}

#[test]
fn machine_translate_is_a_typed_step_that_undoes() {
    use crate::builtin::step_testing::{setup, step};
    let (mut p, prj) = setup();
    p.add(&Brackets, crate::Origin::External("brackets".into())).unwrap();
    let prj = step(&p, &prj, "set_project_languages", json!({ "source": "en", "targets": "de" }), true, &[]);
    step(&p, &prj, "machine_translate", json!({ "language": "de" }), true, &[]);
    p.set_enabled("brackets", false);
    assert!(p.translators().next().is_none(), "a disabled plugin's translator is gone");
    let mut work = prj.clone();
    let c = p.command("machine_translate").unwrap().clone();
    assert!(p.run(&c, &mut work, json!({ "language": "de" }).as_object().unwrap()).is_err());
}

#[test]
fn suggest_translations_lists_the_matching_lines_of_both_dictionaries() {
    let mut s = demo();
    run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de" })).unwrap();
    run(&mut s, "set_translation", json!({ "text": "Conveyor belt", "language": "de", "translation": "Förderband" })).unwrap();
    let system = translation::dictionary_from_csv("en;de\nPower supply conveyor motor;Einspeisung Förderbandmotor\n").unwrap();
    translation::with_system_dictionary(system, || {
        let v = run(&mut s, "suggest_translations", json!({ "text": "conveyor" })).unwrap();
        assert_eq!(v[0], json!({ "text": "Conveyor belt", "translations": { "de": "Förderband" }, "system": false }));
        assert_eq!(v[1]["text"], "Power supply conveyor motor");
        assert_eq!(v[1]["system"], true);
        assert_eq!(run(&mut s, "suggest_translations", json!({ "text": "conveyor", "limit": 1 })).unwrap().as_array().unwrap().len(), 1);
    });
}

#[test]
fn a_placeholder_covers_the_numbered_texts_and_one_the_line_lacks_is_refused() {
    let mut s = demo();
    run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de" })).unwrap();
    let set = |t: &str| json!({ "text": "Motor %0", "language": "de", "translation": t });
    assert!(run(&mut s, "set_translation", set("Antrieb %1")).unwrap_err().contains("%1"));
    assert!(run(&mut s, "fill_translations", json!({ "language": "de", "translations": { "Pump": "Pumpe", "Motor %0": "Antrieb %1" } })).unwrap_err().contains("%1"));
    assert!(s.project().unwrap().languages.dictionary.is_empty());
    run(&mut s, "set_translation", set("Antrieb %0")).unwrap();
    s.project_mut().unwrap().pages[0].description = "Motor 7".into();
    let words = run(&mut s, "missing_words", json!({ "language": "de" })).unwrap();
    assert!(!words[0]["words"].as_array().unwrap().iter().any(|w| w["text"] == "Motor 7"));
}

#[test]
fn a_text_put_on_the_list_is_not_missing_nor_sent_to_a_translator_until_it_is_taken_off() {
    let mut s = demo();
    s.plugins.add(&Brackets, crate::Origin::External("brackets".into())).unwrap();
    run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de" })).unwrap();
    let text = "Power supply conveyor motor";
    let missing = |s: &mut Session| run(s, "missing_words", json!({})).unwrap()[0]["words"].as_array().unwrap().iter().any(|w| w["text"] == text);
    assert!(missing(&mut s));
    assert_eq!(run(&mut s, "add_do_not_translate", json!({ "text": text })).unwrap()["added"], 1);
    assert_eq!(run(&mut s, "list_do_not_translate", json!({})).unwrap(), json!([text]));
    assert!(!missing(&mut s));
    assert_eq!(run(&mut s, "machine_translate", json!({ "language": "de" })).unwrap()["targets"][0]["untranslated"], 0);
    assert!(!s.project().unwrap().languages.dictionary.contains_key(text));
    assert_eq!(run(&mut s, "remove_do_not_translate", json!({ "text": text })).unwrap()["removed"], 1);
    assert!(missing(&mut s));
    assert_eq!(run(&mut s, "remove_do_not_translate", json!({ "text": text })).unwrap()["removed"], 0);
}

#[test]
fn adding_and_removing_a_text_that_is_not_translated_are_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "add_do_not_translate", json!({ "text": "OEC-%0" }), true, &[]);
    assert!(prj.languages.keeps("OEC-7"));
    let prj = step(&p, &prj, "remove_do_not_translate", json!({ "text": "OEC-%0" }), true, &[]);
    assert!(prj.languages.keep.is_empty());
}

/// The demo project with forty devices described "Crusher 1" to "Crusher 40".
fn crushers(mut prj: Project) -> Project {
    prj.languages.targets = vec!["de".into()];
    for n in 1..=40 {
        prj.devices.entry(format!("-M9{n:02}")).or_default().description = format!("Crusher {n}");
    }
    prj
}

#[test]
fn forty_numbered_texts_are_one_missing_word_and_one_translation_empties_the_list() {
    let mut s = demo();
    let prj = crushers(s.project().unwrap().clone());
    *s.project_mut().unwrap() = prj;
    let words = |s: &mut Session| run(s, "missing_words", json!({ "language": "de" })).unwrap()[0]["words"].as_array().unwrap().clone();
    let all = words(&mut s);
    assert_eq!(run(&mut s, "list_project_languages", json!({})).unwrap()["targets"][0]["untranslated"], all.len());
    let crusher: Vec<&Value> = all.iter().filter(|w| w["text"].as_str().unwrap().starts_with("Crusher")).collect();
    assert_eq!((crusher.len(), crusher[0]["text"].as_str(), crusher[0]["places"].as_array().unwrap().len()), (1, Some("Crusher %0"), 40));
    let v = run(&mut s, "set_translation", json!({ "text": "Crusher %0", "language": "de", "translation": "Antrieb %0" })).unwrap();
    assert_eq!(v["targets"][0]["untranslated"], all.len() - 1);
    assert_eq!(s.project().unwrap().languages.lookup("Crusher 40", "de").as_deref(), Some("Antrieb 40"));
}

#[test]
fn a_translation_of_numbered_texts_is_one_typed_step_of_each_command() {
    use crate::builtin::step_testing::{setup, step};
    let (mut p, prj) = setup();
    p.add(&Brackets, crate::Origin::External("brackets".into())).unwrap();
    let prj = crushers(prj);
    for (command, args, of_7) in [
        ("set_translation", json!({ "text": "Crusher %0", "language": "de", "translation": "Antrieb %0" }), "Antrieb 7"),
        ("fill_translations", json!({ "language": "de", "translations": { "Crusher %0": "Antrieb %0" } }), "Antrieb 7"),
        ("machine_translate", json!({ "language": "de" }), "[de] Crusher 7"),
    ] {
        let after = step(&p, &prj, command, args, true, &[]);
        assert_eq!(after.languages.lookup("Crusher 7", "de").as_deref(), Some(of_7), "{command}");
        assert_eq!(after.languages.dictionary.keys().filter(|l| l.starts_with("Crusher")).collect::<Vec<_>>(), ["Crusher %0"], "{command}");
    }
}

#[test]
fn the_display_languages_are_set_in_order_and_are_languages_of_the_project() {
    let mut s = demo();
    let v = run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de fr", "display": "FR, en fr", "separator": " / " })).unwrap();
    assert_eq!((&v["display"], &v["separator"]), (&json!(["fr", "en"]), &json!(" / ")));
    let v = run(&mut s, "set_project_languages", json!({ "display": "en fr", "separator": "" })).unwrap();
    assert_eq!((&v["display"], &v["separator"]), (&json!(["en", "fr"]), &json!("")));
    assert!(run(&mut s, "set_project_languages", json!({ "display": "it" })).unwrap_err().contains("it"));
    let v = run(&mut s, "set_project_languages", json!({ "targets": "de" })).unwrap();
    assert_eq!(v["display"], json!(["en"]), "a language that goes is not shown any more");
    assert_eq!(run(&mut s, "set_project_languages", json!({ "display": "" })).unwrap()["display"], json!([]));
}

#[test]
fn an_export_without_a_language_shows_the_display_languages_and_one_with_it_that_alone() {
    let mut s = demo();
    run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de fr", "display": "de fr" })).unwrap();
    for (lang, t) in [("de", "Einspeisung"), ("fr", "Alimentation")] {
        run(&mut s, "set_translation", json!({ "text": "Power supply conveyor motor", "language": lang, "translation": t })).unwrap();
    }
    let page = s.project().unwrap().pages.iter().find(|p| p.description == "Power supply conveyor motor").unwrap().name.clone();
    let plugins = crate::Plugins::new(Vec::<String>::new());
    let svg = |s: &mut Session, args: Value| {
        let Value::Object(args) = args else { unreachable!() };
        crate::output::export_content(&plugins, None, s.project().unwrap(), &Args(&args), None).unwrap().content.text().unwrap().to_string()
    };
    let both = svg(&mut s, json!({ "format": "svg", "page": page }));
    assert!(both.contains("Einspeisung") && both.contains("Alimentation") && !both.contains("Power supply conveyor motor"));
    let de = svg(&mut s, json!({ "format": "svg", "page": page, "language": "de" }));
    assert!(de.contains("Einspeisung") && !de.contains("Alimentation"));
}

#[test]
fn a_free_text_is_limited_to_a_language() {
    let mut s = new_session();
    let v = run(&mut s, "add_text", json!({ "page": "1", "x": 100, "y": 100, "text": "Pump", "languages": "DE" })).unwrap();
    assert_eq!(v["languages"], "de");
    let id = v["id"].clone();
    for l in ["display2", "dialog", "stacked", "source"] {
        assert_eq!(run(&mut s, "update_text", json!({ "page": "1", "id": id, "languages": l })).unwrap()["languages"], l);
    }
    assert!(run(&mut s, "update_text", json!({ "page": "1", "id": id, "languages": "german" })).unwrap_err().contains("german"));
}

/// The texts `missing_words` lists for `language` with `args`.
fn open_texts(s: &mut Session, language: &str, mut args: Value) -> Vec<String> {
    args["language"] = language.into();
    run(s, "missing_words", args).unwrap()[0]["words"].as_array().unwrap().iter().map(|w| w["text"].as_str().unwrap().to_string()).collect()
}

/// The demo project into German and French with the translator of [`Brackets`], and its first two pages with texts.
fn to_translate() -> (Session, String) {
    let mut s = demo();
    s.plugins.add(&Brackets, crate::Origin::External("brackets".into())).unwrap();
    run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de fr" })).unwrap();
    let names: Vec<String> = s.project().unwrap().pages.iter().filter(|p| p.symbols.iter().any(|s| !s.function_text.is_empty())).take(2).map(openecraft_core::structure::page_full_name).collect();
    assert_eq!(names.len(), 2);
    let pages = names.join(", ");
    (s, pages)
}

#[test]
fn a_run_on_two_pages_is_shown_then_applied_as_one_step_and_leaves_no_missing_word_there() {
    let (mut s, pages) = to_translate();
    let scope = json!({ "pages": pages });
    let open = open_texts(&mut s, "de", scope.clone());
    let everywhere = open_texts(&mut s, "de", json!({}));
    assert!(!open.is_empty() && open.len() < everywhere.len());
    let before = s.project().unwrap().clone();
    let system: translation::Dictionary = [(open[0].clone(), [("de".to_string(), "Aus dem Systemwörterbuch".to_string())].into())].into();
    translation::with_system_dictionary(system, || {
        let alone = run(&mut s, "run_translation", json!({ "pages": pages, "dry_run": true })).unwrap();
        assert_eq!(alone["translations"].as_array().unwrap().len(), 1, "no translator is asked unless it is named");
        assert_eq!(alone["open"]["de"], open.len() - 1);
        let args = |dry: bool| json!({ "pages": pages, "translator": "brackets", "dry_run": dry });
        let shown = run(&mut s, "run_translation", args(true)).unwrap();
        assert_eq!(s.project().unwrap(), &before, "the preview changes nothing");
        assert_eq!(shown["open"], json!({ "de": 0, "fr": 0 }));
        let done = run(&mut s, "run_translation", args(false)).unwrap();
        assert_eq!(done["translations"], shown["translations"]);
        let first = done["translations"].as_array().unwrap().iter().find(|l| l["language"] == "de" && l["text"] == open[0].as_str()).unwrap();
        assert_eq!((&first["translation"], &first["machine"]), (&json!("Aus dem Systemwörterbuch"), &json!(false)));
    });
    for lang in ["de", "fr"] {
        assert!(open_texts(&mut s, lang, scope.clone()).is_empty());
    }
    assert!(!open_texts(&mut s, "de", json!({})).is_empty(), "the other pages are left");
    assert!(run(&mut s, "run_translation", json!({ "language": "it" })).unwrap_err().contains("it"));
    assert!(run(&mut s, "run_translation", json!({ "pages": "no such page" })).is_err());
}

#[test]
fn a_run_and_the_removal_of_a_language_are_typed_steps_that_undo_also_on_a_released_page() {
    use crate::builtin::step_testing::{setup, step};
    let (mut p, mut prj) = setup();
    p.add(&Brackets, crate::Origin::External("brackets".into())).unwrap();
    prj.languages.targets = vec!["de".into(), "fr".into()];
    prj.pages.iter_mut().for_each(|pg| pg.locked = true);
    let pages = openecraft_core::structure::page_full_name(prj.pages.iter().find(|p| p.symbols.iter().any(|s| !s.function_text.is_empty())).unwrap());
    let after = step(&p, &prj, "run_translation", json!({ "pages": pages, "translator": "brackets" }), true, &[]);
    assert_eq!(after.pages, prj.pages, "the released page stays as it is: only the dictionary changes");
    let without = step(&p, &after, "remove_project_language", json!({ "language": "DE" }), true, &[]);
    assert_eq!(without.languages.targets, ["fr"]);
    assert!(without.languages.dictionary.values().all(|t| !t.contains_key("de") && t.contains_key("fr")));
    assert!(without.languages.machine.values().all(|l| !l.contains("de")));
}

#[test]
fn the_source_language_and_one_the_project_does_not_have_are_not_removed() {
    let mut s = demo();
    run(&mut s, "set_translation", json!({ "text": "Power supply conveyor motor", "language": "de", "translation": "Einspeisung" })).unwrap();
    assert!(run(&mut s, "remove_project_language", json!({ "language": "en" })).unwrap_err().contains("source"));
    assert!(run(&mut s, "remove_project_language", json!({ "language": "fr" })).unwrap_err().contains("fr"));
    // Taken off the targets before: its translations are still there.
    run(&mut s, "set_project_languages", json!({ "targets": "fr" })).unwrap();
    assert_eq!(run(&mut s, "remove_project_language", json!({ "language": "de" })).unwrap()["removed"], 1);
    assert!(run(&mut s, "remove_project_language", json!({ "language": "de" })).is_err());
}

#[test]
fn a_text_used_outside_the_working_section_is_counted_and_translated_there_too() {
    let (mut s, _) = to_translate();
    let prj = s.project_mut().unwrap();
    for (i, pg) in prj.pages.iter_mut().enumerate() {
        pg.description = if i < 3 { "Shared text".into() } else { format!("Own text {}", "x".repeat(i)) };
    }
    let id = prj.pages[0].name.clone();
    run(&mut s, "define_working_section", json!({ "name": "first", "filter": format!("page.name = \"{id}\"") })).unwrap();
    let v = run(&mut s, "missing_words", json!({ "language": "de", "working_section": "first" })).unwrap();
    let words = v[0]["words"].as_array().unwrap();
    let word = words.iter().find(|w| w["text"] == "Shared text").unwrap();
    let here = word["places"].as_array().unwrap().len();
    assert_eq!(word["elsewhere"].as_u64().unwrap() as usize + here, 3);
    assert!(here >= 1 && word["elsewhere"].as_u64().unwrap() >= 1);
    let added = run(&mut s, "collect_texts", json!({ "working_section": "first" })).unwrap()["added"].as_u64().unwrap();
    assert!(added > 0 && (added as usize) < open_texts(&mut s, "de", json!({})).len());
    let done = run(&mut s, "run_translation", json!({ "language": "de", "working_section": "first", "translator": "brackets" })).unwrap();
    let line = done["translations"].as_array().unwrap().iter().find(|l| l["text"] == "Shared text").unwrap();
    assert_eq!(line["elsewhere"], word["elsewhere"]);
    assert!(!open_texts(&mut s, "de", json!({})).contains(&"Shared text".to_string()));
    assert!(run(&mut s, "missing_words", json!({ "working_section": "none such" })).unwrap_err().contains("none such"));
}

#[test]
fn two_pages_of_a_project_of_two_thousand_are_translated_alone() {
    let mut s = demo();
    s.plugins.add(&Brackets, crate::Origin::External("brackets".into())).unwrap();
    let mut prj = Project { pages: Default::default(), ..Project::default() };
    prj.languages.targets = vec!["de".into()];
    for id in 1..=2000u64 {
        // Letters, not digits: every page has a text of its own.
        let own: String = id.to_string().bytes().map(|b| (b - b'0' + b'a') as char).collect();
        prj.pages.push(openecraft_core::model::Page::new(id, &id.to_string(), &format!("Station {own}"), openecraft_core::model::PageKind::Schematic));
    }
    *s.project_mut().unwrap() = prj;
    let done = run(&mut s, "run_translation", json!({ "pages": "700-701", "translator": "brackets" })).unwrap();
    assert_eq!(done["translations"].as_array().unwrap().len(), 2);
    assert_eq!(open_texts(&mut s, "de", json!({})).len(), 1998);
    assert!(open_texts(&mut s, "de", json!({ "pages": "700-701" })).is_empty());
}

#[test]
fn a_run_waits_for_a_translator_only_when_it_names_one() {
    let asks = |command: &str, args: Value| asks_translator(command, args.as_object().unwrap());
    assert!(asks("machine_translate", json!({})) && asks("run_translation", json!({ "translator": "deepl" })));
    assert!(asks("run_translation", json!({ "translator": { "=": "name" } })), "an expression of a script");
    assert!(!asks("run_translation", json!({ "translator": " " })) && !asks("run_translation", json!({})) && !asks("missing_words", json!({})));
}

#[test]
fn kinds_of_texts_and_page_types_are_switched_off_and_on_in_one_step() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let off = step(&p, &prj, "set_translation_extent", json!({ "text_kinds": "text.text, symbol.function_text", "page_types": "cover", "translate": false }), true, &[]);
    assert!(off.languages.skip_texts.contains_key("text.text") && off.languages.skip_texts.contains_key("symbol.function_text"));
    assert!(off.languages.skip_pages.contains_key("cover"));
    let on = step(&p, &off, "set_translation_extent", json!({ "text_kinds": "text.text symbol.function_text", "page_types": "cover", "translate": true }), true, &[]);
    assert!(on.languages.skip_texts.is_empty() && on.languages.skip_pages.is_empty());
}

#[test]
fn an_unknown_kind_of_text_is_refused_and_a_text_switched_off_is_not_missing() {
    let mut s = demo();
    run(&mut s, "set_project_languages", json!({ "source": "en", "targets": "de" })).unwrap();
    let missing = |s: &mut Session, field: &str| run(s, "missing_words", json!({})).unwrap()[0]["words"].as_array().unwrap().iter().any(|w| w["places"].as_array().unwrap().iter().any(|p| p["field"] == field));
    assert!(missing(&mut s, "function_text"));
    for wrong in [json!({ "text_kinds": "symbol.colour", "translate": false }), json!({ "page_types": "poster", "translate": false }), json!({ "translate": false })] {
        run(&mut s, "set_translation_extent", wrong).unwrap_err();
    }
    run(&mut s, "set_translation_extent", json!({ "text_kinds": "symbol.function_text", "translate": false })).unwrap();
    assert!(!missing(&mut s, "function_text"));
    let extent = run(&mut s, "translation_extent", json!({})).unwrap();
    let kind = extent["text_kinds"].as_array().unwrap().iter().find(|k| k["key"] == "symbol.function_text").unwrap();
    assert_eq!(kind["translated"], false);
}
