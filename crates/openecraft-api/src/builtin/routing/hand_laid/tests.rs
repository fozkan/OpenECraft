use super::*;

#[test]
fn routes_laid_by_hand_run_as_recorded() {
    let s = laid_by_hand();
    let prj = s.project().unwrap();
    let now = result(prj);
    is_as_recorded("hand_laid.json", include_str!("hand_laid.json"), &now);
    // Written and read again, they run the same way.
    let read = Project::from_json(&prj.to_json()).unwrap();
    is_as_recorded("hand_laid.json", include_str!("hand_laid.json"), &result(&read));
}

/// The routes of [`laid_by_hand`] in the form of format 2026.12.22, the points beside the rules, as the version
/// before wrote them: opened, saved and opened again, they run as recorded.
#[test]
fn routes_of_a_file_of_the_format_before_run_as_recorded() {
    let old: Value = serde_json::from_str(include_str!("routes_2026.12.22.json")).unwrap();
    let mut v: Value = serde_json::from_str(&demo_session().project().unwrap().to_json()).unwrap();
    v["format"] = json!(20261222);
    let last = old["route_rules"].as_array().unwrap().iter().filter_map(|r| r["id"].as_u64()).max().unwrap();
    v["next_id"] = json!(v["next_id"].as_u64().unwrap().max(last + 1));
    for name in ["controls", "route_rules"] {
        v["layout"][name] = old[name].clone();
    }
    // The numbers of the rules depend on where the points were put into the list.
    let recorded = |of: &Value| {
        let mut of = of.clone();
        let mut messages: Vec<String> = of["messages"].as_array().unwrap().iter().map(|m| m.as_str().unwrap().replace(|c: char| c.is_ascii_digit(), "")).collect();
        messages.sort();
        of["messages"] = json!(messages);
        of
    };
    let then = recorded(&serde_json::from_str(include_str!("hand_laid.json")).unwrap());
    let (prj, conv) = openecraft_core::archive::read_project(v.to_string().as_bytes()).unwrap();
    let laid = old["controls"].as_array().unwrap().iter().filter(|c| c["follow"].is_string() || c["points"].as_array().is_some_and(|p| !p.is_empty())).count();
    assert!(conv.converted() && prj.layout.route_rules.iter().filter(|r| r.lays()).count() == laid, "{:?}", conv.steps);
    let same = |prj: &Project| {
        let mut out = Vec::new();
        differences("", &then, &recorded(&result(prj)), &mut out);
        assert!(out.is_empty(), "{}", out.join("\n"));
    };
    same(&prj);
    let (again, conv) = openecraft_core::archive::read_project(prj.to_json().as_bytes()).unwrap();
    assert!(!conv.converted() && again.layout == prj.layout);
    same(&again);
}

#[test]
fn a_pipe_laid_by_hand_runs_as_recorded() {
    let mut s = with_project(openecraft_core::sample::example("building_services").unwrap());
    let before = s.project().unwrap().clone();
    let key = "hose:=WAT+HR-BF1:2|=WAT+HR-RM1:1";
    let shown = run(&mut s, "show_route", json!({ "key": key, "surfaces": false })).unwrap();
    let way = shown["way"].as_array().unwrap();
    let middle = |i: usize| (way[0]["in_enclosure"][i].as_f64().unwrap() + way[way.len() - 1]["in_enclosure"][i].as_f64().unwrap()) / 2.0;
    let point = json!({ "enclosure": way[0]["enclosure"], "x": middle(0), "y": middle(1) - 200.0, "z": middle(2) + 100.0 });
    run(&mut s, "lay_route", json!({ "key": key, "points": [point] })).unwrap();
    let prj = s.project().unwrap();
    let an = Analysis::build(prj);
    let now = route_json(prj, &an, key);
    let kept: serde_json::Map<String, Value> = ["status", "length_mm", "control_points", "missed_points", "problem", "way"].iter().map(|k| (k.to_string(), now[*k].clone())).collect();
    let before = Analysis::build(&before);
    let others: BTreeMap<&str, f32> = an.routing.items.iter().filter(|i| i.key != key && before.routing.item(&i.key).is_none_or(|b| (b.length - i.length).abs() > 0.5)).map(|i| (i.key.as_str(), i.length.round())).collect();
    is_as_recorded("hand_laid_pipe.json", include_str!("hand_laid_pipe.json"), &json!({ "route": kept, "moved": others }));
}

