//! What the tests of the panes that write through operations check of a step, in one place.

use crate::session::Session;
use openecraft_core::model::Project;

/// The project of `session` as it is now.
pub fn project(session: &Session) -> Project {
    Project::clone(&session.prj)
}

/// The name of the last undo step of the history log.
pub fn last_step(session: &Session) -> String {
    session.history.log().entries().last().expect("a step").txn.command.clone()
}

/// Runs `f`, checks that it wrote one undo step named `name` that takes the project back exactly, and redoes it.
pub fn one_step<R>(session: &mut Session, name: &str, f: impl FnOnce(&mut Session) -> R) -> R {
    one_step_of_any_name(session, |session| {
        let r = f(session);
        assert_eq!(last_step(session), name);
        r
    })
}

/// [`one_step`] without a look at the name of the step.
pub fn one_step_of_any_name<R>(session: &mut Session, f: impl FnOnce(&mut Session) -> R) -> R {
    let before = project(session);
    let rev = session.history.rev;
    let r = f(session);
    let after = project(session);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    session.undo();
    assert_eq!(project(session), before, "undo");
    session.redo();
    assert_eq!(project(session), after, "redo");
    r
}

/// Runs `f`, checks that nothing changed and no step was recorded.
pub fn no_step<R>(session: &mut Session, f: impl FnOnce(&mut Session) -> R) -> R {
    let (before, rev) = (project(session), session.history.rev);
    let r = f(session);
    assert_eq!(project(session), before);
    assert_eq!(session.history.rev, rev);
    r
}

/// Runs `f`, which is refused: nothing changes, no step is recorded and no edit stays open. Gives the error.
pub fn refused<R: std::fmt::Debug>(session: &mut Session, f: impl FnOnce(&mut Session) -> Result<R, String>) -> String {
    let (before, rev, writes) = (project(session), session.history.rev, session.prj.writes());
    let error = f(session).expect_err("refused");
    assert_eq!(project(session), before);
    assert_eq!((session.history.rev, session.prj.writes(), session.has_open_ops()), (rev, writes, false));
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
pub fn click<T>(ctx: &egui::Context, text: &str, mut pane: impl FnMut(&mut egui::Ui) -> T) -> T {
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

/// The sizes of the texts a frame of `f` draws, and the size of the heading of the theme.
pub fn text_sizes(f: impl FnMut(&mut egui::Ui)) -> (Vec<f32>, f32) {
    fn walk(shape: &egui::Shape, sizes: &mut Vec<f32>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, sizes)),
            egui::Shape::Text(t) => sizes.extend(t.galley.job.sections.iter().map(|s| s.format.font_id.size)),
            _ => {}
        }
    }
    let ctx = egui::Context::default();
    let heading = ctx.global_style().text_styles[&egui::TextStyle::Heading].size;
    let egui::FullOutput { shapes, mut textures_delta, .. } = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 900.))), ..Default::default() }, f);
    let mut sizes = Vec::new();
    shapes.iter().for_each(|s| walk(&s.shape, &mut sizes));
    textures_delta.clear();
    (sizes, heading)
}

/// Draws frames of `f` in a short window until its scrolling has ended; the texts seen whole in the last one.
pub fn texts_seen(ctx: &egui::Context, mut f: impl FnMut(&mut egui::Ui)) -> Vec<String> {
    fn walk(shape: &egui::Shape, clip: egui::Rect, seen: &mut Vec<String>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, clip, seen)),
            egui::Shape::Text(t) if clip.contains_rect(t.visual_bounding_rect()) => seen.push(t.galley.text().to_string()),
            _ => {}
        }
    }
    let mut seen = Vec::new();
    for _ in 0..20 {
        let time = ctx.input(|i| i.time) + 0.1;
        let egui::FullOutput { shapes, mut textures_delta, .. } = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400., 600.))), time: Some(time), ..Default::default() }, &mut f);
        seen.clear();
        shapes.iter().for_each(|s| walk(&s.shape, s.clip_rect, &mut seen));
        textures_delta.clear();
    }
    seen
}

