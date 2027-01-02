use super::*;

#[test]
fn a_chosen_suggestion_takes_the_place_of_the_last_line_with_its_indent() {
    assert_eq!(with_last_line("Mot", "Motor"), "Motor");
    assert_eq!(with_last_line("Pump 1\n  Mot", "Motor"), "Pump 1\n  Motor");
    assert_eq!(with_last_line("", "Motor"), "Motor");
}

#[test]
fn a_longer_typed_text_is_looked_up_among_the_lines_the_shorter_one_matched() {
    let mut prj = openecraft_core::model::Project::default();
    prj.languages.targets = vec!["de".into()];
    prj.languages.set("Main motor", "de", "Hauptmotor");
    prj.languages.set("Pump", "de", "Pumpe");
    let session = Session::new(prj, None);
    translation::with_system_dictionary(translation::Dictionary::new(), || {
        let sizes = (session.prj.languages.dictionary.len(), 0);
        let mo = found_now(&session.prj, "mo", sizes, None);
        assert_eq!(*mo.lines, ["Main motor"]);
        assert_eq!(found_now(&session.prj, "Main m", sizes, Some(mo)).found[0].text, "Main motor");
        let none = Found { typed: "mo".into(), generation: 0, sizes, lines: std::sync::Arc::new(Vec::new()), found: std::sync::Arc::new(Vec::new()) };
        assert!(found_now(&session.prj, "mot", sizes, Some(none.clone())).found.is_empty(), "only the lines the shorter text matched are read");
        assert_eq!(found_now(&session.prj, "mot", (sizes.0 + 1, 0), Some(none.clone())).found.len(), 1, "a dictionary of another size is read again");
        assert_eq!(found_now(&session.prj, "pu", sizes, Some(none)).found.len(), 1, "a text that does not contain the earlier one is looked up in full");
    });
}

/// The texts the pane draws, with every section of it unfolded.
fn drawn(session: &mut Session, st: &mut LanguagesUi) -> Vec<String> {
    let ctx = egui::Context::default();
    let input = || egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() };
    let mut out = Vec::new();
    // The first frame of a grid only measures it.
    for _ in 0..3 {
        let mut full = ctx.run_ui(input(), |ui| _ = languages_pane(session, st, &[], ui));
        out = std::mem::take(&mut full.shapes).into_iter().filter_map(|s| if let egui::Shape::Text(t) = s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
        full.drop_without_applying_deltas();
    }
    out
}

#[test]
fn a_text_is_put_on_the_list_and_taken_off_in_one_step_each_and_leaves_the_dictionary_grid() {
    let mut prj = openecraft_core::model::Project::default();
    prj.languages.targets = vec!["de".into()];
    prj.languages.dictionary.insert("Siemens".into(), BTreeMap::new());
    prj.languages.dictionary.insert("Motor".into(), BTreeMap::new());
    let mut session = Session::new(prj, None);
    let mut st = LanguagesUi { new_keep: " Siemens".into(), ..Default::default() };
    let shown = |out: &[String], text: &str| out.iter().any(|t| t == text);
    let out = drawn(&mut session, &mut st);
    assert!(shown(&out, "Siemens") && shown(&out, "Motor"), "{out:?}");
    let rev = session.history.rev;
    languages_step(&mut session, &mut st, Step::Keep("Siemens".into())).unwrap();
    assert_eq!(session.history.rev, rev + 1);
    assert!(session.prj.languages.keeps("Siemens") && st.new_keep.is_empty());
    let out = drawn(&mut session, &mut st);
    assert!(!shown(&out, "Siemens") && shown(&out, "Motor"), "{out:?}");
    assert!(out.iter().any(|t| t.contains("(1)")), "the list tells how many it holds: {out:?}");
    session.undo();
    assert!(!session.prj.languages.keeps("Siemens"));
    session.redo();
    let rev = session.history.rev;
    languages_step(&mut session, &mut st, Step::Unkeep("Siemens".into())).unwrap();
    assert_eq!(session.history.rev, rev + 1);
    assert!(shown(&drawn(&mut session, &mut st), "Siemens"));
}

#[test]
fn numbered_texts_are_one_line_of_the_grid_and_its_translation_covers_them() {
    let mut prj = openecraft_core::model::Project::default();
    prj.languages.targets = vec!["de".into()];
    for n in 1..=40 {
        prj.devices.entry(format!("-M{n}")).or_default().description = format!("Motor {n}");
    }
    prj.pages[0].description.clear();
    let mut session = Session::new(prj, None);
    let mut st = LanguagesUi { untranslated: Some("de".into()), ..Default::default() };
    languages_step(&mut session, &mut st, Step::Collect).unwrap();
    let out = drawn(&mut session, &mut st);
    assert_eq!(out.iter().filter(|t| t.starts_with("Motor ")).collect::<Vec<_>>(), ["Motor %0"], "{out:?}");
    let open = tr_fmt!("{} ({} open)", language_name("de"), 1);
    assert!(out.contains(&open), "{out:?}");
    let mut langs = session.prj.languages.clone();
    langs.set("Motor %0", "de", "Antrieb %0");
    open_languages(&mut session, langs).unwrap();
    session.commit(true);
    let out = drawn(&mut session, &mut st);
    assert!(!out.contains(&open) && !out.iter().any(|t| t == "Motor %0"), "{out:?}");
    session.undo();
    assert!(drawn(&mut session, &mut st).contains(&open), "one undo step");
}

