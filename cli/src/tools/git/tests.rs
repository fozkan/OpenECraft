use super::*;
use crate::testing::{run, session, temp_dir};
use openecraft_core::store::{layout, ProjectFolder};
use openecraft_git::git;
use std::path::{Path, PathBuf};

/// The demo project in a repository on the branch `start` without a commit: the repository and the folder; none on a
/// computer without git.
fn project(name: &str) -> Option<(PathBuf, PathBuf)> {
    let root = temp_dir(name);
    if let Err(e) = git(&root, &["init", "-q"], None) {
        // CI always has git: there the test must run.
        assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
        eprintln!("skipped: no git on this computer ({e})");
        return None;
    }
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.hooksPath", "no-hooks"), ("core.autocrlf", "false")] {
        git(&root, &["config", key, value], None).unwrap();
    }
    git(&root, &["checkout", "-q", "-b", "start"], None).unwrap();
    let dir = root.join("plant");
    ProjectFolder::create(&dir, &openecraft_core::sample::demo_project()).unwrap();
    Some((root, dir))
}

fn commit(root: &Path) {
    git(root, &["add", "-A"], None).unwrap();
    git(root, &["commit", "-q", "-m", "commit"], None).unwrap();
}

fn manifest(dir: &Path) -> PathBuf {
    std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap()
}

fn ask(dir: &Path) -> Value {
    run(&mut session(), "git_status", json!({ "path": dir.to_str().unwrap() })).unwrap()
}

/// What `compare_projects` has no record for is named by its field, and what has no field either by its file.
#[test]
fn no_change_of_the_project_goes_unnamed() {
    let Some((root, dir)) = project("git-status-other") else { return };
    commit(&root);
    let folder = ProjectFolder::open(&manifest(&dir)).unwrap();
    let mut prj = folder.load().unwrap().project;
    openecraft_core::review::add_comment(&mut prj, 0, openecraft_core::geom::p(0.0, 0.0), "anna", "", "x");
    prj.clients.add(openecraft_core::objectid::Client { number: 5, ..Default::default() });
    folder.save(&prj).unwrap();
    let out = ask(&dir);
    assert_eq!(out["changes"]["changes"], json!([]), "{out}");
    let other = out["other_data"].as_array().unwrap();
    assert!(other.contains(&json!("review")) && other.contains(&json!("clients")), "{out}");

    commit(&root);
    // Another form of the same project.
    let index = dir.join("project.json");
    let text = std::fs::read_to_string(&index).unwrap();
    std::fs::write(&index, format!("{text}\n\n")).unwrap();
    let out = ask(&dir);
    assert_eq!((&out["other_data"], &out["files"]), (&json!([]), &json!([{ "file": "project.json", "change": "changed" }])), "{out}");
    let _ = std::fs::remove_dir_all(&root);
}

/// A program ended before the fold: its changes are in no file git compares.
#[test]
fn changes_that_wait_in_the_journal_are_told() {
    use openecraft_core::engine::{journal::Line, ClientId, Origin, Txn};
    let Some((root, dir)) = project("git-status-journal") else { return };
    commit(&root);
    assert_eq!(ask(&dir)["notes"], json!([]));
    let journal = dir.join("journal");
    std::fs::create_dir_all(&journal).unwrap();
    let txn = Txn::new(ClientId(1), Origin::Editor, "rename_page", 0, Vec::new());
    let segment = journal.join("1-2026-12-03-dead.jsonl");
    std::fs::write(&segment, Line::at(5, 1, "dead", &txn, 0).to_json()).unwrap();
    let out = ask(&dir);
    assert!(out["changed_files"] == 0 && out["notes"][0].as_str().unwrap().contains("ended before"), "{out}");
    assert!(segment.exists(), "nothing is folded");
    let _ = std::fs::remove_dir_all(&root);
}

/// A manifest renamed by hand: only the edit is a change.
#[test]
fn a_renamed_project_is_no_new_one() {
    let Some((root, dir)) = project("git-status-renamed") else { return };
    commit(&root);
    std::fs::rename(manifest(&dir), dir.join("New.oecproj")).unwrap();
    let out = ask(&dir);
    assert!(out["notes"][0].as_str().unwrap().contains("renamed or moved"), "{out}");
    assert_eq!((&out["changes"]["changes"], &out["files"][1]), (&json!([]), &json!({ "file": "New.oecproj", "change": "added" })), "{out}");
    let folder = ProjectFolder::open(&dir.join("New.oecproj")).unwrap();
    let mut prj = folder.load().unwrap().project;
    prj.pages[1].symbols[0].function_text = "edited".into();
    folder.save(&prj).unwrap();
    let out = ask(&dir);
    let list = out["changes"]["changes"].as_array().unwrap();
    assert!(!list.is_empty() && list.iter().all(|c| c["id"] == json!(prj.pages[1].symbols[0].id)), "{out}");
    let _ = std::fs::remove_dir_all(&root);
}

