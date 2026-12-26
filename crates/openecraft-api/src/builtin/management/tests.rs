use super::*;
use crate::builtin::step_testing::{attempt, refused, step, typed_ops};
use crate::Plugins;

#[test]
fn the_management_commands_make_typed_steps_that_undo() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let defined = step(&p, &prj, "define_model_option", json!({ "name": "PLC", "description": "With PLC" }), true, &[]);
    let assigned = step(&p, &defined, "assign_model_option", json!({ "name": "PLC", "pages": "4" }), true, &[]);
    let hidden = step(&p, &assigned, "set_model_option", json!({ "name": "PLC", "active": false }), true, &[]);
    step(&p, &hidden, "unassign_model_option", json!({ "pages": "4" }), true, &[]);
    step(&p, &defined, "remove_model_option", json!({ "name": "PLC" }), true, &[]);
    // A condition of the configurator switches the option.
    let configured = step(&p, &assigned, "set_option", json!({ "name": "X", "choices": "0,1", "value": "0" }), true, &[]);
    let conditional = step(&p, &configured, "define_model_option", json!({ "name": "PLC", "condition": "X=1" }), true, &[]);
    step(&p, &conditional, "apply_model_options", json!({}), true, &[]);
    step(&p, &prj, "set_accept_properties_from_macros", json!({ "value": "always" }), true, &[]);
    let mut orphan = prj.clone();
    orphan.devices.insert("-Q99".into(), Default::default());
    step(&p, &orphan, "check_project_data", json!({ "repair": true }), true, &[]);
    let mut with_child = prj.clone();
    with_child.subprojects.children.push(Default::default());
    with_child.subprojects.children[0].name = "Ctrl".into();
    step(&p, &with_child, "discard_subproject", json!({ "name": "Ctrl" }), true, &[]);
}

#[test]
fn compress_project_lists_first_and_is_one_undo_step() {
    use crate::builtin::step_testing::{setup, step};
    let (p, mut prj) = setup();
    prj.parts.push(openecraft_core::model::Part { number: "OLD-1".into(), ..Default::default() });
    prj.languages.dictionary.insert("Old text".into(), Default::default());
    prj.structures.define(openecraft_core::structure::Aspect::Location, "SPARE", "");
    prj.property_db.schemes.push(openecraft_core::model::props::Scheme { name: "Unused".into(), ..Default::default() });
    prj.property_rows.set(0, openecraft_core::model::properties::PropId(0xFFFF_0001), 0, Some(openecraft_core::model::prop_value::PropValue::Text("x".into())));
    let command = p.command("compress_project").unwrap().clone();
    let mut listed = prj.clone();
    let out = p.run(&command, &mut listed, json!({}).as_object().unwrap()).unwrap();
    assert_eq!(listed, prj, "the dry run changes nothing");
    assert_eq!((out["dry_run"].clone(), out["removed"]["parts"].clone(), out["removed"]["translations"].clone()), (json!(true), json!(["OLD-1"]), json!(["Old text"])));
    let done = step(&p, &prj, "compress_project", json!({ "dry_run": false }), true, &[]);
    assert_eq!((out["removed"]["structure"].clone(), out["removed"]["schemes"].clone(), out["unknown_values"].clone()), (json!(["+SPARE"]), json!(["Unused"]), json!(1)));
    assert!(!done.parts.iter().any(|x| x.number == "OLD-1") && !done.languages.dictionary.contains_key("Old text"));
    assert!(done.property_db.schemes.iter().all(|x| x.name != "Unused") && openecraft_core::properties::unknown_rows(&done) == 0);
}

#[test]
fn remove_unused_library_items_lists_first_and_is_one_undo_step() {
    use crate::builtin::step_testing::{attempt, setup, step};
    let (p, mut prj) = setup();
    prj.layers.push(openecraft_core::model::graphics::Layer::new("Nobody's layer"));
    prj.marking.schemes.push(openecraft_core::marking::Scheme { name: "Nobody's labels".into(), ..Default::default() });
    prj.page_templates.push(openecraft_core::model::page_templates::PageTemplate { name: "My page".into(), ..Default::default() });
    let list = |args| attempt(&p, &prj, "remove_unused_library_items", args);
    let (out, after, steps) = list(json!({}));
    let out = out.unwrap();
    assert!(after == prj && steps == 0, "the dry run changes nothing");
    assert_eq!((out["dry_run"].clone(), out["removed"]["layer"].clone()), (json!(true), json!(["Nobody's layer"])));
    let by_hand = out["not_judged"].as_array().unwrap().iter().find(|n| n["kind"] == "page_template").unwrap();
    assert_eq!((by_hand["reason"].clone(), by_hand["items"].clone()), (json!("used_by_hand"), json!(["My page"])));
    assert!(list(json!({ "kinds": "layer, script" })).0.unwrap_err().contains("script"));
    let done = step(&p, &prj, "remove_unused_library_items", json!({ "dry_run": false, "kinds": "layer" }), true, &[]);
    assert!(done.layers.iter().all(|l| l.name != "Nobody's layer") && done.marking.schemes.len() == prj.marking.schemes.len());
    let done = step(&p, &prj, "remove_unused_library_items", json!({ "dry_run": false }), true, &[]);
    assert!(done.marking.schemes.iter().all(|s| s.name != "Nobody's labels") && done.page_templates.len() == prj.page_templates.len());
    // Nothing left to remove: no step.
    let (again, _, steps) = attempt(&p, &done, "remove_unused_library_items", json!({ "dry_run": false }));
    assert_eq!((again.unwrap()["removed"].clone(), steps), (json!({}), 0));
}

