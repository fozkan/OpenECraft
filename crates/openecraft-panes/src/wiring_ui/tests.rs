use super::*;
use crate::test_steps::{last_step, project, refused, text_sizes, texts_seen};

#[test]
fn filters_split_the_checklist() {
    assert!(Filter::Todo.shows(Status::Open) && Filter::Todo.shows(Status::Changed) && Filter::Todo.shows(Status::Problem));
    assert!(!Filter::Todo.shows(Status::Done));
    assert!(Filter::Wired.shows(Status::Done) && Filter::Wired.shows(Status::Changed));
    assert!(!Filter::Wired.shows(Status::Open) && !Filter::Wired.shows(Status::Problem));
    // One end is still to be connected, and a lock is not the end of the work.
    let half = Status::OneEnd(Side::From);
    let all = [Status::Open, half, Status::OneEndChanged(Side::To), Status::Locked, Status::Done, Status::Changed, Status::Problem];
    assert!([half, Status::OneEndChanged(Side::To), Status::Locked].into_iter().all(|s| Filter::Todo.shows(s) && !Filter::Wired.shows(s)));
    let changed: Vec<Status> = all.into_iter().filter(|s| Filter::Changed.shows(*s)).collect();
    assert_eq!(changed, [Status::OneEndChanged(Side::To), Status::Changed]);
    assert!(all.into_iter().all(|s| Filter::All.shows(s)));
}

#[test]
fn every_status_has_its_own_icon() {
    let badges: std::collections::BTreeSet<StepBadge> = [Status::Open, Status::OneEnd(Side::To), Status::Locked, Status::Done, Status::Changed, Status::Problem].into_iter().map(badge_of).collect();
    assert_eq!(badges.len(), 6);
}


/// The demo with its analysis: it has routed wires.
fn demo(prj: Project) -> Session {
    let mut session = Session::new(prj, None);
    session.analysis = Analysis::build(&session.prj);
    assert!(session.analysis.wiring.len() > 1, "the demo has routed wires");
    session
}

/// Runs `f`, checks that it wrote one undo step named `command` that takes the project back exactly, and redoes it.
fn one_step(session: &mut Session, command: &str, f: impl FnOnce(&mut Session) -> Result<(), String>) -> Project {
    let before = project(session);
    let rev = session.history.rev;
    f(session).unwrap();
    session.commit(true);
    let after = project(session);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!(last_step(session), command);
    session.undo();
    assert_eq!(project(session), before);
    session.redo();
    assert_eq!(project(session), after);
    after
}

fn frame(f: impl FnMut(&mut egui::Ui)) {
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 900.))), ..Default::default() }, f)
        .drop_without_applying_deltas();
}

/// Draws the checklist and the workbench twice and checks that they asked for nothing and wrote nothing.
fn drawing_twice_writes_nothing(prj: Project) {
    let session = demo(prj);
    let (mut st, mut panel) = (WiringUi { filter: Filter::All, ..Default::default() }, PanelUi::default());
    st.sync(&session.prj, &session.analysis, &mut panel);
    assert!(st.current.is_some(), "a wire to wire is the current one");
    let (rev, writes) = (session.history.rev, session.prj.writes());
    for _ in 0..2 {
        frame(|ui| {
            assert_eq!(st.checklist(ui, &session.prj, &session.analysis, &mut panel), vec![]);
            assert_eq!(st.workbench(ui, &session.prj, &session.analysis, &mut panel), vec![]);
        });
    }
    assert_eq!((session.history.rev, session.prj.writes(), session.has_open_ops()), (rev, writes, false));
}

#[test]
fn drawing_the_checklist_and_the_workbench_twice_writes_nothing() {
    drawing_twice_writes_nothing(openecraft_core::sample::demo_project());
}

#[test]
fn a_cable_length_that_is_no_number_is_no_edit_of_the_3d_view() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.cables.first_mut().expect("the demo has cables").length = f32::NAN;
    drawing_twice_writes_nothing(prj);
}

