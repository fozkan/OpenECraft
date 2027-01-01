use super::super::tests::opened_demo;
use super::*;

#[test]
fn a_view_is_saved_from_the_menu_shown_again_and_undone() {
    let (ctx, mut app) = opened_demo();
    let frame = |app: &mut App, events: Vec<egui::Event>| {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 400.0))), events, ..Default::default() };
        let out = ctx.run_ui(input, |ui| app.layout_views_menu(ui));
        let texts: Vec<(String, egui::Pos2)> = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.pos)) } else { None }).collect();
        out.drop_without_applying_deltas();
        texts
    };
    let click = |app: &mut App, text: &str| {
        frame(app, vec![]);
        let at = frame(app, vec![]).into_iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("no {text}")).1 + egui::vec2(3.0, 5.0);
        for pressed in [true, false] {
            frame(app, vec![egui::Event::PointerMoved(at), egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
        }
    };
    assert!(frame(&mut app, vec![]).iter().any(|(t, _)| t == "No saved views yet."));
    // A view to start from: the command gives one without the 3D view having been drawn.
    let enclosure = app.session.prj.layout.enclosures[0].name.clone();
    command_step(&mut app.session, &app.plugins, "save_layout_view", json!({ "view": "Left", "enclosure": enclosure, "yaw": 270, "shown": ["layout_wires"] })).unwrap();
    click(&mut app, "Left");
    assert!(app.panel_ui.view == crate::panel_ui::View::ThreeD && app.panel_ui.show_wires && !app.panel_ui.door_open);
    // What is shown now under another name.
    app.panel_ui.door_open = true;
    app.view_name = " Open ".into();
    click(&mut app, "Save view");
    let views = &app.session.prj.layout.views;
    assert_eq!(views.iter().map(|v| v.name.as_str()).collect::<Vec<_>>(), ["Left", "Open"]);
    assert_eq!(views[1].shown, ["layout_wires", "layout_door_open"]);
    assert!((views[1].yaw - 270.0).abs() < 0.01 && views[1].distance > 0.0);
    assert!(app.view_name.is_empty());
    app.session.undo();
    assert_eq!(app.session.prj.layout.views.len(), 1, "one step");
}
