use super::*;
use crate::builtin::step_testing::{setup, step};

#[test]
fn removing_a_report_block_is_a_typed_step_that_undoes() {
    let (p, mut prj) = setup();
    prj.report_blocks.push(ReportBlock { name: "Lineup".into(), ..Default::default() });
    let after = step(&p, &prj, "remove_report_block", json!({ "name": "Lineup" }), true, &[]);
    assert!(after.report_blocks.is_empty());
    let mut p2 = prj.clone();
    assert!(p.run(p.command("remove_report_block").unwrap(), &mut p2, json!({ "name": "Nope" }).as_object().unwrap()).is_err());
}

/// The header keys of the device list of `prj`.
fn device_list_headers(prj: &Project) -> Vec<String> {
    let kind: openecraft_core::model::ReportId = openecraft_core::model::ReportKind::DeviceList.into();
    openecraft_analysis::builtin_analysis(prj).report(prj, kind).unwrap().header_keys().iter().map(|h| h.to_string()).collect()
}

#[test]
fn move_report_column_is_a_typed_step_of_the_report_form() {
    use openecraft_core::model::ReportKind;
    let (p, prj) = setup();
    let h = device_list_headers(&prj);
    let last = h.last().unwrap().clone();
    let moved = step(&p, &prj, "move_report_column", json!({ "kind": "device_list", "column": last, "before": h[0] }), true, &[]);
    let form = &moved.forms.reports[&ReportKind::DeviceList.into()];
    assert_eq!(form.columns[0], last);
    assert_eq!(form.columns.len(), h.len());
    // Back to the end: the header order again, so the form keeps no list (and no form).
    let back = step(&p, &moved, "move_report_column", json!({ "kind": "device_list", "column": last, "before": "" }), true, &[]);
    assert!(!back.forms.reports.contains_key(&ReportKind::DeviceList.into()));
}

#[test]
fn move_report_column_moves_in_a_named_scheme() {
    use openecraft_core::forms::{ReportForm, ReportScheme};
    use openecraft_core::model::ReportKind;
    let (p, mut prj) = setup();
    let h = device_list_headers(&prj);
    prj.forms.schemes.push(ReportScheme { name: "Workshop".into(), kind: ReportKind::DeviceList.into(), form: ReportForm { columns: vec![h[0].clone(), h[1].clone()], ..Default::default() } });
    let moved = step(&p, &prj, "move_report_column", json!({ "kind": "device_list", "scheme": "Workshop", "column": h[0] }), true, &[]);
    assert_eq!(moved.forms.schemes[0].form.columns, vec![h[1].clone(), h[0].clone()]);
    assert!(moved.forms.reports.is_empty());
}

#[test]
fn move_report_column_refuses_unknown_reports_schemes_and_columns() {
    let (p, prj) = setup();
    let h = device_list_headers(&prj);
    let refused = [
        (json!({ "kind": "nope", "column": h[0] }), "Unknown report: nope"),
        (json!({ "kind": "device_list", "scheme": "Nope", "column": h[0] }), "Unknown report scheme: Nope"),
        (json!({ "kind": "device_list", "column": "Colour" }), "Colour is not a column of the report"),
        (json!({ "kind": "device_list", "column": h[0], "before": "Colour" }), "Colour is not a column of the report"),
    ];
    for (args, error) in refused {
        let mut work = prj.clone();
        assert_eq!(p.run(p.command("move_report_column").unwrap(), &mut work, args.as_object().unwrap()).unwrap_err(), error, "{args}");
        assert_eq!(work, prj);
    }
}

/// The demo project with the report page K9 (a terminal diagram).
fn with_report_page() -> (crate::Plugins, Project) {
    use openecraft_core::model::{PageKind, ReportKind};
    let (p, mut prj) = setup();
    let at = prj.pages.len();
    openecraft_core::ops::add_page(&mut prj, PageKind::Report(ReportKind::TerminalDiagram.into()), at);
    prj.pages[at].name = "K9".into();
    (p, prj)
}

#[test]
fn the_report_page_commands_are_one_named_step_with_exact_undo() {
    use crate::builtin::step_testing::attempt;
    let (p, prj) = with_report_page();
    for name in ["set_report_page", "continue_report_page"] {
        assert!(p.command(name).unwrap().ctx.is_some(), "{name} has no context body");
    }
    let args = json!({ "page": "K9", "groups": "-X1", "hidden_columns": "Location, Function text", "tag_parts": "product", "graphic": "table", "colors": true, "direct": true });
    assert_eq!(attempt(&p, &prj, "set_report_page", args.clone()).2, 1);
    let set = step(&p, &prj, "set_report_page", args, true, &[]);
    let part = set.pages.iter().find(|pg| pg.name == "K9").unwrap().report.clone().unwrap();
    assert_eq!((part.groups.as_str(), part.view.hidden.len(), part.view.colors, part.view.potential), ("-X1", 2, true, false));
    // The page becomes a report block that follows the project: the block and its pages are one step.
    assert_eq!(attempt(&p, &set, "continue_report_page", json!({ "page": "K9" })).2, 1);
    let block = step(&p, &set, "continue_report_page", json!({ "page": "K9", "per_group": true }), true, &[]);
    assert_eq!(block.report_blocks.len(), 1);
    // The groups, the form and the pages of the block change together.
    let grouped = step(&p, &block, "set_report_page", json!({ "page": "K9", "per_group": false, "follow": false, "groups": "-X2" }), true, &[]);
    assert_eq!((grouped.report_blocks[0].per_group, grouped.report_blocks[0].auto, grouped.report_blocks[0].groups.as_str()), (false, false, "-X2"));
}

#[test]
fn a_failing_report_page_command_changes_nothing_and_makes_no_step() {
    use crate::builtin::step_testing::refused;
    let (p, prj) = with_report_page();
    assert!(refused(&p, &prj, "set_report_page", json!({ "page": "K9", "groups": "-X2", "hidden_columns": "Nope" })).contains("Nope"));
    assert!(refused(&p, &prj, "set_report_page", json!({ "page": "K9", "tree": true, "graphic": "maybe" })).contains("maybe"));
    assert!(refused(&p, &prj, "set_report_page", json!({ "page": "1", "tree": true })).contains("no report page"));
    assert!(refused(&p, &prj, "set_report_page", json!({ "page": "K9", "tree": true, "per_group": true })).contains("continue_report_page"));
    assert!(refused(&p, &prj, "set_report_page", json!({ "page": "No such page" })).contains("No such page"));
    assert!(refused(&p, &prj, "continue_report_page", json!({ "page": "1" })).contains("no report page"));
}

/// The aspects of the device tags of a report that names none have no effect: refused, not stored.
#[test]
fn the_aspects_of_device_tags_are_refused_on_a_report_without_any() {
    use crate::builtin::step_testing::refused;
    use openecraft_core::model::{PageKind, ReportId, ReportKind};
    let (p, mut prj) = with_report_page();
    let page = prj.pages.len() - 1;
    prj.pages[page].kind = PageKind::Report(ReportKind::CableTotals.into());
    let args = |parts: &str| json!({ "page": "K9", "tag_parts": parts });
    assert!(refused(&p, &prj, "set_report_page", args("product")).contains("device tags"));
    // The full tags can always be asked for, and the columns of a report of a plugin are not known here.
    let command = p.command("set_report_page").unwrap();
    p.run(command, &mut prj.clone(), args("all").as_object().unwrap()).unwrap();
    for kind in [ReportKind::BillOfMaterials.into(), ReportId::new("of_a_plugin")] {
        prj.pages[page].kind = PageKind::Report(kind);
        assert_eq!(p.run(command, &mut prj.clone(), args("product").as_object().unwrap()).unwrap()["tag_parts"], json!(["product"]));
    }
}

