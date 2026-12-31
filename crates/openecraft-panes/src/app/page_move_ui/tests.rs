use super::*;
use crate::app::testkit::{click, frame};
use openecraft_core::structure::PageNumbers;

/// Pages 1 and 2 without a structure and page 1 of =A+EP.
fn project() -> Project {
    let mut prj = Project::default();
    prj.structures.page_numbers = PageNumbers::PerDesignation;
    let mut there = Page::new(13, "1", "", PageKind::Schematic);
    (there.function, there.location) = ("A".into(), "EP".into());
    prj.pages = vec![Page::new(11, "1", "", PageKind::Schematic), Page::new(12, "2", "", PageKind::Schematic), there].into();
    prj
}

const NONE: egui::Modifiers = egui::Modifiers::NONE;

#[test]
fn the_menu_lists_the_functions_and_locations_of_the_pages_and_new() {
    let prj = project();
    let chosen = |text: &str| click(&egui::Context::default(), text, NONE, &mut |ui| structure_menu(ui, &prj));
    assert_eq!(chosen("=A"), Some(vec![(Aspect::Function, "A".into())]));
    assert_eq!(chosen("+EP"), Some(vec![(Aspect::Location, "EP".into())]));
    assert_eq!(chosen("New…"), Some(Vec::new()));
}

#[test]
fn the_window_shows_the_numbers_used_there_before_the_move() {
    let prj = project();
    let mut ask = PageMoveUi::new(vec![11, 12], &vec![(Aspect::Function, "A".into()), (Aspect::Location, "EP".into())]);
    let ctx = egui::Context::default();
    frame(&ctx, Vec::new(), &mut |ui| ask.ui(ui, &prj));
    let (_, texts) = frame(&ctx, Vec::new(), &mut |ui| ask.ui(ui, &prj));
    assert!(texts.iter().any(|(t, _)| t == "Page numbers already used there: 1"), "{texts:?}");
    assert!(click_button(&ctx, &mut ask, &prj));
    assert_eq!(ask.args(), serde_json::json!({ "ids": [11, 12], "devices": true, "renumber": true, "function": "A", "location": "EP" }));
    // Without new numbers it is not made.
    click(&ctx, "Give these pages", NONE, &mut |ui| ask.ui(ui, &prj));
    assert!(!click_button(&ctx, &mut ask, &prj));
}

#[test]
fn nothing_is_moved_before_a_structure_is_given() {
    let prj = project();
    let mut ask = PageMoveUi::new(vec![11], &Vec::new());
    let ctx = egui::Context::default();
    assert!(!click_button(&ctx, &mut ask, &prj));
    assert_eq!(ask.args(), serde_json::json!({ "ids": [11], "devices": true, "renumber": true }));
}

/// Clicks the button Move, the last text that is just that.
fn click_button(ctx: &egui::Context, ask: &mut PageMoveUi, prj: &Project) -> bool {
    frame(ctx, Vec::new(), &mut |ui| ask.ui(ui, prj));
    let (_, texts) = frame(ctx, Vec::new(), &mut |ui| ask.ui(ui, prj));
    let pos = texts.iter().rfind(|(t, _)| t == "Move").unwrap().1.center();
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: NONE };
    frame(ctx, vec![egui::Event::PointerMoved(pos), button(true)], &mut |ui| ask.ui(ui, prj));
    frame(ctx, vec![button(false)], &mut |ui| ask.ui(ui, prj)).0
}
