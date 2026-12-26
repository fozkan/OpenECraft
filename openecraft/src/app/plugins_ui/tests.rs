use super::*;
// uses of the module
use super::super::App;
use openecraft_api::params::Kind;
use openecraft_i18n::tr_fmt;
use serde_json::Value;
use openecraft_api::{optional, param};
use serde_json::json;

#[test]
fn optional_boolean_form_distinguishes_plugin_default_and_explicit_false() {
    let params=[optional("parameterize",Kind::Bool,"Insertion parameters")];
    assert!(form_args(&params,&[String::new()]).unwrap().is_empty());
    assert_eq!(form_args(&params,&["false".into()]).unwrap()["parameterize"],false);
    assert_eq!(form_args(&params,&["true".into()]).unwrap()["parameterize"],true);
}

#[test]
fn plugin_folder_loading_remembers_success_and_allows_retrying_errors() {
    let dir = std::env::temp_dir().join(format!("openecraft-ui-plugin-folder-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut plugins = openecraft_api::Plugins::default();
    let mut st = PluginsUi::default();
    assert!(!st.load_folder(&mut plugins));
    st.folder = dir.join("missing").to_string_lossy().into_owned();
    assert!(!st.load_folder(&mut plugins));
    assert!(st.folders().is_empty(), "failed folders are not stored");
    st.folder = format!("  {}  ", dir.display());
    assert!(st.load_folder(&mut plugins));
    assert_eq!(st.folders(), &[dir.to_string_lossy().into_owned()]);
    assert!(!st.load_folder(&mut plugins), "do not load the same plugins twice");
    let restored = PluginsUi::with_folders(st.folders().to_vec());
    assert_eq!(restored.folders(), st.folders());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn form_texts_become_typed_arguments() {
    let params = [param("tag", Kind::Str, "Tag"), optional("count", Kind::Int, "Count"), optional("ids", Kind::Ids, "Ids")];
    let texts = |v: [&str; 3]| v.map(String::from).to_vec();
    let args = form_args(&params, &texts(["-K1", "3", ""])).unwrap();
    assert_eq!(Value::Object(args), json!({ "tag": "-K1", "count": 3 }));
    assert_eq!(form_args(&params, &texts(["-K1", "", "1, 2"])).unwrap()["ids"], json!([1, 2]));
    assert!(form_args(&params, &texts(["-K1", "three", ""])).is_err());
}

#[test]
fn plugin_commands_wait_for_a_project() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let command = app.plugin_groups().into_iter().flat_map(|(_, c)| c).find(|c| c.params.is_empty() && c.needs_project).expect("a built-in command without parameters");
    app.closed = true;
    assert!(!app.plugin_command_enabled(&command));
    app.start_plugin_command(command.clone());
    assert!(app.plugins_ui.command.is_none() && app.plugins_ui.result.is_none(), "nothing runs on the empty project behind the welcome page");
    // A command that needs no project runs behind the welcome page too.
    let free = app.plugins.command("list_numbering_schemes").cloned().expect("a command without a project");
    assert!(app.plugin_command_enabled(&free));
    app.start_plugin_command(free);
    assert!(app.plugins_ui.result.as_ref().is_some_and(|r| r.as_ref().is_ok_and(|t| t.contains("schemes"))), "{:?}", app.plugins_ui.result);
    app.closed = false;
    assert!(app.plugin_command_enabled(&command));
    app.start_plugin_command(command);
    assert!(app.plugins_ui.command.is_some());
}

#[test]
fn a_command_run_by_name_is_one_step_and_a_missing_one_says_so() {
    let mut s = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    let mut plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let rev = s.history.rev;
    run_named(&mut s, &plugins, "move_terminal", json!({ "strip": "-X1", "terminal": "3", "before": "1" })).unwrap();
    assert!(s.history.rev > rev);
    assert_eq!(openecraft_core::strips::terminals(&s.prj, "-X1")[0].label, "3");
    plugins.set_enabled("terminals", false);
    let err = run_named(&mut s, &plugins, "move_terminal", json!({ "strip": "-X1", "terminal": "1" })).unwrap_err();
    assert_eq!(err, tr_fmt!("Unknown command: {}", "move_terminal"));
    assert_eq!(openecraft_core::strips::terminals(&s.prj, "-X1")[0].label, "3");
}

#[test]
fn layers_and_cable_cores_are_moved_by_name() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.layers = ["A", "B"].map(openecraft_core::graphics::Layer::new).to_vec();
    let mut s = crate::session::Session::new(prj, None);
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let rev = s.history.rev;
    run_named(&mut s, &plugins, "move_layer", json!({ "layer": "B", "before": "A" })).unwrap();
    let moved = s.history.rev;
    assert!(moved > rev);
    assert_eq!(s.prj.layers[0].name, "B");
    run_named(&mut s, &plugins, "move_cable_core", json!({ "cable": "-W1", "core": "GNYE", "before": "BN" })).unwrap();
    assert!(s.history.rev > moved);
    assert_eq!(s.prj.cable("-W1").unwrap().cores, "GNYE BN BK GY");
}

#[test]
fn move_marking_column_runs_as_a_step_in_the_session() {
    use openecraft_core::marking::{Column, Scheme};
    let mut prj = openecraft_core::sample::demo_project();
    prj.marking.schemes.push(Scheme { name: "Mine".into(), columns: vec![Column::Material, Column::Text], ..Scheme::default() });
    prj.marking.scheme = "Mine".into();
    let mut s = crate::session::Session::new(prj, None);
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let rev = s.history.rev;
    run_named(&mut s, &plugins, "move_marking_column", move_args(json!({ "name": "Mine", "column": "Text" }), Some("Material".into()))).unwrap();
    assert!(s.history.rev > rev);
    assert_eq!(s.prj.marking.schemes[0].columns, vec![Column::Text, Column::Material]);
}

#[test]
fn a_command_started_from_the_plugin_commands_pane_takes_the_page_and_the_selection() {
    use crate::dock::{Pane, ToolPane};
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    app.closed = false;
    app.session.page = app.session.prj.pages.iter().position(|p| !p.symbols.is_empty()).expect("a page with symbols");
    let s = app.session.prj.pages[app.session.page].symbols[0].id;
    app.editor.selection = [s].into_iter().collect();
    let page = openecraft_core::structure::page_full_name(&app.session.prj.pages[app.session.page]);
    let command = app.plugins.command("update_symbol").cloned().expect("update_symbol");
    let filled = |app: &App| app.plugins_ui.command.as_ref().map(|(_, t)| (t[0].clone(), t[1].clone()));
    // A click in the pane makes it the document in use (it sits in the centre beside the page).
    app.active_doc = Pane::Tool(ToolPane::PluginCommands);
    app.start_plugin_command(command.clone());
    assert_eq!(filled(&app), Some((page, s.to_string())));
    // Beside another view the page's selection is not the one worked in.
    app.active_doc = Pane::LayoutView;
    app.start_plugin_command(command);
    assert_eq!(filled(&app), Some((String::new(), String::new())));
}

/// The scripts of the open project are found where the commands of the plugins are, and run as one undo step.
#[test]
fn the_stored_scripts_of_the_project_are_commands_of_the_editor() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    let page = prj.pages[0].name.clone();
    let step = json!({ "command": "set_page", "args": { "page": page, "description": { "=": "text" } } });
    let def = json!({ "name": "tidy", "help": "Tidies up", "params": [{ "name": "text", "kind": "str", "help": "" }], "steps": [step] });
    prj.scripts.push(serde_json::from_value(def).unwrap());
    app.session = crate::session::Session::new(prj, None);
    app.closed = false;
    let find = |app: &App| app.plugin_groups().into_iter().flat_map(|(_, c)| c).find(|c| c.name == "script_tidy");
    let command = find(&app).expect("listed with the commands of the plugins");
    assert!(app.plugin_command_enabled(&command));
    app.start_plugin_command(command.clone());
    assert!(app.plugins_ui.command.is_some() && app.plugins_ui.result.is_none(), "its parameters are asked for");
    app.run_plugin_command(&command, &["Power".into()]);
    assert!(matches!(app.plugins_ui.result, Some(Ok(_))), "{:?}", app.plugins_ui.result);
    assert_eq!(app.session.prj.pages[0].description, "Power");
    app.session.undo();
    assert_ne!(app.session.prj.pages[0].description, "Power");
    // Without the plugin of the scripts there are none.
    app.plugins.set_enabled(openecraft_api::builtin::scripts::ID, false);
    assert!(find(&app).is_none());
}

