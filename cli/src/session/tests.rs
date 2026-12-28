use super::*;
use openecraft_core::store::ProjectFolder;
use crate::testing::{session, temp_dir};

#[test]
fn tools_need_an_open_project() {
    let mut s = session();
    assert!(s.project().is_err());
    assert!(s.save(None).is_err());
    assert!(s.undo().is_err());
    assert!(!s.unsaved());
}

#[test]
fn new_project_is_unsaved_until_written() {
    let dir = temp_dir("session-save");
    let mut s = session();
    s.replace(Project::default(), None);
    assert!(s.unsaved());
    assert!(s.save(None).is_err(), "no file yet");
    let file = dir.join("a.oec");
    s.save(Some(file.to_str().unwrap())).unwrap();
    assert!(!s.unsaved());
    assert_eq!(s.path.as_deref(), Some(file.as_path()));

    s.edit("", |p| p.info.name = "Changed".into()).unwrap();
    assert!(s.unsaved());
    s.save(None).unwrap();

    let mut other = session();
    other.open(file.to_str().unwrap()).unwrap();
    assert_eq!(other.project().unwrap().info.name, "Changed");
    assert!(!other.unsaved());
}

/// The file of the project is replaced, never written over: a save stopped half way leaves it whole.
#[test]
fn a_project_file_is_replaced_whole_by_a_save() {
    let dir = temp_dir("session-save-whole");
    let mut s = session();
    s.replace(Project::default(), None);
    let (file, witness) = (dir.join("a.oec"), dir.join("witness"));
    s.save(Some(file.to_str().unwrap())).unwrap();
    let before = std::fs::read(&file).unwrap();
    // A second name of the old file shows what is written to it.
    std::fs::hard_link(&file, &witness).unwrap();
    s.edit("", |p| p.info.name = "Changed".into()).unwrap();
    s.save(None).unwrap();
    assert_eq!(std::fs::read(&witness).unwrap(), before);
    assert!(std::fs::read_to_string(&file).unwrap().contains("Changed"));
}

#[test]
fn an_open_tells_the_copies_of_content_a_stopped_save_left() {
    let dir = temp_dir("session-copies");
    let file = dir.join("a.oec");
    let mut s = session();
    s.replace(Project::default(), None);
    s.save(Some(file.to_str().unwrap())).unwrap();
    s.open(file.to_str().unwrap()).unwrap();
    assert!(s.take_warnings().is_empty());
    std::fs::write(dir.join("a.oec.unsaved-copy-1"), "{}").unwrap();
    s.open(file.to_str().unwrap()).unwrap();
    assert!(s.take_warnings().iter().any(|w| w.contains("a.oec.unsaved-copy-1")));
    // A damaged file names it in its error.
    std::fs::write(&file, "{").unwrap();
    assert!(s.open(file.to_str().unwrap()).unwrap_err().contains("a.oec.unsaved-copy-1"));
}

#[test]
fn split_projects_are_saved_in_place() {
    let dir = temp_dir("session-split");
    let mut s = session();
    s.replace(openecraft_core::sample::demo_project(), None);
    let index = dir.join("demo.oecp");
    s.save(Some(index.to_str().unwrap())).unwrap();
    assert!(!s.unsaved());
    let page = dir.join("pages").join(format!("{}.json", s.project().unwrap().pages[0].id));
    assert!(page.is_file());

    let mut other = session();
    other.open(index.to_str().unwrap()).unwrap();
    assert!(other.project().unwrap() == s.project().unwrap());
    assert_eq!((other.path.as_deref(), other.archive.as_deref()), (Some(index.as_path()), None));
    // The command line writes changes back: only the files that changed.
    let before = std::fs::read(&page).unwrap();
    other.edit("", |p| p.info.name = "Changed".into()).unwrap();
    other.write_back().unwrap();
    assert_eq!(std::fs::read(&page).unwrap(), before);
    assert!(std::fs::read_to_string(&index).unwrap().contains("Changed"));
    assert!(!other.unsaved());
}

#[test]
fn a_project_folder_moved_into_a_folder_of_its_own_replaces_no_project_there() {
    let dir = temp_dir("session-place-taken");
    std::fs::write(dir.join("notes.txt"), "other files").unwrap();
    let there = dir.join("plant").join("plant.oecproj");
    ProjectFolderStore::create(&there, &openecraft_core::sample::demo_project()).unwrap();
    let files = || {
        let (mut files, mut dirs) = (std::collections::BTreeMap::new(), vec![dir.clone()]);
        while let Some(next) = dirs.pop() {
            for path in std::fs::read_dir(next).unwrap().flatten().map(|e| e.path()) {
                if path.is_dir() {
                    dirs.push(path);
                } else {
                    files.insert(path.clone(), std::fs::read(&path).unwrap());
                }
            }
        }
        files
    };
    let before = files();
    for origin in [engine::Origin::Cli, engine::Origin::Mcp] {
        let mut s = session();
        s.origin = origin;
        s.replace(Project::new_default(), None);
        let refused = s.save(Some(dir.join("plant.oecproj").to_str().unwrap())).unwrap_err();
        assert!(refused.contains(there.parent().unwrap().to_str().unwrap()), "{refused}");
        assert!(files() == before && s.path.is_none(), "nothing of the project there changes");
    }
}

#[test]
fn a_save_keeps_the_changes_another_program_made_to_a_split_project() {
    let dir = temp_dir("session-foreign");
    let index = dir.join("demo.oecp");
    let mut mine = session();
    mine.replace(openecraft_core::sample::demo_project(), None);
    mine.save(Some(index.to_str().unwrap())).unwrap();
    // A colleague's change arrives while the project is open (git pull).
    let mut theirs = session();
    theirs.open(index.to_str().unwrap()).unwrap();
    theirs.edit("", |p| p.pages[1].description = "Theirs".into()).unwrap();
    theirs.save(None).unwrap();

    mine.edit("", |p| p.pages[2].description = "Mine".into()).unwrap();
    mine.commit();
    mine.save(None).unwrap();
    // Both changes are in the folder and in the project.
    let pages = &mine.project().unwrap().pages;
    assert_eq!((pages[1].description.as_str(), pages[2].description.as_str()), ("Theirs", "Mine"));
    assert!(!mine.unsaved());
    // Undo takes back our change, not theirs.
    assert!(mine.can_undo());
    mine.undo().unwrap();
    let pages = &mine.project().unwrap().pages;
    assert_eq!((pages[1].description.as_str(), pages[2].description == "Mine"), ("Theirs", false));
    mine.redo().unwrap();
    assert!(!mine.unsaved());
    let mut check = session();
    check.open(index.to_str().unwrap()).unwrap();
    assert!(check.project().unwrap() == mine.project().unwrap());

    // The same page changed by both: nothing is overwritten.
    theirs.open(index.to_str().unwrap()).unwrap();
    theirs.edit("", |p| p.pages[1].description = "Theirs again".into()).unwrap();
    theirs.save(None).unwrap();
    mine.edit("", |p| p.pages[1].description = "Mine too".into()).unwrap();
    let err = mine.save(None).unwrap_err();
    assert!(err.contains("pages/"), "{err}");
    check.open(index.to_str().unwrap()).unwrap();
    assert_eq!(check.project().unwrap().pages[1].description, "Theirs again");
    // Under another name the project can still be saved.
    mine.save(Some(dir.join("mine").join("demo.oecp").to_str().unwrap())).unwrap();
}

#[test]
fn open_reports_unreadable_and_invalid_files() {
    let dir = temp_dir("session-open");
    let mut s = session();
    assert!(s.open(dir.join("missing.oec").to_str().unwrap()).unwrap_err().starts_with("Cannot read"));
    let bad = dir.join("bad.oec");
    std::fs::write(&bad, "not json").unwrap();
    assert!(s.open(bad.to_str().unwrap()).unwrap_err().starts_with("Not a valid project file"));
    assert!(s.open(dir.join("missing.oecp").to_str().unwrap()).unwrap_err().starts_with("Cannot read"));
}

#[test]
fn every_commit_is_one_undo_step() {
    let mut s = session();
    s.replace(Project::default(), None);
    assert!(!s.can_undo());
    s.edit("", |p| p.info.name = "A".into()).unwrap();
    s.commit();
    s.edit("", |p| p.info.name = "B".into()).unwrap();
    s.commit();
    assert!(s.undo().unwrap());
    assert_eq!(s.project().unwrap().info.name, "A");
    assert!(s.undo().unwrap());
    assert!(!s.undo().unwrap(), "nothing left to undo");
    assert!(s.redo().unwrap());
    assert_eq!(s.project().unwrap().info.name, "A");
}

