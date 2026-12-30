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

#[test]
fn a_configuration_is_generated_in_one_step_and_its_objects_name_their_component() {
    use crate::builtin::step_testing::{attempt, read, refused, setup, step};
    let (p, prj) = setup();
    let page = |name: &str| json!({ "name": name, "kind": "Page", "clip": { "symbols": [{ "id": 1, "sym": "no_contact", "tag": "-K1" }], "texts": [{ "id": 2, "text": "{number}", "size": 2.5 }] } });
    let station = json!({
        "name": "Station",
        "parameters": [{ "name": "pumps", "kind": "number", "default": "2" }],
        "components": [{ "key": "pump", "macro": "Pump", "count": "pumps", "values": { "number": "index" }, "structure": { "location": "join(\"\", \"P\", index)" } }]
    });
    let lib = json!({ "macros": [station, page("Pump")] }).to_string();
    let made = step(&p, &prj, "create_config_instance", json!({ "name": "North", "macro": "Station", "library": lib, "structure": { "function": "PU1" } }), true, &[]);
    let id = made.configuration.instances[0].id;
    let north = json!({ "instance": "North" });
    let prj = step(&p, &made, "generate_configuration", north.clone(), true, &[]);
    assert_eq!(prj.pages.len(), made.pages.len() + 2);
    let second = prj.pages.last().unwrap();
    let source = json!([{ "instance": id, "configuration": "North", "path": "pump[2]", "page": second.name, "macro": "Pump", "variant": "", "values": { "number": "2" } }]);
    for args in [json!({ "page": openecraft_core::structure::page_full_name(second) }), json!({ "id": second.id }), json!({ "id": second.symbols[0].id }), json!({ "id": second.texts[0].id }), json!({ "device": "=PU1+P2-K1" })] {
        assert_eq!(read(&p, &prj, "made_by", args.clone()).unwrap()["made_by"], source, "{args}");
    }
    // A second run makes no step.
    let (answer, after, steps) = attempt(&p, &prj, "generate_configuration", north.clone());
    assert_eq!(answer.unwrap(), json!({ "instance": id, "inserted": [], "changed": [], "deleted": [], "conflicts": [], "replaced": [], "kept_devices": [], "errors": [], "dry_run": false }));
    assert!(steps == 0 && after == prj);
    let less = step(&p, &prj, "set_config_values", json!({ "instance": "North", "values": { "pumps": 1 } }), true, &[]);
    let listed = json!([{ "path": "pump[2]", "page": second.name, "id": second.id }]);
    // Fewer pumps and other identifiers: one step, which undo takes back whole.
    let (answer, _, steps) = attempt(&p, &less, "generate_configuration", north.clone());
    assert_eq!((&answer.unwrap()["deleted"], steps), (&listed, 1));
    let fewer = step(&p, &less, "generate_configuration", north.clone(), true, &[]);
    assert!(fewer.pages.len() == made.pages.len() + 1 && fewer.device_id("=PU1+P2-K1").is_none());
    let moved = step(&p, &less, "set_config_values", json!({ "instance": "North", "structure": { "function": "PU9" } }), true, &[]);
    let (answer, _, steps) = attempt(&p, &moved, "generate_configuration", north.clone());
    let answer = answer.unwrap();
    assert_eq!((&answer["changed"][0]["path"], &answer["deleted"], steps), (&json!("pump[1]"), &listed, 1));
    let moved = step(&p, &moved, "generate_configuration", north.clone(), true, &[]);
    assert_eq!(moved.pages.last().unwrap().symbols[0].tag, "=PU9+P1-K1");
    // The plan is the answer of the run, and changes nothing.
    let mut text = moved.clone();
    let (at, item) = (text.pages.len() - 1, text.pages.last().unwrap().texts[0].id);
    text.pages[at].texts[0].text = "Mine".into();
    let text = step(&p, &text, "set_config_values", json!({ "instance": "North", "values": { "pumps": 2 }, "structure": { "function": "PU7" } }), true, &[]);
    let mut dry = json!({ "instance": "North", "dry_run": true });
    let (planned, after, steps) = attempt(&p, &text, "generate_configuration", dry.clone());
    assert!(steps == 0 && after == text && after.next_id == text.next_id);
    let (answer, after, steps) = attempt(&p, &text, "generate_configuration", north.clone());
    let (mut planned, answer) = (planned.unwrap(), answer.unwrap());
    assert_eq!((planned["dry_run"].take(), steps), (json!(true), 1));
    planned["dry_run"] = json!(false);
    assert_eq!(planned, answer);
    assert_eq!((answer["changed"].as_array().unwrap().len(), answer["inserted"].as_array().unwrap().len()), (1, 1));
    let kept = json!([{ "path": "pump[1]", "page": text.pages[at].name, "id": text.pages[at].id, "child": "text_2", "item": item, "name": "Mine", "reason": "Changed by hand and stays" }]);
    assert_eq!((&answer["conflicts"], after.pages[at].texts[0].text.as_str()), (&kept, "Mine"));
    dry["instance"] = json!("South");
    assert!(refused(&p, &text, "generate_configuration", dry).contains("South"));
    // What was changed by hand is listed with the reason, without a step.
    let mut edited = less.clone();
    edited.pages.last_mut().unwrap().texts[0].text = "Mine".into();
    let (answer, after, steps) = attempt(&p, &edited, "generate_configuration", north.clone());
    let answer = answer.unwrap();
    assert_eq!((&answer["conflicts"][0]["path"], &answer["conflicts"][0]["reason"], &answer["deleted"]), (&json!("pump[2]"), &json!("The page was changed by hand"), &json!([])));
    assert!(steps == 0 && after == edited);
    assert!(refused(&p, &prj, "delete_config_instance", north).contains("North"));
    let kept = step(&p, &prj, "delete_config_instance", json!({ "instance": "North", "pages": "keep" }), true, &[second.id]);
    assert!(kept.pages.len() == prj.pages.len() && kept.pages.iter().all(|p| p.made_by.is_none()));
    let gone = step(&p, &prj, "delete_config_instance", json!({ "instance": "North", "pages": "delete" }), true, &[]);
    assert_eq!(gone.pages, made.pages);
}

