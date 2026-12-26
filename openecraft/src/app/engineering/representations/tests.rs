use super::*;
use crate::app::preplanning_ui::{preplanning_action, Action};
use openecraft_core::model::Page;
use openecraft_core::preplanning::PlannedDevice;
use openecraft_panes::app::engineering::representations::takes;

/// The demo project with an overview page holding the single-line breaker -Q9, the segments Plant (planned device
/// {TAG}) and Hall, and the macro Motor of -M1 in the library; the app shows the schematic page of -M1.
fn app() -> (egui::Context, App, u64, u64) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    let id = prj.new_id();
    let overview = (prj.pages.len() + 1).to_string();
    prj.pages.push(Page::new(id, &overview, "Single-line", PageKind::Overview));
    let plant = pp::add_segment(&mut prj, 0, "Plant");
    pp::segment_mut(&mut prj, plant).unwrap().devices.push(PlannedDevice { tag: "{TAG}".into(), kind: "motor".into(), ..Default::default() });
    let hall = pp::add_segment(&mut prj, 0, "Hall");
    app.replace_project(prj, None);
    let command = app.plugins.command("place_symbol").unwrap();
    app.session.run_command(&app.plugins, command, openecraft_core::engine::Origin::Editor, json!({"page": overview, "symbol": "sl_cb", "x": 100, "y": 100, "tag": "-Q9"}).as_object().unwrap()).unwrap();
    let motor = app.session.prj.pages[1].symbols.iter().find(|s| s.tag == "-M1").unwrap().id;
    let m = macros::capture(&app.session.prj, 1, Some(&[motor].into()), "Motor").unwrap();
    app.macro_lib.macros.push(Macro { name: "Motor".into(), ..m });
    app.session.page = 1;
    (ctx, app, plant, hall)
}

fn page_of(app: &App, kind: impl Fn(&PageKind) -> bool) -> usize {
    app.session.prj.pages.iter().position(|p| kind(&p.kind)).unwrap()
}

#[test]
fn the_macros_pane_takes_three_further_types_and_places_the_macro_on_four() {
    let (ctx, mut app, plant, hall) = app();
    let rev = app.session.history.rev;
    let overview = page_of(&app, |k| *k == PageKind::Overview);
    let mounting = page_of(&app, |k| matches!(k, PageKind::Mounting(_)));
    let PageKind::Mounting(enclosure) = app.session.prj.pages[mounting].kind else { unreachable!() };
    let ei = app.session.prj.layout.enclosures.iter().position(|e| e.id == enclosure).unwrap();
    let item = app.session.prj.layout.enclosures[ei].items.iter().find(|i| !i.tag.is_empty()).unwrap().clone();

    // Each page offers its own type; the selection (on the mounting layout that of the panel view) is taken.
    assert!(!app.representation_source().segment);
    app.session.page = overview;
    app.editor.selection = app.session.prj.pages[overview].symbols.iter().filter(|s| s.tag == "-Q9").map(|s| s.id).collect();
    assert_eq!(app.representation_source().page, macros::SINGLE_LINE);
    app.add_macro_representation(&ctx, 0, macros::SINGLE_LINE);
    app.session.page = mounting;
    app.panel_ui.selection = [item.id].into();
    assert_eq!(app.representation_source().page, macros::PANEL_2D);
    app.add_macro_representation(&ctx, 0, macros::PANEL_2D);
    app.preplanning_ui.selected = Some(plant);
    assert!(app.representation_source().segment);
    app.add_macro_representation(&ctx, 0, macros::PREPLANNING);
    let m = &app.macro_lib.macros[0];
    assert_eq!(m.representation_keys(), [macros::MULTI_LINE, macros::SINGLE_LINE, macros::PANEL_2D, macros::PREPLANNING]);
    assert_eq!(m.panel(&BTreeMap::new()).unwrap().items.len(), 1);
    // Its own drawing is not offered: that would replace the items of its first variant, whichever is shown.
    assert!(!takes(m, macros::MULTI_LINE) && takes(m, macros::SINGLE_LINE) && takes(m, macros::PANEL_2D));
    assert_eq!(app.session.history.rev, rev, "taking a type changes no project");

    // Shown in the pane without writing.
    app.eng.macro_sel = Some("Motor".into());
    let before = openecraft_core::model::Project::clone(&app.session.prj);
    let source = app.representation_source();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| {
        let out = macros_pane(&app.session, &mut app.macro_lib, &mut app.eng, true, &source, ui);
        assert!(out.take.is_none());
    }).drop_without_applying_deltas();
    assert_eq!(openecraft_core::model::Project::clone(&app.session.prj), before);

    // The schematic and the overview page draw their own items.
    for (page, key) in [(1, macros::MULTI_LINE), (overview, macros::SINGLE_LINE)] {
        app.session.page = page;
        app.editor.insert_macro = None;
        app.insert_listed_macro(&ctx, 0);
        let (placing, _) = app.editor.insert_macro.as_ref().expect("placing");
        assert_eq!(placing.representation_key(), key);
    }

    // The mounting layout opens the panel view of its enclosure with the tool that places the panel items.
    app.session.page = mounting;
    app.insert_listed_macro(&ctx, 0);
    assert_eq!(app.panel_ui.enclosure, ei);
    assert!(matches!(&app.panel_ui.tool, crate::panel_ui::Tool::PlaceMacro(pm) if pm.items.iter().any(|i| i.tag == item.tag)));

    // The pre-planning pane adds the planned devices to a segment.
    let rev = app.session.history.rev;
    preplanning_action(&mut app.session, &app.plugins, &mut app.preplanning_ui, &app.macro_lib, Action::InsertMacro(hall, "Motor".into()));
    assert_eq!(app.preplanning_ui.message, tr_fmt!("{} devices added", 1));
    assert_eq!(pp::segment(&app.session.prj, hall).unwrap().devices.iter().map(|d| d.kind.as_str()).collect::<Vec<_>>(), ["motor"]);
    assert_eq!(app.session.history.rev, rev + 1, "one undo step");
}

#[test]
fn a_macro_without_a_panel_layout_is_refused_on_a_mounting_layout() {
    let (ctx, mut app, _, _) = app();
    app.session.page = page_of(&app, |k| matches!(k, PageKind::Mounting(_)));
    let shown = app.messages.len();
    app.insert_listed_macro(&ctx, 0);
    assert!(app.editor.insert_macro.is_none());
    assert_eq!(app.panel_ui.tool, crate::panel_ui::Tool::Select);
    assert_eq!(app.messages.len(), shown + 1);
}
