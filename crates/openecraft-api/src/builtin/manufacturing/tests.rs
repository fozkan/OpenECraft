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
    let mut prj = demo_project();
    // The wires of a project without an ID are not recognised again.
    prj.info.id = "0190a8b4-7c1e-7d2a-9f00-123456789abc".into();
    let mut c = Chain::new(prj);
    c.step("set_cnc_machine", json!({ "id": "my_mill", "dialect": "heidenhain", "tools": "D4.2 T1; D3.3 T2; M5 T3; M4 T4; F8 T5" }));
    let file = machine_file::write(&machines::get(&c.prj, "my_mill").unwrap()).unwrap();
    c.step("import_cnc_machine", json!({ "text": file, "id": "my_second_mill" }));
    c.step("machining_strategy", json!({ "face": "door", "machine": "punch_turret", "tap": false }));
    c.step("nc_dxf_settings", json!({ "hole_layer": "DRILL_{diameter}", "hole_color": 30, "limit_diameter": 12, "thread_circle": "core" }));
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
    c.step("mark_wires_exported", json!({ "source": "all", "date": "2026-12-27" }));
    c.step("forget_exported_wires", json!({ "all": true }));
    // The commands that read make no step.
    let reads = [
        ("cnc_machines", json!({})),
        ("machining_plan", json!({ "enclosure": "+CAB1", "face": "plate" })),
        ("cnc_program", json!({ "enclosure": "+CAB1", "face": "plate" })),
        ("copper_bars", json!({})),
        ("copper_bar_program", json!({})),
        ("export_enclosure_configuration", json!({ "enclosure": "+CAB1" })),
        ("wire_export_status", json!({})),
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
    for (bad, message) in [(json!({ "id": id, "x": 1e39, "y": 1 }), "x: 1e+39 is too large (at most 10000000000)"), (json!({ "id": id, "x": 1, "y": -1e39 }), "y: -1e+39 is too large (at most 10000000000)")] {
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

#[test]
fn the_programs_of_one_face_and_of_the_bars_have_the_names_of_the_package() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = with_bars();
    let twin = openecraft_core::panel::Enclosure { id: 9100, name: "+CAB/1".into(), ..prj.layout.enclosures[0].clone() };
    prj.layout.enclosures[0].name = "+CAB_1".into();
    prj.layout.enclosures.push(twin);
    let mut names = std::collections::BTreeSet::new();
    for enclosure in ["+CAB_1", "+CAB/1"] {
        let package = run(&p, &mut prj, "manufacturing_handoff", json!({ "enclosure": enclosure, "dry_run": true })).unwrap();
        let files: Vec<&Value> = package["programs"].as_array().unwrap().iter().map(|f| &f["file"]).collect();
        for (command, args) in [("cnc_program", json!({ "enclosure": enclosure, "face": "plate" })), ("copper_bar_program", json!({ "enclosure": enclosure }))] {
            let file = run(&p, &mut prj, command, args).unwrap()["file"].clone();
            assert!(files.contains(&&file), "{file} is none of {files:?}");
            assert!(names.insert(file.to_string()), "{file} twice");
        }
    }
}

/// The settings of the NC data are found again in every file made with them, and refused where no reader takes them.
#[test]
fn the_nc_data_is_exported_with_the_layers_of_the_settings() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let export = |prj: &Project, name: &str, args: Value| (p.exporter(name).unwrap().run)(prj, &an, &Args(args.as_object().unwrap())).map(|x| x.into_bytes());
    let text = |prj: &Project, name: &str, args: Value| String::from_utf8(export(prj, name, args).unwrap()).unwrap();
    let before = text(&prj, "nc_dxf", json!({}));
    assert_eq!(before, openecraft_core::production::nc_dxf(&prj, 0, Face::Plate));
    let shown = run(&p, &mut prj, "nc_dxf_settings", json!({})).unwrap();
    assert_eq!((&shown["outline_layer"], &shown["hole_layer"], &shown["hole_color"], &shown["file_name"]), (&json!("{face}"), &json!("HOLE_D{diameter}"), &json!(5), &json!("{face}{enclosure}")));
    assert!(prj.layout.manufacturing.nc_dxf.is_default());

    run(&p, &mut prj, "nc_dxf_settings", json!({ "hole_layer": "DRILL", "hole_color": 30, "file_name": "{enclosure}-{face}" })).unwrap();
    let dxf = text(&prj, "nc_dxf", json!({ "enclosure": "+CAB1", "face": "plate" }));
    assert!(dxf.contains("0\nLAYER\n2\nDRILL\n70\n0\n62\n30\n") && !dxf.contains("HOLE_D"));
    // The DWG says the same.
    let dwg = openecraft_dwg::dwg::to_dxf(&export(&prj, "nc_dwg", json!({})).unwrap()).unwrap();
    assert!(dwg.contains("\nDRILL\n") && !dwg.contains("HOLE_D"));
    assert!(text(&prj, "nc_csv", json!({ "face": "door" })).starts_with("Enclosure;Face;"));
    let files = openecraft_core::zip::read_zip(&export(&prj, "nc_zip", json!({})).unwrap()).unwrap();
    assert!(files.iter().any(|f| f.0 == "_CAB1-plate.dxf" && f.1 == dxf.as_bytes()) && files.iter().any(|f| f.0 == "_CAB1-door.dxf"), "{:?}", files.iter().map(|f| &f.0).collect::<Vec<_>>());
    for bad in [json!({ "files": "svg" }), json!({ "enclosure": "+CAB9" })] {
        assert!(export(&prj, "nc_zip", bad).is_err());
    }
    assert!(export(&prj, "nc_dxf", json!({ "face": "lid" })).is_err());

    let kept = prj.clone();
    for bad in [json!({ "hole_color": 0 }), json!({ "hole_color": 256 }), json!({ "hole_layer": "" }), json!({ "hole_layer": "{size}" }), json!({ "thread_circle": "inner" }), json!({ "limit_diameter": -1 }), json!({ "file_name": "a/b" })] {
        assert!(run(&p, &mut prj, "nc_dxf_settings", bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(prj, kept);
    run(&p, &mut prj, "nc_dxf_settings", json!({ "reset": true })).unwrap();
    assert_eq!(text(&prj, "nc_dxf", json!({})), before);
}

/// One bar or all of them as DXF, of the command line and every other front end.
#[test]
fn copper_bars_are_exported_flat() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let export = |prj: &Project, name: &str, args: Value| (p.exporter(name).unwrap().run)(prj, &an, &Args(args.as_object().unwrap())).map(|x| x.into_bytes());
    assert_eq!(export(&prj, "copper_bar_dxf", json!({})).unwrap_err(), "The project has no copper bars");
    run(&p, &mut prj, "add_copper_bar", json!({ "enclosure": "+CAB1", "name": "L1 -Q1", "segments": "100, 200", "bends": "90", "end_holes": 9 })).unwrap();
    let one = export(&prj, "copper_bar_dxf", json!({})).unwrap();
    let text = String::from_utf8(one.clone()).unwrap();
    assert!(text.contains("\nHOLE_D9.0\n") && text.contains("\nBEND\n"));
    run(&p, &mut prj, "add_copper_bar", json!({ "enclosure": "+CAB1", "name": "L2", "segments": "300" })).unwrap();
    assert!(export(&prj, "copper_bar_dxf", json!({})).unwrap_err().contains("several"));
    assert_eq!(export(&prj, "copper_bar_dxf", json!({ "bar": "L1 -Q1" })).unwrap(), one);
    assert!(export(&prj, "copper_bar_dxf", json!({ "bar": "L9" })).is_err());
    let files = openecraft_core::zip::read_zip(&export(&prj, "copper_bar_dxf_zip", json!({ "enclosure": "+CAB1" })).unwrap()).unwrap();
    assert_eq!(files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["L1__Q1_CAB1.dxf", "L2_CAB1.dxf"]);
    assert_eq!(files[0].1, one);
    assert!(export(&prj, "copper_bar_dxf_zip", json!({ "enclosure": "+CAB9" })).is_err());
}

#[test]
fn the_next_tool_and_the_exceptions_are_set_by_commands() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let s = run(&p, &mut prj, "machining_strategy", json!({ "next_tool": "bigger", "next_limit": 0.3 })).unwrap();
    assert_eq!((&s["next_tool"], s["next_limit"].as_f64().unwrap() as f32), (&json!("bigger"), 0.3));
    let m = run(&p, &mut prj, "set_cnc_machine", json!({ "id": "drill_mill_iso", "exceptions": "4.2 T6" })).unwrap();
    assert_eq!(m["exceptions"], "4.2 T6");
    // The plan names the M5 threads of the demo, drilled with 5 mm now.
    let args = json!({ "enclosure": prj.layout.enclosures[0].name, "face": "plate" });
    let plan = run(&p, &mut prj, "machining_plan", args).unwrap();
    let named = plan["other_size"].as_array().unwrap();
    assert!(!named.is_empty() && named.iter().all(|t| t.as_str().unwrap().ends_with("M5: Ø4.2 with D5")), "{named:?}");
    let kept = prj.clone();
    assert!(run(&p, &mut prj, "machining_strategy", json!({ "next_tool": "any" })).is_err());
    // An end mill, a tool taken from its exception, and a kind of machine with other tools.
    for bad in [json!({ "exceptions": "4.1 T31" }), json!({ "tools": "D5 T1" }), json!({ "kind": "punching" }), json!({ "kind": "busbar" })] {
        let mut args = bad.clone();
        args["id"] = "drill_mill_iso".into();
        assert!(run(&p, &mut prj, "set_cnc_machine", args).is_err(), "{bad}");
    }
    assert_eq!(prj, kept);
    run(&p, &mut prj, "set_cnc_machine", json!({ "id": "drill_mill_iso", "exceptions": "" })).unwrap();
    assert!(prj.layout.manufacturing.machines[0].exceptions.is_empty());
}

#[test]
fn a_machine_writes_its_programs_by_its_template() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let program = |prj: &mut Project| run(&p, prj, "cnc_program", json!({ "enclosure": "+CAB1", "face": "plate" })).unwrap();
    let report = |prj: &Project| (p.report("cnc_operations").unwrap().run)(prj, &Analysis::build(prj)).unwrap().rows;
    let (iso, iso_report) = (program(&mut prj), report(&prj));
    // Without a template of its own it starts with the ISO format.
    let m = run(&p, &mut prj, "set_cnc_machine", json!({ "id": "drill_mill_iso", "dialect": "template" })).unwrap();
    assert!(m["template"].as_str().unwrap().contains("[drill]"));
    assert_eq!(program(&mut prj)["content"], iso["content"]);
    assert_eq!(report(&prj), iso_report);
    let kept = prj.clone();
    for bad in [json!({ "template": "[drill]\n{nothing}" }), json!({ "template": "decimals = 3" }), json!({ "kind": "busbar" })] {
        let mut args = bad.clone();
        args["id"] = "drill_mill_iso".into();
        assert!(run(&p, &mut prj, "set_cnc_machine", args).is_err(), "{bad}");
    }
    assert_eq!(prj, kept);
    // What the template has no lines for is named and left to the hand.
    run(&p, &mut prj, "set_cnc_machine", json!({ "id": "drill_mill_iso", "template": "extension = mpf\n[drill]\nDRILL {tool} {x} {y}\n[manual]\n; {text}" })).unwrap();
    let own = program(&mut prj);
    assert!(own["file"].as_str().unwrap().ends_with(".mpf"));
    assert!(own["by_kind"].get("tap").is_none() && own["by_kind"]["manual"].as_u64() > Some(0));
    assert!(own["problems"].as_array().unwrap().iter().any(|t| t.as_str().unwrap().contains("[tap]")), "{}", own["problems"]);
    assert!(own["content"].as_str().unwrap().contains("; MANUAL M"));
    // A template broken in the file of the project: no program, the plan says why.
    prj.layout.manufacturing.machines[0].template = "[drill]\nX{x}".into();
    for command in ["cnc_program", "manufacturing_handoff"] {
        let mut args = json!({ "enclosure": "+CAB1", "dry_run": true });
        if command == "cnc_program" {
            args = json!({ "enclosure": "+CAB1", "face": "plate" });
        }
        assert!(run(&p, &mut prj, command, args).unwrap_err().contains("[drill]"), "{command}");
    }
    let plan = run(&p, &mut prj, "machining_plan", json!({ "enclosure": "+CAB1", "face": "plate" })).unwrap();
    assert!(plan["by_kind"].get("drill").is_none() && plan["problems"].to_string().contains("[drill]"), "{plan}");
}

