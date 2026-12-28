use super::*;
use super::super::tests::{errors, one_named_step, snapshot};
use openecraft_core::store::ProjectStore;
// uses of the module

/// The editor with the demo project open on its second page.
fn app() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    app.closed = false;
    app.session.analysis = openecraft_analysis::builtin_analysis(&app.session.prj);
    app.session.page = 1;
    (app, ctx)
}

fn layouts(dxf: &str) -> usize {
    dxf.matches("AcDbLayout").count()
}

#[test]
fn sheets_of_all_pages_from_the_export_form() {
    let (mut app, ctx) = app();
    let e = app.plugins.exporter("dxf").cloned().unwrap();
    app.run_exporter(&ctx, &e, None);
    let (e, lang, mut texts) = app.export_form.take().expect("the form of the DXF export");
    let current = app.session.prj.pages[1].name.clone();
    let field = |name: &str| e.params.iter().position(|p| p.name == name).unwrap();
    assert_eq!(texts[field("page")], current, "the form starts with the current page");
    // Sheets with the page cleared: every page in one drawing.
    texts[field("page")].clear();
    texts[field("sheets")] = "true".into();
    let (name, args) = app.export_form_args(&e, lang.as_deref(), &texts).unwrap();
    assert!(!args.contains_key("page") && !name.contains("_page_"), "{name} {args:?}");
    let run = |args: &Map<String, serde_json::Value>| match (e.run)(&app.session.prj, &app.session.analysis, &Args(args)).unwrap().content {
        openecraft_api::Export::Text(t) => t,
        openecraft_api::Export::Binary(_) => panic!("DXF is text"),
    };
    let all = run(&args);
    let pages: Vec<usize> = (0..app.session.prj.pages.len()).collect();
    assert_eq!(layouts(&all), layouts(&openecraft_dwg::dwg::sheets_dxf(&app.session.prj, &app.session.analysis, &pages, true, Default::default()).unwrap()));
    // With the page kept, that page alone, named in the file name.
    texts[field("page")] = current.clone();
    let (name, args) = app.export_form_args(&e, lang.as_deref(), &texts).unwrap();
    assert_eq!(args["page"], current.as_str());
    assert!(name.ends_with(&format!("_page_{current}.dxf")), "{name}");
    assert!(layouts(&run(&args)) < layouts(&all));
    // Without the form the current page is exported as before.
    let (name, args) = app.export_args(&e, None, Map::new(), true);
    assert_eq!(args["page"], current.as_str());
    assert!(name.contains("_page_"));
}

#[test]
fn a_working_section_chosen_for_a_drawing_gives_its_pages_and_not_the_open_one() {
    use openecraft_core::forms::{ReportRoot, ViewDef};
    let (mut app, _ctx) = app();
    // The section holds the third page, the second one is open.
    let filter = format!("page.name = \"{}\"", app.session.prj.pages[2].name);
    let mut prj = openecraft_core::sample::demo_project();
    prj.forms.view_defs.push(ViewDef { name: "third".into(), root: ReportRoot::Page, filter, working_section: true, ..Default::default() });
    app.session = crate::session::Session::new(prj, None);
    app.session.analysis = openecraft_analysis::builtin_analysis(&app.session.prj);
    app.session.page = 1;
    let e = app.plugins.exporter("dxf").cloned().unwrap();
    let write = |args: Map<String, serde_json::Value>| match (e.run)(&app.session.prj, &app.session.analysis, &Args(&args)).unwrap().content {
        openecraft_api::Export::Text(t) => t,
        openecraft_api::Export::Binary(_) => panic!("DXF is text"),
    };
    let third = write([("page".to_string(), app.session.prj.pages[2].name.clone().into())].into_iter().collect());
    // An export profile and the export form.
    let section: Map<String, serde_json::Value> = [("working_section".to_string(), "third".into())].into_iter().collect();
    let (name, args) = app.export_args(&e, None, section, true);
    assert!(!name.contains("_page_"), "{name}");
    assert_eq!(write(args), third);
    let mut texts: Vec<String> = e.params.iter().map(|p| match p.name.as_ref() {
        "page" => app.session.prj.pages[1].name.clone(),
        "working_section" => "third".into(),
        _ => String::new(),
    }).collect();
    clear_page(&e, &mut texts);
    let (_, args) = app.export_form_args(&e, None, &texts).unwrap();
    assert_eq!(write(args), third);
}

#[test]
fn opening_a_newer_project_keeps_the_open_one() {
    use openecraft_core::model::NEWEST_FORMAT;
    let (mut app, ctx) = app();
    app.session.file_name = Some("open.oec".into());
    let prj = openecraft_core::sample::demo_project();
    let text = prj.to_json().replacen(&format!("\"format\": {},", prj.file_format().number()), &format!("\"format\": {},", (NEWEST_FORMAT + 1).number()), 1);
    // A project file, and a folder picked in the browser.
    let folder: Vec<(String, Vec<u8>)> = openecraft_core::storage::split(&prj).unwrap().into_iter()
        .map(|(name, content)| {
            if name != openecraft_core::storage::INDEX {
                return (format!("plant/{name}"), content);
            }
            let mut index: serde_json::Value = serde_json::from_slice(&content).unwrap();
            index["project"]["format"] = (NEWEST_FORMAT + 1).into();
            ("plant/plant.oecp".into(), serde_json::to_vec(&index).unwrap())
        })
        .collect();
    for (name, bytes, folder) in [("newer.oec", text.into_bytes(), None), ("plant.oecp", Vec::new(), Some(folder))] {
        let mut loaded = Loaded { purpose: Purpose::Project, name: name.into(), bytes, folder, handle: None };
        let pages = app.session.prj.pages.len();
        app.open_loaded_project(&ctx, &mut loaded, false);
        assert_eq!(app.session.prj.pages.len(), pages, "{name}");
        assert_eq!(app.session.file_name.as_deref(), Some("open.oec"), "{name}");
        assert!(!app.editor.read_only, "{name}");
        let message = app.messages.last().unwrap();
        assert!(message.level == crate::style::Level::Error && message.detail.contains("newer version"), "{name}: {}", message.detail);
        app.messages.clear();
    }
}

/// A project file of format 0.
const OLD: &str = r#"{ "info": { "name": "Old" }, "pages": [], "next_id": 1 }"#;

