use super::*;

fn columns() -> Vec<Column> {
    vec![Column::new("actions", "").fixed(48.0), Column::new("name", "Name"), Column::new("description", "Description")]
}

struct Shown {
    id: Id,
    state: State,
    rows: usize,
}

fn frame(ctx: &egui::Context, columns: &[Column], row_count: usize) -> Shown {
    frame_sized(ctx, columns, row_count, 600.0)
}

fn frame_sized(ctx: &egui::Context, columns: &[Column], row_count: usize, width: f32) -> Shown {
    let mut id = Id::NULL;
    let mut rendered = 0;
    let value = |index| if index == 9_999 { "The last row has a description much wider than every visible row combined" } else { "short" };
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 300.0))), ..Default::default() }, |ui| {
        let mut table = Table::new(ui, "test_table", columns);
        id = table.id;
        if let Some(column) = table.auto_size_column() {
            table.fit_content(ui, column, (0..row_count).map(value));
        }
        table.show(ui, row_count, |_, _| {}, |_, mut row| {
            rendered += 1;
            for _column in columns {
                let text = value(row.index());
                row.col(|ui| { ui.label(text); });
            }
        });
    }).drop_without_applying_deltas();
    Shown { id, state: ctx.data_mut(|data| data.get_persisted(id)).unwrap(), rows: rendered }
}

#[test]
fn first_open_fits_the_available_width_and_draws_only_visible_rows() {
    let shown = frame(&egui::Context::default(), &columns(), 10_000);
    assert!(shown.rows > 0 && shown.rows < 100, "{} rows rendered", shown.rows);
    assert!(shown.state.widths.iter().all(|width| width.is_finite() && *width > 0.0));
    let width: f32 = shown.state.widths.iter().sum();
    assert!(width > 450.0 && width < 600.0, "{width}");
}

#[test]
fn saved_widths_survive_a_new_context_and_translated_headings() {
    let shown = frame(&egui::Context::default(), &columns(), 1);
    let state = State { widths: vec![48.0, 120.0, 240.0], sort: Some(Sort { column: 1, descending: true }), ..Default::default() };
    let stored = serde_json::to_string(&state).unwrap();
    let ctx = egui::Context::default();
    ctx.data_mut(|data| data.insert_persisted(shown.id, serde_json::from_str::<State>(&stored).unwrap()));
    let translated = vec![Column::new("actions", "").fixed(48.0), Column::new("name", "Name translated"), Column::new("description", "Description translated")];
    let reopened = frame(&ctx, &translated, 1);
    assert_eq!(reopened.state.widths, state.widths);
    assert_eq!(reopened.state.sort, state.sort);
}

#[test]
fn fit_contents_includes_rows_outside_the_viewport() {
    let ctx = egui::Context::default();
    let initial = frame(&ctx, &columns(), 10_000);
    let mut state = initial.state;
    let before = state.widths[2];
    state.auto_size = Some(2);
    ctx.data_mut(|data| data.insert_persisted(initial.id, state));
    let fitted = frame(&ctx, &columns(), 10_000);
    assert!(fitted.rows < 100);
    assert!(fitted.state.widths[2] > before + 100.0, "{:?}", fitted.state.widths);
}

#[test]
fn numbers_and_device_tags_sort_by_value_without_reordering_equal_values() {
    let ascending = Sort { column: 1, descending: false };
    let mut values = ["K10", "2", "K2", "10", "-2.5"];
    values.sort_by(|left, right| ascending.compare(left, right));
    assert_eq!(values, ["-2.5", "2", "10", "K2", "K10"]);
    let mut equal = ["1.0", "1", "1.00"];
    equal.sort_by(|left, right| ascending.compare(left, right));
    assert_eq!(equal, ["1.0", "1", "1.00"]);
    values.sort_by(|left, right| Sort { descending: true, ..ascending }.compare(left, right));
    assert_eq!(values, ["K10", "K2", "10", "2", "-2.5"]);
}

#[test]
fn invalid_saved_state_cannot_sort_the_action_column_or_create_infinite_widths() {
    let ctx = egui::Context::default();
    let initial = frame(&ctx, &columns(), 0);
    ctx.data_mut(|data| data.insert_persisted(initial.id, State { widths: vec![f32::INFINITY; 3], sort: Some(Sort { column: 0, descending: false }), ..Default::default() }));
    let shown = frame(&ctx, &columns(), 0);
    assert!(shown.state.sort.is_none());
    assert!(shown.state.widths.iter().all(|width| width.is_finite()));
}

