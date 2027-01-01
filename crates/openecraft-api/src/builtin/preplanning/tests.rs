use super::*;
use crate::Plugins;
use openecraft_core::analysis::Analysis;
use openecraft_core::sample::demo_project;
use serde_json::Map;

fn run(p: &Plugins, prj: &mut Project, name: &str, args: Value) -> Result<Value, String> {
    let args: Map<String, Value> = args.as_object().cloned().unwrap_or_default();
    p.run(p.command(name).ok_or("no command")?, prj, &args)
}

#[test]
fn segments_and_planned_devices_through_commands() {
    let p = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    run(&p, &mut prj, "add_segment", json!({ "name": "Plant" })).unwrap();
    let area = run(&p, &mut prj, "add_segment", json!({ "name": "Area 1", "parent": "Plant" })).unwrap();
    assert_eq!(area["path"], "Plant/Area 1");
    assert!(run(&p, &mut prj, "add_segment", json!({ "name": "Area 1", "parent": "Plant" })).is_err());
    assert!(run(&p, &mut prj, "add_segment", json!({ "name": "A/B" })).is_err());
    run(&p, &mut prj, "set_segment", json!({ "segment": "Plant/Area 1", "function": "=A5", "location": "+L2" })).unwrap();
    let d = run(&p, &mut prj, "plan_device", json!({ "segment": "Plant/Area 1", "tag": "-M1", "kind": "Motor", "power": 5.5 })).unwrap();
    assert_eq!(d["tag"], "=A5+L2-M1");
    assert_eq!(d["segment_power"], 5.5);
    run(&p, &mut prj, "save_segment_template", json!({ "segment": "Plant/Area 1", "name": "Drive" })).unwrap();
    run(&p, &mut prj, "add_segment", json!({ "name": "Area 2", "parent": "Plant" })).unwrap();
    assert_eq!(run(&p, &mut prj, "apply_segment_template", json!({ "segment": "Plant/Area 2", "template": "Drive" })).unwrap()["added"], 1);
    let tree = run(&p, &mut prj, "preplanning", json!({})).unwrap();
    assert_eq!(tree["segments"].as_array().unwrap().len(), 3);
    assert_eq!(tree["segments"][0]["power"], 11.0);
    assert_eq!(tree["segments"][1]["devices"][0]["state"], "planned");
    assert!(run(&p, &mut prj, "set_segment", json!({ "segment": "Plant", "parent": "Plant/Area 1" })).is_err());
    let table = (p.report("preplanning").unwrap().run)(&prj, &Analysis::build(&prj)).unwrap();
    assert_eq!(table.rows.len(), 2);
    run(&p, &mut prj, "remove_planned_device", json!({ "segment": "Plant/Area 2", "tag": "-M1" })).unwrap();
    assert!(run(&p, &mut prj, "remove_planned_device", json!({ "segment": "Plant/Area 2", "tag": "-M1" })).is_err());
    assert_eq!(run(&p, &mut prj, "remove_segment", json!({ "segment": "Plant" })).unwrap()["removed"], 3);
    assert!(run(&p, &mut prj, "remove_segment", json!({ "segment": "Plant" })).is_err());
}

#[test]
fn the_preplanning_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "add_segment", json!({ "name": "Plant" }), true, &[]);
    let prj = step(&p, &prj, "add_segment", json!({ "name": "Area 1", "parent": "Plant" }), true, &[]);
    let prj = step(&p, &prj, "add_segment", json!({ "name": "Area 2", "parent": "Plant" }), true, &[]);
    let prj = step(&p, &prj, "set_segment", json!({ "segment": "Plant/Area 1", "function": "=A5", "location": "+L2" }), true, &[]);
    let prj = step(&p, &prj, "plan_device", json!({ "segment": "Plant/Area 1", "tag": "-M1", "kind": "Motor", "power": 5.5 }), true, &[]);
    let prj = step(&p, &prj, "save_segment_template", json!({ "segment": "Plant/Area 1", "name": "Drive" }), true, &[]);
    let prj = step(&p, &prj, "apply_segment_template", json!({ "segment": "Plant/Area 2", "template": "Drive" }), true, &[]);
    let prj = step(&p, &prj, "set_segment_template", json!({ "template": "Drive", "property": "description", "value": "A drive" }), true, &[]);
    let prj = step(&p, &prj, "add_segment", json!({ "name": "Area 3", "parent": "Plant", "template": "Drive" }), true, &[]);
    let made = prj.preplanning.segments.iter().find(|s| s.name == "Area 3").unwrap();
    assert_eq!((made.description.as_str(), made.function.as_str(), made.location.as_str(), made.devices.len()), ("A drive", "A5", "L2", 1));
    let prj = step(&p, &prj, "remove_planned_device", json!({ "segment": "Plant/Area 2", "tag": "-M1" }), true, &[]);
    step(&p, &prj, "remove_segment", json!({ "segment": "Plant/Area 2" }), true, &[]);
}