/// The done-when of deciding conflicts: an edited text is replaced by one run, or kept for good, and is not listed again.
#[test]
fn an_edited_text_is_replaced_by_a_run_or_taken_out_for_good() {
    use crate::builtin::step_testing::{attempt, refused, setup, step};
    let (p, prj) = setup();
    let page = json!({ "name": "Pump", "kind": "Page", "clip": { "symbols": [{ "id": 1, "sym": "no_contact", "tag": "-K1" }], "texts": [{ "id": 2, "text": "{number} {power}", "size": 2.5 }] } });
    let station = json!({
        "name": "Station",
        "parameters": [{ "name": "power", "kind": "text", "default": "4" }],
        "components": [{ "key": "pump", "macro": "Pump", "count": "2", "values": { "number": "index", "power": "power" } }]
    });
    let lib = json!({ "macros": [station, page] }).to_string();
    let made = step(&p, &prj, "create_config_instance", json!({ "name": "North", "macro": "Station", "library": lib }), true, &[]);
    let mut prj = step(&p, &made, "generate_configuration", json!({ "instance": "North" }), true, &[]);
    let at = prj.pages.len() - 2;
    let (page, text) = (prj.pages[at].id, prj.pages[at].texts[0].id);
    prj.pages[at].texts[0].text = "Mine".into();
    let valued = |prj: &Project, power: &str| step(&p, prj, "set_config_values", json!({ "instance": "North", "values": { "power": power } }), true, &[]);
    let prj = valued(&prj, "5");
    let run = |prj: &Project, args: Value| {
        let mut args = args;
        args["instance"] = json!("North");
        let (answer, after, steps) = attempt(&p, prj, "generate_configuration", args);
        (answer.unwrap(), after, steps)
    };
    let (listed, followed, _) = run(&prj, json!({}));
    assert_eq!((listed["conflicts"].as_array().unwrap().len(), followed.pages[at].texts[0].text.as_str()), (1, "Mine"));
    // By its id, or with the entry of the list as it is.
    let entry = listed["conflicts"][0].clone();
    for (prj, names) in [(&prj, json!([text])), (&followed, json!([text])), (&followed, json!([entry])), (&followed, json!([page]))] {
        let (mut plan, same, steps) = run(prj, json!({ "replace": names, "dry_run": true }));
        assert!(steps == 0 && same == *prj);
        let (answer, after, steps) = run(prj, json!({ "replace": names }));
        plan["dry_run"] = json!(false);
        assert_eq!((&plan, steps), (&answer, 1));
        assert_eq!((&answer["conflicts"], after.pages[at].texts[0].text.as_str()), (&json!([]), "1 5"));
        assert_eq!(answer["replaced"], json!([{ "path": "pump[1]", "page": prj.pages[at].name, "id": page, "kind": "child", "child": "text_2", "item": text, "name": "Mine", "was": { "text": "Mine" } }]));
        assert_eq!(run(&valued(&after, "6"), json!({})).0["conflicts"], json!([]));
    }
    for (names, detached) in [(json!([entry]), json!(["text_2"])), (json!([text]), json!(["text_2"])), (json!([page]), json!(null)), (json!([entry, { "id": page, "child": "" }]), json!(["", "text_2"]))] {
        let (answer, _, steps) = attempt(&p, &followed, "detach_generated", json!({ "objects": names }));
        assert_eq!((answer.unwrap(), steps), (json!({ "detached": [{ "path": "pump[1]", "page": followed.pages[at].name, "id": page, "children": detached }] }), 1));
        // The page and its pin go and come back in one step.
        let out = step(&p, &followed, "detach_generated", json!({ "objects": names }), true, &[]);
        assert_eq!(out.configuration.instances[0].pins.contains_key("pump[1]"), detached.is_null());
        for power in ["6", "7"] {
            let (answer, after, _) = run(&valued(&out, power), json!({}));
            assert_eq!((&answer["conflicts"], after.pages[at].texts[0].text.as_str(), after.pages.len()), (&json!([]), "Mine", prj.pages.len()));
        }
        assert!(refused(&p, &out, "generate_configuration", json!({ "instance": "North", "replace": names })).contains(&followed.pages[at].name));
    }
    for names in [json!(["text_2"]), json!([{ "child": "text_2" }]), json!([{ "id": page, "child": 2 }]), json!([-1])] {
        assert!(refused(&p, &prj, "generate_configuration", json!({ "instance": "North", "replace": names })).contains("conflicts"), "{names}");
    }
    assert!(refused(&p, &prj, "detach_generated", json!({ "objects": [] })).contains("objects"));
}

