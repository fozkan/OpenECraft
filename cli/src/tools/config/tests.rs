use super::*;
use crate::testing::*;
use openecraft_core::macros::from_page;
use openecraft_core::sample::demo_project;

#[test]
fn options_rules_and_generation() {
    let dir = temp_dir("config");
    let file = dir.join("macros.json");
    let mut lib = MacroLibrary::default();
    let demo = demo_project();
    let mut m = from_page(&demo.pages[1], "Motor");
    m.page_description = "Motor {LINE}".into();
    lib.upsert_variant(m, "");
    std::fs::write(&file, serde_json::to_string(&lib).unwrap()).unwrap();

    let mut s = new_session();
    run(&mut s, "set_option", json!({ "name": "LINE", "choices": "L1, L2", "value": "L2" })).unwrap();
    assert!(run(&mut s, "set_option", json!({ "name": "LINE", "value": "L9" })).unwrap_err().contains("not one of its choices"));
    let cfg = run(&mut s, "add_rule", json!({ "macro": "Motor", "condition": "LINE=L2" })).unwrap();
    assert_eq!(cfg["rules"][0]["number"], 1);
    let g = run(&mut s, "generate_pages", json!({ "macros": file.to_str().unwrap() })).unwrap();
    assert_eq!(g["pages"].as_array().unwrap().len(), 1);
    assert_eq!(s.project().unwrap().pages[1].description, "Motor L2");
    run(&mut s, "set_option", json!({ "name": "LINE", "value": "L1" })).unwrap();
    let g = run(&mut s, "generate_pages", json!({ "macros": file.to_str().unwrap() })).unwrap();
    assert_eq!((g["removed"].as_u64(), g["pages"].as_array().unwrap().len()), (Some(1), 0));
    run(&mut s, "delete_rule", json!({ "number": 1 })).unwrap();
    assert!(run(&mut s, "delete_rule", json!({ "number": 1 })).is_err());
    run(&mut s, "delete_option", json!({ "name": "LINE" })).unwrap();
    assert_eq!(run(&mut s, "get_configuration", json!({})).unwrap(), json!({ "options": [], "rules": [] }));
}

#[test]
fn preplanning_is_imported_from_csv_and_pages_generated() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let dir = temp_dir("preplanning");
    let csv = dir.join("plan.csv");
    std::fs::write(&csv, "Segment;Tag;Kind;Description;Power (kW);Voltage;Part;Macro\nPlant/Pumps;-M60;Motor;Pump 1;7,5;400 V;;Page one\nPlant/Pumps;-M61;Motor;Pump 2;5;400 V;;\n").unwrap();
    let r = run(&mut s, "import_preplanning", json!({ "path": csv.to_str().unwrap() })).unwrap();
    assert_eq!((r["segments_created"].as_u64(), r["devices_added"].as_u64()), (Some(2), Some(2)));
    let prj = s.project().unwrap();
    let mut m = openecraft_core::macros::from_page(&prj.pages[1], "Page one");
    m.kind = openecraft_core::macros::MacroKind::Page;
    let lib = dir.join("macros.json");
    std::fs::write(&lib, serde_json::to_string(&openecraft_core::macros::MacroLibrary { macros: vec![m], ..Default::default() }).unwrap()).unwrap();
    let g = run(&mut s, "generate_preplanning_pages", json!({ "macros": lib.to_str().unwrap(), "segment": "Plant/Pumps" })).unwrap();
    assert_eq!(g["pages"].as_array().unwrap().len(), 1);
    let (before, steps) = (s.project().unwrap().clone(), s.steps());
    assert!(run(&mut s, "generate_preplanning_pages", json!({ "macros": lib.to_str().unwrap(), "segment": "Nope" })).is_err());
    assert!(*s.project().unwrap() == before && s.steps() == steps, "a failure changes nothing and records no step");
}

