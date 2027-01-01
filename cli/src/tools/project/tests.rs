use super::*;
use crate::testing::*;

#[test]
fn new_project_saves_and_refuses_to_drop_changes() {
    let dir = temp_dir("project-new");
    let file = dir.join("p.oec");
    let mut s = session();
    let info = run(&mut s, "new_project", json!({ "name": "Plant", "path": file.to_str().unwrap() })).unwrap();
    assert_eq!(info["name"], "Plant");
    assert_eq!(info["unsaved"], false);
    assert!(file.exists());

    run(&mut s, "set_project_info", json!({ "company": "ACME", "properties": { "Line": "3" } })).unwrap();
    let err = run(&mut s, "open_project", json!({ "path": file.to_str().unwrap() })).unwrap_err();
    assert!(err.contains("unsaved changes"), "{err}");
    let info = run(&mut s, "open_project", json!({ "path": file.to_str().unwrap(), "discard": true })).unwrap();
    assert_eq!(info["company"], "");

    let demo = run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    assert!(demo["pages"].as_u64().unwrap() > 1);
    assert_eq!(demo["errors"], known_gaps(s.project().unwrap()).0);

    // An existing file is only replaced on request.
    let err = run(&mut s, "new_project", json!({ "name": "Other", "path": file.to_str().unwrap(), "discard": true })).unwrap_err();
    assert!(err.contains("exists already"), "{err}");
    let info = run(&mut s, "new_project", json!({ "name": "Other", "path": file.to_str().unwrap(), "overwrite": true, "discard": true })).unwrap();
    assert_eq!(info["name"], "Other");
}

#[test]
fn renumbering_and_undo() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    run(&mut s, "renumber_wires", json!({ "overwrite_fixed": true })).unwrap();
    let before = s.project().unwrap().clone();
    run(&mut s, "add_text", json!({ "page": "2", "x": 0, "y": 0, "text": "x" })).unwrap();
    assert_eq!(run(&mut s, "undo", json!({})).unwrap()["undone"], true);
    assert_eq!(s.project().unwrap(), &before);
    assert_eq!(run(&mut s, "redo", json!({})).unwrap()["redone"], true);
    assert_ne!(s.project().unwrap(), &before);
}

#[test]
fn projects_from_templates() {
    let mut s = session();
    let out = run(&mut s, "new_project", json!({ "template": "Machine", "name": "Line 2" })).unwrap();
    assert_eq!(out["name"], "Line 2");
    assert!(s.project().unwrap().pages.len() > 5);
    assert!(run(&mut s, "new_project", json!({ "template": "no-such-template.oec", "discard": true })).is_err());
}

#[test]
fn examples_are_listed_and_opened() {
    let mut s = session();
    let list = run(&mut s, "list_examples", json!({})).unwrap();
    let names: Vec<&str> = list.as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(names.first(), Some(&"lamp_circuit"));
    let dir = temp_dir("project-examples");
    for name in std::iter::once("demo").chain(names) {
        let path = dir.join(name).join(format!("{name}.oecproj"));
        let from = if name == "demo" { json!({ "demo": true, "path": path, "discard": true }) } else { json!({ "example": name, "path": path, "discard": true }) };
        let info = run(&mut s, "new_project", from).unwrap();
        // As `skill/scripts/validate-examples.sh` checks it: the project folder opened again. The numbers are what
        // still fails there, by name in `openecraft-analysis/tests/it/sample.rs`.
        run(&mut s, "open_project", json!({ "path": path, "discard": true })).unwrap();
        let out = run(&mut s, "check", json!({})).unwrap();
        let open = match name {
            "building_services" => (2, 8),
            "industrial_main_distribution" => (0, 2),
            _ => (0, 0),
        };
        assert_eq!((&out["errors"], &out["warnings"]), (&json!(open.0), &json!(open.1)), "{name}");
        assert_eq!((&info["errors"], &info["warnings"]), (&out["errors"], &out["warnings"]), "{name}");
    }
    let err = run(&mut s, "new_project", json!({ "example": "nothing", "discard": true })).unwrap_err();
    assert!(err.contains("list_examples"), "{err}");
}

#[test]
fn templates_by_name_in_any_case_and_properties_of_any_scalar() {
    let mut s = session();
    let info = run(&mut s, "new_project", json!({ "template": "machine" })).unwrap();
    assert!(info["pages"].as_u64().unwrap() > 1);
    let err = run(&mut s, "new_project", json!({ "template": "nosuch", "discard": true })).unwrap_err();
    assert!(err.contains("give a built-in one (") && err.contains("Machine"), "{err}");
    let info = run(&mut s, "set_project_info", json!({ "properties": { "Customer": 5, "Rated": true, "Line": "3" } })).unwrap();
    assert_eq!(info["properties"], json!({ "Customer": "5", "Line": "3", "Rated": "true", "project.iso_text_heights": "true" }));
    let info = run(&mut s, "set_project_info", json!({ "properties": { "Customer": null, "Line": "" } })).unwrap();
    assert_eq!(info["properties"], json!({ "Rated": "true", "project.iso_text_heights": "true" }));
    assert!(run(&mut s, "set_project_info", json!({ "properties": { "List": [1] } })).is_err());
    assert_eq!(s.project().unwrap().info.properties.len(), 2, "nothing is changed by a refused call");
}

/// The smallest project of Elektroplanung: a project chunk with a name and its end.
fn epr(name: &str) -> Vec<u8> {
    let mut payload = vec![0u8; 152];
    payload[..name.len()].copy_from_slice(name.as_bytes());
    let mut file = b"EP16\x99PRJ".to_vec();
    file.extend(152u16.to_le_bytes());
    file.extend((!152u16).to_le_bytes());
    file.extend(&payload);
    file.extend(payload.iter().map(|b| *b as i32).sum::<i32>().to_le_bytes());
    file.extend(b"\x99END");
    file
}

#[test]
fn projects_of_other_programs_are_imported() {
    let dir = temp_dir("project-import");
    let file = dir.join("Garage.EPR");
    std::fs::write(&file, epr("Garage")).unwrap();
    let mut s = session();
    let info = run(&mut s, "import_project", json!({ "path": file.to_str().unwrap() })).unwrap();
    assert_eq!((&info["name"], &info["importer"], &info["pages"]), (&json!("Garage"), &json!("epr"), &json!(1)));
    assert!(info["not_imported"].as_array().unwrap().is_empty());
    // The import has no file of its own: saving needs a path, and it counts as unsaved.
    assert_eq!(info["unsaved"], true);
    assert!(run(&mut s, "save_project", json!({})).is_err());
    let err = run(&mut s, "import_project", json!({ "path": file.to_str().unwrap() })).unwrap_err();
    assert!(err.contains("unsaved changes"), "{err}");
    let saved = dir.join("garage.oec");
    run(&mut s, "save_project", json!({ "path": saved.to_str().unwrap() })).unwrap();
    assert_eq!(run(&mut s, "open_project", json!({ "path": saved.to_str().unwrap() })).unwrap()["name"], "Garage");

    // Another file, an unknown importer, a file that is no project of the program.
    let other = dir.join("notes.txt");
    std::fs::write(&other, "EP16").unwrap();
    let err = run(&mut s, "import_project", json!({ "path": other.to_str().unwrap() })).unwrap_err();
    assert!(err.contains("epr (.epr)"), "{err}");
    let err = run(&mut s, "import_project", json!({ "path": other.to_str().unwrap(), "importer": "nope" })).unwrap_err();
    assert!(err.contains("nope") && err.contains("epr (.epr)"), "{err}");
    assert!(run(&mut s, "import_project", json!({ "path": other.to_str().unwrap(), "importer": "epr" })).is_err());
    assert_eq!(s.project().unwrap().info.name, "Garage");

    // The parameters of the importer are options.
    let fit = json!({ "path": file.to_str().unwrap(), "options": "fit=true", "discard": true });
    assert_eq!(run(&mut s, "import_project", fit).unwrap()["name"], "Garage");
    let err = run(&mut s, "import_project", json!({ "path": file.to_str().unwrap(), "options": "shrink=true", "discard": true })).unwrap_err();
    assert!(err.contains("shrink"), "{err}");

    // What to know before the import: nothing is imported, the open project stays.
    run(&mut s, "set_project_info", json!({ "name": "Changed" })).unwrap();
    let seen = run(&mut s, "import_project", json!({ "path": file.to_str().unwrap(), "inspect": true })).unwrap();
    assert_eq!((&seen["importer"], &seen["notes"], &seen["parameters"][0]["name"]), (&json!("epr"), &json!([]), &json!("fit")));
    assert_eq!(s.project().unwrap().info.name, "Changed");
}

