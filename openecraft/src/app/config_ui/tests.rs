use super::*;
// uses of the module
use super::super::App;
use super::super::test_steps::{one_step, project, refused};
use crate::session::Session;
use openecraft_i18n::tr;
use openecraft_api::Plugins;
use openecraft_core::config::{ConfigOption, Configuration, Rule};
use openecraft_core::macros::{from_page, MacroLibrary};

/// The demo's motor page as page macro "Motor" and its control page as "Control".
fn library() -> MacroLibrary {
    let prj = openecraft_core::sample::demo_project();
    let mut lib = MacroLibrary::default();
    lib.upsert_variant(from_page(&prj.pages[1], "Motor"), "");
    lib.upsert_variant(from_page(&prj.pages[2], "Control"), "");
    lib
}

fn option(name: &str, choices: &[&str], value: &str) -> ConfigOption {
    ConfigOption { name: name.into(), choices: choices.iter().map(|c| c.to_string()).collect(), value: value.into() }
}

fn rule(m: &str, values: &str, condition: &str) -> Rule {
    Rule { macro_name: m.into(), variant: String::new(), values: values.into(), condition: condition.into(), ..Default::default() }
}

fn configured() -> Session {
    let mut prj = openecraft_core::sample::demo_project();
    prj.configuration = Configuration {
        options: vec![option("STARTER", &["DOL", "SD"], "DOL"), option("LINE", &[], "L3")],
        rules: vec![rule("Motor", "NAME=Conveyor {LINE}", "STARTER=DOL"), rule("Control", "", "")],
        ..Default::default()
    };
    Session::new(prj, None)
}

fn app() -> (egui::Context, App) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = project(&configured());
    prj.configuration.rules.push(rule("Motor", "", "STARTER=SD"));
    app.replace_project(prj, None);
    app.macro_lib = library();
    (ctx, app)
}

fn draw(ctx: &egui::Context, app: &mut App) {
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| {
        config_pane(&mut app.session, &app.plugins, &app.macro_lib, ui);
    })
    .drop_without_applying_deltas();
}

#[test]
fn drawing_the_pane_writes_nothing() {
    let (ctx, mut app) = app();
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    let before = project(&app.session);
    for _ in 0..2 {
        draw(&ctx, &mut app);
    }
    assert_eq!((app.session.history.rev, app.session.prj.writes()), (rev, writes));
    assert!(!app.session.has_open_ops());
    assert_eq!(project(&app.session), before);
}

#[test]
fn typing_is_one_step_when_the_typing_ends() {
    let mut session = configured();
    let before = project(&session);
    let rev = session.history.rev;
    for value in ["L", "L4"] {
        let mut cfg = session.prj.configuration.clone();
        cfg.options[1].value = value.into();
        cfg.rules[0].values = format!("NAME=Pump {value}");
        open_configuration(&mut session, cfg).unwrap();
    }
    assert_eq!(session.history.rev, rev, "still open");
    session.commit(true);
    assert_eq!(session.history.rev, rev + 1);
    assert_eq!(session.prj.configuration.options[1].value, "L4");
    assert_eq!(session.prj.configuration.rules[0].values, "NAME=Pump L4");
    session.undo();
    assert_eq!(project(&session), before);
    session.redo();
    assert_eq!(session.prj.configuration.options[1].value, "L4");
    // The same configuration again leaves nothing open.
    let rev = session.history.rev;
    let same = session.prj.configuration.clone();
    open_configuration(&mut session, same).unwrap();
    assert!(!session.has_open_ops());
    assert_eq!(session.history.rev, rev);
}

#[test]
fn options_are_added_and_removed_in_one_step_each() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = configured();
    one_step(&mut session, "add_config_option", |s| config_step(s, &plugins, Step::AddOption)).unwrap();
    assert_eq!(session.prj.configuration.options.last().unwrap().name, "OPTION3");
    // The name is one that is not taken.
    let mut cfg = session.prj.configuration.clone();
    cfg.options[0].name = "OPTION4".into();
    open_configuration(&mut session, cfg).unwrap();
    config_step(&mut session, &plugins, Step::AddOption).unwrap();
    assert_eq!(session.prj.configuration.options.last().unwrap().name, "OPTION5");
    one_step(&mut session, "remove_config_option", |s| config_step(s, &plugins, Step::RemoveOption(1, "LINE".into()))).unwrap();
    assert!(session.prj.configuration.options.iter().all(|o| o.name != "LINE"));
}

