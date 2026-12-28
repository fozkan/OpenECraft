use super::*;
use crate::macros::MacroLibrary;
use serde_json::{from_value, json};

fn values(list: &[(&str, &str)]) -> Values {
    list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// The pump station of the plan of 2.24, with a starter below each pump.
fn station() -> MacroLibrary {
    let page = |name: &str, text: &str| json!({"name": name, "kind": "Page", "clip": {"texts": [{"id": 1, "text": text, "size": 2.5}]}});
    let mut feeder = page("Pump feeder", "Pump {number}");
    feeder["variant"] = json!("DOL");
    feeder["variants"] = json!([{"name": "SD", "clip": {"texts": [{"id": 1, "text": "Star-delta {REMARK}", "size": 2.5}]}}]);
    feeder["components"] = json!([{"key": "motor", "macro": "Motor", "structure": {"product": "\"M1\""}}]);
    let station = json!({
        "name": "Pump station",
        "parameters": [
            {"name": "pumps", "kind": "number", "default": "2", "values": ["1", "2", "3", "4"]},
            {"name": "power", "kind": "number", "default": "4"},
            {"name": "heater", "kind": "bool", "default": "false"}
        ],
        "components": [
            {"key": "supply", "macro": "Supply"},
            {"key": "pump", "macro": "Pump feeder", "count": "pumps",
             "values": {"number": "index", "variant": "if(power > 5.5, \"SD\", \"DOL\")"},
             "structure": {"location": "join(\"\", \"P\", index)"}},
            {"key": "heater", "macro": "Heater", "enable": "heater"}
        ]
    });
    from_value(json!({"macros": [station, feeder, page("Supply", "Supply"), page("Heater", "Heater"), page("Motor", "Motor")]})).unwrap()
}

fn tree(lib: &MacroLibrary, list: &[(&str, &str)]) -> Result<Vec<Node>, String> {
    component_tree(&|name| lib.get(name), &lib.macros[0], &values(list))
}

fn paths(tree: &[Node]) -> Vec<&str> {
    tree.iter().filter(|n| n.state == State::On).map(|n| n.path.as_str()).collect()
}

fn at<'t>(tree: &'t [Node], path: &str) -> &'t Node {
    tree.iter().find(|n| n.path == path).unwrap()
}

fn wrong(lib: &MacroLibrary) -> Vec<String> {
    problems(&|name| lib.get(name), &lib.macros[0])
}

/// The library with the macro at `i` changed.
fn with(i: usize, change: impl Fn(&mut Macro)) -> MacroLibrary {
    let mut lib = station();
    change(&mut lib.macros[i]);
    lib
}

#[test]
fn the_pump_station_has_the_components_its_values_ask_for() {
    let lib = station();
    assert_eq!(wrong(&lib), [""; 0]);
    assert_eq!(paths(&tree(&lib, &[]).unwrap()), ["", "supply", "pump[1]", "pump[1]/motor", "pump[2]", "pump[2]/motor"]);
    let one = tree(&lib, &[("pumps", "1"), ("heater", "true")]).unwrap();
    assert_eq!(paths(&one), ["", "supply", "pump[1]", "pump[1]/motor", "heater"]);
    let four = tree(&lib, &[("pumps", "4"), ("power", "5.5")]).unwrap();
    assert_eq!((four.len(), &at(&four, "heater").state), (11, &State::Off));
    assert_eq!(at(&four, "pump[4]").given, values(&[("number", "4"), ("variant", "DOL")]));
    let strong = tree(&lib, &[("power", "7.5")]).unwrap();
    assert_eq!(at(&strong, "pump[2]").completed.values["variant"], "SD");
    // The root only groups; a component has the structure identifiers of the one around it.
    assert_eq!((strong[0].page, at(&strong, "pump[2]").page), (false, true));
    assert_eq!(at(&strong, "pump[2]/motor").structure, values(&[("location", "P2"), ("product", "M1")]));
    assert!(tree(&lib, &[("pumps", "5")]).unwrap()[0].state != State::On);
}

#[test]
fn a_failing_rule_stops_its_component_and_not_the_others() {
    let failing = |change: fn(&mut Component)| {
        let t = tree(&with(0, |m| change(&mut m.components[1])), &[]).unwrap();
        assert_eq!((t[1].state.clone(), t.last().unwrap().state.clone()), (State::On, State::Off));
        let failed: Vec<String> = t.iter().filter(|n| matches!(&n.state, State::Failed(e) if !e.is_empty())).map(|n| n.path.clone()).collect();
        assert!(!t.iter().any(|n| n.path.contains('/') && failed.iter().any(|f| n.path.starts_with(f.as_str()))));
        failed
    };
    assert_eq!(failing(|c| c.count = "pumps / 0".into()), ["pump"]);
    assert_eq!(failing(|c| c.count = "pumps / 4".into()), ["pump"]);
    assert_eq!(failing(|c| c.count = "0 - pumps".into()), ["pump"]);
    assert_eq!(failing(|c| c.enable = "gone".into()), ["pump[1]", "pump[2]"]);
    assert_eq!(failing(|c| c.macro_name = "Gone".into()), ["pump[1]", "pump[2]"]);
    assert_eq!(failing(|c| drop(c.structure.insert("room".into(), "1".into()))), ["pump[1]", "pump[2]"]);
    // Only the second one gets a variant there is not.
    assert_eq!(failing(|c| drop(c.values.insert("variant".into(), "if(index = 2, \"X\", \"SD\")".into()))), ["pump[2]"]);
    // A switched-off component reads no other rule.
    let off = with(0, |m| m.components[2].values = values(&[("x", "1 / 0")]));
    assert_eq!(tree(&off, &[]).unwrap().last().unwrap().state, State::Off);
}