#[test]
fn a_new_project_without_a_file_extension_is_a_project_folder() {
    let dir = temp_dir("project-new-folder");
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Plant", "path": dir.join("plant").to_str().unwrap() })).unwrap();
    assert!(dir.join("plant.oecproj").is_file() || dir.join("plant").join("plant.oecproj").is_file(), "{:?}", std::fs::read_dir(&dir).map(|d| d.flatten().map(|e| e.path()).collect::<Vec<_>>()));
}

#[test]
fn new_project_from_the_wizard() {
    let mut s = session();
    let info = run(&mut s, "new_project", json!({ "wizard": { "building": "two_family", "units": 2, "general": true, "operator": "de-stromnetz-berlin", "site": { "street": "Unter den Linden 1" } } })).unwrap();
    assert_eq!(info["name"].as_str(), Some("Unter den Linden 1"));
    assert_eq!(s.project().unwrap().grid.operator, "de-stromnetz-berlin");
    assert_eq!(s.project().unwrap().layout.enclosures.len(), 1);
    assert!(run(&mut s, "new_project", json!({ "wizard": { "units": "many" }, "discard": true })).unwrap_err().contains("wizard"));
}

/// Roadmap 6.3 PR 2: a grid operator profile with a rule-set check, imported from a file,
/// flags the meter cabinet only while its operator is the project's.
#[test]
fn the_checks_of_a_grid_operator_profile_flag_the_cabinet_of_its_operator_only() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "wizard": { "building": "single_family", "mounting": "three_point", "general": true, "operator": "de-avacon" } })).unwrap();
    let message = "Plug-in meters (eHZ) only";
    let check = json!({ "scope": "Enclosure", "when": [{ "field": "meter_places", "op": "AtLeast", "value": "1" }], "require": { "field": "mountings", "op": "NotContains", "value": "three_point" }, "level": "Error", "message": message });
    let file = json!({ "id": "de-local", "name": "Local grid", "country": "DE", "checks": [check] });
    run(&mut s, "import_grid_profiles", json!({ "json": file.to_string() })).unwrap();
    let flagged = |s: &mut crate::session::Session| run(s, "check", json!({})).unwrap().to_string().contains(&format!("{message} (Local grid)"));
    assert!(!flagged(&mut s), "the profile of another operator");
    run(&mut s, "grid_settings", json!({ "operator": "de-local" })).unwrap();
    assert!(flagged(&mut s));
    assert_eq!(run(&mut s, "grid_requirements", json!({})).unwrap()["checks"][0]["check"]["message"], message);
    run(&mut s, "grid_settings", json!({ "operator": "de-avacon" })).unwrap();
    assert!(!flagged(&mut s));
}

/// Answers of the wizard too large for the project are refused as by generate_meter_cabinet; the open project stays.
#[test]
fn new_project_refuses_wizard_numbers_that_are_too_large() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let before = s.project().unwrap().clone();
    let e = run(&mut s, "new_project", json!({ "wizard": { "building": "single_family", "operator": "de-bs-netz", "pv_kwp": 1e39 }, "discard": true })).unwrap_err();
    assert_eq!(e, "pv_kwp: 1e+39 is too large");
    assert_eq!(s.project().unwrap(), &before);
}

#[test]
fn opening_a_merged_project_folder_checks_the_project_data() {
    let dir = temp_dir("project-merged");
    let mut s = session();
    let manifest = dir.join("plant").join("plant.oecproj");
    let path = manifest.to_str().unwrap();
    run(&mut s, "new_project", json!({ "demo": true, "path": path })).unwrap();
    let quiet = run(&mut s, "open_project", json!({ "path": path })).unwrap();
    assert!(quiet.get("changed_files").is_none() && quiet.get("data_check").is_none(), "{quiet}");
    // A merge gives a page the id of another one.
    let mut pages: Vec<_> = walk_files(&dir.join("plant").join("pages"));
    pages.sort();
    let id = |text: &str| text.split(',').next().unwrap().to_string();
    let (first, second) = (std::fs::read_to_string(&pages[0]).unwrap(), std::fs::read_to_string(&pages[1]).unwrap());
    std::fs::write(&pages[1], second.replacen(&id(&second), &id(&first), 1)).unwrap();
    let before = folder_bytes(&dir.join("plant"));
    let out = run(&mut s, "open_project", json!({ "path": path })).unwrap();
    assert_eq!(folder_bytes(&dir.join("plant")), before, "the check on open writes nothing into the folder");
    assert_eq!(out["changed_files"].as_array().map(Vec::len), Some(1), "{out}");
    assert_eq!(out["data_check"]["passed"], false, "{out}");
    assert!(out["data_check"]["findings"].as_array().unwrap().iter().any(|f| f["repairable"] == true), "{out}");
    // The open project has no changes: the check repaired nothing.
    assert_eq!(run(&mut s, "project_info", json!({})).unwrap()["unsaved"], false);
    // A half-merged file is named and the project is not opened.
    std::fs::write(&pages[1], format!("<<<<<<< HEAD\n{first}\n=======\n{second}\n>>>>>>> theirs\n")).unwrap();
    let e = run(&mut s, "open_project", json!({ "path": path })).unwrap_err();
    assert!(e.contains("merge conflict"), "{e}");
}


#[test]
fn a_save_that_meets_changes_of_another_program_lists_them() {
    let dir = temp_dir("project-save-foreign");
    let mut s = session();
    let manifest = dir.join("plant").join("plant.oecproj");
    let path = manifest.to_str().unwrap();
    run(&mut s, "new_project", json!({ "demo": true, "path": path })).unwrap();
    run(&mut s, "open_project", json!({ "path": path })).unwrap();
    // A pull changes a page while the session has the folder open.
    let mut pages: Vec<_> = walk_files(&dir.join("plant").join("pages"));
    pages.sort();
    let text = std::fs::read_to_string(&pages[0]).unwrap();
    let theirs = text.replacen("\"name\": \"", "\"name\": \"theirs ", 1);
    assert_ne!(theirs, text);
    std::fs::write(&pages[0], &theirs).unwrap();
    run(&mut s, "set_project_info", json!({ "description": "mine" })).unwrap();
    let out = run(&mut s, "save_project", json!({})).unwrap();
    let rel = pages[0].strip_prefix(dir.join("plant")).unwrap().to_string_lossy().replace('\\', "/");
    assert_eq!(out["changed_files"], json!([rel]), "{out}");
    assert_eq!(out["data_check"]["passed"], true, "{out}");
    assert_eq!(std::fs::read_to_string(&pages[0]).unwrap(), theirs);
}

#[test]
fn new_project_id_gives_a_folder_an_id_of_its_own_and_keeps_the_project() {
    let dir = temp_dir("project-new-id");
    let mut s = session();
    let manifest = dir.join("plant").join("plant.oecproj");
    let path = manifest.to_str().unwrap();
    run(&mut s, "new_project", json!({ "demo": true, "path": path })).unwrap();
    let before = openecraft_core::store::layout::project_key(&manifest).unwrap();
    let project = s.project().unwrap().to_json();
    let out = run(&mut s, "new_project_id", json!({})).unwrap();
    let id = out["project_id"].as_str().unwrap();
    assert_ne!(id, before);
    assert_eq!(openecraft_core::store::layout::project_key(&manifest).as_deref(), Some(id));
    assert_eq!(s.project().unwrap().info.id, id, "the exchange GUIDs follow the new ID");
    let mut after = s.project().unwrap().clone();
    after.info.id = before.clone();
    assert_eq!(after.to_json(), project, "the project stays as it is");
    let reopened = run(&mut s, "open_project", json!({ "path": path })).unwrap();
    assert!(reopened.get("copy_of").is_none(), "{reopened}");
    assert_eq!(run(&mut s, "new_project_id", json!({ "keep": true })).unwrap()["kept"], false, "no copy: nothing to keep");
    // A project file has no project ID.
    run(&mut s, "new_project", json!({ "demo": true, "path": dir.join("p.oec").to_str().unwrap(), "discard": true })).unwrap();
    assert!(run(&mut s, "new_project_id", json!({})).unwrap_err().contains(".oecproj"));
}

#[test]
fn save_as_gives_the_project_an_id_of_its_own() {
    let dir = temp_dir("project-save-as-id");
    let (first, folder) = (dir.join("a.oec"), dir.join("b").join("b.oecproj"));
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true, "path": first.to_str().unwrap() })).unwrap();
    let id = s.project().unwrap().info.id.clone();
    assert!(!id.is_empty());
    // Saved again in place: the same project.
    run(&mut s, "save_project", json!({})).unwrap();
    assert_eq!(s.project().unwrap().info.id, id);
    // Saved as a folder: a project of its own, whose folder has the project's ID.
    run(&mut s, "save_project", json!({ "path": folder.to_str().unwrap() })).unwrap();
    let new = s.project().unwrap().info.id.clone();
    assert_ne!(new, id);
    assert_eq!(openecraft_core::store::layout::project_key(&folder), Some(new.clone()));
    assert_eq!(run(&mut s, "open_project", json!({ "path": first.to_str().unwrap() })).map(|_| s.project().unwrap().info.id.clone()).unwrap(), id);
    run(&mut s, "open_project", json!({ "path": folder.to_str().unwrap() })).unwrap();
    assert_eq!(s.project().unwrap().info.id, new);
}

