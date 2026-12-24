use openecraft_core::panel::EnclosureExt;
use super::*;
use crate::{Args, Origin, Plugins};
use openecraft_core::analysis::Analysis;
use openecraft_core::sample::demo_project;
use serde_json::Map;

fn run(p: &Plugins, prj: &mut Project, name: &str, args: Value) -> Result<Value, String> {
    let args: Map<String, Value> = args.as_object().cloned().unwrap_or_default();
    p.run(p.command(name).ok_or("no command")?, prj, &args)
}

#[test]
fn machines_strategy_and_programs() {
    let p = Plugins::new(Vec::<String>::new());
    assert!(p.list().iter().any(|l| l.info.id == "panel_manufacturing" && l.origin == Origin::BuiltIn));
    let mut prj = demo_project();
    assert!(p.check(&prj, &Analysis::build(&prj)).iter().all(|i| i.severity != Severity::Warning));
    let m = run(&p, &mut prj, "cnc_machines", json!({})).unwrap();
    assert_eq!(m["faces"]["door"], "drill_mill_iso");
    let plan = run(&p, &mut prj, "machining_plan", json!({ "enclosure": "+CAB1", "face": "plate" })).unwrap();
    assert!(plan["by_kind"]["drill"].as_u64().unwrap() > 0);
    assert_eq!(plan["steps"].as_array().unwrap().len() as u64, plan["operations"].as_u64().unwrap());
    // The door on the punching machine.
    run(&p, &mut prj, "machining_strategy", json!({ "face": "door", "machine": "punch_turret", "tap": false })).unwrap();
    let prog = run(&p, &mut prj, "cnc_program", json!({ "enclosure": "+CAB1", "face": "door" })).unwrap();
    assert_eq!(prog["machine"], "punch_turret");
    assert_eq!(prog["file"], "CAB1_door.pun");
    assert!(prog["content"].as_str().unwrap().contains("G92"));
    assert!(!prj.layout.manufacturing.strategy.tap);
    assert!(run(&p, &mut prj, "machining_strategy", json!({ "face": "door", "machine": "nope" })).is_err());
    assert!(run(&p, &mut prj, "cnc_program", json!({ "enclosure": "+CAB1", "face": "front" })).is_err());
    // A double door: each leaf on the door's machine.
    assert!(run(&p, &mut prj, "cnc_program", json!({ "enclosure": "+CAB1", "face": "door_right" })).is_err(), "one leaf");
    let e = &mut prj.layout.enclosures[0];
    let width = e.width;
    openecraft_core::panel::doors::split(e, Some(width / 2.0));
    let prog = run(&p, &mut prj, "cnc_program", json!({ "enclosure": "+CAB1", "face": "door_right" })).unwrap();
    assert_eq!((&prog["file"], &prog["face"], &prog["machine"]), (&json!("CAB1_door_right.pun"), &json!("door_right"), &json!("punch_turret")));
    assert_eq!(prog["sheet"][0], json!(width / 2.0));
    prj.layout.enclosures[0].door_leaves.clear();
    // An own machine.
    let own = run(&p, &mut prj, "set_cnc_machine", json!({ "id": "my_mill", "dialect": "heidenhain", "tools": "D4.2 T1; D3.3 T2; M5 T3; M4 T4; F8 T5" })).unwrap();
    assert_eq!(own["tools"], "D4.2 T1; D3.3 T2; M5 T3; M4 T4; F8 T5");
    run(&p, &mut prj, "machining_strategy", json!({ "sheet_machine": "my_mill" })).unwrap();
    let prog = run(&p, &mut prj, "cnc_program", json!({ "enclosure": "+CAB1", "face": "plate" })).unwrap();
    assert!(prog["content"].as_str().unwrap().starts_with("0 BEGIN PGM"));
    assert!(run(&p, &mut prj, "set_cnc_machine", json!({ "id": "My Mill" })).is_err());
    assert!(run(&p, &mut prj, "set_cnc_machine", json!({ "id": "my_mill", "remove": true })).is_err());
    run(&p, &mut prj, "machining_strategy", json!({ "sheet_machine": "drill_mill_iso" })).unwrap();
    run(&p, &mut prj, "set_cnc_machine", json!({ "id": "my_mill", "remove": true })).unwrap();
    assert!(prj.layout.manufacturing.machines.is_empty());
    // The plate, the door and the bottom with the hole of the motor cable's gland.
    let table = (p.report("cnc_operations").unwrap().run)(&prj, &Analysis::build(&prj)).unwrap();
    assert_eq!(table.rows.len(), 3);
}

