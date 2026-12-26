use super::*;
use openecraft_core::history::History;
use serde_json::json;

fn test_plugins() -> Plugins {
    let mut plugins = Plugins::default();
    plugins.add(&openecraft_api::builtin::terminals::Terminals, openecraft_api::Origin::BuiltIn).unwrap();
    plugins
}

#[test]
fn run_code_updates_1000_terminals_as_one_undo_step_and_dry_run_reverts() {
    let plugins = test_plugins();
    let tools = crate::host::project_tools(&plugins);
    let offer = Offer::core();
    let mut prj = Project::default();
    let mut history = History::new(&prj);
    let state_before = history.state();

    let code = r#"
        oec.add_strip({ strip: "-X1" });
        for (let i = 0; i < 1000; i++) {
            oec.add_spare_terminal({ strip: "-X1" });
        }
        const strip = oec.get_strip({ strip: "-X1" });
        ({ strip: strip.strip, count: strip.terminals.length })
    "#;

    let mut allow_all = |_: &Project, _name: &str, _args: &mut Map<String, Value>| Ok(());
    let mut dry_batch = DynamicBatch::begin(&mut history, &mut prj, openecraft_core::engine::Origin::Mcp, true, false);
    let (dry_val, should_apply) = run_in_batch(code, true, &plugins, &tools, &offer, &mut dry_batch, false, &mut allow_all, &|| false).unwrap();
    assert!(!should_apply);
    dry_batch.rollback();

    assert_eq!(dry_val["dry_run"], true);
    assert_eq!(dry_val["applied"], false);
    assert!(dry_val["changes_count"].as_u64().unwrap() > 0);
    assert_eq!(history.state(), state_before, "dry_run must leave history untouched");
    assert!(!prj.strips.contains_key("-X1"), "dry_run must leave project untouched");

    let mut batch = DynamicBatch::begin(&mut history, &mut prj, openecraft_core::engine::Origin::Mcp, true, false);
    let (val, should_apply) = run_in_batch(code, false, &plugins, &tools, &offer, &mut batch, false, &mut allow_all, &|| false).unwrap();
    assert!(should_apply);
    batch.commit(output::RUN_CODE.name);

    assert_eq!(val["applied"], true);
    assert_eq!(val["calls"], 1002);
    assert_eq!(val["result"]["count"], 1000);
    assert_eq!(prj.strips["-X1"].spares, 1000);
    assert_eq!(history.undo_steps(), 1, "1000 terminal updates collapse into one undo step");
    assert_eq!(history.undo(&mut prj), None);
    assert!(!prj.strips.contains_key("-X1"));
}

#[test]
fn run_code_enforces_allowlist_read_only_and_rolls_back_on_refusal() {
    let plugins = test_plugins();
    let tools = crate::host::project_tools(&plugins);
    let mut prj = Project::default();
    let mut history = History::new(&prj);
    let state_before = history.state();

    let restricted = Offer::new(vec!["run_code".into(), "add_strip".into()]);
    let code = r#"
        oec.add_strip({ strip: "-X1" });
        oec.add_spare_terminal({ strip: "-X1" });
    "#;
    let mut allow_all = |_: &Project, _name: &str, _args: &mut Map<String, Value>| Ok(());
    let mut batch = DynamicBatch::begin(&mut history, &mut prj, openecraft_core::engine::Origin::Mcp, true, false);
    let err = run_in_batch(code, false, &plugins, &tools, &restricted, &mut batch, false, &mut allow_all, &|| false).unwrap_err();
    batch.rollback();
    assert!(err.contains("add_spare_terminal"), "unexpected error: {err}");
    assert_eq!(history.state(), state_before);
    assert!(!prj.strips.contains_key("-X1"), "prior command in same program must be rolled back");

    let mut ro_batch = DynamicBatch::begin(&mut history, &mut prj, openecraft_core::engine::Origin::Mcp, true, false);
    let err = run_in_batch(r#"oec.add_strip({ strip: "-X2" })"#, false, &plugins, &tools, &Offer::core(), &mut ro_batch, true, &mut allow_all, &|| false).unwrap_err();
    ro_batch.rollback();
    assert_eq!(openecraft_api::kind_of(&err), ErrorKind::Refused);
    assert!(!prj.strips.contains_key("-X2"));
}

#[test]
fn worker_job_runs_code_mode_for_browser_remote_jobs() {
    let input = serde_json::to_string(&json!({
        "project": Project::default(),
        "code": "oec.add_strip({ strip: '-X9' }); oec.list_strips({})",
        "dry_run": false
    }))
    .unwrap();
    let out = openecraft_jobs::remote::run(&[worker_job_kind()], "run_code", &input).unwrap();
    let parsed: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(parsed["result"]["applied"], true);
    assert!(parsed["project"].is_object());
}

#[test]
fn a_program_cannot_admit_anyone_to_a_shared_folder_or_merge_a_branch() {
    let plugins = test_plugins();
    let mut prj = Project::default();
    let mut history = History::new(&prj);
    let mut batch = DynamicBatch::begin(&mut history, &mut prj, openecraft_core::engine::Origin::Mcp, true, false);
    let mut allow_all = |_: &Project, _name: &str, _args: &mut Map<String, Value>| Ok(());
    let barred = ["share_approve", "share_deny", "share_confirm_host", "branch_merge", "branch_update"];
    let offer = Offer::new(barred.map(String::from).to_vec());
    let mut bridge = CheckedBatchBridge { plugins: &plugins, offer: &offer, batch: &mut batch, read_only: false, extra_check: &mut allow_all };
    for name in barred {
        let mut tool = crate::host::project_tools(&plugins).remove(0);
        tool.name = name.into();
        assert!(command_specs(&[tool], &offer).is_empty(), "{name} is shown to programs");
        let e = bridge.call(name, Map::new()).unwrap_err();
        assert_eq!(openecraft_api::kind_of(&e), ErrorKind::Refused, "{name}");
    }
}