/// What the engine does with a page after a command, numbering and a file are no change by hand, whatever the page has.
#[test]
fn generated_copies_of_the_demo_pages_count_as_unchanged() {
    use crate::builtin::step_testing::{attempt, setup, step};
    use openecraft_core::macro_boxes::by_hand;
    use openecraft_core::{macros, netlist::Netlist, strips, wirenum};
    let (p, demo) = setup();
    let drawn: Vec<usize> = (0..demo.pages.len()).filter(|i| !openecraft_core::ops::all_ids(&demo.pages[*i]).is_empty() && !demo.pages[*i].generated).collect();
    let mut lib: Vec<Value> = drawn.iter().map(|i| serde_json::to_value(macros::capture(&demo, *i, None, &format!("Page {i}")).unwrap()).unwrap()).collect();
    let components: Vec<Value> = drawn.iter().map(|i| json!({ "key": format!("p{i}"), "macro": format!("Page {i}"), "structure": { "location": format!("\"L{i}\"") } })).collect();
    lib.push(json!({ "name": "All", "components": components }));
    let made = step(&p, &Project::new_default(), "create_config_instance", json!({ "name": "All", "macro": "All", "library": json!({ "macros": lib }).to_string() }), true, &[]);
    let args = json!({ "instance": "All" });
    let first = step(&p, &made, "generate_configuration", args.clone(), true, &[]);
    assert_eq!(first.pages.iter().filter(|p| p.generated).count(), drawn.len());
    let unchanged = |prj: &Project, after: &str| {
        // As a run reads the project.
        let mut prj = prj.clone();
        openecraft_core::line::show_cores(&mut prj);
        let prj = &prj;
        for page in prj.pages.iter().filter(|p| p.generated) {
            let rows: Vec<String> = by_hand::rows(prj, page).into_iter().filter(|r| r.by_hand).map(|r| r.tag).collect();
            assert!(!by_hand::is_changed(prj, page) && !by_hand::has_own(prj, page) && rows.is_empty(), "{after}: page {} {rows:?}", page.description);
            // Nor does a part of it when another one was changed.
            let mut edited = page.clone();
            edited.macro_boxes.iter_mut().filter(|b| b.made_by.is_some()).for_each(|b| (b.drawn, b.prints.description) = (0, 0));
            assert_eq!(by_hand::edits(prj, &edited), by_hand::Edits { description: true, ..Default::default() }, "{after}: page {}", page.description);
            assert!(by_hand::rows(prj, &edited).iter().all(|r| !r.by_hand), "{after}: page {}", page.description);
        }
    };
    unchanged(&first, "generated");
    let mut prj = Project::from_json(&first.to_json()).unwrap();
    unchanged(&prj, "read");
    let (open, nl) = (Netlist::build(&prj, false), Netlist::build(&prj, true));
    wirenum::renumber(&mut prj, &open, &nl, false);
    for strip in prj.strips.keys().cloned().collect::<Vec<_>>() {
        strips::renumber(&mut prj, &strip);
    }
    openecraft_core::numbering::renumber_devices(&mut prj, &Default::default());
    prj.sync_device_ids();
    unchanged(&prj, "numbered");
    // Other identifiers for all of them: nothing in the way, and unchanged again.
    let moved = step(&p, &first, "set_config_values", json!({ "instance": "All", "structure": { "function": "NEW" } }), true, &[]);
    let (answer, after, steps) = attempt(&p, &moved, "generate_configuration", args);
    let answer = answer.unwrap();
    assert_eq!((answer["changed"].as_array().unwrap().len(), &answer["conflicts"], steps), (drawn.len(), &json!([]), 1));
    unchanged(&after, "followed");
}

