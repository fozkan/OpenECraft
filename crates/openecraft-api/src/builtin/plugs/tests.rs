use super::*;
use crate::builtin::testing::*;

#[test]
fn plugs_are_listed_with_their_pins() {
    let mut s = new_session();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "pot_24", "x": 100, "y": 76 })).unwrap();
    let pin = run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "plug_pair", "x": 100, "y": 100, "tag": "-X10" })).unwrap();
    assert_eq!(pin["label"], "1");
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 100, "y": 120 })).unwrap();
    run(&mut s, "add_wire", json!({ "page": "1", "points": [[100, 80], [100, 96]] })).unwrap();
    run(&mut s, "add_wire", json!({ "page": "1", "points": [[100, 104], [100, 116]] })).unwrap();

    let list = run(&mut s, "list_plugs", json!({})).unwrap();
    assert_eq!(list, json!([{ "plug": "-X10", "pins_used": 1, "pin_count": null, "parts": [] }]));
    let plug = run(&mut s, "get_plug", json!({ "plug": "-X10" })).unwrap();
    let p = &plug["pins"][0];
    assert_eq!((p["pin"].as_str(), p["socket_side"].as_str(), p["pin_side"].as_str()), (Some("1"), Some("=+24V"), Some("-K1:A1")));
    assert_eq!(p["symbols"][0]["kind"], "pair");
    assert!(run(&mut s, "get_plug", json!({ "plug": "-X99" })).unwrap_err().contains("No plug"));
}

#[test]
fn the_pinout_and_flat_cables_are_commands() {
    let mut s = new_session();
    for (i, x) in [100, 120].into_iter().enumerate() {
        let label = (i + 1).to_string();
        run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "plug_pair", "x": x, "y": 100, "tag": "-X20", "label": label })).unwrap();
        run(&mut s, "add_wire", json!({ "page": "1", "points": [[x, 80], [x, 96]] })).unwrap();
    }
    s.project_mut().unwrap().devices.entry("-X20".into()).or_default().parts.push(openecraft_core::parts::PartRef { number: "GEN.CON-IDC-10F".into(), count: 1, total:false, ..Default::default() });
    s.project_mut().unwrap().cables.push(openecraft_core::model::Cable { id: 77, tag: "-W20".into(), cores: "1 2 3 4 5 6 7 8 9 10".into(), part: "GEN.CBL-FLAT-10".into(), ..Default::default() });

    let po = run(&mut s, "get_pinout", json!({ "plug": "-X20" })).unwrap();
    assert_eq!(po["layout"], "zigzag 10");
    assert_eq!(po["pins"].as_array().map(Vec::len), Some(10));
    assert_eq!((po["pins"][0]["spare"].as_bool(), po["pins"][2]["spare"].as_bool()), (Some(false), Some(true)));
    assert!(po["pins"][0]["at"][1].as_f64().unwrap() < po["pins"][1]["at"][1].as_f64().unwrap());

    let done = run(&mut s, "connect_flat_cable", json!({ "cable": "-W20", "plug": "-X20" })).unwrap();
    assert_eq!(done["wires"], 2);
    let po = run(&mut s, "get_pinout", json!({ "plug": "-X20" })).unwrap();
    assert_eq!((po["pins"][0]["socket_side"]["color"].as_str(), po["pins"][1]["socket_side"]["core"].as_str()), (Some("RD"), Some("-W20:2")));
    assert!(run(&mut s, "connect_flat_cable", json!({ "cable": "-W20", "plug": "-X20", "side": "top" })).unwrap_err().contains("Unknown side"));
    assert!(run(&mut s, "get_pinout", json!({ "plug": "-X99" })).unwrap_err().contains("No plug"));
}

#[test]
fn connecting_a_flat_cable_is_a_typed_step_that_undoes() {
    use crate::builtin::step_testing::{setup, step};
    let mut s = new_session();
    for (i, x) in [100, 120].into_iter().enumerate() {
        let label = (i + 1).to_string();
        run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "plug_pair", "x": x, "y": 100, "tag": "-X20", "label": label })).unwrap();
        run(&mut s, "add_wire", json!({ "page": "1", "points": [[x, 80], [x, 96]] })).unwrap();
    }
    s.project_mut().unwrap().devices.entry("-X20".into()).or_default().parts.push(openecraft_core::parts::PartRef { number: "GEN.CON-IDC-10F".into(), count: 1, total: false, ..Default::default() });
    s.project_mut().unwrap().cables.push(openecraft_core::model::Cable { id: 77, tag: "-W20".into(), cores: "1 2 3 4 5 6 7 8 9 10".into(), part: "GEN.CBL-FLAT-10".into(), ..Default::default() });
    let (p, _) = setup();
    step(&p, s.project().unwrap(), "connect_flat_cable", json!({ "cable": "-W20", "plug": "-X20" }), true, &[]);
}