#[test]
fn project_folders_open_and_save_through_their_manifest() {
    let dir = temp_dir("session-oecproj");
    let mut s = session();
    s.replace(openecraft_core::sample::demo_project(), None);
    ProjectFolder::create(&dir.join("plant"), s.project().unwrap()).unwrap();
    let file = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    s.open(file.to_str().unwrap()).unwrap();
    assert!(!s.unsaved());
    s.edit("", |p| p.info.name = "Changed".into()).unwrap();
    s.write_back().unwrap();
    assert!(!s.unsaved());
    let mut other = session();
    other.open(file.to_str().unwrap()).unwrap();
    assert_eq!(other.project().unwrap().info.name, "Changed");
    assert!(ProjectFolder::open(&file).is_ok(), "the manifest is still a manifest");
}

/// Plan 2.29, PR 2: a project folder written before the core rows gets them from its wires when the command line opens it.
#[test]
fn a_project_folder_without_core_rows_gets_them_when_it_is_opened() {
    let dir = temp_dir("session-core-rows");
    let carried = |p: &Project| -> std::collections::BTreeSet<(String, String)> { p.cables.iter().flat_map(|c| c.core_rows.iter().filter(|r| r.connection.is_some()).map(move |r| (c.tag.clone(), r.name.clone()))).collect() };
    let mut prj = openecraft_core::sample::demo_project();
    let synced = carried(&prj);
    assert!(!synced.is_empty());
    // As such a folder has them: the cores on the wires (plan 2.29 PR 3b-2 moves them onto the rows).
    for tag in prj.cables.iter().map(|c| c.tag.clone()).collect::<Vec<_>>() {
        for (pi, id, core) in openecraft_core::line::cores_of(&prj, &tag) {
            if let Some(w) = prj.pages[pi].wires.iter_mut().find(|w| w.id == id) {
                w.core = core;
            }
        }
    }
    prj.cables.iter_mut().for_each(|c| c.core_rows.clear());
    ProjectFolder::create(&dir.join("plant"), &prj).unwrap();
    let file = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let mut s = session();
    s.open(file.to_str().unwrap()).unwrap();
    assert_eq!(carried(s.project().unwrap()), synced);
}

#[test]
fn saving_to_a_new_manifest_makes_a_project_folder() {
    let dir = temp_dir("session-new-oecproj");
    let mut s = session();
    s.replace(openecraft_core::sample::demo_project(), None);
    let path = s.save(Some(dir.join("plant.oecproj").to_str().unwrap())).unwrap();
    assert!(path.is_file() && dir.join("project.json").is_file() && dir.join("pages").is_dir());
    assert!(!s.unsaved());
    let mut other = session();
    other.open(path.to_str().unwrap()).unwrap();
    assert_eq!(other.project().unwrap().pages.len(), s.project().unwrap().pages.len());
}

#[test]
fn edit_commits_one_named_undo_step() {
    let mut s = session();
    s.replace(Project::default(), None);
    s.edit("rename_project", |p| p.info.name = "Renamed".into()).unwrap();
    assert_eq!(s.project().unwrap().info.name, "Renamed");
    assert!(s.can_undo());
    s.undo().unwrap();
    assert_eq!(s.project().unwrap().info.name, Project::default().info.name);
}

#[test]
fn a_project_folder_takes_every_command_without_a_save() {
    let dir = temp_dir("session-per-operation");
    let mut s = session();
    s.replace(openecraft_core::sample::demo_project(), None);
    ProjectFolder::create(&dir.join("plant"), s.project().unwrap()).unwrap();
    let file = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    s.open(file.to_str().unwrap()).unwrap();
    let name = |file: &Path| {
        let mut other = session();
        other.open(file.to_str().unwrap()).unwrap();
        other.project().unwrap().info.name.clone()
    };
    s.edit("", |p| p.info.name = "Changed".into()).unwrap();
    s.commit();
    assert!(!s.unsaved(), "written by the commit, no save_project");
    assert_eq!(name(&file), "Changed");
    assert!(s.undo().unwrap());
    assert!(!s.unsaved());
    assert_ne!(name(&file), "Changed", "undo writes the inverse change");
    assert!(s.redo().unwrap());
    assert_eq!(name(&file), "Changed");
}

#[test]
fn a_file_project_stays_unsaved_after_a_commit() {
    let dir = temp_dir("session-per-operation-file");
    let mut s = session();
    s.replace(Project::default(), None);
    let file = dir.join("a.oec");
    s.save(Some(file.to_str().unwrap())).unwrap();
    s.edit("", |p| p.info.name = "Changed".into()).unwrap();
    s.commit();
    assert!(s.unsaved());
}