#[test]
fn a_mark_is_one_step_on_a_copy_from_the_wires_of_the_analysis_and_goes_on_with_the_next_wire() {
    let mut session = demo(openecraft_core::sample::demo_project());
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    st.sync(&session.prj, &session.analysis, &mut panel);
    let steps = st.steps(&session.prj, &session.analysis);
    let (wire, next) = (steps[0].wire, steps[1].wire);
    let w = session.analysis.wiring[wire].clone();
    assert_eq!(st.current, Some(w.key()));
    // Not the command `mark_wire`, which analyses the project anew: the step of the pane, from the wire it holds.
    let mut held = session.analysis.wiring.clone();
    held[wire].color = "held".into();
    session.analysis.wiring = held;
    let mark = |state, note: &str, advance| Action::Mark { wire, key: w.key(), state, note: note.into(), advance };
    let after = one_step(&mut session, "set_wire_mark", |se| st.apply(se, &mut panel, mark(State::Wired, " ok ", true)));
    let m = wiring::mark_of(&after, &w).unwrap();
    assert_eq!((m.mark, m.note.as_str(), m.color.as_str()), (Mark::Done, "ok", "held"));
    assert_eq!(st.current, Some(session.analysis.wiring[next].key()), "the next open wire");
    let after = one_step(&mut session, "set_wire_mark", |se| st.apply(se, &mut panel, mark(State::Problem, "too short", true)));
    assert_eq!(wiring::mark_of(&after, &w).unwrap().mark, Mark::Problem);
    let after = one_step(&mut session, "set_wire_mark", |se| st.apply(se, &mut panel, mark(State::Open, "", false)));
    assert!(wiring::mark_of(&after, &w).is_none());
}

#[test]
fn a_mark_of_a_moved_row_follows_the_ends_and_one_of_a_removed_wire_is_refused() {
    let mut session = demo(openecraft_core::sample::demo_project());
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    let w = session.analysis.wiring[1].clone();
    let moved = Action::Mark { wire: 0, key: w.key(), state: State::Wired, note: String::new(), advance: false };
    let after = one_step(&mut session, "set_wire_mark", |se| st.apply(se, &mut panel, moved));
    assert!(wiring::mark_of(&after, &w).is_some());
    let current = st.current.clone();
    let gone = Action::Mark { wire: 1, key: ("-Z1:1".into(), "-Z1:2".into()), state: State::Wired, note: String::new(), advance: true };
    let error = refused(&mut session, |se| st.apply(se, &mut panel, gone));
    assert!(error.contains("No routed wire"), "{error}");
    assert_eq!(st.current, current);
}

#[test]
fn removing_old_marks_is_one_step_on_a_copy() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.wiring_marks.push(openecraft_core::wiring::WiringMark { from: "-Z1:1".into(), to: "-Z1:2".into(), mark: Mark::Done, note: String::new(), color: String::new(), cross_section: String::new(), number: String::new(), ..Default::default() });
    let mut session = demo(prj);
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    let after = one_step(&mut session, "remove_stale_wire_marks", |se| st.apply(se, &mut panel, Action::RemoveStale));
    assert!(after.wiring_marks.is_empty());
}

#[test]
fn a_mark_and_an_edit_of_the_3d_view_of_one_frame_both_stay() {
    let mut session = demo(openecraft_core::sample::demo_project());
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    let w = session.analysis.wiring[0].clone();
    let mut viewed = project(&session);
    let item = &mut viewed.layout.enclosures[0].items[0];
    item.x += 10.0;
    let x = item.x;
    let actions = [Action::Mark { wire: 0, key: w.key(), state: State::Wired, note: String::new(), advance: true }, Action::View(openecraft_core::engine::diff(&session.prj, &viewed))];
    for action in actions {
        st.apply(&mut session, &mut panel, action).unwrap();
    }
    session.commit(true);
    assert_eq!(session.prj.layout.enclosures[0].items[0].x, x);
    assert!(wiring::mark_of(&session.prj, &w).is_some());
}

