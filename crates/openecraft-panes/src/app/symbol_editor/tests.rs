use super::*;
use openecraft_core::symbols::LabelSide;

fn canvas_positions(pixels_per_point: f32, floating: bool, moving_pointer: bool) -> Vec<(egui::Rect, egui::Rect)> {
    let ctx = egui::Context::default();
    ctx.set_pixels_per_point(pixels_per_point);
    let mut prj = openecraft_core::sample::demo_project();
    prj.symbols.clear();
    prj.symbols.push(UserSymbol {
        key: "user:voltmeter".into(),
        name: "Voltmeter".into(),
        prims: vec![Prim::Circle { c: p(0.0, 0.0), r: 4.0, fill: false, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() }],
        ..Default::default()
    });
    let mut session = Session::new(prj, None);
    let before = session.prj.clone();
    let mut se = SymbolEditor::default();
    let mut drawing = DrawingExport::default();
    let mut positions = Vec::new();
    for frame in 0..40 {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 1000.0))),
            time: Some(f64::from(frame) / 60.0),
            ..Default::default()
        };
        if moving_pointer && frame > 2 {
            input.events.push(egui::Event::PointerMoved(se.view.center() + vec2((frame % 7) as f32 * 5.0, (frame % 5) as f32 * 5.0)));
        }
        let mut editor_rect = egui::Rect::NOTHING;
        ctx.run_ui(input, |ui| {
            editor_rect = if floating {
                egui::Window::new("symbols").default_size([960.0, 640.0]).max_size([1300.0, 900.0]).show(ui.ctx(), |ui| {
                    symbol_editor_pane(&mut session, &mut se, &mut drawing, &[], ui);
                }).unwrap().response.rect
            } else {
                ui.scope_builder(egui::UiBuilder::new().max_rect(egui::Rect::from_min_size(pos2(27.3, 63.7), vec2(1078.4, 731.3))), |ui| {
                    symbol_editor_pane(&mut session, &mut se, &mut drawing, &[], ui);
                }).response.rect
            };
        }).drop_without_applying_deltas();
        if frame > 2 {
            positions.push((se.view, editor_rect));
            assert_eq!(se.pan, egui::Vec2::ZERO);
        }
    }
    assert_eq!(session.prj, before);
    positions
}

#[test]
fn the_symbol_canvas_stays_in_place_without_navigation() {
    for pixels_per_point in [1.0, 1.25, 1.5, 2.0] {
        for floating in [false, true] {
            for moving_pointer in [false, true] {
                let positions = canvas_positions(pixels_per_point, floating, moving_pointer);
                for &(canvas, editor) in &positions[1..] {
                    let (first_canvas, first_editor) = positions[0];
                    assert!((canvas.min - first_canvas.min).length() < 0.1 && (canvas.max - first_canvas.max).length() < 0.1,
                        "scale {pixels_per_point}, floating {floating}, moving pointer {moving_pointer}: {first_canvas:?} -> {canvas:?}");
                    assert!((editor.min - first_editor.min).length() < 0.1 && (editor.max - first_editor.max).length() < 0.1,
                        "scale {pixels_per_point}, floating {floating}, moving pointer {moving_pointer}: {first_editor:?} -> {editor:?}");
                }
            }
        }
    }
}

#[test]
fn the_canvas_takes_the_room_the_window_leaves() {
    assert_eq!(canvas_size(vec2(900.0, 700.0)), vec2(900.0, 700.0));
}

#[test]
fn the_canvas_shrinks_to_the_room_that_is_left() {
    assert_eq!(canvas_size(vec2(50.0, 100.0)), vec2(50.0, 100.0));
    assert_eq!(canvas_size(vec2(-10.0, -10.0)), vec2(1.0, 1.0));
}

#[test]
fn the_properties_widen_only_as_far_as_the_list_and_the_canvas_leave() {
    let (min, default, max) = PROPS_WIDTH;
    assert!((min..=max).contains(&default));
    // Wide pane: the upper bound.
    assert_eq!(props_max(1400.0, 8.0), max);
    // Middle pane: the room the list (180), two spacings (16) and a usable canvas (120) leave.
    assert_eq!(props_max(700.0, 8.0), 384.0);
    // Narrow pane: never below the least width.
    assert_eq!(props_max(300.0, 8.0), min);
}

