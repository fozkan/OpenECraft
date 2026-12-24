//! Routes laid by hand as the routing lays them: every way, length, duct fill and message of a project that
//! has one of each kind, recorded before the points become steps of the routing rules (plan 2.27, "Points as
//! steps"). A change that is to alter none of them leaves the recorded files as they are.

use super::*;
use crate::builtin::testing::*;
use std::collections::{BTreeMap, BTreeSet};

/// Lengths, places and percentages may differ by this much: rounding, not another way. Whole numbers (points,
/// ducts, layers, wires in a duct) may not.
const NEAR: f64 = 1.0;

/// The wires and the cable of the demo that are laid by hand.
const PLATE: &str = "-Q1:2|-K1:1";
const BESIDE: &str = "-Q1:4|-K1:3";
const SLOTS: &str = "-K1:2|-X1:1";
const SLANTED: &str = "-K1:4|-X1:2";
const JOINED: &str = "-Q1:6|-K1:5";
const STACKED: &str = "-K1:6|-X1:3";
/// It has a point and a rule of its own, which leads it.
const RULED: &str = "-K1:84|-A1:I0.2";

fn result(prj: &Project) -> Value {
    let an = Analysis::build(prj);
    let routes: BTreeMap<String, Value> = an
        .routing
        .items
        .iter()
        .map(|i| {
            let r = route_json(prj, &an, &i.key);
            // Of those laid by the automatic routing the length tells whether they moved.
            let shown: &[&str] = match routing3d::manual::control(&prj.layout, &i.key) {
                Some(_) => &["status", "length_mm", "control_points", "follows", "layer", "missed_points", "automatic_stretches", "stripped_mm", "cores", "problem", "way", "on_door"],
                None => &["status", "length_mm", "core_of"],
            };
            (i.key.clone(), shown.iter().map(|k| (k.to_string(), r[*k].clone())).collect::<serde_json::Map<_, _>>().into())
        })
        .collect();
    let wires: BTreeMap<String, f32> = an.wiring.iter().map(|w| (routing3d::wire_key(w), w.length.round())).collect();
    let fill: BTreeMap<String, Value> = an.duct_fill.iter().map(|f| (f.duct.to_string(), json!([f.percent.round(), f.wires, f.total_wires]))).collect();
    let of_rules = routing3d::manual::rule_problems(prj, &an.wiring, &an.routing);
    let mut messages: Vec<String> = an.routing.problems.iter().map(|p| p.message.clone()).chain(of_rules.iter().map(|i| i.message())).collect();
    messages.sort();
    json!({ "routes": routes, "wires": wires, "fill": fill, "messages": messages })
}

