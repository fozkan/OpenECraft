use super::*;
// uses of the module
use super::super::App;
use super::super::test_steps::{one_step, project, refused};
use crate::session::Session;
use openecraft_i18n::tr;
use configurations::{configuration_step, Act};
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

/// The pane as the dock draws it.
fn draw_pane(app: &mut App, ui: &mut egui::Ui) {
    let held = app.pages_held_by_others();
    let mut configurations = Configurations { state: &mut app.config_ui.configurations, window: app.current, held: &held };
    let out = config_pane(&mut app.session, &app.plugins, &app.macro_lib, &mut configurations, ui);
    app.configurator_asked(ui.ctx(), out);
}

fn draw(ctx: &egui::Context, app: &mut App) {
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| {
        draw_pane(app, ui);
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
    let (mut state, held) = (configurations::State::default(), Default::default());
    let mut pane = |s: &mut Session, ui: &mut egui::Ui| config_pane(s, &plugins, &lib, &mut Configurations { state: &mut state, window: 0, held: &held }, ui);
    let out = one_step(&mut session, "add_config_option", |s| click(&ctx, tr("Option"), |ui| pane(s, ui)));
    assert!(out.told.is_empty() && !out.generated);
    let out = one_step(&mut session, "generate_pages", |s| click(&ctx, tr("Generate pages"), |ui| pane(s, ui)));
    assert!(matches!(out.told[..], [Ok(_)]) && out.generated);
}

/// An empty project beside the macros of the example pump station.
fn station_app() -> (egui::Context, App) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::model::Project::new_default(), None);
    let example = openecraft_core::sample::example("configured_pump_station").unwrap();
    app.macro_lib = MacroLibrary { macros: example.component_classes.iter().map(|m| (**m).clone()).collect() };
    (ctx, app)
}

/// The texts of a frame of the pane with `events`, with their places.
fn frame(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) -> Vec<(String, egui::Rect)> {
    fn find(shape: &egui::Shape, at: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(t) => at.push((t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()))),
            egui::Shape::Vec(v) => v.iter().for_each(|s| find(s, at)),
            _ => {}
        }
    }
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 1600.))), events, ..Default::default() };
    let mut full = ctx.run_ui(input, |ui| draw_pane(app, ui));
    let mut at = Vec::new();
    full.shapes.iter().for_each(|c| find(&c.shape, &mut at));
    full.textures_delta.clear();
    at
}

/// The texts of the pane once it has settled.
fn texts(ctx: &egui::Context, app: &mut App) -> Vec<(String, egui::Rect)> {
    (0..4).map(|_| frame(ctx, app, Vec::new())).last().unwrap()
}

fn shows(ctx: &egui::Context, app: &mut App, start: &str) -> bool {
    texts(ctx, app).iter().any(|(text, _)| text.starts_with(start))
}

fn click_at(ctx: &egui::Context, app: &mut App, pos: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(ctx, app, vec![egui::Event::PointerMoved(pos), button(true)]);
    frame(ctx, app, vec![button(false)]);
}

/// Clicks the last text `text`: in an open list its entry, which is drawn above the pane.
fn click(ctx: &egui::Context, app: &mut App, text: &str) {
    let found = texts(ctx, app);
    let at = found.iter().rev().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text} is not in {found:?}")).1;
    click_at(ctx, app, at.center());
}

/// Clicks `text` and checks that it made one undo step of this name.
fn click_step(ctx: &egui::Context, app: &mut App, text: &str, step: &str) {
    let rev = app.session.history.rev;
    click(ctx, app, text);
    assert_eq!((app.session.history.rev, super::super::test_steps::last_step(&app.session).as_str()), (rev + 1, step), "{:?}", app.messages.last().map(|m| &m.text));
}

fn components(app: &App) -> Vec<&str> {
    app.session.prj.pages.iter().map(|p| p.made_by.as_ref().map_or("-", |by| by.path.as_str())).collect()
}

/// The page of a component of the only configuration.
fn page<'a>(app: &'a App, path: &str) -> &'a openecraft_core::model::Page {
    app.session.prj.pages.iter().find(|p| p.made_by.as_ref().is_some_and(|by| by.path == path)).unwrap()
}

/// Another text on the page of the component, as a user types it.
fn edit_function_text(app: &mut App, path: &str) {
    let id = page(app, path).id;
    super::super::edit_copy(&mut app.session, "test", |prj| {
        let page = prj.pages.iter_mut().find(|p| p.id == id).unwrap();
        page.symbols.iter_mut().find(|s| s.tag.ends_with("-Q1")).unwrap().function_text = "Kitchen pump".into();
        Ok(())
    })
    .unwrap();
}

