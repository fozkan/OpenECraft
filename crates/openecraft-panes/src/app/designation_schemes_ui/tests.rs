use super::super::plugins_ui::run_named;
use super::super::testkit::{click, frame};
use super::*;
use crate::session::Session;
use openecraft_api::Plugins;

const NONE: egui::Modifiers = egui::Modifiers::NONE;

/// The settings are kept by a name, the scheme the project numbers by is shown, and the pane *Schemes* is opened on it.
#[test]
fn the_row_keeps_the_settings_and_shows_the_scheme_in_use() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let ctx = egui::Context::default();
    let mut name = "Plant".to_string();
    let saved = click(&ctx, "Save scheme", NONE, &mut |ui| schemes_row(ui, &session.prj, Part::Wires, &mut name));
    assert_eq!(saved, Some(RowOut::Run("set_designation_scheme", json!({ "name": "Plant", "current": "wires" }))));
    let Some(RowOut::Run(command, args)) = saved else { unreachable!() };
    run_named(&mut session, &plugins, command, args).unwrap();
    assert!(session.prj.designation_schemes[0].wires.is_some() && session.prj.designation_schemes[0].devices.is_none());
    let edit = click(&ctx, "Edit schemes…", NONE, &mut |ui| schemes_row(ui, &session.prj, Part::Wires, &mut name));
    assert_eq!(edit, Some(RowOut::Edit("Plant".into())));
    // It says nothing about the tags of devices.
    let texts = frame(&ctx, Vec::new(), &mut |ui| schemes_row(ui, &session.prj, Part::Devices, &mut name)).1;
    assert!(texts.iter().any(|(t, _)| t == "No scheme"), "{texts:?}");
}

#[test]
fn a_box_of_the_filter_is_switched_and_drawing_changes_nothing() {
    let session = Session::new(openecraft_core::sample::demo_project(), None);
    let ctx = egui::Context::default();
    let mut filter = ConnectionFilter { functions: vec!["fn.no".into()], ..Default::default() };
    let before = filter.clone();
    frame(&ctx, Vec::new(), &mut |ui| filter_rows(ui, &session.prj, &mut filter));
    assert_eq!(filter, before);
    click(&ctx, "Cable cores", NONE, &mut |ui| filter_rows(ui, &session.prj, &mut filter));
    assert_eq!(filter.conductors, [ConductorType::Cable]);
    let mut gone = "Removed".to_string();
    frame(&ctx, Vec::new(), &mut |ui| run_filter(ui, &session.prj, &mut gone));
    assert!(gone.is_empty());
}
