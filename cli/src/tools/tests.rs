use super::*;
use crate::testing::session;
use serde_json::json;

fn args(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

#[test]
fn tool_and_parameter_names_are_unique_snake_case() {
    let snake = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    let mut names = std::collections::HashSet::new();
    let s = session();
    for tool in entries(&s) {
        assert!(snake(tool.name()), "{}", tool.name());
        assert!(names.insert(tool.name().to_string()), "duplicate tool {}", tool.name());
        assert!(!tool.help().is_empty());
        let mut params = std::collections::HashSet::new();
        for p in tool.params() {
            assert!(snake(&p.name), "{}.{}", tool.name(), p.name);
            assert!(params.insert(p.name.to_string()), "duplicate parameter {}.{}", tool.name(), p.name);
            assert!(!p.help.is_empty());
        }
    }
    assert!(names.len() > 150, "{}", names.len());
    // Built-in tools are the ones that need the session or the machine (files, parts
    // server, Autodesk Vault, undo, the registry of the plugins); everything else is a
    // plugin command.
    // 106: `new_project_id` writes the manifest of the project folder; 108:
    // `add_reference_drawing` and `reload_reference_drawings` read the linked files.
    // 111: the file tools (`fmt`, `show_file`, `find_device`) read the files of a project on
    // disk, which a plugin command never sees; 112: `set_setting_level` writes a settings
    // file of this computer; 113: `resolve_client_clash` reads the other side of a merge
    // from git and the record of this computer; 114: `copy_pages_from_project` reads
    // another project file; 115: `copy_project` reads and writes project files on disk;
    // 116: `check_files` reads the files of a project on disk too; 117: `reorganize_project`
    // rewrites the files of a project folder after copying it beside the folder; 118:
    // `import_into` reads a file on disk with the mergers of the plugins; 119:
    // `import_photometry` reads the LDT or IES file of a luminaire (its text goes to the
    // plugin command `set_part_photometry` otherwise); 120: `import_weather` reads the
    // weather file of a place (its text goes to the plugin command `set_weather` otherwise); 121:
    // `batch` runs plugin commands as one step of the session's undo history; 122 to 128: the
    // workspace tools read and write the workspace files of the editor, which belong to no
    // project; 129 and 130: `import_system_dictionary` and `system_dictionary` read and write
    // the system dictionary of this computer, which all projects share; 131: `plugin_pane`
    // reads the panes of the plugins, which are no commands; 132: `library_history` reads the history
    // segments of a project folder on disk; 133: `sync_library` reads another folder's library
    // files and history; 134: `check_parts` reads a parts folder or catalog file on disk. 131: `set_report_block`, `generate_report_blocks` and `set_report_scheme`
    // are commands of the plugin `report_blocks`. 132: `run_code` runs plugin commands from
    // a script as one step of the session's undo history, like `batch`. 133: `project_history`
    // reads the history segments of a project folder on disk; 134:
    // `export_symbol_file` writes a shipped symbol file into a folder of the source code (roadmap 3.32).
    // 135: `generate_from_specification_file` reads a specification sheet on disk (roadmap 6.9);
    // 136: `file_schemas` writes the schemas of the files of a project into a folder (roadmap 3.21).
    // 137: `apply_library_files` reads the library files of a project folder on disk (roadmap 3.5);
    // 138: `open_shared_project` asks the project server for a project and the rights on it (roadmap 4.11).
    // 139: `setup_git` writes the git settings of a project folder's repository (roadmap 3.12);
    // 140 to 145: the branch tools read and write `branches/` of a project folder and switch the session's project (roadmap 3.12);
    // 146: `fold_journal` asks the program that hosts a project folder to fold (roadmap 3.26);
    // 147: `replay_conflicts` reads the conflicts of the replay that opening the project folder kept in the session;
    // 148: `take_replayed` takes the journal's values of those conflicts.
    // 149: `clean_history` drops old segments of the history of a project folder on disk (roadmap 3.15);
    // 150 to 152: `share_requests`, `share_approve` and `share_deny` answer the computers that ask to
    // join the project folder this server hosts (roadmap 3.26);
    // 153: `share_confirm_host` confirms a host of a share the keys met warn of (roadmap 3.26);
    // 154 to 157: the tools that install, list, update and remove external plugins in a folder of this computer (roadmap 2.51).
    // 158 and 159: the tools that make a key and sign a plugin with it, files of this computer too (roadmap 2.52);
    // 160: `plugin_trust` keeps the answer of the user for a plugin on this computer (roadmap 2.52);
    // 161: `repair_project` repairs the files of a project folder from its backup on disk (roadmap 3.17);
    // 162: `merge_check` reads both sides of a merge from git and the project folder on disk (roadmap 3.31);
    // 163: `changed_pages` reads another state of a project folder from git (roadmap 3.17);
    // 164: `merge_renumber` reads the sides of a merge from git and the merged files on disk (roadmap 3.31);
    // 165: `check_merged` reads the sides of the last merge from git (roadmap 3.31);
    // 166: `git_status` reads the repository of a project folder and its files on disk (roadmap 3.29);
    // 167: `branch_update` writes `branches/` of a project folder like the other branch tools (roadmap 2.39);
    // 168 and 169: `collect_referenced_files` reads the files links name from the disk, `export_collected_file` writes one (roadmap 3.23).
    // 170: `list_deletions` reads the history segments of a project folder on disk (roadmap 2.25).
    // 171: `title_block_to_file` writes a title block and its pictures as drawing files (#1754).
    // 172: `publish_library` writes library items into the folder of a master library (roadmap 3.8);
    // 173: `generate_macro_files` writes the generated macros of a macro project into a folder (roadmap 4.3);
    // 174: `rescue_project` reads the files of a project that cannot be opened and writes a copy (#2375).
    // 175: `set_macro_number` writes a macro library file, like the other tools of that file (roadmap 3.7).
    // 176: `skill` writes the agent skill set into a folder (roadmap 3.21).
    // 177: `move_macro_tree_entry` writes a macro library file too (roadmap 3.7).
    // 178: `restore_archive` unpacks an archive into a folder on disk (roadmap F01.8).
    // 179: `import_monitored_parts` reads the list of monitored parts from a file of this computer (roadmap F04.13).
    // 180: `macro_from_drawing` reads a drawing from a file and writes a macro library file (roadmap F12.1).
    assert!(all().count() <= 180, "the project commands are plugin commands: {}", all().count());
}

#[test]
fn schema_lists_types_and_required_parameters() {
    let session = session();
    let s = params::schema(lookup(&session, "add_wire").unwrap().params());
    assert_eq!(s["type"], "object");
    assert_eq!(s["additionalProperties"], false);
    assert_eq!(s["required"], json!(["page", "points"]));
    assert_eq!(s["properties"]["page"]["type"], "string");
    assert_eq!(s["properties"]["points"]["items"]["maxItems"], 2);
    assert!(s["properties"]["points"]["description"].is_string());
}

#[test]
fn call_checks_the_parameters() {
    let mut s = session();
    let tool = find("open_project").unwrap();
    assert_eq!(call(&mut s, tool, &args(json!({}))).unwrap_err(), "Missing parameter: path (string)");
    assert_eq!(call(&mut s, tool, &args(json!({ "path": 3 }))).unwrap_err(), "Parameter path must be string (got number)");
    assert_eq!(call(&mut s, tool, &args(json!({ "path": "a", "x": 1 }))).unwrap_err(), "Unknown parameter: x (known: path, discard, upgrade)");
    let list_pages = lookup(&s, "list_pages").unwrap();
    assert!(matches!(list_pages, Entry::Plugin(_)), "project operations are plugin commands");
    let err = call(&mut s, list_pages, &Map::new()).unwrap_err();
    assert!(err.starts_with("No project is open"), "{err}");
}

/// Plugin commands that read only shipped data run before a project is open.
#[test]
fn library_commands_run_without_a_project() {
    let mut s = session();
    assert!(s.project().is_err());
    for name in ["list_numbering_schemes", "library_items"] {
        assert!(!lookup(&s, name).unwrap().needs_project(), "{name}");
    }
    let (items, schemes) = (lookup(&s, "library_items").unwrap(), lookup(&s, "list_numbering_schemes").unwrap());
    let found = call(&mut s, items, &args(json!({ "kind": "symbol", "prefix": "1.10" }))).unwrap();
    assert!(found["count"].as_u64().unwrap() > 0);
    assert!(call(&mut s, schemes, &Map::new()).unwrap()["schemes"].is_array());
    assert!(s.project().is_err(), "no project was opened");
    assert!(help(lookup(&s, "library_items").unwrap()).lines().next().is_some_and(|l| !l.contains("--project")));
}

#[test]
fn command_line_values_follow_the_parameter_type() {
    let pair = |n: &str, v: Option<&str>| (n.to_string(), v.map(String::from));
    let s = session();
    let place = lookup(&s, "place_symbol").unwrap();
    let map = from_cli(place.clone(), None, &[pair("x", Some("12.5")), pair("rotation", Some("90")), pair("mirror", None), pair("tag", Some("-K1"))]).unwrap();
    assert_eq!(Value::Object(map), json!({ "x": 12.5, "rotation": 90, "mirror": true, "tag": "-K1" }));
    assert!(from_cli(place.clone(), None, &[pair("x", Some("left"))]).is_err());
    assert!(from_cli(place.clone(), None, &[pair("tag", None)]).is_err());
    assert!(from_cli(place, None, &[pair("colour", Some("red"))]).is_err());

    let del = lookup(&s, "delete_items").unwrap();
    assert_eq!(from_cli(del.clone(), None, &[pair("ids", Some("3, 4,5"))]).unwrap()["ids"], json!([3, 4, 5]));
    assert_eq!(from_cli(del, None, &[pair("ids", Some("[6]"))]).unwrap()["ids"], json!([6]));

    let wire = lookup(&s, "add_wire").unwrap();
    assert_eq!(from_cli(wire.clone(), None, &[pair("points", Some("0,0 8,-4"))]).unwrap()["points"], json!([[0.0, 0.0], [8.0, -4.0]]));
    let map = from_cli(wire.clone(), Some(r#"{"page": "1", "points": [[0, 0], [4, 0]]}"#), &[pair("page", Some("2"))]).unwrap();
    assert_eq!(map["page"], "2", "--name overrides --json");
    assert!(from_cli(wire, Some("[1]"), &[]).is_err());
}

#[test]
fn help_shows_all_parameters() {
    let s = session();
    let connect = lookup(&s, "connect").unwrap();
    let text = help(connect.clone());
    assert!(text.starts_with("openecraft-cli connect --project <file>"));
    for p in connect.params() {
        assert!(text.contains(&format!("--{}", p.name)));
    }
    assert!(text.contains("(optional)"));
}

#[test]
fn tidy_removes_the_noise_of_f32_numbers() {
    let mut v = json!({ "length": 41.8f32 as f64, "list": [0.1f32 as f64, 2], "exact": 0.1, "count": 3 });
    tidy(&mut v);
    assert_eq!(v, json!({ "length": 41.8, "list": [0.1, 2], "exact": 0.1, "count": 3 }));
    assert_eq!(serde_json::to_string(&v["length"]).unwrap(), "41.8");
}

#[test]
fn devices_moved_by_a_command_follow_structure_boxes() {
    let mut s = crate::testing::new_session();
    let run = |s: &mut Session, tool: &str, v: Value| crate::testing::run(s, tool, v);
    run(&mut s, "set_page", json!({ "page": "1", "function": "SYS", "location": "CAB1" })).unwrap();
    let k1 = run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 40, "y": 40 })).unwrap();
    let k2 = run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 60, "y": 40 })).unwrap();
    run(&mut s, "add_structure_box", json!({ "page": "1", "x1": 100, "y1": 100, "x2": 200, "y2": 200, "location": "FIELD" })).unwrap();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 120, "y": 120, "tag": "=SYS+FIELD-K2" })).unwrap();
    // Moved in: the device takes the location of the box.
    let moved = run(&mut s, "update_symbol", json!({ "page": "1", "id": k1["id"], "x": 140, "y": 140 })).unwrap();
    assert!(moved.get("structure_kept").is_none(), "{moved}");
    assert!(s.project().unwrap().all_tags().contains(&"=SYS+FIELD-K1".to_string()));
    // The tag exists in the box already: kept and reported.
    let kept = run(&mut s, "update_symbol", json!({ "page": "1", "id": k2["id"], "x": 160, "y": 160 })).unwrap();
    assert!(kept["structure_kept"][0].as_str().unwrap().contains("=SYS+FIELD-K2"), "{kept}");
    assert!(s.project().unwrap().all_tags().contains(&"=SYS+CAB1-K2".to_string()));
    // Undo takes back the move and the new tag in one step.
    run(&mut s, "undo", json!({})).unwrap();
    run(&mut s, "undo", json!({})).unwrap();
    assert!(s.project().unwrap().all_tags().contains(&"=SYS+CAB1-K1".to_string()));
}

