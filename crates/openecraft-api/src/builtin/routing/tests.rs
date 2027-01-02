use super::*;
use crate::builtin::testing::*;

fn demo() -> Session {
    let mut s = demo_session();
    s.project_mut().unwrap().info.name = "Demo".into();
    s
}

#[test]
fn project_cable_parts_are_listed_once_with_local_metadata() {
    let mut s=demo();
    let number="GEN.CBL-4G1.5";
    let prj=s.project_mut().unwrap();
    let part=prj.parts.iter_mut().find(|p|p.number==number).unwrap();
    part.group="Cables".into();part.description="Edited project cable".into();part.tech_data="Outer diameter: 6.3 mm".into();
    prj.parts.push(openecraft_core::parts::Part {number:"PROJECT.CABLE".into(),group:"Cables".into(),..Default::default()});
    let before=serde_json::to_value(s.project().unwrap()).unwrap();
    let choices=run(&mut s,"list_cable_parts",json!({})).unwrap();
    let rows=choices.as_array().unwrap();
    let matches:Vec<_>=rows.iter().filter(|p|p["number"]==number).collect();
    assert_eq!(matches.len(),1);
    assert_eq!(matches[0]["description"],"Edited project cable");
    assert!((matches[0]["diameter_mm"].as_f64().unwrap()-6.3).abs()<0.00001);
    assert!(rows.iter().any(|p|p["number"]=="PROJECT.CABLE"));
    assert_eq!(serde_json::to_value(s.project().unwrap()).unwrap(),before);
}

#[test]
fn catalog_cable_geometry_is_applied_through_the_shared_registry() {
    let mut s=demo();
    s.project_mut().unwrap().parts.push(openecraft_core::parts::Part {number:"DECLARED".into(),group:"Cables".into(),type_number:"Test cable".into(),
        tech_data:"Cores: BN BU\nCross-section: 0.75 mm²\nOuter diameter: 6.3 mm".into(),..Default::default()});
    s.project_mut().unwrap().parts.push(openecraft_core::parts::Part {number:"RELAY".into(),group:"Relays".into(),..Default::default()});
    let old=s.project().unwrap().cable("-W1").unwrap().part.clone();
    s.project_mut().unwrap().pages[0].symbols.push(openecraft_core::model::SymbolInst {id:999_999,sym:"coil".into(),tag:"-W1".into(),
        values:std::collections::BTreeMap::from([("function.part_number".into(),old)]).into(),..Default::default()});
    let result=run(&mut s,"apply_cable_part",json!({"cable":"-W1","part":"DECLARED"})).unwrap();
    assert_eq!((result["part"].as_str(),result["cores"].as_str()),(Some("DECLARED"),Some("BN BU")));
    assert!((result["diameter_mm"].as_f64().unwrap()-6.3).abs()<0.00001);
    assert_eq!(s.project().unwrap().cable("-W1").unwrap().diameter,6.3);
    let selected=s.project().unwrap().pages[0].symbols.last().unwrap().selected_part_number(s.project().unwrap());
    assert_eq!(selected,Some("DECLARED"));
    let before=serde_json::to_value(s.project().unwrap()).unwrap();
    assert!(run(&mut s,"apply_cable_part",json!({"cable":"-W1","part":"MISSING"})).unwrap_err().contains("No part"));
    assert!(run(&mut s,"apply_cable_part",json!({"cable":"-W1","part":"RELAY"})).unwrap_err().contains("not a cable"));
    assert!(run(&mut s,"apply_cable_part",json!({"cable":"-W99","part":"DECLARED"})).unwrap_err().contains("No cable"));
    assert_eq!(serde_json::to_value(s.project().unwrap()).unwrap(),before);
    run(&mut s,"apply_cable_part",json!({"cable":"-W1","part":"GEN.CBL-4G1.5"})).unwrap();
    assert_eq!(s.project().unwrap().cable("-W1").unwrap().diameter,0.);
}

#[test]
fn rules_paths_and_reservations() {
    let mut s = demo();
    let r = run(&mut s, "routing_rules", json!({ "grid": 20, "segregation": 150, "wires_3d": true })).unwrap();
    assert_eq!((r["grid"].as_f64(), r["segregation"].as_f64(), r["wires_3d"].as_bool()), (Some(20.0), Some(150.0), Some(true)));
    let r = run(&mut s, "routing_rules", json!({ "jumpers_in_ducts": true })).unwrap();
    assert_eq!((r["jumpers_in_ducts"].as_bool(), r["wires_3d"].as_bool()), (Some(true), Some(true)));
    let p = run(&mut s, "add_routing_path", json!({ "enclosure": "+CAB1", "points": [[300, 50], [300, 700]], "kind": "cables", "classes": "signal, control", "width": 40 })).unwrap();
    assert_eq!((p["kind"].as_str(), p["points"][0][2].as_f64()), (Some("Cables"), Some(70.0)));
    assert!(run(&mut s, "add_routing_path", json!({ "enclosure": "+CAB1", "points": [[1, 1]] })).unwrap_err().contains("2 points"));
    assert!(run(&mut s, "add_routing_path", json!({ "enclosure": "+CAB1", "points": [[1, 1], [2, 2]], "classes": "mains" })).unwrap_err().contains("Unknown class"));
    let res = run(&mut s, "add_routing_reservation", json!({ "enclosure": "+CAB1", "x": 300, "y": 600, "w": 200, "h": 100, "mode": "power" })).unwrap();
    assert_eq!(res["mode"]["For"], "Power");
    let list = run(&mut s, "list_routing", json!({})).unwrap();
    assert!(list["paths"].as_array().unwrap().iter().any(|x| x["id"] == p["id"]));
    let id = res["id"].as_u64().unwrap();
    run(&mut s, "remove_routing_object", json!({ "enclosure": "+CAB1", "id": id })).unwrap();
    assert!(run(&mut s, "remove_routing_object", json!({ "enclosure": "+CAB1", "id": id })).unwrap_err().contains("No routing path"));
}

#[test]
fn ways_are_closed_and_preferred_and_paths_lie_on_the_door() {
    let mut s = demo();
    let added = run(&mut s, "add_routing_path", json!({ "enclosure": "+CAB1", "face": "door", "points": [[100, 200], [100, 400]], "height": 20 })).unwrap();
    let id = added["id"].as_u64().unwrap();
    let depth = s.project().unwrap().layout.enclosures[0].depth;
    assert_eq!(added["points"], json!([[100.0, 200.0, depth - 20.0], [100.0, 400.0, depth - 20.0]]));
    // The height given on the door again, the corners kept.
    let set = run(&mut s, "edit_routing_path", json!({ "enclosure": "+CAB1", "id": id, "face": "door", "height": 30, "preferred": true })).unwrap();
    assert_eq!((set["points"][1].clone(), set["preferred"].as_bool()), (json!([100.0, 400.0, depth - 30.0]), Some(true)));
    assert!(run(&mut s, "add_routing_path", json!({ "enclosure": "+CAB1", "face": "nowhere", "points": [[1, 1], [2, 2]] })).unwrap_err().contains("Unknown face"));
    let list = run(&mut s, "list_routing", json!({})).unwrap();
    assert_eq!(list["paths"][0]["preferred"], true);
    let item = |s: &Session, duct: bool| s.project().unwrap().layout.enclosures[0].items.iter().find(|i| (i.kind == panel::ItemKind::Duct) == duct).unwrap().id;
    let (duct, other) = (item(&s, true), item(&s, false));
    let r = run(&mut s, "set_panel_item", json!({ "enclosure": "+CAB1", "id": duct, "closed": true, "preferred": true })).unwrap();
    assert_eq!((r["closed"].as_bool(), r["preferred"].as_bool()), (Some(true), Some(true)));
    let r = run(&mut s, "set_panel_item", json!({ "enclosure": "+CAB1", "id": duct, "closed": false })).unwrap();
    assert_eq!((r["closed"].as_bool(), r["preferred"].as_bool()), (Some(false), Some(true)));
    assert!(run(&mut s, "set_panel_item", json!({ "enclosure": "+CAB1", "id": other, "closed": true })).unwrap_err().contains("cable duct"));
}

#[test]
fn routing_list_freezing_and_shields() {
    let mut s = demo();
    let list = run(&mut s, "list_routing", json!({ "kind": "cable" })).unwrap();
    let items = list["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!((items[0]["key"].as_str(), items[0]["class"].as_str()), (Some("-W1"), Some("power")));
    assert!(items[0]["cut_mm"].as_f64().unwrap() >= items[0]["length_mm"].as_f64().unwrap());
    let all = run(&mut s, "list_routing", json!({})).unwrap();
    assert!(!all["bundles"].as_array().unwrap().is_empty());
    let f = run(&mut s, "freeze_routes", json!({ "keys": "-W1" })).unwrap();
    assert_eq!((f["frozen"].as_u64(), f["total"].as_u64()), (Some(1), Some(1)));
    assert!(run(&mut s, "freeze_routes", json!({ "keys": "-W99" })).unwrap_err().contains("No routed item"));
    let list = run(&mut s, "list_routing", json!({ "kind": "cable" })).unwrap();
    assert_eq!(list["items"][0]["status"], "frozen");
    let r = run(&mut s, "freeze_routes", json!({ "release": true })).unwrap();
    assert_eq!(r["released"], 1);
    let c = run(&mut s, "set_cable_shield", json!({ "cable": "-W1", "shielded": true, "ends": "first", "diameter": 11.5 })).unwrap();
    assert_eq!((c["shielded"].as_bool(), c["ends"].as_str(), c["diameter_mm"].as_f64()), (Some(true), Some("first"), Some(11.5)));
    let list = run(&mut s, "list_routing", json!({})).unwrap();
    let shield = &list["shields"][0];
    assert_eq!(shield["cable"], "-W1");
    assert_eq!(shield["ends"][1]["termination"], "not connected");
    assert!(run(&mut s, "set_cable_shield", json!({ "cable": "-W1", "ends": "middle" })).unwrap_err().contains("Unknown shield ends"));
}

#[test]
fn laying_and_installation_zones() {
    let mut s = demo();
    let r = run(&mut s, "routing_rules", json!({ "laying": "wall", "slot_depth": 40 })).unwrap();
    assert_eq!((r["laying"].as_str(), r["slot_depth"].as_f64(), r["floor_depth"].as_f64()), (Some("Wall"), Some(40.0), Some(60.0)));
    assert!(run(&mut s, "routing_rules", json!({ "laying": "air" })).unwrap_err().contains("air"));
    // One cable in the floor, back to the default.
    let l = run(&mut s, "set_laying", json!({ "item": "-W1", "laying": "floor" })).unwrap();
    assert_eq!((l["default"].as_str(), l["items"]["-W1"].as_str()), (Some("wall"), Some("floor")));
    let l = run(&mut s, "set_laying", json!({ "item": "-W1", "laying": "default" })).unwrap();
    assert_eq!(l["items"], json!({}));
    // The zones of DIN 18015-3; the middle one switched on, a zone of its own, reset.
    let z = run(&mut s, "installation_zones", json!({})).unwrap();
    let names: Vec<&str> = z.as_array().unwrap().iter().map(|z| z["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["ZW-o", "ZW-m", "ZW-u", "ZS-t", "ZS-f", "ZS-e", "ZD-r", "ZF"]);
    let z = run(&mut s, "installation_zones", json!({ "name": "zw-m", "on": true })).unwrap();
    assert_eq!(z[1]["on"], true);
    let z = run(&mut s, "installation_zones", json!({ "name": "ZX", "kind": "above_floor", "from": 600, "to": 800 })).unwrap();
    assert_eq!((z[8]["kind"].as_str(), z[8]["to"].as_f64()), (Some("above_floor"), Some(800.0)));
    assert!(run(&mut s, "installation_zones", json!({ "name": "ZX", "from": 900 })).unwrap_err().contains("ZX"));
    let z = run(&mut s, "installation_zones", json!({ "reset": true })).unwrap();
    assert_eq!((z.as_array().unwrap().len(), z[1]["on"].as_bool()), (8, Some(false)));
}

#[test]
fn failed_search_reuse_is_optional_preserved_and_can_be_disabled() {
    let mut s=demo();assert!(!s.project().unwrap().layout.routing.reuse_failed_searches);
    let on=run(&mut s,"routing_rules",json!({"reuse_failed_searches":true})).unwrap();
    assert_eq!(on["reuse_failed_searches"],true);
    run(&mut s,"routing_rules",json!({"grid":20})).unwrap();
    assert!(s.project().unwrap().layout.routing.reuse_failed_searches);
    run(&mut s,"routing_rules",json!({"reuse_failed_searches":false})).unwrap();
    assert!(!s.project().unwrap().layout.routing.reuse_failed_searches);
}

#[test]
fn cables_are_added_changed_listed_and_keep_their_wires_with_a_part() {
    let mut s = new_session();
    let added = run(&mut s, "add_cable", json!({ "tag": "-W5", "length": 15, "description": "Pump P1" })).unwrap();
    assert_eq!((added["cable"].as_str(), added["length_m"].as_f64(), added["wires"].as_u64()), (Some("-W5"), Some(15.0), Some(0)));
    assert!(run(&mut s, "add_cable", json!({ "tag": "-W5" })).unwrap_err().contains("already exists"));
    let next = run(&mut s, "add_cable", json!({ "part": "GEN.CBL-4G1.5" })).unwrap();
    assert_eq!(next["part"], "GEN.CBL-4G1.5");
    assert_ne!(next["cable"], "-W5");
    assert!(run(&mut s, "add_cable", json!({ "part": "NOPE" })).is_err());
    assert_eq!(s.project().unwrap().cables.len(), 2, "a failed command adds nothing");

    // A cable definition numbers the cores; the part names them, the wires follow.
    for x in [40, 48, 56, 64] {
        run(&mut s, "add_wire", json!({ "page": "1", "points": [[x, 40], [x, 120]] })).unwrap();
    }
    run(&mut s, "add_cable_definition", json!({ "page": "1", "points": [[32, 80], [72, 80]], "cable": "-W9" })).unwrap();
    run(&mut s, "apply_cable_part", json!({ "cable": "-W9", "part": "GEN.CBL-4G1.5" })).unwrap();
    let prj = s.project().unwrap();
    let cores: Vec<&str> = prj.pages[0].wires.iter().filter(|w| w.cable == "-W9").map(|w| w.core.as_str()).collect();
    assert_eq!(cores.join(" "), prj.cable("-W9").unwrap().cores);

    let set = run(&mut s, "set_cable", json!({ "cable": "-W9", "cores": "1 2 3 GNYE", "length": 7.5, "cross_section": "2.5 mm²" })).unwrap();
    assert_eq!((set["length_m"].as_f64(), set["cross_section"].as_str(), set["wires"].as_u64()), (Some(7.5), Some("2.5 mm²"), Some(4)));
    let prj = s.project().unwrap();
    let cores: Vec<&str> = prj.pages[0].wires.iter().filter(|w| w.cable == "-W9").map(|w| w.core.as_str()).collect();
    assert_eq!(cores, ["1", "2", "3", "GNYE"]);
    assert!(run(&mut s, "set_cable", json!({ "cable": "-W99" })).is_err());
    assert!(run(&mut s, "set_cable", json!({ "cable": "-W9", "length": -1 })).is_err());
    let list = run(&mut s, "list_cables", json!({})).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 3);
}

#[test]
fn the_routing_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::Chain;
    let mut c = Chain::new(demo().project().unwrap().clone());
    c.step("routing_rules", json!({ "grid": 20, "segregation": 150, "wires_3d": true }));
    c.step("set_laying", json!({ "item": "-W1", "laying": "floor" }));
    c.step("installation_zones", json!({ "name": "ZX", "kind": "above_floor", "from": 600, "to": 800 }));
    c.step("add_routing_path", json!({ "enclosure": "+CAB1", "points": [[300, 50], [300, 700]], "kind": "cables", "classes": "signal, control", "width": 40 }));
    let id = c.prj.layout.enclosures[0].paths[0].id;
    c.step("edit_routing_path", json!({ "enclosure": "+CAB1", "id": id, "closed": true, "width": 60, "preferred": true }));
    let duct = c.prj.layout.enclosures[0].items.iter().find(|i| i.kind == panel::ItemKind::Duct).unwrap().id;
    c.step("set_panel_item", json!({ "enclosure": "+CAB1", "id": duct, "closed": true, "preferred": true }));
    c.step("add_routing_reservation", json!({ "enclosure": "+CAB1", "x": 300, "y": 600, "w": 200, "h": 100, "mode": "power" }));
    let id = c.prepare("list_routing", json!({}))["paths"][0]["id"].as_u64().unwrap();
    c.step("remove_routing_object", json!({ "enclosure": "+CAB1", "id": id }));
    let an = Analysis::build(&c.prj);
    let wire = an.wiring.iter().find(|w| w.cable.is_empty()).map(routing3d::wire_key).unwrap();
    let ducts: Vec<String> = c.prj.layout.enclosures[0].items.iter().filter(|i| i.kind == openecraft_core::panel::ItemKind::Duct).map(|i| i.id.to_string()).collect();
    c.step("add_route_rule", json!({ "wire": wire, "through": ducts[0] }));
    c.step("add_route_rule", json!({ "wire": wire, "avoid": ducts[1], "position": 1 }));
    let id = c.prepare("list_route_rules", json!({}))["rules"][0]["id"].as_u64().unwrap();
    c.step("edit_route_rule", json!({ "id": id, "through": ducts[1], "avoid": ducts[2] }));
    c.step("move_route_rule", json!({ "id": id, "position": 2 }));
    c.step("remove_route_rule", json!({ "id": id }));
    c.step("add_door_crossing", json!({ "enclosure": "+CAB1", "y": 300, "kind": "wires" }));
    let id = c.prepare("list_door_crossings", json!({}))["crossings"][0]["id"].as_u64().unwrap();
    c.step("edit_door_crossing", json!({ "enclosure": "+CAB1", "id": id, "y": 400, "length": 250 }));
    c.step("remove_door_crossing", json!({ "enclosure": "+CAB1", "id": id }));
    c.step("freeze_routes", json!({ "keys": "-W1" }));
    c.step("add_control_point", json!({ "key": "-W1", "enclosure": "+CAB1", "x": 200, "y": 200, "z": 50 }));
    c.step("move_control_point", json!({ "key": "-W1", "index": 1, "enclosure": "+CAB1", "x": 250, "y": 220, "z": 50 }));
    c.step("add_control_point", json!({ "key": "-W1", "enclosure": "+CAB1", "face": "plate", "x": 300, "y": 690 }));
    c.step("move_control_point", json!({ "key": "-W1", "index": 2, "enclosure": "+CAB1", "face": "plate", "x": 280, "y": 690 }));
    c.step("set_route_slant", json!({ "key": "-W1", "index": 2 }));
    c.step("remove_control_point", json!({ "key": "-W1" }));
    c.step("lay_route", json!({ "key": "-Q1:2|-K1:1", "points": [{ "x": 300, "y": 460 }] }));
    c.step("remove_control_point", json!({ "key": "-Q1:2|-K1:1" }));
    c.step("stack_route", json!({ "key": "-Q1:2|-K1:1", "place": "bottom" }));
    c.step("stack_route", json!({ "key": "-Q1:2|-K1:1", "place": "automatic" }));
    c.step("follow_route", json!({ "key": "-Q1:4|-K1:3", "leader": "-Q1:2|-K1:1" }));
    c.step("strip_cable", json!({ "key": "-W1", "end": 1, "point": { "x": 115, "y": 712.5, "z": 37.5 } }));
    c.step("remove_control_point", json!({ "key": "-Q1:4|-K1:3" }));
    c.step("set_cable_shield", json!({ "cable": "-W1", "shielded": true, "ends": "first", "diameter": 11.5 }));
    c.step("add_cable", json!({ "tag": "-W5", "length": 15, "description": "Pump P1" }));
    c.step("set_cable", json!({ "cable": "-W5", "length": 7.5 }));
    c.step("apply_cable_part", json!({ "cable": "-W5", "part": "GEN.CBL-4G1.5" }));
    c.step("move_cable_core", json!({ "cable": "-W1", "core": "GNYE", "before": "BN" }));
    let key = c.prepare("list_connections", json!({}))[0]["key"].clone();
    c.step("assign_core", json!({ "cable": "-W1", "core": "BN", "connection": key }));
    c.step("set_core_spare", json!({ "cable": "-W1", "core": "GNYE", "spare": true }));
    c.step("add_shield", json!({ "cable": "-W1", "extent": "group", "cores": "BN GNYE" }));
    let shield = c.prepare("list_cable_cores", json!({ "cable": "-W1" }))["shields"][0]["id"].clone();
    c.step("remove_shield", json!({ "cable": "-W1", "shield": shield }));
    let page = c.prj.pages[1].name.clone();
    let point = c.prepare("place_symbol", json!({ "page": page, "symbol": "cable_shield", "x": 20, "y": 20 }))["id"].clone();
    c.step("set_shield_point", json!({ "id": point, "cable": "-W1" }));
    let across = across_cable(&c.prj);
    let line = c.prepare("add_cable_definition", across.clone())["id"].clone();
    c.step("show_shield", json!({ "page": across["page"], "id": line, "name": "S1" }));
    c.step("set_core_values", json!({ "cable": "-W1", "core": "BN", "color": "VT" }));
    c.step("set_core_pairs", json!({ "cable": "-W1", "size": 2 }));
    c.step("select_line", json!({ "cable": "-W5", "parts": "GEN.CBL-5G2.5" }));
    let bare = c.prepare("list_connections", json!({})).as_array().unwrap().iter().find(|x| x["cable"] == "" && x["from"]["symbol"] != x["to"]["symbol"]).unwrap()["key"].clone();
    c.step("generate_lines", json!({ "connections": bare }));
    let made = c.prepare("list_cables", json!({})).as_array().unwrap().iter().find(|x| x["generated"] == true).unwrap()["cable"].clone();
    c.step("keep_generated_cables", json!({ "cables": made }));
    let bare = c.prepare("list_connections", json!({})).as_array().unwrap().iter().find(|x| x["cable"] == "" && x["from"]["symbol"] != x["to"]["symbol"]).unwrap()["key"].clone();
    c.step("generate_lines", json!({ "connections": bare }));
    c.step("delete_generated_cables", json!({}));
    c.step("cable_length_unit", json!({ "unit": "ft" }));
    c.step("assign_core", json!({ "cable": "-W1", "core": "BK" }));
    c.step("reassign_cores", json!({ "cable": "-W1" }));
    c.step("cable_selection", json!({ "list": [{ "part": "GEN.CBL-5G2.5", "max_voltage": 500 }, "GEN.CBL-NYY-12X2.5"], "spares": 1 }));
    c.step("cable_end_rules", json!({ "rules": [{ "by": "letters", "letters": "M", "end": "source" }] }));
    c.step("select_cable_parts", json!({ "manual": true }));
    c.step("delete_cable", json!({ "cable": "-W5" }));
    c.step("number_cables", json!({ "start": 10 }));
    c.step("standard_cable", json!({ "part": "GEN.CBL-5G2.5" }));

    c.prj = coils_out_of_order().0;
    c.step("wiring_rules", json!({ "rules": [{ "shape": "star", "first": "-K2" }] }));
    c.step("order_wiring", json!({}));
    c.covers(CTX_COMMANDS);
}

#[test]
fn a_cable_command_adds_the_missing_glands_inside_its_typed_step() {
    use crate::builtin::step_testing::Chain;
    let mut c = Chain::new(demo().project().unwrap().clone());
    // An old file: glands added automatically, but the cable's gland is missing.
    c.prj.layout.auto_glands = true;
    c.prj.layout.enclosures.iter_mut().for_each(|e| e.items.retain(|i| !i.part.starts_with("GEN.GLAND")));
    c.step("set_cable", json!({ "cable": "-W1", "length": 9 }));
    assert!(c.prj.layout.enclosures.iter().flat_map(|e| &e.items).any(|i| i.part.starts_with("GEN.GLAND")), "the gland follows");
}

#[test]
fn cable_cores_are_moved_and_wires_keep_them() {
    let mut s = demo();
    let wires = |s: &Session| s.project().unwrap().pages.iter().flat_map(|pg| &pg.wires).filter(|w| w.cable == "-W1").map(|w| (w.id, w.core.clone())).collect::<Vec<_>>();
    let before = wires(&s);
    let cores = s.project().unwrap().cable("-W1").unwrap().core_list();
    let last = cores.last().unwrap().clone();
    let out = run(&mut s, "move_cable_core", json!({ "cable": "-W1", "core": last, "before": cores[0] })).unwrap();
    let mut moved = cores.clone();
    moved.rotate_right(1);
    assert_eq!(out["cores"], moved.join(" "));
    let out = run(&mut s, "move_cable_core", json!({ "cable": "-W1", "core": last })).unwrap();
    assert_eq!(out["cores"], cores.join(" "));
    assert_eq!(wires(&s), before, "wires keep their cores");
    assert_eq!(run(&mut s, "move_cable_core", json!({ "cable": "-W1", "core": "RD" })).unwrap_err(), "No core RD on cable -W1");
    assert_eq!(run(&mut s, "move_cable_core", json!({ "cable": "-W9", "core": "1" })).unwrap_err(), "No cable -W9");
}

/// Two different connection keys of the demo, as `list_connections` gives them.
fn two_keys(s: &mut Session) -> (String, String) {
    let all = run(s, "list_connections", json!({})).unwrap();
    let mut keys: Vec<String> = all.as_array().unwrap().iter().map(|c| c["key"].as_str().unwrap().to_string()).collect();
    keys.sort();
    keys.dedup();
    (keys[0].clone(), keys[1].clone())
}

#[test]
fn cable_cores_carry_connections_and_shields_through_a_reload() {
    let mut s = demo();
    let (k1, k2) = two_keys(&mut s);
    let cores = s.project().unwrap().cable("-W1").unwrap().core_list();
    let (c0, c1, c2) = (cores[0].as_str(), cores[1].as_str(), cores[2].as_str());
    let r = run(&mut s, "assign_core", json!({ "cable": "-W1", "core": c0, "connection": k1 })).unwrap();
    assert_eq!(r["connection"], json!(k1));
    run(&mut s, "assign_core", json!({ "cable": "-W1", "core": c1, "connection": k2 })).unwrap();
    let before = s.project().unwrap().cable("-W1").unwrap().clone();
    assert!(run(&mut s, "assign_core", json!({ "cable": "-W1", "core": c2, "connection": k1 })).unwrap_err().contains("already carried"));
    assert!(run(&mut s, "assign_core", json!({ "cable": "-W1", "core": c2, "connection": "999:0-998:0" })).unwrap_err().contains("No connection"));
    assert!(run(&mut s, "assign_core", json!({ "cable": "-W1", "core": "XX" })).unwrap_err().contains("No core"));
    assert_eq!(s.project().unwrap().cable("-W1").unwrap(), &before);
    run(&mut s, "set_core_spare", json!({ "cable": "-W1", "core": c2, "spare": true })).unwrap();
    let shield = run(&mut s, "add_shield", json!({ "cable": "-W1", "extent": "group", "cores": format!("{c0} {c1}"), "name": "S1" })).unwrap();
    assert!(run(&mut s, "add_shield", json!({ "cable": "-W1", "extent": "half" })).unwrap_err().contains("Unknown shield extent"));
    let listed = run(&mut s, "list_cable_cores", json!({ "cable": "-W1" })).unwrap();
    assert_eq!((listed["cores"][0]["connection"].clone(), listed["cores"][2]["spare"].clone()), (json!(k1), json!(true)));
    assert_eq!((listed["shields"][0]["extent"].clone(), listed["shields"][0]["cores"].clone()), (json!("group"), json!([c0, c1])));
    let prj = s.project().unwrap();
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.cable("-W1"), prj.cable("-W1"));
    // Freed again, and the shield gone.
    run(&mut s, "assign_core", json!({ "cable": "-W1", "core": c0 })).unwrap();
    assert!(s.project().unwrap().cable("-W1").unwrap().core_row(c0).unwrap().connection.is_none());
    run(&mut s, "remove_shield", json!({ "cable": "-W1", "shield": shield["shield"] })).unwrap();
    assert!(s.project().unwrap().cable("-W1").unwrap().shields.is_empty());
}

