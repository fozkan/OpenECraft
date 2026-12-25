use crate::builtin::testing::*;
use crate::Args;
use openecraft_integration::integration::{self, Profile};
use serde_json::json;
use std::collections::BTreeMap;

const NETLIST: &str = r#"(export (version "E")
  (design (source "io-board.kicad_sch") (tool "Eeschema 8.0.6"))
  (components
    (comp (ref "J1") (value "Conn_01x02") (footprint "TerminalBlock:TB_1x02") (libsource (lib "Connector") (part "Conn_01x02") (description "")))
    (comp (ref "R1") (value "10k") (footprint "Resistor_SMD:R_0603") (libsource (lib "Device") (part "R") (description "Resistor"))))
  (nets
    (net (code "1") (name "+24V") (node (ref "J1") (pin "1") (pintype "passive")) (node (ref "R1") (pin "1") (pintype "passive")))
    (net (code "2") (name "GND") (node (ref "J1") (pin "2") (pintype "passive")) (node (ref "R1") (pin "2") (pintype "passive")))))
"#;

const PCB: &str = "(kicad_pcb (version 20240108) (general (thickness 1.6)) (gr_rect (start 10 10) (end 60 40) (layer \"Edge.Cuts\")))";

const SYMBOLS: &str = r#"(kicad_symbol_lib (version 20231120) (generator "kicad_symbol_editor")
  (symbol "R" (in_bom yes) (on_board yes)
    (property "Reference" "R" (at 2.032 0 90) (effects (font (size 1.27 1.27))))
    (property "Value" "R" (at 0 0 90) (effects (font (size 1.27 1.27))))
    (symbol "R_0_1" (rectangle (start -1.016 -2.54) (end 1.016 2.54) (stroke (width 0.254) (type default)) (fill (type none))))
    (symbol "R_1_1"
      (pin passive line (at 0 3.81 270) (length 1.27) (name "~" (effects (font (size 1.27 1.27)))) (number "1" (effects (font (size 1.27 1.27)))))
      (pin passive line (at 0 -3.81 90) (length 1.27) (name "~" (effects (font (size 1.27 1.27)))) (number "2" (effects (font (size 1.27 1.27))))))))
"#;

#[test]
fn a_kicad_board_is_added_as_a_device() {
    let mut s = demo_session();
    let pages = s.project().unwrap().pages.len();
    let first = s.project().unwrap().pages[0].name.clone();
    let r = run(&mut s, "import_kicad_board", json!({ "netlist": NETLIST, "pcb": PCB, "tag": "-A50", "after": first })).unwrap();
    assert_eq!(r["connectors"], json!(["J1"]));
    assert_eq!(r["connection_points"], 2);
    assert!(r["tag"].as_str().unwrap().ends_with("-A50"));
    let prj = s.project().unwrap();
    assert_eq!(prj.pages.len(), pages + 1);
    // The page follows the one named.
    assert_eq!(r["pages"], json!([prj.pages[1].name]));
    let part = prj.parts.iter().find(|p| p.number == r["part"].as_str().unwrap()).unwrap();
    assert_eq!((part.width, part.height), (50.0, 30.0));
    // The components of the board are named instead.
    let r = run(&mut s, "import_kicad_board", json!({ "netlist": NETLIST, "connectors": "R" })).unwrap();
    assert_eq!(r["connectors"], json!(["R1"]));
    assert!(run(&mut s, "import_kicad_board", json!({ "netlist": "x" })).is_err());
    assert!(run(&mut s, "import_kicad_board", json!({ "netlist": NETLIST, "pcb": NETLIST })).is_err());
    assert!(run(&mut s, "import_kicad_board", json!({ "netlist": NETLIST, "after": "no such page" })).is_err());
}

