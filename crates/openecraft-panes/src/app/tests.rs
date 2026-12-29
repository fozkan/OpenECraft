use super::*;
use egui::{pos2, vec2, Event, PointerButton, Rect};
use openecraft_ui::row_menu::{self, Offered};

/// An entry of the menu of a row presses its button in a frame without input, when the menu is closed: that frame may
/// edit the view, or the change of the button would be dropped with the copy it was made on.
#[test]
fn the_frame_an_entry_of_a_row_menu_presses_its_button_in_may_edit() {
    let ctx = egui::Context::default();
    // Whether the button was pressed in the frame, whether the guards let it edit, and the places of the texts.
    let frame = |events: Vec<Event>| {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(600.0, 400.0))), events, time: Some(ctx.input(|i| i.time) + 0.4), ..Default::default() };
        let (mut pressed, mut may) = (false, false);
        let mut out = ctx.run_ui(input, |ui| {
            may = frame_may_edit(ui.ctx()) && view_may_edit(ui.ctx(), ui.max_rect());
            let row = row_menu::begin(ui, 1);
            ui.horizontal(|ui| {
                ui.label("Row");
                pressed |= ui.button("…").offered("Lock row").clicked();
            });
            row.end(ui);
        });
        out.textures_delta.clear();
        let texts: Vec<(String, Rect)> = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect())) } else { None }).collect();
        (pressed, may, texts)
    };
    let at = |texts: &[(String, Rect)], text: &str| texts.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text} is not among {texts:?}")).1.center();
    let click = |pos, button| {
        let event = |pressed| Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
        [vec![Event::PointerMoved(pos)], vec![event(true)], vec![event(false)]].into_iter().map(&frame).collect::<Vec<_>>()
    };
    let row = at(&frame(vec![]).2, "Row");
    click(row, PointerButton::Secondary);
    frame(vec![]);
    let menu = frame(vec![]);
    assert!(!menu.0);
    let mut after = click(at(&menu.2, "Lock row"), PointerButton::Primary);
    after.extend((0..6).map(|_| frame(vec![])));
    let pressed: Vec<usize> = (0..after.len()).filter(|&i| after[i].0).collect();
    assert_eq!(pressed.len(), 1, "pressed once");
    assert!(pressed[0] > 2, "in a frame without input");
    assert!(after[pressed[0]].1, "that frame may edit");
    assert!(!after.last().unwrap().1, "a repaint later may not");
}
