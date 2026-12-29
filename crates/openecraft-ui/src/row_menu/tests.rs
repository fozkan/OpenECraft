use super::*;
use crate::icons::{self, Icon};
use egui::{pos2, Event, PointerButton, Pos2, RawInput, Vec2};

/// One frame of `draw` with `events`, 0.4 s after the last: the texts drawn, with their places.
fn frame(ctx: &Context, events: Vec<Event>, draw: &mut dyn FnMut(&mut Ui)) -> Vec<(String, Rect)> {
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(600.0))), events, time: Some(ctx.input(|i| i.time) + 0.4), ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| draw(ui));
    out.textures_delta.clear();
    out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect())) } else { None }).collect()
}

fn click(ctx: &Context, pos: Pos2, button: PointerButton, draw: &mut dyn FnMut(&mut Ui)) -> Vec<(String, Rect)> {
    let event = |pressed| Event::PointerButton { pos, button, pressed, modifiers: Default::default() };
    frame(ctx, vec![Event::PointerMoved(pos)], draw);
    frame(ctx, vec![event(true)], draw);
    frame(ctx, vec![event(false)], draw);
    frame(ctx, Vec::new(), draw);
    frame(ctx, Vec::new(), draw)
}

fn at(texts: &[(String, Rect)], text: &str) -> Pos2 {
    texts.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("{text} is not among {texts:?}")).1.center()
}

fn has(texts: &[(String, Rect)], text: &str) -> bool {
    texts.iter().any(|(t, _)| t == text)
}

/// Three rows in a grid with a text field, a button to delete and one greyed with a reason; what was pressed.
fn rows(names: &mut Vec<String>, pressed: &mut Vec<String>, ui: &mut Ui) {
    egui::Grid::new("rows").show(ui, |ui| {
        let mut gone = None;
        for (i, name) in names.iter_mut().enumerate() {
            let row = begin(ui, name.as_str());
            ui.label(name.as_str());
            ui.text_edit_singleline(&mut String::new());
            if icons::button(ui, Icon::Delete, "Delete row").clicked() {
                gone = Some(i);
            }
            if ui.add_enabled(false, egui::Button::new("…")).offered("Lock row").refused("Not now").clicked() {
                pressed.push("lock".into());
            }
            ui.end_row();
            row.end(ui);
        }
        if let Some(i) = gone {
            pressed.push(names.remove(i));
        }
    });
}

#[test]
fn a_right_click_anywhere_on_a_row_lists_its_buttons_and_an_entry_presses_the_one_of_that_row() {
    let ctx = Context::default();
    let (mut names, mut pressed) = (vec!["One".to_string(), "Two".into(), "Three".into()], Vec::new());
    let mut draw = |ui: &mut Ui| rows(&mut names, &mut pressed, ui);
    frame(&ctx, Vec::new(), &mut draw);
    let texts = frame(&ctx, Vec::new(), &mut draw);
    assert!(!has(&texts, "Delete row"));
    let two = at(&texts, "Two");
    // On the label, on the text field, and on the row beside its cells.
    for x in [two.x, two.x + 120.0, 580.0] {
        let shown = click(&ctx, pos2(x, two.y), PointerButton::Secondary, &mut draw);
        assert!(has(&shown, "Delete row") && has(&shown, "Lock row"), "at {x}: {shown:?}");
        let shown = click(&ctx, pos2(590.0, 590.0), PointerButton::Primary, &mut draw);
        assert!(!has(&shown, "Delete row"), "closed");
    }
    let shown = click(&ctx, two, PointerButton::Secondary, &mut draw);
    click(&ctx, at(&shown, "Lock row"), PointerButton::Primary, &mut draw);
    let shown = click(&ctx, two, PointerButton::Secondary, &mut draw);
    let shown = click(&ctx, at(&shown, "Delete row"), PointerButton::Primary, &mut draw);
    assert!(!has(&shown, "Delete row") && !has(&shown, "Two"));
    assert_eq!((names, pressed), (vec!["One".to_string(), "Three".into()], vec!["Two".to_string()]), "once, and the greyed one never");
}