#[test]
fn the_context_commands_of_the_area_are_typed() {
    let p = crate::Plugins::new(Vec::<String>::new());
    for name in ["set_report_page", "continue_report_page", "list_report_tree", "update_report_level", "delete_report_level"] {
        assert!(crate::builtin::TYPED.contains(&name) && p.command(name).unwrap().ctx.is_some(), "{name}");
    }
}

#[test]
fn run_report_definition_lists_the_objects_a_definition_keeps_without_storing_it() {
    let (p, prj) = setup();
    let def = json!({ "root": "page", "filter": "page.symbols > 0", "columns": [{ "header": "Page", "format": "page.name" }] }).to_string();
    let mut after = prj.clone();
    let out = p.run(p.command("run_report_definition").unwrap(), &mut after, json!({ "definition": def }).as_object().unwrap()).unwrap();
    assert_eq!(out["headers"], json!(["Page"]));
    let names: Vec<&str> = out["rows"].as_array().unwrap().iter().map(|r| r[0].as_str().unwrap()).collect();
    let expected: Vec<&str> = prj.pages.iter().filter(|pg| !pg.symbols.is_empty()).map(|pg| pg.name.as_str()).collect();
    assert_eq!(names, expected);
    assert_eq!(after, prj);
    let def = json!({ "root": "page", "groups": ["page.type"], "columns": [{ "header": "Pages", "aggregate": "count" }], "total": true }).to_string();
    let out = p.run(p.command("run_report_definition").unwrap(), &mut after, json!({ "definition": def }).as_object().unwrap()).unwrap();
    assert_eq!(out["rows"].as_array().unwrap().last(), Some(&json!([prj.pages.len().to_string()])));
    let bad = json!({ "definition": "{\"root\": \"nothing\"}" });
    assert!(p.run(p.command("run_report_definition").unwrap(), &mut after, bad.as_object().unwrap()).is_err());
}

#[test]
fn run_report_definition_lists_the_nets_of_the_analysis() {
    let (p, prj) = setup();
    let def = json!({ "root": "net", "filter": "named", "columns": [{ "header": "Potential", "format": "name" }, { "header": "Pages", "format": "pages" }] }).to_string();
    let out = read_answer(&p, &prj, "run_report_definition", json!({ "definition": def }));
    let rows = out["rows"].as_array().unwrap();
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|r| !r[0].as_str().unwrap().is_empty() && !r[1].as_str().unwrap().is_empty()), "{rows:?}");
}

#[test]
fn run_report_definition_lists_the_plc_channels_of_the_analysis() {
    let (p, prj) = setup();
    let def = json!({ "root": "plc_channel", "columns": [{ "header": "Address", "format": "address" }, { "header": "Type", "format": "plc.type" }] }).to_string();
    let out = read_answer(&p, &prj, "run_report_definition", json!({ "definition": def }));
    let rows = out["rows"].as_array().unwrap();
    assert!(!rows.is_empty());
    assert!(rows.iter().all(|r| ["DI", "DO", "AI", "AO", "IO"].contains(&r[1].as_str().unwrap())), "{rows:?}");
}

#[test]
fn run_report_definition_lists_the_hoses_and_the_tubing_of_the_analysis() {
    let (p, _) = setup();
    let prj = openecraft_core::sample::example("pneumatic_press").unwrap();
    let def = json!({ "root": "hose", "columns": [{ "header": "Hose no.", "format": "number" }, { "header": "Length", "format": "hose.length", "aggregate": "sum" }], "total": true }).to_string();
    let out = read_answer(&p, &prj, "run_report_definition", json!({ "definition": def }));
    let rows = out["rows"].as_array().unwrap();
    assert!(rows.len() > 1, "{rows:?}");
    assert!(rows[..rows.len() - 1].iter().all(|r| !r[0].as_str().unwrap().is_empty()), "{rows:?}");
    let def = json!({ "root": "tubing", "columns": [{ "header": "Pieces", "format": "pieces" }] }).to_string();
    let out = read_answer(&p, &prj, "run_report_definition", json!({ "definition": def }));
    let pieces: usize = out["rows"].as_array().unwrap().iter().map(|r| r[0].as_str().unwrap().parse::<usize>().unwrap()).sum();
    assert_eq!(pieces, rows.len() - 1, "every hose is a piece of tubing");
}

#[test]
fn run_report_definition_lists_the_pct_loops_of_the_analysis() {
    let (p, _) = setup();
    let prj = openecraft_core::sample::example("building_services").unwrap();
    let def = json!({ "root": "pct_loop", "columns": [{ "header": "Loop", "format": "loop.name" }, { "header": "Functions", "format": "functions" }] }).to_string();
    let out = read_answer(&p, &prj, "run_report_definition", json!({ "definition": def }));
    let rows = out["rows"].as_array().unwrap();
    assert!(!rows.is_empty(), "{rows:?}");
    assert!(rows.iter().all(|r| !r[0].as_str().unwrap().is_empty()), "{rows:?}");
    assert!(rows.iter().any(|r| r[1].as_str().unwrap().contains("TIC")), "{rows:?}");
}

