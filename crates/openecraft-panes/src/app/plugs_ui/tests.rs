use super::super::testkit::click;
use super::*;
use openecraft_core::model::Project;

/// Without a symbol to select, the pane is where a plug typed wrong is deleted again.
#[test]
fn a_plug_without_a_placed_pin_is_deleted_from_the_pane() {
    let mut session = Session::new(Project::default(), None);
    let plugins = Plugins::new(Vec::<String>::new());
    for (name, args) in [("define_plug", serde_json::json!({ "plug": "-X100" })), ("add_plug_pins", serde_json::json!({ "plug": "-X100", "pins": "1,2" }))] {
        super::super::plugins_ui::run_named(&mut session, &plugins, name, args).unwrap();
    }
    let ctx = egui::Context::default();
    let mut st = PlugsUi::default();
    let out = click(&ctx, "Delete", egui::Modifiers::NONE, &mut |ui| plugs_pane(&mut session, &plugins, &mut PaneViews::default(), &mut st, &[], ui));
    assert_eq!(out, PlugsOut::default());
    assert!(plugs::plug_tags(&session.prj).is_empty() && !session.prj.devices.contains_key("-X100"));
    session.undo();
    assert_eq!(plugs::plug_tags(&session.prj), ["-X100"]);
}

/// `-X1` with `pins` pins of both sides, a contact on the male side of pin 1 and two more parts.
fn paired(pins: usize) -> (Session, Plugins) {
    let mut prj = Project::default();
    for number in ["T.PIN", "T.SEAL"] {
        prj.parts.push(openecraft_core::parts::Part { number: number.into(), ..Default::default() });
    }
    let mut session = Session::new(prj, None);
    let plugins = Plugins::new(Vec::<String>::new());
    let labels = (1..=pins).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    for (name, args) in [
        ("define_plug", serde_json::json!({ "plug": "-X1", "side": "both" })),
        ("add_plug_pins", serde_json::json!({ "plug": "-X1", "pins": labels })),
        ("set_plug_contacts", serde_json::json!({ "plug": "-X1", "pins": "1", "parts": "T.PIN", "side": "female" })),
    ] {
        super::super::plugins_ui::run_named(&mut session, &plugins, name, args).unwrap();
    }
    session.refresh(&plugins, false);
    (session, plugins)
}

/// The sides of pin 1 with their contacts.
fn contacts(session: &Session) -> Vec<(&'static str, Vec<String>)> {
    let (nl, open) = (&session.analysis.netlist, &session.analysis.open);
    plugs::pair_sides(&session.prj, nl, open, "-X1").into_iter().filter(|s| s.label == "1").map(|s| (s.side.name(), s.contacts)).collect()
}

/// A contact typed in the line of one side is put on that side alone, in one undo step.
#[test]
fn a_contact_is_set_in_the_line_of_its_side() {
    let (mut session, plugins) = paired(2);
    let (ctx, mut st, mut views) = (egui::Context::default(), PlugsUi::default(), PaneViews::default());
    let mut draw = |ui: &mut egui::Ui| plugs_pane(&mut session, &plugins, &mut views, &mut st, &[], ui);
    click(&ctx, "T.PIN", egui::Modifiers::NONE, &mut draw);
    let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    let mut frame = |events| super::super::testkit::frame(&ctx, events, &mut draw).0;
    frame(vec![key(egui::Key::End), egui::Event::Text(", T.SEAL".into())]);
    assert_eq!(frame(vec![key(egui::Key::Enter)]), PlugsOut::default());
    assert_eq!(contacts(&session), [("male", vec![]), ("female", vec!["T.PIN".to_string(), "T.SEAL".into()])]);
    session.undo();
    assert_eq!(contacts(&session), [("male", vec![]), ("female", vec!["T.PIN".to_string()])]);
}

/// A plug of 400 pins: only the lines on screen are drawn, and what the pane shows is made once for a state of the project.
#[test]
fn a_plug_of_many_pins_draws_the_lines_on_screen_alone() {
    let (mut session, plugins) = paired(400);
    let (ctx, mut st, mut views) = (egui::Context::default(), PlugsUi::default(), PaneViews::default());
    let mut frame = |session: &mut Session, st: &mut PlugsUi| super::super::testkit::frame(&ctx, Vec::new(), &mut |ui| plugs_pane(session, &plugins, &mut views, st, &[], ui)).1;
    frame(&mut session, &mut st);
    let texts = frame(&mut session, &mut st);
    let drawn = texts.iter().filter(|t| t.0 == "male" || t.0 == "female").count();
    assert!((2..100).contains(&drawn), "{drawn} of 800 lines");
    let shown = st.shown.clone().unwrap();
    assert_eq!(shown.lines.sides.len(), 800);
    frame(&mut session, &mut st);
    assert!(Arc::ptr_eq(&shown, st.shown.as_ref().unwrap()), "an idle frame makes nothing");
    super::super::plugins_ui::run_named(&mut session, &plugins, "remove_plug_pins", serde_json::json!({ "plug": "-X1", "pins": "400" })).unwrap();
    frame(&mut session, &mut st);
    assert_eq!(st.shown.as_ref().unwrap().lines.sides.len(), 798);
}

