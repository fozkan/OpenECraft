use crate::app::App;
use crate::commands::Cmd;
use crate::dock::{Pane, ToolPane};
use openecraft_core::compare::changes::Kind;
use openecraft_core::sample::demo_project;

/// The state is read when the pane is drawn, not when the project is opened.
#[test]
fn the_command_shows_the_pane() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(demo_project(), None);
    app.closed = false;
    let pane = Pane::Tool(ToolPane::Git);
    assert!(app.cmd_enabled(Cmd::Git) && !app.floating.contains(&pane));
    app.run(&ctx, Cmd::Git);
    assert!(app.floating.contains(&pane) || crate::dock::find(&app.dock, pane).is_some());
    ctx.run_ui(egui::RawInput::default(), |ui| app.floating_panes(ui.ctx())).drop_without_applying_deltas();
    assert!(app.git_ui.runner.is_some(), "the pane was drawn");
    assert!(app.cmd_enabled(Cmd::GitSetUp) && !app.git_ui.set_up_open);
    app.run(&ctx, Cmd::GitSetUp);
    assert!(app.git_ui.set_up_open);
}

/// Commit to git shows the pane and changes nothing itself.
#[test]
fn the_commit_command_shows_the_pane() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(demo_project(), None);
    app.closed = false;
    let pane = Pane::Tool(ToolPane::Git);
    assert!(app.cmd_enabled(Cmd::GitCommit) && !app.floating.contains(&pane));
    app.run(&ctx, Cmd::GitCommit);
    assert!(app.floating.contains(&pane) || crate::dock::find(&app.dock, pane).is_some());
    assert!(!app.git_ui.set_up_open);
}

/// Pull and push shows the pane too.
#[test]
fn the_sync_command_shows_the_pane() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(demo_project(), None);
    app.closed = false;
    let pane = Pane::Tool(ToolPane::Git);
    assert!(app.cmd_enabled(Cmd::GitSync) && !app.floating.contains(&pane));
    app.run(&ctx, Cmd::GitSync);
    assert!(app.floating.contains(&pane) || crate::dock::find(&app.dock, pane).is_some());
}

/// The object whose property was clicked in the Git pane is opened once it is found, and only once.
#[test]
fn the_compare_pane_shows_the_object_asked_for() {
    let ctx = egui::Context::default();
    let mut session = crate::session::Session::new(demo_project(), None);
    let mut before = demo_project();
    before.pages[1].symbols[0].pos.x += 10.0;
    let mut st = super::super::compare_ui::CompareUi::default();
    st.set_kept("Commit".into(), before);
    let id = session.prj.pages[1].symbols[0].id;
    let row = |st: &super::super::compare_ui::CompareUi| st.changes.iter().find(|c| c.kind == Kind::Changed && c.id == Some(id)).map(|c| (c.object, c.id, c.name.clone()));
    st.update(&session.prj, session.history.rev);
    st.show = row(&st);
    assert!(st.show.is_some());
    ctx.run_ui(egui::RawInput::default(), |ui| _ = super::super::compare_ui::compare_pane(&mut session, &mut st, "tester", ui)).drop_without_applying_deltas();
    assert!(st.show.is_none());
}