#[test]
fn tools_that_only_read_are_tools_and_leave_the_project_as_it_is() {
    for name in READ.iter().chain(SERVER) {
        assert!(find(name).is_some(), "{name}");
    }
    let mut s = crate::testing::session();
    crate::testing::run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let before = serde_json::to_value(s.project().unwrap()).unwrap();
    let mut ran = 0;
    for entry in entries(&s).into_iter().filter(|e| e.effect() == openecraft_api::Effect::Read && e.needs_project()) {
        let name = entry.name().to_string();
        if call(&mut s, entry, &Map::new()).is_ok() {
            ran += 1;
            assert!(serde_json::to_value(s.project().unwrap()).unwrap() == before, "{name} changes the project");
        }
    }
    assert!(ran > 40, "{ran}");
}

#[test]
fn a_page_of_add_page_is_one_named_step_and_a_tool_that_reads_makes_none() {
    use crate::testing::{new_session, one_step, refused, run};
    let mut s = new_session();
    let r = one_step(&mut s, "add_page", json!({ "name": "9", "description": "Added" }), "add_page");
    assert_eq!(r["name"], "9");
    refused(&mut s, "add_page", json!({ "kind": "nonsense" }));
    refused(&mut s, "add_page", json!({ "frame": "No such frame" }));
    let steps = s.steps();
    run(&mut s, "check", json!({})).unwrap();
    run(&mut s, "report", json!({ "kind": "device_list" })).unwrap();
    assert_eq!(s.steps(), steps, "tools that only read make no step");
}

