use super::*;
use openecraft_core::engine::Origin;
use openecraft_core::history::History;
use openecraft_core::model::Project;
use serde_json::json;

fn script(def: Value) -> Script {
    serde_json::from_value(def).unwrap()
}

/// Describes every page but the first as `<prefix> <name>`, then writes a text with the number of pages described.
fn describe() -> Value {
    json!({
        "name": "describe",
        "help": "Describes the pages",
        "params": [{ "name": "prefix", "kind": "str", "help": "" }, { "name": "from", "kind": "int", "required": false, "help": "", "default": 2 }],
        "steps": [
            { "command": "list_pages", "result": "all" },
            { "command": "set_page", "for_each": "all", "as": "page", "if": "page.name != all[1].name and from > 0", "args": { "page": { "=": "page.name" }, "description": { "=": "prefix & \" \" & page.name" } }, "result": "done" },
            { "command": "add_text", "args": { "page": { "=": "all[1].name" }, "x": 20, "y": { "=": "10 + from" }, "text": { "=": "\"Pages: \" & count(done)" } } }
        ]
    })
}

fn setup(def: Value) -> (Plugins, Project, History) {
    let mut prj = Project::new_default();
    let first = prj.pages[0].clone();
    for (i, name) in ["11", "12"].into_iter().enumerate() {
        let mut page = first.clone();
        (page.id, page.name) = (5000 + i as u64, name.into());
        prj.pages.push(page);
    }
    prj.next_id = 6000;
    prj.scripts.push(script(def));
    prj.normalize();
    let history = History::new(&prj);
    (Plugins::new(Vec::<String>::new()), prj, history)
}

fn call(p: &Plugins, prj: &mut Project, h: &mut History, name: &str, args: Value) -> Result<Value, String> {
    let command = p.command_of(prj, name).unwrap();
    p.run_txn(&command, h, prj, Origin::Cli, true, args.as_object().unwrap()).map(|(v, _)| v)
}

#[test]
fn a_script_runs_its_steps_as_one_undo_step() {
    let (p, mut prj, mut h) = setup(describe());
    let before = prj.clone();
    let answer = call(&p, &mut prj, &mut h, "script_describe", json!({ "prefix": "Sheet" })).unwrap();
    assert_eq!(answer["runs"], 4);
    assert_eq!(answer["results"]["done"].as_array().unwrap().len(), 2, "the condition left out the first page");
    let described: Vec<_> = prj.pages.iter().map(|pg| pg.description.as_str()).collect();
    assert_eq!(described[1..], ["Sheet 11", "Sheet 12"]);
    let text = prj.pages[0].texts.last().unwrap();
    assert_eq!((text.text.as_str(), text.pos.y), ("Pages: 2", 12.0), "the default of a parameter counts");
    assert_eq!(h.next_undo().unwrap().command, "script_describe");
    h.undo(&mut prj);
    assert_eq!(prj.pages, before.pages);
    assert!(h.next_undo().is_none(), "one step");
}

#[test]
fn a_failing_step_takes_the_script_back() {
    let mut def = describe();
    def["steps"][2]["args"]["page"] = json!("no such page");
    let (p, mut prj, mut h) = setup(def);
    let before = prj.clone();
    let e = call(&p, &mut prj, &mut h, "script_describe", json!({ "prefix": "Sheet" })).unwrap_err();
    assert!(e.contains("Step 2 of the script (add_text) failed"), "{e}");
    assert!(prj == before && h.next_undo().is_none());
    // Its own parameters are checked before anything runs.
    assert!(call(&p, &mut prj, &mut h, "script_describe", json!({})).unwrap_err().contains("prefix"));
}

#[test]
fn a_script_is_a_step_of_a_batch_and_of_its_dry_run() {
    let (p, prj, _) = setup(describe());
    let steps = [json!({ "command": "script_describe", "args": { "prefix": "Sheet" } })];
    assert!(p.batch(&steps).is_err(), "only a batch of the project knows its scripts");
    let batch = p.batch_of(Some(&prj), &steps).unwrap();
    let before = prj.clone();
    let dry = crate::output::preview_batch(&p, &prj, &batch, Origin::Cli, true).unwrap();
    assert!(prj == before && dry["op_count"].as_u64().unwrap() >= 3, "{dry}");
}

