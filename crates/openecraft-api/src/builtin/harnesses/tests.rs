use super::*;
use crate::builtin::testing::*;

#[test]
fn harnesses_are_listed_with_their_topology() {
    let mut s = demo_session();
    let list = run(&mut s, "list_harnesses", json!({})).unwrap();
    let h = &list["harnesses"][0];
    assert_eq!(h["tag"], "-WH1");
    assert_eq!(h["topology"], "layout");
    assert!(h["wires"].as_u64().unwrap() > 0 && h["segments"].as_u64().unwrap() > 0);
    let data = run(&mut s, "harness_data", json!({ "harness": "-WH1" })).unwrap();
    assert_eq!(data["format"], "openecraft.harness");
    assert_eq!(data["harnesses"][0]["wire_count"], h["wires"]);
    assert!(run(&mut s, "harness_data", json!({ "harness": "-WH9" })).unwrap_err().contains("No harness"));
    let t = run(&mut s, "harness_topology", json!({ "harness": "-WH1" })).unwrap();
    assert_eq!(t["source"], "layout");
    assert!(t["routes"].as_array().unwrap().iter().all(|r| r["segments"].is_array()));
    assert!(t["problems"].as_array().unwrap().is_empty());
}

#[test]
fn the_topology_is_stored_and_edited() {
    let mut s = demo_session();
    let stored = run(&mut s, "store_harness_topology", json!({ "harness": "-WH1" })).unwrap();
    assert!(stored["nodes"].as_u64().unwrap() > 1);
    // A new branch node in the middle of the first segment.
    let t = run(&mut s, "harness_topology", json!({ "harness": "-WH1" })).unwrap();
    let seg = t["segments"][0].clone();
    let (start, end) = (seg["start"].as_str().unwrap().to_string(), seg["end"].as_str().unwrap().to_string());
    run(&mut s, "set_harness_node", json!({ "harness": "-WH1", "id": "NX", "x": 10.0, "y": 20.0, "z": 30.0, "bend_radius": 25.0 })).unwrap();
    run(&mut s, "set_harness_segment", json!({ "harness": "-WH1", "id": seg["id"], "end": "NX" })).unwrap();
    let t = run(&mut s, "set_harness_segment", json!({ "harness": "-WH1", "id": "SX", "start": "NX", "end": end, "points": "10,20,100; 50,20,100" })).unwrap();
    assert_eq!(t["source"], "stored");
    let sx = t["segments"].as_array().unwrap().iter().find(|x| x["id"] == "SX").unwrap().clone();
    assert_eq!(sx["points"].as_array().unwrap().len(), 4);
    assert!(t["problems"].as_array().unwrap().iter().all(|p| p["problem"] != "unknown_node"), "{t}");
    let prj = s.project().unwrap();
    let nx = prj.harnesses[0].nodes.iter().find(|n| n.name == "NX").unwrap();
    assert_eq!((nx.pos, nx.bend_radius), ([10.0, 20.0, 30.0], 25.0));
    let first = prj.harnesses[0].nodes.iter().find(|n| n.name == start).unwrap();
    let nx = Place::Id(nx.id);
    assert!(prj.harnesses[0].segments.iter().any(|x| x.start == Place::Id(first.id) && x.end == nx));
    // Wrong input.
    assert!(run(&mut s, "set_harness_segment", json!({ "harness": "-WH1", "id": "SY", "start": "NX" })).is_err());
    assert!(run(&mut s, "set_harness_segment", json!({ "harness": "-WH1", "id": "SX", "start": "NOPE" })).unwrap_err().contains("No node"));
    assert!(run(&mut s, "set_harness_segment", json!({ "harness": "-WH1", "id": "SX", "points": "1,2,3,4" })).unwrap_err().contains("Not a point"));
    // Connectors move from node to node; removing a node removes its segments.
    let prj = s.project().unwrap();
    let dev = prj.harnesses[0].nodes.iter().find(|n| !n.connectors.is_empty()).unwrap().connectors[0].clone();
    run(&mut s, "set_harness_node", json!({ "harness": "-WH1", "id": "NX", "connectors": dev })).unwrap();
    let prj = s.project().unwrap();
    assert_eq!(prj.harnesses[0].nodes.iter().filter(|n| n.connectors.contains(&dev)).count(), 1);
    run(&mut s, "set_harness_node", json!({ "harness": "-WH1", "id": "NX", "remove": true })).unwrap();
    assert!(!s.project().unwrap().harnesses[0].segments.iter().any(|x| x.start == nx || x.end == nx));
    assert!(run(&mut s, "set_harness_node", json!({ "harness": "-WH1", "id": "NX", "remove": true })).is_err());
    let cleared = run(&mut s, "clear_harness_topology", json!({ "harness": "-WH1" })).unwrap();
    assert_eq!(cleared["cleared"], true);
    assert!(s.project().unwrap().harnesses[0].nodes.is_empty());
}

