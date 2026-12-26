use super::super::testkit::{click, frame};
use super::*;
use crate::editor::Tool;

fn session() -> Session {
    let pages = (1..=3).map(|n| Page::new(n, &n.to_string(), &format!("Sheet {n}"), PageKind::Schematic)).collect::<Vec<_>>().into();
    Session::new(Project { pages, ..Default::default() }, None)
}

#[test]
fn a_page_tab_asks_the_window_to_turn_the_page() {
    let session = session();
    let ctx = egui::Context::default();
    let env = TabsEnv { tabs: &[1, 3], project: crate::projects::MAIN, frozen: false, own_windows: false, closable: true, limits: Default::default() };
    let out = click(&ctx, "Sheet 3", egui::Modifiers::NONE, &mut |ui| page_tabs(&session, &env, ui));
    assert_eq!((out.goto, out.close, out.new_page, out.freeze), (Some(2), None, false, false));
    let (_, texts) = frame(&ctx, Vec::new(), &mut |ui| page_tabs(&session, &env, ui));
    assert!(!texts.iter().any(|(t, _)| t.contains("Sheet 2")), "only the pages opened have a tab");
}

#[test]
fn a_symbol_placed_on_the_page_is_an_open_edit_of_the_session() {
    let mut session = session();
    let ctx = egui::Context::default();
    let (mut editor, mut held, idx) = (Editor::default(), HeldCopy::default(), Index::default());
    let mut draw = |session: &mut Session, editor: &mut Editor, events| frame(&ctx, events, &mut |ui| page_pane(session, editor, &mut held, &idx, ui)).0;
    for _ in 0..2 {
        assert_eq!(draw(&mut session, &mut editor, Vec::new()).1, None);
    }
    assert!(!session.has_open_ops(), "drawing writes nothing");
    editor.set_tool(Tool::Place("coil"));
    let pos = egui::pos2(450.0, 450.0);
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let mut placed = None;
    for events in [vec![egui::Event::PointerMoved(pos)], vec![button(true)], vec![button(false)]] {
        let (out, failure) = draw(&mut session, &mut editor, events);
        assert_eq!(failure, None);
        placed = placed.or(out.placed);
    }
    let placed = placed.expect("a symbol was placed");
    assert_eq!(session.prj.pages[0].symbols.iter().map(|s| s.id).collect::<Vec<_>>(), [placed]);
    assert!(session.has_open_ops());
}