#[test]
fn the_display_languages_change_in_one_step_and_go_with_their_language() {
    let mut prj = openecraft_core::model::Project::default();
    prj.languages.targets = vec!["de".into(), "fr".into()];
    let mut session = Session::new(prj, None);
    let mut st = LanguagesUi::default();
    let on_one_line = |out: &[String]| out.iter().any(|t| t == tr("On one line, separated by"));
    assert!(!on_one_line(&drawn(&mut session, &mut st)));
    let rev = session.history.rev;
    languages_step(&mut session, &mut st, Step::Display(vec!["fr".into(), "de".into()])).unwrap();
    assert_eq!(session.history.rev, rev + 1);
    assert_eq!(session.prj.languages.display, ["fr", "de"]);
    assert!(on_one_line(&drawn(&mut session, &mut st)));
    languages_step(&mut session, &mut st, Step::RemoveTarget("fr".into())).unwrap();
    assert_eq!(session.prj.languages.display, ["de"]);
    session.undo();
    session.undo();
    assert!(session.prj.languages.display.is_empty());
}

#[test]
fn the_separator_can_be_emptied_to_type_another() {
    let mut prj = openecraft_core::model::Project::default();
    prj.languages.targets = vec!["de".into(), "fr".into()];
    prj.languages.display = prj.languages.targets.clone();
    prj.languages.separator = "/".into();
    let mut session = Session::new(prj, None);
    let mut st = LanguagesUi::default();
    let ctx = egui::Context::default();
    let mut frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), events, ..Default::default() };
        ctx.run_ui(input, |ui| _ = languages_pane(&mut session, &mut st, &[], ui)).drop_without_applying_deltas();
        session.prj.languages.separator.clone()
    };
    frame(Vec::new());
    ctx.memory_mut(|m| m.request_focus(egui::Id::unique("languages_separator_edit")));
    frame(Vec::new());
    let backspace = egui::Event::Key { key: egui::Key::Backspace, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    assert_eq!(frame(vec![backspace]), "/", "the languages stay on one line");
    assert_eq!(frame(vec![egui::Event::Text("|".into())]), "|");
}

/// The languages stand in one line that breaks where the pane ends, between a name and its buttons too.
#[test]
fn the_menu_of_a_language_deletes_that_one_at_any_width_of_the_pane() {
    use crate::test_steps::{choose, row_menu};
    let codes = ["de", "fr", "it"];
    for width in (200..520).step_by(20) {
        for code in codes {
            let mut prj = openecraft_core::model::Project::default();
            prj.languages.targets = codes.map(String::from).to_vec();
            let mut session = Session::new(prj, None);
            let mut st = LanguagesUi::default();
            let ctx = egui::Context::default();
            let mut pane = |ui: &mut egui::Ui| {
                ui.set_max_width(width as f32);
                languages_pane(&mut session, &mut st, &[], ui);
                session.prj.languages.targets.clone()
            };
            let name = language_name(code);
            let delete = tr("Remove the language and all its translations");
            // The description of the first page is not translated. The name alone heads a column of the dictionary.
            let row = tr_fmt!("{} ({} open)", name, 1);
            assert_eq!(row_menu(&ctx, &row, 0, &mut pane), [name.as_str(), tr("Remove the language (its translations stay in the dictionary)"), delete], "at {width}");
            let left: Vec<String> = codes.into_iter().filter(|c| *c != code).map(String::from).collect();
            assert_eq!(choose(&ctx, delete, &mut pane).last(), Some(&left), "{name} at {width}");
        }
    }
}

#[test]
fn a_kind_of_text_and_a_page_type_are_switched_off_in_one_step_each() {
    let mut prj = openecraft_core::model::Project::default();
    prj.languages.targets = vec!["de".into()];
    let mut session = Session::new(prj, None);
    let mut st = LanguagesUi::default();
    assert!(drawn(&mut session, &mut st).iter().any(|t| t == "What is translated"));
    let rev = session.history.rev;
    languages_step(&mut session, &mut st, Step::TextKind("text.text".into(), false)).unwrap();
    languages_step(&mut session, &mut st, Step::PageType("cover".into(), false)).unwrap();
    assert_eq!(session.history.rev, rev + 2);
    assert!(drawn(&mut session, &mut st).iter().any(|t| t == "What is translated (2 switched off)"));
    session.undo();
    assert!(session.prj.languages.skip_pages.is_empty() && session.prj.languages.skip_texts.contains_key("text.text"));
    languages_step(&mut session, &mut st, Step::TextKind("text.text".into(), true)).unwrap();
    assert!(session.prj.languages.skip_texts.is_empty());
}
