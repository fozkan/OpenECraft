use super::*;
use openecraft_core::store::ProjectStore as _;

#[test]
fn the_window_removes_only_the_kinds_ticked() {
    let opts = Opts { parts: true, structure: false, translations: true, schemes: false, unknown: false };
    let args = compress_args(&opts);
    assert_eq!(args, json!({ "dry_run": false, "parts": true, "structure": false, "translations": true, "schemes": false, "unknown": false }));
    // Every key is a parameter of the command.
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let params: Vec<String> = plugins.command("compress_project").unwrap().params.iter().map(|p| p.name.to_string()).collect();
    assert!(args.as_object().unwrap().keys().all(|k| params.contains(k)), "{params:?}");
}

#[test]
fn the_unused_library_items_are_listed_by_kind_and_a_kind_left_out_stays() {
    let mut prj = openecraft_core::model::Project::default();
    prj.layers.push(openecraft_core::model::graphics::Layer::new("Idle"));
    prj.marking.schemes.push(openecraft_core::marking::Scheme { name: "Idle labels".into(), ..Default::default() });
    let mut u = Unused::of(&prj).unwrap();
    assert_eq!((u.all.count(), u.plan.count()), (2, 2));
    u.toggle(&prj, "layer").unwrap();
    assert_eq!((u.all.count(), u.plan.count(), u.plan.remove.contains_key("layer")), (2, 1, false));
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let command = plugins.command("remove_unused_library_items").unwrap().clone();
    plugins.run(&command, &mut prj, u.args().as_object().unwrap()).unwrap();
    assert_eq!((prj.layers.len(), prj.marking.schemes.len()), (1, 0));
    // An edit takes the list away: it is of the project before.
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.closed = false;
    app.session = crate::session::Session::new(prj, None);
    app.open_maintenance();
    app.maintenance.as_mut().unwrap().library = Some(u);
    app.session.prj.test_edit().info.name = "Renamed".into();
    app.session.commit(true);
    ctx.run_ui(egui::RawInput::default(), |ui| app.maintenance_window(ui.ctx())).textures_delta.clear();
    assert!(app.maintenance.as_ref().unwrap().library.is_none());
}

#[test]
fn the_project_folder_is_reorganised_beside_the_window_and_the_undo_steps_stay() {
    let dir = std::env::temp_dir().join(format!("openecraft-app-{}-reorganise", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let index = dir.join("plant").join("Plant.oecproj");
    openecraft_core::store::ProjectFolderStore::create(&index, &openecraft_core::sample::demo_project()).unwrap();
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.closed = false;
    // No folder: refused with the reason, no job.
    app.session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    app.start_reorganize(&ctx);
    assert!(app.jobs.is_empty() && app.message.is_some());

    let loaded = openecraft_core::store::ProjectFolderStore::open(&index).unwrap().load().unwrap().project;
    app.replace_project(loaded, Some(index.display().to_string()));
    app.session.prj.test_edit().info.name = "Renamed".into();
    app.session.commit(true);
    let (project, steps) = (app.session.prj.info.name.clone(), app.session.history.undo_steps());
    app.open_maintenance();
    app.start_reorganize(&ctx);
    assert_eq!(app.jobs.len(), 1);
    while !app.jobs.is_empty() {
        app.poll_jobs(&ctx);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let backup = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "bak")).expect("a copy beside the folder");
    let shown = app.maintenance.as_ref().unwrap().reorganized.clone().unwrap();
    assert!(shown.contains(&backup.file_name().unwrap().to_string_lossy().into_owned()), "{shown}");
    assert_eq!((app.session.prj.info.name.clone(), app.session.history.undo_steps()), (project, steps));
    app.session.undo();
    app.session.commit(true);
    app.session.fold_now();
    let stored = openecraft_core::store::ProjectFolderStore::open(&index).unwrap().load().unwrap().project;
    assert_ne!(stored.info.name, "Renamed", "one undo takes back the edit before");
    drop(app);
    let _ = std::fs::remove_dir_all(&dir);
}
