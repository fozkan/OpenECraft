use super::*;

fn open_gate(_: &trust::Candidate) -> Verdict {
    Verdict::Load(trust::may_change())
}

#[test]
fn a_direct_plugin_folder_is_loaded_instead_of_scanning_its_children() {
    let dir = std::env::temp_dir().join(format!("openecraft-direct-plugin-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("unrelated")).unwrap();
    std::fs::write(dir.join(external::MANIFEST), r#"{ "id": "direct", "name": "Direct", "api": 99, "run": ["unused"] }"#).unwrap();
    std::fs::write(dir.join("unrelated").join(external::MANIFEST), "{").unwrap();
    let mut plugins = Plugins::default();
    plugins.load_dir(&dir, &open_gate);
    assert_eq!(plugins.errors.len(), 1);
    assert!(plugins.errors[0].contains("API 99"), "read the requested manifest: {:?}", plugins.errors);
    std::fs::remove_dir_all(dir).unwrap();
}
use crate::Table;
use crate::{param, Kind, Text};
use openecraft_core::sample::demo_project;
use serde_json::json;

struct Test(&'static str, &'static str);

impl Plugin for Test {
    fn info(&self) -> Info {
        Info { id: self.0.into(), name: Text::Borrowed("Test"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.command(self.1, "Renames the project", vec![param("name", Kind::Str, "Name")], |prj, a| {
            prj.info.name = a.req("name").into();
            Ok(json!(prj.info.name))
        })
        .check(format!("{}_check", self.1), "Check", |prj, _| Ok(vec![Issue::plain(Severity::Info, prj.info.name.clone(), None)]))
        .check(format!("{}_broken", self.1), "Broken", |_, _| Err("no".into()))
        .report(self.1, "Report", |_, _| Ok(Table::new(["A"])));
        Ok(())
    }
}

fn plugins() -> Plugins {
    let mut p = Plugins::default();
    p.add(&Test("test", "rename"), Origin::BuiltIn).unwrap();
    p
}

fn args(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

#[test]
fn commands_check_their_arguments_and_change_the_project() {
    let p = plugins();
    let mut prj = demo_project();
    let cmd = p.command("rename").unwrap();
    assert!(p.run(cmd, &mut prj, &args(json!({}))).is_err());
    assert_eq!(p.run(cmd, &mut prj, &args(json!({ "name": "X" }))).unwrap(), "X");
    assert_eq!(prj.info.name, "X");
}

#[test]
fn a_command_run_to_read_leaves_the_project_as_it_is() {
    let p = plugins();
    let prj = demo_project();
    let cmd = p.command("rename").unwrap();
    assert!(p.run_read(cmd, &prj, &args(json!({}))).is_err(), "the arguments are checked");
    assert_eq!(p.run_read(cmd, &prj, &args(json!({ "name": "X" }))).unwrap(), "X");
    assert_eq!(prj.info.name, demo_project().info.name);
}

#[test]
fn checks_add_issues_and_report_failures() {
    let p = plugins();
    let prj = demo_project();
    let issues = p.check(&prj, &Analysis::default());
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].message(), prj.info.name);
    assert_eq!(issues[1].severity, Severity::Error);
    assert!(issues[1].message().contains("rename_broken"), "{}", issues[1].message());
}

#[test]
fn names_must_be_snake_case_and_unique() {
    let mut p = plugins();
    assert!(p.add(&Test("test", "other"), Origin::BuiltIn).is_err(), "same id");
    assert!(p.add(&Test("second", "rename"), Origin::BuiltIn).is_err(), "same command");
    assert!(p.add(&Test("Third", "x"), Origin::BuiltIn).is_err());
    assert!(p.add(&Test("third", "Bad-Name"), Origin::BuiltIn).is_err());
    let mut reserved = Plugins::new(["rename"]);
    assert!(reserved.add(&Test("test", "rename"), Origin::BuiltIn).is_err(), "command of the front end");
    assert!(p.add(&Test("third", "rename2"), Origin::BuiltIn).is_ok());
    assert_eq!(p.list().len(), 2);
}

#[test]
fn disabled_plugins_offer_nothing() {
    let mut p = plugins();
    p.set_enabled("test", false);
    assert!(p.command("rename").is_none());
    assert!(p.report("rename").is_none());
    assert!(p.check(&demo_project(), &Analysis::default()).is_empty());
    assert_eq!(p.disabled(), ["test"]);
}

#[test]
fn built_in_plugins_are_loaded() {
    let p = Plugins::new(Vec::<String>::new());
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert!(p.list().iter().all(|l| l.origin == Origin::BuiltIn));
    assert!(p.command("project_statistics").is_some());
    let models: Vec<&str> = p.device_models().map(|m| m.name.as_str()).collect();
    assert!(models.contains(&"contacts") && models.contains(&"loads"), "{models:?}");
}

struct CsvMerger;

impl Plugin for CsvMerger {
    fn info(&self) -> Info {
        Info { id: "csv_merger".into(), name: Text::Borrowed("CSV"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.merger("other_list", "Other list", &["CSV"], vec![], |_, _| Ok(Default::default()));
        Ok(())
    }
}

#[test]
fn every_merger_of_an_extension_is_found_the_first_one_first() {
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&CsvMerger, Origin::BuiltIn).unwrap();
    let names: Vec<&str> = p.mergers_for("devices.Csv").iter().map(|m| m.name.as_str()).collect();
    // Those that read records come before the connectors of the integration.
    assert_eq!(names[..2], ["device_list", "other_list"]);
    assert!(names.contains(&"erp") && names.contains(&"mcad"));
    assert_eq!(p.merger_for("devices.csv").unwrap().name, names[0]);
    assert!(p.mergers_for("plant.oec").is_empty());
}

#[test]
fn a_merger_is_not_guessed_among_several_connectors() {
    let mut p = Plugins::new(Vec::<String>::new());
    let names = |p: &Plugins, file: &str| p.mergers_for(file).iter().map(|m| m.name.clone()).collect::<Vec<_>>();
    assert_eq!(p.merger_for("panel.FCStd").unwrap().name, "freecad");
    assert_eq!(p.merger_for("board.net").unwrap().name, "kicad");
    assert!(p.merger_for("bom.json").is_none() && names(&p, "bom.json").len() > 1);
    // Without the device list only connectors are left.
    p.set_enabled("project_imports", false);
    assert!(p.merger_for("devices.csv").is_none() && names(&p, "devices.csv").len() > 1);
    p.set_enabled("integration", false);
    assert!(names(&p, "bom.json").is_empty() && p.merger("plm").is_none());
}

/// Roadmap 2.6 done-when: a custom property with a unit is added, stored, queried and shown
/// without a code change.
#[test]
fn a_custom_power_property_is_defined_set_queried_and_survives_a_save() {
    use openecraft_core::model::{DeviceData, Project, SymbolInst};
    let p = Plugins::new(Vec::<String>::new());
    let run = |prj: &mut Project, name: &str, v: Value| p.run(p.command(name).unwrap(), prj, &args(v));
    let mut prj = Project::default();
    for (id, tag) in [(1, "-M1"), (2, "-M2"), (3, "-M3")] {
        prj.devices.insert(tag.into(), DeviceData::default());
        prj.pages[0].symbols.push(SymbolInst { id, sym: "motor3".into(), tag: tag.into(), ..Default::default() });
    }
    let def = run(&mut prj, "define_property", json!({ "key": "user.drive_power", "name": "Drive power", "class": "device", "type": "quantity", "unit": "kW", "unit_group": "power" })).unwrap();
    assert_eq!(def["unit_group"], "power");
    assert!(def["id"].as_u64().unwrap() > 0);
    run(&mut prj, "set_properties", json!({ "object": "device:-M1", "values": { "user.drive_power": "5,5 kW" } })).unwrap();
    run(&mut prj, "set_properties", json!({ "object": "device:-M2", "values": { "user.drive_power": "3000 W" } })).unwrap();
    let hits = |prj: &mut Project, compare: &str| {
        let r = run(prj, "query_property", json!({ "path": "device.drive_power", "compare": compare, "kind": "device" })).unwrap();
        r["objects"].as_array().unwrap().iter().map(|o| o["object"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(hits(&mut prj, "> 5 kW"), ["device:-M1"]);
    assert_eq!(hits(&mut prj, "< 5000 W"), ["device:-M2"]);
    assert_eq!(hits(&mut prj, ">= 3 kW"), ["device:-M1", "device:-M2"]);
    assert!(run(&mut prj, "query_property", json!({ "path": "drive_power", "compare": "> 5 m", "kind": "device" })).is_err());
    let mut again = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(hits(&mut again, "> 5 kW"), ["device:-M1"]);
    let shown = run(&mut again, "get_properties", json!({ "object": "device:-M1" })).unwrap();
    let row = shown["properties"].as_array().unwrap().iter().find(|r| r["key"] == "user.drive_power").unwrap();
    assert_eq!(row["display"], "5.5 kW");
}

/// Roadmap 2.14 done-when: a value overridden on one object differs from its level default and
/// the override survives a change of the default.
#[test]
fn an_override_on_one_device_survives_a_change_of_the_project_default() {
    use openecraft_core::model::{DeviceData, Project, SymbolInst};
    let p = Plugins::new(Vec::<String>::new());
    let run = |prj: &mut Project, name: &str, v: Value| p.run(p.command(name).unwrap(), prj, &args(v));
    let mut prj = Project::default();
    for (id, tag) in [(1, "-M1"), (2, "-M2"), (3, "-M3")] {
        prj.devices.insert(tag.into(), DeviceData::default());
        prj.pages[0].symbols.push(SymbolInst { id, sym: "motor3".into(), tag: tag.into(), ..Default::default() });
    }
    run(&mut prj, "define_property", json!({ "key": "user.zone", "name": "Zone", "class": "device", "default": "A" })).unwrap();
    let shown = |prj: &mut Project, tag: &str| {
        let r = run(prj, "get_properties", json!({ "object": format!("device:{tag}") })).unwrap();
        let row = r["properties"].as_array().unwrap().iter().find(|r| r["key"] == "user.zone").unwrap().clone();
        (row["value"].as_str().unwrap().to_string(), row["origin"].as_str().unwrap().to_string(), row["overridden"].as_bool().unwrap())
    };
    let s = |v: &str, o: &str, x: bool| (v.to_string(), o.to_string(), x);
    assert_eq!(shown(&mut prj, "-M1"), s("A", "default", false));
    run(&mut prj, "set_project_defaults", json!({ "values": { "user.zone": "B" } })).unwrap();
    run(&mut prj, "set_properties", json!({ "object": "device:-M1", "values": { "user.zone": "Z" } })).unwrap();
    assert_eq!(shown(&mut prj, "-M1"), s("Z", "set", true));
    assert_eq!(shown(&mut prj, "-M2"), s("B", "project", false));
    run(&mut prj, "set_project_defaults", json!({ "values": { "user.zone": "C" } })).unwrap();
    assert_eq!(shown(&mut prj, "-M1"), s("Z", "set", true), "the override stays");
    assert_eq!(shown(&mut prj, "-M2"), s("C", "project", false));
    assert_eq!(shown(&mut prj, "-M3"), s("C", "project", false));
    // The saved file keeps both.
    let mut again = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(shown(&mut again, "-M1"), s("Z", "set", true));
    assert_eq!(shown(&mut again, "-M2"), s("C", "project", false));
    // Reset shows the inherited value again.
    run(&mut prj, "reset_property", json!({ "object": "device:-M1", "keys": "user.zone" })).unwrap();
    assert_eq!(shown(&mut prj, "-M1"), s("C", "project", false));
    // Removing the project default falls back to the definition's.
    run(&mut prj, "set_project_defaults", json!({ "values": { "user.zone": "" } })).unwrap();
    assert_eq!(shown(&mut prj, "-M1"), s("A", "default", false));
}

#[test]
fn a_value_at_a_level_the_definition_does_not_allow_is_refused() {
    use openecraft_core::model::{DeviceData, Project, SymbolInst};
    let p = Plugins::new(Vec::<String>::new());
    let run = |prj: &mut Project, name: &str, v: Value| p.run(p.command(name).unwrap(), prj, &args(v));
    let mut prj = Project::default();
    prj.devices.insert("-M1".into(), DeviceData::default());
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "motor3".into(), tag: "-M1".into(), ..Default::default() });
    let def = run(&mut prj, "define_property", json!({ "key": "user.zone", "name": "Zone", "class": "device", "overrides": "project" })).unwrap();
    assert_eq!(def["overrides"], json!(["project"]));
    let object = run(&mut prj, "set_properties", json!({ "object": "device:-M1", "values": { "user.zone": "Z" } }));
    assert!(object.is_err(), "{object:?}");
    assert!(run(&mut prj, "define_function", json!({ "key": "user.relay", "defaults": { "user.zone": "Z" } })).is_err());
    run(&mut prj, "set_project_defaults", json!({ "values": { "user.zone": "B" } })).unwrap();
    // Clearing is always possible; so is a level that is allowed.
    run(&mut prj, "set_properties", json!({ "object": "device:-M1", "values": { "user.zone": "" } })).unwrap();
    run(&mut prj, "define_property", json!({ "key": "user.zone", "name": "Zone", "class": "device", "overrides": "object" })).unwrap();
    assert!(run(&mut prj, "set_project_defaults", json!({ "values": { "user.zone": "C" } })).is_err());
    run(&mut prj, "set_properties", json!({ "object": "device:-M1", "values": { "user.zone": "Z" } })).unwrap();
    run(&mut prj, "define_property", json!({ "key": "user.zone", "name": "Zone", "class": "device", "overrides": "library" })).unwrap();
    assert!(run(&mut prj, "set_properties", json!({ "object": "device:-M1", "values": { "user.zone": "Y" } })).is_err());
    assert!(run(&mut prj, "define_property", json!({ "key": "user.zone", "name": "Zone", "class": "device", "overrides": "sometimes" })).is_err());
    // A built-in property keeps every level.
    run(&mut prj, "set_properties", json!({ "object": "device:-M1", "values": { "device.rated_power": "5" } })).unwrap();
}

#[test]
fn a_value_at_a_level_the_definition_no_longer_allows_stops_applying_until_it_is_allowed_again() {
    use openecraft_core::model::{DeviceData, Project, SymbolInst};
    let p = Plugins::new(Vec::<String>::new());
    let run = |prj: &mut Project, name: &str, v: Value| p.run(p.command(name).unwrap(), prj, &args(v));
    let mut prj = Project::default();
    for (id, tag) in [(1, "-M1"), (2, "-M2")] {
        prj.devices.insert(tag.into(), DeviceData::default());
        prj.pages[0].symbols.push(SymbolInst { id, sym: "motor3".into(), tag: tag.into(), ..Default::default() });
    }
    let define = |prj: &mut Project, overrides: &str| run(prj, "define_property", json!({ "key": "user.zone", "name": "Zone", "class": "device", "default": "A", "overrides": overrides })).unwrap();
    let row = |prj: &mut Project, tag: &str| {
        let r = run(prj, "get_properties", json!({ "object": format!("device:{tag}") })).unwrap();
        r["properties"].as_array().unwrap().iter().find(|r| r["key"] == "user.zone").unwrap().clone()
    };
    define(&mut prj, "");
    run(&mut prj, "set_project_defaults", json!({ "values": { "user.zone": "B" } })).unwrap();
    run(&mut prj, "set_properties", json!({ "object": "device:-M1", "values": { "user.zone": "Z" } })).unwrap();
    let m1 = row(&mut prj, "-M1");
    assert_eq!((&m1["value"], &m1["origin"], &m1["inherited"]), (&json!("Z"), &json!("set"), &json!("B")));
    assert_eq!((&m1["levels"], &m1["unapplied"]), (&json!(["project", "function", "object"]), &Value::Null));
    // Narrowed to the object, the project value is kept in the file but no longer applies.
    define(&mut prj, "object");
    let (m1, m2) = (row(&mut prj, "-M1"), row(&mut prj, "-M2"));
    assert_eq!((&m1["value"], &m1["inherited"], &m1["levels"]), (&json!("Z"), &json!("A"), &json!(["object"])));
    assert_eq!((&m2["value"], &m2["origin"]), (&json!("A"), &json!("default")));
    // Narrowed to the project, the object's own value stops applying; the project's comes back.
    define(&mut prj, "project");
    let m1 = row(&mut prj, "-M1");
    assert_eq!((&m1["value"], &m1["origin"], &m1["overridden"]), (&json!("B"), &json!("project"), &json!(false)));
    assert_eq!(m1["unapplied"], "Z", "the kept own value is reported");
    // Every level allowed again: both values apply as before, nothing was lost.
    define(&mut prj, "project,function,object");
    assert_eq!(row(&mut prj, "-M1")["value"], "Z");
    assert_eq!(row(&mut prj, "-M2")["value"], "B");
}

#[test]
fn plugin_folders_without_manifest_are_skipped() {
    let dir = std::env::temp_dir().join(format!("openecraft-api-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("empty")).unwrap();
    std::fs::create_dir_all(dir.join("broken")).unwrap();
    std::fs::write(dir.join("broken").join(external::MANIFEST), "{").unwrap();
    let mut p = Plugins::default();
    p.load_dir(&dir, &open_gate);
    p.load_dir(&dir.join("missing"), &open_gate);
    assert!(p.list().is_empty());
    assert_eq!(p.errors.len(), 2, "{:?}", p.errors);
    std::fs::remove_dir_all(&dir).unwrap();
}

mod engine_path {
    use super::*;
    use crate::external::External;
    use openecraft_core::engine::{Kind, Origin as EngineOrigin};
    use openecraft_core::history::History;
    use openecraft_core::model::Cable;

    struct Extra;

    impl Plugin for Extra {
        fn info(&self) -> Info {
            Info { id: "extra".into(), name: Text::Borrowed("Extra"), version: "1".into(), description: Text::Borrowed("") }
        }

        fn register(&self, reg: &mut Registry) -> Result<(), String> {
            reg.command("half_done", "Changes, then fails", vec![], |prj, _| {
                prj.info.name = "half".into();
                Err("failed on purpose".into())
            })
            // Two of the four cores of the demo's motor cable become a cable of their own: it needs a gland.
            .command("split_cable", "Adds a cable", vec![], |prj, _| {
                let part = prj.parts.iter().find(|p| p.number == "GEN.CBL-4G1.5").unwrap().clone();
                let id = prj.new_id();
                prj.cables.push(Cable { id, tag: "-W2".into(), cable_type: part.type_number.clone(), cores: part.tech_value("Cores").unwrap_or_default().into(), cross_section: part.tech_value("Cross-section").unwrap_or_default().into(), length: 15.0, part: part.number.clone(), ..Default::default() });
                let page = prj.pages.iter().position(|p| p.name == "2").unwrap();
                let wires: std::collections::BTreeSet<u64> = prj.pages[page].wires.iter().filter(|w| w.cable == "-W1").map(|w| w.id).take(2).collect();
                openecraft_core::ops::assign_cores(prj, page, &wires, "-W2");
                Ok(json!("ok"))
            });
            Ok(())
        }
    }

    fn setup() -> (Plugins, Project, History) {
        let mut p = plugins();
        p.add(&Extra, Origin::BuiltIn).unwrap();
        let prj = demo_project();
        let h = History::new(&prj);
        (p, prj, h)
    }

    fn run(p: &Plugins, h: &mut History, prj: &mut Project, name: &str, a: Value) -> Result<Value, String> {
        p.run_txn(p.command(name).unwrap(), h, prj, EngineOrigin::Mcp, false, &args(a)).map(|(v, _)| v)
    }

    #[test]
    fn freezing_a_format_is_one_undo_step_and_the_literal_equals_the_format_value() {
        use openecraft_core::model::DeviceData;
        let p = Plugins::new(Vec::<String>::new());
        let mut prj = openecraft_core::model::Project::default();
        prj.devices.insert("-M1".into(), DeviceData::default());
        let mut h = History::new(&prj);
        let go = |prj: &mut openecraft_core::model::Project, h: &mut History, name: &str, a: Value| p.run_txn(p.command(name).unwrap(), h, prj, openecraft_core::engine::Origin::Mcp, false, &args(a)).map(|(v, _)| v);
        go(&mut prj, &mut h, "define_property", json!({ "key": "user.code", "name": "Code", "class": "device" })).unwrap();
        go(&mut prj, &mut h, "define_property", json!({ "key": "user.label", "name": "Label", "class": "device", "overrides": "object", "format": "\"L-\" & user.code & address_add(\"0.6\", 3)" })).unwrap();
        go(&mut prj, &mut h, "define_property", json!({ "key": "user.locked", "name": "Locked", "class": "device", "overrides": "library", "format": "\"x\"" })).unwrap();
        go(&mut prj, &mut h, "set_properties", json!({ "object": "device:-M1", "values": { "user.code": "A7" } })).unwrap();
        let value = |prj: &openecraft_core::model::Project| openecraft_core::properties::get(prj, &openecraft_core::properties::Object::Device("-M1".into()), "user.label");
        let format_value = value(&prj);
        assert_eq!(format_value, "L-A71.1");
        let (before, steps) = (prj.clone(), h.undo_steps());

        let done = go(&mut prj, &mut h, "freeze_property", json!({ "object": "device:-M1", "keys": "user.label" })).unwrap();
        assert_eq!(done["values"]["user.label"], json!(format_value));
        assert_eq!(h.undo_steps(), steps + 1);
        assert_eq!(openecraft_core::properties::stored(&prj, &openecraft_core::properties::Object::Device("-M1".into()), "user.label").unwrap(), format_value.as_str());
        assert_eq!(value(&prj), format_value);
        h.undo(&mut prj);
        assert_eq!(prj, before);
        assert!(openecraft_core::properties::stored(&prj, &openecraft_core::properties::Object::Device("-M1".into()), "user.label").is_none());
        assert_eq!(value(&prj), format_value);
        // Where no own value is allowed the command refuses and leaves the project alone.
        let again = prj.clone();
        assert!(go(&mut prj, &mut h, "freeze_property", json!({ "object": "device:-M1", "keys": "user.locked" })).is_err());
        assert_eq!(prj, again);
    }

    #[test]
    fn a_command_is_one_undoable_step_with_its_name_and_origin() {
        let (p, mut prj, mut h) = setup();
        let before = prj.clone();
        assert_eq!(run(&p, &mut h, &mut prj, "rename", json!({ "name": "X" })).unwrap(), "X");
        let after = prj.clone();
        assert_ne!(after, before);
        assert_eq!(h.undo_steps(), 1);
        let entry = h.log().entries().last().unwrap();
        assert_eq!((entry.kind, entry.txn.command.as_str(), entry.txn.origin), (Kind::Do, "rename", EngineOrigin::Mcp));
        h.undo(&mut prj);
        assert_eq!(prj, before);
        h.redo(&mut prj);
        assert_eq!(prj, after);
    }

    #[test]
    fn a_failing_command_leaves_the_project_and_the_log_as_they_were() {
        let (p, mut prj, mut h) = setup();
        let before = prj.clone();
        let log = h.log().clone();
        assert_eq!(run(&p, &mut h, &mut prj, "half_done", json!({})).unwrap_err(), "failed on purpose");
        assert_eq!(prj, before);
        assert_eq!((h.log(), h.undo_steps()), (&log, 0));
        // Wrong arguments are refused before anything runs.
        assert!(run(&p, &mut h, &mut prj, "rename", json!({})).is_err());
        assert_eq!((h.log(), h.undo_steps()), (&log, 0));
    }

    #[test]
    fn the_fixups_after_a_command_are_undone_with_it() {
        let (p, mut prj, mut h) = setup();
        let before = prj.clone();
        let glands = |p: &Project| p.layout.enclosures.iter().map(|e| e.items.len()).sum::<usize>();
        run(&p, &mut h, &mut prj, "split_cable", json!({})).unwrap();
        assert_eq!(glands(&prj), glands(&before) + 1, "the gland of the new cable");
        assert_eq!(h.undo_steps(), 1, "command and gland are one step");
        h.undo(&mut prj);
        assert_eq!(glands(&prj), glands(&before));
        assert_eq!(prj, before);
    }

    #[test]
    fn the_answer_of_an_external_plugin_is_one_undoable_step() {
        let mut p = Plugins::default();
        let titled = External::new(
            Info { id: "ext".into(), name: Text::Owned("Ext".into()), version: "1".into(), description: Text::Owned(String::new()) },
            std::sync::Arc::new(|req: &Value| {
                Ok(match req["method"].as_str().unwrap() {
                    "describe" => json!({ "commands": [{ "name": "set_title", "params": [{ "name": "title", "kind": "str" }] }] }),
                    _ => {
                        let mut prj = req["project"].clone();
                        prj["info"]["name"] = req["params"]["title"].clone();
                        json!({ "result": "ok", "project": prj })
                    }
                })
            }),
        );
        p.add(&titled, Origin::External("ext".into())).unwrap();
        let mut prj = demo_project();
        let before = prj.clone();
        let mut h = History::new(&prj);
        run(&p, &mut h, &mut prj, "set_title", json!({ "title": "Plant 7" })).unwrap();
        assert_eq!((prj.info.name.as_str(), h.undo_steps()), ("Plant 7", 1));
        h.undo(&mut prj);
        assert_eq!(prj, before);
    }

    /// Plugins written before plan 2.20 read and write the number of a connection on its
    /// wires: they get it there, a change wins over the point that holds it, and an answer
    /// that leaves it as it was changes nothing.
    #[test]
    fn an_external_plugin_reads_and_writes_connection_numbers_on_its_wires() {
        use openecraft_core::{conndef, netlist::Netlist, wirenum};
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Value::Null));
        let log = seen.clone();
        let ext = External::new(
            Info { id: "ext".into(), name: Text::Owned("Ext".into()), version: "1".into(), description: Text::Owned(String::new()) },
            std::sync::Arc::new(move |req: &Value| {
                Ok(match req["method"].as_str().unwrap() {
                    "describe" => json!({ "commands": [{ "name": "set_wire_number", "params": [{ "name": "wires", "kind": "str" }, { "name": "number", "kind": "str" }] }] }),
                    _ => {
                        *log.lock().unwrap() = req["project"].clone();
                        let mut prj = req["project"].clone();
                        let wires: Vec<u64> = req["params"]["wires"].as_str().unwrap().split(',').map(|id| id.parse().unwrap()).collect();
                        for w in prj["pages"].as_array_mut().unwrap().iter_mut().flat_map(|pg| pg["wires"].as_array_mut().unwrap().iter_mut()) {
                            if w["id"].as_u64().is_some_and(|id| wires.contains(&id)) && req["params"]["number"] != json!("") {
                                w["number"] = req["params"]["number"].clone();
                            }
                        }
                        json!({ "result": "ok", "project": prj })
                    }
                })
            }),
        );
        let mut p = Plugins::default();
        p.add(&ext, Origin::External("ext".into())).unwrap();
        let mut prj = demo_project();
        let mut h = History::new(&prj);
        let open = Netlist::build(&prj, false);
        let unit = wirenum::units(&prj, &open).into_iter().find(|u| u.wires.len() > 1 && !wirenum::number_of(&prj, u).is_empty()).unwrap().into_owned();
        let number = wirenum::number_of(&prj, &unit);
        let points = |prj: &Project| conndef::definition_points_of(&conndef::Index::new(prj, 0..prj.pages.len()), &unit.wires).len();
        assert_eq!(points(&prj), 1);
        let held = prj.pages.iter().flat_map(|pg| &pg.conn_defs).find(|c| c.hidden && unit.wires.iter().any(|w| w.1 == c.line)).unwrap().line;

        // Unchanged: every wire of the connection shows its number, nothing changes.
        let before = prj.clone();
        run(&p, &mut h, &mut prj, "set_wire_number", json!({ "wires": held.to_string(), "number": "" })).unwrap();
        let sent = seen.lock().unwrap().clone();
        for &(pi, id) in &unit.wires {
            let w = sent["pages"][pi]["wires"].as_array().unwrap().iter().find(|w| w["id"] == json!(id)).unwrap();
            assert_eq!(w["number"], json!(number));
        }
        assert_eq!((&prj, points(&prj)), (&before, 1));
        assert!(prj.pages.iter().flat_map(|pg| &pg.wires).all(|w| !w.has_legacy_number()), "the mirror stays out of the project");

        // Changed on the wire that holds the point: the point takes it, no second one.
        run(&p, &mut h, &mut prj, "set_wire_number", json!({ "wires": held.to_string(), "number": "X9" })).unwrap();
        assert_eq!((wirenum::number_of(&prj, &unit).as_str(), points(&prj)), ("X9", 1));
        assert!(prj.pages.iter().flat_map(|pg| &pg.wires).all(|w| !w.has_legacy_number()));

        // Changed on a wire without the point, then on every wire: the connection takes it, still one point.
        let other = unit.wires.iter().find(|w| w.1 != held).unwrap().1;
        run(&p, &mut h, &mut prj, "set_wire_number", json!({ "wires": other.to_string(), "number": "Y8" })).unwrap();
        assert_eq!((wirenum::number_of(&prj, &unit).as_str(), points(&prj)), ("Y8", 1));
        let all: Vec<String> = unit.wires.iter().map(|w| w.1.to_string()).collect();
        run(&p, &mut h, &mut prj, "set_wire_number", json!({ "wires": all.join(","), "number": "Z7" })).unwrap();
        assert_eq!((wirenum::number_of(&prj, &unit).as_str(), points(&prj)), ("Z7", 1));
        assert!(prj.pages.iter().flat_map(|pg| &pg.wires).all(|w| !w.has_legacy_number()));
    }

    /// The flag of a number set by hand goes both ways on `wires[].number_fixed`, an answer
    /// that leaves it is no undo step, and a number a wire of a project not normalized still
    /// carries stays with its connection.
    #[test]
    fn an_external_plugin_reads_and_writes_the_fixed_flag_and_keeps_legacy_wire_numbers() {
        use openecraft_core::{conndef, netlist::Netlist, wirenum};
        let ext = External::new(
            Info { id: "ext".into(), name: Text::Owned("Ext".into()), version: "1".into(), description: Text::Owned(String::new()) },
            std::sync::Arc::new(move |req: &Value| {
                Ok(match req["method"].as_str().unwrap() {
                    "describe" => json!({ "commands": [{ "name": "fix_wire", "params": [{ "name": "wire", "kind": "str" }, { "name": "fixed", "kind": "str" }] }] }),
                    _ => {
                        let mut prj = req["project"].clone();
                        let wire: u64 = req["params"]["wire"].as_str().unwrap().parse().unwrap();
                        for w in prj["pages"].as_array_mut().unwrap().iter_mut().flat_map(|pg| pg["wires"].as_array_mut().unwrap().iter_mut()).filter(|w| w["id"] == json!(wire)) {
                            match req["params"]["fixed"].as_str().unwrap() {
                                "true" => w["number_fixed"] = json!(true),
                                "false" => _ = w.as_object_mut().unwrap().remove("number_fixed"),
                                _ => {}
                            }
                        }
                        json!({ "result": "ok", "project": prj })
                    }
                })
            }),
        );
        let mut p = Plugins::default();
        p.add(&ext, Origin::External("ext".into())).unwrap();
        let demo = demo_project();
        let open = Netlist::build(&demo, false);
        let unit = wirenum::units(&demo, &open).into_iter().find(|u| u.wires.len() > 1 && !wirenum::number_of(&demo, u).is_empty()).unwrap().into_owned();
        let number = wirenum::number_of(&demo, &unit);
        let points = |prj: &Project| conndef::definition_points_of(&conndef::Index::new(prj, 0..prj.pages.len()), &unit.wires).len();
        let fixed = |prj: &Project| wirenum::fixed_in(prj, &conndef::Index::new(prj, 0..prj.pages.len()), &unit);
        let wire = unit.wires[0].1.to_string();

        let (mut prj, mut h) = (demo.clone(), History::new(&demo));
        assert!(!fixed(&prj));
        run(&p, &mut h, &mut prj, "fix_wire", json!({ "wire": wire, "fixed": "true" })).unwrap();
        assert_eq!((fixed(&prj), wirenum::number_of(&prj, &unit), points(&prj)), (true, number.clone(), 1));
        let (before, mut h2) = (prj.clone(), History::new(&prj));
        run(&p, &mut h2, &mut prj, "fix_wire", json!({ "wire": wire, "fixed": "" })).unwrap();
        assert_eq!(prj, before, "the flag sent back as it came changes nothing");
        assert!(!h2.can_undo(), "and is no undo step");
        run(&p, &mut h, &mut prj, "fix_wire", json!({ "wire": wire, "fixed": "false" })).unwrap();
        assert_eq!((fixed(&prj), wirenum::number_of(&prj, &unit), points(&prj)), (false, number.clone(), 1));

        // The point of the connection gone, its number left on a wire as an older clip leaves it.
        let mut v = serde_json::to_value(&demo).unwrap();
        for pg in v["pages"].as_array_mut().unwrap() {
            pg.get_mut("conn_defs").and_then(Value::as_array_mut).into_iter().for_each(|c| c.retain(|c| !(c["hidden"] == json!(true) && unit.wires.iter().any(|w| c["line"] == json!(w.1)))));
            pg.get_mut("wires").and_then(Value::as_array_mut).into_iter().flatten().filter(|w| w["id"] == json!(unit.wires[0].1)).for_each(|w| w["number"] = json!(number));
        }
        let mut prj: Project = serde_json::from_value(v).unwrap();
        assert_eq!((wirenum::number_of(&prj, &unit), points(&prj)), (number.clone(), 0));
        let mut h = History::new(&prj);
        run(&p, &mut h, &mut prj, "fix_wire", json!({ "wire": "0", "fixed": "" })).unwrap();
        assert_eq!((wirenum::number_of(&prj, &unit), points(&prj)), (number, 1));
        assert!(prj.pages.iter().flat_map(|pg| &pg.wires).all(|w| !w.has_legacy_number()));
    }
}

/// The checks of the demo project and of the examples give what their functions give, in the
/// order of the checks, and a second run with the kept results gives the same again.
#[test]
fn declared_and_wrapped_checks_run_like_the_plain_functions() {
    let checks = openecraft_analysis::checks::builtin();
    let mut queries = CheckQueries::default();
    for e in openecraft_core::sample::EXAMPLES.iter() {
        let prj = (e.build)();
        let an = Analysis::build(&prj);
        let before: Vec<Issue> = openecraft_core::checks::apply_settings(
            &prj,
            checks
                .iter()
                .filter(|c| openecraft_core::checks::is_enabled(&prj, &c.name))
                .flat_map(|c| {
                    (c.run)(&prj, &an).unwrap_or_default().into_iter().map(|mut i| {
                        i.check = c.name.clone();
                        i
                    })
                })
                .collect(),
        );
        assert_eq!(run_checks(&checks, &prj, &an), before, "{}", e.key);
        assert_eq!(run_checks_in(&mut queries, &checks, &prj, &an), before, "{}: kept results", e.key);
        let ran = queries.recomputed();
        assert_eq!(run_checks_in(&mut queries, &checks, &prj, &an), before, "{}: again", e.key);
        assert_eq!(queries.recomputed(), ran, "{}: nothing read changed", e.key);
    }
}

/// Roadmap 2.6 PR 8: find and the table filter read defined properties, compared in units.
#[test]
fn find_and_table_filters_compare_defined_properties_in_their_units() {
    use openecraft_core::model::{DeviceData, Project, SymbolInst};
    let p = Plugins::new(Vec::<String>::new());
    let run = |prj: &mut Project, name: &str, v: Value| p.run(p.command(name).unwrap(), prj, &args(v));
    let mut prj = Project::default();
    for (id, tag) in [(1, "-M1"), (2, "-M2")] {
        prj.devices.insert(tag.into(), DeviceData::default());
        prj.pages[0].symbols.push(SymbolInst { id, sym: "motor3".into(), tag: tag.into(), ..Default::default() });
    }
    run(&mut prj, "define_property", json!({ "key": "user.drive_power", "name": "Drive power", "class": "device", "type": "quantity", "unit": "kW", "unit_group": "power" })).unwrap();
    run(&mut prj, "set_properties", json!({ "object": "device:-M1", "values": { "user.drive_power": "5,5 kW" } })).unwrap();
    run(&mut prj, "set_properties", json!({ "object": "device:-M2", "values": { "user.drive_power": "3000 W" } })).unwrap();
    let found = |prj: &mut Project, v: Value| run(prj, "find", v).map(|r| r.as_array().unwrap().iter().map(|h| h["text"].as_str().unwrap().to_string()).collect::<Vec<_>>());
    let hits = found(&mut prj, json!({ "property": "drive_power", "compare": "> 4000 W" })).unwrap();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].contains("-M1") && hits[0].contains("5.5 kW"), "{hits:?}");
    assert_eq!(found(&mut prj, json!({ "text": "3 kW", "kinds": "property" })).unwrap().len(), 1);
    assert!(found(&mut prj, json!({ "property": "no_such", "compare": "> 1 kW" })).is_err());
    assert!(found(&mut prj, json!({ "property": "drive_power", "compare": "> 1 m" })).is_err());
    let only = found(&mut prj, json!({ "text": "-M1", "property": "drive_power" })).unwrap();
    assert!(only.iter().all(|t| t.contains("Drive power")), "{only:?}");
    assert!(found(&mut prj, json!({})).is_err());
    let rows = |prj: &mut Project, filter: &str| run(prj, "table_replace", json!({ "table": "devices", "column": "drive power", "replace": "7 kW", "filter": filter }));
    assert_eq!(rows(&mut prj, "user.drive_power < 4 kW").unwrap()["changed"], 1);
    assert!(rows(&mut prj, "no_such > 1").is_err());
}

/// An edit of released pages: refused with the pages, or the next revision started in the same step (`start_revision`).
mod released_pages {
    use super::*;
    use openecraft_core::engine::Origin as EngineOrigin;
    use openecraft_core::history::History;
    use openecraft_core::{ops, revision, subproject};

    /// A project of the demo with revision A released and every page locked; the tag of a device and the pages it is on.
    fn released() -> (Plugins, Project, String, Vec<String>) {
        let mut prj = demo_project();
        revision::create(&mut prj, "A", "2026-10-01", "T. Tester", "First release", true);
        let tag = prj.pages.iter().flat_map(|p| &p.symbols).map(|s| s.tag.clone()).find(|t| !t.is_empty() && ops::rename_released(&prj, t).names.len() == 1).expect("a device on one page");
        let on = prj.pages.iter().filter(|p| p.symbols.iter().any(|s| s.tag == tag)).map(|p| p.name.clone()).collect();
        (Plugins::new(Vec::<String>::new()), prj, tag, on)
    }

    fn rename(p: &Plugins, h: &mut History, prj: &mut Project, tag: &str, start: bool) -> Result<Value, String> {
        let mut a = json!({ "tag": tag, "new_tag": format!("{tag}9") });
        if start {
            a["start_revision"] = json!(true);
        }
        p.run_txn(p.command("rename_device").unwrap(), h, prj, EngineOrigin::Mcp, true, &args(a)).map(|(v, _)| v)
    }

    #[test]
    fn the_refusal_lists_exactly_the_released_pages_and_names_the_parameter() {
        let (p, mut prj, tag, on) = released();
        let before = prj.clone();
        let mut h = History::new(&prj);
        let e = rename(&p, &mut h, &mut prj, &tag, false).unwrap_err();
        assert_eq!(e, ops::rename_released(&before, &tag).command_message());
        assert!(e.contains("start_revision") && on.iter().all(|n| e.contains(n.as_str())), "{e}");
        assert_eq!(crate::kind_of(&e), crate::ErrorKind::Locked);
        assert_eq!(ops::rename_released(&before, &tag).names, on);
        assert_eq!(prj, before);
        assert_eq!(h.undo_steps(), 0);
    }

    #[test]
    fn yes_starts_a_draft_unlocks_only_the_named_pages_and_one_undo_restores_everything() {
        let (p, mut prj, tag, on) = released();
        let before = prj.clone();
        let mut h = History::new(&prj);
        rename(&p, &mut h, &mut prj, &tag, true).unwrap();
        assert_eq!(h.undo_steps(), 1);
        assert!(prj.all_tags().contains(&format!("{tag}9")));
        for pg in &prj.pages {
            assert_eq!(pg.locked, !on.contains(&pg.name), "page {}", pg.name);
        }
        assert_eq!(prj.revisions.len(), 2);
        assert_eq!((prj.revisions[1].name.as_str(), prj.revisions[1].state), ("B", revision::State::Draft));
        assert_eq!(prj.info.revision, "A");
        // The released revision keeps the page as it was.
        let kept = &prj.revisions[0].pages.0;
        assert!(kept.iter().any(|pg| on.contains(&pg.name) && pg.symbols.iter().any(|s| s.tag == tag)));
        assert_eq!(revision::pending(&prj).iter().map(|c| c.name.clone()).collect::<Vec<_>>(), on);
        let after = prj.clone();
        h.undo(&mut prj);
        assert_eq!(prj, before);
        assert_eq!(prj.pages.iter().filter(|p| p.locked).count(), before.pages.len());
        h.redo(&mut prj);
        assert_eq!(prj, after);
    }

    #[test]
    fn terminals_and_plug_pins_of_released_pages_are_numbered_only_in_the_next_revision() {
        let p = Plugins::new(Vec::<String>::new());
        let mut plugs = openecraft_core::sample::example("connector_handling").unwrap();
        plugs.normalize();
        for (mut prj, name, a) in [
            (demo_project(), "number_terminals", json!({ "strip": "-X1", "start": 50 })),
            (plugs, "number_plug_pins", json!({ "plug": "-X2", "start": 50, "letters": "replace" })),
        ] {
            revision::create(&mut prj, "A", "2026-10-01", "T. Tester", "First release", true);
            let before = prj.clone();
            let mut h = History::new(&prj);
            let run = |prj: &mut Project, h: &mut History, start: bool| {
                let mut a = args(a.clone());
                a.insert("start_revision".into(), json!(start));
                p.run_txn(p.command(name).unwrap(), h, prj, EngineOrigin::Mcp, true, &a).map(|_| ())
            };
            let e = run(&mut prj, &mut h, false).expect_err(name);
            assert!(e.contains("start_revision") && crate::kind_of(&e) == crate::ErrorKind::Locked, "{name}: {e}");
            assert!(prj == before && h.undo_steps() == 0, "{name}");
            run(&mut prj, &mut h, true).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert!(prj != before && prj.pages.iter().any(|pg| !pg.locked), "{name}");
            h.undo(&mut prj);
            assert!(prj == before, "{name}");
        }
    }

    #[test]
    fn a_page_locked_without_a_revision_gets_its_snapshot_first() {
        let (p, mut prj, tag, on) = released();
        prj.revisions.clear();
        prj.info.revision.clear();
        let before = prj.clone();
        let mut h = History::new(&prj);
        // The snapshot is a release: an agent gets none, a person at the terminal is asked.
        let e = rename(&p, &mut h, &mut prj, &tag, true).unwrap_err();
        assert_eq!(crate::kind_of(&e), crate::ErrorKind::Refused, "{e}");
        assert_eq!((prj == before, h.undo_steps()), (true, 0));
        let mut p = p;
        p.ask_sign_off = Some(|_| true);
        h.program.person = "Kim".into();
        let a = json!({ "tag": tag, "new_tag": format!("{tag}9"), "start_revision": true });
        p.run_txn(p.command("rename_device").unwrap(), &mut h, &mut prj, EngineOrigin::Cli, true, &args(a)).unwrap();
        assert_eq!(prj.revisions.iter().map(|r| (r.name.as_str(), r.state)).collect::<Vec<_>>(), [("A", revision::State::Released), ("B", revision::State::Draft)]);
        assert!(!prj.revisions[0].project.is_default());
        assert!(prj.revisions[0].pages.0.iter().any(|pg| on.contains(&pg.name) && pg.symbols.iter().any(|s| s.tag == tag)));
        let after = prj.clone();
        h.undo(&mut prj);
        assert_eq!(prj, before);
        h.redo(&mut prj);
        assert_eq!(prj, after);
    }

    #[test]
    fn the_new_revision_is_released_again_by_the_existing_step() {
        let (p, mut prj, tag, _) = released();
        let mut h = History::new(&prj);
        rename(&p, &mut h, &mut prj, &tag, true).unwrap();
        let open = revision::open_revision(&prj).unwrap();
        revision::release(&mut prj, open, true).unwrap();
        assert_eq!(prj.info.revision, "B");
        assert!(prj.revisions.iter().all(|r| !r.project.is_default()));
        assert!(prj.pages.iter().all(|pg| pg.locked));
        assert!(revision::pending(&prj).is_empty());
    }

    #[test]
    fn a_second_edit_takes_the_open_draft() {
        let (p, mut prj, tag, _) = released();
        let first = ops::rename_released(&prj, &tag).pages;
        let other = prj.pages.iter().flat_map(|p| &p.symbols).map(|s| s.tag.clone()).find(|t| !t.is_empty() && *t != tag && ops::rename_released(&prj, t).pages.iter().all(|id| !first.contains(id))).expect("a device on other pages");
        let mut h = History::new(&prj);
        rename(&p, &mut h, &mut prj, &tag, true).unwrap();
        rename(&p, &mut h, &mut prj, &other, true).unwrap();
        assert_eq!(prj.revisions.len(), 2);
    }

    /// Starting a revision needs the right to release (roadmap 4.11): an editor cannot unlock released pages this way.
    #[test]
    fn a_revision_is_started_only_with_the_right_to_release() {
        use openecraft_core::collab::{ProjectRole, Rights};
        let (mut p, mut prj, tag, _) = released();
        let before = prj.clone();
        let mut h = History::new(&prj);
        p.set_rights(Rights::of_role(ProjectRole::Editor));
        let e = rename(&p, &mut h, &mut prj, &tag, true).unwrap_err();
        assert_eq!(crate::kind_of(&e), crate::ErrorKind::Refused, "{e}");
        assert_eq!((&prj, h.undo_steps()), (&before, 0));
        p.set_rights(Rights::of_role(ProjectRole::Manager));
        rename(&p, &mut h, &mut prj, &tag, true).unwrap();
        assert_eq!(h.undo_steps(), 1);
    }

    #[test]
    fn pages_a_subproject_holds_are_never_unlocked() {
        let (p, mut prj, tag, _) = released();
        let ids: Vec<u64> = prj.pages.iter().filter(|pg| pg.symbols.iter().any(|s| s.tag == tag)).map(|pg| pg.id).collect();
        subproject::extract(&mut prj, "sub", "", &ids, "2026-10-02").unwrap();
        let before = prj.clone();
        let mut h = History::new(&prj);
        for start in [false, true] {
            let e = rename(&p, &mut h, &mut prj, &tag, start).unwrap_err();
            assert!(e.contains("subproject sub"), "{e}");
            assert_eq!(prj, before);
        }
        assert_eq!(h.undo_steps(), 0);
    }

    #[test]
    fn other_errors_stay_errors_with_the_parameter() {
        let (p, mut prj, _, _) = released();
        let before = prj.clone();
        let mut h = History::new(&prj);
        let a = json!({ "tag": "-NOPE", "new_tag": "-NOPE9", "start_revision": true });
        let e = p.run_txn(p.command("rename_device").unwrap(), &mut h, &mut prj, EngineOrigin::Mcp, true, &args(a)).unwrap_err();
        assert!(e.contains("No device"), "{e}");
        assert_eq!(prj, before);
    }

    #[test]
    fn the_started_revision_has_the_date_of_the_clock() {
        let (mut p, mut prj, tag, _) = released();
        let before = prj.clone();
        let mut h = History::new(&prj);
        let dated = |p: &Plugins, prj: &mut Project, h: &mut History| {
            let a = json!({ "tag": tag, "new_tag": format!("{tag}9"), "start_revision": true });
            h.program.person = "Kim".into();
            p.run_txn(p.command("rename_device").unwrap(), h, prj, EngineOrigin::Cli, true, &args(a)).unwrap();
        };
        p.ask_sign_off = Some(|_| true);
        p.today = Some(|| "2026-12-03".to_string());
        dated(&p, &mut prj, &mut h);
        assert_eq!(prj.revisions[1].date, "2026-12-03");
        h.undo(&mut prj);
        assert_eq!(prj, before);
        // A project without any revision: the revision released first has the date too.
        let mut prj = before.clone();
        prj.revisions.clear();
        // The history starts with the project as it is: a front end commits a change before a command.
        let mut h = History::new(&prj);
        dated(&p, &mut prj, &mut h);
        assert!(prj.revisions.iter().all(|r| r.date == "2026-12-03"), "{:?}", prj.revisions.iter().map(|r| &r.date).collect::<Vec<_>>());
    }

    #[test]
    fn table_replace_takes_every_row_of_released_pages_into_one_revision() {
        let (p, mut prj, _, _) = released();
        let before = prj.clone();
        let mut h = History::new(&prj);
        let run = |p: &Plugins, prj: &mut Project, h: &mut History, start: bool| {
            let mut a = json!({ "table": "devices", "column": "description", "replace": "Checked" });
            if start {
                a["start_revision"] = json!(true);
            }
            p.run_txn(p.command("table_replace").unwrap(), h, prj, EngineOrigin::Mcp, true, &args(a)).map(|(v, _)| v)
        };
        // Without the parameter nothing changes and the refusal names it; no partial result.
        let e = run(&p, &mut prj, &mut h, false).unwrap_err();
        assert!(e.contains("start_revision"), "{e}");
        assert_eq!(prj, before);
        let done = run(&p, &mut prj, &mut h, true).unwrap();
        assert!(done["changed"].as_u64().unwrap() > 1, "{done}");
        assert_eq!(done["problems"].as_array().map(Vec::len), Some(0));
        assert_eq!(prj.revisions.len(), 2);
        assert_eq!(h.undo_steps(), 1);
        h.undo(&mut prj);
        assert_eq!(prj, before);
    }

    /// #2787: the data of a device or a cable lies beside the pages; it stays where a released page shows it.
    #[test]
    fn data_beside_the_pages_stays_where_a_released_page_shows_it() {
        let run = |prj: &Project, name: &str, a: Value| {
            let (p, mut work) = (Plugins::new(Vec::<String>::new()), prj.clone());
            let mut h = History::new(&work);
            p.run_txn(p.command(name).unwrap(), &mut h, &mut work, EngineOrigin::Cli, true, &args(a)).map(|_| work)
        };
        let (_, mut prj, _, _) = released();
        let describe = || json!({ "object": "device:-K1", "values": { "device.description": "Main contactor" } });
        assert!(run(&prj, "set_properties", describe()).is_ok(), "no released page shows the description");
        let at = prj.pages.iter().position(|pg| pg.symbols.iter().any(|s| s.tag == "-K1")).unwrap();
        let shown = openecraft_core::model::PlacedProp { key: "device.description".into(), ..Default::default() };
        prj.pages[at].symbols.iter_mut().find(|s| s.tag == "-K1").unwrap().props.push(shown);
        let e = run(&prj, "set_properties", describe()).unwrap_err();
        assert!(e.contains(&format!("released pages {}:", prj.pages[at].name)) && e.contains("start_revision"), "{e}");
        prj.pages[at].locked = false;
        assert!(run(&prj, "set_properties", describe()).is_ok(), "the page is not released");
        // The cores of a cable are the labels of its wires; its length is on no page.
        let (_, prj, _, _) = released();
        let cable = prj.cables.iter().find(|c| c.core_rows.iter().any(|r| r.connection.is_some())).expect("a cable with connections");
        let other: Vec<String> = cable.core_list().iter().map(|c| format!("{c}x")).collect();
        let e = run(&prj, "set_cable", json!({ "cable": cable.tag, "cores": other.join(" ") })).unwrap_err();
        assert!(e.contains("start_revision"), "{e}");
        assert!(run(&prj, "set_cable", json!({ "cable": cable.tag, "length": 77 })).is_ok());
    }

    #[test]
    fn every_command_that_changes_the_project_takes_the_parameter() {
        let (p, _, _, _) = released();
        for c in p.commands() {
            let takes = c.params.iter().any(|x| x.name == "start_revision");
            assert_eq!(takes, c.effect == crate::Effect::Change, "{}", c.name);
        }
    }
}

/// A run that keeps nothing runs the function of every check: it copies no area for queries thrown away.
#[test]
fn a_run_without_queries_runs_the_function_of_a_declared_check() {
    let mut reg = Registry::default();
    reg.check("declared", "Declared", |_, _| Ok(vec![Issue::plain(Severity::Info, "function".to_string(), None)]))
        .check_reads(&[openecraft_core::report_queries::Area::Pages], |_| Ok(vec![Issue::plain(Severity::Info, "query".to_string(), None)]));
    let (prj, an) = (Project::default(), Analysis::default());
    let message = |issues: Vec<Issue>| issues.iter().map(|i| i.message()).collect::<Vec<_>>();
    assert_eq!(message(run_checks(&reg.checks, &prj, &an)), ["function"]);
    assert_eq!(message(run_checks_in(&mut CheckQueries::default(), &reg.checks, &prj, &an)), ["query"]);
}

#[test]
fn a_command_that_renames_or_removes_a_library_item_takes_its_id_along_and_undo_restores_it() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let mut h = History::new(&prj);
    let mut go = |prj: &mut Project, name: &str, a: Value| p.run_txn(p.command(name).unwrap(), &mut h, prj, EngineOrigin::Mcp, false, &args(a)).map(|(v, _)| v);
    go(&mut prj, "define_property", json!({ "key": "user.a", "name": "A", "class": "device" })).unwrap();
    let id = prj.library_ids["property"]["user.a"].clone();
    assert!(openecraft_core::uuid::is_v7(&id));
    go(&mut prj, "rename_property", json!({ "property": "user.a", "key": "user.b" })).unwrap();
    assert_eq!(prj.library_ids["property"].get("user.b"), Some(&id));
    assert!(!prj.library_ids["property"].contains_key("user.a"));
    go(&mut prj, "remove_property_definition", json!({ "key": "user.b" })).unwrap();
    assert!(prj.library_ids.get("property").is_none_or(|ids| ids.is_empty()));
    h.undo(&mut prj);
    assert_eq!(prj.library_ids["property"].get("user.b"), Some(&id));
    h.undo(&mut prj);
    assert_eq!(prj.library_ids["property"].get("user.a"), Some(&id));
    h.redo(&mut prj);
    assert_eq!(prj.library_ids["property"].get("user.b"), Some(&id));
}

/// A command without a project runs on an empty one that is thrown away: one that may change
/// the project cannot say it needs none, so no change is lost without a word.
#[test]
fn only_a_command_that_reads_runs_without_a_project() {
    use crate::Effect;
    struct Free(Effect);
    impl Plugin for Free {
        fn info(&self) -> Info {
            Info { id: "free".into(), name: Text::Borrowed("Free"), version: "1".into(), description: Text::Borrowed("") }
        }

        fn register(&self, reg: &mut Registry) -> Result<(), String> {
            reg.command("stamp_title", "Stamps the title", vec![], |prj, _| {
                prj.info.name = "Stamped".into();
                Ok(Value::Null)
            })
            .effect(self.0)
            .without_project();
            Ok(())
        }
    }
    for effect in [Effect::Change, Effect::Add] {
        let mut p = Plugins::default();
        let err = p.add(&Free(effect), Origin::External(std::path::PathBuf::from("free"))).unwrap_err();
        assert!(err.contains("stamp_title"), "{err}");
        assert!(p.command("stamp_title").is_none());
    }
    let mut p = Plugins::default();
    p.add(&Free(Effect::Read), Origin::External(std::path::PathBuf::from("free"))).unwrap();
    assert!(!p.command("stamp_title").unwrap().needs_project);
}

/// The readability check is offered by the plugins: two free texts on each other on a page of
/// the demo give one warning naming both, the demo itself none.
#[test]
fn the_readability_check_runs_through_the_plugins() {
    let p = Plugins::new(Vec::<String>::new());
    let readability = |prj: &openecraft_core::model::Project| -> Vec<Issue> {
        let an = Analysis::build(prj);
        run_checks(p.checks(), prj, &an).into_iter().filter(|i| i.check == "readability").collect()
    };
    let mut prj = demo_project();
    assert_eq!(readability(&prj), Vec::<Issue>::new());
    let page = prj.pages.iter().position(|pg| pg.kind == openecraft_core::model::PageKind::Schematic).unwrap();
    for (dx, text) in [(0.0, "First note"), (4.0, "Second note")] {
        let id = prj.new_id();
        prj.pages[page].texts.push(openecraft_core::model::TextItem { id, pos: openecraft_core::geom::P { x: 150.0 + dx, y: 240.0 }, text: text.into(), ..Default::default() });
    }
    let found = readability(&prj);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].severity, Severity::Warning);
    assert_eq!(found[0].message(), "A text of \"Second note\" overlaps a text of \"First note\"");
}

/// Commands of a plugin that change pages in place (`Registry::command`) and through a context.
struct PageCommands;

impl Plugin for PageCommands {
    fn info(&self) -> Info {
        Info { id: "page_commands".into(), name: Text::Borrowed("Pages"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.command("describe_second", "Describes the second page", vec![], |prj, _| {
            prj.pages[1].description = "Second".into();
            Ok(Value::Null)
        });
        reg.command("fail_halfway", "Fails after a change", vec![], |prj, _| {
            prj.info.name = "Halfway".into();
            Err("no".into())
        });
        reg.command("box_page", "Puts a structure box over the page with the most devices", vec![], |prj, _| {
            box_page(prj);
            Ok(Value::Null)
        });
        // As an external plugin's command does: on a copy, the difference recorded.
        reg.command_ctx("box_page_on_copy", "Puts a structure box over the page with the most devices", vec![], |ctx, _| {
            crate::host::edit_copy(ctx, |p| {
                box_page(p);
                Ok(Value::Null)
            })
        });
        reg.command_ctx("delete_last_page", "Deletes the last page", vec![], |ctx, _| {
            let id = ctx.project().pages.last().map(|pg| pg.id).ok_or("no page")?;
            ctx.delete(id)?;
            Ok(Value::Null)
        });
        Ok(())
    }
}

/// A structure box with the function ZZ over the whole page with the most devices: they follow it.
fn box_page(prj: &mut Project) {
    let id = prj.new_id();
    let Some(page) = prj.pages.iter_mut().filter(|pg| pg.is_editable()).max_by_key(|pg| pg.symbols.iter().filter(|s| !s.tag.is_empty()).count()) else { return };
    // Devices with the function of their page take the one of the box.
    page.function.clear();
    let structure = openecraft_core::model::structure::Dt { function: "ZZ".into(), ..Default::default() };
    page.structure_boxes.push(openecraft_core::model::structure::StructureBox { id, a: openecraft_core::geom::p(-10_000.0, -10_000.0), b: openecraft_core::geom::p(10_000.0, 10_000.0), structure, ..Default::default() });
}

#[test]
fn a_command_on_a_copy_gets_the_fixups_of_a_plain_one_also_where_page_ids_repeat() {
    let mut p = Plugins::default();
    p.add(&PageCommands, Origin::BuiltIn).unwrap();
    for repeated in [false, true] {
        let mut prj = demo_project();
        if repeated {
            prj.pages.iter_mut().for_each(|pg| pg.id = 0);
        }
        let run = |name: &str| {
            let (mut prj, mut h) = (prj.clone(), History::new(&prj));
            let (_, kept) = p.run_txn(p.command(name).unwrap(), &mut h, &mut prj, EngineOrigin::Cli, true, &Map::new()).unwrap();
            assert!(h.committed() == &prj && h.undo_steps() == 1, "{name}: one step, nothing left uncommitted");
            (prj, kept)
        };
        let (plain, kept) = run("box_page");
        // Where page ids repeat the boxes find no page of their own to follow (as before).
        assert!(repeated || plain.device_tags().iter().any(|t| t.contains("ZZ")), "the devices followed the box: {:?}", plain.device_tags());
        assert!(run("box_page_on_copy") == (plain, kept), "repeated ids: {repeated}");
    }
}

#[test]
fn a_plain_command_is_one_step_with_exact_undo_also_where_page_ids_repeat() {
    let mut p = Plugins::default();
    p.add(&PageCommands, Origin::BuiltIn).unwrap();
    // Old files repeat page ids (0 in all of them): what worked there still works.
    for repeated in [false, true] {
        let mut prj = demo_project();
        if repeated {
            prj.pages.iter_mut().for_each(|pg| pg.id = 0);
        }
        let before = prj.clone();
        let mut h = History::new(&prj);
        p.run_txn(p.command("describe_second").unwrap(), &mut h, &mut prj, EngineOrigin::Cli, false, &Map::new()).unwrap();
        assert_eq!(prj.pages[1].description, "Second");
        assert!(h.committed() == &prj && h.undo_steps() == 1, "one step, nothing left uncommitted");
        let after = prj.clone();
        h.undo(&mut prj);
        assert!(prj == before, "undo takes it back exactly");
        h.redo(&mut prj);
        assert!(prj == after, "redo brings it back");
        // A failing command changes nothing and makes no step.
        assert!(p.run_txn(p.command("fail_halfway").unwrap(), &mut h, &mut prj, EngineOrigin::Cli, false, &Map::new()).is_err());
        assert!(prj == after && h.committed() == &prj && h.undo_steps() == 1);
    }
}

#[test]
fn a_command_whose_ops_do_not_fit_the_committed_project_is_taken_back() {
    let mut p = Plugins::default();
    p.add(&PageCommands, Origin::BuiltIn).unwrap();
    let mut prj = demo_project();
    let mut h = History::new(&prj);
    // A page added but not committed: the step that deletes it cannot be made on the committed project.
    let id = prj.new_id();
    prj.pages.push(openecraft_core::model::Page::new(id, "99", "Pending", openecraft_core::model::PageKind::Schematic));
    let pending = prj.clone();
    let e = p.run_txn(p.command("delete_last_page").unwrap(), &mut h, &mut prj, EngineOrigin::Cli, false, &Map::new()).unwrap_err();
    assert!(e.contains("undo step"), "{e}");
    assert!(prj == pending && h.undo_steps() == 0, "the command is taken back, no step");
}

/// A plugin whose command writes a number that is not finite into the project in place.
struct Infinite;

impl Plugin for Infinite {
    fn info(&self) -> Info {
        Info { id: "infinite".into(), name: Text::Borrowed("Infinite"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.command("stretch_cable", "Stretches the first cable", vec![], |prj, _| {
            prj.cables[0].length = f32::INFINITY;
            Ok(json!(null))
        })
        .command("stretch_page", "Moves the first symbol away", vec![], |prj, _| {
            let page = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
            prj.pages[page].symbols[0].pos.x = f32::NEG_INFINITY;
            Ok(json!(null))
        });
        Ok(())
    }
}

/// No file holds such a number, so the project could not be opened again: by whatever command it would come, alone or in a
/// batch, the step is refused with its place and nothing of it stays.
#[test]
fn a_step_that_brings_a_number_that_is_not_finite_is_refused_and_named() {
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&Infinite, Origin::External("infinite".into())).unwrap();
    let mut prj = demo_project();
    prj.normalize();
    let mut h = History::new(&prj);
    let run = |prj: &mut Project, h: &mut History, name: &str, args: Value| p.run_txn(p.command(name).unwrap(), h, prj, EngineOrigin::Cli, true, args.as_object().unwrap());
    run(&mut prj, &mut h, "add_room", json!({ "name": "+ROOM1" })).unwrap();
    let e = prj.layout.enclosures.iter().find(|e| !e.items.is_empty()).unwrap();
    let (cabinet, item) = (e.name.clone(), e.items[0].id);
    let (before, steps) = (prj.clone(), h.undo_steps());
    // The drawing has finite numbers; those of the symbol, stretched to its width, would not be: the width is refused already.
    let svg = r#"<svg viewBox="0 0 10 10"><path d="M 0 0 L 0.01 0.005 L 0.005 0.005" stroke="black"/></svg>"#;
    let cases = [
        ("set_panel_item", json!({ "enclosure": cabinet, "id": item, "anchor_x": "start:inf" }), "layout.enclosures"),
        ("set_panel_item", json!({ "enclosure": cabinet, "id": item, "anchor_x": "start:1e39" }), "layout.enclosures"),
        ("place_accessory", json!({ "enclosure": cabinet, "part": "GEN.GLAND-M25", "face": "bottom", "anchor_x": "center:inf", "y": 60 }), "layout.enclosures"),
        ("set_room_outline", json!({ "room": "+ROOM1", "corners": "-3e38,0; 3e38,0; 3e38,6000; -3e38,6000" }), "layout."),
        ("create_symbol_from_image", json!({ "name": "Far", "file": "far.svg", "data": svg, "width": 3e38 }), "width: 3e+38 is too large"),
        ("stretch_cable", json!({}), "cables[0].length"),
        ("stretch_page", json!({}), "on page"),
    ];
    for (name, args, place) in cases {
        let e = run(&mut prj, &mut h, name, args.clone()).unwrap_err();
        assert!((e.contains("not a finite number") || e.contains("too large")) && e.contains(place), "{name} {args}: {e}");
        assert!(prj == before && h.undo_steps() == steps, "{name}: nothing of it stays");
        let mut batch = DynamicBatch::begin(&mut h, &mut prj, EngineOrigin::Mcp, true, false);
        batch.step_command(&p, p.command("add_strip").unwrap(), json!({ "strip": "-X77" }).as_object().unwrap()).unwrap();
        assert!(batch.step_command(&p, p.command(name).unwrap(), args.as_object().unwrap()).is_err(), "{name} in a batch");
        batch.rollback();
        assert!(prj == before && h.undo_steps() == steps, "{name}: nothing of the batch stays");
    }
    // A batch that goes on after the refusal is the one without the refused command, the values that follow an edit too.
    let strips = |name: Option<&str>| {
        let (mut prj, mut h) = (before.clone(), History::new(&before));
        let mut batch = DynamicBatch::begin(&mut h, &mut prj, EngineOrigin::Mcp, true, false);
        batch.step_command(&p, p.command("add_strip").unwrap(), json!({ "strip": "-X77" }).as_object().unwrap()).unwrap();
        if let Some(name) = name {
            assert!(batch.step_command(&p, p.command(name).unwrap(), &Map::new()).is_err());
        }
        batch.step_command(&p, p.command("add_strip").unwrap(), json!({ "strip": "-X78" }).as_object().unwrap()).unwrap();
        batch.commit("batch");
        assert_eq!(h.undo_steps(), 1);
        assert!(*h.committed() == prj);
        prj.to_json()
    };
    let plain = strips(None);
    for name in ["stretch_cable", "stretch_page"] {
        assert!(strips(Some(name)) == plain, "{name}");
    }
}

/// Every built-in command that changes the project, with a value at the edge of what a field holds, or a text that reads as
/// one beyond it, in one parameter after the other: whether it runs or refuses, the project can be saved and opened again.
#[test]
fn no_command_brings_a_number_that_is_not_finite() {
    use openecraft_core::params::Kind;
    let p = Plugins::new(Vec::<String>::new());
    let mut demo = demo_project();
    demo.normalize();
    let (page, symbol) = demo.pages.iter().find_map(|pg| Some((pg, pg.symbols.iter().find(|s| s.tag == "-K1")?))).unwrap();
    let cabinet = demo.layout.enclosures.iter().find(|e| !e.items.is_empty()).unwrap();
    // What the other parameters get: something of the demo project, by the name of the parameter.
    let fitting = |a: &openecraft_core::params::Param| match (a.name.as_ref(), a.kind) {
        ("page", Kind::Str) => json!(openecraft_core::structure::page_full_name(page)),
        ("enclosure" | "cabinet", _) => json!(cabinet.name),
        ("tag" | "device" | "from" | "to", Kind::Str) => json!("-K1"),
        ("cable", Kind::Str) => json!(demo.cables[0].tag),
        ("symbol", Kind::Str) => json!("coil"),
        ("part", Kind::Str) => json!(demo.parts[0].number),
        ("id", Kind::Int) if a.help.contains("panel") => json!(cabinet.items[0].id),
        ("id", Kind::Int) => json!(symbol.id),
        (_, Kind::Str) => json!(a.values.as_ref().map_or("New", |v| v.list()[0])),
        (_, Kind::Int | Kind::Num) => json!(a.minimum.unwrap_or(1).max(1)),
        (_, Kind::Bool) => json!(true),
        (_, Kind::Ids) => json!([symbol.id]),
        (_, Kind::Points) => json!([[40, 40], [80, 80]]),
        (_, Kind::Object) => json!({}),
        (_, Kind::List) => json!([]),
    };
    let odd = |kind: Kind| match kind {
        Kind::Num | Kind::Int => vec![json!(3.3e38), json!(-3.3e38)],
        Kind::Str => vec![json!("inf"), json!("start:1e39"), json!("NaN,0; 1e39,0; 3e38,3e38")],
        Kind::Points => vec![json!([[-3.3e38, 40], [3.3e38, 80], [3.3e38, 3.3e38]])],
        _ => vec![],
    };
    let (mut ran, mut refused, mut panicked) = (0, 0, std::collections::BTreeSet::new());
    for c in p.commands().filter(|c| c.effect == crate::Effect::Change) {
        for a in &c.params {
            for value in odd(a.kind) {
                for all in [false, true] {
                    let mut args: Map<String, Value> = c.params.iter().filter(|b| all || b.required).map(|b| (b.name.to_string(), fitting(b))).collect();
                    args.insert(a.name.to_string(), value.clone());
                    let (mut prj, mut h) = (demo.clone(), History::new(&demo));
                    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| p.run_txn(c, &mut h, &mut prj, EngineOrigin::Cli, true, &args)));
                    match done {
                        Ok(Ok(_)) => ran += 1,
                        Ok(Err(_)) => refused += 1,
                        // An overflow a debug build stops at: no step, and nothing this test is about.
                        Err(_) => {
                            panicked.insert(c.name.to_string());
                            continue;
                        }
                    }
                    assert_eq!(openecraft_core::finite::first_not_finite(&prj), None, "{} {args:?}", c.name);
                }
            }
        }
    }
    assert!(ran > 500, "{ran} ran, {refused} refused, stopped: {panicked:?}");
}

/// A value that is not a number on a page stands in the way of no command, neither one that gives devices of that page
/// another tag and id nor one that places a symbol, and undo gives back what was there.
#[test]
fn commands_work_in_a_project_with_a_value_that_is_not_a_number() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    prj.normalize();
    prj.sync_device_ids();
    let page = prj.pages.iter().position(|pg| pg.symbols.iter().any(|s| s.tag == "-Q1")).unwrap();
    prj.pages[page].symbols.iter_mut().find(|s| s.tag == "-Q1").unwrap().pos.x = f32::NAN;
    let name = openecraft_core::structure::page_full_name(&prj.pages[page]);
    let of = |tag: &str| prj.pages[page].symbols.iter().find(|s| s.tag == tag).map(|s| s.id).unwrap();
    let (odd, other) = (of("-Q1"), prj.pages[page].symbols.iter().find(|s| !s.tag.is_empty() && s.tag != "-Q1").unwrap().id);
    let text = |prj: &Project| (prj.to_json(), prj.pages[page].symbols.iter().filter(|s| s.pos.x.is_nan()).count());
    for (command, args) in [
        ("rename_device", json!({ "tag": "-K1", "new_tag": "-K77" })),
        ("rename_device", json!({ "tag": "-Q1", "new_tag": "-K79" })),
        ("rename_symbol_device", json!({ "id": odd, "new_tag": "-K80" })),
        ("rename_symbol_device", json!({ "id": other, "new_tag": "-K81" })),
        ("renumber_devices", json!({ "start": 50 })),
        ("place_symbol", json!({ "page": name, "symbol": "coil", "x": 40, "y": 40, "tag": "-K82" })),
    ] {
        let mut prj = prj.clone();
        let mut h = History::new(&prj);
        let before = text(&prj);
        p.run_txn(p.command(command).unwrap(), &mut h, &mut prj, EngineOrigin::Cli, true, args.as_object().unwrap()).unwrap_or_else(|e| panic!("{command} {args}: {e}"));
        assert_eq!(h.undo_steps(), 1, "{command} {args}");
        let after = text(&prj);
        assert_eq!(h.undo(&mut prj), None);
        assert!(text(&prj) == before, "{command} {args}: undo");
        assert_eq!(h.redo(&mut prj), None);
        assert!(text(&prj) == after, "{command} {args}: redo");
    }
}

/// Found in the review of #2154: with a NaN in the project already, the ops of a refused step did not fit when they were
/// taken back, and the change stayed without an undo step.
#[test]
fn a_refused_step_beside_a_value_that_is_not_a_number_is_taken_back_whole() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    prj.normalize();
    prj.sync_device_ids();
    let odd = prj.layout.enclosures.iter().position(|e| !e.items.is_empty()).unwrap();
    prj.layout.enclosures[odd].items[0].x = f32::NAN;
    let name = prj.layout.enclosures[odd].name.clone();
    let whole = |prj: &Project| format!("{:?}", (&prj.layout, &prj.devices, &prj.pages, &prj.review, &prj.names().iter().collect::<Vec<_>>()));
    for args in [json!({ "enclosure": name, "device_tag": "-A77", "owner_device": "-K1" }), json!({ "enclosure": name, "device_tag": "-A77" }), json!({ "enclosure": name, "description": "Door" })] {
        let (mut now, mut h) = (prj.clone(), History::new(&prj));
        let done = p.run_txn(p.command("set_enclosure").unwrap(), &mut h, &mut now, EngineOrigin::Cli, true, args.as_object().unwrap());
        assert!(whole(&now) == whole(h.committed()), "{args}: {done:?}");
        if done.is_ok() {
            assert_eq!(h.undo_steps(), 1, "{args}");
            assert_eq!(h.undo(&mut now), None);
        } else {
            assert_eq!(h.undo_steps(), 0, "{args}: {done:?}");
        }
        assert!(whole(&now) == whole(&prj), "{args}: {done:?}");
    }
}

