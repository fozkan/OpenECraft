use super::*;
use openecraft_core::{options, verify};
use crate::session::Session;
use openecraft_api::Plugins;
use serde_json::json;
use super::super::plugins_ui;

fn project(session: &Session) -> Project {
    Project::clone(&session.prj)
}

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

fn session() -> Session {
    Session::new(openecraft_core::sample::demo_project(), None)
}

fn last_name(session: &Session) -> String {
    session.history.log().entries().last().map(|e| e.txn.command.clone()).unwrap_or_default()
}

/// Runs `f`, checks that it wrote one undo step named `name` that takes the project back exactly, and redoes it.
fn one_step<R>(session: &mut Session, name: &str, f: impl FnOnce(&mut Session) -> R) -> R {
    let before = project(session);
    let rev = session.history.rev;
    let r = f(session);
    let after = project(session);
    assert_ne!(after, before, "{name} changed the project");
    assert_eq!(session.history.rev, rev + 1, "{name}: one undo step");
    assert_eq!(last_name(session), name);
    session.undo();
    assert_eq!(project(session), before, "{name}: undo");
    session.redo();
    assert_eq!(project(session), after, "{name}: redo");
    r
}

fn step(session: &mut Session, step: Step) -> Result<Done, String> {
    projects_step(session, &plugins(), step)
}

/// Draws the pane as the dock does.
fn pane(app: &mut App, ui: &mut egui::Ui) {
    let out = projects_pane(&mut app.session, &app.plugins, &mut app.projects_ui, &mut app.editor.selection, ui);
    app.projects_asked(ui.ctx(), out);
}

/// Checks that `f` is refused and leaves the project and its history as they were.
fn refused<R: std::fmt::Debug>(session: &mut Session, f: impl FnOnce(&mut Session) -> Result<R, String>) -> String {
    let (before, rev) = (project(session), session.history.rev);
    let e = f(session).unwrap_err();
    assert_eq!(project(session), before);
    assert_eq!(session.history.rev, rev);
    assert!(!session.has_open_ops());
    e
}

fn page_ids(session: &Session) -> Vec<u64> {
    session.prj.pages.iter().filter(|p| p.kind.enclosure().is_none()).map(|p| p.id).collect()
}

/// A project with an option (description, condition) and a subproject taken out.
fn with_options_and_subproject() -> Project {
    let mut prj = openecraft_core::sample::demo_project();
    options::define(&mut prj, "PLC", "With PLC", "").unwrap();
    let page = prj.pages[1].id;
    options::assign(&mut prj, "PLC", &[page]).unwrap();
    let first = prj.pages[0].id;
    subproject::extract(&mut prj, "Ctrl", "Control", &[first], "2026-12-07").unwrap();
    prj
}

#[test]
fn drawing_every_tab_twice_writes_nothing() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(with_options_and_subproject(), None);
    let (before, rev) = (project(&app.session), app.session.history.rev);
    for tab in [Tab::Database, Tab::Subprojects, Tab::Options, Tab::Archive, Tab::Verification] {
        app.projects_ui.tab = tab;
        for _ in 0..2 {
            ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| {
                pane(&mut app, ui);
            })
            .drop_without_applying_deltas();
            assert!(!app.session.has_open_ops(), "{tab:?}: no open edit");
            app.session.commit(true);
        }
    }
    assert_eq!(app.session.history.rev, rev);
    assert_eq!(project(&app.session), before);
}

#[test]
fn every_click_on_model_options_is_one_named_step() {
    let mut session = session();
    let page = page_ids(&session)[1];
    one_step(&mut session, "define_model_option", |s| step(s, Step::Define(" PLC ".into()))).unwrap();
    assert_eq!(session.prj.model_options.options[0].name, "PLC");
    one_step(&mut session, "assign_model_option", |s| step(s, Step::Assign("PLC".into(), vec![page]))).unwrap();
    one_step(&mut session, "set_model_option", |s| step(s, Step::SetActive("PLC".into(), false))).unwrap();
    assert!(session.prj.pages.iter().all(|p| p.id != page), "the page is hidden");
    one_step(&mut session, "set_model_option", |s| step(s, Step::SetActive("PLC".into(), true))).unwrap();
    one_step(&mut session, "unassign_model_option", |s| step(s, Step::Unassign(vec![page]))).unwrap();
    one_step(&mut session, "remove_model_option", |s| step(s, Step::Remove("PLC".into()))).unwrap();
    assert!(session.prj.model_options.options.is_empty());
}