#[test]
fn a_save_over_a_project_file_another_version_rewrote_is_refused() {
    let dir = temp_dir("session-save-newer");
    let file = dir.join("plant.oec");
    let mut s = session();
    s.replace(Project::default(), None);
    s.save(Some(file.to_str().unwrap())).unwrap();
    // A pull brings the file upgraded by a newer version.
    let mut value: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    value["format"] = serde_json::json!(openecraft_core::model::NEWEST_FORMAT + 1);
    let text = value.to_string();
    std::fs::write(&file, &text).unwrap();
    s.edit("", |p| p.info.name = "Changed".into()).unwrap();
    let err = s.save(None).unwrap_err();
    assert!(err.contains("newer version"), "{err}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}

#[test]
fn a_project_of_a_newer_format_is_not_opened() {
    use serde_json::json;
    let dir = temp_dir("session-newer");
    let newer = openecraft_core::model::NEWEST_FORMAT + 1;
    let refused = |err: String| assert!(err.contains("newer version") && err.contains(&format!("format {newer}")), "{err}");
    let mut value: serde_json::Value = serde_json::from_str(&Project::default().to_json()).unwrap();
    value["format"] = json!(newer);
    let file = dir.join("newer.oec");
    let text = value.to_string();
    std::fs::write(&file, &text).unwrap();
    // A project folder whose index names the newer format.
    let manifest = dir.join("folder").join("newer.oecproj");
    ProjectFolderStore::create(&manifest, &Project::default()).unwrap();
    let index = dir.join("folder").join("project.json");
    let mut file_index: serde_json::Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    file_index["project"]["format"] = json!(newer);
    let index_text = serde_json::to_string(&file_index).unwrap();
    std::fs::write(&index, &index_text).unwrap();
    let mut s = session();
    let mut before = Project::default();
    before.info.name = "Before".into();
    s.replace(before, None);
    for path in [&file, &manifest] {
        refused(s.open(path.to_str().unwrap()).unwrap_err());
        // The project opened before stays open.
        assert_eq!(s.project().unwrap().info.name, "Before");
    }
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    assert_eq!(std::fs::read_to_string(&index).unwrap(), index_text);
    // The MCP and command line tools refuse too.
    let path = file.display().to_string();
    for (tool, args) in [("open_project", json!({ "path": path, "discard": true })), ("convert_project", json!({ "path": path, "output": dir.join("out.oec").display().to_string() })), ("insert_subproject", json!({ "path": path }))] {
        refused(crate::testing::run(&mut s, tool, args).unwrap_err());
    }
    assert!(!dir.join("out.oec").exists());
    // The merge driver, with the other side of a newer format.
    let current = serde_json::to_string(&json!({ "layout": openecraft_core::storage::LAYOUT, "pages": [], "project": { "format": openecraft_core::model::FORMAT } })).unwrap();
    let (base, ours, theirs) = (dir.join("base.json"), dir.join("ours.json"), dir.join("theirs.json"));
    std::fs::write(&base, &current).unwrap();
    std::fs::write(&ours, &current).unwrap();
    std::fs::write(&theirs, &index_text).unwrap();
    let args = json!({ "base": base.display().to_string(), "ours": ours.display().to_string(), "theirs": theirs.display().to_string(), "name": "project.json" });
    refused(crate::testing::run(&mut s, "merge_project_file", args).unwrap_err());
    assert_eq!(std::fs::read_to_string(&ours).unwrap(), current);
}

#[test]
fn analysis_after_edits_equals_a_fresh_one() {
    use crate::testing::{new_session, run};
    use openecraft_core::analysis::{Analysis, Issue};
    let messages = |v: &[Issue]| v.iter().map(|i| i.message()).collect::<Vec<_>>();
    let mut s = new_session();
    for (i, tag) in ["-K1", "-K2", "-K3"].iter().enumerate() {
        run(&mut s, "place_symbol", serde_json::json!({ "page": "1", "symbol": "coil", "x": 100 + 40 * i, "y": 100, "tag": tag })).unwrap();
        let kept = s.checked().unwrap();
        let an = Analysis::build(s.project().unwrap());
        let mut fresh = s.plugins.check(s.project().unwrap(), &an);
        fresh.sort_by_key(|i| i.severity);
        assert_eq!(messages(&kept.issues), messages(&fresh), "issues after {tag}");
        assert_eq!((kept.connections.len(), kept.wiring.len()), (an.connections.len(), an.wiring.len()));
    }
    run(&mut s, "undo", serde_json::json!({})).unwrap();
    assert_eq!(s.checked().unwrap().connections.len(), Analysis::build(s.project().unwrap()).connections.len());
}

#[test]
fn the_project_option_reads_an_older_format_but_does_not_write_it() {
    let dir = temp_dir("session-older");
    let file = dir.join("old.oec");
    let old = r#"{ "info": { "name": "Old" }, "pages": [], "next_id": 1 }"#;
    std::fs::write(&file, old).unwrap();
    let mut s = session();
    assert_eq!(s.open(file.to_str().unwrap()).unwrap().from, 0);
    assert_eq!(s.project().unwrap().info.name, "Old");
    // A command that only reads writes nothing back.
    s.write_back().unwrap();
    s.edit("", |p| p.info.company = "ACME".into()).unwrap();
    let e = s.write_back().unwrap_err();
    assert!(e.contains("convert_project") && !e.contains("with upgrade"), "{e}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), old);
    assert!(!dir.join("old.oec.format0.bak").exists());
}

#[test]
fn a_command_on_a_project_folder_writes_a_revision_line_of_the_library_items_it_changed() {
    let dir = temp_dir("session-history");
    let mut prj = openecraft_core::sample::demo_project();
    prj.symbols.push(openecraft_core::model::symlib::UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() });
    ProjectFolder::create(&dir.join("plant"), &prj).unwrap();
    let file = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let lines = || -> Vec<(String, openecraft_core::store::history::Line)> {
        let mut found = Vec::new();
        for client in std::fs::read_dir(dir.join("plant/history")).into_iter().flatten().flatten() {
            for segment in std::fs::read_dir(client.path()).unwrap().flatten() {
                // The lines of the operation journal's history (`journal_history`) share the folder.
                for text in std::fs::read_to_string(segment.path()).unwrap().lines().filter(|text| serde_json::from_str::<serde_json::Value>(text).is_ok_and(|v| v.get("library").is_some())) {
                    found.push((segment.file_name().to_string_lossy().into_owned(), serde_json::from_str(text).unwrap()));
                }
            }
        }
        found.sort_by_key(|(_, l): &(String, openecraft_core::store::history::Line)| l.seq);
        found
    };
    let mut s = session();
    s.open(file.to_str().unwrap()).unwrap();
    for (origin, name) in [(openecraft_core::engine::Origin::Cli, "X 1"), (openecraft_core::engine::Origin::Mcp, "X 2")] {
        s.origin = origin;
        s.edit("rename_symbol", |p| p.symbols.iter_mut().find(|u| u.key == "user:x").unwrap().name = name.into()).unwrap();
        s.commit();
        assert!(!s.unsaved());
    }
    let found = lines();
    assert_eq!(found.iter().map(|(_, l)| (l.front_end.as_str(), l.command.as_str())).collect::<Vec<_>>(), [("cli", "rename_symbol"), ("mcp", "rename_symbol")]);
    // The lines of one working copy and day outside git go to one segment.
    assert_eq!(found[0].0, found[1].0);
    assert!(found[0].0.ends_with("-cli.jsonl"), "{}", found[0].0);
    assert_eq!(found[0].1.library[0].hash.as_deref(), found[1].1.library[0].prev.first().map(String::as_str));
}

#[test]
fn a_tool_that_changes_a_protected_page_is_refused_and_changes_nothing() {
    let mut s = session();
    let mut prj = openecraft_core::sample::demo_project();
    let id = prj.pages[0].id;
    prj.protection.objects.insert(id, openecraft_core::model::protection::Source::Manual);
    s.replace(prj, None);
    let before = s.project().unwrap().clone();
    assert!(s.edit("insert_subproject", |p| { p.pages.remove(0); }).unwrap_err().contains("protected"));
    assert_eq!(s.project().unwrap(), &before);
    assert!(!s.can_undo());
    assert!(s.edit("rename", |p| p.pages[0].name.push('!')).is_err());
    assert_eq!(s.project().unwrap(), &before);
}

#[test]
fn the_ids_a_save_gives_devices_are_one_named_step_and_a_failed_save_records_none() {
    use crate::testing::{new_session, one_step, refused, run};
    use serde_json::json;
    let dir = temp_dir("session-save-ids");
    let mut s = new_session();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 100, "y": 100 })).unwrap();
    let mut synced = s.project().unwrap().clone();
    synced.sync_device_ids();
    assert!(synced != *s.project().unwrap(), "the new device has no id yet");
    refused(&mut s, "save_project", json!({ "path": dir.join("missing").join("plant.oec").to_str().unwrap() }));
    let file = dir.join("plant.oec");
    let r = one_step(&mut s, "save_project", json!({ "path": file.to_str().unwrap() }), "sync_device_ids");
    assert_eq!(r, json!({ "path": file.display().to_string() }));
    assert!(*s.project().unwrap() == synced, "the project is the one written");
    assert!(!s.unsaved());
    let steps = s.steps().len();
    run(&mut s, "save_project", json!({})).unwrap();
    assert_eq!(s.steps().len(), steps, "nothing left to give an id: no step");
}

/// The demo project with a part whose price is no number: `==` never finds it equal to itself.
fn with_nan_part() -> Project {
    let mut prj = openecraft_core::sample::demo_project();
    prj.parts.push(openecraft_core::model::Part { number: "ACME.NAN".into(), price: f32::NAN, ..Default::default() });
    prj
}

#[test]
fn a_save_of_a_project_with_a_value_that_is_no_number_stands() {
    use crate::testing::run;
    use serde_json::json;
    let dir = temp_dir("session-save-nan");
    let mut s = session();
    s.replace(with_nan_part(), None);
    assert!(s.project().unwrap().device_ids_current());
    let file = dir.join("plant.oec");
    let r = run(&mut s, "save_project", json!({ "path": file.to_str().unwrap() })).unwrap();
    assert_eq!(r, json!({ "path": file.display().to_string() }), "ids as they were: no step, no warning");
    // A device without its id: the step of the ids cannot be recorded, the file is written all the same.
    // (A project with a value that is no number takes no step: the id is taken away behind the history's back.)
    let tag = s.project().unwrap().device_tags().into_iter().next().unwrap().to_string();
    s.project.as_mut().unwrap().names.remove(&tag);
    assert!(!s.project().unwrap().device_ids_current());
    let before = s.project().unwrap().clone();
    let other = dir.join("other.oec");
    let r = run(&mut s, "save_project", json!({ "path": other.to_str().unwrap() })).unwrap();
    assert_eq!(r["path"], other.display().to_string());
    assert!(r["warning"].is_string(), "{r}");
    assert_eq!(s.path.as_deref(), Some(other.as_path()));
    assert!(other.is_file());
    let written = s.saved.as_ref().unwrap();
    assert!(written.device_ids_current() && written.names.contains_key(&tag), "kept as saved: the project with the ids, as written");
    assert!(s.project().unwrap().names == before.names, "the project as it was");
}

#[test]
fn a_run_replays_the_journal_the_folder_lacks_and_writes_it_with_its_next_change() {
    use openecraft_core::engine::{journal::Line, ClientId, Op, Origin, PropRef, Txn, TypedOp, Value, PROJECT};
    let dir = temp_dir("session-replay");
    ProjectFolder::create(&dir.join("plant"), &openecraft_core::sample::demo_project()).unwrap();
    let file = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let page = ProjectFolder::open(&file).unwrap().load().unwrap().project.pages[0].clone();
    // An editor ended before its fold left a rename in the journal.
    let op = TypedOp::SetProp { object: page.id, page: PROJECT, prop: PropRef::PageName, before: Value::Text(page.name.clone()), after: Value::Text("Replayed".into()) };
    let line = Line::at(1, 0, "a1b2", &Txn::new(ClientId(0), Origin::Editor, "rename_page", 0, vec![Op::Typed(op)]), 0);
    let journal = dir.join("plant").join(journal::DIR);
    std::fs::create_dir_all(&journal).unwrap();
    std::fs::write(journal.join("0-2026-12-03-a1b2.jsonl"), line.to_json()).unwrap();
    let mut s = session();
    s.open(file.to_str().unwrap()).unwrap();
    assert_eq!(s.project().unwrap().pages[0].name, "Replayed");
    assert_eq!(s.take_warnings().len(), 1, "the replay is told");
    assert!(s.unsaved(), "the folder lacks it");
    s.edit("rename", |prj| prj.info.name = "Changed".into()).unwrap();
    s.write_back().unwrap();
    // The replayed line in the history of its session, the run's change in the run's segment after it.
    let history = openecraft_core::store::journal_history::read(&openecraft_core::fsys::Native, &dir.join("plant"));
    let kept: Vec<(String, u64, String)> = history.iter().flat_map(|s| s.lines.iter().map(|l| (l.session.clone(), l.seq, l.command.clone()))).collect();
    assert_eq!(kept, [("a1b2".to_string(), 1, "rename_page".to_string()), ("cli".to_string(), 2, "rename".to_string())]);
    let stored = ProjectFolder::open(&file).unwrap().load().unwrap().project;
    assert_eq!((stored.pages[0].name.as_str(), stored.info.name.as_str()), ("Replayed", "Changed"));
    assert!(!journal.join("0-2026-12-03-a1b2.jsonl").exists(), "the replayed segment goes");
    assert_eq!(journal::folded_seq(&openecraft_core::fsys::Native, &dir.join("plant")).unwrap(), 2, "the run's line is folded too");
    // Opened again: nothing to replay.
    let mut again = session();
    again.open(file.to_str().unwrap()).unwrap();
    assert!(again.take_warnings().is_empty());
}

