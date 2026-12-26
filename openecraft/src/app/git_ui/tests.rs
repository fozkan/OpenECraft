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

/// Git branches shows the pane with them.
#[test]
fn the_branches_command_shows_the_pane() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(demo_project(), None);
    app.closed = false;
    let pane = Pane::Tool(ToolPane::Git);
    assert!(app.cmd_enabled(Cmd::GitBranches) && !app.floating.contains(&pane));
    app.run(&ctx, Cmd::GitBranches);
    assert!(app.floating.contains(&pane) || crate::dock::find(&app.dock, pane).is_some());
}

/// A switch of the git branch is taken by the frame, whether the Git pane is shown or not, with the views of the project.
#[test]
fn a_switched_branch_is_shown_without_the_pane() {
    use openecraft_core::store::{layout, ProjectFolder};
    let dir = std::env::temp_dir().join(format!("openecraft-git-switched-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir, &demo_project()).unwrap();
    let manifest = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let project = ProjectFolder::open(&manifest).unwrap().load().unwrap().project;
    app.replace_project(project.clone(), Some(manifest.display().to_string()));
    let item = app.session.prj.pages[0].symbols.first().map_or(1, |s| s.id);
    app.editor.selection.insert(item);
    let hold = app.session.hold_for_switch().unwrap();
    let mut other = project;
    other.info.name = "Other branch".into();
    ProjectFolder::open(&manifest).unwrap().save(&other).unwrap();
    hold.switched();
    drop(hold);
    app.serve_other_programs(&ctx);
    assert!(app.session.prj.info.name == "Other branch" && !app.session.has_switched() && app.editor.selection.is_empty());
    app.replace_project(demo_project(), None);
    let _ = std::fs::remove_dir_all(&dir);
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

/// Pull request shows the pane too.
#[test]
fn the_pull_request_command_shows_the_pane() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(demo_project(), None);
    app.closed = false;
    let pane = Pane::Tool(ToolPane::Git);
    assert!(app.cmd_enabled(Cmd::GitPullRequest) && !app.floating.contains(&pane));
    app.run(&ctx, Cmd::GitPullRequest);
    assert!(app.floating.contains(&pane) || crate::dock::find(&app.dock, pane).is_some());
}

/// Clone git repository is a dialog that needs no project; once the project of the clone is open the Git pane is shown.
#[test]
fn a_repository_is_cloned_without_a_project() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.closed = true;
    assert!(app.closed && app.cmd_enabled(Cmd::GitClone) && !app.git_clone.open);
    app.run(&ctx, Cmd::GitClone);
    assert!(app.git_clone.open);
    ctx.run_ui(egui::RawInput::default(), |ui| app.git_clone_window(ui.ctx())).drop_without_applying_deltas();
    assert!(app.git_clone.open && app.git_clone.runner.is_some());
    app.git_clone.open = false;
    app.git_clone.opening = Some("cloned.oecproj".into());
    app.git_clone_window(&ctx);
    let pane = Pane::Tool(ToolPane::Git);
    assert!(app.git_clone.opening.is_some() && !app.floating.contains(&pane), "not open yet");
    app.replace_project(demo_project(), Some("cloned.oecproj".into()));
    app.closed = false;
    app.git_clone_window(&ctx);
    assert!(app.git_clone.opening.is_none());
    assert!(app.floating.contains(&pane) || crate::dock::find(&app.dock, pane).is_some());
}