#[test]
fn adding_an_option_that_exists_keeps_its_description_and_condition() {
    let mut session = session();
    step(&mut session, Step::Define("PLC".into())).unwrap();
    open_model_options(&mut session, &[OptionFields { row: 0, name: "PLC".into(), description: "With PLC".into(), condition: String::new() }]).unwrap();
    session.commit(true);
    let rev = session.history.rev;
    step(&mut session, Step::Define("PLC".into())).unwrap();
    assert_eq!(session.prj.model_options.options[0].description, "With PLC");
    assert_eq!(session.history.rev, rev, "nothing changed, no step");
}

#[test]
fn applying_the_conditions_is_one_step_and_counts_the_options_switched() {
    let mut session = session();
    let p = plugins();
    plugins_ui::run_named(&mut session, &p, "set_option", json!({ "name": "X", "choices": "0,1", "value": "0" })).unwrap();
    plugins_ui::run_named(&mut session, &p, "define_model_option", json!({ "name": "PLC", "condition": "X=1" })).unwrap();
    let page = page_ids(&session)[1];
    step(&mut session, Step::Assign("PLC".into(), vec![page])).unwrap();
    let done = one_step(&mut session, "apply_model_options", |s| step(s, Step::ApplyConditions)).unwrap();
    assert_eq!(done, Done::Switched(1));
    assert!(!session.prj.model_options.options[0].active);
}

#[test]
fn the_batch_on_the_open_project_is_one_step_and_a_refused_one_changes_nothing() {
    let mut session = session();
    let mut b = Batch::default();
    b.set.insert("description".into(), "Pump station".into());
    let done = one_step(&mut session, "change_project_properties", |s| step(s, Step::Batch(b.clone()))).unwrap();
    assert_eq!(done, Done::Changes(1));
    assert_eq!(session.prj.info.description, "Pump station");
    let mut rename = Batch::default();
    rename.rename.push(("name".into(), "title".into()));
    refused(&mut session, |s| step(s, Step::Batch(rename)));
}

#[test]
fn taking_out_inserting_and_discarding_a_subproject_are_one_step_each() {
    let mut session = session();
    let pages = vec![page_ids(&session)[0]];
    let date = "2026-12-07".to_string();
    // As the pane does: the file from a copy, then the same step on the project.
    let mut copy = project(&session);
    let sub = subproject::extract(&mut copy, "Ctrl", "Control", &pages, &date).unwrap();
    let extract = Step::Extract { name: "Ctrl".into(), description: "Control".into(), pages: pages.clone(), date: date.clone() };
    one_step(&mut session, "extract_subproject", |s| step(s, extract)).unwrap();
    assert_eq!(project(&session), copy, "the project as the copy the file was made from");
    let done = one_step(&mut session, "insert_subproject", |s| step(s, Step::Insert(Box::new(sub), date.clone()))).unwrap();
    assert!(matches!(done, Done::Inserted(r) if r.name == "Ctrl" && r.pages_inserted == 1));
    let extract = Step::Extract { name: "Ctrl".into(), description: String::new(), pages, date };
    step(&mut session, extract).unwrap();
    one_step(&mut session, "discard_subproject", |s| step(s, Step::Discard("Ctrl".into()))).unwrap();
    assert!(session.prj.subprojects.children.is_empty());
    assert!(session.prj.pages.iter().all(|p| !p.locked));
}

#[test]
fn the_repair_is_one_step_and_gives_what_it_repaired() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.devices.insert("-Q99".into(), Default::default());
    let mut session = Session::new(prj, None);
    let done = one_step(&mut session, "check_project_data", |s| step(s, Step::Repair)).unwrap();
    assert!(matches!(done, Done::Repaired(r) if !r.is_empty()));
    let rev = session.history.rev;
    assert_eq!(step(&mut session, Step::Repair).unwrap(), Done::Repaired(Vec::new()));
    assert_eq!(session.history.rev, rev, "nothing to repair, no step");
}