#[test]
fn a_right_click_on_a_row_selects_it_and_shows_the_actions_on_the_selection() {
    let ctx = Context::default();
    let (mut selected, mut renamed) = (None, Vec::new());
    let mut draw = |ui: &mut Ui| {
        for name in ["One", "Two"] {
            if ui.selectable_label(selected == Some(name), name).opens("names", name, selected == Some(name)).clicked() {
                // As a row that toggles.
                selected = if selected == Some(name) { None } else { Some(name) };
            }
        }
        let part = actions(ui, "names");
        if let Some(name) = selected {
            if ui.button(format!("Rename {name}")).offered("Rename").clicked() {
                renamed.push(name);
            }
        }
        part.end_actions(ui.ctx());
    };
    let texts = frame(&ctx, Vec::new(), &mut draw);
    let (one, two) = (at(&texts, "One"), at(&texts, "Two"));
    for (at_row, name) in [(two, "Rename Two"), (two, "Rename Two"), (one, "Rename One")] {
        let shown = click(&ctx, at_row, PointerButton::Secondary, &mut draw);
        assert!(has(&shown, name), "a row selected stays selected: {shown:?}");
        click(&ctx, at(&shown, "Rename"), PointerButton::Primary, &mut draw);
    }
    assert_eq!(renamed, ["Two", "Two", "One"]);
}

#[test]
fn an_entry_of_a_row_that_is_gone_is_not_pressed_later() {
    let ctx = Context::default();
    let (mut shown, mut pressed) = (true, 0);
    let mut draw = |ui: &mut Ui, shown: bool| {
        if shown {
            let row = begin(ui, 1);
            ui.horizontal(|ui| {
                ui.label("Row");
                pressed += usize::from(icons::button(ui, Icon::Delete, "Delete row").clicked());
            });
            row.end(ui);
        }
    };
    let texts = frame(&ctx, Vec::new(), &mut |ui| draw(ui, shown));
    let menu = click(&ctx, at(&texts, "Row"), PointerButton::Secondary, &mut |ui| draw(ui, shown));
    let pos = at(&menu, "Delete row");
    let event = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(&ctx, vec![Event::PointerMoved(pos)], &mut |ui| draw(ui, shown));
    frame(&ctx, vec![event(true)], &mut |ui| draw(ui, shown));
    frame(&ctx, vec![event(false)], &mut |ui| draw(ui, shown));
    shown = false;
    for _ in 0..5 {
        frame(&ctx, Vec::new(), &mut |ui| draw(ui, shown));
    }
    shown = true;
    for _ in 0..3 {
        frame(&ctx, Vec::new(), &mut |ui| draw(ui, shown));
    }
    assert_eq!(pressed, 0);
}

/// A check box is a switch in the menu; rows beside each other in one line each have their own menu.
#[test]
fn a_switch_is_turned_over_and_rows_in_one_line_have_their_own_menus() {
    let ctx = Context::default();
    let (mut on, mut changes) = ([false, false], 0);
    let mut draw = |ui: &mut Ui| {
        ui.horizontal(|ui| {
            for (i, on) in on.iter_mut().enumerate() {
                let row = begin(ui, i);
                let name = ui.label(format!("Row {i}")).rect;
                let r = ui.checkbox(on, "").offered_switch(&format!("Shown {i}"), on);
                changes += usize::from(r.changed());
                row.end_at(ui, &[name, r.rect]);
            }
        });
    };
    frame(&ctx, Vec::new(), &mut draw);
    let texts = frame(&ctx, Vec::new(), &mut draw);
    let texts = click(&ctx, at(&texts, "Row 1"), PointerButton::Secondary, &mut draw);
    assert!(has(&texts, "Shown 1") && !has(&texts, "Shown 0"), "{texts:?}");
    click(&ctx, at(&texts, "Shown 1"), PointerButton::Primary, &mut draw);
    assert_eq!((on, changes), ([false, true], 1));
    assert!(pressing(&ctx));
}