/// Where a text is clicked: its first line. A text that goes on in the next line of `ui.horizontal_wrapped` begins at the
/// right and ends at the left: the middle of the rectangle around it is beside both.
fn click_area(t: &egui::epaint::TextShape) -> egui::Rect {
    let mut lines = t.galley.rows.iter().map(|row| row.rect_without_leading_space().translate(t.pos.to_vec2()));
    let first = lines.find(|line| line.width() > 0.0);
    first.filter(|_| t.galley.rows.len() > 1).unwrap_or_else(|| t.visual_bounding_rect())
}

/// One frame of `pane`, 0.4 s after the last, so that two clicks are no double click: its answer and the texts drawn.
fn menu_frame<T>(ctx: &egui::Context, events: Vec<egui::Event>, pane: &mut impl FnMut(&mut egui::Ui) -> T) -> (T, Vec<(String, egui::Rect)>) {
    fn walk(shape: &egui::Shape, texts: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, texts)),
            egui::Shape::Text(t) => texts.push((t.galley.text().to_string(), click_area(t))),
            _ => {}
        }
    }
    let time = Some(ctx.input(|i| i.time) + 0.4);
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600., 3000.))), events, time, ..Default::default() };
    let mut out = None;
    let egui::FullOutput { shapes, mut textures_delta, .. } = ctx.run_ui(input, |ui| out = Some(pane(ui)));
    textures_delta.clear();
    let mut texts = Vec::new();
    shapes.iter().for_each(|c| walk(&c.shape, &mut texts));
    (out.expect("drawn"), texts)
}

fn button_at(pos: egui::Pos2, button: egui::PointerButton, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() }
}

/// Clicks the text `n` (from 0) of those that are `text` with the right button: the entries of the menu that opens.
pub fn row_menu<T>(ctx: &egui::Context, text: &str, n: usize, pane: &mut impl FnMut(&mut egui::Ui) -> T) -> Vec<String> {
    // The first frames give the grids and the scroll areas their size.
    for _ in 0..2 {
        menu_frame(ctx, Vec::new(), pane);
    }
    let before = menu_frame(ctx, Vec::new(), pane).1;
    let pos = before.iter().filter(|(t, _)| t == text).nth(n).unwrap_or_else(|| panic!("{text} is not among {:?}", before.iter().map(|(t, _)| t).collect::<Vec<_>>())).1.center();
    menu_frame(ctx, vec![egui::Event::PointerMoved(pos)], pane);
    menu_frame(ctx, vec![button_at(pos, egui::PointerButton::Secondary, true)], pane);
    menu_frame(ctx, vec![button_at(pos, egui::PointerButton::Secondary, false)], pane);
    menu_frame(ctx, Vec::new(), pane);
    let mut shown: Vec<String> = menu_frame(ctx, Vec::new(), pane).1.into_iter().map(|(t, _)| t).collect();
    for (t, _) in &before {
        if let Some(i) = shown.iter().position(|s| s == t) {
            shown.remove(i);
        }
    }
    shown
}

/// Chooses `entry` in the menu open: what the pane answers to the click and in the frames after, in which the entry
/// presses its button.
pub fn choose<T>(ctx: &egui::Context, entry: &str, pane: &mut impl FnMut(&mut egui::Ui) -> T) -> Vec<T> {
    // The menu is drawn above the pane, after it.
    let texts = menu_frame(ctx, Vec::new(), pane).1;
    let pos = texts.iter().rfind(|(t, _)| t == entry).unwrap_or_else(|| panic!("{entry} is in the menu")).1.center();
    menu_frame(ctx, vec![egui::Event::PointerMoved(pos)], pane);
    menu_frame(ctx, vec![button_at(pos, egui::PointerButton::Primary, true)], pane);
    let mut answers = vec![menu_frame(ctx, vec![button_at(pos, egui::PointerButton::Primary, false)], pane).0];
    answers.extend((0..4).map(|_| menu_frame(ctx, Vec::new(), pane).0));
    answers
}

/// The texts `pane` draws in one more frame, those of an open menu too.
pub fn shown_now<T>(ctx: &egui::Context, pane: &mut impl FnMut(&mut egui::Ui) -> T) -> Vec<String> {
    menu_frame(ctx, Vec::new(), pane).1.into_iter().map(|(t, _)| t).collect()
}
