use super::super::testkit::{click, click_nth, frame};
use super::*;
use openecraft_core::parts::Part;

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
