use crate::builtin::testing::*;
use openecraft_core::model::workflow_bundle::WorkflowBundle;
use openecraft_core::model::Project;
use serde_json::{json, Value};

#[test]
fn a_bundle_sets_its_schemes_in_one_step_and_is_kept_as_a_library_item() {
    let mut s = new_session();
    run(&mut s, "define_check_scheme", json!({ "name": "Handover" })).unwrap();
    run(&mut s, "set_comparison_scheme", json!({ "name": "By tag" })).unwrap();
    let refused = run(&mut s, "set_workflow_bundle", json!({ "name": "Supplier", "schemes": { "check_scheme": "Gone" } })).unwrap_err();
    assert!(refused.contains("Gone"), "{refused}");
    assert!(run(&mut s, "set_workflow_bundle", json!({ "name": "Supplier", "schemes": { "symbol": "Gone" } })).is_err());
    let schemes = json!({ "check_scheme": "Handover", "comparison_scheme": "By tag", "import_scheme": null });
    let set = run(&mut s, "set_workflow_bundle", json!({ "name": "Supplier", "description": "To the supplier", "schemes": schemes })).unwrap();
    let b = &set["bundles"][0];
    assert_eq!((&b["name"], &b["standard"], &b["schemes"]["check_scheme"]["name"]), (&json!("Supplier"), &json!("general"), &json!("Handover")));
    assert!(b["schemes"].get("import_scheme").is_none(), "{b}");
    let before = s.project().unwrap().clone();
    let used = run(&mut s, "use_workflow_bundle", json!({ "name": "Supplier" })).unwrap();
    assert_eq!((&used["used"]["check_scheme"], &used["used"]["comparison_scheme"], &used["used"]["revision_style"]), (&json!("Handover"), &json!("By tag"), &json!("")));
    // The description alone changes, the schemes stay.
    let set = run(&mut s, "set_workflow_bundle", json!({ "name": "Supplier", "description": "" })).unwrap();
    assert_eq!(set["bundles"][0]["schemes"].as_object().unwrap().len(), 2);
    // A scheme removed is no longer used.
    let mut removed = s.project().unwrap().clone();
    removed.scheme_bundles.import = removed.library_id("import_scheme", "ERP");
    removed.integration.import_schemes.push(serde_json::from_value(json!({ "name": "ERP" })).unwrap());
    openecraft_core::interchange::remove_scheme(&mut removed, "ERP").unwrap();
    assert!(removed.scheme_bundles.import.is_empty());
    // A scheme gone: nothing changes, and the bundle says which.
    run(&mut s, "set_comparison_scheme", json!({ "name": "By tag", "remove": true })).unwrap();
    assert!(s.project().unwrap().scheme_bundles.comparison.is_empty());
    let refused = run(&mut s, "use_workflow_bundle", json!({ "name": "Supplier" })).unwrap_err();
    assert!(refused.contains("By tag"), "{refused}");
    let listed = run(&mut s, "list_workflow_bundles", json!({})).unwrap();
    assert_eq!(listed["bundles"][0]["schemes"]["comparison_scheme"]["missing"], json!(true));
    run(&mut s, "set_workflow_bundle", json!({ "name": "Supplier", "remove": true })).unwrap();
    assert!(s.project().unwrap().scheme_bundles.bundles.is_empty() && !before.scheme_bundles.bundles.is_empty());
    assert!(run(&mut s, "use_workflow_bundle", json!({ "name": "Supplier" })).is_err());
}

/// The comparison scheme in use is for other projects: states of the same project pair by their ids, and so does any when asked.
#[test]
fn another_project_is_compared_by_the_scheme_in_use() {
    let mut s = new_session();
    run(&mut s, "set_comparison_scheme", json!({ "name": "By tag" })).unwrap();
    run(&mut s, "set_workflow_bundle", json!({ "name": "Supplier", "schemes": { "comparison_scheme": "By tag" } })).unwrap();
    s.project_mut().unwrap().info.id = "own".into();
    let other = |prj: &Project, id: &str| {
        let mut p = prj.clone();
        p.info.id = id.into();
        serde_json::from_str::<Value>(&p.to_json()).unwrap()
    };
    let (foreign, own) = (other(s.project().unwrap(), "another"), other(s.project().unwrap(), "own"));
    let by_scheme = |s: &mut Session, args: Value| run(s, "compare_projects", args).unwrap().get("paired").is_some();
    assert!(!by_scheme(&mut s, json!({ "other": foreign })));
    run(&mut s, "use_workflow_bundle", json!({ "name": "Supplier" })).unwrap();
    assert!(by_scheme(&mut s, json!({ "other": foreign })));
    assert!(!by_scheme(&mut s, json!({ "other": foreign, "scheme": "" })));
    assert!(!by_scheme(&mut s, json!({ "other": own })));
}