/// Issue #811: the workbench writes in the text styles of the theme, as the other panes do; its title is a heading.
#[test]
fn the_workbench_writes_no_larger_than_a_heading() {
    let session = demo(openecraft_core::sample::demo_project());
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    st.sync(&session.prj, &session.analysis, &mut panel);
    assert!(st.current.is_some());
    let (sizes, heading) = text_sizes(|ui| {
        st.workbench(ui, &session.prj, &session.analysis, &mut panel);
    });
    assert!(sizes.iter().all(|&s| s <= heading), "{sizes:?} larger than the heading {heading}");
    assert!(sizes.contains(&heading), "the title is a heading");
}

/// Issue #1657: the list scrolls to a wire picked in the 2D or 3D view, unless the setting is off.
#[test]
fn the_checklist_scrolls_to_a_wire_picked_in_the_view() {
    let session = demo(openecraft_core::sample::demo_project());
    for follow in [true, false] {
        let (mut st, mut panel) = (WiringUi { filter: Filter::All, follow, ..Default::default() }, PanelUi::default());
        let steps = st.steps(&session.prj, &session.analysis);
        let last = &session.analysis.wiring[steps.last().unwrap().wire];
        let title = format!("{} – {}\n", last.from, last.to);
        let ctx = egui::Context::default();
        let mut seen = |panel: &mut PanelUi| {
            let texts = texts_seen(&ctx, |ui| {
                st.sync(&session.prj, &session.analysis, panel);
                st.checklist(ui, &session.prj, &session.analysis, panel);
            });
            assert_eq!(st.current, panel.selected_wire);
            texts.iter().any(|t| t.starts_with(&title))
        };
        assert!(!seen(&mut panel), "the last wire is below the list");
        panel.selected_wire = Some(last.key());
        assert_eq!(seen(&mut panel), follow);
    }
}

#[test]
fn a_chip_that_does_not_fit_the_row_begins_the_next() {
    // Issue #2800: it was squeezed into the rest of the row, one letter wide and as high as its text is long.
    let texts = ["Wire no. 12", "BK · 1.5 mm²", "Length 1250 mm", "-K1:13: strip 8 mm, ferrule 1.5 mm² (GEN.FER-1.5)", "Through the ducts", "Potential L1"];
    for width in [140.0, 300.0, 420.0, 600.0, 2000.0] {
        let (mut height, mut row, mut right) = (0.0, 0.0, 0.0);
        frame(|ui| {
            row = ui.text_style_height(&egui::TextStyle::Body) + 6.0;
            let area = ui.max_rect();
            let r = ui.scope_builder(egui::UiBuilder::new().max_rect(area.with_max_x(area.left() + width)), |ui| ui.horizontal_wrapped(|ui| texts.iter().for_each(|t| metric_chip(ui, t, false)))).response.rect;
            (height, right) = (r.height(), r.right() - area.left());
        });
        assert!(right <= width + 1.0, "{width}: {right}");
        // Each chip has at most a row of its own, the long one three on the narrowest.
        assert!(height <= (row + 8.0) * if width < 300.0 { 10.0 } else { 6.0 }, "{width}: {height}");
        assert!(width < 2000.0 || height < 2.0 * row, "one row: {height}");
    }
}