/// A card with a part inside and a detail inside that, each with "Delete"; the detail `bare` has no button. What was deleted.
fn nested(gone: &mut Vec<&'static str>, bare: bool, ui: &mut Ui) {
    let mut line = |ui: &mut Ui, name: &'static str, button: bool| {
        ui.horizontal(|ui| {
            ui.label(name);
            if button && icons::button(ui, Icon::Delete, "Delete").clicked() {
                gone.push(name);
            }
        });
    };
    let card = begin(ui, "card");
    line(ui, "Card", true);
    let part = begin(ui, "part");
    line(ui, "Part", true);
    let detail = begin(ui, "detail");
    line(ui, "Detail", !bare);
    detail.end(ui);
    part.end(ui);
    card.end(ui);
}

/// The first right click in a new window: the menu is measured then and does not cover the rows around it yet.
#[test]
fn a_right_click_opens_the_menu_of_the_innermost_row_with_a_button() {
    for (at_row, bare, deleted) in [("Detail", false, "Detail"), ("Part", false, "Part"), ("Card", false, "Card"), ("Detail", true, "Part")] {
        let ctx = Context::default();
        let mut gone = Vec::new();
        let mut draw = |ui: &mut Ui| nested(&mut gone, bare, ui);
        let texts = frame(&ctx, Vec::new(), &mut draw);
        let shown = click(&ctx, at(&texts, at_row), PointerButton::Secondary, &mut draw);
        assert_eq!(shown.iter().filter(|(t, _)| t == "Delete").count(), 1, "one menu: {shown:?}");
        click(&ctx, at(&shown, "Delete"), PointerButton::Primary, &mut draw);
        assert_eq!(gone, [deleted], "a right click on {at_row}");
    }
}

/// Rows without an ID, named by their content; what an entry pressed, with its place.
fn by_content(rows: &[(&str, u32)], pressed: &mut Vec<usize>, ui: &mut Ui) {
    for (i, row) in rows.iter().enumerate() {
        let menu = begin(ui, content(row));
        ui.horizontal(|ui| {
            ui.label(format!("{} {i}", row.0));
            // Away from the menu, which opens at the label.
            ui.add_space(300.0);
            if icons::button(ui, Icon::Delete, "Delete").clicked() {
                pressed.push(i);
            }
        });
        menu.end(ui);
    }
}

#[test]
fn equal_rows_have_their_own_menus() {
    let ctx = Context::default();
    let mut pressed = Vec::new();
    let mut draw = |ui: &mut Ui| by_content(&[("Same", 1), ("Same", 1), ("Same", 1)], &mut pressed, ui);
    let texts = frame(&ctx, Vec::new(), &mut draw);
    for row in ["Same 1", "Same 2", "Same 0"] {
        let shown = click(&ctx, at(&texts, row), PointerButton::Secondary, &mut draw);
        click(&ctx, at(&shown, "Delete"), PointerButton::Primary, &mut draw);
    }
    assert_eq!(pressed, [1, 2, 0]);
}