#[test]
fn pages_a_report_block_follows_a_command_with_are_in_its_undo_step() {
    use crate::testing::run;
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    run(&mut s, "set_report_scheme", json!({ "name": "Short", "kind": "device_list", "form": { "rows": 2 } })).unwrap();
    run(&mut s, "set_report_block", json!({ "name": "Devices", "kind": "device_list", "scheme": "Short", "per_group": false })).unwrap();
    run(&mut s, "generate_report_blocks", json!({})).unwrap();
    run(&mut s, "add_page", json!({ "name": "S1" })).unwrap();
    let first = run(&mut s, "list_report_blocks", json!({})).unwrap()[0]["pages"][0].clone();
    run(&mut s, "set_report_page", json!({ "page": first, "follow": true })).unwrap();
    let pages = |s: &Session| s.project().unwrap().pages.len();
    // Two rows a page: one of two new devices starts a page.
    let mut followed = false;
    for y in [100, 140] {
        let (before, n) = (s.project().unwrap().clone(), pages(&s));
        run(&mut s, "place_symbol", json!({ "page": "S1", "symbol": "coil", "x": 100, "y": y })).unwrap();
        if pages(&s) > n {
            followed = true;
            let after = s.project().unwrap().clone();
            run(&mut s, "undo", json!({})).unwrap();
            assert!(*s.project().unwrap() == before, "one undo takes back the device and the page");
            run(&mut s, "redo", json!({})).unwrap();
            assert!(*s.project().unwrap() == after);
            break;
        }
    }
    assert!(followed, "the block got a page");
}

