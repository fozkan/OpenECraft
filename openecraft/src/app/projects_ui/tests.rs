use super::*;
use super::super::test_steps::{one_step, project, refused};
use openecraft_core::{options, verify};
use crate::session::Session;
use openecraft_api::Plugins;
use serde_json::json;
use super::super::plugins_ui;

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

fn session() -> Session {
    Session::new(openecraft_core::sample::demo_project(), None)
}

fn step(session: &mut Session, step: Step) -> Result<Done, String> {
    projects_step(session, &plugins(), step)
}

/// Draws the pane as the dock does.
fn pane(app: &mut App, ui: &mut egui::Ui) {
    let out = projects_pane(&mut app.session, &app.plugins, &mut app.projects_ui, &mut app.editor.selection, ui);
    app.projects_asked(ui.ctx(), out);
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
        Step::Group("PLC".into(), "Control".into()),
        Step::SetActive("PLC".into(), false),
        Step::Assign("PLC".into(), vec![page]),
        Step::Unassign(vec![page]),
        Step::Remove("PLC".into()),
        Step::RemoveContent("PLC".into()),
        Step::AssignSection("PLC".into(), "Inputs".into(), vec![page]),
        Step::Section("PLC".into(), "Inputs".into(), None),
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
    assert!(app.is_leaving(), "it waits beside the window");
    while app.is_leaving() {
        app.go_on_leaving(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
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

#[test]
fn a_group_makes_its_options_a_choice_in_one_step_each() {
    let mut session = session();
    for name in ["230 V", "400 V"] {
        step(&mut session, Step::Define(name.into())).unwrap();
        one_step(&mut session, "define_model_option", |s| step(s, Step::Group(name.into(), " Voltage ".into()))).unwrap();
    }
    let active = |s: &Session| s.prj.model_options.options.iter().map(|o| (o.group.clone(), o.active)).collect::<Vec<_>>();
    assert_eq!(active(&session), [("Voltage".to_string(), true), ("Voltage".to_string(), false)]);
    one_step(&mut session, "set_model_option", |s| step(s, Step::SetActive("400 V".into(), true))).unwrap();
    assert_eq!(active(&session), [("Voltage".to_string(), false), ("Voltage".to_string(), true)]);
}

#[test]
fn the_pane_asks_what_becomes_of_the_content_of_a_switched_off_option() {
    fn at(shape: &egui::Shape, text: &str) -> Option<egui::Pos2> {
        match shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.rect.center().to_vec2()),
            egui::Shape::Vec(v) => v.iter().find_map(|s| at(s, text)),
            _ => None,
        }
    }
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(with_options_and_subproject(), None);
    app.projects_ui.tab = Tab::Options;
    let frame = |app: &mut App, events: Vec<egui::Event>, text: &str| {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600., 1200.))), events, ..Default::default() };
        let full = ctx.run_ui(input, |ui| pane(app, ui));
        let found = full.shapes.iter().find_map(|c| at(&c.shape, text));
        full.drop_without_applying_deltas();
        found
    };
    let click = |app: &mut App, text: &str| {
        for _ in 0..3 {
            frame(app, Vec::new(), text);
        }
        let Some(pos) = frame(app, Vec::new(), text) else { return false };
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(app, vec![egui::Event::PointerMoved(pos), button(true)], text);
        frame(app, vec![button(false)], text);
        frame(app, Vec::new(), text);
        true
    };
    // It never asks about an option that is on.
    app.projects_ui.option_leaving = Some("PLC".into());
    assert!(!click(&mut app, "Delete its content too"));
    assert!(app.projects_ui.option_leaving.is_none());
    step(&mut app.session, Step::SetActive("PLC".into(), false)).unwrap();
    let off = project(&app.session);
    app.projects_ui.option_leaving = Some("PLC".into());
    assert!(click(&mut app, "Cancel"));
    assert!(app.projects_ui.option_leaving.is_none() && project(&app.session) == off);
    app.projects_ui.option_leaving = Some("PLC".into());
    assert!(click(&mut app, "Delete its content too"));
    assert!(app.session.prj.model_options.options.is_empty() && app.session.prj.switched_off().next().is_none());
    assert_eq!(app.session.prj.pages.len(), off.pages.len());
}

#[test]
fn removing_an_option_with_its_content_is_one_step() {
    let mut session = session();
    let page = page_ids(&session)[1];
    step(&mut session, Step::Define("PLC".into())).unwrap();
    step(&mut session, Step::Assign("PLC".into(), vec![page])).unwrap();
    refused(&mut session, |s| step(s, Step::RemoveContent("PLC".into())));
    step(&mut session, Step::SetActive("PLC".into(), false)).unwrap();
    one_step(&mut session, "remove_model_option", |s| step(s, Step::RemoveContent("PLC".into()))).unwrap();
    assert!(session.prj.whole_pages().all(|p| p.id != page));
}