#[test]
fn a_rule_chooses_the_macro_from_the_list_of_a_parameter() {
    let lib = with(0, |m| {
        m.parameters.push(Parameter { name: "extra".into(), kind: ParameterKind::Macro, default: Some("Heater".into()), values: vec!["Heater".into(), "Supply".into()] });
        m.components[2] = Component { key: "extra".into(), macro_name: "{extra}".into(), ..Default::default() };
    });
    assert_eq!(wrong(&lib), [""; 0]);
    assert_eq!(at(&tree(&lib, &[]).unwrap(), "extra").macro_name, "Heater");
    assert_eq!(at(&tree(&lib, &[("extra", "Supply")]).unwrap(), "extra").macro_name, "Supply");
    let mut open = lib.clone();
    open.macros[0].parameters[3].values.clear();
    assert!(matches!(at(&tree(&open, &[]).unwrap(), "extra").state, State::Failed(_)));
    assert!(open.macros[0].problems(&Default::default()).iter().any(|p| p.contains("extra")));
    let mut gone = lib;
    gone.macros[0].parameters[3].values.push("Gone".into());
    assert!(wrong(&gone).iter().any(|p| p.contains("Gone")));
}

#[test]
fn a_macro_that_contains_itself_is_refused() {
    let part = |name: &str| Component { key: "part".into(), macro_name: name.into(), ..Default::default() };
    let own = with(0, |m| m.components.push(part("Pump station")));
    assert!(wrong(&own).iter().any(|p| p.contains("Pump station / Pump station")), "{:?}", wrong(&own));
    // Through the motor of a pump.
    let through = with(4, |m| m.components.push(part("Pump station")));
    assert!(wrong(&through).iter().any(|p| p.contains("Pump station / Pump feeder / Motor / Pump station")), "{:?}", wrong(&through));
    let t = tree(&through, &[]).unwrap();
    assert!(matches!(&at(&t, "pump[1]/motor/part").state, State::Failed(e) if e.contains("Pump station / Pump feeder / Motor / Pump station")));
    assert_eq!(t.len(), 9);
    // Through a macro a parameter can choose.
    let chosen = with(3, |m| {
        m.parameters.push(Parameter { name: "sort".into(), kind: ParameterKind::Macro, default: Some("Motor".into()), values: vec!["Motor".into(), "Pump station".into()] });
        m.components.push(part("{sort}"));
    });
    assert!(wrong(&chosen).iter().any(|p| p.contains("Pump station / Heater / Pump station")));
}

#[test]
fn a_tree_has_a_limit() {
    let many = |rule: &str| tree(&with(0, |m| m.components[1].count = rule.into()), &[]);
    // The supply, the heater, and a motor for each pump.
    assert_eq!(many("499").unwrap().len(), 1_001);
    assert!(many("500").unwrap_err().contains("1000"));
    assert!(many("1000000000000000").is_err());
    let long = |rule: &str| tree(&with(0, |m| _ = m.components[1].values.insert("number".into(), rule.into())), &[]).unwrap();
    assert_eq!(at(&long("repeat(\"x\", 2000)"), "pump[1]").state, State::On);
    assert!(matches!(&at(&long("repeat(\"x\", 2001)"), "pump[1]").state, State::Failed(e) if e.contains("2000")));
}

#[test]
fn what_no_values_can_mend_is_named() {
    let told = |change: fn(&mut Macro), what: &str| {
        let list = wrong(&with(0, change));
        assert!(list.iter().any(|p| p.contains(what)), "{what}: {list:?}");
    };
    told(|m| m.components[1].macro_name = "Gone".into(), "Gone");
    told(|m| m.components[1].macro_name = "{pumps}".into(), "pumps");
    told(|m| m.components[1].key = "Pump 1".into(), "Pump 1");
    told(|m| m.components[1].key = "supply".into(), "supply");
    told(|m| m.components[1].count = "index".into(), "index");
    told(|m| m.components[1].enable = "colour".into(), "colour");
    told(|m| m.components[1].enable = "1 +".into(), "1 +");
    told(|m| drop(m.components[1].values.insert("speed".into(), "1".into())), "speed");
    told(|m| drop(m.components[1].structure.insert("room".into(), "1".into())), "room");
    told(|m| m.parameters[1].name = "index".into(), "index");
    told(|m| m.clip.texts.push(Default::default()), "Pump station");
    // A placeholder of another variant is one of the macro.
    assert_eq!(wrong(&with(0, |m| drop(m.components[1].values.insert("REMARK".into(), "power".into())))), [""; 0]);
    let mut lib = station();
    lib.macros[2].kind = MacroKind::Window;
    assert!(wrong(&lib).iter().any(|p| p.contains("Supply")));
    assert!(matches!(at(&tree(&lib, &[]).unwrap(), "supply").state, State::Failed(_)));
}

#[test]
fn a_macro_without_components_is_written_as_before() {
    let lib = station();
    assert!(!serde_json::to_string(&lib.macros[2]).unwrap().contains("components"));
    let text = serde_json::to_string(&lib.macros[0]).unwrap();
    assert!(text.contains("\"macro\":\"Supply\"}"), "{text}");
    assert_eq!(serde_json::from_str::<Macro>(&text).unwrap(), lib.macros[0]);
}