#[test]
fn a_run_leaves_the_journal_of_a_running_editor_to_it() {
    use openecraft_core::engine::{ClientId, Op, Origin, PropRef, Txn, TypedOp, Value, PROJECT};
    let dir = temp_dir("session-live");
    ProjectFolder::create(&dir.join("plant"), &openecraft_core::sample::demo_project()).unwrap();
    let file = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let page = ProjectFolder::open(&file).unwrap().load().unwrap().project.pages[0].clone();
    // An editor has the folder open and has a rename in its journal, not folded yet.
    let mut editor = journal::Journal::open(openecraft_core::fsys::native(), &dir.join("plant"), 0).unwrap();
    let op = TypedOp::SetProp { object: page.id, page: PROJECT, prop: PropRef::PageName, before: Value::Text(page.name.clone()), after: Value::Text("Running".into()) };
    editor.record(&Txn::new(ClientId(0), Origin::Editor, "rename_page", 0, vec![Op::Typed(op)])).unwrap();
    editor.flush().unwrap();
    // A run that only reads.
    let mut s = session();
    s.open(file.to_str().unwrap()).unwrap();
    assert_eq!(s.project().unwrap().pages[0].name, page.name, "not replayed: the editor folds it");
    assert_eq!(s.take_warnings().len(), 1, "told that the editor has changes not in the files");
    assert!(!s.unsaved());
    s.write_back().unwrap();
    let plant = dir.join("plant");
    assert_eq!(ProjectFolder::open(&file).unwrap().load().unwrap().project.pages[0].name, page.name, "nothing written");
    assert_eq!(journal::folded_seq(&openecraft_core::fsys::Native, &plant).unwrap(), 0);
    assert_eq!(journal::segments(&openecraft_core::fsys::Native, &plant).unwrap().segments.len(), 1, "the editor's segment stays");
    // The editor ended without its fold: its lines are replayed now.
    drop(editor);
    let mut again = session();
    again.open(file.to_str().unwrap()).unwrap();
    assert_eq!(again.project().unwrap().pages[0].name, "Running");
}

/// The project folder of the demo project in `dir`/plant and its manifest.
fn demo_folder(dir: &Path) -> PathBuf {
    ProjectFolder::create(&dir.join("plant"), &openecraft_core::sample::demo_project()).unwrap();
    std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap()
}

/// The sessions and commands of the history of the project folder `plant`.
fn kept_history(plant: &Path) -> Vec<(String, String)> {
    let history = openecraft_core::store::journal_history::read(&openecraft_core::fsys::Native, plant);
    history.iter().flat_map(|s| s.lines.iter().map(|l| (l.session.clone(), l.command.clone()))).collect()
}

#[test]
fn a_save_that_keeps_files_another_program_changed_keeps_the_runs_steps_in_the_history() {
    let dir = temp_dir("session-history-foreign");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let mut s = session();
    s.open(file.to_str().unwrap()).unwrap();
    // Another program (git) changes a page file while the run has the folder open.
    let page = std::fs::read_dir(plant.join("pages")).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "json")).unwrap();
    let theirs = format!("{}\n", std::fs::read_to_string(&page).unwrap());
    std::fs::write(&page, &theirs).unwrap();
    s.edit("rename", |prj| prj.info.name = "Mine".into()).unwrap();
    s.write_back().unwrap();
    assert_eq!(std::fs::read_to_string(&page).unwrap(), theirs, "kept");
    assert_eq!(ProjectFolder::open(&file).unwrap().load().unwrap().project.info.name, "Mine");
    assert_eq!(kept_history(&plant), [("cli".to_string(), "rename".to_string())]);
}

/// Two programs that have the project file `a.oec` in a folder of the test `name` open, the second an MCP server.
fn two_on_one_file(name: &str) -> (PathBuf, Session, Session) {
    let file = temp_dir(name).join("a.oec");
    std::fs::write(&file, openecraft_core::sample::demo_project().to_json()).unwrap();
    let open = |hosts: bool| {
        let mut s = session();
        s.hosts = hosts;
        s.open(file.to_str().unwrap()).unwrap();
        s
    };
    (file.clone(), open(false), open(true))
}

#[test]
fn a_project_file_the_other_of_two_programs_saved_is_not_written_over() {
    let (file, mut one, mut mcp) = two_on_one_file("session-two-files");
    let name = || crate::session::read_project(&file).unwrap().0.info.name;
    rename_in_run(&mut one, "One").unwrap();
    one.write_back().unwrap();
    rename_in_run(&mut mcp, "Two").unwrap();
    let e = mcp.save(None).unwrap_err();
    assert_eq!(openecraft_api::kind_of(&e).exit_code(), 18, "{e}");
    assert!(e.contains("Not saved: rename") && e.contains("a.oec"), "{e}");
    assert_eq!(name(), "One");
    assert!(mcp.unsaved() && mcp.project().unwrap().info.name == "Two", "it stays open with the change");
    // Saved as another file, the next save goes to that one and is no question.
    let other = file.with_file_name("b.oec");
    mcp.save(Some(other.to_str().unwrap())).unwrap();
    rename_in_run(&mut mcp, "Three").unwrap();
    assert_eq!(mcp.save(None).unwrap(), other);
    assert_eq!((name(), crate::session::read_project(&other).unwrap().0.info.name), ("One".into(), "Three".into()));
    // The first program knows its own save.
    rename_in_run(&mut one, "One again").unwrap();
    one.write_back().unwrap();
    assert_eq!(name(), "One again");
}

#[test]
fn a_run_that_may_overwrite_keeps_what_the_other_program_wrote() {
    let (file, mut run, mut mcp) = two_on_one_file("session-overwrite");
    rename_in_run(&mut mcp, "Theirs").unwrap();
    mcp.save(None).unwrap();
    let theirs = std::fs::read(&file).unwrap();
    rename_in_run(&mut run, "Ours").unwrap();
    let e = run.write_back().unwrap_err();
    assert!(e.contains("Not saved: rename") && e.contains("--overwrite_changed"), "{e}");
    run.overwrite_changed = true;
    run.write_back().unwrap();
    let kept = file.with_file_name("a.oec.replaced-1");
    assert!(run.take_warnings().iter().any(|w| w.contains("a.oec.replaced-1")));
    assert_eq!(std::fs::read(&kept).unwrap(), theirs);
    // The next open names it.
    let mut later = session();
    later.open(file.to_str().unwrap()).unwrap();
    assert_eq!(later.project().unwrap().info.name, "Ours");
    assert!(later.take_warnings().iter().any(|w| w.contains("a.oec.replaced-1")));
    // The parameter of the tool of the MCP server.
    rename_in_run(&mut mcp, "Theirs again").unwrap();
    assert!(crate::testing::run(&mut mcp, "save_project", serde_json::json!({})).is_err());
    let answer = crate::testing::run(&mut mcp, "save_project", serde_json::json!({ "overwrite_changed": true })).unwrap();
    assert!(answer["warning"].as_str().unwrap().contains("a.oec.replaced-2") && !mcp.overwrite_changed, "{answer}");
}

/// Changes the description of the first page and the name of the project in a run, as a tool does.
fn describe_in_run(s: &mut Session, text: &str) {
    s.edit_typed("describe", |prj| {
        let mut next = prj.clone();
        next.pages[0].description = text.into();
        next.info.name = text.into();
        Ok((next, ()))
    })
    .unwrap();
    s.commit();
}