#[test]
fn a_machine_goes_to_another_project_as_a_file() {
    let p = Plugins::new(Vec::<String>::new());
    let mut from = demo_project();
    run(&p, &mut from, "set_cnc_machine", json!({ "id": "drill_mill_iso", "tools": "D4.2 T1; M5 T2; F8 T5", "exceptions": "4.1 T1", "dialect": "template", "template": "[drill]\nX{x} Y{y}" })).unwrap();
    let export = |prj: &Project, args: Value| (p.exporter("cnc_machine").unwrap().run)(prj, &Analysis::build(prj), &Args(args.as_object().unwrap())).map(|f| f.text().unwrap());
    // Without a name: the machine of the sheets.
    let text = export(&from, json!({})).unwrap();
    assert_eq!(text, export(&from, json!({ "machine": "drill_mill_iso" })).unwrap());
    assert!(export(&from, json!({ "machine": "none" })).is_err());

    // The built-in machine of the id is another one: it is replaced only when asked to.
    let mut to = demo_project();
    let kept = to.clone();
    assert!(run(&p, &mut to, "import_cnc_machine", json!({ "text": text })).unwrap_err().contains("drill_mill_iso"));
    assert!(run(&p, &mut to, "import_cnc_machine", json!({ "text": text, "id": "My mill" })).is_err());
    assert!(run(&p, &mut to, "import_cnc_machine", json!({ "text": "{}" })).is_err());
    assert_eq!(to, kept);
    let beside = run(&p, &mut to, "import_cnc_machine", json!({ "text": text, "id": "shop_mill" })).unwrap();
    assert_eq!((&beside["id"], &beside["replaced"], &beside["unknown"]), (&json!("shop_mill"), &json!(false), &json!([])));
    assert_eq!(run(&p, &mut to, "import_cnc_machine", json!({ "text": text, "replace": true })).unwrap()["replaced"], true);
    assert_eq!(to.layout.manufacturing.machines.len(), 2);
    assert_eq!(to.layout.manufacturing.machines[1], from.layout.manufacturing.machines[0]);
    // The same file again changes nothing.
    let kept = to.clone();
    assert_eq!(run(&p, &mut to, "import_cnc_machine", json!({ "text": text })).unwrap()["replaced"], false);
    assert_eq!(to, kept);
}