#[test]
fn remove_resolved_state_drops_messages_no_check_finds() {
    use crate::builtin::step_testing::{setup, step};
    let (p, mut prj) = setup();
    let mut gone = openecraft_core::issue::Issue::plain(openecraft_core::issue::Severity::Warning, "solved long ago", None);
    gone.check = openecraft_analysis::checks::builtin()[0].name.clone();
    openecraft_core::checks::accept(&mut prj, &gone, true, "", "", "");
    let mut theirs = gone.clone();
    theirs.check = "some_plugin".into();
    openecraft_core::checks::accept(&mut prj, &theirs, true, "", "", "");
    let done = step(&p, &prj, "remove_resolved_state", json!({}), true, &[]);
    assert_eq!(done.check_settings.accepted.len(), 1);
    assert_eq!(done.check_settings.accepted[0].id, theirs.finding_key());
}

#[test]
fn the_management_reads_run_through_a_context_and_change_nothing() {
    use crate::builtin::step_testing::{attempt, Chain};
    let mut c = Chain::new(openecraft_core::sample::demo_project());
    c.prj.subprojects.children.push(Default::default());
    c.prj.subprojects.children[0].name = "Ctrl".into();
    openecraft_core::revision::add_checkpoint(&mut c.prj, "B1", "", "", "").unwrap();
    openecraft_core::revision::create(&mut c.prj, "A", "2026-12-18", "ann", "first", false);
    c.step("define_model_option", json!({ "name": "PLC", "description": "With PLC" }));
    let reads = [
        ("share_link", json!({ "editor": " https://example.org/editor/ " })),
        ("list_subprojects", json!({})),
        ("list_model_options", json!({})),
        ("compare_projects", json!({ "revision": "B1" })),
        ("revision_changes", json!({ "revision": "A" })),
        ("verify_incoming", json!({ "baseline": "B1" })),
    ];
    c.reads(super::CTX_COMMANDS, &reads);
    let read = |name: &str, args| attempt(&c.plugins, &c.prj, name, args).0.unwrap();
    let options = read("list_model_options", json!({}));
    assert_eq!((options[0]["name"].as_str(), options[0]["description"].as_str(), options[0]["members"].as_u64()), (Some("PLC"), Some("With PLC"), Some(0)));
    let subprojects = read("list_subprojects", json!({}));
    assert_eq!((subprojects["subprojects"][0]["name"].as_str(), subprojects["parent"].is_null()), (Some("Ctrl"), true));
    for (args, editor) in [(json!({}), openecraft_core::share::PUBLIC_EDITOR), (json!({ "editor": " https://example.org/editor/ " }), "https://example.org/editor/")] {
        let shared = read("share_link", args);
        let link = shared["link"].as_str().unwrap();
        assert!(link.starts_with(&format!("{editor}#project=")), "{link}");
        assert_eq!(shared["characters"].as_u64(), Some(link.len() as u64));
        assert_eq!(shared["long"].as_bool(), Some(link.len() > openecraft_core::share::LONG));
    }
}

#[test]
fn the_context_commands_of_the_area_are_typed() {
    let p = crate::Plugins::new(Vec::<String>::new());
    for name in ["share_link", "list_subprojects", "list_model_options", "checkpoint"] {
        assert!(crate::builtin::TYPED.contains(&name) && p.command(name).unwrap().ctx.is_some(), "{name}");
    }
}