/// A script that comes with a project runs by itself only after the user let it, and as it was then.
#[test]
fn the_editor_asks_before_a_script_runs_by_itself() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    let step = json!({ "command": "set_page", "args": { "page": prj.pages[0].name, "description": "By itself" } });
    prj.scripts.push(serde_json::from_value(json!({ "name": "tidy", "on": {}, "steps": [step] })).unwrap());
    app.session = crate::session::Session::new(prj, None);
    app.closed = false;
    let change = |app: &mut App, name: &str| {
        app.session.edit(openecraft_core::engine::Origin::Editor, "rename_project", |p| p.info.name = name.into());
        app.session.refresh(&app.plugins, false);
    };
    let ran = |app: &App| app.session.prj.pages[0].description == "By itself";
    let asked = |app: &App| trigger_to_allow(&app.plugins, &app.plugins_ui, &app.session.prj);
    app.session.refresh(&app.plugins, false);
    assert!(asked(&app).is_none(), "opening the project asks nothing");
    change(&mut app, "First");
    let script = asked(&app).expect("the user is asked");
    assert!(!ran(&app) && app.session.take_notes().is_empty());
    app.plugins.set_enabled(openecraft_api::builtin::scripts::ID, false);
    assert!(asked(&app).is_none(), "not for a script that nothing runs");
    app.plugins.set_enabled(openecraft_api::builtin::scripts::ID, true);
    assert!(asked(&app).is_some());
    app.answer_script_trigger(&script, false);
    change(&mut app, "Second");
    assert!(asked(&app).is_none() && !ran(&app), "not asked again in this session");
    app.plugins_ui.declined.clear();
    app.answer_script_trigger(&script, true);
    change(&mut app, "Third");
    assert!(asked(&app).is_none() && ran(&app));
    assert_eq!(app.plugins_ui.trusted, [openecraft_api::trigger_key(&script)]);
    // Defined anew under its name it is another script.
    app.session.edit(openecraft_core::engine::Origin::Editor, "define_script", |p| {
        p.scripts[0].help = "Another".into();
        p.pages[0].description.clear();
    });
    app.session.refresh(&app.plugins, false);
    assert!(!ran(&app) && asked(&app).is_some_and(|s| s.help == "Another"));
}