/// `git_status` of a project folder: pages and objects by name, other files by path.
#[test]
fn the_changes_not_committed_are_pages_and_objects() {
    let Some((root, dir)) = project("git-status") else { return };
    let demo = openecraft_core::sample::demo_project();
    let ask = || ask(&dir);

    let out = ask();
    assert_eq!((&out["branch"], &out["commit"], &out["ahead"]), (&json!("start"), &Value::Null, &Value::Null), "{out}");
    assert!(out["notes"][0].as_str().unwrap().contains("no commit") && out["changes"]["added"].as_u64().unwrap() > demo.pages.len() as u64, "{out}");
    commit(&root);
    let out = ask();
    assert_eq!((&out["changed_files"], &out["changes"]["changes"], &out["files"], &out["under_way"]), (&json!(0), &json!([]), &json!([]), &Value::Null), "{out}");
    assert!(out["notes"] == json!([]) && out["commit"].is_string(), "{out}");

    let folder = ProjectFolder::open(&manifest(&dir)).unwrap();
    let mut prj = folder.load().unwrap().project;
    let last = prj.pages.pop().unwrap();
    prj.pages[1].symbols[0].pos.x += 10.0;
    let (page, symbol) = (prj.pages[1].name.clone(), prj.pages[1].symbols[0].id);
    folder.save(&prj).unwrap();
    std::fs::write(dir.join("readme.md"), "x").unwrap();
    let out = ask();
    let list = out["changes"]["changes"].as_array().unwrap();
    assert!(list.iter().any(|c| c["kind"] == "removed" && c["object"] == "Page" && c["id"] == json!(last.id)), "{out}");
    assert!(list.iter().any(|c| c["kind"] == "changed" && c["object"] == "Symbol" && c["id"] == json!(symbol) && c["page"] == json!(page)), "{out}");
    assert_eq!(out["files"], json!([{ "file": "readme.md", "change": "added" }]), "{out}");
    assert!(out["changed_files"].as_u64().unwrap() > 1);

    // A file that does not parse: the changes stay listed, as files.
    let broken = std::fs::read_dir(dir.join("pages")).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "json")).unwrap();
    std::fs::write(&broken, "<<<<<<<").unwrap();
    let out = ask();
    let name = format!("pages/{}", broken.file_name().unwrap().to_str().unwrap());
    assert!(out["changes"].is_null() && out["notes"][0].is_string(), "{out}");
    assert!(out["files"].as_array().unwrap().contains(&json!({ "file": name, "change": "changed" })), "{out}");

    // Not from an agent without a project, and not outside a repository.
    let mut agent = session();
    agent.origin = openecraft_core::engine::Origin::Mcp;
    assert!(run(&mut agent, "git_status", json!({})).is_err());
    let alone = temp_dir("git-status-alone");
    ProjectFolder::create(&alone.join("P"), &demo).unwrap();
    let elsewhere = |dir: &Path| run(&mut session(), "git_status", json!({ "path": dir.to_str().unwrap() }));
    assert!(elsewhere(&alone.join("P")).unwrap_err().contains("git"));
    assert!(elsewhere(&alone).is_err(), "no project");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&alone);
}

/// A filter of the repository is a program of whoever made it.
#[test]
fn an_agent_does_not_start_the_filters_of_a_repository() {
    let Some((root, dir)) = project("git-status-filter") else { return };
    commit(&root);
    git(&root, &["config", "filter.planted.clean", "cat"], None).unwrap();
    let mut s = session();
    let args = json!({ "path": dir.to_str().unwrap() });
    assert!(run(&mut s, "git_status", args.clone()).is_ok());
    s.origin = openecraft_core::engine::Origin::Mcp;
    let e = run(&mut s, "git_status", args.clone()).unwrap_err();
    assert!(e.contains("filter.planted.clean") && openecraft_api::kind_of(&e) == openecraft_api::ErrorKind::Refused, "{e}");
    git(&root, &["config", "--unset", "filter.planted.clean"], None).unwrap();
    assert!(run(&mut s, "git_status", args).is_ok());
    let _ = std::fs::remove_dir_all(&root);
}
