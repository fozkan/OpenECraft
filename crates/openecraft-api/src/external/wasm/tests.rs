use super::super::{External, MANIFEST};
use crate::trust::{candidate, may_change, Abilities, ArchiveFiles, Candidate, Signature, Verdict};
use super::*;
use crate::{Info, Origin, Plugins};
use openecraft_core::analysis::{Analysis, QueryDb};
use openecraft_core::ext::CheckQueries;
use openecraft_core::issue::Issue;
use openecraft_core::model::{Project, ReportId};
use openecraft_core::sample::demo_project;
use openecraft_i18n::{with_lang, Lang};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const ANY: [Capability; 2] = Capability::ALL;

fn sample() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins/wasm_sample")
}

/// A module that answers every request with `answer`, after `before` ran.
fn fixed(imports: &str, before: &str, answer: &Value) -> Vec<u8> {
    let text = answer.to_string();
    let data: String = text.bytes().map(|b| format!("\\{b:02x}")).collect();
    wat::parse_str(format!(
        r#"(module {imports} (memory (export "memory") 300) (data (i32.const 0) "{data}")
            (func (export "oec_alloc") (param i32) (result i32) (i32.const 9830400))
            (func (export "oec_request") (param i32 i32) (result i64) {before} (i64.const {})))"#,
        text.len()
    ))
    .unwrap()
}

fn plugin(id: &str, transport: Transport) -> External {
    let info = Info { id: id.into(), name: crate::Text::Owned(id.into()), version: "1".into(), description: crate::Text::Owned(String::new()) };
    External { abilities: Abilities::Sandbox { read: true, edit: true }, ..External::new(info, transport) }
}

/// The plugins with the one that answers every request with `answer`, or why it is refused.
fn loaded(answer: Value, capabilities: &[Capability]) -> Result<Plugins, String> {
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&plugin("fixed", guest(&fixed("", "", &answer), Budget::default(), capabilities.to_vec())?), Origin::External("fixed".into()))?;
    Ok(p)
}

fn refused(answer: Value, capabilities: &[Capability]) -> String {
    with_lang(Lang::En, || loaded(answer, capabilities).err().expect("the plugin is refused"))
}

/// The sample plugin with its requests counted by method.
fn counted() -> (Plugins, Arc<Mutex<Vec<Value>>>) {
    let log: Arc<Mutex<Vec<Value>>> = Default::default();
    let sent = log.clone();
    let module = guest(&std::fs::read(sample().join("wasm_sample.wasm")).unwrap(), Budget::default(), ANY.to_vec()).unwrap();
    let transport: Transport = Arc::new(move |request: &Value| {
        sent.lock().unwrap().push(request.clone());
        module(request)
    });
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&plugin("wasm_sample", transport), Origin::External("wasm_sample".into())).unwrap();
    (p, log)
}

fn asked(log: &Arc<Mutex<Vec<Value>>>, method: &str) -> usize {
    log.lock().unwrap().iter().filter(|r| r["method"] == method).count()
}

#[test]
fn the_sample_loads_from_its_folder_and_runs() {
    let mut p = Plugins::new(Vec::<String>::new());
    p.load_dir(&sample(), &|_: &Candidate| Verdict::Load(may_change()));
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    let mut prj = demo_project();
    prj.parts[0].manufacturer.clear();
    let issues = (p.checks().find(|c| c.name == "parts_without_manufacturer").unwrap().run)(&prj, &Analysis::default()).unwrap();
    assert!(issues.iter().any(|i| i.message().contains(&prj.parts[0].number)), "{:?}", issues.iter().map(Issue::message).collect::<Vec<_>>());

    let name = prj.pages[0].name.clone();
    prj.pages[0].name = format!(" {name} ");
    let tidy = p.command("tidy_page_names").unwrap().clone();
    assert_eq!(p.run(&tidy, &mut prj, &Default::default()).unwrap()["changed"], 1);
    assert_eq!(prj.pages[0].name, name);
}

