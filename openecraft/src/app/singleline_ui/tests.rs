use super::*;
// uses of the module
use crate::session::Session;

#[test]
fn the_pane_draws_the_demo_project_without_the_app_and_without_writing() {
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let rev = session.history.rev;
    let mut st = SingleLineUi::default();
    let ctx = egui::Context::default();
    let mut jump = Some((0, 0));
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        jump = singleline_pane(&mut session, &mut st, ui);
    })
    .drop_without_applying_deltas();
    assert_eq!(jump, None);
    assert!(st.message.is_empty());
    assert_eq!(session.history.rev, rev);
}

use openecraft_core::geom::p;
use openecraft_core::model::*;

fn inst(id: u64, key: &str, x: f32, y: f32, tag: &str) -> SymbolInst {
    let def = openecraft_core::symbols::builtin(key).unwrap();
    SymbolInst { id, sym: key.into(), pos: p(x, y), tag: tag.into(), pins: def.pins.iter().map(|x| x.label.to_string()).collect(), ..Default::default() }
}

fn wire(id: u64, a: openecraft_core::geom::P, b: openecraft_core::geom::P) -> Wire {
    Wire { id, a, b, ..Default::default() }
}

/// Single-line diagram -Q1, -K1, -M1 on an overview page.
fn single_line_project() -> Project {
    let mut prj = Project { pages: vec![Page::new(1, "1", "Feeder", PageKind::Overview)].into(), next_id: 100, ..Default::default() };
    let pg = &mut prj.pages[0];
    pg.symbols.push(inst(2, "sl_cb", 40.0, 40.0, "-Q1"));
    pg.symbols.push(inst(3, "sl_contactor", 40.0, 64.0, "-K1"));
    pg.symbols.push(inst(4, "sl_motor", 60.0, 96.0, "-M1"));
    pg.wires.push(wire(5, p(40.0, 48.0), p(40.0, 56.0)));
    pg.wires.push(wire(6, p(40.0, 72.0), p(40.0, 80.0)));
    pg.wires.push(wire(7, p(40.0, 80.0), p(60.0, 80.0)));
    pg.wires.push(wire(8, p(60.0, 80.0), p(60.0, 88.0)));
    prj
}

fn project_of(session: &Session) -> Project {
    Project::clone(&session.prj)
}

/// Runs `f`, checks that it wrote the one undo step `name` that takes the project back exactly, and redoes it.
fn one_step<R>(session: &mut Session, name: &str, f: impl FnOnce(&mut Session) -> R) -> R {
    let (before, rev) = (project_of(session), session.history.rev);
    let r = f(session);
    let after = project_of(session);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!(session.history.log().entries().last().map(|e| e.txn.command.as_str()), Some(name));
    session.undo();
    assert_eq!(project_of(session), before);
    session.redo();
    assert_eq!(project_of(session), after);
    r
}

/// Runs `f`, checks that nothing changed and no step was recorded.
fn no_step<R>(session: &mut Session, f: impl FnOnce(&mut Session) -> R) -> R {
    let (before, rev) = (project_of(session), session.history.rev);
    let r = f(session);
    assert_eq!(project_of(session), before);
    assert_eq!(session.history.rev, rev);
    r
}

fn draw(session: &mut Session, st: &mut SingleLineUi) {
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 700.))), ..Default::default() }, |ui| {
        singleline_pane(session, st, ui);
    })
    .drop_without_applying_deltas();
}

#[test]
fn drawing_the_pane_twice_writes_nothing() {
    let mut session = Session::new(single_line_project(), None);
    let (before, rev, writes) = (project_of(&session), session.history.rev, session.prj.writes());
    let mut st = SingleLineUi::default();
    draw(&mut session, &mut st);
    draw(&mut session, &mut st);
    assert_eq!(project_of(&session), before);
    assert_eq!((session.history.rev, session.prj.writes()), (rev, writes));
}

#[test]
fn the_schematic_is_one_named_step_and_the_message_names_the_page() {
    let mut session = Session::new(single_line_project(), None);
    let id = session.prj.pages[0].id;
    let done = one_step(&mut session, "singleline_to_multiline", |s| singleline_step(s, Step::ToMultiline(0, id)));
    let Ok(Done::Generated(page, symbols, wires)) = done else { panic!("generated: {done:?}") };
    assert_eq!((page, symbols > 0, wires > 0), (1, true, true));
    assert_eq!(session.prj.pages.len(), 2);
    let message = report(&mut session, Ok(Done::Generated(page, symbols, wires)));
    assert_eq!(session.page, 1);
    assert!(message.contains(&session.prj.pages[1].name));
}

#[test]
fn the_single_line_diagram_is_one_named_step() {
    // The schematic exists; the breaker has lost its single-line symbol.
    let mut prj = single_line_project();
    openecraft_core::singleline::to_multiline(&mut prj, 0).unwrap();
    prj.pages[0].symbols.retain(|s| s.tag != "-Q1");
    let mut session = Session::new(prj, None);
    let id = session.prj.pages[1].id;
    let done = one_step(&mut session, "singleline_to_singleline", |s| singleline_step(s, Step::ToSingleline(1, id)));
    assert!(matches!(done, Ok(Done::Generated(..))), "{done:?}");
}

#[test]
fn a_failing_generation_or_a_stale_page_changes_nothing() {
    let mut session = Session::new(single_line_project(), None);
    let id = session.prj.pages[0].id;
    assert!(no_step(&mut session, |s| singleline_step(s, Step::ToMultiline(0, id + 1))).is_err());
    assert!(no_step(&mut session, |s| singleline_step(s, Step::ToMultiline(5, id))).is_err());
    assert!(no_step(&mut session, |s| singleline_step(s, Step::ToSingleline(0, id + 1))).is_err());
    one_step(&mut session, "singleline_to_multiline", |s| singleline_step(s, Step::ToMultiline(0, id))).unwrap();
    // Every device is engineered now: nothing is left to generate.
    let refused = no_step(&mut session, |s| singleline_step(s, Step::ToMultiline(0, id)));
    assert!(refused.is_err(), "{refused:?}");
    let message = report(&mut session, refused);
    assert!(!message.is_empty());
    assert_eq!(session.page, 0, "the pane state stays");
}

#[test]
fn synchronizing_is_one_named_step_with_the_count_and_nothing_to_copy_records_none() {
    let mut prj = single_line_project();
    prj.pages[0].symbols[1].function_text = "Pump".into();
    openecraft_core::singleline::to_multiline(&mut prj, 0).unwrap();
    for s in prj.pages[1].symbols.iter_mut().filter(|s| s.tag == "-K1") {
        s.function_text.clear();
    }
    let mut session = Session::new(prj, None);
    let done = one_step(&mut session, "singleline_synchronize", |s| singleline_step(s, Step::Synchronize));
    assert!(matches!(done, Ok(Done::Synchronized(n)) if n > 0), "{done:?}");
    assert_eq!(no_step(&mut session, |s| singleline_step(s, Step::Synchronize)), Ok(Done::Synchronized(0)));
}