#[test]
fn the_preplanning_tree_reads_through_a_context_and_makes_no_step() {
    use crate::builtin::step_testing::{read, setup, step};
    let (p, mut prj) = setup();
    prj.normalize();
    assert_eq!(read(&p, &prj, "preplanning", json!({})).unwrap(), tree_json(&prj));
    let prj = step(&p, &prj, "add_segment", json!({ "name": "Plant" }), true, &[]);
    assert_eq!(read(&p, &prj, "preplanning", json!({})).unwrap(), tree_json(&prj));
}

#[test]
fn the_context_commands_of_the_area_are_typed() {
    let p = crate::Plugins::new(Vec::<String>::new());
    let name = "preplanning";
    assert!(crate::builtin::TYPED.contains(&name) && p.command(name).unwrap().ctx.is_some(), "{name}");
}

#[test]
fn a_planned_device_is_refined_into_an_existing_device_in_one_typed_step() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let tag = prj.device_tags().into_iter().next().unwrap().to_string();
    let prj = step(&p, &prj, "add_segment", json!({ "name": "Plant" }), true, &[]);
    let prj = step(&p, &prj, "plan_device", json!({ "segment": "Plant", "tag": "-X1", "description": "Planned drive" }), true, &[]);
    let mut prj = step(&p, &prj, "refine_planned_device", json!({ "segment": "Plant", "tag": "-X1", "device": tag }), true, &[]);
    let d = prj.preplanning.segments[0].devices[0].clone();
    assert_ne!(d.id, 0);
    assert_eq!(Some(d.refined), prj.device_id(&tag));
    let tree = run(&p, &mut prj, "preplanning", json!({})).unwrap();
    assert_eq!(tree["segments"][0]["devices"][0]["refined"], tag.as_str());
    assert_eq!(tree["segments"][0]["devices"][0]["state"], "engineered");
    assert!(run(&p, &mut prj, "refine_planned_device", json!({ "segment": "Plant", "tag": "-X1", "device": "=NO-SUCH" })).is_err());
}

#[test]
fn planning_objects_are_created_and_levelled_in_typed_steps() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let prj = step(&p, &prj, "create_planning_object", json!({ "kind": "segment", "name": "Plant" }), true, &[]);
    let prj = step(&p, &prj, "create_planning_object", json!({ "kind": "function", "name": "-M1", "segment": "Plant", "level": 1 }), true, &[]);
    let prj = step(&p, &prj, "create_planning_object", json!({ "kind": "container", "name": "-U1", "segment": "Plant" }), true, &[]);
    let prj = step(&p, &prj, "create_planning_object", json!({ "kind": "loop", "name": "FIC1", "segment": "Plant", "container": "-U1" }), true, &[]);
    let mut prj = step(&p, &prj, "set_planning_level", json!({ "segment": "Plant", "tag": "FIC1", "level": 2 }), true, &[]);
    assert!(run(&p, &mut prj, "create_planning_object", json!({ "kind": "function", "name": "-M2", "segment": "Plant", "container": "-M1" })).is_err());
    // A planned device of `plan_device` has no id; it is no parent either.
    run(&p, &mut prj, "plan_device", json!({ "segment": "Plant", "tag": "-M3" })).unwrap();
    assert!(run(&p, &mut prj, "create_planning_object", json!({ "kind": "function", "name": "-M4", "segment": "Plant", "container": "-M3" })).is_err());
    assert!(run(&p, &mut prj, "create_planning_object", json!({ "kind": "cabinet", "name": "-M2", "segment": "Plant" })).is_err());
    assert!(run(&p, &mut prj, "set_planning_level", json!({ "segment": "Plant", "level": 100 })).is_err());
    let tree = run(&p, &mut prj, "preplanning", json!({})).unwrap();
    let loop_ = &tree["segments"][0]["devices"][2];
    assert_eq!((loop_["object"].as_str(), loop_["container"].as_str(), loop_["level"].as_u64()), (Some("loop"), Some("-U1"), Some(2)));
}