#[test]
fn a_harness_is_laid_out_in_an_enclosure_and_taken_out_again() {
    let mut s = demo_session();
    let prj = s.project().unwrap();
    let topology = |s: &mut Session| run(s, "harness_topology", json!({ "harness": "-WH1" })).unwrap();
    let node = |t: &Value, id: &str| t["nodes"].as_array().unwrap().iter().find(|n| n["id"] == id).unwrap().clone();
    // The last enclosure: its coordinates are not those of the layout.
    let last = prj.layout.enclosures.len() - 1;
    let (name, space) = (prj.layout.enclosures[last].name.clone(), prj.layout.enclosures[last].id);
    run(&mut s, "store_harness_topology", json!({ "harness": "-WH1" })).unwrap();
    let stored = s.project().unwrap().harnesses[0].clone();
    assert!(topology(&mut s)["enclosure"].is_null());
    let placed = run(&mut s, "place_harness", json!({ "harness": "-WH1", "enclosure": name })).unwrap();
    assert_eq!(placed["enclosure"], name.as_str());
    let h = s.project().unwrap().harnesses[0].clone();
    assert_eq!(h.space, space);
    let on = h.nodes.iter().find(|n| n.item != 0).unwrap().clone();
    // Read and written again, the place is the same; the node is put by hand from now on.
    let read = node(&placed, &on.name)["position"].clone();
    let set = run(&mut s, "set_harness_node", json!({ "harness": "-WH1", "id": on.name, "x": read[0], "y": read[1], "z": read[2] })).unwrap();
    assert_eq!(node(&set, &on.name)["position"], read);
    let of = |s: &mut Session, id: u64| s.project().unwrap().harnesses[0].nodes.iter().find(|n| n.id == id).unwrap().clone();
    assert_eq!(of(&mut s, on.id).item, 0);
    // Its devices given again, it stands on them.
    let devices = on.connectors.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(",");
    let set = run(&mut s, "set_harness_node", json!({ "harness": "-WH1", "id": on.name, "connectors": devices })).unwrap();
    assert_eq!((of(&mut s, on.id).item, &node(&set, &on.name)["position"]), (on.item, &read));
    // A node that takes them over is mounted, and the one that has none left stays where it stood.
    let set = run(&mut s, "set_harness_node", json!({ "harness": "-WH1", "id": "NX", "connectors": devices })).unwrap();
    assert_eq!((of(&mut s, on.id).item, &node(&set, &on.name)["position"], &node(&set, "NX")["position"]), (0, &read, &read));
    run(&mut s, "set_harness_node", json!({ "harness": "-WH1", "id": "NX", "remove": true })).unwrap();
    assert_eq!(run(&mut s, "release_harness", json!({ "harness": "-WH1" })).unwrap()["released"], true);
    assert_eq!(run(&mut s, "release_harness", json!({ "harness": "-WH1" })).unwrap()["released"], false);
    let h = s.project().unwrap().harnesses[0].clone();
    assert_eq!((h.space, &h.segments), (0, &stored.segments));
    assert!(run(&mut s, "place_harness", json!({ "harness": "-WH1", "enclosure": "+NOWHERE" })).unwrap_err().contains("No enclosure"));
    assert!(run(&mut s, "release_harness", json!({ "harness": "-WH9" })).unwrap_err().contains("No harness"));
}

#[test]
fn protections_fixings_ends_and_parts() {
    let mut s = demo_session();
    let p = run(&mut s, "set_harness_protection", json!({ "harness": "-WH1", "id": "P1", "kind": "corrugated_tube", "part": "NW10", "start": 0.1 })).unwrap();
    assert_eq!((p["kind"].as_str(), p["segment"].as_str(), p["end"].as_f64()), (Some("corrugated_tube"), Some(""), Some(1.0)));
    assert!(run(&mut s, "set_harness_protection", json!({ "harness": "-WH1", "id": "P2", "kind": "glue" })).unwrap_err().contains("Unknown protection"));
    assert!(run(&mut s, "set_harness_protection", json!({ "harness": "-WH1", "id": "P1", "end": 1.5 })).is_err());
    let f = run(&mut s, "set_harness_fixing", json!({ "harness": "-WH1", "id": "F1", "kind": "cable_tie", "segment": "S1" })).unwrap();
    assert_eq!((f["kind"].as_str(), f["location"].as_f64()), (Some("cable_tie"), Some(0.5)));
    let e = run(&mut s, "set_harness_end", json!({ "harness": "-WH1", "device": "-S1", "terminal": "RING-M4", "strip": 6.0, "usage": "ring terminal" })).unwrap();
    assert_eq!(e["usage"], "ring terminal");
    assert!(run(&mut s, "set_harness_end", json!({ "harness": "-WH1", "device": "-S1", "usage": "glued" })).unwrap_err().contains("Unknown usage"));
    let part = run(&mut s, "set_harness_part", json!({ "harness": "-WH1", "part": "BAG-1", "kind": "co_pack", "count": 3 })).unwrap();
    assert_eq!(part["count"], 3);
    let h = &s.project().unwrap().harnesses[0];
    assert_eq!((h.protections.len(), h.fixings.len(), h.ends.len(), h.parts.len()), (1, 1, 1, 1));
    // The KBL export carries them.
    let kbl = openecraft_harness_formats::kbl::export(s.project().unwrap(), &openecraft_analysis::checked_analysis(s.project().unwrap()), None).unwrap();
    assert!(kbl.contains("<Part_number>NW10</Part_number>") && kbl.contains("<Part_number>RING-M4</Part_number>") && kbl.contains("<Co_pack_occurrence "));
    for (cmd, args) in [
        ("set_harness_protection", json!({ "harness": "-WH1", "id": "P1", "remove": true })),
        ("set_harness_fixing", json!({ "harness": "-WH1", "id": "F1", "remove": true })),
        ("set_harness_end", json!({ "harness": "-WH1", "device": "-S1", "remove": true })),
        ("set_harness_part", json!({ "harness": "-WH1", "part": "BAG-1", "kind": "co_pack", "remove": true })),
    ] {
        run(&mut s, cmd, args).unwrap();
    }
    let h = &s.project().unwrap().harnesses[0];
    assert!(h.protections.is_empty() && h.fixings.is_empty() && h.ends.is_empty() && h.parts.is_empty());
    assert!(run(&mut s, "set_harness_fixing", json!({ "harness": "-WH9", "id": "F1" })).unwrap_err().contains("No harness"));
}

