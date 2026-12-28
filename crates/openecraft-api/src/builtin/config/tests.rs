use super::*;

#[test]
fn the_configurator_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    for name in ["set_option", "delete_option", "add_rule", "delete_rule"] {
        assert!(crate::builtin::TYPED.contains(&name) && p.command(name).unwrap().ctx.is_some(), "{name}");
    }
    let prj = step(&p, &prj, "set_option", json!({ "name": "Opt", "choices": "a,b", "value": "a" }), true, &[]);
    let with_rule = step(&p, &prj, "add_rule", json!({ "macro": "M", "condition": "Opt=a" }), true, &[]);
    step(&p, &with_rule, "delete_rule", json!({ "number": 1 }), true, &[]);
    step(&p, &prj, "delete_option", json!({ "name": "Opt" }), true, &[]);
}

#[test]
fn made_by_names_the_rule_of_pages_items_and_devices() {
    let (p, mut prj) = crate::builtin::step_testing::setup();
    let lib = openecraft_core::macros::MacroLibrary { macros: vec![openecraft_core::macros::from_page(&prj.pages[1], "Motor")] };
    let by_hand = prj.pages[1].symbols.iter().find(|s| !s.tag.is_empty()).unwrap().clone();
    let run = |prj: &mut Project, name: &str, args: Value| p.run(p.command(name).unwrap(), prj, args.as_object().unwrap());
    let rules = run(&mut prj, "add_rule", json!({ "macro": "Motor", "values": "NAME=Pump" })).unwrap();
    assert_eq!(rules["rules"][0]["key"], "rule1");
    openecraft_core::config::generate(&mut prj, &lib).unwrap();
    let page = prj.pages.last().unwrap().clone();
    let symbol = page.symbols.iter().find(|s| !s.tag.is_empty() && s.tag != by_hand.tag).unwrap();
    let source = json!([{ "rule": "rule1", "number": 1, "page": page.name, "macro": "Motor", "variant": "", "values": {} }]);
    for args in [json!({ "page": page.name }), json!({ "id": page.id }), json!({ "id": symbol.id }), json!({ "device": symbol.tag })] {
        assert_eq!(run(&mut prj, "made_by", args.clone()).unwrap()["made_by"], source, "{args}");
    }
    let all = run(&mut prj, "made_by", json!({ "rule": "rule1" })).unwrap();
    assert_eq!(all["pages"][0]["items"].as_array().unwrap().len(), openecraft_core::ops::all_ids(&page).len());
    assert!(all["devices"].as_array().unwrap().contains(&json!(symbol.tag)));
    for args in [json!({ "page": prj.pages[1].name }), json!({ "id": by_hand.id }), json!({ "device": by_hand.tag })] {
        assert_eq!(run(&mut prj, "made_by", args.clone()).unwrap()["made_by"], json!([]), "{args}");
    }
    for args in [json!({}), json!({ "id": 1, "rule": "rule1" }), json!({ "rule": "rule9" }), json!({ "device": "-Z99" }), json!({ "id": -1 })] {
        assert!(run(&mut prj, "made_by", args.clone()).is_err(), "{args}");
    }
    // The page of a deleted rule still names it.
    run(&mut prj, "delete_rule", json!({ "number": 1 })).unwrap();
    assert_eq!(run(&mut prj, "made_by", json!({ "id": symbol.id })).unwrap()["made_by"][0]["number"], Value::Null);
}

#[test]
fn components_are_given_to_a_macro_and_shown_as_a_tree() {
    let (p, mut prj) = crate::builtin::step_testing::setup();
    let before = prj.clone();
    let mut run = |name: &str, args: Value| {
        let shown = p.run(p.command(name).unwrap(), &mut prj, args.as_object().unwrap());
        assert_eq!(prj, before);
        shown
    };
    let page = |name: &str| json!({ "name": name, "kind": "Page", "clip": { "texts": [{ "id": 1, "text": "{number}", "size": 2.5 }] } });
    let lib = json!({ "macros": [{ "name": "Station" }, page("Pump"), page("Heater")] });
    let define = |components: Value| {
        json!({
            "macro": lib.to_string(), "name": "Station",
            "parameters": { "items": [{ "name": "pumps", "kind": "number", "default": 2 }, { "name": "extra", "kind": "macro", "default": "Heater", "values": ["Heater", "Pump"] }] },
            "components": { "items": components }
        })
    };
    let pump = json!({ "key": "pump", "macro": "Pump", "count": "pumps", "enable": true, "values": { "number": "index" }, "structure": { "function": "join(\"\", \"P\", index)" } });
    let extra = json!({ "key": "extra", "macro": "{extra}", "count": 1, "values": { "number": 7 } });
    let made = run("define_macro", define(json!([pump, extra]))).unwrap();
    assert_eq!((&made["components"][0]["enable"], &made["components"][1]["count"]), (&json!("true"), &json!("1")));
    // A macro in itself, an unknown one and the kind macro without a list.
    assert!(run("define_macro", define(json!([{ "key": "own", "macro": "Station" }]))).unwrap_err().contains("Station / Station"));
    assert!(run("define_macro", define(json!([{ "key": "x", "macro": "Gone" }]))).unwrap_err().contains("Gone"));
    // The library with the macro as it was made.
    let mut whole = lib.clone();
    whole["macros"][0] = made["macro"].clone();
    let shown = run("show_component_tree", json!({ "macro": whole.to_string(), "name": "Station", "values": { "pumps": 1 } })).unwrap();
    let list = shown["components"].as_array().unwrap();
    assert_eq!(list.iter().map(|c| c["path"].as_str().unwrap()).collect::<Vec<_>>(), ["", "pump[1]", "extra[1]"]);
    assert_eq!(list[1], json!({ "path": "pump[1]", "macro": "Pump", "values": { "number": "1" }, "structure": { "function": "P1" }, "page": true, "state": "on", "error": null, "pin": null }));
    assert_eq!((&list[2]["macro"], &list[2]["values"]["number"]), (&json!("Heater"), &json!("7")));
    let failed = run("show_component_tree", json!({ "macro": whole.to_string(), "name": "Station", "values": { "extra": "Gone" } })).unwrap();
    assert_eq!((failed["components"].as_array().unwrap().len(), &failed["components"][0]["state"]), (1, &json!("error")));
    assert!(run("show_component_tree", json!({ "macro": whole.to_string(), "name": "Station", "values": { "colour": "red" } })).unwrap_err().contains("colour"));
    assert_eq!(crate::builtin::effect("show_component_tree"), crate::Effect::Read);
}

