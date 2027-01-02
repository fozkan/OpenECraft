use super::*;
use crate::commands::Cmd;

/// The command opens the dialog for the devices selected, the dialog shows its preview, and the
/// step it runs is undone at once.
#[test]
fn the_dialog_generates_the_cables_of_the_selected_devices() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !app.session.analysis_current() || app.session.analysis.connections.is_empty() {
        app.session.refresh(&app.plugins, false);
        assert!(std::time::Instant::now() < until, "the project is analysed");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let (page, symbol) = {
        let (prj, an) = (&app.session.prj, &app.session.analysis);
        let tag = |at: openecraft_core::netlist::PinRef| &prj.pages[at.page].symbols[at.sym].tag;
        let c = an.connections.iter().find(|c| c.cable.is_empty() && c.joint.is_empty() && tag(c.a) != tag(c.b)).unwrap();
        (c.a.page, prj.pages[c.a.page].symbols[c.a.sym].id)
    };
    app.session.page = page;
    app.editor.selection = [symbol].into();
    assert!(app.cmd_enabled(Cmd::GenerateCables));
    app.run(&ctx, Cmd::GenerateCables);
    assert!(app.cable_gen.show && app.cable_gen.range == Range::Selection);
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 700.))), ..Default::default() };
    for _ in 0..2 {
        ctx.run_ui(input.clone(), |ui| app.cable_generation_window(ui.ctx())).drop_without_applying_deltas();
    }
    assert!(app.cable_gen.show);
    let selected = selected_devices(&app.session, &app.editor.selection);
    let args = app.cable_gen.args(&app.session, &selected);
    let before = app.session.prj.cables.len();
    app.named_step(&ctx, "generate_lines", args).unwrap();
    assert!(app.session.prj.cables.len() > before && app.session.prj.cables.iter().any(|c| c.generated));
    app.session.undo();
    assert_eq!(app.session.prj.cables.len(), before);
}
