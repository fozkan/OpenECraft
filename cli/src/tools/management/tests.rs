use super::*;
use std::collections::BTreeMap;
use openecraft_core::store::ProjectStore;
use crate::testing::*;
use openecraft_core::model::Project;
use openecraft_git::{git, git_files};

fn demo_session() -> Session {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    s
}

fn save_project(dir: &Path, file: &str, name: &str, company: &str) -> String {
    let mut prj = Project::new_default();
    prj.info.name = name.into();
    prj.info.company = company.into();
    let path = dir.join(file);
    std::fs::write(&path, prj.to_json()).unwrap();
    path.display().to_string()
}

#[test]
fn projects_are_indexed_searched_and_changed_in_batch() {
    let dir = temp_dir("mgmt-index");
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let a = save_project(&dir, "a.oec", "Line A", "ACME");
    save_project(&dir.join("sub"), "b.oec", "Line B", "Other");
    std::fs::write(dir.join("notes.txt"), "x").unwrap();
    let mut s = session();
    let db = dir.join("db.json");
    let out = run(&mut s, "index_projects", json!({ "folder": dir.display().to_string(), "database": db.display().to_string(), "verify": true })).unwrap();
    assert_eq!(out["total"], 2);
    assert_eq!(out["projects"][0]["verified"], json!([0, 0]));

    let found = run(&mut s, "search_projects", json!({ "database": db.display().to_string(), "query": "company=acme" })).unwrap();
    assert_eq!(found.as_array().unwrap().len(), 1);
    assert_eq!(found[0]["path"], a);
    let found = run(&mut s, "search_projects", json!({ "folder": dir.display().to_string(), "query": "line" })).unwrap();
    assert_eq!(found.as_array().unwrap().len(), 2);
    // Without database or folder the current folder is searched.
    assert!(run(&mut s, "search_projects", json!({ "query": "nothing-matches-this" })).unwrap().as_array().unwrap().is_empty());

    let dry = run(&mut s, "batch_project_properties", json!({ "folder": dir.display().to_string(), "set": { "creator": "NS", "plant": "North" }, "dry_run": true })).unwrap();
    assert_eq!(dry.as_array().unwrap().len(), 2);
    assert_eq!(dry[0]["written"], false);
    let out = run(&mut s, "batch_project_properties", json!({ "folder": dir.display().to_string(), "query": "company=ACME", "set": { "creator": "NS" }, "replace": "name", "find": "Line", "with": "Conveyor" })).unwrap();
    assert_eq!(out.as_array().unwrap().len(), 1);
    assert_eq!(out[0]["written"], true);
    assert_eq!(out[0]["changes"].as_array().unwrap().len(), 2);
    let changed = Project::from_json(&std::fs::read_to_string(&a).unwrap()).unwrap();
    assert_eq!((changed.info.name.as_str(), changed.info.creator.as_str()), ("Conveyor A", "NS"));
    assert!(run(&mut s, "batch_project_properties", json!({ "folder": dir.display().to_string() })).is_err());
    assert!(run(&mut s, "batch_project_properties", json!({ "set": { "a": "b" } })).is_err());
}