/// The arguments of a definition line of the cable -W1 across its first wire.
fn across_cable(prj: &Project) -> Value {
    let (pg, w) = prj.pages.iter().find_map(|p| p.wires.iter().find(|w| w.cable == "-W1").map(|w| (p, w))).unwrap();
    let (x, y) = ((w.a.x + w.b.x) / 2.0, (w.a.y + w.b.y) / 2.0);
    let (dx, dy) = if (w.a.x - w.b.x).abs() < (w.a.y - w.b.y).abs() { (2.0, 0.0) } else { (0.0, 2.0) };
    json!({ "page": pg.name, "points": [[x - dx, y - dy], [x + dx, y + dy]], "cable": "-W1" })
}

/// F09.2: a shield drawn at a definition line by its name, taken off the line, and removed with its drawing.
#[test]
fn a_shield_is_drawn_at_a_definition_line_by_its_name() {
    let mut s = demo();
    let across = across_cable(s.project().unwrap());
    run(&mut s, "add_cable_definition", across).unwrap();
    let line = run(&mut s, "list_cable_cores", json!({ "cable": "-W1" })).unwrap()["lines"][0].clone();
    let at = |name: &str| json!({ "page": line["page"], "id": line["id"], "name": name });
    let shown = run(&mut s, "show_shield", at("S1")).unwrap();
    assert_eq!((shown["cable"].as_str(), shown["name"].as_str(), shown["extent"].as_str()), (Some("-W1"), Some("S1"), Some("group")));
    assert!(!shown["cores"].as_array().unwrap().is_empty(), "{shown}");
    let listed = run(&mut s, "list_cable_cores", json!({ "cable": "-W1" })).unwrap();
    assert_eq!((listed["shields"][0]["id"].clone(), listed["shields"][0]["cores"].clone()), (shown["shield"].clone(), shown["cores"].clone()));
    assert_eq!(listed["lines"][0]["shield_name"], "S1");
    let back = Project::from_json(&s.project().unwrap().to_json()).unwrap();
    let lines = |p: &Project| p.pages.iter().flat_map(|p| p.cable_defs.clone()).collect::<Vec<_>>();
    assert_eq!(lines(&back), lines(s.project().unwrap()));
    // Off the line, the cable keeps it.
    run(&mut s, "show_shield", json!({ "page": line["page"], "id": line["id"], "shown": false })).unwrap();
    let listed = run(&mut s, "list_cable_cores", json!({ "cable": "-W1" })).unwrap();
    assert_eq!((listed["lines"][0]["shield"].as_bool(), listed["shields"].as_array().unwrap().len()), (Some(false), 1));
    // Removed from the cable, no line shows it.
    run(&mut s, "show_shield", at("S1")).unwrap();
    run(&mut s, "remove_shield", json!({ "cable": "-W1", "shield": shown["shield"] })).unwrap();
    let listed = run(&mut s, "list_cable_cores", json!({ "cable": "-W1" })).unwrap();
    assert_eq!((listed["lines"][0]["shield"].as_bool(), listed["lines"][0]["shield_name"].as_str()), (Some(false), Some("")));
    assert!(run(&mut s, "show_shield", json!({ "page": line["page"], "id": 99999999, "name": "S1" })).unwrap_err().contains("No cable definition"));
}

/// Plan 2.29, PR 3c: the shield `set_cable_shield` sets is the cable's shield row over all cores,
/// with its ends, and a shield of extent `none` takes a shield its type names away.
#[test]
fn the_shield_of_a_cable_is_its_shield_row() {
    let mut s = demo();
    let c = run(&mut s, "set_cable_shield", json!({ "cable": "-W1", "shielded": true, "ends": "second" })).unwrap();
    assert_eq!((c["shielded"].as_bool(), c["ends"].as_str()), (Some(true), Some("second")));
    let cable = s.project().unwrap().cable("-W1").unwrap().clone();
    assert_eq!((cable.shields.len(), cable.shields[0].extent.key(), cable.shields[0].ends.key()), (1, "all", "second"));
    let listed = run(&mut s, "list_cable_cores", json!({ "cable": "-W1" })).unwrap();
    assert_eq!((listed["shields"][0]["extent"].clone(), listed["shields"][0]["ends"].clone()), (json!("all"), json!("second")));
    let c = run(&mut s, "set_cable_shield", json!({ "cable": "-W1", "shielded": false })).unwrap();
    assert_eq!((c["shielded"].as_bool(), c["ends"].as_str()), (Some(false), Some("second")));
    assert_eq!(s.project().unwrap().cable("-W1").unwrap().shields.len(), 1);
    let id = s.project().unwrap().cable("-W1").unwrap().shields[0].id;
    run(&mut s, "remove_shield", json!({ "cable": "-W1", "shield": id })).unwrap();
    s.project_mut().unwrap().cables[0].cable_type = "LiYCY 4x0.5".into();
    assert!(s.project().unwrap().cable("-W1").unwrap().is_shielded());
    let none = run(&mut s, "add_shield", json!({ "cable": "-W1", "extent": "none" })).unwrap();
    assert!(!s.project().unwrap().cable("-W1").unwrap().is_shielded());
    // The opposite is the same row turned, not a second one that decides nothing.
    let all = run(&mut s, "add_shield", json!({ "cable": "-W1", "extent": "all", "name": "S1" })).unwrap();
    assert_eq!(all["shield"], none["shield"]);
    let cable = s.project().unwrap().cable("-W1").unwrap().clone();
    assert_eq!((cable.is_shielded(), cable.shields.len(), cable.shields[0].name.as_str()), (true, 1, "S1"));
    // Set to what it is, nothing changes: no id is used up.
    let next = s.project().unwrap().next_id;
    run(&mut s, "set_cable_shield", json!({ "cable": "-W1", "shielded": true })).unwrap();
    assert_eq!(s.project().unwrap().next_id, next);
}

#[test]
fn renamed_cores_keep_their_connection() {
    let mut s = demo();
    let (k1, _) = two_keys(&mut s);
    let cores = s.project().unwrap().cable("-W1").unwrap().core_list();
    run(&mut s, "assign_core", json!({ "cable": "-W1", "core": cores[1], "connection": k1 })).unwrap();
    let renamed: Vec<String> = (1..=cores.len()).map(|i| i.to_string()).collect();
    run(&mut s, "set_cable", json!({ "cable": "-W1", "cores": renamed.join(" ") })).unwrap();
    let c = s.project().unwrap().cable("-W1").unwrap();
    assert_eq!(c.core_row("2").and_then(|r| r.connection).map(|k| k.to_string()), Some(k1));
}

/// Plan 2.29, PR 2: a core taken off a wire leaves the core row of the cable in the same step, and undo puts it back.
#[test]
fn the_core_rows_follow_the_wires_in_the_step_of_the_edit() {
    let (plugins, mut prj) = crate::builtin::step_testing::setup();
    prj.normalize();
    let cable = prj.cable("-W1").unwrap();
    let carried: Vec<String> = cable.core_rows.iter().filter(|r| r.connection.is_some()).map(|r| r.name.clone()).collect();
    assert!(carried.len() > 1, "{carried:?}");
    // The wire that shows the core (its field is on the row, plan 2.29 PR 3b-2).
    let (pi, w, _) = openecraft_core::line::cores_of(&prj, "-W1").into_iter().find(|w| w.2 == carried[0]).unwrap();
    let page = prj.pages[pi].name.clone();
    let after = crate::builtin::step_testing::step(&plugins, &prj, "update_wire", json!({ "page": page, "id": w, "cable": "", "core": "" }), false, &[]);
    let row = |p: &Project, core: &str| p.cable("-W1").unwrap().core_row(core).and_then(|r| r.connection);
    assert_eq!(row(&after, &carried[0]), None);
    assert_eq!(row(&after, &carried[1]), row(&prj, &carried[1]));
}

#[test]
fn control_points_on_surfaces_and_following_routes_by_command() {
    let mut s = demo();
    let (l, f) = ("-Q1:2|-K1:1", "-Q1:4|-K1:3");
    let duct = s.project().unwrap().layout.enclosures[0].items.iter().find(|i| i.kind == openecraft_core::panel::ItemKind::Duct && i.y == 250.0).unwrap().id;
    // In the middle of the slot nearest to the place given, on the face where given.
    let out = run(&mut s, "add_control_point", json!({ "key": l, "enclosure": "+CAB1", "duct": duct, "x": 120, "y": 30 })).unwrap();
    assert_eq!((out["control_points"][0]["duct"].clone(), out["control_points"][0]["side"].clone()), (json!(duct), json!(1)));
    let out = run(&mut s, "add_control_point", json!({ "key": l, "enclosure": "+CAB1", "face": "plate", "x": 130, "y": 310, "slant": true })).unwrap();
    assert_eq!(out["index"], json!(2));
    assert_eq!((out["control_points"][1]["face"].clone(), out["control_points"][1]["slant"].clone()), (json!("plate"), json!(true)));
    let out = run(&mut s, "add_control_point", json!({ "key": l, "enclosure": "+CAB1", "face": "plate", "x": 130, "y": 230, "before": 1 })).unwrap();
    assert_eq!(out["index"], json!(1));
    assert!(run(&mut s, "add_control_point", json!({ "key": l, "enclosure": "+CAB1", "face": "wall 7", "x": 1, "y": 1 })).unwrap_err().contains("Unknown face"));
    assert!(run(&mut s, "add_control_point", json!({ "key": l, "enclosure": "+CAB1", "duct": 99999, "x": 1, "y": 1 })).unwrap_err().contains("No cable duct"));
    assert!(run(&mut s, "add_control_point", json!({ "key": l, "enclosure": "+CAB1", "duct": duct, "face": "plate", "x": 1, "y": 1 })).unwrap_err().contains("not both"));
    assert!(run(&mut s, "set_route_slant", json!({ "key": l, "index": 9 })).is_err());
    // The other one runs beside it; two cannot follow each other.
    run(&mut s, "follow_route", json!({ "key": f, "leader": l })).unwrap();
    assert!(run(&mut s, "follow_route", json!({ "key": l, "leader": f })).unwrap_err().contains("cannot follow each other"));
    let listed = run(&mut s, "list_routing", json!({})).unwrap();
    let item = listed["items"].as_array().unwrap().iter().find(|i| i["key"] == json!(f)).unwrap().clone();
    assert_eq!(item["follows"], json!(l));
    // It stops following and keeps its way.
    let out = run(&mut s, "follow_route", json!({ "key": f })).unwrap();
    assert!(!out["control_points"].as_array().unwrap().is_empty() && out["follows"].is_null());
    run(&mut s, "remove_control_point", json!({ "key": f })).unwrap();
    assert!(s.project().unwrap().layout.laid().iter().all(|c| c.key != f));
}

