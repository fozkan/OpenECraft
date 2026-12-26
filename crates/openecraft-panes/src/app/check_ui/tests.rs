use super::super::testkit::click;
use super::*;

#[test]
fn a_click_on_a_message_asks_the_window_to_show_its_object() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    session.wait_opened(&plugins);
    session.analysis.issues = vec![Issue::plain(Severity::Error, "A message of the test", Some((1, 7)))];
    let (views, mut st, rev) = (PaneViews::default(), CheckUi::default(), session.history.rev);
    let ctx = egui::Context::default();
    let out = click(&ctx, "A message of the test", egui::Modifiers::NONE, &mut |ui| {
        st.update(&mut session, &plugins, &views);
        check_pane(&mut session, &plugins, &mut st, &BTreeSet::new(), "user", ui)
    });
    assert_eq!(out.jump, Some((1, 7)));
    assert!(out.errors.is_empty() && out.csv.is_none() && !out.show_layout && out.ask.is_none());
    assert_eq!(session.history.rev, rev);
}