#[test]
fn the_harness_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let on = |tag: &str, prj: &Project| prj.harnesses.iter().find(|h| h.tag == tag).unwrap().clone();
    let prj = step(&p, &prj, "store_harness_topology", json!({ "harness": "-WH1" }), true, &[]);
    let prj = step(&p, &prj, "set_harness_node", json!({ "harness": "-WH1", "id": "NX", "x": 10.0, "y": 20.0, "z": 30.0, "bend_radius": 25.0 }), true, &[]);
    let end = on("-WH1", &prj).nodes[0].name.clone();
    let prj = step(&p, &prj, "set_harness_segment", json!({ "harness": "-WH1", "id": "SX", "start": "NX", "end": end, "points": "10,20,100; 50,20,100" }), true, &[]);
    let prj = step(&p, &prj, "set_harness_protection", json!({ "harness": "-WH1", "id": "P1", "kind": "corrugated_tube", "part": "NW10", "start": 0.1 }), true, &[]);
    let prj = step(&p, &prj, "set_harness_fixing", json!({ "harness": "-WH1", "id": "F1", "kind": "cable_tie", "segment": "SX" }), true, &[]);
    let prj = step(&p, &prj, "set_harness_end", json!({ "harness": "-WH1", "device": "-S1", "terminal": "RING-M4", "strip": 6.0, "usage": "ring terminal" }), true, &[]);
    let prj = step(&p, &prj, "set_harness_part", json!({ "harness": "-WH1", "part": "BAG-1", "kind": "co_pack", "count": 3 }), true, &[]);
    let prj = step(&p, &prj, "set_harness_line", json!({ "harness": "-WH1", "line": "-W1" }), true, &[]);
    let cabinet = prj.layout.enclosures[0].name.clone();
    let prj = step(&p, &prj, "place_harness", json!({ "harness": "-WH1", "enclosure": cabinet }), true, &[]);
    let prj = step(&p, &prj, "release_harness", json!({ "harness": "-WH1" }), true, &[]);
    let prj = step(&p, &prj, "clear_harness_topology", json!({ "harness": "-WH1" }), true, &[]);
    step(&p, &prj, "set_harness_node", json!({ "harness": "-WH1", "id": "NY", "x": 1.0 }), true, &[]);
}

#[test]
fn the_harness_reads_run_through_a_context_and_make_no_step() {
    use crate::builtin::step_testing::{read, refused, setup};
    let (p, mut prj) = setup();
    prj.normalize();
    for (name, args) in [("list_harnesses", json!({})), ("harness_data", json!({})), ("harness_data", json!({ "harness": "-WH1" })), ("harness_topology", json!({ "harness": "-WH1" }))] {
        let got = read(&p, &prj, name, args.clone()).unwrap();
        let map = args.as_object().unwrap();
        let direct = match name {
            "list_harnesses" => list_harnesses(&prj, &crate::Args(map)),
            "harness_data" => harness_data(&prj, &crate::Args(map)),
            _ => harness_topology(&prj, &crate::Args(map)),
        };
        assert_eq!(got, direct.unwrap(), "{name}");
    }
    assert!(refused(&p, &prj, "harness_data", json!({ "harness": "-WH9" })).contains("No harness"));
    assert!(refused(&p, &prj, "harness_topology", json!({ "harness": "-WH9" })).contains("No harness"));
}

#[test]
fn the_context_commands_of_the_area_are_typed() {
    let p = crate::Plugins::new(Vec::<String>::new());
    for name in ["list_harnesses", "harness_data", "harness_topology"] {
        assert!(crate::builtin::TYPED.contains(&name) && p.command(name).unwrap().ctx.is_some(), "{name}");
    }
}

