use crate::builtin::testing::*;
use openecraft_core::model::Project;
use openecraft_core::netlist::Netlist;
use openecraft_core::wirenum;
use serde_json::{json, Value};
use std::collections::BTreeMap;

fn numbers(prj: &Project) -> BTreeMap<u64, String> {
    wirenum::wire_numbers(prj, &Netlist::build(prj, false), None).into_iter().collect()
}

/// A scheme exported from one project and imported into another numbers the same way.
#[test]
fn a_scheme_goes_to_another_project_and_numbers_it_the_same_way() {
    let mut a = demo_session();
    run(&mut a, "set_wire_numbering", json!({ "scheme": "format", "format": "{page}.{n}", "prefix": "W", "start": 10, "step": 5, "digits": 3, "skip_kinds": "pe", "trades": "electrical", "hidden": true })).unwrap();
    run(&mut a, "set_designation_scheme", json!({ "name": "Plant", "description": "Power", "current": "both" })).unwrap();
    run(&mut a, "renumber_wires", json!({ "overwrite_fixed": true })).unwrap();
    let file = run(&mut a, "export_designation_scheme", json!({ "name": "Plant" })).unwrap();

    let mut b = demo_session();
    assert_ne!(numbers(b.project().unwrap()), numbers(a.project().unwrap()));
    let listed = run(&mut b, "import_designation_scheme", json!({ "json": file["json"] })).unwrap();
    assert_eq!((&listed["schemes"][0]["in_use"], &listed["schemes"][0]["standard"]), (&json!(false), &json!("general")));
    assert!(b.project().unwrap().wire_numbering != a.project().unwrap().wire_numbering, "importing alone changes no setting");
    let used = run(&mut b, "use_designation_scheme", json!({ "name": "Plant" })).unwrap();
    assert_eq!(used["schemes"][0]["in_use"], true);
    run(&mut b, "renumber_wires", json!({ "overwrite_fixed": true })).unwrap();
    assert_eq!(a.project().unwrap().designation_schemes, b.project().unwrap().designation_schemes);
    assert_eq!(a.project().unwrap().wire_numbering, b.project().unwrap().wire_numbering);
    assert_eq!(numbers(b.project().unwrap()), numbers(a.project().unwrap()));
    assert!(run(&mut b, "import_designation_scheme", json!({ "json": "{}" })).is_err());
}

#[test]
fn a_named_filter_limits_a_run_and_the_other_wires_keep_their_numbers() {
    let mut s = demo_session();
    run(&mut s, "set_designation_scheme", json!({ "name": "Cables", "filter": { "conductors": ["cable"] } })).unwrap();
    let before = numbers(s.project().unwrap());
    run(&mut s, "set_wire_numbering", json!({ "scheme": "sequential", "prefix": "NEW" })).unwrap();
    let n = run(&mut s, "renumber_wires", json!({ "overwrite_fixed": true, "filter": "Cables" })).unwrap();
    assert!(n["renumbered"].as_u64().unwrap() > 0);
    let after = numbers(s.project().unwrap());
    let renumbered = after.values().filter(|n| n.starts_with("NEW")).count();
    assert!(renumbered > 0 && renumbered < after.len());
    assert!(after.iter().filter(|(_, n)| !n.starts_with("NEW")).all(|(id, n)| before.get(id) == Some(n)));
    // A filter alone cannot be used as settings, and settings of devices have no filter of wires.
    assert!(run(&mut s, "use_designation_scheme", json!({ "name": "Cables" })).is_err());
    run(&mut s, "set_designation_scheme", json!({ "name": "Tags", "current": "devices" })).unwrap();
    assert!(run(&mut s, "renumber_wires", json!({ "filter": "Tags" })).is_err());
    assert!(run(&mut s, "renumber_wires", json!({ "filter": "Gone" })).is_err());
}

#[test]
fn a_scheme_is_copied_changed_in_part_and_removed() {
    let mut s = demo_session();
    let set = |s: &mut Session, args: Value| run(s, "set_designation_scheme", args);
    set(&mut s, json!({ "name": "A", "current": "wires" })).unwrap();
    let list = set(&mut s, json!({ "name": "B", "copy_of": "A", "devices": { "by_format": true, "letters": { "Q": "letter & page & column" } }, "filter": { "functions": ["fn.gone"] } })).unwrap();
    let b = &list["schemes"][1];
    assert_eq!((&b["wires"], &b["unknown_functions"]), (&list["schemes"][0]["wires"], &json!(["fn.gone"])));
    assert!(set(&mut s, json!({ "name": "B", "copy_of": "A" })).is_err(), "the name is taken");
    assert!(set(&mut s, json!({ "name": "C", "copy_of": "Gone" })).is_err());
    assert!(set(&mut s, json!({ "name": "C", "filter": { "trades": ["garden"] } })).is_err());
    // What is not given stays, null takes it out.
    let list = set(&mut s, json!({ "name": "B", "wires": null })).unwrap();
    assert!(list["schemes"][1]["wires"].is_null() && list["schemes"][1]["devices"]["letters"]["Q"].is_string());
    run(&mut s, "use_designation_scheme", json!({ "name": "B" })).unwrap();
    assert_eq!(s.project().unwrap().device_tags.format_of("Q"), "letter & page & column");
    set(&mut s, json!({ "name": "B", "remove": true })).unwrap();
    assert_eq!(s.project().unwrap().designation_schemes.len(), 1);
    assert!(set(&mut s, json!({ "name": "B", "remove": true })).is_err());
}