#[test]
fn projects_are_archived_converted_and_verified() {
    let dir = temp_dir("mgmt-archive");
    let mut s = demo_session();
    let v = run(&mut s, "check_project_data", json!({})).unwrap();
    assert_eq!((&v["findings"], &v["check_errors"]), (&json!([]), &json!(known_gaps(s.project().unwrap()).0)));
    s.edit("", |p| { p.devices.insert("-Q99".into(), Default::default()); }).unwrap();
    let v = run(&mut s, "check_project_data", json!({ "repair": true })).unwrap();
    assert_eq!(v["repaired"].as_array().unwrap().len(), 1);

    let path = dir.join("demo.oecz").display().to_string();
    let out = run(&mut s, "archive_project", json!({ "path": path, "comment": "Handover", "compact": true })).unwrap();
    assert_eq!(out["files"][0], "project.oecp");
    let info = run(&mut s, "archive_info", json!({ "path": path })).unwrap();
    assert_eq!((info["name"].as_str(), info["comment"].as_str()), (Some("Demo conveyor"), Some("Handover")));
    let opened = run(&mut s, "open_project", json!({ "path": path, "discard": true })).unwrap();
    assert_eq!(opened["file"], Value::Null);
    assert!(opened.get("conversion").is_none());

    let old = dir.join("old.oec");
    std::fs::write(&old, r#"{ "info": { "name": "Old" }, "pages": [], "next_id": 1 }"#).unwrap();
    let c = run(&mut s, "convert_project", json!({ "path": old.display().to_string() })).unwrap();
    assert_eq!((c["from"].as_u64(), &c["to"]), (Some(0), &openecraft_core::model::FORMAT.shown()));
    assert!(std::fs::read_to_string(&old).unwrap().contains(&format!("\"format\": {}", openecraft_core::model::FORMAT.number())));
    // The original is kept beside it.
    assert!(std::fs::read_to_string(dir.join("old.oec.format0.bak")).unwrap().contains("\"name\": \"Old\""));
    let c = run(&mut s, "convert_project", json!({ "path": path })).unwrap();
    assert!(c["output"].as_str().unwrap().ends_with("demo.oec"));
}

#[test]
fn a_conversion_replaces_no_project_nobody_named() {
    let dir = temp_dir("mgmt-convert-taken");
    let mut s = session();
    let file = dir.join("plant.oec");
    std::fs::write(&file, openecraft_core::sample::demo_project().to_json()).unwrap();
    let mut old = openecraft_core::sample::demo_project();
    old.info.name = "Old".into();
    let index = dir.join("plant").join("plant.oecp");
    openecraft_core::store::FolderStore::create(&index, &old).unwrap();
    let archive = dir.join("plant.oecz");
    std::fs::write(&archive, "theirs").unwrap();
    let path = file.display().to_string();
    for (format, there) in [("oecp", &index), ("oecz", &archive)] {
        let before = std::fs::read(there).unwrap();
        let refused = run(&mut s, "convert_project", json!({ "path": path, "format": format })).unwrap_err();
        assert!(refused.contains(&there.display().to_string()), "{refused}");
        assert_eq!(std::fs::read(there).unwrap(), before);
    }
    // One the user names is written over as before.
    run(&mut s, "convert_project", json!({ "path": path, "output": index.display().to_string() })).unwrap();
    assert_eq!(openecraft_core::store::FolderStore::open(&index).unwrap().load().unwrap().project.info.name, "Demo conveyor");
}

#[test]
fn projects_are_converted_between_file_folder_split_and_archive() {
    let dir = temp_dir("mgmt-split");
    let mut s = session();
    // As opened: the cores of its wires on the rows (plan 2.29 PR 3b-2).
    let mut demo = openecraft_core::sample::demo_project();
    openecraft_core::line::migrate(&mut demo);
    let file = dir.join("demo.oec");
    std::fs::write(&file, demo.to_json()).unwrap();

    // A split project gets a folder of its own next to the file.
    let c = run(&mut s, "convert_project", json!({ "path": file.display().to_string(), "format": "oecp" })).unwrap();
    let index = dir.join("demo").join("demo.oecp");
    assert_eq!(c["output"], index.display().to_string());
    assert!(dir.join("demo/pages").is_dir());
    let opened = run(&mut s, "open_project", json!({ "path": index.display().to_string() })).unwrap();
    assert_eq!(opened["file"], index.display().to_string());
    assert!(s.project().unwrap() == &demo);

    // Back to a project file and into an archive: by format or by the extension.
    let c = run(&mut s, "convert_project", json!({ "path": index.display().to_string(), "format": "oec" })).unwrap();
    let back = dir.join("demo").join("demo.oec");
    assert_eq!(c["output"], back.display().to_string());
    assert!(Project::from_json(&std::fs::read_to_string(&back).unwrap()).unwrap() == demo);
    let archive = dir.join("demo.oecz").display().to_string();
    run(&mut s, "convert_project", json!({ "path": index.display().to_string(), "output": archive })).unwrap();
    assert_eq!(run(&mut s, "archive_info", json!({ "path": archive })).unwrap()["name"], demo.info.name.as_str());
    let other = dir.join("other").join("p.oecp").display().to_string();
    run(&mut s, "convert_project", json!({ "path": archive, "output": other })).unwrap();
    assert!(openecraft_core::store::FolderStore::open(Path::new(&other)).unwrap().load().unwrap().project == demo);
    // A project folder: a folder of its own next to the file, opened through its manifest.
    let manifest = dir.join("folder").join("demo.oecproj");
    let c = run(&mut s, "convert_project", json!({ "path": file.display().to_string(), "output": manifest.display().to_string() })).unwrap();
    assert_eq!(c["output"], manifest.display().to_string());
    run(&mut s, "open_project", json!({ "path": manifest.display().to_string() })).unwrap();
    assert!(s.project().unwrap() == &demo);
    assert!(run(&mut s, "convert_project", json!({ "path": file.display().to_string(), "format": "zip" })).unwrap_err().contains("zip"));

    // Split projects are found and changed like project files.
    std::fs::remove_file(&back).unwrap();
    let found = run(&mut s, "search_projects", json!({ "folder": dir.join("demo").display().to_string(), "query": "" })).unwrap();
    assert_eq!(found.as_array().unwrap().len(), 1);
    assert_eq!((found[0]["path"].as_str(), found[0]["pages"].as_u64()), (index.to_str(), Some(demo.pages.len() as u64)));
    let out = run(&mut s, "batch_project_properties", json!({ "files": index.display().to_string(), "set": { "creator": "NS" } })).unwrap();
    assert_eq!(out[0]["written"], true);
    assert_eq!(openecraft_core::store::FolderStore::open(&index).unwrap().load().unwrap().project.info.creator, "NS");
    let out = run(&mut s, "batch_project_properties", json!({ "files": index.display().to_string(), "set": { "creator": "NS" } })).unwrap();
    assert_eq!(out[0]["written"], false);

    // A template may be a split project.
    run(&mut s, "new_project", json!({ "template": index.display().to_string(), "discard": true })).unwrap();
    assert_eq!(s.project().unwrap().pages.len(), demo.pages.len());
}

#[test]
fn files_of_a_split_project_are_merged_for_git() {
    let dir = temp_dir("mgmt-merge");
    let file = |name: &str, content: &str| {
        let path = dir.join(name);
        std::fs::write(&path, content).unwrap();
        path.display().to_string()
    };
    let mut s = session();
    let base = file("base", r#"{"id":1,"name":"1","symbols":[{"id":2,"tag":"-K1"}]}"#);
    let ours = file("ours", r#"{"id":1,"name":"2","symbols":[{"id":2,"tag":"-K1"}]}"#);
    let theirs = file("theirs", r#"{"id":1,"name":"1","symbols":[{"id":2,"tag":"-Q1"}]}"#);
    let out = run(&mut s, "merge_project_file", json!({ "base": base, "ours": ours, "theirs": theirs, "name": "pages/1.json" })).unwrap();
    assert_eq!(out["conflicts"], json!([]));
    assert_eq!(std::fs::read_to_string(&ours).unwrap(), "{\n  \"id\": 1,\n  \"name\": \"2\",\n  \"symbols\": [\n    {\n      \"id\": 2,\n      \"tag\": \"-Q1\"\n    }\n  ]\n}\n");

    // A conflict fails the command (git then marks the file); the file keeps our value.
    let theirs = file("theirs", r#"{"id":1,"name":"3","symbols":[{"id":2,"tag":"-Q1"}]}"#);
    let err = run(&mut s, "merge_project_file", json!({ "base": base, "ours": ours, "theirs": theirs, "name": "pages/1.json" })).unwrap_err();
    assert!(err.contains("pages/1.json") && err.contains("name"), "{err}");
    assert!(std::fs::read_to_string(&ours).unwrap().contains("\"name\": \"2\""));

    // The name of the file says what it is: the id counter takes the larger value.
    let (base, ours, theirs) = (file("base", "10\n"), file("ours", "15\n"), file("theirs", "12\n"));
    run(&mut s, "merge_project_file", json!({ "base": base, "ours": ours, "theirs": theirs, "name": "data/next_id.json" })).unwrap();
    assert_eq!(std::fs::read_to_string(&ours).unwrap(), "15\n");
}

/// git merges with the command line. An agent merges no single file: the files are those of a saved folder and of a saved
/// split project, where the signature and the policy lie deep in the index.
#[test]
fn an_agent_merges_no_file_of_a_project() {
    use openecraft_core::engine::Origin;
    use openecraft_core::model::checks::AgentPolicy;
    let dir = temp_dir("mgmt-merge-signed");
    let plain = openecraft_core::sample::demo_project();
    let mut signed = plain.clone();
    signed.inspection.header.signed_by = "Anna".into();
    signed.check_settings.agents = AgentPolicy::None;
    let mut s = session();
    let saved = |name: &str, prj: &openecraft_core::model::Project, folder: bool| {
        let at = dir.join(name);
        let entry = at.join(if folder { "p.oecproj" } else { "p.oecp" });
        if folder {
            openecraft_core::store::ProjectFolderStore::create(&entry, prj).unwrap();
        } else {
            std::fs::create_dir_all(&at).unwrap();
            openecraft_core::store::FolderStore::create(&entry, prj).unwrap();
        }
        at
    };
    let holds = |file: &std::path::Path| std::fs::read_to_string(file).is_ok_and(|t| t.contains("\"signed_by\": \"Anna\""));
    for folder in [true, false] {
        let (a, b) = (saved(&format!("a{folder}"), &plain, folder), saved(&format!("b{folder}"), &signed, folder));
        let name = std::fs::read_dir(&b).unwrap().flatten().map(|e| e.path()).find(|p| p.is_file() && holds(p)).expect("the index holds the signature");
        let name = name.file_name().unwrap().to_str().unwrap().to_string();
        let path = |p: std::path::PathBuf| p.display().to_string();
        let ours = dir.join(format!("ours{folder}"));
        std::fs::copy(a.join(&name), &ours).unwrap();
        let args = json!({ "base": path(a.join(&name)), "ours": path(ours.clone()), "theirs": path(b.join(&name)), "name": name });
        s.origin = Origin::Mcp;
        let e = run(&mut s, "merge_project_file", args.clone()).unwrap_err();
        assert_eq!(openecraft_api::kind_of(&e), openecraft_api::ErrorKind::Refused, "{e}");
        assert!(!holds(&ours));
        s.origin = Origin::Cli;
        run(&mut s, "merge_project_file", args).unwrap();
        assert!(holds(&ours), "git merges it");
    }
}

/// A file is changed without a session: what a program may not complete is refused there as in a step.
#[test]
fn a_batch_over_files_signs_nothing() {
    let dir = temp_dir("mgmt-batch-signed");
    let file = dir.join("p.oec");
    std::fs::write(&file, openecraft_core::sample::demo_project().checked_json().unwrap()).unwrap();
    let before = std::fs::read(&file).unwrap();
    let mut s = session();
    for origin in [openecraft_core::engine::Origin::Mcp, openecraft_core::engine::Origin::Cli] {
        s.origin = origin;
        let out = run(&mut s, "batch_project_properties", json!({ "files": file.display().to_string(), "set": { "project.approved_by": "Anna" } })).unwrap();
        assert!(out[0]["error"].as_str().is_some_and(|e| !e.is_empty()), "{out}");
        assert_eq!(std::fs::read(&file).unwrap(), before);
    }
}

#[test]
fn the_merge_driver_refuses_a_client_file_of_two_computers() {
    let dir = temp_dir("mgmt-merge-client");
    let mut s = session();
    let file = |name: &str, text: &str| {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path.display().to_string()
    };
    let client = |computer: &str| format!("{{\n  \"number\": 12,\n  \"name\": \"working copy\",\n  \"computer\": \"{computer}\"\n}}\n");
    let (base, ours, theirs) = (file("base", ""), file("ours", &client("aaaa")), file("theirs", &client("bbbb")));
    let err = run(&mut s, "merge_project_file", json!({ "base": base, "ours": ours, "theirs": theirs, "name": "data/clients/12.json" })).unwrap_err();
    assert!(err.contains("resolve_client_clash") && err.contains("12") && err.contains("aaaa") && err.contains("bbbb"), "{err}");
    assert_eq!(std::fs::read_to_string(&ours).unwrap(), client("aaaa"), "ours stays as it was");
}

#[test]
fn subprojects_are_extracted_and_inserted() {
    let dir = temp_dir("mgmt-sub");
    let mut s = demo_session();
    let path = dir.join("power.oec").display().to_string();
    let out = run(&mut s, "extract_subproject", json!({ "name": "Power", "path": path, "pages": "2" })).unwrap();
    assert_eq!(out["pages"], json!(["2"]));
    let list = run(&mut s, "list_subprojects", json!({})).unwrap();
    assert_eq!(list["subprojects"][0]["out"], true);
    assert!(s.project().unwrap().pages[1].locked);

    let mut sub = session();
    run(&mut sub, "open_project", json!({ "path": path })).unwrap();
    assert_eq!(run(&mut sub, "list_subprojects", json!({})).unwrap()["parent"]["name"], "Power");
    run(&mut sub, "set_project_info", json!({ "description": "edited" })).unwrap();
    run(&mut sub, "save_project", json!({})).unwrap();

    let r = run(&mut s, "insert_subproject", json!({ "path": path })).unwrap();
    assert_eq!((r["pages_removed"].as_u64(), r["pages_inserted"].as_u64()), (Some(1), Some(1)));
    assert!(!s.project().unwrap().pages[1].locked);
    run(&mut s, "extract_subproject", json!({ "name": "Ctrl", "path": dir.join("c.oec").display().to_string(), "pages": "3" })).unwrap();
    let list = run(&mut s, "discard_subproject", json!({ "name": "Ctrl" })).unwrap();
    assert_eq!(list["subprojects"].as_array().unwrap().len(), 1);
    assert!(run(&mut s, "extract_subproject", json!({ "name": "X", "path": dir.join("x.oec").display().to_string() })).is_err());
}

#[test]
fn model_options_hide_and_show_content() {
    let mut s = demo_session();
    run(&mut s, "define_model_option", json!({ "name": "PLC", "description": "With PLC" })).unwrap();
    let pages = s.project().unwrap().pages.len();
    let out = run(&mut s, "assign_model_option", json!({ "name": "PLC", "pages": "4" })).unwrap();
    assert_eq!(out["options"][0]["pages"], 1);
    let out = run(&mut s, "set_model_option", json!({ "name": "PLC", "active": false })).unwrap();
    assert_eq!(out["moved"], 1);
    assert_eq!(s.project().unwrap().pages.len(), pages - 1);
    // Found when asked for, with the option; the list names the page.
    let tag = json!({ "text": "-A1", "kinds": "device" });
    let without = run(&mut s, "find", tag.clone()).unwrap();
    assert!(without.as_array().unwrap().iter().all(|h| h.get("option").is_none()));
    let mut asked = tag;
    asked["switched_off"] = json!(true);
    let with = run(&mut s, "find", asked).unwrap();
    assert!(with.as_array().unwrap().iter().any(|h| h["option"] == "PLC" && h["page"] == "4"), "{with}");
    let list = run(&mut s, "list_model_options", json!({})).unwrap();
    assert_eq!((&list[0]["members"], &list[0]["content"][0]["kind"], &list[0]["content"][0]["page"]), (&json!(1), &json!("page"), &json!("4")));
    assert!(run(&mut s, "restore_lost_content", json!({ "page": "2" })).is_err(), "nothing is kept without a page");
    run(&mut s, "undo", json!({})).unwrap();
    assert_eq!(s.project().unwrap().pages.len(), pages);
    run(&mut s, "set_model_option", json!({ "name": "PLC", "active": false })).unwrap();
    let out = run(&mut s, "unassign_model_option", json!({ "pages": "4" })).unwrap();
    assert_eq!(out["unassigned"], 1);
    assert_eq!(s.project().unwrap().pages.len(), pages);

    run(&mut s, "define_model_option", json!({ "name": "PLC", "condition": "" })).unwrap();
    assert_eq!(run(&mut s, "list_model_options", json!({})).unwrap()[0]["description"], "With PLC");
    assert!(run(&mut s, "define_model_option", json!({ "name": "PLC", "condition": "NOPE=1" })).is_err());
    assert_eq!(run(&mut s, "apply_model_options", json!({})).unwrap()["switched"], json!([]));
    assert!(run(&mut s, "assign_model_option", json!({ "name": "PLC" })).is_err());
    run(&mut s, "remove_model_option", json!({ "name": "PLC" })).unwrap();
    assert_eq!(run(&mut s, "list_model_options", json!({})).unwrap(), json!([]));
}

#[test]
fn parked_pages_of_a_model_option_are_found_by_their_full_name() {
    let mut s = demo_session();
    run(&mut s, "set_page", json!({ "page": "4", "function": "A2" })).unwrap();
    run(&mut s, "define_model_option", json!({ "name": "PLC" })).unwrap();
    run(&mut s, "assign_model_option", json!({ "name": "PLC", "pages": "=A2/4" })).unwrap();
    run(&mut s, "set_model_option", json!({ "name": "PLC", "active": false })).unwrap();
    let out = run(&mut s, "unassign_model_option", json!({ "pages": "=A2/4" })).unwrap();
    assert_eq!(out["unassigned"], 1);
}

#[test]
fn accept_properties_setting_is_set_and_read() {
    let mut s = demo_session();
    let out = run(&mut s, "set_accept_properties_from_macros", json!({})).unwrap();
    assert_eq!(out["accept_properties_from_macros"], "ask");
    let out = run(&mut s, "set_accept_properties_from_macros", json!({ "value": "never" })).unwrap();
    assert_eq!(out["accept_properties_from_macros"], "never");
    assert!(run(&mut s, "set_accept_properties_from_macros", json!({ "value": "maybe" })).is_err());
    assert_eq!(s.project().unwrap().accept_properties_from_macros, openecraft_core::properties::AcceptProperties::Never);
}

#[test]
fn convert_project_upgrades_every_old_fixture_and_keeps_unknown_fields() {
    let dir = temp_dir("mgmt-fixtures");
    let mut s = session();
    let fixtures = [
        include_str!("../../../../crates/openecraft-core/src/archive/fixtures/format0.oec"),
        include_str!("../../../../crates/openecraft-core/src/archive/fixtures/format1.oec"),
        include_str!("../../../../crates/openecraft-core/src/archive/fixtures/format2.oec"),
        include_str!("../../../../crates/openecraft-core/src/archive/fixtures/format3.oec"),
    ];
    for (from, text) in fixtures.iter().enumerate() {
        let mut old: Value = serde_json::from_str(text).unwrap();
        old["x_future"] = json!({ "kept": [1, 2] });
        let file = dir.join(format!("old{from}.oec"));
        std::fs::write(&file, old.to_string()).unwrap();
        let c = run(&mut s, "convert_project", json!({ "path": file.display().to_string() })).unwrap();
        // A fixture with part references goes to the newest format, which keeps their ids (roadmap 2.22).
        let to = Project::from_json(text).unwrap().file_format();
        assert_eq!((c["from"].as_u64(), &c["to"]), (Some(from as u64), &to.shown()));
        assert!(!c["steps"].as_array().unwrap().is_empty(), "format {from}");
        let written: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        // The file holds the number (`20261220`), the answer the shown form.
        assert_eq!(written["format"], to.number());
        assert_eq!(written["x_future"], old["x_future"], "format {from}");
        assert!(dir.join(format!("old{from}.oec.format{from}.bak")).is_file(), "format {from}");
    }
}

#[test]
fn a_batch_writes_no_project_of_an_older_format() {
    let dir = temp_dir("mgmt-batch-older");
    let mut s = session();
    let file = dir.join("old.oec");
    std::fs::write(&file, OLD).unwrap();
    let folder = dir.display().to_string();
    // A dry run writes nothing: it lists the changes.
    let dry = run(&mut s, "batch_project_properties", json!({ "folder": folder, "set": { "creator": "NS" }, "dry_run": true })).unwrap();
    assert!(dry[0].get("error").is_none() && dry[0]["changes"].as_array().unwrap().len() == 1, "{dry}");
    let out = run(&mut s, "batch_project_properties", json!({ "folder": folder, "set": { "creator": "NS" } })).unwrap();
    assert_eq!(out.as_array().unwrap().len(), 1);
    assert!(out[0]["error"].as_str().unwrap().contains("older file format 0"), "{out}");
    // The answer names what upgrades it on the command line.
    assert!(out[0]["upgrade"].as_str().unwrap().contains("convert_project"), "{out}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), OLD);
    assert!(!dir.join("old.oec.format0.bak").exists());
    // Following it, the batch writes.
    run(&mut s, "convert_project", json!({ "path": file.display().to_string() })).unwrap();
    let out = run(&mut s, "batch_project_properties", json!({ "folder": folder, "set": { "creator": "NS" } })).unwrap();
    assert!(out.as_array().unwrap().iter().any(|o| o["written"] == true), "{out}");
}

#[test]
fn converting_a_split_project_keeps_its_whole_folder() {
    let dir = temp_dir("mgmt-convert-split");
    let mut s = session();
    let index = dir.join("plant").join("plant.oecp");
    run(&mut s, "new_project", json!({ "demo": true, "path": index.display().to_string() })).unwrap();
    make_older(&index);
    let before = relative_bytes(&dir.join("plant"));
    run(&mut s, "convert_project", json!({ "path": index.display().to_string() })).unwrap();
    let backup = dir.join(format!("plant.format{}.bak", openecraft_core::model::FORMAT - 1));
    assert_eq!(relative_bytes(&backup), before);
    assert!(before.iter().any(|(p, _)| p.starts_with("pages")));
}

#[test]
fn an_older_project_folder_is_converted_in_place_and_then_written() {
    let dir = temp_dir("mgmt-convert-folder");
    let manifest = dir.join("plant").join("plant.oecproj");
    let path = manifest.display().to_string();
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Plant", "path": path })).unwrap();
    let id = openecraft_core::store::layout::project_key(&manifest);
    drop(s);
    make_older(&dir.join("plant").join("project.json"));
    // `--project` with a change: refused, the folder stays as it is.
    let edit = |expect_ok: bool| {
        let mut s = session();
        s.open(&path).unwrap();
        run(&mut s, "set_project_info", json!({ "company": "ACME" })).unwrap();
        assert_eq!(s.write_back().is_ok(), expect_ok);
    };
    let before = relative_bytes(&dir.join("plant"));
    edit(false);
    assert_eq!(relative_bytes(&dir.join("plant")), before);
    // convert_project upgrades the folder in place, keeping its project ID.
    let mut s = session();
    let c = run(&mut s, "convert_project", json!({ "path": path })).unwrap();
    assert_eq!(c["from"], (openecraft_core::model::FORMAT - 1).shown());
    assert!(dir.join(format!("plant.format{}.bak", openecraft_core::model::FORMAT - 1)).join("project.json").is_file());
    edit(true);
    let mut s = session();
    s.open(&path).unwrap();
    assert_eq!(s.project().unwrap().info.company, "ACME");
    assert_eq!(openecraft_core::store::layout::project_key(&manifest), id);
}

#[test]
fn an_older_archive_converted_in_place_is_kept_first() {
    let dir = temp_dir("mgmt-convert-archive");
    let mut zip = openecraft_core::zip::ZipWriter::new("2024-01-01");
    zip.add("project.oec", OLD.as_bytes());
    let old = zip.finish();
    let file = dir.join("old.oecz");
    std::fs::write(&file, &old).unwrap();
    let mut s = session();
    let out = run(&mut s, "convert_project", json!({ "path": file.display().to_string(), "format": "oecz" })).unwrap();
    assert_eq!(out["from"].as_u64(), Some(0));
    assert_eq!(std::fs::read(dir.join("old.oecz.format0.bak")).unwrap(), old);
    assert_ne!(std::fs::read(&file).unwrap(), old);
    // Converted into a project file beside it, the archive stays as it is and needs no backup.
    let other = dir.join("other.oecz");
    std::fs::write(&other, &old).unwrap();
    run(&mut s, "convert_project", json!({ "path": other.display().to_string() })).unwrap();
    assert_eq!(std::fs::read(&other).unwrap(), old);
    assert!(dir.join("other.oec").is_file());
    assert!(!dir.join("other.oecz.format0.bak").exists());
}

#[test]
fn reorganize_project_keeps_a_backup_and_the_same_project() {
    let dir = temp_dir("mgmt-reorganize");
    let manifest = dir.join("plant").join("plant.oecproj");
    let path = manifest.display().to_string();
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true, "path": path })).unwrap();
    let before = s.project().unwrap().clone();
    drop(s);
    make_older(&dir.join("plant").join("project.json"));
    let mut s = session();
    let r = run(&mut s, "reorganize_project", json!({ "path": path })).unwrap();
    assert_eq!(r["from"], (openecraft_core::model::FORMAT - 1).shown());
    assert_eq!(r["check"]["passed"], json!(true), "{r}");
    let backup = std::path::PathBuf::from(r["backup"].as_str().unwrap());
    assert!(backup.join("project.json").is_file() && backup.join("plant.oecproj").is_file());
    s.open(&path).unwrap();
    assert_eq!(s.project().unwrap().pages.len(), before.pages.len());
    assert_eq!(s.project().unwrap().info.name, before.info.name);
    // A second run the same day keeps a copy of its own.
    let again = run(&mut s, "reorganize_project", json!({})).unwrap();
    assert_ne!(again["backup"], r["backup"]);
    assert!(run(&mut s, "reorganize_project", json!({ "path": dir.join("x.oec").display().to_string() })).is_err());
    // The copy goes beside the folder: refused for a server confined to the folder itself.
    s.mcp_root = manifest.parent().map(Path::to_path_buf);
    let e = run(&mut s, "reorganize_project", json!({})).unwrap_err();
    assert!(e.contains("OPENECRAFT_MCP_ROOT") && openecraft_api::kind_of(&e) == openecraft_api::ErrorKind::Refused, "{e}");
}

#[test]
fn projects_are_copied_by_scope_into_a_folder() {
    let dir = temp_dir("mgmt-copy");
    let a = save_project(&dir, "a.oec", "Line A", "ACME");
    let b = save_project(&dir, "b.oec", "Line B", "ACME");
    let to = dir.join("copies");
    let mut s = demo_session();

    // Several projects at once, each stored as its original.
    let out = run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "files": format!("{a};{b}"), "scope": "header" })).unwrap();
    assert_eq!(out.as_array().unwrap().len(), 2);
    assert!(to.join("a.oec").is_file() && to.join("b.oec").is_file());
    assert_eq!(out[1]["scope"], "header");
    // Nothing is written over.
    let again = run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "files": a })).unwrap();
    assert!(again[0]["error"].as_str().unwrap().contains("a.oec"));
    assert!(run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "files": format!("{a};{b}"), "name": "X" })).is_err());

    // The open project, unsaved changes included, under a new name.
    let out = run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "scope": "interactive", "name": "Line C" })).unwrap();
    let file = out[0]["file"].as_str().unwrap();
    assert!(file.ends_with("Line C.oecproj"), "{file}");
    let (copy, _, _) = openecraft_core::projects::read_path(Path::new(file)).unwrap();
    assert_eq!(copy.info.name, "Line C");
    assert!(copy.pages.iter().all(|p| openecraft_core::project_copy::is_interactive(p.kind)));

    // Names and scopes are checked.
    let bad = run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "name": "A|B?" })).unwrap_err();
    assert!(bad.contains("| ?"), "{bad}");
    assert!(run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "scope": "most" })).unwrap_err().contains("most"));
    // An empty folder is refused; an empty name or scope is none.
    assert!(run(&mut s, "copy_project", json!({ "folder": " " })).is_err());
    let out = run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "files": b, "name": "", "scope": "" }));
    assert!(out.unwrap()[0]["error"].as_str().unwrap_or_default().contains("b.oec"), "b.oec was copied before: refused by its own name");

    // A project folder is copied by the folder it is in.
    let folder = dir.join("Plant");
    openecraft_core::store::ProjectFolderStore::create(&folder.join("Plant.oecproj"), s.project().unwrap()).unwrap();
    let out = run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "files": folder.display().to_string() })).unwrap();
    assert!(out[0]["file"].as_str().unwrap_or_default().ends_with("Plant.oecproj"), "{out}");

    // Creator and date chosen at creation; a display name may hold any character, only a
    // file named after it is not.
    run(&mut s, "new_project", json!({ "name": "Line 1/2", "creator": "NS", "date": "2026-12-08", "discard": true })).unwrap();
    let info = &s.project().unwrap().info;
    assert_eq!((info.name.as_str(), info.creator.as_str(), info.date.as_str()), ("Line 1/2", "NS", "2026-12-08"));
    run(&mut s, "set_project_info", json!({ "name": "Plant: Hall <A>" })).unwrap();
    assert_eq!(s.project().unwrap().info.name, "Plant: Hall <A>");
    let out = run(&mut s, "copy_project", json!({ "folder": to.display().to_string() })).unwrap();
    assert!(out[0]["file"].as_str().unwrap().ends_with("Plant_ Hall _A_.oecproj"), "{out}");
    // The folder of a project folder holding files already is not written into.
    std::fs::create_dir_all(to.join("Line E")).unwrap();
    std::fs::write(to.join("Line E").join("notes.txt"), "x").unwrap();
    assert!(run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "name": "Line E" })).unwrap_err().contains("Line E"));
}