#[test]
fn a_code_selects_its_wire_and_the_next_one_when_it_comes_again() {
    let mut prj = openecraft_core::sample::demo_project();
    let an = Analysis::build(&prj);
    let hits = |code: &str| {
        let wires = workshop_code::wires(&prj, &an, code).into_iter().map(|i| an.wiring[i].key());
        wires.collect::<std::collections::BTreeSet<_>>()
    };
    let devices = an.wiring.iter().filter_map(|w| w.from.rsplit_once(':')).map(|(device, _)| device.to_string());
    let device = devices.max_by_key(|d| hits(d).len()).unwrap();
    let all = hits(&device);
    assert!(all.len() > 1);
    // The first of them is wired: it comes last.
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    let steps = st.steps(&prj, &an);
    let first = an.wiring[steps.iter().find(|s| all.contains(&an.wiring[s.wire].key())).unwrap().wire].clone();
    wiring::set_mark(&mut prj, &first, Some(Mark::Done), "");
    let mut seen = Vec::new();
    for _ in 0..all.len() {
        st.find(&prj, &an, &mut panel, &device);
        st.sync(&prj, &an, &mut panel);
        seen.push(st.current.clone().unwrap());
    }
    assert_eq!(seen.iter().cloned().collect::<std::collections::BTreeSet<_>>(), all);
    assert_eq!(seen.last(), Some(&first.key()));
    // A wire that is done is found too; the list keeps its filter.
    st.find(&prj, &an, &mut panel, &first.from);
    assert_eq!(st.filter, Filter::Todo);
    let current = st.current.clone();
    st.find(&prj, &an, &mut panel, "no such code");
    assert_eq!(st.current, current, "nothing has the code: the current wire stays");
}

#[test]
fn a_code_goes_to_another_enclosure_only_if_the_one_shown_has_no_wire_of_it() {
    let prj = openecraft_core::sample::demo_project();
    let mut an = Analysis::build(&prj);
    let wire = |enclosure, to: &str| RoutedWire { enclosure, legs: Vec::new(), from: "-K1:A1".into(), to: to.into(), ..an.wiring[0].clone() };
    an.wiring = vec![wire(0, "-X1:1"), wire(1, "-X1:2"), wire(1, "-X1:3")];
    let (mut st, mut panel) = (WiringUi { enclosure: Some(1), ..Default::default() }, PanelUi::default());
    let mut find = |code: &str| {
        st.find(&prj, &an, &mut panel, code);
        (st.current.clone().unwrap().1, st.enclosure)
    };
    assert_eq!(find("-K1"), ("-X1:2".to_string(), Some(1)));
    assert_eq!(find("-K1"), ("-X1:3".to_string(), Some(1)));
    assert_eq!(find("-K1"), ("-X1:1".to_string(), None));
}

#[test]
fn the_ends_are_connected_one_after_the_other_and_a_locked_wire_is_only_unlocked() {
    let mut session = demo(openecraft_core::sample::demo_project());
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    let ctx = egui::Context::default();
    let w = session.analysis.wiring[0].clone();
    st.select(&session.prj, &mut panel, &w);
    // Clicks the button and runs what it asked for; the button of an end carries its connection point.
    let mut press = |session: &mut Session, text: &str, now: Status| {
        st.select(&session.prj, &mut panel, &w);
        let actions = crate::test_steps::click(&ctx, text, |ui| st.workbench(ui, &session.prj, &session.analysis, &mut panel));
        let action = actions.into_iter().find(|a| matches!(a, Action::Mark { .. })).expect("the button marks the wire");
        let after = one_step(session, "set_wire_mark", |se| st.apply(se, &mut panel, action));
        assert_eq!(wiring::status(&after, &w), now);
    };
    press(&mut session, &w.from, Status::OneEnd(Side::From));
    press(&mut session, "Lock", Status::Locked);
    press(&mut session, "Unlock", Status::OneEnd(Side::From));
    press(&mut session, &w.to, Status::Done);
    press(&mut session, "Reset", Status::Open);
    press(&mut session, "Lock", Status::Locked);
    let wired = Action::Mark { wire: 0, key: w.key(), state: State::Wired, note: String::new(), advance: false };
    let error = refused(&mut session, |se| st.apply(se, &mut panel, wired));
    assert!(error.contains("locked"), "{error}");
}

