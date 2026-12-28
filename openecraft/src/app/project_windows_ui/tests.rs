use super::*;
// uses of the module
use crate::projects::MAIN;

fn app() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.own_windows = true;
    app.set_workspace(Workspace::Panel);
    app.session.prj.test_edit().info.name = "First".into();
    (app, ctx)
}

fn second(app: &mut App, name: &str) -> u32 {
    let mut prj = Project::new_default();
    prj.info.name = name.into();
    app.open_project_window(prj, None);
    *app.projects.ids().last().unwrap()
}

/// A frame with the windows of panes (embedded: the test has no window system).
fn frame(app: &mut App, ctx: &egui::Context) {
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))), ..Default::default() }, |ui| {
        app.follow_front_window(ui.ctx());
        let idx = std::mem::take(&mut app.session.index);
        app.pane_windows(ui.ctx(), &idx);
        app.session.index = idx;
    })
    .drop_without_applying_deltas();
}

#[test]
fn two_projects_open_side_by_side_and_each_window_names_its_project() {
    let (mut app, ctx) = app();
    assert!(app.cmd_enabled(Cmd::OpenInNewWindow) && app.cmd_enabled(Cmd::NewInNewWindow));
    app.run(&ctx, Cmd::NewInNewWindow);
    assert_eq!(app.projects.ids().len(), 2);
    let n = app.projects.ids()[1];
    let window = app.shell.windows.of_project(n).expect("a window of its own");
    assert!(app.pane_window_title(window).contains(&app.project_label(n)));
    assert!(app.pane_window_title(window).ends_with("OpenECraft"));
    // The main window keeps the first project.
    assert_eq!(app.project_label(MAIN), "First");
    assert_eq!(app.session.prj.info.name, "First");
    assert!(crate::dock::find(&app.dock, Pane::Page).is_some());
    frame(&mut app, &ctx);
    frame(&mut app, &ctx);
    assert_eq!(app.current, MAIN, "the project in front is back in place after the frame");
    assert_eq!(app.session.prj.info.name, "First");
}

#[test]
fn panes_show_the_project_of_the_window_in_front() {
    let (mut app, _ctx) = app();
    let n = second(&mut app, "Second");
    let window = app.shell.windows.of_project(n).unwrap();
    let nav = Pane::Navigator(crate::dock::LeftTab::Devices);
    assert_eq!(app.projects.shown(&app.shell.windows, nav), MAIN);
    app.projects.focus(&app.shell.windows, Some(window));
    app.activate(app.projects.front);
    assert_eq!(app.session.prj.info.name, "Second", "the commands and the panes act on it");
    assert_eq!(app.projects.shown(&app.shell.windows, nav), n);
    assert_eq!(app.project_label(MAIN), "First", "the other project is parked, not lost");
    // An edit goes to the project in front only.
    app.session.prj.test_edit().info.name = "Second B".into();
    app.projects.focus(&app.shell.windows, None);
    app.activate(app.projects.front);
    assert_eq!(app.session.prj.info.name, "First");
    assert_eq!(app.project_label(n), "Second B");
}

#[test]
fn closing_a_window_closes_its_project_unless_it_has_unsaved_changes() {
    let (mut app, ctx) = app();
    let a = second(&mut app, "A");
    let b = second(&mut app, "B");
    app.parked.iter_mut().find(|p| p.project == b).unwrap().session.mark_unsaved();
    app.shell.windows.remove(Pane::Project(a));
    app.shell.windows.remove(Pane::Project(b));
    frame(&mut app, &ctx);
    assert_eq!(app.projects.ids(), [MAIN, b], "A closed, B stays");
    assert!(app.shell.windows.of_project(b).is_some(), "its window came back");
    assert!(app.messages.last().is_some_and(|m| m.text.contains('B')));
    assert_eq!(app.parked.len(), 1);
}