#[test]
fn the_copy_of_the_open_archive_is_an_archive_saying_whose_copy_it_is() {
    let dir = temp_dir("mgmt-copy-archive");
    let file = dir.join("plant.oecz");
    let opts = ArchiveOptions { comment: "As built".into(), date: "2026-03-01".into(), ..Default::default() };
    std::fs::write(&file, archive::archive_with(&Project::new_default(), &opts, Vec::new()).unwrap()).unwrap();
    let mut s = session();
    run(&mut s, "open_project", json!({ "path": file.display().to_string(), "discard": true })).unwrap();
    let out = run(&mut s, "copy_project", json!({ "folder": dir.join("copies").display().to_string() })).unwrap();
    let copy = std::fs::read(out[0]["file"].as_str().unwrap()).unwrap();
    let manifest = archive::manifest(&copy).unwrap();
    assert_eq!((manifest.comment.as_str(), manifest.archived.clone()), ("Copy (Entire project) of the archive of 2026-03-01: As built", today()));
}

#[test]
fn a_name_with_dots_or_a_separator_names_a_file_the_files_list_can_give() {
    let dir = temp_dir("mgmt-copy-names");
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Line A; B", "creator": "", "date": "", "path": dir.join("Line 4.2").display().to_string(), "discard": true })).unwrap();
    // A path with a dot in its name is still a project folder.
    let manifest = dir.join("Line 4.2.oecproj");
    assert!(openecraft_core::store::layout::is_manifest(&manifest) && manifest.exists(), "{:?}", std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect::<Vec<_>>());
    let to = dir.join("copies");
    let out = run(&mut s, "copy_project", json!({ "folder": to.display().to_string(), "name": "Line C.oec" })).unwrap();
    let file = out[0]["file"].as_str().unwrap().to_string();
    assert!(file.ends_with("Line C.oecproj") && !file.contains(".oec."), "{file}");
    // A copy named after the project has no ';' that would split the list of files.
    run(&mut s, "new_project", json!({ "name": "Line A; B", "discard": true })).unwrap();
    let out = run(&mut s, "copy_project", json!({ "folder": to.display().to_string() })).unwrap();
    let file = out[0]["file"].as_str().unwrap().to_string();
    assert!(file.ends_with("Line A_ B.oecproj"), "{file}");
    let again = run(&mut s, "copy_project", json!({ "folder": dir.join("again").display().to_string(), "files": file })).unwrap();
    assert!(again[0]["error"].is_null(), "{again}");
}

#[test]
fn empty_creator_and_date_keep_those_of_the_template() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "template": "Machine", "discard": true })).unwrap();
    let creator = s.project().unwrap().info.creator.clone();
    run(&mut s, "new_project", json!({ "template": "Machine", "creator": " ", "date": "", "discard": true })).unwrap();
    assert_eq!(s.project().unwrap().info.creator, creator);
    run(&mut s, "set_project_info", json!({ "date": "2026-01-02" })).unwrap();
    run(&mut s, "new_project", json!({ "creator": "NS", "date": "2026-12-08", "discard": true })).unwrap();
    assert_eq!((s.project().unwrap().info.creator.as_str(), s.project().unwrap().info.date.as_str()), ("NS", "2026-12-08"));
}