/// Plug -X20 with pins 1, 2 and 3.
fn three_pins() -> Session {
    let mut s = new_session();
    for (i, x) in [100, 120, 140].into_iter().enumerate() {
        run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "plug_pair", "x": x, "y": 100, "tag": "-X20", "label": (i + 1).to_string() })).unwrap();
    }
    s
}

#[test]
fn pins_are_moved_and_sorted_by_commands() {
    let mut s = three_pins();
    let order = |plug: &Value| plug["pins"].as_array().unwrap().iter().map(|p| p["pin"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let plug = run(&mut s, "move_plug_pin", json!({ "plug": "-X20", "pin": "3", "before": "1" })).unwrap();
    assert_eq!(order(&plug), ["3", "1", "2"]);
    let plug = run(&mut s, "move_plug_pin", json!({ "plug": "-X20", "pin": "1" })).unwrap();
    assert_eq!(order(&plug), ["3", "2", "1"]);
    assert!(run(&mut s, "move_plug_pin", json!({ "plug": "-X20", "pin": "1", "before": "" })).unwrap_err().contains("No pin"));
    assert!(run(&mut s, "move_plug_pin", json!({ "plug": "-X20", "pin": "9" })).unwrap_err().contains("No pin 9 on plug -X20"));
    assert!(run(&mut s, "move_plug_pin", json!({ "plug": "-X99", "pin": "1" })).unwrap_err().contains("No plug"));
    let plug = run(&mut s, "sort_plug_pins", json!({ "plug": "-X20" })).unwrap();
    assert_eq!(order(&plug), ["1", "2", "3"]);
    assert!(run(&mut s, "sort_plug_pins", json!({ "plug": "-X99" })).unwrap_err().contains("No plug"));
}

#[test]
fn moving_and_sorting_pins_are_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let s = three_pins();
    let (p, _) = setup();
    for name in ["move_plug_pin", "sort_plug_pins"] {
        assert!(crate::builtin::TYPED.contains(&name) && p.command(name).unwrap().ctx.is_some(), "{name}");
    }
    let moved = step(&p, s.project().unwrap(), "move_plug_pin", json!({ "plug": "-X20", "pin": "3", "before": "1" }), true, &[]);
    step(&p, &moved, "sort_plug_pins", json!({ "plug": "-X20" }), true, &[]);
}

/// Adds a pin with designation `label` to -X20 of the session.
fn add_pin(s: &mut Session, label: &str) {
    let prj = s.project_mut().unwrap();
    let p = plugs::pins(prj, "-X20")[0].clone();
    let mut sym = prj.pages[p.page].symbols[p.sym].clone();
    sym.id = prj.new_id();
    sym.label = label.into();
    sym.pos.x += 300.0;
    prj.pages[p.page].symbols.push(sym);
}

/// #561 review: the plug pane named an empty designation as `before`, which the command
/// took for the end, and lost designations with blanks around them.
#[test]
fn pins_without_designation_or_with_blanks_are_moved_as_written() {
    let mut s = three_pins();
    add_pin(&mut s, "");
    let order = |plug: &Value| plug["pins"].as_array().unwrap().iter().map(|p| p["pin"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let (pin, before) = plugs::step(s.project().unwrap(), "-X20", 1, true).unwrap();
    assert_eq!((pin.as_str(), before.as_deref()), ("1", Some("")));
    let plug = run(&mut s, "move_plug_pin", json!({ "plug": "-X20", "pin": pin, "before": before })).unwrap();
    assert_eq!(order(&plug), ["1", "", "2", "3"]);
    add_pin(&mut s, " 7");
    let plug = run(&mut s, "move_plug_pin", json!({ "plug": "-X20", "pin": "7", "before": "1" })).unwrap();
    assert_eq!(order(&plug)[0], " 7");
    assert_eq!(plugs::step(s.project().unwrap(), "-X20", 4, false), None);
    assert_eq!(plugs::step(s.project().unwrap(), "-X20", 3, false), Some(("2".into(), None)));
}

/// Female -X2:1 fed by +24V and male -X3:1 to coil -K1, and a terminal -X1:1.
fn two_plugs() -> Session {
    let mut s = new_session();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "pot_24", "x": 100, "y": 76 })).unwrap();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "plug_f", "x": 100, "y": 100, "tag": "-X2", "label": "1" })).unwrap();
    run(&mut s, "add_wire", json!({ "page": "1", "points": [[100, 80], [100, 96]] })).unwrap();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "plug_m", "x": 200, "y": 100, "tag": "-X3", "label": "1" })).unwrap();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "coil", "x": 200, "y": 120 })).unwrap();
    run(&mut s, "add_wire", json!({ "page": "1", "points": [[200, 104], [200, 116]] })).unwrap();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "term", "x": 300, "y": 100, "tag": "-X1", "label": "1" })).unwrap();
    s
}