#[test]
fn a_copy_names_its_original_only_inside_the_folder_of_the_mcp_server() {
    let dir = temp_dir("project-copy-answer");
    let inside = dir.join("work").join("Plant.oecproj");
    let outside = dir.join("clients").join("Plant.oecproj");
    std::fs::create_dir_all(dir.join("work")).unwrap();
    let named = copy_answer(&inside, None);
    assert_eq!(named["copy_of"], json!(openecraft_core::fsys::display_path(&inside)));
    assert!(named["copy_note"].as_str().unwrap().contains("Plant.oecproj"));
    assert!(copy_answer(&inside, Some(&dir.join("work"))).contains_key("copy_of"));
    let hidden = copy_answer(&outside, Some(&dir.join("work")));
    assert!(!hidden.contains_key("copy_of"), "{hidden:?}");
    assert!(hidden["copy_note"].as_str().unwrap().contains("another folder on this computer"));
}

#[test]
fn a_project_file_of_an_older_format_is_read_freely_and_written_only_with_upgrade() {
    let dir = temp_dir("project-older");
    let file = dir.join("old.oec");
    std::fs::write(&file, OLD).unwrap();
    let path = file.to_str().unwrap();
    let backup = dir.join("old.oec.format0.bak");
    let mut s = session();
    // Opening and reading write nothing; the answer says that nothing will be written.
    let out = run(&mut s, "open_project", json!({ "path": path })).unwrap();
    assert_eq!((out["name"].as_str(), out["format"].as_u64()), (Some("Old"), Some(0)));
    assert!(out["conversion"].is_string());
    assert!(out["not_written"].as_str().unwrap().contains("upgrade"), "{out}");
    run(&mut s, "project_info", json!({})).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), OLD);
    assert!(!backup.exists());
    // Saving over it needs consent.
    run(&mut s, "set_project_info", json!({ "company": "ACME" })).unwrap();
    let e = run(&mut s, "save_project", json!({})).unwrap_err();
    assert!(e.contains("old.oec") && e.contains("upgrade") && !e.contains("convert_project"), "{e}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), OLD);
    assert!(!backup.exists());
    // Saved elsewhere, the original stays as it is.
    let other = dir.join("new.oec");
    run(&mut s, "save_project", json!({ "path": other.to_str().unwrap() })).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), OLD);
    // With consent the original is kept first, then the file is written in this format.
    let out = run(&mut s, "open_project", json!({ "path": path, "upgrade": true })).unwrap();
    assert!(out.get("not_written").is_none(), "{out}");
    assert!(!backup.exists(), "opening writes nothing");
    run(&mut s, "set_project_info", json!({ "company": "ACME" })).unwrap();
    run(&mut s, "save_project", json!({})).unwrap();
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), OLD);
    assert_eq!(openecraft_core::archive::file_format(&std::fs::read(&file).unwrap()), FORMAT);
}

#[test]
fn save_project_with_upgrade_agrees_and_keeps_the_changes() {
    let dir = temp_dir("project-older-agree");
    let file = dir.join("old.oec");
    std::fs::write(&file, OLD).unwrap();
    let mut s = session();
    run(&mut s, "open_project", json!({ "path": file.to_str().unwrap() })).unwrap();
    run(&mut s, "set_project_info", json!({ "company": "ACME" })).unwrap();
    assert!(run(&mut s, "save_project", json!({})).is_err());
    run(&mut s, "save_project", json!({ "upgrade": true })).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join("old.oec.format0.bak")).unwrap(), OLD);
    assert!(std::fs::read_to_string(&file).unwrap().contains("ACME"));
}

#[test]
fn convert_project_on_the_open_file_lets_it_be_saved() {
    let dir = temp_dir("project-older-convert");
    let file = dir.join("old.oec");
    std::fs::write(&file, OLD).unwrap();
    let path = file.to_str().unwrap();
    let mut s = session();
    run(&mut s, "open_project", json!({ "path": path })).unwrap();
    run(&mut s, "set_project_info", json!({ "company": "ACME" })).unwrap();
    assert!(run(&mut s, "save_project", json!({})).is_err());
    run(&mut s, "convert_project", json!({ "path": path })).unwrap();
    run(&mut s, "save_project", json!({})).unwrap();
    assert!(std::fs::read_to_string(&file).unwrap().contains("ACME"));
}

#[test]
fn a_project_folder_of_an_older_format_is_read_freely_and_written_only_with_upgrade() {
    let dir = temp_dir("project-older-folder");
    let manifest = dir.join("plant").join("plant.oecproj");
    let path = manifest.to_str().unwrap();
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Plant", "path": path })).unwrap();
    drop(s);
    make_older(&dir.join("plant").join("project.json"));
    let before = relative_bytes(&dir.join("plant"));
    let backup = dir.join(format!("plant.format{}.bak", FORMAT - 1));
    let mut s = session();
    let out = run(&mut s, "open_project", json!({ "path": path })).unwrap();
    assert_eq!(out["format"], (FORMAT - 1).shown());
    // A change is not written into the folder without consent, and the answer says so.
    let out = run(&mut s, "set_project_info", json!({ "company": "ACME" })).unwrap();
    assert!(out["warning"].as_str().unwrap().contains("upgrade"), "{out}");
    assert_eq!(relative_bytes(&dir.join("plant")), before);
    let e = run(&mut s, "save_project", json!({})).unwrap_err();
    assert!(e.contains("upgrade"), "{e}");
    assert_eq!(relative_bytes(&dir.join("plant")), before);
    assert!(!backup.exists());
    // With consent the first change keeps the whole folder, then writes it.
    run(&mut s, "open_project", json!({ "path": path, "upgrade": true, "discard": true })).unwrap();
    assert!(!backup.exists());
    let out = run(&mut s, "set_project_info", json!({ "company": "ACME" })).unwrap();
    assert!(out.get("warning").is_none(), "{out}");
    assert_eq!(relative_bytes(&backup), before, "the backup is the old folder byte for byte");
    assert_ne!(relative_bytes(&dir.join("plant")), before);
}

/// The original cannot be kept (the name of the copy is longer than file systems allow): nothing is written over it, the
/// error names the way out, and both ways work.
#[test]
fn an_older_project_whose_original_cannot_be_kept_is_written_elsewhere() {
    let dir = temp_dir("project-older-not-kept");
    let (file, folder) = (dir.join(format!("{}.oec", "x".repeat(243))), dir.join("x".repeat(250)));
    std::fs::write(&file, OLD).unwrap();
    let manifest = folder.join("plant.oecproj");
    run(&mut session(), "new_project", json!({ "name": "Plant", "path": manifest.to_str().unwrap() })).unwrap();
    make_older(&folder.join("project.json"));
    let before = (std::fs::read(&file).unwrap(), relative_bytes(&folder));
    for (kind, path) in [("file", file.to_str().unwrap()), ("folder", manifest.to_str().unwrap())] {
        let named = |e: &str| e.contains("Cannot write") && e.contains("save_project") && e.contains("convert_project");
        let e = run(&mut session(), "convert_project", json!({ "path": path })).unwrap_err();
        assert!(named(&e), "{kind}: {e}");
        let mut s = session();
        run(&mut s, "open_project", json!({ "path": path, "upgrade": true })).unwrap();
        let out = run(&mut s, "set_project_info", json!({ "company": "ACME" })).unwrap();
        // A change of a folder is written at once.
        assert_eq!(out["warning"].as_str().is_some_and(named), kind == "folder", "{kind}: {out}");
        let e = run(&mut s, "save_project", json!({})).unwrap_err();
        assert!(named(&e), "{kind}: {e}");
        let ext = path.rsplit('.').next().unwrap();
        let (saved, converted) = (dir.join(format!("saved-{kind}")), dir.join(format!("converted-{kind}")));
        for (at, tool, arg) in [(&saved, "save_project", "path"), (&converted, "convert_project", "output")] {
            std::fs::create_dir_all(at).unwrap();
            let to = at.join(format!("plant.{ext}")).display().to_string();
            let mut args = json!({ arg: to });
            if tool == "convert_project" {
                args["path"] = path.into();
            }
            run(&mut s, tool, args).unwrap_or_else(|e| panic!("{kind}, {tool}: {e}"));
            let mut read = session();
            read.open(&to).unwrap();
            assert_eq!(read.project().unwrap().info.company, if tool == "save_project" { "ACME" } else { "" }, "{kind}, {tool}");
        }
        assert_eq!((std::fs::read(&file).unwrap(), relative_bytes(&folder)), before, "{kind}");
    }
}