/// Whether its window was in front or not.
#[test]
fn a_window_closed_over_a_failed_save_as_comes_back_with_the_error() {
    for front in [true, false] {
        let (mut app, ctx) = app();
        let dir = std::env::temp_dir().join(format!("openecraft-window-save-as-{front}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("plant").join("plant.oecproj");
        openecraft_core::store::ProjectFolderStore::create(&file, &openecraft_core::sample::demo_project()).unwrap();
        app.open_project_window(openecraft_core::projects::read_path(&file).unwrap().0, Some(file.display().to_string()));
        let n = *app.projects.ids().last().unwrap();
        app.activate(n);
        // The job starts once something is in the folder.
        let late = |work: Box<dyn FnOnce() + Send>| {
            drop(std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(100));
                work();
            }));
        };
        app.session.set_runner(Some(openecraft_jobs::Runner::new(late, || {})));
        let copy = dir.join("copy").join("copy.oecproj");
        assert!(app.session.save_as_beside(&copy.display().to_string()));
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::write(copy.with_file_name("notes.txt"), b"theirs").unwrap();
        if !front {
            app.activate(MAIN);
        }
        app.shell.windows.remove(Pane::Project(n));
        app.close_orphans(&ctx);
        assert!(app.projects.ids().contains(&n) && app.shell.windows.of_project(n).is_some(), "{front}");
        assert!(app.messages.last().is_some_and(|m| m.level == crate::style::Level::Error), "{:?}", app.messages.last().map(|m| &m.text));
        app.shell.windows.remove(Pane::Project(n));
        app.close_orphans(&ctx);
        assert_eq!(app.projects.ids(), [MAIN], "told once");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn the_window_in_front_can_be_a_project_that_is_swapped_in_for_the_frame() {
    let (mut app, ctx) = app();
    let n = second(&mut app, "Second");
    app.projects.front = n;
    frame(&mut app, &ctx);
    assert_eq!(app.current, n);
    assert_eq!(app.session.prj.info.name, "Second");
    // Saving keeps the project of the main window for the next start.
    app.activate(MAIN);
    assert_eq!(app.session.prj.info.name, "First");
}

#[test]
fn windows_of_projects_follow_the_workspace_changes() {
    let (mut app, _ctx) = app();
    let n = second(&mut app, "Second");
    app.set_workspace(Workspace::Schematic);
    assert!(app.shell.windows.of_project(n).is_some());
    app.reset_layout();
    assert!(app.shell.windows.of_project(n).is_some());
}

#[test]
fn applying_a_saved_workspace_keeps_the_windows_of_projects() {
    let (mut app, _ctx) = app();
    let n = second(&mut app, "Second");
    let layout = app.current_layout("saved");
    app.apply_layout(&layout);
    assert!(app.shell.windows.of_project(n).is_some());
}

#[test]
fn closing_asks_for_every_project_with_unsaved_changes() {
    let (mut app, _ctx) = app();
    let n = second(&mut app, "Second");
    assert!(app.unsaved_projects(true).is_empty());
    let p = app.parked.iter_mut().find(|p| p.project == n).unwrap();
    p.session.prj.test_edit().info.name = "Changed".into();
    p.session.commit(true);
    // The front project is clean, a parked one is not: only closing cares.
    assert_eq!(app.unsaved_projects(true), vec![n]);
    assert!(app.unsaved_projects(false).is_empty());
}

#[test]
fn keys_changed_with_another_project_in_front_stay_for_every_project() {
    let (mut app, _ctx) = app();
    let n = second(&mut app, "Second");
    app.activate(n);
    let keys = vec![crate::shortcuts::Shortcut::parse("Ctrl+R").unwrap()];
    app.editor.shortcuts.set("rotate", keys.clone());
    app.activate(MAIN);
    assert_eq!(app.editor.shortcuts.keys("rotate"), keys, "the main project keeps the change");
    app.activate(n);
    assert_eq!(app.editor.shortcuts.keys("rotate"), keys);
}

#[test]
fn the_server_and_the_vault_always_work_on_the_main_project() {
    let (mut app, _ctx) = app();
    let n = second(&mut app, "Second");
    app.activate(n);
    assert_eq!(app.with_main(|app| app.session.prj.info.name.clone()), "First");
    assert_eq!(app.current, n, "the project in front comes back");
    assert_eq!(app.session.prj.info.name, "Second");
}

#[test]
fn the_reconnect_offer_belongs_to_the_main_project() {
    let (mut app, ctx) = app();
    app.recovery = Some(crate::startup::ServerProject { url: "http://server".into(), name: "Shared".into() });
    let n = second(&mut app, "Second");
    app.activate(n);
    app.replace_project(Project::new_default(), None);
    app.saved(&ctx, Ok(Some(("second.ecp".into(), Default::default()))));
    app.activate(MAIN);
    assert!(app.recovery.is_some(), "opening or saving another project keeps it");
}

/// The main project shared on a project server at `url`, held by the session `s1`.
fn shared(app: &mut App, url: String) {
    use openecraft_core::collab::{Opened, Shared};
    app.remote = crate::remote::Remote::default();
    app.remote.url = url;
    app.remote.token = "synthetic-token".into();
    let opened = Opened { session: openecraft_core::collab::Session { user: "anna".into(), session: "s1".into() }, ..Default::default() };
    app.remote.shared = Some(Shared::open("plant", opened).0);
}

/// The body of the first request to `listener`.
fn request_body(listener: &std::net::TcpListener) -> String {
    use std::io::Read;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(std::time::Instant::now() < deadline, "no request arrived");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(e) => panic!("listener failed: {e}"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    stream.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
    let mut bytes = Vec::new();
    let mut chunk = [0; 4096];
    let end = loop {
        let read = stream.read(&mut chunk).unwrap();
        assert!(read > 0, "the request ended early");
        bytes.extend_from_slice(&chunk[..read]);
        if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break end + 4;
        }
    };
    let head = String::from_utf8_lossy(&bytes[..end]).to_lowercase();
    let length: usize = head.lines().find_map(|l| l.strip_prefix("content-length:")).map(|v| v.trim().parse().unwrap()).expect("a content length");
    while bytes.len() < end + length {
        let read = stream.read(&mut chunk).unwrap();
        assert!(read > 0, "the body ended early");
        bytes.extend_from_slice(&chunk[..read]);
    }
    String::from_utf8_lossy(&bytes[end..end + length]).into_owned()
}

#[test]
fn saving_to_the_project_server_sends_the_main_project_whichever_window_is_in_front() {
    let (mut app, _ctx) = app();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    shared(&mut app, format!("http://{}", listener.local_addr().unwrap()));
    let n = second(&mut app, "Window project");
    app.activate(n);
    // The Save buttons of the Project server pane and Save and release page of the navigator.
    assert!(app.save_remote(Vec::new()));
    assert_eq!(app.current, n, "the project in front stays in front");
    let body = request_body(&listener);
    assert!(body.contains("\"First\""), "the main project is sent");
    assert!(!body.contains("Window project"), "not the project in front");
}

#[test]
fn checking_in_to_the_vault_takes_the_main_project_whichever_window_is_in_front() {
    let (mut app, _ctx) = app();
    for name in ["First A", "First B", "First C"] {
        app.session.prj.test_edit().info.name = name.into();
        assert!(app.session.commit(true));
    }
    let rev = app.session.history.rev;
    let n = second(&mut app, "Window project");
    app.activate(n);
    assert_ne!(app.session.history.rev, rev);
    app.vault.origin = Some(crate::vault::Origin { folder: "1".into(), name: "plant.ecp".into() });
    app.check_in_project().unwrap();
    assert_eq!(app.vault_ui.saving_rev, rev, "the main project is checked in, and marked saved by the answer");
    assert_eq!(app.current, n);
}

#[test]
fn the_texts_of_a_placement_are_read_only_while_another_user_has_the_page_of_its_function() {
    use openecraft_core::model::{Page, PageKind, SymbolInst};
    let (mut app, _ctx) = app();
    shared(&mut app, "http://127.0.0.1:9".into());
    let symbol = |id: u64, function: u64| SymbolInst { id, sym: "coil".into(), tag: "-K1".into(), function, ..Default::default() };
    let (mut home, mut overview) = (Page::new(1, "1", "Control", PageKind::Schematic), Page::new(2, "2", "Overview", PageKind::Schematic));
    home.symbols.push(symbol(10, 0));
    overview.symbols.push(symbol(20, 10));
    app.session.prj.test_edit().pages = vec![home, overview].into();
    let held = |app: &App, id: u64| openecraft_panes::app::properties_panel::function_held(&app.session.prj, &app.page_limits(), app.session.page, &symbol(id, if id == 20 { 10 } else { 0 }));
    assert_eq!((held(&app, 20), held(&app, 10)), (None, None));
    let lock = openecraft_core::collab::Lock { target: openecraft_core::collab::Target::Page(1), user: "anna".into(), session: "s2".into() };
    app.remote.shared.as_mut().unwrap().locks.push(lock);
    assert!(held(&app, 20).is_some_and(|why| why.contains("anna")));
    assert_eq!(held(&app, 10), None, "the page of a function says so itself");
    app.remote.shared.as_mut().unwrap().locks.clear();
    app.session.prj.test_edit().pages[0].locked = true;
    assert!(held(&app, 20).is_some(), "its page is released");
}

#[test]
fn the_locks_of_the_shared_project_stay_off_the_pages_of_another_project() {
    let (mut app, _ctx) = app();
    shared(&mut app, "http://127.0.0.1:9".into());
    let n = second(&mut app, "Window project");
    app.activate(n);
    let id = 1;
    app.session.prj.test_edit().pages = vec![openecraft_core::model::Page::new(id, "1", "Supply", openecraft_core::model::PageKind::Schematic)].into();
    let mine = openecraft_core::collab::Lock { target: openecraft_core::collab::Target::Page(id), user: "anna".into(), session: "s1".into() };
    app.remote.shared.as_mut().unwrap().locks.push(mine);
    assert!(openecraft_panes::app::remote_ui::page_lock_mark(&app.page_limits(), id).is_none(), "the page of this project is not the locked one");
    app.activate(MAIN);
    assert!(openecraft_panes::app::remote_ui::page_lock_mark(&app.page_limits(), id).is_some());
    app.remote.shared.as_mut().unwrap().locks[0].session = "s2".into();
    app.activate(n);
    assert!(!app.page_held_by_other(0) && app.page_locked_by().is_none(), "its page stays editable");
}

#[test]
fn a_project_folder_parked_behind_another_window_answers_the_other_programs_without_a_frame() {
    use openecraft_core::engine::object::{PropRef, Value};
    use openecraft_core::engine::{ClientId, Op, Origin, Txn, TypedOp, PROJECT};
    use openecraft_core::store::local::{Client, Join};
    use openecraft_core::store::{layout, ProjectFolder};
    let dir = std::env::temp_dir().join(format!("openecraft-app-serve-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &openecraft_core::sample::demo_project()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let (mut app, ctx) = app();
    let loaded = ProjectFolder::open(&manifest).unwrap().load().unwrap();
    app.session.replace(loaded.project, Some(manifest.display().to_string()), None);
    assert!(app.session.is_host());
    // Another window in front: the main project's session, the host, is parked.
    let n = second(&mut app, "Second");
    app.bring_to_front(n);
    assert!(app.session_of(MAIN).is_some_and(Session::is_host) && !app.session.is_host());
    let prj = &app.session_of(MAIN).unwrap().prj;
    let op = TypedOp::SetProp { object: prj.pages[0].id, page: PROJECT, prop: PropRef::PageName, before: Value::Text(prj.pages[0].name.clone()), after: Value::Text("From the command line".into()) };
    let txn = Txn::new(ClientId(u64::from(prj.client)), Origin::Cli, "rename_page", 0, vec![Op::Typed(op)]);
    let folder = manifest.parent().unwrap().to_path_buf();
    let asking = std::thread::spawn(move || {
        let Ok(Join::Joined(client)) = Client::join(&openecraft_core::fsys::Native, &folder) else { panic!("joins the host") };
        client.apply(&txn)
    });
    // As `logic` does while the main window is minimized and `ui` does not run.
    while !asking.is_finished() {
        app.serve_other_programs(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(asking.join().unwrap().is_ok());
    assert_eq!(app.session_of(MAIN).unwrap().prj.pages[0].name, "From the command line");
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_project_folder_open_in_one_window_is_not_opened_in_a_second_one() {
    use openecraft_core::store::{layout, ProjectFolder};
    let dir = std::env::temp_dir().join(format!("openecraft-app-twice-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &openecraft_core::sample::demo_project()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let load = |purpose| Loaded { purpose, name: manifest.display().to_string(), bytes: std::fs::read(&manifest).unwrap(), folder: None, handle: None };
    let (mut app, ctx) = app();
    let other = second(&mut app, "Second");
    app.bring_to_front(MAIN);
    app.file_loaded(&ctx, load(Purpose::Project));
    app.finish_reading(&ctx);
    assert!(app.session.is_host());
    let windows = app.projects.ids().len();
    // In a new window, and in the place of the project of another window: the window that has it comes to the front instead.
    app.file_loaded(&ctx, load(Purpose::ProjectInWindow));
    assert_eq!(app.projects.ids().len(), windows, "no second session follows the first in this program");
    app.bring_to_front(other);
    app.file_loaded(&ctx, load(Purpose::Project));
    assert_eq!(app.current, MAIN);
    assert!(app.session_of(other).is_some_and(|s| !s.follows_host() && !s.is_host()));
    assert!(app.messages.last().unwrap().text.contains("is open in another window already"));
    // Opened again in its own window, it is read again there.
    app.file_loaded(&ctx, load(Purpose::Project));
    app.finish_reading(&ctx);
    assert!(app.session.is_host());
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_project_folder_still_read_for_one_window_is_not_opened_in_a_second_one() {
    use openecraft_core::store::{layout, ProjectFolder};
    let dir = std::env::temp_dir().join(format!("openecraft-app-reading-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ProjectFolder::create(&dir.join("plant"), &openecraft_core::sample::demo_project()).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let load = |purpose| Loaded { purpose, name: manifest.display().to_string(), bytes: std::fs::read(&manifest).unwrap(), folder: None, handle: None };
    let (mut app, ctx) = app();
    let other = second(&mut app, "Second");
    app.bring_to_front(MAIN);
    app.file_loaded(&ctx, load(Purpose::Project));
    assert!(app.reading.is_some(), "the folder is read beside the window");
    // The folder is taken while it is read: no second window starts to read it, and Save as refuses it.
    let windows = app.projects.ids().len();
    app.file_loaded(&ctx, load(Purpose::ProjectInWindow));
    assert_eq!(app.projects.ids().len(), windows);
    assert!(app.messages.last().unwrap().text.contains("is being opened in another window already"));
    app.bring_to_front(other);
    app.messages.clear();
    app.file_loaded(&ctx, load(Purpose::Project));
    assert!(app.messages.last().unwrap().text.contains("is being opened in another window already"));
    assert!(app.write_project_as(manifest.display().to_string()).is_err());
    // The window the read is for may open it again.
    app.bring_to_front(MAIN);
    assert!(!app.folder_being_read_for_another(&manifest.display().to_string(), Some(MAIN)));
    // A read that fails lets the folder go.
    std::fs::remove_file(&manifest).unwrap();
    app.finish_reading(&ctx);
    assert!(!app.folder_being_read_for_another(&manifest.display().to_string(), Some(other)));
    drop(app);
    let _ = std::fs::remove_dir_all(dir);
}

/// The report designer has a draft for each project, which goes with it.
#[test]
fn a_draft_of_the_report_designer_does_not_come_into_another_project() {
    let (mut app, _ctx) = app();
    let n = second(&mut app, "Second");
    app.activate(MAIN);
    app.report_designer_ui.edit_of(MAIN, &app.session.prj).draft.title = "Of the first".into();
    assert!(!app.report_designer_ui.edit_of(n, &app.session.prj).changed(), "the project of another window has its own");
    assert!(app.report_designer_ui.edit_of(MAIN, &app.session.prj).changed());
    app.replace_project(Project::new_default(), None);
    assert!(!app.report_designer_ui.edit_of(MAIN, &app.session.prj).changed());
}

/// The main project is a folder another tab of the browser edits: it is read only, the project
/// of another window is not.
#[test]
fn a_main_folder_another_tab_edits_leaves_the_project_of_another_window_editable() {
    let (mut app, _ctx) = app();
    app.browser_read_only = true;
    assert!(app.view_only());
    let n = second(&mut app, "Second");
    app.activate(n);
    assert!(!app.view_only(), "another project");
    assert!(app.cmd_enabled(crate::commands::Cmd::NewTerminalStrip));
    assert!(app.copy_refused(MAIN, None).is_some(), "the main project still takes nothing");
    app.activate(MAIN);
    assert!(app.view_only());
}

/// Roadmap 4.11: the project server limits the main project, also after its session was replaced, and no other window.
#[test]
fn the_rights_of_a_shared_project_are_those_of_its_window_only() {
    use openecraft_core::collab::{FunctionRight, ProjectRight, Rights};
    let (mut app, ctx) = app();
    let n = second(&mut app, "Second");
    app.activate(MAIN);
    shared(&mut app, "http://127.0.0.1:1".into());
    app.remote.rights = vec![ProjectRight::View];
    app.follow_rights();
    assert!(!app.session.rights.may(ProjectRight::EditPages) && app.plugins.may_export().is_ok());
    assert!(!app.cmd_enabled(Cmd::NewPage) && app.cmd_enabled(Cmd::PrintAll));
    assert_eq!(app.cmd_refusal(Cmd::NewPage).as_deref(), Some("Needs the right Edit project data"));
    app.session.rights = Rights::default();
    app.follow_rights();
    assert!(!app.session.rights.may(ProjectRight::EditPages), "a session of its own gets the rights too");
    app.activate(n);
    assert!(app.session.rights == Rights::default() && *app.plugins.rights() == Rights::default());
    assert!(app.cmd_enabled(Cmd::NewPage));
    app.with_main(|app| assert!(!app.plugins.rights().may(ProjectRight::EditPages)));
    assert!(app.plugins.rights().may(ProjectRight::EditPages));
    // Without the right to export nothing leaves the project: no job is started, no content made.
    app.plugins.set_rights(Rights { project: None, functions: Some([FunctionRight::Generate].into()) });
    let pdf = app.plugins.exporter("pdf").cloned().unwrap();
    assert!(app.exporter_output(&pdf, None, Default::default()).is_err());
    let jobs = app.jobs.len();
    app.run_exporter_with(&ctx, &pdf, None, Default::default());
    assert_eq!(app.jobs.len(), jobs);
    assert!(!app.cmd_enabled(Cmd::PrintAll) && !app.cmd_enabled(Cmd::SaveAs));
}

/// Roadmap 2.25: what the Compare pane compares with belongs to a project, not to the pane.
#[test]
fn each_project_is_compared_with_its_own_source() {
    let (mut app, _ctx) = app();
    let n = second(&mut app, "Second");
    app.compare_ui.open = true;
    let revision = (*app.session.prj).clone();
    app.compare_ui.set_state("Revision A".into(), revision);
    app.activate(n);
    assert!(app.compare_ui.source.is_none() && app.compare_ui.open, "the pane stays open and has nothing of the first project");
    app.activate(MAIN);
    assert_eq!(app.compare_ui.source.as_ref().map(|s| s.0.as_str()), Some("Revision A"));
    // Another project in place of it.
    let mut other = Project::new_with_id();
    other.info.name = "Third".into();
    app.replace_project(other, None);
    assert_eq!(app.session.prj.info.name, "Third");
    assert!(app.compare_ui.source.is_none());
}

/// A translation run shown for one project is never applied to another, and waits for its own.
#[test]
fn a_translation_run_stays_with_its_project() {
    let (mut app, ctx) = app();
    let n = second(&mut app, "Second");
    app.activate(MAIN);
    let mut prj = Project::new_default();
    prj.languages.source = "en".into();
    prj.languages.targets = vec!["de".into()];
    prj.pages[0].description = "Motor".into();
    app.session = Session::new(prj, None);
    let run = |app: &App| {
        let mut run = crate::app::languages_ui::start_run(&app.session, &Default::default(), None, &ctx).unwrap();
        run.plan.add_machine(&app.session.prj, "de", [("Motor".to_string(), "Antrieb".to_string())].into());
        run
    };
    app.languages_ui.run = Some(run(&app));
    app.languages_ui.open = true;
    app.activate(n);
    assert!(app.languages_ui.run.is_none(), "not shown over the other project");
    assert!(app.languages_ui.open, "the pane asked for still opens");
    app.activate(MAIN);
    crate::app::languages_ui::apply_run(&mut app.session, &mut app.languages_ui).unwrap();
    assert_eq!(app.session.prj.languages.lookup("Motor", "de").as_deref(), Some("Antrieb"));
    app.languages_ui.run = Some(run(&app));
    app.replace_project(Project::new_default(), None);
    assert!(app.languages_ui.run.is_none(), "another project took its place");
}

#[test]
fn a_project_opened_beside_draws_with_the_graphics_card_from_its_first_frame() {
    let (mut app, _ctx) = app();
    app.editor.gpu_pages = true;
    // In front before the next frame hands the renderer round.
    let n = second(&mut app, "Second");
    app.bring_to_front(n);
    assert!(app.editor.gpu_pages);
}