#[test]
fn a_script_that_only_reads_is_a_reading_command() {
    let (p, mut prj, mut h) = setup(json!({ "name": "names", "steps": [{ "command": "list_pages", "result": "pages" }] }));
    let command = p.command_of(&prj, "script_names").unwrap();
    assert_eq!(command.effect, crate::Effect::Read);
    assert_eq!(p.run_read(&command, &prj, &Map::new()).unwrap()["results"]["pages"].as_array().unwrap().len(), 3);
    call(&p, &mut prj, &mut h, "script_names", json!({})).unwrap();
    assert!(h.next_undo().is_none());
    // Without its plugin there are no scripts.
    let mut p = p;
    p.set_enabled(crate::builtin::scripts::ID, false);
    assert!(p.command_of(&prj, "script_names").is_none());
}

#[test]
fn the_guard_of_the_front_end_sees_every_command_with_its_arguments() {
    let (mut p, mut prj, mut h) = setup(describe());
    let before = prj.clone();
    p.step_guard = Some(std::sync::Arc::new(|_, command, args| if command.name == "set_page" && args["page"] == "12" { Err("not page 12".into()) } else { Ok(()) }));
    let e = call(&p, &mut prj, &mut h, "script_describe", json!({ "prefix": "Sheet" })).unwrap_err();
    assert!(e.ends_with("not page 12") && prj == before, "{e}");
}

#[test]
fn a_script_calls_only_what_its_caller_may_call() {
    use openecraft_core::collab::Rights;
    let step = json!({ "command": "set_library_master", "args": { "folder": "//share/library" } });
    let (mut p, mut prj, mut h) = setup(json!({ "name": "master", "steps": [{ "command": "set_page", "args": { "page": "11", "description": "x" } }, step] }));
    // Who may edit, but not the library.
    p.set_rights(Rights { project: None, functions: Some(Default::default()) });
    let before = prj.clone();
    let e = call(&p, &mut prj, &mut h, "script_master", json!({})).unwrap_err();
    assert_eq!(kind_of(&e), ErrorKind::Refused, "{e}");
    assert!(e.contains("Step 1") && prj == before);
    p.set_rights(Rights::default());
    call(&p, &mut prj, &mut h, "script_master", json!({})).unwrap();
}

#[test]
fn what_cannot_run_is_refused_with_its_step() {
    let p = Plugins::new(Vec::<String>::new());
    let refused = |change: &dyn Fn(&mut Value)| {
        let mut def = describe();
        change(&mut def);
        validate(&script(def), &|name| p.command(name).map(|c| c.params.clone())).err().unwrap_or_default()
    };
    assert_eq!(refused(&|_| ()), "");
    for (change, says) in [
        (&(|d: &mut Value| d["name"] = json!("Not Snake")) as &dyn Fn(&mut Value), "snake_case"),
        (&|d| d["name"] = json!("a".repeat(MAX_NAME + 1)), "57"),
        (&|d| d["steps"] = json!([]), "no steps"),
        (&|d| d["steps"][0]["command"] = json!("no_such"), "Step 0"),
        (&|d| d["steps"][0]["command"] = json!("machine_translate"), "Step 0"),
        (&|d| d["steps"][0] = json!({ "command": "run_translation", "args": { "translator": "deepl" } }), "Step 0"),
        (&|d| d["steps"][0]["command"] = json!("script_describe"), "Step 0"),
        (&|d| d["steps"][1]["args"]["page"] = json!(7), "Step 1"),
        (&|d| d["steps"][1]["args"] = json!({ "description": "x" }), "page"),
        (&|d| d["steps"][1]["args"]["colour"] = json!({ "=": "prefix" }), "colour"),
        (&|d| d["steps"][1]["args"]["description"] = json!({ "=": "prefix &" }), "Step 1"),
        (&|d| d["steps"][1]["args"]["description"] = json!({ "=": "later" }), "later"),
        (&|d| d["steps"][0]["if"] = json!("done"), "done"),
        (&|d| d["steps"][1]["for_each"] = json!("1 + 1"), "for_each"),
        (&|d| d["steps"][1]["as"] = json!("prefix"), "prefix"),
        (&|d| d["steps"][1]["result"] = json!("all"), "all"),
        (&|d| d["params"][1]["default"] = json!("two"), "from"),
    ] {
        let e = refused(change);
        assert!(e.contains(says), "{says}: {e}");
    }
}