#[test]
fn copper_bars_and_configurator() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let b = run(&p, &mut prj, "add_copper_bar", json!({ "enclosure": "+CAB1", "name": "L1", "segments": "100, 200, 100", "bends": "90; 90", "end_holes": 9, "count": 3 })).unwrap();
    assert_eq!(b["bends"].as_array().unwrap().len(), 2);
    assert_eq!(b["holes"].as_array().unwrap().len(), 2);
    assert!(run(&p, &mut prj, "add_copper_bar", json!({ "enclosure": "+CAB1", "name": "L2", "segments": "100, 200", "bends": "" })).is_err());
    let list = run(&p, &mut prj, "copper_bars", json!({})).unwrap();
    assert_eq!(list["stock_bars"].as_array().unwrap().len(), 1);
    let prog = run(&p, &mut prj, "copper_bar_program", json!({ "enclosure": "+CAB1" })).unwrap();
    assert_eq!(prog["content"].as_str().unwrap().lines().filter(|l| l.contains(";bend;")).count(), 2);
    let rules = run(&p, &mut prj, "copper_bar_rules", json!({ "stock_length": 300 })).unwrap();
    assert_eq!(rules["stock_length"], 300.0);
    assert!(p.check(&prj, &Analysis::build(&prj)).iter().any(|i| i.message().contains("stock length")));
    let id = prj.layout.manufacturing.bars[0].id;
    run(&p, &mut prj, "remove_copper_bar", json!({ "id": id })).unwrap();
    assert!(prj.layout.manufacturing.bars.is_empty());
    // Configurator: export, dry run, import, smallest size.
    let cfg = run(&p, &mut prj, "export_enclosure_configuration", json!({ "enclosure": "+CAB1" })).unwrap();
    let text = cfg.to_string().replace("+CAB1", "+CAB7");
    let dry = run(&p, &mut prj, "import_enclosure_configuration", json!({ "text": text, "dry_run": true })).unwrap();
    assert_eq!(dry["created"], true);
    assert_eq!(prj.layout.enclosures.len(), 1);
    run(&p, &mut prj, "import_enclosure_configuration", json!({ "text": text })).unwrap();
    assert_eq!(prj.layout.enclosures.len(), 2);
    assert!(run(&p, &mut prj, "configure_enclosure", json!({ "enclosure": "+CAB1" })).is_err());
    let c = run(&p, &mut prj, "configure_enclosure", json!({ "enclosure": "+CAB1", "system": "compact", "dry_run": true })).unwrap();
    assert_eq!(prj.layout.enclosures[0].build.system, "");
    run(&p, &mut prj, "configure_enclosure", json!({ "enclosure": "+CAB1", "system": "compact" })).unwrap();
    assert_eq!(prj.layout.enclosures[0].width as f64, c["size"][0].as_f64().unwrap());
    assert_eq!(prj.layout.enclosures[0].build.system, "compact");
}

#[test]
fn copper_bar_holes_across_slots_and_webs() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let args = json!({ "enclosure": "+CAB1", "name": "L9", "segments": "300, 300", "bends": "90", "width": 80, "thickness": 10, "holes": "0:40:13.5 a-25; 1:50:11 s30" });
    let b = run(&p, &mut prj, "add_copper_bar", args).unwrap();
    let holes = b["holes"].as_array().unwrap();
    assert_eq!((holes[0]["across"].as_f64(), holes[0]["slot"].as_f64()), (Some(-25.0), Some(0.0)));
    assert_eq!((holes[1]["across"].as_f64(), holes[1]["slot"].as_f64()), (Some(0.0), Some(30.0)));
    assert!(b["problems"].as_array().unwrap().is_empty(), "{b}");
    assert!(run(&p, &mut prj, "add_copper_bar", json!({ "enclosure": "+CAB1", "name": "L9", "segments": "300", "holes": "0:20:9 anan" })).is_err());
    let prog = run(&p, &mut prj, "copper_bar_program", json!({ "enclosure": "+CAB1" })).unwrap();
    let text = prog["content"].as_str().unwrap();
    assert!(text.starts_with("Bar;Enclosure;Profile;Count;Operation;Position;Value;Tool;Edgewise;Across\n") && text.contains(";punch;40;13.5;"), "{text}");
    // A web of twice the thickness, 20 mm: the hole 25 mm off the middle is too close to the edge.
    let rules = run(&p, &mut prj, "copper_bar_rules", json!({ "min_web": 2 })).unwrap();
    assert_eq!(rules["min_web"], 2.0);
    let list = run(&p, &mut prj, "copper_bars", json!({})).unwrap();
    let bar = list["bars"].as_array().unwrap().iter().find(|b| b["name"] == "L9").unwrap();
    assert!(bar["problems"].as_array().unwrap().iter().any(|m| m.as_str().unwrap().contains("too close to the edge")), "{bar}");
}