#[test]
fn a_line_member_makes_the_connections_of_its_cores_wires_of_the_harness() {
    let mut s = demo_session();
    let wh1 = |s: &mut Session| run(s, "list_harnesses", json!({})).unwrap()["harnesses"][0].clone();
    let before = wh1(&mut s);
    assert_eq!(before["lines"], json!([]));
    let carried = s.project().unwrap().cables.iter().find(|c| c.tag == "-W1").unwrap().core_rows.iter().filter(|r| r.connection.is_some()).count() as u64;
    assert!(carried > 0, "the cores of -W1 carry connections");
    let got = run(&mut s, "set_harness_line", json!({ "harness": "-WH1", "line": "-W1" })).unwrap();
    assert_eq!(got["member"], true);
    let after = wh1(&mut s);
    assert_eq!(after["lines"], json!(["-W1"]));
    assert_eq!(after["wires"].as_u64().unwrap(), before["wires"].as_u64().unwrap() + carried);
    run(&mut s, "set_harness_line", json!({ "harness": "-WH1", "line": "-W1", "remove": true })).unwrap();
    assert_eq!(wh1(&mut s), before);
    assert!(run(&mut s, "set_harness_line", json!({ "harness": "-WH1", "line": "-W99" })).unwrap_err().contains("No cable -W99"));
    assert!(run(&mut s, "set_harness_line", json!({ "harness": "-WH9", "line": "-W1" })).unwrap_err().contains("-WH9"));
}

#[test]
fn a_terminal_of_a_harness_is_in_the_report_and_in_the_processing_list() {
    let mut s = demo_session();
    let lists = |s: &mut Session| {
        let prj = s.project().unwrap();
        let an = openecraft_analysis::checked_analysis(prj);
        let rows = an.report(prj, openecraft_core::model::ReportKind::HarnessData).unwrap().rows.clone();
        (rows, openecraft_harness_formats::harness_export::processing_list(prj, &an, Some("-WH1")).unwrap())
    };
    let (rows, list) = lists(&mut s);
    assert!(!list.contains("RING-M4") && rows.iter().flatten().all(|c| !c.contains("RING-M4")));
    run(&mut s, "set_harness_end", json!({ "harness": "-WH1", "device": "-S1", "terminal": "RING-M4", "strip": 6.0 })).unwrap();
    let (rows, list) = lists(&mut s);
    let at_s1: Vec<_> = rows.iter().filter(|r| r[2].starts_with("-S1:")).collect();
    assert!(!at_s1.is_empty() && at_s1.iter().all(|r| r[7].starts_with("strip 6 mm, RING-M4 / ")), "{at_s1:?}");
    assert_eq!(list.matches("RING-M4").count(), rows.iter().flatten().map(|c| c.matches("RING-M4").count()).sum::<usize>(), "the same ends");
}

#[test]
fn a_point_of_a_harness_is_finite() {
    assert_eq!(parse_points("1,2; 3,4,5").unwrap(), [[1.0, 2.0, 0.0], [3.0, 4.0, 5.0]]);
    for text in ["nan,2", "1,2,inf", "1,1e39"] {
        assert!(parse_points(text).unwrap_err().contains("Not a point"), "{text}");
    }
}

/// Three connections of the demo in no harness that no line carries, by their two ends.
fn free_connections(prj: &Project) -> Vec<(ConnectionKey, String)> {
    let an = openecraft_analysis::checked_analysis(prj);
    let free = an.connections.iter().filter(|c| c.harness.is_empty() && prj.cables.iter().all(|l| l.core_of(c.key).is_none()));
    let named = free.map(|c| (c.key, harness::ends_of(prj, c.key))).filter(|(key, [a, b])| openecraft_core::netlist::keys_of(prj, &[(a.clone(), b.clone())]) == [Some(*key)]);
    named.map(|(key, [a, b])| (key, format!("{a}|{b}"))).take(3).collect()
}

#[test]
fn a_script_makes_a_harness_fills_and_exports_it_and_undo_takes_back_each_step() {
    let (p, mut prj) = crate::builtin::step_testing::setup();
    let start = prj.clone();
    let free = free_connections(&prj);
    assert_eq!(free.len(), 3);
    let mut h = openecraft_core::history::History::new(&prj);
    let mut states = vec![prj.clone()];
    let mut go = |prj: &mut Project, name: &str, args: Value| {
        let made = p.run_txn(p.command(name).unwrap(), &mut h, prj, openecraft_core::engine::Origin::Cli, true, args.as_object().unwrap()).unwrap_or_else(|e| panic!("{name}: {e}")).0;
        states.push(prj.clone());
        made
    };
    let tag = go(&mut prj, "create_harness", json!({ "description": "Door", "length": 1.5 }))["harness"].as_str().unwrap().to_string();
    assert!(tag.contains("-WH") && start.harnesses.iter().all(|h| h.tag != tag), "{tag}");
    for (_, ends) in &free {
        let got = go(&mut prj, "assign_harness", json!({ "harness": tag, "connections": ends }));
        assert_eq!((got["connections"].as_u64(), &got["lines"]), (Some(1), &json!([])));
    }
    let made = prj.harnesses.last().unwrap();
    assert_eq!((made.wires.clone(), made.length, made.description.as_str()), (free.iter().map(|f| f.0).collect(), 1.5, "Door"));
    let data = crate::builtin::step_testing::read(&p, &prj, "harness_data", json!({ "harness": tag })).unwrap();
    assert_eq!(data["harnesses"][0]["wire_count"], 3);
    let an = openecraft_analysis::checked_analysis(&prj);
    let kbl = openecraft_harness_formats::kbl::export(&prj, &an, Some(tag.as_str())).unwrap();
    assert_eq!(kbl.matches("<General_wire_occurrence ").count(), 3);
    for before in states.iter().rev().skip(1) {
        h.undo(&mut prj);
        assert_eq!(&prj, before);
    }
    assert_eq!(prj, start);
}