fn feeder_text<'a>(app: &'a App, path: &str) -> &'a str {
    &page(app, path).symbols.iter().find(|s| s.tag.ends_with("-Q1")).unwrap().function_text
}

/// A click on a button leaves the field typed in: both are done, the values first.
#[test]
fn a_value_typed_before_a_click_is_used_by_it() {
    let (ctx, mut app) = station_app();
    for p in app.macro_lib.macros.iter_mut().flat_map(|m| &mut m.parameters).filter(|p| p.name == "pumps") {
        p.values.clear();
    }
    click(&ctx, &mut app, "New configuration");
    let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    click(&ctx, &mut app, "2");
    frame(&ctx, &mut app, vec![key(egui::Key::End), key(egui::Key::Backspace), egui::Event::Text("3".into())]);
    let rev = app.session.history.rev;
    click(&ctx, &mut app, "Generate");
    assert_eq!(app.session.prj.configuration.instances[0].values["pumps"], "3");
    assert_eq!((components(&app), app.session.history.rev), (vec!["-", "supply", "pump[1]", "pump[2]", "pump[3]"], rev + 2));
}

/// The plan of the project before is none of the one opened after it.
#[test]
fn another_project_starts_without_a_plan() {
    let (ctx, mut app) = station_app();
    click(&ctx, &mut app, "New configuration");
    assert!(shows(&ctx, &mut app, "Pages to insert"));
    let copy = project(&app.session);
    app.replace_project(copy, None);
    assert!(shows(&ctx, &mut app, "Generate") && !shows(&ctx, &mut app, "Pages to insert"));
}

/// What is asked of roadmap 2.24 PR 9, all of it by clicks in the pane.
#[test]
fn a_pump_station_is_made_generated_changed_planned_and_generated_again() {
    let (ctx, mut app) = station_app();
    click_step(&ctx, &mut app, "New configuration", "create_config_instance");
    assert_eq!(app.session.prj.configuration.instances[0].name, "Pump station");
    // A new one shows at once what it would make; that writes nothing.
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    assert!(shows(&ctx, &mut app, "Pages to insert: supply (2), pump[1] (3), pump[2] (4)"));
    assert_eq!((app.session.history.rev, app.session.prj.writes(), app.session.has_open_ops()), (rev, writes, false));
    click_step(&ctx, &mut app, "Generate", "generate_configuration");
    assert_eq!(components(&app), ["-", "supply", "pump[1]", "pump[2]"]);
    assert!(shows(&ctx, &mut app, "The pages fit the configuration"));
    let before = project(&app.session);

    click(&ctx, &mut app, "2");
    click_step(&ctx, &mut app, "3", "set_config_values");
    assert_eq!(app.session.prj.configuration.instances[0].values["pumps"], "3");
    assert!(shows(&ctx, &mut app, "Pages to insert: pump[3] (5)"));
    assert_eq!(components(&app).len(), 4, "the plan changes nothing");
    click_step(&ctx, &mut app, "Generate", "generate_configuration");
    assert_eq!(components(&app), ["-", "supply", "pump[1]", "pump[2]", "pump[3]"]);
    assert_eq!(app.session.prj.pages[..4], before.pages[..4]);
    assert!(shows(&ctx, &mut app, "The pages fit the configuration"));
    app.session.undo();
    app.session.undo();
    assert_eq!(project(&app.session), before);
    assert!(shows(&ctx, &mut app, "The project has changed since this plan was made"));
}

#[test]
fn the_switch_of_a_component_pins_it_and_the_arrow_takes_the_pin_away() {
    let (ctx, mut app) = station_app();
    click(&ctx, &mut app, "New configuration");
    click(&ctx, &mut app, "Generate");
    let at = |ctx: &egui::Context, app: &mut App, text: &str| texts(ctx, app).iter().rev().find(|(t, _)| t == text).unwrap().1;
    let label = at(&ctx, &mut app, "pump[2]");
    click_at(&ctx, &mut app, egui::pos2(label.left() - 16.0, label.center().y));
    assert_eq!(app.session.prj.configuration.instances[0].pins["pump[2]"], openecraft_core::model::config::Pin::Off);
    assert!(shows(&ctx, &mut app, "Pages to delete: pump[2] (4)"));
    let name = texts(&ctx, &mut app).iter().filter(|(t, r)| t == "Pump feeder" && (r.center().y - label.center().y).abs() < 4.0).map(|(_, r)| *r).next().unwrap();
    click_at(&ctx, &mut app, egui::pos2(name.right() + 18.0, name.center().y));
    assert!(app.session.prj.configuration.instances[0].pins.is_empty());
    assert!(shows(&ctx, &mut app, "The pages fit the configuration"));
}