#[test]
fn a_measure_that_is_not_a_number_is_the_same_but_not_an_infinite_one() {
    let line = |x: f32| {
        let mut u = UserSymbol::default();
        u.prims.push(Prim::Line { a: openecraft_core::geom::p(x, 0.0), b: openecraft_core::geom::p(1.0, 1.0), dashed: Default::default(), color: None, width: 0.0 });
        u
    };
    assert!(same_symbol(&line(f32::NAN), &line(f32::NAN)));
    for (a, b) in [(f32::NAN, f32::INFINITY), (f32::INFINITY, f32::NEG_INFINITY), (f32::NAN, f32::NEG_INFINITY), (0.0, 1.0)] {
        assert!(!same_symbol(&line(a), &line(b)), "{a} and {b}");
    }
}

#[test]
fn the_copy_tree_is_built_again_only_for_another_search() {
    // An open *Copy built-in…* menu draws the tree in every frame; it is built once per search.
    let mut se = SymbolEditor::default();
    let all = se.copy_tree();
    assert!(Arc::ptr_eq(&all, &se.copy_tree()));
    se.copy_query = "heating".into();
    let found = se.copy_tree();
    assert!(!Arc::ptr_eq(&all, &found));
    assert!(Arc::ptr_eq(&found, &se.copy_tree()));
    let count = |nodes: &[CatalogNode]| nodes.iter().map(|n| n.count).sum::<usize>();
    assert!(count(&found) > 0 && count(&found) < count(&all));
    assert_eq!(count(&all), symbols::library().iter().filter(|d| symbols::alias(d.key).is_none()).count(), "every built-in symbol but the aliases");
}

#[test]
fn the_index_finds_every_built_in_symbol_as_the_library_does() {
    for d in symbols::library() {
        assert!(builtin_def(d.key).is_some_and(|f| std::ptr::eq(f, symbols::builtin(d.key).unwrap())), "{}", d.key);
    }
    assert!(builtin_def("no such symbol").is_none());
}

/// A project with the user symbols `user:used` (placed twice) and `user:spare`, and the built-in `heater` placed once.
fn usage_project() -> Project {
    let mut prj = Project::default();
    for (key, name) in [("user:used", "Used one"), ("user:spare", "Spare one")] {
        prj.symbols.push(UserSymbol { key: key.into(), name: name.into(), library: "Plant".into(), ..Default::default() });
    }
    for (id, sym) in [(1, "user:used"), (2, "user:used"), (3, "heater")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), ..Default::default() });
    }
    prj
}

fn rows(groups: &[(String, Vec<ListRow>)]) -> Vec<(&str, usize, bool)> {
    groups.iter().flat_map(|(_, rows)| rows.iter().map(|r| (r.key.as_str(), r.count, r.builtin))).collect()
}

#[test]
fn the_list_shows_the_placed_built_in_symbols_with_their_count() {
    let prj = usage_project();
    let counts = symlib::usage_counts(&prj);
    let all = list_groups(&prj, &counts, UsageFilter::All, "");
    assert_eq!(rows(&all), [("user:used", 2, false), ("user:spare", 0, false), ("heater", 1, true)]);
    assert_eq!(all.last().map(|(g, _)| g.as_str()), Some(tr("Built-in symbols")));
    assert_eq!(rows(&list_groups(&prj, &counts, UsageFilter::Used, "")), [("user:used", 2, false), ("heater", 1, true)]);
    assert_eq!(rows(&list_groups(&prj, &counts, UsageFilter::Unused, "")), [("user:spare", 0, false)]);
}

#[test]
fn a_built_in_symbol_leaves_the_list_with_its_last_placement() {
    let mut prj = usage_project();
    prj.pages[0].symbols.retain(|s| s.sym != "heater");
    let counts = symlib::usage_counts(&prj);
    assert!(rows(&list_groups(&prj, &counts, UsageFilter::All, "")).iter().all(|(key, ..)| *key != "heater"));
    assert!(rows(&list_groups(&prj, &counts, UsageFilter::Unused, "")).iter().all(|(key, ..)| *key != "heater"));
}