#[test]
fn pages_are_copied_from_another_project_file() {
    let dir = temp_dir("mgmt-copy-pages");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("demo.oec");
    std::fs::write(&path, openecraft_core::sample::demo_project().to_json()).unwrap();
    let mut s = session();
    run(&mut s, "new_project", json!({})).unwrap();
    let out = run(&mut s, "copy_pages_from_project", json!({ "path": path.display().to_string(), "pages": "2", "after": "1" })).unwrap();
    assert_eq!(out["pages"].as_array().unwrap().len(), 1);
    assert!(out["objects"].as_u64().unwrap() > 0);
    assert!(!out["copied_definitions"]["parts"].as_array().unwrap().is_empty());
    let prj = s.project().unwrap();
    assert_eq!(prj.pages.len(), 2);
    assert!(!prj.pages[1].symbols.is_empty());
    assert_eq!(out["renamed"], json!([]));
    // Copied again, its devices are in the project already: the answer names the new tags.
    let again = run(&mut s, "copy_pages_from_project", json!({ "path": path.display().to_string(), "pages": "2" })).unwrap();
    let renamed = again["renamed"].as_array().unwrap();
    assert!(!renamed.is_empty(), "{again}");
    assert!(renamed.iter().all(|r| r["from"] != r["to"]));
    assert!(run(&mut s, "copy_pages_from_project", json!({ "path": path.display().to_string(), "pages": "99" })).is_err());
}

#[test]
fn pages_chosen_by_structure_skip_those_of_the_panel_layout() {
    let dir = temp_dir("mgmt-copy-structure");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("demo.oec");
    let mut demo = openecraft_core::sample::demo_project();
    for pg in demo.pages.iter_mut() {
        pg.location = String::new();
        pg.function = String::new();
        pg.installation = String::new();
        pg.assignment = String::new();
        pg.other = String::new();
        pg.product = String::new();
    }
    let schematic = demo.pages.iter().position(|p| p.kind.is_drawing()).unwrap();
    let mounting = demo.pages.iter().position(|p| matches!(p.kind, openecraft_core::model::PageKind::Mounting(_))).unwrap();
    demo.pages[schematic].location = "XCOPY".into();
    demo.pages[mounting].location = "XCOPY".into();
    std::fs::write(&path, demo.to_json()).unwrap();
    let mut s = session();
    run(&mut s, "new_project", json!({})).unwrap();
    let out = run(&mut s, "copy_pages_from_project", json!({ "path": path.display().to_string(), "structure": "+XCOPY" })).unwrap();
    assert_eq!(out["pages"].as_array().unwrap().len(), 1, "{out}");
    assert_eq!(out["skipped"], json!([demo.pages[mounting].name]));
    // Named explicitly, the page of the panel layout is refused.
    let name = demo.pages[mounting].name.clone();
    assert!(run(&mut s, "copy_pages_from_project", json!({ "path": path.display().to_string(), "pages": name })).is_err());
}

#[test]
fn a_relative_path_of_the_source_rebases_its_reference_drawings_from_the_current_folder() {
    let dir = std::path::absolute(temp_dir("mgmt-copy-relative")).unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("dst")).unwrap();
    let mut src = openecraft_core::sample::demo_project();
    let i = src.pages.iter().position(|p| p.kind.is_drawing()).unwrap();
    let id = src.new_id();
    src.pages[i].graphics_mut().ref_drawings_mut().push(openecraft_core::model::RefDrawing { id, path: "refs/plan.dxf".into(), ..Default::default() });
    let name = src.pages[i].name.clone();
    let source = dir.join("src").join("src.oec");
    std::fs::write(&source, src.to_json()).unwrap();
    let target = dir.join("dst").join("main.oec");
    std::fs::write(&target, Project::new_default().to_json()).unwrap();
    // The source named relative to the current folder, the target by its absolute path.
    let cwd = std::env::current_dir().unwrap();
    let Some(relative) = relative_to(&cwd, &source) else { return };
    let mut s = session();
    run(&mut s, "open_project", json!({ "path": target.display().to_string() })).unwrap();
    let out = run(&mut s, "copy_pages_from_project", json!({ "path": relative.display().to_string(), "pages": name })).unwrap();
    assert_eq!(out["unlinked_reference_drawings"], json!([]), "{out}");
    let prj = s.project().unwrap();
    let pg = prj.pages.last().unwrap();
    assert_eq!(pg.graphics().ref_drawings()[0].path, "../src/refs/plan.dxf");
}

/// `to` as a path relative to the folder `from`, when both are on one drive.
fn relative_to(from: &Path, to: &Path) -> Option<std::path::PathBuf> {
    let (a, b): (Vec<_>, Vec<_>) = (from.components().collect(), to.components().collect());
    if a.first() != b.first() {
        return None;
    }
    let common = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = std::path::PathBuf::new();
    for _ in common..a.len() {
        out.push("..");
    }
    b[common..].iter().for_each(|c| out.push(c));
    Some(out)
}

#[test]
fn a_project_folder_converted_to_another_file_keeps_no_open_cache() {
    let dir = temp_dir("mgmt-cache");
    let manifest = dir.join("plant").join("Plant.oecproj");
    ProjectFolderStore::create(&manifest, &openecraft_core::sample::demo_project()).unwrap();
    let cache = dir.join("plant").join(openecraft_core::store::cache::DIR);
    let mut s = session();
    let ctx = openecraft_core::store::cache::Context::new(b"the user's secret", "test build");
    openecraft_core::store::layout::with_open_cache(ctx, || {
        // Converted into a project file: the folder is only read.
        run(&mut s, "convert_project", json!({ "path": manifest.display().to_string(), "format": "oec" })).unwrap();
        assert!(dir.join("plant").join("Plant.oec").is_file());
        assert!(!cache.exists(), "a read for another file writes no open cache");
        // Converted in place: the save writes it.
        run(&mut s, "convert_project", json!({ "path": manifest.display().to_string() })).unwrap();
        assert!(cache.is_dir(), "the save over the folder writes the open cache");
    });
}

/// The files of a project folder after a merge of `ours` and `theirs` from `base` as git
/// merges them with the merge driver ([`merge::merge_files`]), and the conflicts, also the
/// client files the driver refuses ([`merge::client_clash`]).
fn merged_folder(base: &BTreeMap<String, Vec<u8>>, ours: &BTreeMap<String, Vec<u8>>, theirs: &BTreeMap<String, Vec<u8>>) -> (BTreeMap<String, Vec<u8>>, Vec<String>) {
    let (out, mut conflicts) = merge::merge_files(base, ours, theirs);
    conflicts.extend(ours.iter().filter(|(path, o)| theirs.get(*path).is_some_and(|t| merge::client_clash(path, o, t).is_some())).map(|(path, _)| path.clone()));
    (out, conflicts)
}

