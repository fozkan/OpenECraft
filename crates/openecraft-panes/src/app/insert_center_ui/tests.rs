use super::super::testkit::{click, click_nth, frame};
use super::*;
use openecraft_core::parts::Part;

#[test]
fn a_preset_the_library_has_no_more_is_not_offered() {
    let value_sets = vec![macros::ValueSet { name: "Triple".into(), ..Default::default() }];
    let macro_lib = MacroLibrary { macros: vec![Macro { name: "Socket".into(), value_sets, ..Default::default() }] };
    let (prj, parts_db, center) = (Project::default(), PartsDb::default(), InsertCenter::default());
    let entries = Entries { prj: &prj, macro_lib: &macro_lib, parts_db: &parts_db, center: &center, placing: None };
    let title = |preset: &str| entries.entry_texts(&Entry::Preset("Socket".into(), preset.into())).map(|t| t.0);
    assert_eq!((title("Triple").as_deref(), title("Quad")), (Some("Socket: Triple"), None));
}

#[test]
fn a_click_on_an_entry_is_asked_of_the_window_and_a_favorite_kept_by_the_pane() {
    let mut prj = openecraft_core::sample::demo_project();
    let functions = prj.parts.iter().find(|p| !p.functions.is_empty()).expect("a part with functions").functions.clone();
    prj.parts.push(Part { number: "TEST-4711".into(), functions, ..Default::default() });
    let session = Session::new(prj, None);
    let (macros, db) = (MacroLibrary::default(), PartsDb::default());
    let mut center = InsertCenter { query: "TEST-4711".into(), ..Default::default() };
    let (mut catalog, mut unplaced) = (CatalogCache::default(), Default::default());
    let ctx = egui::Context::default();
    let mut draw = |ui: &mut egui::Ui| {
        let mut st = InsertState { center: &mut center, catalog: &mut catalog, unplaced: &mut unplaced };
        insert_center_pane(&session, &macros, &db, &mut st, None, ui)
    };
    // The first text is the search.
    let texts = frame(&ctx, Vec::new(), &mut draw).1;
    assert_eq!(texts.iter().filter(|(t, _)| t.contains("TEST-4711")).count(), 2, "{texts:?}");
    let entry = Entry::Part("TEST-4711".into());
    let pick = click_nth(&ctx, "TEST-4711", 1, egui::PointerButton::Primary, egui::Modifiers::NONE, &mut draw).pick;
    assert!(matches!(pick, Some(Pick::Insert(e)) if e == entry));
    click_nth(&ctx, "TEST-4711", 1, egui::PointerButton::Secondary, egui::Modifiers::NONE, &mut draw);
    let out = click(&ctx, "Add to favorites", egui::Modifiers::NONE, &mut draw);
    assert!(out.pick.is_none(), "the favorites are the pane's own");
    assert!(center.is_favorite(&entry));
}

#[test]
fn a_favorite_that_is_retired_is_not_offered_until_it_is_taken_back() {
    let mut prj = Project::new_default();
    prj.symbols.push(openecraft_core::symlib::UserSymbol { key: "user:old".into(), name: "Old lamp".into(), retired: true, ..Default::default() });
    let (macros, db, center) = (MacroLibrary::default(), PartsDb::default(), InsertCenter::default());
    let entry = Entry::Symbol("user:old".into());
    let entries = Entries { prj: &prj, macro_lib: &macros, parts_db: &db, center: &center, placing: None };
    assert!(entries.entry_texts(&entry).is_some() && !entries.offered(&entry));
    assert!(entries.offered(&Entry::Symbol("coil".into())));
    prj.symbols[0].retired = false;
    let entries = Entries { prj: &prj, macro_lib: &macros, parts_db: &db, center: &center, placing: None };
    assert!(entries.offered(&entry));
}