#[test]
fn a_copy_of_a_built_in_symbol_is_based_on_it_and_listed_as_a_project_symbol() {
    let mut prj = usage_project();
    let def = openecraft_core::symbols::builtin("heater").unwrap();
    let copy = symlib::from_def(def, &prj.symbols);
    prj.symbols.push(copy);
    let copy = prj.symbols.last().unwrap();
    assert_eq!(copy.based_on, "heater");
    assert!(copy.key.starts_with("user:") && copy.key != "heater");
    let counts = symlib::usage_counts(&prj);
    let all = list_groups(&prj, &counts, UsageFilter::All, "");
    let row = all.iter().flat_map(|(_, rows)| rows).find(|r| r.key == copy.key).unwrap();
    assert!(!row.builtin);
    assert_eq!(row.based_on, "heater");
}

#[test]
fn the_quick_filter_keeps_the_rows_its_words_match() {
    let prj = usage_project();
    let counts = symlib::usage_counts(&prj);
    assert_eq!(rows(&list_groups(&prj, &counts, UsageFilter::All, "spare")), [("user:spare", 0, false)]);
    assert_eq!(rows(&list_groups(&prj, &counts, UsageFilter::All, "heat*")), [("heater", 1, true)]);
    assert_eq!(rows(&list_groups(&prj, &counts, UsageFilter::All, "plant used")), [("user:used", 2, false)]);
    assert!(list_groups(&prj, &counts, UsageFilter::Used, "spare").is_empty());
}

#[test]
fn the_quick_filter_and_a_refused_name_are_dropped_when_the_pane_was_not_shown() {
    let mut se = SymbolEditor::default();
    let ctx = egui::Context::default();
    let draft = egui::Id::unique("draft");
    ctx.data_mut(|d| d.insert_temp(draft, NameDraft { name: "Taken".into(), until: 9.0 }));
    se.shown(&ctx, 10);
    se.list_query = "heat".into();
    se.shown(&ctx, 11);
    assert_eq!(se.list_query, "heat", "kept while the pane is drawn in every frame");
    se.shown(&ctx, 11);
    assert_eq!(se.list_query, "heat", "kept when drawn twice in a frame");
    se.shown(&ctx, 15);
    assert!(se.list_query.is_empty(), "emptied after frames without the pane");
    assert!(ctx.data_mut(|d| d.get_temp::<NameDraft>(draft)).is_none(), "a name not taken over is dropped with it");
}

#[test]
fn a_name_another_symbol_has_is_told() {
    let prj = usage_project();
    let mut u = prj.symbols[1].clone();
    assert!(!name_taken(&prj, &u), "its own name");
    u.name = " Used one ".into();
    assert!(name_taken(&prj, &u));
}

#[test]
fn a_name_is_unique_in_its_library_only() {
    let prj = usage_project();
    let mut u = prj.symbols[1].clone();
    u.name = "Used one".into();
    assert!(name_taken(&prj, &u));
    u.library = "Other".into();
    assert!(!name_taken(&prj, &u), "another library may have the name");
}

#[test]
fn what_stays_drawn_with_the_built_in_symbol_is_told() {
    let mut done = openecraft_core::ops::CopiedForAll { key: "user:heater".into(), drawn: 2, ..Default::default() };
    assert_eq!(left_message(&done, None), None);
    done.locked = 1;
    done.held = 3;
    let told = left_message(&done, None).unwrap();
    assert!(told.contains(&tr_fmt!("{} on released pages were left as they are", 1)), "{told}");
    assert!(told.contains(&tr_fmt!("{} on pages locked by other users were left as they are", 3)), "{told}");
}

#[test]
fn delete_removes_the_whole_group_and_else_the_element_under_the_pointer() {
    let line = |x: f32| Prim::Line { a: openecraft_core::geom::p(x, 0.0), b: openecraft_core::geom::p(x + 1.0, 0.0), dashed: Default::default(), color: None, width: 0.0 };
    let symbol = || UserSymbol {
        prims: vec![line(0.0), line(2.0), line(4.0)],
        pins: vec![UserPin { pos: openecraft_core::geom::p(9.0, 9.0), ..Default::default() }, UserPin { pos: openecraft_core::geom::p(8.0, 8.0), ..Default::default() }],
        ..Default::default()
    };
    let mut u = symbol();
    let mut se = SymbolEditor { group: vec![Hit::Prim(0), Hit::Prim(2), Hit::Pin(0)], hit: Some(Hit::Prim(0)), ..Default::default() };
    delete_hit(&mut se, &mut u);
    assert_eq!(u.prims.len(), 1);
    assert_eq!(u.prims[0].clone(), line(2.0));
    assert_eq!(u.pins.len(), 1);
    assert!(se.group.is_empty() && se.hit.is_none());

    let mut u = symbol();
    let mut se = SymbolEditor { hit: Some(Hit::Prim(1)), ..Default::default() };
    delete_hit(&mut se, &mut u);
    assert_eq!(u.prims.len(), 2);
    assert_eq!(u.pins.len(), 2);
}