#[test]
fn handoff_feedback_and_status() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let dry = run(&p, &mut prj, "manufacturing_handoff", json!({ "enclosure": "+CAB1", "dry_run": true })).unwrap();
    assert!(dry["job"].is_null() && prj.layout.manufacturing.jobs.is_empty());
    let pkg = run(&p, &mut prj, "manufacturing_handoff", json!({ "enclosure": "+CAB1", "date": "2026-10-24" })).unwrap();
    assert_eq!(pkg["job"], "CAB1-1");
    // Plate, door and bottom (the hole of the gland).
    assert_eq!(pkg["programs"].as_array().unwrap().len(), 3);
    let fb = run(&p, &mut prj, "production_feedback", json!({ "text": "job;program;status;time\nCAB1-1;CAB1_plate.nc;done;600\nCAB1-1;CAB1_door.nc;failed;\n" })).unwrap();
    assert_eq!(fb["imported"], 2);
    assert_eq!(fb["jobs"][0]["state"], "Problem");
    let st = run(&p, &mut prj, "production_status", json!({})).unwrap();
    assert!(st["changed"].as_array().unwrap().is_empty());
    assert!(p.check(&prj, &Analysis::build(&prj)).iter().any(|i| i.severity == Severity::Warning && i.message().contains("failed")));
    let cal = run(&p, &mut prj, "calibrate_machines", json!({ "apply": true })).unwrap();
    assert_eq!(cal[0]["machine"], "drill_mill_iso");
    let table = (p.report("production_status").unwrap().run)(&prj, &Analysis::build(&prj)).unwrap();
    assert_eq!(table.rows[0][4], "1");
    // Changes after the hand-off are found by the check.
    prj.layout.enclosures[0].items.retain(|i| i.face != Face::Door);
    assert!(p.check(&prj, &Analysis::build(&prj)).iter().any(|i| i.message().contains("CAB1_door.nc")));
    let an = Analysis::build(&prj);
    let pkg = (p.exporter("manufacturing_package").unwrap().run)(&prj, &an, &Args(&Map::new())).unwrap().text().unwrap();
    assert!(pkg.contains("CAB1_plate.nc"));
    let csv = (p.exporter("copper_bar_program").unwrap().run)(&prj, &an, &Args(&Map::new())).unwrap().text().unwrap();
    assert!(csv.starts_with("Bar;"));
    let cut = (p.report("copper_bar_cutting").unwrap().run)(&prj, &Analysis::build(&prj)).unwrap();
    assert!(cut.rows.is_empty());
}

/// #1683: the bars of a busbar system were listed as 12 x 5 mm whatever its part said.
#[test]
fn the_cutting_list_names_the_profile_of_a_busbar_system_or_says_it_is_unknown() {
    use openecraft_core::panel::{ItemKind, PanelItem};
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let id = prj.new_id();
    prj.layout.enclosures[0].items.push(PanelItem { id, kind: ItemKind::Busbar, part: "GEN.BB-3X20X5".into(), w: 400.0, h: 150.0, ..Default::default() });
    let list = |prj: &Project| (p.report("copper_bar_cutting").unwrap().run)(prj, &Analysis::build(prj)).unwrap().rows.clone();
    let told = |prj: &Project| p.check(prj, &Analysis::build(prj)).iter().any(|i| i.severity == Severity::Warning && i.message().contains("bar size"));
    let rows = list(&prj);
    assert!(rows.len() == 1 && rows[0][0] == "20x5", "{rows:?}");
    assert!(!told(&prj));

    prj.parts.push(openecraft_core::parts::Part { number: "X.BB".into(), description: "Busbars".into(), ..Default::default() });
    prj.layout.enclosures[0].items.last_mut().unwrap().part = "X.BB".into();
    let rows = list(&prj);
    assert!(rows.len() == 3 && rows.iter().all(|r| r[0] == "Unknown"), "{rows:?}");
    assert!(told(&prj));
}