#[test]
fn widening_and_narrowing_tracks_the_right_edge_without_growing_saved_widths() {
    let ctx = egui::Context::default();
    let cols = columns();
    let initial = frame_sized(&ctx, &cols, 5, 600.0);
    let base_sum: f32 = initial.state.widths.iter().sum();

    let widened = frame_sized(&ctx, &cols, 5, 900.0);
    let widened_sum: f32 = widened.state.rendered.iter().sum();
    assert_eq!(widened.state.widths, initial.state.widths);
    assert!(widened_sum > base_sum + 280.0 && widened_sum < 900.0, "{widened_sum} vs {base_sum}");
    assert!((widened_sum - (widened.state.target.unwrap())).abs() < 1.0, "{widened_sum} vs {:?}", widened.state.target);

    let restored = frame_sized(&ctx, &cols, 5, 600.0);
    let restored_sum: f32 = restored.state.rendered.iter().sum();
    assert_eq!(restored.state.widths, initial.state.widths);
    assert!((restored_sum - base_sum).abs() < 1.0, "{restored_sum} vs {base_sum}");

    let narrow = frame_sized(&ctx, &cols, 5, 400.0);
    assert_eq!(narrow.state.widths, initial.state.widths);
    assert_eq!(narrow.state.rendered, initial.state.widths);
}

#[test]
fn manual_resize_while_stretched_preserves_drag_and_allows_overflow() {
    let cols = columns();
    let mut state = State { widths: vec![48.0, 200.0, 200.0], ..Default::default() };
    let target = 848.0;
    let mut effective = effective_widths(&cols, &state.widths, target);
    assert_eq!(effective, vec![48.0, 400.0, 400.0]);

    // Drag moves immediately on the same frame without altering other columns.
    state.drag = Some((1, 400.0, 500.0));
    apply_drag(&mut state, &cols, &mut effective, Some(450.4), true);
    assert_eq!(effective, vec![48.0, 350.0, 400.0]);
    assert_eq!(state.widths, vec![48.0, 350.0, 400.0]);

    // Dragging wider past the right edge keeps exact widths for horizontal scrolling.
    apply_drag(&mut state, &cols, &mut effective, Some(720.0), true);
    assert_eq!(effective, vec![48.0, 620.0, 400.0]);
    assert_eq!(state.widths, vec![48.0, 620.0, 400.0]);

    // Pointer release clears the active drag without snapping any column.
    apply_drag(&mut state, &cols, &mut effective, Some(720.0), false);
    assert!(state.drag.is_none());
    assert_eq!(state.widths, vec![48.0, 620.0, 400.0]);
}

#[test]
fn shrinking_a_column_never_widens_columns_to_its_left_on_next_frame() {
    let ctx = egui::Context::default();
    let cols = vec![Column::new("a", "A"), Column::new("b", "B"), Column::new("c", "C")];
    let initial = frame_sized(&ctx, &cols, 2, 600.0);
    let mut state = initial.state.clone();
    let target = state.target.unwrap();
    let before_a = state.rendered[0];
    let before_c = state.rendered[2];
    state.drag = Some((1, state.rendered[1], 300.0));
    ctx.data_mut(|data| data.insert_persisted(initial.id, state));

    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 300.0));
    for events in [
        vec![egui::Event::PointerMoved(egui::pos2(240.0, 80.0)), egui::Event::PointerButton { pos: egui::pos2(240.0, 80.0), button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }],
        vec![egui::Event::PointerMoved(egui::pos2(240.0, 80.0))],
        vec![egui::Event::PointerButton { pos: egui::pos2(240.0, 80.0), button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }],
    ] {
        ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| {
            Table::new(ui, "test_table", &cols).show(ui, 2, |_, _| {}, |_, mut row| {
                for _column in &cols {
                    row.col(|ui| { ui.label("x"); });
                }
            });
        }).drop_without_applying_deltas();
    }
    let after: State = ctx.data_mut(|data| data.get_persisted(initial.id)).unwrap();
    assert!((after.target.unwrap() - target).abs() < 0.5);
    assert!((after.rendered[0] - before_a).abs() < 0.01, "{:?} vs {before_a}", after.rendered);
    assert!((after.rendered[2] - before_c).abs() < 0.01, "{:?} vs {before_c}", after.rendered);
}