/// Where `now` differs from `then`, by the place in the result.
fn differences(at: &str, then: &Value, now: &Value, out: &mut Vec<String>) {
    match (then, now) {
        (Value::Object(a), Value::Object(b)) => {
            for k in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
                differences(&format!("{at}/{k}"), a.get(k).unwrap_or(&Value::Null), b.get(k).unwrap_or(&Value::Null), out);
            }
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => a.iter().zip(b).enumerate().for_each(|(i, (a, b))| differences(&format!("{at}/{i}"), a, b, out)),
        (Value::Number(a), Value::Number(b)) if a.is_f64() && b.is_f64() && (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() <= NEAR => {}
        _ if then == now => {}
        _ => out.push(format!("{at}: {then} -> {now}")),
    }
}

/// The measures of `v` in tenths of a millimetre.
fn in_tenths(v: &mut Value) {
    match v {
        Value::Object(m) => m.values_mut().for_each(in_tenths),
        Value::Array(l) => l.iter_mut().for_each(in_tenths),
        Value::Number(n) if n.is_f64() => *v = json!((n.as_f64().unwrap() * 10.0).round() / 10.0),
        _ => {}
    }
}

/// The result with a line for each entry, as it is recorded.
fn written(v: &Value) -> String {
    let part = |(name, v): (&String, &Value)| match v {
        Value::Object(m) => format!("{}: {{\n{}\n}}", json!(name), m.iter().map(|(k, v)| format!("{}: {v}", json!(k))).collect::<Vec<_>>().join(",\n")),
        v => format!("{}: {v}", json!(name)),
    };
    format!("{{\n{}\n}}\n", v.as_object().unwrap().iter().map(part).collect::<Vec<_>>().join(",\n"))
}

fn is_as_recorded(name: &str, recorded: &str, now: &Value) {
    let then: Value = serde_json::from_str(recorded).unwrap_or(Value::Null);
    let mut out = Vec::new();
    differences("", &then, now, &mut out);
    if !out.is_empty() {
        let file = std::env::temp_dir().join(format!("openecraft-{name}"));
        let mut now = now.clone();
        in_tenths(&mut now);
        std::fs::write(&file, written(&now)).unwrap();
        panic!("{} differences, the result is in {}:\n{}", out.len(), file.display(), out.join("\n"));
    }
}

fn duct_at(s: &Session, near: f32) -> u64 {
    let ducts = s.project().unwrap().layout.enclosures[0].items.iter().filter(|i| i.kind == panel::ItemKind::Duct && i.w > i.h && i.y > near);
    ducts.min_by(|a, b| a.y.total_cmp(&b.y)).unwrap().id
}

/// The demo with a wire over points on the plate, one through slots, one over the door, a slanted one, wires beside
/// others all the way, on the door and from a place on, a stripped cable whose core has a point, and layers.
fn laid_by_hand() -> Session {
    let mut s = demo_session();
    let mut lay = |name: &str, args: Value| {
        let out = run(&mut s, name, args.clone()).unwrap_or_else(|e| panic!("{name} {args}: {e}"));
        assert_eq!(out["route"]["problem"], Value::Null, "{name} {args}");
        out
    };
    lay("lay_route", json!({ "key": PLATE, "points": [{ "face": "plate", "x": 130, "y": 230 }, { "face": "plate", "x": 130, "y": 310 }] }));
    lay("follow_route", json!({ "key": BESIDE, "leader": PLATE }));
    lay("lay_route", json!({ "key": SLANTED, "points": [{ "face": "plate", "x": 330, "y": 480 }, { "face": "plate", "x": 400, "y": 560, "slant": true }] }));
    lay("lay_route", json!({ "key": JOINED, "points": [{ "face": "plate", "x": 170, "y": 200 }] }));
    lay("follow_route", json!({ "key": JOINED, "leader": PLATE, "from": { "face": "plate", "x": 130, "y": 260 } }));
    let duct = duct_at(&s, 400.0);
    let potential = Analysis::build(s.project().unwrap()).wiring.iter().find(|w| routing3d::wire_key(w) == SLOTS).unwrap().potential.clone();
    let mut lay = |name: &str, args: Value| run(&mut s, name, args.clone()).unwrap_or_else(|e| panic!("{name} {args}: {e}"));
    lay("lay_route", json!({ "key": SLOTS, "points": [{ "duct": duct, "side": 1, "x": 80 }, { "duct": duct, "side": 1, "x": 280 }] }));
    lay("stack_route", json!({ "key": STACKED, "place": "bottom" }));
    // What wins today: the rule of a wire before its points, the points before a general rule.
    lay("lay_route", json!({ "key": RULED, "points": [{ "face": "plate", "x": 330, "y": 480 }] }));
    lay("add_route_rule", json!({ "wire": RULED, "through": duct.to_string() }));
    lay("add_route_rule", json!({ "potential": potential, "avoid": duct.to_string() }));
    // Over the door, and one beside it.
    let an = Analysis::build(s.project().unwrap());
    let to_door: Vec<_> = an.wiring.iter().filter(|w| w.door.0.is_some() != w.door.1.is_some() && w.legs.is_empty() && an.routing.item(&routing3d::wire_key(w)).is_some()).collect();
    let first = to_door[0].door.0.is_some();
    let follower = to_door[1..].iter().find(|w| w.door.0.is_some() == first).unwrap();
    let (lead, follower) = (routing3d::wire_key(to_door[0]), routing3d::wire_key(follower));
    let mut points = vec![json!({ "face": "door", "x": 250, "y": 640 }), json!({ "face": "door", "x": 90, "y": 600 }), json!({ "face": "plate", "x": 60, "y": 560 }), json!({ "face": "plate", "x": 60, "y": 460 })];
    if !first {
        points.reverse();
    }
    run(&mut s, "lay_route", json!({ "key": lead, "points": points, "enclosure": "+CAB1" })).unwrap();
    run(&mut s, "follow_route", json!({ "key": follower, "leader": lead })).unwrap();
    // The cable, its sheath cut on its way.
    let way = run(&mut s, "show_route", json!({ "key": "-W1", "surfaces": false })).unwrap()["way"][3].clone();
    let an = Analysis::build(s.project().unwrap());
    let end = an.routing.item("-W1").unwrap().ends.iter().position(|e| e.cores.len() > 1).unwrap() + 1;
    let at = |dx: f64| json!({ "enclosure": way["enclosure"], "x": way["in_enclosure"][0].as_f64().unwrap() + dx, "y": way["in_enclosure"][1], "z": way["in_enclosure"][2] });
    let out = run(&mut s, "strip_cable", json!({ "key": "-W1", "end": end, "point": at(0.0), "exact": true })).unwrap();
    let core = |n: usize| out["route"]["cores"][n]["key"].clone();
    run(&mut s, "lay_route", json!({ "key": core(0), "points": [at(30.0)] })).unwrap();
    run(&mut s, "follow_route", json!({ "key": core(1), "leader": core(0) })).unwrap();
    s
}

#[cfg(test)]
mod tests;
