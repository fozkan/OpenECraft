use super::*;
use crate::netlist::Netlist;
use crate::simulation::{Circuit, Run};
use crate::testkit::Kit;
use serde_json::json;

/// +24V, the switch -S1 and the lamp -P1 to 0V; the lamp has no part.
fn lamp_circuit(switch: &str) -> Kit {
    let mut k = Kit::new();
    let plus = k.sym("pot_24", 20.0, 20.0, "", "");
    let minus = k.sym("pot_0v", 20.0, 120.0, "", "");
    let s1 = k.sym(switch, 60.0, 40.0, "-S1", "");
    let p1 = k.sym("lamp", 60.0, 80.0, "-P1", "");
    k.wire((plus, ""), (s1, "13"));
    k.wire((s1, "14"), (p1, "X1"));
    k.wire((p1, "X2"), (minus, ""));
    k
}

fn declared(v: serde_json::Value) -> Model {
    serde_json::from_value::<Declared>(v).unwrap().model().unwrap()
}

fn run_with(k: &Kit, model: Option<Model>) -> Run {
    let mut models = builtin();
    models.extend(model);
    Run::new(Circuit::build_with(&k.prj, &Netlist::build(&k.prj, true), &models))
}

#[test]
fn the_built_in_models_have_names_of_their_own() {
    let names: Vec<String> = builtin().into_iter().map(|m| m.name).collect();
    let mut unique = names.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), names.len());
}

#[test]
fn a_declared_model_gives_the_data_the_project_lacks() {
    let k = lamp_circuit("sel");
    let plain = run_with(&k, None);
    assert_eq!(plain.circuit().assumptions.len(), 1, "the power of the lamp is assumed");
    let beacon = declared(json!({ "name": "beacon", "title": "Beacon", "symbols": ["lamp"], "kind": "Signal", "paths": [{ "type": "load", "a": "X1", "b": "X2" }], "power": 12, "voltage": 24 }));
    assert_eq!(crate::params::text(&beacon.title), "Beacon");
    let mut run = run_with(&k, Some(beacon));
    assert!(run.circuit().assumptions.is_empty());
    let (s1, p1) = (run.circuit().find_device("-S1").unwrap(), run.circuit().find_device("-P1").unwrap());
    run.operate(s1, true);
    assert!((run.device_power(p1) - 12.0).abs() < 0.1, "{}", run.device_power(p1));
    assert!((run.device_current(p1) - 0.5).abs() < 0.01);
}

#[test]
fn a_model_registered_later_replaces_the_built_in_one() {
    let k = lamp_circuit("pb_no");
    let opener = declared(json!({ "name": "opener", "symbols": ["pb_no"], "kind": "PushbuttonNc", "drive": "hand", "paths": [{ "type": "pole", "a": 0, "b": 1, "closes": false }] }));
    let mut run = run_with(&k, Some(opener));
    let (s1, p1) = (run.circuit().find_device("-S1").unwrap(), run.circuit().find_device("-P1").unwrap());
    assert!(run.device_works(p1), "closed at rest");
    assert!(run.operate(s1, true));
    assert!(!run.device_works(p1));
    assert!(!run.circuit().devices[s1].latching);
}

#[test]
fn a_model_leaves_symbols_whose_connection_points_it_does_not_find() {
    let k = lamp_circuit("sel");
    let wrong = declared(json!({ "name": "wrong", "symbols": ["lamp"], "kind": "Signal", "paths": [{ "type": "load", "a": "L", "b": 7 }], "power": 500 }));
    let run = run_with(&k, Some(wrong));
    assert_eq!(run.circuit().assumptions.len(), 1, "the built-in model stands in");
}

#[test]
fn a_declared_model_needs_symbols_and_paths() {
    let e = Declared { name: "empty".into(), ..Default::default() }.model().err().unwrap();
    assert!(e.contains("empty"), "{e}");
}

/// A copy of a symbol in the project behaves like the symbol, also a copy of the copy.
#[test]
fn copied_symbols_have_the_model_of_the_ones_they_are_copies_of() {
    let mut other = Vec::new();
    for d in crate::symbols::library().iter() {
        let mut k = Kit::new();
        let mut keys = vec![d.key.to_string()];
        for _ in 0..2 {
            let copy = crate::symlib::from_def(&k.prj.symbol(keys.last().unwrap()).unwrap(), &k.prj.symbols);
            keys.push(copy.key.clone());
            k.prj.symbols.push(copy);
        }
        let shapes: Vec<Option<Shape>> = keys
            .iter()
            .map(|key| {
                k.sym(key, 60.0, 60.0, "-Z1", "");
                let s = k.prj.pages[0].symbols.pop().unwrap();
                shape(&builtin(), &k.prj, &s, &k.prj.symbol(key).unwrap())
            })
            .collect();
        if shapes[1] != shapes[0] || shapes[2] != shapes[0] {
            other.push(format!("{}: {shapes:?}", d.key));
        }
    }
    assert!(other.is_empty(), "{other:#?}");
}