/// A column switched off in the menu is stored with a copy of the shipped view in the project, which the pane then shows; undo
/// brings the column back.
#[test]
fn the_columns_chosen_are_stored_with_a_view() {
    let (mut session, plugins) = paired(2);
    let (ctx, mut st, mut views) = (egui::Context::default(), PlugsUi::default(), PaneViews::default());
    let mut draw = |ui: &mut egui::Ui| plugs_pane(&mut session, &plugins, &mut views, &mut st, &[], ui);
    click(&ctx, "Columns", egui::Modifiers::NONE, &mut draw);
    let headers = |texts: Vec<(String, egui::Rect)>| texts.iter().filter(|t| t.0 == "Potential").count();
    assert_eq!(headers(super::super::testkit::frame(&ctx, Vec::new(), &mut draw).1), 2, "the header and the entry of the menu");
    super::super::testkit::click_nth(&ctx, "Potential", 1, egui::PointerButton::Primary, egui::Modifiers::NONE, &mut draw);
    let def = views.shown(&plugins, &session.prj, ReportRoot::PlugSide);
    assert_eq!((def.name.as_str(), def.columns.len()), ("plug_sides_copy", 9));
    assert!(def.columns.iter().all(|c| c.format != "plug.potential"));
    session.undo();
    assert_eq!(views.shown(&plugins, &session.prj, ReportRoot::PlugSide).name, "plug_sides");
}

/// What is typed in a line is not lost when the line is scrolled off the screen.
#[test]
fn a_line_typed_in_and_scrolled_away_keeps_its_text() {
    let (mut session, plugins) = paired(400);
    let (ctx, mut st, mut views) = (egui::Context::default(), PlugsUi::default(), PaneViews::default());
    let mut draw = |ui: &mut egui::Ui| plugs_pane(&mut session, &plugins, &mut views, &mut st, &[], ui);
    click(&ctx, "T.PIN", egui::Modifiers::NONE, &mut draw);
    let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    let mut frame = |events| super::super::testkit::frame(&ctx, events, &mut draw);
    frame(vec![key(egui::Key::End), egui::Event::Text(", T.SEAL".into())]);
    frame(vec![egui::Event::MouseWheel { source: egui::MouseWheelSource::Wheel, unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -4000.0), phase: egui::TouchPhase::Move, modifiers: egui::Modifiers::NONE }]);
    let drawn = |texts: Vec<(String, egui::Rect)>| texts.iter().any(|t| t.0 == "Potential");
    assert!((0..60).any(|_| !drawn(frame(Vec::new()).1)), "scrolled past the headers");
    frame(vec![key(egui::Key::Enter)]);
    assert_eq!(contacts(&session)[1].1, ["T.PIN", "T.SEAL"]);
}

/// The plug of a device takes a connector of another tag as its counterpart, and *none* gives it up again.
#[test]
fn the_counterpart_is_chosen_in_the_pane() {
    let mut session = Session::new(Project::default(), None);
    let plugins = Plugins::new(Vec::<String>::new());
    for plug in ["-A1-X1", "-X5"] {
        super::super::plugins_ui::run_named(&mut session, &plugins, "define_plug", serde_json::json!({ "plug": plug })).unwrap();
    }
    let ctx = egui::Context::default();
    let (mut st, mut views) = (PlugsUi::default(), PaneViews::default());
    click(&ctx, "none", egui::Modifiers::NONE, &mut |ui| plugs_pane(&mut session, &plugins, &mut views, &mut st, &[], ui));
    click(&ctx, "-X5", egui::Modifiers::NONE, &mut |ui| plugs_pane(&mut session, &plugins, &mut views, &mut st, &[], ui));
    assert_eq!((st.plug.as_str(), plugs::coupled(&session.prj)), ("-A1-X1", vec![("-A1-X1".to_string(), "-X5".to_string())]));
    click(&ctx, "-X5", egui::Modifiers::NONE, &mut |ui| plugs_pane(&mut session, &plugins, &mut views, &mut st, &[], ui));
    click(&ctx, "none", egui::Modifiers::NONE, &mut |ui| plugs_pane(&mut session, &plugins, &mut views, &mut st, &[], ui));
    assert!(plugs::coupled(&session.prj).is_empty());
}

/// The buttons in front of a pin are the menu of its line.
#[test]
fn a_pin_is_taken_out_of_the_definition_in_the_menu_of_its_line() {
    use crate::test_steps::{choose, row_menu, shown_now};
    let mut session = Session::new(Project::default(), None);
    let plugins = Plugins::new(Vec::<String>::new());
    for (name, args) in [("define_plug", serde_json::json!({ "plug": "-X100", "side": "male" })), ("add_plug_pins", serde_json::json!({ "plug": "-X100", "pins": "A7,B8" }))] {
        super::super::plugins_ui::run_named(&mut session, &plugins, name, args).unwrap();
    }
    session.refresh(&plugins, false);
    let (ctx, mut st, mut views) = (egui::Context::default(), PlugsUi::default(), PaneViews::default());
    let mut pane = |ui: &mut egui::Ui| {
        plugs_pane(&mut session, &plugins, &mut views, &mut st, &[], ui);
        plugs::definition(&session.prj, "-X100").map(|d| d.pins.keys().cloned().collect::<Vec<String>>()).unwrap_or_default()
    };
    // The faces of the plug show the pin too, before the table.
    let last = (0..3).map(|_| shown_now(&ctx, &mut pane)).last().unwrap().iter().filter(|t| *t == "A7").count() - 1;
    let remove = tr("Remove the pin from the definition");
    let menu = row_menu(&ctx, "A7", last, &mut pane);
    assert!(menu.iter().any(|t| t == remove), "{menu:?}");
    assert_eq!(choose(&ctx, remove, &mut pane).last(), Some(&vec!["B8".to_string()]));
}