#[test]
fn steps_that_cannot_be_made_change_nothing() {
    let mut session = session();
    step(&mut session, Step::Define("ALL".into())).unwrap();
    let all: Vec<u64> = session.prj.pages.iter().map(|p| p.id).collect();
    step(&mut session, Step::Assign("ALL".into(), all)).unwrap();
    refused(&mut session, |s| step(s, Step::SetActive("ALL".into(), false)));
    refused(&mut session, |s| step(s, Step::SetActive("missing".into(), true)));
    refused(&mut session, |s| step(s, Step::Define("  ".into())));
    refused(&mut session, |s| step(s, Step::Discard("missing".into())));
    let not_a_subproject = Box::new(openecraft_core::sample::demo_project());
    refused(&mut session, |s| step(s, Step::Insert(not_a_subproject, "2026-12-07".into())));
    refused(&mut session, |s| step(s, Step::Extract { name: "Ctrl".into(), description: String::new(), pages: Vec::new(), date: String::new() }));
}

#[test]
fn a_refused_click_keeps_what_the_pane_shows() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(with_options_and_subproject(), None);
    app.projects_ui.new_option = "Heater".into();
    app.projects_ui.repaired = vec!["kept".into()];
    app.projects_ui.result = Some(verify::verify_data(&app.session.prj));
    let (before, rev) = (project(&app.session), app.session.history.rev);
    app.run_projects_step(&ctx, Step::SetActive("missing".into(), false));
    app.run_projects_step(&ctx, Step::Insert(Box::new(openecraft_core::sample::demo_project()), "2026-12-07".into()));
    assert_eq!((project(&app.session), app.session.history.rev), (before, rev));
    assert_eq!(app.projects_ui.new_option, "Heater");
    assert_eq!(app.projects_ui.repaired, ["kept"]);
    assert!(app.projects_ui.result.is_some());
    // Added: the name typed is cleared.
    app.run_projects_step(&ctx, Step::Define("Heater".into()));
    assert!(app.projects_ui.new_option.is_empty());
}

#[test]
fn typing_a_description_or_condition_is_one_step_when_it_ends() {
    let mut session = Session::new(with_options_and_subproject(), None);
    let (before, rev) = (project(&session), session.history.rev);
    for text in ["W", "Wi", "With a PLC"] {
        open_model_options(&mut session, &[OptionFields { row: 0, name: "PLC".into(), description: text.into(), condition: String::new() }]).unwrap();
    }
    assert_eq!(session.history.rev, rev, "nothing committed while typing");
    assert!(session.commit(true));
    assert_eq!(session.history.rev, rev + 1);
    assert_eq!(session.prj.model_options.options[0].description, "With a PLC");
    session.undo();
    assert_eq!(project(&session), before);
    // The texts as they are open nothing.
    let same: Vec<OptionFields> = session.prj.model_options.options.iter().enumerate().map(|(row, o)| OptionFields { row, name: o.name.clone(), description: o.description.clone(), condition: o.condition.clone() }).collect();
    open_model_options(&mut session, &same).unwrap();
    assert!(!session.has_open_ops());
}

#[test]
fn typing_goes_to_the_option_of_the_name_when_the_row_moved_and_not_to_one_that_is_gone() {
    let mut session = Session::new(with_options_and_subproject(), None);
    step(&mut session, Step::Define("Heater".into())).unwrap();
    // The row 1 was typed into when PLC stood there.
    open_model_options(&mut session, &[OptionFields { row: 1, name: "PLC".into(), description: "Moved".into(), condition: String::new() }]).unwrap();
    session.commit(true);
    let names: Vec<(&str, &str)> = session.prj.model_options.options.iter().map(|o| (o.name.as_str(), o.description.as_str())).collect();
    assert_eq!(names, [("PLC", "Moved"), ("Heater", "")]);
    open_model_options(&mut session, &[OptionFields { row: 0, name: "Gone".into(), description: "x".into(), condition: String::new() }]).unwrap();
    assert!(!session.has_open_ops());
}

#[test]
fn a_click_commits_the_typing_before_it_as_a_step_of_its_own() {
    let mut session = Session::new(with_options_and_subproject(), None);
    open_model_options(&mut session, &[OptionFields { row: 0, name: "PLC".into(), description: "Typed".into(), condition: String::new() }]).unwrap();
    let rev = session.history.rev;
    step(&mut session, Step::Define("Heater".into())).unwrap();
    assert_eq!(session.history.rev, rev + 2);
    session.undo();
    assert_eq!(session.prj.model_options.options[0].description, "Typed");
    assert_eq!(session.prj.model_options.options.len(), 1);
}

