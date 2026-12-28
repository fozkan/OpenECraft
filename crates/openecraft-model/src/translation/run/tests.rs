use super::*;
use crate::model::{Cable, CableDef, Page, PageKind, SymbolInst};
use crate::translation::{collect_in, dictionary_from_csv, missing, missing_words_in, remove_language, with_system_dictionary};

/// Three pages: "Motor" is on the first and the third, "Crusher 1" to "Crusher 3" on one each; -M1 is on the first, the
/// cable -W1 on the second.
fn project() -> Project {
    let mut prj = Project { pages: Default::default(), ..Project::default() };
    prj.languages.targets = vec!["de".into(), "fr".into()];
    prj.info.description = "Plant".into();
    for (id, name, text) in [(1, "1", "Motor\nCrusher 1"), (2, "2", "Valve\nCrusher 2"), (3, "3", "Motor\nCrusher 3")] {
        let mut pg = Page::new(id, name, "", PageKind::Schematic);
        pg.symbols.push(SymbolInst { id: id + 10, tag: format!("-M{id}"), function_text: text.into(), ..Default::default() });
        prj.pages.push(pg);
    }
    prj.pages[1].cable_defs.push(CableDef { id: 30, cable: "-W1".into(), ..Default::default() });
    prj.cables.push(Cable { id: 40, tag: "-W1".into(), description: "Feeder".into(), ..Default::default() });
    prj.devices.entry("-M1".into()).or_default().description = "Main drive".into();
    prj
}

fn words(prj: &Project, pages: &[usize]) -> Vec<(String, usize, usize)> {
    missing_words_in(prj, "de", Some(&Scope::of_pages(prj, pages))).into_iter().map(|m| (m.text, m.places.len(), m.elsewhere)).collect()
}

#[test]
fn the_missing_words_of_some_pages_are_their_texts_and_those_of_their_devices_and_cables() {
    let prj = project();
    let word = |text: &str, here, elsewhere| (text.to_string(), here, elsewhere);
    assert_eq!(words(&prj, &[0]), [word("Crusher %0", 1, 2), word("Main drive", 1, 0), word("Motor", 1, 1)], "a numbered text is the same word in every scope");
    assert_eq!(words(&prj, &[1]), [word("Crusher %0", 1, 2), word("Feeder", 1, 0), word("Valve", 1, 0)]);
    assert_eq!(words(&prj, &[0, 2])[2], word("Motor", 2, 0));
    assert!(words(&prj, &[]).is_empty());
    assert!(missing(&prj, "de").contains(&"Plant".to_string()), "the text of the project is in no pages");
    assert!(!words(&prj, &[0, 1, 2]).iter().any(|w| w.0 == "Plant"));
}

#[test]
fn a_run_takes_the_system_dictionary_then_the_translator_and_empties_the_list_of_its_pages() {
    let mut prj = project();
    let before = prj.clone();
    let scope = Scope::of_pages(&prj, &[0]);
    let langs = prj.languages.targets.clone();
    let system = dictionary_from_csv("en;de;fr\nMotor;Motor;Moteur\nValve;Ventil;Vanne\n").unwrap();
    let mut run = with_system_dictionary(system, || Run::from_system(&prj, &langs, Some(scope.clone())));
    assert_eq!(run.lines.iter().map(|l| (l.language.as_str(), l.text.as_str(), l.machine, l.elsewhere)).collect::<Vec<_>>(), [("de", "Motor", false, 1), ("fr", "Motor", false, 1)], "nothing of the other pages");
    for lang in &langs {
        let open = run.open(&prj, lang);
        assert_eq!(open, ["Crusher %0", "Main drive"]);
        let mut made: BTreeMap<String, String> = open.iter().map(|l| (l.clone(), format!("[{lang}] {l}"))).collect();
        if lang == "fr" {
            // An answer that lost the number and an empty one are no translations.
            made = [("Crusher %0".into(), "Concasseur".into()), ("Main drive".into(), " ".into())].into();
        }
        run.add_machine(&prj, lang, made);
    }
    assert_eq!(prj, before, "working it out changes nothing");
    assert_eq!(run.lines.len(), 4);
    assert_eq!(run.open(&prj, "fr"), ["Crusher %0", "Main drive"]);
    assert_eq!(run.apply(&mut prj), Ok(4));
    assert!(missing_words_in(&prj, "de", Some(&scope)).is_empty());
    assert_eq!(prj.languages.lookup("Crusher 3", "de").as_deref(), Some("[de] Crusher 3"), "the dictionary serves the other pages too");
    assert!(prj.languages.is_machine("Main drive", "de") && !prj.languages.is_machine("Motor", "de"));
    assert!(prj.languages.lookup("Valve", "de").is_none());
}