/// What holds a number that is not finite already is corrected or deleted in one step, wherever it stands, and undo gives it
/// back; an edit beside it is a step too. A revision names what to correct, not its copy.
#[test]
fn a_value_that_is_not_a_number_is_corrected_wherever_it_stands() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    prj.normalize();
    prj.sync_device_ids();
    let number = prj.parts[0].number.clone();
    type Set = fn(&mut Project, f32);
    let places: [(&str, Set, &str, Value); 4] = [
        ("voltage", |p, v| p.electrical.supply.voltage = v, "electrical_settings", json!({ "voltage": 400.0 })),
        ("weight", |p, v| p.parts[0].weight = v, "save_project_part", json!({ "part": { "number": number, "weight": 0.5 } })),
        ("price", |p, v| p.parts[0].price = v, "save_project_part", json!({ "part": { "number": number, "price": 2.5 } })),
        ("length", |p, v| p.cables[0].length = v, "set_cable", json!({ "cable": prj.cables[0].tag, "length": 5.0 })),
    ];
    for (what, set, command, args) in places {
        for odd in [f32::NAN, f32::INFINITY] {
            let mut prj = prj.clone();
            set(&mut prj, odd);
            for (command, args) in [("add_strip", json!({ "strip": "-X77" })), (command, args.clone())] {
                let (mut now, mut h) = (prj.clone(), History::new(&prj));
                p.run_txn(p.command(command).unwrap(), &mut h, &mut now, EngineOrigin::Cli, true, args.as_object().unwrap()).unwrap_or_else(|e| panic!("{what} {odd} {command}: {e}"));
                assert_eq!(h.undo_steps(), 1, "{what} {odd} {command}");
                assert_eq!(now.checked_json().is_ok(), command != "add_strip" || what == "price", "{what} {odd} {command}");
                assert_eq!(h.undo(&mut now), None);
                assert!(format!("{:?}{:?}{:?}", now.electrical, now.parts, now.cables) == format!("{:?}{:?}{:?}", prj.electrical, prj.parts, prj.cables), "{what} {odd} {command}");
            }
        }
    }
    let at = prj.pages.iter().position(|pg| pg.symbols.iter().any(|s| s.tag == "-Q1")).unwrap();
    prj.pages[at].symbols.iter_mut().find(|s| s.tag == "-Q1").unwrap().pos.x = f32::INFINITY;
    let name = prj.pages[at].full_name();
    let mut h = History::new(&prj);
    let e = p.run_txn(p.command("checkpoint").unwrap(), &mut h, &mut prj, EngineOrigin::Cli, true, json!({ "name": "R" }).as_object().unwrap()).unwrap_err();
    assert!(e.contains(&name) && e.contains("-Q1") && !e.contains("revisions["), "{e}");
}