#[test]
fn wrap_toggle_persists_and_measures_multiline_row_height() {
    let ctx = egui::Context::default();
    let cols = columns();
    let initial = frame(&ctx, &cols, 2);
    assert!(!initial.state.wrap);

    let mut measured = false;
    let mut wrapped_state = initial.state.clone();
    wrapped_state.wrap = true;
    let stored = serde_json::to_string(&wrapped_state).unwrap();
    let restored: State = serde_json::from_str(&stored).unwrap();
    assert!(restored.wrap);

    ctx.data_mut(|data| data.insert_persisted(initial.id, restored));
    let mut taller = 0.0;
    let mut single = 0.0;
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 300.0))), ..Default::default() }, |ui| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        single = wrapped_cell_height(ui, "short", &font, 120.0);
        taller = wrapped_cell_height(ui, "This long description should wrap onto multiple lines inside a narrow column", &font, 80.0);
        let table = Table::new(ui, "test_table", &cols);
        assert!(table.wrap());
        table.show_wrapped(ui, 2, |_, widths, base| {
            measured = true;
            assert_eq!(widths.len(), cols.len());
            vec![base, taller.max(base)]
        }, |_, _| {}, |_, mut row| {
            for _column in &cols {
                row.col(|ui| { ui.label("text"); });
            }
        });
    }).drop_without_applying_deltas();
    assert!(measured);
    assert!(taller > single * 1.5, "{taller} vs {single}");
}

fn find_text_center(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<egui::Pos2> {
    fn walk(shape: &egui::Shape, needle: &str) -> Option<egui::Pos2> {
        match shape {
            egui::Shape::Text(text) if text.galley.job.text == needle => {
                Some(text.galley.rect.translate(text.pos.to_vec2()).center())
            }
            egui::Shape::Vec(children) => children.iter().find_map(|c| walk(c, needle)),
            _ => None,
        }
    }
    shapes.iter().find_map(|cs| walk(&cs.shape, needle))
}

#[test]
fn reset_sort_button_clears_active_sort() {
    let ctx = egui::Context::default();
    let cols = columns();
    let initial = frame(&ctx, &cols, 2);
    let mut sorted = initial.state.clone();
    sorted.sort = Some(Sort { column: 1, descending: true });
    ctx.data_mut(|data| data.insert_persisted(initial.id, sorted));

    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 300.0));
    let mut menu_pos = None;
    let run = |events: Vec<egui::Event>, slot: &mut Option<egui::Pos2>| {
        let out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| {
            let size = ui.spacing().interact_size.y.max(ui.text_style_height(&egui::TextStyle::Body));
            let header_h = size + ui.visuals().table.cell_margin.sum().y + ui.visuals().table.outer_stroke.width;
            let btn = ui.spacing().interact_size.y.min(header_h);
            let right = ui.cursor().left() + ui.available_width();
            *slot = Some(egui::pos2(right - btn * 0.5, ui.cursor().top() + header_h * 0.5));
            Table::new(ui, "test_table", &cols).show(ui, 2, |_, _| {}, |_, mut row| {
                for _column in &cols {
                    row.col(|ui| { ui.label("cell"); });
                }
            });
        });
        let shapes = out.shapes.clone();
        out.drop_without_applying_deltas();
        shapes
    };
    run(Vec::new(), &mut menu_pos);
    let pos = menu_pos.unwrap();
    run(vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }], &mut menu_pos);
    run(vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }], &mut menu_pos);
    let popup_shapes = run(Vec::new(), &mut menu_pos);
    let reset_pos = find_text_center(&popup_shapes, "Reset sort").expect("Reset sort menu item");
    run(vec![egui::Event::PointerMoved(reset_pos), egui::Event::PointerButton { pos: reset_pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }], &mut menu_pos);
    run(vec![egui::Event::PointerButton { pos: reset_pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }], &mut menu_pos);
    let after: State = ctx.data_mut(|data| data.get_persisted(initial.id)).unwrap();
    assert!(after.sort.is_none());
}

#[test]
fn single_row_table_starts_at_top_without_extra_toolbar_and_tracks_width() {
    let ctx = egui::Context::default();
    let cols = columns();
    let mut header_y = None;
    let out = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 300.0))), ..Default::default() }, |ui| {
        Table::new(ui, "single_row_test", &cols).show(ui, 1, |_, _| {}, |_, mut row| {
            for _column in &cols {
                row.col(|ui| { ui.label("x"); });
            }
        });
    });
    for shape in &out.shapes {
        if let egui::Shape::Text(text) = &shape.shape {
            if text.galley.job.text == "Name" {
                header_y = Some(text.pos.y);
            }
        }
    }
    out.drop_without_applying_deltas();
    assert!(header_y.unwrap() < 12.0, "expected header directly at top without extra toolbar: {header_y:?}");
}