/// A project with a check scheme, a revision style and a bundle that names both.
fn bundled(prj: &mut Project) {
    prj.check_settings.schemes.push(openecraft_core::model::checks::CheckScheme { id: "c1".into(), name: "Handover".into(), ..Default::default() });
    prj.revision_marking.styles.push(openecraft_core::model::revision_style::RevisionStyle { name: "Red".into(), ..Default::default() });
    let schemes = [("check_scheme", "Handover"), ("revision_style", "Red")].map(|(kind, name)| (kind.to_string(), prj.scheme_named(kind, name).unwrap()));
    prj.scheme_bundles.bundles.push(WorkflowBundle { name: "Supplier".into(), schemes: schemes.into(), ..Default::default() });
    prj.normalize();
}

/// `step` checks that it is one typed step whose undo gives the project before.
#[test]
fn the_commands_make_one_step_each_that_undoes_every_scheme() {
    use crate::builtin::step_testing::{setup, step};
    let (p, mut prj) = setup();
    bundled(&mut prj);
    let used = step(&p, &prj, "use_workflow_bundle", json!({ "name": "Supplier" }), true, &[]);
    assert_eq!((used.scheme_in_use("check_scheme").as_deref(), used.scheme_in_use("revision_style").as_deref()), (Some("Handover"), Some("Red")));
    let changed = step(&p, &used, "set_workflow_bundle", json!({ "name": "Supplier", "schemes": { "check_scheme": "Handover" } }), true, &[]);
    step(&p, &changed, "set_workflow_bundle", json!({ "name": "Supplier", "remove": true }), true, &[]);
}

/// Where programs only suggest check settings, a bundle is suggested too, and a person confirms it in one step; who may
/// not release does not get the marking of revisions changed that way either.
#[test]
fn a_program_suggests_a_bundle_and_who_confirms_it_needs_the_right_for_its_revision_style() {
    use openecraft_core::collab::{ProjectRole, Rights};
    use openecraft_core::engine::Origin;
    use openecraft_core::history::History;
    use openecraft_core::model::checks::AgentPolicy;
    let mut p = crate::Plugins::new(Vec::<String>::new());
    let mut prj = openecraft_core::sample::demo_project();
    bundled(&mut prj);
    prj.check_settings.agents = AgentPolicy::None;
    let mut h = History::new(&prj);
    let run = |p: &crate::Plugins, h: &mut History, prj: &mut Project, origin: Origin, name: &str, a: Value| p.run_txn(p.command(name).unwrap(), h, prj, origin, false, a.as_object().unwrap()).map(|(v, _)| v);
    let bundle = json!({ "name": "Supplier" });
    let refused = run(&p, &mut h, &mut prj, Origin::Mcp, "use_workflow_bundle", bundle.clone()).unwrap_err();
    assert_eq!(crate::kind_of(&refused), crate::ErrorKind::Refused, "{refused}");
    run(&p, &mut h, &mut prj, Origin::Mcp, "suggest_check_change", json!({ "command": "use_workflow_bundle", "args": bundle })).unwrap();
    assert_eq!(prj.scheme_in_use("check_scheme"), None);
    let confirm = json!({ "id": prj.check_settings.suggestions[0].id, "confirm": true, "user": "Kim" });
    let before = prj.clone();
    p.set_rights(Rights::of_role(ProjectRole::Editor));
    let refused = run(&p, &mut h, &mut prj, Origin::Editor, "decide_check_suggestion", confirm.clone()).unwrap_err();
    assert!(crate::kind_of(&refused) == crate::ErrorKind::Refused && prj == before, "{refused}");
    assert!(p.allowed(p.command("use_workflow_bundle").unwrap()).is_err());
    p.set_rights(Rights::of_role(ProjectRole::Manager));
    let steps = h.undo_steps();
    run(&p, &mut h, &mut prj, Origin::Editor, "decide_check_suggestion", confirm).unwrap();
    assert_eq!((prj.scheme_in_use("check_scheme").as_deref(), prj.scheme_in_use("revision_style").as_deref()), (Some("Handover"), Some("Red")));
    assert!(prj.check_settings.suggestions.is_empty() && h.undo_steps() == steps + 1);
}
