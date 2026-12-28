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
    let nx = prj.harnesses[0].nodes.iter().find(|n| n.id == "NX").unwrap();
    assert_eq!((nx.pos, nx.bend_radius), ([10.0, 20.0, 30.0], 25.0));
    assert!(prj.harnesses[0].segments.iter().any(|x| x.start == start && x.end == "NX"));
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
    assert!(!s.project().unwrap().harnesses[0].segments.iter().any(|x| x.start == "NX" || x.end == "NX"));
    assert!(run(&mut s, "set_harness_node", json!({ "harness": "-WH1", "id": "NX", "remove": true })).is_err());
    let cleared = run(&mut s, "clear_harness_topology", json!({ "harness": "-WH1" })).unwrap();
    assert_eq!(cleared["cleared"], true);
    assert!(s.project().unwrap().harnesses[0].nodes.is_empty());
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
    let end = on("-WH1", &prj).nodes[0].id.clone();
    let prj = step(&p, &prj, "set_harness_segment", json!({ "harness": "-WH1", "id": "SX", "start": "NX", "end": end, "points": "10,20,100; 50,20,100" }), true, &[]);
    let prj = step(&p, &prj, "set_harness_protection", json!({ "harness": "-WH1", "id": "P1", "kind": "corrugated_tube", "part": "NW10", "start": 0.1 }), true, &[]);
    let prj = step(&p, &prj, "set_harness_fixing", json!({ "harness": "-WH1", "id": "F1", "kind": "cable_tie", "segment": "SX" }), true, &[]);
    let prj = step(&p, &prj, "set_harness_end", json!({ "harness": "-WH1", "device": "-S1", "terminal": "RING-M4", "strip": 6.0, "usage": "ring terminal" }), true, &[]);
    let prj = step(&p, &prj, "set_harness_part", json!({ "harness": "-WH1", "part": "BAG-1", "kind": "co_pack", "count": 3 }), true, &[]);
    let prj = step(&p, &prj, "set_harness_line", json!({ "harness": "-WH1", "line": "-W1" }), true, &[]);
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