#[test]
fn the_manufacturing_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::Chain;
    let mut c = Chain::new(demo_project());
    c.step("set_cnc_machine", json!({ "id": "my_mill", "dialect": "heidenhain", "tools": "D4.2 T1; D3.3 T2; M5 T3; M4 T4; F8 T5" }));
    c.step("machining_strategy", json!({ "face": "door", "machine": "punch_turret", "tap": false }));
    c.step("add_copper_bar", json!({ "enclosure": "+CAB1", "name": "L1", "segments": "100, 200, 100", "bends": "90; 90", "end_holes": 9 }));
    c.step("copper_bar_rules", json!({ "stock_length": 300 }));
    let id = c.prj.layout.manufacturing.bars[0].id;
    c.step("place_copper_bar", json!({ "id": id, "x": 100, "y": 50, "along": "-y" }));
    let cfg = c.prepare("export_enclosure_configuration", json!({ "enclosure": "+CAB1" })).to_string().replace("+CAB1", "+CAB7");
    c.step("import_enclosure_configuration", json!({ "text": cfg }));
    c.step("configure_enclosure", json!({ "enclosure": "+CAB1", "system": "compact" }));
    c.step("manufacturing_handoff", json!({ "enclosure": "+CAB1", "date": "2026-10-24" }));
    c.step("production_feedback", json!({ "text": "job;program;status;time\nCAB1-1;CAB1_plate.nc;done;600\nCAB1-1;CAB1_door.nc;failed;\n" }));
    c.step("calibrate_machines", json!({ "apply": true }));
    // The commands that read make no step.
    let reads = [
        ("cnc_machines", json!({})),
        ("machining_plan", json!({ "enclosure": "+CAB1", "face": "plate" })),
        ("cnc_program", json!({ "enclosure": "+CAB1", "face": "plate" })),
        ("copper_bars", json!({})),
        ("copper_bar_program", json!({})),
        ("export_enclosure_configuration", json!({ "enclosure": "+CAB1" })),
        ("production_status", json!({})),
    ];
    c.reads(CTX_COMMANDS, &reads);
    c.step("remove_copper_bar", json!({ "id": id }));
    c.covers(CTX_COMMANDS);
}

/// Numbers that are no finite number (`NaN`, `inf`, one too large for the model) are refused or, in the texts
/// that the parsers read, not taken as numbers.
#[test]
fn manufacturing_numbers_that_are_no_finite_number_are_refused() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let id = run(&p, &mut prj, "add_copper_bar", json!({ "enclosure": "+CAB1", "name": "L1", "segments": "100" })).unwrap()["id"].clone();
    let before = prj.clone();
    for (bad, message) in [(json!({ "id": id, "x": 1e39, "y": 1 }), "x: 1e+39 is too large"), (json!({ "id": id, "x": 1, "y": -1e39 }), "y: -1e+39 is too large")] {
        assert_eq!(run(&p, &mut prj, "place_copper_bar", bad).unwrap_err(), message);
    }
    for bad in ["D4.2 T1; Dinf T2", "DNaN T1"] {
        assert!(run(&p, &mut prj, "set_cnc_machine", json!({ "id": "my_mill", "tools": bad })).is_err(), "{bad}");
    }
    assert!(run(&p, &mut prj, "set_cnc_machine", json!({ "id": "my_mill", "feed": 1e39 })).is_err());
    assert!(run(&p, &mut prj, "copper_bar_rules", json!({ "kerf": 1e39 })).is_err());
    for bad in ["100, inf", "NaN"] {
        assert!(run(&p, &mut prj, "add_copper_bar", json!({ "enclosure": "+CAB1", "name": "L2", "segments": bad })).is_err(), "{bad}");
    }
    assert_eq!(prj, before);
    // A size of the configurator that is no number is not taken: the enclosure keeps its own.
    let mut cfg = run(&p, &mut prj, "export_enclosure_configuration", json!({ "enclosure": "+CAB1" })).unwrap();
    let size = cfg["size"].clone();
    cfg["size"] = json!([1e39, 600, 300]);
    cfg.as_object_mut().unwrap().remove("system");
    run(&p, &mut prj, "import_enclosure_configuration", json!({ "text": cfg.to_string() })).unwrap();
    assert_eq!(run(&p, &mut prj, "export_enclosure_configuration", json!({ "enclosure": "+CAB1" })).unwrap()["size"], size);
    // So are the width, height and depth given one by one, and the plinth.
    let plinth = |prj: &Project| prj.layout.enclosures.iter().find(|e| e.name == "+CAB1").unwrap().build.plinth;
    let before_plinth = plinth(&prj);
    cfg.as_object_mut().unwrap().remove("size");
    for (width, extra) in [(json!("inf"), json!(null)), (json!(1e39), json!(null)), (json!(600), json!("inf"))] {
        cfg["width"] = width;
        cfg["height"] = json!(600);
        cfg["depth"] = json!(300);
        cfg["plinth"] = extra.clone();
        if extra.is_null() {
            cfg.as_object_mut().unwrap().remove("plinth");
        }
        run(&p, &mut prj, "import_enclosure_configuration", json!({ "text": cfg.to_string() })).unwrap();
        let now = run(&p, &mut prj, "export_enclosure_configuration", json!({ "enclosure": "+CAB1" })).unwrap()["size"].clone();
        if extra.is_null() {
            assert_eq!(now, size, "{cfg}");
        }
        assert_eq!(plinth(&prj), before_plinth, "{cfg}");
    }
    // Feedback times that are no number count as none.
    run(&p, &mut prj, "manufacturing_handoff", json!({ "enclosure": "+CAB1", "date": "2026-10-24" })).unwrap();
    run(&p, &mut prj, "production_feedback", json!({ "text": "job;program;status;time\nCAB1-1;CAB1_plate.nc;done;NaN\n" })).unwrap();
    assert!(prj.layout.manufacturing.feedback.iter().all(|f| f.time.is_finite()));
}

