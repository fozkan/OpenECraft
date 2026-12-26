use crate::testing::*;
use crate::tools::{lookup, Entry};
use openecraft_i18n::tr_fmt;
use serde_json::json;

#[test]
fn plugins_are_listed_and_can_be_disabled() {
    let mut s = new_session();
    let out = run(&mut s, "plugins", json!({})).unwrap();
    let stats = out["plugins"].as_array().unwrap().iter().find(|p| p["id"] == "statistics").unwrap();
    assert_eq!(stats["enabled"], true);
    assert_eq!(stats["commands"], json!(["project_statistics"]));
    assert!(matches!(lookup(&s, "project_statistics"), Some(Entry::Plugin(_))));

    run(&mut s, "plugins", json!({ "disable": "statistics" })).unwrap();
    assert!(lookup(&s, "project_statistics").is_none());
    assert!(run(&mut s, "plugins", json!({ "enable": "nothing" })).is_err());
}

#[test]
fn plugin_commands_reports_and_exports_are_tools() {
    let mut s = new_session();
    run(&mut s, "new_project", json!({ "demo": true, "discard": true })).unwrap();
    let cmd = lookup(&s, "project_statistics").unwrap();
    let stats = crate::tools::call(&mut s, cmd, &Default::default()).unwrap();
    assert!(stats["pages"].as_u64().unwrap() > 0);
    let report = run(&mut s, "report", json!({ "kind": "project_statistics" })).unwrap();
    assert_eq!(report["headers"], json!(["Figure", "Count"]));
    let tags = run(&mut s, "export", json!({ "format": "device_tags" })).unwrap();
    assert!(tags.as_str().unwrap().lines().count() > 1);
}

struct PagePane;

impl openecraft_api::Plugin for PagePane {
    fn info(&self) -> openecraft_api::Info {
        openecraft_api::Info { id: "page_pane".into(), name: openecraft_api::Text::Borrowed("Page pane"), version: "1".into(), description: openecraft_api::Text::Borrowed("") }
    }

    fn register(&self, reg: &mut openecraft_api::Registry) -> Result<(), String> {
        reg.pane("page_count", "Pages", "How many pages", |prj| {
            let mut t = openecraft_api::Table::new(["Pages"]);
            t.push(vec![prj.pages.len().to_string()], None);
            Ok(t)
        });
        Ok(())
    }
}

#[test]
fn the_panes_of_plugins_are_listed_and_read_by_plugin_pane() {
    let mut s = new_session();
    s.plugins.add(&PagePane, openecraft_api::Origin::BuiltIn).unwrap();
    let out = run(&mut s, "plugins", json!({})).unwrap();
    let p = out["plugins"].as_array().unwrap().iter().find(|p| p["id"] == "page_pane").unwrap();
    assert_eq!(p["panes"], json!([{ "name": "page_count", "title": "Pages", "help": "How many pages" }]));
    assert_eq!(p["symbols"], json!([]));
    run(&mut s, "new_project", json!({ "demo": true, "discard": true })).unwrap();
    let pages = s.project().unwrap().pages.len().to_string();
    let t = run(&mut s, "plugin_pane", json!({ "name": "page_count" })).unwrap();
    assert_eq!((t["headers"].clone(), t["rows"].clone()), (json!(["Pages"]), json!([[pages]])));
    assert!(run(&mut s, "plugin_pane", json!({ "name": "nothing" })).is_err());
}

struct Recorder(std::sync::Arc<std::sync::Mutex<Vec<openecraft_api::ProjectEvent>>>);

impl openecraft_api::Plugin for Recorder {
    fn info(&self) -> openecraft_api::Info {
        openecraft_api::Info { id: "recorder".into(), name: openecraft_api::Text::Borrowed("Recorder"), version: "1".into(), description: openecraft_api::Text::Borrowed("") }
    }

    fn register(&self, reg: &mut openecraft_api::Registry) -> Result<(), String> {
        let seen = self.0.clone();
        reg.on_change("record", move |_, e| {
            seen.lock().unwrap().push(e.clone());
            Ok(())
        });
        Ok(())
    }
}