/// The project changes while the menu is open: another user or an agent took a row above it, or the row itself, or wrote it.
#[test]
fn an_open_menu_stays_with_its_row_when_the_rows_change() {
    let before = [("One", 1), ("Two", 2), ("Three", 3)];
    for (after, expected) in [(&[("Two", 2), ("Three", 3)][..], Some(0)), (&[("One", 1), ("Three", 3)][..], None), (&[("One", 1), ("Two", 7), ("Three", 3)][..], None)] {
        let ctx = Context::default();
        let mut pressed = Vec::new();
        let texts = frame(&ctx, Vec::new(), &mut |ui| by_content(&before, &mut pressed, ui));
        let shown = click(&ctx, at(&texts, "Two 1"), PointerButton::Secondary, &mut |ui| by_content(&before, &mut pressed, ui));
        let entry = at(&shown, "Delete");
        frame(&ctx, Vec::new(), &mut |ui| by_content(after, &mut pressed, ui));
        click(&ctx, entry, PointerButton::Primary, &mut |ui| by_content(after, &mut pressed, ui));
        assert_eq!(pressed, expected.into_iter().collect::<Vec<_>>(), "with {after:?}");
    }
}

/// A row taken after the entry was chosen, before its button is drawn again.
#[test]
fn a_chosen_entry_does_not_press_the_row_that_moved_up() {
    let ctx = Context::default();
    let mut pressed = Vec::new();
    let rows = [("One", 1), ("Two", 2)];
    let texts = frame(&ctx, Vec::new(), &mut |ui| by_content(&rows, &mut pressed, ui));
    let shown = click(&ctx, at(&texts, "One 0"), PointerButton::Secondary, &mut |ui| by_content(&rows, &mut pressed, ui));
    let pos = at(&shown, "Delete");
    let event = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(&ctx, vec![Event::PointerMoved(pos)], &mut |ui| by_content(&rows, &mut pressed, ui));
    frame(&ctx, vec![event(true)], &mut |ui| by_content(&rows, &mut pressed, ui));
    frame(&ctx, vec![event(false)], &mut |ui| by_content(&rows, &mut pressed, ui));
    for _ in 0..5 {
        frame(&ctx, Vec::new(), &mut |ui| by_content(&rows[1..], &mut pressed, ui));
    }
    assert!(pressed.is_empty(), "{pressed:?}");
}

/// Each window counts its passes: an entry chosen in one that drew many is no choice in one that drew few.
#[test]
fn an_entry_chosen_in_one_window_is_not_pressing_in_another() {
    let ctx = Context::default();
    let mut pressed = Vec::new();
    let mut draw = |ui: &mut Ui| by_content(&[("One", 1)], &mut pressed, ui);
    for _ in 0..20 {
        frame(&ctx, Vec::new(), &mut draw);
    }
    let texts = frame(&ctx, Vec::new(), &mut draw);
    let shown = click(&ctx, at(&texts, "One 0"), PointerButton::Secondary, &mut draw);
    let pos = at(&shown, "Delete");
    let event = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(&ctx, vec![Event::PointerMoved(pos)], &mut draw);
    frame(&ctx, vec![event(true)], &mut draw);
    frame(&ctx, vec![event(false)], &mut draw);
    assert!(pressing(&ctx));
    let window = ViewportId::from_hash_of("pane window");
    let mut input = RawInput { viewport_id: window, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(600.0))), ..Default::default() };
    input.viewports.insert(window, Default::default());
    let mut there = None;
    let mut out = ctx.run_ui(input, |ui| there = Some((ui.ctx().viewport_id(), pressing(ui.ctx()))));
    out.textures_delta.clear();
    assert_eq!(there, Some((window, false)));
}

/// The entry of a label: a left click on the label, which may be selected as text, is no choice.
#[test]
fn an_entry_beside_what_it_stands_on_is_chosen_in_the_menu_only() {
    let ctx = Context::default();
    let mut chosen = 0;
    let mut draw = |ui: &mut Ui| {
        let row = begin(ui, "circuit");
        chosen += usize::from(ui.strong("Circuit").chosen("Show"));
        row.end(ui);
    };
    let texts = frame(&ctx, Vec::new(), &mut draw);
    let pos = at(&texts, "Circuit");
    click(&ctx, pos, PointerButton::Primary, &mut draw);
    let shown = click(&ctx, pos, PointerButton::Secondary, &mut draw);
    assert!(has(&shown, "Show"), "{shown:?}");
    click(&ctx, at(&shown, "Show"), PointerButton::Primary, &mut draw);
    assert_eq!(chosen, 1, "by the menu, not by the left click");
}

