//! What the GitHub workflow of a project repository runs (roadmap 3.17, `crates/openecraft-git/templates/project-check.yml`), run by the
//! built command line in a real git repository.

use openecraft_core::frame::{self, Paper, PlotFrame};
use openecraft_core::model::{PageKind, Project};
use openecraft_core::sample::demo_project;
use openecraft_core::store::{layout, ProjectFolder};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

fn done(dir: &Path, args: &[&str]) {
    let mut git = Command::new("git");
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        git.env_remove(name);
    }
    let out = git.arg("-C").arg(dir).args(args).output().expect("git runs");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

/// Runs the command line: its exit status, output and error output.
fn cli(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_openecraft-cli")).args(["--lang", "en"]).args(args).output().unwrap();
    (out.status.code().unwrap(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn commit(dir: &Path) {
    done(dir, &["add", "-A"]);
    done(dir, &["commit", "-q", "-m", "change"]);
}

fn change(manifest: &Path, edit: impl FnOnce(&mut Project)) {
    let folder = ProjectFolder::open(manifest).unwrap();
    let mut prj = folder.load().unwrap().project;
    edit(&mut prj);
    folder.save(&prj).unwrap();
}

#[test]
fn the_commands_of_the_workflow_find_changed_pages_and_broken_files() {
    if let Err(e) = Command::new("git").arg("--version").output() {
        assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
        eprintln!("skipped: no git on this computer ({e})");
        return;
    }
    let root = std::env::temp_dir().join(format!("openecraft-project-check-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (dir, output) = (root.join("repository/plant"), root.join("changes"));
    let demo = demo_project();
    ProjectFolder::create(&dir, &demo).unwrap();
    let repo = root.join("repository");
    done(&repo, &["init", "-q"]);
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", "no-hooks"), ("core.autocrlf", "false")] {
        done(&repo, &["config", key, value]);
    }
    commit(&repo);
    let manifest: PathBuf = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let project = manifest.to_str().unwrap();
    let changed = |since: &str| -> Value {
        let (code, out, err) = cli(&["--project", project, "changed_pages", "--since", since, "--output", output.to_str().unwrap()]);
        assert_eq!(code, 0, "{err}");
        serde_json::from_str(&out).unwrap()
    };
    let name = |i: usize| openecraft_core::structure::page_full_name(&demo.pages[i]);
    let pictures = || std::fs::read_to_string(output.join("pages.html")).unwrap().matches("data:image/png;base64,").count();

    // Nothing changed.
    let out = changed("HEAD");
    assert!(out["changed"] == serde_json::json!([]) && out["removed"] == serde_json::json!([]) && pictures() == 0, "{out}");

    // One symbol of one page, committed on top of the base.
    change(&manifest, |p| p.pages[1].symbols[0].pos.x += 10.0);
    commit(&repo);
    let out = changed("HEAD^1");
    // Its page, and the pages of the demo that show what follows from it (a report of lengths), but not every page.
    let pages: Vec<&str> = out["changed"].as_array().unwrap().iter().map(|p| p.as_str().unwrap()).collect();
    assert!(pages.contains(&name(1).as_str()) && !pages.contains(&name(0).as_str()) && pages.len() < demo.pages.len(), "{out}");
    assert_eq!(pictures(), pages.len());
    assert!(std::fs::read_to_string(output.join("changes.md")).unwrap().contains(&format!("- `{}`", name(1))));

    // Another file of the same name and size in a document page, which draws the same.
    let embed = |bytes: &[u8]| {
        let document = openecraft_core::document::Document::new("datasheet.pdf", bytes);
        change(&manifest, |p| {
            p.pages[0].kind = PageKind::Document;
            *p.pages[0].graphics_mut().document_mut() = Some(document);
        });
        commit(&repo);
    };
    embed(b"one");
    embed(b"two");
    assert_eq!(changed("HEAD^1")["changed"], serde_json::json!([name(0)]));
    assert_eq!(pictures(), 1);

    // A page too tall for a picture is listed, and the others keep theirs.
    change(&manifest, |p| {
        frame::set(p, PlotFrame { name: "Tall".into(), paper: Paper::Custom, custom: [50.0, 5000.0], ..Default::default() }).unwrap();
        p.pages[0].frame = "Tall".into();
        p.pages[1].symbols[0].pos.x += 10.0;
    });
    commit(&repo);
    let out = changed("HEAD^1");
    let pages = out["changed"].as_array().unwrap();
    assert!(pages.contains(&name(0).into()) && pages.contains(&name(1).into()), "{out}");
    assert_eq!(pictures(), pages.len() - 1);
    assert!(std::fs::read_to_string(output.join("pages.html")).unwrap().contains("too large"));

    // A page taken out.
    let last = demo.pages.len() - 1;
    change(&manifest, |p| p.pages.truncate(last));
    commit(&repo);
    assert_eq!(changed("HEAD^1")["removed"], serde_json::json!([name(last)]));

    let (code, _, err) = cli(&["--project", project, "changed_pages", "--since", "--all"]);
    assert_ne!(code, 0, "{err}");
    assert_eq!(cli(&["check_files", "--path", project]).0, 0);

    // A file with both sides of a merge conflict fails the check of the files.
    let page = std::fs::read_dir(dir.join("pages")).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "json")).unwrap();
    let whole = std::fs::read(&page).unwrap();
    let text = String::from_utf8(whole.clone()).unwrap();
    std::fs::write(&page, format!("<<<<<<< ours\n{text}=======\n{text}>>>>>>> theirs\n")).unwrap();
    let (code, _, err) = cli(&["check_files", "--path", project]);
    assert!(code != 0 && err.contains("pages/"), "{code} {err}");

    // Broken in the base and repaired since: every page is listed, and the command does not fail.
    commit(&repo);
    std::fs::write(&page, whole).unwrap();
    commit(&repo);
    let out = changed("HEAD^1");
    assert!(out["note"].is_string() && out["changed"].as_array().unwrap().len() == last, "{out}");

    // An error of the project check gives an exit status too, a project without one does not.
    let error = |fail: &[&str]| cli(&[&["--project", project, "check"][..], fail].concat());
    let found: Value = serde_json::from_str(&error(&[]).1).unwrap();
    assert_eq!(error(&["--fail_on", "error"]).0 != 0, found["errors"].as_u64().unwrap() > 0);
    change(&manifest, |p| {
        // The symbols of a page twice: their connection points are used by two functions.
        for mut twin in p.pages[1].symbols.clone() {
            twin.id = p.new_id();
            p.pages[1].symbols.push(twin);
        }
    });
    let (code, _, err) = error(&["--fail_on", "error"]);
    assert!(code != 0 && err.contains("The check found"), "{code} {err}");
    let _ = std::fs::remove_dir_all(&root);
}