#[test]
fn a_change_and_its_undo_are_one_event_each_and_a_read_is_none() {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut s = new_session();
    run(&mut s, "new_project", json!({ "demo": true, "discard": true })).unwrap();
    s.plugins.add(&Recorder(seen.clone()), openecraft_api::Origin::BuiltIn).unwrap();
    let out = run(&mut s, "plugins", json!({})).unwrap();
    assert_eq!(out["plugins"].as_array().unwrap().iter().find(|p| p["id"] == "recorder").unwrap()["events"], json!(["record"]));
    let opened = seen.lock().unwrap().len();
    run(&mut s, "new_project", json!({ "demo": true, "discard": true })).unwrap();
    assert_eq!(seen.lock().unwrap().len(), opened, "another project is no change");
    run(&mut s, "set_project_info", json!({ "company": "ACME" })).unwrap();
    assert_eq!(seen.lock().unwrap().len(), opened + 1);
    run(&mut s, "project_info", json!({})).unwrap();
    assert_eq!(seen.lock().unwrap().len(), opened + 1, "a read changes nothing");
    run(&mut s, "undo", json!({})).unwrap();
    assert_eq!(seen.lock().unwrap().len(), opened + 2);
    // What a failed tool did is taken back: no change, also when it replaced the project.
    let (state, before) = (s.state(), s.project().unwrap().clone());
    s.edit("a", |p| p.info.name = "A".into()).unwrap();
    s.take_back(state, before.clone());
    s.commit();
    s.replace(openecraft_core::model::Project::default(), None);
    s.take_back(state, before);
    s.commit();
    assert_eq!(seen.lock().unwrap().len(), opened + 2);
}

/// A plugin with a code step that declares it reads the parts and one that does not declare.
struct Steps;

impl openecraft_api::Plugin for Steps {
    fn info(&self) -> openecraft_api::Info {
        openecraft_api::Info { id: "steps".into(), name: openecraft_api::Text::Borrowed("Steps"), version: "1".into(), description: openecraft_api::Text::Borrowed("") }
    }

    fn register(&self, reg: &mut openecraft_api::Registry) -> Result<(), String> {
        reg.report_step_reads("with_parts", "With parts", &[openecraft_core::report_queries::Area::Parts], |_, t| Ok(t));
        reg.report_step("as_is", "As is", |_, _, t| Ok(t));
        Ok(())
    }
}

#[test]
fn the_plugins_list_the_areas_their_code_steps_declare() {
    let mut s = new_session();
    s.plugins.add(&Steps, openecraft_api::Origin::BuiltIn).unwrap();
    let out = run(&mut s, "plugins", json!({})).unwrap();
    let steps = out["plugins"].as_array().unwrap().iter().find(|p| p["id"] == "steps").unwrap();
    assert_eq!(steps["report_steps"], json!(["with_parts", "as_is"]));
    assert_eq!(steps["report_step_reads"], json!({ "with_parts": ["parts"] }));
    let listed = run(&mut s, "list_report_steps", json!({})).unwrap();
    let own = openecraft_analysis::reports::steps();
    let listed: serde_json::Value = listed.as_array().unwrap().iter().filter(|x| !own.contains_key(x["name"].as_str().unwrap())).cloned().collect();
    assert_eq!(listed, json!([{ "name": "with_parts", "title": "With parts", "reads": ["parts"] }, { "name": "as_is", "title": "As is" }]));
}

struct Describer;

impl openecraft_api::Plugin for Describer {
    fn info(&self) -> openecraft_api::Info {
        openecraft_api::Info { id: "describer".into(), name: openecraft_api::Text::Borrowed("Describer"), version: "1".into(), description: openecraft_api::Text::Borrowed("") }
    }

    fn register(&self, reg: &mut openecraft_api::Registry) -> Result<(), String> {
        reg.on_change_edit("describe", Default::default(), |prj, _| {
            Ok(vec![serde_json::json!({ "command": "set_page", "args": { "page": prj.pages[0].name, "description": "Answered" } })])
        });
        Ok(())
    }
}

#[test]
fn the_edit_of_an_event_handler_follows_a_tool_as_a_step_of_its_own() {
    let mut s = session();
    s.plugins.add(&Describer, openecraft_api::Origin::BuiltIn).unwrap();
    s.replace(openecraft_core::sample::demo_project(), None);
    let args = |v: serde_json::Value| v.as_object().unwrap().clone();
    let run = |s: &mut crate::session::Session, name: &str, a| {
        let tool = crate::tools::lookup(s, name).unwrap();
        crate::tools::call(s, tool, &args(a)).unwrap()
    };
    run(&mut s, "add_enclosure", serde_json::json!({ "name": "+E1" }));
    assert_eq!(s.project().unwrap().pages[0].description, "Answered");
    run(&mut s, "undo", serde_json::json!({}));
    assert_ne!(s.project().unwrap().pages[0].description, "Answered");
    assert!(s.project().unwrap().layout.enclosures.iter().any(|e| e.name == "+E1"), "the edit of the user stays");
}