#[test]
fn the_commands_with_the_project_management_plugin_switched_off_are_refused_and_change_nothing() {
    let mut p = plugins();
    p.set_enabled("management", false);
    assert!(!commands_on(&p));
    let mut prj = with_options_and_subproject();
    // A finding to repair.
    prj.devices.insert("-Q99".into(), Default::default());
    let mut session = Session::new(prj, None);
    let page = page_ids(&session)[1];
    let clicks = [
        Step::Discard("Ctrl".into()),
        Step::Define("Heater".into()),
        Step::SetActive("PLC".into(), false),
        Step::Assign("PLC".into(), vec![page]),
        Step::Unassign(vec![page]),
        Step::Remove("PLC".into()),
        Step::ApplyConditions,
        Step::Repair,
    ];
    for click in clicks {
        assert_eq!(refused(&mut session, |s| projects_step(s, &p, click)), plugin_off());
    }
    // The steps of the pane itself still work.
    let mut b = Batch::default();
    b.set.insert("description".into(), "Pump station".into());
    assert_eq!(projects_step(&mut session, &p, Step::Batch(b)), Ok(Done::Changes(1)));
}

/// Draws the Options tab, then types a letter into every widget it drew that takes the focus (one frame each), and
/// commits after each frame.
fn type_into_every_field(app: &mut App, ctx: &egui::Context) {
    let input = |events: Vec<egui::Event>| egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), events, ..Default::default() };
    app.projects_ui.tab = Tab::Options;
    ctx.run_ui(input(Vec::new()), |ui| pane(app, ui)).drop_without_applying_deltas();
    let ids: Vec<egui::Id> = ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, ws)| ws.iter().map(|w| w.id)).collect());
    assert!(!ids.is_empty());
    for id in ids {
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.run_ui(input(Vec::new()), |ui| pane(app, ui)).drop_without_applying_deltas();
        ctx.run_ui(input(vec![egui::Event::Text("X".into())]), |ui| pane(app, ui)).drop_without_applying_deltas();
        app.session.commit(true);
    }
}

#[test]
fn the_description_and_condition_are_read_only_with_the_plugin_switched_off() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(with_options_and_subproject(), None);
    app.plugins.set_enabled("management", false);
    let (before, rev) = (project(&app.session), app.session.history.rev);
    type_into_every_field(&mut app, &ctx);
    assert_eq!((project(&app.session), app.session.history.rev), (before, rev));
    // The same typing with the plugin on changes the option: the fields were typed into.
    app.plugins.set_enabled("management", true);
    type_into_every_field(&mut app, &ctx);
    let o = &app.session.prj.model_options.options[0];
    assert!(o.description.contains('X') || o.condition.contains('X'), "{o:?}");
}

#[test]
fn drawing_with_the_plugin_switched_off_writes_nothing() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.plugins.set_enabled("management", false);
    app.replace_project(with_options_and_subproject(), None);
    let (before, rev) = (project(&app.session), app.session.history.rev);
    for tab in [Tab::Subprojects, Tab::Options] {
        app.projects_ui.tab = tab;
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| {
            pane(&mut app, ui);
        })
        .drop_without_applying_deltas();
        app.session.commit(true);
    }
    assert_eq!((project(&app.session), app.session.history.rev), (before, rev));
}