#[test]
fn a_working_copy_whose_number_the_other_side_took_is_renumbered() {
    use openecraft_core::working_copy::Computer;
    let p = crate::Plugins::new(Vec::<String>::new());
    let run = |prj: &mut openecraft_core::model::Project, args: serde_json::Value| p.run(p.command("renumber_working_copy").unwrap(), prj, args.as_object().unwrap());
    let base = openecraft_core::sample::demo_project();
    let (one, two) = (Computer::new(|| 1), Computer::new(|| 2));
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.work_as(&one, "p", 7);
    theirs.work_as(&two, "p", 7);
    let page = ours.new_id();
    ours.pages.push(openecraft_core::model::Page::new(page, "O", "O", openecraft_core::model::PageKind::Schematic));
    let json = |prj: &openecraft_core::model::Project| serde_json::from_str::<serde_json::Value>(&prj.to_json()).unwrap();
    let number = ours.client;
    let out = run(&mut ours, json!({ "theirs": json(&theirs), "base": json(&base), "computer": one.id_in("p"), "counters": { "5": 3 } })).unwrap();
    assert_eq!(out["clash"], json!(true));
    let to = out["to"].as_u64().unwrap() as u16;
    assert_ne!(to, number);
    assert_eq!(ours.client, to);
    assert!(ours.pages.iter().any(|p| p.name == "O" && openecraft_core::objectid::client_of(p.id) == to));
    // Again: no clash left.
    assert_eq!(run(&mut ours, json!({ "theirs": json(&theirs), "computer": one.id_in("p") })).unwrap(), json!({ "clash": false }));
    // What cannot be resolved is an error, never "no clash".
    let mut fresh = base.clone();
    fresh.work_as(&one, "p", 7);
    let bad = run(&mut fresh.clone(), json!({ "theirs": json(&theirs), "computer": one.id_in("p"), "counters": { "x": "y" } })).unwrap_err();
    assert!(bad.contains("counters"), "{bad}");
    assert!(run(&mut fresh.clone(), json!({ "theirs": json(&theirs), "computer": "" })).is_err());
    assert!(run(&mut fresh, json!({ "theirs": { "pages": 5 }, "computer": one.id_in("p") })).is_err());
}

#[test]
fn compare_projects_lists_the_changes_by_id_and_verify_incoming_changes_nothing() {
    use crate::builtin::step_testing::setup;
    let (p, prj) = setup();
    let mut cur = prj.clone();
    openecraft_core::revision::add_checkpoint(&mut cur, "B1", "", "", "").unwrap();
    let tag = prj.devices.keys().find(|t| prj.device_id(t).is_some()).unwrap().clone();
    let device = prj.device_id(&tag).unwrap();
    openecraft_core::ops::rename_device(&mut cur, &tag, "-Q99");
    let cable = cur.cables.remove(0).id;
    let run = |name: &str, args: serde_json::Value| {
        let mut prj = cur.clone();
        let out = p.run(p.command(name).unwrap(), &mut prj, args.as_object().unwrap());
        assert_eq!(prj, cur, "{name} changes nothing");
        out
    };
    let entries = |out: &serde_json::Value, object: &str, id: u64| -> Vec<serde_json::Value> {
        out["changes"].as_array().unwrap().iter().filter(|c| c["object"] == object && c["id"] == id).cloned().collect()
    };
    let by_baseline = run("compare_projects", json!({ "baseline": "B1" })).unwrap();
    let renamed = entries(&by_baseline, "Device", device);
    assert!(renamed.iter().all(|c| c["kind"] == "changed") && renamed.iter().any(|c| c["property"] == "Device tag" && c["old"] == tag && c["new"] == "-Q99"), "{renamed:?}");
    assert_eq!(entries(&by_baseline, "Cable", cable)[0]["kind"], "removed");
    assert_eq!((&by_baseline["revision"], &by_baseline["baseline"]), (&json!("B1"), &json!("B1")));
    // `revision` names the same state as its former name `baseline`.
    assert_eq!(run("compare_projects", json!({ "revision": "B1" })).unwrap(), by_baseline);
    // The same with the other project given whole.
    let by_file = run("compare_projects", json!({ "other": serde_json::to_value(&prj).unwrap() })).unwrap();
    assert_eq!(by_file["changes"], by_baseline["changes"]);
    // By a scheme, as for a project without common ids: the renamed device is another one there.
    let by_scheme = run("compare_projects", json!({ "baseline": "B1", "scheme": "standard" })).unwrap();
    assert_eq!(by_scheme["paired"]["Page"], json!(prj.pages.len()));
    assert!(by_scheme["changes"].as_array().unwrap().iter().any(|c| c["object"] == "Device" && c["kind"] == "added" && c["name"] == "-Q99"));
    assert!(by_scheme["ambiguous"].is_array() && by_baseline.get("ambiguous").is_none());
    let unknown = run("compare_projects", json!({ "baseline": "B1", "scheme": "none" })).unwrap_err();
    assert!(unknown.contains("none"), "{unknown}");
    assert_eq!(run("verify_incoming", json!({ "baseline": "B1", "scheme": "standard" })).unwrap()["comparison"]["paired"], by_scheme["paired"]);
    assert!(run("compare_projects", json!({ "baseline": "none" })).is_err());
    assert!(run("compare_projects", json!({})).is_err());

    let verified = run("verify_incoming", json!({ "baseline": "B1" })).unwrap();
    assert_eq!(verified["comparison"]["changes"], by_baseline["changes"]);
    assert!(verified["new_findings"].is_array() && verified["rules"].is_array() && verified["findings"].is_array());
    assert_eq!(run("verify_incoming", json!({ "reference": serde_json::to_value(&cur).unwrap() })).unwrap()["comparison"]["changes"], json!([]));
}

