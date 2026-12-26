use super::super::testkit::{click, frame};
use super::*;
use openecraft_api::Plugins;

fn session() -> (Session, Plugins) {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.wait_opened(&plugins);
    (session, plugins)
}

#[test]
fn the_buttons_of_the_reports_pane_come_back_as_what_the_window_is_to_do() {
    let (mut session, plugins) = session();
    let (ctx, rev) = (egui::Context::default(), session.history.rev);
    let (mut filter, mut shown, mut section) = (String::new(), ReportId::from(ReportKind::DeviceList), String::new());
    let mut ask = |text| click(&ctx, text, egui::Modifiers::NONE, &mut |ui| reports_pane(&mut session, &plugins, &mut filter, &mut shown, &mut section, ui));
    let (name, csv) = ask("Export CSV").csv.expect("a file");
    assert!(name.ends_with(".csv") && csv.contains("K1"), "{name}: {csv}");
    assert_eq!(ask("Insert as report page").add_page, Some(ReportKind::DeviceList.into()));
    assert!(ask("Report blocks").blocks);
    assert_eq!(session.history.rev, rev, "the pane writes nothing");
}

#[test]
fn a_text_typed_in_the_page_properties_is_an_edit_that_stays_open() {
    let (mut session, _) = session();
    let ctx = egui::Context::default();
    session.prj.test_edit().pages[0].description = "Sheet of the test".into();
    session.commit(true);
    session.page = 0;
    let rev = session.history.rev;
    let mut draw = |ui: &mut egui::Ui| page_properties_pane(&mut session, None, true, None, ui);
    // The first text is the title of the pane.
    let (_, texts) = frame(&ctx, Vec::new(), &mut draw);
    assert!(texts.iter().any(|(t, _)| t == "Sheet of the test"), "{texts:?}");
    click(&ctx, "Sheet of the test", egui::Modifiers::NONE, &mut draw);
    let (out, _) = frame(&ctx, vec![egui::Event::Text("X".into())], &mut draw);
    assert!(out.errors.is_empty());
    assert!(session.prj.pages[0].description.contains('X'), "{}", session.prj.pages[0].description);
    assert!(session.has_open_ops());
    session.commit(true);
    assert_eq!(session.history.rev, rev + 1);
}