#[test]
fn monitored_parts_are_imported_added_or_in_place_of_the_list() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let file = temp_dir("monitored").join("parts.csv");
    std::fs::write(&file, "Part;Allowed;Section;Description\nA.1;4;Paint shop;Drive\nA.2;;;\n").unwrap();
    let path = file.to_str().unwrap();
    assert_eq!(one_step(&mut s, "import_monitored_parts", json!({ "path": path })), json!({ "read": 2, "entries": 2 }));
    assert_eq!(run(&mut s, "import_monitored_parts", json!({ "path": path })).unwrap()["entries"], 4);
    assert_eq!(run(&mut s, "import_monitored_parts", json!({ "path": path, "replace": true })).unwrap()["entries"], 2);
    let listed = run(&mut s, "list_monitored_parts", json!({})).unwrap();
    assert_eq!((&listed["entries"][0]["section"], &listed["entries"][1]["allowed"]), (&json!("Paint shop"), &json!(1)));
}

#[test]
fn macro_boxes_are_updated_from_a_library_file() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let dir = temp_dir("macro-boxes");
    let m = s
        .edit("", |prj| {
            let sel: std::collections::BTreeSet<u64> = [prj.pages[1].symbols[0].id].into();
            let m = openecraft_core::macros::from_selection(&prj.pages[1], &sel, "One");
            openecraft_core::macro_boxes::place(prj, 1, &m, &Default::default(), openecraft_core::geom::p(200.0, 150.0)).unwrap();
            m
        })
        .unwrap();
    let mut changed = m.clone();
    changed.clip.texts.push(openecraft_core::model::TextItem { id: 1, text: "NEW".into(), size: 3.0, ..Default::default() });
    let lib = dir.join("macros.json");
    std::fs::write(&lib, serde_json::to_string(&MacroLibrary { macros: vec![changed], ..Default::default() }).unwrap()).unwrap();
    assert!(run(&mut s, "update_macro_boxes", json!({ "macros": lib.to_str().unwrap(), "name": "Two" })).is_err());
    let r = run(&mut s, "update_macro_boxes", json!({ "macros": lib.to_str().unwrap(), "name": "One" })).unwrap();
    assert_eq!((r["updated"].clone(), r["pages"].clone()), (json!(1), json!([s.project().unwrap().pages[1].name])));
    assert!(s.project().unwrap().pages[1].texts.iter().any(|t| t.text == "NEW"));
    // One only a standard of the project has is updated by its name too.
    s.edit("", |prj| {
        prj.standards.libraries.entry("acme".into()).or_default().component_class.push(m.clone().into());
        prj.standards.order = vec!["acme".into()];
    })
    .unwrap();
    std::fs::write(&lib, r#"{"macros": []}"#).unwrap();
    let r = run(&mut s, "update_macro_boxes", json!({ "macros": lib.to_str().unwrap(), "name": "One" })).unwrap();
    assert_eq!(r["updated"], json!(1));
}

#[test]
fn check_schemes_are_written_and_read() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    s.edit("", |p| { p.check_settings.disabled.push("cables".into()); }).unwrap();
    let file = temp_dir("check-scheme").join("scheme.json");
    run(&mut s, "export_check_scheme", json!({ "path": file.to_str().unwrap() })).unwrap();
    s.edit("", |p| { p.check_settings.disabled.clear(); }).unwrap();
    let r = run(&mut s, "import_check_scheme", json!({ "path": file.to_str().unwrap() })).unwrap();
    assert_eq!(r["disabled"], json!(["cables"]));
}

#[test]
fn settings_schemes_are_written_and_read() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let file = temp_dir("settings-scheme").join("settings.json");
    run(&mut s, "export_settings", json!({ "path": file.to_str().unwrap() })).unwrap();
    run(&mut s, "new_project", json!({ "discard": true })).unwrap();
    let r = run(&mut s, "import_settings", json!({ "path": file.to_str().unwrap() })).unwrap();
    assert_eq!(r["taken"].as_array().unwrap().len(), 11);
}