#[test]
fn plugs_are_coupled_and_uncoupled_by_commands() {
    let mut s = two_plugs();
    let plug = run(&mut s, "get_plug", json!({ "plug": "-X3" })).unwrap();
    assert_eq!(plug["counterpart"], Value::Null);
    assert_ne!(plug["pins"][0]["potential"], "+24V");
    let plug = run(&mut s, "couple_plugs", json!({ "plug": "-X3", "counterpart": "-X2" })).unwrap();
    assert_eq!(plug["counterpart"], json!({ "id": s.project().unwrap().device_id("-X2"), "plug": "-X2" }));
    assert_eq!((plug["pins"][0]["socket_side"].as_str(), plug["pins"][0]["potential"].as_str()), (Some("=+24V"), Some("+24V")));
    assert_eq!(run(&mut s, "get_plug", json!({ "plug": "-X2" })).unwrap()["counterpart"]["plug"], "-X3");
    assert!(s.project().unwrap().file_format() == openecraft_core::model::FORMAT);

    assert!(run(&mut s, "couple_plugs", json!({ "plug": "-X2", "counterpart": "-X1" })).unwrap_err().contains("No plug -X1"));
    assert!(run(&mut s, "couple_plugs", json!({ "plug": "-X2", "counterpart": "-X2" })).unwrap_err().contains("own counterpart"));
    assert_eq!(run(&mut s, "get_plug", json!({ "plug": "-X2" })).unwrap()["counterpart"]["plug"], "-X3", "a refused coupling changes nothing");

    let plug = run(&mut s, "uncouple_plugs", json!({ "plug": "-X2" })).unwrap();
    assert_eq!(plug["counterpart"], Value::Null);
    assert_eq!(run(&mut s, "get_plug", json!({ "plug": "-X3" })).unwrap()["counterpart"], Value::Null);
    assert!(run(&mut s, "uncouple_plugs", json!({ "plug": "-X2" })).unwrap_err().contains("has no counterpart"));
    assert!(run(&mut s, "uncouple_plugs", json!({ "plug": "-X99" })).unwrap_err().contains("No plug"));
}

/// F08.16: the plug `-A1-X1` of the device `-A1` mates the connector `-X5` on another page.
#[test]
fn the_plug_of_a_device_mates_a_connector_of_another_tag() {
    let mut s = new_session();
    let prj = s.project_mut().unwrap();
    let id = prj.new_id();
    prj.pages.push(openecraft_core::model::Page::new(id, "2", "", openecraft_core::model::PageKind::Schematic));
    let mut place = |page: &str, symbol: &str, y: i32, tag: &str, label: &str| run(&mut s, "place_symbol", json!({ "page": page, "symbol": symbol, "x": 100, "y": y, "tag": tag, "label": label })).unwrap()["id"].as_u64().unwrap();
    place("1", "box2", 60, "-A1", "");
    place("1", "pot_24", 92, "", "+24V");
    let socket = place("1", "plug_f", 100, "-A1-X1", "1");
    let pin = place("2", "plug_m", 100, "-X5", "1");
    let references = |s: &mut _, page: &str, id: u64| run(s, "list_cross_references", json!({ "page": page, "id": id })).unwrap()[0]["references"].clone();
    assert_eq!((references(&mut s, "1", socket), references(&mut s, "2", pin)), (json!([]), json!([])));
    run(&mut s, "couple_plugs", json!({ "plug": "-A1-X1", "counterpart": "-X5" })).unwrap();
    assert_eq!(run(&mut s, "get_plug", json!({ "plug": "-X5" })).unwrap()["pins"][0]["potential"], "+24V");
    let (there, back) = (references(&mut s, "1", socket), references(&mut s, "2", pin));
    assert_eq!((&there[0]["page"], &there[0]["id"], &back[0]["page"], &back[0]["id"]), (&json!("2"), &json!(pin), &json!("1"), &json!(socket)));
    assert!(there[0]["text"].as_str().unwrap().starts_with("-X5 /2.") && back[0]["text"].as_str().unwrap().starts_with("-A1-X1 /1."), "{there} {back}");
    run(&mut s, "rename_device", json!({ "tag": "-A1-X1", "new_tag": "-A2-X1" })).unwrap();
    assert!(references(&mut s, "2", pin)[0]["text"].as_str().unwrap().starts_with("-A2-X1 "), "a new tag keeps the coupling");
    run(&mut s, "uncouple_plugs", json!({ "plug": "-X5" })).unwrap();
    assert_eq!(references(&mut s, "2", pin), json!([]));
}

