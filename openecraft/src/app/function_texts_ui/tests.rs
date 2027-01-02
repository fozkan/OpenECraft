use super::*;
use crate::app::tests::opened_demo;
use crate::commands::Cmd;

#[test]
fn the_dialog_opens_for_the_selected_device_and_closes_with_it() {
    let (ctx, mut app) = opened_demo();
    app.editor.selection.clear();
    assert!(!app.cmd_enabled(Cmd::FunctionTexts));
    let page = app.session.page;
    let (id, tag) = app.session.prj.pages[page].symbols.iter().find(|s| s.tag == "-Q1").map(|s| (s.id, s.tag.clone())).unwrap();
    app.editor.selection = [id].into();
    assert!(app.cmd_enabled(Cmd::FunctionTexts));
    app.run(&ctx, Cmd::FunctionTexts);
    let shown = |app: &mut App| super::super::test_steps::texts_seen(&ctx, |ui| app.function_texts_window(&ui.ctx().clone()));
    assert!(shown(&mut app).iter().any(|t| t.contains(&tag)));
    assert_eq!(app.function_texts.as_ref().unwrap().tag, tag);
    app.named_step(&ctx, "rename_device", serde_json::json!({ "tag": tag, "new_tag": "-Q99" })).unwrap();
    shown(&mut app);
    assert!(app.function_texts.is_none());
}

#[test]
fn the_dialog_opens_wide_enough_for_all_its_columns() {
    fn walk(shape: &egui::Shape, clip: egui::Rect, seen: &mut Vec<String>) {
        match shape {
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, clip, seen)),
            egui::Shape::Text(t) if clip.contains_rect(t.visual_bounding_rect()) => seen.push(t.galley.text().to_string()),
            _ => {}
        }
    }
    let (ctx, mut app) = opened_demo();
    app.function_texts = Some(Draft::new(&app.session, "-K1"));
    let mut seen = Vec::new();
    for _ in 0..4 {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440., 900.))), ..Default::default() };
        let egui::FullOutput { shapes, mut textures_delta, .. } = ctx.run_ui(input, |ui| app.function_texts_window(&ui.ctx().clone()));
        textures_delta.clear();
        seen.clear();
        shapes.iter().for_each(|s| walk(&s.shape, s.clip_rect, &mut seen));
    }
    for text in ["Function definition", "Position", "Function text", "Use for all"] {
        assert!(seen.iter().any(|t| t == text), "{text}: {seen:?}");
    }
}