#[test]
fn a_split_project_of_an_older_format_keeps_its_whole_folder_when_upgraded() {
    let dir = temp_dir("project-older-split");
    let index = dir.join("plant").join("plant.oecp");
    let path = index.to_str().unwrap();
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Plant", "demo": true, "path": path })).unwrap();
    drop(s);
    make_older(&index);
    let before = relative_bytes(&dir.join("plant"));
    let backup = dir.join(format!("plant.format{}.bak", FORMAT - 1));
    let mut s = session();
    run(&mut s, "open_project", json!({ "path": path })).unwrap();
    run(&mut s, "set_project_info", json!({ "company": "ACME" })).unwrap();
    assert!(run(&mut s, "save_project", json!({})).unwrap_err().contains("upgrade"));
    assert_eq!(relative_bytes(&dir.join("plant")), before);
    assert!(!backup.exists());
    run(&mut s, "open_project", json!({ "path": path, "upgrade": true, "discard": true })).unwrap();
    run(&mut s, "set_project_info", json!({ "company": "ACME" })).unwrap();
    run(&mut s, "save_project", json!({})).unwrap();
    // Restoring from the backup gives the old files byte for byte: index, pages, data and files.
    assert_eq!(relative_bytes(&backup), before);
    assert!(before.iter().any(|(p, _)| p.starts_with("pages")));
    assert_ne!(relative_bytes(&dir.join("plant")), before);
}

#[test]
fn a_change_answered_by_a_list_still_says_that_it_is_not_written() {
    let dir = temp_dir("project-older-list");
    let manifest = dir.join("plant").join("plant.oecproj");
    let path = manifest.to_str().unwrap();
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Plant", "path": path })).unwrap();
    drop(s);
    make_older(&dir.join("plant").join("project.json"));
    let before = relative_bytes(&dir.join("plant"));
    let mut s = session();
    run(&mut s, "open_project", json!({ "path": path })).unwrap();
    // The command answers with a list: it goes under `result`, beside the warning.
    let out = run(&mut s, "safety_functions", json!({ "set": { "name": "SF1", "required": "C" } })).unwrap();
    assert!(out["warning"].as_str().unwrap().contains("upgrade"), "{out}");
    assert_eq!(out["result"][0]["name"], "SF1", "{out}");
    assert_eq!(relative_bytes(&dir.join("plant")), before);
}

#[test]
fn set_project_info_writes_a_setting_as_set_setting_does() {
    use openecraft_core::settings::{project_values, WARN_MOVED};
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Old" })).unwrap();
    assert!(run(&mut s, "set_project_info", json!({ "properties": { "project.warn_moved": "maybe" } })).is_err());
    assert!(project_values(s.project().unwrap()).is_empty(), "a value the setting refuses is not stored");
    // A project of an older file: the field goes with the value removed.
    s.edit("", |p| p.wire_settings.warn_moved = true).unwrap();
    run(&mut s, "set_project_info", json!({ "properties": { "project.warn_moved": "" } })).unwrap();
    assert!(!project_values(s.project().unwrap()).contains_key(WARN_MOVED));
}

#[test]
fn set_project_info_refuses_a_setting_of_this_computer_before_writing() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Plant" })).unwrap();
    let before = run(&mut s, "project_info", json!({})).unwrap();
    let e = run(&mut s, "set_project_info", json!({ "name": "Plant B", "properties": { "cabinet": "=A1", "project.reopen_last_project": "true" } })).unwrap_err();
    assert!(e.contains("set_setting_level"), "{e}");
    assert_eq!(run(&mut s, "project_info", json!({})).unwrap(), before, "nothing written");
}

#[test]
fn the_project_info_is_one_named_step() {
    let mut s = new_session();
    let dir = temp_dir("project-info-step");
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend_from_slice(&120u32.to_be_bytes());
    png.extend_from_slice(&40u32.to_be_bytes());
    let logo = dir.join("company.png");
    std::fs::write(&logo, &png).unwrap();
    let v = one_step(&mut s, "set_project_info", json!({ "name": "Plant", "company": "ACME", "properties": { "order": "4711" }, "logo": logo.to_str().unwrap() }), "set_project_info");
    assert_eq!((v["name"].as_str(), v["logo"]["name"].as_str()), (Some("Plant"), Some("company.png")));
    one_step(&mut s, "set_project_info", json!({ "logo": "" }), "set_project_info");
    // A change that is refused is not made in part.
    refused(&mut s, "set_project_info", json!({ "name": "Other", "properties": { "order": [1] } }));
    refused(&mut s, "set_project_info", json!({ "name": "Other", "logo": dir.join("none.png").to_str().unwrap() }));
    // Changing nothing records no step.
    let steps = s.steps();
    run(&mut s, "set_project_info", json!({})).unwrap();
    assert_eq!(s.steps(), steps);
}

#[test]
fn a_template_opened_to_be_edited_keeps_its_creator_empty() {
    use openecraft_core::settings::{with_levels, Levels, IDENTITY};
    let levels = || Levels { user: [(IDENTITY.to_string(), "J. Doe".to_string())].into_iter().collect(), ..Levels::default() };
    let mut s = session();
    with_levels(levels(), || run(&mut s, "new_project", json!({ "template": "Machine", "edit": true }))).unwrap();
    assert_eq!(s.project().unwrap().info.creator, "");
    with_levels(levels(), || run(&mut s, "new_project", json!({ "template": "Machine", "name": "Line 3", "discard": true }))).unwrap();
    assert_eq!(s.project().unwrap().info.creator, "J. Doe");
}

#[test]
fn a_device_list_is_imported_twice_into_the_open_project() {
    let dir = temp_dir("project-import-into");
    let file = dir.join("devices.csv");
    std::fs::write(&file, "tag;id;description;part\n-K91;4711;Main contactor;3RT2015\n-F91;4712;Breaker;5SY6\n").unwrap();
    let path = file.to_str().unwrap();
    let mut s = session();
    run(&mut s, "new_project", json!({})).unwrap();
    let dry = run(&mut s, "import_into", json!({ "path": path, "options": "system=erp" })).unwrap();
    assert_eq!((dry["added"].as_u64(), dry["applied"].as_bool()), (Some(2), Some(false)));
    assert!(s.project().unwrap().devices.get("-K91").is_none(), "a dry run changes nothing");
    let one = run(&mut s, "import_into", json!({ "path": path, "options": "system=erp", "only": "-F91", "dry_run": false })).unwrap();
    assert_eq!(one["added"].as_u64(), Some(1));
    assert!(s.project().unwrap().devices.get("-K91").is_none(), "only the chosen record is imported");
    run(&mut s, "undo", json!({})).unwrap();
    let done = run(&mut s, "import_into", json!({ "path": path, "options": "system=erp", "dry_run": false })).unwrap();
    assert_eq!(done["applied"], true);
    let prj = s.project().unwrap();
    assert_eq!(prj.foreign_keys.object("erp", "4711"), prj.device_id("-K91"));

    std::fs::write(&file, "tag;id;description;part\n-K91;4711;Main contactor;3RT2016\n-F91;4712;Breaker;5SY6\n").unwrap();
    let again = run(&mut s, "import_into", json!({ "path": path, "options": "system=erp", "dry_run": false })).unwrap();
    assert_eq!((again["changed"].as_u64(), again["unchanged"].as_u64(), again["added"].as_u64()), (Some(1), Some(1), Some(0)));
    assert!(again["rows"].as_array().unwrap().iter().all(|r| r["matched"] == "foreign_key"), "{again}");
    assert_eq!(s.project().unwrap().devices.get("-K91").unwrap().parts[0].number, "3RT2016");
    // One undo step per import.
    run(&mut s, "undo", json!({})).unwrap();
    assert_eq!(s.project().unwrap().devices.get("-K91").unwrap().parts[0].number, "3RT2015");
    run(&mut s, "undo", json!({})).unwrap();
    assert!(s.project().unwrap().devices.get("-K91").is_none() && s.project().unwrap().foreign_keys.is_empty());
}

