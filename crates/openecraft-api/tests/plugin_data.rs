//! Roadmap 2.47, done when: an external plugin adds an operation kind and a record kind that are undone, redone,
//! journalled, merged on two branches and replayed after a takeover like built-in ones, and rejects a deletion.

use openecraft_api::external::External;
use openecraft_api::{Origin, Plugin, Plugins, Text};
use openecraft_core::engine::journal::Line;
use openecraft_core::engine::replay::{replay, Report};
use openecraft_core::engine::Origin as EngineOrigin;
use openecraft_core::history::History;
use openecraft_core::model::Project;
use openecraft_core::storage::{self, merge::merge_files};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;

struct Copy {
    prj: Project,
    history: History,
}

impl Copy {
    fn of(prj: &Project) -> Copy {
        Copy { prj: prj.clone(), history: History::new(prj) }
    }

    fn run(&mut self, plugins: &Plugins, name: &str, args: Value) -> Result<Value, String> {
        let command = plugins.command(name).unwrap_or_else(|| panic!("no command {name}"));
        plugins.run_txn(command, &mut self.history, &mut self.prj, EngineOrigin::Cli, false, args.as_object().unwrap()).map(|(v, _)| v)
    }

    /// The labels and limits of the points.
    fn points(&self) -> Vec<(String, Option<f64>)> {
        self.prj.records.values().map(|r| (r.fields["label"].as_str().unwrap().to_string(), r.fields.get("limit").and_then(Value::as_f64))).collect()
    }

    /// The steps as the journal keeps them.
    fn lines(&self) -> Vec<String> {
        self.history.log().entries().iter().enumerate().map(|(i, e)| Line::at(i as u64 + 1, 1, "a1b2", &e.txn, 0).encode().unwrap()).collect()
    }
}

fn whole_life(plugin: &dyn Plugin) {
    let mut plugins = Plugins::new([] as [&str; 0]);
    plugins.add(plugin, Origin::External("measuring_points".into())).unwrap();
    let start = openecraft_core::sample::demo_project();
    let page = start.pages[0].name.clone();
    let mut a = Copy::of(&start);

    // Done, undone and redone, without the plugin.
    a.run(&plugins, "add_measuring_point", json!({ "page": page, "limit": 5 })).unwrap();
    assert_eq!(a.points(), [("MP1".to_string(), Some(5.0))]);
    let none = Plugins::new([] as [&str; 0]);
    assert!(none.command("add_measuring_point").is_none());
    assert_eq!(a.history.undo(&mut a.prj), None);
    assert!(a.prj.records.is_empty());
    assert_eq!(a.history.redo(&mut a.prj), None);
    assert_eq!(a.points().len(), 1);

    // Journalled with its kind, and replayed over the project as it was.
    let line: Line = serde_json::from_str(&a.lines()[0]).unwrap();
    assert_eq!(line.operation.as_ref().map(|o| o.kind.as_str()), Some("measuring_points.add_measuring_point"));
    let (mut taken_over, mut report) = (start.clone(), Report::default());
    replay(&mut taken_over, &line, &mut report);
    assert_eq!((&taken_over.records, &taken_over.record_kinds), (&a.prj.records, &a.prj.record_kinds));

    // Two branches raise the limit of the point and each adds a tag: the rules of the kind merge both.
    let id = *a.prj.records.keys().next().unwrap();
    let (mut ours, mut theirs) = (Copy::of(&a.prj), Copy::of(&a.prj));
    ours.run(&plugins, "set_record", json!({ "id": id, "fields": { "limit": 7, "tags": ["left"] } })).unwrap();
    theirs.run(&plugins, "set_record", json!({ "id": id, "fields": { "limit": 9, "tags": ["right"] } })).unwrap();
    let files = |c: &Copy| storage::split(&c.prj).unwrap();
    let (merged, conflicts) = merge_files(&files(&a), &files(&ours), &files(&theirs));
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let merged = storage::join(&merged).unwrap().0;
    assert_eq!((&merged.records[&id].fields["limit"], &merged.records[&id].fields["tags"]), (&json!(9), &json!(["left", "right"])));

    // The page of the point stays while the plugin is there.
    let e = a.run(&plugins, "delete_page", json!({ "page": page })).unwrap_err();
    assert!(e.contains("MP1"), "{e}");
    assert_eq!(a.prj.pages.len(), start.pages.len());
}

/// What `examples/plugins/measuring_points/main.py` answers.
fn answer(request: &Value) -> Value {
    let points = || request["project"]["records"].as_object().into_iter().flatten().map(|(_, r)| &r["fields"]);
    match request["method"].as_str().unwrap() {
        "describe" => json!({
            "record_kinds": [{ "name": "point", "title": "Measuring point", "version": 1, "fields": {
                "label": {}, "page": { "type": "object" }, "limit": { "type": "number", "merge": "max" }, "tags": { "type": "list", "merge": "union" } } }],
            "operations": [{ "name": "add_measuring_point", "params": [{ "name": "page", "kind": "str", "help": "" }, { "name": "limit", "kind": "num", "required": false, "help": "" }], "changes": ["point"] }],
            "before_removal": [{ "name": "page_with_points", "kinds": ["page"] }]
        }),
        "apply" => {
            let page = request["project"]["pages"].as_array().unwrap().iter().find(|p| p["name"] == request["params"]["page"]).unwrap();
            let label = format!("MP{}", points().count() + 1);
            json!({ "records": [{ "kind": "point", "fields": { "label": label, "page": page["id"], "limit": request["params"]["limit"] } }] })
        }
        "before_removal" => {
            let gone = request["removed"]["page"].as_array().unwrap();
            points().find(|p| gone.contains(&p["page"])).map_or(json!({}), |p| json!({ "refuse": format!("the page has {}", p["label"]) }))
        }
        other => panic!("{other}"),
    }
}

#[test]
fn data_and_operations_of_an_external_plugin_live_like_built_in_ones() {
    let info = openecraft_api::Info { id: "measuring_points".into(), name: Text::Borrowed("Measuring points"), version: "1".into(), description: Text::Borrowed("") };
    whole_life(&External::new(info, Arc::new(|request: &Value| Ok(answer(request)))));
}

/// The same with the program of the example, where Python is installed.
#[test]
fn the_example_plugin_does_the_same() {
    let python = ["python3", "python"].iter().any(|p| std::process::Command::new(p).args(["-c", "print(1)"]).output().is_ok_and(|o| o.status.success()));
    if !python {
        eprintln!("skipped: no Python");
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins/measuring_points");
    whole_life(&External::open(&dir, openecraft_api::trust::may_change()).unwrap());
}