#[test]
fn the_pages_of_a_report_block_follow_a_change_of_the_standards() {
    use crate::testing::run;
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    run(&mut s, "set_report_scheme", json!({ "name": "Short", "kind": "device_list", "form": { "rows": 20 } })).unwrap();
    let block = json!({ "name": "Devices", "kind": "device_list", "scheme": "Short", "per_group": false });
    run(&mut s, "set_report_block", block).unwrap();
    run(&mut s, "generate_report_blocks", json!({})).unwrap();
    let pages = |s: &mut Session| run(s, "list_report_blocks", json!({})).unwrap()[0]["pages"].as_array().unwrap().clone();
    let first = pages(&mut s)[0].clone();
    run(&mut s, "set_report_page", json!({ "page": first, "follow": true })).unwrap();
    let general = pages(&mut s).len();
    // ACME has the scheme with two rows a page.
    run(&mut s, "set_standards", json!({ "order": "acme" })).unwrap();
    run(&mut s, "copy_library_item", json!({ "kind": "report_scheme", "key": "device_list/Short", "standard": "acme" })).unwrap();
    run(&mut s, "set_standards", json!({ "order": "general" })).unwrap();
    run(&mut s, "set_report_scheme", json!({ "name": "Short", "kind": "device_list", "form": { "rows": 2 } })).unwrap();
    let short = pages(&mut s).len();
    assert!(short > general, "{short} pages of two rows, {general} before");
    let before = s.project().unwrap().clone();
    let changed = run(&mut s, "set_standards", json!({ "order": "acme" })).unwrap()["changed"].clone();
    assert_eq!((changed[0]["key"].clone(), changed[0]["report_blocks"].clone()), (json!("device_list/Short"), json!(["Devices"])));
    assert_eq!(pages(&mut s).len(), general, "the block is made again with the form of ACME");
    run(&mut s, "undo", json!({})).unwrap();
    assert!(*s.project().unwrap() == before, "one undo takes back the list and the pages");
}