#[test]
fn fit_proportional_preserves_short_columns_and_fits_exact_budget() {
    let cols = vec![Column::new("tag", "Device tag"), Column::new("main", "Main function"), Column::new("text", "Function text"), Column::new("loc", "Location")];
    let natural = vec![64.0, 180.0, 82.0, 58.0];
    let fitted = fit_proportional(&cols, &natural, 360.0);
    let sum: f32 = fitted.iter().sum();
    assert!((sum - 360.0).abs() < 0.01, "{fitted:?} ({sum})");
    assert!(fitted[1] > fitted[0] * 2.0 && fitted[3] > 55.0, "{fitted:?}");

    let expanded = fit_proportional(&cols, &natural, 500.0);
    let expanded_sum: f32 = expanded.iter().sum();
    assert!((expanded_sum - 500.0).abs() < 0.01, "{expanded:?} ({expanded_sum})");
    assert!(expanded[1] > expanded[0] * 2.5, "{expanded:?}");
}

#[test]
fn fit_all_contents_keeps_full_measured_widths_beyond_viewport() {
    let ctx = egui::Context::default();
    let cols = columns();
    let initial = frame(&ctx, &cols, 1);
    let mut state = initial.state.clone();
    state.fit_all = Some(FitAll::Contents);
    state.target = Some(200.0);
    ctx.data_mut(|data| data.insert_persisted(initial.id, state));
    let long = "A very long description that must not be shrunk to the narrow viewport width";
    let mut widths = Vec::new();
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 200.0))), ..Default::default() }, |ui| {
        let mut table = Table::new(ui, "test_table", &cols);
        assert!(table.fit_all_requested());
        table.fit_all_content(ui, |col| if col == 2 { vec![long] } else { vec!["x"] });
        widths = table.state.widths.clone();
        assert!(!table.fit_all_requested());
    }).drop_without_applying_deltas();
    assert!(widths[2] > 200.0, "{widths:?}");
    assert_eq!(widths[0], 48.0);
}

#[test]
fn header_click_cycles_asc_desc_none_and_hides_reset_when_unsorted() {
    let ctx = egui::Context::default();
    let cols = columns();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 300.0));
    let mut header_pos = None;
    let mut menu_pos = None;
    let run = |t: f64, events: Vec<egui::Event>, h_slot: &mut Option<egui::Pos2>, m_slot: &mut Option<egui::Pos2>| {
        let out = ctx.run_ui(egui::RawInput { time: Some(t), screen_rect: Some(screen), events, ..Default::default() }, |ui| {
            let size = ui.spacing().interact_size.y.max(ui.text_style_height(&egui::TextStyle::Body));
            let header_h = size + ui.visuals().table.cell_margin.sum().y + ui.visuals().table.outer_stroke.width;
            let btn = ui.spacing().interact_size.y.min(header_h);
            let right = ui.cursor().left() + ui.available_width();
            *m_slot = Some(egui::pos2(right - btn * 0.5, ui.cursor().top() + header_h * 0.5));
            Table::new(ui, "cycle_test", &cols).show(ui, 2, |_, _| {}, |_, mut row| {
                for _column in &cols {
                    row.col(|ui| { ui.label("cell"); });
                }
            });
        });
        if let Some(p) = find_text_center(&out.shapes, "Name") {
            *h_slot = Some(p);
        }
        let shapes = out.shapes.clone();
        out.drop_without_applying_deltas();
        shapes
    };
    let click = |pos: egui::Pos2, t: f64, h_slot: &mut Option<egui::Pos2>, m_slot: &mut Option<egui::Pos2>| {
        run(t, vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() },
        ], h_slot, m_slot);
        run(t + 0.05, vec![
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() },
        ], h_slot, m_slot)
    };
    run(0.0, Vec::new(), &mut header_pos, &mut menu_pos);
    let id = egui::Id::unique(("openecraft_table", "cycle_test", cols.iter().map(|c| &c.key).collect::<Vec<_>>()));
    let hpos = header_pos.expect("Name header");
    let mpos = menu_pos.expect("menu button");
    // Open menu while unsorted: Fit width must appear, Reset sort must not.
    click(mpos, 0.5, &mut header_pos, &mut menu_pos);
    let popup_shapes = run(0.6, Vec::new(), &mut header_pos, &mut menu_pos);
    assert!(find_text_center(&popup_shapes, "Fit width").is_some(), "expected Fit width in corner menu");
    assert!(find_text_center(&popup_shapes, "Reset sort").is_none(), "expected Reset sort hidden when unsorted");
    // Close menu by clicking it again.
    click(mpos, 1.5, &mut header_pos, &mut menu_pos);
    run(1.6, Vec::new(), &mut header_pos, &mut menu_pos);
    // 1st click -> asc, 2nd click -> desc, 3rd click -> none (spaced >1s apart so not double-click).
    click(hpos, 3.0, &mut header_pos, &mut menu_pos);
    let s1: State = ctx.data_mut(|d| d.get_persisted(id)).unwrap();
    assert_eq!(s1.sort, Some(Sort { column: 1, descending: false }));
    click(hpos, 4.5, &mut header_pos, &mut menu_pos);
    let s2: State = ctx.data_mut(|d| d.get_persisted(id)).unwrap();
    assert_eq!(s2.sort, Some(Sort { column: 1, descending: true }));
    click(hpos, 6.0, &mut header_pos, &mut menu_pos);
    let s3: State = ctx.data_mut(|d| d.get_persisted(id)).unwrap();
    assert_eq!(s3.sort, None);
}

