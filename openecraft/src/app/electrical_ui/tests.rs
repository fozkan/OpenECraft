use super::*;
use super::super::tests::opened_demo;
// uses of the module
use openecraft_i18n::tr;
use super::super::App;
use openecraft_core::rules::{self, RuleSet};

fn act(app: &mut App, a: Action) {
    electrical_action(&mut app.session, &mut app.electrical_ui, a);
}

/// Draws the pane once with the tab `tab`.
fn draw(ctx: &egui::Context, app: &mut App, tab: Tab) {
    app.electrical_ui.tab = tab;
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| {
        electrical_pane(&mut app.session, &mut app.electrical_ui, ui);
    })
    .drop_without_applying_deltas();
}

#[test]
fn the_pane_writes_one_undo_step_per_action() {
    let (_, mut app) = opened_demo();
    let start = app.session.prj.electrical.clone();
    // Typing over several frames: the edit stays open until the commit.
    for v in [401.0, 402.0] {
        let mut el = app.session.prj.electrical.clone();
        el.supply.voltage = v;
        open_electrical(&mut app.session, el);
    }
    // An action before that commit: the typing becomes a step of its own first.
    act(&mut app, Action::AddCoordination);
    let typed = app.session.prj.electrical.clone();
    assert_eq!(typed.coordination.len(), start.coordination.len() + 1);
    act(&mut app, Action::RemoveCoordination(typed.coordination.len() - 1));
    act(&mut app, Action::AddSafety);
    act(&mut app, Action::AddSubsystem(0));
    assert_eq!(app.session.prj.electrical.safety[0].subsystems.len(), 4);
    act(&mut app, Action::RemoveSubsystem(0, 0));
    assert_eq!(app.session.prj.electrical.safety[0].subsystems[0].name, tr("Logic"));
    act(&mut app, Action::RemoveSafety(0));
    let id = rules::library()[0].id.clone();
    act(&mut app, Action::Library(id.clone(), true));
    assert!(app.session.prj.electrical.standards.contains(&id));
    act(&mut app, Action::AddRuleSet);
    let ri = app.session.prj.electrical.rule_sets.len() - 1;
    assert_eq!(app.electrical_ui.rule_set, Some(ri));
    act(&mut app, Action::AddCheck(ri));
    act(&mut app, Action::AddCondition(ri, 0));
    assert_eq!(app.session.prj.electrical.rule_sets[ri].checks[0].when.len(), 1);
    act(&mut app, Action::RemoveCondition(ri, 0, 0));
    act(&mut app, Action::RemoveCheck(ri, 0));
    act(&mut app, Action::RemoveRuleSet(ri));
    assert_eq!(app.electrical_ui.rule_set, None);
    // Each of the 12 actions after the first one step: undo walks back through them.
    for _ in 0..12 {
        app.session.undo();
    }
    assert_eq!(app.session.prj.electrical, typed);
    app.session.undo();
    assert_eq!(app.session.prj.electrical.supply.voltage, 402.0);
    assert_eq!(app.session.prj.electrical.coordination, start.coordination);
    app.session.undo();
    assert_eq!(app.session.prj.electrical, start);
}

#[test]
fn an_action_on_a_missing_item_writes_nothing() {
    let (_, mut app) = opened_demo();
    let rev = app.session.history.rev;
    for a in [Action::RemoveCoordination(99), Action::RemoveSafety(99), Action::AddSubsystem(99), Action::RemoveSubsystem(99, 0), Action::RemoveRuleSet(99), Action::RuleSetActive(99, false), Action::AddCheck(99), Action::RemoveCheck(99, 0), Action::AddCondition(99, 0), Action::RemoveCondition(99, 0, 0)] {
        act(&mut app, a);
    }
    assert_eq!(app.session.history.rev, rev);
}