#[test]
fn the_status_lists_page_links_by_page_and_older_links_apart() {
    use openecraft_integration::integration::DocLink;
    let mut s = new_session();
    let prj = s.project_mut().unwrap();
    let id = prj.new_id();
    let mut pg = openecraft_core::model::Page::new(id, &prj.pages[0].name.clone(), "", openecraft_core::model::PageKind::Schematic);
    pg.function = "A2".into();
    prj.pages.push(pg);
    let (first, name) = (prj.pages[0].id, prj.pages[0].name.clone());
    let doc = |n: &str| DocLink { number: n.into(), ..Default::default() };
    prj.integration.page_links.insert(first, doc("DOC-1"));
    prj.integration.page_links.insert(id, doc("DOC-2"));
    prj.integration.documents.insert(name.clone(), doc("OLD"));
    prj.integration.documents.insert("99".into(), doc("GONE"));
    let r = run(&mut s, "integration_status", json!({})).unwrap();
    assert_eq!(r["documents"], json!([
        {"page": name, "page_id": first, "number": "DOC-1", "revision": "", "state": ""},
        {"page": format!("=A2/{name}"), "page_id": id, "number": "DOC-2", "revision": "", "state": ""},
    ]));
    assert_eq!(r["unplaced_documents"], json!([
        {"name": name, "reason": "several_pages", "number": "OLD", "revision": "", "state": ""},
        {"name": "99", "reason": "no_page", "number": "GONE", "revision": "", "state": ""},
    ]));
}

#[test]
fn kicad_symbols_are_added_and_replaced() {
    let mut s = new_session();
    let r = run(&mut s, "import_kicad_symbols", json!({ "symbols": SYMBOLS, "library": "Device" })).unwrap();
    assert_eq!((r["added"].as_u64(), r["replaced"].as_u64()), (Some(1), Some(0)));
    let key = r["keys"][0].as_str().unwrap().to_string();
    let listed = run(&mut s, "list_symbols", json!({ "query": "kicad_device" })).unwrap();
    assert!(listed.to_string().contains(&key), "{listed}");
    let again = run(&mut s, "import_kicad_symbols", json!({ "symbols": SYMBOLS, "library": "Device" })).unwrap();
    assert_eq!((again["added"].as_u64(), again["replaced"].as_u64()), (Some(0), Some(1)));
    // It can be placed like any other symbol.
    let page = s.project().unwrap().pages[0].name.clone();
    run(&mut s, "place_symbol", json!({ "page": page, "symbol": key, "x": 100, "y": 100 })).unwrap();
    assert!(run(&mut s, "import_kicad_symbols", json!({ "symbols": NETLIST })).is_err());
}

#[test]
fn kicad_symbols_name_their_scale_and_the_line_styles_they_do_not_keep() {
    let mut s = new_session();
    let r = run(&mut s, "import_kicad_symbols", json!({ "symbols": SYMBOLS })).unwrap();
    assert_eq!((r["scale"].as_f64(), r["problems"].as_array().map(Vec::len)), (Some(3.1496), Some(0)), "{r}");
    let dotted = SYMBOLS.replace("(type default)", "(type dash_dot_dot)");
    let r = run(&mut s, "import_kicad_symbols", json!({ "symbols": dotted })).unwrap();
    let problems = r["problems"][0]["problems"].to_string();
    assert!(problems.contains("dash_dot_dot"), "{r}");
}

#[test]
fn an_integration_profile_is_a_typed_step_that_undoes() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "set_integration_profile", json!({ "name": "SAP", "connector": "erp", "mapping": { "erp_number": "MATNR" } }), true, &[]);
    step(&p, &prj, "set_integration_profile", json!({ "name": "SAP", "remove": true }), true, &[]);
}

#[test]
fn the_kicad_imports_are_one_named_step_with_exact_undo_and_a_failure_changes_nothing() {
    use crate::builtin::step_testing::{refused, setup, step};
    let (p, prj) = setup();
    let board = step(&p, &prj, "import_kicad_board", json!({ "netlist": NETLIST, "pcb": PCB, "tag": "-A50" }), true, &[]);
    assert_eq!(board.pages.len(), prj.pages.len() + 1);
    let symbols = step(&p, &prj, "import_kicad_symbols", json!({ "symbols": SYMBOLS, "library": "Device" }), true, &[]);
    assert!(symbols.symbols.len() > prj.symbols.len());
    refused(&p, &prj, "import_kicad_board", json!({ "netlist": "x" }));
    refused(&p, &prj, "import_kicad_board", json!({ "netlist": NETLIST, "pcb": NETLIST }));
    refused(&p, &prj, "import_kicad_board", json!({ "netlist": NETLIST, "after": "no such page" }));
    refused(&p, &prj, "import_kicad_symbols", json!({ "symbols": NETLIST }));
}