/// The first page of the project folder `file` as another program writes it.
fn page_of_another(file: &Path, change: impl FnOnce(&mut openecraft_core::model::Page)) {
    let store = ProjectFolderStore::open(file).unwrap();
    let mut prj = store.peek().unwrap().project;
    let before = prj.clone();
    change(&mut prj.pages[0]);
    let changes = store.changes(Some(&before), &prj, false).unwrap();
    for (name, content) in &changes.pages {
        std::fs::write(file.parent().unwrap().join(name), content).unwrap();
    }
}

#[test]
fn a_run_makes_its_change_on_a_page_another_program_changed_meanwhile() {
    let dir = temp_dir("session-both-changed");
    let file = demo_folder(&dir);
    let mut s = session();
    s.open(file.to_str().unwrap()).unwrap();
    page_of_another(&file, |pg| pg.name = "Theirs".into());
    describe_in_run(&mut s, "Ours");
    s.write_back().unwrap();
    let prj = ProjectFolder::open(&file).unwrap().load().unwrap().project;
    assert_eq!((prj.pages[0].name.as_str(), prj.pages[0].description.as_str(), prj.info.name.as_str()), ("Theirs", "Ours", "Ours"));
    assert!(!s.unsaved());
}

#[test]
fn a_run_that_changed_a_value_another_program_changed_too_writes_nothing_and_says_so() {
    let dir = temp_dir("session-same-value");
    let file = demo_folder(&dir);
    let name = ProjectFolder::open(&file).unwrap().load().unwrap().project.info.name;
    let mut s = session();
    s.open(file.to_str().unwrap()).unwrap();
    page_of_another(&file, |pg| pg.description = "Theirs".into());
    describe_in_run(&mut s, "Ours");
    let e = s.write_back().unwrap_err();
    assert_eq!(openecraft_api::kind_of(&e).code(), "changed_elsewhere", "{e}");
    assert!(e.contains("Ours") && e.contains("Theirs"), "names the change that is not saved: {e}");
    let prj = ProjectFolder::open(&file).unwrap().load().unwrap().project;
    assert_eq!((prj.pages[0].description.as_str(), &prj.info.name), ("Theirs", &name), "the run can be made again");
}

/// What a person decided meanwhile holds for the change of an agent that is made again on their files.
#[test]
fn a_change_made_again_is_judged_by_what_the_files_say_now() {
    use openecraft_core::engine::Origin;
    use openecraft_core::model::checks::AgentPolicy;
    let dir = temp_dir("session-judged-again");
    let file = demo_folder(&dir);
    let person = |change: &dyn Fn(&mut Project)| {
        let store = ProjectFolderStore::open(&file).unwrap();
        let before = store.peek().unwrap().project;
        let mut after = before.clone();
        change(&mut after);
        let changes = store.changes(Some(&before), &after, false).unwrap();
        for (name, content) in changes.pages.iter().chain(&changes.records) {
            let name = if name == openecraft_core::storage::INDEX { "project.json" } else { name };
            std::fs::write(dir.join("plant").join(name), content).unwrap();
        }
    };
    let open = || {
        let mut s = session();
        s.open(file.to_str().unwrap()).unwrap();
        s.origin = Origin::Mcp;
        s
    };
    let stored = || ProjectFolder::open(&file).unwrap().load().unwrap().project;
    // An agent switches a check off, a person lets programs change none.
    let mut s = open();
    s.edit("set_check", |p| p.check_settings.set_enabled("wires", false)).unwrap();
    person(&|p| p.check_settings.agents = AgentPolicy::None);
    let e = s.write_back().unwrap_err();
    assert_eq!(openecraft_api::kind_of(&e), openecraft_api::ErrorKind::Refused, "{e}");
    let now = stored();
    assert_eq!((now.check_settings.agents, now.check_settings.agent_changes.len()), (AgentPolicy::None, 0));
    assert!(e.contains("Another program changed files"), "{e}");
    // A person releases the page an agent changes; a change of another page goes.
    for (page, goes) in [(1, false), (2, true)] {
        let mut s = open();
        s.edit("set_page", |p| p.pages[page].description = "Agent".into()).unwrap();
        person(&|p| {
            p.pages[1].locked = true;
            p.pages[2].function = "Theirs".into();
        });
        let written = s.write_back();
        let now = stored();
        assert!(now.pages[1].locked && now.pages[1].description != "Agent");
        if goes {
            written.unwrap();
            assert_eq!((now.pages[2].description.as_str(), now.pages[2].function.as_str()), ("Agent", "Theirs"));
        } else {
            let e = written.unwrap_err();
            assert!(openecraft_api::kind_of(&e) == openecraft_api::ErrorKind::Locked && e.contains(&now.pages[1].name), "{e}");
        }
        person(&|p| {
            p.pages[1].locked = false;
            p.pages[2].function.clear();
        });
    }
}

/// The files of a stopped save are finished later: whoever repeats the command would make its change twice.
#[test]
fn an_error_after_a_recorded_save_says_that_the_changes_are_kept() {
    for recorded in [true, false] {
        let dir = temp_dir(&format!("session-recorded-{recorded}"));
        let file = demo_folder(&dir);
        let mut s = session();
        s.open(file.to_str().unwrap()).unwrap();
        s.edit("rename", |prj| prj.info.name = "Mine".into()).unwrap();
        s.recorded = recorded;
        let index = dir.join("plant/project.json");
        std::fs::remove_file(&index).unwrap();
        std::fs::create_dir(&index).unwrap();
        let e = s.write_back().unwrap_err();
        assert_eq!(e.contains("do not make them again"), recorded, "{e}");
    }
}

#[test]
fn a_conflict_shows_the_beginning_of_a_long_value() {
    let dir = temp_dir("session-long-value");
    let file = demo_folder(&dir);
    let mut s = session();
    s.open(file.to_str().unwrap()).unwrap();
    page_of_another(&file, |pg| pg.description = "Theirs ".repeat(50));
    describe_in_run(&mut s, &"Ours ".repeat(100));
    let e = s.write_back().unwrap_err();
    assert!(e.contains("Ours Ours") && e.contains("Theirs Theirs") && e.contains('\u{2026}'), "{e}");
    assert!(e.chars().count() < 600, "{e}");
}

#[test]
fn a_run_does_not_make_a_folder_again_that_was_moved_away() {
    let dir = temp_dir("session-moved-away");
    let file = demo_folder(&dir);
    let mut s = session();
    s.open(file.to_str().unwrap()).unwrap();
    std::fs::rename(dir.join("plant"), dir.join("moved")).unwrap();
    s.edit("rename", |prj| prj.info.name = "Mine".into()).unwrap();
    let e = s.write_back().unwrap_err();
    assert_eq!(openecraft_api::kind_of(&e).code(), "changed_elsewhere", "{e}");
    assert!(!dir.join("plant").exists());
}

#[test]
fn a_project_file_converted_on_disk_is_still_the_other_programs() {
    let (file, mut one, mut mcp) = two_on_one_file("session-convert");
    rename_in_run(&mut mcp, "Ours").unwrap();
    rename_in_run(&mut one, "Theirs").unwrap();
    one.write_back().unwrap();
    assert!(mcp.save(None).is_err());
    let convert = |mcp: &mut Session| crate::testing::run(mcp, "convert_project", serde_json::json!({ "path": file.to_str().unwrap() })).unwrap();
    convert(&mut mcp);
    // The conversion wrote what it read, not what is open here.
    let e = mcp.save(None).unwrap_err();
    assert_eq!(openecraft_api::kind_of(&e).code(), "changed_elsewhere", "{e}");
    assert_eq!(crate::session::read_project(&file).unwrap().0.info.name, "Theirs");
    // A file that is as this program knows it stays known.
    let (file, _, mut mcp) = two_on_one_file("session-convert-own");
    rename_in_run(&mut mcp, "Ours").unwrap();
    crate::testing::run(&mut mcp, "convert_project", serde_json::json!({ "path": file.to_str().unwrap() })).unwrap();
    mcp.save(None).unwrap();
}