#[test]
fn switching_a_rule_set_is_a_named_step_like_a_library() {
    let (_, mut app) = opened_demo();
    act(&mut app, Action::AddRuleSet);
    assert!(app.session.prj.electrical.rule_sets[0].active);
    act(&mut app, Action::RuleSetActive(0, false));
    assert!(!app.session.prj.electrical.rule_sets[0].active);
    assert_eq!(app.session.history.log().entries().last().unwrap().txn.command, "rule_sets");
    app.session.undo();
    assert!(app.session.prj.electrical.rule_sets[0].active);
}

#[test]
fn imported_rule_sets_are_one_step_and_replace_those_of_their_name() {
    let (ctx, mut app) = opened_demo();
    act(&mut app, Action::AddRuleSet);
    let before = app.session.prj.electrical.clone();
    let name = before.rule_sets[0].name.clone();
    let text = rules::export(&[RuleSet { name: name.clone(), source: "customer".into(), ..Default::default() }, RuleSet { name: "Other".into(), ..Default::default() }]);
    app.import_rule_sets(&ctx, &text);
    let sets = &app.session.prj.electrical.rule_sets;
    assert_eq!(sets.len(), 2);
    assert_eq!((sets[0].name.as_str(), sets[0].source.as_str()), (name.as_str(), "customer"));
    app.session.undo();
    assert_eq!(app.session.prj.electrical, before);
}

#[test]
fn the_pane_works_with_the_plugin_switched_off() {
    let (_, mut app) = opened_demo();
    app.plugins.set_enabled("electrical", false);
    act(&mut app, Action::AddSafety);
    assert_eq!(app.session.prj.electrical.safety.len(), 1);
}

#[test]
fn showing_the_pane_writes_nothing() {
    let (ctx, mut app) = opened_demo();
    act(&mut app, Action::AddSafety);
    act(&mut app, Action::AddCoordination);
    act(&mut app, Action::AddRuleSet);
    act(&mut app, Action::AddCheck(0));
    act(&mut app, Action::AddCondition(0, 0));
    // A limit switched off by an imported rule set stays as it is while shown.
    let mut el = app.session.prj.electrical.clone();
    el.rule_sets[0].limits.surge_protection = Some(false);
    electrical_step(&mut app.session, "rule_sets", |e| *e = el);
    let shown = app.session.prj.electrical.clone();
    for tab in [Tab::Supply, Tab::ShortCircuit, Tab::Loads, Tab::Safety, Tab::Rules] {
        draw(&ctx, &mut app, tab);
        assert!(!app.session.has_open_ops(), "{tab:?}");
    }
    assert_eq!(app.session.prj.electrical, shown);
}

#[test]
fn a_limit_switched_off_stays_while_shown() {
    let ctx = egui::Context::default();
    let mut v = Some(false);
    ctx.run_ui(egui::RawInput::default(), |ui| {
        egui::Grid::new("t").show(ui, |ui| limit_flag(ui, "x", &mut v));
    })
    .drop_without_applying_deltas();
    assert_eq!(v, Some(false));
}

#[test]
fn undo_from_the_ribbon_drops_an_open_edit_of_a_fresh_project() {
    use crate::commands::Cmd;
    let (ctx, mut app) = opened_demo();
    assert!(!app.session.history.can_undo());
    let start = app.session.prj.electrical.clone();
    let mut el = start.clone();
    el.supply.voltage = 230.0;
    open_electrical(&mut app.session, el);
    let rev = app.session.history.rev;
    assert!(app.cmd_enabled(Cmd::Undo), "Undo is offered for the open edit");
    app.run(&ctx, Cmd::Undo);
    assert_eq!(app.session.prj.electrical, start);
    assert!(!app.session.has_open_ops());
    assert!(app.session.history.rev > rev, "a new revision for the caches");
    assert!(!app.cmd_enabled(Cmd::Undo));
    app.session.commit(true);
    assert_eq!(app.session.prj.electrical, start);
    assert!(!app.session.history.can_undo(), "no step of the dropped edit");
}

