use crate::builtin::testing::{demo_session, run};
use serde_json::{json, Value};

#[test]
fn the_table_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    use openecraft_core::model::{Cable, SymbolInst};
    let (p, prj) = setup();
    let word = prj.pages.iter().flat_map(|pg| &pg.texts).find(|t| !t.text.is_empty()).unwrap().text.clone();
    step(&p, &prj, "replace_text", json!({ "find": word, "replace": "Changed", "kinds": "text" }), true, &[]);
    step(&p, &prj, "table_replace", json!({ "table": "devices", "column": "Description", "replace": "Motor" }), true, &[]);
    let mut cabled = openecraft_core::model::Project::default();
    cabled.cables.push(Cable { id: 10, tag: "-Shared".into(), ..Default::default() });
    cabled.pages[0].symbols = vec![SymbolInst { id: 11, sym: "coil".into(), tag: "-Shared".into(), ..Default::default() }];
    step(&p, &cabled, "table_set", json!({ "table": "cables", "key": "10", "column": "Cable", "value": "-W20" }), true, &[]);
}

#[test]
fn a_connection_is_tracked_over_the_pages() {
    use crate::builtin::testing::*;
    let mut s = new_session();
    for (symbol, tag, y) in [("coil", "-K1", 40), ("coil", "-K2", 80)] {
        run(&mut s, "place_symbol", json!({ "page": "1", "symbol": symbol, "x": 100, "y": y, "tag": tag })).unwrap();
    }
    let wire = run(&mut s, "add_wire", json!({ "page": "1", "points": [[100, 44], [100, 76]] })).unwrap()["ids"][0].clone();
    for extent in ["net", "signal", "potential"] {
        let t = run(&mut s, "track_connection", json!({ "wire": wire, "extent": extent })).unwrap();
        assert_eq!((t["extent"].as_str(), &t["pages"][0]["wires"]), (Some(extent), &json!([wire])), "{t}");
        assert_eq!(t["points"], json!(["-K1:A2", "-K2:A1"]));
    }
    assert!(run(&mut s, "track_connection", json!({ "wire": wire, "extent": "all" })).unwrap_err().contains("net, signal or potential"));
    assert_eq!(run(&mut s, "track_connection", json!({ "wire": 999_999 })).unwrap_err(), "No wire with id 999999");
}

#[test]
fn table_replace_leaves_out_what_a_working_section_keeps() {
    use crate::builtin::testing::run;
    use openecraft_core::model::SymbolInst;
    use openecraft_core::{collab::held, forms::{ReportRoot, ViewDef}};
    let mut s = crate::builtin::testing::new_session();
    let prj = s.project_mut().unwrap();
    *prj = openecraft_core::model::Project::default();
    prj.pages[0].symbols = [(11, "-K1"), (12, "-K2")].map(|(id, tag)| SymbolInst { id, sym: "coil".into(), tag: tag.into(), ..Default::default() }).into();
    prj.next_id = 100;
    prj.forms.view_defs.push(ViewDef { name: "Kept".into(), root: ReportRoot::Device, filter: "device.tag = \"-K2\"".into(), working_section: true, ..Default::default() });
    prj.sync_device_ids();
    let limit = held::take(prj, "sub", "Kept").unwrap();
    held::hold(&mut prj.subprojects, limit);
    let done = run(&mut s, "table_replace", json!({ "table": "devices", "column": "Description", "replace": "Motor" })).unwrap();
    assert_eq!((&done["changed"], &done["kept_by_working_sections"]), (&json!(1), &json!(1)), "{done}");
    assert!(done["kept_because"].as_str().unwrap().contains("Kept (sub)"), "{done}");
    assert!(!s.project_mut().unwrap().devices.get("-K2").is_some_and(|d| d.description == "Motor"));
}

#[test]
fn find_shorts_names_the_wire_between_two_potentials() {
    use openecraft_core::geom::P;
    use openecraft_core::model::{Project, SymbolInst, Wire};
    let (p, _) = crate::builtin::step_testing::setup();
    let mut prj = Project::default();
    let at = |x: f32, y: f32| P { x, y };
    prj.pages[0].symbols = [(1, "pot_l1", "L1", 20.0), (2, "pot_l2", "L2", 60.0)].map(|(id, sym, label, x)| SymbolInst { id, sym: sym.into(), label: label.into(), pins: vec![String::new()], pos: at(x, 20.0), ..Default::default() }).into();
    prj.pages[0].wires = vec![Wire { id: 3, a: at(20.0, 24.0), b: at(60.0, 24.0), ..Default::default() }];
    let run = |prj: &Project| crate::builtin::step_testing::attempt(&p, prj, "find_shorts", serde_json::json!({})).0.unwrap();
    let found = run(&prj);
    assert_eq!(found["shorts"][0]["potentials"], serde_json::json!(["L1", "L2"]));
    assert_eq!(found["shorts"][0]["joints"], serde_json::json!([{ "kind": "wire", "page": prj.pages[0].name, "id": 3, "ends": [[20.0, 24.0], [60.0, 24.0]] }]));
    prj.pages[0].wires.clear();
    assert_eq!(run(&prj)["shorts"], serde_json::json!([]));
}

#[test]
fn nets_are_listed_by_page_and_potential() {
    let mut s = demo_session();
    let mut nets = |args: Value| run(&mut s, "list_nets", args).unwrap()["pins"].as_array().unwrap().iter().map(|p| p["net"].as_u64().unwrap()).collect::<std::collections::BTreeSet<_>>();
    let all = nets(json!({}));
    let page = nets(json!({ "page": "2" }));
    let l1 = nets(json!({ "potential": "L1" }));
    assert!(!page.is_empty() && page.len() < all.len() && page.is_subset(&all));
    assert!(!l1.is_empty() && l1.len() < all.len() && l1.is_subset(&all));
    assert!(nets(json!({ "potential": "no such potential" })).is_empty());
}

#[test]
fn find_and_replace_take_patterns_and_a_scope() {
    use crate::builtin::testing::*;
    let mut s = demo_session();
    let page = s.project().unwrap().pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-K1")).unwrap();
    let name = openecraft_core::structure::page_full_name(&s.project().unwrap().pages[page]);
    let hits = run(&mut s, "find", json!({ "text": "K*", "mode": "wildcard", "kinds": "device", "pages": name })).unwrap();
    assert!(hits.as_array().unwrap().iter().any(|h| h["text"] == "-K1"), "{hits}");
    assert!(run(&mut s, "find", json!({ "text": "(K", "mode": "regex" })).unwrap_err().contains("(K"));
    assert!(run(&mut s, "find", json!({ "text": "K", "pages": "nope" })).is_err());
    assert!(run(&mut s, "find", json!({ "text": "K", "structure": "=NOPE" })).unwrap().as_array().unwrap().is_empty());
    s.project_mut().unwrap().pages[page].description = "Pump 12".into();
    let done = run(&mut s, "replace_text", json!({ "find": r"Pump (\d+)", "replace": "Fan $1", "mode": "regex", "pages": name, "kinds": "page" })).unwrap();
    assert_eq!((done["changed"].as_u64(), s.project().unwrap().pages[page].description.as_str()), (Some(1), "Fan 12"));
}