#[test]
fn a_run_applied_later_leaves_out_what_changed_meanwhile() {
    let mut prj = project();
    let mut run = Run::from_system(&prj, &["de".to_string()], None);
    run.add_machine(&prj, "de", [("Motor".into(), "Maschine".into()), ("Valve".into(), "Klappe".into()), ("Feeder".into(), "Zuleitung".into())].into());
    set(&mut prj, "Motor", "de", "Antrieb");
    prj.cables[0].description = "Supply".into();
    assert_eq!(run.apply(&mut prj), Ok(1), "translated by hand, and no longer used");
    assert_eq!(prj.languages.lookup("Motor", "de").as_deref(), Some("Antrieb"));
    assert!(!prj.languages.dictionary.contains_key("Feeder"));
    let mut without = project();
    without.languages.targets = vec!["fr".into()];
    assert_eq!(run.apply(&mut without), Ok(0));
    without.languages.source = "nl".into();
    assert!(run.apply(&mut without).is_err());
}

#[test]
fn collecting_some_pages_adds_their_texts_alone() {
    let mut prj = project();
    let scope = Scope::of_pages(&prj, &[1]);
    assert_eq!(collect_in(&mut prj, Some(&scope)), 3);
    assert_eq!(prj.languages.dictionary.keys().collect::<Vec<_>>(), ["Crusher %0", "Feeder", "Valve"]);
}

#[test]
fn removing_a_language_takes_its_translations_and_marks_and_leaves_the_others() {
    let mut prj = project();
    set(&mut prj, "Motor", "de", "Motor");
    set(&mut prj, "Motor", "fr", "Moteur");
    fill(&mut prj, "de", &[("Valve".to_string(), "Ventil".to_string())].into());
    prj.languages.display = vec!["de".into(), "fr".into()];
    assert_eq!(remove_language(&mut prj, "de"), 2);
    assert_eq!(prj.languages.targets, ["fr"]);
    assert_eq!(prj.languages.display, ["fr"], "the pages do not show it any more");
    assert!(prj.languages.machine.is_empty());
    assert_eq!(prj.languages.dictionary["Motor"], [("fr".to_string(), "Moteur".to_string())].into());
    assert!(prj.languages.dictionary["Valve"].is_empty(), "the source line stays");
}

/// Roadmap 4.4: the texts of a part per language are data of the part, not of the dictionary.
#[test]
fn the_own_texts_of_a_part_are_no_missing_words_and_stay_when_a_language_goes() {
    let mut prj = project();
    let before = missing_words_in(&prj, "de", None);
    let texts = BTreeMap::from([("de".to_string(), "Schütz".to_string()), ("en".to_string(), "Contactor".to_string())]);
    prj.parts.push(crate::parts::Part { number: "K".into(), description: "Contactor".into(), descriptions: texts.clone(), notes: texts.clone(), ..Default::default() });
    prj.devices.entry("-M1".into()).or_default().parts = vec![crate::parts::PartRef { number: "K".into(), ..Default::default() }];
    assert_eq!(missing_words_in(&prj, "de", None), before);
    set(&mut prj, "Motor", "de", "Antrieb");
    assert_eq!(remove_language(&mut prj, "de"), 1);
    assert_eq!((&prj.parts[0].descriptions, &prj.parts[0].notes), (&texts, &texts));
    assert_eq!(crate::translation::translated(&prj, "de").parts[0].description, "Schütz");
}