#[test]
fn a_definition_only_a_standard_has_is_a_report_of_the_command_line_and_mcp() {
    use crate::testing::run;
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let def = json!({ "name": "acme_pages", "title": "Pages of ACME", "root": "page", "columns": [{ "header": "Page", "format": "page.name" }] });
    run(&mut s, "define_report", json!({ "definition": def.to_string() })).unwrap();
    run(&mut s, "set_standards", json!({ "order": "acme" })).unwrap();
    run(&mut s, "copy_library_item", json!({ "kind": "report_definition", "key": "acme_pages", "standard": "acme" })).unwrap();
    // General's copy goes: pinned to General for that, since a standard shadows it.
    assert!(run(&mut s, "delete_report", json!({ "name": "acme_pages" })).unwrap_err().contains("acme"));
    run(&mut s, "pin_library_item", json!({ "kind": "report_definition", "key": "acme_pages", "standard": "general" })).unwrap();
    run(&mut s, "delete_report", json!({ "name": "acme_pages" })).unwrap();
    assert!(s.project().unwrap().forms.report_defs.is_empty() && s.project().unwrap().standards.pins.is_empty());
    assert!(run(&mut s, "list_reports", json!({})).unwrap().to_string().contains("acme_pages"));
    let table = run(&mut s, "report", json!({ "kind": "acme_pages" })).unwrap();
    assert!(table.to_string().contains("Page"), "{table}");
    run(&mut s, "set_standards", json!({ "order": "general" })).unwrap();
    assert!(run(&mut s, "report", json!({ "kind": "acme_pages" })).is_err());
}

#[test]
fn report_blocks_that_still_fit_their_rows_cost_a_command_no_copy_of_the_project() {
    use crate::testing::run;
    use openecraft_core::engine::stats;
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    run(&mut s, "set_report_block", json!({ "name": "Devices", "kind": "device_list", "per_group": false })).unwrap();
    run(&mut s, "generate_report_blocks", json!({})).unwrap();
    let first = run(&mut s, "list_report_blocks", json!({})).unwrap()[0]["pages"][0].clone();
    run(&mut s, "set_report_page", json!({ "page": first, "follow": true })).unwrap();
    let pg = s.project().unwrap().pages.iter().find(|pg| !pg.symbols.is_empty()).unwrap();
    let (page, sym, pages) = (pg.name.clone(), pg.symbols[0].id, s.project().unwrap().pages.len());
    stats::reset();
    run(&mut s, "move_items", json!({ "page": page, "ids": [sym], "dx": 5.0, "dy": 0.0 })).unwrap();
    assert_eq!(stats::counts().projects_cloned, 0, "the block fits: nothing to copy");
    assert_eq!(s.project().unwrap().pages.len(), pages);
}

#[test]
fn a_typed_edit_that_fails_or_changes_nothing_changes_nothing() {
    let mut s = crate::testing::new_session();
    let (before, steps) = (s.project().unwrap().clone(), s.steps());
    let r: Result<(), String> = edit_copy(&mut s, "import_plot_styles", |prj| {
        prj.wire_colors = !prj.wire_colors;
        prj.check_settings.disabled.push("cables".into());
        Err("refused".into())
    });
    assert_eq!(r, Err("refused".to_string()));
    assert!(*s.project().unwrap() == before, "the copy is dropped");
    assert_eq!(s.steps(), steps, "a failure records no step");
    edit_copy(&mut s, "import_plot_styles", |_| Ok(())).unwrap();
    assert_eq!(s.steps(), steps, "no change, no step");
}