#[test]
fn a_route_is_laid_in_one_step_and_tells_how_it_came_out() {
    let mut s = demo();
    let (l, f) = ("-K1:2|-X1:1", "-K1:4|-X1:2");
    let shown = run(&mut s, "show_route", json!({ "key": l })).unwrap();
    assert!(shown["way"].as_array().unwrap().len() > 1 && shown["control_points"] == json!([]));
    assert!(shown["surfaces"][0]["faces"].as_array().unwrap().iter().any(|f| f["face"] == json!("plate")));
    assert!(!shown["surfaces"][0]["ducts"].as_array().unwrap().is_empty());
    // On the grid of 2 mm, on the mounting plate where no face is named.
    let points = json!([{ "x": 300.7, "y": 460 }, { "face": "plate", "x": 300, "y": 560 }]);
    let out = run(&mut s, "lay_route", json!({ "key": l, "points": points, "followers": [f] })).unwrap();
    assert_eq!(out["control_points"][0], json!({ "enclosure": "+CAB1", "face": "plate", "at": [301.0, 461.0, 0.0] }));
    let route = &out["route"];
    assert_eq!((&route["missed_points"], &route["automatic_stretches"], &route["problem"]), (&json!([]), &json!([]), &Value::Null), "{route}");
    assert_eq!((&route["followers"], &out["not_beside"]), (&json!([f]), &json!([])));
    // What it answers with can be given back.
    let again = run(&mut s, "lay_route", json!({ "key": l, "points": out["control_points"] })).unwrap();
    assert_eq!((&again["control_points"], &again["route"]["length_mm"]), (&out["control_points"], &route["length_mm"]));
    // Between its points and on from the last one by the automatic routing, as in the editor; slanted goes before that.
    let points = json!([{ "x": 300, "y": 460, "auto": true }, { "x": 300, "y": 560, "auto": true, "slant": true }]);
    let auto = run(&mut s, "lay_route", json!({ "key": l, "points": points, "auto_end": true })).unwrap();
    assert_eq!((&auto["control_points"][0]["auto"], &auto["control_points"][1]["auto"]), (&json!(true), &Value::Null));
    let laid = |s: &Session| s.project().unwrap().layout.control(l).unwrap();
    assert!(laid(&s).auto_end && laid(&s).points[0].auto && !laid(&s).points[1].auto);
    let again = run(&mut s, "lay_route", json!({ "key": l, "points": auto["control_points"], "auto_end": true })).unwrap();
    assert_eq!(again["control_points"], auto["control_points"]);
    let rules = run(&mut s, "list_route_rules", json!({})).unwrap();
    assert!(rules["rules"].as_array().unwrap().iter().any(|r| r["route"] == json!(l) && r["auto_end"] == json!(true)), "{rules}");
    let exact = run(&mut s, "lay_route", json!({ "key": l, "points": [{ "x": 300.5, "y": 460 }], "exact": true })).unwrap();
    assert_eq!(exact["control_points"][0]["at"], json!([300.5, 460.0, 0.0]));
    let by_hand = run(&mut s, "list_routing", json!({ "by_hand": true })).unwrap();
    assert_eq!(by_hand["items"].as_array().unwrap().len(), 2);
    // Nothing changes where something is wrong.
    let before = s.project().unwrap().layout.laid();
    for (args, says) in [
        (json!({ "key": l, "points": [] }), "at least one point"),
        (json!({ "key": l, "points": [{ "x": 1 }] }), "Point 1"),
        (json!({ "key": l, "points": [{ "x": 1, "y": 1 }, { "x": 1, "y": 1, "colour": 3 }] }), "Point 2"),
        (json!({ "key": l, "points": [{ "x": 1, "y": 1 }], "followers": ["-X9:9|-X9:8"] }), "-X9"),
        (json!({ "key": "nothing", "points": [{ "x": 1, "y": 1 }] }), "nothing"),
        (json!({ "key": l, "points": [{ "x": 1e39, "y": 1 }] }), "too large"),
        (json!({ "key": l, "points": [{ "x": 1, "y": 1, "face": 5 }] }), "face"),
        (json!({ "key": l, "points": [{ "x": 1, "y": 1, "slant": "yes" }] }), "slant"),
    ] {
        let e = run(&mut s, "lay_route", args).unwrap_err();
        assert!(e.contains(says), "{e}");
    }
    assert_eq!(s.project().unwrap().layout.laid(), before);
}

#[test]
fn routes_are_stacked_in_the_cable_ducts() {
    let mut s = demo();
    let (a, b) = ("-Q1:2|-K1:1", "-Q1:4|-K1:3");
    let ways = |s: &mut Session, key: &str| run(s, "show_route", json!({ "key": key })).unwrap();
    let before = ways(&mut s, a);
    assert_eq!(before["layer"], 0);
    let out = run(&mut s, "stack_route", json!({ "key": a, "place": "bottom" })).unwrap();
    assert_eq!((&out["layer"], &out["route"]["layer"], &out["route"]["way"]), (&json!(-1), &json!(-1), &before["way"]));
    assert_eq!(run(&mut s, "stack_route", json!({ "key": b, "place": "under", "other": a })).unwrap()["layer"], -2);
    assert_eq!(run(&mut s, "stack_route", json!({ "key": b, "place": "over", "other": a })).unwrap()["layer"], 0);
    assert_eq!(run(&mut s, "stack_route", json!({ "key": b, "place": "top" })).unwrap()["layer"], 1);
    // It is no route laid by hand, and stays stacked when its control points go.
    assert!(run(&mut s, "list_routing", json!({ "by_hand": true })).unwrap()["items"].as_array().unwrap().is_empty());
    run(&mut s, "lay_route", json!({ "key": a, "points": [{ "x": 300, "y": 460 }] })).unwrap();
    run(&mut s, "remove_control_point", json!({ "key": a })).unwrap();
    assert_eq!(ways(&mut s, a)["layer"], -1);
    for args in [json!({ "key": a, "place": "under", "other": a }), json!({ "key": a, "place": "under" }), json!({ "key": a, "place": "beside" }), json!({ "key": "-X9:1|-X9:2", "place": "top" })] {
        assert!(run(&mut s, "stack_route", args.clone()).is_err(), "{args}");
    }
    for key in [a, b] {
        run(&mut s, "stack_route", json!({ "key": key, "place": "automatic" })).unwrap();
    }
    assert!(s.project().unwrap().layout.laid().is_empty());
}

#[test]
fn a_wire_to_the_door_is_laid_through_points_on_the_door_and_the_plate() {
    let mut s = demo();
    let an = Analysis::build(s.project().unwrap());
    let w = an.wiring.iter().find(|w| w.door.0.is_some() != w.door.1.is_some() && w.legs.is_empty()).unwrap();
    let (key, first) = (routing3d::wire_key(w), w.door.0.is_some());
    let mut points = vec![json!({ "face": "door", "x": 250, "y": 640 }), json!({ "face": "door", "x": 90, "y": 600 }), json!({ "face": "plate", "x": 60, "y": 560 })];
    if !first {
        points.reverse();
    }
    let out = run(&mut s, "lay_route", json!({ "key": key, "points": points, "enclosure": "+CAB1" })).unwrap();
    let route = &out["route"];
    assert_eq!((route["missed_points"].clone(), route["problem"].clone()), (json!([]), Value::Null), "{route}");
    // Along the door to the hinge at the height of the last point there.
    let way = route["on_door"][0]["way"].as_array().unwrap();
    assert_eq!(way.last().unwrap(), &json!([panel::HINGE_RADIUS, 600.0]), "{way:?}");
    let shown = run(&mut s, "show_route", json!({ "key": key })).unwrap();
    assert!(shown["surfaces"][0]["faces"].as_array().unwrap().iter().any(|f| f["face"] == json!("door")));
}

#[test]
fn wires_to_the_door_follow_each_other_along_the_door_and_in_the_cabinet() {
    let mut s = demo();
    let an = Analysis::build(s.project().unwrap());
    let to_door: Vec<_> = an.wiring.iter().filter(|w| w.door.0.is_some() != w.door.1.is_some() && w.legs.is_empty() && an.routing.item(&routing3d::wire_key(w)).is_some()).collect();
    let lead = to_door[0];
    let follower = to_door[1..].iter().find(|w| w.door.0.is_some() == lead.door.0.is_some()).unwrap();
    let (l, f, first) = (routing3d::wire_key(lead), routing3d::wire_key(follower), lead.door.0.is_some());
    let mut points = vec![json!({ "face": "door", "x": 250, "y": 640 }), json!({ "face": "door", "x": 90, "y": 600 }), json!({ "face": "plate", "x": 60, "y": 560 }), json!({ "face": "plate", "x": 60, "y": 460 })];
    if !first {
        points.reverse();
    }
    let out = run(&mut s, "lay_route", json!({ "key": l, "points": points, "enclosure": "+CAB1" })).unwrap();
    assert_eq!(out["route"]["problem"], Value::Null, "{}", out["route"]);
    let hinge = |route: &Value| route["on_door"][0]["way"].as_array().unwrap().last().unwrap().clone();
    // All its way: beside it over the hinge and in the cabinet.
    let out = run(&mut s, "follow_route", json!({ "key": f, "leader": l })).unwrap();
    let route = &out["route"];
    assert_eq!((&route["follows"], &route["problem"]), (&json!(l), &Value::Null), "{route}");
    let at = hinge(route);
    let off = (at[1].as_f64().unwrap() - 600.0).abs();
    assert!(off > 1.0 && off < 8.0 && at[0] == json!(panel::HINGE_RADIUS), "{at}");
    // On the door only: in the cabinet it is laid as if nothing were set for it.
    let end = if first { "to" } else { "from" };
    let out = run(&mut s, "follow_route", json!({ "key": f, end: { "face": "door", "x": 150, "y": 600, "enclosure": "+CAB1" } })).unwrap();
    let route = &out["route"];
    assert_eq!((&out["follows"], &out["control_points"][0]["follows"], &route["problem"]), (&json!(l), &json!(end), &Value::Null), "{route}");
    let status = Analysis::build(s.project().unwrap());
    let w = status.wiring.iter().find(|w| routing3d::wire_key(w) == f).unwrap();
    assert!(!routing3d::door_to_plane(&s.project().unwrap().layout, w));
    // All its way again, and it stops.
    let out = run(&mut s, "follow_route", json!({ "key": f, end: {} })).unwrap();
    assert_eq!((&out["control_points"], &out["follows"]), (&json!([]), &json!(l)));
    assert_eq!(run(&mut s, "follow_route", json!({ "key": f })).unwrap()["follows"], Value::Null);
    assert!(run(&mut s, "follow_route", json!({ "key": f, "from": { "x": 1, "y": 1 } })).unwrap_err().contains("follows no other route"));
}

#[test]
fn the_routing_commands_take_either_end_first_and_refuse_what_lies_nowhere() {
    let mut s = demo();
    let (l, back) = ("-K1:2|-X1:1", "-X1:1|-K1:2");
    let shown = run(&mut s, "show_route", json!({ "key": back })).unwrap();
    assert_eq!(shown["key"], l);
    let duct = shown["surfaces"][0]["ducts"][0].clone();
    assert!(run(&mut s, "show_route", json!({ "key": l, "surfaces": false })).unwrap().get("surfaces").is_none());
    let out = run(&mut s, "lay_route", json!({ "key": back, "points": [{ "x": 300, "y": 460 }], "followers": ["-X1:2|-K1:4"] })).unwrap();
    assert_eq!((&out["key"], &out["not_beside"], &out["route"]["in_front"]), (&json!(l), &json!([]), &json!([])));
    let length = duct["width"].as_f64().unwrap().max(duct["height"].as_f64().unwrap());
    for (point, says) in [(json!({ "duct": duct["duct"], "x": length + 20.0 }), "beyond its end"), (json!({ "duct": 999_999, "x": 10 }), "No cable duct 999999")] {
        let e = run(&mut s, "lay_route", json!({ "key": l, "points": [point] })).unwrap_err();
        assert!(e.contains(says), "{e}");
    }
    // Null is left out: the point lies on the mounting plate.
    let out = run(&mut s, "lay_route", json!({ "key": l, "points": [{ "x": 300, "y": 460, "z": null, "face": null }] })).unwrap();
    assert_eq!(out["control_points"][0]["face"], "plate");
    // Without a face, a duct or z it would lie behind the plate.
    let e = run(&mut s, "move_control_point", json!({ "key": l, "index": 1, "enclosure": "+CAB1", "x": 250, "y": 220 })).unwrap_err();
    assert!(e.contains("z / face / duct"), "{e}");
    assert!(run(&mut s, "follow_route", json!({ "key": "nonsense" })).unwrap_err().contains("nonsense"));
    let e = run(&mut s, "stack_route", json!({ "key": l, "place": "bottom" })).unwrap_err();
    assert!(e.contains("laid by hand"), "{e}");
    let listed = run(&mut s, "list_routing", json!({ "by_hand": true, "ways": true })).unwrap();
    assert!(listed["items"].as_array().unwrap().iter().all(|i| i["way"].as_array().unwrap().len() > 1));
    // On the plate where a device stands: in front of it, and told.
    let prj = s.project().unwrap();
    let k1 = prj.layout.enclosures[0].items.iter().find(|i| i.tag == "-T1").unwrap().clone();
    let out = run(&mut s, "lay_route", json!({ "key": l, "points": [{ "x": k1.x + k1.w / 2.0, "y": k1.y + k1.h / 2.0 }] })).unwrap();
    assert_eq!((&out["route"]["in_front"][0]["point"], &out["route"]["in_front"][0]["device"]), (&json!(1), &json!("-T1")), "{}", out["route"]);
}

/// The slots a route enters and leaves the cable duct through go along with the device next to
/// them, when it is moved along the duct.
#[test]
fn the_slots_a_wire_is_laid_through_go_along_with_its_devices() {
    let mut s = demo();
    let l = "-K1:2|-X1:1";
    let e = &s.project().unwrap().layout.enclosures[0];
    let duct = e.items.iter().filter(|i| i.kind == panel::ItemKind::Duct && i.w > i.h && i.y > 400.0).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap().clone();
    let k1 = e.items.iter().find(|i| i.tag == "-K1").unwrap().clone();
    let points = json!([{ "duct": duct.id, "side": 1, "x": 80 }, { "x": 200, "y": 460 }, { "duct": duct.id, "side": 1, "x": 280 }]);
    let out = run(&mut s, "lay_route", json!({ "key": l, "points": points })).unwrap();
    let at = |v: &Value| v["control_points"].as_array().unwrap().iter().map(|p| p["at"][0].as_f64().unwrap()).collect::<Vec<_>>();
    let before = at(&out);
    let step = f64::from(panel::duct_fingers(duct.w).1);
    let shown = |s: &mut Session| {
        let listed = run(s, "list_routing", json!({})).unwrap();
        at(listed["items"].as_array().unwrap().iter().find(|i| i["key"] == json!(l)).unwrap())
    };
    let moved = |s: &mut Session, x: f32, y: f32| run(s, "set_panel_item", json!({ "enclosure": "+CAB1", "id": k1.id, "x": x, "y": y })).unwrap();
    // Three slots to the right: only the one at this device goes along.
    moved(&mut s, k1.x + 3.0 * step as f32, k1.y);
    let after = shown(&mut s);
    assert!((after[0] - before[0] - 3.0 * step).abs() < 0.6 && after[1..] == before[1..], "{before:?} {after:?}");
    // Back again, and across the duct: they stay.
    moved(&mut s, k1.x, k1.y);
    moved(&mut s, k1.x, k1.y - 5.0);
    let after = shown(&mut s);
    assert!(before.iter().zip(&after).all(|(a, b)| (a - b).abs() < 0.6), "{before:?} {after:?}");
}

#[test]
fn a_wire_led_through_two_slots_of_one_wall_runs_in_the_duct_between_them() {
    let mut s = demo();
    let l = "-K1:2|-X1:1";
    let shown = run(&mut s, "show_route", json!({ "key": l })).unwrap();
    // Its ends lie at the connection points, in space.
    let way = shown["way"].as_array().unwrap();
    assert!([&way[0], way.last().unwrap()].iter().all(|w| w.get("face").is_none() && w["at"] == w["in_enclosure"]), "{way:?}");
    let e = &s.project().unwrap().layout.enclosures[0];
    let duct = e.items.iter().filter(|i| i.kind == panel::ItemKind::Duct && i.w > i.h && i.y > 400.0).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap().clone();
    let points = json!([{ "duct": duct.id, "side": 1, "x": 80 }, { "duct": duct.id, "side": 1, "x": 280 }]);
    let out = run(&mut s, "lay_route", json!({ "key": l, "points": points })).unwrap();
    let route = &out["route"];
    assert_eq!(route["missed_points"], json!([]), "{route}");
    let o = s.project().unwrap().layout.enclosures[0].plate_point(openecraft_core::geom::p(duct.x, duct.y), 0.0);
    let inside = route["way"].as_array().unwrap().windows(2).any(|w| {
        let y = |k: usize| w[k]["in_enclosure"][1].as_f64().unwrap() as f32;
        let x = |k: usize| w[k]["in_enclosure"][0].as_f64().unwrap() as f32;
        (x(0) - x(1)).abs() > 100.0 && [0, 1].iter().all(|&k| y(k) > o[1] + 2.0 && y(k) < o[1] + duct.h - 2.0)
    });
    assert!(inside, "{} {route}", o[1]);
}

/// The height of a point in a slot comes from the connection points, not from how the wire is
/// laid just now.
#[test]
fn the_same_points_lay_a_wire_the_same_way_whatever_it_had_before() {
    let l = "-K1:2|-X1:1";
    let duct = {
        let s = demo();
        let e = &s.project().unwrap().layout.enclosures[0];
        e.items.iter().filter(|i| i.kind == panel::ItemKind::Duct && i.w > i.h && i.y > 400.0).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap().id
    };
    for points in [json!([{ "duct": duct, "side": 1, "x": 60 }, { "face": "plate", "x": 300, "y": 560 }]), json!([{ "duct": duct, "side": 1, "x": 80 }, { "duct": duct, "side": 1, "x": 280 }])] {
        let mut s = demo();
        let mut lay = |points: &Value| run(&mut s, "lay_route", json!({ "key": l, "points": points })).unwrap();
        let first = lay(&points);
        assert_eq!(first, lay(&points), "laid once more");
        lay(&json!([{ "face": "plate", "x": 400, "y": 300 }]));
        assert_eq!(first, lay(&points), "with other points before");
    }
}