/// Two projects without a common history can have the same id for different pages.
#[test]
fn a_removed_object_is_on_the_page_of_the_project_that_has_it() {
    use crate::builtin::step_testing::setup;
    let (p, prj) = setup();
    let (tag, page) = prj.devices.keys().find_map(|t| openecraft_core::properties::device_place(&prj, t).map(|(page, _)| (t.clone(), page))).unwrap();
    let mut other = prj.clone();
    let next = (page + 1) % other.pages.len();
    (other.pages[page].id, other.pages[next].id) = (prj.pages[next].id, prj.pages[page].id);
    let mut cur = prj.clone();
    openecraft_core::ops::rename_device(&mut cur, &tag, "-Q99");
    let args = json!({ "other": serde_json::to_value(&other).unwrap(), "scheme": "standard" });
    let out = p.run(p.command("compare_projects").unwrap(), &mut cur, args.as_object().unwrap()).unwrap();
    let removed = out["changes"].as_array().unwrap().iter().find(|c| c["object"] == "Device" && c["kind"] == "removed" && c["name"] == tag).unwrap();
    assert_eq!(removed["page"], json!(prj.pages[page].name));
}

#[test]
fn revision_changes_lists_the_pages_and_the_objects_changed_since_a_revision() {
    use crate::builtin::step_testing::setup;
    let (p, mut prj) = setup();
    openecraft_core::revision::create(&mut prj, "A", "2026-12-18", "ann", "first", false);
    let tag = prj.devices.keys().next().unwrap().clone();
    prj.devices.get_mut(&tag).unwrap().description = "changed since A".into();
    prj.pages[0].name.push_str(" (changed)");
    let run = |args: serde_json::Value| p.run(p.command("revision_changes").unwrap(), &mut prj.clone(), args.as_object().unwrap());
    let out = run(json!({})).unwrap();
    assert_eq!(out["revision"], "A");
    assert_eq!(out["project_at_release"], true);
    assert!(out["pages"].as_array().unwrap().iter().any(|c| c["object"] == "Page" && c["kind"] == "modified"), "{out}");
    assert!(out["objects"]["changes"].as_array().unwrap().iter().any(|c| c["object"] == "Device" && c["name"] == tag), "{out}");
    assert_eq!(run(json!({ "revision": " A " })).unwrap(), out);
    assert!(run(json!({ "revision": "Q" })).is_err());
    let mut none = prj.clone();
    none.revisions.clear();
    assert!(p.run(p.command("revision_changes").unwrap(), &mut none, json!({}).as_object().unwrap()).is_err());
}

#[test]
fn set_revision_marking_chooses_the_style_and_the_revision_the_changes_are_marked_since() {
    use crate::builtin::step_testing::{setup, step};
    use openecraft_core::model::revision_style::RevisionStyle;
    use openecraft_core::revision;
    let (p, mut prj) = setup();
    revision::create(&mut prj, "A", "2026-12-18", "ann", "first", false);
    prj.pages[0].name.push_str(" (changed)");
    revision::create(&mut prj, "B", "2026-12-19", "ann", "second", false);
    let was = prj.clone();
    prj.revision_marking.styles.push(RevisionStyle { name: "Red".into(), ..RevisionStyle::builtin() });
    prj.sync_library_ids(&was);
    let run = |prj: &openecraft_core::model::Project, args: serde_json::Value| p.run(p.command("set_revision_marking").unwrap(), &mut prj.clone(), args.as_object().unwrap());
    // Without parameters: the setting, nothing changed.
    let report = run(&prj, json!({})).unwrap();
    assert_eq!(report, json!({ "style": "", "since": "B", "styles": ["Red"], "marker": { "shown": true, "color": null, "size": 3.8 } }));
    let styled = step(&p, &prj, "set_revision_marking", json!({ "style": "Red" }), true, &[]);
    assert_eq!(styled.revision_style().name, "Red");
    assert_eq!(step(&p, &styled, "set_revision_marking", json!({ "style": "" }), true, &[]).revision_style().name, "");
    // Marked since A: the page renamed after A is a change; since B (the last released) it is not.
    assert!(revision::pending(&prj).is_empty());
    let since_a = step(&p, &prj, "set_revision_marking", json!({ "since": " A " }), true, &[]);
    assert_eq!(revision::marked_index(&since_a), Some(0));
    assert!(revision::pending(&since_a).iter().any(|pc| pc.changes.iter().any(|c| c.what == "Page")));
    assert_eq!(run(&since_a, json!({}).clone()).unwrap()["since"], "A");
    assert_eq!(revision::marked_index(&step(&p, &since_a, "set_revision_marking", json!({ "since": "" }), true, &[])), Some(1));
    assert!(run(&prj, json!({ "style": "Blue" })).is_err());
    assert!(run(&prj, json!({ "since": "Q" })).is_err());
}