#[test]
fn the_editor_offers_every_tool_or_says_why_not() {
    use openecraft_assistant::host::{editor_tools, elsewhere, HEADLESS_ONLY};
    let s = session();
    let editor: Vec<String> = editor_tools(&s.plugins).into_iter().map(|t| t.name).collect();
    for name in names() {
        let offered = editor.iter().any(|n| n == name);
        let why = elsewhere(HEADLESS_ONLY, name);
        assert!(offered != why.is_some(), "{name}: the editor's MCP server offers it or HEADLESS_ONLY says why not, not both");
    }
    for (name, _) in HEADLESS_ONLY {
        assert!(name.ends_with('*') || find(name).is_some(), "{name} is no tool of the headless server");
    }
}

/// The agent skill set (`skill/`, roadmap 3.21): every kind of file the skill lists has a
/// context file, and every command a context file names under `## Commands` exists.
#[test]
fn the_skill_names_only_commands_that_exist() {
    let skill = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../skill");
    let read = |p: &std::path::Path| std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display())).replace("\r\n", "\n");
    let main = read(&skill.join("SKILL.md"));
    let linked: Vec<&str> = main.split("](files/").skip(1).map(|rest| rest.split(')').next().unwrap()).collect();
    let mut files: Vec<String> = std::fs::read_dir(skill.join("files")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    files.sort();
    let mut listed: Vec<String> = linked.iter().map(|s| s.to_string()).collect();
    listed.sort();
    listed.dedup();
    assert_eq!(listed, files, "the table of SKILL.md lists every context file");
    let s = session();
    let mut named = 0;
    for (name, text) in std::iter::once(("SKILL.md".to_string(), main.clone())).chain(files.iter().map(|f| (f.clone(), read(&skill.join("files").join(f))))) {
        let section = text.split("\n## Commands\n").nth(1).unwrap_or_else(|| panic!("{name} has no section ## Commands"));
        let commands: Vec<&str> = section.lines().filter_map(|l| l.strip_prefix("- `")).map(|l| l.split('`').next().unwrap()).collect();
        assert!(!commands.is_empty(), "{name} names no command");
        for command in commands {
            assert!(lookup(&s, command).is_some(), "{name} names the command {command}, which does not exist");
            named += 1;
        }
    }
    assert!(named > 20, "{named}");
}

/// The schemas of the skill (`skill/schemas/`, roadmap 3.21 PR 2) are those `file_schemas` writes:
/// one per kind of file, learnt from the demo and the example projects. After a change of the
/// files or the examples: `cargo run -p openecraft-cli -- file_schemas --path skill/schemas`.
#[test]
fn the_skill_has_the_schema_of_every_kind_of_file() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../skill/schemas");
    let generated = super::files::schemas(&openecraft_core::model::Project::default()).unwrap();
    let mut committed: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    committed.sort();
    let mut named: Vec<String> = generated.keys().map(|kind| format!("{kind}.schema.json")).collect();
    named.sort();
    assert_eq!(committed, named, "skill/schemas/ holds one file per kind of file: run file_schemas --path skill/schemas");
    for (kind, text) in &generated {
        let file = std::fs::read_to_string(dir.join(format!("{kind}.schema.json"))).unwrap().replace("\r\n", "\n");
        assert!(&file == text, "skill/schemas/{kind}.schema.json differs from the generated one: run file_schemas --path skill/schemas");
    }
    assert!(generated["page"].contains("\"properties\""), "the pages of the examples are learnt");
}