#[test]
fn a_run_without_end_is_stopped() {
    let list: Vec<usize> = (0..=MAX_RUNS).collect();
    let (p, mut prj, _) = setup(json!({
        "name": "many", "params": [{ "name": "list", "kind": "list", "help": "" }],
        "steps": [{ "command": "list_page_types", "for_each": "list" }]
    }));
    prj.pages.truncate(1);
    let mut h = History::new(&prj);
    let e = call(&p, &mut prj, &mut h, "script_many", json!({ "list": list })).unwrap_err();
    assert!(e.contains("10000"), "{e}");
}

#[test]
fn the_elements_a_condition_leaves_out_count_too() {
    let list: Vec<usize> = (0..=MAX_ELEMENTS).collect();
    let (p, mut prj, mut h) = setup(json!({
        "name": "none", "params": [{ "name": "list", "kind": "list", "help": "" }],
        "steps": [{ "command": "list_page_types", "for_each": "list", "if": "item < 0" }]
    }));
    let e = call(&p, &mut prj, &mut h, "script_none", json!({ "list": list })).unwrap_err();
    assert!(e.contains("100000"), "{e}");
    assert_eq!(call(&p, &mut prj, &mut h, "script_none", json!({ "list": [1, 2] })).unwrap()["runs"], 0);
}

#[test]
fn the_answers_a_script_keeps_are_limited() {
    let (half, mut kept) = (json!("x".repeat(MAX_KEPT / 2)), 0);
    keep(&half, &mut kept).unwrap();
    assert!(keep(&half, &mut kept).unwrap_err().contains("32 MB"));
}

#[test]
fn a_script_changed_since_it_was_chosen_does_not_run() {
    let (p, mut prj, mut h) = setup(json!({ "name": "note", "steps": [{ "command": "set_page", "args": { "page": "11", "description": "old" } }] }));
    let new = json!({ "name": "note", "steps": [{ "command": "set_page", "args": { "page": "11", "description": "new" } }] });
    let steps = [json!({ "command": "define_script", "args": { "definition": new } }), json!({ "command": "script_note" })];
    let batch = p.batch_of(Some(&prj), &steps).unwrap();
    let before = prj.clone();
    let e = p.run_batch(&batch, &mut h, &mut prj, Origin::Cli, true, false).unwrap_err();
    assert!(e.contains("The script note was changed meanwhile"), "{e}");
    assert!(prj == before, "neither the old nor the new one runs");
    let steps = [json!({ "command": "delete_script", "args": { "name": "note" } }), json!({ "command": "script_note" })];
    let batch = p.batch_of(Some(&prj), &steps).unwrap();
    let e = p.run_batch(&batch, &mut h, &mut prj, Origin::Cli, true, false).unwrap_err();
    assert!(e.contains("Step 1 of the batch") && kind_of(&e) == ErrorKind::NotFound, "{e}");
    assert!(prj == before);
}

#[test]
fn a_script_in_a_batch_is_one_undo_step_in_the_shortest_history() {
    let set = |page: &str, text: &str| json!({ "command": "set_page", "args": { "page": page, "description": text } });
    let (p, mut prj, mut h) = setup(json!({ "name": "both", "steps": [set("11", "s1"), set("12", "s2"), set("12", "s3")] }));
    h.set_limit(1);
    let first = prj.pages[0].name.clone();
    let before = prj.clone();
    let mut steps = vec![set(&first, "a"), json!({ "command": "script_both" })];
    let batch = p.batch_of(Some(&prj), &steps).unwrap();
    p.run_batch(&batch, &mut h, &mut prj, Origin::Cli, true, false).unwrap();
    assert!(prj.pages[0].description == "a" && prj.pages[2].description == "s3");
    h.undo(&mut prj);
    assert_eq!(prj.pages, before.pages, "undo takes the whole batch back");
    assert!(h.next_undo().is_none());
    // So does a step that fails after the script.
    steps.push(set("no such page", "x"));
    let batch = p.batch_of(Some(&prj), &steps).unwrap();
    p.run_batch(&batch, &mut h, &mut prj, Origin::Cli, true, false).unwrap_err();
    assert_eq!(prj.pages, before.pages);
}