#[test]
fn paste_adds_the_copied_elements_centred_on_the_pointer_and_selects_them() {
    let line = Prim::Line { a: openecraft_core::geom::p(0.0, 0.0), b: openecraft_core::geom::p(2.0, 0.0), dashed: Default::default(), color: None, width: 0.0 };
    let mut u = UserSymbol { prims: vec![line.clone()], ..Default::default() };
    let mut se = SymbolEditor { clip: Some(UserSymbol { prims: vec![line.clone()], ..Default::default() }), ..Default::default() };
    paste(&mut se, &mut u, Some(openecraft_core::geom::p(50.0, 50.0)));
    assert_eq!(u.prims.len(), 2);
    assert_eq!(se.group, vec![Hit::Prim(1)]);
    let c = symlib::hit_bounds(&u, Hit::Prim(1)).expect("pasted line").center();
    assert_eq!((c.x, c.y), (50.0, 50.0));
    assert_eq!(u.prims[0], line, "the original stays where it was");
}

#[test]
fn copy_takes_the_selection_and_nothing_when_it_is_empty() {
    let line = Prim::Line { a: openecraft_core::geom::p(0.0, 0.0), b: openecraft_core::geom::p(2.0, 0.0), dashed: Default::default(), color: None, width: 0.0 };
    let u = UserSymbol { prims: vec![line.clone(), line], ..Default::default() };
    let mut se = SymbolEditor::default();
    copy_selection(&mut se, &u);
    assert!(se.clip.is_none(), "nothing selected, nothing copied");
    se.group = vec![Hit::Prim(1)];
    copy_selection(&mut se, &u);
    assert_eq!(se.clip.map(|c| c.prims.len()), Some(1));
}

#[test]
fn the_snap_check_box_turns_snapping_off_for_the_editor() {
    let q = openecraft_core::geom::p(1.3, 2.7);
    let mut se = SymbolEditor::default();
    assert_eq!(se.snapped(q, 1.0), openecraft_core::geom::p(1.0, 3.0));
    se.snap = false;
    assert_eq!(se.snapped(q, 1.0), q);
}

#[test]
fn a_group_moves_as_one() {
    let line = |x: f32| Prim::Line { a: openecraft_core::geom::p(x, 0.0), b: openecraft_core::geom::p(x + 1.0, 0.0), dashed: Default::default(), color: None, width: 0.0 };
    let mut u = UserSymbol { prims: vec![line(0.0), line(10.0), line(20.0)], pins: vec![UserPin { pos: openecraft_core::geom::p(5.0, 5.0), ..Default::default() }], ..Default::default() };
    let group = [Hit::Prim(0), Hit::Prim(1), Hit::Pin(0)];
    translate_group(&mut u, &group, openecraft_core::geom::p(2.0, -1.0));
    assert_eq!(symlib::hit_bounds(&u, Hit::Prim(0)).map(|b| b.min.x), Some(2.0));
    assert_eq!(symlib::hit_bounds(&u, Hit::Prim(1)).map(|b| b.min.x), Some(12.0));
    assert_eq!(u.pins[0].pos, openecraft_core::geom::p(7.0, 4.0));
    assert_eq!(symlib::hit_bounds(&u, Hit::Prim(2)).map(|b| b.min.x), Some(20.0), "not selected: stays");
}