#[test]
fn the_configurator_converts_in_one_step_which_undo_takes_back() {
    use crate::builtin::step_testing::{attempt, refused, setup, step};
    let (p, _) = setup();
    let page = |name: &str| json!({ "name": name, "kind": "Page", "clip": { "symbols": [{ "id": 1, "sym": "no_contact", "tag": "-K1" }], "texts": [{ "id": 2, "text": "{number}", "size": 2.5 }] } });
    let lib = json!({ "macros": [page("Motor"), page("Star"), page("Heater")] }).to_string();
    let mut prj = Project::new_default();
    for (name, args) in [
        ("set_option", json!({ "name": "STARTER", "choices": "DOL,SD", "value": "DOL" })),
        ("add_rule", json!({ "macro": "Motor", "values": "number=1", "condition": "STARTER=DOL" })),
        ("add_rule", json!({ "macro": "Star", "values": "number=1", "condition": "STARTER=SD" })),
        ("add_rule", json!({ "macro": "Heater", "values": "number={STARTER}" })),
    ] {
        p.run(p.command(name).unwrap(), &mut prj, args.as_object().unwrap()).unwrap();
    }
    openecraft_core::config::generate(&mut prj, &MacroLibrary::from_json(&lib).unwrap()).unwrap();
    let args = json!({ "library": lib, "name": "Line" });
    let (answer, _, steps) = attempt(&p, &prj, "convert_configurator", args.clone());
    let answer = answer.unwrap();
    let made: Vec<Value> = [(1, "rule1"), (2, "rule3")].iter().map(|(i, path)| json!({ "path": path, "page": prj.pages[*i].name, "id": prj.pages[*i].id })).collect();
    assert_eq!(answer, json!({ "instance": answer["instance"], "name": "Line", "renamed": [{ "option": "STARTER", "parameter": "starter" }], "kept_options": [], "pages": made, "outdated": [] }));
    assert_eq!(steps, 1);
    // `step` undoes it and compares the whole project, the rules and the boxes with it.
    let now = step(&p, &prj, "convert_configurator", args, true, &[prj.pages[1].id, prj.pages[2].id]);
    assert!(now.configuration.rules.is_empty() && now.configuration.options.is_empty());
    let (answer, after, steps) = attempt(&p, &now, "generate_configuration", json!({ "instance": "Line" }));
    assert!(steps == 0 && after == now && answer.unwrap()["conflicts"] == json!([]));
    let e = refused(&p, &prj, "convert_configurator", json!({}));
    assert!(["Motor", "Star", "Heater"].iter().all(|m| e.contains(m)), "{e}");
    assert!(refused(&p, &now, "convert_configurator", json!({})).contains("rules"));
}