/// A slanted stretch runs straight from the point before it to its own; from the other end of the wire it is the
/// same way.
#[test]
fn a_slanted_stretch_runs_straight_to_its_point() {
    let mut s = demo_session();
    let points = json!([{ "face": "plate", "x": 330, "y": 480 }, { "face": "plate", "x": 400, "y": 560 }]);
    let slants = |route: &Value| -> f64 {
        let way: Vec<[f64; 3]> = route["way"].as_array().unwrap().iter().map(|w| [0, 1, 2].map(|i| w["in_enclosure"][i].as_f64().unwrap())).collect();
        // How far it runs aslant: the stretch lifts off the plate on its way, so it has several pieces.
        way.windows(2).map(|w| [0, 1].map(|i| (w[0][i] - w[1][i]).abs())).filter(|d| d[0] > 5.0 && d[1] > 5.0).map(|d| d[1]).sum()
    };
    let out = run(&mut s, "lay_route", json!({ "key": SLANTED, "points": points })).unwrap();
    assert!(slants(&out["route"]) < 5.0 && out["route"]["problem"].is_null(), "{}", out["route"]);
    let square = out["route"]["length_mm"].as_f64().unwrap();
    let out = run(&mut s, "set_route_slant", json!({ "key": SLANTED, "index": 2 })).unwrap();
    assert!(slants(&out["route"]) > 70.0 && out["route"]["problem"].is_null(), "{}", out["route"]);
    let slanted = out["route"]["length_mm"].as_f64().unwrap();
    assert!(slanted < square - 20.0, "{slanted} {square}");
    // The ends of the wire exchanged: the same way from the other end, with the same stretch aslant.
    let (from, to) = SLANTED.split_once('|').unwrap();
    run(&mut s, "exchange_connection_ends", json!({ "from": from, "to": to })).unwrap();
    let turned = format!("{to}|{from}");
    let out = run(&mut s, "show_route", json!({ "key": turned, "surfaces": false })).unwrap();
    let at: Vec<f64> = out["control_points"].as_array().unwrap().iter().map(|p| p["at"][0].as_f64().unwrap()).collect();
    assert!(out["key"] == json!(turned) && at[0] > at[1], "{out}");
    assert!(slants(&out) > 70.0 && out["problem"].is_null(), "{out}");
    assert!((out["length_mm"].as_f64().unwrap() - slanted).abs() <= NEAR, "{slanted} {out}");
    // In right angles again.
    let out = run(&mut s, "set_route_slant", json!({ "key": turned, "index": 2, "slant": false })).unwrap();
    assert!(slants(&out["route"]) < 5.0 && (out["route"]["length_mm"].as_f64().unwrap() - square).abs() <= NEAR, "{square} {}", out["route"]);
}

#[test]
fn whole_numbers_of_a_result_differ_by_any_change() {
    let mut out = Vec::new();
    differences("", &json!({ "layer": 0, "length_mm": 903.0 }), &json!({ "layer": -1, "length_mm": 903.6 }), &mut out);
    assert_eq!(out, ["/layer: 0 -> -1"]);
}

/// A wire with points on the door only, a rule of its own and a general rule that disagrees: the order of the two
/// rules decides its way in the cabinet, and its points lead it on the door whichever wins.
#[test]
fn rules_in_their_order_lead_a_wire_with_points_on_the_door_only() {
    const KEY: &str = "-K1:A2|-P1:X2";
    let mut s = demo_session();
    let out = run(&mut s, "lay_route", json!({ "key": KEY, "points": [{ "face": "door", "x": 250, "y": 640 }], "enclosure": "+CAB1" })).unwrap();
    assert_eq!(out["route"]["problem"], Value::Null);
    // The length, the ducts, the way on the door and what the check of the rules says.
    let state = |s: &mut Session| {
        let an = Analysis::build(s.project().unwrap());
        let w = an.wiring.iter().find(|w| routing3d::wire_key(w) == KEY).unwrap();
        let ducts: Vec<u64> = w.route.runs.iter().map(|r| r.duct).collect();
        let said: Vec<String> = routing3d::manual::rule_problems(s.project().unwrap(), &an.wiring, &an.routing).iter().map(|i| i.message()).collect();
        let (length, potential) = (w.length, w.potential.clone());
        let shown = run(s, "show_route", json!({ "key": KEY })).unwrap();
        assert_eq!((&shown["problem"], &shown["missed_points"]), (&Value::Null, &json!([])));
        let door = shown["on_door"].as_array().unwrap().clone();
        assert!(door[0]["way"].as_array().unwrap().contains(&json!([250.0, 640.0])), "{door:?}");
        (length, ducts, door, said, potential)
    };
    let is = |now: &(f32, Vec<u64>, Vec<Value>, Vec<String>, String), length: f32, ducts: &[u64], said: &[&str]| {
        assert!((now.0 - length).abs() <= NEAR as f32 && now.1 == ducts && now.3 == said, "{now:?}");
    };
    let free = state(&mut s);
    is(&free, 1513.0, &[114, 111], &[]);
    // Its own rule alone leads it a long way round.
    let own = run(&mut s, "add_route_rule", json!({ "wire": KEY, "through": "110" })).unwrap();
    let led = state(&mut s);
    is(&led, 2654.0, &[114, 112, 110, 111], &[]);
    // The general rule above it wins: the wire goes back.
    let general = run(&mut s, "add_route_rule", json!({ "potential": free.4, "avoid": "110", "position": 1 })).unwrap();
    assert_eq!((general["position"].as_u64(), own["position"].as_u64()), (Some(1), Some(2)), "the points are a rule too");
    let above = state(&mut s);
    is(&above, 1513.0, &[114, 111], &["Routing rule 3: step 1 is overruled by routing rule 1"]);
    // Below it, its own rule holds.
    run(&mut s, "move_route_rule", json!({ "id": general["id"], "position": 3 })).unwrap();
    let below = state(&mut s);
    is(&below, 2654.0, &[114, 112, 110, 111], &["Routing rule 3: step 1 is overruled by routing rule 2 for -K1:A2 – -P1:X2"]);
    assert!([&led, &above, &below].iter().all(|x| x.2 == free.2), "{free:?} {led:?} {above:?} {below:?}");
}