#[test]
fn a_cable_is_stripped_and_its_cores_run_on_one_by_one() {
    let mut s = demo();
    let shown = run(&mut s, "show_route", json!({ "key": "-W1", "surfaces": false })).unwrap();
    let an = Analysis::build(s.project().unwrap());
    let it = an.routing.item("-W1").unwrap();
    let end = it.ends.iter().position(|e| e.cores.len() > 1).unwrap();
    // On the way it takes.
    let way = shown["way"].as_array().unwrap();
    let point = |k: usize| json!({ "enclosure": way[k]["enclosure"], "x": way[k]["in_enclosure"][0], "y": way[k]["in_enclosure"][1], "z": way[k]["in_enclosure"][2] });
    let e = run(&mut s, "strip_cable", json!({ "key": "-W1", "end": end + 1, "point": point(1), "exact": true })).unwrap_err();
    assert!(e.contains("need"), "too near the device: {e}");
    // Farther from it.
    let point = point(3);
    let out = run(&mut s, "strip_cable", json!({ "key": "-W1", "end": end + 1, "point": point, "exact": true })).unwrap();
    let route = &out["route"];
    let cores = route["cores"].as_array().unwrap();
    assert_eq!(cores.len(), it.ends[end].cores.len(), "{route}");
    assert!(cores.iter().all(|c| c["end"] == json!(end + 1) && c["length_mm"].as_f64().unwrap() > 100.0), "{cores:?}");
    // In whole centimetres, as long as the longest core.
    let stripped = route["stripped_mm"][end].as_f64().unwrap();
    let longest = cores.iter().map(|c| c["length_mm"].as_f64().unwrap()).fold(0.0, f64::max);
    assert!(stripped % 10.0 == 0.0 && stripped >= longest - 0.5 && stripped < longest + 10.5, "{stripped} {longest}");
    // A core is laid by hand like a wire.
    let key = cores[0]["key"].clone();
    let core = run(&mut s, "show_route", json!({ "key": key, "surfaces": false })).unwrap();
    assert_eq!((&core["core_of"], &core["kind"]), (&json!("-W1"), &json!("wire")));
    let followed = run(&mut s, "follow_route", json!({ "key": cores[1]["key"], "leader": key })).unwrap();
    assert_eq!(followed["route"]["follows"], key);
    // Where the cores run through a duct they fill it.
    let an = Analysis::build(s.project().unwrap());
    let mut in_duct = an.routing.clone();
    let way = in_duct.item("-K1:2|-X1:1").unwrap().points.clone();
    for i in in_duct.items.iter_mut().filter(|i| i.core.is_some()) {
        (i.points, i.legs) = (way.clone(), Vec::new());
    }
    let filled = |r: &openecraft_core::routing3d::Routing| openecraft_core::routing3d::duct_contents(s.project().unwrap(), r).len();
    assert_eq!(filled(&in_duct), filled(&an.routing) + cores.len());
    // Frozen, what is stripped is counted once.
    let mut frozen = s.project().unwrap().clone();
    openecraft_core::routing3d::freeze(&mut frozen, &an.routing, &[]);
    let still = Analysis::build(&frozen);
    let lengths = |an: &Analysis| an.routing.item("-W1").map(|i| (i.length.round(), i.stripped)).unwrap();
    assert_eq!(lengths(&still), lengths(&an));
    assert!(still.routing.changes.iter().all(|c| c.key != "-W1"), "{:?}", still.routing.changes);
    // Taken back it is as before.
    let back = run(&mut s, "strip_cable", json!({ "key": "-W1", "end": end + 1 })).unwrap();
    assert_eq!((&back["route"]["way"], &back["route"]["length_mm"], &back["route"]["cores"]), (&shown["way"], &shown["length_mm"], &json!([])));
    assert!(s.project().unwrap().layout.laid().is_empty());
    for args in [json!({ "key": "-W1", "end": 3 }), json!({ "key": "-K1:2|-X1:1", "end": 1, "point": point })] {
        assert!(run(&mut s, "strip_cable", args).is_err());
    }
}

/// A sheath does not end in front of the closed door, and a cable with no way tells why.
#[test]
fn a_sheath_ends_inside_of_the_cabinet_and_a_cable_without_a_way_tells_why() {
    let mut s = demo();
    let depth = s.project().unwrap().layout.enclosures[0].depth;
    let mut strip = |z: f32| run(&mut s, "strip_cable", json!({ "key": "-W1", "end": 1, "point": { "face": "plate", "x": 130, "y": 690, "z": z } }));
    let e = strip(depth + 40.0).unwrap_err();
    assert!(e.contains("outside of +CAB1"), "{e}");
    assert!(strip(30.0).is_ok());
    let before = run(&mut s, "show_route", json!({ "key": "-W1", "surfaces": false })).unwrap();
    assert_eq!(before["problem"], Value::Null);
    run(&mut s, "set_cable_shield", json!({ "cable": "-W1", "diameter": 400 })).unwrap();
    let route = run(&mut s, "show_route", json!({ "key": "-W1", "surfaces": false })).unwrap();
    assert!(route["length_mm"] == json!(0.0) && route["problem"].as_str().is_some_and(|p| p.contains("-W1 cannot be routed")), "{route}");
}

#[test]
fn a_route_that_follows_from_a_place_on_keeps_its_points_before_it() {
    let mut s = demo();
    let (l, f) = ("-K1:2|-X1:1", "-K1:4|-X1:2");
    run(&mut s, "lay_route", json!({ "key": l, "points": [{ "x": 300, "y": 460 }, { "x": 300, "y": 560 }] })).unwrap();
    let own = run(&mut s, "lay_route", json!({ "key": f, "points": [{ "x": 160, "y": 440 }, { "x": 240, "y": 440 }, { "x": 320, "y": 510 }, { "x": 340, "y": 600 }] })).unwrap()["control_points"].clone();
    let joints = |out: &Value| out["control_points"].as_array().unwrap().iter().map(|p| p["follows"].clone()).collect::<Vec<_>>();
    // Between two places: those of its own before and after them stay.
    let out = run(&mut s, "follow_route", json!({ "key": f, "leader": l, "from": { "x": 300, "y": 470 }, "to": { "x": 300, "y": 550 } })).unwrap();
    assert_eq!(joints(&out), [Value::Null, Value::Null, json!("from"), json!("to"), Value::Null], "{out}");
    let points = &out["control_points"];
    assert_eq!((&points[0], &points[1], &points[4]), (&own[0], &own[1], &own[3]));
    // All its way beside it: led by none of its own.
    let all = run(&mut s, "follow_route", json!({ "key": f, "leader": l })).unwrap();
    assert!(joints(&all).iter().all(Value::is_null) && all["follows"] == json!(l));
}

/// The slot by the device at each end is its own way into the cable duct, wherever the other route is taken.
#[test]
fn a_route_that_follows_between_two_places_keeps_the_slots_at_its_ends() {
    let mut s = demo();
    let slot = |s: &Session, y: f32, x: i32| {
        let duct = s.project().unwrap().layout.enclosures[0].items.iter().find(|i| i.kind == openecraft_core::panel::ItemKind::Duct && i.y == y).unwrap().id;
        json!({ "duct": duct, "side": 2, "x": x, "slant": true })
    };
    let (top, middle) = (slot(&s, 0.0, 86), slot(&s, 250.0, 144));
    let key = "-Q1:1|-F1:1";
    for (from, to) in [([39, 20], [20, 435]), ([20, 218], [64, 500])] {
        let own = run(&mut s, "lay_route", json!({ "key": key, "points": [top, middle], "auto_end": true })).unwrap()["control_points"].clone();
        let at = |p: [i32; 2]| json!({ "face": "plate", "x": p[0], "y": p[1] });
        let out = run(&mut s, "follow_route", json!({ "key": key, "leader": "-X1:PE|-T1:PE", "from": at(from), "to": at(to) })).unwrap();
        let points = out["control_points"].as_array().unwrap();
        assert_eq!(points.iter().map(|p| p["follows"].clone()).collect::<Vec<_>>(), [Value::Null, json!("from"), json!("to"), Value::Null], "{out}");
        assert_eq!((&points[0], &points[3]), (&own[0], &own[1]));
    }
}

#[test]
fn the_cores_of_a_stripped_cable_take_no_long_way_round() {
    for z in [30, 75] {
        let mut s = demo();
        run(&mut s, "routing_rules", json!({ "bend_wire": 5 })).unwrap();
        let out = run(&mut s, "strip_cable", json!({ "key": "-W1", "end": 1, "point": { "enclosure": "+CAB1", "x": 125, "y": 755, "z": z } })).unwrap();
        let cores = out["route"]["cores"].as_array().unwrap().clone();
        assert!(cores.len() == 4 && cores.iter().all(|c| (100.0..300.0).contains(&c["length_mm"].as_f64().unwrap())), "{cores:?}");
        // A slot as high as its connection point, wherever the sheath ends.
        let duct = s.project().unwrap().layout.enclosures[0].items.iter().find(|i| i.kind == openecraft_core::panel::ItemKind::Duct && i.y == 710.0).unwrap().id;
        let laid = run(&mut s, "lay_route", json!({ "key": cores[0]["key"], "points": [{ "enclosure": "+CAB1", "duct": duct, "x": 107 }] })).unwrap();
        let height = laid["control_points"][0]["at"][1].as_f64().unwrap();
        assert!((20.0..32.0).contains(&height), "{height}");
    }
}

/// Roadmap 2.27: the network is the ducts and the drawn paths; routes and duct fill follow every edit of it.
#[test]
fn a_drawn_path_joins_ducts_and_routes_and_fill_follow_its_edits() {
    use crate::builtin::step_testing::Chain;
    use openecraft_core::panel::{Face, ItemKind};
    let mut prj = demo().project().unwrap().clone();
    // The ducts across the plate alone: no way from one to the next.
    let e = &mut prj.layout.enclosures[0];
    e.items.retain(|i| i.kind != ItemKind::Duct || i.face != Face::Plate || i.horizontal());
    let ducts: Vec<_> = e.items.iter().filter(|i| i.kind == ItemKind::Duct && i.face == Face::Plate).map(|i| (i.y + i.h / 2.0, i.id)).collect();
    assert!(ducts.len() > 2, "{ducts:?}");
    let (top, bottom) = (ducts.iter().map(|d| d.0).fold(f32::INFINITY, f32::min), ducts.iter().map(|d| d.0).fold(0.0, f32::max));
    let state = |prj: &Project| {
        let an = Analysis::build(prj);
        let wires: Vec<_> = an.wiring.iter().map(|w| (w.route.via_ducts, w.route.points.clone(), w.length)).collect();
        (wires, an.duct_fill.iter().map(|f| (f.duct, f.total_wires, f.percent)).collect::<Vec<_>>())
    };
    let through = |wires: &[(bool, Vec<openecraft_core::geom::P>, f32)]| wires.iter().filter(|w| w.0).count();
    let mut c = Chain::new(prj);
    let apart = state(&c.prj);

    c.step("add_routing_path", json!({ "enclosure": "+CAB1", "points": [[300, top], [300, bottom]] }));
    let id = c.prj.layout.enclosures[0].paths[0].id;
    let joined = state(&c.prj);
    assert!(through(&joined.0) > through(&apart.0), "{} wires in the ducts, then {}", through(&apart.0), through(&joined.0));
    let more = joined.1.iter().filter(|f| apart.1.iter().find(|x| x.0 == f.0).is_none_or(|x| x.1 < f.1)).count();
    let load = |prj: &Project| Analysis::build(prj).routing.paths.iter().find(|u| u.path == id).map(|u| u.items);
    assert!(load(&c.prj).is_some_and(|n| n > 0), "the wires count in the path");
    assert!(more >= 2, "ducts with more wires: {more}, {:?} then {:?}", apart.1, joined.1);

    c.step("edit_routing_path", json!({ "enclosure": "+CAB1", "id": id, "closed": true }));
    assert_eq!(state(&c.prj), apart, "closed");
    assert_eq!(load(&c.prj), Some(0), "still listed");
    c.step("edit_routing_path", json!({ "enclosure": "+CAB1", "id": id, "closed": false }));
    assert_eq!(state(&c.prj), joined, "open again");
    c.step("edit_routing_path", json!({ "enclosure": "+CAB1", "id": id, "points": [[60, top], [60, bottom]] }));
    let moved = state(&c.prj);
    assert!(moved != joined && moved != apart);
    c.step("edit_routing_path", json!({ "enclosure": "+CAB1", "id": id, "length": 900 }));
    assert!(state(&c.prj) != moved, "a set length");

    // The network is stored: the project read again gives the same routes, as a folder and as one file.
    let last = state(&c.prj);
    assert_eq!(c.prj.file_format(), openecraft_core::model::NEWEST_FORMAT, "0.1.7 would drop the set length on a save");
    let (folder, _) = openecraft_core::storage::join(&openecraft_core::storage::split(&c.prj).unwrap()).unwrap();
    let (file, _) = openecraft_core::archive::read_project(c.prj.to_json().as_bytes()).unwrap();
    for (read, name) in [(folder, "folder"), (file, "file")] {
        assert_eq!(read.layout, c.prj.layout, "{name}");
        assert_eq!(state(&read), last, "{name}");
    }
    c.step("remove_routing_object", json!({ "enclosure": "+CAB1", "id": id }));
    assert_eq!(state(&c.prj), apart, "removed");
}

#[test]
fn a_routing_path_is_edited_by_what_is_given() {
    let mut s = demo();
    let p = run(&mut s, "add_routing_path", json!({ "enclosure": "+CAB1", "points": [[300, 50], [300, 700]], "height": 30, "classes": "signal", "name": "A" })).unwrap();
    assert!(p.get("closed").is_none() && p.get("length").is_none(), "left out while they say nothing: {p}");
    let mut edit = |args: Value| {
        let mut all = json!({ "enclosure": "+CAB1", "id": p["id"] });
        all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        run(&mut s, "edit_routing_path", all)
    };
    let q = edit(json!({ "width": 20, "kind": "wires", "name": "B" })).unwrap();
    assert_eq!((&q["points"], &q["classes"], q["width"].as_f64(), &q["kind"], &q["name"]), (&p["points"], &p["classes"], Some(20.0), &json!("Wires"), &json!("B")));
    // New corners keep the height, a new height the corners.
    let q = edit(json!({ "points": [[100, 50], [100, 700], [200, 700]] })).unwrap();
    assert_eq!((q["points"].as_array().unwrap().len(), &q["points"][2][2]), (3, &p["points"][0][2]));
    let r = edit(json!({ "height": 50, "classes": "" })).unwrap();
    assert_eq!((r["points"][2][0].as_f64(), r["points"][2][2].as_f64()), (q["points"][2][0].as_f64(), Some(70.0)));
    assert!(r.get("classes").is_none(), "all classes");
    assert!(edit(json!({ "points": [[1, 1]] })).unwrap_err().contains("2 points"));
    assert!(edit(json!({ "length": -1 })).is_err());
    assert!(edit(json!({ "id": 0 })).unwrap_err().contains("No routing path 0"));
}

/// Roadmap 2.27 PR 3: a wire takes the longer duct by a rule, the fill follows, and deleting the duct lays it the
/// short way and reports the rule.
#[test]
fn a_rule_leads_a_wire_and_a_deleted_duct_is_reported() {
    use crate::builtin::step_testing::Chain;
    let mut prj = demo().project().unwrap().clone();
    prj.layout.duct_fill_limit = 1000.0;
    let start = Analysis::build(&prj);
    let runs = |an: &Analysis, key: &str| an.wiring.iter().find(|w| routing3d::wire_key(w) == key).map(|w| (w.route.runs.iter().map(|r| r.duct).collect::<Vec<_>>(), w.length)).unwrap();
    // A single wire on the plate, and a duct off its way that it can be led through.
    let e = &prj.layout.enclosures[0];
    let ducts: Vec<u64> = e.items.iter().filter(|i| i.kind == openecraft_core::panel::ItemKind::Duct && i.face == openecraft_core::panel::Face::Plate).map(|i| i.id).collect();
    let (key, duct) = start
        .wiring
        .iter()
        .filter(|w| w.enclosure == 0 && w.legs.is_empty() && w.cable.is_empty() && w.route.via_ducts && w.door == (None, None))
        .flat_map(|w| ducts.iter().map(move |&d| (w, d)))
        .filter(|(w, d)| w.route.runs.iter().all(|r| r.duct != *d))
        .find_map(|(w, d)| {
            let mut led = prj.clone();
            let applies_to = RuleTarget::Route(routing3d::wire_key(w).into());
            led.layout.route_rules.push(RouteRule { id: 1, applies_to, steps: vec![RouteStep::Object { take: Take::Through, object: d }], ..Default::default() });
            let key = routing3d::wire_key(w);
            Analysis::build(&led).wiring.iter().any(|x| routing3d::wire_key(x) == key && x.ruled.led).then_some((key, d))
        })
        .expect("a wire that can be led through another duct");
    let problems = |prj: &Project| { let an = Analysis::build(prj); routing3d::manual::rule_problems(prj, &an).iter().map(|i| i.message()).collect::<Vec<_>>() };
    let wires_in = |an: &Analysis, duct: u64| an.duct_fill.iter().find(|f| f.duct == duct).map_or(0, |f| f.total_wires);
    let (short, length) = runs(&start, &key);
    let mut c = Chain::new(prj);

    c.step("add_route_rule", json!({ "wire": key, "through": duct.to_string() }));
    let led = Analysis::build(&c.prj);
    let (way, longer) = runs(&led, &key);
    assert!(way.contains(&duct) && longer > length, "{short:?} {length}, then {way:?} {longer}");
    assert_eq!(wires_in(&led, duct), wires_in(&start, duct) + 1, "the fill follows");
    assert_eq!(led.routing.item(&key).map(|i| i.length.round()), Some(longer.round()), "the 3D routing lays it there too");
    assert_eq!(problems(&c.prj), Vec::<String>::new());

    // A rule for the same wire that disagrees: the higher one wins.
    c.step("add_route_rule", json!({ "wire": key, "avoid": duct.to_string() }));
    let lower = c.prj.layout.route_rules[1].id;
    assert_eq!(runs(&Analysis::build(&c.prj), &key), (way.clone(), longer));
    assert_eq!(problems(&c.prj), ["Routing rule 2: step 1 is overruled by routing rule 1"]);
    c.step("move_route_rule", json!({ "id": lower, "position": 1 }));
    assert_eq!(runs(&Analysis::build(&c.prj), &key), (short.clone(), length));
    c.step("remove_route_rule", json!({ "id": lower }));

    // Stored: read again, as a folder and as one file, it leads the same way.
    let (folder, _) = openecraft_core::storage::join(&openecraft_core::storage::split(&c.prj).unwrap()).unwrap();
    let (file, _) = openecraft_core::archive::read_project(c.prj.to_json().as_bytes()).unwrap();
    for read in [folder, file] {
        assert_eq!(read.layout, c.prj.layout);
        assert_eq!(runs(&Analysis::build(&read), &key), (way.clone(), longer));
    }

    // Closed: no rule leads through it, and it is told.
    let enclosure = c.prj.layout.enclosures[0].name.clone();
    c.step("set_panel_item", json!({ "enclosure": enclosure, "id": duct, "closed": true }));
    assert!(!runs(&Analysis::build(&c.prj), &key).0.contains(&duct));
    let told = problems(&c.prj);
    assert!(told.len() == 1 && told[0].ends_with("is closed, step 1 is skipped"), "{told:?}");
    // The same for a rule of all wires.
    let mut all = c.prj.clone();
    all.layout.route_rules[0].applies_to = RuleTarget::Wires;
    let told = problems(&all);
    assert!(told.len() == 1 && told[0].ends_with("is closed, step 1 is skipped"), "{told:?}");
    c.step("set_panel_item", json!({ "enclosure": enclosure, "id": duct, "closed": false }));
    assert_eq!(runs(&Analysis::build(&c.prj), &key), (way.clone(), longer));

    c.prj.layout.enclosures[0].items.retain(|i| i.id != duct);
    let gone = Analysis::build(&c.prj);
    assert!(!runs(&gone, &key).0.contains(&duct));
    assert_eq!(c.prj.layout.route_rules.len(), 1, "the rule stays");
    assert_eq!(problems(&c.prj), ["Routing rule 1: the cable duct, routing path or door crossing of step 1 is gone, the step is skipped"]);
}