#[test]
fn checkpoint_keeps_the_project_and_discard_removes_it() {
    use crate::builtin::step_testing::{setup, step};
    use openecraft_core::model::revision::State;
    use openecraft_core::revision;
    let (p, mut prj) = setup();
    revision::create(&mut prj, "A", "2026-12-18", "ann", "first", false);
    let kept = step(&p, &prj, "checkpoint", json!({ "name": " Before rework ", "date": "2026-12-19", "author": "bob", "description": "as quoted" }), true, &[]);
    let r = kept.revisions.last().unwrap();
    assert_eq!((r.name.as_str(), r.state, r.date.as_str(), r.author.as_str()), ("Before rework", State::Checkpoint, "2026-12-19", "bob"));
    assert!(!r.project.is_default());
    // No revision index taken, no page locked: the next revision follows A.
    assert_eq!(revision::next_name(&kept), revision::next_name(&prj));
    assert!(kept.pages.iter().zip(&prj.pages).all(|(k, p)| k.locked == p.locked));
    // Compared with like a revision.
    let compared = p.run(p.command("compare_projects").unwrap(), &mut kept.clone(), json!({ "revision": "Before rework" }).as_object().unwrap()).unwrap();
    assert_eq!(compared["revision"], "Before rework");
    let run = |prj: &openecraft_core::model::Project, args: serde_json::Value| p.run(p.command("checkpoint").unwrap(), &mut prj.clone(), args.as_object().unwrap());
    assert!(run(&kept, json!({ "name": "Before rework" })).is_err(), "a name taken");
    assert!(run(&kept, json!({ "name": "A" })).is_err(), "the name of a revision");
    assert!(run(&kept, json!({ "name": " " })).is_err());
    // Discard removes a checkpoint only, never a released revision.
    let gone = step(&p, &kept, "checkpoint", json!({ "name": "Before rework", "discard": true }), true, &[]);
    assert_eq!(gone.revisions.len(), prj.revisions.len());
    assert!(run(&kept, json!({ "name": "A", "discard": true })).is_err());
    assert!(run(&kept, json!({ "name": "Q", "discard": true })).is_err());
    // A revision released later under the checkpoint's name does not hide the checkpoint.
    let mut both = kept.clone();
    revision::create(&mut both, "Before rework", "2026-12-20", "ann", "second", false);
    let gone = step(&p, &both, "checkpoint", json!({ "name": "Before rework", "discard": true }), true, &[]);
    assert_eq!(gone.revisions.len(), both.revisions.len() - 1);
    assert!(gone.revisions.iter().all(|r| r.state != State::Checkpoint));
    assert_eq!(gone.revisions.last().unwrap().state, State::Released);
}