/// Converted to another file the open one is as it was, and what is known of it too.
#[test]
fn a_project_file_converted_to_another_one_is_looked_at_as_before() {
    for to in ["output", "format"] {
        let (file, mut one, mut mcp) = two_on_one_file(&format!("session-convert-{to}"));
        rename_in_run(&mut mcp, "Ours").unwrap();
        let (path, other) = (file.to_str().unwrap(), file.with_file_name("x.oec"));
        let args = if to == "output" { serde_json::json!({ "path": path, "output": other.to_str().unwrap() }) } else { serde_json::json!({ "path": path, "format": "oecz" }) };
        crate::testing::run(&mut mcp, "convert_project", args).unwrap();
        rename_in_run(&mut one, "Theirs").unwrap();
        one.write_back().unwrap();
        let e = mcp.save(None).unwrap_err();
        assert_eq!(openecraft_api::kind_of(&e).code(), "changed_elsewhere", "{to}: {e}");
        assert_eq!(crate::session::read_project(&file).unwrap().0.info.name, "Theirs");
        // Another project converted over the open file is not what is open.
        std::fs::write(&other, Project::new_default().to_json()).unwrap();
        crate::testing::run(&mut mcp, "convert_project", serde_json::json!({ "path": other.to_str().unwrap(), "output": path })).unwrap();
        assert!(mcp.save(None).is_err(), "{to}");
    }
}

/// A save that stops after its journal, as when a virus scanner holds a file, is finished by the next one: run again the
/// command would make its change twice.
#[test]
fn a_command_whose_save_stopped_does_not_run_again() {
    use openecraft_api::{coded, ErrorKind};
    let mut s = session();
    for (error, again) in [(coded(ErrorKind::ChangedElsewhere, "changed".into()), true), (coded(ErrorKind::Locked, "in use".into()), true), ("Cannot write pages/3.json: access denied".into(), false)] {
        s.runs_again = true;
        s.may_run_again(&Err::<(), _>(error));
        assert_eq!(s.runs_again, again);
    }
    s.runs_again = true;
    s.may_run_again(&Ok(()));
    assert!(!s.runs_again);
}

/// A script that answers the change of a command writes too: another program between the two writes.
#[test]
fn a_command_runs_again_only_while_nothing_of_it_is_written() {
    let dir = temp_dir("session-runs-again");
    let file = demo_folder(&dir);
    let mut s = session();
    s.open(file.to_str().unwrap()).unwrap();
    s.runs_again = true;
    describe_in_run(&mut s, "First");
    page_of_another(&file, |pg| pg.name = "Theirs".into());
    s.edit("rename", |prj| prj.pages[0].function = "Second".into()).unwrap();
    s.commit();
    s.write_back().unwrap();
    assert!(!s.take_outdated(), "the first change would be made twice");
    let page = ProjectFolder::open(&file).unwrap().load().unwrap().project.pages[0].clone();
    assert_eq!((page.name.as_str(), page.description.as_str(), page.function.as_str()), ("Theirs", "First", "Second"));

    // Nothing is written of a command that finds the folder changed, and no script answers it.
    let script = serde_json::json!({
        "name": "mark", "on": { "kinds": ["created"], "objects": ["symbol"] },
        "params": [{ "name": "created", "kind": "ids", "required": true, "help": "" }],
        "steps": [{ "command": "set_page", "for_each": "created", "args": { "page": "2", "description": { "=": "\"Symbol \" & item" } } }]
    });
    crate::testing::run(&mut s, "define_script", serde_json::json!({ "definition": script })).unwrap();
    s.plugins.allow_triggers(&["mark"]);
    let place = |s: &mut Session, x: u32| crate::testing::run(s, "place_symbol", serde_json::json!({ "page": "2", "symbol": "coil", "x": x, "y": 40 }));
    let marked = |s: &Session| s.project().unwrap().pages[1].description.clone();
    place(&mut s, 40).unwrap();
    let first = marked(&s);
    assert!(first.starts_with("Symbol "), "the script answers: {first}");
    s.runs_again = true;
    page_of_another(&file, |pg| pg.name = "Theirs again".into());
    _ = place(&mut s, 80);
    assert!(s.take_outdated());
    assert_eq!(marked(&s), first, "the script did not hear of it");
}

#[test]
fn a_run_over_several_projects_may_overwrite_when_the_command_line_says_so() {
    let mut s = session();
    assert!(!s.lend().overwrite_changed);
    s.overwrite_changed = true;
    assert!(s.lend().overwrite_changed);
}

#[test]
fn steps_the_history_could_not_keep_are_kept_with_the_next_write() {
    let dir = temp_dir("session-history-retry");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let mut s = session();
    s.open(file.to_str().unwrap()).unwrap();
    // The folded number cannot be read for a while.
    let seq = plant.join(journal::DIR).join(journal::SEQ_FILE);
    std::fs::create_dir_all(seq.parent().unwrap()).unwrap();
    std::fs::write(&seq, "not json").unwrap();
    s.edit("first", |prj| prj.info.name = "First".into()).unwrap();
    s.write_back().unwrap();
    assert_eq!(s.take_warnings().len(), 1, "the history cannot be written");
    assert!(kept_history(&plant).is_empty());
    std::fs::remove_file(&seq).unwrap();
    s.edit("second", |prj| prj.info.name = "Second".into()).unwrap();
    s.write_back().unwrap();
    assert!(s.take_warnings().is_empty());
    let commands: Vec<String> = kept_history(&plant).into_iter().map(|(_, c)| c).collect();
    assert_eq!(commands, ["first", "second"]);
}

/// Renames the project in a run as a tool does: one typed step, then the commit that writes it.
fn rename_in_run(s: &mut Session, name: &str) -> Result<(), String> {
    s.edit_typed("rename", |prj| {
        let mut next = prj.clone();
        next.info.name = name.into();
        Ok((next, ()))
    })?;
    s.commit();
    s.host_refused()
}