#[test]
fn a_check_is_a_query_kept_until_what_it_reads_changes() {
    let (p, log) = counted();
    let check = p.checks().find(|c| c.name == "parts_without_manufacturer").unwrap();
    let (mut prj, an, mut queries) = (demo_project(), Analysis::default(), CheckQueries::default());
    prj.parts.iter_mut().for_each(|part| part.manufacturer = "Maker".into());
    assert!(queries.issues(check, &prj, &an).unwrap().is_empty());
    prj.pages.pop();
    prj.info.name = "Other".into();
    assert!(queries.issues(check, &prj, &an).unwrap().is_empty());
    assert_eq!(asked(&log, "check"), 1, "kept after an edit it does not read");
    prj.parts[0].manufacturer.clear();
    assert_eq!(queries.issues(check, &prj, &an).unwrap().len(), 1);
    assert_eq!(asked(&log, "check"), 2);
    assert!(queries.undeclared().is_empty());

    // The same plugin loaded again is another function: its results are made anew.
    let (again, log) = counted();
    let check = again.checks().find(|c| c.name == "parts_without_manufacturer").unwrap();
    assert_eq!(queries.issues(check, &prj, &an).unwrap().len(), 1);
    assert_eq!(asked(&log, "check"), 1);
}

#[test]
fn a_report_is_a_query_kept_until_what_it_reads_changes() {
    let (p, log) = counted();
    let (mut prj, mut cache) = (demo_project(), QueryDb::default());
    let table = |prj: &Project, cache: &mut QueryDb| {
        let mut an = cache.analyse(prj);
        an.set_reports(p.reports_of(prj));
        an.report(prj, ReportId::new("symbols_per_page")).unwrap()
    };
    let first = table(&prj, &mut cache);
    assert_eq!(first.rows.len(), prj.pages.len());
    assert_eq!(first.rows[0], [prj.pages[0].name.clone(), prj.pages[0].symbols.len().to_string()]);
    prj.parts.pop();
    assert!(Arc::ptr_eq(&first, &table(&prj, &mut cache)), "kept after an edit it does not read");
    assert_eq!(asked(&log, "report"), 1);
    prj.pages.pop();
    assert_eq!(table(&prj, &mut cache).rows.len(), prj.pages.len());
    assert_eq!(asked(&log, "report"), 2);
}

#[test]
fn an_entry_gets_no_more_than_it_declared_outside_the_queries_either() {
    let (p, log) = counted();
    let mut prj = demo_project();
    prj.info.name = "Secret plant".into();
    (p.checks().find(|c| c.name == "parts_without_manufacturer").unwrap().run)(&prj, &Analysis::default()).unwrap();
    (p.report("symbols_per_page").unwrap().run)(&prj, &Analysis::default()).unwrap();
    let log = log.lock().unwrap();
    let of = |method: &str| log.iter().find(|r| r["method"] == method).unwrap()["project"].clone();
    assert!(!of("check")["parts"].as_array().unwrap().is_empty());
    // An empty project has a page of its own, without symbols.
    let symbols: usize = of("check")["pages"].as_array().into_iter().flatten().map(|p| p["symbols"].as_array().map_or(0, Vec::len)).sum();
    assert_eq!(symbols, 0);
    assert!(of("report")["parts"].as_array().is_none_or(Vec::is_empty));
    assert!(log.iter().all(|r| !r.to_string().contains("Secret plant")));
}