#[test]
fn a_plug_whose_counterpart_was_deleted_is_uncoupled() {
    let mut s = two_plugs();
    let pin = run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "plug_m", "x": 400, "y": 100, "tag": "-X5", "label": "1" })).unwrap()["id"].as_u64().unwrap();
    run(&mut s, "couple_plugs", json!({ "plug": "-X2", "counterpart": "-X5" })).unwrap();
    run(&mut s, "delete_items", json!({ "page": "1", "ids": [pin] })).unwrap();
    let plug = run(&mut s, "uncouple_plugs", json!({ "plug": "-X2" })).unwrap();
    assert_eq!(plug["counterpart"], Value::Null);
    assert!(s.project().unwrap().plugs.is_empty(), "the row of the deleted plug goes too");
}

#[test]
fn coupling_and_uncoupling_are_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let s = two_plugs();
    let (p, _) = setup();
    for name in ["couple_plugs", "uncouple_plugs"] {
        assert!(crate::builtin::TYPED.contains(&name) && p.command(name).unwrap().ctx.is_some(), "{name}");
    }
    let coupled = step(&p, s.project().unwrap(), "couple_plugs", json!({ "plug": "-X2", "counterpart": "-X3" }), true, &[]);
    step(&p, &coupled, "uncouple_plugs", json!({ "plug": "-X3" }), true, &[]);
}

#[test]
fn a_plug_is_defined_without_a_placed_pin() {
    let mut s = new_session();
    let plug = run(&mut s, "define_plug", json!({ "plug": "-X20", "part": "GEN.CON-IDC-10F", "kind": "coupling", "function_text": "Panel" })).unwrap();
    assert_eq!(plug["definition"], json!({ "kind": "coupling", "side": "female", "function_text": "Panel" }));
    assert_eq!(plug["pins"].as_array().map(Vec::len), Some(10));
    assert_eq!((plug["pins"][0]["not_placed"].as_str(), plug["pins"][0]["spare"].as_bool()), (Some("female"), Some(true)));
    // Asked for again it changes nothing twice.
    run(&mut s, "define_plug", json!({ "plug": "-X20", "part": "GEN.CON-IDC-10F" })).unwrap();
    let list = run(&mut s, "list_plugs", json!({})).unwrap();
    assert_eq!((list[0]["pins_used"].as_i64(), list[0]["pins_defined"].as_i64(), list[0]["parts"].as_array().map(Vec::len)), (Some(0), Some(10), Some(1)));
    // Its pins are unplaced functions; one placed with the tag alone takes the first.
    let open = |s: &mut _| run(s, "list_unplaced", json!({})).unwrap().to_string().matches("plug_f").count();
    let before = open(&mut s);
    let pin = run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "plug_f", "x": 100, "y": 100, "tag": "-X20" })).unwrap();
    assert_eq!((pin["label"].as_str(), before - open(&mut s)), (Some("1"), 1));
    // The designation given to its symbol goes to the pin of the definition and its contact.
    run(&mut s, "set_plug_contacts", json!({ "plug": "-X20", "pins": "1, 2", "parts": "GEN.FERRULE-0.5" })).unwrap_err();
    let part = s.project().unwrap().parts[0].number.clone();
    let plug = run(&mut s, "set_plug_contacts", json!({ "plug": "-X20", "pins": "1, 2", "parts": part })).unwrap();
    assert_eq!(plug["pins"][1]["contacts"], json!([part]));
    run(&mut s, "update_symbol", json!({ "page": "1", "id": pin["id"], "label": "A" })).unwrap();
    let plug = run(&mut s, "get_plug", json!({ "plug": "-X20" })).unwrap();
    let a = plug["pins"].as_array().unwrap().iter().find(|p| p["pin"] == "A").unwrap();
    assert_eq!((a["defined"].as_str(), a["not_placed"].is_null(), &a["contacts"]), (Some("female"), true, &json!([part])));
    let devices = run(&mut s, "list_devices", json!({})).unwrap().to_string();
    assert!(devices.contains(r#""pins":["A","2"]"#), "{devices}");
    run(&mut s, "delete_device", json!({ "tag": "-X20" })).unwrap();
    assert_eq!(run(&mut s, "list_plugs", json!({})).unwrap(), json!([]));
}

#[test]
fn the_commands_of_a_definition_refuse_what_does_not_fit() {
    let mut s = new_session();
    for (name, args, error) in [
        ("define_plug", json!({ "plug": "-X1", "kind": "socket" }), "Unknown kind"),
        ("define_plug", json!({ "plug": "-X1", "side": "left" }), "Unknown side"),
        ("define_plug", json!({ "plug": "-X1", "part": "NONE" }), "Unknown part"),
        ("add_plug_pins", json!({ "plug": "-X1", "pins": "1" }), "No plug"),
    ] {
        assert!(run(&mut s, name, args).unwrap_err().contains(error), "{name}");
    }
    assert!(s.project().unwrap().plugs.is_empty());
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "plug_m", "x": 100, "y": 100, "tag": "-X1" })).unwrap();
    assert!(run(&mut s, "add_plug_pins", json!({ "plug": "-X1", "pins": "2" })).unwrap_err().contains("has no definition"));
    run(&mut s, "define_plug", json!({ "plug": "-X1" })).unwrap();
    assert!(run(&mut s, "add_plug_pins", json!({ "plug": "-X1", "pins": "1" })).unwrap_err().contains("already has a pin 1"));
    assert!(run(&mut s, "remove_plug_pins", json!({ "plug": "-X1", "pins": "7" })).unwrap_err().contains("no defined pin 7"));
}