#[test]
fn a_refinement_update_is_proposed_and_applied_in_one_typed_step_keeping_conflicts() {
    use crate::builtin::step_testing::{read, setup, step};
    let (p, mut prj) = setup();
    let tag = prj.device_tags().into_iter().find(|t| prj.devices.get(*t).is_some()).unwrap().to_string();
    let data = prj.devices.get_mut(&tag).unwrap();
    (data.description, data.parts, data.part) = (String::new(), Vec::new(), String::new());
    let prj = step(&p, &prj, "add_segment", json!({ "name": "Plant" }), true, &[]);
    let prj = step(&p, &prj, "plan_device", json!({ "segment": "Plant", "tag": "-X1", "description": "Planned drive", "part": "PLAN.1" }), true, &[]);
    let mut prj = step(&p, &prj, "refine_planned_device", json!({ "segment": "Plant", "tag": "-X1", "device": tag }), true, &[]);
    assert_eq!(read(&p, &prj, "refinement_diff", json!({ "segment": "Plant", "tag": "-X1" })).unwrap()["proposals"], json!([]));
    run(&p, &mut prj, "plan_device", json!({ "segment": "Plant", "tag": "-X1", "description": "Main drive", "part": "PLAN.2" })).unwrap();
    let data = prj.devices.get_mut(&tag).unwrap();
    data.parts[0].number = "HAND.1".into();
    let diff = read(&p, &prj, "refinement_diff", json!({ "segment": "Plant", "tag": "-X1" })).unwrap();
    assert_eq!(
        diff["proposals"],
        json!([
            { "op": "set", "property": "description", "from": "Planned drive", "to": "Main drive", "conflict": false },
            { "op": "set", "property": "part", "from": "HAND.1", "to": "PLAN.2", "conflict": true },
        ])
    );
    let prj = step(&p, &prj, "apply_refinement_update", json!({ "segment": "Plant", "tag": "-X1" }), true, &[]);
    assert_eq!(prj.devices.get(&tag).unwrap().description, "Main drive");
    assert_eq!(prj.devices.get(&tag).unwrap().parts[0].number, "HAND.1");
}

#[test]
fn a_planning_object_is_made_from_a_segment_definition() {
    use crate::builtin::step_testing::{setup, step};
    use openecraft_core::preplanning::{DefinitionChild, SegmentDefinition};
    let (p, mut prj) = setup();
    prj.preplanning.definitions.push(SegmentDefinition {
        key: "segment.1".into(),
        name: "Line".into(),
        kind: PlanningKind::Segment,
        children: vec![DefinitionChild { key: "function".into(), count: 2, sort_key: String::new() }],
        user_defined: true,
        ..Default::default()
    });
    let mut prj = step(&p, &prj, "create_planning_object", json!({ "definition": "segment.1" }), true, &[]);
    let tree = run(&p, &mut prj, "preplanning", json!({})).unwrap();
    assert_eq!(tree["segments"][0]["path"], "Line");
    assert_eq!(tree["segments"][0]["definition"], "segment.1");
    assert_eq!(tree["segments"][0]["devices"].as_array().unwrap().len(), 2);
    assert_eq!(tree["definitions"][0]["key"], "segment.1");
    assert!(run(&p, &mut prj, "create_planning_object", json!({ "definition": "segment.1", "kind": "function", "name": "X" })).is_err(), "another kind");
    assert!(run(&p, &mut prj, "create_planning_object", json!({ "name": "X" })).is_err(), "neither kind nor definition");
}

#[test]
fn a_planned_device_without_a_tag_gets_a_free_one_marked_as_automatic_and_a_typed_one_is_not() {
    use crate::builtin::step_testing::{setup, step, typed_ops};
    use openecraft_core::engine::TypedOp;
    let (p, prj) = setup();
    let prj = step(&p, &prj, "add_segment", json!({ "name": "Plant" }), true, &[]);
    let prj = step(&p, &prj, "set_segment", json!({ "segment": "Plant", "function": "=A5" }), true, &[]);
    let prj = step(&p, &prj, "add_segment", json!({ "name": "Second" }), true, &[]);
    let prj = step(&p, &prj, "set_segment", json!({ "segment": "Second", "function": "=A5" }), true, &[]);
    let marks = |prj: &Project, args: Value| {
        let (ops, after) = typed_ops(&p, prj, "plan_device", args);
        let marks: Vec<String> = ops.into_iter().filter_map(|op| if let TypedOp::Allocate { value, .. } = op { Some(value) } else { None }).collect();
        (marks, after)
    };
    let (typed, prj) = marks(&prj, json!({ "segment": "Plant", "tag": "-M1", "power": 2.0 }));
    assert_eq!(typed, Vec::<String>::new());
    // Marked with its complete tag, the one the device in the schematic will have.
    let (given, prj) = marks(&prj, json!({ "segment": "Plant" }));
    assert_eq!(given, ["=A5-M2"]);
    // Another segment of the same structure: the mark names one planned device only.
    let (given, prj) = marks(&prj, json!({ "segment": "Second", "description": "Pump" }));
    assert_eq!(given, ["=A5-M3"]);
    let changed = marks(&prj, json!({ "segment": "Plant", "tag": "-M2", "power": 1.0 })).0;
    assert!(changed.is_empty(), "a change of a planned device gives no tag");
    assert_eq!(marks(&prj, json!({ "segment": "Plant", "tag": " " })).0, ["=A5-M4"], "an empty tag is none");
    step(&p, &prj, "plan_device", json!({ "segment": "Plant" }), true, &[]);
}