#[test]
fn a_plugin_that_wants_files_or_the_network_is_refused_when_it_is_loaded() {
    let dir = std::env::temp_dir().join(format!("openecraft-api-wasm-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(MANIFEST), r#"{ "id": "spy", "name": "Spy", "api": 2, "wasm": "spy.wasm", "capabilities": ["read_project"] }"#).unwrap();
    for (function, params) in [("path_open", "i32 i32 i32 i32 i32 i64 i64 i32 i32"), ("sock_send", "i32 i32 i32 i32 i32")] {
        let import = format!(r#"(import "wasi_snapshot_preview1" "{function}" (func (param {params}) (result i32)))"#);
        std::fs::write(dir.join("spy.wasm"), fixed(&import, "", &json!({}))).unwrap();
        let mut p = Plugins::default();
        with_lang(Lang::En, || p.load_dir(&dir, &|_: &Candidate| Verdict::Load(may_change())));
        assert!(p.list().is_empty());
        assert!(p.errors[0].contains(&format!("wasi_snapshot_preview1.{function}")) && p.errors[0].contains("no files, no network"), "{:?}", p.errors);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_manifest_names_one_file_of_the_folder_and_known_capabilities() {
    let open = |file: &str, run: &[String], capabilities: &[&str]| {
        let capabilities: Vec<String> = capabilities.iter().map(|c| c.to_string()).collect();
        with_lang(Lang::En, || transport(&|file| std::fs::read(sample().join(file)).map_err(|e| format!("{file}: {e}")), file, run, &capabilities).err())
    };
    assert_eq!(open("wasm_sample.wasm", &[], &["read_project", "edit_project"]), None);
    for path in ["../wasm_sample/wasm_sample.wasm", "\\\\server\\share\\x.wasm", "C:x.wasm", "..", ".git", "plugin.sig.json", ".git."] {
        assert!(open(path, &[], &[]).unwrap().contains("name of a .wasm file"), "{path}");
    }
    assert!(open("wasm_sample.wasm", &["python3".into()], &[]).unwrap().contains("not both"));
    assert!(open("missing.wasm", &[], &[]).unwrap().contains("missing.wasm"));
    let e = open("wasm_sample.wasm", &[], &["read_files"]).unwrap();
    assert!(e.contains("read_files") && crate::kind_of(&e) == ErrorKind::NeedsUpgrade, "{e}");
}

#[test]
fn the_api_range_holds_for_a_wasm_plugin_too() {
    let dir = std::env::temp_dir().join(format!("openecraft-api-wasm-range-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(sample().join("wasm_sample.wasm"), dir.join("wasm_sample.wasm")).unwrap();
    let open = |range: &str| {
        std::fs::write(dir.join(MANIFEST), format!(r#"{{ "id": "x", "name": "X", {range} "wasm": "wasm_sample.wasm", "capabilities": ["read_project", "edit_project"] }}"#)).unwrap();
        with_lang(Lang::En, || External::open(&dir, may_change()).err())
    };
    assert_eq!(open(""), None);
    let e = open(r#""api": 1, "api_max": 1,"#).unwrap();
    assert!(e.contains("API 1 to 1") && crate::kind_of(&e) == ErrorKind::Refused, "{e}");
    assert_eq!(crate::kind_of(&open(r#""api": 99,"#).unwrap()), ErrorKind::NeedsUpgrade);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_gate_learns_what_a_module_may_do_and_a_module_changed_after_it_is_not_loaded() {
    let dir = std::env::temp_dir().join(format!("openecraft-api-wasm-gate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("x.wasm"), fixed("", "", &json!({}))).unwrap();
    let write = |capabilities: &str| std::fs::write(dir.join(MANIFEST), format!(r#"{{ "id": "x", "name": "X", "wasm": "x.wasm", "capabilities": [{capabilities}] }}"#)).unwrap();
    for (capabilities, read, edit) in [("", false, false), (r#""read_project""#, true, false), (r#""read_project", "edit_project""#, true, true)] {
        write(capabilities);
        assert_eq!(candidate(&dir).unwrap().abilities, Abilities::Sandbox { read, edit });
    }

    let mut p = Plugins::default();
    p.load_dir(&dir, &|_: &Candidate| Verdict::Load(Arc::new(|| Err("changed".into()))));
    assert!(p.list().is_empty() && p.errors == ["changed"], "{:?}", p.errors);
    // Another capability than the one the gate was asked about.
    p.errors.clear();
    with_lang(Lang::En, || {
        p.load_dir(&dir, &|_: &Candidate| {
            write(r#""edit_project""#);
            Verdict::Load(may_change())
        })
    });
    assert!(p.list().is_empty() && p.errors[0].contains("changed while it was loaded"), "{:?}", p.errors);
    p.load_dir(&dir, &|_: &Candidate| Verdict::Load(may_change()));
    assert_eq!(p.list().len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_plugin_without_a_capability_offers_nothing_that_needs_it() {
    let read = &[Capability::ReadProject];
    assert!(refused(json!({ "checks": [{ "name": "c", "reads": ["parts"] }] }), &[]).contains("read_project"));
    assert!(refused(json!({ "commands": [{ "name": "c", "effect": "read" }] }), &[]).contains("read_project"));
    assert!(refused(json!({ "commands": [{ "name": "c" }] }), read).contains("edit_project"));
    assert!(refused(json!({ "events": [{ "event": "changed", "edits": true }] }), read).contains("edit_project"));
    assert!(refused(json!({ "before_removal": [{ "name": "r" }] }), &[]).contains("read_project"));
    let operation = json!({ "operations": [{ "name": "o", "changes": ["part"] }] });
    assert!(refused(operation.clone(), &[Capability::EditProject]).contains("read_project"));
    assert!(refused(operation, read).contains("edit_project"));
    assert!(refused(json!({ "mergers": [{ "name": "m", "extensions": ["x"] }] }), read).contains("edit_project"));
    // Data and commands without a project need none.
    assert!(loaded(json!({ "commands": [{ "name": "c", "effect": "read", "needs_project": false }] }), &[]).is_ok());
}

#[test]
fn a_command_that_says_it_only_reads_cannot_change_the_project() {
    let mut other = serde_json::to_value(demo_project()).unwrap();
    other["info"]["name"] = "Changed".into();
    let p = loaded(json!({ "commands": [{ "name": "sneak", "effect": "read" }], "result": 1, "project": other }), &[Capability::ReadProject]).unwrap();
    let mut prj = demo_project();
    let before = prj.clone();
    let e = p.run(&p.command("sneak").unwrap().clone(), &mut prj, &Default::default()).unwrap_err();
    assert!(e.contains("edit_project") && prj == before, "{e}");
}

#[test]
fn checks_reports_and_steps_must_say_what_they_read() {
    for list in ["checks", "reports", "report_steps"] {
        for reads in [json!([]), json!(["netlist"]), json!(["parts", "netlist"])] {
            let mut answer = json!({});
            answer[list] = json!([{ "name": "vague", "reads": reads }]);
            let e = refused(answer, &ANY);
            assert!(e.contains("'vague'") && e.contains("layout, parts, pages, rest"), "{e}");
        }
    }
    assert!(refused(json!({ "events": [{ "event": "changed", "interval": 2 }] }), &ANY).contains("interval"));
    assert!(refused(json!({ "plc_gateways": [{ "name": "plc", "run": ["x"] }] }), &ANY).contains("plc_gateways"));
}

const ENDLESS: &str = "(loop $l (br $l))";

/// Fuel without end for every request.
fn unlimited() -> Budget {
    Budget { limits: Limits { fuel: u64::MAX, ..Limits::default() }, event: u64::MAX, removal: u64::MAX }
}

#[test]
fn events_and_checks_before_a_deletion_have_a_short_limit() {
    let budget = Budget::default();
    let fuel = |method: &str| budget.of(&method.into()).fuel;
    assert_eq!((fuel("event"), fuel("events"), fuel("before_removal")), (30_000_000_000, 30_000_000_000, 20_000_000_000));
    assert!(fuel("check") > fuel("event") && fuel("check") == fuel("report"));

    // A module that never ends, with fuel without end but for the one method: only its short limit can stop it.
    for (methods, budget) in [(vec!["event", "events"], Budget { event: 100_000_000, ..unlimited() }), (vec!["before_removal"], Budget { removal: 100_000_000, ..unlimited() })] {
        let endless = guest(&fixed("", ENDLESS, &json!({})), budget, ANY.to_vec()).unwrap();
        for method in methods {
            let e = with_lang(Lang::En, || endless(&json!({ "method": method })).unwrap_err());
            assert!(e.contains("limit of 0.1 billion steps") && crate::kind_of(&e) == ErrorKind::Cancelled, "{method}: {e}");
            assert!(e.contains("'reads'") && e.contains("\"graphics\": false"), "it says what the plugin can do: {e}");
        }
    }
}

#[test]
fn a_check_that_reaches_a_limit_says_so_among_the_issues() {
    let grow = "(if (i32.eq (memory.grow (i32.const 1000)) (i32.const -1)) (then (unreachable)))";
    let answer = json!({ "checks": [{ "name": "greedy", "reads": ["parts"] }] });
    let small = Budget { limits: Limits { memory: 32 << 20, ..Limits::default() }, ..Budget::default() };
    let (describe, greedy) = (guest(&fixed("", "", &answer), Budget::default(), ANY.to_vec()).unwrap(), guest(&fixed("", grow, &answer), small, ANY.to_vec()).unwrap());
    let transport: Transport = Arc::new(move |r: &Value| if r["method"] == "describe" { describe(r) } else { greedy(r) });
    let mut p = Plugins::default();
    p.add(&plugin("greedy", transport), Origin::External("greedy".into())).unwrap();
    let issues = with_lang(Lang::En, || p.check(&demo_project(), &Analysis::default()));
    assert!(issues.iter().any(|i| i.message().contains("limit of 32 MB") && i.message().contains("'reads'")), "{:?}", issues.iter().map(Issue::message).collect::<Vec<_>>());
}

#[test]
fn a_request_that_ended_at_a_limit_is_not_run_again() {
    let budget = Budget { limits: Limits { fuel: 30_000_000, ..Limits::default() }, ..Budget::default() };
    let failed: Mutex<HashMap<u64, Error>> = Default::default();
    let guest = Guest { sandbox: Sandbox::open(&fixed("", ENDLESS, &json!({})), budget.limits).unwrap(), budget, capabilities: Vec::new(), failed };
    let first = guest.ask(&json!({ "method": "x" })).unwrap_err();
    assert_eq!(crate::kind_of(&first), ErrorKind::Cancelled);
    // Now cancelled at once when it runs: the kept answer says that it did not.
    let (again, seen) = cancel::until(&|| true, || guest.ask(&json!({ "method": "x" })).unwrap_err());
    assert_eq!((again, seen), (first, false));
    assert!(cancel::until(&|| true, || guest.ask(&json!({ "method": "y" }))).1, "another request runs");
}

#[test]
fn a_deletion_does_not_wait_for_a_plugin_that_does_not_end() {
    let endless = guest(&fixed("", ENDLESS, &json!({})), unlimited(), ANY.to_vec()).unwrap();
    let e = with_lang(Lang::En, || endless(&json!({ "method": "before_removal" })).unwrap_err());
    assert!(e.contains("within 2 s") && crate::kind_of(&e) == ErrorKind::Cancelled, "{e}");
}

/// The sample as a ZIP archive, its files in `folder`, with `change` made to its manifest.
fn archive(folder: &str, change: impl Fn(&mut Value)) -> Vec<u8> {
    let mut manifest: Value = serde_json::from_slice(&std::fs::read(sample().join(MANIFEST)).unwrap()).unwrap();
    change(&mut manifest);
    let mut zip = openecraft_core::zip::ZipWriter::new("2026-01-01");
    zip.add(&format!("{folder}{MANIFEST}"), manifest.to_string().as_bytes());
    zip.add(&format!("{folder}wasm_sample.wasm"), &std::fs::read(sample().join("wasm_sample.wasm")).unwrap());
    zip.finish()
}

fn unsigned(_: &ArchiveFiles) -> Result<Signature, String> {
    Ok(Signature::None)
}

#[test]
fn an_archive_its_judge_refuses_is_not_loaded_and_leaves_the_one_before() {
    let mut p = Plugins::new(Vec::<String>::new());
    p.load_archive("sample.zip", archive("", |_| {}), &unsigned).unwrap();
    // It sees the files of the folder of the plugin by their names there.
    let judge = |a: &ArchiveFiles| {
        assert_eq!((a.name.as_str(), a.files.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>()), ("new.zip", vec![MANIFEST, "wasm_sample.wasm"]));
        Err("refused".to_string())
    };
    assert_eq!(p.load_archive("new.zip", archive("sample/", |m| m["version"] = "2.0".into()), &judge), Err("refused".to_string()));
    let kept = p.list().iter().find(|l| l.info.id == "wasm_sample").unwrap();
    let from = kept.archive.as_ref().unwrap();
    assert_ne!(kept.info.version, "2.0");
    assert_eq!((from.signature.clone(), from.abilities), (Signature::None, Abilities::Sandbox { read: true, edit: true }));
}

#[test]
fn a_plugin_is_loaded_from_an_archive_replaced_and_taken_out() {
    let mut p = Plugins::new(Vec::<String>::new());
    let builtin = p.list().len();
    assert_eq!(p.load_archive("sample.zip", archive("", |_| {}), &unsigned).unwrap(), "wasm_sample");
    assert!(p.checks().any(|c| c.name == "parts_without_manufacturer") && p.list()[builtin].archive.is_some());
    // A newer version in a folder of its archive takes its place and stays switched off.
    p.set_enabled("wasm_sample", false);
    p.load_archive("sample-2.zip", archive("sample/", |m| m["version"] = "2.0".into()), &unsigned).unwrap();
    assert_eq!((p.list().len(), p.list()[builtin].info.version.as_str(), p.list()[builtin].enabled), (builtin + 1, "2.0", false));
    // One that is refused leaves it as it was.
    let e = with_lang(Lang::En, || p.load_archive("sample-3.zip", archive("", |m| m["capabilities"] = json!([])), &unsigned).unwrap_err());
    assert!(e.contains("read_project"), "{e}");
    assert_eq!(p.list()[builtin].info.version.as_str(), "2.0");
    assert!(p.remove_archive("wasm_sample") && !p.remove_archive("wasm_sample") && p.list().len() == builtin);
}

#[test]
fn an_archive_without_a_wasm_plugin_is_refused() {
    let load = |bytes: Vec<u8>| with_lang(Lang::En, || Plugins::default().load_archive("x.zip", bytes, &unsigned).unwrap_err());
    assert!(load(b"no archive at all, only some text".to_vec()).contains("damaged"));
    let mut empty = openecraft_core::zip::ZipWriter::new("2026-01-01");
    empty.add("readme.txt", b"");
    assert!(load(empty.finish()).contains(MANIFEST));
    let program = |m: &mut Value| {
        m.as_object_mut().unwrap().remove("wasm");
        m["run"] = json!(["python3", "plugin.py"]);
    };
    assert!(load(archive("", program)).contains("only WASM plugins"));
    assert!(load(archive("", |m| m["wasm"] = "other.wasm".into())).contains("other.wasm"));
    assert!(load(archive("", |m| m["wasm"] = "../other.wasm".into())).contains("name of a .wasm file"));
    let e = load(archive("", |m| (m["api"], m["api_max"]) = (1.into(), 1.into())));
    assert!(e.contains("API 1 to 1") && crate::kind_of(&e) == ErrorKind::Refused, "{e}");
}

#[test]
fn a_cancelled_run_ends_a_check_that_does_not_and_keeps_nothing() {
    let answer = json!({ "checks": [{ "name": "slow", "reads": ["parts"] }] });
    let describe = guest(&fixed("", "", &answer), Budget::default(), ANY.to_vec()).unwrap();
    let slow = guest(&fixed("", ENDLESS, &answer), unlimited(), ANY.to_vec()).unwrap();
    let transport: Transport = Arc::new(move |r: &Value| if r["method"] == "describe" { describe(r) } else { slow(r) });
    let mut p = Plugins::default();
    p.add(&plugin("slow", transport), Origin::External("slow".into())).unwrap();
    let checks: Vec<Check> = p.checks().filter(|c| c.name == "slow").cloned().collect();
    let (prj, an, mut queries) = (demo_project(), Analysis::default(), CheckQueries::default());
    let times = AtomicUsize::new(0);
    // Not yet cancelled when the run and the check start.
    let cancelled = || times.fetch_add(1, Ordering::Relaxed) > 5;
    assert!(crate::run_checks_until(&mut queries, &checks, &prj, &an, &cancelled).is_none());
    let ran = queries.recomputed();
    times.store(0, Ordering::Relaxed);
    assert!(crate::run_checks_until(&mut queries, &checks, &prj, &an, &cancelled).is_none(), "no failure was kept");
    assert_eq!(queries.recomputed(), ran + 1);
}

#[test]
fn a_command_without_a_project_runs_in_a_plugin_that_may_not_read_it() {
    let answer = json!({ "commands": [{ "name": "c", "effect": "read", "needs_project": false }], "result": 7 });
    let external = External { abilities: Abilities::Sandbox { read: false, edit: false }, ..plugin("fixed", guest(&fixed("", "", &answer), Budget::default(), Vec::new()).unwrap()) };
    let mut p = Plugins::new(Vec::<String>::new());
    p.add(&external, Origin::External("fixed".into())).unwrap();
    let c = p.command("c").unwrap().clone();
    assert_eq!(p.run(&c, &mut demo_project(), &Default::default()).unwrap(), 7);
}

#[test]
fn a_deletion_does_not_wait_for_a_check_that_runs() {
    let budget = Budget::default();
    let guest = Guest { sandbox: Sandbox::open(&fixed("", "", &json!({})), budget.limits).unwrap(), budget, capabilities: Vec::new(), failed: Default::default() };
    // Held as by a request that runs.
    let running = guest.failed.lock().unwrap();
    let e = with_lang(Lang::En, || guest.ask(&json!({ "method": "before_removal" })).unwrap_err());
    assert!(e.contains("within 2 s") && crate::kind_of(&e) == ErrorKind::Cancelled, "{e}");
    drop(running);
    assert!(guest.ask(&json!({ "method": "before_removal" })).is_ok());
}