/// Files read by the window may be those of a project open here, in front or in another window,
/// whose fold is still being written.
#[test]
fn reading_the_folder_of_an_open_project_waits_for_its_fold() {
    let dir = std::env::temp_dir().join(format!("openecraft-read-during-fold-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("from").join("plant").join("plant.oecproj");
    openecraft_core::store::ProjectFolderStore::create(&file, &openecraft_core::sample::demo_project()).unwrap();
    let prj = openecraft_core::projects::read_path(&file).unwrap().0;
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(prj, Some(file.display().to_string()));
    app.session.set_runner(Some(openecraft_jobs::Runner::new(
        |work| drop(std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            work();
        })),
        || {},
    )));
    app.session.set_fold_times(openecraft_session::session::FoldTimes { idle: std::time::Duration::ZERO, longest: std::time::Duration::ZERO });
    let rename = |s: &mut Session, name: &str| {
        s.edit(openecraft_core::engine::Origin::Editor, "rename", |p| p.info.name = name.into());
        s.fold_when_due();
        assert!(s.is_folding());
    };
    let (path, from) = (file.display().to_string(), dir.join("from").display().to_string());
    rename(&mut app.session, "Scanned");
    app.scan_folders(&[from]);
    assert_eq!(app.projects_ui.db.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Scanned"]);
    rename(&mut app.session, "Compared");
    app.file_loaded(&ctx, io::Loaded { name: path.clone(), purpose: Purpose::Compare, bytes: Vec::new(), folder: None, handle: None });
    assert!(!app.session.is_folding());
    // Its window is not the one in front.
    app.open_project_window(Project::new_default(), None);
    app.activate(*app.projects.ids().last().unwrap());
    let parked = app.parked.iter_mut().find(|p| p.session.file_name.as_ref() == Some(&path)).unwrap();
    rename(&mut parked.session, "Copied");
    std::fs::create_dir_all(dir.join("to")).unwrap();
    app.copy_projects(&[path], &dir.join("to").display().to_string());
    let copy = openecraft_ui::io::files_in(&dir.join("to").display().to_string(), projects::is_project_file);
    assert_eq!(copy.iter().map(|p| openecraft_core::projects::Entry::load(p, None).name).collect::<Vec<_>>(), ["Copied"], "{:?}", app.projects_ui.log);
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_selected_projects_are_copied_into_a_folder_with_the_scope_chosen() {
    let dir = std::env::temp_dir().join(format!("openecraft-copy-selected-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("to")).unwrap();
    let prj = openecraft_core::sample::demo_project();
    let paths: Vec<String> = ["a.oec", "b.oec"].iter().map(|f| {
        let path = dir.join(f);
        std::fs::write(&path, prj.to_json()).unwrap();
        path.display().to_string()
    }).collect();
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx));
    app.projects_ui.copy_scope = openecraft_core::project_copy::Scope::HeaderOnly;
    let to = dir.join("to").display().to_string();
    app.copy_projects(&paths, &to);
    assert_eq!(app.projects_ui.log.len(), 2, "{:?}", app.projects_ui.log);
    for f in ["a.oec", "b.oec"] {
        let (copy, _, _) = openecraft_core::projects::read_path(&dir.join("to").join(f)).unwrap();
        assert!(copy.devices.is_empty() && copy.pages.len() == 1, "{f}");
    }
    // Copied again: refused, nothing is written over.
    app.copy_projects(&paths[..1], &to);
    assert!(app.projects_ui.log[0].starts_with(&format!("{}: ", paths[0])) && app.projects_ui.log[0].contains("exists already"), "{:?}", app.projects_ui.log);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_pane_runs_its_clicks_without_the_app_and_gives_back_the_rest() {
    use super::super::test_steps::click;
    let ctx = egui::Context::default();
    let (mut session, plugins) = (session(), plugins());
    let page = page_ids(&session)[1];
    let mut selection = std::collections::BTreeSet::from([page]);
    step(&mut session, Step::Define("PLC".into())).unwrap();
    let mut st = ProjectsUi { tab: Tab::Options, ..Default::default() };
    let out = one_step(&mut session, "assign_model_option", |s| click(&ctx, tr("Assign selection"), |ui| projects_pane(s, &plugins, &mut st, &mut selection, ui)));
    assert!(out.notices.is_empty() && out.action.is_none());
    // What a step hides is no longer selected; a refused one is told and changes nothing.
    assert_eq!(run_step(&mut session, &plugins, &mut st, &mut selection, Step::SetActive("PLC".into(), false)), None);
    assert!(selection.is_empty());
    let (before, rev) = (project(&session), session.history.rev);
    assert!(run_step(&mut session, &plugins, &mut st, &mut selection, Step::SetActive("missing".into(), false)).is_some());
    st.tab = Tab::Subprojects;
    let out = click(&ctx, tr("Insert edited subproject…"), |ui| projects_pane(&mut session, &plugins, &mut st, &mut selection, ui));
    assert!(matches!(out.action, Some(Action::Insert)));
    st.tab = Tab::Verification;
    click(&ctx, tr("Verify project"), |ui| projects_pane(&mut session, &plugins, &mut st, &mut selection, ui));
    assert!(st.result.is_some());
    assert_eq!((project(&session), session.history.rev), (before, rev));
}