#[test]
fn a_file_with_other_column_names_is_imported_with_a_scheme_of_the_project() {
    let dir = temp_dir("project-import-scheme");
    let file = dir.join("erp.csv");
    std::fs::write(&file, "Kennzeichen;Materialnr;Artikel\nK91;100;3rt2015\nF91;101;5SY6\n").unwrap();
    let path = file.to_str().unwrap();
    let mut s = session();
    run(&mut s, "new_project", json!({})).unwrap();
    assert!(run(&mut s, "import_into", json!({ "path": path })).is_err(), "no tag column without a scheme");
    let scheme = json!({ "name": "ERP", "system": "erp", "key": { "column": "Kennzeichen", "convert": "prefix:-" }, "id": { "column": "Materialnr" }, "fields": [{ "field": "part", "column": "Artikel", "convert": "upper(value)" }], "missing": "delete" });
    run(&mut s, "set_import_scheme", json!({ "scheme": scheme })).unwrap();
    let done = run(&mut s, "import_into", json!({ "path": path, "scheme": "ERP", "dry_run": false })).unwrap();
    assert_eq!((done["added"].as_u64(), done["system"].as_str()), (Some(2), Some("erp")), "{done}");
    assert_eq!(s.project().unwrap().devices.get("-K91").unwrap().parts[0].number, "3RT2015");

    std::fs::write(&file, "Kennzeichen;Materialnr;Artikel\nK91;100;3RT2015\n").unwrap();
    run(&mut s, "set_workflow_bundle", json!({ "name": "Supplier", "schemes": { "import_scheme": "ERP" } })).unwrap();
    assert!(run(&mut s, "import_into", json!({ "path": path })).is_err(), "no scheme in use yet");
    run(&mut s, "use_workflow_bundle", json!({ "name": "Supplier" })).unwrap();
    assert!(run(&mut s, "import_into", json!({ "path": path, "scheme": "" })).is_err(), "none, as asked");
    let gone = run(&mut s, "import_into", json!({ "path": path, "dry_run": false })).unwrap();
    assert_eq!((gone["to_delete"].as_u64(), gone["deleted"].as_u64()), (Some(1), Some(0)), "a deletion only when named");
    assert!(s.project().unwrap().devices.get("-F91").is_some());
    let named = run(&mut s, "import_into", json!({ "path": path, "scheme": "ERP", "only": "-F91", "dry_run": false })).unwrap();
    assert_eq!(named["deleted"].as_u64(), Some(1));
    assert!(s.project().unwrap().devices.get("-F91").is_none());
}

/// A project folder whose journal holds, from a program that ended before its fold, renames of
/// pages 0 and 1 from a name they no longer have and of a page that is gone; returns its manifest.
fn folder_with_replay_conflicts(name: &str) -> std::path::PathBuf {
    use openecraft_core::engine::{journal::Line, ClientId, Op, Origin, PropRef, Txn, TypedOp, Value as V, PROJECT};
    use openecraft_core::store::journal;
    let dir = temp_dir(name);
    let manifest = dir.join("plant.oecproj");
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true, "path": manifest.to_str().unwrap() })).unwrap();
    let ids: Vec<u64> = s.project().unwrap().pages.iter().map(|p| p.id).collect();
    let rename = |object: u64, after: &str| TypedOp::SetProp { object, page: PROJECT, prop: PropRef::PageName, before: V::Text("Before".into()), after: V::Text(after.into()) };
    let ops = vec![rename(ids[0], "Ours 0"), rename(ids[1], "Ours 1"), rename(999_999, "Gone")];
    let txn = Txn::new(ClientId(1), Origin::Editor, "rename_page", 0, ops.into_iter().map(Op::Typed).collect());
    std::fs::create_dir_all(dir.join(journal::DIR)).unwrap();
    std::fs::write(dir.join(journal::DIR).join("1-2026-12-03-dead.jsonl"), Line::at(5, 1, "dead", &txn, 0).to_json()).unwrap();
    manifest
}

#[test]
fn replay_conflicts_lists_the_conflicts_of_the_opening_and_take_replayed_takes_the_picked_ones() {
    let manifest = folder_with_replay_conflicts("project-replay-conflicts");
    let mut s = session();
    let opened = run(&mut s, "open_project", json!({ "path": manifest.to_str().unwrap() })).unwrap();
    assert_eq!(opened["replay_conflicts"], 3, "{opened}");
    let kept = s.project().unwrap().pages[0].name.clone();
    let listed = run(&mut s, "replay_conflicts", json!({})).unwrap();
    let rows = listed["conflicts"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!((rows[0]["index"].clone(), rows[0]["files"].clone(), rows[0]["journal"].clone(), rows[0]["takes"].clone()), (json!(0), json!(kept), json!("Ours 0"), json!(true)));
    assert_eq!((rows[2]["files"].clone(), rows[2]["takes"].clone()), (Value::Null, json!(false)));
    // A conflict without an op, or one that is not there, is refused.
    assert!(refused(&mut s, "take_replayed", json!({ "take": "2" })).contains('2'));
    assert!(refused(&mut s, "take_replayed", json!({ "take": "7" })).contains('7'));
    let taken = one_step(&mut s, "take_replayed", json!({ "take": "1" }), "replay_conflicts");
    assert_eq!(taken, json!({ "taken": 1, "kept": 2 }));
    assert_eq!((s.project().unwrap().pages[0].name.as_str(), s.project().unwrap().pages[1].name.as_str()), (kept.as_str(), "Ours 1"));
    assert_eq!(run(&mut s, "replay_conflicts", json!({})).unwrap()["conflicts"], json!([]));
}

#[test]
fn take_replayed_without_a_pick_keeps_the_files_values() {
    let manifest = folder_with_replay_conflicts("project-replay-keep");
    let mut s = session();
    run(&mut s, "open_project", json!({ "path": manifest.to_str().unwrap() })).unwrap();
    let before = s.project().unwrap().clone();
    assert_eq!(run(&mut s, "take_replayed", json!({})).unwrap(), json!({ "taken": 0, "kept": 3 }));
    assert!(*s.project().unwrap() == before);
    assert_eq!(run(&mut s, "replay_conflicts", json!({})).unwrap()["conflicts"], json!([]));
}

#[test]
fn take_replayed_without_a_pick_is_kept_when_the_folder_is_opened_again() {
    let manifest = folder_with_replay_conflicts("project-replay-durable");
    let mut s = session();
    run(&mut s, "open_project", json!({ "path": manifest.to_str().unwrap() })).unwrap();
    run(&mut s, "take_replayed", json!({})).unwrap();
    drop(s);
    let mut s = session();
    let opened = run(&mut s, "open_project", json!({ "path": manifest.to_str().unwrap() })).unwrap();
    assert!(opened.get("replay_conflicts").is_none(), "{opened}");
    assert_eq!(run(&mut s, "replay_conflicts", json!({})).unwrap()["conflicts"], json!([]));
}

#[test]
fn undecided_conflicts_wait_with_the_project_while_the_tools_work_on_a_branch() {
    let manifest = folder_with_replay_conflicts("project-replay-branch");
    let mut s = session();
    run(&mut s, "open_project", json!({ "path": manifest.to_str().unwrap() })).unwrap();
    let listed = run(&mut s, "replay_conflicts", json!({})).unwrap();
    run(&mut s, "branch_create", json!({ "name": "agent" })).unwrap();
    run(&mut s, "branch_switch", json!({ "name": "agent" })).unwrap();
    let branch = s.project().unwrap().clone();
    assert_eq!(run(&mut s, "replay_conflicts", json!({})).unwrap()["conflicts"], json!([]));
    assert!(refused(&mut s, "take_replayed", json!({ "take": "0" })).contains("agent"));
    assert!(refused(&mut s, "take_replayed", json!({})).contains("agent"));
    assert!(*s.project().unwrap() == branch);
    run(&mut s, "branch_switch", json!({})).unwrap();
    assert_eq!(run(&mut s, "replay_conflicts", json!({})).unwrap(), listed);
    assert_eq!(run(&mut s, "take_replayed", json!({ "take": "0" })).unwrap(), json!({ "taken": 1, "kept": 2 }));
    s.commit();
    // The step is the project's: no undo or redo of it on the branch.
    run(&mut s, "branch_switch", json!({ "name": "agent" })).unwrap();
    assert!(!s.can_undo() && !s.can_redo());
    run(&mut s, "branch_switch", json!({})).unwrap();
    assert_eq!(s.project().unwrap().pages[0].name, "Ours 0");
}

#[test]
fn take_replayed_takes_an_index_given_twice_once() {
    let manifest = folder_with_replay_conflicts("project-replay-twice");
    let mut s = session();
    run(&mut s, "open_project", json!({ "path": manifest.to_str().unwrap() })).unwrap();
    assert_eq!(run(&mut s, "take_replayed", json!({ "take": "1,1" })).unwrap(), json!({ "taken": 1, "kept": 2 }));
    assert_eq!(s.project().unwrap().pages[1].name, "Ours 1");
}

#[test]
fn an_import_scheme_of_the_company_library_is_used_in_another_project() {
    let dir = temp_dir("project-import-company-scheme");
    let company = dir.join("company");
    std::fs::create_dir_all(&company).unwrap();
    let mut s = session();
    run(&mut s, "new_project", json!({})).unwrap();
    let scheme = json!({ "name": "ERP", "system": "erp", "key": { "column": "Kennzeichen", "convert": "prefix:-" } });
    run(&mut s, "set_import_scheme", json!({ "scheme": scheme })).unwrap();
    run(&mut s, "save_project", json!({ "path": company.join("company.oecproj").to_str().unwrap() })).unwrap();
    assert_eq!(std::fs::read_dir(company.join("library/general/import_scheme")).unwrap().count(), 1, "the scheme is a library file");

    let file = dir.join("erp.csv");
    std::fs::write(&file, "Kennzeichen;Artikel\nK91;3RT2015\n").unwrap();
    let path = file.to_str().unwrap();
    let mut s = session();
    run(&mut s, "new_project", json!({})).unwrap();
    assert!(run(&mut s, "import_into", json!({ "path": path, "scheme": "ERP" })).is_err(), "no master library: no scheme");
    run(&mut s, "set_library_master", json!({ "folder": company.to_str().unwrap() })).unwrap();
    let done = run(&mut s, "import_into", json!({ "path": path, "scheme": "ERP", "dry_run": false })).unwrap();
    assert_eq!((done["added"].as_u64(), done["system"].as_str()), (Some(1), Some("erp")), "{done}");
    assert!(s.project().unwrap().devices.get("-K91").is_some());
    assert!(s.project().unwrap().integration.import_schemes.is_empty(), "the scheme stays in the company library");
}

#[test]
fn a_batch_of_a_thousand_commands_analyses_once_and_undoes_as_one_step() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    run(&mut s, "set_report_scheme", json!({ "name": "Short", "kind": "device_list", "form": { "rows": 2 } })).unwrap();
    run(&mut s, "set_report_block", json!({ "name": "Devices", "kind": "device_list", "scheme": "Short", "per_group": false })).unwrap();
    run(&mut s, "generate_report_blocks", json!({})).unwrap();
    run(&mut s, "add_page", json!({ "name": "S1" })).unwrap();
    let first = run(&mut s, "list_report_blocks", json!({})).unwrap()[0]["pages"][0].clone();
    run(&mut s, "set_report_page", json!({ "page": first, "follow": true })).unwrap();
    let text = |i: usize| json!({ "page": "S1", "x": 20 + (i % 90) * 4, "y": 20 + (i / 90) * 4, "text": format!("T{i}") });
    // The report pages follow every command run alone: an analysis each.
    let n = s.analyses;
    for i in 0..3 {
        run(&mut s, "add_text", text(i)).unwrap();
    }
    assert!(s.analyses - n >= 3);
    let before = s.project().unwrap().clone();
    let n = s.analyses;
    let steps_of_batch: Vec<Value> = (0..1000).map(|i| json!({ "command": "add_text", "args": text(i + 3) })).collect();
    let done = run(&mut s, "batch", json!({ "steps": steps_of_batch })).unwrap();
    assert_eq!(s.analyses - n, 1, "a batch analyses once");
    assert_eq!(done["steps"], 1000);
    let after = s.project().unwrap().clone();
    assert_eq!(after.pages.iter().find(|p| p.name == "S1").unwrap().texts.len(), 1003);
    run(&mut s, "undo", json!({})).unwrap();
    assert!(*s.project().unwrap() == before, "one undo takes the batch back");
    run(&mut s, "redo", json!({})).unwrap();
    assert!(*s.project().unwrap() == after, "one redo brings it again");
}

