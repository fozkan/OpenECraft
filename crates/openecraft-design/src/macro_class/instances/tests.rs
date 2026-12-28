use super::*;
use crate::macro_boxes;
use serde_json::{from_value, json};

/// A station with pumps, each with the starter a parameter chooses, and a switched heater.
fn library() -> MacroLibrary {
    let page = |name: &str| json!({"name": name, "kind": "Page", "clip": {"symbols": [{"id": 1, "sym": "no_contact", "tag": "-K1"}], "texts": [{"id": 1, "text": "{number}", "size": 2.5}]}});
    let mut pump = page("Pump");
    pump["variants"] = json!([{"name": "B", "clip": {"texts": [{"id": 1, "text": "B", "size": 2.5}]}}]);
    let station = json!({
        "name": "Station",
        "parameters": [
            {"name": "pumps", "kind": "number", "default": "2"},
            {"name": "heater", "kind": "bool", "default": "false"},
            {"name": "starter", "kind": "macro", "default": "Direct", "values": ["Direct", "Soft"]}
        ],
        "components": [
            {"key": "pump", "macro": "Drive", "count": "pumps", "values": {"starter": "starter"}, "structure": {"location": "join(\"\", \"P\", index)"}},
            {"key": "heater", "macro": "Heater", "enable": "heater"}
        ]
    });
    let drive = json!({
        "name": "Drive",
        "parameters": [{"name": "starter", "kind": "macro", "default": "Direct", "values": ["Direct", "Soft"]}],
        "components": [{"key": "power", "macro": "Pump"}, {"key": "starter", "macro": "{starter}"}]
    });
    from_value(json!({"macros": [station, drive, pump, page("Direct"), page("Soft"), page("Heater"), page("Other")]})).unwrap()
}

fn given(list: &[(&str, &str)]) -> Given {
    list.iter().map(|(k, v)| (k.to_string(), Some(v.to_string()))).collect()
}

fn none(name: &str) -> Given {
    BTreeMap::from([(name.to_string(), None)])
}

fn project() -> (Project, u64) {
    let mut prj = Project::default();
    let id = create(&mut prj, &library(), "North", "Station").unwrap();
    (prj, id)
}

fn instance(prj: &Project, id: u64) -> &ConfigInstance {
    prj.configuration.instance(id).unwrap()
}

fn on(prj: &Project, id: u64) -> Vec<String> {
    tree(prj, instance(prj, id)).unwrap().into_iter().filter(|n| n.state == State::On).map(|n| n.path).collect()
}

#[test]
fn a_configuration_brings_every_macro_it_can_contain_and_needs_no_library() {
    let (mut prj, id) = project();
    let names: Vec<&str> = prj.component_classes.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Station", "Direct", "Soft", "Drive", "Heater", "Pump"]);
    // One without parameters is whole, and its symbol has a key.
    let pump = macros::kept(&prj, "Pump").unwrap();
    assert_eq!((pump.variants.len(), pump.children.len()), (1, 1));
    assert_eq!(on(&prj, id), ["", "pump[1]", "pump[1]/power", "pump[1]/starter", "pump[2]", "pump[2]/power", "pump[2]/starter"]);
    // Also a macro that was not chosen before.
    set_values(&mut prj, id, &given(&[("pumps", "1"), ("starter", "Soft")]), &given(&[("function", "PU1"), ("location", "ROOM")])).unwrap();
    let t = tree(&prj, instance(&prj, id)).unwrap();
    let starter = t.iter().find(|n| n.path == "pump[1]/starter").unwrap();
    assert_eq!((starter.macro_name.as_str(), starter.structure["function"].as_str(), starter.structure["location"].as_str()), ("Soft", "PU1", "P1"));
    assert_eq!(t[0].structure["location"], "ROOM");
    // A second one from the macros of the project.
    let kept = prj.component_classes.clone();
    create(&mut prj, &MacroLibrary::default(), "South", "Station").unwrap();
    assert_eq!(prj.component_classes, kept);
}

#[test]
fn a_configuration_that_cannot_be_is_refused_without_a_change() {
    let refused = |lib: &MacroLibrary, name: &str, m: &str| {
        let mut prj = project().0;
        let before = prj.clone();
        let e = create(&mut prj, lib, name, m).unwrap_err();
        assert_eq!(prj, before);
        e
    };
    assert!(refused(&library(), " ", "Station").contains("name"));
    assert!(refused(&library(), "North", "Station").contains("North"));
    assert!(refused(&library(), "South", "Gone").contains("Gone"));
    let mut lib = library();
    lib.macros[1].components[0].macro_name = "Gone".into();
    let e = refused(&lib, "South", "Station");
    assert!(e.contains("Drive") && e.contains("Gone"), "{e}");
    lib.macros[1].components[0].macro_name = "Station".into();
    assert!(refused(&lib, "South", "Station").contains("Station / Drive / Station"));
}