#[test]
fn plot_style_tables_are_read() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let file = temp_dir("plot-styles").join("table.stb");
    let body = "lineweight_table{\n 0=0.0\n}\nplot_style{\n 0{\n  name=\"Normal\"\n  color=-1006632961\n  screen=100\n  lineweight=0\n }\n}\n";
    std::fs::write(&file, format!("PIAFILEVERSION_2.0,STBVER1\n{body}")).unwrap();
    let r = run(&mut s, "import_plot_styles", json!({ "path": file.to_str().unwrap() })).unwrap();
    assert_eq!(r["styles"], 1);
    assert!(s.project().unwrap().plot_table.is_some());
    std::fs::write(&file, b"nothing").unwrap();
    let (before, steps) = (s.project().unwrap().clone(), s.steps());
    assert!(run(&mut s, "import_plot_styles", json!({ "path": file.to_str().unwrap() })).is_err());
    assert!(*s.project().unwrap() == before && s.steps() == steps, "a failure changes nothing and records no step");
}

#[test]
fn macros_are_saved_listed_inserted_and_deleted_in_a_library_file() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let file = temp_dir("save-macro").join("macros.json");
    let path = file.to_str().unwrap();
    let page = s.project().unwrap().pages[1].clone();
    let motor = page.symbols.iter().find(|x| x.tag == "-M1").unwrap().id;
    let saved = run(&mut s, "save_macro", json!({ "macros": path, "page": page.name, "ids": [motor], "name": "Motor", "category": "Motors", "version": "1.0", "reference": "D-17" })).unwrap();
    assert_eq!((saved["kind"].as_str(), saved["variant"].as_str(), saved["new_macro"].as_bool()), (Some("window"), Some("A"), Some(true)));
    let b = run(&mut s, "save_macro", json!({ "macros": path, "page": page.name, "ids": [motor, page.symbols[0].id], "name": "Motor", "variant": "B", "version": "1.1", "handle_x": 24, "handle_y": 32 })).unwrap();
    let held = MacroLibrary::from_json(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!((held.macros[0].clip.anchor, held.macros[0].variants[0].clip.anchor), (None, Some(openecraft_core::geom::p(24.0, 32.0))));
    // They are of the whole macro: what is not given stays.
    let listed = run(&mut s, "list_macros", json!({ "macros": path })).unwrap();
    assert!(listed.to_string().contains(r#""reference":"D-17""#) && listed.to_string().contains(r#""version":"1.1""#), "{listed}");
    assert_eq!((b["new_macro"].as_bool(), b["replaced"].as_bool()), (Some(false), Some(false)));
    run(&mut s, "save_macro", json!({ "macros": path, "page": page.name, "name": "Feeder" })).unwrap();
    let further = s.project().unwrap().pages[2].name.clone();
    let both = run(&mut s, "save_macro", json!({ "macros": path, "page": page.name, "pages": further, "name": "Both" })).unwrap();
    assert_eq!(both["kind"], "pages");
    let listed = run(&mut s, "list_macros", json!({ "macros": path })).unwrap();
    assert!(listed["macros"].as_array().unwrap().iter().any(|m| m["name"] == "Both" && m["pages"] == 2), "{listed}");
    run(&mut s, "delete_macro", json!({ "macros": path, "name": "Both" })).unwrap();
    assert!(run(&mut s, "save_macro", json!({ "macros": path, "page": page.name, "name": "Motor" })).unwrap_err().contains("Motor"));
    assert!(run(&mut s, "save_macro", json!({ "macros": path, "page": "nope", "name": "X" })).is_err());

    let set = |s: &mut Session, name: &str, number: &str| run(s, "set_macro_number", json!({ "macros": path, "name": name, "number": number }));
    assert_eq!(set(&mut s, "Motor", "1.10").unwrap()["number"], "1.10");
    assert!(set(&mut s, "Feeder", "1.10").unwrap_err().contains("1.10"));
    assert_eq!(set(&mut s, "Motor", "").unwrap()["number"], "Motors.Motor");
    run(&mut s, "save_macro", json!({ "macros": path, "page": page.name, "name": "Apart" })).unwrap();
    let moved = run(&mut s, "move_macro_tree_entry", json!({ "macros": path, "entry": "Feeder", "before": "Apart" })).unwrap();
    assert_eq!(moved["order"], json!(["Feeder", "Apart"]));
    assert!(run(&mut s, "move_macro_tree_entry", json!({ "macros": path, "entry": "Feeder", "after": "Motors.Motor" })).is_err(), "in another category");
    run(&mut s, "delete_macro", json!({ "macros": path, "name": "Apart" })).unwrap();
    let list = run(&mut s, "list_macros", json!({ "macros": path })).unwrap();
    let names: Vec<(&str, &str)> = list["macros"].as_array().unwrap().iter().map(|m| (m["name"].as_str().unwrap(), m["kind"].as_str().unwrap())).collect();
    assert_eq!(names, [("Feeder", "page"), ("Motor", "window")]);
    assert_eq!(list["macros"][1]["variants"], json!(["A", "B"]));
    let numbers: Vec<&str> = list["macros"].as_array().unwrap().iter().map(|m| m["number"].as_str().unwrap()).collect();
    assert_eq!(numbers, ["Feeder", "Motors.Motor"], "the category path, then the name");

    let placed = run(&mut s, "insert_library_macro", json!({ "macros": path, "page": page.name, "name": "Motor", "variant": "B", "x": 300, "y": 200 })).unwrap();
    assert_eq!(placed["ids"].as_array().unwrap().len(), 2);
    let i = s.project().unwrap().pages.iter().position(|p| p.id == page.id).unwrap();
    assert_eq!(s.project().unwrap().pages[i].macro_boxes.len(), 1);
    let pages = s.project().unwrap().pages.len();
    let inserted = run(&mut s, "insert_library_macro", json!({ "macros": path, "page": page.name, "name": "Feeder" })).unwrap();
    assert_eq!((s.project().unwrap().pages.len(), inserted["variant"].as_str()), (pages + 1, Some("A")));
    assert!(run(&mut s, "insert_library_macro", json!({ "macros": path, "page": page.name })).is_err());

    assert!(run(&mut s, "delete_macro", json!({ "macros": path, "name": "Motor", "variant": "A" })).is_err());
    run(&mut s, "delete_macro", json!({ "macros": path, "name": "Motor", "variant": "B" })).unwrap();
    let r = run(&mut s, "delete_macro", json!({ "macros": path, "name": "Feeder" })).unwrap();
    assert_eq!(r["macros"], 1);
    let lib = MacroLibrary::from_json(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(lib.macros[0].variant_names(), ["A"]);
    assert!(run(&mut s, "delete_macro", json!({ "macros": path, "name": "Feeder" })).is_err());
}

#[test]
fn a_drawing_file_becomes_a_macro_that_is_inserted_with_its_layer() {
    let dxf = "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n0\nLAYER\n2\nPLAN\n70\n0\n62\n1\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nPLAN\n10\n0\n20\n0\n11\n100\n21\n50\n0\nENDSEC\n0\nEOF\n";
    let dir = temp_dir("drawing-macro");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    std::fs::write(path("Pump.dxf"), dxf).unwrap();
    std::fs::write(path("Pump.dwg"), openecraft_dwg::dwg::from_dxf(dxf).unwrap()).unwrap();
    std::fs::write(path("broken.dxf"), "no drawing").unwrap();
    let mut s = session();
    let macros = path("macros.json");
    let made = run(&mut s, "macro_from_drawing", json!({ "macros": macros, "path": path("Pump.dxf"), "version": "1.0", "handle_x": 10, "handle_y": 5 })).unwrap();
    assert_eq!((&made["macro"], &made["kind"], &made["new_macro"]), (&json!("Pump"), &json!("window"), &json!(true)));
    assert!(made["layers"].as_array().unwrap().contains(&json!("PLAN")), "{made}");
    assert!((made["width"].as_f64().unwrap() - 100.0).abs() < 0.1 && (made["height"].as_f64().unwrap() - 50.0).abs() < 0.1, "{made}");
    run(&mut s, "macro_from_drawing", json!({ "macros": macros, "path": path("Pump.dwg"), "name": "Pump", "variant": "B", "scale": 0.5 })).unwrap();
    let before = std::fs::read_to_string(path("macros.json")).unwrap();
    let lib = MacroLibrary::from_json(&before).unwrap();
    let m = &lib.macros[0];
    assert_eq!((m.data.version.as_str(), m.data.reference.as_str(), m.variant_names().len()), ("1.0", "Pump.dxf", 2));
    assert_eq!((m.clip.anchor, m.variants[0].clip.anchor), (Some(openecraft_core::geom::p(10.0, 5.0)), Some(openecraft_core::geom::p(0.0, 0.0))));
    for bad in [json!({ "path": path("broken.dxf") }), json!({ "path": path("none.dxf") }), json!({ "path": path("Pump.dxf"), "scale": 0 }), json!({ "path": path("Pump.dxf"), "handle_x": 1 })] {
        let mut args = bad.clone();
        args["macros"] = json!(macros);
        assert!(run(&mut s, "macro_from_drawing", args).is_err(), "{bad}");
    }
    assert_eq!(std::fs::read_to_string(path("macros.json")).unwrap(), before, "a refused drawing leaves the library");

    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let page = s.project().unwrap().pages[1].clone();
    run(&mut s, "insert_library_macro", json!({ "macros": macros, "page": page.name, "name": "Pump", "x": 100, "y": 80 })).unwrap();
    let prj = s.project().unwrap();
    assert!(prj.layers.iter().any(|l| l.name == "PLAN"));
    assert!(prj.pages[1].graphics().shapes().iter().any(|s| s.layer == "PLAN"));
}

/// `one_step` of the shared helpers for a step named after its tool.
fn one_step(s: &mut Session, tool: &str, args: Value) -> Value {
    crate::testing::one_step(s, tool, args, tool)
}

#[test]
fn every_changing_configuration_tool_is_one_named_step() {
    let dir = temp_dir("config-steps");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();

    // Settings and check schemes taken from another project.
    let mut other = demo_project();
    other.wire_colors = !s.project().unwrap().wire_colors;
    std::fs::write(path("settings.json"), openecraft_core::settings_scheme::export(&other)).unwrap();
    // The settings carry the check scheme too: the one imported after them differs.
    other.check_settings.disabled.push("cables".into());
    std::fs::write(path("checks.json"), openecraft_core::checks::scheme_json(&other)).unwrap();
    one_step(&mut s, "import_settings", json!({ "path": path("settings.json") }));
    one_step(&mut s, "import_check_scheme", json!({ "path": path("checks.json") }));
    let body = "lineweight_table{\n 0=0.0\n}\nplot_style{\n 0{\n  name=\"Normal\"\n  color=-1006632961\n  screen=100\n  lineweight=0\n }\n}\n";
    std::fs::write(path("table.stb"), format!("PIAFILEVERSION_2.0,STBVER1\n{body}")).unwrap();
    one_step(&mut s, "import_plot_styles", json!({ "path": path("table.stb") }));

    // A window macro placed from a library file, then updated from a changed one.
    let page = s.project().unwrap().pages[1].clone();
    let motor = page.symbols.iter().find(|x| x.tag == "-M1").unwrap().id;
    run(&mut s, "save_macro", json!({ "macros": path("macros.json"), "page": page.name, "ids": [motor], "name": "Motor" })).unwrap();
    run(&mut s, "save_macro", json!({ "macros": path("macros.json"), "page": page.name, "name": "Feeder" })).unwrap();
    one_step(&mut s, "insert_library_macro", json!({ "macros": path("macros.json"), "page": page.name, "name": "Motor", "x": 300, "y": 200 }));
    let mut lib = MacroLibrary::from_json(&std::fs::read_to_string(path("macros.json")).unwrap()).unwrap();
    let m = lib.macros.iter_mut().find(|m| m.name == "Motor").unwrap();
    m.clip.texts.push(openecraft_core::model::TextItem { id: 1, text: "NEW".into(), size: 3.0, ..Default::default() });
    std::fs::write(path("changed.json"), serde_json::to_string(&lib).unwrap()).unwrap();
    assert_eq!(one_step(&mut s, "update_macro_boxes", json!({ "macros": path("changed.json") }))["updated"], 1);

    // Pre-planning imported, then its pages generated.
    std::fs::write(path("plan.csv"), "Segment;Tag;Kind;Description;Power (kW);Voltage;Part;Macro\nPlant/Pumps;-M60;Motor;Pump 1;7,5;400 V;;Feeder\n").unwrap();
    one_step(&mut s, "import_preplanning", json!({ "path": path("plan.csv") }));
    let g = one_step(&mut s, "generate_preplanning_pages", json!({ "macros": path("macros.json") }));
    assert_eq!(g["pages"].as_array().unwrap().len(), 1);

    // Pages generated by the rules of the configurator.
    run(&mut s, "set_option", json!({ "name": "LINE", "choices": "L1, L2", "value": "L2" })).unwrap();
    run(&mut s, "add_rule", json!({ "macro": "Feeder", "condition": "LINE=L2" })).unwrap();
    assert_eq!(one_step(&mut s, "generate_pages", json!({ "macros": path("macros.json") }))["pages"].as_array().unwrap().len(), 1);
}

#[test]
fn an_identity_set_on_the_user_level_names_the_next_lines_of_the_open_project() {
    use openecraft_core::settings::{self, Levels, IDENTITY};
    let mut s = new_session();
    let levels = Levels { user: [(IDENTITY.to_string(), "Ann Smith".to_string())].into(), ..Default::default() };
    settings::with_levels(levels, || {
        s.follow_author();
        assert_eq!(s.writer.author, "Ann Smith");
        s.set_author(Some("Bob".into()));
        s.follow_author();
        assert_eq!(s.writer.author, "Bob", "--author wins");
    });
}

#[test]
fn a_library_macro_names_its_representation_types_and_reaches_a_segment() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let file = temp_dir("library-representations").join("macros.json");
    let path = file.to_str().unwrap();
    let page = s.project().unwrap().pages[1].clone();
    let motor = page.symbols.iter().find(|x| x.tag == "-M1").unwrap().id;
    run(&mut s, "save_macro", json!({ "macros": path, "page": page.name, "ids": [motor], "name": "Motor" })).unwrap();
    run(&mut s, "add_segment", json!({ "name": "Plant" })).unwrap();
    run(&mut s, "add_segment", json!({ "name": "Hall" })).unwrap();
    run(&mut s, "plan_device", json!({ "segment": "Plant", "tag": "-M{N}", "kind": "motor" })).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    let out = run(&mut s, "set_macro_representation", json!({ "macro": text, "representation": "preplanning", "segment": "Plant" })).unwrap();
    std::fs::write(&file, json!({ "macros": [out["macro"]] }).to_string()).unwrap();

    let list = run(&mut s, "list_macros", json!({ "macros": path })).unwrap();
    assert_eq!(list["macros"][0]["representations"], json!(["multi_line", "preplanning"]));
    assert_eq!(list["macros"][0]["placeholders"], json!(["N"]));

    let placed = run(&mut s, "insert_library_macro", json!({ "macros": path, "segment": "Hall", "values": { "N": "7" } })).unwrap();
    assert_eq!(placed["planned"], json!(["-M7"]));
    let hall = s.project().unwrap().preplanning.segments.iter().find(|x| x.name == "Hall").unwrap().clone();
    assert_eq!(hall.devices.iter().map(|d| (d.tag.as_str(), d.kind.as_str())).collect::<Vec<_>>(), [("-M7", "motor")]);
    assert!(run(&mut s, "insert_library_macro", json!({ "macros": path })).is_err(), "neither a page nor a segment");
}

/// The tool that reads a check scheme is held to the setting of the project like the commands, and recorded.
#[test]
fn an_imported_check_scheme_is_held_to_the_setting_for_programs() {
    use openecraft_core::model::checks::AgentPolicy;
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let file = temp_dir("check-scheme-agents").join("scheme.json");
    std::fs::write(&file, r#"{ "disabled": ["safety"] }"#).unwrap();
    let import = json!({ "path": file.to_str().unwrap() });
    for origin in [openecraft_core::engine::Origin::Cli, openecraft_core::engine::Origin::Mcp] {
        for policy in [AgentPolicy::SuggestSafety, AgentPolicy::None] {
            s.origin = openecraft_core::engine::Origin::Editor;
            s.edit("", |p| p.check_settings.agents = policy).unwrap();
            s.origin = origin;
            assert!(run(&mut s, "import_check_scheme", import.clone()).is_err(), "{origin:?} {policy:?}");
            assert!(s.project().unwrap().checks().is_enabled("safety"));
        }
    }
    s.origin = openecraft_core::engine::Origin::Editor;
    s.edit("", |p| p.check_settings.agents = AgentPolicy::All).unwrap();
    s.origin = openecraft_core::engine::Origin::Cli;
    run(&mut s, "import_check_scheme", import).unwrap();
    let c = &s.project().unwrap().check_settings.agent_changes;
    assert!(c.iter().any(|c| c.setting == "check" && c.by.starts_with("command line")), "{c:?}");
}

/// Who signs at the terminal is who the settings of the computer name: no program names itself as that person.
#[test]
fn a_program_does_not_set_the_name_a_person_signs_with() {
    use openecraft_core::engine::Origin;
    let mut s = session();
    // By its short name and with blanks too, as the settings take them.
    for key in ["project.identity", "identity", " identity "] {
        for (origin, terminal) in [(Origin::Mcp, false), (Origin::Mcp, true), (Origin::Cli, false)] {
            s.origin = origin;
            s.plugins.ask_sign_off = terminal.then_some(|_: &str| true);
            let e = run(&mut s, "set_setting_level", json!({ "key": key, "value": "Anna", "level": "user" })).unwrap_err();
            assert_eq!(openecraft_api::kind_of(&e), openecraft_api::ErrorKind::Refused, "{key} {origin:?} {terminal}: {e}");
        }
    }
}

#[test]
fn settings_are_taken_without_the_checks_a_standard_sets() {
    let mut s = session();
    run(&mut s, "new_project", json!({ "demo": true })).unwrap();
    let mut other = s.project().unwrap().clone();
    other.wire_colors = !other.wire_colors;
    other.check_settings.disabled.push("cables".into());
    let dir = temp_dir("settings-of-a-standard");
    let (all, checks) = (dir.join("settings.json"), dir.join("checks.json"));
    std::fs::write(&all, openecraft_core::settings_scheme::export(&other)).unwrap();
    std::fs::write(&checks, r#"{ "checks_off": ["cables"] }"#).unwrap();
    s.edit("", |p| {
        p.standards.order = vec!["acme".into()];
        p.standards.libraries.entry("acme".into()).or_default().put("check_scheme", "House", Some(json!({ "name": "House" }))).unwrap();
    })
    .unwrap();
    // The item has its ID after the edit that brought it.
    s.edit("", |p| {
        p.check_settings.scheme_id = p.id_of_key("check_scheme", "House").unwrap();
    })
    .unwrap();
    let before = s.project().unwrap().check_settings.clone();
    let r = run(&mut s, "import_settings", json!({ "path": all.to_str().unwrap() })).unwrap();
    assert_eq!(s.project().unwrap().wire_colors, other.wire_colors);
    assert_eq!(s.project().unwrap().check_settings, before);
    let taken = r["taken"].as_array().unwrap();
    assert!(!taken.contains(&json!("Checks")) && !taken.contains(&json!("Message levels")), "{r}");
    let why = r["left_out"].as_str().unwrap();
    assert!(why.contains("House") && why.contains("acme"), "{why}");
    // A file with nothing else changes nothing and says why.
    let e = run(&mut s, "import_settings", json!({ "path": checks.to_str().unwrap() })).unwrap_err();
    assert!(e.contains("House") && e.contains("acme"), "{e}");
}