#[test]
fn the_steps_of_a_definition_are_typed_and_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let part = prj.parts[0].number.clone();
    let prj = step(&p, &prj, "define_plug", json!({ "plug": "-X90", "part": "GEN.CON-IDC-10F" }), true, &[]);
    let prj = step(&p, &prj, "add_plug_pins", json!({ "plug": "-X90", "pins": "11,12", "side": "male" }), true, &[]);
    let prj = step(&p, &prj, "set_plug_contacts", json!({ "plug": "-X90", "pins": "11", "parts": part }), true, &[]);
    let prj = step(&p, &prj, "add_plug_pins", json!({ "plug": "-X90", "pins": "13", "side": "both" }), true, &[]);
    let prj = step(&p, &prj, "set_plug_contacts", json!({ "plug": "-X90", "pins": "13", "parts": part, "side": "female" }), true, &[]);
    let prj = step(&p, &prj, "rename_plug_pin", json!({ "plug": "-X90", "pin": "11", "new": "PE" }), true, &[]);
    let prj = step(&p, &prj, "remove_plug_pins", json!({ "plug": "-X90", "pins": "PE" }), true, &[]);
    let prj = step(&p, &prj, "rename_device", json!({ "tag": "-X90", "new_tag": "-X91" }), true, &[]);
    step(&p, &prj, "delete_device", json!({ "tag": "-X91" }), true, &[]);
}

/// Each side of a pin has contacts of its own, shown with the parts of the device.
#[test]
fn a_contact_is_put_on_one_side_of_a_pin() {
    let mut s = new_session();
    run(&mut s, "define_plug", json!({ "plug": "-X1", "side": "both" })).unwrap();
    run(&mut s, "add_plug_pins", json!({ "plug": "-X1", "pins": "1" })).unwrap();
    run(&mut s, "place_symbol", json!({ "page": "1", "symbol": "plug_pair", "x": 100, "y": 100, "tag": "-X1" })).unwrap();
    // A second plug brings a part into the project.
    run(&mut s, "define_plug", json!({ "plug": "-X2", "part": "GEN.CON-IDC-10F" })).unwrap();
    let part = s.project().unwrap().parts[0].number.clone();
    for side in ["male", "female"] {
        run(&mut s, "set_plug_contacts", json!({ "plug": "-X1", "pins": "1", "parts": part, "side": side })).unwrap();
    }
    let devices = run(&mut s, "list_devices", json!({})).unwrap();
    let plug = devices.as_array().unwrap().iter().find(|d| d["tag"] == "-X1").unwrap();
    let sides: Vec<(&str, &str)> = plug["parts"].as_array().unwrap().iter().map(|p| (p["number"].as_str().unwrap(), p["side"].as_str().unwrap())).collect();
    assert_eq!(sides, [(part.as_str(), "male"), (part.as_str(), "female")]);
    assert!(run(&mut s, "set_plug_contacts", json!({ "plug": "-X1", "pins": "1", "side": "left" })).unwrap_err().contains("Unknown side"));
}