#[test]
fn a_numbering_scheme_of_the_revision_index_is_defined_chosen_and_checks_a_typed_index() {
    use crate::builtin::step_testing::{setup, step};
    use openecraft_core::revision;
    let (p, prj) = setup();
    for name in ["revision_index", "set_revision_index_scheme"] {
        assert!(crate::builtin::TYPED.contains(&name) && p.command(name).unwrap().ctx.is_some(), "{name}");
    }
    let run = |prj: &openecraft_core::model::Project, name: &str, args: serde_json::Value| p.run(p.command(name).unwrap(), &mut prj.clone(), args.as_object().unwrap());
    let aks = json!([{ "kind": "counter", "characters": "AKS" }]);
    let defined = step(&p, &prj, "set_revision_index_scheme", json!({ "name": " AKS ", "elements": aks }), true, &[]);
    assert_eq!(defined.revision_marking.index_schemes[0].name, "AKS");
    assert_eq!(defined.library_keys().iter().find(|(kind, _)| *kind == "revision_index_scheme").unwrap().1, ["AKS"]);
    let chosen = step(&p, &defined, "revision_index", json!({ "scheme": "AKS" }), true, &[]);
    assert_eq!(chosen.revision_index_scheme().unwrap().name, "AKS");
    let report = run(&chosen, "revision_index", json!({ "count": 5 })).unwrap();
    assert_eq!(report, json!({ "scheme": "AKS", "schemes": ["AKS"], "next": "A", "preview": ["A", "K", "S", "AA", "AK"] }));
    let mut released = chosen.clone();
    revision::create(&mut released, "A", "2026-12-20", "ann", "", false);
    let checked = run(&released, "revision_index", json!({ "index": "S" })).unwrap();
    assert_eq!(checked["index"], json!({ "index": "S", "fits": false, "expected": "K" }));
    assert_eq!(run(&released, "revision_index", json!({ "index": "K" })).unwrap()["index"]["fits"], true);
    // A changed scheme replaces the one of its name; the choice stays.
    let numbers = json!([{ "kind": "separator", "text": "R" }, { "kind": "counter", "width": 2 }]);
    let changed = step(&p, &chosen, "set_revision_index_scheme", json!({ "name": "AKS", "elements": numbers }), true, &[]);
    assert_eq!(run(&changed, "revision_index", json!({ "count": 2 })).unwrap()["preview"], json!(["R01", "R02"]));
    // Refused: a scheme without exactly one counter, elements of another shape, an unknown name.
    for (args, why) in [
        (json!({ "name": "None", "elements": [{ "kind": "separator", "text": "R" }] }), "no counter"),
        (json!({ "name": "Odd", "elements": [{ "kind": "roman" }] }), "an unknown element"),
        (json!({ "name": " " , "elements": aks }), "no name"),
        (json!({ "name": "Q", "remove": true }), "removing a scheme the project does not have"),
    ] {
        assert!(run(&defined, "set_revision_index_scheme", args).is_err(), "{why}");
    }
    assert!(run(&defined, "revision_index", json!({ "scheme": "Q" })).is_err());
    // Removed: the project counts as before.
    let removed = step(&p, &chosen, "set_revision_index_scheme", json!({ "name": "AKS", "remove": true }), true, &[]);
    assert!(removed.revision_marking.index_schemes.is_empty() && removed.revision_marking.index_scheme.is_empty());
    assert_eq!(run(&removed, "revision_index", json!({})).unwrap()["scheme"], "");
    assert_eq!(step(&p, &chosen, "revision_index", json!({ "scheme": "" }), true, &[]).revision_marking.index_scheme, "");
}

/// #1362: the revision marker is hidden, recoloured and resized by the project.
#[test]
fn set_revision_marking_sets_the_look_of_the_revision_marker() {
    use crate::builtin::step_testing::{setup, step};
    let (p, prj) = setup();
    let big = step(&p, &prj, "set_revision_marking", json!({ "marker_color": "#00a000", "marker_size": 6 }), true, &[]);
    let look = &big.revision_marking.marker;
    assert_eq!((look.hidden, look.color, look.size), (false, Some([0, 160, 0]), 6.0));
    let hidden = step(&p, &big, "set_revision_marking", json!({ "marker": false, "marker_color": "" }), true, &[]);
    assert!(hidden.revision_marking.marker.hidden && hidden.revision_marking.marker.color.is_none());
    let report = p.run(p.command("set_revision_marking").unwrap(), &mut hidden.clone(), json!({}).as_object().unwrap()).unwrap();
    assert_eq!(report["marker"], json!({ "shown": false, "color": null, "size": 6.0 }));
    let run = |args: serde_json::Value| p.run(p.command("set_revision_marking").unwrap(), &mut prj.clone(), args.as_object().unwrap());
    assert!(run(json!({ "marker_size": 50 })).is_err());
    assert!(run(json!({ "marker_color": "green" })).is_err());
}

/// #1362: revisions, released ones too, are corrected and deleted by commands.
#[test]
fn revisions_are_edited_and_deleted_by_commands() {
    use crate::builtin::step_testing::{setup, step};
    use openecraft_core::revision;
    let (p, mut prj) = setup();
    revision::create(&mut prj, "A", "2026-12-18", "ann", "first", false);
    revision::create(&mut prj, "B", "2026-12-19", "ann", "second", false);
    let edited = step(&p, &prj, "edit_revision", json!({ "revision": "B", "author": "bob", "description": "Second release" }), true, &[]);
    let b = &edited.revisions[1];
    assert_eq!((b.author.as_str(), b.description.as_str(), b.date.as_str()), ("bob", "Second release", "2026-12-19"));
    let deleted = step(&p, &edited, "delete_revision", json!({ "revision": "B" }), true, &[]);
    assert_eq!(deleted.revisions.len(), 1);
    assert_eq!(deleted.info.revision, "A");
    let run = |name: &str, args: serde_json::Value| p.run(p.command(name).unwrap(), &mut prj.clone(), args.as_object().unwrap());
    assert!(run("delete_revision", json!({ "revision": "Q" })).is_err());
    assert!(run("edit_revision", json!({ "revision": "Q", "author": "x" })).is_err());
}