#[test]
fn a_code_goes_to_a_locked_wire_last() {
    let mut prj = openecraft_core::sample::demo_project();
    let mut an = Analysis::build(&prj);
    let wire = |to: &str| RoutedWire { from: "-K1:A1".into(), to: to.into(), ..an.wiring[0].clone() };
    an.wiring = vec![wire("-X1:1"), wire("-X1:2")];
    wiring::set_state(&mut prj, &an.wiring[0], State::Locked, "waits").unwrap();
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    st.find(&prj, &an, &mut panel, "-K1");
    assert_eq!(st.current.clone().unwrap().1, "-X1:2");
    st.find(&prj, &an, &mut panel, "-K1");
    assert_eq!(st.current.clone().unwrap().1, "-X1:1");
}

#[test]
fn the_changed_wires_are_listed_with_those_that_are_gone() {
    let mut prj = openecraft_core::sample::demo_project();
    let gone = |to: &str| RoutedWire { from: "-Z1:1".into(), to: to.into(), ..Analysis::build(&openecraft_core::sample::demo_project()).wiring[0].clone() };
    wiring::set_state(&mut prj, &gone("-Z1:2"), State::End(Side::From), "").unwrap();
    wiring::set_state(&mut prj, &gone("-Z1:3"), State::Locked, "never begun").unwrap();
    let session = demo(prj);
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    for filter in Filter::ALL {
        st.filter = filter;
        let texts = texts_seen(&egui::Context::default(), |ui| {
            st.checklist(ui, &session.prj, &session.analysis, &mut panel);
        });
        let seen = |text: &str| texts.iter().any(|t| t == text);
        assert_eq!(seen("-Z1:1 – -Z1:2"), filter == Filter::Changed, "{texts:?}");
        assert!(!seen("-Z1:1 – -Z1:3"), "nothing of it is in the cabinet");
    }
}

#[test]
fn the_current_wire_is_shown_again_after_the_mounting_assistant() {
    let session = demo(openecraft_core::sample::demo_project());
    let (mut st, mut panel) = (WiringUi::default(), PanelUi::default());
    st.sync(&session.prj, &session.analysis, &mut panel);
    let current = st.current.clone();
    assert!(current.is_some() && panel.selected_wire == current);
    crate::mounting_ui::MountingUi::default().sync(&session.prj, &mut panel);
    assert_eq!(panel.selected_wire, None);
    st.sync(&session.prj, &session.analysis, &mut panel);
    assert_eq!((&panel.selected_wire, &st.current), (&current, &current));
}

#[test]
fn the_settings_of_the_view_stay_in_a_narrow_pane() {
    let session = demo(openecraft_core::sample::demo_project());
    let (mut wiring, mut mounting, mut panel) = (WiringUi::default(), crate::mounting_ui::MountingUi::default(), PanelUi::default());
    let ctx = egui::Context::default();
    for mounts in [false, true] {
        let mut draw = |ui: &mut egui::Ui| {
            let narrow = ui.max_rect().with_max_x(ui.max_rect().left() + 420.0);
            ui.scope_builder(egui::UiBuilder::new().max_rect(narrow), |ui| {
                if mounts {
                    mounting.sync(&session.prj, &mut panel);
                    mounting.workbench(ui, &session.prj, &session.analysis, &mut panel);
                } else {
                    wiring.sync(&session.prj, &session.analysis, &mut panel);
                    wiring.workbench(ui, &session.prj, &session.analysis, &mut panel);
                }
            });
        };
        crate::app::testkit::frame(&ctx, Vec::new(), &mut draw);
        let (_, texts) = crate::app::testkit::frame(&ctx, Vec::new(), &mut draw);
        for text in [tr("Hold the view"), Others::default().title(), tr("Fit")] {
            let (_, at) = texts.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("no {text}"));
            assert!(at.right() <= 430.0, "mounting {mounts}: {text} ends at {}", at.right());
        }
    }
}