/// `step` checks that it is one typed step whose undo gives the project before.
#[test]
fn the_commands_make_one_step_each() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let mut with = step(&p, &prj, "set_designation_scheme", json!({ "name": "A", "current": "wires" }), true, &[]);
    with.wire_numbering.prefix = "X".into();
    let used = step(&p, &with, "use_designation_scheme", json!({ "name": "A" }), true, &[]);
    assert_eq!(used.wire_numbering, prj.wire_numbering);
    let file = crate::builtin::step_testing::read(&p, &with, "export_designation_scheme", json!({ "name": "A" })).unwrap();
    step(&p, &prj, "import_designation_scheme", json!({ "json": file["json"] }), true, &[]);
}

/// The devices of another project have the same IDs for other devices: the answer names the group, and it numbers nothing.
#[test]
fn a_group_by_device_of_another_project_is_named_and_numbers_nothing() {
    let session = |id: &str| {
        let mut s = demo_session();
        let prj = s.project_mut().unwrap();
        prj.info.id = id.into();
        prj.sync_device_ids();
        s
    };
    let mut a = session("one");
    let groups = json!([{ "name": "Breaker", "by": "device", "device": "-Q1", "prefix": "Q" }]);
    let set = run(&mut a, "set_wire_numbering", json!({ "groups": groups })).unwrap();
    assert_eq!((&set["groups"][0]["device_tag"], &set["groups_without_device"]), (&json!("-Q1"), &json!([])));
    run(&mut a, "renumber_wires", json!({ "overwrite_fixed": true })).unwrap();
    let of_group = |s: &Session| numbers(s.project().unwrap()).values().filter(|n| n.starts_with('Q')).count();
    assert!(of_group(&a) > 0);
    run(&mut a, "set_designation_scheme", json!({ "name": "Plant", "current": "wires" })).unwrap();
    let file = run(&mut a, "export_designation_scheme", json!({ "name": "Plant" })).unwrap();

    let mut b = session("two");
    let listed = run(&mut b, "import_designation_scheme", json!({ "json": file["json"] })).unwrap();
    assert_eq!(listed["schemes"][0]["groups_without_device"], json!(["Breaker"]));
    assert_eq!(listed["schemes"][0]["wires"]["groups"][0]["device_tag"], Value::Null);
    run(&mut b, "use_designation_scheme", json!({ "name": "Plant" })).unwrap();
    run(&mut b, "renumber_wires", json!({ "overwrite_fixed": true })).unwrap();
    assert_eq!(of_group(&b), 0);
    // Its device chosen here.
    let wires = json!({ "groups": [{ "name": "Breaker", "by": "device", "device": "-Q1", "prefix": "Q" }] });
    let listed = run(&mut b, "set_designation_scheme", json!({ "name": "Plant", "wires": wires })).unwrap();
    assert_eq!(listed["schemes"][0]["groups_without_device"], json!([]));
}

/// Two projects without a project ID: a device goes along with its project when it gets one, not with a file to the other.
#[test]
fn a_device_of_a_project_without_an_id_is_left_out_of_the_file() {
    let (mut a, mut b) = (demo_session(), demo_session());
    for s in [&mut a, &mut b] {
        let prj = s.project_mut().unwrap();
        prj.set_id("one".into());
        prj.sync_device_ids();
    }
    let wires = json!({ "groups": [{ "name": "Breaker", "by": "device", "device": "-Q1", "prefix": "Q" }] });
    run(&mut a, "set_designation_scheme", json!({ "name": "Plant", "wires": wires })).unwrap();
    for s in [&mut a, &mut b] {
        s.project_mut().unwrap().set_id(String::new());
    }
    let file = run(&mut a, "export_designation_scheme", json!({ "name": "Plant" })).unwrap();
    run(&mut b, "import_designation_scheme", json!({ "json": file["json"] })).unwrap();
    for (s, lost) in [(&mut a, json!([])), (&mut b, json!(["Breaker"]))] {
        s.project_mut().unwrap().set_id("saved".into());
        let listed = run(s, "list_designation_schemes", json!({})).unwrap();
        assert_eq!(listed["schemes"][0]["groups_without_device"], lost);
    }
}