/// Rows beside each other in a line that is broken at `width`, each a name and "Delete"; where each was drawn, and what was
/// deleted.
fn in_broken_lines(names: &[&'static str], width: f32, places: &mut Vec<Vec<Rect>>, gone: &mut Vec<&'static str>, ui: &mut Ui) {
    places.clear();
    ui.set_max_width(width);
    ui.horizontal_wrapped(|ui| {
        for name in names {
            let row = begin(ui, name).named(name);
            let mut parts = label(ui, *name);
            let delete = icons::button(ui, Icon::Delete, "Delete");
            parts.push(delete.rect);
            if delete.clicked() {
                gone.push(*name);
            }
            row.end_at(ui, &parts);
            places.push(parts);
        }
    });
}

/// A right click on any line of a name opens the menu of that row, whatever the lines are broken at: between a name and its
/// button, or in the name.
#[test]
fn rows_in_a_broken_line_have_their_own_menus() {
    let names = ["English", "German", "a name of several words that is broken itself", "Dutch"];
    let (mut before_the_button, mut in_the_name) = (false, false);
    for width in (60..400).step_by(10) {
        let ctx = Context::default();
        let (mut places, mut gone) = (Vec::new(), Vec::new());
        for _ in 0..2 {
            frame(&ctx, Vec::new(), &mut |ui| in_broken_lines(&names, width as f32, &mut places, &mut gone, ui));
        }
        for (name, parts) in names.iter().zip(places.clone()) {
            let (button, lines) = parts.split_last().unwrap();
            before_the_button |= lines.last().unwrap().bottom() < button.top();
            in_the_name |= lines.len() > 1;
            for line in lines {
                let shown = click(&ctx, line.center(), PointerButton::Secondary, &mut |ui| in_broken_lines(&names, width as f32, &mut places, &mut gone, ui));
                assert_eq!(shown.iter().filter(|(t, _)| t == name).count(), 2, "the row and the first line of its menu, {name} at {width}: {shown:?}");
                click(&ctx, at(&shown, "Delete"), PointerButton::Primary, &mut |ui| in_broken_lines(&names, width as f32, &mut places, &mut gone, ui));
                assert_eq!(std::mem::take(&mut gone), [*name], "at {width}");
            }
        }
    }
    assert!(before_the_button && in_the_name, "no line was broken as meant");
}

/// A list whose selection is a place, and its actions; what was deleted.
fn by_place(names: &[&'static str], selected: &mut Option<usize>, gone: &mut Vec<&'static str>, ui: &mut Ui) {
    for (i, name) in names.iter().enumerate() {
        if ui.selectable_label(*selected == Some(i), *name).opens("places", name, *selected == Some(i)).clicked() {
            *selected = Some(i);
        }
    }
    let part = actions(ui, "places");
    if let Some(name) = selected.and_then(|i| names.get(i)) {
        if ui.button("…").offered("Delete").clicked() {
            gone.push(*name);
        }
    }
    part.end_actions(ui.ctx());
}

/// Another user takes a row above the one selected: the place selected is that of the next row now, and the menu closes.
#[test]
fn the_menu_of_a_selected_place_is_not_for_the_row_that_moved_there() {
    let (before, after) = (["One", "Two", "Three"], ["Two", "Three"]);
    let ctx = Context::default();
    let (mut selected, mut gone) = (None, Vec::new());
    let texts = frame(&ctx, Vec::new(), &mut |ui| by_place(&before, &mut selected, &mut gone, ui));
    let two = at(&texts, "Two");
    let shown = click(&ctx, two, PointerButton::Secondary, &mut |ui| by_place(&before, &mut selected, &mut gone, ui));
    let pos = at(&shown, "Delete");
    let shown = frame(&ctx, Vec::new(), &mut |ui| by_place(&after, &mut selected, &mut gone, ui));
    assert!(!has(&shown, "Delete"), "{shown:?}");
    click(&ctx, pos, PointerButton::Primary, &mut |ui| by_place(&after, &mut selected, &mut gone, ui));
    assert!(gone.is_empty(), "{gone:?}");
}

/// The parts of the selected parent, by their numbers, which are the same in each parent; what was deleted.
fn of_parent(parent: &'static str, gone: &mut Vec<&'static str>, ui: &mut Ui) {
    let _parent = within(parent);
    let row = begin(ui, 1);
    ui.horizontal(|ui| {
        ui.label("Rack 1");
        if icons::button(ui, Icon::Delete, "Delete").clicked() {
            gone.push(parent);
        }
    });
    row.end(ui);
}

/// The parent is gone while the menu of its part is open, and the pane shows another one with a part of the same number.
#[test]
fn the_menu_of_a_part_is_not_for_the_same_number_in_another_parent() {
    let ctx = Context::default();
    let mut gone = Vec::new();
    let texts = frame(&ctx, Vec::new(), &mut |ui| of_parent("Station 2", &mut gone, ui));
    let shown = click(&ctx, at(&texts, "Rack 1"), PointerButton::Secondary, &mut |ui| of_parent("Station 2", &mut gone, ui));
    let pos = at(&shown, "Delete");
    let shown = frame(&ctx, Vec::new(), &mut |ui| of_parent("Station 1", &mut gone, ui));
    assert!(!has(&shown, "Delete"), "{shown:?}");
    click(&ctx, pos, PointerButton::Primary, &mut |ui| of_parent("Station 1", &mut gone, ui));
    assert!(gone.is_empty(), "{gone:?}");
    assert!(PARENTS.with_borrow(Vec::is_empty), "a parent is that of its rows only");
}

/// A list on two tabs, its actions on one of them.
#[test]
fn a_part_with_actions_that_is_not_drawn_any_more_has_no_menu() {
    let ctx = Context::default();
    let draw = |ui: &mut Ui, actions_too: bool| {
        _ = ui.selectable_label(true, "One").opens("tabs", "One", true);
        if actions_too {
            let part = actions(ui, "tabs");
            _ = ui.button("…").offered("Delete");
            part.end_actions(ui.ctx());
        }
    };
    let one = at(&frame(&ctx, Vec::new(), &mut |ui| draw(ui, true)), "One");
    for (actions_too, menus) in [(true, 1), (false, 0), (true, 1)] {
        // Another place closes the menu open before; the tab is shown a while.
        click(&ctx, pos2(590.0, 590.0), PointerButton::Primary, &mut |ui| draw(ui, actions_too));
        let shown = click(&ctx, one, PointerButton::Secondary, &mut |ui| draw(ui, actions_too));
        assert_eq!(shown.iter().filter(|(t, _)| t == "Delete").count(), menus, "with the actions drawn: {actions_too}");
    }
}

/// Another project comes into the window, with an object of the same ID and one of the same place.
#[test]
fn all_menus_are_closed_when_the_project_is_replaced() {
    let ctx = Context::default();
    let mut gone = Vec::new();
    let mut selected = Some(0);
    let mut draw = |ui: &mut Ui| {
        of_parent("Station", &mut gone, ui);
        by_place(&["One"], &mut selected, &mut gone, ui);
    };
    let texts = frame(&ctx, Vec::new(), &mut draw);
    for row in ["Rack 1", "One"] {
        let shown = click(&ctx, at(&texts, row), PointerButton::Secondary, &mut draw);
        assert!(has(&shown, "Delete"), "{row}: {shown:?}");
        close_all();
        let shown = frame(&ctx, Vec::new(), &mut draw);
        assert!(!has(&shown, "Delete"), "{row}: {shown:?}");
    }
    assert!(gone.is_empty(), "{gone:?}");
}

/// The list of a selected parent, whose objects have the same names in each parent, and its actions.
#[test]
fn the_menu_of_a_selected_row_is_not_for_the_same_name_in_another_parent() {
    let ctx = Context::default();
    let (mut selected, mut gone) = (None, Vec::new());
    let mut draw = |ui: &mut Ui, parent: &str| {
        let _parent = within(parent);
        by_place(&["One", "Two"], &mut selected, &mut gone, ui);
    };
    let texts = frame(&ctx, Vec::new(), &mut |ui| draw(ui, "Form 2"));
    let shown = click(&ctx, at(&texts, "Two"), PointerButton::Secondary, &mut |ui| draw(ui, "Form 2"));
    let pos = at(&shown, "Delete");
    let shown = frame(&ctx, Vec::new(), &mut |ui| draw(ui, "Form 2"));
    assert!(has(&shown, "Delete"), "it stays open for the same parent: {shown:?}");
    let shown = frame(&ctx, Vec::new(), &mut |ui| draw(ui, "Form 1"));
    assert!(!has(&shown, "Delete"), "{shown:?}");
    click(&ctx, pos, PointerButton::Primary, &mut |ui| draw(ui, "Form 1"));
    assert!(gone.is_empty(), "{gone:?}");
}

/// A row named by its content with a part inside, whose name is the same in each row: another row takes the place of the
/// outer one while the menu of the part is open.
#[test]
fn the_menu_of_a_row_inside_another_closes_when_the_outer_row_changes() {
    let ctx = Context::default();
    let mut gone = Vec::new();
    let mut draw = |ui: &mut Ui, outer: &'static str| {
        let row = begin(ui, content(&outer));
        ui.label("Outer");
        let part = begin(ui, "part");
        ui.horizontal(|ui| {
            ui.label("Part");
            if icons::button(ui, Icon::Delete, "Delete").clicked() {
                gone.push(outer);
            }
        });
        part.end(ui);
        row.end(ui);
    };
    let texts = frame(&ctx, Vec::new(), &mut |ui| draw(ui, "Rule 1"));
    let shown = click(&ctx, at(&texts, "Part"), PointerButton::Secondary, &mut |ui| draw(ui, "Rule 1"));
    let pos = at(&shown, "Delete");
    let shown = frame(&ctx, Vec::new(), &mut |ui| draw(ui, "Rule 2"));
    assert!(!has(&shown, "Delete"), "{shown:?}");
    click(&ctx, pos, PointerButton::Primary, &mut |ui| draw(ui, "Rule 2"));
    assert!(gone.is_empty(), "{gone:?}");
}

/// Actions drawn before the rows press their button one frame after the entry was chosen: not when another project came in
/// between.
#[test]
fn an_entry_chosen_is_not_pressed_in_the_project_that_comes_next() {
    for (replaced, expected) in [(false, 1), (true, 0)] {
        let ctx = Context::default();
        let mut pressed = 0;
        let mut draw = |ui: &mut Ui| {
            let part = actions(ui, "before");
            pressed += usize::from(ui.button("…").offered("Delete").clicked());
            part.end_actions(ui.ctx());
            _ = ui.selectable_label(true, "One").opens("before", "One", true);
        };
        let texts = frame(&ctx, Vec::new(), &mut draw);
        let shown = click(&ctx, at(&texts, "One"), PointerButton::Secondary, &mut draw);
        let pos = at(&shown, "Delete");
        let event = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        for events in [vec![Event::PointerMoved(pos)], vec![event(true)], vec![event(false)]] {
            frame(&ctx, events, &mut draw);
        }
        if replaced {
            close_all();
        }
        for _ in 0..5 {
            frame(&ctx, Vec::new(), &mut draw);
        }
        assert_eq!(pressed, expected, "another project: {replaced}");
    }
}