/// The options switched by the ops of a step, and whether the step has no other op of the pages or the options.
fn switches(ops: &[TypedOp]) -> (Vec<(String, bool)>, bool) {
    let switched = ops.iter().filter_map(|op| if let TypedOp::SwitchOption { option, after, .. } = op { Some((option.clone(), *after)) } else { None }).collect();
    let alone = ops.iter().all(|op| match op {
        TypedOp::SwitchOption { .. } => true,
        TypedOp::SetField { after, .. } => !matches!(after.name(), "pages" | "model_options"),
        _ => false,
    });
    (switched, alone)
}

/// A project of `n` pages with two texts each, the second of the option *Heating*, and an option *Page* with the second page.
fn with_heating(n: usize) -> Project {
    use openecraft_core::model::{Page, PageKind, TextItem};
    let mut prj = Project::new_default();
    let mut ids = Vec::new();
    for i in 1..=n {
        let mut pg = Page::new(prj.new_id(), &(i + 1).to_string(), "Schematic", PageKind::Schematic);
        for text in ["Stays", "Heating"] {
            pg.texts.push(TextItem { id: prj.new_id(), text: text.into(), ..Default::default() });
        }
        ids.push(pg.texts[1].id);
        prj.pages.push(pg);
    }
    for name in ["Heating", "Page"] {
        options::define(&mut prj, name, "", "").unwrap();
    }
    options::assign(&mut prj, "Heating", &ids).unwrap();
    let second = prj.pages[1].id;
    options::assign(&mut prj, "Page", &[second]).unwrap();
    prj.normalize();
    prj
}

#[test]
fn switching_an_option_with_items_on_500_pages_is_one_short_line() {
    use openecraft_core::engine::{journal::Line, ClientId, Op, Origin, Txn};
    let p = Plugins::new(Vec::<String>::new());
    let on = with_heating(500);
    let mut prj = on.clone();
    for active in [false, true] {
        let args = json!({ "name": "Heating", "active": active });
        let (ops, after) = typed_ops(&p, &prj, "set_model_option", args.clone());
        assert_eq!(switches(&ops), (vec![("Heating".to_string(), active)], true), "{ops:?}");
        let line = Line::at(1, 1, "a1b2", &Txn::new(ClientId(1), Origin::Editor, "set_model_option", 0, ops.into_iter().map(Op::Typed).collect()), 0).encode().unwrap();
        assert!(line.len() < 1000, "{} bytes: {line}", line.len());
        // The project the switch gave before it was an op.
        let mut same = prj.clone();
        options::set_active(&mut same, "Heating", active).unwrap();
        assert!(after.pages == same.pages && after.model_options == same.model_options);
        prj = step(&p, &prj, "set_model_option", args, true, &[on.pages[1].id, on.pages[500].id]);
    }
    assert!(prj.pages == on.pages);
}

/// A project with its history and its state after every step.
struct Steps {
    plugins: Plugins,
    work: Project,
    h: openecraft_core::history::History,
    states: Vec<Project>,
}

impl Steps {
    fn new(prj: Project) -> Steps {
        Steps { plugins: Plugins::new(Vec::<String>::new()), h: openecraft_core::history::History::new(&prj), states: vec![prj.clone()], work: prj }
    }

    /// Switches an option; whether the step holds nothing of its content.
    fn switch(&mut self, name: &str, active: bool) -> bool {
        let args = json!({ "name": name, "active": active });
        let command = self.plugins.command("set_model_option").unwrap();
        self.plugins.run_txn(command, &mut self.h, &mut self.work, openecraft_core::engine::Origin::Cli, true, args.as_object().unwrap()).unwrap_or_else(|e| panic!("{args}: {e}"));
        self.states.push(self.work.clone());
        let ops: Vec<TypedOp> = self.h.log().entries().last().unwrap().txn.ops.iter().filter_map(|o| if let openecraft_core::engine::Op::Typed(t) = o { Some(t.clone()) } else { None }).collect();
        let (switched, alone) = switches(&ops);
        assert_eq!(switched, [(name.to_string(), active)], "{ops:?}");
        alone
    }

    fn edit(&mut self, f: impl FnOnce(&mut Project)) {
        let before = self.work.clone();
        f(&mut self.work);
        let ops = openecraft_core::engine::diff(&before, &self.work).into_iter().map(openecraft_core::engine::Op::Typed).collect();
        assert!(self.h.track_ops(&self.work, ops, "edit"));
        self.states.push(self.work.clone());
    }
}