#[test]
fn a_run_on_a_folder_the_editor_has_open_joins_it_and_its_steps_appear_in_the_editor() {
    use openecraft_core::engine::Origin;
    use std::sync::mpsc::channel;
    let dir = temp_dir("session-join");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    // The editor has the folder open; its edit waits in its journal for a fold.
    let mut editor = openecraft_session::session::Session::new(Project::default(), None);
    editor.replace(ProjectFolder::open(&file).unwrap().load().unwrap().project, Some(file.display().to_string()), None);
    let long = std::time::Duration::from_secs(3600);
    editor.set_fold_times(openecraft_session::session::FoldTimes { idle: long, longest: long });
    assert!(editor.is_host());
    editor.edit(Origin::Editor, "rename_page", |p| p.pages[0].name = "From the editor".into());
    let (said, heard) = channel::<String>();
    let (go, wait) = channel::<()>();
    let manifest = file.clone();
    let run = std::thread::spawn(move || {
        let mut s = session();
        s.set_author(Some("Ann".into()));
        s.open(manifest.to_str().unwrap()).unwrap();
        said.send(s.project().unwrap().pages[0].name.clone()).unwrap();
        rename_in_run(&mut s, "From the run").unwrap();
        assert!(!s.unsaved(), "the editor took the step");
        said.send(String::new()).unwrap();
        wait.recv().unwrap();
        // The editor changed the name meanwhile: the step is refused and the run reads the project again.
        let refused = rename_in_run(&mut s, "Too late").unwrap_err();
        said.send(refused).unwrap();
        said.send(s.project().unwrap().info.name.clone()).unwrap();
    });
    let mut answers = Vec::new();
    let serve_until = |editor: &mut openecraft_session::session::Session, n: usize, answers: &mut Vec<String>| {
        while answers.len() < n {
            editor.serve_clients(true);
            answers.extend(heard.try_iter());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    serve_until(&mut editor, 2, &mut answers);
    assert_eq!(answers[0], "From the editor", "the run reads the files after the editor's fold");
    assert_eq!(editor.prj.info.name, "From the run", "the run's step appears in the editor");
    editor.edit(Origin::Editor, "rename", |p| p.info.name = "Editor again".into());
    go.send(()).unwrap();
    serve_until(&mut editor, 4, &mut answers);
    run.join().unwrap();
    assert!(answers[2].contains("read again"), "{}", answers[2]);
    assert_eq!(answers[3], "Editor again");
    assert_eq!(editor.prj.info.name, "Editor again");
    // One journal: the editor's, with the run's step as its line (in the history after the fold the run's second
    // open asked for); the run wrote no history of its own.
    let segments = journal::segments(&openecraft_core::fsys::Native, &plant).unwrap();
    let history = openecraft_core::store::journal_history::read(&openecraft_core::fsys::Native, &plant);
    let lines: Vec<_> = segments.segments.iter().flat_map(|s| &s.lines).chain(history.iter().flat_map(|s| &s.lines)).collect();
    let sessions: std::collections::BTreeSet<&str> = lines.iter().map(|l| l.session.as_str()).collect();
    assert_eq!(sessions.len(), 1, "{sessions:?}");
    let from_run: Vec<String> = lines.iter().filter(|l| l.front_end == Origin::Cli).map(|l| l.command.clone()).collect();
    assert_eq!(from_run, ["rename"], "the refused step is no line");
    assert!(lines.iter().all(|l| (l.author == "Ann") == (l.front_end == Origin::Cli)), "the run's line alone names its author: {lines:?}");
    drop(editor);
    assert_eq!(ProjectFolder::open(&file).unwrap().load().unwrap().project.info.name, "Editor again", "folded by the editor on close");
}

#[test]
fn a_run_that_joined_an_editor_keeps_its_steps_on_a_branch_from_it() {
    let dir = temp_dir("session-join-branch");
    let file = demo_folder(&dir);
    let mut editor = openecraft_session::session::Session::new(Project::default(), None);
    editor.replace(ProjectFolder::open(&file).unwrap().load().unwrap().project, Some(file.display().to_string()), None);
    assert!(editor.is_host());
    let before = editor.history.log().entries().len();
    let manifest = file.clone();
    let run = std::thread::spawn(move || {
        let mut s = session();
        s.open(manifest.to_str().unwrap()).unwrap();
        let name = s.project().unwrap().info.name.clone();
        crate::tools::branches::switch(&mut s, "agent", true).unwrap();
        rename_in_run(&mut s, "On the branch").unwrap();
        assert!(!s.unsaved(), "the branch has the step");
        s.leave_branch().unwrap();
        assert_eq!(s.project().unwrap().info.name, name);
        rename_in_run(&mut s, "On the project").unwrap();
        assert!(!s.unsaved(), "the editor has the step");
    });
    while !run.is_finished() {
        editor.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    run.join().unwrap();
    assert_eq!(editor.prj.info.name, "On the project");
    assert_eq!(editor.history.log().entries().len(), before + 1, "no step of the branch came to the editor");
    let branches = openecraft_core::branch::Branches::new(openecraft_core::fsys::native(), &dir.join("plant"));
    assert_eq!(branches.open("agent").unwrap().branch.project().unwrap().info.name, "On the branch");
}

#[test]
fn a_script_longer_than_the_log_of_its_steps_reaches_the_editor_whole() {
    let dir = temp_dir("session-long-script");
    let file = demo_folder(&dir);
    let mut editor = openecraft_session::session::Session::new(Project::default(), None);
    editor.replace(ProjectFolder::open(&file).unwrap().load().unwrap().project, Some(file.display().to_string()), None);
    assert!(editor.is_host());
    let manifest = file.clone();
    let run = std::thread::spawn(move || {
        let mut s = session();
        s.open(manifest.to_str().unwrap()).unwrap();
        s.hold_writes = true;
        s.history.as_mut().unwrap().set_limit(1);
        s.edit("rename_page", |p| p.pages[0].name = "First step".into()).unwrap();
        for i in 1..=8 {
            s.edit("rename", |p| p.info.name = format!("Step {i}")).unwrap();
        }
        assert!(s.history.as_ref().unwrap().log().entries()[0].txn.command == "rename", "the log lost the first step");
        s.write_back().unwrap();
        assert!(!s.unsaved());
    });
    while !run.is_finished() {
        editor.serve_clients(true);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    run.join().unwrap();
    assert_eq!((editor.prj.pages[0].name.as_str(), editor.prj.info.name.as_str()), ("First step", "Step 8"));
}

#[test]
fn a_run_writes_nothing_while_the_editor_that_has_the_folder_open_does_not_answer() {
    let dir = temp_dir("session-unanswered");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    // A host that never answers: its requests are dropped.
    let host = local::Host::start(openecraft_core::fsys::native(), &plant, 0, "mute", 0, "editor", std::sync::Arc::new(|| {})).unwrap().unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let dropping = std::thread::spawn({
        let stop = std::sync::Arc::clone(&stop);
        move || {
            let start = std::time::Instant::now();
            while !stop.load(std::sync::atomic::Ordering::SeqCst) && start.elapsed() < std::time::Duration::from_secs(5) {
                drop(host.poll());
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            host
        }
    });
    let mut s = session();
    s.open(file.to_str().unwrap()).unwrap();
    assert_eq!(s.take_warnings().len(), 1, "told why it writes nothing");
    let name = s.project().unwrap().info.name.clone();
    assert!(rename_in_run(&mut s, "Not written").is_err());
    assert!(s.unsaved() && s.write_back().is_err());
    assert_eq!(ProjectFolder::open(&file).unwrap().load().unwrap().project.info.name, name);
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    drop(dropping.join().unwrap());
}

#[test]
fn a_run_that_joined_an_editor_joins_the_one_that_opens_the_folder_again_and_writes_alone_once_none_has_it() {
    use std::sync::mpsc::channel;
    let dir = temp_dir("session-rejoin");
    let file = demo_folder(&dir);
    let open_editor = || {
        let mut editor = openecraft_session::session::Session::new(Project::default(), None);
        editor.replace(ProjectFolder::open(&file).unwrap().load().unwrap().project, Some(file.display().to_string()), None);
        assert!(editor.is_host());
        editor
    };
    // Serves the editor until the run says it is done.
    let serve = |editor: &mut openecraft_session::session::Session, heard: &std::sync::mpsc::Receiver<()>| {
        while heard.try_recv().is_err() {
            editor.serve_clients(true);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    };
    let mut editor = open_editor();
    let (said, heard) = channel::<()>();
    let (go, wait) = channel::<()>();
    let manifest = file.clone();
    let run = std::thread::spawn(move || {
        let mut s = session();
        s.open(manifest.to_str().unwrap()).unwrap();
        rename_in_run(&mut s, "To the editor").unwrap();
        said.send(()).unwrap();
        // The editor closed and opened the folder again (another port and key): the run joins it.
        wait.recv().unwrap();
        rename_in_run(&mut s, "To the editor again").unwrap();
        assert!(!s.unsaved());
        said.send(()).unwrap();
        // The editor closed: the run writes the folder alone.
        wait.recv().unwrap();
        rename_in_run(&mut s, "Alone").unwrap();
        assert!(!s.unsaved());
        said.send(()).unwrap();
    });
    serve(&mut editor, &heard);
    assert_eq!(editor.prj.info.name, "To the editor");
    drop(editor);
    let mut editor = open_editor();
    go.send(()).unwrap();
    serve(&mut editor, &heard);
    assert_eq!(editor.prj.info.name, "To the editor again", "the step went to the editor that opened the folder again");
    drop(editor);
    go.send(()).unwrap();
    heard.recv().unwrap();
    run.join().unwrap();
    assert_eq!(ProjectFolder::open(&file).unwrap().load().unwrap().project.info.name, "Alone", "written by the run");
    // Every step once in the history of the folder: the run kept only the one it wrote alone.
    let plant = dir.join("plant");
    let segments = journal::segments(&openecraft_core::fsys::Native, &plant).unwrap();
    let history = openecraft_core::store::journal_history::read(&openecraft_core::fsys::Native, &plant);
    let from_run: Vec<String> = segments
        .segments
        .iter()
        .flat_map(|s| &s.lines)
        .chain(history.iter().flat_map(|s| &s.lines))
        .filter(|l| l.front_end == openecraft_core::engine::Origin::Cli)
        .map(|l| l.command.clone())
        .collect();
    assert_eq!(from_run, ["rename", "rename", "rename"], "each step once");
}

#[test]
fn a_run_whose_host_was_killed_replays_what_the_host_left_in_its_journal_and_writes_alone() {
    use openecraft_core::engine::object::{PropRef, Value};
    use openecraft_core::engine::{ClientId, Op, Origin, Txn, TypedOp, PROJECT};
    let dir = temp_dir("session-killed-host");
    let file = demo_folder(&dir);
    let plant = dir.join("plant");
    let page = ProjectFolder::open(&file).unwrap().load().unwrap().project.pages[0].clone();
    // The editor's own change waits in its journal when it is killed: no fold, no lock of its session.
    let op = TypedOp::SetProp { object: page.id, page: PROJECT, prop: PropRef::PageName, before: Value::Text(page.name.clone()), after: Value::Text("From the killed editor".into()) };
    let txn = Txn::new(ClientId(1), Origin::Editor, "rename_page", 0, vec![Op::Typed(op)]);
    std::fs::create_dir_all(plant.join(journal::DIR)).unwrap();
    std::fs::write(plant.join(journal::DIR).join("1-2026-12-03-dead.jsonl"), openecraft_core::engine::journal::Line::at(1, 1, "dead", &txn, 0).to_json()).unwrap();
    let host = local::Host::start(openecraft_core::fsys::native(), &plant, 1, "dead", 1, "editor", std::sync::Arc::new(|| {})).unwrap().unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let answering = std::thread::spawn({
        let stop = std::sync::Arc::clone(&stop);
        move || {
            while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                for incoming in host.poll() {
                    let answer = match incoming.request {
                        local::Request::Fold => local::Answer::Folded { seq: 0 },
                        _ => local::Answer::Applied { seq: 2 },
                    };
                    incoming.answer(answer);
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
    });
    let mut s = session();
    s.open(file.to_str().unwrap()).unwrap();
    rename_in_run(&mut s, "To the host").unwrap();
    assert_eq!(s.project().unwrap().pages[0].name, page.name, "the host's change is not in the files the run read");
    // The editor is killed.
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    answering.join().unwrap();
    rename_in_run(&mut s, "Alone").unwrap();
    assert!(!s.unsaved());
    assert!(s.take_warnings().iter().any(|w| w.contains("replayed")));
    let stored = ProjectFolder::open(&file).unwrap().load().unwrap().project;
    assert_eq!((stored.pages[0].name.as_str(), stored.info.name.as_str()), ("From the killed editor", "Alone"), "the host's change and the run's");
    let left = journal::segments(&openecraft_core::fsys::Native, &plant).unwrap();
    assert!(left.segments.is_empty(), "the replayed segment goes once the files hold it");
}

#[test]
fn a_lock_of_the_history_taken_over_is_a_warning_of_the_tool() {
    let dir = temp_dir("session-history-lock");
    let mut prj = openecraft_core::sample::demo_project();
    prj.symbols.push(openecraft_core::model::symlib::UserSymbol { key: "user:x".into(), name: "X".into(), ..Default::default() });
    ProjectFolder::create(&dir.join("plant"), &prj).unwrap();
    let file = std::fs::read_dir(dir.join("plant")).unwrap().flatten().map(|e| e.path()).find(|p| layout::is_manifest(p)).unwrap();
    let mut s = session();
    s.open(file.to_str().unwrap()).unwrap();
    // Left by a program killed a minute ago.
    let lock = dir.join("plant").join(openecraft_core::store::history::LOCK);
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, b"killed").unwrap();
    std::fs::File::options().write(true).open(&lock).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(60)).unwrap();
    s.edit("rename_symbol", |p| p.symbols.iter_mut().find(|u| u.key == "user:x").unwrap().name = "X 1".into()).unwrap();
    s.commit();
    let warnings = s.take_warnings();
    assert!(warnings.iter().any(|w| w.contains("history.lock")), "{warnings:?}");
    assert!(dir.join("plant/history").is_dir());
}

#[test]
fn a_failed_tool_takes_back_the_steps_it_made() {
    let mut s = session();
    s.replace(Project::default(), None);
    let (state, before) = (s.state(), s.project().unwrap().clone());
    s.edit("a", |p| p.info.name = "A".into()).unwrap();
    s.edit("b", |p| p.info.name = "B".into()).unwrap();
    s.take_back(state, before.clone());
    assert!(*s.project().unwrap() == before && s.state() == state && !s.can_undo());
    // A tool that replaced the whole project: the one before comes back the same way.
    s.replace(openecraft_core::sample::demo_project(), None);
    s.take_back(state, before.clone());
    assert!(*s.project().unwrap() == before && s.history.as_ref().unwrap().committed() == &before);
}

#[test]
fn a_failed_tool_keeps_the_undo_steps_of_a_project_with_a_value_that_is_no_number() {
    use crate::testing::run;
    use serde_json::json;
    let mut s = session();
    // No command takes a value that is no number, an old project may hold one.
    let mut prj = openecraft_core::sample::demo_project();
    prj.cables[0].length = f32::NAN;
    s.replace(prj, None);
    run(&mut s, "store_harness_topology", json!({ "harness": "-WH1" })).unwrap();
    assert!(s.project().unwrap() != s.project().unwrap() && s.can_undo());
    let steps = s.steps();
    let missing = temp_dir("session-nan-failed-tool").join("missing.oec");
    assert!(run(&mut s, "copy_pages_from_project", json!({ "path": missing.to_str().unwrap(), "pages": "1" })).is_err());
    assert!(s.can_undo(), "the undo steps are kept");
    assert_eq!(s.steps(), steps, "no step, no replacement");
}

/// Review of PR 9: `save` to a project file of a project whose drawing cannot be read fails and
/// writes nothing, never an empty file.
#[test]
fn save_to_a_project_file_of_a_drawing_that_cannot_be_read_writes_nothing() {
    let dir = temp_dir("session-save-damaged");
    let mut prj = openecraft_core::sample::demo_project();
    let id = prj.new_id();
    prj.pages[0].graphics_mut().shapes_mut().push(openecraft_core::model::Shape { id, ..Default::default() });
    let manifest = dir.join("plant").join("Plant.oecproj");
    ProjectFolder::create_at(&manifest, &prj).unwrap();
    let damaged = dir.join("plant").join(openecraft_core::storage::graphics::path(prj.pages[0].id));
    std::fs::write(&damaged, b"{\"shapes\": [{\"id\": ").unwrap();
    let mut s = session();
    s.open(manifest.to_str().unwrap()).unwrap();
    let file = dir.join("Plant.oec");
    std::fs::write(&file, openecraft_core::sample::demo_project().to_json()).unwrap();
    let before = std::fs::read(&file).unwrap();
    assert!(s.save(Some(file.to_str().unwrap())).is_err());
    assert_eq!(std::fs::read(&file).unwrap(), before, "the file stays as it was");
}

#[test]
fn further_placements_follow_the_edits_of_the_tools() {
    use openecraft_core::model::{Page, PageKind, SymbolInst};
    let symbol = |id: u64, function: u64, text: &str| SymbolInst { id, sym: "coil".into(), tag: "-K1".into(), function, function_text: text.into(), ..Default::default() };
    let mut prj = Project { pages: vec![Page::new(1, "1", "", PageKind::Schematic), Page::new(2, "2", "", PageKind::Schematic)].into(), next_id: 1000, ..Default::default() };
    prj.pages[0].symbols.push(symbol(100, 0, "Pump"));
    prj.pages[1].symbols.push(symbol(200, 100, ""));
    let mut s = session();
    s.replace(prj, None);
    s.edit("", |p| p.pages[0].symbols[0].set_tag("-K7")).unwrap();
    assert_eq!(s.project().unwrap().pages[1].symbols[0].tag, "-K7");
    assert!(s.edit("", |p| p.pages[1].symbols[0].function_text = "Lost".into()).is_err());
    s.edit("", |p| p.pages[0].symbols.clear()).unwrap();
    let heir = &s.project().unwrap().pages[1].symbols[0];
    assert_eq!((heir.function, heir.function_text.as_str()), (0, "Pump"));
    s.undo().unwrap();
    assert_eq!(s.project().unwrap().pages[1].symbols[0].function, 100);
}

/// Every project is written in [`openecraft_core::model::FORMAT`] (roadmap 2.2b PR 5c): a file of
/// the format before it (2026.12.21, devices by tag) is written only with upgrade, which keeps the
/// original; a file of the format is written without asking.
#[test]
fn a_file_of_the_format_before_ids_is_written_only_with_upgrade() {
    use openecraft_core::model::{SymbolInst, FORMAT, PROP_IDS_FORMAT};
    let dir = temp_dir("session-raise");
    let file = dir.join("plant.oec");
    let path = file.to_str().unwrap();
    let on_disk = || openecraft_core::archive::file_format(&std::fs::read(&file).unwrap());
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 900_001, sym: "coil".into(), tag: "-K1".into(), ..Default::default() });
    prj.sync_device_ids();
    let mut v = serde_json::to_value(&prj).unwrap();
    v["format"] = PROP_IDS_FORMAT.number().into();
    let original = serde_json::to_string_pretty(&v).unwrap();
    std::fs::write(&file, &original).unwrap();
    assert_eq!(on_disk(), PROP_IDS_FORMAT);
    let mut s = session();
    s.open_as(path, Upgrade::Ask).unwrap();
    s.edit("", |p| p.info.name = "Plant".into()).unwrap();
    let err = s.save(None).unwrap_err();
    assert!(err.contains("older file format") && err.contains("upgrade"), "{err}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
    s.agree_upgrade();
    s.save(None).unwrap();
    let backup = dir.join(format!("plant.oec.format{PROP_IDS_FORMAT}.bak"));
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), original);
    assert_eq!(on_disk(), FORMAT);
    // Written in the format, the symbol names its device by id; the next save asks nothing.
    assert!(std::fs::read_to_string(&file).unwrap().contains("\"tag\": {\n"));
    let mut other = session();
    other.open(path).unwrap();
    other.edit("", |p| p.info.name = "Plant 2".into()).unwrap();
    other.save(None).unwrap();
    assert!(on_disk() == FORMAT && !dir.join(format!("plant.oec.format{FORMAT}.bak")).exists());
}