#[test]
fn a_rule_set_added_after_a_removal_gets_a_name_of_its_own_and_the_others_keep_their_ids() {
    let (_, mut app) = opened_demo();
    let n = app.session.prj.electrical.rule_sets.len();
    act(&mut app, Action::AddRuleSet);
    act(&mut app, Action::AddRuleSet);
    let (first, second) = (app.session.prj.electrical.rule_sets[n].name.clone(), app.session.prj.electrical.rule_sets[n + 1].name.clone());
    let id = app.session.prj.library_id("rule_set", &second);
    act(&mut app, Action::RemoveRuleSet(n));
    act(&mut app, Action::AddRuleSet);
    let names: Vec<String> = app.session.prj.electrical.rule_sets[n..].iter().map(|r| r.name.clone()).collect();
    assert_eq!(names, [second.clone(), first]);
    // Unique names: each rule set is a library file with an ID of its own, the second keeps its ID.
    assert_eq!(app.session.prj.library_id("rule_set", &second), id);
    assert_ne!(app.session.prj.library_id("rule_set", &names[1]), id);
}

#[test]
fn the_pane_runs_its_clicks_without_the_app_and_gives_back_the_rest() {
    use super::super::test_steps::{click, one_step, project};
    use openecraft_core::model::ReportKind;
    let ctx = egui::Context::default();
    let mut session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    let mut st = ElectricalUi { tab: Tab::ShortCircuit, ..Default::default() };
    let before = project(&session);
    let out = click(&ctx, tr("Report"), |ui| electrical_pane(&mut session, &mut st, ui));
    assert_eq!(out.report, Some(ReportKind::ShortCircuit.into()));
    assert_eq!(project(&session), before);
    let out = one_step(&mut session, "coordination_table", |s| click(&ctx, tr("Entry"), |ui| electrical_pane(s, &mut st, ui)));
    assert!(out.report.is_none() && out.jump.is_none() && !out.import && out.export.is_none());
    st.tab = Tab::Rules;
    assert!(click(&ctx, tr("Import…"), |ui| electrical_pane(&mut session, &mut st, ui)).import);
    one_step(&mut session, "rule_sets", |s| click(&ctx, tr("Rule set"), |ui| electrical_pane(s, &mut st, ui)));
    assert_eq!(st.rule_set, Some(0));
    let out = click(&ctx, tr("Export…"), |ui| electrical_pane(&mut session, &mut st, ui));
    assert_eq!(rules::import(&out.export.expect("the rule sets")).unwrap(), session.prj.electrical.rule_sets);
}

/// The rows of the subsystems stand inside the card of their safety function, the conditions inside their check.
#[test]
fn the_menu_of_a_row_inside_a_card_deletes_that_row_only() {
    use super::super::test_steps::{choose, row_menu};
    use openecraft_core::model::safety::{SafetyFunction, Subsystem};
    let mut prj = openecraft_core::sample::demo_project();
    let part = |name: &str| Subsystem { name: name.into(), ..Default::default() };
    prj.electrical.safety = vec![SafetyFunction { name: "Stop".into(), subsystems: vec![part("Sensor"), part("Contactor")], ..Default::default() }];
    let mut session = crate::session::Session::new(prj, None);
    let mut st = ElectricalUi { tab: Tab::Safety, ..Default::default() };
    let ctx = egui::Context::default();
    let mut pane = |ui: &mut egui::Ui| {
        electrical_pane(&mut session, &mut st, ui);
        session.prj.electrical.safety.iter().map(|f| f.subsystems.iter().map(|s| s.name.clone()).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    assert_eq!(row_menu(&ctx, "Contactor", 0, &mut pane), [tr("Delete")]);
    assert_eq!(choose(&ctx, tr("Delete"), &mut pane).last(), Some(&vec![vec!["Sensor".to_string()]]));
    // The card has the button for one more subsystem too.
    assert_eq!(row_menu(&ctx, "Stop", 0, &mut pane), [tr("Delete"), tr("Subsystem")]);
    assert_eq!(choose(&ctx, tr("Delete"), &mut pane).last(), Some(&Vec::new()));
}
