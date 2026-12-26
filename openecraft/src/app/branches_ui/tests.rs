use crate::app::{App, Replace};
use crate::commands::Cmd;
use crate::projects::MAIN;
use openecraft_core::model::Project;
use openecraft_core::sample::demo_project;
use openecraft_core::store::{layout, ProjectFolder};
use std::collections::HashMap;
use std::path::PathBuf;

/// The editor with the demo project open from a project folder made for the test `tag`.
fn app(tag: &str) -> (App, egui::Context, PathBuf) {
    let dir = std::env::temp_dir().join(format!("openecraft-app-branches-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.autosave.use_store_for_test(openecraft_ui::io::Store::at(dir.join("store").display().to_string()));
    let mut plant = demo_project();
    plant.info.id = Project::new_with_id().info.id;
    plant.info.name = "Plant".into();
    ProjectFolder::create(&dir.join("plant"), &plant).unwrap();
    let manifest = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let loaded = ProjectFolder::open(&manifest).unwrap().load().unwrap();
    app.replace_project(loaded.project, Some(manifest.display().to_string()));
    app.closed = false;
    (app, ctx, manifest)
}

fn describe(app: &mut App, text: &str) {
    app.session.prj.test_edit().pages[0].description = text.into();
    app.session.commit(true);
}

/// The project as its folder has it.
fn stored(manifest: &std::path::Path) -> Project {
    ProjectFolder::open(manifest).unwrap().load().unwrap().project
}

#[test]
fn a_branch_is_shown_and_left_and_the_window_names_it() {
    let (mut app, ctx, manifest) = app("switch");
    let main = app.session.prj.pages[0].description.clone();
    let file = app.session.file_name.clone();
    app.session.create_branch("agent").unwrap();
    app.switch_branch(&ctx, Some("agent")).unwrap();
    assert_eq!(app.session.branch_name(), Some("agent"));
    assert_eq!(app.project_label(MAIN), "Plant (branch agent)");
    assert_eq!(app.origin(), crate::startup::Origin::Branch("agent"));
    assert_eq!(app.origin().label(), "Branch agent of the project folder");
    assert!(app.cmd_tip(Cmd::Save).contains("agent"));
    describe(&mut app, "On the branch");
    assert_eq!(stored(&manifest).pages[0].description, main, "the project waits unchanged");
    app.switch_branch(&ctx, None).unwrap();
    assert_eq!((app.session.prj.pages[0].description.clone(), app.session.file_name.clone()), (main, file));
    assert_eq!(app.project_label(MAIN), "Plant");
    assert!(matches!(app.origin(), crate::startup::Origin::File(_)));
}

#[test]
fn save_on_a_branch_warns_and_writes_no_file() {
    let (mut app, ctx, manifest) = app("save");
    app.session.create_branch("b").unwrap();
    app.switch_branch(&ctx, Some("b")).unwrap();
    describe(&mut app, "Branch");
    let before = stored(&manifest);
    app.save(&ctx, false);
    let last = app.messages.last().expect("a warning");
    assert!(last.level == crate::style::Level::Warning && last.text.contains("written as you edit"), "{}", last.text);
    assert!(stored(&manifest) == before);
    assert_eq!((app.session.branch_name(), app.session.file_name.as_deref()), (Some("b"), None));
}

/// The storage of eframe in memory.
#[derive(Default)]
struct Memory(HashMap<String, String>);

impl eframe::Storage for Memory {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }

    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_string(), value);
    }

    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }

    fn flush(&mut self) {}
}

#[test]
fn the_copy_for_the_next_start_is_the_projects_while_a_branch_is_shown() {
    let (mut app, ctx, manifest) = app("autosave");
    app.session.create_branch("b").unwrap();
    app.switch_branch(&ctx, Some("b")).unwrap();
    describe(&mut app, "Branch");
    let mut storage = Memory::default();
    let kept = ["project_packed", "project", "file_name"];
    kept.iter().for_each(|k| eframe::Storage::set_string(&mut storage, k, "kept".into()));
    eframe::App::save(&mut app, &mut storage);
    assert!(kept.iter().all(|k| storage.0[*k] == "kept"), "the copy of the project stays");
    app.switch_branch(&ctx, None).unwrap();
    eframe::App::save(&mut app, &mut storage);
    assert_eq!(storage.0["file_name"], serde_json::to_string(&Some(manifest.display().to_string())).unwrap());
}

#[test]
fn closing_goes_back_to_the_project() {
    let (mut app, ctx, manifest) = app("close");
    app.session.create_branch("b").unwrap();
    app.switch_branch(&ctx, Some("b")).unwrap();
    describe(&mut app, "Branch");
    app.perform(&ctx, Replace::Close { restart: false });
    assert_eq!((app.session.branch_name(), app.session.file_name.as_deref()), (None, Some(manifest.display().to_string().as_str())));
    assert_eq!(app.session.read_branch("b").unwrap().project().unwrap().pages[0].description, "Branch");
}

#[test]
fn a_branch_is_not_checked_in_as_the_project() {
    let (mut app, ctx, _) = app("vault");
    app.vault.origin = Some(crate::vault::Origin { folder: "1".into(), name: "Plant.oec".into() });
    app.vault.signed_in = true;
    assert!(app.cmd_enabled(Cmd::CheckInVault));
    app.session.create_branch("b").unwrap();
    app.switch_branch(&ctx, Some("b")).unwrap();
    assert!(!app.cmd_enabled(Cmd::CheckInVault));
    assert!(app.check_in_project().unwrap_err().contains("go back to the project"));
    assert!(!app.vault.busy(), "nothing was sent");
    assert!(!app.cmd_tip(Cmd::Save).contains("Vault"), "Save does not check in");
    app.switch_branch(&ctx, None).unwrap();
    assert!(app.cmd_enabled(Cmd::CheckInVault));
}