#[test]
fn a_filter_and_an_object_as_a_value_are_refused() {
    let with = |e: &str| json!({ "name": "pick", "params": [{ "name": "name", "kind": "str", "help": "" }, { "name": "yes", "kind": "bool", "help": "", "default": true }],
        "steps": [{ "command": "list_pages", "result": "all" }, { "command": "set_page", "args": { "page": "11", "description": { "=": e } } }] });
    let p = Plugins::new(Vec::<String>::new());
    let find = |n: &str| p.command(n).map(|c| c.params.clone());
    for e in ["all[name = \"12\"].name", "filter(all, name = \"12\")"] {
        let e = validate(&script(with(e)), &find).unwrap_err();
        assert!(e.contains("by its position"), "{e}");
    }
    // What only shows when it runs. The default of `yes` lets the call leave it out.
    for e in ["all[yes].name", "first(all)"] {
        let (p, mut prj, mut h) = setup(with(e));
        let e = call(&p, &mut prj, &mut h, "script_pick", json!({ "name": "12" })).unwrap_err();
        assert!(e.contains("by its position"), "{e}");
    }
    let (p, mut prj, mut h) = setup(with("\"\" & count(all)"));
    call(&p, &mut prj, &mut h, "script_pick", json!({ "name": "12" })).unwrap();
    assert_eq!(prj.pages[1].description, prj.pages.len().to_string());
}

/// What a front end does after a change: tells the handlers and runs what they answer, until none does.
fn follow(p: &Plugins, prj: &mut Project, h: &mut History, mut told: crate::Told) -> Vec<String> {
    let mut errors = Vec::new();
    loop {
        let heard = p.project_changed(prj, h, told);
        told = crate::Told::at(h);
        errors.extend(heard.errors);
        if heard.answers.is_empty() {
            return errors;
        }
        for answer in heard.answers {
            let Some(batch) = p.answered(&answer, h, prj).unwrap() else { continue };
            h.cause = Some(answer.cause.clone());
            for (command, args) in &batch {
                errors.extend(p.run_txn(command, h, prj, Origin::Plugin, true, args).err());
            }
            h.cause = None;
        }
    }
}

/// Marks every symbol placed with a text beside it, once per symbol.
fn marking() -> Value {
    json!({
        "name": "mark", "on": { "kinds": ["created"], "objects": ["symbol"] },
        "params": [{ "name": "created", "kind": "ids", "required": true, "help": "" }],
        "steps": [{ "command": "set_page", "for_each": "created", "args": { "page": "11", "description": { "=": "\"Symbol \" & item" } } }]
    })
}

fn place(p: &Plugins, prj: &mut Project, h: &mut History) -> u64 {
    // Beside the ones placed before.
    let x = 40 + 20 * prj.pages.iter().find(|pg| pg.name == "11").unwrap().symbols.iter().filter(|s| s.sym == "coil" && s.pos.y == 40.0).count();
    let args = json!({ "page": "11", "symbol": "coil", "x": x, "y": 40 });
    p.run_txn(p.command("place_symbol").unwrap(), h, prj, Origin::Cli, true, args.as_object().unwrap()).unwrap().0["id"].as_u64().unwrap()
}

#[test]
fn a_script_runs_after_the_changes_it_names_with_their_ids() {
    let (mut p, mut prj, mut h) = setup(marking());
    p.allow_triggers(&["mark"]);
    let told = crate::Told::at(&h);
    let id = place(&p, &mut prj, &mut h);
    assert_eq!(follow(&p, &mut prj, &mut h, told), Vec::<String>::new());
    assert_eq!(prj.pages[1].description, format!("Symbol {id}"));
    let last = h.log().entries().last().unwrap().txn.clone();
    assert_eq!((last.origin, last.command.as_str(), last.cause.unwrap().plugin.as_str()), (Origin::Plugin, "set_page", "script_mark"));
    // Its step undoes alone, and the undo runs nothing.
    let told = crate::Told::at(&h);
    h.undo(&mut prj);
    let steps = h.log().entries().len();
    assert!(follow(&p, &mut prj, &mut h, told).is_empty() && !prj.pages[1].description.starts_with("Symbol"));
    assert_eq!(h.log().entries().len(), steps);
    // Another change is none of its own.
    let told = crate::Told::at(&h);
    let args = json!({ "page": "12", "description": "By hand" });
    p.run_txn(p.command("set_page").unwrap(), &mut h, &mut prj, Origin::Cli, true, args.as_object().unwrap()).unwrap();
    assert!(follow(&p, &mut prj, &mut h, told).is_empty() && !prj.pages[1].description.starts_with("Symbol"));
}