#[test]
fn a_stale_row_is_refused() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = configured();
    refused(&mut session, |s| config_step(s, &plugins, Step::RemoveOption(0, "LINE".into())));
    refused(&mut session, |s| config_step(s, &plugins, Step::RemoveOption(9, "STARTER".into())));
    refused(&mut session, |s| config_step(s, &plugins, Step::RemoveRule(0, rule("Control", "", ""))));
    refused(&mut session, |s| config_step(s, &plugins, Step::RemoveRule(7, rule("Control", "", ""))));
}

#[test]
fn rules_are_added_and_removed_by_the_commands() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = configured();
    one_step(&mut session, "add_rule", |s| config_step(s, &plugins, Step::AddRule("Motor".into()))).unwrap();
    assert_eq!(session.prj.configuration.rules.last().unwrap(), &Rule { key: "rule1".into(), ..rule("Motor", "", "") });
    let shown = session.prj.configuration.rules[1].clone();
    one_step(&mut session, "delete_rule", |s| config_step(s, &plugins, Step::RemoveRule(1, shown.clone()))).unwrap();
    assert!(session.prj.configuration.rules.iter().all(|r| r != &shown));
    // A rule still being typed becomes a step of its own before the click.
    let mut cfg = session.prj.configuration.clone();
    cfg.rules[0].values = "NAME=X".into();
    open_configuration(&mut session, cfg).unwrap();
    let rev = session.history.rev;
    config_step(&mut session, &plugins, Step::AddRule("Control".into())).unwrap();
    assert_eq!(session.history.rev, rev + 2);
}

#[test]
fn a_rule_with_the_plugin_switched_off_is_refused() {
    let mut plugins = Plugins::new(Vec::<String>::new());
    plugins.set_enabled("configurator", false);
    let mut session = configured();
    let shown = session.prj.configuration.rules[0].clone();
    refused(&mut session, |s| config_step(s, &plugins, Step::AddRule("Motor".into())));
    refused(&mut session, |s| config_step(s, &plugins, Step::RemoveRule(0, shown.clone())));
    // Options are steps of the pane: they work without the plugin.
    config_step(&mut session, &plugins, Step::AddOption).unwrap();
}

#[test]
fn generating_the_pages_is_one_step_and_a_problem_changes_nothing() {
    let mut session = configured();
    let lib = library();
    let before = project(&session);
    let g = one_step(&mut session, "generate_pages", |s| generate_pages(s, &lib)).unwrap();
    assert_eq!((g.removed, g.pages.len()), (0, 2));
    session.undo();
    assert_eq!(project(&session), before);
    // A rule that names a macro the library lacks.
    let mut cfg = session.prj.configuration.clone();
    cfg.rules.push(rule("Missing", "", ""));
    open_configuration(&mut session, cfg).unwrap();
    session.commit(true);
    let error = refused(&mut session, |s| generate_pages(s, &lib));
    assert!(error.contains("Missing"), "{error}");
}

#[test]
fn a_rule_added_after_drawing_is_one_step_and_drawing_again_writes_nothing() {
    let (ctx, mut app) = app();
    draw(&ctx, &mut app);
    let rules = app.session.prj.configuration.rules.len();
    let rev = app.session.history.rev;
    config_step(&mut app.session, &app.plugins, Step::AddRule("Control".into())).unwrap();
    assert_eq!(app.session.prj.configuration.rules.len(), rules + 1);
    assert_eq!(app.session.history.rev, rev + 1);
    draw(&ctx, &mut app);
    assert_eq!(app.session.history.rev, rev + 1);
}

#[test]
fn the_pane_with_the_plugin_switched_off_draws_and_writes_nothing() {
    let (ctx, mut app) = app();
    app.plugins.set_enabled("configurator", false);
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    for _ in 0..2 {
        draw(&ctx, &mut app);
    }
    assert_eq!((app.session.history.rev, app.session.prj.writes()), (rev, writes));
    assert!(!app.session.has_open_ops());
}

#[test]
fn the_pane_runs_its_clicks_without_the_app_and_gives_back_the_rest() {
    use super::super::test_steps::click;
    let (ctx, plugins, lib) = (egui::Context::default(), Plugins::new(Vec::<String>::new()), library());
    let mut session = configured();
    let out = one_step(&mut session, "add_config_option", |s| click(&ctx, tr("Option"), |ui| config_pane(s, &plugins, &lib, ui)));
    assert!(out.told.is_empty() && !out.generated);
    let out = one_step(&mut session, "generate_pages", |s| click(&ctx, tr("Generate pages"), |ui| config_pane(s, &plugins, &lib, ui)));
    assert!(matches!(out.told[..], [Ok(_)]) && out.generated);
}
