//! What the tests of the panes that write through operations check of a step, in one place.

use crate::session::Session;
use openecraft_core::model::Project;

pub(super) fn project(session: &Session) -> Project {
    Project::clone(&session.prj)
}

/// The name of the last undo step of the history log.
pub(super) fn last_step(session: &Session) -> String {
    session.history.log().entries().last().unwrap().txn.command.clone()
}

/// Runs `f`, checks that it wrote one undo step named `name` that takes the project back exactly, and redoes it.
pub(super) fn one_step<R>(session: &mut Session, name: &str, f: impl FnOnce(&mut Session) -> R) -> R {
    let before = project(session);
    let rev = session.history.rev;
    let r = f(session);
    let after = project(session);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    assert_eq!(last_step(session), name);
    session.undo();
    assert_eq!(project(session), before);
    session.redo();
    assert_eq!(project(session), after);
    r
}

/// Runs `f`, which is refused: nothing changes and no step is recorded. Gives the error.
pub(super) fn refused<R: std::fmt::Debug>(session: &mut Session, f: impl FnOnce(&mut Session) -> Result<R, String>) -> String {
    let (before, rev, writes) = (project(session), session.history.rev, session.prj.writes());
    let error = f(session).unwrap_err();
    assert_eq!(project(session), before);
    assert_eq!(session.history.rev, rev);
    assert_eq!(session.prj.writes(), writes);
    error
}

/// The middles of the texts `text` drawn in `shape`.
fn find(shape: &egui::Shape, text: &str, at: &mut Vec<egui::Pos2>) {
    match shape {
        egui::Shape::Text(t) if t.galley.text() == text => at.push(t.pos + t.galley.rect.center().to_vec2()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| find(s, text, at)),
        _ => {}
    }
}

/// Clicks the first text `text` of a pane drawn without a window; gives what the pane answered to the click.
pub(super) fn click<T>(ctx: &egui::Context, text: &str, mut pane: impl FnMut(&mut egui::Ui) -> T) -> T {
    let mut frame = |events: Vec<egui::Event>| {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600., 3000.))), events, ..Default::default() };
        let mut out = None;
        let egui::FullOutput { shapes, mut textures_delta, .. } = ctx.run_ui(input, |ui| out = Some(pane(ui)));
        textures_delta.clear();
        let mut at = Vec::new();
        shapes.iter().for_each(|c| find(&c.shape, text, &mut at));
        (out.unwrap(), at)
    };
    // The first frames give the grids and the scroll areas their size.
    for _ in 0..2 {
        frame(Vec::new());
    }
    let pos = *frame(Vec::new()).1.first().unwrap_or_else(|| panic!("{text} is in the pane"));
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(vec![egui::Event::PointerMoved(pos), button(true)]);
    frame(vec![button(false)]).0
}