#[test]
fn a_rule_is_refused_when_it_names_no_wire_or_duct() {
    let mut s = demo();
    let an = Analysis::build(s.project().unwrap());
    let single = an.wiring.iter().find(|w| w.cable.is_empty()).map(routing3d::wire_key).unwrap();
    let duct = s.project().unwrap().layout.enclosures[0].items.iter().find(|i| i.kind == openecraft_core::panel::ItemKind::Duct).unwrap().id;
    let mut refused = |args: Value, text: &str| {
        let e = run(&mut s, "add_route_rule", args).unwrap_err();
        assert!(e.contains(text), "{e}");
    };
    refused(json!({ "wire": "-K99:1|-K99:2", "through": duct.to_string() }), "No wire");
    refused(json!({ "wire": single, "through": "999999" }), "No cable duct, routing path or door crossing 999999");
    refused(json!({ "wire": single }), "needs a cable duct");
    refused(json!({ "wire": single, "through": duct.to_string(), "avoid": duct.to_string() }), "twice");
    refused(json!({ "wire": single, "through": duct.to_string(), "position": 0 }), "No place 0");
    if let Some(w) = an.wiring.iter().find(|w| !w.cable.is_empty()) {
        refused(json!({ "wire": routing3d::wire_key(w), "through": duct.to_string() }), "core of the cable");
    }
    assert!(run(&mut s, "remove_route_rule", json!({ "id": 5 })).unwrap_err().contains("No routing rule 5"));
    assert!(s.project().unwrap().layout.route_rules.is_empty());
}

#[test]
fn a_rule_follows_a_renamed_device() {
    let mut s = demo();
    let an = Analysis::build(s.project().unwrap());
    let w = an.wiring.iter().find(|w| w.cable.is_empty() && w.from.starts_with('-') && w.from.contains(':')).unwrap();
    let duct = s.project().unwrap().layout.enclosures[0].items.iter().find(|i| i.kind == openecraft_core::panel::ItemKind::Duct).unwrap().id;
    let made = run(&mut s, "add_route_rule", json!({ "wire": format!("{}|{}", w.to, w.from), "through": duct.to_string() })).unwrap();
    let id = made["id"].as_u64().unwrap();
    let r = run(&mut s, "edit_route_rule", json!({ "id": id, "wire": routing3d::wire_key(w), "through": "", "avoid": duct.to_string() })).unwrap();
    assert_eq!((r["wire"].as_str(), r["steps"][0]["take"].as_str(), r["steps"][0]["object"].as_u64()), (Some(routing3d::wire_key(w).as_str()), Some("avoid"), Some(duct)));
    let tag = w.from.split(':').next().unwrap();
    run(&mut s, "rename_device", json!({ "tag": tag, "new_tag": "-Z9" })).unwrap();
    let list = run(&mut s, "list_route_rules", json!({})).unwrap();
    let wire = list["rules"][0]["wire"].as_str().unwrap();
    assert!(wire.starts_with("-Z9:"), "{wire}");
    assert!(!list["problems"].to_string().contains("not in the panel wiring"), "{list}");
}

/// A wire led by a routing rule keeps to it, whatever is set for it by hand.
#[test]
fn a_routing_rule_comes_before_what_is_set_by_hand() {
    let mut s = demo();
    let (l, f) = ("-Q1:2|-K1:1", "-Q1:4|-K1:3");
    // The duct below the contactor: no way the wire or the one it follows takes by itself.
    let duct = s.project().unwrap().layout.enclosures[0].items.iter().filter(|i| i.kind == openecraft_core::panel::ItemKind::Duct).nth(5).unwrap().id;
    let through = |s: &Session| {
        let an = Analysis::build(s.project().unwrap());
        let w = an.wiring.iter().find(|w| routing3d::wire_key(w) == f).unwrap();
        w.route.runs.iter().any(|r| r.duct == duct) && !routing3d::wire_in_3d(&s.project().unwrap().layout, w)
    };
    run(&mut s, "follow_route", json!({ "key": f, "leader": l })).unwrap();
    assert!(!through(&s));
    run(&mut s, "add_route_rule", json!({ "wire": f, "through": duct.to_string() })).unwrap();
    assert!(through(&s), "not along the ducts of the wire it follows");
    let prj = s.project_mut().unwrap();
    let point = routing3d::ControlPoint { enclosure: prj.layout.enclosures[0].id, at: [130.0, 310.0, 50.0], ..Default::default() };
    prj.edit_control(f, |c| (c.points, c.follow) = (vec![point], None));
    assert!(through(&s), "not through its control point");
    let listed = run(&mut s, "list_route_rules", json!({})).unwrap();
    assert!(listed["problems"][0].as_str().unwrap().contains("control points are not used"), "{listed}");
}

/// Roadmap 2.27, general rules: a rule for a potential, a class or all wires leads the wires it names, and the
/// fill follows; the check reports it once.
#[test]
fn a_general_rule_leads_the_wires_it_names() {
    use crate::builtin::step_testing::Chain;
    let mut prj = demo().project().unwrap().clone();
    prj.layout.duct_fill_limit = 1000.0;
    let start = Analysis::build(&prj);
    let through = |an: &Analysis, duct: u64| an.wiring.iter().filter(|w| w.cable.is_empty() && w.stretches().any(|(_, r)| r.runs.iter().any(|x| x.duct == duct))).map(|w| (routing3d::wire_key(w), w.potential.clone())).collect::<Vec<_>>();
    // A duct the wires of a potential can keep out of, while others run in it.
    let ducts: Vec<u64> = prj.layout.enclosures[0].items.iter().filter(|i| i.kind == openecraft_core::panel::ItemKind::Duct && i.face == openecraft_core::panel::Face::Plate).map(|i| i.id).collect();
    let ruled = |applies_to: RuleTarget, take: Take, object: u64| {
        let mut led = prj.clone();
        led.layout.route_rules.push(RouteRule { id: 1, applies_to, steps: vec![RouteStep::Object { take, object }], ..Default::default() });
        Analysis::build(&led)
    };
    let (duct, potential) = ducts
        .iter()
        .flat_map(|&d| through(&start, d).into_iter().map(move |(_, p)| (d, p)))
        .find(|(d, p)| through(&start, *d).iter().any(|x| x.1 != *p) && !through(&ruled(RuleTarget::Potential(p.clone()), Take::Avoid, *d), *d).iter().any(|x| x.1 == *p))
        .expect("a potential with a way round a duct");
    let mut c = Chain::new(prj.clone());
    c.step("add_route_rule", json!({ "potential": potential, "avoid": duct.to_string() }));
    let an = Analysis::build(&c.prj);
    let others = |an: &Analysis| through(an, duct).into_iter().filter(|x| x.1 != potential).collect::<Vec<_>>();
    assert!(through(&an, duct).iter().all(|x| x.1 != potential));
    assert_eq!(others(&an), others(&start), "the wires of other potentials stay");
    let wires_in = |an: &Analysis| an.duct_fill.iter().find(|f| f.duct == duct).map_or(0, |f| f.total_wires);
    assert!(wires_in(&an) < wires_in(&start), "the fill follows");
    let listed = c.prepare("list_route_rules", json!({}));
    assert_eq!((listed["rules"][0]["potential"].as_str(), listed["rules"][0].get("wire")), (Some(potential.as_str()), None));
    assert_eq!(listed["problems"], json!([]));

    // Stored: read again as a folder and as one file.
    let id = listed["rules"][0]["id"].as_u64().unwrap();
    for target in [json!({ "class": "control" }), json!({ "all": "cables" }), json!({ "all": "wires" }), json!({ "potential": potential })] {
        let mut args = target.clone();
        args["id"] = json!(id);
        c.step("edit_route_rule", args);
        let (folder, _) = openecraft_core::storage::join(&openecraft_core::storage::split(&c.prj).unwrap()).unwrap();
        let (file, _) = openecraft_core::archive::read_project(c.prj.to_json().as_bytes()).unwrap();
        assert!(folder.layout == c.prj.layout && file.layout == c.prj.layout, "{target}");
    }
    c.step("remove_route_rule", json!({ "id": id }));
    assert!(Analysis::build(&c.prj).wiring == start.wiring);
}

/// Roadmap 2.27, one list: the points of a wire laid by hand are a rule with a place in the list, which decides
/// between them and the rules for cable ducts.
#[test]
fn the_place_of_the_points_in_the_list_decides() {
    use crate::builtin::step_testing::Chain;
    let mut prj = demo().project().unwrap().clone();
    prj.layout.duct_fill_limit = 1000.0;
    let key = "-Q1:2|-K1:1";
    let wire = |prj: &Project| Analysis::build(prj).wiring.into_iter().find(|w| routing3d::wire_key(w) == key).unwrap();
    let potential = wire(&prj).potential.clone();
    let mut c = Chain::new(prj);
    c.step("lay_route", json!({ "key": key, "points": [{ "face": "plate", "x": 130, "y": 230 }, { "face": "plate", "x": 130, "y": 310 }] }));
    let laid = wire(&c.prj);
    let listed = c.prepare("list_route_rules", json!({}))["rules"][0].clone();
    let by_hand = listed["id"].as_u64().unwrap();
    assert_eq!((listed["route"].as_str(), listed.get("wire"), listed["steps"].as_array().unwrap().len()), (Some(key), None, 2), "{listed}");
    assert!((listed["steps"][0]["point"]["at"][0].as_f64().unwrap() - 130.0).abs() < 1.5, "{listed}");
    let mut s = with_project(c.prj.clone());
    assert!(run(&mut s, "edit_route_rule", json!({ "id": by_hand, "all": "wires" })).unwrap_err().to_string().contains("by hand"));
    // Below the points a general rule changes nothing for the wire, above them it leads it.
    let duct = c.prj.layout.enclosures[0].items.iter().filter(|i| i.kind == openecraft_core::panel::ItemKind::Duct).nth(5).unwrap().id;
    c.step("add_route_rule", json!({ "potential": potential, "through": duct.to_string() }));
    assert_eq!(wire(&c.prj).length, laid.length);
    let problems = |c: &mut Chain| c.prepare("list_route_rules", json!({}))["problems"].to_string();
    c.step("move_route_rule", json!({ "id": by_hand, "position": 2 }));
    let led = wire(&c.prj);
    assert!(led.ruled.led && led.route.runs.iter().any(|r| r.duct == duct), "{:?}", led.ruled);
    assert!(problems(&mut c).contains("whose control points are not used"));
    c.step("move_route_rule", json!({ "id": by_hand, "position": 1 }));
    assert_eq!((wire(&c.prj).length, wire(&c.prj).ruled.led), (laid.length, false));
    // Its own rule for a duct goes before its points.
    c.step("add_route_rule", json!({ "wire": key, "through": duct.to_string() }));
    assert_eq!(c.prj.layout.route_rules[1].id, by_hand);
    assert!(wire(&c.prj).ruled.led);
    // Without its points only the rules are left.
    c.step("remove_control_point", json!({ "key": key }));
    assert!(c.prj.layout.route_rules.len() == 2 && c.prj.layout.laid().is_empty());
}

/// All cables are led through a duct and, when the rule says so, out of it; a frozen route is left as it is.
#[test]
fn a_general_rule_leads_the_cables() {
    let mut s = demo();
    let layout = |s: &Session| s.project().unwrap().layout.clone();
    let start = Analysis::build(s.project().unwrap());
    let cables = |an: &Analysis| an.routing.items.iter().filter(|i| i.kind == routing3d::RouteKind::Cable && i.routed() && i.enclosures.contains(&0)).cloned().collect::<Vec<_>>();
    assert!(!cables(&start).is_empty());
    let in_duct = |an: &Analysis, l: &openecraft_core::model::Layout, duct: u64| {
        let pos = openecraft_core::panel::positions(l)[0];
        let runs = |i: &routing3d::RoutedItem| i.stretches().iter().any(|(_, pts)| routing3d::duct_runs(&l.enclosures[0], &pts.iter().map(|q| openecraft_core::parts::vec3::sub(*q, pos)).collect::<Vec<_>>()).iter().any(|r| r.duct == duct && r.to - r.from > 60.0));
        cables(an).iter().filter(|i| runs(i)).map(|i| i.key.clone()).collect::<Vec<_>>()
    };
    let led = |an: &Analysis| cables(an).iter().filter(|i| i.ruled.led).map(|i| i.key.clone()).collect::<Vec<_>>();
    let skipped = |an: &Analysis| cables(an).iter().filter(|i| !i.ruled.skipped.is_empty()).map(|i| i.key.clone()).collect::<Vec<_>>();
    let through = |duct: u64| {
        let mut prj = s.project().unwrap().clone();
        prj.layout.route_rules.push(RouteRule { id: 1, applies_to: RuleTarget::Cables, steps: vec![RouteStep::Object { take: Take::Through, object: duct }], ..Default::default() });
        Analysis::build(&prj)
    };
    let plate = layout(&s).enclosures[0].items.iter().filter(|i| i.kind == openecraft_core::panel::ItemKind::Duct && i.face == openecraft_core::panel::Face::Plate).map(|i| i.id).collect::<Vec<_>>();
    let duct = plate.into_iter().find(|&d| in_duct(&start, &layout(&s), d).is_empty() && !led(&through(d)).is_empty()).expect("a duct a cable can be led through");
    let made = run(&mut s, "add_route_rule", json!({ "all": "cables", "through": duct.to_string() })).unwrap();
    assert_eq!((made["all"].as_str(), made["steps"][0]["take"].as_str()), (Some("cables"), Some("through")));
    let an = Analysis::build(s.project().unwrap());
    assert_eq!(cables(&an).len(), cables(&start).len(), "every cable still has a way");
    assert!(led(&an).iter().all(|k| in_duct(&an, &layout(&s), duct).contains(k)), "{:?} in the duct, {:?} led", in_duct(&an, &layout(&s), duct), led(&an));
    let problems = run(&mut s, "list_route_rules", json!({})).unwrap()["problems"].as_array().unwrap().len();
    assert_eq!(problems, usize::from(!skipped(&an).is_empty()), "one message, however many cables");
    run(&mut s, "edit_route_rule", json!({ "id": made["id"], "through": "", "avoid": duct.to_string() })).unwrap();
    let an = Analysis::build(s.project().unwrap());
    assert!(in_duct(&an, &layout(&s), duct).is_empty() && !led(&an).is_empty());

    // A frozen route stays as it is.
    let key = led(&an)[0].clone();
    let id = made["id"].as_u64().unwrap();
    run(&mut s, "remove_route_rule", json!({ "id": id })).unwrap();
    run(&mut s, "freeze_routes", json!({ "keys": key })).unwrap();
    run(&mut s, "add_route_rule", json!({ "all": "cables", "through": duct.to_string() })).unwrap();
    let an = Analysis::build(s.project().unwrap());
    let kept = an.routing.item(&key).unwrap();
    assert!(kept.status == routing3d::Status::Frozen && kept.ruled.is_empty(), "{:?}", kept.status);
}

#[test]
fn a_general_rule_names_one_thing_that_exists() {
    let mut s = demo();
    let duct = s.project().unwrap().layout.enclosures[0].items.iter().find(|i| i.kind == openecraft_core::panel::ItemKind::Duct).unwrap().id;
    let mut refused = |mut args: Value, text: &str| {
        args["avoid"] = json!(duct.to_string());
        let e = run(&mut s, "add_route_rule", args).unwrap_err();
        assert!(e.contains(text), "{e}");
    };
    refused(json!({}), "applies to one of these");
    refused(json!({ "class": "power", "all": "wires" }), "applies to one of these");
    refused(json!({ "potential": "NONE" }), "No potential NONE");
    refused(json!({ "class": "mains" }), "Unknown class");
    refused(json!({ "class": "fluid" }), "no hoses");
    refused(json!({ "all": "hoses" }), "Not cables or wires");
}

/// The connections of the demo as `list_connections` gives them.
fn connections(s: &mut Session) -> Vec<Value> {
    run(s, "list_connections", json!({})).unwrap().as_array().unwrap().clone()
}

/// Plan 2.29, PR 5: the colour and cross-section of a core row are what the connection it carries reads
/// where its wires set none, and empty values give back those of the designation and the cable.
#[test]
fn the_values_of_a_core_are_read_by_its_connection() {
    let mut s = demo();
    let conn = connections(&mut s).into_iter().find(|c| c["cable"] == "-W1" && c["core"] != "").expect("a connection on a core of -W1");
    let core = conn["core"].as_str().unwrap().to_string();
    let read = |s: &mut Session| connections(s).into_iter().find(|c| c["key"] == conn["key"]).map(|c| (c["color"].clone(), c["cross_section"].clone())).unwrap();
    // The demo's wires set their own values, which come first.
    for w in s.project_mut().unwrap().pages.iter_mut().flat_map(|p| &mut p.wires).filter(|w| conn["wires"].as_array().unwrap().iter().any(|x| x["id"] == w.id)) {
        (w.color, w.cross_section) = (String::new(), String::new());
    }
    let before = read(&mut s);
    assert_eq!(before.0, json!(core), "the colour its designation names");
    let out = run(&mut s, "set_core_values", json!({ "cable": "-W1", "core": core, "color": "VT", "cross_section": "4 mm²" })).unwrap();
    assert_eq!((out["color"].as_str(), out["cross_section"].as_str()), (Some("VT"), Some("4 mm²")));
    assert_eq!(read(&mut s), (json!("VT"), json!("4 mm²")));
    let listed = run(&mut s, "list_cable_cores", json!({ "cable": "-W1" })).unwrap();
    let row = listed["cores"].as_array().unwrap().iter().find(|c| c["core"] == core.as_str()).unwrap().clone();
    assert_eq!((row["color"].as_str(), row["cross_section"].as_str()), (Some("VT"), Some("4 mm²")));
    run(&mut s, "set_core_values", json!({ "cable": "-W1", "core": core, "color": "", "cross_section": "" })).unwrap();
    assert_eq!(read(&mut s), before);
    assert!(run(&mut s, "set_core_values", json!({ "cable": "-W1", "core": "XX", "color": "RD" })).unwrap_err().contains("No core"));
}

