use super::*;
// uses of the module
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::model::{Project, SymbolInst};

/// One frame of the pane on a session and its own state: no `App`, no window.
fn frame(session: &mut Session, st: &mut PlugsUi) -> PlugsOut {
    let ctx = egui::Context::default();
    let mut out = PlugsOut::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        out = plugs_pane(session, &Plugins::new(Vec::<String>::new()), &mut Default::default(), st, &[], ui);
    })
    .drop_without_applying_deltas();
    out
}

#[test]
fn a_project_without_plugs_asks_for_nothing_and_changes_nothing() {
    let mut session = Session::new(Project::default(), None);
    let rev = session.history.rev;
    let mut st = PlugsUi::default();
    assert_eq!(frame(&mut session, &mut st), PlugsOut::default());
    assert!(st.plug.is_empty());
    assert_eq!(session.history.rev, rev);
}

#[test]
fn the_pane_selects_the_first_plug_of_the_session_without_writing() {
    let mut prj = Project::default();
    let def = prj.symbol("plug_pair").unwrap();
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: "plug_pair".into(), tag: "-X10".into(), label: "1".into(), pins: def.pins.iter().map(|x| x.label.to_string()).collect(), ..Default::default() });
    let mut session = Session::new(prj, None);
    let rev = session.history.rev;
    let mut st = PlugsUi::default();
    assert_eq!(frame(&mut session, &mut st), PlugsOut::default());
    assert_eq!(st.plug, "-X10");
    assert_eq!(session.history.rev, rev, "drawing alone is no edit");
}

/// Two pins of a definition without a symbol: the pane shows the plug and asks for nothing.
#[test]
fn a_defined_plug_is_shown_without_a_placed_pin() {
    let mut session = Session::new(Project::default(), None);
    let plugins = Plugins::new(Vec::<String>::new());
    for (name, args) in [("define_plug", serde_json::json!({ "plug": "-X10" })), ("add_plug_pins", serde_json::json!({ "plug": "-X10", "pins": "1,2" }))] {
        super::super::plugins_ui::run_named(&mut session, &plugins, name, args).unwrap();
    }
    let rev = session.history.rev;
    let mut st = PlugsUi::default();
    assert_eq!(frame(&mut session, &mut st), PlugsOut::default());
    assert_eq!((st.plug.as_str(), session.history.rev), ("-X10", rev));
}