#[test]
fn copper_bars_are_placed_in_their_enclosure() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let b = run(&p, &mut prj, "add_copper_bar", json!({ "enclosure": "+CAB1", "name": "L1", "segments": "100, 200", "bends": "90" })).unwrap();
    assert!(b["place"].is_null());
    let id = b["id"].as_u64().unwrap();
    let placed = run(&p, &mut prj, "place_copper_bar", json!({ "id": id, "x": 100, "y": 50, "along": "-y", "across": "1,0,0", "pitch": "0,0,40" })).unwrap();
    assert_eq!(placed["place"], json!({ "face": "plate", "at": [100.0, 50.0, 2.5], "along": [0.0, -1.0, 0.0], "across": [1.0, 0.0, 0.0], "pitch": [0.0, 0.0, 40.0], "start_joint": "", "end_joint": "" }));
    // Across by default: a bend up turns the bar into the enclosure.
    let down = run(&p, &mut prj, "place_copper_bar", json!({ "id": id, "x": 100, "y": 50, "along": "y", "end_joint": " -Q9 " })).unwrap();
    assert_eq!((&down["place"]["across"], &down["place"]["end_joint"]), (&json!([1.0, 0.0, 0.0]), &json!("-Q9")));
    // The bars of a count side by side across their width, a width apart (no busbar rule).
    assert_eq!(down["place"]["pitch"], json!([40.0, 0.0, 0.0]));
    let three = run(&p, &mut prj, "add_copper_bar", json!({ "enclosure": "+CAB1", "name": "L2", "segments": "100", "count": 3 })).unwrap();
    let stacked = json!({ "id": three["id"], "x": 100, "y": 300, "pitch": "0,0,0" });
    assert_eq!(run(&p, &mut prj, "place_copper_bar", stacked).unwrap_err(), "The bars of a count need a pitch");
    run(&p, &mut prj, "place_copper_bar", json!({ "id": id, "x": 100, "y": 50, "along": "-y", "across": "1,0,0", "pitch": "0,0,40" })).unwrap();
    // Made anew, the bar keeps its place.
    run(&p, &mut prj, "add_copper_bar", json!({ "enclosure": "+CAB1", "name": "L1", "segments": "120, 200", "bends": "90" })).unwrap();
    assert_eq!(prj.layout.manufacturing.bars[0].place.as_ref().unwrap().at, [100.0, 50.0, 2.5]);
    assert!(openecraft_core::export3d::scene(&prj).iter().any(|es| es.solids.iter().any(|s| s.name == "Copper bar L1")));
    for bad in [
        json!({ "id": id, "x": 1 }),
        json!({ "id": id, "x": 1, "y": 1, "along": "x", "across": "1,1,0" }),
        json!({ "id": id, "x": 1, "y": 1, "along": "w" }),
        json!({ "id": id, "x": 1, "y": 1, "pitch": "1,2" }),
        json!({ "id": id, "face": "nowhere", "x": 1, "y": 1 }),
        json!({ "id": id + 999, "x": 1, "y": 1 }),
        json!({ "id": id, "to": "-NONE:1" }),
    ] {
        assert!(run(&p, &mut prj, "place_copper_bar", bad.clone()).is_err(), "{bad}");
    }
    // Snapped to a connection point of a device: on the device's face, at the point.
    let e = prj.layout.enclosures.iter().find(|e| e.name == "+CAB1").unwrap();
    let (tag, face, q) = e
        .items
        .iter()
        .filter(|i| i.kind == panel::ItemKind::Device && !i.tag.is_empty())
        .find_map(|it| panel::device_points(&prj, it).into_iter().next().map(|q| (it.tag.clone(), e.face_key(it.face), q)))
        .unwrap();
    let snapped = run(&p, &mut prj, "place_copper_bar", json!({ "id": id, "to": format!("{tag}:{}", q.pin) })).unwrap();
    assert_eq!((&snapped["place"]["face"], &snapped["place"]["at"], &snapped["place"]["start_joint"]), (&json!(face), &json!(q.pos), &json!(tag)));
    let cleared = run(&p, &mut prj, "place_copper_bar", json!({ "id": id, "clear": true })).unwrap();
    assert!(cleared["place"].is_null());
}