/// A folder of its own for the test with the project file `<stem>.oec` of format 0 in it.
fn older_file(test: &str, stem: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("openecraft-upgrade-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(format!("{stem}.oec"));
    std::fs::write(&file, OLD).unwrap();
    (dir, file)
}

fn load(file: &std::path::Path, purpose: Purpose) -> Loaded {
    Loaded { purpose, name: file.display().to_string(), bytes: std::fs::read(file).unwrap(), folder: None, handle: None }
}

#[test]
fn an_older_project_opens_only_after_the_upgrade_is_agreed() {
    let (dir, file) = older_file("agree", "old");
    let backup = dir.join("old.oec.format0.bak");
    let (mut app, ctx) = app();
    app.session.file_name = Some("open.oec".into());
    let name = app.session.prj.info.name.clone();
    // Cancel: the open project, its file and the older file stay as they were, no copy is made.
    app.open_loaded_project(&ctx, &mut load(&file, Purpose::Project), false);
    let up = app.upgrade.discard().expect("the question waits");
    assert!(up.question.contains("old.oec.format0.bak"), "{}", up.question);
    (up.decline)(&mut app);
    assert_eq!((app.session.prj.info.name.as_str(), app.session.file_name.as_deref()), (name.as_str(), Some("open.oec")));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), OLD);
    assert!(!backup.exists());
    // Upgrade: the original as it was read is kept beside it, then the project opens, even
    // when the file changed while the question waited.
    app.open_loaded_project(&ctx, &mut load(&file, Purpose::Project), false);
    std::fs::write(&file, "changed meanwhile").unwrap();
    let up = app.upgrade.discard().unwrap();
    app.messages.clear();
    app.agree_upgrade(&ctx, up);
    assert_eq!(app.messages.len(), 1, "one message: {:?}", app.messages.iter().map(|m| &m.text).collect::<Vec<_>>());
    assert_eq!(app.session.prj.info.name, "Old");
    assert_eq!(app.session.file_name.as_deref(), Some(file.display().to_string().as_str()));
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), OLD);
    // A project of the current format opens without the question.
    let current = dir.join("current.oec");
    std::fs::write(&current, openecraft_core::sample::demo_project().to_json()).unwrap();
    app.messages.clear();
    app.open_loaded_project(&ctx, &mut load(&current, Purpose::Project), false);
    assert!(app.upgrade.pending().is_none());
    assert_eq!(app.messages.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["Opened current.oec"]);
    assert_eq!(app.session.file_name.as_deref(), Some(current.display().to_string().as_str()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_window_of_an_older_project_opens_after_the_upgrade() {
    let (dir, file) = older_file("window", "old");
    let (mut app, ctx) = app();
    let windows = app.parked.len();
    app.open_loaded_project(&ctx, &mut load(&file, Purpose::ProjectInWindow), true);
    assert_eq!(app.parked.len(), windows);
    let up = app.upgrade.discard().unwrap();
    app.agree_upgrade(&ctx, up);
    assert_eq!(app.parked.len(), windows + 1);
    assert!(dir.join("old.oec.format0.bak").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_older_project_whose_original_cannot_be_kept_is_not_opened() {
    // The name of the copy is longer than file systems allow (255 characters).
    let (dir, file) = older_file("fail", &"x".repeat(243));
    let (mut app, ctx) = app();
    app.session.file_name = Some("open.oec".into());
    let pages = app.session.prj.pages.len();
    app.open_loaded_project(&ctx, &mut load(&file, Purpose::Project), false);
    let up = app.upgrade.discard().unwrap();
    app.agree_upgrade(&ctx, up);
    assert_eq!((app.session.prj.pages.len(), app.session.file_name.as_deref()), (pages, Some("open.oec")));
    assert!(app.messages.last().is_some_and(|m| m.level == crate::style::Level::Error), "{:?}", app.messages.last().map(|m| &m.text));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), OLD);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_picked_folder_of_an_older_format_asks_and_keeps_no_copy() {
    let folder: Vec<(String, Vec<u8>)> = openecraft_core::storage::split(&openecraft_core::sample::demo_project()).unwrap().into_iter()
        .map(|(name, content)| {
            if name != openecraft_core::storage::INDEX {
                return (format!("plant/{name}"), content);
            }
            let mut index: serde_json::Value = serde_json::from_slice(&content).unwrap();
            index["project"]["format"] = 2.into();
            ("plant/plant.oecp".into(), serde_json::to_vec(&index).unwrap())
        })
        .collect();
    let (mut app, ctx) = app();
    app.session.file_name = Some("open.oec".into());
    let mut loaded = Loaded { purpose: Purpose::Project, name: "plant.oecp".into(), bytes: Vec::new(), folder: Some(folder), handle: None };
    app.open_loaded_project(&ctx, &mut loaded, false);
    let up = app.upgrade.discard().expect("the question waits");
    assert!(matches!(up.keep, Keep::Stays) && up.conv.from == 2);
    assert_eq!(app.session.file_name.as_deref(), Some("open.oec"));
    app.agree_upgrade(&ctx, up);
    assert_eq!(app.session.file_name, None, "saving downloads a project file");
}

#[test]
fn an_older_project_with_a_backup_of_another_original_keeps_its_own() {
    let (dir, file) = older_file("other-backup", "old");
    std::fs::write(dir.join("old.oec.format0.bak"), "the first original").unwrap();
    let (mut app, ctx) = app();
    app.open_loaded_project(&ctx, &mut load(&file, Purpose::Project), false);
    let up = app.upgrade.discard().unwrap();
    assert!(up.question.contains("old.oec.format0.1.bak"), "{}", up.question);
    app.agree_upgrade(&ctx, up);
    assert_eq!(std::fs::read_to_string(dir.join("old.oec.format0.bak")).unwrap(), "the first original");
    assert_eq!(std::fs::read_to_string(dir.join("old.oec.format0.1.bak")).unwrap(), OLD);
    // The same original again: its backup is kept once.
    app.open_loaded_project(&ctx, &mut load(&file, Purpose::Project), false);
    let up = app.upgrade.discard().unwrap();
    assert!(up.question.contains("old.oec.format0.1.bak"), "{}", up.question);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file dropped onto the window, as the desktop hands it over.
#[derive(Debug)]
struct Dropped(std::path::PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

fn dropped(path: std::path::PathBuf) -> egui::DroppedFileHandle {
    std::sync::Arc::new(Dropped(path))
}

#[test]
fn a_project_file_or_folder_dropped_onto_the_window_opens() {
    let dir = std::env::temp_dir().join(format!("openecraft-drop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut prj = openecraft_core::sample::demo_project();
    prj.info.name = "Dropped file".into();
    let file = dir.join("dropped.oec");
    std::fs::write(&file, prj.to_json()).unwrap();
    prj.info.name = "Dropped folder".into();
    let manifest = dir.join("folder").join("Dropped.oecproj");
    openecraft_core::store::ProjectFolderStore::create(&manifest, &prj).unwrap();
    std::fs::write(dir.join("notes.txt"), "x").unwrap();
    std::fs::write(dir.join("photo.png"), "x").unwrap();

    let (mut app, ctx) = app();
    // Other files are named, the project stays.
    let (before, file_before) = (app.session.prj.clone(), app.session.file_name.clone());
    app.open_dropped(&ctx, vec![dropped(dir.join("notes.txt"))], None);
    app.poll_loaded(&ctx);
    assert_eq!(app.session.prj, before);
    assert_eq!(app.session.file_name, file_before);
    assert!(app.messages.last().unwrap().text.starts_with("notes.txt is not a project"));
    app.open_dropped(&ctx, vec![dropped(dir.join("notes.txt")), dropped(dir.join("photo.png"))], None);
    assert!(app.messages.last().unwrap().text.starts_with("notes.txt, photo.png are not projects"), "{}", app.messages.last().unwrap().text);
    assert_eq!(app.session.prj, before);
    // The first project among the dropped files opens.
    app.open_dropped(&ctx, vec![dropped(dir.join("notes.txt")), dropped(file.clone())], None);
    app.poll_loaded(&ctx);
    assert_eq!(app.session.prj.info.name, "Dropped file");
    assert_eq!(app.session.file_name.as_deref(), Some(file.display().to_string().as_str()));
    // A dropped folder opens the project folder in it.
    app.open_dropped(&ctx, vec![dropped(dir.join("folder"))], None);
    app.poll_loaded(&ctx);
    assert!(app.reading.is_some(), "a project folder is read beside the window");
    app.finish_reading(&ctx);
    assert_eq!(app.session.prj.info.name, "Dropped folder");
    assert_eq!(app.session.file_name.as_deref(), Some(manifest.display().to_string().as_str()));

    // With unsaved changes the question comes first.
    let (mut app, ctx) = self::app();
    app.session.prj.test_edit().info.company = "Changed".into();
    app.session.commit(true);
    assert!(app.session.dirty());
    app.open_dropped(&ctx, vec![dropped(file.clone())], None);
    assert!(matches!(app.discard.pending(), Some(Replace::Dropped(..))));
    assert_eq!(app.session.prj.info.company, "Changed");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_dropped_project_replaces_the_project_of_the_window_it_lands_on() {
    use crate::projects::MAIN;
    let dir = std::env::temp_dir().join(format!("openecraft-drop-window-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut prj = Project::new_default();
    let (first, again) = (dir.join("first.oec"), dir.join("again.oec"));
    prj.info.name = "Dropped first".into();
    std::fs::write(&first, prj.to_json()).unwrap();
    prj.info.name = "Dropped again".into();
    std::fs::write(&again, prj.to_json()).unwrap();

    let (mut app, ctx) = app();
    app.own_windows = true;
    let mut second = Project::new_default();
    second.info.name = "Second".into();
    app.open_project_window(second, None);
    let n = *app.projects.ids().last().unwrap();
    let window = app.shell.windows.of_project(n).unwrap();
    // The window of the second project is in front; dropped onto the main window, the
    // main project is replaced.
    app.projects.focus(&app.shell.windows, Some(window));
    app.activate(n);
    app.open_dropped(&ctx, vec![dropped(first.clone())], None);
    app.poll_loaded(&ctx);
    assert_eq!((app.current, app.projects.front), (MAIN, MAIN));
    assert_eq!(app.session.prj.info.name, "Dropped first");
    assert_eq!(app.project_label(n), "Second");
    // Dropped onto the window of the second project, that one is replaced.
    app.open_dropped(&ctx, vec![dropped(again.clone())], Some(window));
    app.poll_loaded(&ctx);
    assert_eq!(app.current, n);
    assert_eq!(app.session.prj.info.name, "Dropped again");
    assert_eq!(app.project_label(MAIN), "Dropped first");
    // A window of panes of the project in front replaces that one.
    let nav = Pane::Navigator(crate::dock::LeftTab::Devices);
    let panes = app.shell.windows.open(&mut app.dock, nav).unwrap();
    app.bring_to_front(MAIN);
    app.open_dropped(&ctx, vec![dropped(again.clone())], Some(panes));
    app.poll_loaded(&ctx);
    assert_eq!((app.current, app.session.prj.info.name.as_str()), (MAIN, "Dropped again"));
    // A window of panes of two projects (the page shows the main one, the navigator the one
    // in front) is named, nothing is replaced.
    assert!(app.shell.windows.move_to(&mut app.dock, Pane::Page, panes));
    app.bring_to_front(n);
    let messages = app.messages.len();
    app.open_dropped(&ctx, vec![dropped(first.clone())], Some(panes));
    app.poll_loaded(&ctx);
    assert_eq!(app.project_label(n), "Dropped again");
    assert_eq!(app.project_label(MAIN), "Dropped again");
    assert!(app.messages.last().unwrap().text.contains("several projects"));
    // A window that is gone takes what was dropped onto it along.
    app.open_dropped(&ctx, vec![dropped(first.clone())], Some(panes + 100));
    assert_eq!(app.messages.len(), messages + 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_question_about_a_drop_onto_a_window_is_about_the_project_of_that_window() {
    use crate::projects::MAIN;
    let dir = std::env::temp_dir().join(format!("openecraft-drop-question-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("b.oec");
    let mut prj = Project::new_default();
    prj.info.name = "Dropped B".into();
    std::fs::write(&file, prj.to_json()).unwrap();

    let (mut app, ctx) = app();
    app.own_windows = true;
    let mut second = Project::new_default();
    second.info.name = "Second".into();
    app.open_project_window(second, None);
    let n = *app.projects.ids().last().unwrap();
    let window = app.shell.windows.of_project(n).unwrap();
    app.bring_to_front(n);
    app.session.prj.test_edit().info.company = "Unsaved".into();
    app.session.commit(true);
    app.open_dropped(&ctx, vec![dropped(file.clone())], Some(window));
    assert!(matches!(app.discard.pending(), Some(Replace::Dropped(p, ..)) if *p == n));
    // The question is answered in the main window: the main project comes to the front.
    app.bring_to_front(MAIN);
    let main_before = app.session.prj.clone();
    // A drop meanwhile leaves the question as it is.
    app.open_dropped(&ctx, vec![dropped(file.clone())], None);
    assert!(app.messages.last().unwrap().text.contains("Answer the open question first"));
    assert!(matches!(app.discard.pending(), Some(Replace::Dropped(p, ..)) if *p == n));
    assert_eq!(app.current, MAIN);
    // Discard: the project of the window is replaced, the main one stays.
    let r = app.discard.discard().unwrap();
    app.perform(&ctx, r);
    app.poll_loaded(&ctx);
    assert_eq!(app.project_label(n), "Dropped B");
    app.bring_to_front(MAIN);
    assert_eq!(app.session.prj, main_before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_drop_never_replaces_an_action_waiting_for_its_answer() {
    let (mut app, ctx) = app();
    let file = std::env::temp_dir().join(format!("openecraft-drop-close-{}.oec", std::process::id()));
    std::fs::write(&file, Project::new_default().to_json()).unwrap();
    app.session.prj.test_edit().info.company = "Unsaved".into();
    app.session.commit(true);
    app.request_replace(&ctx, Replace::Close { restart: false });
    let (current, front) = (app.current, app.projects.front);
    app.open_dropped(&ctx, vec![dropped(file.clone())], None);
    assert!(matches!(app.discard.pending(), Some(Replace::Close { .. })));
    assert_eq!((app.current, app.projects.front), (current, front));
    let _ = std::fs::remove_file(&file);
}

#[test]
fn copy_project_names_the_file_after_the_copy_and_holds_what_the_scope_takes() {
    use openecraft_core::project_copy::Scope;
    let (mut app, ctx) = app();
    app.run(&ctx, Cmd::CopyProject);
    let (project, mut c) = app.copy_project.clone().expect("the dialog opens");
    assert_eq!(project, app.current);
    assert_eq!((c.name.as_str(), c.scope), ("Demo conveyor copy", Scope::Full));
    assert!(c.problem().is_none());
    // Any name will do; the file gets `_` in place of the characters file systems refuse.
    c.name = "Line <4>: A/B".into();
    assert!(c.problem().is_none());
    assert_eq!(c.file_name("oec"), "Line _4__ A_B.oec");
    assert_eq!(c.copy(&app.session.prj).unwrap().info.name, "Line <4>: A/B");
    c.name = "  ".into();
    assert!(c.problem().is_some() && c.copy(&app.session.prj).is_err());

    // The copy holds only what the scope takes; the open project stays.
    let dir = std::env::temp_dir().join(format!("openecraft-copy-dialog-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let before = app.session.prj.clone();
    for scope in Scope::ALL {
        c = CopyProject { name: format!("Copy {}", scope.key()), scope };
        let path = dir.join(c.file_name("oec"));
        app.write_copy(&ctx, &c, Some(path.display().to_string()));
        let (copy, _, _) = openecraft_core::projects::read_path(&path).unwrap();
        assert_eq!(copy.info.name, c.name);
        assert!(copy.pages.iter().all(|p| scope.keeps(p.kind)) || scope == Scope::HeaderOnly, "{scope:?}");
        let expected = openecraft_core::project_copy::copy(&before, scope).pages.len();
        assert_eq!(copy.pages.len(), expected, "{scope:?}");
    }
    assert!(app.messages.last().unwrap().text.contains("Copy interactive.oec"));
    // A project folder goes into a folder of its own: the folder chosen holds files.
    c.name = "Folder copy".into();
    app.write_copy(&ctx, &c, Some(dir.join("Folder copy.oecproj").display().to_string()));
    assert!(dir.join("Folder copy").join("Folder copy.oecproj").is_file());
    assert!(!dir.join("Folder copy.oecproj").exists());
    assert_eq!(app.session.prj, before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_copy_never_writes_over_the_open_project_or_another_file() {
    let (mut app, ctx) = app();
    let dir = std::env::temp_dir().join(format!("openecraft-copy-over-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let own = dir.join("Plant.oec");
    let saved = app.session.prj.to_json();
    std::fs::write(&own, &saved).unwrap();
    app.session.file_name = Some(own.display().to_string());
    let c = CopyProject { name: "Plant".into(), scope: openecraft_core::project_copy::Scope::HeaderOnly };
    app.write_copy(&ctx, &c, Some(own.display().to_string()));
    assert_eq!(std::fs::read_to_string(&own).unwrap(), saved, "the open project's file is unchanged");
    assert!(app.messages.last().unwrap().text.contains("nothing was written over"));
    // Nor the index of a split project.
    let index = dir.join("split").join("Plant.oecp");
    openecraft_core::store::FolderStore::create(&index, &app.session.prj).unwrap();
    let files = std::fs::read_dir(index.parent().unwrap()).unwrap().count();
    app.write_copy(&ctx, &c, Some(index.display().to_string()));
    assert_eq!(std::fs::read_dir(index.parent().unwrap()).unwrap().count(), files);
    assert!(openecraft_core::projects::read_path(&index).unwrap().0.pages.len() > 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_copy_dialog_copies_the_project_it_was_opened_for_and_closes_with_it() {
    let (mut app, ctx) = app();
    app.own_windows = true;
    app.run(&ctx, Cmd::CopyProject);
    let mut other = Project::new_default();
    other.info.name = "Other".into();
    app.open_project_window(other, None);
    let n = *app.projects.ids().last().unwrap();
    app.activate(n);
    // The dialog is drawn while the other project is in front: it stays the dialog of the first.
    ctx.run_ui(egui::RawInput::default(), |ui| app.copy_project_window(ui.ctx())).drop_without_applying_deltas();
    let (project, c) = app.copy_project.clone().expect("still open");
    assert_eq!((project, c.name.as_str()), (crate::projects::MAIN, "Demo conveyor copy"));
    // Copied with the other project in front, the copy is of the first.
    let dir = std::env::temp_dir().join(format!("openecraft-copy-bound-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bound.oec");
    app.copy_with(&ctx, project, &c, Some(path.display().to_string()));
    assert_eq!(app.current, n, "the project in front stays");
    let (copy, _, _) = openecraft_core::projects::read_path(&path).unwrap();
    assert_eq!((copy.info.name.as_str(), copy.pages.len()), ("Demo conveyor copy", openecraft_core::sample::demo_project().pages.len()));
    let _ = std::fs::remove_dir_all(&dir);
    // Its project is replaced: the dialog closes.
    app.activate(crate::projects::MAIN);
    app.replace_project(Project::new_default(), None);
    assert!(app.copy_project.is_none());
}

#[test]
fn files_named_after_a_project_with_dots_keep_them() {
    use crate::app::vault_ui::What;
    let (mut app, _) = app();
    app.session.prj.test_edit().info.name = "Plant 1.2".into();
    let erp = openecraft_integration::integration::CONNECTORS.iter().position(|c| c.id == "erp").unwrap();
    assert_eq!(app.vault_name_for(&What::Connector(erp)), "Plant 1.2_erp.csv");
    assert_eq!(app.vault_name_for(&What::Project), "Plant 1.2.oec");
    // An export keeps a name ending in what looks like an extension.
    app.session.prj.test_edit().info.name = "Cabinet.x.x".into();
    let e = app.plugins.exporter("dxf").cloned().unwrap();
    let (name, _) = app.export_args(&e, None, Map::new(), false);
    assert_eq!(name, "Cabinet.x.x.dxf");
}

#[test]
fn only_the_load_of_a_dropped_file_replaces_the_project_it_was_dropped_onto() {
    use crate::projects::MAIN;
    let dir = std::env::temp_dir().join(format!("openecraft-drop-load-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut prj = Project::new_default();
    let (dropped_file, opened) = (dir.join("dropped.oec"), dir.join("opened.oec"));
    prj.info.name = "Dropped".into();
    std::fs::write(&dropped_file, prj.to_json()).unwrap();
    prj.info.name = "Opened".into();
    std::fs::write(&opened, prj.to_json()).unwrap();

    let (mut app, ctx) = app();
    app.own_windows = true;
    let mut second = Project::new_default();
    second.info.name = "Second".into();
    app.open_project_window(second, None);
    let n = *app.projects.ids().last().unwrap();
    app.bring_to_front(MAIN);
    // The file dropped onto the second project's window is read while the main one is in front.
    app.open_loaded_project(&ctx, &mut load(&dropped_file, Purpose::Dropped(n)), false);
    assert_eq!((app.current, app.session.prj.info.name.as_str()), (n, "Dropped"));
    // A file opened afterwards (a drop whose read failed leaves nothing behind) replaces the
    // project in front.
    app.bring_to_front(MAIN);
    app.open_loaded_project(&ctx, &mut load(&opened, Purpose::Project), false);
    assert_eq!((app.current, app.session.prj.info.name.as_str()), (MAIN, "Opened"));
    assert_eq!(app.project_label(n), "Dropped");
    // A project in a new window never takes the project of a drop.
    let before = app.projects.ids().len();
    app.open_loaded_project(&ctx, &mut load(&opened, Purpose::ProjectInWindow), true);
    assert_eq!((app.projects.ids().len(), app.project_label(n).as_str()), (before + 1, "Dropped"));
    let _ = std::fs::remove_dir_all(&dir);
}

fn file(purpose: Purpose, name: &str, bytes: impl Into<Vec<u8>>) -> Loaded {
    Loaded { purpose, name: name.into(), bytes: bytes.into(), folder: None, handle: None }
}

/// Checks that `f` reported an error and changed nothing, not even by a step.
fn changes_nothing(app: &mut App, what: &str, f: impl FnOnce(&mut App)) {
    let (before, rev, writes) = (snapshot(app), app.session.history.rev, app.session.prj.writes());
    app.messages.clear();
    f(app);
    assert!(!errors(app).is_empty(), "{what}: no error told");
    assert!(snapshot(app) == before, "{what} changed the project");
    assert_eq!((app.session.history.rev, app.session.prj.writes()), (rev, writes), "{what} made a step or wrote");
}

const NETLIST: &str = r#"(export (version "E")
  (design (source "io-board.kicad_sch") (tool "Eeschema 8.0.6"))
  (components
    (comp (ref "J1") (value "Conn_01x02") (footprint "TerminalBlock:TB_1x02") (libsource (lib "Connector") (part "Conn_01x02") (description "")))
    (comp (ref "R1") (value "10k") (footprint "Resistor_SMD:R_0603") (libsource (lib "Device") (part "R") (description "Resistor"))))
  (nets
    (net (code "1") (name "+24V") (node (ref "J1") (pin "1") (pintype "passive")) (node (ref "R1") (pin "1") (pintype "passive")))
    (net (code "2") (name "GND") (node (ref "J1") (pin "2") (pintype "passive")) (node (ref "R1") (pin "2") (pintype "passive")))))
"#;

const KICAD_SYMBOLS: &str = r#"(kicad_symbol_lib (version 20231120) (generator "kicad_symbol_editor")
  (symbol "R" (in_bom yes) (on_board yes)
    (property "Reference" "R" (at 2.032 0 90) (effects (font (size 1.27 1.27))))
    (property "Value" "R" (at 0 0 90) (effects (font (size 1.27 1.27))))
    (symbol "R_0_1" (rectangle (start -1.016 -2.54) (end 1.016 2.54) (stroke (width 0.254) (type default)) (fill (type none))))
    (symbol "R_1_1"
      (pin passive line (at 0 3.81 270) (length 1.27) (name "~" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27)))))
      (pin passive line (at 0 -3.81 90) (length 1.27) (name "~" (effects (font (size 1.27 1.27)))) (number "2" (effects (font (size 1.27 1.27))))))))
"#;

/// An EPLAN window macro with three contacts.
fn ema() -> String {
    let contact = |number: &str, pos: &str| format!(r#"<O17 A1="17/{number}" A1261="0" A1262="13" A1263="0" A185="{number}"><P150 P20013="Q"/><P11 P20406="X1"/><S40x1201 A762="{pos}"/><S61x183 A1061="0" A1063="0"><S16x1062 A161="1" A163=""/></S61x183></O17>"#);
    format!(r#"<EplanPxfRoot Name="drive" Type="WindowMacro"><MacroVariant MacroFuncType="1" VariantId="0" ReferencePoint="0/0/0"><ESymLib ID="0" Name="SPECIAL"/>{}{}</MacroVariant></EplanPxfRoot>"#, contact("1", "0/0"), contact("2", "8/0"))
}

/// A PDF of one A4 landscape page with a note.
fn commented_pdf() -> Vec<u8> {
    let objs = [
        (1, "<< /Type /Catalog /Pages 2 0 R >>"),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
        (3, "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 841.89 595.28] /Annots [10 0 R] >>"),
        (10, "<< /Type /Annot /Subtype /Text /Rect [72 523.28 92 543.28] /Contents (Use a thicker wire) /T (Anna) >>"),
    ];
    let mut out = String::from("%PDF-1.4\n");
    for (n, body) in objs {
        out.push_str(&format!("{n} 0 obj\n{body}\nendobj\n"));
    }
    out.push_str("trailer\n<< /Root 1 0 R >>\n%%EOF\n");
    out.into_bytes()
}

fn png() -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(2, 2).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

#[test]
fn every_file_import_is_one_named_step_with_exact_undo_and_redo() {
    let (mut app, ctx) = app();
    let prj = snapshot(&app);
    let forms = serde_json::to_string(&openecraft_core::forms::FormLibrary { title_blocks: vec![openecraft_core::forms::Form { name: "Imported block".into(), ..Default::default() }], ..Default::default() }).unwrap();
    let kicad = openecraft_kicad::kicad::sym::import(KICAD_SYMBOLS, "Mine").unwrap();
    let symbols = serde_json::to_string(&openecraft_core::symlib::SymbolLibrary { symbols: kicad }).unwrap();
    let line = translation::source_lines(&prj).into_iter().next().unwrap();
    let dictionary = format!("{};nl\n\"{}\";Ingevoerd\n", prj.languages.source, line.replace('"', "\"\""));
    let templates = openecraft_core::page_templates::Library { page_templates: vec![openecraft_core::page_templates::from_page(&prj, 1, "Imported page")] }.to_json();
    let mut other = prj.clone();
    openecraft_core::review::add_request(&mut other, "Add an emergency stop", "Customer", "2026-12-01");
    let requests = openecraft_core::review::requests_json(&other);
    let mut other = prj.clone();
    other.check_settings.disabled.push("imported_check".into());
    let settings = openecraft_core::settings_scheme::export(&other);
    let point = openecraft_core::plc::points(&prj, &app.session.analysis.netlist).into_iter().find(|p| !p.address.is_empty()).expect("the demo has PLC points");
    let plc = format!("Address;Comment\n{};Imported comment\n", point.address);
    let dxf = openecraft_dwg::dwg::sheets_dxf(&prj, &app.session.analysis, &[1], false, Default::default()).unwrap();
    let styles = "PIAFILEVERSION_2.0,STBVER1\nlineweight_table{\n 0=0.0\n}\nplot_style{\n 0{\n  name=\"Normal\"\n  color=-1006632961\n  screen=100\n  lineweight=0\n }\n}\n";
    let imports = [
        (file(Purpose::Forms, "forms.json", forms), "import_forms"),
        (file(Purpose::Symbols, "symbols.json", symbols), "import_symbols"),
        (file(Purpose::Dictionary, "dictionary.csv", dictionary), "import_dictionary"),
        (file(Purpose::PageTemplates, "templates.json", templates), "import_page_templates"),
        (file(Purpose::ChangeRequests, "requests.json", requests), "import_change_requests"),
        (file(Purpose::PdfComments, "project.pdf", commented_pdf()), "import_pdf_comments"),
        (file(Purpose::SettingsScheme, "scheme.json", settings), "import_settings"),
        (file(Purpose::PlcTable, "symbols.csv", plc), "import_plc_symbol_table"),
        (file(Purpose::PlotStyles, "styles.stb", styles), "import_plot_styles"),
        (file(Purpose::Logo, "logo.png", png()), "set_logo"),
        (file(Purpose::Drawing, "drawing.dxf", dxf), "import_dxf"),
        (file(Purpose::KicadBoard, "board.net", NETLIST), "import_kicad_board"),
        (file(Purpose::Symbols, "mine.kicad_sym", KICAD_SYMBOLS), "import_kicad_symbols"),
        (file(Purpose::Symbols, "drive.ema", ema()), "import_ema"),
    ];
    for (loaded, command) in imports {
        one_named_step(&mut app, command, |app| app.file_loaded(&ctx, loaded));
    }
}

#[test]
fn file_imports_that_fail_change_nothing() {
    let (mut app, ctx) = app();
    // Read, but refused by the project: a page name several pages have.
    let mut other = snapshot(&app);
    other.pages[0].name = "1".into();
    openecraft_core::review::add_request(&mut other, "Add an emergency stop", "Customer", "2026-12-01");
    let id = other.review.requests[0].id;
    other.review.requests.iter_mut().find(|r| r.id == id).unwrap().pages = vec![other.pages[0].id];
    let requests = openecraft_core::review::requests_json(&other);
    let name = app.session.prj.pages[0].name.clone();
    app.session.edit(openecraft_core::engine::Origin::Editor, "rename", |prj| prj.pages[1].name = name);
    let failing = [
        file(Purpose::Forms, "forms.json", "[1]"),
        file(Purpose::Symbols, "symbols.json", "[1]"),
        file(Purpose::Dictionary, "dictionary.csv", ""),
        file(Purpose::PageTemplates, "templates.json", "[1]"),
        file(Purpose::ChangeRequests, "requests.json", requests),
        file(Purpose::PdfComments, "project.pdf", "no pdf"),
        file(Purpose::SettingsScheme, "scheme.json", "[1]"),
        file(Purpose::PlcTable, "symbols.csv", ""),
        file(Purpose::PlotStyles, "styles.ctb", "no table"),
        file(Purpose::Drawing, "drawing.dxf", "no drawing"),
        file(Purpose::KicadBoard, "board.net", "(export)"),
        file(Purpose::Symbols, "mine.kicad_sym", "(kicad_symbol_lib (symbol"),
        file(Purpose::Symbols, "drive.ema", "<no macro"),
    ];
    for loaded in failing {
        let what = loaded.name.clone();
        changes_nothing(&mut app, &what, |app| app.file_loaded(&ctx, loaded));
    }
}

#[test]
fn kicad_files_and_window_macros_are_refused_with_their_plugin_off() {
    let (mut app, ctx) = app();
    app.plugins.set_enabled("integration", false);
    app.plugins.set_enabled("drawing", false);
    let refused = [
        (file(Purpose::Symbols, "mine.kicad_sym", KICAD_SYMBOLS), "The plugin Integration is switched off"),
        (file(Purpose::KicadBoard, "board.net", NETLIST), "The plugin Integration is switched off"),
        (file(Purpose::Symbols, "drive.ema", ema()), "The plugin Drawing is switched off"),
    ];
    for (loaded, reason) in refused {
        let what = loaded.name.clone();
        changes_nothing(&mut app, &what, |app| app.file_loaded(&ctx, loaded));
        assert_eq!(errors(&app), [reason]);
    }
    assert!(app.macro_lib.macros.iter().all(|m| m.name != "drive"), "no window macro of a refused import");
}

#[test]
fn imported_parts_refresh_the_project_as_one_named_step() {
    let (mut app, ctx) = app();
    let mut part = app.session.prj.parts.first().cloned().expect("the demo has parts");
    part.description = "Imported description".into();
    let source = openecraft_edz::report::Source::read("parts.csv", b"number;description\n");
    one_named_step(&mut app, "import_parts", |app| app.add_parts(&ctx, Ok(vec![part.clone()]), false, source));
    assert_eq!(app.session.prj.parts.iter().find(|p| p.number == part.number).unwrap().description, "Imported description");
    assert!(app.parts_db.iter().any(|p| p.number == part.number && p.description == "Imported description"));
}

#[test]
fn a_model_read_for_a_part_of_the_project_is_one_named_step() {
    let (mut app, ctx) = app();
    let number = app.session.prj.parts.first().expect("the demo has parts").number.clone();
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="40mm" viewBox="0 0 20 40"><rect x="0" y="0" width="20" height="40"/></svg>"#;
    let read = || pe::read_model(pe::ModelKind::Front2d, "front.svg", svg);
    app.parts_ui.ask_model(crate::parts_ui::Source::Project, number.clone());
    one_named_step(&mut app, "assign_model", |app| app.model_read(&ctx, "front.svg", read()));
    assert!(app.session.prj.parts.iter().find(|p| p.number == number).unwrap().model_2d.is_some());
    // A model for a part of the database is no change of the project.
    let (before, rev) = (snapshot(&app), app.session.history.rev);
    let db = app.parts_db.summaries().first().expect("the database has parts").number.clone();
    app.parts_ui.ask_model(crate::parts_ui::Source::Database, db);
    app.model_read(&ctx, "front.svg", read());
    assert!(snapshot(&app) == before && app.session.history.rev == rev);
}

#[test]
fn parts_the_project_refuses_leave_the_database_as_it_was_and_report_the_failure() {
    use openecraft_core::symbols::{Func, PlcChannel};
    let (mut app, ctx) = app();
    // A PLC channel of the protected device -A3 without a part: the imported card would be linked to it.
    let key = "user:ema:test:1:0".to_string();
    let channel = PlcChannel { family: "test".into(), input: true, index: 0, designation: "U1".into(), address: String::new(), function_text: String::new(), analog: None, digital_terminal: None };
    let mut prj = Project::new_default();
    prj.symbols.push(openecraft_core::symlib::UserSymbol { key: key.clone(), func: Func::Plc, plc_channel: Some(channel), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 2, sym: key.clone(), tag: "-A3".into(), ..Default::default() });
    prj.names.insert("-A3".into(), 900);
    prj.protection.devices.insert(900, openecraft_core::model::protection::Source::Manual);
    app.session = crate::session::Session::new(prj, None);
    let mut card = parts::Part { number: "BEC.EL3174".into(), ..Default::default() };
    card.eplan_variants.push(serde_json::json!({"symbol":{"key":key}}).into());
    let source = openecraft_edz::report::Source::read("parts.csv", b"number;description\n");
    // Refused at the commit: the project is taken back, no undo step stays.
    let (before, steps, db) = (snapshot(&app), app.session.history.log().entries().len(), app.parts_db.to_vec());
    app.messages.clear();
    app.add_parts(&ctx, Ok(vec![card]), false, source);
    assert!(snapshot(&app) == before, "the project is as it was");
    assert_eq!(app.session.history.log().entries().len(), steps, "no undo step");
    assert!(!errors(&app).is_empty(), "the failure is told");
    assert!(app.parts_db.to_vec() == db, "the database keeps the parts the project has");
    assert!(app.parts_import.as_ref().unwrap().report.outcome.is_err(), "the report tells the failure");
}

#[test]
fn a_branch_is_not_saved_over_the_project_folder_it_belongs_to() {
    use openecraft_core::store::{layout, ProjectFolder};
    let dir = std::env::temp_dir().join(format!("openecraft-app-save-branch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &openecraft_core::sample::demo_project()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let (mut app, ctx) = app();
    app.file_loaded(&ctx, load(&manifest, Purpose::Project));
    app.finish_reading(&ctx);
    app.session.create_branch("b").unwrap();
    app.switch_branch(&ctx, Some("b")).unwrap();
    assert!(!app.session.is_host() && app.session.has_folder_of(&manifest), "the window goes back to the folder");
    let result = app.write_project_as(manifest.display().to_string());
    assert!(result.as_ref().is_err_and(|e| e.contains("go back to the project")), "{result:?}");
    assert_eq!(app.session.branch_name(), Some("b"));
    app.switch_branch(&ctx, None).unwrap();
    assert!(app.session.is_host());
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn save_as_onto_the_project_folder_of_another_window_is_refused() {
    use openecraft_core::store::{layout, ProjectFolder};
    let dir = std::env::temp_dir().join(format!("openecraft-app-save-as-taken-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &openecraft_core::sample::demo_project()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let (mut app, ctx) = app();
    app.own_windows = true;
    app.file_loaded(&ctx, load(&manifest, Purpose::Project));
    app.finish_reading(&ctx);
    assert!(app.session.is_host());
    let before = std::fs::read(&manifest).unwrap();
    let mut other = Project::new_default();
    other.info.name = "Other".into();
    app.open_project_window(other, None);
    let second = *app.projects.ids().last().unwrap();
    app.bring_to_front(second);
    assert_ne!(app.current, crate::projects::MAIN);
    let result = app.write_project_as(manifest.display().to_string());
    assert!(result.as_ref().is_err_and(|e| e.contains("is open in another window")), "{result:?}");
    app.saved(&ctx, result.map(Some));
    assert!(errors(&app).last().is_some_and(|e| e.contains("is open in another window")));
    assert!(!app.session.follows_host() && !app.session.is_host() && app.session.file_name.is_none(), "the second window has no session of the folder");
    assert_eq!(std::fs::read(&manifest).unwrap(), before, "the files of the first window are not written over");
    // Its own folder it may save again.
    app.bring_to_front(crate::projects::MAIN);
    assert!(app.write_project_as(manifest.display().to_string()).is_ok());
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_form_library_with_an_older_revision_of_a_title_block_keeps_the_projects_in_a_folder() {
    use openecraft_core::forms::{Form, FormItem, FormLibrary};
    let block = |width: f32| Form { name: "TB".into(), items: vec![FormItem::Line { a: openecraft_core::geom::p(0.0, 0.0), b: openecraft_core::geom::p(10.0, 0.0), width, color: None, dashed: false, show: Default::default() }] };
    let dir = std::env::temp_dir().join(format!("openecraft-forms-older-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut prj = openecraft_core::sample::demo_project();
    prj.forms.title_blocks.push(block(0.1));
    openecraft_core::store::ProjectFolder::create(&dir.join("plant"), &prj).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| openecraft_core::store::layout::is_manifest(p)).unwrap();
    let (mut app, ctx) = app();
    let loaded = openecraft_core::store::ProjectFolder::open(&manifest).unwrap().load().unwrap();
    app.session.replace(loaded.project, Some(manifest.display().to_string()), None);
    step(&mut app.session, "edit_title_block", |prj| {
        prj.forms.title_blocks.iter_mut().find(|f| f.name == "TB").unwrap().items = block(0.2).items;
        Ok(())
    })
    .unwrap();
    app.session.commit(true);
    // The edit waits for its fold: the import folds it before it reads the history.
    assert!(app.session.fold_due_in().is_some());
    let library = |width: f32| serde_json::to_string(&FormLibrary { title_blocks: vec![block(width)], ..Default::default() }).unwrap();
    // The first revision: left out and named, as the command line's filter does.
    app.messages.clear();
    let before = snapshot(&app);
    app.import_forms(&ctx, &library(0.1));
    assert_eq!(app.session.prj.forms.title_blocks, before.forms.title_blocks);
    let texts: Vec<String> = app.messages.iter().map(|m| m.text.clone()).collect();
    assert!(texts.contains(&tr_fmt!("Imported {} title blocks, {} report schemes and {} report definitions", 0, 0, 0)), "{texts:?}");
    assert!(texts.contains(&tr_fmt!("Not imported, as the project has newer revisions of them: {}", "title_block:TB")), "{texts:?}");
    // A revision the project does not know: taken as before.
    app.import_forms(&ctx, &library(0.3));
    assert_eq!(app.session.prj.forms.title_blocks.iter().find(|f| f.name == "TB").unwrap(), &block(0.3));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_folder_opened_in_a_project_window_replaces_that_project_after_the_read() {
    use crate::projects::MAIN;
    let dir = std::env::temp_dir().join(format!("openecraft-open-window-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut prj = openecraft_core::sample::demo_project();
    prj.info.name = "Opened folder".into();
    let manifest = dir.join("folder").join("Opened.oecproj");
    openecraft_core::store::ProjectFolderStore::create(&manifest, &prj).unwrap();

    let (mut app, ctx) = app();
    app.own_windows = true;
    app.session.prj.test_edit().info.company = "Unsaved in the main window".into();
    app.session.commit(true);
    let main = app.session.prj.info.name.clone();
    let mut second = Project::new_default();
    second.info.name = "Second".into();
    app.open_project_window(second, None);
    let n = *app.projects.ids().last().unwrap();
    app.bring_to_front(n);
    // File › Open in the window of the second project, which has no unsaved changes.
    let loaded = Loaded { purpose: Purpose::Project, name: manifest.display().to_string(), bytes: Vec::new(), folder: None, handle: None };
    app.file_loaded(&ctx, loaded);
    assert!(app.reading.is_some(), "the folder is read beside the window");
    // The main window comes to the front while the folder is read.
    app.bring_to_front(MAIN);
    app.finish_reading(&ctx);
    assert_eq!(app.current, n);
    assert_eq!(app.project_label(n), "Opened folder");
    assert_eq!(app.project_label(MAIN), format!("{main} *"));
    app.bring_to_front(MAIN);
    assert_eq!(app.session.prj.info.company, "Unsaved in the main window", "the main project keeps its changes");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_project_dropped_while_a_folder_is_read_opens_after_it() {
    let dir = std::env::temp_dir().join(format!("openecraft-drop-reading-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut prj = openecraft_core::sample::demo_project();
    prj.info.name = "Read folder".into();
    let manifest = dir.join("folder").join("Read.oecproj");
    openecraft_core::store::ProjectFolderStore::create(&manifest, &prj).unwrap();
    prj.info.name = "Dropped later".into();
    let file = dir.join("later.oec");
    std::fs::write(&file, prj.to_json()).unwrap();

    let (mut app, ctx) = app();
    app.take_opens(&ctx, vec![dropped(dir.join("folder"))]);
    assert!(app.reading.is_some(), "the folder is read beside the window");
    // A project dropped meanwhile waits: the read must not replace it afterwards.
    let before = app.session.prj.info.name.clone();
    app.take_opens(&ctx, vec![dropped(file.clone())]);
    assert_eq!(app.session.prj.info.name, before);
    assert!(app.reading.is_some());
    app.finish_reading(&ctx);
    assert_eq!(app.session.prj.info.name, "Read folder");
    // The last choice wins.
    app.take_opens(&ctx, Vec::new());
    assert_eq!(app.session.prj.info.name, "Dropped later");
    assert_eq!(app.session.file_name.as_deref(), Some(file.display().to_string().as_str()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// The editor with a project folder on a file system of its own (the browser's private one,
/// here in memory), as a folder kept in the browser is opened.
fn app_on_own_file_system() -> (App, egui::Context, openecraft_core::fsys::Fs) {
    let (mut app, ctx) = app();
    let fs: openecraft_core::fsys::Fs = openecraft_core::fsys::MemoryFs::shared();
    let manifest = std::path::PathBuf::from("/openecraft/projects/plant-1/plant.oecproj");
    openecraft_core::store::ProjectFolderStore::create_in(&fs, &manifest, &openecraft_core::sample::demo_project()).unwrap();
    let loaded = openecraft_core::store::ProjectFolderStore::open_in(&fs, &manifest).unwrap().load().unwrap();
    app.replace_project_in(Some(fs.clone()), false, loaded.project, Some(manifest.display().to_string()));
    assert!(app.session.saves_per_operation() && app.session.on_own_file_system());
    (app, ctx, fs)
}

/// Save on a folder kept in the browser downloads nothing: the folder is saved with every change.
#[test]
fn save_on_a_folder_kept_in_the_browser_keeps_it_there() {
    let (mut app, ctx, _fs) = app_on_own_file_system();
    let file = app.session.file_name.clone();
    app.save(&ctx, false);
    assert_eq!(app.session.file_name, file);
    assert!(app.session.saves_per_operation() && app.session.on_own_file_system());
    assert!(app.messages.last().is_some_and(|m| m.detail.contains("saved with every change") || m.text.contains("saved with every change")));
}

/// The worker could not make a change: the folder takes no more, so Save no longer tells that it
/// is saved there and downloads the project.
#[test]
fn a_folder_kept_in_the_browser_that_cannot_be_written_is_downloaded_by_save() {
    use openecraft_core::fsys::mirror::MirrorFs;
    use openecraft_core::fsys::FileSystem;
    let (mut app, ctx) = app();
    let mirror = std::sync::Arc::new(MirrorFs::new(1));
    mirror.load(mirror.id(), 0, vec![(std::path::PathBuf::from("/projects"), None)]).unwrap();
    let fs: openecraft_core::fsys::Fs = mirror.clone();
    let manifest = std::path::PathBuf::from("/projects/plant/plant.oecproj");
    openecraft_core::store::ProjectFolderStore::create_in(&fs, &manifest, &openecraft_core::sample::demo_project()).unwrap();
    let project = openecraft_core::store::ProjectFolderStore::open_in(&fs, &manifest).unwrap().load().unwrap().project;
    app.replace_project_in(Some(fs), false, project, Some(manifest.display().to_string()));
    assert!(app.kept_in_browser());
    app.session.prj.test_edit().info.name = "Edited".into();
    app.session.commit(true);
    app.session.fold_now();
    let batch = mirror.take();
    mirror.fail(batch.mirror, batch.first, "QuotaExceededError");
    assert!(app.session.poll_disk());
    assert!(!app.kept_in_browser() && app.session.dirty());
    // Nothing is tried again there: the message names Save.
    app.tell_session_notes(&ctx);
    assert!(app.messages.iter().any(|m| m.text == status_bar::Outage::Browser.text() && m.detail.contains("QuotaExceededError")));
}

/// Saved as a file elsewhere (a download in the browser): the folder kept is no longer the
/// project's, and a read-only tab is read only no more.
#[test]
fn a_folder_kept_in_the_browser_saved_elsewhere_leaves_it() {
    let (mut app, ctx, _fs) = app_on_own_file_system();
    app.browser_read_only = true;
    app.saved(&ctx, Ok(Some(("plant.oecp".into(), Default::default()))));
    assert!(!app.session.on_own_file_system() && !app.session.saves_per_operation());
    assert!(!app.browser_read_only && !app.view_only());
}

/// The unsaved-changes question on a folder kept in the browser whose last change its worker
/// has not confirmed yet: Save waits for the worker, then the action runs.
#[test]
fn save_in_the_question_waits_for_the_worker_of_a_folder_kept_in_the_browser() {
    use openecraft_core::fsys::mirror::MirrorFs;
    let (mut app, ctx) = app();
    let mirror = std::sync::Arc::new(MirrorFs::new(1));
    mirror.load(openecraft_core::fsys::FileSystem::id(&*mirror), 0, vec![(std::path::PathBuf::from("/projects"), None)]).unwrap();
    let fs: openecraft_core::fsys::Fs = mirror.clone();
    let manifest = std::path::PathBuf::from("/projects/plant/plant.oecproj");
    openecraft_core::store::ProjectFolderStore::create_in(&fs, &manifest, &openecraft_core::sample::demo_project()).unwrap();
    let loaded = openecraft_core::store::ProjectFolderStore::open_in(&fs, &manifest).unwrap().load().unwrap();
    app.replace_project_in(Some(fs.clone()), false, loaded.project, Some(manifest.display().to_string()));
    let batch = mirror.take();
    mirror.confirm(batch.mirror, batch.last());
    app.session.prj.test_edit().info.name = "Edited".into();
    app.session.commit(true);
    app.session.fold_now();
    assert!(app.session.awaiting_disk());
    app.request_replace(&ctx, crate::app::Replace::Project(Box::new(openecraft_core::model::Project::new_default()), None));
    assert!(app.discard.pending().is_some());
    app.discard.save();
    app.save(&ctx, false);
    assert!(app.discard.after_save(!app.unsaved_projects(false).is_empty(), app.saves_under_way()).is_none());
    assert!(app.discard.saving() && !app.discard.not_saved, "the question waits for the worker");
    let batch = mirror.take();
    mirror.confirm(batch.mirror, batch.last());
    assert!(app.session.poll_disk() && !app.session.dirty());
    let r = app.discard.after_save(!app.unsaved_projects(false).is_empty(), app.saves_under_way()).expect("the action runs once saved");
    app.perform(&ctx, r);
    assert_eq!(app.session.prj.info.name, openecraft_core::model::Project::new_default().info.name);
}

/// Every project is written in [`openecraft_core::model::FORMAT`] (roadmap 2.2b PR 5c): Save writes
/// a project file of it without asking and keeps no copy.
#[test]
fn saving_a_file_of_the_format_asks_nothing() {
    use openecraft_core::model::{SymbolInst, FORMAT};
    let dir = std::env::temp_dir().join(format!("openecraft-raise-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("plant.oec");
    let mut prj = openecraft_core::model::Project::default();
    prj.normalize();
    std::fs::write(&file, prj.to_json()).unwrap();
    let (mut app, ctx) = app();
    app.replace_project(prj, Some(file.display().to_string()));
    app.session.prj.test_edit().pages[0].symbols.extend([false, true].map(|auxiliary| SymbolInst { id: 900_001 + u64::from(auxiliary), sym: "coil".into(), tag: "-K1".into(), auxiliary, ..Default::default() }));
    app.session.commit(true);
    app.save(&ctx, false);
    assert!(app.raised.is_empty() && !app.session.dirty());
    assert!(!dir.join(format!("plant.oec.format{FORMAT}.bak")).exists());
    assert_eq!(openecraft_core::archive::file_format(&std::fs::read(&file).unwrap()), FORMAT);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_export_form_gives_the_revision_marking_chosen_in_it() {
    let (mut app, ctx) = app();
    let e = app.plugins.exporter("pdf").cloned().unwrap();
    app.run_exporter(&ctx, &e, None);
    let (e, lang, mut texts) = app.export_form.take().expect("the form of the PDF export");
    let field = |name: &str| e.params.iter().position(|p| p.name == name).unwrap();
    let (_, args) = app.export_form_args(&e, lang.as_deref(), &texts).unwrap();
    assert!(!args.contains_key("style") && !args.contains_key("since"), "as in the project: {args:?}");
    texts[field("style")] = CHOSEN.into();
    texts[field("since")] = format!("{CHOSEN}A");
    texts[field("pages")] = "=A1+CAB1".into();
    let (_, args) = app.export_form_args(&e, lang.as_deref(), &texts).unwrap();
    assert_eq!((args["style"].as_str(), args["since"].as_str()), (Some(""), Some("A")), "the built-in style, revision A");
    assert_eq!(args["pages"].as_str(), Some("=A1+CAB1"), "a designation keeps its =");
}

const DEVICES: &str = "tag;id;description\n-K1;4711;Main contactor\n";

/// A folder of its own for the test with the device list `devices.csv` in it.
fn device_list_file(test: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("openecraft-into-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("devices.csv");
    std::fs::write(&file, DEVICES).unwrap();
    (dir, file)
}

#[test]
fn a_dropped_device_list_opens_the_import_preview_of_the_open_project() {
    let (dir, file) = device_list_file("drop");
    let (mut app, ctx) = app();
    let before = app.session.prj.clone();
    app.open_dropped(&ctx, vec![dropped(file.clone())], None);
    app.poll_loaded(&ctx);
    assert!(app.discard.pending().is_none(), "nothing replaces the project");
    assert!(app.import_preview.open);
    assert_eq!(app.import_preview.merger_name(), Some("device_list"));
    assert_eq!(app.import_preview.source.as_ref().unwrap().name, "devices.csv");
    assert_eq!(app.session.prj, before, "nothing is imported before the preview is applied");
    // Chosen in File › Open, the same.
    app.import_preview.discard();
    app.open_loaded_project(&ctx, &mut load(&file, Purpose::Project), false);
    assert_eq!(app.import_preview.merger_name(), Some("device_list"));

    // Without an open project it says that one is needed.
    let (mut app, ctx) = self::app();
    app.closed = true;
    app.open_dropped(&ctx, vec![dropped(file.clone())], None);
    app.poll_loaded(&ctx);
    assert!(!app.import_preview.open && app.import_preview.source.is_none());
    let text = &app.messages.last().unwrap().text;
    assert!(text.contains("devices.csv") && text.contains("open or start a project first"), "{text}");
    app.open_loaded_project(&ctx, &mut load(&file, Purpose::Project), false);
    assert!(app.import_preview.source.is_none());
    assert!(app.messages.last().unwrap().text.contains("open or start a project first"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_project_file_still_opens_as_a_project() {
    let (dir, file) = device_list_file("project");
    let (mut app, ctx) = app();
    for name in ["plant.oec", "plant.oecz", "Plant.oecproj", "plant.epj", "plant.epr", "notes.txt"] {
        assert!(!app.imports_into(name), "{name}");
    }
    assert!(app.imports_into("devices.CSV") && app.imports_into("panel.FCStd"));
    // A project dropped with a device list opens; the device list is not shown.
    let project = dir.join("dropped.oec");
    let mut prj = Project::new_default();
    prj.info.name = "Dropped with a list".into();
    std::fs::write(&project, prj.to_json()).unwrap();
    app.open_dropped(&ctx, vec![dropped(file.clone()), dropped(project.clone())], None);
    app.poll_loaded(&ctx);
    assert_eq!(app.session.prj.info.name, "Dropped with a list");
    assert!(app.import_preview.source.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A plugin with a second import of device lists, which names its system `other`.
struct OtherList;

impl openecraft_api::Plugin for OtherList {
    fn info(&self) -> openecraft_api::Info {
        openecraft_api::Info { id: "other_list".into(), name: openecraft_api::Text::Borrowed("Other list"), version: "1".into(), description: openecraft_api::Text::Borrowed("") }
    }

    fn register(&self, reg: &mut openecraft_api::Registry) -> Result<(), String> {
        reg.merger("other_list", "Other list", &["csv"], vec![], |bytes, _| openecraft_core::interchange::device_csv(&String::from_utf8_lossy(bytes), "other"));
        Ok(())
    }
}

#[test]
fn the_preview_offers_every_import_of_the_extension_and_reads_the_file_again() {
    let (dir, file) = device_list_file("choice");
    let (mut app, ctx) = app();
    app.plugins.add(&OtherList, openecraft_api::Origin::External("other_list".into())).unwrap();
    app.open_dropped(&ctx, vec![dropped(file)], None);
    app.poll_loaded(&ctx);
    let offered: Vec<&str> = app.import_preview.mergers.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(offered[..2], ["device_list", "other_list"]);
    assert!(offered.contains(&"erp"), "the connectors after them: {offered:?}");
    app.import_preview.refresh(&app.session);
    let system = |app: &App| app.import_preview.proposal.as_ref().unwrap().as_ref().unwrap().system.clone();
    assert_eq!(system(&app), "csv");
    app.import_preview.choose_merger("other_list");
    app.import_preview.refresh(&app.session);
    assert_eq!(app.import_preview.merger_name(), Some("other_list"));
    assert_eq!(system(&app), "other", "read again by the import chosen");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_filled_list_of_missing_words_opens_the_preview_with_its_own_import() {
    let (dir, file) = device_list_file("words");
    let (mut app, ctx) = app();
    app.session.prj.test_edit().languages.targets = vec!["de".into()];
    let word = openecraft_core::translation::missing(&app.session.prj, "de")[0].clone();
    std::fs::write(&file, format!("en;de\n\"{}\";Wort\n", word.replace('"', "\"\""))).unwrap();
    app.io.open_path(file.to_str().unwrap(), Purpose::MissingWords).unwrap();
    app.poll_loaded(&ctx);
    assert_eq!(app.import_preview.merger_name(), Some("missing_words"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A drawing with a block whose reference has the device tag -M77.
const TAGGED_DXF: &str = "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n8\n0\n2\nMOTOR\n10\n0\n20\n0\n0\nCIRCLE\n8\n0\n10\n0\n20\n0\n40\n5\n0\nENDBLK\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n0\nINSERT\n8\n0\n66\n1\n2\nMOTOR\n10\n50\n20\n50\n0\nATTRIB\n8\n0\n10\n60\n20\n50\n40\n2.5\n1\n-M77\n2\nTAG\n0\nSEQEND\n8\n0\n0\nENDSEC\n0\nEOF\n";

/// A frame of the import preview with `events`; the widgets it showed (accesskit): label and centre.
fn preview_frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 800.0))), events, ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| app.pane_ui(ui, Pane::Tool(ToolPane::ImportPreview), &Default::default()));
    out.textures_delta.clear();
    let nodes = out.platform_output.accesskit_update.iter().flat_map(|u| u.nodes.iter());
    nodes.filter_map(|(_, n)| Some((n.label().or(n.value())?.to_string(), n.bounds()?))).map(|(l, b)| (l, egui::pos2(((b.x0 + b.x1) / 2.0) as f32, ((b.y0 + b.y1) / 2.0) as f32))).collect()
}

#[test]
fn a_drawing_with_device_tags_is_previewed_and_its_page_shown_when_applied() {
    let (mut app, ctx) = app();
    ctx.enable_accesskit();
    let (before, rev) = (snapshot(&app), app.session.history.rev);
    app.file_loaded(&ctx, file(Purpose::Drawing, "plant.dxf", TAGGED_DXF));
    assert!(app.import_preview.open && snapshot(&app) == before, "nothing is imported before the preview is applied");
    app.session.page = 0;
    preview_frame(&mut app, &ctx, Vec::new());
    let widgets = preview_frame(&mut app, &ctx, Vec::new());
    assert!(widgets.iter().any(|(l, _)| l.contains("-M77")), "{widgets:?}");
    let (_, at) = widgets.iter().find(|(l, _)| l == "Import all (3)").unwrap_or_else(|| panic!("{widgets:?}"));
    for pressed in [true, false] {
        preview_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(*at), egui::Event::PointerButton { pos: *at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
    }
    assert_eq!(errors(&app), Vec::<String>::new());
    assert_eq!(app.session.history.rev, rev + 1);
    assert_eq!(app.session.page, 2, "the new page, after the one shown when the file was opened");
    assert_eq!(app.session.prj.pages[2].symbols[0].tag, "-M77");
    assert!(!app.import_preview.open);
    app.session.undo();
    assert_eq!(snapshot(&app), before);
}

/// Roadmap 3.31: what the check of the last git merge of an opened folder found is told once, with the places in the detail.
#[test]
fn the_findings_of_the_last_merge_are_a_message() {
    let (mut app, ctx) = app();
    let before = app.messages.len();
    let mut found = |text: &str| {
        let text = text.to_string();
        app.jobs.push(Job::start("check".to_string(), &ctx, move || Done::Merged(text)));
        let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !app.jobs.is_empty() {
            assert!(std::time::Instant::now() < end, "the job does not end");
            app.poll_jobs(&ctx);
        }
        app.messages[before..].to_vec()
    };
    assert!(found("").is_empty(), "nothing to tell");
    let told = found("Both sides\n- one\n- two");
    assert_eq!((told.len(), told[0].text.as_str(), told[0].detail.as_str(), told[0].level), (1, "Both sides", "- one\n- two", crate::style::Level::Warning));
    assert_eq!(found("Not checked")[1].text, "Not checked");
    // Nothing is started for a project in one file.
    app.check_last_merge(&ctx, "plant.oec");
    assert!(app.jobs.is_empty());
}

/// Links the folder `link` to `target` on the disk, as anybody may: a junction on Windows.
fn link_folder(target: &std::path::Path, link: &std::path::Path) {
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output().unwrap().status.success());
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// #1714: nobody takes a copy or an archive for complete that lacks what a link leads to.
#[test]
fn copies_and_archives_of_a_project_folder_tell_the_links_left_out() {
    let (mut app, ctx) = app();
    let dir = std::env::temp_dir().join(format!("openecraft-left-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let manifest = dir.join("plant").join("Plant.oecproj");
    openecraft_core::store::ProjectFolderStore::create(&manifest, &app.session.prj).unwrap();
    std::fs::create_dir_all(dir.join("outside")).unwrap();
    link_folder(&dir.join("outside"), &dir.join("plant").join("models").join("shared"));
    app.session.file_name = Some(manifest.display().to_string());
    let told = |app: &App| app.messages.last().is_some_and(|m| m.level == crate::style::Level::Warning && m.text.contains("models/shared") && m.detail == "models/shared");
    let c = CopyProject { name: "Copy".into(), scope: openecraft_core::project_copy::Scope::Full };
    app.write_copy(&ctx, &c, Some(dir.join("Copy.oecproj").display().to_string()));
    assert!(told(&app), "{:?}", app.messages.last().map(|m| &m.text));
    app.copy_projects(&[manifest.display().to_string()], &dir.join("copies").display().to_string());
    assert!(app.projects_ui.log.iter().any(|l| l.contains("models/shared")), "{:?}", app.projects_ui.log);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Jobs on threads that start late.
fn late() -> openecraft_jobs::Runner {
    let start = |work: Box<dyn FnOnce() + Send>| {
        drop(std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            work();
        }));
    };
    openecraft_jobs::Runner::new(start, || {})
}

/// The app with a project folder on the disk, saved beside the window.
fn app_with_folder(name: &str) -> (App, egui::Context, std::path::PathBuf, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("openecraft-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("plant").join("plant.oecproj");
    openecraft_core::store::ProjectFolderStore::create(&file, &openecraft_core::sample::demo_project()).unwrap();
    let (mut app, ctx) = app();
    app.replace_project(openecraft_core::projects::read_path(&file).unwrap().0, Some(file.display().to_string()));
    app.session.set_runner(Some(late()));
    app.session.set_clock(|| 1);
    app.recent.clear();
    (app, ctx, dir, file)
}

fn rename_page(app: &mut App, name: &str) {
    app.session.prj.test_edit().pages[0].name = name.into();
    app.session.commit(true);
}

fn page_on_disk(file: &std::path::Path) -> String {
    openecraft_core::projects::read_path(file).unwrap().0.pages[0].name.clone()
}

/// The question about unsaved changes waits for a Save beside the window, which is told once it is over.
#[test]
fn save_of_a_project_folder_runs_beside_the_window_and_the_question_waits_for_it() {
    let (mut app, ctx, dir, file) = app_with_folder("save-beside");
    rename_page(&mut app, "Beside");
    let told = app.messages.len();
    app.discard.request(true, crate::app::Replace::Project(Box::new(openecraft_core::model::Project::new_default()), None));
    app.discard.save();
    app.save(&ctx, false);
    app.tell_saves(&ctx, true);
    assert!(app.session.is_saving() && app.session.dirty() && app.messages.len() == told, "not told as saved yet");
    assert!(app.discard.after_save(!app.unsaved_projects(false).is_empty(), app.saves_under_way()).is_none());
    assert!(app.discard.saving() && !app.discard.not_saved);
    app.session.wait_folded();
    app.commit_frame(&ctx);
    assert!(app.messages.last().is_some_and(|m| m.level == crate::style::Level::Ok && m.text.contains("plant.oecproj")), "{:?}", app.messages.last().map(|m| &m.text));
    assert_eq!((page_on_disk(&file).as_str(), app.recent.len()), ("Beside", 1));
    assert!(app.discard.after_save(!app.unsaved_projects(false).is_empty(), app.saves_under_way()).is_some());
    // Another project opened at once waits for the save and tells it.
    rename_page(&mut app, "Switched");
    app.save(&ctx, false);
    let told = app.messages.len();
    app.request_replace(&ctx, crate::app::Replace::Project(Box::new(openecraft_core::model::Project::new_default()), None));
    assert!(app.discard.pending().is_none() && app.messages.len() > told);
    assert_eq!(page_on_disk(&file), "Switched");
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Files another program changed: the Save beside the window keeps them, and the one after it on the
/// window's thread takes them in and tells the result.
#[test]
fn a_save_beside_the_window_that_finds_changed_files_is_finished_by_the_window() {
    let (mut app, ctx, dir, file) = app_with_folder("save-beside-foreign");
    let page = file.with_file_name("pages").join(format!("{}.json", app.session.prj.pages[0].id));
    let old = std::fs::read_to_string(&page).unwrap();
    std::fs::write(&page, old.replace(&format!("\"{}\"", app.session.prj.pages[0].name), "\"Theirs\"")).unwrap();
    app.session.prj.test_edit().pages[0].description = "Ours".into();
    app.session.commit(true);
    app.save(&ctx, false);
    assert!(app.session.is_saving());
    app.session.finish_fold();
    let told = app.messages.len();
    app.tell_saves(&ctx, true);
    assert_eq!((app.session.prj.pages[0].name.as_str(), page_on_disk(&file).as_str()), ("Theirs", "Theirs"));
    assert!(app.session.is_saving() && !app.messages[told..].iter().any(|m| m.text.contains("plant.oecproj")), "the whole project is compared beside the window");
    app.finish_saves(&ctx);
    assert!(!app.session.dirty() && app.messages.last().is_some_and(|m| m.text.contains("plant.oecproj")));
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Another program renames the page `page` in the files of the project shown.
fn rename_theirs(app: &App, file: &std::path::Path, page: usize) {
    let p = &app.session.prj.pages[page];
    let path = file.with_file_name("pages").join(format!("{}.json", p.id));
    let old = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, old.replace(&format!("\"{}\"", p.name), "\"Theirs\"")).unwrap();
}

/// Save as a new project folder: written beside the window, told once the project is there; no other window takes the
/// folder meanwhile, and another Save waits its turn.
#[test]
fn save_as_a_project_folder_runs_beside_the_window_and_moves_the_project_there() {
    let (mut app, ctx, dir, file) = app_with_folder("save-as-beside");
    let copy = dir.join("copy").join("copy.oecproj");
    let name = copy.display().to_string();
    rename_page(&mut app, "Beside");
    assert!(app.session.save_as_beside(&name));
    rename_page(&mut app, "Meanwhile");
    let told = app.messages.len();
    app.tell_saves(&ctx, true);
    assert!(app.session.is_saving() && app.saves_under_way() && app.messages.len() == told, "not told as saved yet");
    assert_eq!(app.project_with_folder(&name, None), Some(app.current));
    app.save(&ctx, false);
    assert!(app.messages.last().is_some_and(|m| m.level == crate::style::Level::Warning), "it is being saved");
    assert!(app.copies_done(&ctx, false));
    assert!(app.messages.iter().any(|m| m.level == crate::style::Level::Ok && m.text.contains("copy.oecproj")), "{:?}", app.messages.iter().map(|m| &m.text).collect::<Vec<_>>());
    assert_eq!((app.session.file_name.as_deref(), app.session.dirty(), app.recent.len()), (Some(name.as_str()), false, 1));
    assert_eq!((page_on_disk(&copy).as_str(), page_on_disk(&file).as_str()), ("Meanwhile", "Beside"));
    assert_eq!(app.project_with_folder(&file.display().to_string(), None), None, "the folder before is free");
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A project in a single file, and in a split project: written beside the window by Save and Save as.
#[test]
fn a_project_in_a_file_is_saved_beside_the_window() {
    let (mut app, ctx, dir, _) = app_with_folder("save-file-beside");
    for name in ["plant.oec", "split/plant.oecp"] {
        let file = dir.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let path = file.display().to_string();
        rename_page(&mut app, "Copied");
        // Otherwise the folder of before is written first, and the file has the next edit too.
        app.session.fold_now();
        assert!(app.write_beside(&path, None));
        rename_page(&mut app, "Meanwhile");
        let told = app.messages.len();
        app.tell_saves(&ctx, true);
        assert!(app.saves_under_way() && app.messages.len() == told, "{name}");
        assert!(app.copies_done(&ctx, false));
        assert_eq!((app.session.file_name.as_deref(), app.session.dirty(), page_on_disk(&file).as_str()), (Some(path.as_str()), true, "Copied"));
        app.save(&ctx, false);
        assert!(app.session.is_saving() && app.session.dirty(), "{name}");
        app.session.finish_fold();
        app.tell_saves(&ctx, true);
        assert_eq!((app.session.dirty(), page_on_disk(&file).as_str()), (false, "Meanwhile"));
        assert!(app.messages.last().is_some_and(|m| m.level == crate::style::Level::Ok && m.text.contains("plant.oec")), "{:?}", app.messages.last().map(|m| &m.text));
    }
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A split project in `dir`, saved beside the window, and a function that changes a page of it as another program does.
fn split_project(name: &str) -> (App, egui::Context, std::path::PathBuf, std::path::PathBuf) {
    let (mut app, ctx, dir, _) = app_with_folder(name);
    let file = dir.join("split").join("plant.oecp");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    assert!(app.write_beside(&file.display().to_string(), None));
    assert!(app.copies_done(&ctx, false) && !app.session.dirty());
    (app, ctx, dir, file)
}

/// Another program changes the page `page` in the files of the split project `file`.
fn split_theirs(file: &std::path::Path, page: usize, change: impl FnOnce(&mut openecraft_core::model::Page)) {
    let before = openecraft_core::projects::read_path(file).unwrap().0;
    let mut theirs = before.clone();
    change(&mut theirs.pages[page]);
    let (before, after) = (openecraft_core::storage::split(&before).unwrap(), openecraft_core::storage::split(&theirs).unwrap());
    for (name, text) in after.iter().filter(|(name, text)| before.get(*name) != Some(text)) {
        std::fs::write(file.parent().unwrap().join(name), text).unwrap();
    }
}

fn edit_page(app: &mut App, page: usize, change: impl FnOnce(&mut openecraft_core::model::Page)) {
    change(&mut app.session.prj.test_edit().pages[page]);
    app.session.commit(true);
}

/// Files of a split project another program changed are read in; what was edited while it was written stays, unsaved, also
/// on a page of theirs, and one value both changed is a conflict.
#[test]
fn a_split_project_saved_beside_the_window_takes_the_files_of_others_in() {
    let (mut app, ctx, dir, file) = split_project("save-split-beside");
    split_theirs(&file, 0, |p| p.name = "Theirs".into());
    edit_page(&mut app, 1, |p| p.name = "Ours".into());
    app.save(&ctx, false);
    assert!(app.session.is_saving());
    edit_page(&mut app, 0, |p| p.description = "Meanwhile".into());
    edit_page(&mut app, 2, |p| p.name = "Meanwhile".into());
    app.finish_saves(&ctx);
    let state = |p: &openecraft_core::model::Project| (p.pages[..3].iter().map(|p| p.name.clone()).collect::<Vec<_>>(), p.pages[0].description.clone());
    let whole = (vec!["Theirs".to_string(), "Ours".into(), "Meanwhile".into()], "Meanwhile".to_string());
    assert_eq!((state(&app.session.prj), app.session.dirty()), (whole.clone(), true));
    app.save(&ctx, false);
    app.finish_saves(&ctx);
    assert!(!app.session.dirty() && app.session.replay_conflicts().is_empty());
    assert_eq!(state(&openecraft_core::projects::read_path(&file).unwrap().0), whole);
    // Both changed one value: told, never dropped without a word.
    split_theirs(&file, 0, |p| p.name = "Theirs again".into());
    edit_page(&mut app, 1, |p| p.name = "Ours again".into());
    app.save(&ctx, false);
    edit_page(&mut app, 0, |p| p.name = "Mine".into());
    app.finish_saves(&ctx);
    assert_eq!((app.session.prj.pages[0].name.as_str(), app.session.replay_conflicts().len()), ("Theirs again", 1));
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// An open edit keeps what came of the save waiting, and another program changes one more file.
#[test]
fn a_split_project_has_what_others_changed_between_the_save_and_the_read() {
    use openecraft_core::engine::{PropRef, TypedOp, Value};
    let (mut app, ctx, dir, file) = split_project("save-split-gap");
    split_theirs(&file, 0, |p| p.name = "Theirs".into());
    edit_page(&mut app, 1, |p| p.name = "Ours".into());
    app.save(&ctx, false);
    app.session.wait_folded();
    let op = TypedOp::set(&app.session.prj, app.session.prj.pages[1].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    app.session.apply_typed(vec![op]).unwrap();
    app.tell_saves(&ctx, false);
    assert!(app.session.is_saving());
    split_theirs(&file, 2, |p| p.name = "Later".into());
    app.session.commit(true);
    app.finish_saves(&ctx);
    let names = |p: &openecraft_core::model::Project| p.pages[..3].iter().map(|p| p.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&app.session.prj), ["Theirs", "Typed", "Later"]);
    app.save(&ctx, false);
    app.finish_saves(&ctx);
    assert!(!app.session.dirty());
    assert_eq!(names(&openecraft_core::projects::read_path(&file).unwrap().0), ["Theirs", "Typed", "Later"]);
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Undo after the files of others were read in: of an edit made while the project was written and of one before it.
#[test]
fn undo_after_a_split_project_took_the_files_of_others_in_leaves_theirs() {
    let (mut app, ctx, dir, file) = split_project("save-split-undo");
    let page = |app: &App| (app.session.prj.pages[0].name.clone(), app.session.prj.pages[0].description.clone(), app.session.prj.pages[1].name.clone());
    let (_, description, name) = page(&app);
    split_theirs(&file, 0, |p| p.name = "Theirs".into());
    edit_page(&mut app, 1, |p| p.name = "Ours".into());
    app.save(&ctx, false);
    edit_page(&mut app, 0, |p| p.description = "Meanwhile".into());
    app.finish_saves(&ctx);
    assert_eq!(page(&app), ("Theirs".into(), "Meanwhile".into(), "Ours".into()));
    app.session.undo();
    assert_eq!(page(&app), ("Theirs".into(), description.clone(), "Ours".into()));
    app.session.undo();
    assert_eq!(page(&app), ("Theirs".into(), description.clone(), name.clone()));
    app.session.commit(true);
    app.save(&ctx, false);
    app.finish_saves(&ctx);
    let disk = openecraft_core::projects::read_path(&file).unwrap().0;
    assert_eq!((disk.pages[0].name.as_str(), &disk.pages[0].description, &disk.pages[1].name), ("Theirs", &description, &name));
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The save is over and an edit is open again: it ends, and the files of others are read in.
#[test]
fn an_edit_open_after_the_save_does_not_keep_the_files_of_others_out() {
    use openecraft_core::engine::{PropRef, TypedOp, Value};
    let (mut app, ctx, dir, file) = split_project("save-split-open");
    split_theirs(&file, 0, |p| p.name = "Theirs".into());
    edit_page(&mut app, 1, |p| p.name = "Ours".into());
    app.save(&ctx, false);
    assert!(app.session.finish_save_as());
    let op = TypedOp::set(&app.session.prj, app.session.prj.pages[1].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    app.session.apply_typed(vec![op]).unwrap();
    app.finish_saves(&ctx);
    assert_eq!((app.session.prj.pages[0].name.as_str(), app.session.prj.pages[1].name.as_str()), ("Theirs", "Typed"));
    assert!(app.messages.last().is_some_and(|m| m.level == crate::style::Level::Ok), "{:?}", app.messages.last().map(|m| &m.text));
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Files of others that cannot be read are told once, and not as changes that could not be saved.
#[test]
fn files_of_others_that_cannot_be_read_are_told_once() {
    let (mut app, ctx, dir, file) = split_project("save-split-unread");
    split_theirs(&file, 0, |p| p.name = "Theirs".into());
    edit_page(&mut app, 1, |p| p.name = "Ours".into());
    app.save(&ctx, false);
    assert!(app.session.finish_save_as());
    let page = file.with_file_name("pages").join(format!("{}.json", app.session.prj.pages[2].id));
    let whole = std::fs::read(&page).unwrap();
    std::fs::write(&page, b"{").unwrap();
    let told = app.messages.len();
    app.finish_saves(&ctx);
    let errors = app.messages.iter().skip(told).filter(|m| m.level == crate::style::Level::Error).count();
    assert_eq!((errors, app.session.take_save_error()), (1, None));
    std::fs::write(&page, whole).unwrap();
    app.session.take_in_kept().unwrap();
    assert_eq!(app.session.prj.pages[0].name, "Theirs");
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a save found out of order in the folder is told, once.
#[test]
fn the_notes_of_a_save_of_a_split_project_are_told() {
    let (mut app, ctx, dir, file) = split_project("save-split-notes");
    std::fs::remove_file(file.with_file_name(".gitattributes")).unwrap();
    std::fs::create_dir_all(file.with_file_name(".gitattributes.tmp").join("x")).unwrap();
    edit_page(&mut app, 1, |p| p.name = "Ours".into());
    let told = app.messages.len();
    app.save(&ctx, false);
    app.finish_saves(&ctx);
    app.finish_saves(&ctx);
    let notes = app.messages.iter().skip(told).filter(|m| m.level == crate::style::Level::Warning && m.text.contains(".gitattributes")).count();
    assert_eq!((notes, app.messages.last().map(|m| m.level)), (1, Some(crate::style::Level::Ok)));
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The error of a Save as beside the window is seen: a window that closes stays for it, once.
#[test]
fn closing_stays_open_with_the_error_of_a_save_as() {
    let (mut app, ctx, dir, _) = app_with_folder("save-as-close");
    let copy = dir.join("copy").join("copy.oecproj");
    assert!(app.session.save_as_beside(&copy.display().to_string()));
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::write(copy.with_file_name("notes.txt"), b"theirs").unwrap();
    app.request_replace(&ctx, Replace::Close { restart: false });
    assert!(app.shutdown.is_none() && app.discard.pending().is_none());
    assert!(app.messages.last().is_some_and(|m| m.level == crate::style::Level::Error), "{:?}", app.messages.last().map(|m| &m.text));
    app.request_replace(&ctx, Replace::Close { restart: false });
    assert!(app.shutdown.is_some());
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Such a Save is not made again over an edit in progress: that would write the half-made edit and
/// count the committed one, which the files lack, as saved.
#[test]
fn a_save_that_finds_changed_files_waits_for_the_end_of_an_edit() {
    use openecraft_core::engine::{PropRef, TypedOp, Value};
    let (mut app, ctx, dir, file) = app_with_folder("save-beside-typing");
    rename_theirs(&app, &file, 0);
    app.session.prj.test_edit().pages[0].description = "Ours".into();
    app.session.commit(true);
    app.save(&ctx, false);
    assert!(app.session.is_saving());
    let op = TypedOp::set(&app.session.prj, app.session.prj.pages[1].id, PropRef::PageName, Value::Text("Typed".into())).unwrap();
    app.session.apply_typed(vec![op]).unwrap();
    app.windows_busy = true;
    app.session.finish_fold();
    let told = app.messages.len();
    app.commit_frame(&ctx);
    assert!(app.session.is_saving() && app.session.dirty() && app.session.has_open_ops() && app.messages.len() == told);
    assert_ne!(openecraft_core::projects::read_path(&file).unwrap().0.pages[1].name, "Typed", "not half-made");
    app.windows_busy = false;
    app.commit_frame(&ctx);
    app.finish_saves(&ctx);
    assert!(!app.session.is_saving() && !app.session.dirty());
    assert!(app.messages[told..].iter().any(|m| m.text.contains("plant.oecproj")));
    drop(app);
    let pages = openecraft_core::projects::read_path(&file).unwrap().0.pages;
    assert_eq!((pages[0].name.as_str(), pages[0].description.as_str(), pages[1].name.as_str()), ("Theirs", "Ours", "Typed"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A branch shown while a Save is written: its result is told first, also the files it kept that the
/// fold did not look at.
#[test]
fn a_switch_to_a_branch_tells_the_save_beside_the_window() {
    let (mut app, ctx, dir, file) = app_with_folder("save-beside-branch");
    app.session.create_branch("b").unwrap();
    rename_page(&mut app, "Beside");
    rename_theirs(&app, &file, 1);
    app.save(&ctx, false);
    assert!(app.session.is_saving());
    let told = app.messages.len();
    app.switch_branch(&ctx, Some("b")).unwrap();
    assert_eq!(app.session.branch_name(), Some("b"));
    let warned = |m: &crate::app::Message| m.level == crate::style::Level::Warning && m.text.contains("Another program changed files");
    assert!(app.messages[told..].iter().any(warned), "{:?}", app.messages[told..].iter().map(|m| &m.text).collect::<Vec<_>>());
    app.switch_branch(&ctx, None).unwrap();
    assert_eq!((app.session.prj.pages[0].name.as_str(), app.session.prj.pages[1].name.as_str()), ("Beside", "Theirs"));
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The state of the app stored while a fold is written waits for nothing and keeps no unsaved copy.
#[test]
fn storing_the_state_of_the_app_waits_for_no_fold() {
    struct Kept(std::collections::HashMap<String, String>);
    impl eframe::Storage for Kept {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.into(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }
    let (mut app, _ctx, dir, file) = app_with_folder("store-beside-fold");
    rename_page(&mut app, "Beside");
    app.session.suspend();
    assert!(app.session.is_folding());
    let mut kept = Kept(Default::default());
    eframe::App::save(&mut app, &mut kept);
    assert!(app.session.is_folding() && app.session.dirty(), "the fold goes on");
    let shell: ShellState = stored::get(&kept, UI_KEY).unwrap();
    assert!(!shell.dirty, "the journal has the edit");
    app.session.finish_fold();
    assert_eq!(page_on_disk(&file), "Beside");
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A journal that cannot be written: one message, and the status bar as long as it lasts.
#[test]
fn a_journal_that_cannot_be_written_shows_in_the_status_bar() {
    let (mut app, ctx, fs) = app_on_own_file_system();
    let dir = std::path::PathBuf::from(app.session.file_name.clone().unwrap());
    let journal = dir.with_file_name(openecraft_core::store::journal::DIR);
    let shown = |app: &mut App| {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| _ = app.source_segment(ui));
        out.textures_delta.clear();
        out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains("Journal not written")))
    };
    assert!(!shown(&mut app));
    for file in fs.list(&journal).unwrap_or_default() {
        fs.remove_file(&file.path).unwrap();
    }
    fs.remove_dir(&journal).ok();
    fs.write(&journal, b"in the way").unwrap();
    app.session.prj.test_edit().info.name = "Edited".into();
    app.session.commit(true);
    app.session.fold_now();
    app.tell_session_notes(&ctx);
    app.tell_session_notes(&ctx);
    let told = app.messages.iter().filter(|m| m.text == status_bar::Outage::Journal.text()).count();
    assert_eq!(told, 1, "{:?}", app.session.journal_error());
    assert!(shown(&mut app));
}

/// Every file below `dir` with its content.
fn all_files(dir: &std::path::Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut files = std::collections::BTreeMap::new();
    for path in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
        if path.is_dir() {
            files.extend(all_files(&path));
        } else {
            files.insert(path.clone(), std::fs::read(&path).unwrap());
        }
    }
    files
}

#[test]
fn save_as_asks_before_it_replaces_a_project_the_file_dialog_did_not_ask_about() {
    use openecraft_core::store::{FolderStore, ProjectFolderStore};
    for ext in ["oecproj", "oecp"] {
        let dir = std::env::temp_dir().join(format!("openecraft-app-save-as-moved-{ext}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("plant")).unwrap();
        std::fs::write(dir.join("notes.txt"), "other files").unwrap();
        let there = dir.join("plant").join(format!("plant.{ext}"));
        let mut old = openecraft_core::sample::demo_project();
        old.info.name = "Old".into();
        let name = |there: &std::path::Path| {
            let loaded = if ext == "oecp" { FolderStore::open(there).unwrap().peek() } else { ProjectFolderStore::open(there).unwrap().peek() };
            loaded.unwrap().project.info.name
        };
        if ext == "oecp" {
            FolderStore::create(&there, &old).unwrap();
        } else {
            ProjectFolderStore::create(&there, &old).unwrap();
        }
        let before = all_files(&dir);
        let (mut app, ctx) = app();
        app.session.prj.test_edit().info.name = "New".into();
        // The dialog asked about nothing: there is no such file.
        let picked = dir.join(format!("plant.{ext}")).display().to_string();
        app.save_picked(&ctx, &picked, picked.clone());
        assert_eq!(app.replaces.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(), [there.to_str().unwrap()]);
        assert!(app.saves_under_way() && app.session.file_name.is_none(), "closing waits for the answer");
        // Asked again, it is one question.
        app.save_picked(&ctx, &picked, picked.clone());
        assert_eq!(app.replaces.len(), 1);
        // Cancel.
        app.replaces.clear();
        assert!(all_files(&dir) == before, "nothing of the old project changes without the yes");
        app.save_picked(&ctx, &picked, picked.clone());
        let r = app.replaces.remove(0);
        app.agree_replaces(&ctx, r);
        app.finish_saves(&ctx);
        assert!(errors(&app).is_empty(), "{:?}", errors(&app));
        assert_eq!((name(&there).as_str(), app.session.file_name.as_deref()), ("New", there.to_str()));
        // Its own place is saved to without a question, and so is the one the dialog asked about.
        app.save_picked(&ctx, &picked, picked.clone());
        app.save_picked(&ctx, there.to_str().unwrap(), there.display().to_string());
        app.finish_saves(&ctx);
        assert!(app.replaces.is_empty() && errors(&app).is_empty(), "{:?}", errors(&app));
        drop(app);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn a_place_that_moved_while_the_question_was_open_is_asked_about_too() {
    use openecraft_core::store::ProjectFolderStore;
    let dir = std::env::temp_dir().join(format!("openecraft-app-save-as-deeper-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("plant")).unwrap();
    std::fs::write(dir.join("notes.txt"), "other files").unwrap();
    let there = dir.join("plant").join("plant.oecproj");
    ProjectFolderStore::create(&there, &openecraft_core::sample::demo_project()).unwrap();
    let (mut app, ctx) = app();
    let picked = dir.join("plant.oecproj").display().to_string();
    app.save_picked(&ctx, &picked, picked.clone());
    // Meanwhile the project there is gone but for some files, and one lies a folder deeper.
    std::fs::remove_file(&there).unwrap();
    let deeper = dir.join("plant").join("plant").join("plant.oecproj");
    std::fs::create_dir_all(deeper.parent().unwrap()).unwrap();
    ProjectFolderStore::create(&deeper, &openecraft_core::sample::demo_project()).unwrap();
    let before = all_files(&dir);
    let r = app.replaces.remove(0);
    app.agree_replaces(&ctx, r);
    app.finish_saves(&ctx);
    assert_eq!(app.replaces.iter().map(|r| r.path.as_str()).collect::<Vec<_>>(), [deeper.to_str().unwrap()]);
    assert!(all_files(&dir) == before && app.session.file_name.is_none(), "nothing is written before the second yes");
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// Neither the journal nor the project files can be written (roadmap 3.26): the status bar and one message say that
/// nothing is on the disk and what to do, not that the files have the changes; both go once it works again.
#[test]
fn changes_that_cannot_be_written_anywhere_are_told_as_such() {
    let (mut app, ctx, fs) = app_on_own_file_system();
    let dir = std::path::PathBuf::from(app.session.file_name.clone().unwrap()).parent().unwrap().to_path_buf();
    let shown = |app: &mut App, text: &str| {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| _ = app.source_segment(ui));
        out.textures_delta.clear();
        out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains(text)))
    };
    // A file where the folder was: nothing can be written below it.
    let away = dir.with_file_name("away");
    fs.rename(&dir, &away).unwrap();
    fs.write(&dir, b"in the way").unwrap();
    for name in ["Edited", "Edited again"] {
        app.session.prj.test_edit().info.name = name.into();
        app.session.commit(true);
        // Before the files were tried.
        app.tell_session_notes(&ctx);
        app.session.fold_now();
        app.tell_session_notes(&ctx);
        app.tell_session_notes(&ctx);
    }
    assert!(app.session.folder_failed() && app.session.journal_error().is_some());
    assert!(shown(&mut app, "Changes not written") && !shown(&mut app, "Journal not written"));
    let told = |app: &App, text: &str| app.messages.iter().filter(|m| m.text == text).count();
    assert_eq!(told(&app, status_bar::Outage::Folder.text()), 1, "{:?}", app.messages.iter().map(|m| &m.text).collect::<Vec<_>>());
    assert_eq!(told(&app, status_bar::Outage::Journal.text()), 0, "the files do not have the changes");
    fs.remove_file(&dir).unwrap();
    fs.rename(&away, &dir).unwrap();
    app.session.fold_now();
    assert!(!app.session.folder_failed(), "{:?}", app.session.take_save_error());
    assert!(!shown(&mut app, "Changes not written"));
}

/// A job holds the files while the journal cannot be written: the message does not say that the files take the changes, and
/// nothing is told anew before a change waits.
#[test]
fn a_failed_journal_while_a_job_holds_the_files_is_told_as_such() {
    use openecraft_core::store::{journal, layout, ProjectFolder};
    let dir = std::env::temp_dir().join(format!("openecraft-app-journal-held-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &openecraft_core::sample::demo_project()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    // A file where the folder of the journal belongs.
    let lines = manifest.parent().unwrap().join(journal::DIR);
    let _ = std::fs::remove_dir_all(&lines);
    std::fs::create_dir_all(lines.parent().unwrap()).unwrap();
    std::fs::write(&lines, b"in the way").unwrap();
    let (mut app, ctx) = app();
    app.file_loaded(&ctx, load(&manifest, Purpose::Project));
    app.finish_reading(&ctx);
    let edit = |app: &mut App, name: &str| {
        app.session.prj.test_edit().info.name = name.into();
        app.session.commit(true);
        for _ in 0..1000 {
            if app.session.journal_error().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(app.session.journal_error().is_some());
    };
    // How often the failure was told as `Waiting` and as `Journal` now.
    let told = |app: &mut App, ctx: &egui::Context| {
        app.messages.clear();
        app.tell_session_notes(ctx);
        [status_bar::Outage::Waiting, status_bar::Outage::Journal].map(|o| app.messages.iter().filter(|m| m.text == o.text()).count())
    };
    let hold = app.session.hold_files().unwrap();
    edit(&mut app, "Edited");
    assert!(app.session.dirty());
    assert_eq!(status_bar::Outage::of(&app.session), status_bar::Outage::Waiting);
    assert_eq!(told(&mut app, &ctx), [1, 0]);
    drop(hold);
    assert_ne!(status_bar::Outage::of(&app.session), status_bar::Outage::Waiting);
    drop(app);
    // The files took the changes, and that was told: a job without an edit is nothing to tell.
    let (mut app, ctx) = self::app();
    app.file_loaded(&ctx, load(&manifest, Purpose::Project));
    app.finish_reading(&ctx);
    edit(&mut app, "Edited again");
    app.session.fold_now();
    assert!(!app.session.dirty());
    assert_eq!(told(&mut app, &ctx), [0, 1]);
    let hold = app.session.hold_files().unwrap();
    assert_eq!(status_bar::Outage::of(&app.session), status_bar::Outage::Journal);
    assert_eq!(told(&mut app, &ctx), [0, 0], "nothing waits");
    edit(&mut app, "Edited during the job");
    assert_eq!(status_bar::Outage::of(&app.session), status_bar::Outage::Waiting);
    assert_eq!(told(&mut app, &ctx), [1, 0]);
    assert_eq!(told(&mut app, &ctx), [0, 0], "once");
    drop(hold);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_name_the_file_dialog_gave_without_its_extension_is_asked_about() {
    let dir = std::env::temp_dir().join(format!("openecraft-app-save-as-ext-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let there = dir.join("plant.oec");
    std::fs::write(&there, "theirs").unwrap();
    let (mut app, ctx) = app();
    let picked = dir.join("plant").display().to_string();
    app.save_picked(&ctx, &picked, io::with_ext(&picked, "oec"));
    assert_eq!((app.replaces.len(), std::fs::read(&there).unwrap().as_slice()), (1, b"theirs".as_slice()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn save_as_onto_a_folder_another_program_has_open_is_refused() {
    use openecraft_core::fsys::{self, FileSystem};
    use openecraft_core::store::{lease, local, ProjectFolderStore};
    let dir = std::env::temp_dir().join(format!("openecraft-app-save-as-hosted-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("plant")).unwrap();
    std::fs::write(dir.join("notes.txt"), "other files").unwrap();
    let folder = dir.join("plant");
    let there = folder.join("plant.oecproj");
    ProjectFolderStore::create(&there, &openecraft_core::sample::demo_project()).unwrap();
    let (mut app, ctx) = app();
    app.session.prj.test_edit().info.name = "New".into();
    let moved = dir.join("plant.oecproj").display().to_string();
    let refused = |app: &mut App, picked: &str| {
        app.messages.clear();
        app.save_picked(&ctx, picked, picked.into());
        assert!(app.replaces.is_empty() && app.session.file_name.is_none());
        assert!(errors(app).iter().any(|e| e.contains("is open in another program")), "{:?}", errors(app));
    };
    // On this computer, also when it was opened while the question was asked.
    app.save_picked(&ctx, &moved, moved.clone());
    let r = app.replaces.remove(0);
    let before = all_files(&dir);
    let held = fsys::Native.hold(&folder.join(local::LOCK_FILE)).unwrap();
    app.agree_replaces(&ctx, r);
    assert!(errors(&app).iter().any(|e| e.contains("is open in another program")), "{:?}", errors(&app));
    for picked in [&moved, &there.display().to_string()] {
        refused(&mut app, picked);
    }
    drop(held);
    // Under the lease of a share.
    let now = lease::share_now(&fsys::Native, &folder);
    let claimed = lease::claim(fsys::native(), &folder, lease::SessionFile::default(), now, lease::Times::default()).unwrap();
    assert!(matches!(claimed, lease::Claim::Host(_)));
    for picked in [&moved, &there.display().to_string()] {
        refused(&mut app, picked);
    }
    let after = all_files(&dir);
    assert!(before.iter().all(|(path, content)| after.get(path) == Some(content)), "nothing is written beside its host");
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// Save as split project reads a drawing again that could not be read while the folder was gone.
#[test]
fn a_split_project_is_saved_once_the_drawings_can_be_read_again() {
    let (mut app, _ctx) = app();
    let fs: openecraft_core::fsys::Fs = openecraft_core::fsys::MemoryFs::shared();
    let manifest = std::path::PathBuf::from("/openecraft/projects/plant-1/plant.oecproj");
    let mut prj = openecraft_core::sample::demo_project();
    let id = prj.new_id();
    prj.pages[2].graphics_mut().shapes_mut().push(openecraft_core::model::Shape { id, ..Default::default() });
    openecraft_core::store::ProjectFolderStore::create_in(&fs, &manifest, &prj).unwrap();
    let loaded = openecraft_core::store::ProjectFolderStore::open_in(&fs, &manifest).unwrap().load().unwrap();
    app.replace_project_in(Some(fs.clone()), false, loaded.project, Some(manifest.display().to_string()));
    let (folder, away) = (manifest.parent().unwrap(), std::path::Path::new("/openecraft/projects/away"));
    fs.rename(folder, away).unwrap();
    assert!(app.session.prj.pages[2].graphics().shapes().is_empty());
    assert!(app.session.prj.pages[2].graphics_on_disk().is_some_and(|cell| cell.failed().is_some()), "not loaded before");
    fs.rename(away, folder).unwrap();
    let dir = std::env::temp_dir().join(format!("openecraft-app-split-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let result = app.write_project_as(dir.join("copy").with_extension(io::INDEX_EXT).display().to_string());
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(app.session.prj.pages[2].graphics().shapes().len(), 1);
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_variants_of_a_window_macro_are_one_macro_of_the_library() {
    let (mut app, ctx) = app();
    let xml = ema();
    let at = xml.find("<MacroVariant").unwrap();
    let end = xml.find("</EplanPxfRoot>").unwrap();
    let two = format!("{}{}", &xml[..end], xml[at..].replace("VariantId=\"0\"", "VariantId=\"1\""));
    app.file_loaded(&ctx, file(Purpose::Symbols, "drive.ema", two));
    let drive: Vec<_> = app.macro_lib.macros.iter().filter(|m| m.name.starts_with("drive")).map(|m| (m.name.as_str(), m.variant_names())).collect();
    assert_eq!(drive, [("drive (1)", vec!["A".to_string(), "B".to_string()])]);
}

/// An editor with the project file `file` open, as its dialog opens it.
fn editor_on(file: &std::path::Path) -> (App, egui::Context) {
    let (mut app, ctx) = app();
    let (name, bytes) = (file.display().to_string(), std::fs::read(file).unwrap());
    let opened = io::open_project(&name, &bytes);
    app.opened_project(&ctx, name, AfterReading::Loaded { handle: None, bytes, new_window: false, target: None }, opened);
    assert_eq!(app.session.file_name.as_deref(), Some(file.to_str().unwrap()));
    (app, ctx)
}

fn rename_project(app: &mut App, name: &str) {
    app.session.prj.test_edit().info.name = name.into();
    app.session.commit(true);
}

/// What the editor knew of the project file is kept until its next start: a change made while it was closed is asked about.
#[test]
fn a_file_changed_between_two_runs_of_the_editor_is_asked_about() {
    let dir = std::env::temp_dir().join(format!("openecraft-between-runs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("plant.oec");
    std::fs::write(&file, openecraft_core::sample::demo_project().to_json()).unwrap();
    let (mut app, ctx) = editor_on(&file);
    app.autosave.use_store_for_test(openecraft_ui::io::Store::at(dir.join("copies").display().to_string()));
    rename_project(&mut app, "First run");
    app.save(&ctx, false);
    let mut kept = crate::app::tests::Memory::default();
    eframe::App::save(&mut app, &mut kept);
    // The copy of the project, which the editor keeps in a store of its own.
    eframe::Storage::set_string(&mut kept, "project_packed", openecraft_core::archive::pack(&app.session.prj));
    let mut theirs = openecraft_core::sample::demo_project();
    theirs.info.name = "Theirs".into();
    std::fs::write(&file, theirs.to_json()).unwrap();
    let ctx = egui::Context::default();
    let mut cc = eframe::CreationContext::_new_kittest(ctx.clone());
    cc.storage = Some(&kept);
    let mut app = App::new(&cc);
    assert_eq!((app.session.file_name.as_deref(), app.session.prj.info.name.as_str()), (Some(file.to_str().unwrap()), "First run"));
    rename_project(&mut app, "Second run");
    app.save(&ctx, false);
    assert_eq!(app.changed_files.len(), 1);
    assert_eq!(io::read_project("plant.oec", &std::fs::read(&file).unwrap()).unwrap().0.info.name, "Theirs");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The normal case of a file another program changed: a second window of this one, or a run of the command line.
#[test]
fn a_file_the_other_of_two_editors_saved_is_asked_about_before_it_is_written_over() {
    let dir = std::env::temp_dir().join(format!("openecraft-two-editors-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("plant.oec");
    std::fs::write(&file, openecraft_core::sample::demo_project().to_json()).unwrap();
    let name = || io::read_project("plant.oec", &std::fs::read(&file).unwrap()).unwrap().0.info.name;
    let ((mut one, ctx), (mut two, ctx2)) = (editor_on(&file), editor_on(&file));
    rename_project(&mut one, "One");
    one.save(&ctx, false);
    assert!(one.changed_files.is_empty() && !one.session.dirty());
    // The second closes with Save: the close waits for the answer and nothing is written meanwhile.
    rename_project(&mut two, "Two");
    let theirs = std::fs::read(&file).unwrap();
    let files = || std::fs::read_dir(&dir).unwrap().count();
    let beside = files();
    two.request_replace(&ctx2, crate::app::Replace::Project(Box::new(openecraft_core::model::Project::new_default()), None));
    two.discard.save();
    two.save(&ctx2, false);
    let after = |app: &mut App| {
        let (dirty, busy) = (!app.unsaved_projects(false).is_empty(), app.saves_under_way());
        app.discard.after_save(dirty, busy)
    };
    assert_eq!(two.changed_files.len(), 1);
    assert!(two.changed_files[0].question.contains("plant.oec"));
    assert!(after(&mut two).is_none() && two.discard.saving(), "the close waits");
    two.save(&ctx2, false);
    assert_eq!(two.changed_files.len(), 1, "asked once");
    two.answer_changed(&ctx2, ChangedAnswer::Cancel);
    assert!(after(&mut two).is_none() && two.discard.not_saved && two.session.dirty());
    assert_eq!((std::fs::read(&file).unwrap() == theirs, files()), (true, beside));
    two.discard_cancelled(&ctx2);
    // Overwrite keeps the other version; the next save asks nothing.
    two.save(&ctx2, false);
    two.answer_changed(&ctx2, ChangedAnswer::Overwrite);
    assert!(!two.session.dirty() && two.changed_files.is_empty());
    assert_eq!((name(), std::fs::read(dir.join("plant.oec.replaced-1")).unwrap() == theirs), ("Two".to_string(), true));
    rename_project(&mut two, "Two again");
    two.save(&ctx2, false);
    assert_eq!((name(), two.changed_files.len()), ("Two again".to_string(), 0));
    // Saved under another name, the next save goes there.
    rename_project(&mut one, "One again");
    let other = dir.join("other.oec").display().to_string();
    let written = one.write_project_as(other.clone());
    one.saved(&ctx, written.map(Some));
    rename_project(&mut one, "One in its own file");
    one.save(&ctx, false);
    assert!(one.changed_files.is_empty() && one.session.file_name.as_deref() == Some(other.as_str()));
    assert_eq!(name(), "Two again");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Beside the window: the question comes in a later frame, the close waits for it and for the answer, and overwriting runs
/// beside the window too.
#[test]
fn a_changed_file_saved_beside_the_window_is_asked_about_and_the_close_waits() {
    let dir = std::env::temp_dir().join(format!("openecraft-changed-beside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("plant.oec");
    std::fs::write(&file, openecraft_core::sample::demo_project().to_json()).unwrap();
    let name = || io::read_project("plant.oec", &std::fs::read(&file).unwrap()).unwrap().0.info.name;
    let (mut app, ctx) = editor_on(&file);
    app.session.set_runner(Some(late()));
    let mut other = openecraft_core::sample::demo_project();
    other.info.name = "Theirs".into();
    let theirs = other.to_json();
    std::fs::write(&file, &theirs).unwrap();
    rename_project(&mut app, "Ours");
    let after = |app: &mut App| {
        let (dirty, busy) = (!app.unsaved_projects(false).is_empty(), app.saves_under_way());
        app.discard.after_save(dirty, busy)
    };
    let told = app.messages.len();
    app.request_replace(&ctx, crate::app::Replace::Project(Box::new(openecraft_core::model::Project::new_default()), None));
    app.discard.save();
    app.save(&ctx, false);
    assert!(app.session.is_saving() && app.changed_files.is_empty(), "the window does not wait");
    assert!(after(&mut app).is_none() && app.discard.saving());
    // The job ended after this frame told the saves.
    app.session.finish_fold();
    assert!(app.changed_files.is_empty() && after(&mut app).is_none() && app.discard.saving());
    app.tell_saves(&ctx, true);
    assert_eq!((app.changed_files.len(), app.messages.len(), name()), (1, told, "Theirs".to_string()));
    assert!(app.changed_files[0].question.contains("plant.oec") && after(&mut app).is_none() && app.discard.saving());
    app.answer_changed(&ctx, ChangedAnswer::Overwrite);
    assert!(app.session.is_saving() && app.changed_files.is_empty());
    assert!(after(&mut app).is_none() && app.discard.saving());
    app.finish_saves(&ctx);
    assert_eq!((name(), std::fs::read(dir.join("plant.oec.replaced-1")).unwrap() == theirs.as_bytes()), ("Ours".to_string(), true));
    assert!(app.messages[told..].iter().any(|m| m.text.contains("replaced-1")), "{:?}", app.messages.last().map(|m| &m.text));
    assert!(after(&mut app).is_some());
    // The next save asks nothing.
    rename_project(&mut app, "Ours again");
    app.save(&ctx, false);
    app.finish_saves(&ctx);
    assert_eq!((name(), app.changed_files.len(), app.session.dirty()), ("Ours again".to_string(), 0, false));
    // A window that closes stays where a save under way ends with the question.
    std::fs::write(&file, &theirs).unwrap();
    rename_project(&mut app, "Ours at the end");
    app.save(&ctx, false);
    assert!(!app.copies_done(&ctx, true) && app.changed_files.len() == 1);
    app.answer_changed(&ctx, ChangedAnswer::Cancel);
    assert!(app.session.dirty() && name() == "Theirs");
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A yes holds for the project the user was asked about: one another program changed since is asked about again. The other
/// question about changed files is about the file of the project itself, and only one of them is asked.
#[test]
fn a_project_changed_while_its_question_was_open_is_asked_about_again() {
    let dir = std::env::temp_dir().join(format!("openecraft-app-save-as-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("folder")).unwrap();
    std::fs::write(dir.join("notes.txt"), "other files").unwrap();
    let demo = openecraft_core::sample::demo_project;
    let (own, file, folder) = (dir.join("own.oec"), dir.join("plant.oec"), dir.join("folder").join("folder.oecproj"));
    std::fs::write(&own, demo().to_json()).unwrap();
    std::fs::write(&file, demo().to_json()).unwrap();
    openecraft_core::store::ProjectFolderStore::create(&folder, &demo()).unwrap();
    let (mut app, ctx) = editor_on(&own);
    let mut theirs = demo();
    theirs.info.name = "Theirs".into();
    theirs.pages[0].name = "A longer name of theirs".into();
    for (there, picked) in [(&file, dir.join("plant")), (&folder, dir.join("folder.oecproj"))] {
        rename_project(&mut app, "Ours");
        let ext = there.extension().unwrap().to_str().unwrap();
        let picked = picked.display().to_string();
        app.save_picked(&ctx, &picked, io::with_ext(&picked, ext));
        assert!(app.replaces.len() == 1 && !app.replaces[0].again);
        // Another program writes there before the yes.
        if there == &file {
            std::fs::write(there, theirs.to_json()).unwrap();
        } else {
            openecraft_core::store::ProjectFolderStore::save_to(there, &theirs, None).unwrap();
        }
        let r = app.replaces.remove(0);
        app.agree_replaces(&ctx, r);
        assert_eq!(app.replaces.iter().map(|r| (r.path.as_str(), r.again)).collect::<Vec<_>>(), [(there.to_str().unwrap(), true)]);
        assert_eq!(openecraft_core::projects::read_path(there).unwrap().0.info.name, "Theirs");
        // As it is now it may be replaced.
        let r = app.replaces.remove(0);
        app.agree_replaces(&ctx, r);
        app.finish_saves(&ctx);
        assert!(app.replaces.is_empty() && app.changed_files.is_empty() && errors(&app).is_empty(), "{:?}", errors(&app));
        assert_eq!((openecraft_core::projects::read_path(there).unwrap().0.info.name.as_str(), app.session.file_name.as_deref()), ("Ours", there.to_str()));
    }
    // Its own file, named without the extension: that question alone.
    let (mut app, ctx) = editor_on(&own);
    rename_project(&mut app, "Ours");
    std::fs::write(&own, theirs.to_json()).unwrap();
    app.save_picked(&ctx, dir.join("own").to_str().unwrap(), own.display().to_string());
    assert_eq!((app.replaces.len(), app.changed_files.len()), (0, 1));
    assert_eq!(openecraft_core::projects::read_path(&own).unwrap().0.info.name, "Theirs");
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}