#[test]
fn what_was_changed_by_hand_is_listed_and_replaced_or_made_the_users() {
    let (ctx, mut app) = station_app();
    click(&ctx, &mut app, "New configuration");
    click(&ctx, &mut app, "Generate");
    edit_function_text(&mut app, "pump[2]");
    click(&ctx, &mut app, "0.75");
    click(&ctx, &mut app, "1.5");
    assert!(shows(&ctx, &mut app, "Changed by hand and stays"));
    // The page shown stays the one shown.
    app.session.page = 3;
    click_step(&ctx, &mut app, "Generate", "generate_configuration");
    assert_eq!((app.session.page, feeder_text(&app, "pump[1]"), feeder_text(&app, "pump[2]")), (3, "Pump 1", "Kitchen pump"));
    assert!(shows(&ctx, &mut app, "Changed by hand and stays"), "listed until somebody decides");

    click_step(&ctx, &mut app, "Replace", "generate_configuration");
    assert_eq!(feeder_text(&app, "pump[2]"), "Pump 2");
    assert!(app.messages.last().unwrap().text.contains("Kitchen pump"), "{}", app.messages.last().unwrap().text);
    assert!(shows(&ctx, &mut app, "The pages fit the configuration"));
    app.session.undo();
    click(&ctx, &mut app, "Show plan");
    click_step(&ctx, &mut app, "Make it mine", "detach_generated");
    assert_eq!(feeder_text(&app, "pump[2]"), "Kitchen pump");
    assert!(shows(&ctx, &mut app, "The pages fit the configuration"));
}

#[test]
fn a_page_another_user_has_locked_stays_as_it_is_and_is_listed() {
    let (ctx, mut app) = station_app();
    click(&ctx, &mut app, "New configuration");
    click(&ctx, &mut app, "Generate");
    let id = app.session.prj.configuration.instances[0].id;
    let first = page(&app, "pump[1]").clone();
    let session = openecraft_core::collab::Session { user: "ben".into(), session: "s1".into() };
    app.remote.shared = Some(openecraft_core::collab::Shared::open("plant", openecraft_core::collab::Opened { session, ..Default::default() }).0);
    let lock = openecraft_core::collab::Lock { target: openecraft_core::collab::Target::Page(first.id), user: "anna".into(), session: "s2".into() };
    app.remote.shared.as_mut().unwrap().locks.push(lock);
    click(&ctx, &mut app, "0.75");
    click(&ctx, &mut app, "1.5");
    assert!(shows(&ctx, &mut app, "Another user has locked the page"));
    click_step(&ctx, &mut app, "Generate", "generate_configuration");
    assert_eq!(*page(&app, "pump[1]"), first);
    assert_eq!(page(&app, "pump[2]").generated_box().unwrap().variant, "SD");
    // Nor is it replaced, taken out or deleted.
    click(&ctx, &mut app, "Replace");
    assert_eq!(*page(&app, "pump[1]"), first);
    let held = app.pages_held_by_others();
    let lib = MacroLibrary::default();
    let mut st = configurations::State::default();
    for act in [Act::Detach(openecraft_core::config::instances::Object { page: first.id, child: None }), Act::Delete(id, openecraft_core::config::instances::Pages::Delete), Act::Delete(id, openecraft_core::config::instances::Pages::Keep)] {
        let error = refused(&mut app.session, |s| configuration_step(s, &app.plugins, &lib, &held, &mut st, act.clone()));
        assert!(error.contains("Another user"), "{error}");
    }
}

#[test]
fn the_rules_are_converted_in_the_pane() {
    let (ctx, mut app) = app();
    super::generate_pages(&mut app.session, &app.macro_lib).unwrap();
    let pages = app.session.prj.pages.len();
    click_step(&ctx, &mut app, "Convert to a configuration", "convert_configurator");
    let cfg = &app.session.prj.configuration;
    assert_eq!((cfg.rules.len(), cfg.instances.len(), app.session.prj.pages.len()), (0, 1, pages));
    assert!(shows(&ctx, &mut app, "The pages fit the configuration"));
}