#[test]
fn a_harness_is_edited_deleted_and_emptied_by_typed_steps() {
    use crate::builtin::step_testing::{refused, setup, step};
    let (p, prj) = setup();
    let free = free_connections(&prj);
    let all = free.iter().map(|f| f.1.as_str()).collect::<Vec<_>>().join("; ");
    let on = |tag: &str, prj: &Project| prj.harnesses.iter().find(|h| h.tag == tag).unwrap().clone();
    let prj = step(&p, &prj, "create_harness", json!({ "tag": " -WH5 " }), true, &[]);
    let prj = step(&p, &prj, "assign_harness", json!({ "harness": "-WH5", "connections": all }), true, &[]);
    assert_eq!(on("-WH5", &prj).wires.len(), 3);
    let prj = step(&p, &prj, "edit_harness", json!({ "harness": "-WH5", "tag": "-WH6", "part": "H-1", "description": "Roof", "length": 2.0 }), true, &[]);
    let h = on("-WH6", &prj);
    assert_eq!((h.part.as_str(), h.description.as_str(), h.length, h.wires.len()), ("H-1", "Roof", 2.0, 3));
    // Out by the key and by the ends the other way round; into another harness it leaves its own.
    let turned = free[1].1.split('|').rev().collect::<Vec<_>>().join("|");
    let prj = step(&p, &prj, "assign_harness", json!({ "harness": "", "connections": format!("{};{turned}", free[0].0) }), true, &[]);
    assert_eq!(on("-WH6", &prj).wires, [free[2].0]);
    let prj = step(&p, &prj, "assign_harness", json!({ "harness": "-WH1", "connections": free[2].1 }), true, &[]);
    assert!(on("-WH6", &prj).wires.is_empty() && on("-WH1", &prj).wires.contains(&free[2].0));
    // A connection the schematic no longer has can be taken out, not put in.
    let mut gone = prj.clone();
    let stale: ConnectionKey = "999001:0-999002:1".parse().unwrap();
    gone.harnesses.iter_mut().find(|h| h.tag == "-WH6").unwrap().wires.push(stale);
    let out = step(&p, &gone, "assign_harness", json!({ "harness": "", "connections": "999001:0|999002:1" }), true, &[]);
    assert!(on("-WH6", &out).wires.is_empty());
    for (name, args, says) in [
        ("assign_harness", json!({ "harness": "-WH6", "connections": stale.to_string() }), "No connection"),
        ("assign_harness", json!({ "harness": "-WH6", "connections": "-S1:13" }), "No connection"),
        ("assign_harness", json!({ "harness": "-WH6", "connections": " ; " }), "No connection given"),
        ("assign_harness", json!({ "harness": "-WH9", "connections": free[0].1 }), "No harness -WH9"),
        ("create_harness", json!({ "tag": "-WH1" }), "already exists"),
        ("create_harness", json!({ "tag": " " }), "needs a tag"),
        ("create_harness", json!({ "length": -1.0 }), "length"),
        ("edit_harness", json!({ "harness": "-WH6", "tag": "-WH1" }), "already exists"),
        ("delete_harness", json!({ "harness": "-WH9" }), "No harness -WH9"),
    ] {
        let e = refused(&p, &prj, name, args.clone());
        assert!(e.contains(says), "{name} {args}: {e}");
    }
    let prj = step(&p, &prj, "delete_harness", json!({ "harness": "-WH6" }), true, &[]);
    assert!(prj.harnesses.iter().all(|h| h.tag != "-WH6"));
}

#[test]
fn a_connection_a_line_carries_takes_the_line_along() {
    let mut s = demo_session();
    let line = s.project().unwrap().cables.iter().find(|c| c.tag == "-W1").unwrap().clone();
    let key = line.core_rows.iter().find_map(|r| r.connection).unwrap();
    run(&mut s, "create_harness", json!({ "tag": "-WH5" })).unwrap();
    let got = run(&mut s, "assign_harness", json!({ "harness": "-WH5", "connections": key.to_string() })).unwrap();
    assert_eq!(got["lines"], json!(["-W1"]));
    let of = |s: &Session| s.project().unwrap().harnesses.iter().find(|h| h.tag == "-WH5").unwrap().clone();
    assert_eq!((of(&s).lines, of(&s).wires), (vec![line.id], vec![]));
    run(&mut s, "assign_harness", json!({ "harness": "", "connections": key.to_string() })).unwrap();
    assert!(of(&s).lines.is_empty());
}