#[test]
fn the_context_commands_of_the_area_are_typed() {
    let p = crate::Plugins::new(Vec::<String>::new());
    for name in ["import_kicad_board", "import_kicad_symbols", "list_foreign_keys", "set_foreign_key", "remove_foreign_key", "list_import_schemes", "set_import_scheme", "remove_import_scheme", "list_export_profiles", "set_export_profile", "remove_export_profile"] {
        assert!(crate::builtin::TYPED.contains(&name) && p.command(name).unwrap().ctx.is_some(), "{name}");
    }
}

#[test]
fn foreign_keys_are_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let (a, b) = (prj.pages[0].id, prj.pages[1].id);
    let prj = step(&p, &prj, "set_foreign_key", json!({ "system": "eplan", "foreign": "P1", "object": a }), true, &[]);
    assert_eq!(prj.foreign_keys.object("eplan", "P1"), Some(a));
    // The key moves to another object; the object's own key of the system is replaced.
    let prj = step(&p, &prj, "set_foreign_key", json!({ "system": "eplan", "foreign": "P1", "object": b }), true, &[]);
    assert_eq!(prj.foreign_keys.foreign("eplan", b), Some("P1"));
    let prj = step(&p, &prj, "set_foreign_key", json!({ "system": "eplan", "foreign": "P2", "object": b }), true, &[]);
    assert_eq!((prj.foreign_keys.object("eplan", "P1"), prj.foreign_keys.object("eplan", "P2")), (None, Some(b)));
    let mut work = prj.clone();
    let list = p.command("list_foreign_keys").unwrap().clone();
    let keys = p.run(&list, &mut work, json!({ "system": "eplan" }).as_object().unwrap()).unwrap();
    assert_eq!(keys["keys"], json!([{ "system": "eplan", "foreign": "P2", "object": b }]));
    let set = p.command("set_foreign_key").unwrap().clone();
    assert!(p.run(&set, &mut work, json!({ "system": "eplan", "foreign": "P3", "object": 999_999_999 }).as_object().unwrap()).is_err(), "no such object");
    let prj = step(&p, &prj, "remove_foreign_key", json!({ "system": "eplan", "foreign": "P2" }), true, &[]);
    assert!(prj.foreign_keys.is_empty());
}

#[test]
fn import_schemes_are_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let scheme = json!({ "name": "ERP", "system": "erp", "key": { "column": "Kennzeichen", "convert": "prefix:-" }, "fields": [{ "field": "part", "column": "Artikel" }], "missing": "mark" });
    let prj = step(&p, &prj, "set_import_scheme", json!({ "scheme": scheme }), true, &[]);
    let s = &prj.integration.import_schemes[0];
    assert_eq!((s.key.column.as_str(), s.fields[0].from.column.as_str()), ("Kennzeichen", "Artikel"));
    assert_eq!(s.key.convert, "if starts_with(value, \"-\") { value } else { \"-\" & value }", "the steps of older versions become an expression");
    let mut work = prj.clone();
    let list = p.command("list_import_schemes").unwrap().clone();
    assert_eq!(p.run(&list, &mut work, json!({}).as_object().unwrap()).unwrap()["schemes"][0]["missing"], "mark");
    let set = p.command("set_import_scheme").unwrap().clone();
    for bad in [json!({ "name": "X" }), json!({ "name": "X", "key": { "column": "A", "convert": "reverse" } }), json!({ "name": "X", "key": { "column": "A", "convert": "upper(value" } }), json!({ "name": "X", "key": { "column": "A" }, "fields": [{ "field": "colour", "column": "B" }] })] {
        assert!(p.run(&set, &mut work, json!({ "scheme": bad }).as_object().unwrap()).is_err(), "{bad}");
    }
    let prj = step(&p, &prj, "remove_import_scheme", json!({ "name": "ERP" }), true, &[]);
    assert!(prj.integration.import_schemes.is_empty());
}