#[test]
fn the_plugin_panes_run_without_the_app_and_give_back_the_command_to_start() {
    use super::super::test_steps::click;
    let ctx = egui::Context::default();
    let mut plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let mut session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    let mut cmds = crate::plugin_commands::PluginCommands { query: "set_wire_defaults".into(), ..Default::default() };
    let title = super::super::ribbon_ui::humanize("set_wire_defaults");
    let started = click(&ctx, &title, |ui| plugin_commands_pane(&session.prj, &plugins, &mut cmds, false, ui));
    assert_eq!(started.map(|c| c.name).as_deref(), Some("set_wire_defaults"));
    // Without a project the command is greyed out.
    assert!(click(&ctx, &title, |ui| plugin_commands_pane(&session.prj, &plugins, &mut cmds, true, ui)).is_none());
    let first = plugins.list()[0].info.clone();
    let (mut st, on) = (PluginsUi::default(), plugins.list()[0].enabled);
    assert!(!click(&ctx, text(&first.name), |ui| plugins_pane(&mut session, &mut plugins, &mut st, ui)), "no file is asked for");
    assert_eq!(plugins.list()[0].enabled, !on);
}

/// An external plugin starts in the editor only after the user said yes.
#[test]
fn the_editor_asks_before_an_external_plugin_starts() {
    let dir = std::env::temp_dir().join(format!("openecraft-editor-trust-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let plugin = dir.join("plugins").join("trust_test");
    std::fs::create_dir_all(&plugin).unwrap();
    let program = if cfg!(windows) { r#"["cmd", "/C", "type describe.json"]"# } else { r#"["cat", "describe.json"]"# };
    std::fs::write(plugin.join("plugin.json"), format!(r#"{{ "id": "trust_test", "name": "Test", "version": "1", "run": {program} }}"#)).unwrap();
    std::fs::write(plugin.join("describe.json"), "{}").unwrap();
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    // Those of this computer do not count here.
    app.plugins.held_plugins.clear();
    app.plugins_ui.trust = trust::Asks::in_file(Some(dir.join("trusted-plugins.json")));
    let gate = app.plugins_ui.trust.gate();
    app.plugins.load_dir(&dir.join("plugins"), &gate);
    let asks = |app: &mut App| {
        let mut asked = false;
        ctx.run_ui(egui::RawInput::default(), |ui| asked = app.plugin_trust_window(ui.ctx())).textures_delta.clear();
        asked
    };
    assert!(asks(&mut app), "also on the welcome page and without a click");
    let loaded = |app: &App| app.plugins.list().iter().any(|l| l.info.id == "trust_test");
    assert!(!loaded(&app));
    let held = app.plugins_ui.trust.asked(&app.plugins).cloned().unwrap();
    assert!(app.plugins_ui.trust.answer(&held, true, &mut app.plugins));
    assert!(loaded(&app) && !asks(&mut app));
    std::fs::remove_dir_all(dir).unwrap();
}