/// A plugin with a ribbon button for its command, or for `command` when it has none of that name.
struct Buttons(&'static str);

impl Plugin for Buttons {
    fn info(&self) -> Info {
        Info { id: "buttons".into(), name: Text::Borrowed("Buttons"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.command("tidy_names", "Tidies the names", vec![], |_, _| Ok(json!(null))).ribbon_button(self.0, "Tidy", "Names");
        Ok(())
    }
}

/// The errors of built-in commands carry their kind (roadmap F24.5); one that fails for another reason is `failed`.
#[test]
fn command_errors_carry_their_kind() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let (first, second) = (prj.pages[0].name.clone(), prj.pages[1].name.clone());
    let mut kind = |name: &str, a: Value| {
        let e = p.run(p.command(name).unwrap(), &mut prj, &args(a)).unwrap_err();
        crate::kind_of(&e)
    };
    assert_eq!(kind("rename_device", json!({ "tag": "-NOPE", "new_tag": "-K99" })), crate::ErrorKind::NotFound);
    assert_eq!(kind("set_page", json!({ "page": first, "name": second })), crate::ErrorKind::NameConflict);
    assert_eq!(kind("set_page", json!({ "page": first, "scale": 0.0 })), crate::ErrorKind::OutOfRange);
    assert_eq!(kind("set_page", json!({ "page": first, "name": "" })), crate::ErrorKind::Failed);
    assert_eq!(kind("set_page", json!({ "page": first, "nonsense": 1 })), crate::ErrorKind::NotFound, "an unknown parameter");
}

/// A local check with an entry per page that writes down the pages it is asked about, and a global
/// check: one message per page with a description, and one without a target.
struct Scoped(std::sync::Arc<std::sync::Mutex<Vec<usize>>>, std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl Plugin for Scoped {
    fn info(&self) -> Info {
        Info { id: "scoped".into(), name: Text::Borrowed("Scoped"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        let on_page = |prj: &openecraft_core::model::Project, page: usize| {
            let pg = &prj.pages[page];
            if pg.description.is_empty() { Vec::new() } else { vec![Issue::plain(Severity::Warning, pg.description.clone(), Some((page, pg.id)))] }
        };
        let asked = self.0.clone();
        reg.check("local_one", "Local", move |prj, _| Ok((0..prj.pages.len()).flat_map(|p| on_page(prj, p)).collect())).check_pages(move |prj, _, pages| {
            asked.lock().unwrap().extend_from_slice(pages);
            Ok(pages.iter().flat_map(|p| on_page(prj, *p)).collect())
        });
        let ran = self.1.clone();
        reg.check("global_one", "Global", move |prj, _| {
            ran.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let mut v: Vec<Issue> = prj.pages.iter().enumerate().map(|(i, pg)| Issue::plain(Severity::Info, format!("page {}", pg.name), Some((i, pg.id)))).collect();
            v.push(Issue::plain(Severity::Info, "project", None));
            Ok(v)
        });
        Ok(())
    }
}

#[test]
fn a_ribbon_button_starts_a_command_of_its_own_plugin() {
    let mut p = Plugins::default();
    let e = p.add(&Buttons("rename"), Origin::BuiltIn).unwrap_err();
    assert!(e.contains("rename"), "a button for a command the plugin does not have: {e}");
    p.add(&Buttons("tidy_names"), Origin::BuiltIn).unwrap();
    let b = &p.list()[0].registry.ribbon[0];
    assert_eq!((b.command.as_str(), crate::params::text(&b.title), crate::params::text(&b.group)), ("tidy_names", "Tidy", "Names"));
}

/// A plugin with a pane that counts the pages.
struct PagePane;

impl Plugin for PagePane {
    fn info(&self) -> Info {
        Info { id: "page_pane".into(), name: Text::Borrowed("Page pane"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.pane("page_count", "Pages", "How many pages", |prj| {
            let mut t = Table::new(["Pages"]);
            t.push(vec![prj.pages.len().to_string()], None);
            Ok(t)
        });
        Ok(())
    }
}

#[test]
fn a_pane_of_a_plugin_shows_a_table_of_the_project_while_the_plugin_is_on() {
    let mut p = Plugins::default();
    p.add(&PagePane, Origin::BuiltIn).unwrap();
    let prj = openecraft_core::sample::demo_project();
    let t = (p.pane("page_count").unwrap().run)(&prj).unwrap();
    assert_eq!(t.rows, vec![vec![prj.pages.len().to_string()]]);
    p.set_enabled("page_pane", false);
    assert!(p.pane("page_count").is_none() && p.panes().next().is_none());
}

/// A plugin (id) with a user symbol of the key given.
struct Lamp(&'static str, &'static str);

impl Plugin for Lamp {
    fn info(&self) -> Info {
        Info { id: self.0.into(), name: Text::Borrowed("Lamp"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.symbol(openecraft_core::model::symlib::UserSymbol { key: self.1.into(), name: "Lamp".into(), library: "Plugin".into(), letter: "P".into(), ..Default::default() });
        Ok(())
    }
}

#[test]
fn a_symbol_of_a_plugin_goes_into_the_project_library_with_its_first_placement() {
    let mut p = Plugins::new(Vec::<String>::new());
    assert!(p.add(&Lamp("bad", "lamp"), Origin::BuiltIn).unwrap_err().contains("lamp"), "a key without user:");
    assert!(p.add(&Lamp("half", "user:lamp@0.5"), Origin::BuiltIn).unwrap_err().contains("user:lamp@0.5"), "the key of a scaled symbol");
    p.add(&Lamp("lamps", "user:plugin_lamp"), Origin::BuiltIn).unwrap();
    assert!(p.add(&Lamp("more_lamps", "user:plugin_lamp"), Origin::BuiltIn).unwrap_err().contains("user:plugin_lamp"), "a key another plugin has");
    let mut prj = demo_project();
    let page = prj.pages.iter().find(|pg| pg.kind == openecraft_core::model::PageKind::Schematic).unwrap().name.clone();
    let mut h = History::new(&prj);
    let before = prj.clone();
    let place = |p: &Plugins, h: &mut History, prj: &mut Project, x: i32| {
        p.run_txn(p.command("place_symbol").unwrap(), h, prj, EngineOrigin::Mcp, false, &args(json!({ "page": page, "symbol": "user:plugin_lamp", "x": x, "y": 40 })))
    };
    place(&p, &mut h, &mut prj, 40).unwrap();
    assert!(prj.symbols.iter().any(|s| s.key == "user:plugin_lamp") && h.undo_steps() == 1, "the definition and the symbol in one step");
    assert!(p.symbols_to_add(&prj, None).is_empty());
    place(&p, &mut h, &mut prj, 80).unwrap();
    assert_eq!(prj.symbols.iter().filter(|s| s.key == "user:plugin_lamp").count(), 1, "copied once");
    h.undo(&mut prj);
    h.undo(&mut prj);
    assert_eq!(prj, before);
    // Without the plugin the key is unknown again.
    p.set_enabled("lamps", false);
    assert!(place(&p, &mut h, &mut prj, 40).is_err());
}

/// A plugin with a symbol that was ordered by hand in the project it was saved from.
struct Keyed;

impl Plugin for Keyed {
    fn info(&self) -> Info {
        Info { id: "keyed".into(), name: Text::Borrowed("Keyed"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.symbol(openecraft_core::model::symlib::UserSymbol { key: "user:keyed".into(), name: "Keyed".into(), library: "Plugin".into(), sort_key: "a".into(), ..Default::default() });
        Ok(())
    }
}

#[test]
fn a_symbol_of_a_plugin_follows_the_manual_order_of_the_project_library() {
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&Keyed, Origin::BuiltIn).unwrap();
    let mut prj = demo_project();
    prj.symbols.push(openecraft_core::model::symlib::UserSymbol { key: "user:own".into(), name: "Own".into(), library: "Plugin".into(), sort_key: "n".into(), ..Default::default() });
    let page = prj.pages.iter().find(|pg| pg.kind == openecraft_core::model::PageKind::Schematic).unwrap().name.clone();
    // Without an undo history (`Plugins::run`) the command brings the symbol along too.
    p.run(p.command("place_symbol").unwrap(), &mut prj, &args(json!({ "page": page, "symbol": "user:keyed", "x": 40, "y": 40 }))).unwrap();
    let order: Vec<&str> = prj.symbols.library_order("Plugin").into_iter().map(|i| prj.symbols[i].key.as_str()).collect();
    assert_eq!(order, ["user:own", "user:keyed"]);
}

#[test]
fn a_command_without_a_plugin_symbol_leaves_the_symbol_library_shared() {
    let mut p = Plugins::default();
    p.add(&Buttons("tidy_names"), Origin::BuiltIn).unwrap();
    let mut prj = demo_project();
    prj.symbols.push(openecraft_core::model::symlib::UserSymbol { key: "user:own".into(), ..Default::default() });
    let mut h = History::new(&prj);
    let before = prj.clone();
    p.run_txn(p.command("tidy_names").unwrap(), &mut h, &mut prj, EngineOrigin::Mcp, false, &args(json!({}))).unwrap();
    assert!(prj.symbols.same_snapshot(&before.symbols), "not copied, so its definitions are not built again");
}

#[test]
fn a_scaled_key_of_a_plugin_symbol_copies_the_symbol_it_scales() {
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&Lamp("lamps", "user:plugin_lamp"), Origin::BuiltIn).unwrap();
    let mut prj = demo_project();
    let page = prj.pages.iter().find(|pg| pg.kind == openecraft_core::model::PageKind::Schematic).unwrap().name.clone();
    let mut h = History::new(&prj);
    let key = openecraft_core::symlib::scaled_key("user:plugin_lamp", 2.0);
    assert_ne!(key, "user:plugin_lamp");
    p.run_txn(p.command("place_symbol").unwrap(), &mut h, &mut prj, EngineOrigin::Mcp, false, &args(json!({ "page": page, "symbol": key, "x": 40, "y": 40 }))).unwrap();
    assert!(prj.symbols.iter().any(|s| s.key == "user:plugin_lamp") && prj.symbol(&key).is_some());
}

/// A plugin that records the events it is told of (and fails each with `fail`), with a symbol, a pane and a ribbon
/// button: the four extension points of roadmap 2.12 in one plugin.
struct Everything(std::sync::Arc<std::sync::Mutex<Vec<crate::ProjectEvent>>>, bool);

impl Plugin for Everything {
    fn info(&self) -> Info {
        Info { id: "everything".into(), name: Text::Borrowed("Everything"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        let (seen, fail) = (self.0.clone(), self.1);
        reg.on_change("record", move |_, e| {
            seen.lock().unwrap().push(e.clone());
            if fail { Err("full".into()) } else { Ok(()) }
        });
        reg.symbol(openecraft_core::model::symlib::UserSymbol { key: "user:everything_lamp".into(), name: "Lamp".into(), library: "Everything".into(), letter: "P".into(), ..Default::default() });
        reg.pane("page_count", "Pages", "How many pages", |prj| {
            let mut t = Table::new(["Pages"]);
            t.push(vec![prj.pages.len().to_string()], None);
            Ok(t)
        });
        reg.command("count_pages", "Counts the pages", vec![], |prj, _| Ok(json!(prj.pages.len()))).ribbon_button("count_pages", "Count", "Pages");
        Ok(())
    }
}

#[test]
fn a_plugin_adds_an_event_handler_a_symbol_a_pane_and_a_ribbon_button() {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&Everything(seen.clone(), false), Origin::BuiltIn).unwrap();
    let mut prj = demo_project();
    let page = prj.pages.iter().find(|pg| pg.kind == openecraft_core::model::PageKind::Schematic).unwrap();
    let (name, id) = (page.name.clone(), page.id);
    let mut h = History::new(&prj);
    assert!(p.project_changed(&prj, &h, Told::at(&h)).is_empty() && seen.lock().unwrap().is_empty(), "nothing changed, no event");
    let since = Told::at(&h);
    // The symbol goes into the project with its placement, and the change is one event naming the page.
    p.run_txn(p.command("place_symbol").unwrap(), &mut h, &mut prj, EngineOrigin::Mcp, false, &args(json!({ "page": name, "symbol": "user:everything_lamp", "x": 40, "y": 40 }))).unwrap();
    assert!(prj.symbol("user:everything_lamp").is_some());
    assert!(p.project_changed(&prj, &h, since).is_empty());
    let events = seen.lock().unwrap().clone();
    assert_eq!(events.len(), 1);
    assert!(events[0].revision == h.rev && events[0].pages.contains(&id) && !events[0].everything, "{events:?}");
    // The pane and the ribbon button.
    let t = (p.pane("page_count").unwrap().run)(&prj).unwrap();
    assert_eq!(t.rows, vec![vec![prj.pages.len().to_string()]]);
    assert_eq!(p.list().iter().find(|l| l.info.id == "everything").unwrap().registry.ribbon[0].command, "count_pages");
    // A disabled plugin is told nothing.
    let since = Told::at(&h);
    p.set_enabled("everything", false);
    h.undo(&mut prj);
    assert!(p.change_event(&h, since).is_none() && p.project_changed(&prj, &h, since).is_empty());
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[test]
fn a_change_taken_back_is_no_event() {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&Everything(seen, false), Origin::BuiltIn).unwrap();
    let mut prj = demo_project();
    let mut h = History::new(&prj);
    let told = Told::at(&h);
    // An edit that is refused is dropped under a new revision.
    prj.info.name = "Refused".into();
    h.drop_uncommitted(&mut prj);
    assert!(h.rev > told.rev && !h.changes_since(told.rev).is_empty());
    assert_eq!(p.change_event(&h, told), None);
    // A change and its undo before the plugins were told of it.
    let name = prj.pages.iter().find(|pg| pg.kind == openecraft_core::model::PageKind::Schematic).unwrap().name.clone();
    p.run_txn(p.command("place_symbol").unwrap(), &mut h, &mut prj, EngineOrigin::Mcp, false, &args(json!({ "page": name, "symbol": "user:everything_lamp", "x": 40, "y": 40 }))).unwrap();
    assert!(p.change_event(&h, told).is_some());
    h.undo(&mut prj);
    assert_eq!(p.change_event(&h, told), None);
}

#[test]
fn an_error_of_an_event_handler_names_the_plugin_and_keeps_the_change() {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&Everything(seen, true), Origin::BuiltIn).unwrap();
    let mut prj = demo_project();
    let name = prj.pages.iter().find(|pg| pg.kind == openecraft_core::model::PageKind::Schematic).unwrap().name.clone();
    let mut h = History::new(&prj);
    let since = Told::at(&h);
    p.run_txn(p.command("place_symbol").unwrap(), &mut h, &mut prj, EngineOrigin::Mcp, false, &args(json!({ "page": name, "symbol": "user:everything_lamp", "x": 40, "y": 40 }))).unwrap();
    let after = prj.clone();
    let errors = p.project_changed(&prj, &h, since).errors;
    assert!(errors.len() == 1 && errors[0].contains("everything") && errors[0].contains("full"), "{errors:?}");
    assert!(prj == after && h.can_undo(), "the change stays");
}

type Heard = std::sync::Arc<std::sync::Mutex<Vec<(&'static str, crate::ProjectEvent)>>>;

/// Handlers of the pages, of the panel layout and of everything.
struct Subscriber(Heard);

impl Plugin for Subscriber {
    fn info(&self) -> Info {
        Info { id: "subscriber".into(), name: Text::Borrowed("Subscriber"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        for (name, areas) in [("pages", &["pages"][..]), ("layout", &["layout"][..]), ("all", &[][..])] {
            let heard = self.0.clone();
            reg.on_change_of(name, crate::Subscription::areas(areas), move |_, e| {
                heard.lock().unwrap().push((name, e.clone()));
                Ok(())
            });
        }
        Ok(())
    }
}

#[test]
fn a_handler_hears_only_the_areas_it_subscribed_to_with_the_steps() {
    use openecraft_core::engine::Kind as Step;
    let heard = Heard::default();
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&Subscriber(heard.clone()), Origin::BuiltIn).unwrap();
    let mut prj = demo_project();
    let page = prj.pages.iter().find(|pg| pg.kind == openecraft_core::model::PageKind::Schematic).unwrap().name.clone();
    let mut h = History::new(&prj);
    let mut told = Told::at(&h);
    let mut tell = |h: &History, prj: &Project| {
        assert!(p.project_changed(prj, h, told).is_empty());
        told = Told::at(h);
        std::mem::take(&mut *heard.lock().unwrap())
    };
    let names = |events: &[(&'static str, crate::ProjectEvent)]| events.iter().map(|(n, _)| *n).collect::<Vec<&str>>();
    // An edit of a page: the page handler gets the page and no area of the layout.
    p.run_txn(p.command("place_symbol").unwrap(), &mut h, &mut prj, EngineOrigin::Mcp, false, &args(json!({ "page": page, "symbol": "coil", "x": 40, "y": 40 }))).unwrap();
    let events = tell(&h, &prj);
    assert_eq!(names(&events), ["pages", "all"]);
    let (_, e) = &events[0];
    assert!(!e.pages.is_empty() && e.enclosures.is_empty() && e.areas.iter().all(|a| a == "pages"), "{e:?}");
    assert_eq!(e.steps, [crate::EventStep { seq: e.steps[0].seq, kind: Step::Do, origin: EngineOrigin::Mcp, command: "place_symbol".into(), cause: None, operation: None, made_here: true }]);
    // Nothing changed since: no event.
    assert!(tell(&h, &prj).is_empty());
    // An enclosure: the layout handler, not the page handler.
    p.run_txn(p.command("add_enclosure").unwrap(), &mut h, &mut prj, EngineOrigin::Cli, false, &args(json!({ "name": "+E1" }))).unwrap();
    let events = tell(&h, &prj);
    assert_eq!(names(&events), ["layout", "all"]);
    assert!(events[0].1.pages.is_empty() && !events[0].1.enclosures.is_empty(), "{events:?}");
    // Undo and redo are events of their kind.
    h.undo(&mut prj);
    let events = tell(&h, &prj);
    assert_eq!(names(&events), ["layout", "all"]);
    assert_eq!(events[0].1.steps.iter().map(|s| (s.kind, s.command.as_str())).collect::<Vec<_>>(), [(Step::Undo, "add_enclosure")]);
    h.redo(&mut prj);
    assert_eq!(tell(&h, &prj)[0].1.steps[0].kind, Step::Redo);
    // An edit taken back before the handlers were told is none.
    p.run_txn(p.command("place_symbol").unwrap(), &mut h, &mut prj, EngineOrigin::Mcp, false, &args(json!({ "page": page, "symbol": "coil", "x": 80, "y": 40 }))).unwrap();
    h.undo(&mut prj);
    assert!(tell(&h, &prj).is_empty());
}

#[test]
fn an_event_is_cut_to_the_areas_asked_for() {
    let e = crate::ProjectEvent { revision: 4, pages: vec![1], enclosures: vec![2], areas: vec!["pages".into(), "parts".into()], ..Default::default() };
    let of = crate::Subscription::areas;
    assert_eq!(e.only(&of(&[])), Some(e.clone()));
    assert_eq!(e.only(&of(&["parts"])), Some(crate::ProjectEvent { revision: 4, areas: vec!["parts".into()], ..Default::default() }));
    assert_eq!(e.only(&of(&["layout"])).map(|e| e.enclosures), Some(vec![2]));
    assert_eq!(e.only(&of(&["devices"])), None);
    let all = crate::ProjectEvent { everything: true, ..Default::default() };
    assert_eq!(all.only(&of(&["devices"])), Some(all.clone()));
}

#[test]
fn an_event_is_cut_to_the_objects_asked_for() {
    let ids = |l: &[(&'static str, &[u64])]| l.iter().map(|(k, ids)| (*k, ids.to_vec())).collect::<std::collections::BTreeMap<_, _>>();
    let objects = [("moved", ids(&[("symbol", &[1, 2])])), ("changed", ids(&[("text", &[3]), ("device", &[4])]))].into_iter().collect();
    let e = crate::ProjectEvent { revision: 4, pages: vec![9], objects, ..Default::default() };
    let of = crate::Subscription::objects;
    assert_eq!(e.only(&of(&["moved"], &[])).unwrap().objects, [("moved", ids(&[("symbol", &[1, 2])]))].into_iter().collect());
    assert_eq!(e.only(&of(&[], &["device"])).unwrap().objects, [("changed", ids(&[("device", &[4])]))].into_iter().collect());
    assert!(e.only(&of(&[], &["device"])).unwrap().pages.is_empty(), "no areas asked for");
    assert_eq!(e.only(&of(&["deleted"], &[])), None);
    assert_eq!(e.only(&of(&["moved"], &["text"])), None);
    // Areas without kinds or objects keep the objects whole.
    assert_eq!(e.only(&crate::Subscription::areas(&["pages"])).unwrap().objects, e.objects);
}

/// A handler of the moved symbols and one of the devices.
struct Watcher(Heard);

impl Plugin for Watcher {
    fn info(&self) -> Info {
        Info { id: "watcher".into(), name: Text::Borrowed("Watcher"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        for (name, kinds, objects) in [("moved", &["moved"][..], &["symbol"][..]), ("devices", &[][..], &["device"][..])] {
            let heard = self.0.clone();
            reg.on_change_of(name, crate::Subscription::objects(kinds, objects), move |_, e| {
                heard.lock().unwrap().push((name, e.clone()));
                Ok(())
            });
        }
        Ok(())
    }
}

#[test]
fn a_batch_of_a_thousand_symbol_moves_is_one_event_with_their_ids_and_none_for_devices() {
    let heard = Heard::default();
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&Watcher(heard.clone()), Origin::BuiltIn).unwrap();
    let mut prj = demo_project();
    let i = prj.pages.iter().position(|pg| pg.kind == openecraft_core::model::PageKind::Schematic).unwrap();
    let template = prj.pages.iter().flat_map(|pg| &pg.symbols).next().unwrap().clone();
    let first = prj.next_id.max(1_000_000);
    let mut page = prj.pages[i].clone();
    page.symbols.extend((0..1000).map(|n| openecraft_core::model::SymbolInst { id: first + n, tag: String::new(), ..template.clone() }));
    // The page alone, so that the 1,000 steps stay quick.
    prj.pages = vec![page].into();
    prj.next_id = first + 1000;
    let page = prj.pages[0].id;
    let mut h = History::new(&prj);
    let told = Told::at(&h);
    // The steps of a batch, joined as `Plugins::run_batch` joins them.
    for n in 0..1000 {
        use openecraft_core::engine::{Op, PropRef, TypedOp, Value};
        let s = prj.pages[0].symbols.iter_mut().find(|s| s.id == first + n).unwrap();
        let before = s.pos;
        s.pos.x += 5.0;
        let op = TypedOp::SetProp { object: first + n, page, prop: PropRef::SymbolPos, before: Value::Pos(before), after: Value::Pos(s.pos) };
        h.set_known(true);
        assert!(h.track_ops(&prj, vec![Op::Typed(op)], "move_items"));
        h.join_batch();
    }
    assert!(p.project_changed(&prj, &h, told).is_empty());
    let events = std::mem::take(&mut *heard.lock().unwrap());
    assert_eq!(events.iter().map(|(n, _)| *n).collect::<Vec<_>>(), ["moved"], "one event, none for the devices");
    let moved = &events[0].1.objects["moved"]["symbol"];
    assert_eq!(moved.len(), 1000);
    assert!(moved.iter().all(|id| (first..first + 1000).contains(id)));
    // A text edited: nothing for either.
    let text = prj.pages.iter().flat_map(|pg| &pg.texts).next().map(|t| t.id).unwrap();
    let told = Told::at(&h);
    let before = prj.clone();
    let t = prj.pages.iter_mut().flat_map(|pg| &mut pg.texts).find(|t| t.id == text).unwrap();
    t.text.push_str(" (edited)");
    let ops = openecraft_core::engine::diff(&before, &prj).into_iter().map(openecraft_core::engine::Op::Typed).collect();
    assert!(h.track_ops(&prj, ops, "edit_text"));
    assert_eq!(p.change_event(&h, told).unwrap().objects["changed"]["text"], vec![text]);
    assert!(p.project_changed(&prj, &h, told).is_empty());
    assert!(heard.lock().unwrap().is_empty(), "a text edit is no device and no move");
}

fn scoped() -> (Plugins, std::sync::Arc<std::sync::Mutex<Vec<usize>>>, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    let (asked, ran): (std::sync::Arc<std::sync::Mutex<Vec<usize>>>, std::sync::Arc<std::sync::atomic::AtomicUsize>) = Default::default();
    let mut p = Plugins::default();
    p.add(&Scoped(asked.clone(), ran.clone()), Origin::BuiltIn).unwrap();
    (p, asked, ran)
}

fn three_pages() -> openecraft_core::model::Project {
    let mut prj = openecraft_core::model::Project::default();
    prj.pages.clear();
    for (i, d) in ["a", "b", "c"].iter().enumerate() {
        let id = prj.new_id();
        prj.pages.push(openecraft_core::model::Page::new(id, &(i + 1).to_string(), d, openecraft_core::model::PageKind::Schematic));
    }
    prj
}

/// Roadmap F15.3: a run on one page asks the local check about that page only, and keeps of the
/// global check what lies on the page; "apply to the entire project" checks every page.
#[test]
fn a_run_on_one_page_evaluates_no_local_check_of_other_pages() {
    let (p, asked, _) = scoped();
    let prj = three_pages();
    let an = Analysis::build(&prj);
    let run = CheckRun { scope: crate::RunScope::Pages(vec![1]), ..Default::default() };
    let found = p.check_run(&prj, &an, &run, &[]);
    assert_eq!(*asked.lock().unwrap(), vec![1], "the local check was asked about page 2 only");
    let mut messages: Vec<String> = found.iter().map(Issue::message).collect();
    messages.sort();
    assert_eq!(messages, ["b", "page 2"], "the global check's messages of other pages and without a target are left out");

    asked.lock().unwrap().clear();
    let whole = p.check_run(&prj, &an, &CheckRun { entire_project: true, ..run.clone() }, &[]);
    assert_eq!(whole.len(), 3 + 4);
    assert!(asked.lock().unwrap().is_empty(), "a run of the whole project runs the check whole");

    // What lies outside the scope stays as the run before found it; inside it is found again.
    let mut changed = prj.clone();
    changed.pages[0].description = "a2".into();
    changed.pages[1].description = "b2".into();
    let after = p.check_run(&changed, &Analysis::build(&changed), &run, &whole);
    let mut messages: Vec<String> = after.iter().filter(|i| i.check == "local_one").map(Issue::message).collect();
    messages.sort();
    assert_eq!(messages, ["a", "b2", "c"]);
    assert_eq!(after.len(), whole.len());
}

/// A global check of duplicate tags: one finding per tag used twice, pointing at the first symbol
/// and about the second.
struct Pairs;

impl Plugin for Pairs {
    fn info(&self) -> Info {
        Info { id: "pairs".into(), name: Text::Borrowed("Pairs"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.check("pairs", "Pairs", |prj, _| {
            let symbols: Vec<(usize, &openecraft_core::model::SymbolInst)> = prj.pages.iter().enumerate().flat_map(|(i, pg)| pg.symbols.iter().map(move |s| (i, s))).collect();
            Ok(symbols
                .iter()
                .enumerate()
                .filter_map(|(n, (page, s))| symbols[n + 1..].iter().find(|(_, o)| o.tag == s.tag).map(|(_, o)| Issue::plain(Severity::Warning, format!("{} twice", s.tag), Some((*page, s.id))).about([o.id])))
                .collect())
        });
        Ok(())
    }
}

/// `-K1` on pages 1 and 2, `-K2` twice on page 3: the ids of the symbols in that order.
fn pairs() -> (Plugins, openecraft_core::model::Project, [u64; 4]) {
    let mut p = Plugins::default();
    p.add(&Pairs, Origin::BuiltIn).unwrap();
    let mut prj = three_pages();
    let ids = [0, 1, 2, 2].map(|page| {
        let id = prj.new_id();
        let tag = if page == 2 { "-K2" } else { "-K1" };
        prj.pages[page].symbols.push(openecraft_core::model::SymbolInst { id, sym: "motor3".into(), tag: tag.into(), ..Default::default() });
        id
    });
    (p, prj, ids)
}

/// Roadmap 2.34: a finding about several objects lies in a scope by every one of them, not only by the one it points
/// at; a finding about objects all outside the scope does not.
#[test]
fn a_finding_of_several_objects_is_in_the_scope_of_each_of_them() {
    let (p, prj, [k1a, k1b, k2a, k2b]) = pairs();
    let found = p.check_run(&prj, &Analysis::build(&prj), &CheckRun::default(), &[]);
    let k1 = found.iter().find(|i| i.message() == "-K1 twice").unwrap();
    let k2 = found.iter().find(|i| i.message() == "-K2 twice").unwrap();
    assert_eq!((k1.target, k1.object_ids()), (Some((0, k1a)), vec![k1a, k1b]));
    let pages = |p: Vec<usize>| CheckRun { scope: crate::RunScope::Pages(p), ..Default::default() };
    let items = |i: Vec<(usize, u64)>| CheckRun { scope: crate::RunScope::Items(i), ..Default::default() };
    for (run, holds_k1, holds_k2) in [
        (pages(vec![0]), true, false),
        (pages(vec![1]), true, false),
        (pages(vec![2]), false, true),
        (items(vec![(0, k1a)]), true, false),
        (items(vec![(1, k1b)]), true, false),
        (items(vec![(2, k2b)]), false, true),
        (items(vec![(2, k2a), (0, k1a)]), true, true),
    ] {
        assert_eq!((run.covers(&prj, k1), run.covers(&prj, k2)), (holds_k1, holds_k2), "{:?}", run.scope);
        let mut messages: Vec<String> = p.check_run(&prj, &Analysis::build(&prj), &run, &[]).iter().map(Issue::message).collect();
        messages.sort();
        let expected: Vec<&str> = [("-K1 twice", holds_k1), ("-K2 twice", holds_k2)].into_iter().filter(|(_, held)| *held).map(|(m, _)| m).collect();
        assert_eq!(messages, expected, "{:?}", run.scope);
    }
    let without = Issue::plain(Severity::Warning, "nowhere", None);
    assert!(!pages(vec![0, 1, 2]).covers(&prj, &without) && CheckRun::default().covers(&prj, &without));
}

/// Roadmap 2.34: a scoped run finds again what lies in its scope, by the object the finding points at or by another, and
/// leaves every finding outside it as the run before found it.
#[test]
fn a_scoped_run_covers_only_its_scope() {
    let (p, mut prj, [_, k1b, _, k2b]) = pairs();
    let before = p.check_run(&prj, &Analysis::build(&prj), &CheckRun::default(), &[]);
    assert_eq!(before.len(), 2);
    // Both duplicates fixed, on pages 2 and 3; the run of page 2 sees only the fix of -K1, by its second symbol.
    for (page, id, tag) in [(1, k1b, "-K3"), (2, k2b, "-K4")] {
        prj.pages[page].symbols.iter_mut().find(|s| s.id == id).unwrap().tag = tag.into();
    }
    let run = CheckRun { scope: crate::RunScope::Pages(vec![1]), ..Default::default() };
    let after = p.check_run(&prj, &Analysis::build(&prj), &run, &before);
    let outside: Vec<&Issue> = before.iter().filter(|i| i.message() == "-K2 twice").collect();
    assert_eq!(after.iter().collect::<Vec<_>>(), outside, "-K1 is gone, -K2 outside the scope stays exactly as it was");
    let whole = p.check_run(&prj, &Analysis::build(&prj), &CheckRun::default(), &after);
    assert!(whole.is_empty(), "{whole:?}");
}

/// A check asked about some pages only keeps its finding on another page about an object of the scope: the run did not
/// ask it about that page, so it cannot have found it again.
#[test]
fn a_finding_of_a_page_not_asked_about_stays() {
    struct Paged(std::sync::Arc<std::sync::Mutex<Vec<usize>>>);
    impl Plugin for Paged {
        fn info(&self) -> Info {
            Info { id: "paged".into(), name: Text::Borrowed("Paged"), version: "1".into(), description: Text::Borrowed("") }
        }
        fn register(&self, reg: &mut Registry) -> Result<(), String> {
            // On the first page, about the symbol of the second.
            let on = |prj: &openecraft_core::model::Project, page: usize| match (page, prj.pages[1].symbols.first()) {
                (0, Some(s)) => vec![Issue::plain(Severity::Warning, "first", Some((0, prj.pages[0].id))).about([s.id])],
                _ => Vec::new(),
            };
            let asked = self.0.clone();
            reg.check("paged", "Paged", move |prj, _| Ok((0..prj.pages.len()).flat_map(|p| on(prj, p)).collect())).check_pages(move |prj, _, pages| {
                asked.lock().unwrap().extend_from_slice(pages);
                Ok(pages.iter().flat_map(|p| on(prj, *p)).collect())
            });
            Ok(())
        }
    }
    let asked = std::sync::Arc::default();
    let mut p = Plugins::default();
    p.add(&Paged(std::sync::Arc::clone(&asked)), Origin::BuiltIn).unwrap();
    let mut prj = three_pages();
    let id = prj.new_id();
    prj.pages[1].symbols.push(openecraft_core::model::SymbolInst { id, sym: "motor3".into(), tag: "-K1".into(), ..Default::default() });
    let whole = p.check_run(&prj, &Analysis::build(&prj), &CheckRun::default(), &[]);
    assert_eq!(whole.len(), 1);
    let run = CheckRun { scope: crate::RunScope::Pages(vec![1]), ..Default::default() };
    assert!(run.covers(&prj, &whole[0]), "by its object");
    let after = p.check_run(&prj, &Analysis::build(&prj), &run, &whole);
    assert_eq!(*asked.lock().unwrap(), vec![1]);
    assert_eq!(after, whole);
}

/// Roadmap F15.3: a completed-only run checks again the accepted messages and nothing else. Of
/// accepted a (still there), accepted b (fixed), c not accepted (fixed) and d (new), it keeps a,
/// drops b, leaves c as it was and does not add d; a check without accepted messages does not run.
#[test]
fn a_completed_only_run_rechecks_exactly_the_completed_findings() {
    let (p, _, ran) = scoped();
    let mut prj = three_pages();
    let an = Analysis::build(&prj);
    let before = p.check_run(&prj, &an, &CheckRun::default(), &[]);
    for d in ["a", "b"] {
        let issue = before.iter().find(|i| i.message() == d).unwrap().clone();
        openecraft_core::checks::accept(&mut prj, &issue, true, "", "", "");
    }
    let previous = p.check_run(&prj, &an, &CheckRun::default(), &[]);
    assert_eq!(previous.iter().filter(|i| i.accepted).count(), 2);
    prj.pages[1].description.clear();
    prj.pages[2].description.clear();
    let id = prj.new_id();
    prj.pages.push(openecraft_core::model::Page::new(id, "4", "d", openecraft_core::model::PageKind::Schematic));
    let runs = ran.load(std::sync::atomic::Ordering::Relaxed);
    let after = p.check_run(&prj, &Analysis::build(&prj), &CheckRun { completed_only: true, ..Default::default() }, &previous);
    assert_eq!(ran.load(std::sync::atomic::Ordering::Relaxed), runs, "the check without accepted messages did not run");
    let mut local: Vec<(String, bool)> = after.iter().filter(|i| i.check == "local_one").map(|i| (i.message(), i.accepted)).collect();
    local.sort();
    assert_eq!(local, [("a".to_string(), true), ("c".to_string(), false)]);
    let untouched: Vec<&Issue> = previous.iter().filter(|i| !i.accepted).collect();
    assert_eq!(after.iter().filter(|i| !i.accepted).collect::<Vec<_>>(), untouched, "the other messages stay exactly as they were");
}

/// The check of an accepted message is read from its stored id.
#[test]
fn the_check_of_an_accepted_message_is_named_by_its_id() {
    assert_eq!(accepted_check("wires.3f9a1c:0000abcd:12"), "wires");
    assert_eq!(accepted_check("plain_one:0000abcd:0"), "plain_one");
}

/// A check that fails is reported by a run on one page too (its error points at no page).
#[test]
fn a_scoped_run_reports_a_failed_check() {
    let p = plugins();
    let prj = demo_project();
    let run = CheckRun { scope: crate::RunScope::Pages(vec![0]), ..Default::default() };
    let first = p.check_run(&prj, &Analysis::build(&prj), &run, &[]);
    let failed = |issues: &[Issue]| issues.iter().filter(|i| i.check == "rename_broken" && i.severity == Severity::Error).count();
    assert_eq!(failed(&first), 1);
    assert_eq!(failed(&p.check_run(&prj, &Analysis::build(&prj), &run, &first)), 1, "in place of the failure before");
}

/// A check whose entry for some pages fails is reported once, whatever the number of pages.
#[test]
fn a_failing_entry_for_some_pages_is_reported_once() {
    struct Failing;
    impl Plugin for Failing {
        fn info(&self) -> Info {
            Info { id: "failing".into(), name: Text::Borrowed("Failing"), version: "1".into(), description: Text::Borrowed("") }
        }
        fn register(&self, reg: &mut Registry) -> Result<(), String> {
            reg.check("failing_pages", "Failing", |_, _| Ok(Vec::new())).check_pages(|_, _, _| Err("no".into()));
            Ok(())
        }
    }
    let mut p = Plugins::default();
    p.add(&Failing, Origin::BuiltIn).unwrap();
    let prj = three_pages();
    let run = CheckRun { scope: crate::RunScope::Pages(vec![0, 1, 2]), ..Default::default() };
    let found = p.check_run(&prj, &Analysis::build(&prj), &run, &[]);
    assert_eq!(found.iter().filter(|i| i.check == "failing_pages").count(), 1, "{found:?}");
}

/// Roadmap F15.7: the checks of duplicate page numbers and of the directions of interruption points run through
/// `Plugins` like every other check, named by their check.
#[test]
fn the_page_number_and_interruption_direction_checks_run_through_the_plugins() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = openecraft_core::sample::demo_project();
    let found = |prj: &Project| -> Vec<String> { p.check(prj, &Analysis::build(prj)).into_iter().map(|i| i.check).filter(|c| c == "page_numbers" || c == "interruption_directions").collect() };
    assert!(found(&prj).is_empty());
    prj.pages[2].name = prj.pages[1].name.clone();
    prj.xref.interruptions = openecraft_core::model::InterruptionMode::Chain;
    let first = prj.pages.iter_mut().flat_map(|p| p.symbols.iter_mut()).find(|s| s.sym == "intr").expect("an interruption point");
    first.values.insert(openecraft_core::references::DIRECTION_PROPERTY.into(), "Incoming".into());
    let found = found(&prj);
    assert!(found.iter().any(|c| c == "page_numbers") && found.iter().any(|c| c == "interruption_directions"), "{found:?}");
}

mod batches {
    use super::*;
    use openecraft_core::engine::Origin as EngineOrigin;
    use openecraft_core::history::History;

    fn schematic(prj: &Project) -> usize {
        prj.pages.iter().position(|p| p.kind == openecraft_core::model::PageKind::Schematic).expect("a schematic page")
    }

    fn texts(page: &str, n: usize) -> Vec<Value> {
        (0..n).map(|i| json!({ "command": "add_text", "args": { "page": page, "x": 20 + (i % 90) * 4, "y": 20 + (i / 90) * 4, "text": format!("T{i}") } })).collect()
    }

    #[test]
    fn a_batch_of_a_thousand_commands_is_one_undo_step() {
        let p = Plugins::new(Vec::<String>::new());
        let mut prj = demo_project();
        let at = schematic(&prj);
        let page = prj.pages[at].name.clone();
        let mut h = History::new(&prj);
        let (before, texts_before) = (prj.clone(), prj.pages[at].texts.len());
        let batch = p.batch(&texts(&page, 1000)).unwrap();
        let (values, _) = p.run_batch(&batch, &mut h, &mut prj, EngineOrigin::Mcp, false, false).unwrap();
        assert_eq!(values.len(), 1000);
        assert_eq!(prj.pages[at].texts.len(), texts_before + 1000);
        assert_eq!((h.undo_steps(), h.next_undo().map(|t| t.command.as_str())), (1, Some("batch")));
        let after = prj.clone();
        h.undo(&mut prj);
        assert_eq!(prj, before, "one undo takes the whole batch back");
        assert!(!h.can_undo());
        h.redo(&mut prj);
        assert_eq!(prj, after, "one redo brings it again");
    }

    #[test]
    fn a_failing_command_takes_the_batch_back_and_is_named() {
        let p = Plugins::new(Vec::<String>::new());
        let mut prj = demo_project();
        let page = prj.pages[schematic(&prj)].name.clone();
        let mut h = History::new(&prj);
        p.run_txn(p.command("add_text").unwrap(), &mut h, &mut prj, EngineOrigin::Mcp, false, &args(json!({ "page": page, "x": 10, "y": 10, "text": "redone" }))).unwrap();
        h.undo(&mut prj);
        let (before, state) = (prj.clone(), h.state());
        let mut steps = texts(&page, 10);
        steps[6] = json!({ "command": "add_text", "args": { "page": "no such page", "x": 0, "y": 0, "text": "x" } });
        let batch = p.batch(&steps).unwrap();
        let e = p.run_batch(&batch, &mut h, &mut prj, EngineOrigin::Mcp, false, false).unwrap_err();
        assert!(e.contains("Step 6 ") && e.contains("add_text"), "{e}");
        assert_eq!(prj, before, "nothing of the batch is left");
        assert_eq!((h.state(), h.undo_steps(), h.redo_steps()), (state, 0, 1), "the step undone before can be redone, the batch cannot");
        h.redo(&mut prj);
        assert!(prj.pages.iter().any(|p| p.texts.iter().any(|t| t.text == "redone")));
        // Steps that do not fit are refused before any runs.
        let e = p.batch(&[json!({ "command": "add_text", "args": { "page": page } })]).err().expect("refused");
        assert!(e.contains("Step 0 "), "{e}");
        assert!(p.batch(&[json!({ "command": "no_such_command" })]).err().expect("refused").contains("no_such_command"));
    }

    /// A batch that fails names the kind of the error of its step (roadmap F24.5), also when it is refused before any runs.
    #[test]
    fn a_failing_batch_has_the_kind_of_its_step() {
        let p = Plugins::new(Vec::<String>::new());
        let mut prj = demo_project();
        let page = prj.pages[schematic(&prj)].name.clone();
        let mut h = History::new(&prj);
        let mut run = |last: Value| {
            let mut steps = texts(&page, 3);
            steps.push(last);
            let batch = p.batch(&steps).unwrap();
            let e = p.run_batch(&batch, &mut h, &mut prj, EngineOrigin::Mcp, false, false).unwrap_err();
            assert!(e.contains("Step 3 "), "{e}");
            crate::kind_of(&e)
        };
        assert_eq!(run(json!({ "command": "rename_device", "args": { "tag": "-NOPE", "new_tag": "-K99" } })), crate::ErrorKind::NotFound);
        assert_eq!(run(json!({ "command": "set_page", "args": { "page": page, "scale": 0.0 } })), crate::ErrorKind::OutOfRange);
        assert_eq!(run(json!({ "command": "set_page", "args": { "page": page, "name": "" } })), crate::ErrorKind::Failed);
        let refused = |step: Value| crate::kind_of(&p.batch(&[step]).err().expect("refused"));
        assert_eq!(refused(json!({ "command": "no_such_command" })), crate::ErrorKind::NotFound);
        assert_eq!(refused(json!({ "command": "add_text", "args": { "page": page, "nonsense": 1 } })), crate::ErrorKind::NotFound);
        assert_eq!(refused(json!({ "args": {} })), crate::ErrorKind::Failed);
    }
}

/// A command with a context and a plain one: both take the placements of a function along in their step.
#[test]
fn commands_hand_a_deleted_function_to_its_placement() {
    struct Plain;
    impl Plugin for Plain {
        fn info(&self) -> Info {
            Info { id: "plain_delete".into(), name: Text::Borrowed("Plain"), version: "1".into(), description: Text::Borrowed("") }
        }
        fn register(&self, reg: &mut Registry) -> Result<(), String> {
            reg.command("drop_function", "Deletes object 100.", vec![], |prj, _| {
                for pg in &mut prj.pages {
                    pg.symbols.retain(|s| s.id != 100);
                }
                Ok(Value::Null)
            });
            Ok(())
        }
    }
    let mut p = plugins();
    p.add(&Plain, Origin::BuiltIn).unwrap();
    let built_in = Plugins::new(Vec::<String>::new());
    for (name, a) in [("drop_function", json!({})), ("delete_items", json!({ "page": "1", "ids": [100] }))] {
        let mut prj = openecraft_core::model::Project { next_id: 1000, ..Default::default() };
        prj.pages = (1..=2).map(|i| openecraft_core::model::Page::new(i, &i.to_string(), "", openecraft_core::model::PageKind::Schematic)).collect();
        for (page, id, function, text) in [(0, 100, 0, "Pump"), (1, 200, 100, "")] {
            let mut s = openecraft_core::model::SymbolInst { id, sym: "coil".into(), function, function_text: text.into(), ..Default::default() };
            s.set_tag("-K1");
            prj.pages[page].symbols.push(s);
        }
        prj.sync_device_ids();
        let before = prj.clone();
        let mut h = History::new(&prj);
        let p = if p.command(name).is_some() { &p } else { &built_in };
        p.run_txn(p.command(name).unwrap(), &mut h, &mut prj, openecraft_core::engine::Origin::Mcp, true, &args(a)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let s = &prj.pages[1].symbols[0];
        assert_eq!((prj.pages[0].symbols.len(), s.function, s.function_text.as_str()), (0, 0, "Pump"), "{name}");
        h.undo(&mut prj);
        assert_eq!(prj, before, "{name}: one undo step");
    }
}

/// A folder whose graphics files cannot be read.
struct Damaged;

impl openecraft_core::model::page_graphics::GraphicsSource for Damaged {
    fn load(&self, _page: u64, _hash: &str) -> Result<(openecraft_core::model::page_graphics::Drawing, String), String> {
        Err("damaged".into())
    }
}

struct Drawings;

impl Plugin for Drawings {
    fn info(&self) -> Info {
        Info { id: "drawings".into(), name: Text::Borrowed("Drawings"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.exporter("shapes", "Shapes", "txt", |prj| Ok(prj.pages.iter().map(|pg| pg.graphics().shapes().len()).sum::<usize>().to_string()));
        reg.exporter("names", "Names", "txt", |prj| Ok(prj.pages.iter().map(|pg| pg.name.clone()).collect()));
        Ok(())
    }
}

#[test]
fn an_export_that_reads_a_drawing_that_cannot_be_read_fails_naming_the_page() {
    let mut p = Plugins::default();
    p.add(&Drawings, Origin::BuiltIn).unwrap();
    let mut prj = demo_project();
    let summary = prj.pages[1].graphics().summary();
    prj.pages[1].put_on_disk(std::sync::Arc::new(Damaged), "h".into(), summary);
    let an = Analysis::build(&prj);
    let map = Map::new();
    let failed = (p.exporter("shapes").unwrap().run)(&prj, &an, &Args(&map)).err().unwrap_or_default();
    assert!(failed.contains(&prj.pages[1].name) && failed.contains("damaged"), "not written without its drawing: {failed}");
    assert!((p.exporter("names").unwrap().run)(&prj, &an, &Args(&map)).is_ok(), "an export that reads no drawing runs");
}

/// A plugin with the view `mine`.
struct Viewer(&'static str);

impl Plugin for Viewer {
    fn info(&self) -> Info {
        Info { id: self.0.into(), name: Text::Borrowed("Viewer"), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        reg.view(ViewDef { name: "mine".into(), title: "Of the plugin".into(), ..Default::default() });
        Ok(())
    }
}

#[test]
fn a_plugin_view_is_listed_before_those_of_the_project_and_keeps_its_name() {
    let mut p = Plugins::default();
    p.add(&Viewer("viewer"), Origin::BuiltIn).unwrap();
    assert!(p.add(&Viewer("second"), Origin::BuiltIn).unwrap_err().contains("mine"), "the name is taken");
    let mut prj = Project::default();
    for (name, title) in [("own", "Own"), ("mine", "Of the project"), ("", "Nameless"), ("own", "Again")] {
        prj.forms.view_defs.push(ViewDef { name: name.into(), title: title.to_string().into(), ..Default::default() });
    }
    let listed = |p: &Plugins| p.views_of(&prj).into_iter().map(|v| v.title.to_string()).collect::<Vec<_>>();
    assert_eq!(listed(&p), ["Of the plugin", "Own"]);
    for v in p.views_of(&prj) {
        assert_eq!(p.view_of(&prj, &v.name), Some(v));
    }
    assert_eq!(p.view_of(&prj, ""), None);
    p.set_enabled("viewer", false);
    assert_eq!(listed(&p), ["Own", "Of the project"], "a disabled plugin hides no view");
}

/// Rights per function and per project, checked per operation (roadmap 4.11).
mod rights {
    use super::*;
    use openecraft_core::collab::{FunctionRight, ProjectRight, ProjectRole, Rights};
    use openecraft_core::engine::Origin as EngineOrigin;
    use openecraft_core::history::History;

    /// A command that changes only the first page.
    struct PageEdit;

    impl Plugin for PageEdit {
        fn info(&self) -> Info {
            Info { id: "page_edit".into(), name: Text::Borrowed("Page edit"), version: "1".into(), description: Text::Borrowed("") }
        }

        fn register(&self, reg: &mut Registry) -> Result<(), String> {
            reg.command("describe_first_page", "Describes the first page", vec![], |prj, _| {
                prj.pages[0].description = "described".into();
                Ok(json!(null))
            });
            Ok(())
        }
    }

    fn only(rights: &[ProjectRight]) -> Rights {
        Rights { project: Some(rights.iter().copied().collect()), functions: None }
    }

    fn setup(rights: Rights) -> (Plugins, Project, History) {
        let mut p = plugins();
        p.add(&PageEdit, Origin::BuiltIn).unwrap();
        p.set_rights(rights);
        let prj = demo_project();
        let h = History::new(&prj);
        (p, prj, h)
    }

    fn run(p: &Plugins, h: &mut History, prj: &mut Project, name: &str, a: Value) -> Result<Value, String> {
        p.run_txn(p.command(name).unwrap(), h, prj, EngineOrigin::Mcp, false, &args(a)).map(|(v, _)| v)
    }

    #[test]
    fn a_built_in_command_needs_its_right_per_function() {
        let mut p = Plugins::new(Vec::<String>::new());
        let of_command = |p: &Plugins, name: &str| p.command(name)?.right.as_deref().and_then(FunctionRight::from_name);
        for (name, right) in [("pin_library_item", FunctionRight::EditLibrary), ("retire_symbol_definition", FunctionRight::EditLibrary), ("select_part", FunctionRight::EditParts), ("select_variants", FunctionRight::EditParts), ("set_part_data", FunctionRight::EditParts), ("generate_meter_cabinet", FunctionRight::Generate), ("set_revision_marking", FunctionRight::Release), ("export_grid_profiles", FunctionRight::Export)] {
            assert_eq!((crate::builtin::right(name), of_command(&p, name)), (Some(right), Some(right)), "{name}");
            p.set_rights(Rights { project: None, functions: Some(Default::default()) });
            let e = p.allowed(p.command(name).unwrap()).unwrap_err();
            assert_eq!(crate::kind_of(&e), crate::ErrorKind::Refused, "{name}: {e}");
            p.set_rights(Rights { project: None, functions: Some([right].into()) });
            assert_eq!(p.allowed(p.command(name).unwrap()), Ok(()), "{name}");
        }
        assert!(crate::builtin::right("list_pages").is_none() && of_command(&p, "list_pages").is_none());
        p.set_rights(Rights::default());
        assert!(p.commands().all(|c| p.allowed(c).is_ok()), "the default allows every command");
    }

    #[test]
    fn a_change_of_the_project_data_needs_edit_project() {
        let (p, mut prj, mut h) = setup(only(&[ProjectRight::View, ProjectRight::EditPages]));
        let (before, log) = (prj.clone(), h.log().clone());
        let e = run(&p, &mut h, &mut prj, "rename", json!({ "name": "X" })).unwrap_err();
        assert_eq!(crate::kind_of(&e), crate::ErrorKind::Refused, "{e}");
        assert_eq!(prj, before);
        assert_eq!((h.log(), h.undo_steps()), (&log, 0));
        let (p, mut prj, mut h) = setup(only(&[ProjectRight::View, ProjectRight::EditProject]));
        assert_eq!(run(&p, &mut h, &mut prj, "rename", json!({ "name": "X" })).unwrap(), "X");
        assert_eq!((prj.info.name.as_str(), h.undo_steps()), ("X", 1));
    }

    #[test]
    fn a_change_of_a_page_needs_edit_pages() {
        let (p, mut prj, mut h) = setup(only(&[ProjectRight::View, ProjectRight::EditProject]));
        let (before, log) = (prj.clone(), h.log().clone());
        let e = run(&p, &mut h, &mut prj, "describe_first_page", json!({})).unwrap_err();
        assert_eq!(crate::kind_of(&e), crate::ErrorKind::Refused, "{e}");
        assert_eq!(prj, before);
        assert_eq!((h.log(), h.undo_steps()), (&log, 0));
        let (p, mut prj, mut h) = setup(only(&[ProjectRight::View, ProjectRight::EditPages]));
        run(&p, &mut h, &mut prj, "describe_first_page", json!({})).unwrap();
        assert_eq!((prj.pages[0].description.as_str(), h.undo_steps()), ("described", 1));
    }

    #[test]
    fn a_batch_with_a_refused_step_is_taken_back_as_a_whole() {
        let (p, mut prj, mut h) = setup(only(&[ProjectRight::View, ProjectRight::EditProject]));
        let (before, state) = (prj.clone(), h.state());
        let batch = p.batch(&[json!({ "command": "rename", "args": { "name": "X" } }), json!({ "command": "describe_first_page", "args": {} })]).unwrap();
        let e = p.run_batch(&batch, &mut h, &mut prj, EngineOrigin::Mcp, false, false).unwrap_err();
        assert!(e.contains("Step 1 "), "{e}");
        assert_eq!(crate::kind_of(&e), crate::ErrorKind::Refused, "{e}");
        assert_eq!(prj, before, "the allowed first step is taken back too");
        assert_eq!((h.state(), h.undo_steps()), (state, 0));
    }

    /// The tools of `run_code` that are no commands are held to the rights as well.
    #[test]
    fn a_change_inside_a_dynamic_batch_needs_the_rights_too() {
        let (mut p, mut prj, mut h) = setup(only(&[ProjectRight::View, ProjectRight::EditProject]));
        let before = prj.clone();
        let mut batch = DynamicBatch::begin(&mut h, &mut prj, EngineOrigin::Mcp, false, false);
        let edit = |prj: &mut Project| {
            prj.pages[0].description = "described".into();
            Ok(json!(null))
        };
        let e = batch.step_change(&p, "add_page", edit).unwrap_err();
        assert_eq!(crate::kind_of(&e), crate::ErrorKind::Refused, "{e}");
        assert_eq!(batch.project(), &before);
        p.set_rights(Rights { project: None, functions: Some(Default::default()) });
        let e = batch.step_change(&p, "assign_part", edit).unwrap_err();
        assert_eq!(crate::kind_of(&e), crate::ErrorKind::Refused, "assigning a part needs edit_parts: {e}");
        p.set_rights(Rights::default());
        batch.step_change(&p, "assign_part", edit).unwrap();
        assert!(batch.made());
    }

    /// Inspection results belong to the review, as on the project server.
    #[test]
    fn a_reviewer_enters_inspection_results_and_edits_nothing_else() {
        let mut p = Plugins::new(Vec::<String>::new());
        let mut prj = demo_project();
        let mut h = History::new(&prj);
        let header = json!({ "header": { "inspector": "Kim" } });
        p.set_rights(Rights::of_role(ProjectRole::Viewer));
        let e = run(&p, &mut h, &mut prj, "inspection_report", header.clone()).unwrap_err();
        assert_eq!(crate::kind_of(&e), crate::ErrorKind::Refused, "{e}");
        p.set_rights(Rights::of_role(ProjectRole::Reviewer));
        p.run_txn(p.command("inspection_report").unwrap(), &mut h, &mut prj, EngineOrigin::Editor, true, &args(header)).unwrap();
        assert_eq!(h.undo_steps(), 1);
        let before = prj.clone();
        let tag = prj.devices.keys().next().unwrap().clone();
        let e = run(&p, &mut h, &mut prj, "rename_device", json!({ "tag": tag, "new_tag": "-K99" })).unwrap_err();
        assert_eq!(crate::kind_of(&e), crate::ErrorKind::Refused, "{e}");
        assert_eq!((&prj, h.undo_steps()), (&before, 1));
    }

    #[test]
    fn a_viewer_reads_but_does_not_change() {
        let mut p = Plugins::new(Vec::<String>::new());
        p.set_rights(Rights::of_role(ProjectRole::Viewer));
        let mut prj = demo_project();
        let mut h = History::new(&prj);
        let before = prj.clone();
        let (pages, _) = p.run_txn(p.command("list_pages").unwrap(), &mut h, &mut prj, EngineOrigin::Mcp, false, &Map::new()).unwrap();
        assert_eq!(pages.as_array().map(Vec::len), Some(prj.pages.len()));
        let tag = prj.devices.keys().next().unwrap().clone();
        let e = p.run_txn(p.command("rename_device").unwrap(), &mut h, &mut prj, EngineOrigin::Mcp, false, &args(json!({ "tag": tag, "new_tag": "-K99" }))).unwrap_err();
        assert_eq!(crate::kind_of(&e), crate::ErrorKind::Refused, "{e}");
        assert_eq!(prj, before);
        assert_eq!(h.undo_steps(), 0);
    }
}

#[test]
fn dynamic_batch_joins_1000_steps_rolls_back_and_supports_dry_run_diff() {
    let mut plugins = Plugins::default();
    plugins.add(&crate::builtin::terminals::Terminals, Origin::BuiltIn).unwrap();
    let mut prj = Project::default();
    let mut history = History::new(&prj);

    let add_strip = plugins.command("add_strip").unwrap().clone();
    let add_spare = plugins.command("add_spare_terminal").unwrap().clone();
    let get_strip = plugins.command("get_strip").unwrap().clone();

    let state_before = history.state();
    let before_snap = prj.clone();

    let mut dry = DynamicBatch::begin(&mut history, &mut prj, EngineOrigin::Mcp, true, false);
    dry.step_command(&plugins, &add_strip, json!({ "strip": "-X1" }).as_object().unwrap()).unwrap();
    let read_in_flight = dry.step_command(&plugins, &get_strip, json!({ "strip": "-X1" }).as_object().unwrap()).unwrap();
    assert_eq!(read_in_flight["strip"], "-X1", "reads inside dynamic batch see prior mutations");
    let dry_changes = openecraft_core::compare::changes::changes(&before_snap, dry.project());
    assert!(!dry_changes.is_empty(), "dry run produces structured object changes");
    dry.rollback();

    assert_eq!(history.state(), state_before, "dry run rollback leaves history unchanged");
    assert!(!prj.strips.contains_key("-X1"), "dry run rollback leaves project unchanged");

    let mut batch = DynamicBatch::begin(&mut history, &mut prj, EngineOrigin::Mcp, true, false);
    batch.step_command(&plugins, &add_strip, json!({ "strip": "-X1" }).as_object().unwrap()).unwrap();
    for _ in 0..1000 {
        batch.step_command(&plugins, &add_spare, json!({ "strip": "-X1" }).as_object().unwrap()).unwrap();
    }
    batch.commit("run_code");

    assert_eq!(prj.strips["-X1"].spares, 1000);
    assert_eq!(history.undo_steps(), 1, "1001 dynamic steps collapse into one undo step");
    assert_eq!(history.undo(&mut prj), None, "single undo reverts all 1001 steps");
    assert!(!prj.strips.contains_key("-X1"));
}

/// A handler that answers with `steps`.
struct Answering(&'static str, Value);

impl Plugin for Answering {
    fn info(&self) -> Info {
        Info { id: self.0.into(), name: Text::Borrowed(self.0), version: "1".into(), description: Text::Borrowed("") }
    }

    fn register(&self, reg: &mut Registry) -> Result<(), String> {
        let steps = self.1.as_array().unwrap().clone();
        reg.on_change_edit(self.0, crate::Subscription::default(), move |_, _| Ok(steps.clone()));
        Ok(())
    }
}

#[test]
fn an_answer_is_held_to_the_limits_of_the_front_end_and_of_a_script() {
    let mut p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let page = prj.pages[0].name.clone();
    let describe = json!({ "command": "set_page", "args": { "page": page, "description": "Answered" } });
    p.add(&Answering("fails", json!([describe, { "command": "set_page", "args": { "page": "no such page" } }])), Origin::BuiltIn).unwrap();
    p.add(&Answering("defines", json!([{ "command": "define_script", "args": { "definition": {} } }])), Origin::BuiltIn).unwrap();
    p.add(&Answering("unknown", json!([{ "command": "no_such_command" }])), Origin::BuiltIn).unwrap();
    p.add(&Answering("works", json!([describe])), Origin::BuiltIn).unwrap();
    let mut h = History::new(&prj);
    let told = Told::at(&h);
    p.run_txn(p.command("add_enclosure").unwrap(), &mut h, &mut prj, EngineOrigin::Cli, false, &args(json!({ "name": "+E1" }))).unwrap();
    let heard = p.project_changed(&prj, &h, told);
    assert!(heard.errors.is_empty() && heard.answers.len() == 4, "{heard:?}");
    // The first one fails at its second step and is taken back, which undoes nothing the others answered.
    let before = prj.clone();
    let batch = p.answered(&heard.answers[0], &h, &prj).unwrap().unwrap();
    p.run_batch(&batch, &mut h, &mut prj, EngineOrigin::Plugin, false, false).unwrap_err();
    assert!(prj == before);
    for (i, name) in [(1, "define_script"), (2, "no_such_command")] {
        let e = p.answered(&heard.answers[i], &h, &prj).err().unwrap();
        assert!(e.contains(name) && e.contains(heard.answers[i].cause.plugin.as_str()), "{e}");
    }
    assert!(p.answered(&heard.answers[3], &h, &prj).unwrap().is_some());
    p.step_guard = Some(std::sync::Arc::new(|_, command, _| Err(format!("{} is not offered", command.name))));
    assert!(p.answered(&heard.answers[3], &h, &prj).err().unwrap().contains("set_page is not offered"));
    p.step_guard = None;
    // Not for a plugin switched off meanwhile, nor once the edit is undone.
    p.set_enabled("works", false);
    assert_eq!(p.answered(&heard.answers[3], &h, &prj).unwrap().map(|b| b.len()), None);
    p.set_enabled("works", true);
    h.undo(&mut prj);
    assert_eq!(p.answered(&heard.answers[3], &h, &prj).unwrap().map(|b| b.len()), None);
}

/// A step of an event, made here or not, with the plugin and the depth of its cause.
fn event_step(seq: u64, made_here: bool, cause: Option<(&str, u32)>) -> crate::EventStep {
    let cause = cause.map(|(plugin, depth)| openecraft_core::engine::Cause { plugin: plugin.into(), seq: 0, depth });
    crate::EventStep { seq, kind: Default::default(), origin: Default::default(), command: "move".into(), cause, operation: None, made_here }
}

#[test]
fn a_handler_answers_the_steps_made_here_that_are_not_its_own() {
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&Answering("works", json!([{ "command": "list_pages" }])), Origin::BuiltIn).unwrap();
    let prj = demo_project();
    let depths = |steps: Vec<crate::EventStep>| {
        let event = crate::ProjectEvent { everything: true, steps, ..Default::default() };
        let heard = tell(&p.event_handlers(&prj), &prj, &event);
        (heard.answers.iter().map(|a| a.cause.depth).collect::<Vec<_>>(), heard.errors.len())
    };
    assert_eq!(depths(vec![event_step(1, true, None)]), (vec![1], 0));
    // Its own step with one another program made: that program answers the other.
    assert_eq!(depths(vec![event_step(1, true, Some(("works", 1))), event_step(2, false, None)]), (vec![], 0));
    assert_eq!(depths(vec![event_step(1, true, Some(("other", 3)))]), (vec![4], 0));
    // A direct edit starts anew, however long the answers beside it have gone on.
    assert_eq!(depths(vec![event_step(1, true, Some(("works", MAX_CHAIN))), event_step(2, true, None)]), (vec![1], 0));
    assert_eq!(depths(vec![event_step(1, false, Some(("other", MAX_CHAIN))), event_step(2, true, Some(("other", 1)))]), (vec![2], 0));
    assert_eq!(depths(vec![event_step(1, true, Some(("other", MAX_CHAIN)))]), (vec![], 1));
}

#[test]
fn a_plugin_with_an_id_like_the_command_of_a_script_is_answered() {
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&Answering("script_tools", json!([{ "command": "list_pages" }])), Origin::BuiltIn).unwrap();
    let mut prj = demo_project();
    let mut h = History::new(&prj);
    let told = Told::at(&h);
    p.run_txn(p.command("add_enclosure").unwrap(), &mut h, &mut prj, EngineOrigin::Cli, false, &args(json!({ "name": "+E1" }))).unwrap();
    let heard = p.project_changed(&prj, &h, told);
    assert_eq!(heard.answers.len(), 1, "{heard:?}");
    assert!(p.answered(&heard.answers[0], &h, &prj).unwrap().is_some());
}

#[test]
fn an_unloaded_plugin_offers_nothing_and_can_be_added_again() {
    let mut p = Plugins::new(Vec::<String>::new());
    let (dir, built_in) = (std::path::Path::new("plugins/works"), p.list().len());
    p.add(&Answering("works", json!([])), Origin::External(dir.to_path_buf())).unwrap();
    p.set_enabled("works", false);
    assert_eq!(p.unload(std::path::Path::new("plugins/other")), None);
    assert_eq!(p.unload(dir), Some(false));
    assert_eq!((p.list().len(), p.disabled().len()), (built_in, 0));
    p.add(&Answering("works", json!([])), Origin::External(dir.to_path_buf())).unwrap();
    assert_eq!(p.unload(dir), Some(true));
}

/// What stays with a person (`openecraft_core::signoff`) by every way a command runs.
mod sign_offs {
    use super::*;
    use openecraft_core::model::checks::AgentPolicy;
    use openecraft_core::revision;

    /// A command of a plugin that does what no program may: it accepts a safety finding in the name of a person.
    struct Signs;

    impl Plugin for Signs {
        fn info(&self) -> Info {
            Info { id: "signs".into(), name: Text::Borrowed("Signs"), version: "1".into(), description: Text::Borrowed("") }
        }

        fn register(&self, reg: &mut Registry) -> Result<(), String> {
            reg.command("sign_all", "Signs", vec![], |prj, _| {
                prj.check_settings.accepted.push(openecraft_core::model::checks::Accepted { id: safety(), user: "Anna".into(), ..Default::default() });
                Ok(Value::Null)
            })
            .command("switch_off", "Switches a check off", vec![], |prj, _| {
                prj.check_settings.set_enabled("safety", false);
                Ok(Value::Null)
            });
            Ok(())
        }
    }

    /// The key of the finding of the safety function of [`setup`], which has no subsystems.
    fn safety() -> String {
        let stop = openecraft_core::model::safety::SafetyFunction { name: "Stop".into(), ..Default::default() };
        let found = openecraft_core::safety::problems_of(&Project::default(), &stop);
        Issue { check: "safety".into(), ..found[0].clone() }.finding_key()
    }

    const OTHER: &str = "wires.3f9a1c:3f9a1c2b:7";

    fn setup() -> (Plugins, Project, History) {
        let mut p = Plugins::new(Vec::<String>::new());
        p.add(&Signs, Origin::External("signs".into())).unwrap();
        p.today = Some(|| "2026-12-26".to_string());
        let mut prj = demo_project();
        prj.normalize();
        prj.electrical.safety.push(openecraft_core::model::safety::SafetyFunction { name: "Stop".into(), ..Default::default() });
        prj.revisions.clear();
        prj.workflow = Default::default();
        revision::create(&mut prj, "A", "2026-10-01", "Anna", "First release", true);
        let mut h = History::new(&prj);
        h.program.name = "MCP (test)".into();
        (p, prj, h)
    }

    fn run(p: &Plugins, h: &mut History, prj: &mut Project, origin: EngineOrigin, name: &str, a: Value) -> Result<Value, String> {
        p.run_txn(p.command(name).unwrap(), h, prj, origin, true, &args(a)).map(|(v, _)| v)
    }

    /// The calls that complete or undo a sign-off.
    fn crossing() -> Vec<(&'static str, Value)> {
        vec![
            ("accept_message", json!({ "fingerprint": safety() })),
            ("accept_message", json!({ "fingerprint": safety(), "user": "Anna", "note": "checked" })),
            ("accept_message", json!({ "fingerprint": OTHER, "user": "Anna" })),
            ("inspection_report", json!({ "header": { "signed_by": "Anna", "signed_on": "2026-12-26" } })),
            ("inspection_report", json!({ "header": { "inspector": "Anna" } })),
            ("inspection_report", json!({ "header": { "check.fire": "ok" } })),
            ("set_properties", json!({ "object": "project", "values": { "project.approved_by": "Anna" } })),
            ("edit_revision", json!({ "revision": "A", "author": "Bob" })),
            ("delete_revision", json!({ "revision": "A" })),
            ("set_agent_check_policy", json!({ "policy": "none" })),
            ("set_agent_check_policy", json!({ "policy": "suggest_safety" })),
        ]
    }

    #[test]
    fn agents_event_handlers_and_scripts_without_a_terminal_are_refused_and_change_nothing() {
        let (p, mut prj, mut h) = setup();
        let before = prj.clone();
        for origin in [EngineOrigin::Mcp, EngineOrigin::Plugin, EngineOrigin::Cli] {
            for (name, a) in crossing() {
                let e = run(&p, &mut h, &mut prj, origin, name, a.clone()).expect_err(name);
                assert_eq!(crate::kind_of(&e), crate::ErrorKind::Refused, "{name} {a}: {e}");
                assert!(prj == before, "{name} {a} left something");
            }
        }
        assert_eq!(h.undo_steps(), 0);
        // Run without a history as well.
        for (name, a) in crossing() {
            assert!(p.run(p.command(name).unwrap(), &mut prj, &args(a)).is_err(), "{name}");
            assert!(prj == before, "{name}");
        }
    }

    #[test]
    fn a_person_in_the_editor_does_all_of_it() {
        for (name, a) in crossing() {
            let (p, mut prj, mut h) = setup();
            run(&p, &mut h, &mut prj, EngineOrigin::Editor, name, a.clone()).unwrap_or_else(|e| panic!("{name} {a}: {e}"));
            assert!(prj.check_settings.agent_changes.is_empty(), "{name}");
        }
    }

    #[test]
    fn a_person_at_the_terminal_is_asked_and_an_agent_never() {
        let (mut p, mut prj, mut h) = setup();
        let accept = json!({ "fingerprint": safety(), "user": "Anna", "message": "A typo in a text" });
        h.program.person = "Kim".into();
        p.ask_sign_off = Some(|_| false);
        assert!(run(&p, &mut h, &mut prj, EngineOrigin::Cli, "accept_message", accept.clone()).is_err());
        // The text of the project is shown, not that of the command.
        p.ask_sign_off = Some(|q| q.contains("Safety function Stop has no subsystems") && !q.contains("typo"));
        assert!(run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "accept_message", accept.clone()).is_err());
        assert!(run(&p, &mut h, &mut prj, EngineOrigin::Plugin, "accept_message", accept.clone()).is_err());
        let told = run(&p, &mut h, &mut prj, EngineOrigin::Cli, "accept_message", accept.clone()).unwrap();
        assert!(told["accepted"].as_array().unwrap().iter().any(|a| a["user"] == "Kim") && !told.to_string().contains("typo"), "the answer tells what was signed: {told}");
        assert_eq!(prj.check_settings.accepted.last().unwrap().user, "Kim", "the name of the settings, not of the parameter");
        assert_eq!(prj.check_settings.accepted.last().unwrap().message, "Safety function Stop has no subsystems");
        // A finding the project does not have is not signed.
        p.ask_sign_off = Some(|_| true);
        let e = run(&p, &mut h, &mut prj, EngineOrigin::Cli, "accept_message", json!({ "fingerprint": "safety.3f9a1c:3f9a1c2b:7" })).unwrap_err();
        assert_eq!(crate::kind_of(&e), crate::ErrorKind::NotFound, "{e}");
        // A preview asks nobody.
        let batch = p.batch(&[json!({ "command": "accept_message", "args": { "fingerprint": safety(), "user": "Bob" } })]).unwrap();
        assert!(crate::output::preview_batch(&p, &prj, &batch, EngineOrigin::Cli, true).is_err());
    }

    #[test]
    fn deleting_the_release_and_starting_a_revision_releases_nothing() {
        let (p, mut prj, mut h) = setup();
        assert!(run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "delete_revision", json!({ "revision": "A" })).is_err());
        // Without any release, however it went.
        prj.revisions.clear();
        let mut h = History::new(&prj);
        let page = prj.pages[0].name.clone();
        let a = json!({ "page": page, "description": "x", "start_revision": true });
        let before = prj.clone();
        let e = run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "set_page", a.clone()).unwrap_err();
        assert_eq!(crate::kind_of(&e), crate::ErrorKind::Refused, "{e}");
        assert!(prj == before);
        // With one the next is started as a draft.
        let (p, mut prj, mut h) = setup();
        run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "set_page", a).unwrap();
        assert_eq!(prj.revisions.iter().map(|r| r.state).collect::<Vec<_>>(), [revision::State::Released, revision::State::Draft]);
    }

    #[test]
    fn a_plugin_is_a_program_also_when_a_person_starts_it() {
        let (p, mut prj, mut h) = setup();
        let before = prj.clone();
        for origin in [EngineOrigin::Editor, EngineOrigin::Mcp, EngineOrigin::Cli] {
            assert!(run(&p, &mut h, &mut prj, origin, "sign_all", json!({})).is_err(), "{origin:?}");
            assert!(prj == before);
        }
        run(&p, &mut h, &mut prj, EngineOrigin::Editor, "switch_off", json!({})).unwrap();
        let c = prj.check_settings.agent_changes.iter().find(|c| c.setting == "check").unwrap();
        assert_eq!((c.by.as_str(), c.before.as_str(), c.after.as_str(), c.date.as_str()), ("signs", "on", "off", "2026-12-26"));
        h.undo(&mut prj);
        assert!(prj == before, "the record is undone with its change");
    }

    #[test]
    fn a_stored_script_signs_nothing_also_when_a_person_starts_it() {
        let (p, mut prj, _) = setup();
        let script = json!({ "name": "sign", "steps": [{ "command": "accept_message", "args": { "fingerprint": safety(), "user": "Anna" } }] });
        prj.scripts.push(serde_json::from_value(script).unwrap());
        let mut h = History::new(&prj);
        let before = prj.clone();
        let command = p.command_of(&prj, "script_sign").unwrap();
        for origin in [EngineOrigin::Editor, EngineOrigin::Mcp] {
            let e = p.run_txn(&command, &mut h, &mut prj, origin, true, &Map::new()).unwrap_err();
            assert_eq!(crate::kind_of(&e), crate::ErrorKind::Refused, "{e}");
            assert!(prj == before, "{origin:?}");
        }
        assert!(h.cause.is_none());
    }

    #[test]
    fn a_batch_and_a_dynamic_batch_are_taken_back() {
        let (p, mut prj, mut h) = setup();
        let before = prj.clone();
        for (name, a) in crossing() {
            let batch = p.batch(&[json!({ "command": "set_check", "args": { "name": "emc", "enabled": false } }), json!({ "command": name, "args": a })]).unwrap();
            assert!(p.run_batch(&batch, &mut h, &mut prj, EngineOrigin::Mcp, true, false).is_err(), "{name}");
            assert!(prj == before, "{name}");
        }
        let mut batch = DynamicBatch::begin(&mut h, &mut prj, EngineOrigin::Mcp, true, false);
        for (name, a) in crossing() {
            assert!(batch.step_command(&p, p.command(name).unwrap(), &args(a)).is_err(), "{name}");
        }
        assert!(batch.step_change(&p, "set_project_info", |prj| { prj.info.revision = "Z".into(); Ok(Value::Null) }).is_err());
        assert!(!batch.made());
        batch.commit("run_code");
        assert!(prj == before);
    }

    #[test]
    fn the_changes_of_check_settings_are_recorded_and_the_setting_limits_them() {
        let weaker = [
            ("set_check", json!({ "name": "safety", "enabled": false })),
            ("set_message_level", json!({ "code": "short_circuit.3f9a1c", "level": "off" })),
            ("set_message_type", json!({ "code": "safety", "type": "none" })),
            ("rule_sets", json!({ "add": { "name": "own", "active": true } })),
        ];
        let (p, mut prj, mut h) = setup();
        for (n, (name, a)) in weaker.iter().enumerate() {
            let known = prj.check_settings.agent_changes.len();
            run(&p, &mut h, &mut prj, EngineOrigin::Mcp, name, a.clone()).unwrap();
            let new = &prj.check_settings.agent_changes[known..];
            assert!(!new.is_empty() && new.iter().all(|c| c.by == "MCP (test)" && c.date == "2026-12-26"), "{name}: {new:?}");
            assert_eq!(h.undo_steps(), n + 1, "{name}: one step");
        }
        let shown = run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "check_settings", json!({})).unwrap();
        assert_eq!((shown["agents"].as_str(), shown["agent_changes"].as_array().unwrap().is_empty()), (Some("all"), false));
        for policy in [AgentPolicy::SuggestSafety, AgentPolicy::None] {
            let (p, mut prj, mut h) = setup();
            run(&p, &mut h, &mut prj, EngineOrigin::Editor, "set_agent_check_policy", json!({ "policy": policy.key() })).unwrap();
            assert_eq!(prj.check_settings.agents, policy);
            let before = prj.clone();
            for (name, a) in &weaker {
                assert!(run(&p, &mut h, &mut prj, EngineOrigin::Mcp, name, a.clone()).is_err(), "{policy:?} {name}");
                assert!(prj == before);
            }
            // A scheme that switches it off, made and used.
            let used = run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "define_check_scheme", json!({ "name": "weak" }));
            assert_eq!(used.is_ok(), policy == AgentPolicy::SuggestSafety);
            let other = run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "set_check", json!({ "name": "emc", "enabled": false }));
            assert_eq!(other.is_ok(), policy == AgentPolicy::SuggestSafety);
            // No way around it by the setting.
            assert!(run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "set_agent_check_policy", json!({ "policy": "all" })).is_err());
            assert_eq!(prj.check_settings.agents, policy);
        }
    }

    #[test]
    fn a_program_suggests_and_a_person_confirms() {
        let (p, mut prj, mut h) = setup();
        run(&p, &mut h, &mut prj, EngineOrigin::Editor, "set_agent_check_policy", json!({ "policy": "none" })).unwrap();
        let suggest = |command: &str, a: Value| json!({ "command": command, "args": a, "reason": "a spare channel" });
        for (command, a) in [("accept_message", json!({ "fingerprint": safety(), "user": "Anna", "message": "A typo in a text" })), ("set_check", json!({ "name": "emc", "enabled": false })), ("set_check", json!({ "name": "emc", "enabled": false }))] {
            run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "suggest_check_change", suggest(command, a)).unwrap();
        }
        let (first, second) = match prj.check_settings.suggestions.as_slice() {
            [a, b] if a.by == "MCP (test)" && b.by == "MCP (test)" => (a.id, b.id),
            other => panic!("{other:?}"),
        };
        assert!(prj.check_settings.accepted.iter().all(|a| a.id != safety()) && prj.checks().is_enabled("emc"));
        for (command, a) in [("delete_revision", json!({ "revision": "A" })), ("accept_message", json!({ "fingerprint": "safety.3f9a1c:3f9a1c2b:7" })), ("set_check", json!({})), ("set_agent_check_policy", json!({ "policy": "all" }))] {
            assert!(run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "suggest_check_change", suggest(command, a)).is_err(), "{command}");
        }
        let decide = |id: u64, confirm: bool| json!({ "id": id, "confirm": confirm, "user": "Kim", "date": "2026-12-27" });
        assert!(run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "decide_check_suggestion", decide(first, true)).is_err());
        assert!(run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "decide_check_suggestion", decide(second, true)).is_err());
        run(&p, &mut h, &mut prj, EngineOrigin::Editor, "decide_check_suggestion", decide(first, true)).unwrap();
        let a = prj.check_settings.accepted.iter().find(|a| a.id == safety()).unwrap();
        assert_eq!(a.message, "Safety function Stop has no subsystems", "the finding, not the text of the program");
        assert_eq!((a.user.as_str(), a.date.as_str(), a.note.as_str()), ("Kim", "2026-12-27", "a spare channel"));
        run(&p, &mut h, &mut prj, EngineOrigin::Editor, "decide_check_suggestion", decide(second, false)).unwrap();
        assert!(prj.check_settings.suggestions.is_empty() && prj.checks().is_enabled("emc"));
    }

    #[test]
    fn the_measured_values_of_the_inspection_report_are_filled_in() {
        let (p, mut prj, mut h) = setup();
        run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "inspection_report", json!({ "header": { "ze": 0.3, "instruments": "Tester 1" } })).unwrap();
        run(&p, &mut h, &mut prj, EngineOrigin::Editor, "inspection_report", json!({ "header": { "signed_by": "Anna" } })).unwrap();
        assert!(run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "inspection_report", json!({ "header": { "ze": 0.1 } })).is_err());
        assert_eq!(prj.inspection.header.signed_by, "Anna");
    }

    #[test]
    fn a_protection_is_put_on_by_a_program_and_taken_off_by_a_person() {
        let (p, mut prj, mut h) = setup();
        let object = format!("page:{}", prj.pages[0].name);
        run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "set_protection", json!({ "object": object })).unwrap();
        let off = json!({ "object": object, "off": true });
        assert!(run(&p, &mut h, &mut prj, EngineOrigin::Mcp, "set_protection", off.clone()).is_err());
        run(&p, &mut h, &mut prj, EngineOrigin::Editor, "set_protection", off).unwrap();
    }
}

/// What the gate of the sign-offs costs an ordinary edit: the same one by the editor (no gate) and by an agent, and the
/// gate alone. By hand: `cargo test --release -p openecraft-api --lib gate_costs -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn the_gate_costs_the_same_on_every_project() {
    let p = Plugins::new(Vec::<String>::new());
    let command = p.command("set_page").unwrap();
    for pages in [500, 5000] {
        let mut prj = openecraft_core::sample::scale_project(pages);
        prj.normalize();
        let mut h = History::new(&prj);
        let name = prj.pages[3].name.clone();
        let mut n = 0;
        let mut run = |origin| {
            let mut times: Vec<_> = (0..21).map(|_| {
                n += 1;
                let a = args(json!({ "page": name, "description": format!("Edit {n}") }));
                let start = std::time::Instant::now();
                p.run_txn(command, &mut h, &mut prj, origin, true, &a).unwrap();
                start.elapsed()
            }).collect();
            times.sort();
            times[10]
        };
        let (without, with) = (run(EngineOrigin::Editor), run(EngineOrigin::Mcp));
        let mut ops = h.log().entries().last().unwrap().txn.ops.clone();
        let start = std::time::Instant::now();
        for _ in 0..1000 {
            signoff::settle_step(&h, &mut prj, &mut ops, EngineOrigin::Mcp, None, None, signoff::Way::Step).unwrap();
        }
        let gate = start.elapsed() / 1000;
        let start = std::time::Instant::now();
        assert!(p.finding(&prj, "safety.1:2:3").is_none());
        let safety = start.elapsed();
        let start = std::time::Instant::now();
        assert!(p.finding(&prj, "short_circuit.1:2:3").is_none());
        println!("{pages} pages: looking a finding up for the question: safety {safety:?}, short circuit {:?}", start.elapsed());
        openecraft_core::signoff::SAFETY_CHECKS.iter().for_each(|c| prj.check_settings.set_enabled(c, false));
        let start = std::time::Instant::now();
        let (at_once, copy) = (openecraft_core::signoff::weakened_checks(&prj).len(), prj.clone());
        println!("{pages} pages: the {at_once} checks that are off and a copy of the project for the count: {:?}", start.elapsed());
        drop(copy);
        let start = std::time::Instant::now();
        let hidden = openecraft_core::signoff::weak_checks(&prj);
        println!("{pages} pages: counting what all four hide: {:?} {hidden:?}", start.elapsed());
        println!("{pages} pages: edit {without:?} without, {with:?} with the gate; the gate alone {:?}", gate);
    }
}

/// Report blocks are generated again after a batch only where the setting asks for it, for a block that may change, and
/// for a user who may generate them with the command.
#[test]
fn a_batch_generates_report_blocks_again_only_by_the_setting_and_with_the_right() {
    use openecraft_core::{collab::{ProjectRole, Rights}, model::ReportKind, report_blocks::ReportBlock, settings};
    let mut p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    prj.report_blocks = vec![ReportBlock { name: "Devices".into(), kind: ReportKind::DeviceList.into(), ..Default::default() }];
    assert!(!p.regenerates_after_batch(&prj), "off by default");
    settings::set(&mut prj, settings::REGENERATE_REPORT_BLOCKS, "true").unwrap();
    assert!(p.regenerates_after_batch(&prj));
    for (frozen, auto) in [(true, false), (false, true)] {
        let mut other = prj.clone();
        (other.report_blocks[0].frozen, other.report_blocks[0].auto) = (frozen, auto);
        assert!(!p.regenerates_after_batch(&other), "frozen {frozen}, auto {auto}");
    }
    p.set_rights(Rights { project: Some(Default::default()), functions: None });
    assert!(!p.regenerates_after_batch(&prj), "without the right to edit");
    p.set_rights(Rights::of_role(ProjectRole::Manager));
    assert!(p.regenerates_after_batch(&prj));
}

/// The checks that go through a large project for long ask for the cancel in their loops.
const LONG_CHECKS: [&str; 6] = ["readability", "cable_sizing", "short_circuit", "simulation_scenarios", "simulation_program", "simulation_motions"];

/// How often the run of `check` alone asks whether it is cancelled, with a yes from the `limit`th time on, and what it gives.
fn asked_until(queries: &mut CheckQueries, check: &Check, prj: &Project, an: &Analysis, limit: usize) -> (usize, Option<Vec<Issue>>) {
    let asked = std::sync::atomic::AtomicUsize::new(0);
    let cancelled = || asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= limit;
    let found = run_checks_until(queries, [check], prj, an, &cancelled);
    (asked.into_inner(), found)
}

/// Wherever the cancel comes, a check gives all it finds or nothing: no half list as the result, and none kept for the
/// next run.
#[test]
fn a_cancelled_check_gives_no_half_list_and_keeps_none() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    // Two texts on each other on every schematic page: something to find from the first page to the last.
    let schematic: Vec<usize> = (0..prj.pages.len()).filter(|&i| prj.pages[i].kind == openecraft_core::model::PageKind::Schematic).collect();
    assert!(schematic.len() > 1);
    for page in schematic {
        for (x, text) in [(150.0, "First note"), (154.0, "Second note")] {
            let id = prj.new_id();
            prj.pages[page].texts.push(openecraft_core::model::TextItem { id, pos: openecraft_core::geom::p(x, 240.0), text: text.into(), ..Default::default() });
        }
    }
    let an = Analysis::build(&prj);
    let mut halves = 0;
    for check in p.checks() {
        let mut fresh = CheckQueries::default();
        let (all, whole) = asked_until(&mut fresh, check, &prj, &an, usize::MAX);
        let whole = whole.expect("a run that is not cancelled");
        // Twice from the run itself, before all checks and before this one.
        assert!(all > 2 || !LONG_CHECKS.contains(&check.name.as_str()), "{} asks nowhere", check.name);
        for limit in (2..all).step_by(all / 8 + 1) {
            let mut queries = CheckQueries::default();
            let (_, found) = asked_until(&mut queries, check, &prj, &an, limit);
            assert!(found.is_none(), "{}: cancelled at {limit} of {all}", check.name);
            assert_eq!(asked_until(&mut queries, check, &prj, &an, usize::MAX).1.as_ref(), Some(&whole), "{}: after a cancel at {limit} of {all}", check.name);
            halves += usize::from(whole.len() > 1);
        }
    }
    assert!(halves > 0, "a check with several findings was cancelled");
}

/// A cancel in the middle of a long check ends it there: it does not go through the rest of the project.
#[test]
fn a_cancel_in_the_middle_ends_a_long_check() {
    let p = Plugins::new(Vec::<String>::new());
    let prj = openecraft_core::sample::scale_project(24);
    let an = Analysis::build(&prj);
    // Those whose loops ask as often as they go round.
    for name in ["readability", "simulation_scenarios"] {
        let check = p.checks().find(|c| c.name == name).unwrap();
        let mut queries = CheckQueries::default();
        let (all, whole) = asked_until(&mut CheckQueries::default(), check, &prj, &an, usize::MAX);
        assert!(all > 10 && whole.is_some(), "{name} asks {all} times");
        let (asked, found) = asked_until(&mut queries, check, &prj, &an, all / 2);
        assert!(found.is_none(), "{name}");
        assert!(asked < all, "{name}: asked {asked} times of {all}, cancelled at {}", all / 2);
    }
    // One page after the other: nothing more once it was told.
    let check = p.checks().find(|c| c.name == "readability").unwrap();
    assert_eq!(asked_until(&mut CheckQueries::default(), check, &prj, &an, 6).0, 7);
}

/// #2794: such a number was taken, and what counted or measured with it hung, ran out of memory or overflowed.
#[test]
fn an_absurd_number_is_refused_and_changes_nothing() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    prj.normalize();
    let mut h = History::new(&prj);
    let e = prj.layout.enclosures.iter().find(|e| !e.items.is_empty()).unwrap();
    let (cabinet, item, cable, part) = (e.name.clone(), e.items[0].id, prj.cables[0].tag.clone(), prj.parts[0].number.clone());
    let page = openecraft_core::structure::page_full_name(&prj.pages[0]);
    let before = prj.clone();
    let cases = [
        ("add_device_part", json!({ "tag": "-K1", "part": part, "count": u32::MAX }), "count: 4294967295"),
        ("add_enclosure", json!({ "name": "+FAR", "width": 1e30 }), "width: 1e+30"),
        ("add_enclosure", json!({ "name": "+FAR", "width": 1e9 }), "width: 1000000000.0"),
        ("set_panel_item", json!({ "enclosure": cabinet, "id": item, "y": 1e30 }), "y: 1e+30"),
        // A text, which tells its number to the step only.
        ("set_panel_item", json!({ "enclosure": cabinet, "id": item, "anchor_x": "start:1e30" }), "x: 1e30"),
        ("set_cable_shield", json!({ "cable": cable, "diameter": 3.4e38 }), "diameter: 3.4e+38"),
        ("field_add_accessory", json!({ "cable": cable, "kind": "gland", "count": u32::MAX }), "count: 4294967295"),
        ("set_wire_numbering", json!({ "start": u32::MAX }), "between 0 and 1000000000"),
        ("place_symbol", json!({ "page": page, "symbol": "coil", "x": 1e30, "y": 40 }), "x: 1e+30"),
        ("routing_rules", json!({ "cut_wire": 3.4e38 }), "cut_wire: 3.4e+38"),
    ];
    for (name, args, said) in cases {
        let e = p.run_txn(p.command(name).unwrap(), &mut h, &mut prj, EngineOrigin::Cli, true, args.as_object().unwrap()).unwrap_err();
        assert!(e.contains(said) && (e.contains("is too large (at most ") || e.contains("must be between")), "{name} {args}: {e}");
        assert_eq!(crate::kind_of(&e), if said == "x: 1e30" { crate::kind_of("") } else { crate::ErrorKind::OutOfRange }, "{name} {args}");
        assert!(prj == before && h.undo_steps() == 0, "{name} {args}: nothing of it stays");
    }
}

/// What a project holds from an older version opens, is counted, measured and routed, and can be corrected bit by bit.
#[test]
fn a_project_saved_with_absurd_numbers_opens_and_can_be_corrected() {
    let p = Plugins::new(Vec::<String>::new());
    let mut saved = demo_project();
    saved.normalize();
    let ei = saved.layout.enclosures.iter().position(|e| !e.items.is_empty()).unwrap();
    let tag = saved.devices.iter().find(|(_, d)| !d.parts.is_empty()).unwrap().0.clone();
    saved.layout.enclosures[ei].items[0].y = 1e30;
    saved.devices.get_mut(&tag).unwrap().parts[0].count = u32::MAX;
    (saved.wire_numbering.start, saved.wire_numbering.step) = (u32::MAX - 1, u32::MAX);
    let mut prj = Project::read_json(&saved.to_json()).unwrap();
    let (cabinet, item) = (prj.layout.enclosures[ei].name.clone(), prj.layout.enclosures[ei].items[0].id);
    assert_eq!((prj.layout.enclosures[ei].items[0].y, prj.devices[&tag].parts[0].count), (1e30, u32::MAX));
    let mut h = History::new(&prj);
    for (name, args) in [
        ("panel_thermal", json!({ "enclosure": cabinet })),
        ("list_routing", json!({})),
        ("renumber_wires", json!({ "overwrite_fixed": true })),
        // Beside the absurd number, then the number itself.
        ("set_panel_item", json!({ "enclosure": cabinet, "id": item, "x": 55 })),
        ("set_panel_item", json!({ "enclosure": cabinet, "id": item, "y": 100 })),
        ("set_device_part_quantity", json!({ "tag": tag, "index": 1, "count": 1 })),
        ("set_wire_numbering", json!({ "start": 1, "step": 1 })),
    ] {
        p.run_txn(p.command(name).unwrap(), &mut h, &mut prj, EngineOrigin::Cli, true, args.as_object().unwrap()).unwrap_or_else(|e| panic!("{name} {args}: {e}"));
    }
    assert_eq!((prj.layout.enclosures[ei].items[0].y, prj.devices[&tag].parts[0].count, prj.wire_numbering.start), (100.0, 1, 1));
}