#[test]
fn a_machine_names_its_programs() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let set = |prj: &mut Project, id: &str, name: &str| run(&p, prj, "set_cnc_machine", json!({ "id": id, "program_name": name }));
    let kept = prj.clone();
    for bad in ["{enclosure}", "{enclosure}_{sheet}_{date}", "{enclosure}/{sheet}"] {
        assert!(set(&mut prj, "drill_mill_heidenhain", bad).is_err(), "{bad}");
    }
    assert_eq!(prj, kept);
    set(&mut prj, "drill_mill_heidenhain", "P{enclosure_number}{number:3}").unwrap();
    run(&p, &mut prj, "machining_strategy", json!({ "sheet_machine": "drill_mill_heidenhain" })).unwrap();
    let program = |prj: &mut Project, face: &str| run(&p, prj, "cnc_program", json!({ "enclosure": "+CAB1", "face": face })).unwrap();
    let plate = program(&mut prj, "plate");
    let file = plate["file"].as_str().unwrap().to_string();
    let stem = file.strip_suffix(".h").unwrap().to_string();
    assert!(stem.starts_with("P100") && stem.len() == 5, "{file}");
    // The control finds the program by the name in it.
    assert!(plate["content"].as_str().unwrap().contains(&format!("BEGIN PGM {stem} MM")));
    assert_ne!(program(&mut prj, "door")["file"], file);
    // The hand-off has the same names, and tells when they change afterwards.
    run(&p, &mut prj, "manufacturing_handoff", json!({ "enclosure": "+CAB1", "date": "2026-12-29" })).unwrap();
    assert!(prj.layout.manufacturing.jobs[0].programs.iter().any(|r| r.name == file));
    assert!(handoff::changed(&prj).is_empty());
    set(&mut prj, "drill_mill_heidenhain", "").unwrap();
    assert!(!handoff::changed(&prj).is_empty());
    assert_eq!(program(&mut prj, "plate")["file"], "CAB1_plate.h");
    // A format broken in the file of the project gives no program.
    prj.layout.manufacturing.machines[0].program_name = "{sheet}".into();
    assert!(run(&p, &mut prj, "cnc_program", json!({ "enclosure": "+CAB1", "face": "plate" })).unwrap_err().contains("same name"));
    assert!(handoff::programs(&prj, 0).is_err());
}

