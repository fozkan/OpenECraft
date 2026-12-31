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
    let mut draw = |ui: &mut egui::Ui| page_properties_pane(&mut session, None, true, None, &Default::default(), ui);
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

#[test]
fn the_identifiers_of_a_page_have_fields_of_one_width_with_their_descriptions_behind() {
    let (mut session, _) = session();
    session.page = 0;
    {
        let mut prj = session.prj.test_edit();
        let page = &mut prj.pages[0];
        (page.function, page.location) = ("FN1".into(), "LOC1".into());
        page.designation.insert("document".into(), "DK1".into());
        prj.structures.define(Aspect::Function, "FN1", "Text of the function");
        prj.structures.define(Aspect::Location, "LOC1", "Text of the location");
        prj.structures.define_code("document", "DK1", "Text of the kind", None);
    }
    let ctx = egui::Context::default();
    let mut draw = |ui: &mut egui::Ui| page_properties_pane(&mut session, None, true, None, &Default::default(), ui);
    frame(&ctx, Vec::new(), &mut draw);
    let (_, texts) = frame(&ctx, Vec::new(), &mut draw);
    let left = |text: &str| texts.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text}: {texts:?}")).1.left();
    let rows = [("FN1", "Text of the function"), ("LOC1", "Text of the location"), ("DK1", "Text of the kind")];
    for (id, description) in rows {
        assert!((left(id) - left("FN1")).abs() < 1.0, "the field of {id} starts elsewhere");
        assert!((left(description) - left("Text of the function")).abs() < 1.0, "the field of {id} has another width");
        assert!(left(description) - left(id) >= IDENTIFIER_WIDTH, "the field of {id} is too narrow");
    }
}

#[test]
fn the_page_properties_hold_the_defaults_of_a_mounting_layout() {
    let prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let mut session = Session::new(prj, None);
    session.page = page;
    let ctx = egui::Context::default();
    let mut draw = |ui: &mut egui::Ui| page_properties_pane(&mut session, None, true, None, &Default::default(), ui);
    frame(&ctx, Vec::new(), &mut draw);
    let (_, texts) = frame(&ctx, Vec::new(), &mut draw);
    for text in ["Default: views", "Default: tags", "Default: overall dimensions", "Default: dimension style"] {
        assert!(texts.iter().any(|(t, _)| t == text), "{text}");
    }
    click(&ctx, "Show scale", egui::Modifiers::NONE, &mut draw);
    assert!(session.prj.pages[page].hide_scale);
}