#[test]
fn run_report_definition_lists_the_markers_of_the_analysis() {
    let (p, prj) = setup();
    let def = json!({ "root": "marker", "filter": "category_code = \"device\"", "columns": [{ "header": "Text", "format": "marker.text" }, { "header": "Count", "format": "count", "aggregate": "sum" }], "groups": ["category_code"] }).to_string();
    let out = read_answer(&p, &prj, "run_report_definition", json!({ "definition": def }));
    let rows = out["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0][1].as_str().unwrap().parse::<u32>().unwrap() > 1, "{rows:?}");
}

#[test]
fn run_report_definition_lists_the_connections_of_the_analysis() {
    let (p, prj) = setup();
    let def = json!({ "root": "connection", "filter": "cable", "columns": [{ "header": "Key", "format": "connection.key" }, { "header": "Cable", "format": "cable" }] }).to_string();
    let out = read_answer(&p, &prj, "run_report_definition", json!({ "definition": def }));
    let rows = out["rows"].as_array().unwrap();
    assert!(!rows.is_empty(), "{rows:?}");
    assert!(rows.iter().all(|r| r[0].as_str().unwrap().contains('-') && !r[1].as_str().unwrap().is_empty()), "{rows:?}");
}

#[test]
fn run_report_definition_lists_the_reserve_cores_and_open_connection_points() {
    let (p, mut prj) = setup();
    // Terminal 3 without its wires is open, and its core a reserve.
    prj.pages[1].wires.retain(|w| w.a.x != 76.0 || w.a.y < 116.0);
    let run = |def: serde_json::Value| read_answer(&p, &prj, "run_report_definition", json!({ "definition": def.to_string() }))["rows"].as_array().unwrap().clone();
    let cores = run(json!({ "root": "cable_core", "columns": [{ "header": "Cable", "format": "cable_core.cable" }, { "header": "Core", "format": "core" }, { "header": "Reserve", "format": "reserve" }, { "header": "Source", "format": "source" }] }));
    assert!(!cores.is_empty() && cores.iter().all(|r| !r[0].as_str().unwrap().is_empty() && (r[2] == "true") == r[3].as_str().unwrap().is_empty()), "{cores:?}");
    assert!(cores.contains(&json!(["-W1", "GY", "true", ""])), "{cores:?}");
    let open = run(json!({ "root": "terminal", "filter": "if(terminal.target, \"\", \"open\")", "columns": [{ "header": "Strip", "format": "strip" }, { "header": "Terminal", "format": "terminal.terminal" }] }));
    let wired = run(json!({ "root": "terminal", "filter": "target", "columns": [{ "header": "Strip", "format": "strip" }, { "header": "Side", "format": "side" }] }));
    assert!(!wired.is_empty() && wired.iter().all(|r| ["External", "Internal"].contains(&r[1].as_str().unwrap())), "{wired:?}");
    assert_eq!(open, vec![json!(["-X1", "3"])]);
}

/// The demo project with terminal diagram blocks at =A1, =A1.P2, =A10 and =B1+CAB1, their pages
/// generated (one step, undone exactly).
fn blocks_at_levels() -> (crate::Plugins, Project) {
    use openecraft_core::model::ReportKind;
    let (p, mut prj) = setup();
    for (name, function, location) in [("A1", "A1", ""), ("A1.P2", "A1.P2", ""), ("A10", "A10", ""), ("B1", "B1", "CAB1")] {
        prj.report_blocks.push(ReportBlock { name: name.into(), kind: ReportKind::TerminalDiagram.into(), function: function.into(), location: location.into(), ..Default::default() });
    }
    let all = step(&p, &prj, "update_report_level", json!({}), true, &[]);
    for b in &all.report_blocks {
        assert!(!report_blocks::report_pages(&all, Some(&b.name)).is_empty(), "{} has no pages", b.name);
    }
    (p, all)
}

/// The pages of the block `name`.
fn pages_of(prj: &Project, name: &str) -> Vec<openecraft_core::model::Page> {
    report_blocks::report_pages(prj, Some(name)).into_iter().map(|i| prj.pages[i].clone()).collect()
}

#[test]
fn updating_a_level_generates_only_the_blocks_at_and_below_it() {
    let (p, prj) = blocks_at_levels();
    // The pages of all blocks but B1 gone: the update of =A1 brings back those of A1 and A1.P2 only.
    let mut stale = prj.clone();
    stale.pages.retain(|pg| pg.report.as_ref().is_none_or(|r| r.block == "B1" || r.block.is_empty()));
    let b1 = pages_of(&stale, "B1");
    let done = step(&p, &stale, "update_report_level", json!({ "function": "=A1" }), true, &[]);
    assert!(!pages_of(&done, "A1").is_empty() && !pages_of(&done, "A1.P2").is_empty());
    assert!(pages_of(&done, "A10").is_empty(), "=A10 is not below =A1");
    assert_eq!(pages_of(&done, "B1"), b1, "a block elsewhere keeps its pages");
    let r = read_answer(&p, &stale, "update_report_level", json!({ "function": "A1" }));
    let names: Vec<&str> = r["blocks"].as_array().unwrap().iter().map(|b| b["name"].as_str().unwrap()).collect();
    assert_eq!((r["level"].as_str(), names), (Some("=A1"), vec!["A1", "A1.P2"]));
    // A location narrows the level.
    let mut no_b1 = prj.clone();
    no_b1.pages.retain(|pg| pg.report.as_ref().is_none_or(|r| r.block != "B1"));
    let done = step(&p, &no_b1, "update_report_level", json!({ "function": "B1", "location": "+CAB1" }), true, &[]);
    assert!(!pages_of(&done, "B1").is_empty());
}

#[test]
fn updating_a_level_leaves_frozen_pages_alone() {
    let (p, mut prj) = blocks_at_levels();
    let frozen = frozen_page(&mut prj, "A1", "A1");
    let mut stale = prj.clone();
    stale.pages.retain(|pg| pg.report.as_ref().is_none_or(|r| r.block != "A1" || r.frozen.is_some()));
    let done = step(&p, &stale, "update_report_level", json!({ "function": "A1" }), true, &[]);
    assert_eq!(done.pages.iter().find(|pg| pg.id == frozen), prj.pages.iter().find(|pg| pg.id == frozen));
    assert_eq!(pages_of(&done, "A1").len(), pages_of(&prj, "A1").len());
}

#[test]
fn deleting_a_level_removes_its_blocks_with_their_pages() {
    let (p, mut prj) = blocks_at_levels();
    let frozen = frozen_page(&mut prj, "B1", "B1");
    let b1: Vec<u64> = pages_of(&prj, "B1").iter().filter(|pg| pg.report.as_ref().unwrap().frozen.is_none()).map(|pg| pg.id).collect();
    let done = step(&p, &prj, "delete_report_level", json!({ "function": "B1" }), true, &[]);
    assert!(done.report_blocks.iter().all(|b| b.name != "B1"));
    assert!(done.pages.iter().all(|pg| !b1.contains(&pg.id)), "the pages of B1 went");
    assert!(done.pages.iter().any(|pg| pg.id == frozen), "a frozen page stays");
    assert_eq!(done.report_blocks.len(), 3);
    // =A1 takes A1.P2 with it, not A10.
    let done = step(&p, &prj, "delete_report_level", json!({ "function": "A1" }), true, &[]);
    let left: Vec<&str> = done.report_blocks.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(left, vec!["A10", "B1"]);
    assert!(pages_of(&done, "A1").is_empty() && pages_of(&done, "A1.P2").is_empty() && !pages_of(&done, "A10").is_empty());
}

#[test]
fn a_level_command_that_fails_changes_nothing() {
    use crate::builtin::step_testing::refused;
    let (p, mut prj) = blocks_at_levels();
    assert_eq!(refused(&p, &prj, "update_report_level", json!({ "function": "C9" })), "No report block at or below =C9");
    assert_eq!(refused(&p, &prj, "delete_report_level", json!({ "function": "B1", "location": "CAB2" })), "No report block at or below =B1+CAB2");
    let i = report_blocks::report_pages(&prj, Some("A1.P2"))[0];
    prj.pages[i].locked = true;
    assert!(refused(&p, &prj, "delete_report_level", json!({ "function": "A1" })).contains("locked"));
    let (p, empty) = setup();
    assert_eq!(refused(&p, &empty, "update_report_level", json!({})), "The project has no report blocks");
}

#[test]
fn the_report_tree_nests_the_levels_and_marks_frozen_pages() {
    use crate::builtin::step_testing::read;
    let (p, mut prj) = blocks_at_levels();
    frozen_page(&mut prj, "B1", "B1");
    frozen_page(&mut prj, "Elsewhere", "A10");
    // A page of the block B1 fixed for itself.
    let mut alone = pages_of(&prj, "B1")[0].clone();
    alone.id = prj.new_id();
    alone.report.as_mut().unwrap().frozen = Some(Default::default());
    prj.pages.push(alone);
    let tree = read(&p, &prj, "list_report_tree", json!({})).unwrap();
    let designations = |v: &Value| v["children"].as_array().unwrap().iter().map(|c| c["designation"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(designations(&tree), vec!["=A1", "=A10", "=B1"]);
    let a1 = &tree["children"][0];
    assert_eq!((a1["blocks"][0]["name"].as_str(), designations(a1)), (Some("A1"), vec!["=A1.P2".to_string()]));
    let b1 = &tree["children"][2];
    assert!(b1["blocks"].as_array().unwrap().is_empty());
    assert_eq!(designations(b1), vec!["=B1+CAB1"]);
    let pages = b1["children"][0]["blocks"][0]["pages"].as_array().unwrap();
    assert!(pages.iter().any(|pg| pg["frozen"] == json!(true)) && pages.iter().any(|pg| pg["frozen"] == json!(false)));
    // A page output from another project stands at the level of its page, also when a block here has the name of its.
    assert_eq!(b1["frozen_pages"][0]["frozen"], json!(true));
    assert_eq!(tree["children"][1]["frozen_pages"][0]["frozen"], json!(true));
    // A level shows its part of the tree only.
    let a = read(&p, &prj, "list_report_tree", json!({ "function": "A1" })).unwrap();
    assert_eq!(designations(&a), vec!["=A1"]);
}

/// The answer of `name` run once on a copy of `prj`.
fn read_answer(p: &crate::Plugins, prj: &Project, name: &str, args: Value) -> Value {
    crate::builtin::step_testing::attempt(p, prj, name, args).0.unwrap()
}

/// Adds a fixed report page output from another project, of the block `block` at the function
/// `function`; returns its id.
fn frozen_page(prj: &mut Project, block: &str, function: &str) -> u64 {
    use openecraft_core::model::{PageKind, ReportKind};
    use openecraft_core::report_blocks::{PageTable, ReportPart};
    let at = prj.pages.len();
    openecraft_core::ops::add_page(prj, PageKind::Report(ReportKind::TerminalDiagram.into()), at);
    let pg = &mut prj.pages[at];
    pg.function = function.into();
    pg.report = Some(ReportPart { block: block.into(), frozen: Some(PageTable { source: "Other".into(), ..Default::default() }), ..Default::default() });
    pg.id
}

/// A user-defined parts list: devices with a part, a row per part number with how many use it.
fn parts_by_number() -> Value {
    json!({
        "name": "parts_by_number",
        "title": "Parts by number",
        "root": "device",
        "filter": "device.parts != \"\"",
        "groups": ["device.parts"],
        "sorts": [{ "format": "device.parts" }],
        "columns": [{ "header": "Part", "format": "device.parts" }, { "header": "Qty", "format": "device.parts", "aggregate": "count" }],
        "total": true,
    })
}

#[test]
fn a_defined_report_is_stored_listed_by_every_front_end_and_placed_by_a_report_block() {
    use openecraft_core::model::ReportId;
    let (p, prj) = setup();
    let def = parts_by_number().to_string();
    let stored = step(&p, &prj, "define_report", json!({ "definition": def }), true, &[]);
    assert_eq!(stored.forms.report_defs.len(), 1);
    assert_eq!(read_answer(&p, &stored, "list_report_definitions", json!({}))[0]["name"], "parts_by_number");
    // The project's report is listed with the fixed ones and runs as its definition does.
    let reports = p.reports_of(&stored);
    let r = reports.iter().find(|r| r.name == "parts_by_number").expect("listed");
    assert_eq!(crate::params::text(&r.title), "Parts by number");
    assert!(p.reports_of(&prj).iter().all(|r| r.name != "parts_by_number"), "only in the project that defines it");
    let mut an = openecraft_core::analysis::Analysis::build(&stored);
    an.set_reports(reports.clone());
    let table = an.report(&stored, ReportId::new("parts_by_number")).expect("a table");
    let ran = read_answer(&p, &stored, "run_report_definition", json!({ "definition": def }));
    assert_eq!(json!(table.rows), ran["rows"]);
    assert!(table.rows.len() > 1 && table.sum_rows == 1, "{:?}", table.rows);
    let devices: usize = table.rows[..table.rows.len() - 1].iter().map(|r| r[1].parse::<usize>().unwrap()).sum();
    assert_eq!(table.rows.last().unwrap()[1], devices.to_string(), "the total counts every device of the rows");
    // A report block places it on report pages.
    let mut placed = stored.clone();
    placed.report_blocks.push(ReportBlock { name: "Parts".into(), kind: ReportId::new("parts_by_number"), ..Default::default() });
    let pages = report_blocks::generate_all_with(&mut placed, reports).unwrap();
    assert!(pages > 0);
    assert!(placed.pages.iter().any(|pg| pg.report.as_ref().is_some_and(|r| r.block == "Parts")));
}

#[test]
fn a_definition_that_a_report_block_or_page_uses_is_not_deleted() {
    use openecraft_core::model::{PageKind, ReportId};
    let (p, prj) = setup();
    let stored = step(&p, &prj, "define_report", json!({ "definition": parts_by_number().to_string() }), true, &[]);
    let id = ReportId::new("parts_by_number");
    let mut used = stored.clone();
    used.report_blocks.push(ReportBlock { name: "Parts".into(), kind: id, ..Default::default() });
    let page = used.new_id();
    used.pages.push(openecraft_core::model::Page::new(page, "S77", "Parts", PageKind::Report(id)));
    let delete = |prj: &Project| crate::builtin::step_testing::attempt(&p, prj, "delete_report", json!({ "name": "parts_by_number" })).0;
    let error = delete(&used).unwrap_err();
    assert!(error.contains("Parts") && error.contains("S77"), "{error}");
    assert!(delete(&stored).is_ok());
    // Nor does it get another name, which would leave the block and the page without it; a new title is no matter.
    let mut def = stored.forms.report_defs[0].clone();
    def.name = "parts".into();
    assert_eq!(store_definition(&mut used, "parts_by_number", def.clone()).unwrap_err(), error);
    store_definition(&mut stored.clone(), "parts_by_number", def.clone()).unwrap();
    (def.name, def.title) = ("parts_by_number".into(), "Other".into());
    store_definition(&mut used, "parts_by_number", def).unwrap();
    assert_eq!(used.forms.report_defs[0].title, "Other");
}

#[test]
fn a_definition_is_replaced_by_its_name_deleted_and_refused_when_it_cannot_run() {
    let (p, prj) = setup();
    let def = parts_by_number();
    let once = step(&p, &prj, "define_report", json!({ "definition": def.to_string() }), true, &[]);
    let mut renamed = def.clone();
    renamed["title"] = json!("Parts");
    let twice = step(&p, &once, "define_report", json!({ "definition": renamed.to_string() }), true, &[]);
    assert_eq!(twice.forms.report_defs.len(), 1);
    assert_eq!(twice.forms.report_defs[0].title, "Parts");
    let refused = |d: Value| crate::builtin::step_testing::attempt(&p, &once, "define_report", json!({ "definition": d.to_string() })).0.unwrap_err();
    let mut bad = def.clone();
    bad["filter"] = json!("device.parts &");
    refused(bad);
    let mut builtin = def.clone();
    builtin["name"] = json!("device_list");
    assert!(refused(builtin).contains("device_list"));
    let mut statistics = def.clone();
    statistics["name"] = json!("project_statistics");
    assert!(refused(statistics).contains("project_statistics"), "a report of another built-in plugin");
    let mut spaced = def.clone();
    spaced["name"] = json!("Parts List");
    refused(spaced);
    assert!(crate::builtin::step_testing::attempt(&p, &once, "define_report", json!({ "definition": "{" })).0.is_err());
    let gone = step(&p, &twice, "delete_report", json!({ "name": "parts_by_number" }), true, &[]);
    assert!(gone.forms.report_defs.is_empty());
    assert!(crate::builtin::step_testing::attempt(&p, &gone, "delete_report", json!({ "name": "parts_by_number" })).0.is_err());
}

/// A plugin with a code step that adds a row counting the rows of the table it gets.
struct Stepper;

impl crate::Plugin for Stepper {
    fn info(&self) -> crate::Info {
        crate::Info { id: "stepper".into(), name: crate::Text::Borrowed("Stepper"), version: "1".into(), description: crate::Text::Borrowed("") }
    }

    fn register(&self, reg: &mut crate::Registry) -> Result<(), String> {
        reg.report_step("count_rows", "Count rows", |_, _, mut t| {
            let n = t.rows.len();
            t.push(vec!["Rows".into(), n.to_string()], None);
            Ok(t)
        });
        Ok(())
    }
}

#[test]
fn a_code_step_of_a_plugin_changes_the_table_of_a_definition_everywhere_it_runs() {
    use openecraft_core::model::ReportId;
    let (mut p, prj) = setup();
    p.add(&Stepper, crate::Origin::BuiltIn).unwrap();
    let tool = crate::output::find("list_report_steps").unwrap();
    let listed = (tool.run)(&p, None, &crate::Args(&serde_json::Map::new()), &mut crate::output::NoFiles).unwrap();
    assert_eq!(steps_of_plugins(listed), json!([{ "name": "count_rows", "title": "Count rows" }]));
    let mut def = parts_by_number();
    def["code"] = json!("count_rows");
    let stored = step(&p, &prj, "define_report", json!({ "definition": def.to_string() }), true, &[]);
    assert_eq!(stored.forms.report_defs[0].code, "count_rows");
    let plain = openecraft_analysis::report_def::run_alone(&stored, &stored.forms.report_defs[0]).unwrap();
    let mut an = openecraft_core::analysis::Analysis::build(&stored);
    an.set_reports(p.reports_of(&stored));
    let table = an.report(&stored, ReportId::new("parts_by_number")).expect("a table");
    assert_eq!(table.rows.len(), plain.rows.len() + 1);
    assert_eq!(table.rows.last().unwrap(), &vec!["Rows".to_string(), plain.rows.len().to_string()]);
    let r = p.report_of(&stored, "parts_by_number").unwrap();
    assert_eq!((r.run)(&stored, &an).unwrap().rows, table.rows);
    // Without the plugin, and in the analysis without plugins, the report names the missing step: never the table without it.
    let (bare, _) = setup();
    for reports in [bare.reports_of(&stored), openecraft_analysis::builtin_reports(&stored)] {
        let r = reports.iter().find(|r| r.name == "parts_by_number").expect("listed");
        let t = (r.run)(&stored, &an).unwrap();
        assert!(t.failed && t.rows.len() == 1 && t.rows[0][0].contains("count_rows"), "{:?}", t.rows);
    }
    let report = crate::output::find("report").unwrap();
    let asked = serde_json::Map::from_iter([("kind".to_string(), json!("parts_by_number"))]);
    let error = (report.run)(&bare, Some(&mut stored.clone()), &crate::Args(&asked), &mut crate::output::NoFiles).unwrap_err();
    assert!(error.contains("count_rows"), "{error}");
    def["code"] = json!("Not a name");
    assert!(crate::builtin::step_testing::attempt(&p, &prj, "define_report", json!({ "definition": def.to_string() })).0.is_err());
    // A command that generates report blocks without the plugins keeps the pages of such a block.
    let mut placed = stored.clone();
    placed.report_blocks.push(ReportBlock { name: "Parts".into(), kind: ReportId::new("parts_by_number"), ..Default::default() });
    let reports = p.reports_of(&placed);
    report_blocks::generate_all_with(&mut placed, reports).unwrap();
    let done = read_answer(&p, &placed, "update_report_level", json!({}));
    assert_eq!(done["skipped"], json!(["Parts"]), "{done}");
}

/// The listed steps without those of the built-in reports.
fn steps_of_plugins(listed: Value) -> Value {
    let own = openecraft_analysis::reports::steps();
    listed.as_array().unwrap().iter().filter(|s| !own.contains_key(s["name"].as_str().unwrap())).cloned().collect()
}

#[test]
fn a_definition_of_the_project_can_be_the_step_of_a_built_in_report() {
    let (p, prj) = setup();
    let def = json!({ "name": "our_climate", "title": "Our climate", "code": "climate" });
    let stored = step(&p, &prj, "define_report", json!({ "definition": def.to_string() }), true, &[]);
    let an = openecraft_core::analysis::Analysis::build(&stored);
    let table = |name: &str| (p.report_of(&stored, name).unwrap().run)(&stored, &an).unwrap();
    assert!(!table("climate").headers.is_empty());
    assert_eq!(table("our_climate"), table("climate"));
}

/// A plugin with a code step that declares it reads the printing area: it adds a row with the number of revisions.
struct Revisions;

impl crate::Plugin for Revisions {
    fn info(&self) -> crate::Info {
        crate::Info { id: "revisions".into(), name: crate::Text::Borrowed("Revisions"), version: "1".into(), description: crate::Text::Borrowed("") }
    }

    fn register(&self, reg: &mut crate::Registry) -> Result<(), String> {
        use openecraft_core::report_queries::Area;
        reg.report_step_reads("count_revisions", "Count revisions", &[Area::Printing], |rd, mut t| {
            let n = rd.view(&[Area::Printing]).revisions.len();
            t.push(vec!["Revisions".into(), n.to_string()], None);
            Ok(t)
        });
        Ok(())
    }
}

#[test]
fn a_definition_with_a_declared_step_is_kept_by_an_unrelated_edit_and_computed_again_by_a_read_one() {
    use openecraft_core::analysis::{Analysis, QueryDb};
    use openecraft_core::model::ReportId;
    let (mut p, prj) = setup();
    p.add(&Revisions, crate::Origin::BuiltIn).unwrap();
    p.add(&Stepper, crate::Origin::BuiltIn).unwrap();
    let tool = crate::output::find("list_report_steps").unwrap();
    let listed = (tool.run)(&p, None, &crate::Args(&serde_json::Map::new()), &mut crate::output::NoFiles).unwrap();
    assert_eq!(steps_of_plugins(listed), json!([{ "name": "count_revisions", "title": "Count revisions", "reads": ["printing"] }, { "name": "count_rows", "title": "Count rows" }]));

    let mut declared = parts_by_number();
    declared["code"] = json!("count_revisions");
    let mut undeclared = parts_by_number();
    undeclared["name"] = json!("parts_counted");
    undeclared["code"] = json!("count_rows");
    let prj = step(&p, &prj, "define_report", json!({ "definition": declared.to_string() }), true, &[]);
    let mut prj = step(&p, &prj, "define_report", json!({ "definition": undeclared.to_string() }), true, &[]);
    let reports = p.reports_of(&prj);
    let of = |name: &str| reports.iter().find(|r| r.name == name).unwrap();
    assert!(of("parts_by_number").reads.is_some() && of("parts_by_number").areas.contains(&openecraft_core::report_queries::Area::Printing));
    assert!(of("parts_counted").reads.is_none() && of("parts_counted").key.is_none(), "an undeclared step keeps the definition reading everything");
    assert_eq!(p.reports_of(&prj).iter().map(|r| r.key).collect::<Vec<_>>(), reports.iter().map(|r| r.key).collect::<Vec<_>>());

    let analyse = |prj: &openecraft_core::model::Project, cache: &mut QueryDb| -> Analysis {
        let mut an = cache.analyse(prj);
        an.set_reports(p.reports_of(prj));
        an
    };
    let id = ReportId::new("parts_by_number");
    let mut cache = QueryDb::default();
    let first = analyse(&prj, &mut cache);
    let before = first.report(&prj, id).unwrap();
    assert_eq!(before.rows.last().unwrap(), &vec!["Revisions".to_string(), prj.revisions.len().to_string()]);
    assert_eq!(first.reports_computed(), 1);

    prj.report_blocks.push(Default::default());
    let an = analyse(&prj, &mut cache);
    assert!(std::sync::Arc::ptr_eq(&before, &an.report(&prj, id).unwrap()), "kept after an unrelated edit");
    assert_eq!(an.reports_computed(), 1);
    assert!(an.reports_undeclared().is_empty(), "{:?}", an.reports_undeclared());

    prj.revisions.push(Default::default());
    let an = analyse(&prj, &mut cache);
    let after = an.report(&prj, id).unwrap();
    assert_eq!(after.rows.last().unwrap(), &vec!["Revisions".to_string(), prj.revisions.len().to_string()], "computed again: the step reads the revisions");
    assert_eq!(an.reports_computed(), 2);
    assert!(an.reports_undeclared().is_empty(), "{:?}", an.reports_undeclared());
    assert_eq!(*after, (p.report_of(&prj, "parts_by_number").unwrap().run)(&prj, &an).unwrap(), "the same table as its run");
}

#[test]
fn report_blocks_and_schemes_are_set_and_generated_in_typed_steps_that_undo() {
    let (p, prj) = setup();
    for name in ["set_report_scheme", "set_report_block", "generate_report_blocks"] {
        assert!(crate::builtin::TYPED.contains(&name) && p.command(name).unwrap().ctx.is_some(), "{name}");
    }
    let form = json!({ "rows": 2 });
    let scheme = step(&p, &prj, "set_report_scheme", json!({ "name": "Short", "kind": "cable_connections", "form": form }), true, &[]);
    assert_eq!((scheme.forms.schemes.len(), scheme.forms.schemes[0].form.rows), (1, 2));
    let again = step(&p, &scheme, "set_report_scheme", json!({ "name": "Short", "kind": "cable-connections", "form": { "rows": 3 } }), true, &[]);
    assert_eq!((again.forms.schemes.len(), again.forms.schemes[0].form.rows), (1, 3), "replaced");
    // A negated filter: no core of -W1 is left.
    let filter = json!({ "column": "Cable", "op": "Equals", "value": "-W1", "negated": true });
    let others = step(&p, &scheme, "set_report_scheme", json!({ "name": "Short", "kind": "cable_connections", "form": { "filters": [filter] } }), true, &[]);
    let others = step(&p, &others, "set_report_block", json!({ "name": "Cables", "kind": "cable_connections", "scheme": "Short" }), true, &[]);
    let others = step(&p, &others, "generate_report_blocks", json!({ "name": "Cables" }), true, &[]);
    assert!(pages_of(&others, "Cables").is_empty(), "a page set per cable, and the project has only that one");
    let block = step(&p, &scheme, "set_report_block", json!({ "name": "Cables", "kind": "cable_connections", "scheme": "Short", "function": "=A1" }), true, &[]);
    assert_eq!((block.report_blocks[0].scheme.as_str(), block.report_blocks[0].function.as_str()), ("Short", "A1"));
    let both = step(&p, &block, "set_report_block", json!({ "name": "Devices", "kind": "device_list", "per_group": false }), true, &[]);
    // One block alone, then all of them.
    let one = step(&p, &both, "generate_report_blocks", json!({ "name": "Cables" }), true, &[]);
    assert_eq!((pages_of(&one, "Cables").len(), pages_of(&one, "Devices").len()), (2, 0), "four cores of -W1, two rows per page");
    let all = step(&p, &both, "generate_report_blocks", json!({}), true, &[]);
    assert_eq!(pages_of(&all, "Cables").len(), 2);
    assert!(!pages_of(&all, "Devices").is_empty());
    // No group matches: no page, or an empty one where the block asks for it.
    let none = step(&p, &block, "set_report_block", json!({ "name": "Cables", "groups": "-Z*", "empty_page": true }), true, &[]);
    assert!(none.report_blocks[0].empty_page && !block.report_blocks[0].empty_page);
    let empty = step(&p, &none, "generate_report_blocks", json!({ "name": "Cables" }), true, &[]);
    assert_eq!(pages_of(&empty, "Cables").len(), 1);
    // Descriptions, structure and page numbers of the generated pages.
    let pages = json!({ "name": "Cables", "description": "Cable {group}", "own_structure": true, "numbering": { "round": 100, "subpages": true } });
    let numbered = step(&p, &block, "set_report_block", pages, true, &[]);
    let numbered = step(&p, &numbered, "generate_report_blocks", json!({ "name": "Cables" }), true, &[]);
    let of = pages_of(&numbered, "Cables");
    assert_eq!(numbered.pages.iter().filter(|pg| pg.report.as_ref().is_some_and(|r| r.block == "Cables")).map(|pg| (pg.name.as_str(), pg.description.as_str())).collect::<Vec<_>>(), [("100", "Cable -W1"), ("100.1", "Cable -W1")]);
    assert_eq!(of.len(), 2);
    let off = step(&p, &numbered, "set_report_block", json!({ "name": "Cables", "numbering": { "on": false } }), true, &[]);
    assert_eq!(off.report_blocks[0].numbering, None);
    // Only the blocks of one report, and of them those whose condition is met.
    let conditional = step(&p, &both, "set_report_block", json!({ "name": "Parts", "kind": "device_list", "per_group": false, "condition": "project.name = \"Nobody\"" }), true, &[]);
    let lists = step(&p, &conditional, "generate_report_blocks", json!({ "kind": "device_list" }), true, &[]);
    assert_eq!((pages_of(&lists, "Cables").len(), pages_of(&lists, "Parts").len()), (0, 0));
    assert!(!pages_of(&lists, "Devices").is_empty());
    // Another report: its schemes are not those of the one before.
    let changed = step(&p, &block, "set_report_block", json!({ "name": "Cables", "kind": "device_list" }), true, &[]);
    assert_eq!(changed.report_blocks[0].scheme, "");
}

#[test]
fn a_scheme_names_its_unknown_columns_and_refused_report_block_commands_change_nothing() {
    use crate::builtin::step_testing::{attempt, refused};
    let (p, prj) = setup();
    let form = json!({ "columns": ["part.identifier", "Nope"] });
    let (set, _, steps) = attempt(&p, &prj, "set_report_scheme", json!({ "name": "ERP", "kind": "bill_of_materials", "form": form }));
    let set = set.unwrap();
    assert_eq!((steps, &set["name"], &set["kind"], &set["unknown_columns"]), (1, &json!("ERP"), &json!("bill_of_materials"), &json!(["Nope"])));
    assert!(set["warnings"][0].as_str().unwrap().contains("Nope"));
    for (name, args, error) in [
        ("set_report_scheme", json!({ "name": "A", "kind": "nope", "form": {} }), "Unknown report: nope"),
        ("set_report_scheme", json!({ "name": "A", "kind": "device_list", "form": { "rows": "many" } }), "Invalid form"),
        ("set_report_block", json!({ "name": "A" }), "needs a kind"),
        ("set_report_block", json!({ "name": "A", "kind": "nope" }), "Unknown report: nope"),
        ("set_report_block", json!({ "name": "A", "kind": "device_list", "scheme": "Nope" }), "Unknown report scheme: Nope"),
        ("set_report_block", json!({ "name": "A", "kind": "device_list", "section": "Q" }), "Q"),
        ("set_report_block", json!({ "name": "A", "kind": "device_list", "numbering": { "step": 2 } }), "Invalid page numbering"),
        ("set_report_block", json!({ "name": "A", "kind": "device_list", "condition": "nothing_known = 1" }), "nothing_known"),
        ("generate_report_blocks", json!({ "name": "Nope" }), "No report block named Nope"),
    ] {
        let e = refused(&p, &prj, name, args);
        assert!(e.contains(error), "{name}: {e}");
    }
}

/// The demo with a connection list block "List" of three rows a page and a page the user made of the same report.
fn short_list() -> (crate::Plugins, Project) {
    use openecraft_core::model::{PageKind, ReportKind};
    let (p, mut prj) = setup();
    let form = ReportForm { rows: 3, ..Default::default() };
    prj.forms.schemes.push(ReportScheme { name: "Short".into(), kind: ReportKind::ConnectionList.into(), form });
    let id = prj.new_id();
    prj.report_blocks.push(ReportBlock { id, name: "List".into(), kind: ReportKind::ConnectionList.into(), scheme: "Short".into(), per_group: false, ..Default::default() });
    openecraft_core::ops::add_page(&mut prj, PageKind::Report(ReportKind::ConnectionList.into()), 0);
    (p, prj)
}

/// The states `out_of_date` of the blocks, as listed and as in the tree.
fn stale(p: &crate::Plugins, prj: &Project) -> Vec<Value> {
    use crate::builtin::step_testing::read;
    let list = read(p, prj, "list_report_blocks", json!({})).unwrap();
    let states: Vec<Value> = list.as_array().unwrap().iter().map(|b| b["out_of_date"].clone()).collect();
    let tree = read(p, prj, "list_report_tree", json!({})).unwrap();
    assert_eq!(tree["blocks"].as_array().unwrap().iter().map(|b| b["out_of_date"].clone()).collect::<Vec<_>>(), states);
    states
}

/// Removes wires of the page with the most until the connection list needs fewer pages.
fn fewer_rows(prj: &mut Project) {
    let page = prj.pages.iter_mut().max_by_key(|p| p.wires.len()).unwrap();
    let half = page.wires.len() / 2;
    page.wires.truncate(half);
}

#[test]
fn a_report_block_is_out_of_date_until_it_is_generated_again() {
    let (p, prj) = short_list();
    let own = prj.pages[0].clone();
    assert_eq!(stale(&p, &prj), [json!(true)], "never generated");
    let done = step(&p, &prj, "generate_report_blocks", json!({}), true, &[]);
    let first: Vec<u64> = pages_of(&done, "List").iter().map(|p| p.id).collect();
    assert!(first.len() > 2 && !done.report_blocks[0].result.is_empty());
    assert_eq!(stale(&p, &done), [json!(false)]);
    // Generated again unchanged: no step, neither for all blocks nor for one.
    for args in [json!({}), json!({ "name": "List" })] {
        let (r, work, steps) = crate::builtin::step_testing::attempt(&p, &done, "generate_report_blocks", args);
        assert!(r.is_ok() && steps == 0 && work == done);
    }
    // Fewer rows: the pages at the end go, the others keep their ids and content, the user's page stays.
    let mut changed = done.clone();
    fewer_rows(&mut changed);
    assert_eq!(stale(&p, &changed), [json!(true)]);
    let again = step(&p, &changed, "generate_report_blocks", json!({ "name": "List" }), true, &[]);
    let (before, left) = (pages_of(&changed, "List"), pages_of(&again, "List"));
    assert!(!left.is_empty() && left.len() < before.len());
    assert_eq!(left[..], before[..left.len()]);
    assert_ne!(again.report_blocks[0].result, changed.report_blocks[0].result);
    assert_eq!(stale(&p, &again), [json!(false)]);
    assert_eq!(again.pages[0], own);
    // The rows back: pages are added after the ones there.
    let mut back = again.clone();
    for page in back.pages.iter_mut() {
        page.wires = done.pages.iter().find(|p| p.id == page.id).unwrap().wires.clone();
    }
    let more = step(&p, &back, "generate_report_blocks", json!({}), true, &[]);
    let ids: Vec<u64> = pages_of(&more, "List").iter().map(|p| p.id).collect();
    assert_eq!((ids.len(), &ids[..left.len()]), (first.len(), &first[..left.len()]));
    assert_eq!(more.report_blocks[0].result, done.report_blocks[0].result, "the same report has the same hash");
}

#[test]
fn a_block_is_not_out_of_date_in_another_language() {
    use openecraft_i18n::{with_lang, Lang};
    let (p, prj) = short_list();
    let done = with_lang(Lang::De, || step(&p, &prj, "generate_report_blocks", json!({}), true, &[]));
    assert!(done.report_blocks[0].result.starts_with("de:"));
    assert_eq!(with_lang(Lang::En, || stale(&p, &done)), [json!(false)]);
}

/// The pages of a table of contents are rows of it: it is up to date after it was generated.
#[test]
fn a_report_of_its_own_pages_is_up_to_date_after_it_was_generated() {
    let (p, mut prj) = setup();
    prj.report_blocks.push(ReportBlock { name: "Contents".into(), kind: openecraft_core::model::ReportKind::TableOfContents.into(), per_group: false, ..Default::default() });
    let done = step(&p, &prj, "generate_report_blocks", json!({ "name": "Contents" }), true, &[]);
    assert_eq!(stale(&p, &done), [json!(false)]);
}

#[test]
fn a_frozen_block_keeps_what_its_pages_show() {
    use crate::builtin::step_testing::{attempt, refused};
    let (p, prj) = short_list();
    let done = step(&p, &prj, "generate_report_blocks", json!({}), true, &[]);
    let rows = |prj: &Project| {
        let an = openecraft_analysis::builtin_analysis(prj);
        report_blocks::report_pages(prj, Some("List")).into_iter().map(|i| report_blocks::page_table(prj, &an, i).unwrap()).map(|t| (t.rows, t.targets)).collect::<Vec<_>>()
    };
    let mut frozen = step(&p, &done, "set_report_block", json!({ "name": "List", "frozen": true }), true, &[]);
    assert_eq!(rows(&frozen), rows(&done), "the same rows, leading to the same places");
    let shown = rows(&frozen);
    fewer_rows(&mut frozen);
    assert_eq!(rows(&frozen), shown);
    assert_eq!(stale(&p, &frozen), [json!(false)]);
    // Neither generated by its name nor with the others.
    assert_eq!(refused(&p, &frozen, "generate_report_blocks", json!({ "name": "List" })), "Report block List is frozen");
    for name in ["generate_report_blocks", "update_report_level"] {
        let (r, work, steps) = attempt(&p, &frozen, name, json!({}));
        assert!(r.is_ok() && steps == 0 && work == frozen, "{name}");
    }
    let page = pages_of(&frozen, "List")[0].name.clone();
    assert_eq!(refused(&p, &frozen, "set_report_page", json!({ "page": page, "colors": true })), format!("The report of page {page} is frozen"));
    // Saved with the project.
    let read = Project::from_json(&frozen.to_json()).unwrap();
    assert_eq!((&read.report_blocks, rows(&read)), (&frozen.report_blocks, shown));
    // Live again: the change since shows and the block is out of date.
    let live = step(&p, &frozen, "set_report_block", json!({ "name": "List", "frozen": false }), true, &[]);
    assert_ne!(rows(&live), rows(&frozen));
    assert_eq!(stale(&p, &live), [json!(true)]);
}

/// A block of an older project has no hash: it is only out of date when it lacks pages.
#[test]
fn a_block_without_a_hash_is_told_by_its_pages() {
    let (p, prj) = short_list();
    let mut done = step(&p, &prj, "generate_report_blocks", json!({}), true, &[]);
    done.report_blocks[0].result.clear();
    let json = done.to_json();
    assert!(!json.contains("\"result\"") && !json.contains("\"held\""));
    let mut old = Project::from_json(&json).unwrap();
    assert_eq!(stale(&p, &old), [json!(false)]);
    let last = pages_of(&old, "List").last().unwrap().id;
    old.pages.retain(|p| p.id != last);
    assert_eq!(stale(&p, &old), [json!(true)]);
}

/// The pages of a removed block are the user's: a new block of the same name makes its own.
#[test]
fn a_new_block_does_not_take_the_pages_of_a_removed_one() {
    let (p, prj) = short_list();
    let done = step(&p, &prj, "generate_report_blocks", json!({}), true, &[]);
    let mut again = step(&p, &done, "remove_report_block", json!({ "name": "List" }), true, &[]);
    let kept = again.pages.clone();
    again.report_blocks = prj.report_blocks.clone();
    let made = step(&p, &again, "generate_report_blocks", json!({}), true, &[]);
    assert!(kept.iter().all(|k| made.pages.iter().any(|p| p == k)));
    assert_eq!(made.pages.len(), kept.len() + pages_of(&done, "List").len());
}

/// A block changed to another report shows it on the pages it keeps.
#[test]
fn a_block_of_another_report_changes_its_pages() {
    use openecraft_core::model::{PageKind, ReportKind};
    let (p, prj) = short_list();
    let done = step(&p, &prj, "generate_report_blocks", json!({}), true, &[]);
    let set = step(&p, &done, "set_report_block", json!({ "name": "List", "kind": "device_list" }), true, &[]);
    assert_eq!(stale(&p, &set), [json!(true)]);
    let made = step(&p, &set, "generate_report_blocks", json!({}), true, &[]);
    let pages = pages_of(&made, "List");
    assert_eq!(pages[0].id, pages_of(&done, "List")[0].id);
    assert!(pages.iter().all(|p| p.kind == PageKind::Report(ReportKind::DeviceList.into())));
}

/// [`short_list`] with its pages generated, and the pages before the change that made them out of date.
fn stale_list() -> (crate::Plugins, Project) {
    let (p, prj) = short_list();
    let mut done = step(&p, &prj, "generate_report_blocks", json!({}), true, &[]);
    let id = done.new_id();
    done.report_blocks.push(ReportBlock { id, name: "Frozen".into(), frozen: true, per_group: false, ..Default::default() });
    fewer_rows(&mut done);
    (p, done)
}

/// Runs `steps` as one batch; the answers or the error, the project after it and the undo steps it made. Undo takes
/// all of it back.
fn batch(p: &crate::Plugins, prj: &Project, steps: &[Value]) -> (Result<Vec<Value>, String>, Project, usize) {
    use openecraft_core::engine::Origin;
    use openecraft_core::history::History;
    let mut work = prj.clone();
    let mut h = History::new(&work);
    let done = p.run_batch(&p.batch(steps).unwrap(), &mut h, &mut work, Origin::Mcp, false, false).map(|(values, _)| values).map_err(|e| e.to_string());
    let (after, steps) = (work.clone(), h.undo_steps());
    if steps > 0 {
        h.undo(&mut work);
    }
    assert_eq!(&work, prj);
    (done, after, steps)
}

#[test]
fn a_batch_brings_the_stale_blocks_up_to_date_as_its_last_step() {
    let (p, prj) = stale_list();
    let last = json!({ "command": "generate_report_blocks", "args": { "out_of_date": true } });
    let text = |page: &str| json!({ "command": "add_text", "args": { "page": page, "x": 10, "y": 10, "text": "x" } });
    let (done, after, steps) = batch(&p, &prj, &[text("2"), last.clone()]);
    let answer = done.unwrap().pop().unwrap();
    assert_eq!((&answer["blocks"], &answer["locked"], steps), (&json!(["List"]), &json!([]), 1), "one undo step");
    assert_eq!(stale(&p, &after), [json!(false), json!(false)]);
    // One that fails halfway generates nothing.
    let (failed, after, steps) = batch(&p, &prj, &[text("2"), text("no such page"), last.clone()]);
    assert!(failed.is_err() && steps == 0 && after == prj);
    // A block with a locked page is named and left; the others are generated and the batch succeeds.
    let mut locked = prj.clone();
    let page = pages_of(&locked, "List").pop().unwrap().id;
    locked.pages.iter_mut().filter(|pg| pg.id == page).for_each(|pg| pg.locked = true);
    let (done, after, _) = batch(&p, &locked, &[text("2"), last]);
    assert_eq!(done.unwrap()[1], json!({ "pages": 0, "blocks": [], "locked": ["List"] }));
    assert_eq!(after.pages.len(), locked.pages.len());
    assert_eq!(crate::builtin::step_testing::refused(&p, &prj, "generate_report_blocks", json!({ "name": "None", "out_of_date": true })), "No report block named None");
    // Nothing out of date is no step.
    let (p, prj) = short_list();
    let fresh = step(&p, &prj, "generate_report_blocks", json!({}), true, &[]);
    let (r, work, steps) = crate::builtin::step_testing::attempt(&p, &fresh, "generate_report_blocks", json!({ "out_of_date": true }));
    assert!(r.is_ok() && steps == 0 && work == fresh);
}

#[test]
fn the_page_options_of_a_block_are_set_and_listed() {
    use crate::builtin::step_testing::{read, refused};
    let (p, prj) = short_list();
    let listed = |prj: &Project| read(&p, prj, "list_report_blocks", json!({})).unwrap()[0].clone();
    assert_eq!(listed(&prj)["group_rows"], 0);
    let set = step(&p, &prj, "set_report_block", json!({ "name": "List", "group_rows": 2 }), true, &[]);
    assert_eq!(listed(&set)["group_rows"], 2);
    assert!(refused(&p, &prj, "set_report_block", json!({ "name": "List", "group_rows": -1 })).contains("-1"));
    let new = step(&p, &prj, "set_report_block", json!({ "name": "New", "kind": "device_list" }), true, &[]);
    assert_ne!(new.report_blocks[1].id, 0);
}

#[test]
fn detaching_the_pages_of_a_frozen_block_is_one_step() {
    use crate::builtin::step_testing::refused;
    let (p, prj) = short_list();
    let done = step(&p, &prj, "generate_report_blocks", json!({}), true, &[]);
    assert_eq!(refused(&p, &done, "detach_report_pages", json!({ "name": "List" })), "Report block List is not frozen");
    let frozen = step(&p, &done, "set_report_block", json!({ "name": "List", "frozen": true }), true, &[]);
    let free = step(&p, &frozen, "detach_report_pages", json!({ "name": "List" }), true, &[]);
    assert!(pages_of(&free, "List").is_empty());
    assert_eq!(free.pages.len(), frozen.pages.len());
}

#[test]
fn the_standard_form_of_a_report_is_set_and_reset_in_typed_steps() {
    use crate::builtin::step_testing::refused;
    let (p, prj) = setup();
    let kind = openecraft_core::model::ReportId::from(openecraft_core::model::ReportKind::DeviceList);
    let form = json!({ "title": "Devices", "new_page": [device_list_headers(&prj)[1]], "headings": [device_list_headers(&prj)[1]] });
    let set = step(&p, &prj, "set_report_form", json!({ "kind": "device_list", "form": form }), true, &[]);
    assert_eq!((set.forms.reports[&kind].title.as_str(), set.forms.reports[&kind].new_page.len(), set.forms.reports[&kind].headings.len()), ("Devices", 1, 1));
    let reset = step(&p, &set, "set_report_form", json!({ "kind": "device_list" }), true, &[]);
    assert!(!reset.forms.reports.contains_key(&kind));
    assert!(refused(&p, &prj, "set_report_form", json!({ "kind": "rockets" })).contains("rockets"));
    assert!(refused(&p, &prj, "set_report_form", json!({ "kind": "device_list", "form": { "new_page": 3 } })).contains("Invalid form"));
}