#[test]
fn export_profiles_are_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let profile = json!({ "name": "S7", "exporter": "plc_table", "options": { "x": " " }, "charset": { "extra": "_", "max_len": 8, "no_leading_digit": true } });
    let prj = step(&p, &prj, "set_export_profile", json!({ "profile": profile }), true, &[]);
    let pr = &prj.integration.export_profiles[0];
    assert_eq!((pr.exporter.as_str(), pr.options.len(), pr.charset.as_ref().and_then(|c| c.max_len)), ("plc_table", 0, Some(8)), "empty options are dropped");
    let mut work = prj.clone();
    let list = p.command("list_export_profiles").unwrap().clone();
    assert_eq!(p.run(&list, &mut work, json!({}).as_object().unwrap()).unwrap()["profiles"][0]["name"], "S7");
    let set = p.command("set_export_profile").unwrap().clone();
    for bad in [json!({ "name": "X" }), json!({ "exporter": "plc_table" }), json!({ "name": "X", "exporter": "plc_table", "charset": { "extra": "", "replacement": "-" } })] {
        assert!(p.run(&set, &mut work, json!({ "profile": bad }).as_object().unwrap()).is_err(), "{bad}");
    }
    let prj = step(&p, &prj, "remove_export_profile", json!({ "name": "S7" }), true, &[]);
    assert!(prj.integration.export_profiles.is_empty());
}

/// A company library on `fs` at `/company`: the library files of a project with the import scheme
/// `ERP` and the export profile `Devices`.
fn company_library(fs: &openecraft_core::fsys::MemoryFs) -> std::path::PathBuf {
    use openecraft_core::fsys::FileSystem;
    use openecraft_core::model::integration::{ColumnMap, ExportProfile, ImportScheme};
    use openecraft_core::storage::library;
    let mut company = openecraft_core::model::Project::default();
    company.integration.import_schemes.push(ImportScheme { name: "ERP".into(), system: "erp".into(), key: ColumnMap { column: "Kennzeichen".into(), convert: String::new() }, ..ImportScheme::default() });
    company.integration.export_profiles.push(ExportProfile { name: "Devices".into(), exporter: "device_list".into(), ..ExportProfile::default() });
    company.sync_library_ids(&openecraft_core::model::Project::default());
    let dir = std::path::PathBuf::from("/company");
    for (rel, content) in library::files(&company).unwrap().into_iter().filter(|(rel, _)| library::is_file(rel)) {
        let path = dir.join(&rel);
        fs.create_dir_all(path.parent().unwrap()).unwrap();
        fs.write(&path, &content).unwrap();
    }
    dir
}

#[test]
fn a_scheme_and_a_profile_of_the_company_library_are_found_when_the_project_has_none_of_the_name() {
    use super::{export_profile, import_scheme};
    let fs = openecraft_core::fsys::MemoryFs::default();
    let dir = company_library(&fs);
    let mut prj = openecraft_core::model::Project::default();
    assert!(import_scheme(&fs, &prj, "ERP").is_err(), "no master library: the project's own only");
    prj.standards.masters.insert("general".into(), dir.to_string_lossy().into_owned());
    let scheme = import_scheme(&fs, &prj, "ERP").unwrap();
    assert_eq!((scheme.system.as_str(), scheme.key.column.as_str()), ("erp", "Kennzeichen"));
    assert_eq!(export_profile(&fs, &prj, "Devices").unwrap().exporter, "device_list");
    assert!(import_scheme(&fs, &prj, "PLM").is_err() && export_profile(&fs, &prj, "Other").is_err());
    // The project's own of the same name wins.
    prj.integration.import_schemes.push(openecraft_core::model::integration::ImportScheme { name: "ERP".into(), system: "own".into(), ..Default::default() });
    assert_eq!(import_scheme(&fs, &prj, "ERP").unwrap().system, "own");
}

#[test]
fn an_export_takes_a_profile_of_the_company_library() {
    let fs = openecraft_core::fsys::MemoryFs::default();
    let dir = company_library(&fs);
    let (p, mut prj) = crate::builtin::step_testing::setup();
    prj.standards.masters.insert("general".into(), dir.to_string_lossy().into_owned());
    let args = json!({ "profile": "Devices" }).as_object().unwrap().clone();
    let out = crate::output::export_content(&p, Some(&fs), &prj, &crate::params::Args(&args), None).unwrap();
    let text = out.text().unwrap();
    assert!(text.lines().next().unwrap().contains("tag"), "{text}");
    let none = json!({ "profile": "Missing" }).as_object().unwrap().clone();
    assert!(crate::output::export_content(&p, Some(&fs), &prj, &crate::params::Args(&none), None).is_err());
}