#[test]
fn holding_tabs_are_set_by_the_strategy_and_counted_in_the_plan() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let enclosure = prj.layout.enclosures[0].name.clone();
    run(&p, &mut prj, "place_cutout", json!({ "enclosure": enclosure, "x": 400, "y": 700, "width": 150, "height": 120 })).unwrap();
    let tabs = |prj: &mut Project| run(&p, prj, "machining_plan", json!({ "enclosure": enclosure, "face": "plate" })).unwrap()["tabs"].as_u64().unwrap();
    assert_eq!(tabs(&mut prj), 0);
    let s = run(&p, &mut prj, "machining_strategy", json!({ "tab_width": 2, "one_tab_from": 60 })).unwrap();
    assert_eq!((s["tab_width"].as_f64(), s["one_tab_from"].as_f64(), s["two_tabs_from"].as_f64()), (Some(2.0), Some(60.0), Some(250.0)));
    assert_eq!(tabs(&mut prj), 4);
    let kept = prj.clone();
    // Negative, too thin to hold anything, too wide, and lengths that fall.
    for bad in [json!({ "tab_width": -1 }), json!({ "tab_width": 0.1 }), json!({ "tab_width": 30 }), json!({ "two_tabs_from": 50 })] {
        assert!(run(&p, &mut prj, "machining_strategy", bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(prj, kept);
    run(&p, &mut prj, "machining_strategy", json!({ "tab_width": 0 })).unwrap();
    assert_eq!(tabs(&mut prj), 0);
}

#[test]
fn all_programs_are_exported_as_they_are_handed_off() {
    let p = Plugins::new(Vec::<String>::new());
    let prj = demo_project();
    let zip = |prj: &Project, args: Value| (p.exporter("cnc_programs").unwrap().run)(prj, &Analysis::build(prj), &Args(args.as_object().unwrap())).map(|out| out.into_bytes());
    let made: Vec<(String, Vec<u8>)> = handoff::programs(&prj, 0).unwrap().into_iter().map(|p| (p.name, p.content.into_bytes())).collect();
    for args in [json!({}), json!({ "enclosure": "+CAB1" })] {
        assert_eq!(openecraft_core::zip::read_zip(&zip(&prj, args).unwrap()).unwrap(), made);
    }
    assert!(zip(&prj, json!({ "enclosure": "+NONE" })).is_err());
    assert!(zip(&Project::default(), json!({})).is_err(), "no empty file");
}

/// F26.1: a program of a selected face holds only that face, one of selected items only their holes and cutouts.
#[test]
fn a_selection_of_faces_or_items_is_exported() {
    let p = Plugins::new(Vec::<String>::new());
    let prj = demo_project();
    let zip = |name: &str, args: Value| {
        let out = (p.exporter(name).unwrap().run)(&prj, &Analysis::build(&prj), &Args(args.as_object().unwrap())).map(|out| out.into_bytes())?;
        openecraft_core::zip::read_zip(&out)
    };
    let all: Vec<(String, Vec<u8>)> = zip("cnc_programs", json!({})).unwrap();
    let plate = handoff::programs(&prj, 0).unwrap().into_iter().find(|x| x.name == "CAB1_plate.nc").unwrap();
    for args in [json!({ "faces": "plate" }), json!({ "enclosure": "+CAB1", "faces": " Plate, " })] {
        assert_eq!(zip("cnc_programs", args).unwrap(), [(plate.name.clone(), plate.content.clone().into_bytes())]);
    }
    assert!(all.len() > 1);
    // One rail: its holes alone, in the program of the same name.
    let rail = prj.layout.enclosures[0].items.iter().find(|i| i.kind == panel::ItemKind::Rail && i.face == Face::Plate).unwrap();
    let made = zip("cnc_programs", json!({ "items": rail.id.to_string() })).unwrap();
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].0, "CAB1_plate.nc");
    assert!(made[0].1.len() < plate.content.len());
    let holes = production::item_holes(rail, &prj).len();
    let csv = zip("nc_zip", json!({ "items": rail.id.to_string(), "files": "csv" })).unwrap();
    assert_eq!(csv.len(), 1);
    assert_eq!(String::from_utf8(csv[0].1.clone()).unwrap().lines().count(), holes + 1);
    assert_eq!(zip("nc_zip", json!({ "faces": "plate" })).unwrap().len(), 1);
    // Nothing unknown is passed over, and there is no empty file.
    for bad in [json!({ "faces": "plate,lid" }), json!({ "items": "-NONE99" }), json!({ "faces": "," }), json!({ "items": "," }), json!({ "faces": "door", "items": rail.id.to_string() })] {
        for name in ["cnc_programs", "nc_zip"] {
            assert!(zip(name, bad.clone()).is_err(), "{name} {bad}");
        }
    }
}