#[test]
fn length_of_several_lines_is_set_on_each_and_keeps_its_start() {
    let line = |x: f32, len: f32| Prim::Line { a: openecraft_core::geom::p(x, 0.0), b: openecraft_core::geom::p(x + len, 0.0), dashed: Default::default(), color: None, width: 0.0 };
    let mut u = UserSymbol { prims: vec![line(0.0, 2.0), line(10.0, 5.0)], ..Default::default() };
    for prim in &mut u.prims {
        symbol_grips::set_length(prim, 4.0);
    }
    assert_eq!(u.prims[0], line(0.0, 4.0));
    assert_eq!(u.prims[1], line(10.0, 4.0));
}

#[test]
fn pasted_connection_points_get_free_designations_keep_their_settings_and_stay_on_the_grid() {
    let p = openecraft_core::geom::p;
    let mut u = UserSymbol {
        pins: vec![UserPin { pos: p(0.0, 0.0), label: "1".into(), internal: false, ..Default::default() }, UserPin { pos: p(4.0, 0.0), label: "2".into(), internal: false, ..Default::default() }],
        bridges: vec![(0, 1)],
        ..Default::default()
    };
    u.pin_directions.insert(0, 5);
    u.pin_label_sides.insert(1, LabelSide::Left);
    let mut se = SymbolEditor { group: vec![Hit::Pin(0), Hit::Pin(1)], hit: Some(Hit::Pin(1)), ..Default::default() };
    assert!(copy_selection(&mut se, &u));
    paste(&mut se, &mut u, Some(p(21.0, 9.0)));
    let labels: Vec<&str> = u.pins.iter().map(|x| x.label.as_str()).collect();
    assert_eq!(labels, ["1", "2", "3", "4"], "no designation twice");
    assert_eq!((u.pins[2].pos, u.pins[3].pos), (p(20.0, 8.0), p(24.0, 8.0)), "moved by whole steps of the 4 mm grid");
    assert_eq!(u.pin_directions.get(&2), Some(&5));
    assert_eq!(u.pin_label_sides.get(&3), Some(&LabelSide::Left));
    assert!(u.bridges.contains(&(2, 3)), "{:?}", u.bridges);
    assert_eq!(se.group, vec![Hit::Pin(2), Hit::Pin(3)]);
}

#[test]
fn a_copy_goes_through_the_clipboard_text_and_other_texts_paste_nothing() {
    let p = openecraft_core::geom::p;
    let clip = UserSymbol {
        prims: vec![Prim::Line { a: p(0.0, 0.0), b: p(2.0, 0.0), dashed: true.into(), color: None, width: 0.0 }],
        pins: vec![UserPin { pos: p(4.0, 4.0), label: "7".into(), internal: false, ..Default::default() }],
        ..Default::default()
    };
    let back = clip_from_text(&clip_text(&clip)).expect("own text");
    assert_eq!((back.prims, back.pins), (clip.prims, clip.pins));
    assert!(clip_from_text("hello").is_none());
    assert!(clip_from_text("").is_none());
}

#[test]
fn another_symbol_starts_without_a_selection_and_lost_elements_leave_it() {
    let mut se = SymbolEditor { sel: Some("A".into()), group: vec![Hit::Prim(0), Hit::Prim(3), Hit::Pin(0)], hit: Some(Hit::Prim(3)), ..Default::default() };
    se.show_symbol(Some("A".into()));
    assert_eq!(se.group.len(), 3, "the same symbol keeps its selection");
    let line = Prim::Line { a: openecraft_core::geom::p(0.0, 0.0), b: openecraft_core::geom::p(1.0, 0.0), dashed: Default::default(), color: None, width: 0.0 };
    se.keep_valid(&UserSymbol { prims: vec![line], ..Default::default() });
    assert_eq!((se.group.clone(), se.hit), (vec![Hit::Prim(0)], None), "an undo took the others away");
    se.show_symbol(Some("B".into()));
    assert!(se.group.is_empty() && se.hit.is_none());
}

#[test]
fn a_group_with_a_connection_point_is_dragged_in_steps_of_their_grid() {
    let mut se = SymbolEditor { hit: Some(Hit::Prim(0)), ..Default::default() };
    assert_eq!(drag_step(&se), DRAW_SNAP);
    se.group = vec![Hit::Prim(0), Hit::Pin(0)];
    assert_eq!(drag_step(&se), GRID);
}