/// The editor runs `export` without files: it reads no master library (the editor asks its user
/// before it reads one), only the project's own profiles count.
#[test]
fn an_export_without_files_reads_no_master_library() {
    let (p, mut prj) = crate::builtin::step_testing::setup();
    prj.standards.masters.insert("general".into(), "/nowhere/company".into());
    let args = json!({ "profile": "Devices" }).as_object().unwrap().clone();
    let export = crate::output::find("export").unwrap();
    let error = (export.run)(&p, Some(&mut prj), &crate::params::Args(&args), &mut crate::output::NoFiles).unwrap_err();
    assert!(error.contains("Devices") && !error.contains("nowhere"), "{error}");
}

/// A file for the connector `id` that changes objects of the demo project.
fn changed_file(prj: &openecraft_core::model::Project, an: &openecraft_core::analysis::Analysis, id: &str) -> String {
    let part = &prj.parts[0].number;
    let placed = prj.layout.enclosures.iter().flat_map(|e| &e.items).find(|i| i.kind == openecraft_core::panel::ItemKind::Device && !i.tag.is_empty()).unwrap();
    let wire = &an.wiring[0];
    let page = openecraft_core::structure::page_full_name(&prj.pages[0]);
    let tag = prj.devices.keys().next().unwrap();
    match id {
        "erp" => json!([{ "part_number": part, "erp_number": "100-200", "price": "12,5" }, { "part_number": "NOT-HERE", "price": "1" }]),
        "procurement" => json!([{ "part_number": part, "order_status": "confirmed", "ordered": 4 }]),
        "plm" => json!([{ "part_number": part, "item_id": "ITEM-1", "lifecycle": "Released" }]),
        "pdm" => json!({ "project": { "document_number": "DOC-1" }, "documents": [{ "document": page, "document_number": "DOC-2", "state": "Released" }] }),
        "ecad" | "kicad" => json!([{ "tag": tag, "part_number": "GEN.NEW", "description": "From the board" }]),
        "mcad" | "freecad" => json!([{ "tag": placed.tag, "x": placed.x + 25.0 }]),
        "wiring_machine" => json!([{ "from": wire.from, "to": wire.to, "status": "OK" }]),
        id => panic!("no file for the connector {id}"),
    }
    .to_string()
}

#[test]
fn every_connector_imports_through_its_merger_what_the_import_tool_does() {
    use openecraft_core::interchange::Row;
    let p = crate::Plugins::new(Vec::<String>::new());
    let args = json!({ "date": "2026-12-23" }).as_object().unwrap().clone();
    for c in integration::CONNECTORS {
        let mut prj = openecraft_core::sample::demo_project();
        let an = openecraft_analysis::builtin_analysis(&prj);
        // The export leaves the baseline the import compares with.
        integration::export(&mut prj, &an, c, "2026-12-01");
        assert!(!prj.integration.baseline[c.id].is_empty(), "{}", c.id);
        let file = changed_file(&prj, &an, c.id);
        let merger = p.merger(c.id).unwrap_or_else(|| panic!("no import {}", c.id));
        let crate::Merge::Own { propose, apply } = &merger.run else { panic!("{} makes its own proposal", c.id) };

        let preview = integration::import(&prj, &an, c, &file, &BTreeMap::new()).unwrap();
        let before = prj.clone();
        let proposal = propose(&prj, &an, file.as_bytes(), &Args(&args)).unwrap();
        assert!(prj == before, "{}: a proposal leaves the project and its baseline", c.id);
        let rows: Vec<Row> = integration::proposal(c, &preview).rows;
        assert!(proposal.changes_anything(), "{}: {proposal:?}", c.id);
        assert_eq!(proposal.rows, rows, "{}", c.id);

        let mut expected = prj.clone();
        assert!(integration::apply(&mut expected, &an, c, &preview.changes, false, "2026-12-23") > 0);
        apply(&mut prj, &an, &proposal, &Args(&args)).unwrap();
        assert!(prj == expected, "{}: values, baseline and log as the import tool leaves them", c.id);
        assert!(prj != before && prj.integration.log.len() == 2, "{}", c.id);
    }
}