#[test]
fn values_are_checked_as_when_a_macro_is_inserted() {
    let (mut prj, id) = project();
    let before = prj.clone();
    for (name, value) in [("colour", "red"), ("pumps", "many"), ("starter", "Heater"), ("pumps", "1001")] {
        assert!(set_values(&mut prj, id, &given(&[(name, value)]), &Given::new()).is_err(), "{name}={value}");
    }
    assert!(set_values(&mut prj, id, &Given::new(), &given(&[("room", "1")])).unwrap_err().contains("room"));
    assert_eq!(prj, before);
    set_values(&mut prj, id, &given(&[("pumps", " 3 "), ("heater", "")]), &given(&[("location", "R1")])).unwrap();
    assert_eq!(instance(&prj, id).values, BTreeMap::from([("pumps".to_string(), "3".to_string())]));
    set_values(&mut prj, id, &none("pumps"), &none("location")).unwrap();
    assert_eq!(prj, before);
}

#[test]
fn a_pin_wins_over_the_rule_of_the_component() {
    let (mut prj, id) = project();
    pin(&mut prj, id, "pump[1]", Some(Pin::Off)).unwrap();
    pin(&mut prj, id, "heater", Some(Pin::On)).unwrap();
    pin(&mut prj, id, "pump[2]", Some(Pin::Detached)).unwrap();
    assert_eq!(on(&prj, id), ["", "pump[2]", "pump[2]/power", "pump[2]/starter", "heater"]);
    assert_eq!(tree(&prj, instance(&prj, id)).unwrap().iter().find(|n| n.path == "pump[2]").unwrap().pin, Some(Pin::Detached));
    assert!(pin(&mut prj, id, "pump[3]", Some(Pin::Off)).unwrap_err().contains("pump[3]"));
    assert!(pin(&mut prj, id, "pump[3]", None).is_err());
    pin(&mut prj, id, "", Some(Pin::Off)).unwrap();
    assert!(on(&prj, id).is_empty());
    pin(&mut prj, id, "", None).unwrap();
    pin(&mut prj, id, "heater", None).unwrap();
    assert_eq!(on(&prj, id).last().unwrap(), "pump[2]/starter");
}

#[test]
fn a_pin_is_gone_only_where_the_tree_says_so() {
    let (mut prj, id) = project();
    let gone = |prj: &Project| {
        let i = instance(prj, id);
        gone_pins(&tree(prj, i).unwrap(), i).into_iter().map(str::to_string).collect::<Vec<_>>()
    };
    for path in ["pump[2]/power", "pump[1]"] {
        pin(&mut prj, id, path, Some(Pin::Off)).unwrap();
    }
    assert!(gone(&prj).is_empty());
    // Below a component that is switched off nothing is resolved.
    pin(&mut prj, id, "pump[2]", Some(Pin::Off)).unwrap();
    assert!(gone(&prj).is_empty());
    set_values(&mut prj, id, &given(&[("pumps", "1")]), &Given::new()).unwrap();
    assert_eq!(gone(&prj), ["pump[2]", "pump[2]/power"]);
    pin(&mut prj, id, "pump[2]", None).unwrap();
    assert_eq!(gone(&prj), ["pump[2]/power"]);
    // The number of pumps fails: nothing says there is no second one.
    let mut station = macros::kept(&prj, "Station").unwrap().clone();
    station.components[0].count = "pumps / 0".into();
    macros::put(&mut prj, &station);
    assert!(gone(&prj).is_empty());
}

#[test]
fn updating_the_macros_keeps_what_the_configurations_need() {
    let (mut prj, id) = project();
    let mut lib = library();
    // A newer station with a macro the project does not have, and a newer page macro without parameters.
    lib.macros[0].components.push(crate::model::macro_class::Component { key: "other".into(), macro_name: "Other".into(), ..Default::default() });
    lib.macros[2].description = "Newer".into();
    macro_boxes::update_macro(&mut prj, &lib, Some("Station"));
    assert_eq!(on(&prj, id).last().unwrap(), "other");
    assert_eq!(macros::kept(&prj, "Pump").unwrap().description, "");
    macro_boxes::update(&mut prj, &lib);
    let pump = macros::kept(&prj, "Pump").unwrap();
    assert_eq!((pump.description.as_str(), pump.variants.len(), pump.children.len()), ("Newer", 1, 1));
    let again = prj.clone();
    macro_boxes::update(&mut prj, &lib);
    assert_eq!(prj, again);
    // Without a configuration only macros with parameters are taken.
    let mut plain = Project::default();
    macro_boxes::update(&mut plain, &lib);
    assert!(plain.component_classes.is_empty());
}