/// Every tool of the command line and the MCP server that writes something, by why the sign-offs (`openecraft_core::signoff`)
/// stay with a person there. A new one is put into its group; one that writes a project file or a setting by itself asks the
/// gate (the conventions test `every_place_of_a_program_that_writes_a_project_file_is_listed` finds the call).
#[test]
fn every_writing_tool_is_known_to_the_sign_offs() {
    const GROUPS: &[(&str, &[&str])] = &[
        ("changes the open project in a step, for which `Session::edit_typed` and the host ask the gate; a branch or values taken over too", &["add_document_page", "add_page", "add_reference_drawing", "add_title_block_image", "apply_library_files", "apply_structure_template", "assign_part", "batch", "branch_merge", "collect_referenced_files", "copy_pages_from_project", "extract_subproject", "generate_from_specification_file", "generate_pages", "generate_preplanning_pages", "import_aml", "import_check_scheme", "import_device_descriptions", "import_dictionary", "import_dwg", "import_dxf", "import_eplan_symbols", "import_floor_plan", "import_into", "import_kicad", "import_pdf_comments", "import_photometry", "import_plot_styles", "import_monitored_parts", "import_preplanning", "import_property_library", "import_settings", "import_weather", "insert_library_macro", "insert_subproject", "integration_import", "letter_schemes", "reload_reference_drawings", "run_code", "set_project_info", "sync_library", "table_import", "take_replayed", "title_block_from_file", "update_macro_boxes", "vault_sync_items"]),
        ("undoes or does again a step, asked by `signoff::moved`", &["undo", "redo"]),
        ("changes project files without a session: the project before and after goes to `signoff::settle_file`", &["batch_project_properties", "output_reports", "rescue_project"]),
        ("refused to AI agents, or for the name a person signs with", &["merge_project_file", "set_setting_level"]),
        ("runs other tools, each asked by itself, in a session that knows who runs them", &["run_script"]),
        ("opens, makes or saves a project as it is: its changes were asked when they were made. An agent writes it over no other project, nor over a file changed since (`Session::may_replace`)", &["branch_create", "branch_discard", "branch_switch", "branch_update", "import_project", "new_project", "new_project_id", "open_project", "open_shared_project", "save_project", "vault_download", "vault_open", "workspace_open"]),
        ("writes the project of a file again with the same content, in another form, place or numbering; an agent to a new file only, or in place", &["archive_project", "convert_project", "copy_project", "fmt", "fold_journal", "merge_renumber", "reorganize_project", "resolve_client_clash", "restore_archive"]),
        ("puts damaged files of a folder back from its own backup and history; an agent only those that come back as last saved", &["repair_project"]),
        ("writes files (`write_output`, never over those of a project) that are no project, or a template, which holds no release, signature or record", &["changed_pages", "clean_history", "delete_macro", "delete_project_template", "export", "export_check_scheme", "export_collected_file", "export_document", "export_property_library", "export_settings", "export_structure_template", "export_symbol_file", "file_schemas", "generate_macro_files", "import_system_dictionary", "index_projects", "integration_export", "macro_from_drawing", "move_macro_tree_entry", "report", "save_macro", "save_project_template", "search_projects", "set_macro_number", "skill", "system_dictionary", "table_get", "title_block_to_file"]),
        ("sends library items to the folder of a master library as they are in the project: their changes were asked when they were made, and no item holds a release, signature or accepted finding", &["publish_library"]),
        ("the parts server or the vault, no project", &["parts_access", "parts_attach", "parts_catalog_delete", "parts_catalog_save", "parts_check_updates", "parts_compact", "parts_company_forms", "parts_connect", "parts_delete", "parts_detach", "parts_export", "parts_favorites", "parts_file", "parts_grant", "parts_import", "parts_registration", "parts_rename", "parts_role", "parts_save", "parts_sign_in_access", "parts_sign_out_access", "parts_user_approve", "parts_user_delete", "parts_user_save", "vault_connect", "vault_upload"]),
        ("the plugins, windows, git set-up and shares of this computer", &["copy_workspace", "delete_workspace", "export_workspaces", "import_workspaces", "plugin_install", "plugin_key", "plugin_sign", "plugin_trust", "plugin_uninstall", "plugin_update", "plugins", "setup_git", "share_approve", "share_confirm_host", "share_deny", "share_requests", "workspace_save"]),
    ];
    let output = openecraft_api::output::TOOLS.iter().map(Entry::Output);
    let writing: std::collections::BTreeSet<String> = all().map(Entry::Tool).chain(output).filter(|e| e.effect() != openecraft_api::Effect::Read).map(|e| e.name().to_string()).collect();
    let mut listed: Vec<String> = GROUPS.iter().flat_map(|(_, names)| names.iter().map(|n| n.to_string())).collect();
    listed.sort();
    assert_eq!(listed, writing.into_iter().collect::<Vec<_>>(), "put the tool into the group that says how the sign-offs stay with a person there");
}