#[test]
fn configurations_are_made_changed_pinned_and_deleted_in_one_step_each() {
    use crate::builtin::step_testing::{read, refused, setup, step};
    let (p, mut prj) = setup();
    let page = |name: &str| json!({ "name": name, "kind": "Page", "clip": { "symbols": [{ "id": 1, "sym": "no_contact", "tag": "-K1" }], "texts": [{ "id": 1, "text": "{number}", "size": 2.5 }] } });
    let station = json!({
        "name": "Station",
        "parameters": [{ "name": "pumps", "kind": "number", "default": "2" }],
        "components": [{ "key": "pump", "macro": "Pump", "count": "pumps", "values": { "number": "index" } }]
    });
    let lib = json!({ "macros": [station, page("Pump")] }).to_string();
    let section = openecraft_core::sections::add(&mut prj, 0, "Pumps");
    let section = openecraft_core::sections::full_number(&prj, section);
    let made = step(&p, &prj, "create_config_instance", json!({ "name": "North", "macro": "Station", "library": lib, "values": { "pumps": 3 }, "structure": { "function": "PU1" }, "section": section }), true, &[]);
    let id = made.configuration.instances[0].id;
    let list = |prj: &Project| read(&p, prj, "list_config_instances", json!({})).unwrap();
    assert_eq!(list(&made), json!([{ "id": id, "name": "North", "macro": "Station", "values": { "pumps": "3" }, "structure": { "function": "PU1" }, "section": section, "pins": {}, "components": 3, "errors": [] }]));
    // The keys the project gave the plain macro are no difference to the library.
    let same = p.run(p.command("update_macro").unwrap(), &mut made.clone(), json!({ "macro": lib, "name": "Pump", "dry_run": true }).as_object().unwrap()).unwrap();
    assert_eq!(same["differences"], json!([]));
    // Without the library from here on.
    let changed = step(&p, &made, "set_config_values", json!({ "instance": "North", "values": { "pumps": null }, "section": "" }), true, &[]);
    assert_eq!((&list(&changed)[0]["components"], &list(&changed)[0]["section"], &list(&changed)[0]["structure"]["function"]), (&json!(2), &json!(""), &json!("PU1")));
    let pinned = step(&p, &changed, "pin_component", json!({ "instance": id.to_string(), "path": "pump[2]", "pin": "off" }), true, &[]);
    let tree = read(&p, &pinned, "show_component_tree", json!({ "instance": "North" })).unwrap();
    assert_eq!(tree["components"][2], json!({ "path": "pump[2]", "macro": "Pump", "values": {}, "structure": { "function": "PU1" }, "page": false, "state": "off", "error": null, "pin": "off" }));
    step(&p, &pinned, "pin_component", json!({ "instance": "North", "path": "pump[2]", "pin": "none" }), true, &[]);
    let gone = step(&p, &pinned, "delete_config_instance", json!({ "instance": "North" }), true, &[]);
    assert_eq!(list(&gone), json!([]));
    assert!(refused(&p, &made, "set_config_values", json!({ "instance": "North", "values": { "colour": "red" } })).contains("colour"));
    assert!(refused(&p, &made, "delete_config_instance", json!({ "instance": "South" })).contains("South"));
    assert!(refused(&p, &made, "create_config_instance", json!({ "name": "South", "macro": "Gone" })).contains("Gone"));
    // A merge can bring a second one of the name.
    let mut two = made.clone();
    two.configuration.instances.push(ConfigInstance { id: id + 1, ..made.configuration.instances[0].clone() });
    assert!(refused(&p, &two, "delete_config_instance", json!({ "instance": "North" })).contains("North"));
    step(&p, &two, "delete_config_instance", json!({ "instance": id.to_string() }), true, &[]);
}