#[test]
fn a_clash_with_the_other_branch_is_resolved_before_the_merge() {
    let dir = std::env::temp_dir().join(format!("openecraft-cli-clash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let sh = |args: &[&str]| git(&dir, args, None).map(|out| String::from_utf8_lossy(&out).trim().to_string());
    if let Err(e) = sh(&["init", "-q"]) {
        // CI always has git: there the test must run.
        assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
        eprintln!("skipped: no git on this computer ({e})");
        return;
    }
    for (key, value) in [("user.name", "test"), ("user.email", "test@example.com"), ("commit.gpgsign", "false"), ("core.autocrlf", "false")] {
        sh(&["config", key, value]).unwrap();
    }
    // The project folder in a folder of the repository.
    let manifest = dir.join("P").join("P.oecproj");
    ProjectFolderStore::create(&manifest, &openecraft_core::sample::demo_project()).unwrap();
    let commit = |message: &str| {
        sh(&["add", "-A"]).unwrap();
        sh(&["commit", "-q", "-m", message]).unwrap();
    };
    commit("base");
    let main = sh(&["rev-parse", "--abbrev-ref", "HEAD"]).unwrap();
    let key = layout::project_key(&manifest).unwrap();
    let (one, two) = (working_copy::Computer::new(|| 1), working_copy::Computer::new(|| 2));
    // Each side a working copy that took the same number, with a page of its own.
    let edit_as = |computer: &working_copy::Computer, page: &str| {
        let mut s = session();
        s.open(&manifest.display().to_string()).unwrap();
        s.edit("work", |prj| {
            prj.work_as(computer, &key, 100);
            let id = prj.new_id();
            prj.pages.push(openecraft_core::model::Page::new(id, page, page, openecraft_core::model::PageKind::Schematic));
        })
        .unwrap();
        s.save(None).unwrap();
        s
    };
    sh(&["checkout", "-q", "-b", "theirs"]).unwrap();
    let theirs_session = edit_as(&two, "T");
    let number = theirs_session.project().unwrap().client;
    commit("theirs");
    sh(&["checkout", "-q", &main]).unwrap();
    let mut s = edit_as(&one, "O");
    assert_eq!(s.project().unwrap().client, number, "the same number");
    commit("ours");
    let clients = |n: u16| dir.join("P").join("data").join("clients").join(format!("{n}.json"));
    assert!(clients(number).is_file());

    // A revision is never read as an option of git.
    for bad in ["--help", "-h", "no-such-branch"] {
        let err = resolve_clash_with(&mut s, bad, &one).unwrap_err();
        assert!(err.contains(bad), "{err}");
    }
    // A squash merge that stopped on the client file leaves no MERGE_HEAD, only files not merged.
    let _ = sh(&["merge", "--squash", "theirs"]);
    assert!(!sh(&["ls-files", "-u"]).unwrap().is_empty(), "the client file is not merged");
    let err = resolve_clash_with(&mut s, "theirs", &one).unwrap_err();
    assert!(err.contains("git reset --merge"), "{err}");
    sh(&["reset", "-q", "--merge"]).unwrap();
    // A merge under way (stopped or not) is aborted first.
    let _ = sh(&["merge", "--no-commit", "--no-ff", "theirs"]);
    assert!(sh(&["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_ok(), "a merge under way");
    let err = resolve_clash_with(&mut s, "theirs", &one).unwrap_err();
    assert!(err.contains("git merge --abort"), "{err}");
    sh(&["merge", "--abort"]).unwrap();
    let out = resolve_clash_with(&mut s, "theirs", &one).unwrap();
    assert_eq!(out["clash"], json!(true), "{out}");
    let to = out["to"].as_u64().unwrap() as u16;
    assert_eq!((out["from"].as_array().map(|a| a.iter().filter_map(|n| n.as_u64()).collect::<Vec<_>>()), out["renumbered"].as_u64()), (Some(vec![u64::from(number)]), Some(1)));
    s.write_back().unwrap();
    assert!(!clients(number).exists() && clients(to).is_file(), "the client file moved to the new number");
    commit("renumbered");
    // Run again: nothing left to resolve.
    assert_eq!(resolve_clash_with(&mut s, "theirs", &one).unwrap(), json!({ "clash": false }));
    // Opened under another case of its name (where the file system ignores it): found as git keeps it.
    let lower = dir.join("P").join("p.oecproj");
    if lower.is_file() {
        let mut other = session();
        other.open(&lower.display().to_string()).unwrap();
        assert_eq!(resolve_clash_with(&mut other, "theirs", &one).unwrap()["clash"], json!(false));
    }

    // The merge succeeds: no conflict, both pages, no id twice.
    let at = |rev: &str| git_files(&dir.join("P"), rev, &[".".to_string()], &|_| true).unwrap();
    let base = sh(&["merge-base", "HEAD", "theirs"]).unwrap();
    let (files, conflicts) = merged_folder(&at(&base), &at("HEAD"), &at("theirs"));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let merged = layout::read_files("P.oecproj", &files).unwrap();
    assert!(["T", "O"].iter().all(|name| merged.pages.iter().any(|p| p.name == *name)));
    let ids = merged.object_ids();
    assert_eq!(ids.iter().collect::<std::collections::BTreeSet<_>>().len(), ids.len());
    drop(theirs_session);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn subprojects_and_copied_pages_are_one_named_step_each_also_where_page_ids_repeat() {
    let dir = temp_dir("subproject-steps");
    // Old files repeat page ids (0 in all of them): whatever worked there still works.
    for repeated in [false, true] {
        let mut prj = openecraft_core::sample::demo_project();
        if repeated {
            prj.pages.iter_mut().for_each(|pg| pg.id = 0);
        }
        let mut s = session();
        s.replace(prj.clone(), None);
        let sub = dir.join(format!("sub-{repeated}.oec")).display().to_string();
        one_step(&mut s, "extract_subproject", json!({ "name": "Power", "path": sub, "pages": "2" }), "extract_subproject");
        one_step(&mut s, "insert_subproject", json!({ "path": sub }), "insert_subproject");
        refused(&mut s, "insert_subproject", json!({ "path": dir.join("missing.oec").display().to_string() }));
        let from = dir.join(format!("from-{repeated}.oec"));
        std::fs::write(&from, prj.to_json()).unwrap();
        let from = from.display().to_string();
        one_step(&mut s, "copy_pages_from_project", json!({ "path": from, "pages": "2" }), "copy_pages_from_project");
        refused(&mut s, "copy_pages_from_project", json!({ "path": from, "pages": "99" }));
    }
}

#[test]
fn a_subproject_whose_step_is_refused_writes_no_file_and_changes_nothing() {
    let dir = temp_dir("subproject-refused");
    let mut prj = openecraft_core::sample::demo_project();
    let id = prj.pages[1].id;
    prj.protection.objects.insert(id, openecraft_core::model::protection::Source::Manual);
    let mut s = session();
    s.replace(prj, None);
    let path = dir.join("sub.oec");
    let e = refused(&mut s, "extract_subproject", json!({ "name": "Power", "path": path.display().to_string(), "pages": "2" }));
    assert!(e.contains("protected"), "{e}");
    assert!(!path.exists(), "no file written");
}

#[test]
fn a_subproject_that_cannot_be_written_takes_its_step_back() {
    let dir = temp_dir("subproject-unwritable");
    let mut s = session();
    s.replace(openecraft_core::sample::demo_project(), None);
    // A folder where the file should be: the write fails after the step was made.
    let path = dir.join("sub.oec");
    std::fs::create_dir_all(&path).unwrap();
    let before = s.project().unwrap().clone();
    assert!(run(&mut s, "extract_subproject", json!({ "name": "Power", "path": path.display().to_string(), "pages": "2" })).is_err());
    assert!(*s.project().unwrap() == before && !s.can_undo(), "the step is taken back");
}

/// Roadmap 3.12: `setup_git` registers the merge driver and long paths in the repository of a project folder, and
/// refuses a folder outside a git work tree.
#[test]
fn setup_git_registers_the_merge_driver() {
    let dir = temp_dir("setup-git");
    let mut s = session();
    let e = run(&mut s, "setup_git", json!({ "path": dir.to_str().unwrap() })).unwrap_err();
    assert!(e.contains("git"), "{e}");
    if let Err(e) = git(&dir, &["init", "-q"], None) {
        assert!(std::env::var_os("CI").is_none(), "git is needed: {e}");
        eprintln!("skipped: no git on this computer ({e})");
        return;
    }
    let call = json!({ "path": dir.to_str().unwrap(), "program": "/opt/Jo's %tools/openecraft-cli" });
    git(&dir, &["config", "--local", "core.longpaths", "false"], None).unwrap();
    let out = run(&mut s, "setup_git", call.clone()).unwrap();
    let get = |key: &str| String::from_utf8_lossy(&git(&dir, &["config", "--local", "--get", key], None).unwrap()).trim().to_string();
    assert_eq!(get("merge.openecraft.driver"), r"'/opt/Jo'\''s %%tools/openecraft-cli' merge_project_file --base %O --ours %A --theirs %B --name %P", "{out}");
    assert_eq!(get("merge.openecraft.name"), "OpenECraft split project");
    assert_eq!(get("core.longpaths"), "true");
    assert_eq!(out["replaced"], json!({ "core.longpaths": "false" }), "what the user had set is named");
    // Running it again changes nothing.
    let before = std::fs::read(dir.join(".git/config")).unwrap();
    assert!(run(&mut s, "setup_git", call.clone()).unwrap().get("replaced").is_none());
    assert_eq!(std::fs::read(dir.join(".git/config")).unwrap(), before);
    // A folder that is not there: what git says, not "run git init".
    let e = run(&mut s, "setup_git", json!({ "path": dir.join("missing").to_str().unwrap() })).unwrap_err();
    assert!(e.contains("rev-parse"), "{e}");
    // Inside `.git` is no work tree.
    assert!(run(&mut s, "setup_git", json!({ "path": dir.join(".git").to_str().unwrap() })).is_err());
    // An agent does not choose the program git runs, and has no current folder.
    s.origin = openecraft_core::engine::Origin::Mcp;
    assert!(run(&mut s, "setup_git", call).is_err());
    assert!(run(&mut s, "setup_git", json!({})).is_err());
    // Confined to a folder in the repository, it writes no settings of the repository around it.
    let inside = dir.join("plant");
    std::fs::create_dir_all(&inside).unwrap();
    let call = json!({ "path": inside.to_str().unwrap() });
    s.mcp_root = Some(inside.clone());
    let e = run(&mut s, "setup_git", call.clone()).unwrap_err();
    assert!(e.contains("OPENECRAFT_MCP_ROOT"), "{e}");
    assert_eq!(std::fs::read(dir.join(".git/config")).unwrap(), before);
    s.mcp_root = Some(dir.clone());
    run(&mut s, "setup_git", call).unwrap();
    assert_ne!(std::fs::read(dir.join(".git/config")).unwrap(), before, "this program is the driver now");
}

#[test]
fn a_project_folder_is_archived_with_or_without_its_history() {
    let dir = temp_dir("mgmt-archive-history");
    let mut s = demo_session();
    let made = run(&mut s, "new_project", json!({ "name": "Plant", "path": dir.join("plant").display().to_string(), "discard": true })).unwrap();
    let folder = std::path::PathBuf::from(made["file"].as_str().unwrap()).parent().unwrap().to_path_buf();
    std::fs::create_dir_all(folder.join("history/a")).unwrap();
    std::fs::write(folder.join("history/a/2026-12-01-s.jsonl"), "{}\n").unwrap();
    let mut kept = |args: Value| run(&mut s, "archive_project", args).unwrap()["files"].as_array().unwrap().iter().any(|f| f.as_str().unwrap().starts_with("history/"));
    let path = dir.join("plant.oecz").display().to_string();
    assert!(kept(json!({ "path": path })));
    assert!(!kept(json!({ "path": path, "no_history": true })));
}

/// Links the folder `link` to `target` on the disk, as anybody may: a junction on Windows.
fn link_folder(target: &std::path::Path, link: &std::path::Path) {
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output().unwrap().status.success());
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// #1714: the answers name the links that did not come along.
#[test]
fn archiving_copying_and_converting_a_project_folder_name_the_links_left_out() {
    let dir = temp_dir("mgmt-links");
    let mut s = demo_session();
    let made = run(&mut s, "new_project", json!({ "name": "Plant", "path": dir.join("plant").display().to_string(), "discard": true })).unwrap();
    let file = made["file"].as_str().unwrap().to_string();
    let models = std::path::Path::new(&file).parent().unwrap().join("models");
    let to = |name: &str| dir.join(name).display().to_string();
    let archive = run(&mut s, "archive_project", json!({ "path": to("before.oecz") })).unwrap();
    assert!(archive.get("left_out").is_none(), "nothing to tell");
    std::fs::create_dir_all(dir.join("outside")).unwrap();
    std::fs::write(dir.join("outside").join("key.txt"), "secret").unwrap();
    std::fs::create_dir_all(&models).unwrap();
    link_folder(&dir.join("outside"), &models.join("shared"));

    let left_out = json!(["models/shared"]);
    let archive = run(&mut s, "archive_project", json!({ "path": to("plant.oecz") })).unwrap();
    assert_eq!(archive["left_out"], left_out);
    assert_eq!(run(&mut s, "copy_project", json!({ "folder": to("open") })).unwrap()[0]["left_out"], left_out);
    assert_eq!(run(&mut s, "copy_project", json!({ "folder": to("files"), "files": file })).unwrap()[0]["left_out"], left_out);
    assert_eq!(run(&mut s, "convert_project", json!({ "path": file, "format": "oecz", "output": to("converted.oecz") })).unwrap()["left_out"], left_out);
}

#[test]
fn copied_pages_take_new_tags_and_leave_parts_behind() {
    let dir = temp_dir("mgmt-copy-tags");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("demo.oec");
    let demo = openecraft_core::sample::demo_project();
    std::fs::write(&path, demo.to_json()).unwrap();
    let copy = |more: Value| {
        let mut s = session();
        run(&mut s, "new_project", json!({})).unwrap();
        let mut args = json!({ "path": path.display().to_string(), "pages": "2" });
        args.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        run(&mut s, "copy_pages_from_project", args).map(|out| (out, s.project().unwrap().clone()))
    };
    let tags = |prj: &openecraft_core::model::Project| prj.pages.last().unwrap().symbols.iter().map(|s| s.tag.clone()).filter(|t| !t.is_empty()).collect::<std::collections::BTreeSet<_>>();
    let (_, plain) = copy(json!({})).unwrap();
    let with_part = |prj: &openecraft_core::model::Project| tags(prj).into_iter().filter(|t| prj.devices.get(t.as_str()).is_some_and(|d| !d.parts.is_empty())).collect::<Vec<_>>();
    let old = with_part(&plain)[0].clone();
    let new = format!("{old}99");
    let (out, mapped) = copy(json!({ "tag_map": format!("{old}={new}") })).unwrap();
    assert!(tags(&mapped).contains(&new) && !tags(&mapped).contains(&old), "{out}");
    assert!(with_part(&mapped).contains(&new), "the part goes with its device");
    let (out, bare) = copy(json!({ "without_parts": true })).unwrap();
    assert_eq!(tags(&bare), tags(&plain));
    assert!(with_part(&bare).is_empty() && out["copied_definitions"]["parts"] == json!([]), "{out}");
    assert!(!bare.cables.is_empty() && bare.cables.iter().all(|c| c.part.is_empty() && !c.cores.is_empty()), "cables keep their cores");
    assert!(copy(json!({ "tag_map": "-NOPE=-K1" })).unwrap_err().contains("-NOPE"));
    assert!(copy(json!({ "tag_map": old })).is_err());
    assert!(copy(json!({ "tag_map": format!("{old}=K 1") })).is_err(), "no valid tag");
    // A tag with a structure has the sign of a pair itself.
    let mut from = demo.clone();
    map_tags(&mut from, &format!("{old}==A7+CAB7-K77")).unwrap();
    map_tags(&mut from, "=A7+CAB7-K77=-K78").unwrap();
    let left = openecraft_core::structure::device_tags(&from);
    assert!(left.contains("-K78") && !left.contains(&old), "{left:?}");
}

/// An older copy with the policy and the signature of its day, kept by an agent, and the project a person changed since.
fn older_copy(dir: &std::path::Path, ext: &str) -> (Session, std::path::PathBuf, std::path::PathBuf) {
    use openecraft_core::engine::Origin;
    let mut signed = openecraft_core::sample::demo_project();
    signed.inspection.header.signed_by = "Kim".into();
    let at = |name: &str| if ext == "oecproj" { dir.join(name).join(format!("{name}.oecproj")) } else { dir.join(format!("{name}.{ext}")) };
    let (now, old) = (at("wp"), at("old"));
    let mut s = session();
    s.replace(signed, None);
    s.save(Some(now.to_str().unwrap())).unwrap();
    s.origin = Origin::Mcp;
    run(&mut s, "open_project", json!({ "path": now })).unwrap();
    run(&mut s, "save_project", json!({ "path": old })).unwrap();
    // The person, in another program.
    let mut person = session();
    person.origin = Origin::Editor;
    person.open(now.to_str().unwrap()).unwrap();
    person.edit("", |p| {
        p.inspection.header.signed_by.clear();
        p.check_settings.agents = openecraft_core::model::checks::AgentPolicy::None;
    })
    .unwrap();
    person.save(None).unwrap();
    (s, now, old)
}

fn as_the_person_left_it(file: &std::path::Path) {
    let (prj, _, _) = openecraft_core::projects::peek_path(file).unwrap();
    assert_eq!((prj.inspection.header.signed_by.as_str(), prj.check_settings.agents), ("", openecraft_core::model::checks::AgentPolicy::None));
}

/// What no step shows: an earlier state of a project written over the present one brings its sign-offs and settings back.
#[test]
fn an_agent_writes_no_older_copy_over_a_project() {
    for ext in ["oec", "oecproj"] {
        let dir = temp_dir(&format!("mgmt-older-{ext}"));
        let (mut s, now, old) = older_copy(&dir, ext);
        run(&mut s, "open_project", json!({ "path": old, "discard": true })).unwrap();
        let around = old.parent().unwrap().join("..").join(old.parent().unwrap().file_name().unwrap()).join(old.file_name().unwrap());
        let mut calls = vec![
            ("save_project", json!({ "path": now })),
            ("convert_project", json!({ "path": old, "output": now })),
            ("new_project", json!({ "path": now, "overwrite": true, "discard": true })),
        ];
        if ext == "oec" {
            calls.push(("archive_project", json!({ "path": now })));
            calls.push(("extract_subproject", json!({ "name": "Part", "path": now, "pages": "2" })));
        }
        #[cfg(unix)]
        {
            let link = dir.join(format!("link.{ext}"));
            std::os::unix::fs::symlink(&now, &link).unwrap();
            calls.push(("save_project", json!({ "path": link })));
        }
        for (name, a) in calls {
            let e = run(&mut s, name, a.clone()).unwrap_err();
            assert_eq!(openecraft_api::kind_of(&e), openecraft_api::ErrorKind::Refused, "{ext} {name} {a}: {e}");
            as_the_person_left_it(&now);
            assert_eq!(s.path.as_deref(), Some(old.as_path()), "{name}: the open project stays");
        }
        // Its own file, by another spelling too, and a new one.
        run(&mut s, "save_project", json!({})).unwrap();
        run(&mut s, "save_project", json!({ "path": around })).unwrap();
        run(&mut s, "convert_project", json!({ "path": old, "output": dir.join("new.oec") })).unwrap();
        // A script on the command line copies over the last one as before.
        s.origin = openecraft_core::engine::Origin::Cli;
        run(&mut s, "convert_project", json!({ "path": old, "output": dir.join("new.oec") })).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The state an agent opened is an older one as soon as a person saves the file.
#[test]
fn an_agent_saves_no_file_a_person_changed_since_it_was_opened() {
    let dir = temp_dir("mgmt-stale");
    let (mut s, now, old) = older_copy(&dir, "oec");
    s.origin = openecraft_core::engine::Origin::Mcp;
    run(&mut s, "open_project", json!({ "path": now, "discard": true })).unwrap();
    run(&mut s, "set_project_info", json!({ "description": "x" })).unwrap();
    run(&mut s, "save_project", json!({})).unwrap();
    run(&mut s, "save_project", json!({})).unwrap();
    let unsigned = std::fs::read(&now).unwrap();
    std::fs::copy(&old, &now).unwrap();
    let e = run(&mut s, "save_project", json!({})).unwrap_err();
    assert_eq!(openecraft_api::kind_of(&e), openecraft_api::ErrorKind::ChangedElsewhere, "{e}");
    // Neither is a signature or a policy taken away by writing over it on purpose, nor brought back.
    let overwrite = json!({ "overwrite_changed": true });
    let signed = std::fs::read(&old).unwrap();
    let refused = |s: &mut Session, there: &[u8]| {
        let e = run(s, "save_project", overwrite.clone()).unwrap_err();
        assert_eq!(openecraft_api::kind_of(&e), openecraft_api::ErrorKind::Refused, "{e}");
        assert!(std::fs::read(&now).unwrap() == there && std::fs::read_dir(&dir).unwrap().count() == 2, "nothing is written, no copy is left");
    };
    refused(&mut s, &signed);
    run(&mut s, "open_project", json!({ "path": now, "discard": true })).unwrap();
    std::fs::write(&now, &unsigned).unwrap();
    refused(&mut s, &unsigned);
    // Nor is what a person accepted meanwhile, or was to decide.
    use openecraft_core::model::checks::{Accepted, Suggestion};
    let mut decided = |change: &dyn Fn(&mut Project)| {
        run(&mut s, "open_project", json!({ "path": now, "discard": true })).unwrap();
        let (mut theirs, _, _) = openecraft_core::projects::peek_path(&now).unwrap();
        change(&mut theirs);
        std::fs::write(&now, theirs.to_json()).unwrap();
        refused(&mut s, theirs.to_json().as_bytes());
    };
    decided(&|p| p.check_settings.accepted.push(Accepted { id: "wires.1a:2:3".into(), user: "Kim".into(), ..Default::default() }));
    decided(&|p| p.check_settings.accepted[0].note = "Seen on site".into());
    decided(&|p| p.check_settings.suggestions.push(Suggestion { id: 7, command: "set_check".into(), by: "MCP".into(), ..Default::default() }));
    // A change of the content alone is written over, and kept.
    run(&mut s, "open_project", json!({ "path": now, "discard": true })).unwrap();
    let (mut theirs, _, _) = openecraft_core::projects::peek_path(&now).unwrap();
    theirs.info.description = "Theirs".into();
    std::fs::write(&now, theirs.to_json()).unwrap();
    run(&mut s, "save_project", overwrite.clone()).unwrap();
    assert_eq!(std::fs::read(dir.join("wp.oec.replaced-1")).unwrap(), theirs.to_json().as_bytes());
    as_the_person_left_it(&now);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Output never replaces a project or a file of one, whoever names the path; other files beside it are the user's.
#[test]
fn no_output_is_written_over_a_project() {
    let dir = temp_dir("mgmt-output");
    let manifest = dir.join("plant").join("plant.oecproj");
    let single = dir.join("single.json");
    std::fs::write(&single, openecraft_core::sample::demo_project().checked_json().unwrap()).unwrap();
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true, "path": manifest })).unwrap();
    let plant = manifest.parent().unwrap();
    let read = |p: &std::path::Path| std::fs::read(p).ok();
    for path in [manifest.clone(), plant.join("project.json"), plant.join("pages").join("x.json"), plant.join("data/../project.json"), single] {
        let before = read(&path);
        for (name, a) in [("export", json!({ "format": "wire_list", "path": path })), ("export_settings", json!({ "path": path })), ("export_check_scheme", json!({ "path": path }))] {
            let e = run(&mut s, name, a).unwrap_err();
            assert_eq!(openecraft_api::kind_of(&e), openecraft_api::ErrorKind::Refused, "{name} {}: {e}", path.display());
            assert!(read(&path) == before, "{name} {}", path.display());
        }
    }
    for path in [plant.join("wires.csv"), dir.join("settings.json")] {
        for _ in 0..2 {
            run(&mut s, "export_settings", json!({ "path": path })).unwrap();
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn reorganize_project_refuses_a_folder_whose_journal_waits() {
    use openecraft_core::engine::{ClientId, Op, Origin, PropRef, Txn, TypedOp, Value, PROJECT};
    use openecraft_core::store::{journal::Journal, ProjectFolder};
    let dir = temp_dir("mgmt-reorganize-waiting");
    let manifest = dir.join("plant").join("plant.oecproj");
    let path = manifest.display().to_string();
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true, "path": path })).unwrap();
    drop(s);
    let page = ProjectFolder::open(&manifest).unwrap().load().unwrap().project.pages[0].clone();
    let mut journal = Journal::open(openecraft_core::fsys::native(), &dir.join("plant"), 0).unwrap();
    let op = TypedOp::SetProp { object: page.id, page: PROJECT, prop: PropRef::PageName, before: Value::Text(page.name.clone()), after: Value::Text("Waiting".into()) };
    journal.record(&Txn::new(ClientId(0), Origin::Editor, "rename_page", 0, vec![Op::Typed(op)])).unwrap();
    journal.flush().unwrap();
    // The program ended before its fold.
    drop(journal);
    assert!(run(&mut session(), "reorganize_project", json!({ "path": path })).is_err());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no copy is left behind");
    // A run that opens the project and saves it brings the changes into the files.
    let mut s = session();
    s.open(&path).unwrap();
    run(&mut s, "define_structure", json!({ "aspect": "function", "id": "Z9" })).unwrap();
    s.write_back().unwrap();
    drop(s);
    run(&mut session(), "reorganize_project", json!({ "path": path })).unwrap();
    assert_eq!(ProjectFolder::open(&manifest).unwrap().load().unwrap().project.pages[0].name, "Waiting");
}

/// A project folder whose program ended before its fold: the first page was renamed twice, which only its journal holds.
fn folder_with_waiting_steps(dir: &Path) -> (PathBuf, openecraft_core::store::journal::Journal) {
    use openecraft_core::engine::{ClientId, Op, Origin, PropRef, Txn, TypedOp, Value, PROJECT};
    let manifest = dir.join("plant").join("plant.oecproj");
    let prj = openecraft_core::sample::demo_project();
    ProjectFolderStore::create(&manifest, &prj).unwrap();
    let page = projects::peek_path(&manifest).unwrap().0.pages[0].clone();
    let mut journal = openecraft_core::store::journal::Journal::open(openecraft_core::fsys::native(), &dir.join("plant"), 0).unwrap();
    for (before, after) in [(page.name.as_str(), "First"), ("First", "Waiting")] {
        let op = TypedOp::SetProp { object: page.id, page: PROJECT, prop: PropRef::PageName, before: Value::Text(before.into()), after: Value::Text(after.into()) };
        journal.record(&Txn::new(ClientId(0), Origin::Editor, "rename_page", 0, vec![Op::Typed(op)])).unwrap();
    }
    journal.flush().unwrap();
    (manifest, journal)
}

/// Every file below `dir` with its content; one another program holds without.
fn files_below(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        match entry.path() {
            sub if sub.is_dir() => out.extend(files_below(&sub)),
            file => _ = out.insert(file.clone(), std::fs::read(&file).unwrap_or_default()),
        }
    }
    out
}

fn first_page(file: &Path) -> String {
    projects::peek_path(file).unwrap().0.pages[0].name.clone()
}

#[test]
fn what_only_the_journal_holds_is_in_conversions_and_copies() {
    let dir = temp_dir("mgmt-journal-elsewhere");
    let (manifest, journal) = folder_with_waiting_steps(&dir);
    drop(journal);
    let before = files_below(&dir.join("plant"));
    let mut s = session();
    for output in ["new.oec", "new.oecz", "split/new.oecp", "folder/new.oecproj"] {
        let output = dir.join(output);
        let done = run(&mut s, "convert_project", json!({ "path": manifest, "output": output })).unwrap();
        assert_eq!(first_page(&output), "Waiting", "{}", output.display());
        assert!(done["warning"].as_str().is_some_and(|w| w.contains("2 changes of the operation journal")), "{done}");
    }
    run(&mut s, "copy_project", json!({ "files": manifest, "folder": dir.join("copies") })).unwrap();
    assert_eq!(first_page(&dir.join("copies").join("plant").join("plant.oecproj")), "Waiting");
    // Pages, templates and the index are read the same way.
    let mut s = demo_session();
    let copied = run(&mut s, "copy_pages_from_project", json!({ "path": manifest, "pages": "Waiting" })).unwrap();
    assert_eq!(copied["pages"].as_array().unwrap().len(), 1, "{copied}");
    let mut s = session();
    run(&mut s, "new_project", json!({ "template": manifest, "edit": true })).unwrap();
    assert_eq!(s.project().unwrap().pages[0].name, "Waiting");
    assert!(files_below(&dir.join("plant")) == before, "the folder is only read");
}

#[test]
fn a_folder_converted_in_place_holds_its_journal_once() {
    let dir = temp_dir("mgmt-journal-in-place");
    let (manifest, journal) = folder_with_waiting_steps(&dir);
    drop(journal);
    let path = manifest.display().to_string();
    run(&mut session(), "convert_project", json!({ "path": path })).unwrap();
    assert_eq!(first_page(&manifest), "Waiting");
    let pending = openecraft_core::store::replay::pending(&openecraft_core::fsys::Native, manifest.parent().unwrap()).unwrap();
    assert!(pending.is_empty() && pending.segments().is_empty(), "{pending:?}");
    // The steps are in the history of the folder, as after every other write of them.
    let history = openecraft_core::store::journal_history::read(&openecraft_core::fsys::Native, manifest.parent().unwrap());
    assert!(format!("{history:?}").contains("rename_page"));
    // Nothing is made a second time over what is changed after it.
    let mut s = session();
    s.open(&path).unwrap();
    let id = s.project().unwrap().pages[0].id;
    s.edit_typed("rename_page", |prj| {
        let mut prj = prj.clone();
        prj.pages.iter_mut().find(|p| p.id == id).unwrap().name = "Later".into();
        Ok((prj, ()))
    })
    .unwrap();
    s.write_back().unwrap();
    drop(s);
    let mut s = session();
    s.open(&path).unwrap();
    assert_eq!(s.take_warnings(), Vec::<String>::new());
    assert_eq!(s.project().unwrap().pages[0].name, "Later");
}

#[test]
fn a_waiting_step_the_files_contradict_waits_for_a_decision_after_a_conversion_in_place() {
    let dir = temp_dir("mgmt-journal-conflict");
    let (manifest, journal) = folder_with_waiting_steps(&dir);
    drop(journal);
    let mut theirs = projects::read_path(&manifest).unwrap().0;
    theirs.pages[0].name = "Theirs".into();
    ProjectFolderStore::save_to(&manifest, &theirs, None).unwrap();
    let mut s = session();
    for args in [json!({ "path": manifest, "output": dir.join("new.oec") }), json!({ "path": manifest })] {
        let done = run(&mut s, "convert_project", args).unwrap();
        assert!(done["warning"].as_str().is_some_and(|w| w.contains("the files keep their values")), "{done}");
    }
    assert_eq!((first_page(&dir.join("new.oec")), first_page(&manifest)), ("Theirs".into(), "Theirs".into()));
    let (fs, plant) = (openecraft_core::fsys::Native, manifest.parent().unwrap());
    assert!(openecraft_core::store::replay::pending(&fs, plant).unwrap().is_empty());
    assert!(!undecided::read(&fs, plant).unwrap().is_empty(), "the user decides later");
}

#[test]
fn what_of_a_journal_cannot_be_read_is_told_and_never_converted_in_place() {
    let dir = temp_dir("mgmt-journal-unread");
    let (manifest, journal) = folder_with_waiting_steps(&dir);
    let mut s = session();
    let mut check = |output: &str, page: &str, told: &str| {
        let output = dir.join(output);
        let before = files_below(&dir.join("plant"));
        let done = run(&mut s, "convert_project", json!({ "path": manifest, "output": output })).unwrap();
        assert!(done["warning"].as_str().is_some_and(|w| w.contains(told)), "{done}");
        assert_eq!(first_page(&output), page);
        assert!(run(&mut s, "convert_project", json!({ "path": manifest })).is_err());
        assert!(files_below(&dir.join("plant")) == before, "a refused conversion writes nothing");
        assert!(projects::Entry::load(&manifest.display().to_string(), None).error.is_empty());
    };
    // The program still runs: its steps are its own to write.
    let page = first_page(&manifest);
    check("live.oec", &page, "Another program that has the project open");
    drop(journal);
    // A line of a newer version between two of this one.
    let segment = files_below(&dir.join("plant").join("journal")).into_keys().find(|f| f.extension().is_some_and(|e| e == "jsonl")).unwrap();
    let text = std::fs::read_to_string(&segment).unwrap();
    let (first, second) = text.split_once('\n').unwrap();
    std::fs::write(&segment, format!("{first}\n{{\"v\":999,\"seq\":2}}\n{second}")).unwrap();
    check("damaged.oec", "Waiting", "cannot be read and stays");
}

#[test]
fn compress_project_is_limited_to_a_structure() {
    let mut s = demo_session();
    for id in ["Z9.OLD", "Z8"] {
        run(&mut s, "define_structure", json!({ "aspect": "function", "id": id })).unwrap();
    }
    let listed = run(&mut s, "compress_project", json!({ "within": "=Z9", "planning": true })).unwrap();
    assert_eq!((listed["removed"]["structure"].clone(), listed["dry_run"].clone()), (json!(["=Z9.OLD"]), json!(true)));
    assert!(run(&mut s, "compress_project", json!({ "within": "Z9" })).is_err());
}

/// A project file that cannot be opened is copied, and one already open that cannot be saved; nothing is made up, and the
/// copy names who entered a value.
#[test]
fn a_project_with_numbers_no_file_can_hold_is_rescued_into_a_copy() {
    let dir = temp_dir("rescue");
    let file = |name: &str| dir.join(name).display().to_string();
    let mut json: Value = serde_json::from_str(&openecraft_core::sample::demo_project().to_json()).unwrap();
    json["electrical"]["supply"]["voltage"] = Value::Null;
    json["pages"][1]["symbols"][0]["pos"]["x"] = Value::Null;
    std::fs::write(dir.join("Plant.oec"), json.to_string()).unwrap();
    let mut s = new_session();
    let e = run(&mut s, "open_project", json!({ "path": file("Plant.oec"), "discard": true })).unwrap_err();
    assert!(e.contains("pages[1].symbols[0].pos.x") || e.contains("electrical.supply.voltage"), "{e}");
    let listed = run(&mut s, "rescue_project", json!({ "path": file("Plant.oec") })).unwrap();
    let needs: Vec<&str> = listed["numbers"].as_array().unwrap().iter().filter(|n| n["needs_value"] == true).map(|n| n["field"].as_str().unwrap()).collect();
    assert!(needs == ["electrical.supply.voltage"] && listed["numbers"].as_array().unwrap().len() == 2, "{listed}");
    let e = run(&mut s, "rescue_project", json!({ "path": file("Plant.oec"), "output": file("Copy.oec") })).unwrap_err();
    assert!(e.contains("electrical.supply.voltage") && !dir.join("Copy.oec").exists(), "{e}");
    let e = run(&mut s, "rescue_project", json!({ "path": file("Plant.oec"), "output": file("Copy.oec"), "values": { "electrical.supply.voltage": "much" } })).unwrap_err();
    assert!(e.contains("is no number") && !dir.join("Copy.oec").exists(), "{e}");
    s.origin = openecraft_core::engine::Origin::Mcp;
    let done = run(&mut s, "rescue_project", json!({ "path": file("Plant.oec"), "output": file("Copy.oec"), "values": { "electrical.supply.voltage": 400 } })).unwrap();
    assert!(done["replaced"].as_array().unwrap().iter().any(|line| line.as_str().unwrap().contains("400, entered by MCP")), "{done}");
    run(&mut s, "open_project", json!({ "path": file("Copy.oec"), "discard": true })).unwrap();
    assert!(s.project().unwrap().info.properties["Replaced values"].contains("entered by MCP"));
    assert!(run(&mut s, "rescue_project", json!({})).is_err(), "nothing to rescue");
    // A limit that was lost is told by a person, unless it is given again; an unknown value stays a finding.
    let mut json: Value = serde_json::from_str(&openecraft_core::sample::demo_project().to_json()).unwrap();
    json["electrical"]["rule_sets"] = json!([{ "name": "Plant", "active": true, "limits": { "voltage_drop": null } }]);
    json["electrical"]["supply"]["ik_min"] = Value::Null;
    std::fs::write(dir.join("Limit.oec"), json.to_string()).unwrap();
    let limit = "electrical.rule_sets[0].limits.voltage_drop";
    let mut rescue = |to: &str, value: Value| run(&mut s, "rescue_project", json!({ "path": file("Limit.oec"), "output": file(to), "values": { limit: value, "electrical.supply.ik_min": null } }));
    let e = rescue("Limits.oec", Value::Null).unwrap_err();
    assert!(e.contains(limit) && openecraft_api::kind_of(&e) == openecraft_api::ErrorKind::Refused && !dir.join("Limits.oec").exists(), "{e}");
    rescue("Limits.oec", json!(3)).unwrap();
    let copy = openecraft_core::projects::peek_path(&dir.join("Limits.oec")).unwrap().0;
    assert_eq!(copy.electrical.rule_sets[0].limits.voltage_drop, Some(3.0));
    assert!(openecraft_core::numbers::problems(&copy)[0].message().contains("ik_min"));
    // One that opens with a number too large for its field, whose save is refused.
    let mut odd = openecraft_core::sample::demo_project();
    let line = openecraft_core::parts::Prim2d::Line { a: [0.0; 2], b: [1.0, 77.125] };
    odd.parts[0].model_2d = Some(openecraft_core::parts::Shared::new(openecraft_core::parts::Model2d { prims: vec![line], ..Default::default() }));
    std::fs::write(dir.join("Odd.oec"), odd.to_json().replace("77.125", "1e39")).unwrap();
    let opened = run(&mut s, "open_project", json!({ "path": file("Odd.oec"), "discard": true })).unwrap();
    assert!(opened.to_string().contains("model_2d.prims[0].b[1]"), "{opened}");
    let e = run(&mut s, "save_project", json!({ "path": file("Other.oec") })).unwrap_err();
    assert!(e.contains("model_2d.prims[0].b[1]") && e.contains("rescue_project") && !dir.join("Other.oec").exists(), "{e}");
    let args = json!({ "output": file("Second.oec") });
    run(&mut s, "rescue_project", args.clone()).unwrap();
    assert!(run(&mut s, "rescue_project", args).is_err(), "never over a file");
    let copy = openecraft_core::projects::peek_path(&dir.join("Second.oec")).unwrap().0;
    assert!(copy.checked_json().is_ok() && copy.parts[0].model_2d.is_some());
}

/// The project `prj` as a project file, a split project and a project folder below `dir`.
fn in_every_form(dir: &Path, prj: &Project) -> Vec<PathBuf> {
    let files: Vec<PathBuf> = ["file/p.oec", "split/p.oecp", "folder/p.oecproj"].iter().map(|f| dir.join(f)).collect();
    for file in &files {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        projects::write_new(file, prj, &Default::default(), &[]).unwrap();
    }
    files
}

/// The commands of the history of the project folder of `manifest`, with who made them.
fn history_of(manifest: &Path) -> Vec<(String, openecraft_core::engine::Origin, String)> {
    let segments = openecraft_core::store::journal_history::read(&openecraft_core::fsys::Native, manifest.parent().unwrap());
    segments.iter().flat_map(|s| &s.lines).map(|l| (l.command.clone(), l.front_end, l.author.clone())).collect()
}

/// A project folder was read as a project file: "invalid type: integer `30`, expected struct Layout".
#[test]
fn a_batch_changes_project_folders_like_project_files() {
    use openecraft_core::engine::Origin;
    let dir = temp_dir("mgmt-batch-forms");
    let mut prj = openecraft_core::sample::demo_project();
    prj.info.name = "Line A".into();
    prj.info.properties.extend([("plant", "North"), ("hall", "7")].map(|(k, v)| (k.to_string(), v.to_string())));
    let files = in_every_form(&dir, &prj);
    let mut s = session();
    s.set_author(Some("Ann".into()));
    let pages: Vec<_> = files.iter().map(|f| projects::peek_path(f).unwrap().0.pages).collect();
    let changes = [
        (json!({ "set": { "creator": "NS" } }), "creator", "NS"),
        (json!({ "remove": "hall" }), "hall", ""),
        (json!({ "replace": "name", "find": "Line", "with": "Conveyor" }), "name", "Conveyor A"),
        (json!({ "rename": { "plant": "site" } }), "site", "North"),
    ];
    for (i, (args, key, value)) in changes.into_iter().enumerate() {
        // By the names of the files and by the folder they are in.
        let named = match i % 2 {
            0 => ("files", files.iter().map(|f| f.display().to_string()).collect::<Vec<_>>().join(";")),
            _ => ("folder", dir.display().to_string()),
        };
        let mut args = args;
        args[named.0] = json!(named.1);
        let before: Vec<_> = files.iter().map(|f| relative_bytes(f.parent().unwrap())).collect();
        args["dry_run"] = json!(true);
        let dry = run(&mut s, "batch_project_properties", args.clone()).unwrap();
        assert_eq!(files.iter().map(|f| relative_bytes(f.parent().unwrap())).collect::<Vec<_>>(), before, "a dry run writes nothing");
        args["dry_run"] = json!(false);
        let out = run(&mut s, "batch_project_properties", args.clone()).unwrap();
        assert_eq!(out.as_array().unwrap().len(), 3, "{out}");
        for (dry, done) in dry.as_array().unwrap().iter().zip(out.as_array().unwrap()) {
            assert_eq!((&done["written"], &dry["written"]), (&json!(true), &json!(false)), "{done} {dry}");
            assert_eq!(done["changes"], dry["changes"]);
        }
        for file in &files {
            assert_eq!(projects::get(&projects::peek_path(file).unwrap().0, key), value, "{}", file.display());
        }
        assert_eq!(history_of(&files[2]), vec![("batch_project_properties".to_string(), Origin::Cli, "Ann".to_string()); i + 1]);
        // Again: nothing to change, and no entry.
        let again = run(&mut s, "batch_project_properties", args).unwrap();
        assert!(again.as_array().unwrap().iter().all(|o| o["written"] == false && o.get("error").is_none()), "{again}");
        assert_eq!(history_of(&files[2]).len(), i + 1);
    }
    for (file, pages) in files.iter().zip(pages) {
        let now = projects::peek_path(file).unwrap().0;
        assert!(now.pages == pages && projects::get(&now, "plant").is_empty(), "{}", file.display());
    }
}

#[test]
fn a_batch_signs_no_project_in_any_form() {
    use openecraft_core::engine::Origin;
    let dir = temp_dir("mgmt-batch-forms-signed");
    let mut prj = openecraft_core::sample::demo_project();
    prj.info.properties.insert("signer".into(), "Anna".into());
    let files = in_every_form(&dir, &prj);
    let mut s = session();
    for origin in [Origin::Mcp, Origin::Cli] {
        s.origin = origin;
        for change in [json!({ "set": { "project.approved_by": "Anna" } }), json!({ "rename": { "signer": "project.approved_by" } })] {
            let before: Vec<_> = files.iter().map(|f| relative_bytes(f.parent().unwrap())).collect();
            let mut args = change;
            args["folder"] = json!(dir.display().to_string());
            let out = run(&mut s, "batch_project_properties", args).unwrap();
            assert_eq!(out.as_array().unwrap().len(), 3, "{out}");
            for o in out.as_array().unwrap() {
                assert_eq!(openecraft_api::kind_of(o["error"].as_str().unwrap()), openecraft_api::ErrorKind::Refused, "{o}");
            }
            assert_eq!(files.iter().map(|f| relative_bytes(f.parent().unwrap())).collect::<Vec<_>>(), before);
        }
    }
}

/// The folder an MCP server has open gets the batch as a step there; another program leaves it alone.
#[test]
fn a_batch_on_an_open_project_folder_is_a_step_of_it() {
    use openecraft_core::engine::Origin;
    let dir = temp_dir("mgmt-batch-open");
    let file = in_every_form(&dir, &openecraft_core::sample::demo_project()).remove(2);
    let args = |creator: &str| json!({ "files": file.display().to_string(), "set": { "creator": creator } });
    let mut host = session();
    (host.hosts, host.origin) = (true, Origin::Mcp);
    host.open(file.to_str().unwrap()).unwrap();
    assert!(host.is_host());
    let was = host.project().unwrap().info.creator.clone();

    let out = run(&mut session(), "batch_project_properties", args("Other")).unwrap();
    assert_eq!(openecraft_api::kind_of(out[0]["error"].as_str().unwrap()), openecraft_api::ErrorKind::Locked, "{out}");

    let out = run(&mut host, "batch_project_properties", args("NS")).unwrap();
    assert_eq!(out[0]["written"], true, "{out}");
    assert_eq!(host.project().unwrap().info.creator, "NS");
    // The query looks at the open project, whose steps are not in the files yet.
    let mut asked = args("NS");
    asked["query"] = json!("creator=NS");
    assert_eq!(run(&mut host, "batch_project_properties", asked).unwrap().as_array().unwrap().len(), 1);
    let refused = run(&mut host, "batch_project_properties", json!({ "files": file.display().to_string(), "set": { "project.approved_by": "Anna" } })).unwrap();
    assert_eq!(openecraft_api::kind_of(refused[0]["error"].as_str().unwrap()), openecraft_api::ErrorKind::Refused, "{refused}");
    host.fold_now().unwrap();
    assert_eq!(projects::peek_path(&file).unwrap().0.info.creator, "NS");
    assert_eq!(history_of(&file).iter().map(|(c, o, _)| (c.as_str(), *o)).collect::<Vec<_>>(), [("batch_project_properties", Origin::Mcp)]);
    assert!(host.undo().unwrap());
    assert_eq!(host.project().unwrap().info.creator, was);
}

/// A batch on a project that holds a number no file can hold leaves every form of it as it was or readable: the file of the
/// number is never written, and what is refused names the number.
#[test]
fn a_batch_makes_no_project_with_a_number_too_large_unreadable() {
    let dir = temp_dir("mgmt-batch-too-large");
    let mut prj = openecraft_core::sample::demo_project();
    let line = openecraft_core::parts::Prim2d::Line { a: [0.0; 2], b: [1.0, 77.125] };
    prj.parts[0].model_2d = Some(openecraft_core::parts::Shared::new(openecraft_core::parts::Model2d { prims: vec![line], ..Default::default() }));
    let files = in_every_form(&dir, &prj);
    std::fs::write(&files[0], prj.to_json().replace("77.125", "1e39")).unwrap();
    let holding: Vec<PathBuf> = files[1..].iter().map(|file| {
        let mut dirs = vec![file.parent().unwrap().to_path_buf()];
        loop {
            for path in std::fs::read_dir(dirs.pop().expect("a file holds the number")).unwrap().map(|e| e.unwrap().path()) {
                if path.is_dir() {
                    dirs.push(path);
                } else if let Some(text) = std::fs::read_to_string(&path).ok().filter(|t| t.contains("77.125")) {
                    std::fs::write(&path, text.replace("77.125", "1e39")).unwrap();
                    return path;
                }
            }
        }
    }).collect();
    let bytes = |path: &Path| std::fs::read(path).unwrap();
    let before: Vec<_> = [&files[0], &holding[0], &holding[1]].map(|p| bytes(p)).into();
    for open in [false, true] {
        let mut s = session();
        if open {
            (s.hosts, s.origin) = (true, openecraft_core::engine::Origin::Mcp);
            s.open(files[2].to_str().unwrap()).unwrap();
        }
        let creator = if open { "Open" } else { "Closed" };
        let out = run(&mut s, "batch_project_properties", json!({ "folder": dir.display().to_string(), "set": { "creator": creator } })).unwrap();
        assert_eq!(out.as_array().unwrap().len(), 3, "{out}");
        let _ = s.fold_now();
        assert_eq!([&files[0], &holding[0], &holding[1]].map(|p| bytes(p)).to_vec(), before);
        for (file, done) in files.iter().zip(["file/p.oec", "split/p.oecp", "folder/p.oecproj"]) {
            let done = out.as_array().unwrap().iter().find(|o| Path::new(o["file"].as_str().unwrap()).ends_with(done)).unwrap();
            let now = projects::peek_path(file).unwrap_or_else(|e| panic!("{} cannot be opened: {e}", file.display())).0;
            assert_eq!(now.info.creator == creator, done["written"] == true, "{done}");
            assert!(done["written"] == true || done["error"].as_str().unwrap().contains("model_2d.prims[0].b[1]"), "{done}");
        }
    }
}

#[test]
fn an_archive_is_looked_at_and_restored_over_a_project_only_when_asked() {
    let dir = temp_dir("mgmt-restore");
    let mut s = demo_session();
    let archive = dir.join("demo.oecz").display().to_string();
    let made = run(&mut s, "archive_project", json!({ "path": archive, "scope": "without_reports" })).unwrap();
    assert_eq!(made["scope"], "without_reports");
    assert!(run(&mut s, "archive_project", json!({ "path": archive, "scope": "half" })).is_err());
    let folder = dir.join("back").display().to_string();
    let look = run(&mut s, "archive_info", json!({ "path": archive, "folder": folder })).unwrap();
    assert_eq!((&look["scope"], &look["restore"]["project_there"]), (&json!("without_reports"), &Value::Null));
    assert_eq!(look["restore"]["counts"]["new"].as_u64(), Some(look["restore"]["files"].as_array().unwrap().len() as u64));
    let first = run(&mut s, "restore_archive", json!({ "path": archive, "folder": folder })).unwrap();
    assert!(Path::new(first["path"].as_str().unwrap()).is_file() && first["kept"].is_null(), "{first}");
    assert!(run(&mut s, "restore_archive", json!({ "path": archive, "folder": folder })).is_err());
    let again = run(&mut s, "restore_archive", json!({ "path": archive, "folder": folder, "replace": true })).unwrap();
    assert!(Path::new(again["kept"].as_str().unwrap()).is_dir(), "{again}");
    // An agent replaces no project.
    s.origin = openecraft_core::engine::Origin::Mcp;
    assert!(run(&mut s, "restore_archive", json!({ "path": archive, "folder": folder, "replace": true })).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

/// F02.4: pages of a project with other structure settings come without the aspects this one lacks,
/// and a second copy replaces the first.
#[test]
fn copy_pages_from_project_fits_the_structure_and_replaces_pages() {
    let mut from = openecraft_core::sample::demo_project();
    let i = from.pages.iter().position(|p| !p.symbols.is_empty() && transfer::copies(p.kind)).unwrap();
    from.pages[i].installation = "SITE".into();
    from.pages[i].description = "First".into();
    let name = openecraft_core::structure::page_full_name(&from.pages[i]);
    let dir = temp_dir("mgmt-adapt-pages");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("demo.oec");
    std::fs::write(&path, from.to_json()).unwrap();
    let mut s = session();
    run(&mut s, "new_project", json!({})).unwrap();
    let mut args = json!({ "path": path.display().to_string(), "pages": name, "fit_structure": true, "function": "PLANT", "adapt": [{ "page": name, "name": "50" }] });
    run(&mut s, "copy_pages_from_project", args.clone()).unwrap();
    let count = s.project().unwrap().pages.len();
    let made = &s.project().unwrap().pages[count - 1];
    assert_eq!((made.function.as_str(), made.installation.as_str()), ("PLANT", ""));
    from.pages[i].description = "Second".into();
    std::fs::write(&path, from.to_json()).unwrap();
    assert!(run(&mut s, "copy_pages_from_project", args.clone()).is_err(), "page 50 exists");
    args["overwrite"] = true.into();
    run(&mut s, "copy_pages_from_project", args).unwrap();
    let pages = &s.project().unwrap().pages;
    assert_eq!((pages.len(), pages[count - 1].description.as_str(), pages[count - 1].name.as_str()), (count, "Second", "50"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// F02.4: a working section of the source file limits the pages, those chosen by structure too.
#[test]
fn copy_pages_from_project_takes_the_pages_of_a_working_section() {
    use openecraft_core::forms::{ReportRoot, ViewDef};
    let mut from = openecraft_core::sample::demo_project();
    let found: Vec<usize> = (0..from.pages.len()).filter(|&i| !from.pages[i].symbols.is_empty() && transfer::copies(from.pages[i].kind)).take(2).collect();
    for (&i, location) in found.iter().zip(["KEPT1", "KEPT2"]) {
        from.pages[i].description = "kept".into();
        from.pages[i].location = location.into();
    }
    from.forms.view_defs.push(ViewDef { name: "some".into(), root: ReportRoot::Page, filter: "page.description = \"kept\"".into(), working_section: true, ..Default::default() });
    let structure = openecraft_core::structure::page_structure(&from.pages[found[0]]);
    let dir = temp_dir("mgmt-section-pages");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("demo.oec");
    std::fs::write(&path, from.to_json()).unwrap();
    let copied = |args: Value| {
        let mut s = session();
        run(&mut s, "new_project", json!({})).unwrap();
        let mut all = json!({ "path": path.display().to_string() });
        all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        run(&mut s, "copy_pages_from_project", all).map(|out| out["pages"].as_array().unwrap().len())
    };
    assert_eq!(copied(json!({ "working_section": "some" })), Ok(2));
    assert_eq!(copied(json!({ "working_section": "some", "structure": structure })), Ok(1));
    assert!(copied(json!({ "working_section": "missing" })).is_err());
    let other = from.pages.iter().find(|p| p.description != "kept" && transfer::copies(p.kind)).map(|p| from.page_full_name(p)).unwrap();
    let mut s = session();
    run(&mut s, "new_project", json!({})).unwrap();
    let names = format!("{},{other}", from.page_full_name(&from.pages[found[0]]));
    let out = run(&mut s, "copy_pages_from_project", json!({ "path": path.display().to_string(), "working_section": "some", "pages": names })).unwrap();
    assert_eq!((out["pages"].as_array().unwrap().len(), out["skipped"].as_array().unwrap().len()), (1, 1), "a page named outside the section is told of");
    let _ = std::fs::remove_dir_all(&dir);
}