/// A script comes with the project: opening one from someone else and editing it must not run what it holds.
#[test]
fn a_script_runs_by_itself_only_where_the_user_allows_it() {
    let (mut p, mut prj, mut h) = setup(marking());
    let told = crate::Told::at(&h);
    place(&p, &mut prj, &mut h);
    let errors = follow(&p, &mut prj, &mut h, told);
    assert!(errors.len() == 1 && errors[0].contains("mark") && errors[0].contains("OPENECRAFT_SCRIPT_TRIGGERS"), "{errors:?}");
    assert!(!prj.pages[1].description.starts_with("Symbol"));
    let told = crate::Told::at(&h);
    place(&p, &mut prj, &mut h);
    assert!(follow(&p, &mut prj, &mut h, told).is_empty(), "told once");
    p.allow_triggers(&["another"]);
    let told = crate::Told::at(&h);
    place(&p, &mut prj, &mut h);
    follow(&p, &mut prj, &mut h, told);
    assert!(!prj.pages[1].description.starts_with("Symbol"));
    // Called by its name it runs without that, and not once more after its own change.
    p.allow_triggers(&["*"]);
    let mut all = script(marking());
    all.on = Some(Default::default());
    prj.scripts[0] = all;
    let mut h = History::new(&prj);
    let told = crate::Told::at(&h);
    call(&p, &mut prj, &mut h, "script_mark", json!({ "created": [7] })).unwrap();
    assert!(follow(&p, &mut prj, &mut h, told).is_empty());
    assert_eq!((prj.pages[1].description.as_str(), h.undo_steps()), ("Symbol 7", 1));
}

#[test]
fn scripts_that_set_each_other_off_are_stopped() {
    // Each run writes something new.
    let other = |name: &str| json!({ "name": name, "on": {}, "steps": [{ "command": "add_text", "args": { "page": "11", "text": "Again", "x": 40, "y": 40 } }] });
    let (mut p, mut prj, _) = setup(other("one"));
    prj.scripts.push(script(other("two")));
    let mut h = History::new(&prj);
    p.allow_triggers(&["*"]);
    let told = crate::Told::at(&h);
    place(&p, &mut prj, &mut h);
    let errors = follow(&p, &mut prj, &mut h, told);
    assert!(!errors.is_empty() && errors.iter().all(|e| e.contains("stopped") && e.starts_with("Script ")), "{errors:?}");
    let deepest = h.log().entries().iter().filter_map(|e| e.txn.cause.as_ref()).map(|c| c.depth).max();
    assert_eq!(deepest, Some(crate::MAX_CHAIN));
}

#[test]
fn a_trigger_is_checked_when_the_script_is_stored() {
    let (p, mut prj, mut h) = setup(describe());
    let mut define = |change: &dyn Fn(&mut Value)| {
        let mut def = marking();
        change(&mut def);
        call(&p, &mut prj, &mut h, "define_script", json!({ "definition": def }))
    };
    assert!(define(&|d| d["on"]["objects"] = json!(["symbols"])).unwrap_err().contains("symbols"));
    assert!(define(&|d| d["on"]["kinds"] = json!(["renamed"])).unwrap_err().contains("renamed"));
    let asks = |d: &mut Value| d["params"].as_array_mut().unwrap().push(json!({ "name": "prefix", "kind": "str", "required": true, "help": "" }));
    assert!(define(&asks).unwrap_err().contains("prefix"), "nobody is there to give it");
    define(&|d| {
        asks(d);
        d["params"][1]["default"] = json!("S");
    })
    .unwrap();
    // It is kept in the files as it was given; a script without a trigger has none there.
    let stored = serde_json::to_value(prj.scripts.iter().find(|s| s.name == "mark").unwrap()).unwrap();
    assert_eq!(stored["on"], marking()["on"]);
    assert!(serde_json::to_value(script(describe())).unwrap().get("on").is_none());
}