#[test]
fn a_value_changed_on_both_sides_stays_unless_the_host_overwrites_it() {
    let p = crate::Plugins::new(Vec::<String>::new());
    let crate::Merge::Own { propose, apply } = p.merger("erp").unwrap().run.clone() else { panic!("erp makes its own proposal") };
    let mut prj = openecraft_core::sample::demo_project();
    prj.integration.profiles.push(Profile { name: "SAP".into(), connector: "erp".into(), mapping: BTreeMap::from([("erp_number".to_string(), "MATNR".to_string())]) });
    let an = openecraft_analysis::builtin_analysis(&prj);
    integration::export(&mut prj, &an, integration::connector("erp").unwrap(), "");
    // A part of the bill of materials: the export knows its price.
    let part = integration::bom(&prj, &an).into_iter().map(|l| l.part).find(|n| prj.parts.iter().any(|p| p.number == *n)).unwrap();
    let price = |prj: &openecraft_core::model::Project| prj.parts.iter().find(|p| p.number == part).unwrap().price;
    prj.parts.iter_mut().find(|p| p.number == part).unwrap().price = 77.0;
    let file = format!("Material;MATNR;price\n{part};100-200;88\n");
    let args = json!({ "profile": "SAP" }).as_object().unwrap().clone();
    let mut proposal = propose(&prj, &an, file.as_bytes(), &Args(&args)).unwrap();
    assert_eq!((proposal.rows.len(), proposal.conflicts()), (1, 1), "{proposal:?}");
    let mut kept = prj.clone();
    apply(&mut kept, &an, &proposal, &Args(&args)).unwrap();
    assert_eq!((price(&kept), kept.integration.items[&part].erp_number.as_str()), (77.0, "100-200"));
    assert_eq!(kept.integration.log.last().unwrap().conflicts, 1);
    proposal.overwrite_conflicts();
    apply(&mut prj, &an, &proposal, &Args(&args)).unwrap();
    assert_eq!(price(&prj), 88.0);
    let unknown = json!({ "profile": "Nope" }).as_object().unwrap().clone();
    assert!(propose(&prj, &an, file.as_bytes(), &Args(&unknown)).unwrap_err().contains("Nope"));
}

#[test]
fn an_export_finds_a_profile_only_a_standard_has_without_a_master_library() {
    use openecraft_core::model::integration::{ExportProfile, ImportScheme};
    let (p, mut prj) = crate::builtin::step_testing::setup();
    let acme = prj.standards.libraries.entry("acme".into()).or_default();
    acme.export_profile.push(ExportProfile { name: "Devices".into(), exporter: "device_list".into(), ..ExportProfile::default() });
    acme.import_scheme.push(ImportScheme { name: "ERP".into(), system: "erp".into(), ..ImportScheme::default() });
    let args = json!({ "profile": "Devices" }).as_object().unwrap().clone();
    let export = |prj: &openecraft_core::model::Project| crate::output::export_content(&p, None, prj, &crate::params::Args(&args), None);
    assert!(export(&prj).is_err(), "acme is not in the list");
    prj.standards.order = vec!["acme".into()];
    assert!(export(&prj).unwrap().text().unwrap().lines().next().unwrap().contains("tag"));

    // The lists name the standard; what acme shadows is neither written nor removed.
    let mut work = prj.clone();
    let mut call = |name: &str, args: serde_json::Value| {
        let command = p.command(name).unwrap().clone();
        p.run(&command, &mut work, args.as_object().unwrap())
    };
    let listed = call("list_export_profiles", json!({})).unwrap();
    assert_eq!((&listed["profiles"][0]["name"], &listed["profiles"][0]["standard"]), (&json!("Devices"), &json!("acme")));
    assert_eq!(call("list_import_schemes", json!({})).unwrap()["schemes"][0]["standard"], "acme");
    for (name, args) in [
        ("set_export_profile", json!({ "profile": { "name": "Devices", "exporter": "plc_table" } })),
        ("remove_export_profile", json!({ "name": "Devices" })),
        ("set_import_scheme", json!({ "scheme": { "name": "ERP", "key": { "column": "Tag" } } })),
        ("remove_import_scheme", json!({ "name": "ERP" })),
    ] {
        let refused = call(name, args).unwrap_err();
        assert!(refused.contains("acme"), "{name}: {refused}");
    }
    // The count is that of the list: acme's and the project's own.
    let set = call("set_export_profile", json!({ "profile": { "name": "Own", "exporter": "device_list" } })).unwrap();
    assert_eq!(set["profiles"], 2);

    // The standards of the project win over the master library of General.
    let fs = openecraft_core::fsys::MemoryFs::default();
    let dir = company_library(&fs);
    prj.standards.masters.insert("general".into(), dir.to_string_lossy().into_owned());
    assert_eq!(super::import_scheme(&fs, &prj, "ERP").unwrap().key.column, "", "acme's, not the master's");
}
