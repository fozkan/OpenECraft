use super::*;
use super::super::tests::opened_demo;
use super::super::test_steps::project;
// uses of the module
use crate::session::Session;

#[test]
fn drawing_the_pane_writes_nothing() {
    let (ctx, mut app) = opened_demo();
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    let before = project(&app.session);
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 900.))), ..Default::default() }, |ui| {
            app.wires_body(ui);
        })
        .drop_without_applying_deltas();
    }
    assert_eq!((app.session.history.rev, app.session.prj.writes()), (rev, writes));
    assert!(!app.session.has_open_ops());
    assert_eq!(project(&app.session), before);
}

#[test]
fn clicking_is_one_step_when_the_gesture_ends() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let before = project(&session);
    let rev = session.history.rev;
    for (jump, tee) in [(JumpStyle::Arc, TeeStyle::Dot), (JumpStyle::Bridge, TeeStyle::LargeDot)] {
        let mut s = session.prj.wire_settings.clone();
        s.jump = jump;
        s.tee = tee;
        s.reroute = true;
        open_wire_settings(&mut session, s).unwrap();
    }
    assert_eq!(session.history.rev, rev, "still open");
    session.commit(true);
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    let after = project(&session);
    assert_eq!((session.prj.wire_settings.jump, session.prj.wire_settings.tee, session.prj.wire_settings.reroute), (JumpStyle::Bridge, TeeStyle::LargeDot, true));
    session.undo();
    assert_eq!(project(&session), before);
    session.redo();
    assert_eq!(project(&session), after);
}

#[test]
fn the_same_settings_again_are_no_edit_and_a_change_back_leaves_no_step() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let rev = session.history.rev;
    let same = session.prj.wire_settings.clone();
    open_wire_settings(&mut session, same.clone()).unwrap();
    assert!(!session.has_open_ops());
    let mut s = same.clone();
    s.reroute = !s.reroute;
    open_wire_settings(&mut session, s).unwrap();
    assert!(session.has_open_ops());
    open_wire_settings(&mut session, same).unwrap();
    session.commit(true);
    assert_eq!(session.history.rev, rev);
}

/// F09.6: changed rules for the ends of cables are one step that comes back with undo.
#[test]
fn the_rules_for_the_ends_of_cables_are_one_step() {
    use openecraft_core::model::cable_ends::EndRules;
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let before = project(&session);
    let rev = session.history.rev;
    let mut s = session.prj.wire_settings.clone();
    // A project of before the rules has none; one click takes those of a new project.
    assert!(s.cable_ends.is_empty());
    s.cable_ends = EndRules::standard();
    open_wire_settings(&mut session, s.clone()).unwrap();
    s.cable_ends.0.swap(0, 3);
    open_wire_settings(&mut session, s.clone()).unwrap();
    s.cable_ends.0.pop();
    open_wire_settings(&mut session, s.clone()).unwrap();
    session.commit(true);
    assert_eq!((session.history.rev, &session.prj.wire_settings.cable_ends), (rev + 1, &s.cable_ends));
    session.undo();
    assert!(session.prj.wire_settings.cable_ends.is_empty());
    assert_eq!(project(&session), before);
}

/// F09.10: choosing feet for the lengths of cables is one step and changes no cable.
#[test]
fn the_unit_of_cable_lengths_is_one_step() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let (rev, before) = (session.history.rev, project(&session));
    let mut s = session.prj.wire_settings.clone();
    s.cable_length_unit = CableLengthUnit::Foot;
    open_wire_settings(&mut session, s.clone()).unwrap();
    session.commit(true);
    assert_eq!((session.history.rev, &session.prj.wire_settings), (rev + 1, &s));
    session.undo();
    assert_eq!(project(&session), before);
}

/// F09.1: the colour cable cores are drawn in is one step.
#[test]
fn the_colour_of_cable_cores_is_one_step() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let (rev, before) = (session.history.rev, project(&session));
    let mut s = session.prj.wire_settings.clone();
    s.core_colors = CoreColors::Potential;
    open_wire_settings(&mut session, s.clone()).unwrap();
    session.commit(true);
    assert_eq!((session.history.rev, &session.prj.wire_settings), (rev + 1, &s));
    session.undo();
    assert_eq!(project(&session), before);
}

/// F09.10: choosing a standard cable brings its part along, in one step.
#[test]
fn the_standard_cable_is_one_step_with_its_part() {
    let (_, mut app) = opened_demo();
    let part = openecraft_core::parts::Part { number: "STD-3".into(), group: "Cables".into(), tech_data: "Cores: BN BU GNYE".into(), ..Default::default() };
    app.parts_db.push(part);
    let before = project(&app.session);
    set_standard_cable(&mut app.session, &app.parts_db, "STD-3").unwrap();
    assert_eq!(openecraft_core::core_rules::standard_cable(&app.session.prj).map(|p| p.number.clone()).as_deref(), Some("STD-3"));
    app.session.undo();
    assert_eq!(project(&app.session), before);
}

/// F06.13: the rules for the wiring order are one step; the table draws a rule of each way.
#[test]
fn the_rules_for_the_wiring_order_are_one_step() {
    use openecraft_core::model::wiring_rules::{Shape, WiringRule};
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let before = project(&session);
    let mut s = session.prj.wire_settings.clone();
    s.wiring_rules.0.extend(Shape::ALL.map(|shape| WiringRule { shape, ..Default::default() }));
    let given = s.wiring_rules.clone();
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput::default(), |ui| wiring_rules(ui, &mut s.wiring_rules)).drop_without_applying_deltas();
    assert_eq!(s.wiring_rules, given, "drawing changes nothing");
    open_wire_settings(&mut session, s).unwrap();
    session.commit(true);
    assert_eq!(session.prj.wire_settings.wiring_rules, given);
    session.undo();
    assert_eq!(project(&session), before);
}