#[test]
fn a_clip_on_one_segment_stores_the_topology_and_refers_to_the_segment_by_id() {
    let mut s = demo_session();
    // One on all segments needs no stored topology.
    run(&mut s, "set_harness_protection", json!({ "harness": "-WH1", "id": "P1", "segment": "" })).unwrap();
    assert!(s.project().unwrap().harnesses[0].nodes.is_empty());
    let f = run(&mut s, "set_harness_fixing", json!({ "harness": "-WH1", "id": "F1", "segment": "S1" })).unwrap();
    assert_eq!((&f["id"], &f["segment"]), (&json!("F1"), &json!("S1")));
    let h = s.project().unwrap().harnesses[0].clone();
    let segment = h.segments.iter().find(|s| s.name == "S1").unwrap().id;
    assert_eq!((&h.fixings[0].segment, &h.protections[0].segment), (&Place::Id(segment), &Place::Unset));
    let ids: std::collections::BTreeSet<u64> = h.record_ids().collect();
    assert_eq!(ids.len(), h.nodes.len() + h.segments.len() + 2);
    // Changed again it keeps its ID; stored again the topology keeps the segment.
    let f = run(&mut s, "set_harness_fixing", json!({ "harness": "-WH1", "id": "F1", "location": 0.75 })).unwrap();
    assert_eq!((&f["segment"], &f["location"]), (&json!("S1"), &json!(0.75)));
    run(&mut s, "store_harness_topology", json!({ "harness": "-WH1" })).unwrap();
    let again = &s.project().unwrap().harnesses[0];
    assert_eq!((again.fixings[0].id, &again.fixings[0].segment), (h.fixings[0].id, &Place::Id(segment)));
    assert_eq!(again.record_ids().collect::<std::collections::BTreeSet<_>>(), ids);
    // Laid out, it is not derived from its own bundle.
    run(&mut s, "place_harness", json!({ "harness": "-WH1", "enclosure": "+CAB1" })).unwrap();
    run(&mut s, "store_harness_topology", json!({ "harness": "-WH1" })).unwrap();
    assert_eq!(s.project().unwrap().harnesses[0].record_ids().collect::<std::collections::BTreeSet<_>>(), ids);
    // Its segment removed, the clip names it no more, also when another gets its name.
    run(&mut s, "set_harness_segment", json!({ "harness": "-WH1", "id": "S1", "remove": true })).unwrap();
    let t = run(&mut s, "harness_topology", json!({ "harness": "-WH1" })).unwrap();
    assert!(t["problems"].as_array().unwrap().iter().any(|p| p["problem"] == "unknown_segment" && p["segment"] == format!("#{segment}")), "{t}");
    // A part names a node by name and keeps it by ID.
    let node = t["nodes"][0]["id"].clone();
    let part = run(&mut s, "set_harness_part", json!({ "harness": "-WH1", "part": "LABEL", "node": node })).unwrap();
    assert_eq!(part["node"], node);
    let h = &s.project().unwrap().harnesses[0];
    assert_eq!(h.parts[0].node, Place::Id(h.nodes[0].id));
}

#[test]
fn a_segment_is_closed_and_named_in_a_routing_rule_by_the_commands() {
    let mut s = demo_session();
    let t = run(&mut s, "store_harness_topology", json!({ "harness": "-WH1" })).and_then(|_| run(&mut s, "harness_topology", json!({ "harness": "-WH1" }))).unwrap();
    let (short, wire) = t["routes"].as_array().unwrap().iter().find_map(|r| Some((r["segments"][0].as_str()?.to_string(), format!("{}|{}", r["from"].as_str()?, r["to"].as_str()?)))).unwrap();
    let old = t["segments"].as_array().unwrap().iter().find(|x| x["id"] == short.as_str()).unwrap().clone();
    assert_eq!(old["closed"], false);
    run(&mut s, "set_harness_segment", json!({ "harness": "-WH1", "id": "SX", "start": old["start"], "end": old["end"], "length": 99_999 })).unwrap();
    let rule = run(&mut s, "add_route_rule", json!({ "wire": wire, "through": "-WH1:SX" })).unwrap();
    assert_eq!((&rule["steps"][0]["harness"], &rule["steps"][0]["name"], &rule["steps"][0]["take"]), (&json!("-WH1"), &json!("SX"), &json!("through")));
    let of = |t: &Value| t["routes"].as_array().unwrap().iter().filter(|r| r["segments"].as_array().is_some_and(|s| s.iter().any(|x| x == "SX"))).map(|r| format!("{}|{}", r["from"].as_str().unwrap(), r["to"].as_str().unwrap())).collect::<Vec<_>>();
    let t = run(&mut s, "harness_topology", json!({ "harness": "-WH1" })).unwrap();
    assert!(!of(&t).is_empty() && of(&t).iter().all(|w| *w == wire), "{:?}", of(&t));
    let t = run(&mut s, "set_harness_segment", json!({ "harness": "-WH1", "id": "SX", "closed": true })).unwrap();
    assert!(of(&t).is_empty());
    let rules = run(&mut s, "list_route_rules", json!({})).unwrap();
    assert!(rules["problems"][0].as_str().unwrap().contains("is closed"), "{rules}");
    assert!(run(&mut s, "add_route_rule", json!({ "wire": wire, "avoid": "-WH1:S99" })).unwrap_err().contains("No segment"));
}