/// Clicks the points with the tool, the pointer exactly at each.
fn draw(tool: SymTool, clicks: &[(f32, f32)]) -> (SymbolEditor, UserSymbol) {
    let (mut se, mut u) = (SymbolEditor::default(), UserSymbol::default());
    se.set_tool(tool);
    for &(x, y) in clicks {
        se.add_point(&mut u, p(x, y), p(x, y));
    }
    (se, u)
}

#[test]
fn a_polyline_ends_open_or_closes_at_its_first_point() {
    let corners = [(0.0, 0.0), (4.0, 0.0), (4.0, 0.0), (4.0, 3.0)];
    let (mut se, mut u) = draw(SymTool::Polyline, &corners);
    assert!(u.prims.is_empty());
    se.finish_polyline(&mut u, false);
    assert!(matches!(&u.prims[..], [Prim::Poly { pts, closed: false, fill: false, .. }] if pts.len() == 3), "{:?}", u.prims);
    assert_eq!((se.hit, se.points.len()), (Some(Hit::Prim(0)), 0));
    let (se, u) = draw(SymTool::Polyline, &[&corners[..], &[(0.0, 0.0)]].concat());
    assert!(matches!(&u.prims[..], [Prim::Poly { pts, closed: true, .. }] if pts.len() == 3) && se.points.is_empty());
    // Two points are a line, one is nothing.
    let (mut se, mut u) = draw(SymTool::Polyline, &corners[..2]);
    se.finish_polyline(&mut u, false);
    assert!(matches!(&u.prims[..], [Prim::Line { .. }]));
    let (mut se, mut u) = draw(SymTool::Polyline, &corners[..1]);
    se.finish_polyline(&mut u, false);
    assert!(u.prims.is_empty() && se.points.is_empty());
}

#[test]
fn arcs_and_semicircles_take_three_clicks() {
    let (se, u) = draw(SymTool::Arc, &[(-2.0, 0.0), (2.0, 0.0), (0.0, 1.0)]);
    assert!(matches!(&u.prims[..], [Prim::Poly { pts, closed: false, .. }] if pts.iter().any(|q| q.dist(p(0.0, 1.0)) < 1e-3)) && se.points.is_empty());
    let (_, u) = draw(SymTool::HalfCircle, &[(-2.0, 0.0), (2.0, 0.0), (1.0, 0.5)]);
    assert!(matches!(&u.prims[..], [Prim::Poly { pts, .. }] if pts.iter().any(|q| q.dist(p(0.0, 2.0)) < 1e-3)));
    // A third point on the line of the others gives no arc; the next click still does.
    let (mut se, mut u) = draw(SymTool::Arc, &[(-2.0, 0.0), (2.0, 0.0), (1.0, 0.0)]);
    assert_eq!((u.prims.len(), se.points.len()), (0, 2));
    se.add_point(&mut u, p(0.0, -1.0), p(0.0, -1.0));
    assert_eq!(u.prims.len(), 1);
    // Esc drops the points first, then the tool.
    let (mut se, _) = draw(SymTool::Arc, &[(0.0, 0.0)]);
    se.cancel();
    assert_eq!((se.points.len(), se.tool), (0, SymTool::Arc));
    se.cancel();
    assert_eq!(se.tool, SymTool::Select);
}

#[test]
fn the_polygon_tool_closes_what_the_polyline_tool_leaves_open() {
    let p = openecraft_core::geom::p;
    for (tool, closes) in [(SymTool::Polyline, false), (SymTool::Polygon, true)] {
        for on_first in [false, true] {
            let mut se = SymbolEditor { tool, ..Default::default() };
            let mut u = UserSymbol { prims: Vec::new(), ..Default::default() };
            let corners = [p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0)];
            for q in corners {
                se.add_point(&mut u, q, q);
            }
            if on_first {
                se.add_point(&mut u, corners[0], corners[0]);
            } else {
                se.finish_polyline(&mut u, false);
            }
            assert!(matches!(u.prims.as_slice(), [Prim::Poly { pts, closed, .. }] if pts[..] == corners && *closed == (closes || on_first)), "{:?}", u.prims);
            assert!(se.points.is_empty());
        }
    }
}

#[test]
fn every_tool_has_an_icon_and_a_name_of_its_own() {
    let tools: Vec<_> = SymTool::GROUPS.iter().copied().flatten().collect();
    for (i, a) in tools.iter().enumerate() {
        assert!(tools[i + 1..].iter().all(|b| a.0 != b.0 && a.1 != b.1 && a.2 != b.2), "{a:?}");
    }
    assert_eq!(tools.len(), 15);
}