/// F26.1: the preset of the surfaces and the side the holes are counted from are settings of the strategy.
#[test]
fn surfaces_and_sides_are_settings_of_the_strategy() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let s = run(&p, &mut prj, "machining_strategy", json!({})).unwrap();
    assert_eq!((&s["by_hand"], &s["horizontal_from"], &s["vertical_from"]), (&json!([]), &json!("even"), &json!("even")));
    let s = run(&p, &mut prj, "machining_strategy", json!({ "by_hand": "door, mounting_plate", "horizontal_from": "right", "vertical_from": "top" })).unwrap();
    assert_eq!((&s["by_hand"], &s["horizontal_from"], &s["vertical_from"]), (&json!(["mounting_plate", "door"]), &json!("right"), &json!("top")));
    let kept = prj.clone();
    for bad in [json!({ "by_hand": "door,lid" }), json!({ "horizontal_from": "top" }), json!({ "vertical_from": "left" })] {
        assert!(run(&p, &mut prj, "machining_strategy", bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(prj, kept);
    // An item follows its surface until it has a switch of its own.
    let id = prj.layout.enclosures[0].items.iter().find(|i| i.kind == panel::ItemKind::Rail && i.face == Face::Plate).unwrap().id;
    let mut set = |args: Value| {
        let mut all = json!({ "enclosure": "+CAB1", "id": id });
        all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        let v = run(&p, &mut prj, "set_panel_item", all).unwrap();
        (v["machining"].clone(), v["machining_preset"].clone())
    };
    assert_eq!(set(json!({ "machining": true })), (json!(true), json!(false)));
    assert_eq!(set(json!({ "machining_preset": true })), (json!(false), json!(true)));
    run(&p, &mut prj, "machining_strategy", json!({ "by_hand": "" })).unwrap();
    assert!(prj.layout.manufacturing.strategy.by_hand.is_empty());
}

/// Without its changes a built-in machine is still there, also for the faces it makes.
#[test]
fn a_changed_built_in_machine_in_use_goes_back() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let id = prj.layout.manufacturing.sheet_machine.clone();
    let before = machines::get(&prj, &id).unwrap();
    run(&p, &mut prj, "set_cnc_machine", json!({ "id": id, "feed": 900 })).unwrap();
    run(&p, &mut prj, "set_cnc_machine", json!({ "id": id, "remove": true })).unwrap();
    assert_eq!(machines::get(&prj, &id).unwrap(), before);
    // One only the project has stays while a face is made on it.
    run(&p, &mut prj, "set_cnc_machine", json!({ "id": "own_mill", "tools": "F6 T1" })).unwrap();
    run(&p, &mut prj, "machining_strategy", json!({ "face": "door", "machine": "own_mill" })).unwrap();
    assert!(run(&p, &mut prj, "set_cnc_machine", json!({ "id": "own_mill", "remove": true })).unwrap_err().contains("in use"));
}

#[test]
fn the_holding_tabs_are_cut_by_a_second_program() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let plate = || json!({ "enclosure": "+CAB1", "face": "plate" });
    run(&p, &mut prj, "place_cutout", json!({ "enclosure": "+CAB1", "x": 400, "y": 700, "width": 150, "height": 120 })).unwrap();
    let second = |prj: &mut Project| run(&p, prj, "cnc_program", json!({ "enclosure": "+CAB1", "face": "plate", "rework": true }));
    assert!(second(&mut prj).unwrap_err().contains("no holding tabs"));
    run(&p, &mut prj, "machining_strategy", json!({ "tab_width": 2 })).unwrap();
    let made = second(&mut prj).unwrap();
    assert_eq!((&made["file"], &made["face"], &made["operations"], &made["rework"]), (&json!("CAB1_plate_rework.nc"), &json!("plate"), &json!(1), &json!(true)));
    assert!(made["warning"].as_str().unwrap().contains("comes loose") && made["content"].as_str().unwrap().contains("M0 (REWORK"), "{made}");
    assert!(run(&p, &mut prj, "cnc_program", plate()).unwrap().get("warning").is_none());

    // The hand-off has it only when the strategy asks for it, and the other programs stay as they are.
    let list = |prj: &Project| handoff::programs(prj, 0).unwrap();
    let before = list(&prj);
    let kept = prj.clone();
    for bad in ["", "a/b", "{sheet}"] {
        assert!(run(&p, &mut prj, "machining_strategy", json!({ "rework": true, "rework_suffix": bad })).is_err(), "{bad}");
    }
    assert_eq!(prj, kept);
    let s = run(&p, &mut prj, "machining_strategy", json!({ "rework": true, "rework_suffix": "_TABS" })).unwrap();
    assert_eq!((&s["rework"], &s["rework_suffix"]), (&json!(true), &json!("_TABS")));
    let after = list(&prj);
    assert_eq!(after.iter().filter(|x| !x.rework).cloned().collect::<Vec<_>>(), before);
    assert_eq!(after.iter().filter(|x| x.rework).map(|x| x.name.as_str()).collect::<Vec<_>>(), ["CAB1_plate_TABS.nc"]);
    assert_eq!(after[1].content, second(&mut prj).unwrap()["content"].as_str().unwrap());

    // The report has a row of its own for it, the package its warning, and a job finds a change of both programs.
    let rows = (p.report("cnc_operations").unwrap().run)(&prj, &Analysis::build(&prj)).unwrap().rows;
    assert_eq!(rows.len(), after.len());
    assert!(rows[1][1].contains("holding tabs") && rows[1][3] == "1" && rows[1][4] == "1", "{:?}", rows[1]);
    let package = run(&p, &mut prj, "manufacturing_handoff", json!({ "enclosure": "+CAB1", "date": "2026-12-31" })).unwrap();
    assert!(package["programs"][1]["warning"].is_string() && package["programs"][0].get("warning").is_none());
    assert!(handoff::changed(&prj).is_empty());
    run(&p, &mut prj, "machining_strategy", json!({ "tab_width": 3 })).unwrap();
    let changed: Vec<String> = handoff::changed(&prj).into_iter().map(|(_, file)| file).collect();
    assert_eq!(changed, ["CAB1_plate.nc", "CAB1_plate_TABS.nc"]);

    // A template that does not stop the machine gets none: it is refused, and the plan and the hand-off name it.
    let template = openecraft_core::manufacturing::template::EXAMPLE.replace("M0 (REWORK", "(REWORK");
    run(&p, &mut prj, "set_cnc_machine", json!({ "id": "drill_mill_iso", "dialect": "template", "template": template })).unwrap();
    assert!(second(&mut prj).unwrap_err().contains("[rework]"));
    let list = list(&prj);
    assert!(list.iter().all(|x| !x.rework) && list[0].problems.iter().any(|t| t.contains("[rework]")), "{:?}", list[0].problems);
}