/// The wires of -WH1: in the bundle or not, their length and whether the panel layout routes them.
/// The panel wiring, its report, the wire list, the harness report, the harness interface, the
/// processing list and KBL give the same length.
fn lengths(prj: &Project) -> Vec<(bool, f32, bool)> {
    use openecraft_analysis::reports::table;
    use openecraft_core::harness::joined;
    use openecraft_core::model::ReportKind;
    use openecraft_harness_formats::{harness_export, kbl};
    let an = openecraft_analysis::checked_analysis(prj);
    let ws = harness::wires(prj, &an, "-WH1");
    let doc = harness_export::document(prj, &an, Some("-WH1")).unwrap();
    let rows = harness_export::processing_rows(prj, &an, Some("-WH1")).unwrap();
    let kbl = kbl::export(prj, &an, Some("-WH1")).unwrap();
    let tables = [table(prj, &an, ReportKind::PanelWiring), openecraft_core::exporters::wire_list::production_wire_list(prj, &an)];
    let report = table(prj, &an, ReportKind::HarnessData);
    for (w, json) in ws.iter().zip(doc["harnesses"][0]["wires"].as_array().unwrap()) {
        let (from, to, mm) = (joined(&w.from), joined(&w.to), format!("{:.0}", w.length));
        let routed = an.wiring.iter().find(|r| r.from == from && r.to == to);
        assert_eq!(routed.map(|r| (r.length, r.bundled.is_some())), w.routed.then_some((w.length, w.bundled)), "{from} {to}");
        assert!((json["length_mm"].as_f64().unwrap() as f32 - w.length).abs() < 0.06, "{json}");
        assert_eq!(json["length_source"], if w.bundled { "topology" } else if w.routed { "panel" } else { json["length_source"].as_str().unwrap() });
        let list = rows.iter().find(|r| r.contains(&from) && r.contains(&to)).unwrap();
        assert!(list.iter().any(|c| c.parse::<f32>().is_ok_and(|l| (l - w.length).abs() < 0.06)), "{list:?} {}", w.length);
        assert!(kbl.contains(format!("{:.3}", w.length).trim_end_matches('0').trim_end_matches('.')), "{}", w.length);
        for t in tables.iter().filter(|_| w.routed) {
            let row = t.rows.iter().find(|r| r.contains(&from) && r.contains(&to)).unwrap();
            assert!(row.contains(&mm), "{row:?} {mm}");
        }
        assert!(report.rows.iter().any(|r| r.iter().any(|c| c.trim_end_matches(" *").parse::<f32>().is_ok_and(|l| (l - w.length).abs() < 0.51))), "{mm} in the harness report");
    }
    ws.iter().map(|w| (w.bundled, w.length, w.routed)).collect()
}