#[test]
fn switched_options_are_undone_exactly_whatever_was_edited_around_their_content() {
    use openecraft_core::model::{Page, PageKind};
    let mut start = with_heating(4);
    let third = start.pages[2].id;
    options::define(&mut start, "Other page", "", "").unwrap();
    options::assign(&mut start, "Other page", &[third]).unwrap();
    start.normalize();
    let mut s = Steps::new(start);
    // Two pages, switched back in the order they went; the options are set in between.
    assert!(s.switch("Page", false) && s.switch("Other page", false));
    s.edit(|p| options::define(p, "Late", "", "").unwrap());
    assert!(s.switch("Page", true) && s.switch("Page", false) && s.switch("Other page", true) && s.switch("Heating", false));
    // The text before a switched-off one is deleted, a page comes between those there.
    s.edit(|p| p.pages.last_mut().unwrap().texts.clear());
    assert_eq!(s.work.pages.last().unwrap().switched_off_items()[0].index, 1, "a place that is not there now");
    s.edit(|p| {
        let id = p.new_id();
        p.pages.insert(1, Page::new(id, "1a", "Schematic", PageKind::Schematic));
    });
    s.edit(|p| options::define(p, "Later", "", "").unwrap());
    // The first switch after it sets these places too, the next ones are the option alone again.
    assert!(!s.switch("Heating", true) && s.switch("Heating", false) && s.switch("Heating", true));
    assert!(!s.switch("Page", true) && s.switch("Page", false) && s.switch("Page", true));
    let Steps { mut work, mut h, states, .. } = s;
    for _ in 0..2 {
        for (i, state) in states.iter().enumerate().rev().skip(1) {
            assert!(h.undo(&mut work).is_none(), "undo to {i}");
            assert!(work == *state, "undo to {i}");
        }
        for (i, state) in states.iter().enumerate().skip(1) {
            assert!(h.redo(&mut work).is_none(), "redo to {i}");
            assert!(work == *state, "redo to {i}");
        }
    }
}

#[test]
fn a_switch_that_changes_nothing_is_no_step_and_one_that_cannot_be_is_refused() {
    let p = Plugins::new(Vec::<String>::new());
    let prj = with_heating(3);
    let (r, work, steps) = attempt(&p, &prj, "set_model_option", json!({ "name": "Heating", "active": true }));
    assert_eq!((r.unwrap()["moved"].as_u64(), work == prj, steps), (Some(0), true, 0));
    refused(&p, &prj, "set_model_option", json!({ "name": "None", "active": false }));
    let mut all = prj.clone();
    let ids: Vec<u64> = all.pages.iter().map(|pg| pg.id).collect();
    options::assign(&mut all, "Page", &ids).unwrap();
    refused(&p, &all, "set_model_option", json!({ "name": "Page", "active": false }));
}

#[test]
fn devices_follow_a_structure_box_that_is_switched_off_and_on_again() {
    use openecraft_core::geom::p;
    use openecraft_core::model::{structure::StructureBox, Page, PageKind, SymbolInst};
    let p2 = Plugins::new(Vec::<String>::new());
    let mut prj = Project::new_default();
    let mut pg = Page::new(prj.new_id(), "2", "Schematic", PageKind::Schematic);
    let (stays, goes, area) = (prj.new_id(), prj.new_id(), prj.new_id());
    let motor = |id, tag: &str, x| SymbolInst { id, sym: "motor3_6".into(), tag: tag.into(), pos: p(x, 100.0), ..Default::default() };
    pg.symbols = vec![motor(stays, "+CAB-M1", 60.0), motor(goes, "+CAB-M2", 120.0)];
    pg.structure_boxes = vec![StructureBox { id: area, a: p(10.0, 10.0), b: p(210.0, 210.0), structure: openecraft_core::structure::Dt::parse("+CAB"), ..Default::default() }];
    prj.pages.push(pg);
    options::define(&mut prj, "Cabinet", "", "").unwrap();
    options::assign(&mut prj, "Cabinet", &[area, goes]).unwrap();
    prj.normalize();
    let tags = |prj: &Project| prj.pages[1].symbols.iter().map(|s| s.tag.clone()).collect::<Vec<_>>();
    // `step` also undoes and redoes the switch with the tags that follow it.
    let off = step(&p2, &prj, "set_model_option", json!({ "name": "Cabinet", "active": false }), true, &[]);
    assert!(off.pages[1].structure_boxes.is_empty());
    assert_eq!(tags(&off), ["-M1"], "in no box any more");
    let on = step(&p2, &off, "set_model_option", json!({ "name": "Cabinet", "active": true }), true, &[]);
    assert_eq!(tags(&on), ["+CAB-M1", "+CAB-M2"]);
    assert!(on.pages == prj.pages);
}