#[test]
fn a_reordered_selection_stays_selected() {
    let circle = |r: f32| Prim::Circle { c: P::default(), r, fill: true, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() };
    let mut u = UserSymbol { prims: vec![circle(1.0), circle(2.0), circle(3.0)], ..Default::default() };
    let mut se = SymbolEditor { group: vec![Hit::Prim(1), Hit::Prim(0), Hit::Pin(0)], hit: Some(Hit::Prim(0)), ..Default::default() };
    reorder_selection(&mut se, &mut u, symlib::Order::Front);
    assert_eq!(u.prims, [circle(3.0), circle(1.0), circle(2.0)]);
    assert_eq!((se.group, se.hit), (vec![Hit::Prim(2), Hit::Prim(1), Hit::Pin(0)], Some(Hit::Prim(1))));
}

#[test]
fn a_selected_graphic_keeps_its_colour_and_its_place_in_the_order() {
    fn circles(shape: &egui::Shape, out: &mut Vec<(egui::Color32, egui::Color32)>) {
        match shape {
            egui::Shape::Vec(all) => all.iter().for_each(|s| circles(s, out)),
            // The grips are smaller.
            egui::Shape::Circle(c) if c.radius > 20.0 => out.push((c.fill, c.stroke.color)),
            _ => {}
        }
    }
    let circle = |x: f32, color| Prim::Circle { c: P { x, y: 0.0 }, r: 4.0, fill: true, color: Some(color), width: 0.0, dashed: Default::default(), paint: Default::default() };
    let drawn = |hit: Option<Hit>| {
        let mut u = UserSymbol { prims: vec![circle(0.0, [200, 30, 30]), circle(2.0, [0, 80, 200])], ..Default::default() };
        let mut se = SymbolEditor { hit, group: hit.into_iter().collect(), ..Default::default() };
        let mut out = egui::Context::default().run_ui(egui::RawInput::default(), |ui| canvas(ui, &mut se, &mut u, vec2(600.0, 400.0)));
        out.textures_delta.clear();
        let mut all = Vec::new();
        out.shapes.iter().for_each(|s| circles(&s.shape, &mut all));
        all
    };
    let plain = drawn(None);
    assert!(plain.len() >= 2, "{plain:?}");
    assert_eq!(drawn(Some(Hit::Prim(0))), plain);
}

#[test]
fn a_text_is_taken_anywhere_on_what_it_shows() {
    let block = PropertyBlock {
        rows: vec![BlockRow::Text("Main contactor".into()), BlockRow::Property("part.number".into())],
        pos: p(0.0, 20.0), step: p(0.0, 3.0), size: 2.5, anchor: Anchor::Left, angle: 0.0, align: BlockAlign::Start, color: None,
    };
    let field = Prim::Field { pos: p(0.0, 0.0), size: 2.5, anchor: Anchor::Left, kind: FieldKind::FunctionText, angle: Some(90.0) };
    let line = Prim::Line { a: p(-5.0, 20.0), b: p(40.0, 20.0), dashed: Default::default(), color: None, width: 0.0 };
    let u = UserSymbol {
        prims: vec![field, Prim::PropertyBlock(block), line],
        pins: vec![UserPin { pos: p(12.0, 40.0), ..Default::default() }],
        default_function_text: "Conveyor".into(),
        ..Default::default()
    };
    for (owner, field) in text_fields::symbol::fields(&u.prims, &symbol_preview(&u)).iter().enumerate() {
        let (start, end) = ((field.corners[0] + field.corners[3]) * 0.5, (field.corners[1] + field.corners[2]) * 0.5);
        assert!(start.dist(end) > 8.0, "{field:?}");
        // From its first to its last letter, also where a line runs through it.
        for k in [0.05, 0.5, 0.95] {
            assert_eq!(element_at(&u, start + (end - start) * k, 0.1), Some(Hit::Prim(owner)), "{k} {}", field.text);
        }
    }
    assert_eq!(element_at(&u, p(38.0, 20.0), 0.1), Some(Hit::Prim(2)));
    assert_eq!(element_at(&u, p(12.0, 40.0), 0.1), Some(Hit::Pin(0)));
    assert_eq!(element_at(&u, p(80.0, 80.0), 0.1), None);
}