#[test]
fn corner_menu_button_does_not_leak_into_enclosing_row_menu() {
    let ctx = egui::Context::default();
    let cols = columns();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 300.0));
    let mut card_pos = None;
    let draw = |events: Vec<egui::Event>, pos_slot: &mut Option<egui::Pos2>| {
        let out = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| {
            let menu = crate::row_menu::begin(ui, "outer_card");
            ui.horizontal(|ui| {
                let r = ui.label("Card title");
                *pos_slot = Some(r.rect.center());
                let _ = icons::button(ui, Icon::Delete, "Delete");
            });
            Table::new(ui, "nested_table", &cols).max_height(140.0).show(ui, 1, |_, _| {}, |_, mut row| {
                for _column in &cols {
                    row.col(|ui| { ui.label("row"); });
                }
            });
            menu.end(ui);
        });
        let texts: Vec<String> = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.job.text.clone()),
            _ => None,
        }).collect();
        out.drop_without_applying_deltas();
        texts
    };
    draw(Vec::new(), &mut card_pos);
    let pos = card_pos.expect("card title position");
    let right = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: Default::default() };
    draw(vec![egui::Event::PointerMoved(pos), right(true)], &mut card_pos);
    draw(vec![right(false)], &mut card_pos);
    let texts = draw(Vec::new(), &mut card_pos);
    assert!(texts.iter().any(|t| t == "Delete"), "expected card Delete entry: {texts:?}");
    assert!(!texts.iter().any(|t| t == "Table options"), "table chrome leaked into card row_menu: {texts:?}");
}

#[test]
fn the_rows_keep_their_places_while_a_field_of_the_table_has_the_focus() {
    let ctx = egui::Context::default();
    let cols = columns();
    let field = Id::unique("edited_cell");
    let draw = |mut order: Vec<usize>, focus: bool| {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 300.0))), ..Default::default() }, |ui| {
            Table::new(ui, "held_table", &cols).hold_order(ui, &mut order);
            let mut text = String::new();
            let response = ui.add(egui::TextEdit::singleline(&mut text).id(field));
            if focus {
                response.request_focus();
            } else {
                response.surrender_focus();
            }
        }).drop_without_applying_deltas();
        order
    };
    assert_eq!(draw(vec![0, 1, 2], true), [0, 1, 2]);
    assert_eq!(draw(vec![2, 0, 1], true), [0, 1, 2], "the value typed sorts the row elsewhere");
    assert_eq!(draw(vec![1, 0], true), [1, 0], "another set of rows is taken as it is");
    draw(vec![1, 0], false);
    assert_eq!(draw(vec![0, 1], false), [0, 1]);
}

#[test]
fn a_column_starts_with_the_room_its_controls_need() {
    let cols = vec![Column::new("name", "Name"), Column::new("place", "Place").min(300.0)];
    assert_eq!(fit_to_width(&cols, 400.0), [200.0, 300.0]);
    assert_eq!(fit_to_width(&cols, 800.0), [400.0, 400.0]);
}