#[test]
fn a_group_typed_is_taken_when_its_field_is_left() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(with_options_and_subproject(), None);
    app.projects_ui.tab = Tab::Options;
    let frame = |app: &mut App, events: Vec<egui::Event>| {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600., 1200.))), events, ..Default::default() };
        ctx.run_ui(input, |ui| pane(app, ui)).drop_without_applying_deltas();
    };
    // What was typed stands in no field that has the keyboard: the row is scrolled away or another field was clicked.
    app.projects_ui.option_group = Some(("PLC".into(), " Control ".into()));
    frame(&mut app, Vec::new());
    assert_eq!(app.session.prj.model_options.options[0].group, "Control");
    assert!(app.projects_ui.option_group.is_none());
    // Escape keeps the group, and one of an option that is gone is forgotten.
    let rev = app.session.history.rev;
    let escape = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    app.projects_ui.option_group = Some(("PLC".into(), "Other".into()));
    frame(&mut app, vec![escape]);
    app.projects_ui.option_group = Some(("Gone".into(), "Other".into()));
    frame(&mut app, Vec::new());
    assert!(app.projects_ui.option_group.is_none());
    assert_eq!((app.session.prj.model_options.options[0].group.as_str(), app.session.history.rev), ("Control", rev));
}

#[test]
fn the_options_are_listed_by_group_and_filtered() {
    let mut prj = Project::new_default();
    for (name, group) in [("690 V", "Voltage"), ("Heater", ""), ("Star-delta", "Start"), ("400 V", "Voltage")] {
        options::define(&mut prj, name, "", "").unwrap();
        options::set_group(&mut prj, name, group).unwrap();
    }
    options::set_active(&mut prj, "690 V", false).unwrap();
    let rows = |text: &str, state| option_rows(&prj, text, state).into_iter().map(|(g, rows)| (g, rows.iter().map(|i| prj.model_options.options[*i].name.as_str()).collect::<Vec<_>>())).collect::<Vec<_>>();
    let (start, voltage) = ("Start".to_string(), "Voltage".to_string());
    assert_eq!(rows("", None), [(String::new(), vec!["Heater"]), (start.clone(), vec!["Star-delta"]), (voltage.clone(), vec!["690 V", "400 V"])]);
    assert_eq!(rows(" volt", Some(true)), [(voltage.clone(), vec!["400 V"])]);
    assert_eq!(rows("star", None), [(start, vec!["Star-delta"])]);
    assert_eq!(rows("", Some(false)), [(voltage, vec!["690 V"])]);
    assert!(rows("pump", None).is_empty());
}

#[test]
fn drawing_folded_and_filtered_options_writes_nothing() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = with_options_and_subproject();
    for name in ["230 V", "400 V"] {
        options::define(&mut prj, name, "", "").unwrap();
        options::set_group(&mut prj, name, "Voltage").unwrap();
    }
    app.replace_project(prj, None);
    app.projects_ui.tab = Tab::Options;
    let before = project(&app.session);
    for (filter, state, closed) in [("", None, false), ("", None, true), ("volt", None, true), ("volt", Some(false), false)] {
        app.projects_ui.option_filter = filter.into();
        app.projects_ui.option_state = state;
        app.projects_ui.closed_groups = if closed { ["Voltage".to_string()].into() } else { Default::default() };
        for _ in 0..2 {
            ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| pane(&mut app, ui)).drop_without_applying_deltas();
        }
    }
    app.session.commit(true);
    assert!(project(&app.session) == before);
}

#[test]
fn every_click_on_a_section_is_one_named_step() {
    let mut session = session();
    let page = page_ids(&session)[1];
    step(&mut session, Step::Define("PLC".into())).unwrap();
    one_step(&mut session, "assign_model_option", |s| step(s, Step::AssignSection("PLC".into(), " Inputs ".into(), vec![page]))).unwrap();
    let sections = |s: &Session| s.prj.model_options.options[0].sections.keys().cloned().collect::<Vec<_>>();
    assert_eq!(sections(&session), ["Inputs"]);
    one_step(&mut session, "set_model_option_section", |s| step(s, Step::Section("PLC".into(), "Inputs".into(), Some(" Outputs ".into())))).unwrap();
    assert_eq!(sections(&session), ["Outputs"]);
    refused(&mut session, |s| step(s, Step::Section("PLC".into(), "Inputs".into(), None)));
    one_step(&mut session, "set_model_option_section", |s| step(s, Step::Section("PLC".into(), "Outputs".into(), None))).unwrap();
    assert!(sections(&session).is_empty() && session.prj.model_options.options[0].members.contains(&page));
}

#[test]
fn a_section_name_typed_is_taken_when_its_field_is_left() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = with_options_and_subproject();
    let page = prj.pages[1].id;
    options::assign_to_section(&mut prj, "PLC", "Inputs", &[page]).unwrap();
    app.replace_project(prj, None);
    app.projects_ui.tab = Tab::Options;
    let mut typed = |name: &str| {
        app.projects_ui.section_name = Some(("PLC".into(), "Inputs".into(), name.into()));
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600., 1200.))), ..Default::default() };
        ctx.run_ui(input, |ui| pane(&mut app, ui)).drop_without_applying_deltas();
        assert!(app.projects_ui.section_name.is_none());
        (app.session.prj.model_options.options[0].sections.keys().cloned().collect::<Vec<_>>(), app.session.history.rev)
    };
    let (kept, rev) = typed("  ");
    assert_eq!(kept, ["Inputs"], "an empty name keeps the old one");
    let (named, after) = typed(" Outputs ");
    assert_eq!(named, ["Outputs"]);
    assert!(after != rev);
}