#[test]
fn an_item_switched_off_is_left_out_of_the_program() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let args = json!({ "enclosure": "+CAB1", "face": "plate" });
    let before = run(&p, &mut prj, "cnc_program", args.clone()).unwrap();
    assert_eq!(before["left_out"], json!([]));
    let id = prj.layout.enclosures.iter().find(|e| e.name == "+CAB1").unwrap().items.iter().find(|i| i.kind == panel::ItemKind::Rail).unwrap().id;
    let item = run(&p, &mut prj, "set_panel_item", json!({ "enclosure": "+CAB1", "id": id, "machining": false })).unwrap();
    assert_eq!(item["machining"], false);
    let after = run(&p, &mut prj, "cnc_program", args).unwrap();
    assert!(after["operations"].as_u64() < before["operations"].as_u64());
    assert_eq!(after["left_out"].as_array().unwrap().len(), 1);
}

#[test]
fn a_second_wire_list_holds_only_what_is_new() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let export = |prj: &Project, name: &str, args: Value| {
        let args = args.as_object().cloned().unwrap_or_default();
        (p.exporter(name).unwrap().run)(prj, &openecraft_analysis::checked_analysis(prj), &Args(&args)).map(|x| x.text().unwrap())
    };
    assert!(run(&p, &mut prj, "mark_wires_exported", json!({ "source": "all" })).unwrap_err().contains("no ID"));
    prj.info.id = "0190a8b4-7c1e-7d2a-9f00-123456789abc".into();
    let all = export(&prj, "harness_processing", json!({ "source": "all" })).unwrap();
    assert_eq!(export(&prj, "harness_processing", json!({ "source": "all", "scope": "new" })).unwrap(), all, "nothing was exported yet");
    // The harness first, then the rest.
    let harness = run(&p, &mut prj, "mark_wires_exported", json!({ "source": "harness", "date": "2026-12-27" })).unwrap()["marked"].as_u64().unwrap();
    let rest = export(&prj, "harness_processing", json!({ "source": "all", "scope": "new" })).unwrap();
    assert_eq!(rest.lines().count() + harness as usize, all.lines().count());
    run(&p, &mut prj, "mark_wires_exported", json!({ "source": "all", "date": "2026-12-28" })).unwrap();
    for name in ["harness_processing", "wire_komax", "wire_schleuniger", "wire_rittal"] {
        assert!(export(&prj, name, json!({ "source": "all", "scope": "new" })).unwrap_err().contains("exported already"), "{name}");
    }
    assert!(export(&prj, "harness_processing", json!({ "scope": "some" })).is_err());
    let status = run(&p, &mut prj, "wire_export_status", json!({})).unwrap();
    assert_eq!((&status["new"], &status["changed"], &status["removals"]), (&json!(0), &json!(0), &json!([])));
    assert_eq!(export(&prj, "wire_removals", json!({})).unwrap().lines().count(), 1);
}