#[test]
fn the_element_under_the_pointer_is_highlighted_until_it_is_selected() {
    let frames = |group: Vec<Hit>, at: Option<P>| {
        let line = Prim::Line { a: p(-8.0, 0.0), b: p(8.0, 0.0), dashed: Default::default(), color: None, width: 0.0 };
        let mut u = UserSymbol { prims: vec![line], ..Default::default() };
        let mut se = SymbolEditor { hit: group.last().copied(), group, ..Default::default() };
        let ctx = egui::Context::default();
        let mut frame = |events| {
            let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| canvas(ui, &mut se, &mut u, vec2(600.0, 400.0)));
            out.textures_delta.clear();
            out.shapes.into_iter().map(|s| s.shape).collect::<Vec<_>>()
        };
        // The line runs through the middle of the canvas.
        let drawn = frame(Vec::new());
        let middle = drawn.iter().filter_map(|s| if let egui::Shape::LineSegment { points: [a, b], .. } = s { Some((*a, *b)) } else { None }).next_back().map(|(a, b)| a + (b - a) * 0.5);
        let pos = at.map_or(middle.unwrap(), |q| pos2(q.x, q.y));
        frame(vec![egui::Event::PointerMoved(pos)]);
        frame(Vec::new()).iter().filter(|s| matches!(s, egui::Shape::Path(path) if path.closed && path.points.len() == 4)).count()
    };
    let nothing = frames(Vec::new(), Some(p(20.0, 60.0)));
    assert_eq!(frames(Vec::new(), None), nothing + 1);
    assert_eq!(frames(vec![Hit::Prim(0)], None), frames(vec![Hit::Prim(0)], Some(p(20.0, 60.0))));
}

#[test]
fn a_retired_symbol_stays_in_the_list_and_is_marked() {
    let mut prj = usage_project();
    prj.symbols.iter_mut().for_each(|u| u.retired = u.key == "user:used");
    let counts = symlib::usage_counts(&prj);
    let all = list_groups(&prj, &counts, UsageFilter::All, "");
    let marked: Vec<_> = all.iter().flat_map(|(_, rows)| rows).map(|r| (r.key.as_str(), r.retired)).collect();
    assert_eq!(marked, [("user:used", true), ("user:spare", false), ("heater", false)]);
}

#[test]
fn deleting_a_symbol_parts_name_lists_them_and_asks_first() {
    use crate::test_steps::{click, no_step, one_step};
    use openecraft_core::parts::{FunctionTemplate, Part};
    let ctx = egui::Context::default();
    let mut prj = openecraft_core::sample::demo_project();
    prj.symbols.clear();
    prj.symbols.push(UserSymbol { key: "user:a".into(), name: "Pump".into(), ..Default::default() });
    for n in 1..=12 {
        let function = FunctionTemplate { symbol: "user:a".into(), ..Default::default() };
        prj.parts.push(Part { number: format!("T.{n}"), functions: vec![function], ..Default::default() });
    }
    let mut session = Session::new(prj, None);
    let mut se = SymbolEditor::default();
    let step = no_step(&mut session, |s| {
        let mut pane = |text: &str| click(&ctx, text, |ui| symbol_editor_pane(s, &mut se, &mut Default::default(), &[], ui));
        pane("Delete");
        // `click` fails when the text is not drawn: the first part, the last one shown and the rest.
        for text in ["T.1: Function 1", "T.10: Function 1", "and 2 more parts"] {
            pane(text);
        }
        pane("Cancel");
        assert!(se.delete_ask.is_none());
        click(&ctx, "Delete", |ui| symbol_editor_pane(s, &mut se, &mut Default::default(), &[], ui));
        click(&ctx, "Delete", |ui| delete_ask(&s.prj, &mut se, ui.ctx())).expect("confirmed")
    });
    assert!(se.delete_ask.is_none());
    let parts = session.prj.parts.clone();
    one_step(&mut session, "remove_user_symbol", |s| symbol_step(s, &mut se, step));
    assert!(session.prj.symbols.is_empty() && session.prj.parts == parts);
}