/// The demo with a copper bar cut three times, one longer than the stock and a busbar system, whose bars take their
/// profile from its part.
fn with_bars() -> Project {
    use openecraft_core::panel::{ItemKind, PanelItem};
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    run(&p, &mut prj, "add_copper_bar", json!({ "enclosure": "+CAB1", "name": "L1", "segments": "100, 200, 100", "bends": "90; 90" })).unwrap();
    run(&p, &mut prj, "add_copper_bar", json!({ "enclosure": "+CAB1", "name": "LONG", "segments": "9000" })).unwrap();
    prj.layout.manufacturing.bars[0].count = 3;
    prj.parts.push(openecraft_core::parts::Part { number: "BAR.1".into(), description: "Busbar Cu 25x5 mm, 3-pole".into(), ..Default::default() });
    let id = prj.new_id();
    prj.layout.enclosures[0].items.push(PanelItem { id, kind: ItemKind::Busbar, part: "BAR.1".into(), w: 400.0, h: 60.0, ..Default::default() });
    prj
}

#[test]
fn the_cutting_list_is_kept_by_an_unrelated_edit_and_made_again_after_an_edit_of_a_bar_or_its_part() {
    use openecraft_core::analysis::QueryDb;
    let p = Plugins::new(Vec::<String>::new());
    let id = openecraft_core::model::ReportId::new("copper_bar_cutting");
    let mut cache = QueryDb::default();
    let mut ask = |prj: &Project| {
        let mut an = cache.analyse(prj);
        an.set_reports(p.reports().cloned());
        let table = an.report(prj, id).unwrap();
        assert_eq!(*table, cutting_report(prj), "what the function gives on the whole project");
        assert!(an.reports_undeclared().is_empty(), "{:?}", an.reports_undeclared());
        (table, an.reports_computed())
    };
    let mut prj = with_bars();
    let (first, ran) = ask(&prj);
    let text = first.rows.iter().flatten().cloned().collect::<Vec<_>>().join("|");
    assert!(text.contains("L1/3") && text.contains("LONG") && text.contains("25x5"), "{text}");

    // Another page, device text, name and revision: the same table, not made again.
    prj.info.name.push('x');
    prj.revisions.push(Default::default());
    prj.pages.last_mut().unwrap().texts.clear();
    prj.pages.pop();
    prj.devices.values_mut().next().unwrap().description.push('x');
    let (kept, again) = ask(&prj);
    assert!(std::sync::Arc::ptr_eq(&first, &kept));
    assert_eq!(again, ran);

    prj.layout.manufacturing.bars[0].count = 1;
    let (fewer, again) = ask(&prj);
    assert_ne!(*fewer, *first);
    assert_eq!(again, ran + 1);
    prj.parts.last_mut().unwrap().description = "Busbar Cu 30x10 mm, 3-pole".into();
    let (thicker, again) = ask(&prj);
    assert!(thicker.rows.iter().any(|r| r[0] == "30x10") && !thicker.rows.iter().any(|r| r[0] == "25x5"), "{:?}", thicker.rows);
    assert_eq!(again, ran + 2);
}