/// A session whose plugins are installed in a folder of the test, and a plugin to install.
fn installing(name: &str) -> (crate::session::Session, std::path::PathBuf, String) {
    let dir = temp_dir(name);
    let source = dir.join("source");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("plugin.json"), r#"{ "id": "notes", "name": "Notes", "version": "1", "run": ["openecraft-no-such-program"] }"#).unwrap();
    let mut s = new_session();
    s.plugins_dir = Some(dir.join("plugins"));
    (s, dir, source.display().to_string())
}

#[test]
fn a_plugin_is_installed_listed_updated_and_removed() {
    let (mut s, dir, source) = installing("plugin-install");
    let out = run(&mut s, "plugin_install", json!({ "source": source })).unwrap();
    assert_eq!((out["id"].as_str(), out["version"].as_str()), (Some("notes"), Some("1")));
    assert!(std::path::Path::new(out["path"].as_str().unwrap()).join("plugin.json").is_file());
    assert_eq!(run(&mut s, "plugin_list", json!({ "check": true })).unwrap()["plugins"][0]["newer"], json!(null));
    std::fs::write(dir.join("source").join("plugin.json"), r#"{ "id": "notes", "name": "Notes", "version": "2", "run": ["openecraft-no-such-program"] }"#).unwrap();
    assert_eq!(run(&mut s, "plugin_list", json!({ "check": true })).unwrap()["plugins"][0]["newer"], "2");
    assert!(run(&mut s, "plugin_update", json!({ "version": "v2" })).is_err());
    assert_eq!(run(&mut s, "plugin_update", json!({})).unwrap()["updated"][0]["version"], "2");
    // A version for another OpenECraft on disk is listed with why it is not loaded.
    std::fs::write(dir.join("plugins").join("notes").join("plugin.json"), r#"{ "id": "notes", "name": "Notes", "api": 1, "api_max": 1, "run": ["x"] }"#).unwrap();
    assert!(run(&mut s, "plugin_list", json!({})).unwrap()["plugins"][0]["error"].as_str().unwrap().contains("API 1 to 1"));
    assert_eq!(run(&mut s, "plugin_uninstall", json!({ "id": "notes" })).unwrap()["removed"], "notes");
    assert_eq!(run(&mut s, "plugin_list", json!({})).unwrap(), json!({ "plugins": [] }));
}

#[test]
fn an_agent_installs_and_removes_no_plugin_and_built_in_ids_are_taken() {
    let (mut s, dir, source) = installing("plugin-install-agent");
    s.origin = openecraft_core::engine::Origin::Mcp;
    for (tool, args) in [("plugin_install", json!({ "source": source })), ("plugin_update", json!({})), ("plugin_uninstall", json!({ "id": "notes" }))] {
        assert_eq!(openecraft_api::kind_of(&run(&mut s, tool, args).unwrap_err()), openecraft_api::ErrorKind::Refused, "{tool}");
    }
    assert!(!dir.join("plugins").exists());
    s.origin = openecraft_core::engine::Origin::Cli;
    std::fs::write(dir.join("source").join("plugin.json"), r#"{ "id": "statistics", "name": "Mine", "run": ["x"] }"#).unwrap();
    assert_eq!(openecraft_api::kind_of(&run(&mut s, "plugin_install", json!({ "source": source })).unwrap_err()), openecraft_api::ErrorKind::NameConflict);
}

#[test]
fn a_signed_plugin_that_was_changed_is_not_loaded() {
    let (mut s, dir, source) = installing("plugin-sign");
    let key = dir.join("company.key").display().to_string();
    let public = run(&mut s, "plugin_key", json!({ "path": key })).unwrap()["public_key"].clone();
    assert!(run(&mut s, "plugin_key", json!({ "path": key })).is_err(), "never over an existing key");
    assert!(run(&mut s, "plugin_key", json!({ "path": dir.join("source").join("k") })).is_err(), "not where it would be passed on");
    let signed = run(&mut s, "plugin_sign", json!({ "folder": source, "key": key })).unwrap();
    assert_eq!((&signed["public_key"], signed["digest"].as_str().unwrap().len()), (&public, 64));
    run(&mut s, "plugin_install", json!({ "source": source })).unwrap();

    let load = || {
        let mut plugins = openecraft_api::Plugins::default();
        plugins.load_dir(&dir.join("plugins"), &openecraft_plugin_trust::Trust::signatures_only());
        plugins.errors.join("\n")
    };
    let refused = tr_fmt!("The signature of the plugin in {} does not match its files: they were changed after it was signed", dir.join("plugins").join("notes").display());
    assert!(!load().contains(&refused), "its program is missing, its signature fits: {}", load());
    std::fs::write(dir.join("plugins").join("notes").join("added.py"), "").unwrap();
    assert_eq!(load(), refused);

    std::fs::write(dir.join("source").join("k"), std::fs::read(&key).unwrap()).unwrap();
    assert!(run(&mut s, "plugin_sign", json!({ "folder": source, "key": dir.join("source").join("k") })).is_err());
    s.origin = openecraft_core::engine::Origin::Mcp;
    for (tool, args) in [("plugin_key", json!({ "path": dir.join("agent.key") })), ("plugin_sign", json!({ "folder": source, "key": key }))] {
        assert_eq!(openecraft_api::kind_of(&run(&mut s, tool, args).unwrap_err()), openecraft_api::ErrorKind::Refused, "{tool}");
    }
    assert!(!dir.join("agent.key").exists());
}

#[cfg(unix)]
#[test]
fn a_key_is_not_written_into_a_plugin_through_a_link() {
    let (mut s, dir, source) = installing("plugin-key-link");
    std::os::unix::fs::symlink(&source, dir.join("keys")).unwrap();
    assert!(run(&mut s, "plugin_key", json!({ "path": dir.join("keys").join("k") })).is_err());
    assert!(!dir.join("source").join("k").exists());
}

/// A session with the plugin `notes` installed, whose program leaves the file `started` beside the plugins.
fn asking(name: &str) -> (crate::session::Session, std::path::PathBuf) {
    let (mut s, dir, source) = installing(name);
    s.trusted_plugins = Some(dir.join("data").join("trusted-plugins.json"));
    let marker = dir.join("started").display().to_string();
    let program = if cfg!(windows) { json!(["cmd", "/C", format!("echo x>{marker}& type describe.json")]) } else { json!(["sh", "-c", format!("echo x > '{marker}'; cat describe.json")]) };
    let manifest = json!({ "id": "notes", "name": "Notes\nsigned by your company", "version": "1", "author": "ACME", "run": program });
    std::fs::write(dir.join("source").join("plugin.json"), manifest.to_string()).unwrap();
    std::fs::write(dir.join("source").join("describe.json"), "{}").unwrap();
    run(&mut s, "plugin_install", json!({ "source": source })).unwrap();
    (s, dir)
}

/// Loads the plugins as a new command would: the notes, whether `notes` is loaded and whether its program ran.
fn next_command(s: &mut crate::session::Session, dir: &std::path::Path, named: Option<&std::path::Path>) -> (Vec<String>, bool, bool) {
    s.plugins = openecraft_api::Plugins::default();
    let notes = super::load(s, named);
    let started = dir.join("started").exists();
    let _ = std::fs::remove_file(dir.join("started"));
    (notes, s.plugins.list().iter().any(|l| l.info.id == "notes"), started)
}

#[test]
fn an_unknown_plugin_asks_until_the_user_answers_and_an_update_asks_again() {
    let (mut s, dir) = asking("plugin-trust");
    let (notes, loaded, started) = next_command(&mut s, &dir, None);
    assert!(!loaded && !started && notes.len() == 1 && notes[0].ends_with("plugin trust notes"), "{notes:?}");
    assert_eq!(run(&mut s, "plugins", json!({})).unwrap()["not_trusted"][0]["trust"], "unanswered");

    let shown = run(&mut s, "plugin_trust", json!({ "id": "notes" })).unwrap()["plugins"][0].clone();
    assert_eq!((shown["name"].as_str(), shown["says_its_author_is"].as_str()), (Some("Notes signed by your company"), Some("ACME")));
    assert_eq!(shown["may"], openecraft_api::trust::Abilities::Everything.text());
    assert!(shown["source"].as_str().unwrap().contains("source") && shown["starts"].as_array().unwrap().len() == 3, "{shown}");
    let digest = shown["digest"].as_str().unwrap().to_string();
    assert_eq!(shown["to_trust_it"], format!("openecraft-cli plugin trust notes --digest {digest}"));
    assert!(!dir.join("started").exists(), "shown without a start");

    // An answer names what was shown.
    assert!(run(&mut s, "plugin_trust", json!({ "id": "notes", "digest": "0".repeat(64) })).is_err());
    assert!(run(&mut s, "plugin_trust", json!({ "id": "notes", "decline": true })).is_err());
    assert!(!next_command(&mut s, &dir, None).1);
    assert_eq!(run(&mut s, "plugin_trust", json!({ "id": "notes", "digest": digest })).unwrap()["trust"], "trusted");
    assert_eq!(next_command(&mut s, &dir, None), (vec![], true, true));
    assert_eq!(run(&mut s, "plugin_list", json!({})).unwrap()["plugins"][0]["trust"], "trusted");

    // Another version of the same name and author.
    std::fs::write(dir.join("plugins").join("notes").join("new.txt"), "").unwrap();
    let (notes, loaded, started) = next_command(&mut s, &dir, None);
    assert!(!loaded && !started && notes.len() == 1, "{notes:?}");
    let digest = run(&mut s, "plugin_trust", json!({})).unwrap()["plugins"][0]["digest"].clone();
    run(&mut s, "plugin_trust", json!({ "digest": digest, "decline": true })).unwrap();
    assert_eq!(next_command(&mut s, &dir, None), (vec![], false, false), "a no is not asked again");
    assert_eq!(run(&mut s, "plugin_list", json!({})).unwrap()["plugins"][0]["trust"], "declined");

    // The folder named in the command is the answer for this run, and for no other.
    let folder = dir.join("plugins").join("notes");
    assert_eq!(next_command(&mut s, &dir, Some(&folder)), (vec![], true, true));
    assert_eq!(next_command(&mut s, &dir, None), (vec![], false, false));

    std::fs::write(s.trusted_plugins.clone().unwrap(), "broken").unwrap();
    let (notes, loaded, _) = next_command(&mut s, &dir, None);
    assert!(!loaded && notes.len() == 2, "without the answers it asks: {notes:?}");
}

#[test]
fn an_agent_gives_no_answer_for_a_plugin() {
    let (mut s, dir) = asking("plugin-trust-agent");
    let digest = run(&mut s, "plugin_trust", json!({})).unwrap()["plugins"][0]["digest"].clone();
    s.origin = openecraft_core::engine::Origin::Mcp;
    for args in [json!({}), json!({ "id": "notes", "digest": digest })] {
        assert_eq!(openecraft_api::kind_of(&run(&mut s, "plugin_trust", args).unwrap_err()), openecraft_api::ErrorKind::Refused);
    }
    assert!(!dir.join("data").exists());
}

/// The plugins the company chose come and start without a question; a project, a missing folder and an agent give no trust.
#[test]
fn the_plugins_of_the_company_load_on_a_new_computer_without_a_question() {
    let (mut s, dir) = asking("plugin-company");
    // A new computer: nothing is installed.
    std::fs::remove_dir_all(dir.join("plugins")).unwrap();
    let digest = openecraft_plugin_trust::files::Files::read(&dir.join("source")).unwrap().digest().to_string();
    let set = json!({ "plugins": [{ "id": "notes", "source": "../source", "digest": digest }] }).to_string();
    let company = dir.join("company").join("plugins.json");
    std::fs::create_dir_all(dir.join("company")).unwrap();
    std::fs::write(&company, &set).unwrap();
    s.company_plugins = Some(company.clone());
    assert_eq!(next_command(&mut s, &dir, None), (vec![], true, true));
    assert!(!dir.join("data").exists(), "no answer was needed");
    let shown = run(&mut s, "plugin_trust", json!({ "id": "notes" })).unwrap()["plugins"][0].clone();
    assert!(shown["decided_by_company"] == true && shown["trust"] == "trusted" && shown["to_withdraw_it"].is_null(), "{shown}");
    assert!(run(&mut s, "plugin_trust", json!({ "id": "notes", "digest": digest, "decline": true })).is_err());

    // The folder of the company is away: the plugin asks.
    std::fs::rename(dir.join("company"), dir.join("away")).unwrap();
    let (notes, loaded, started) = next_command(&mut s, &dir, None);
    assert!(!loaded && !started && notes.len() == 2 && notes[1].ends_with("plugin trust notes"), "{notes:?}");

    // The same file beside a project, and the same entries in it, say nothing.
    s.company_plugins = None;
    run(&mut s, "new_project", json!({ "demo": true, "discard": true })).unwrap();
    let project = dir.join("work").join("plan.oec");
    std::fs::create_dir_all(dir.join("work")).unwrap();
    std::fs::write(dir.join("work").join("plugins.json"), &set).unwrap();
    run(&mut s, "save_project", json!({ "path": project })).unwrap();
    let _ = run(&mut s, "open_project", json!({ "path": project }));
    let (notes, loaded, _) = next_command(&mut s, &dir, None);
    assert!(!loaded && notes.len() == 1, "{notes:?}");
}