/// The cores of a cable twisted with each other (roadmap F06.6): typed or grouped, with the cores when they move, from
/// the part, and in the lists.
#[test]
fn the_cores_of_a_cable_are_twisted_in_pairs() {
    let mut s = demo();
    run(&mut s, "add_cable", json!({ "tag": "-W77", "cores": "WH BN GN YE GNYE" })).unwrap();
    let set = |s: &mut Session, args: Value| {
        let mut args = args;
        args["cable"] = json!("-W77");
        run(s, "set_core_pairs", args).map(|v| v["pairs"].as_str().unwrap().to_string())
    };
    let listed = |s: &mut Session| run(s, "list_cable_cores", json!({ "cable": "-W77" })).unwrap()["cores"].as_array().unwrap().iter().map(|c| c["pair"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(set(&mut s, json!({ "size": 2 })).unwrap(), "1 1 2 2");
    assert_eq!(listed(&mut s), ["1", "1", "2", "2", ""], "the protective conductor is in none");
    assert_eq!(set(&mut s, json!({ "size": 3 })).unwrap(), "1 1 1", "only whole groups");
    assert_eq!(set(&mut s, json!({ "size": 4 })).unwrap(), "1 1 1 1");
    assert_eq!(set(&mut s, json!({ "pairs": "A - A  -" })).unwrap(), "A - A");
    run(&mut s, "move_cable_core", json!({ "cable": "-W77", "core": "GN", "before": "WH" })).unwrap();
    let c = s.project().unwrap().cable("-W77").unwrap().clone();
    assert_eq!((c.cores.as_str(), c.core_pairs.as_str()), ("GN WH BN YE GNYE", "A A"), "the pairs go with their cores");
    for wrong in [json!({}), json!({ "size": 1 }), json!({ "size": 2, "pairs": "1 1" }), json!({ "pairs": "1 1 2 2 3 3" })] {
        assert!(set(&mut s, wrong.clone()).is_err(), "{wrong}");
    }
    assert_eq!(set(&mut s, json!({ "pairs": "" })).unwrap(), "");
    // A connection says the pair of its core.
    run(&mut s, "set_core_pairs", json!({ "cable": "-W1", "size": 2 })).unwrap();
    let cable = s.project().unwrap().cable("-W1").unwrap().clone();
    let on: Vec<Value> = connections(&mut s).into_iter().filter(|c| c["cable"] == "-W1").collect();
    assert!(!on.is_empty() && on.iter().all(|c| c["pair"] == cable.pair_of(c["core"].as_str().unwrap())));
    assert!(on.iter().any(|c| c["pair"] == "1"));
}

/// The part of a cable brings its pairs; one that names none leaves those typed by hand while it has as many cores.
#[test]
fn a_cable_takes_the_pairs_of_its_part() {
    let mut s = demo();
    run(&mut s, "add_cable", json!({ "tag": "-W77", "cores": "1 2 3 4" })).unwrap();
    let part = |number: &str, cores: &str, pairs: &str| {
        let mut p = openecraft_core::parts::Part { number: number.into(), group: "Cables".into(), tech_data: format!("Cores: {cores}"), ..Default::default() };
        if !pairs.is_empty() {
            p.tech_data += &format!("\nCore pairs: {pairs}");
        }
        p
    };
    s.project_mut().unwrap().parts.extend([part("ZZ.2X2", "WH BN GN YE", "1 1 2 2"), part("ZZ.4", "1 2 3 4", ""), part("ZZ.3", "1 2 3", "")]);
    let mut pairs = |number: &str| {
        run(&mut s, "apply_cable_part", json!({ "cable": "-W77", "part": number })).unwrap();
        s.project().unwrap().cable("-W77").unwrap().core_pairs.clone()
    };
    assert_eq!([pairs("ZZ.4"), pairs("ZZ.2X2"), pairs("ZZ.4"), pairs("ZZ.3")], ["", "1 1 2 2", "1 1 2 2", ""]);
}

/// F09.10: which cores the part has, and those of the part the cable lacks; `null` where the part says nothing.
#[test]
fn the_cores_of_a_cable_are_listed_beside_those_of_its_part() {
    let mut s = demo();
    let list = |s: &mut Session| run(s, "list_cable_cores", json!({ "cable": "-W1" })).unwrap();
    let listed = list(&mut s);
    assert!(listed["cores"].as_array().unwrap().iter().all(|c| c["in_part"] == true) && listed["missing"] == json!([]), "{listed}");
    run(&mut s, "set_cable", json!({ "cable": "-W1", "cores": "BN BK GY VT" })).unwrap();
    let listed = list(&mut s);
    let vt = listed["cores"].as_array().unwrap().iter().find(|c| c["core"] == "VT").unwrap();
    assert_eq!((&vt["in_part"], &listed["missing"]), (&json!(false), &json!(["GNYE"])));
    let mut prj = s.project().unwrap().clone();
    prj.cables.iter_mut().find(|c| c.tag == "-W1").unwrap().part.clear();
    let listed = list(&mut with_project(prj));
    assert!(listed["missing"].is_null() && listed["cores"][0]["in_part"].is_null(), "{listed}");
}

/// Plan 2.29, PR 5: `generate_lines` puts connections without a cable on new cables, one core each, the
/// cores are no longer unused, a dry run changes nothing and a second run finds nothing left.
#[test]
fn lines_are_generated_for_connections_without_a_cable_and_their_cores_are_used() {
    let mut s = demo();
    let bare: Vec<Value> = connections(&mut s).into_iter().filter(|c| c["cable"] == "" && c["from"]["symbol"] != c["to"]["symbol"]).collect();
    let keys: Vec<String> = bare.iter().take(3).map(|c| c["key"].as_str().unwrap().to_string()).collect();
    assert!(!keys.is_empty(), "the demo has connections without a cable");
    let before = serde_json::to_value(s.project().unwrap()).unwrap();
    let dry = run(&mut s, "generate_lines", json!({ "connections": keys.join(" "), "dry_run": true })).unwrap();
    assert_eq!(serde_json::to_value(s.project().unwrap()).unwrap(), before, "a dry run changes nothing");
    let made = run(&mut s, "generate_lines", json!({ "connections": keys.join(" ") })).unwrap();
    assert_eq!(made, dry);
    let cables = made["cables"].as_array().unwrap();
    let carried: Vec<String> = cables.iter().flat_map(|c| c["connections"].as_array().unwrap().iter().map(|k| k.as_str().unwrap().to_string())).collect();
    assert_eq!(carried.len(), keys.len());
    for c in connections(&mut s).into_iter().filter(|c| keys.iter().any(|k| c["key"] == k.as_str())) {
        assert!(cables.iter().any(|m| m["cable"] == c["cable"]), "{c}");
    }
    let tag = cables[0]["cable"].as_str().unwrap();
    let unused = run(&mut s, "unused_cores", json!({ "cable": tag })).unwrap();
    assert_eq!(unused["unused"], json!([]), "every core carries a connection");
    let again = run(&mut s, "generate_lines", json!({ "connections": keys.join(" ") })).unwrap();
    assert_eq!(again["cables"], json!([]), "nothing left without a cable");
    assert!(run(&mut s, "generate_lines", json!({ "connections": "999:0-998:0" })).unwrap_err().contains("No connection"));
    // Without keys only connections between devices of different locations qualify.
    let all = run(&mut s, "generate_lines", json!({ "dry_run": true })).unwrap();
    for c in all["cables"].as_array().unwrap() {
        let place = |t: &Value| openecraft_core::model::structure::Dt::parse(t.as_str().unwrap()).location;
        assert_ne!(place(&c["from"]), place(&c["to"]), "{c}");
    }
}

/// F09.7: only generated cables are deleted or kept, and a run takes one kind of scope.
#[test]
fn generated_cables_are_told_from_those_made_by_hand() {
    let mut s = demo();
    let key = connections(&mut s).into_iter().find(|c| c["cable"] == "" && c["from"]["symbol"] != c["to"]["symbol"]).unwrap()["key"].clone();
    let made = run(&mut s, "generate_lines", json!({ "connections": key })).unwrap();
    let tag = made["cables"][0]["cable"].as_str().unwrap().to_string();
    let generated = |s: &mut Session| run(s, "list_cables", json!({})).unwrap().as_array().unwrap().iter().filter(|c| c["generated"] == true).map(|c| c["cable"].clone()).collect::<Vec<_>>();
    assert_eq!(generated(&mut s), [json!(tag)]);
    assert!(run(&mut s, "delete_generated_cables", json!({ "cables": "-W1" })).unwrap_err().contains("not generated"));
    assert!(run(&mut s, "generate_lines", json!({ "connections": key, "devices": "-M1" })).unwrap_err().contains("not several"));
    assert!(run(&mut s, "generate_lines", json!({ "devices": "-NOPE1" })).unwrap_err().contains("No device"));
    assert_eq!(run(&mut s, "keep_generated_cables", json!({ "cables": tag })).unwrap()["kept"], json!([tag]));
    assert_eq!(run(&mut s, "delete_generated_cables", json!({})).unwrap()["deleted"], json!([]));
    assert!(s.project().unwrap().cable(&tag).is_some());
}

/// F09.7: a released page does not refuse a run over other pages: the connections that end on it are
/// left out and counted, the generated cables it shows stay.
#[test]
fn cables_are_generated_beside_a_released_page() {
    let mut s = demo();
    let bare: Vec<Value> = connections(&mut s).into_iter().filter(|c| c["cable"] == "" && c["from"]["symbol"] != c["to"]["symbol"]).collect();
    let keys = bare.iter().map(|c| c["key"].as_str().unwrap()).collect::<Vec<_>>().join(" ");
    let free = run(&mut s, "generate_lines", json!({ "connections": keys, "dry_run": true })).unwrap();
    let prj = s.project_mut().unwrap();
    let pages: BTreeSet<usize> = (0..prj.pages.len()).filter(|&i| bare.iter().any(|c| ["from", "to"].iter().any(|end| prj.pages[i].symbols.iter().any(|x| c[*end]["symbol"] == x.id)))).collect();
    let locked = *pages.first().unwrap();
    assert!(pages.len() > 1);
    prj.pages[locked].locked = true;
    let before = prj.pages[locked].clone();
    let out = run(&mut s, "generate_lines", json!({ "connections": keys })).unwrap();
    let carried = |v: &Value| v["cables"].as_array().unwrap().iter().map(|c| c["connections"].as_array().unwrap().len()).sum::<usize>();
    let held = out["connections_on_released_pages"].as_u64().unwrap() as usize;
    assert!(held > 0 && carried(&out) > 0);
    assert!(held + carried(&out) >= carried(&free), "none is lost without a word");
    assert!(s.project().unwrap().pages[locked] == before);
    // Released after the run: its cables stay, also when all are to go.
    let other = *pages.last().unwrap();
    s.project_mut().unwrap().pages[other].locked = true;
    let gone = run(&mut s, "delete_generated_cables", json!({})).unwrap();
    assert!(!gone["released"].as_array().unwrap().is_empty(), "{gone}");
    assert_eq!(run(&mut s, "keep_generated_cables", json!({})).unwrap()["released"], gone["released"]);
}

/// F09.7 to F09.9: generated, numbered and given parts in one step; the settings are refused when wrong.
#[test]
fn one_run_generates_numbers_and_selects() {
    let mut s = demo();
    let key = connections(&mut s).into_iter().find(|c| c["cable"] == "" && c["from"]["symbol"] != c["to"]["symbol"]).unwrap()["key"].clone();
    assert!(run(&mut s, "cable_selection", json!({ "list": ["NOPE"] })).unwrap_err().contains("No part"));
    assert!(run(&mut s, "cable_selection", json!({ "list": [{ "part": "GEN.CBL-5G2.5", "max_voltage": -1 }] })).unwrap_err().contains("voltage"));
    assert!(run(&mut s, "cable_selection", json!({ "list": [{ "part": "GEN.CBL-5G2.5", "max_voltage": "300 V" }] })).unwrap_err().contains("voltage"));
    assert!(run(&mut s, "cable_selection", json!({ "list": [{ "part": "GEN.CBL-5G2.5", "voltage": 300 }] })).unwrap_err().contains("Unknown parameter"));
    let set = run(&mut s, "cable_selection", json!({ "list": ["GEN.CBL-NYY-12X2.5"], "spares": 2 })).unwrap();
    assert_eq!(set, run(&mut s, "cable_selection", json!({})).unwrap());
    let args = |dry: bool| json!({ "connections": key, "number": true, "select": true, "dry_run": dry });
    let dry = run(&mut s, "generate_lines", args(true)).unwrap();
    let made = run(&mut s, "generate_lines", args(false)).unwrap();
    assert_eq!(made, dry);
    assert_eq!((made["parts"][0]["part"].as_str(), made["parts"][0]["cores_needed"].as_u64()), (Some("GEN.CBL-NYY-12X2.5"), Some(3)));
    let tag = made["parts"][0]["cable"].as_str().unwrap();
    assert_eq!(s.project().unwrap().cable(tag).unwrap().part, "GEN.CBL-NYY-12X2.5");
    run(&mut s, "set_cable", json!({ "cable": tag, "manual_part": true })).unwrap();
    assert_eq!(run(&mut s, "select_cable_parts", json!({})).unwrap()["cables"], json!([]));
}

/// Plan 2.29, PR 5: `select_line` takes the first part of the list with enough cores for the used
/// cores and spares, the cores keep their connections, and `unused_cores` lists the rest.
#[test]
fn a_line_takes_the_first_part_with_enough_cores_and_keeps_its_connections() {
    let mut s = demo();
    let (k1, _) = two_keys(&mut s);
    for (number, cores) in [("TWO", "1 2"), ("THREE", "1 2 3"), ("FIVE", "1 2 3 4 5")] {
        s.project_mut().unwrap().parts.push(openecraft_core::parts::Part { number: number.into(), group: "Cables".into(), type_number: number.into(), tech_data: format!("Cores: {cores}"), ..Default::default() });
    }
    let id = s.project_mut().unwrap().new_id();
    s.project_mut().unwrap().cables.push(Cable { id, tag: "-W77".into(), cores: "A B C D E F G H".into(), ..Default::default() });
    run(&mut s, "assign_core", json!({ "cable": "-W77", "core": "G", "connection": k1 })).unwrap();
    let unused = run(&mut s, "unused_cores", json!({ "cable": "-W77" })).unwrap();
    assert_eq!(unused["unused"].as_array().unwrap().len(), 7);
    let before = serde_json::to_value(s.project().unwrap()).unwrap();
    let dry = run(&mut s, "select_line", json!({ "cable": "-W77", "parts": "TWO THREE FIVE", "spares": 2, "dry_run": true })).unwrap();
    assert_eq!((dry["part"].as_str(), dry["cores_needed"].as_u64()), (Some("THREE"), Some(3)));
    assert_eq!(serde_json::to_value(s.project().unwrap()).unwrap(), before);
    run(&mut s, "select_line", json!({ "cable": "-W77", "parts": "TWO THREE FIVE", "spares": 2 })).unwrap();
    let c = s.project().unwrap().cable("-W77").unwrap();
    assert_eq!((c.part.as_str(), c.cores.as_str()), ("THREE", "1 2 3"));
    assert_eq!(c.core_rows.iter().find(|r| r.connection.is_some()).map(|r| (r.name.as_str(), r.connection.unwrap().to_string())), Some(("1", k1.clone())));
    assert!(run(&mut s, "select_line", json!({ "cable": "-W77", "parts": "TWO", "spares": 5 })).unwrap_err().contains("No cable part"));
    assert!(run(&mut s, "select_line", json!({ "cable": "-W77", "parts": "NOPE" })).unwrap_err().contains("No part"));
}

/// The refusal names what no part of the list has, not always the cores.
#[test]
fn a_line_without_a_part_says_what_is_missing() {
    let mut s = demo();
    let (key, _) = two_keys(&mut s);
    s.project_mut().unwrap().parts.push(openecraft_core::parts::Part { number: "THIN".into(), group: "Cables".into(), voltage: "24 V".into(), tech_data: "Cores: 1 2 3\nCross-section: 1.5 mm²".into(), ..Default::default() });
    let id = s.project_mut().unwrap().new_id();
    s.project_mut().unwrap().cables.push(Cable { id, tag: "-W79".into(), cores: "1 2 3".into(), cross_section: "2.5 mm²".into(), ..Default::default() });
    run(&mut s, "assign_core", json!({ "cable": "-W79", "core": "1", "connection": key })).unwrap();
    let refused = |s: &mut Session, spares: u32| run(s, "select_line", json!({ "cable": "-W79", "parts": "THIN", "spares": spares })).unwrap_err();
    assert_eq!(refused(&mut s, 1), "No cable part of the list with 2 cores has at least 2.5 mm²");
    assert_eq!(refused(&mut s, 8), "No cable part of the list has 9 cores");
}

/// Without a list no thinner cable than the planned one is taken, and blank parameters count as missing.
#[test]
fn a_line_selected_without_a_list_keeps_the_cross_section() {
    let mut s = demo();
    let id = s.project_mut().unwrap().new_id();
    s.project_mut().unwrap().cables.push(Cable { id, tag: "-W78".into(), cores: "1 2 3".into(), cross_section: "2.5 mm²".into(), ..Default::default() });
    let out = run(&mut s, "select_line", json!({ "cable": "-W78", "spares": 3, "dry_run": true })).unwrap();
    let number = out["part"].as_str().unwrap().to_string();
    let part = s.project().unwrap().parts.iter().chain(openecraft_core::parts::catalog().iter()).find(|p| p.number == number).cloned().unwrap();
    assert_eq!(part.tech_value("Cross-section"), Some("2.5 mm²"), "{number}");
    let blank = run(&mut s, "select_line", json!({ "cable": "-W78", "parts": " ", "spares": 3, "dry_run": true })).unwrap();
    assert_eq!(blank, out);
    let all = run(&mut s, "generate_lines", json!({ "dry_run": true })).unwrap();
    assert_eq!(run(&mut s, "generate_lines", json!({ "connections": "", "dry_run": true })).unwrap(), all);
}

#[test]
fn door_crossings_are_stored_listed_and_lead_the_wires() {
    let mut s = demo();
    let before = Analysis::build(s.project().unwrap());
    let c = run(&mut s, "add_door_crossing", json!({ "enclosure": "+CAB1", "y": 700 })).unwrap();
    assert_eq!(c, json!({ "enclosure": "+CAB1", "id": c["id"], "name": "C1", "leaf": 1, "y": 700.0, "width": 50.0, "length": 0.0, "kind": "any", "classes": [] }));
    let d = run(&mut s, "add_door_crossing", json!({ "enclosure": "+CAB1", "y": 400, "leaf": 1, "width": 30, "length": 200, "kind": "wires", "classes": "signal, control", "name": "Signals" })).unwrap();
    assert_eq!((&d["name"], &d["kind"], &d["classes"], d["length"].as_f64()), (&json!("Signals"), &json!("wires"), &json!(["signal", "control"]), Some(200.0)));
    // Every wire over the hinge runs through one of them, and none did before.
    let after = Analysis::build(s.project().unwrap());
    let heights = |an: &Analysis| an.wiring.iter().filter(|w| !w.on_door()).flat_map(|w| [&w.door_routes.0, &w.door_routes.1]).flatten().map(|r| r.points.last().unwrap().y).collect::<Vec<_>>();
    let through = |y: f32| (674.9..=725.1).contains(&y) || (384.9..=415.1).contains(&y);
    assert!(!heights(&before).is_empty() && !heights(&before).into_iter().all(through), "{:?}", heights(&before));
    assert!(heights(&after).into_iter().all(through), "{:?}", heights(&after));

    let edit = |s: &mut Session, args: Value| {
        let mut all = json!({ "enclosure": "+CAB1", "id": d["id"] });
        all.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        run(s, "edit_door_crossing", all)
    };
    let e = edit(&mut s, json!({ "y": 690, "classes": "" })).unwrap();
    assert_eq!((e["y"].as_f64(), &e["classes"], &e["name"], &e["width"]), (Some(690.0), &json!([]), &d["name"], &d["width"]));
    let list = run(&mut s, "list_door_crossings", json!({ "enclosure": "+CAB1" })).unwrap();
    assert_eq!((list["crossings"].as_array().unwrap().len(), &list["problems"]), (2, &json!(["+CAB1: the door crossings C1 and Signals of door leaf 1 overlap"])));

    assert!(edit(&mut s, json!({ "leaf": 2 })).unwrap_err().contains("no door leaf 2"));
    assert!(edit(&mut s, json!({ "leaf": 0 })).is_err() && edit(&mut s, json!({ "width": 0 })).is_err() && edit(&mut s, json!({ "kind": "pipes" })).is_err());
    assert!(edit(&mut s, json!({ "id": 0 })).unwrap_err().contains("No door crossing 0"));
    run(&mut s, "set_enclosure", json!({ "enclosure": "+CAB1", "door_leaves": "2" })).unwrap();
    assert!(run(&mut s, "add_door_crossing", json!({ "enclosure": "+CAB1", "y": 100 })).unwrap_err().contains("2 leaves"));
    edit(&mut s, json!({ "leaf": 2 })).unwrap();
    assert_eq!(run(&mut s, "list_door_crossings", json!({})).unwrap()["problems"], json!([]));
    run(&mut s, "remove_door_crossing", json!({ "enclosure": "+CAB1", "id": c["id"] })).unwrap();
    assert_eq!(s.project().unwrap().layout.enclosures[0].door_crossings.len(), 1);
}

#[test]
fn a_routing_rule_names_a_door_crossing() {
    let mut s = demo();
    let ids: Vec<u64> = [200, 700].map(|y| run(&mut s, "add_door_crossing", json!({ "enclosure": "+CAB1", "y": y, "width": 40 })).unwrap()["id"].as_u64().unwrap()).into();
    let an = Analysis::build(s.project().unwrap());
    let height = |an: &Analysis, key: &str| {
        let w = an.wiring.iter().find(|w| routing3d::wire_key(w) == key).unwrap();
        w.door_routes.0.as_ref().or(w.door_routes.1.as_ref()).unwrap().points.last().unwrap().y
    };
    let to_door = |w: &&openecraft_core::panel::RoutedWire| w.cable.is_empty() && !w.on_door() && w.door.0.is_some() != w.door.1.is_some();
    let key = an.wiring.iter().find(to_door).map(routing3d::wire_key).unwrap();
    let inside = an.wiring.iter().find(|w| w.cable.is_empty() && w.door == (None, None)).map(routing3d::wire_key).unwrap();
    for (id, y) in ids.iter().zip([200.0, 700.0]) {
        let rule = run(&mut s, "add_route_rule", json!({ "wire": key, "through": id.to_string() })).unwrap();
        assert_eq!((&rule["steps"][0]["object"], &rule["steps"][0]["enclosure"]), (&json!(id), &json!("+CAB1")));
        assert!(rule["steps"][0]["name"].as_str().unwrap().contains("door crossing C"), "{rule}");
        assert!((height(&Analysis::build(s.project().unwrap()), &key) - y).abs() <= 20.1);
        assert_eq!(run(&mut s, "list_route_rules", json!({})).unwrap()["problems"], json!([]));
        run(&mut s, "remove_route_rule", json!({ "id": rule["id"] })).unwrap();
    }
    // For a wire that does not run to the door, and of a crossing taken away.
    run(&mut s, "add_route_rule", json!({ "wire": inside, "through": ids[0].to_string() })).unwrap();
    let told = |s: &mut Session| run(s, "list_route_rules", json!({})).unwrap()["problems"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect::<Vec<_>>();
    let said = told(&mut s);
    assert!(said.len() == 1 && said[0].contains("does not run over the door hinge of the door crossing C1 (+CAB1), step 1 is skipped"), "{said:?}");
    run(&mut s, "remove_door_crossing", json!({ "enclosure": "+CAB1", "id": ids[0] })).unwrap();
    assert_eq!(told(&mut s), ["Routing rule 1: the cable duct, routing path or door crossing of step 1 is gone, the step is skipped"]);
}

#[test]
fn a_new_door_crossing_takes_a_free_name() {
    let mut s = demo();
    let first = run(&mut s, "add_door_crossing", json!({ "enclosure": "+CAB1", "y": 100 })).unwrap();
    run(&mut s, "add_door_crossing", json!({ "enclosure": "+CAB1", "y": 200 })).unwrap();
    run(&mut s, "remove_door_crossing", json!({ "enclosure": "+CAB1", "id": first["id"] })).unwrap();
    let third = run(&mut s, "add_door_crossing", json!({ "enclosure": "+CAB1", "y": 300 })).unwrap();
    assert_eq!(third["name"], "C1", "C2 is still there");
}

#[test]
fn a_door_crossing_keeps_its_hinge_when_hinge_and_leaves_change_in_one_step() {
    let mut s = demo();
    let set = |s: &mut Session, leaves: &str, hinge: &str| {
        run(s, "set_enclosure", json!({ "enclosure": "+CAB1", "door_leaves": leaves, "door_hinge": hinge })).unwrap();
        s.project().unwrap().layout.enclosures[0].door_crossings.iter().map(|c| c.leaf).collect::<Vec<_>>()
    };
    set(&mut s, "1", "left");
    run(&mut s, "add_door_crossing", json!({ "enclosure": "+CAB1", "y": 300 })).unwrap();
    // On the left hinge, which is that of the left one of two leaves.
    assert_eq!(set(&mut s, "2", "right"), [0]);
    run(&mut s, "add_door_crossing", json!({ "enclosure": "+CAB1", "y": 300, "leaf": 2 })).unwrap();
    // One leaf hinged on the right: the crossing of the right leaf stays, that of the left one has no hinge.
    assert_eq!(set(&mut s, "1", "right"), [1, 0]);
}

/// #1681: a wire that its own rule leads was said to run to the door because it has control points too.
#[test]
fn only_a_wire_to_the_door_is_said_to_run_there() {
    let mut s = demo();
    let said = |s: &Session, key: &str| {
        let an = Analysis::build(s.project().unwrap());
        let problem = an.routing.item(key).unwrap().control_error.clone();
        (problem, an.routing.problems.iter().filter(|p| p.message.contains("runs to the door")).count())
    };
    let ruled = "-K1:84|-A1:I0.2";
    run(&mut s, "lay_route", json!({ "key": ruled, "points": [{ "face": "plate", "x": 330, "y": 480 }] })).unwrap();
    assert_eq!(said(&s, ruled), (None, 0));
    let duct = s.project().unwrap().layout.enclosures[0].items.iter().find(|i| i.kind == panel::ItemKind::Duct && i.w > i.h && i.y > 400.0).unwrap().id;
    run(&mut s, "add_route_rule", json!({ "wire": ruled, "through": duct.to_string() })).unwrap();
    assert_eq!(said(&s, ruled), (None, 0));
    let rules = run(&mut s, "list_route_rules", json!({})).unwrap();
    assert!(rules.to_string().contains("whose control points are not used"), "{rules}");
    // From one device on the door to another: its points in the cabinet cannot lead it.
    let an = Analysis::build(s.project().unwrap());
    let on_door = an.wiring.iter().find(|w| w.door.0.is_some() && w.door.1.is_some()).map(routing3d::wire_key).unwrap();
    let prj = s.project_mut().unwrap();
    let points = prj.layout.control(ruled).unwrap().points;
    prj.edit_control(&on_door, |c| c.points = points);
    let (problem, count) = said(&s, &on_door);
    assert!(problem.is_some_and(|p| p.contains("runs to the door")) && count == 1);
}

/// Plan 2.29, PR 4: a hose line's cores carry hoses, which take its tag as their number (with the core
/// where it has several), and refuse electrical connections; a cable refuses a hose.
#[test]
fn a_hose_line_carries_hoses_and_numbers_them() {
    let mut s = with_project((openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == "pneumatic_press").unwrap().build)());
    let hoses = |s: &mut Session| run(s, "list_hoses", json!({})).unwrap()["hoses"].as_array().unwrap().clone();
    let first = hoses(&mut s)[0].clone();
    let key = first["key"].as_str().unwrap().to_string();
    let wire = connections(&mut s)[0]["key"].as_str().unwrap().to_string();
    let made = run(&mut s, "add_cable", json!({ "tag": "-H1", "cores": "1 2", "media": "hose" })).unwrap();
    assert_eq!(made["media"], "hose");
    assert!(run(&mut s, "assign_core", json!({ "cable": "-H1", "core": "2", "connection": wire })).unwrap_err().contains("No hose"));
    run(&mut s, "assign_core", json!({ "cable": "-H1", "core": "1", "connection": key })).unwrap();
    let number = |s: &mut Session| hoses(s).into_iter().find(|h| h["key"] == key.as_str()).unwrap()["number"].clone();
    assert_eq!(number(&mut s), "-H1:1");
    run(&mut s, "set_cable", json!({ "cable": "-H1", "cores": "1" })).unwrap();
    assert_eq!(number(&mut s), "-H1");
    assert_eq!(run(&mut s, "list_cable_cores", json!({ "cable": "-H1" })).unwrap()["media"], "hose");
    run(&mut s, "add_cable", json!({ "tag": "-W90", "cores": "1" })).unwrap();
    assert!(run(&mut s, "assign_core", json!({ "cable": "-W90", "core": "1", "connection": key })).unwrap_err().contains("No connection"));
    assert!(run(&mut s, "set_cable", json!({ "cable": "-H1", "media": "rope" })).unwrap_err().contains("Unknown line medium"));
    // Back to a cable, the hose keeps the number of its net.
    run(&mut s, "set_cable", json!({ "cable": "-H1", "media": "cable" })).unwrap();
    assert_eq!(number(&mut s), first["number"]);
    let prj = s.project().unwrap();
    assert_eq!(Project::from_json(&prj.to_json()).unwrap().cable("-H1"), prj.cable("-H1"));
}

/// `follow_route` with `stretch` lays a route beside a further one behind where it leaves the first (#1518), and
/// `list_route_rules` shows both steps beside other routes in one rule.
#[test]
fn a_route_follows_a_further_route_by_command() {
    let mut s = demo();
    let (l, f, m) = ("-K1:2|-X1:1", "-K1:4|-X1:2", "-K1:6|-X1:3");
    let at = |x: f64, y: f64| json!({ "enclosure": "+CAB1", "face": "plate", "x": x, "y": y });
    for (key, points) in [(l, [(140.0, 460.0), (300.0, 460.0)]), (m, [(420.0, 460.0), (420.0, 560.0)])] {
        for (x, y) in points {
            run(&mut s, "add_control_point", json!({ "key": key, "enclosure": "+CAB1", "face": "plate", "x": x, "y": y })).unwrap();
        }
    }
    run(&mut s, "follow_route", json!({ "key": f, "leader": l, "from": at(140.0, 460.0), "to": at(300.0, 460.0) })).unwrap();
    assert!(run(&mut s, "follow_route", json!({ "key": f, "leader": m, "stretch": 2 })).unwrap_err().contains("(from)"));
    assert!(run(&mut s, "follow_route", json!({ "key": f, "leader": m, "stretch": 3, "from": at(420.0, 460.0) })).unwrap_err().contains("no stretch 3"));
    let out = run(&mut s, "follow_route", json!({ "key": f, "leader": m, "stretch": 2, "from": at(420.0, 460.0), "to": at(420.0, 560.0) })).unwrap();
    assert_eq!((&out["follows"], &out["further"]), (&json!(l), &json!([m])), "{out}");
    let rules = run(&mut s, "list_route_rules", json!({})).unwrap();
    let rule = rules["rules"].as_array().unwrap().iter().find(|r| r["route"] == json!(f)).unwrap().clone();
    let besides: Vec<&Value> = rule["steps"].as_array().unwrap().iter().filter_map(|s| s.get("beside")).collect();
    assert_eq!(besides, [&json!(l), &json!(m)], "{rule}");
    // Without leader, from and to the further stretch goes, the first one stays.
    let out = run(&mut s, "follow_route", json!({ "key": f, "stretch": 2 })).unwrap();
    assert_eq!((&out["follows"], out.get("further")), (&json!(l), None), "{out}");
}

/// A wire beside one route and further on beside another one, laid by command as in
/// `a_wire_follows_one_route_and_further_on_another_one` (#1688).
fn beside_two() -> (Session, [&'static str; 3]) {
    let (lead, first, second) = ("-K1:2|-X1:1", "-K1:4|-X1:2", "-K1:6|-X1:3");
    let mut s = demo();
    let plate = |x: f32, y: f32| json!({ "enclosure": "+CAB1", "face": "plate", "x": x, "y": y });
    for (key, points) in [(lead, &[(140.0, 460.0), (300.0, 460.0), (300.0, 560.0)][..]), (second, &[(420.0, 460.0), (420.0, 560.0)])] {
        for &(x, y) in points {
            let mut a = plate(x, y);
            a["key"] = json!(key);
            run(&mut s, "add_control_point", a).unwrap();
        }
    }
    run(&mut s, "follow_route", json!({ "key": first, "leader": lead })).unwrap();
    run(&mut s, "follow_route", json!({ "key": first, "from": plate(140.0, 460.0), "to": plate(300.0, 460.0) })).unwrap();
    let out = run(&mut s, "follow_route", json!({ "key": first, "stretch": 2, "leader": second, "from": plate(420.0, 460.0), "to": plate(420.0, 560.0) })).unwrap();
    assert_eq!((out["follows"].clone(), out["further"].clone()), (json!(lead), json!([second])));
    (s, [lead, first, second])
}

#[test]
fn a_further_stretch_beside_another_route_by_command() {
    let (mut s0, [lead, first, second]) = beside_two();
    // Every stretch beside another route is a step of the rule that lays the wire.
    let rules = run(&mut s0, "list_route_rules", json!({})).unwrap();
    let rule = rules["rules"].as_array().unwrap().iter().find(|r| r["route"] == json!(first)).unwrap().clone();
    let besides: Vec<Value> = rule["steps"].as_array().unwrap().iter().filter_map(|st| st.get("beside").cloned()).collect();
    assert_eq!(besides, [json!(lead), json!(second)], "{rule}");
    assert!(rule["steps"].as_array().unwrap().iter().filter(|st| st.get("beside").is_some()).all(|st| !st["from"].is_null() && !st["to"].is_null()), "{rule}");
    assert!(run(&mut s0, "follow_route", json!({ "key": first, "stretch": 0, "leader": second })).unwrap_err().contains("no stretch 0"));
    // Another route for the first stretch, named with its places or its number, keeps the further one.
    let other = "-Q1:2|-K1:1";
    for extra in [json!({ "stretch": 1 }), json!({ "from": {} }), json!({ "to": { "enclosure": "+CAB1", "face": "plate", "x": 300, "y": 460 } })] {
        let (mut s, _) = beside_two();
        let mut a = json!({ "key": first, "leader": other });
        a.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        let out = run(&mut s, "follow_route", a).unwrap();
        assert_eq!((out["follows"].clone(), out["further"].clone()), (json!(other), json!([second])), "{extra}");
    }
    // A leader alone replaces the whole way.
    let (mut s, _) = beside_two();
    let out = run(&mut s, "follow_route", json!({ "key": first, "leader": other })).unwrap();
    assert!(out["follows"] == json!(other) && out.get("further").is_none(), "{out}");
    // The further stretch without leader and places is removed; the first one stays.
    let (mut s, _) = beside_two();
    let out = run(&mut s, "follow_route", json!({ "key": first, "stretch": 2 })).unwrap();
    assert!(out["follows"] == json!(lead) && out.get("further").is_none(), "{out}");
    let c = s.project().unwrap().layout.control(first).unwrap();
    assert!(c.then.is_empty() && c.follow.as_deref() == Some(lead), "{c:?}");
}

#[test]
fn a_new_cable_has_only_the_data_given() {
    let mut s = new_session();
    let bare = run(&mut s, "add_cable", json!({ "tag": "-W5" })).unwrap();
    assert_eq!((bare["cores"].as_str(), bare["cross_section"].as_str()), (Some(""), Some("")));
    let part = run(&mut s, "add_cable", json!({ "part": "GEN.CBL-4G1.5" })).unwrap();
    assert!(!part["cores"].as_str().unwrap().is_empty() && part["cross_section"].as_str().unwrap().contains("1.5"), "{part}");
    let given = run(&mut s, "add_cable", json!({ "cores": "1 2", "cross_section": "0.75 mm²" })).unwrap();
    assert_eq!((given["cores"].as_str(), given["cross_section"].as_str()), (Some("1 2"), Some("0.75 mm²")));
}

#[test]
fn removed_cores_take_their_rows_along() {
    let mut s = new_session();
    run(&mut s, "add_cable", json!({ "tag": "-W5", "cores": "1 2 3 4 5" })).unwrap();
    for core in ["2", "4", "5"] {
        run(&mut s, "set_core_values", json!({ "cable": "-W5", "core": core, "cross_section": "2.5 mm²" })).unwrap();
    }
    let answer = run(&mut s, "set_cable", json!({ "cable": "-W5", "cores": "1 2 3" })).unwrap();
    assert!(answer.get("removed_cores_in_use").is_none(), "{answer}");
    let rows = |s: &Session| s.project().unwrap().cable("-W5").unwrap().core_rows.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    assert_eq!(rows(&s), ["2"]);
}

#[test]
fn a_deleted_cable_leaves_its_wires() {
    let mut s = demo();
    let wires = |s: &Session| s.project().unwrap().pages.iter().flat_map(|p| &p.wires).filter(|w| w.cable == "-W1").count();
    let (carried, all) = (wires(&s), s.project().unwrap().pages.iter().map(|p| p.wires.len()).sum::<usize>());
    assert!(carried > 0);
    let answer = run(&mut s, "delete_cable", json!({ "cable": "-W1" })).unwrap();
    assert_eq!((answer["deleted"].as_str(), answer["wires_released"].as_u64()), (Some("-W1"), Some(carried as u64)));
    assert_eq!((wires(&s), s.project().unwrap().pages.iter().map(|p| p.wires.len()).sum::<usize>()), (0, all));
    assert!(s.project().unwrap().cable("-W1").is_none());
    assert!(run(&mut s, "delete_cable", json!({ "cable": "-W1" })).unwrap_err().contains("-W1"));
}

/// #2685: a cable between two enclosures in no common room has a status of its own, and its known part is
/// not given as its length.
#[test]
fn a_cable_between_enclosures_in_no_common_room_is_partly_routed() {
    let mut s = new_session();
    let page = s.project().unwrap().pages[0].name.clone();
    for (tag, x) in [("-K1", 40), ("-K2", 120)] {
        run(&mut s, "place_symbol", json!({ "page": page, "symbol": "coil", "x": x, "y": 100, "tag": tag })).unwrap();
    }
    run(&mut s, "add_cable", json!({ "tag": "-W1", "cores": "1" })).unwrap();
    run(&mut s, "add_wire", json!({ "page": page, "points": [[40, 96], [40, 60], [120, 60], [120, 96]] })).unwrap();
    run(&mut s, "add_cable_definition", json!({ "page": page, "cable": "-W1", "points": [[20, 80], [60, 80]] })).unwrap();
    for (name, tag) in [("+Z1", "-K1"), ("+Z2", "-K2")] {
        run(&mut s, "add_enclosure", json!({ "name": name, "system": "compact", "width": 400, "height": 600, "depth": 200 })).unwrap();
        run(&mut s, "place_cabinet_device", json!({ "enclosure": name, "tag": tag, "x": 200, "y": 300 })).unwrap();
    }
    let list = run(&mut s, "list_routing", json!({ "kind": "cable" })).unwrap();
    let it = &list["items"][0];
    let part = it["part_length_mm"].as_f64().unwrap();
    assert!(part > 500.0 && it["length_mm"].is_null() && it["cut_mm"].is_null(), "{it}");
    assert_eq!(it["status"], format!("partly routed: {part:.0} mm to the cable entries"));
    let shown = run(&mut s, "show_route", json!({ "key": "-W1" })).unwrap();
    assert!(shown["length_mm"].is_null() && shown["part_length_mm"] == it["part_length_mm"], "{shown}");
    // Both in one room: the whole length.
    let prj = s.project_mut().unwrap();
    let room = panel::new_room(prj, "+ROOM1", 4000.0, 3000.0, 2800.0);
    prj.layout.enclosures.push(room);
    for (c, x) in [(0, 500.0), (1, 2500.0)] {
        panel::set_room(prj, c, Some(2), Some(panel::SitePlace { x, z: 0.0, angle: 0.0 })).unwrap();
    }
    let list = run(&mut s, "list_routing", json!({ "kind": "cable" })).unwrap();
    let it = &list["items"][0];
    assert!(it["status"] == "routed" && it["part_length_mm"].is_null() && it["length_mm"].as_f64().unwrap() > 2000.0, "{it}");
}

/// Issue #2749: a cable shield symbol as the command line and AI agents place it.
#[test]
fn a_shield_point_is_placed_and_bound() {
    let mut s = demo();
    let page = s.project().unwrap().pages[1].name.clone();
    run(&mut s, "set_cable_shield", json!({ "cable": "-W1", "shielded": true })).unwrap();
    let cables = |s: &Session| s.project().unwrap().cables.clone();
    let was = cables(&s);
    assert!(run(&mut s, "place_symbol", json!({ "page": page, "symbol": "cable_shield", "x": 20, "y": 20, "tag": "-W99" })).is_err());
    assert!(!s.project().unwrap().pages[1].symbols.iter().any(|s| s.is_shield_point()), "a refused one leaves no symbol");
    let placed = run(&mut s, "place_symbol", json!({ "page": page, "symbol": "cable_shield", "x": 20, "y": 20, "tag": "-W1" })).unwrap();
    let shield = was.iter().find(|c| c.tag == "-W1").unwrap().overall_shield().unwrap().id;
    assert_eq!((placed["tag"].as_str(), placed["shield"].as_u64(), placed["pins"][0]["pin"].as_str()), (Some("-W1"), Some(shield), Some("SH")));
    let bare = run(&mut s, "place_symbol", json!({ "page": page, "symbol": "cable_shield", "x": 60, "y": 20 })).unwrap();
    assert_eq!((bare["tag"].as_str(), bare["shield"].as_u64()), (Some(""), Some(0)));
    let bound = run(&mut s, "set_shield_point", json!({ "id": bare["id"], "cable": "-W1", "shield": shield })).unwrap();
    assert_eq!(bound["shield"].as_u64(), Some(shield));
    assert!(run(&mut s, "set_shield_point", json!({ "id": bare["id"], "cable": "-W1", "shield": 1 })).is_err());
    // The command line gives every number with a fraction part.
    assert!(run(&mut s, "set_shield_point", json!({ "id": bare["id"], "cable": "-W1", "shield": 1.0 })).is_err());
    assert!(run(&mut s, "remove_shield", json!({ "cable": "-W1", "shield": 1.0 })).unwrap_err().contains("No shield 1 on"));
    assert_eq!(cables(&s), was, "the cable and its cores are untouched");
    // A shield given a name renames its connection points.
    run(&mut s, "set_cable_shield", json!({ "cable": "-W1", "shielded": false })).unwrap();
    run(&mut s, "add_shield", json!({ "cable": "-W1", "name": "Braid" })).unwrap();
    assert!(s.project().unwrap().pages[1].symbols.iter().filter(|s| s.is_shield_point()).all(|s| s.pins == ["Braid"]));
}

/// F09.6: the rules and the exchange of a cable turn its ends round in `list_cables`.
#[test]
fn the_ends_of_a_cable_follow_the_rules() {
    let mut s = demo();
    let ends = |s: &mut _| {
        let all = run(s, "list_cables", json!({})).unwrap();
        let w1 = all.as_array().unwrap().iter().find(|c| c["cable"] == "-W1").unwrap().clone();
        (w1["source"][0].as_str().unwrap().to_string(), w1["target"][0].as_str().unwrap().to_string())
    };
    let (terminal, motor) = ("-X1".to_string(), "-M1".to_string());
    assert_eq!(ends(&mut s), (terminal.clone(), motor.clone()));
    run(&mut s, "set_cable", json!({ "cable": "-W1", "exchange_ends": true })).unwrap();
    assert_eq!(ends(&mut s), (motor.clone(), terminal.clone()));
    run(&mut s, "cable_end_rules", json!({ "rules": [{ "by": "letters", "letters": "M", "end": "source" }] })).unwrap();
    assert_eq!(ends(&mut s), (terminal, motor));
    for rule in [json!({ "by": "colour", "end": "source" }), json!({ "by": "tag", "end": "middle" }), json!({ "by": "letters", "end": "source" })] {
        run(&mut s, "cable_end_rules", json!({ "rules": [rule] })).unwrap_err();
    }
    assert_eq!(run(&mut s, "cable_end_rules", json!({ "default": true })).unwrap()["rules"].as_array().unwrap().len(), 4);
}

/// F09.10: the unit is one of how lengths are shown: the cables keep their metres.
#[test]
fn the_unit_of_cable_lengths_changes_no_cable() {
    let mut s = demo();
    assert_eq!(run(&mut s, "cable_length_unit", json!({})).unwrap()["unit"], "m");
    let cables = s.project().unwrap().cables.clone();
    assert_eq!(run(&mut s, "cable_length_unit", json!({ "unit": "ft" })).unwrap()["unit"], "ft");
    assert_eq!(run(&mut s, "cable_length_unit", json!({})).unwrap()["unit"], "ft");
    assert!(run(&mut s, "cable_length_unit", json!({ "unit": "yd" })).unwrap_err().contains("yd"));
    assert_eq!(s.project().unwrap().cables, cables);
}

/// F09.10: the rated voltage of a cable is entered, read back and compared; empty text gives that of the part again.
#[test]
fn the_rated_voltage_of_a_cable_is_set_and_compared() {
    let mut s = demo();
    let of = |s: &mut Session| run(s, "list_cable_voltages", json!({ "cable": "-W1" })).unwrap()[0].clone();
    let before = of(&mut s);
    assert!(before["connections"].as_u64().unwrap() > 0, "{before}");
    let set = run(&mut s, "set_cable", json!({ "cable": "-W1", "voltage": "12 V" })).unwrap();
    assert_eq!(set["rated_voltage"], "12 V");
    let low = of(&mut s);
    assert_eq!((&low["rated_v"], &low["of_part"], &low["status"]), (&json!(12.0), &json!(false), &json!("fail")), "{low}");
    assert!(run(&mut s, "set_cable", json!({ "cable": "-W1", "voltage": "much" })).unwrap_err().contains("much"));
    run(&mut s, "set_cable", json!({ "cable": "-W1", "voltage": "" })).unwrap();
    assert_eq!(of(&mut s), before);
    let all = run(&mut s, "list_cable_voltages", json!({})).unwrap().as_array().unwrap().len();
    assert_eq!(all, s.project().unwrap().cables.iter().filter(|c| c.media.is_cable()).count());
    assert!(run(&mut s, "list_cable_voltages", json!({ "cable": "-W99" })).is_err());
}

/// F09.10: a line drawn by hand takes the cores of the standard cable, not its part.
#[test]
fn a_drawn_line_takes_the_cores_of_the_standard_cable() {
    let mut k = openecraft_core::testkit::Kit::new();
    let (a, b) = (k.sym("term", 100.0, 60.0, "-X1", "3"), k.sym("term", 100.0, 150.0, "-X2", "3"));
    let pin = |k: &openecraft_core::testkit::Kit, id: u64, i: usize| k.prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().pins[i].clone();
    let (from, to) = (pin(&k, a, 1), pin(&k, b, 0));
    k.wire((a, &from), (b, &to));
    let mut s = with_project(k.prj);
    assert_eq!(run(&mut s, "standard_cable", json!({})).unwrap()["part"], "");
    assert!(run(&mut s, "standard_cable", json!({ "part": "GEN.NONE" })).unwrap_err().contains("GEN.NONE"));
    let set = run(&mut s, "standard_cable", json!({ "part": "GEN.CBL-5G2.5" })).unwrap();
    assert_eq!((&set["found"], &set["cross_section"]), (&json!(true), &json!("2.5 mm²")));
    assert_eq!(run(&mut s, "standard_cable", json!({})).unwrap(), set, "a call without a part shows it");
    assert!(s.project().unwrap().parts.iter().any(|p| p.number == "GEN.CBL-5G2.5"));
    let line = json!({ "page": "1", "points": [[90, 100], [110, 100]] });
    let before = s.project().unwrap().to_json();
    let preview = run(&mut s, "preview_cable_definition", line.clone()).unwrap();
    assert_eq!(s.project().unwrap().to_json(), before);
    let done = run(&mut s, "add_cable_definition", line).unwrap();
    assert_eq!(done["assignment"], preview);
    assert_eq!((&preview["assigned"], &preview["free_cores"]), (&json!(1), &json!(0)));
    let cable = s.project().unwrap().cable(done["cable"].as_str().unwrap()).unwrap().clone();
    assert_eq!((cable.part.as_str(), cable.cable_type.as_str(), cable.cross_section.as_str(), cable.core_list().len()), ("", "", "2.5 mm²", 1));
    assert_eq!(run(&mut s, "standard_cable", json!({ "part": "" })).unwrap()["found"], false);
}

/// F09.10: the commands take the cores as a notation; a cross-section given with it wins.
#[test]
fn cable_commands_take_cores_as_a_notation() {
    let mut s = demo();
    let made = run(&mut s, "add_cable", json!({ "tag": "-W77", "cores": "4x1.5" })).unwrap();
    assert_eq!((made["cores"].as_str(), made["cross_section"].as_str()), (Some("1 2 3 4"), Some("1.5 mm²")));
    let set = run(&mut s, "set_cable", json!({ "cable": "-W77", "cores": "3G6", "cross_section": "10 mm²" })).unwrap();
    assert_eq!((set["cores"].as_str(), set["cross_section"].as_str()), (Some("1 2 GNYE"), Some("10 mm²")));
    assert!(run(&mut s, "set_cable", json!({ "cable": "-W77", "cores": "3x120+70" })).unwrap_err().contains("3x120+70"));
    assert_eq!(s.project().unwrap().cable("-W77").unwrap().cores, "1 2 GNYE");
}

/// Four coils on one net, a wire of it, and on a mounting plate the coils in the order 1, 3, 2, 4.
fn coils_out_of_order() -> (Project, u64) {
    let mut s = new_session();
    for (i, x) in [60, 80, 100, 120].iter().enumerate() {
        run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": x, "y": 80, "tag": format!("-K{}", i + 1) })).unwrap();
    }
    let rail = run(&mut s, "add_wire", json!({ "page": "1", "points": [[60, 76], [60, 60], [120, 60], [120, 76]] })).unwrap()["ids"][0].as_u64().unwrap();
    for x in [80, 100] {
        run(&mut s, "add_wire", json!({ "page": "1", "points": [[x, 60], [x, 76]] })).unwrap();
    }
    let mut prj = s.project().unwrap().clone();
    let mut e = panel::Enclosure { name: "+C1".into(), ..panel::Enclosure::default() };
    for (i, at) in [100.0, 300.0, 200.0, 400.0].into_iter().enumerate() {
        e.items.push(panel::PanelItem { id: 900 + i as u64, kind: panel::ItemKind::Device, tag: format!("-K{}", i + 1), x: at, y: 200.0, w: 40.0, h: 40.0, d: 40.0, ..Default::default() });
    }
    prj.layout.enclosures.push(e);
    (prj, rail)
}

/// F06.13: a net gets the order with the shortest wires between the devices as they are placed; one with a wiring order is
/// changed only when asked for, one with drawn targets or a device not placed never.
#[test]
fn a_net_is_wired_the_shortest_way_through_the_layout() {
    let (prj, rail) = coils_out_of_order();
    let mut unplaced = prj.clone();
    unplaced.layout.enclosures.clear();
    let unplaced = run(&mut crate::builtin::testing::with_project(unplaced), "order_wiring", json!({})).unwrap();
    assert_eq!((unplaced["nets"].as_array().unwrap().len(), unplaced["left"].as_array().unwrap().len()), (0, 1), "{unplaced}");
    let mut s = crate::builtin::testing::with_project(prj);
    let dry = run(&mut s, "order_wiring", json!({ "dry_run": true })).unwrap();
    let points: Vec<&str> = dry["nets"][0]["points"].as_array().unwrap().iter().map(|p| p.as_str().unwrap()).collect();
    assert!([["-K1:A1", "-K3:A1", "-K2:A1", "-K4:A1"], ["-K4:A1", "-K2:A1", "-K3:A1", "-K1:A1"]].iter().any(|o| points == o), "{dry}");
    assert!(dry["saved_mm"].as_f64().unwrap() > 100.0 && dry["nets"][0]["after_mm"].as_f64() < dry["nets"][0]["before_mm"].as_f64());
    assert!(s.project().unwrap().pages[0].conn_defs.is_empty(), "nothing changed");
    let left = |s: &mut crate::builtin::testing::Session, args: Value| {
        let r = run(s, "order_wiring", args).unwrap();
        (r["nets"].as_array().unwrap().len(), r["left"][0]["reason"].clone())
    };
    let tee = run(&mut s, "add_t_junction", json!({ "page": "1", "x": 80, "y": 60 })).unwrap()["id"].clone();
    assert_eq!(left(&mut s, json!({ "wires": [rail] })), (0, json!("its targets are drawn")));
    run(&mut s, "delete_items", json!({ "page": "1", "ids": [tee] })).unwrap();
    run(&mut s, "set_wiring_order", json!({ "wire": rail, "points": ["-K1:A1", "-K2:A1", "-K3:A1", "-K4:A1"] })).unwrap();
    assert_eq!(left(&mut s, json!({})), (0, json!("it has a wiring order")));
    run(&mut s, "order_wiring", json!({ "wires": [rail] })).unwrap();
    let an = Analysis::build(s.project().unwrap());
    let prj = s.project().unwrap();
    let joined: Vec<String> = an.connections.iter().flat_map(|c| [c.a, c.b]).map(|p| openecraft_core::netlist::pin_designation(prj, p)).collect();
    assert_eq!((joined.len(), joined.iter().filter(|t| *t == "-K3:A1").count(), joined.iter().filter(|t| *t == "-K1:A1").count()), (6, 2, 1), "{joined:?}");
    assert!(run(&mut s, "order_wiring", json!({ "wires": [rail] })).unwrap()["nets"].as_array().unwrap().is_empty(), "it is the shortest now");
    assert!(run(&mut s, "order_wiring", json!({ "wires": [999_999] })).is_err());
}

/// The connections of a net that runs through the whole project share the long list of its wires: the check of the wiring order
/// does not go through it for each of them.
#[test]
fn the_wiring_order_of_a_long_net_is_checked_in_proportion() {
    const MANY: u64 = 20_000;
    let (mut prj, _) = coils_out_of_order();
    prj.layout.enclosures.clear();
    let mut s = crate::builtin::testing::with_project(prj);
    run(&mut s, "wiring_rules", json!({ "rules": [{ "shape": "chain" }] })).unwrap();
    let prj = s.project().unwrap();
    let an = Analysis::build(prj);
    let like = an.connections[0].clone();
    let wires: std::sync::Arc<[(usize, u64)]> = like.wires.iter().copied().chain((1..=MANY).map(|id| (0, 1_000_000 + id))).collect();
    let connections = vec![openecraft_core::netlist::Connection { wires, ..like }; MANY as usize];
    let start = std::time::Instant::now();
    assert_eq!(panel::shorten::unordered(prj, &an.open, &connections).len(), 1, "its devices are not placed");
    let time = start.elapsed();
    assert!(time < openecraft_base::timing::limit(std::time::Duration::from_secs(1)), "{time:?}");
}

/// F06.13: the rules of the project say how a net is wired: from which device, as a star, one enclosure after the other or
/// as drawn; an order worked out follows a changed rule, one set by hand does not, and one that cannot be is reported.
#[test]
fn nets_are_wired_by_the_rules_of_the_project() {
    let (prj, rail) = coils_out_of_order();
    let mut s = crate::builtin::testing::with_project(prj.clone());
    let set = |s: &mut crate::builtin::testing::Session, rules: Value| run(s, "wiring_rules", json!({ "rules": rules })).unwrap();
    let joined = |s: &crate::builtin::testing::Session| {
        let prj = s.project().unwrap();
        let name = |p| openecraft_core::netlist::pin_designation(prj, p).replace(":A1", "");
        Analysis::build(prj).connections.iter().map(|c| [name(c.a), name(c.b)]).collect::<Vec<_>>()
    };
    let reported = |s: &crate::builtin::testing::Session| {
        let (prj, an) = (s.project().unwrap(), Analysis::build(s.project().unwrap()));
        panel::shorten::unordered(prj, &an.open, &an.connections).iter().map(|i| i.message()).collect::<Vec<_>>()
    };
    // The first rule for the net counts: that for PE is for none.
    set(&mut s, json!([{ "kind": "pe", "shape": "drawn" }, { "shape": "star", "first": "-X*, -K3" }]));
    let r = run(&mut s, "order_wiring", json!({})).unwrap();
    assert_eq!((&r["nets"][0]["star"], &r["nets"][0]["rule"], &r["nets"][0]["points"][0]), (&json!(true), &json!(2), &json!("-K3:A1")), "{r}");
    assert!(joined(&s).len() == 3 && joined(&s).iter().all(|c| c.contains(&"-K3".to_string())), "{:?}", joined(&s));
    assert!(run(&mut s, "order_wiring", json!({})).unwrap()["nets"].as_array().unwrap().is_empty(), "as the rule says now");
    // Worked out again for another rule: a chain that starts at a device in the middle.
    set(&mut s, json!([{ "first": "-K2" }]));
    let r = run(&mut s, "order_wiring", json!({})).unwrap();
    assert_eq!((&r["nets"][0]["star"], &r["nets"][0]["points"][0], r["nets"][0]["points"].as_array().unwrap().len()), (&json!(false), &json!("-K2:A1"), 4), "{r}");
    set(&mut s, json!([{ "shape": "drawn" }]));
    assert_eq!(run(&mut s, "order_wiring", json!({})).unwrap()["left"][0]["reason"], "a rule keeps the order of the drawing");
    // An order set by hand stays.
    run(&mut s, "set_wiring_order", json!({ "wire": rail, "points": ["-K4:A1"] })).unwrap();
    set(&mut s, json!([{ "shape": "star" }]));
    assert_eq!(run(&mut s, "order_wiring", json!({})).unwrap()["left"][0]["reason"], "it has a wiring order");
    assert!(reported(&s).is_empty());

    // Two in another enclosure stay together.
    let mut two = prj.clone();
    let mut e = panel::Enclosure { name: "+C2".into(), ..panel::Enclosure::default() };
    let (go, stay) = std::mem::take(&mut two.layout.enclosures[0].items).into_iter().partition(|i| ["-K2", "-K4"].contains(&i.tag.as_str()));
    (two.layout.enclosures[0].items, e.items) = (stay, go);
    two.layout.enclosures.push(e);
    let mut s = crate::builtin::testing::with_project(two);
    set(&mut s, json!([{ "by_enclosure": true, "first": "-K1" }]));
    run(&mut s, "order_wiring", json!({})).unwrap();
    let leave = |c: &&[String; 2]| ["-K1", "-K3"].contains(&c[0].as_str()) != ["-K1", "-K3"].contains(&c[1].as_str());
    assert_eq!((joined(&s).len(), joined(&s).iter().filter(leave).count()), (3, 1), "{:?}", joined(&s));

    // Without the layout only a star from a named device can be worked out; a chain is reported.
    let mut bare = prj;
    bare.layout.enclosures.clear();
    let mut s = crate::builtin::testing::with_project(bare);
    assert!(reported(&s).is_empty(), "no rule");
    set(&mut s, json!([{ "by_enclosure": true }]));
    assert!(reported(&s)[0].contains("not placed"), "{:?}", reported(&s));
    set(&mut s, json!([{ "first": "-X1" }]));
    assert!(reported(&s)[0].contains("puts first"), "{:?}", reported(&s));
    set(&mut s, json!([{ "shape": "star", "first": "-K2" }]));
    assert!(reported(&s).is_empty());
    let r = run(&mut s, "order_wiring", json!({})).unwrap();
    assert_eq!((&r["nets"][0]["before_mm"], joined(&s).iter().filter(|c| c.contains(&"-K2".to_string())).count()), (&Value::Null, 3), "{r}");
    for bad in [json!([{ "shape": "ring" }]), json!([{ "kind": "blue" }])] {
        run(&mut s, "wiring_rules", json!({ "rules": bad })).unwrap_err();
    }
}
