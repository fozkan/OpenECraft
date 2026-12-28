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
    let out = click(&ctx, "Delete", egui::Modifiers::NONE, &mut |ui| plugs_pane(&mut session, &plugins, &mut st, &[], ui));
    assert_eq!(out, PlugsOut::default());
    assert!(plugs::plug_tags(&session.prj).is_empty() && !session.prj.devices.contains_key("-X100"));
    session.undo();
    assert_eq!(plugs::plug_tags(&session.prj), ["-X100"]);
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
    let mut st = PlugsUi::default();
    click(&ctx, "none", egui::Modifiers::NONE, &mut |ui| plugs_pane(&mut session, &plugins, &mut st, &[], ui));
    click(&ctx, "-X5", egui::Modifiers::NONE, &mut |ui| plugs_pane(&mut session, &plugins, &mut st, &[], ui));
    assert_eq!((st.plug.as_str(), plugs::coupled(&session.prj)), ("-A1-X1", vec![("-A1-X1".to_string(), "-X5".to_string())]));
    click(&ctx, "-X5", egui::Modifiers::NONE, &mut |ui| plugs_pane(&mut session, &plugins, &mut st, &[], ui));
    click(&ctx, "none", egui::Modifiers::NONE, &mut |ui| plugs_pane(&mut session, &plugins, &mut st, &[], ui));
    assert!(plugs::coupled(&session.prj).is_empty());
}