/// The test of roadmap 2.42 for the designed bundle.
#[test]
fn a_harness_laid_out_in_its_cabinet_gives_the_routes_and_lengths_of_its_wires() {
    use openecraft_core::harness::topology::{self, polyline_length};
    use openecraft_core::panel::{item_box, Face, ItemKind, DOOR_LOOP};
    use openecraft_core::{archive, storage};
    let (p, mut prj) = crate::builtin::step_testing::setup();
    let mut h = openecraft_core::history::History::new(&prj);
    let mut states = vec![prj.clone()];
    let mut go = |prj: &mut Project, name: &str, args: Value| {
        p.run_txn(p.command(name).unwrap(), &mut h, prj, openecraft_core::engine::Origin::Cli, true, args.as_object().unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
        states.push(prj.clone());
    };
    let drawn = lengths(&prj);
    go(&mut prj, "store_harness_topology", json!({ "harness": "-WH1" }));
    // (A wire the panel layout does not route has its length along a stored bundle anyway.)
    let routed = |v: &[(bool, f32, bool)]| v.iter().filter(|w| w.2).copied().collect::<Vec<_>>();
    assert_eq!(routed(&lengths(&prj)), routed(&drawn), "a stored bundle in no enclosure changes no length");
    go(&mut prj, "place_harness", json!({ "harness": "-WH1", "enclosure": "+CAB1" }));
    let cabinet = prj.layout.enclosures.iter().position(|e| e.name == "+CAB1").unwrap();
    let placed = prj.clone();

    // Every wire over the hinge has its loop, none is in a duct of its own way, and the 3D view shows the bundle.
    let an = openecraft_analysis::checked_analysis(&prj);
    let mut over = 0;
    for (i, w) in an.wiring.iter().enumerate().filter(|(_, w)| w.bundled.is_some()) {
        let b = w.bundled.as_ref().unwrap();
        let crosses = w.door.0.is_some() != w.door.1.is_some();
        over += usize::from(crosses);
        assert!(!crosses || w.length + 0.1 >= polyline_length(&b.points) + prj.layout.wire_reserve + DOOR_LOOP, "{} {}", w.from, w.to);
        assert!(w.route.runs.is_empty() && w.door_routes == (None, None));
        let shown = an.routing.items.iter().find(|it| it.wire == Some(i)).unwrap();
        assert!(shown.routed() && shown.points.first() == b.points.first() && shown.points.last() == b.points.last() && shown.length == w.length);
    }
    assert!(over > 0);
    let first = lengths(&prj);

    // A segment set to a length gives it to its wires, in place of its own with the loop. (One that alone leads to a node: round
    // another its wires would take the shorter way.)
    let (t, ws) = (topology::of(&prj, &an, "-WH1").unwrap(), harness::wires(&prj, &an, "-WH1"));
    let alone = |s: usize| [t.segments[s].start, t.segments[s].end].iter().any(|n| t.segments.iter().filter(|o| o.start == *n || o.end == *n).count() == 1);
    let s = (0..t.segments.len()).find(|&s| alone(s) && t.segments[s].wires.iter().any(|&w| ws[w].bundled)).unwrap();
    let seg = t.segments[s].name.clone();
    go(&mut prj, "set_harness_segment", json!({ "harness": "-WH1", "id": seg, "length": t.segments[s].physical + 1000.0 }));
    let second = lengths(&prj);
    for (i, (a, b)) in first.iter().zip(&second).enumerate().filter(|(_, (a, _))| a.0) {
        let (more, through) = (b.1 - a.1, t.segments[s].wires.contains(&i));
        assert!(if through { (1000.0 - 2.0 * DOOR_LOOP - 0.1..1000.1).contains(&more) } else { more.abs() < 0.1 }, "wire {i}: {a:?} {b:?}");
    }

    // A clip and a sleeve change no length; a segment moved does.
    go(&mut prj, "set_harness_fixing", json!({ "harness": "-WH1", "id": "F1", "kind": "clip", "segment": seg }));
    go(&mut prj, "set_harness_protection", json!({ "harness": "-WH1", "id": "P1", "kind": "sleeve", "segment": seg, "start": 0.1, "end": 0.9 }));
    assert_eq!(lengths(&prj), second);
    go(&mut prj, "set_harness_segment", json!({ "harness": "-WH1", "id": seg, "length": 0.0, "points": "50,900,60" }));
    let third = lengths(&prj);
    assert!(t.segments[s].wires.iter().filter(|&&w| ws[w].bundled).all(|&w| (third[w].1 - first[w].1).abs() > 1.0));

    // Along a duct it fills it.
    let e = &prj.layout.enclosures[cabinet];
    let duct = e.items.iter().find(|i| i.kind == ItemKind::Duct && i.face == Face::Plate && i.w > i.h).unwrap().clone();
    let (low, high) = item_box(e, &duct);
    let (y, z) = ((low[1] + high[1]) / 2.0, (low[2] + high[2]) / 2.0);
    let points = format!("{},{y},{z}; {},{y},{z}", low[0] + 10.0, high[0] - 10.0);
    go(&mut prj, "set_harness_segment", json!({ "harness": "-WH1", "id": seg, "points": points }));
    let an = openecraft_analysis::checked_analysis(&prj);
    let through = an.wiring.iter().filter_map(|w| w.bundled.as_ref()).filter(|b| b.runs.iter().any(|(_, r)| r.duct == duct.id && r.to - r.from > duct.w - 25.0)).count();
    let fill = |an: &openecraft_core::analysis::Analysis| an.duct_fill.iter().find(|f| f.duct == duct.id).map_or(0, |f| f.total_wires);
    assert!(through > 0 && fill(&an) >= through && fill(&an) > fill(&openecraft_analysis::checked_analysis(&placed)));

    // The same from a file and from a folder, and undo gives the first results.
    let last = lengths(&prj);
    let (file, folder) = (archive::convert(&prj.to_json()).unwrap().0, storage::join(&storage::split(&prj).unwrap()).unwrap().0);
    for again in [file, folder] {
        assert_eq!(again.harnesses, prj.harnesses);
        assert_eq!(lengths(&again), last);
    }
    for before in states.iter().rev().skip(1) {
        h.undo(&mut prj);
        assert_eq!(&prj, before);
        if *before == placed {
            assert_eq!(lengths(&prj), first);
        }
    }
    assert_eq!(lengths(&prj), drawn);
}