#[test]
fn a_batch_with_a_failing_command_changes_nothing_and_names_it() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    run(&mut s, "add_page", json!({ "name": "S1" })).unwrap();
    let (before, can_undo) = (s.project().unwrap().clone(), s.can_undo());
    let steps = json!([
        { "command": "add_text", "args": { "page": "S1", "x": 20, "y": 20, "text": "a" } },
        { "command": "set_page", "args": { "page": "S1", "description": "Power" } },
        { "command": "add_text", "args": { "page": "S9", "x": 20, "y": 20, "text": "b" } },
    ]);
    let e = run(&mut s, "batch", json!({ "steps": steps })).unwrap_err();
    assert!(e.contains("Step 2 ") && e.contains("add_text"), "{e}");
    assert!(*s.project().unwrap() == before);
    assert_eq!((s.can_undo(), s.can_redo()), (can_undo, false));
}

#[test]
fn a_project_from_before_iso_text_heights_names_the_command_that_takes_its_sizes_over() {
    let dir = temp_dir("project-text-heights");
    let file = dir.join("p.oec");
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Plant", "path": file.to_str().unwrap() })).unwrap();
    let opened = run(&mut s, "open_project", json!({ "path": file.to_str().unwrap() })).unwrap();
    assert!(opened.get("text_heights").is_none(), "a new project is marked: {opened}");
    let old = dir.join("old.oec");
    std::fs::write(&old, r#"{ "format": 8, "info": { "name": "Old" }, "pages": [{ "id": 1, "name": "1", "texts": [{ "id": 2, "text": "A", "size": 2.0 }] }], "next_id": 3 }"#).unwrap();
    let opened = run(&mut s, "open_project", json!({ "path": old.to_str().unwrap() })).unwrap();
    assert!(opened["text_heights"].as_str().unwrap().contains("upgrade_text_heights"), "{opened}");
    run(&mut s, "upgrade_text_heights", json!({ "mode": "scale" })).unwrap();
    let size = s.project().unwrap().pages[0].texts[0].size;
    assert!((size - 1.795).abs() < 1e-4, "{size}");
    assert!(openecraft_core::text_sizes::is_iso(s.project().unwrap()));
}

#[test]
fn a_dry_run_batch_answers_with_the_changes_and_changes_nothing() {
    let dir = temp_dir("project-dry-batch");
    let mut s = session();
    let manifest = dir.join("plant").join("plant.oecproj");
    run(&mut s, "new_project", json!({ "demo": true, "path": manifest.to_str().unwrap() })).unwrap();
    let page = s.project().unwrap().pages.iter().find(|p| p.kind == openecraft_core::model::PageKind::Schematic).unwrap().name.clone();
    let (before, state, files) = (s.project().unwrap().clone(), s.state(), folder_bytes(&dir.join("plant")));
    let steps = json!([
        { "command": "add_text", "args": { "page": page, "x": 20, "y": 20, "text": "dry" } },
        { "command": "set_page", "args": { "page": page, "description": "Dry run" } },
    ]);
    let out = run(&mut s, "batch", json!({ "steps": steps, "dry_run": true })).unwrap();
    assert_eq!((out["dry_run"].clone(), out["steps"].clone()), (json!(true), json!(2)), "{out}");
    assert!(*s.project().unwrap() == before, "the project stays");
    assert_eq!(s.state(), state, "the history stays");
    assert_eq!(folder_bytes(&dir.join("plant")), files, "the folder stays");
    assert_eq!(run(&mut s, "project_info", json!({})).unwrap()["unsaved"], false);
    let changes = out["changes"]["changes"].as_array().unwrap();
    assert!(changes.iter().any(|c| c["kind"] == "added" && c["object"] == "Text"), "{out}");
    assert!(changes.iter().any(|c| c["kind"] == "changed" && c["object"] == "Page" && c["new"] == "Dry run"), "{out}");
    // The same steps without dry_run make exactly these changes.
    run(&mut s, "batch", json!({ "steps": steps })).unwrap();
    assert_eq!(openecraft_api::output::changes_json(&before, s.project().unwrap()), out["changes"]);
}

#[test]
fn a_file_of_a_plm_system_is_imported_into_the_open_project_as_one_step() {
    let dir = temp_dir("project-import-plm");
    let mut s = session();
    run(&mut s, "new_project", json!({ "name": "Demo", "demo": true })).unwrap();
    run(&mut s, "integration_export", json!({ "connector": "plm" })).unwrap();
    let part = s.project().unwrap().parts[0].number.clone();
    let write = |name: &str, content: &str| {
        let file = dir.join(name);
        std::fs::write(&file, content).unwrap();
        file.to_str().unwrap().to_string()
    };
    let path = write("bom.json", &json!([{ "part_number": part, "item_id": "ITEM-1", "revision": "B" }, { "part_number": "NOT-HERE", "item_id": "ITEM-2" }]).to_string());

    // Several connectors read JSON: none is guessed, all are named.
    let e = refused(&mut s, "import_into", json!({ "path": path }));
    assert!(e.contains("plm") && e.contains("pdm") && !e.contains("device_list"), "{e}");
    let tool = run(&mut s, "integration_import", json!({ "connector": "plm", "path": path })).unwrap();
    let (before, steps) = (s.project().unwrap().clone(), s.steps().len());
    let dry = run(&mut s, "import_into", json!({ "path": path, "merger": "plm" })).unwrap();
    assert_eq!(dry["rows"], tool["rows"], "the changes of the import tool");
    assert_eq!((&dry["changed"], &dry["ambiguous"], &dry["applied"]), (&json!(1), &json!(1), &json!(false)));
    assert!(*s.project().unwrap() == before && s.steps().len() == steps, "a dry run changes nothing, the baseline neither");
    let args = json!({ "path": path, "merger": "plm", "options": "date=2026-12-23", "dry_run": false });
    let done = one_step(&mut s, "import_into", args.clone(), "import_into");
    assert_eq!(done["applied"], true);
    let integ = &s.project().unwrap().integration;
    assert_eq!((integ.items[&part].item_id.as_str(), integ.items[&part].revision.as_str()), ("ITEM-1", "B"));
    assert_eq!((integ.log.last().unwrap().connector.as_str(), integ.log.last().unwrap().date.as_str(), integ.log.last().unwrap().count), ("plm", "2026-12-23", 2));
    assert_eq!(run(&mut s, "import_into", args.clone()).unwrap()["applied"], false, "imported again it changes nothing");

    // Changed here since: the value stays unless it is overwritten.
    let newer = write("newer.json", &json!([{ "part_number": part, "revision": "D" }]).to_string());
    run(&mut s, "integration_export", json!({ "connector": "plm" })).unwrap();
    let mine = write("mine.csv", &format!("part_number;revision\n{part};C\n"));
    crate::tools::edit_copy(&mut s, "test", |prj| {
        prj.integration.items.get_mut(&part).unwrap().revision = "C".into();
        Ok(())
    })
    .unwrap();
    let steps = s.steps().len();
    let kept = run(&mut s, "import_into", json!({ "path": newer, "merger": "plm", "dry_run": false })).unwrap();
    assert_eq!((&kept["conflicts"], &kept["applied"]), (&json!(1), &json!(false)));
    assert_eq!(s.steps().len(), steps);
    let taken = one_step(&mut s, "import_into", json!({ "path": newer, "merger": "plm", "overwrite": true, "dry_run": false }), "import_into");
    assert_eq!(taken["applied"], true);
    assert_eq!(s.project().unwrap().integration.items[&part].revision, "D");

    // A CSV file is a device list unless an import is named.
    assert!(refused(&mut s, "import_into", json!({ "path": mine })).contains("tag"));
    assert_eq!(run(&mut s, "import_into", json!({ "path": mine, "merger": "plm" })).unwrap()["changed"], 1);
    assert!(refused(&mut s, "import_into", json!({ "path": mine, "merger": "plm", "scheme": "ERP" })).contains("no import scheme"));
    // Damaged files say so, a plugin switched off imports nothing.
    let damaged = write("damaged.json", "[{ \"part_number\": ");
    refused(&mut s, "import_into", json!({ "path": damaged, "merger": "plm" }));
    let document = write("broken.FCStd", "PK Document.xml");
    refused(&mut s, "import_into", json!({ "path": document }));
    s.plugins.set_enabled("integration", false);
    assert!(refused(&mut s, "import_into", json!({ "path": path, "merger": "plm" })).contains("plm"));
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn undo_with_rest_takes_back_what_another_user_did_not_change_since() {
    let index = temp_dir("project-undo-rest").join("demo.oecp");
    let path = index.to_str().unwrap();
    let mut s = session();
    s.replace(openecraft_core::sample::demo_project(), None);
    s.save(Some(path)).unwrap();
    let before = s.project().unwrap().pages[2].description.clone();
    s.edit("describe", |p| {
        p.pages[1].description = "Mine 1".into();
        p.pages[2].description = "Mine 2".into();
    })
    .unwrap();
    s.commit();
    s.save(None).unwrap();
    // A colleague's change arrives while the project is open (git pull); the next save takes it over.
    let mut theirs = session();
    theirs.open(path).unwrap();
    theirs.edit("describe", |p| p.pages[1].description = "Theirs".into()).unwrap();
    theirs.save(None).unwrap();
    s.edit("name", |p| p.info.name = "Mine".into()).unwrap();
    s.commit();
    s.save(None).unwrap();
    assert_eq!(run(&mut s, "undo", json!({})).unwrap()["undone"], true);
    let refused = run(&mut s, "undo", json!({})).unwrap_err();
    assert!(refused.contains("another program or user") && refused.contains("Undo the rest"), "{refused}");
    assert_eq!(s.project().unwrap().pages[2].description, "Mine 2");
    assert_eq!(run(&mut s, "undo", json!({ "rest": true })).unwrap()["undone"], true);
    let pages = &s.project().unwrap().pages;
    assert_eq!((pages[1].description.as_str(), &pages[2].description), ("Theirs", &before));
}

/// The demo project with a device list of two rows per page that does not follow the project, generated, and the empty
/// page S1; with `on`, out-of-date blocks are generated again after a batch.
fn with_device_list(on: bool) -> Session {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    run(&mut s, "add_page", json!({ "name": "S1" })).unwrap();
    run(&mut s, "set_report_scheme", json!({ "name": "Short", "kind": "device_list", "form": { "rows": 2 } })).unwrap();
    run(&mut s, "set_report_block", json!({ "name": "Devices", "kind": "device_list", "scheme": "Short", "per_group": false })).unwrap();
    if on {
        run(&mut s, "set_setting", json!({ "key": "regenerate_report_blocks", "value": "true" })).unwrap();
    }
    run(&mut s, "generate_report_blocks", json!({})).unwrap();
    s
}

/// Steps that add `n` coils to the page S1, named from -K900 + `from` on.
fn coils(from: usize, n: usize) -> Value {
    (from..from + n).map(|i| json!({ "command": "place_symbol", "args": { "page": "S1", "symbol": "coil", "x": 20 + i * 20, "y": 100, "tag": format!("-K{}", 900 + i) } })).collect()
}

/// Whether the device list is out of date, and its number of pages.
fn device_list(s: &mut Session) -> (bool, usize) {
    let block = run(s, "list_report_blocks", json!({})).unwrap()[0].clone();
    (block["out_of_date"].as_bool().unwrap(), block["pages"].as_array().unwrap().len())
}

#[test]
fn report_blocks_out_of_date_are_generated_again_after_a_batch_only_where_the_setting_asks_for_it() {
    let mut s = with_device_list(false);
    let (stale, pages) = device_list(&mut s);
    assert!(!stale);
    run(&mut s, "batch", json!({ "steps": coils(0, 4) })).unwrap();
    assert_eq!(device_list(&mut s), (true, pages), "off by default");

    let mut s = with_device_list(true);
    let before = s.project().unwrap().clone();
    run(&mut s, "batch", json!({ "steps": coils(0, 4) })).unwrap();
    assert_eq!(device_list(&mut s), (false, pages + 2));
    let after = s.project().unwrap().clone();
    run(&mut s, "undo", json!({})).unwrap();
    assert!(*s.project().unwrap() == before, "one undo takes the batch back with the pages");
    run(&mut s, "redo", json!({})).unwrap();
    assert!(*s.project().unwrap() == after, "one redo brings both again");

    // A command run alone is no batch; the next batch takes what it left, but not one that changes nothing.
    run(&mut s, "place_symbol", coils(4, 1)[0]["args"].clone()).unwrap();
    assert!(device_list(&mut s).0);
    run(&mut s, "batch", json!({ "steps": [{ "command": "list_report_blocks" }] })).unwrap();
    assert!(device_list(&mut s).0);
    run(&mut s, "batch", json!({ "steps": coils(5, 1) })).unwrap();
    assert_eq!(device_list(&mut s), (false, pages + 3));

    // A frozen block keeps its pages.
    run(&mut s, "set_report_block", json!({ "name": "Devices", "frozen": true })).unwrap();
    let held = s.project().unwrap().pages.iter().filter(|p| p.report.is_some()).cloned().collect::<Vec<_>>();
    run(&mut s, "batch", json!({ "steps": coils(6, 4) })).unwrap();
    assert!(s.project().unwrap().pages.iter().filter(|p| p.report.is_some()).eq(held.iter()));
}

#[test]
fn a_stored_script_and_a_program_are_batches_for_the_report_blocks() {
    let mut s = with_device_list(true);
    let pages = device_list(&mut s).1;
    run(&mut s, "define_script", json!({ "definition": { "name": "coils", "help": "Adds two coils", "steps": coils(0, 2) } })).unwrap();
    run(&mut s, "script_coils", json!({})).unwrap();
    assert_eq!(device_list(&mut s), (false, pages + 1));
    run(&mut s, "run_code", json!({ "code": "oec.place_symbol({ page: 'S1', symbol: 'coil', x: 200, y: 150, tag: '-K950' }); oec.place_symbol({ page: 'S1', symbol: 'coil', x: 220, y: 150, tag: '-K951' });" })).unwrap();
    assert_eq!(device_list(&mut s), (false, pages + 2));
}

#[test]
fn an_unattended_run_generates_the_report_blocks_of_each_project_once_more() {
    let dir = temp_dir("project-run-reports");
    let file = dir.join("p.oec").display().to_string();
    let mut s = with_device_list(true);
    let pages = device_list(&mut s).1;
    run(&mut s, "save_project", json!({ "path": file })).unwrap();
    // Commands of their own, no `batch` among them.
    let done = run(&mut session(), "run_script", json!({ "files": file, "steps": coils(0, 2) })).unwrap();
    assert_eq!(done["results"][0]["ok"], true, "{done}");
    run(&mut s, "open_project", json!({ "path": file, "discard": true })).unwrap();
    assert_eq!(device_list(&mut s), (false, pages + 1));
}

/// Runs a batch of `steps`; gives the warnings of its answer.
fn batch_warnings(s: &mut Session, steps: Value) -> Vec<String> {
    let done = run(s, "batch", json!({ "steps": steps })).unwrap();
    done["warning"].as_str().map(|w| w.lines().map(String::from).collect()).unwrap_or_default()
}

#[test]
fn a_locked_report_page_is_named_after_the_first_batch_only() {
    let mut s = with_device_list(true);
    // A person's: no program unlocks a released page.
    let lock = |s: &mut Session, locked: bool| {
        let origin = std::mem::replace(&mut s.origin, openecraft_core::engine::Origin::Editor);
        s.edit_typed("lock_page", |p| {
            let mut next = p.clone();
            next.pages.iter_mut().filter(|p| p.report.is_some()).for_each(|p| p.locked = locked);
            Ok((next, ()))
        })
        .unwrap();
        s.origin = origin;
    };
    lock(&mut s, true);
    for (from, named) in [(0, 1), (4, 0)] {
        let warnings = batch_warnings(&mut s, coils(from, 4));
        assert_eq!(warnings.iter().filter(|w| w.contains("Devices")).count(), named, "{warnings:?}");
        assert!(device_list(&mut s).0, "it stays out of date");
    }
    // Generated once more, the same reason is news again.
    lock(&mut s, false);
    assert_eq!(batch_warnings(&mut s, coils(8, 1)), Vec::<String>::new());
    assert!(!device_list(&mut s).0);
    lock(&mut s, true);
    assert_eq!(batch_warnings(&mut s, coils(9, 4)).len(), 1);
}

#[test]
fn report_pages_deleted_in_a_batch_come_back_and_a_block_never_generated_gets_its_pages() {
    let mut s = with_device_list(true);
    let pages = device_list(&mut s).1;
    let last = s.project().unwrap().pages.iter().rfind(|p| p.report.is_some()).unwrap().name.clone();
    run(&mut s, "batch", json!({ "steps": [{ "command": "delete_page", "args": { "page": last } }, { "command": "set_report_block", "args": { "name": "New", "kind": "device_list", "per_group": false } }] })).unwrap();
    assert_eq!(device_list(&mut s), (false, pages));
    assert!(s.project().unwrap().pages.iter().any(|p| p.report.as_ref().is_some_and(|r| r.block == "New")));
}

/// Roadmap 4.11: new report pages need the right to edit the project; the batch that may only edit pages stands.
#[test]
fn a_batch_without_the_right_to_new_report_pages_names_the_block_once() {
    use openecraft_core::collab::{ProjectRight, Rights};
    let mut s = with_device_list(true);
    coils(0, 4).as_array().unwrap().iter().for_each(|c| _ = run(&mut s, "place_symbol", c["args"].clone()).unwrap());
    s.plugins.set_rights(Rights { project: Some([ProjectRight::View, ProjectRight::EditPages].into()), functions: None });
    for (text, named) in [("One", 1), ("Two", 0)] {
        let warnings = batch_warnings(&mut s, json!([{ "command": "set_page", "args": { "page": "S1", "description": text } }]));
        assert_eq!((warnings.len(), warnings.iter().filter(|w| w.contains("Devices")).count()), (named, named), "{warnings:?}");
        assert!(s.project().unwrap().pages.iter().any(|p| p.name == "S1" && p.description == text));
        assert!(device_list(&mut s).0, "it stays out of date");
    }
}

/// Adds the device -K950 once -K900 is there.
struct Adder;

impl openecraft_api::Plugin for Adder {
    fn info(&self) -> openecraft_api::Info {
        openecraft_api::Info { id: "adder".into(), name: openecraft_api::Text::Borrowed("Adder"), version: "1".into(), description: openecraft_api::Text::Borrowed("") }
    }

    fn register(&self, reg: &mut openecraft_api::Registry) -> Result<(), String> {
        reg.on_change_edit("add", Default::default(), |prj, _| {
            let has = |tag: &str| prj.pages.iter().any(|p| p.symbols.iter().any(|s| s.tag == tag));
            let batch = prj.pages.iter().any(|p| p.name == "S1") && has("-K900");
            Ok(if batch && !has("-K950") { vec![json!({ "command": "place_symbol", "args": { "page": "S1", "symbol": "coil", "x": 200, "y": 160, "tag": "-K950" } })] } else { Vec::new() })
        });
        Ok(())
    }
}

#[test]
fn report_blocks_are_up_to_date_after_the_answer_of_an_event_handler_to_a_batch() {
    let mut s = with_device_list(true);
    s.plugins.add(&Adder, openecraft_api::Origin::BuiltIn).unwrap();
    let answered = |s: &Session| s.project().unwrap().pages.iter().any(|p| p.symbols.iter().any(|y| y.tag == "-K950"));
    let list = |s: &Session| s.project().unwrap().pages.iter().filter(|p| p.report.is_some()).count();
    let (before, pages) = (s.project().unwrap().clone(), list(&s));
    run(&mut s, "batch", json!({ "steps": coils(0, 2) })).unwrap();
    assert!(answered(&s) && !device_list(&mut s).0);
    // Two undo steps: the answer with the pages that follow it, and the batch with its own. Not by the command `undo`,
    // which the handler would answer again.
    assert!(s.undo().unwrap());
    assert!(!answered(&s));
    assert_eq!(list(&s), pages + 1, "the list of the batch");
    assert!(s.undo().unwrap());
    assert!(*s.project().unwrap() == before);
}

#[test]
fn a_whole_eplan_symbol_library_is_imported_into_the_open_project() {
    let file = temp_dir("project-import-esl").join("lamps.esl");
    let symbol = |n: u32| format!(r#"<O20 A1="20/{n}" A241="LMP" A242="{n}"><O45 A1="45/{n}"><S48x823 A861="0" A862="0/4"/></O45></O20>"#);
    std::fs::write(&file, format!(r#"<EplanPxfRoot Name="LAMPS" Type="SymbolLibrary"><O46 A1="46/1">{}{}</O46></EplanPxfRoot>"#, symbol(5), symbol(6))).unwrap();
    let path = file.to_str().unwrap();
    let mut s = session();
    run(&mut s, "new_project", json!({})).unwrap();
    assert!(refused(&mut s, "import_eplan_symbols", json!({ "path": path })).contains("give the symbols to read"), "the tool still asks for the symbols");
    let done = run(&mut s, "import_into", json!({ "path": path, "dry_run": false })).unwrap();
    assert_eq!((&done["merger"], &done["added"], &done["applied"]), (&json!("eplan_symbols"), &json!(2), &json!(true)));
    assert_eq!(s.project().unwrap().symbols.len(), 2);
}

#[test]
fn an_eplan_project_gets_the_manufacturers_of_the_parts_database() {
    let dir = temp_dir("project-import-makers");
    let file = dir.join("plant.epj");
    std::fs::write(
        &file,
        r#"<?xml version="1.0" encoding="utf-8" ?>
<EplanPxfRoot Name="Plant" Type="Project">
 <O117 A1="117/1"><P11 P22001="ACME.K1" P22007="ACME"/></O117>
 <O4 A1="4/1" A47="1" A1101="1 1:1"><P11/></O4>
</EplanPxfRoot>"#,
    )
    .unwrap();
    let database = dir.join("parts.json");
    std::fs::write(&database, r#"{ "parts": [], "manufacturers": { "ACME": "Acme Controls" } }"#).unwrap();
    let mut s = session();
    let imported = |s: &mut Session| {
        run(s, "import_project", json!({ "path": file.to_str().unwrap(), "discard": true })).unwrap();
        s.project().unwrap().parts.iter().find(|p| p.number == "ACME.K1").unwrap().manufacturer.clone()
    };
    assert_eq!(imported(&mut s), "ACME");
    s.parts_database = Some(database);
    assert_eq!(imported(&mut s), "Acme Controls");
    // The list is no parameter of the user.
    let seen = run(&mut s, "import_project", json!({ "path": file.to_str().unwrap(), "inspect": true })).unwrap();
    assert_eq!(seen["parameters"], json!([]));
}
