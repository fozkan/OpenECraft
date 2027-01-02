use openecraft_core::ops::ClipExt;
use super::*;
use openecraft_core::analysis::Analysis;
use openecraft_core::sample::demo_project;
use egui::{Event, Modifiers, RawInput};

#[test]
fn context_menu_stays_present_while_pressing_its_command() {
    let ctx = egui::Context::default();
    let mut prj = Project::default();
    let idx = Index::build(&prj);
    let an = Analysis::build(&prj);
    let mut ed = Editor::default();
    let mut frame = |events: Vec<Event>, open: bool| {
        let mut response = false;
        let mut button = Rect::NOTHING;
        let mut clicked = false;
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 700.))), events, ..Default::default() };
        ctx.run_ui(input, |ui| {
            let out = ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(&mut prj), 0, &idx, &an);
            response = out.response.is_some();
            if let Some(resp) = out.response {
                let mut popup = egui::Popup::context_menu(&resp);
                if open { popup = popup.open_memory(egui::SetOpenCommand::Bool(true)); }
                popup.show(|ui| {
                    let r = ui.button(tr("Rename cable…"));
                    button = r.rect;
                    if r.clicked() { clicked = true; ui.close(); }
                });
            }
        }).drop_without_applying_deltas();
        (response, button, clicked)
    };
    frame(vec![Event::PointerMoved(pos2(200., 200.))], true);
    let (_, bounds, _) = frame(vec![], false);
    assert!(bounds.is_finite());
    let at = bounds.center();
    frame(vec![Event::PointerMoved(at)], false);
    let (present, _, clicked) = frame(vec![button(at, true)], false);
    assert!(present, "the menu must still be drawn while its command is pressed");
    assert!(!clicked);
    assert!(frame(vec![button(at, false)], false).2, "releasing activates the menu command");
}

#[test]
fn cable_definition_labels_are_selectable_in_both_directions_and_orientations() {
    let mut prj = Project::default();
    prj.cables.push(Cable { id: 10, tag: "=A+CC-W1".into(), cores: "BN BU GNYE".into(), cable_type: "NYM-J".into(), cross_section: "1.5".into(), ..Default::default() });
    let ed = Editor { zoom: 8., ..Default::default() };
    for (a, b) in [(p(40., 60.), p(80., 60.)), (p(80., 60.), p(40., 60.)), (p(60., 40.), p(60., 80.)), (p(60., 80.), p(60., 40.))] {
        prj.pages[0].cable_defs = vec![CableDef { id: 30, a, b, cable: "=A+CC-W1".into(), shield: false, ..Default::default() }];
        let bounds = render::cable_def_text_bounds(&prj, &prj.pages[0], &prj.pages[0].cable_defs[0]);
        assert_eq!(bounds.len(), 3);
        for r in bounds { assert_eq!(ed.hit(&prj, 0, r.center()), Some(30)); }
        assert_eq!(ed.hit(&prj, 0, p(200., 200.)), None);
    }
}

#[test]
fn cable_definition_tool_reports_all_crossings_and_leaves_shortage_unassigned() {
    let mut prj = Project::default();
    for i in 0..5 {
        prj.pages[0].wires.push(Wire { id: 100 + i, a: p(40. + i as f32 * 8., 40.), b: p(40. + i as f32 * 8., 100.), ..Default::default() });
    }
    prj.cables.push(Cable { id: 90, tag: "-W1".into(), cores: "BN BK GY GNYE".into(), ..Default::default() });
    prj.fix_next_id();
    let wires = prj.pages[0].wires.clone();
    let mut ed = Editor { tool: Tool::CableDef, cable_target: "-W1".into(), pts: vec![p(36., 60.), p(76., 60.)], ..Default::default() };
    let mut out = CanvasOutput::default();
    ed.complete(&mut prj, 0, &mut out);
    assert!(out.open_properties);
    assert_eq!(prj.pages[0].wires, wires);
    let def = &prj.pages[0].cable_defs[0];
    assert_eq!(out.message, Some(cabledef::plan(&prj, 0, def.a, def.b, "-W1").summary()));
    assert_eq!(ed.selection, BTreeSet::from([def.id]));
}

#[test]
fn electrical_items_remain_selectable_inside_page_graphics() {
    use openecraft_core::{symbols::{Func, Prim}, symlib::UserSymbol};
    let mut prj = Project::default();
    prj.symbols.push(UserSymbol {
        key: "user:frame".into(), func: Func::Graphic,
        prims: vec![Prim::Line { a: p(0., 0.), b: p(300., 200.), dashed: Default::default(), color: None, width: 0.0 }],
        ..Default::default()
    });
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "user:frame".into(), ..Default::default() });
    prj.pages[0].symbols.push(coil(2, p(100., 100.), "-K1"));
    prj.pages[0].wires.push(Wire { id: 3, a: p(80., 100.), b: p(80., 160.), ..Default::default() });
    prj.pages[0].junctions.push(Junction { id: 4, pos: p(80., 120.), ..Default::default() });
    let ed = Editor { zoom: 8., ..Default::default() };
    assert_eq!(ed.hit(&prj, 0, p(80., 145.)), Some(3), "wire inside the frame");
    assert_eq!(ed.hit(&prj, 0, p(80., 120.)), Some(4), "junction inside the frame");
    assert_eq!(ed.hit(&prj, 0, p(100., 100.)), Some(2), "device keeps priority");
    assert_eq!(ed.hit(&prj, 0, p(200., 150.)), Some(1), "artwork remains selectable");
}

#[test]
fn full_crosshair_spans_the_canvas_at_the_snapped_working_point() {
    let mut prj = Project::default();
    let idx = Index::build(&prj);
    let an = Analysis::build(&prj);
    let mut ed = Editor {
        tool: Tool::Text,
        full_crosshair: true,
        show_grid: false,
        zoom: 1.0,
        offset: Vec2::ZERO,
        fit_pending: false,
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
    let mut canvas_rect = Rect::NOTHING;
    let input = RawInput {
        screen_rect: Some(screen),
        events: vec![Event::PointerMoved(pos2(101.0, 107.0))],
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        canvas_rect = ui.available_rect_before_wrap();
        ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(&mut prj), 0, &idx, &an);
    });
    let guides: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::LineSegment { points, stroke } if (stroke.width - 0.8).abs() < 0.01 => Some(*points),
            _ => None,
        })
        .collect();
    output.textures_delta.clear();
    let center = pos2(canvas_rect.min.x + 100.0, canvas_rect.min.y + 108.0);
    assert_eq!(
        guides,
        vec![
            [pos2(canvas_rect.left(), center.y), pos2(canvas_rect.right(), center.y)],
            [pos2(center.x, canvas_rect.top()), pos2(center.x, canvas_rect.bottom())],
        ]
    );
}

#[test]
fn select_tool_uses_a_crosshair_cursor_and_shows_full_guides() {
    let mut prj = Project::default();
    let idx = Index::build(&prj);
    let an = Analysis::build(&prj);
    let mut ed = Editor {
        full_crosshair: true,
        show_grid: false,
        zoom: 1.0,
        offset: Vec2::ZERO,
        fit_pending: false,
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
        events: vec![Event::PointerMoved(pos2(101.0, 107.0))],
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(&mut prj), 0, &idx, &an);
    });
    let guides = output
        .shapes
        .iter()
        .filter(|s| matches!(&s.shape, egui::Shape::LineSegment { stroke, .. } if (stroke.width - 0.8).abs() < 0.01))
        .count();
    assert_eq!(guides, 2);
    assert_eq!(output.platform_output.cursor_icon, egui::CursorIcon::None);
    assert!(ed.snap_cache.is_none(), "idle selection should not rebuild page snap lines");
    output.textures_delta.clear();
}

#[test]
fn pointer_snapping_reuses_and_refreshes_cached_page_lines() {
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire {
        id: 1,
        a: p(0.0, 103.0),
        b: p(500.0, 103.0),
        ..Default::default()
    });
    let mut ed = Editor { grid: 4.0, ..Default::default() };
    assert_eq!(ed.snap_pointer(&prj, 0, 42, p(100.0, 102.0), None), p(100.0, 103.0));
    let xs = ed.snap_cache.as_ref().unwrap().lines.xs.as_ptr();
    assert_eq!(ed.snap_pointer(&prj, 0, 42, p(100.0, 102.0), None), p(100.0, 103.0));
    assert_eq!(ed.snap_cache.as_ref().unwrap().lines.xs.as_ptr(), xs);

    prj.pages[0].wires.push(Wire {
        id: 2,
        a: p(0.0, 206.0),
        b: p(500.0, 206.0),
        ..Default::default()
    });
    assert_eq!(ed.snap_pointer(&prj, 0, 42, p(100.0, 205.8), None), p(100.0, 206.0));
    assert_eq!(ed.snap_cache.as_ref().unwrap().wires, 2);
}

#[test]
fn full_crosshair_follows_a_connection_definition_point_on_a_wire() {
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire {
        id: 1,
        a: p(0.0, 103.0),
        b: p(500.0, 103.0),
        ..Default::default()
    });
    let idx = Index::build(&prj);
    let an = Analysis::build(&prj);
    let mut ed = Editor {
        tool: Tool::ConnDef,
        full_crosshair: true,
        show_grid: false,
        grid: 4.0,
        zoom: 1.0,
        offset: Vec2::ZERO,
        fit_pending: false,
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
    let mut canvas_rect = Rect::NOTHING;
    let input = RawInput {
        screen_rect: Some(screen),
        events: vec![Event::PointerMoved(pos2(101.0, 107.0))],
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        canvas_rect = ui.available_rect_before_wrap();
        ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(&mut prj), 0, &idx, &an);
    });
    let guides: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::LineSegment { points, stroke } if (stroke.width - 0.8).abs() < 0.01 => {
                Some(*points)
            }
            _ => None,
        })
        .collect();
    output.textures_delta.clear();
    let center = pos2(canvas_rect.min.x + 101.0, canvas_rect.min.y + 103.0);
    assert_eq!(
        guides,
        vec![
            [
                pos2(canvas_rect.left(), center.y),
                pos2(canvas_rect.right(), center.y)
            ],
            [
                pos2(center.x, canvas_rect.top()),
                pos2(center.x, canvas_rect.bottom())
            ],
        ]
    );
}

#[test]
fn a_window_over_the_canvas_hides_the_crosshair() {
    let mut prj = Project::default();
    let idx = Index::build(&prj);
    let an = Analysis::build(&prj);
    let mut ed = Editor { tool: Tool::Text, full_crosshair: true, show_grid: false, zoom: 1.0, offset: Vec2::ZERO, fit_pending: false, ..Default::default() };
    let ctx = egui::Context::default();
    let title = String::from("covering");
    let mut run = |covered: bool| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            events: vec![Event::PointerMoved(pos2(101.0, 107.0))],
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            if covered {
                egui::Window::new(title.as_str()).fixed_pos(pos2(40.0, 40.0)).fixed_size(vec2(200.0, 200.0)).show(ui.ctx(), |ui| {
                    ui.allocate_space(vec2(200.0, 200.0));
                });
            }
            ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(&mut prj), 0, &idx, &an);
        });
        output.textures_delta.clear();
        let guides = output.shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::LineSegment { stroke, .. } if (stroke.width - 0.8).abs() < 0.01)).count();
        (guides, output.platform_output.cursor_icon)
    };
    assert_eq!(run(false).0, 2);
    // egui hit-tests against the layers of the previous frame: the window counts from
    // its second frame on.
    run(true);
    let (guides, cursor) = run(true);
    assert_eq!(guides, 0, "no crosshair through the window");
    assert_ne!(cursor, egui::CursorIcon::None, "the window keeps the normal pointer");
    run(false);
    assert_eq!(run(false).0, 2);
}

/// Runs one editor frame on page `page` with the given input events.
fn frame(ed: &mut Editor, ctx: &egui::Context, prj: &mut Project, page: usize, events: Vec<Event>) -> CanvasOutput {
    frame_with(ed, ctx, prj, page, events, Modifiers::default())
}

/// A frame with the modifier keys `modifiers` held.
fn frame_with(ed: &mut Editor, ctx: &egui::Context, prj: &mut Project, page: usize, events: Vec<Event>, modifiers: Modifiers) -> CanvasOutput {
    let idx = Index::build(prj);
    let an = Analysis::build(prj);
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))),
        events: std::iter::once(Event::ModifiersChanged(modifiers)).chain(events).collect(),
        ..Default::default()
    };
    let mut canvas = CanvasOutput::default();
    let mut out = ctx.run_ui(input, |ui| {
        canvas = ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(prj), page, &idx, &an);
    });
    out.textures_delta.clear();
    canvas
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() }
}

fn secondary_button(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers }
}

/// Replay a drag over the sheet using a local vendor sample without checking it into the repository.
#[test]
#[ignore = "requires OPENECRAFT_DRAG_EDZ pointing to a schematic part archive"]
fn drag_imported_edz_part_onto_sheet() {
    use openecraft_core::symlib::ema;
    let bytes = std::fs::read(std::env::var("OPENECRAFT_DRAG_EDZ").unwrap()).unwrap();
    let part = openecraft_edz::read(&bytes).unwrap().parts.remove(0);
    let variants: Vec<ema::Variant> = part.eplan_variants.iter().map(|v| serde::Deserialize::deserialize(v.as_ref()).unwrap()).collect();
    let mut prj = Project::new_default();
    ema::import_project(&mut prj, &variants);
    let (ctx, mut ed) = (egui::Context::default(), Editor::default());
    let idx = Index::build(&prj);
    let an = Analysis::build(&prj);
    let mut paint = |events| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 800.))),
            events,
            ..Default::default()
        };
        let mut drop = None;
        let mut output = ctx.run_ui(input, |ui| drop = ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(&mut prj), 0, &idx, &an).dropped_part);
        output.textures_delta.clear();
        drop
    };
    let start = pos2(240., 200.);
    paint(vec![Event::PointerMoved(start), button(start, true)]);
    egui::DragAndDrop::set_payload(&ctx, PartDrag { number: part.number.clone() });
    let now = std::time::Instant::now();
    for i in 1..=100 {
        assert!(paint(vec![Event::PointerMoved(start + vec2(i as f32, 0.))]).is_none());
    }
    println!("100 schematic pointer frames: {:?}", now.elapsed());
    let (number, at) = paint(vec![button(start + vec2(100., 0.), false)]).expect("part released over schematic");
    assert_eq!(number, part.number);
    let (key, pins) = ema::part_symbol(&mut prj, &part, None).expect("schematic representation");
    assert!(!pins.is_empty());
    assert!(ed.place_part_at(&mut prj, 0, key, pins, &number, at).placed.is_some());
}

#[test]
fn macro_insertion_waits_for_the_click() {
    let mut prj = demo_project();
    let page = 1;
    let sel: BTreeSet<u64> = prj.pages[page].symbols.iter().filter(|s| s.tag == "-K1").map(|s| s.id).collect();
    let clip = ops::copy(&prj.pages[page], &sel);
    let before = prj.pages[page].symbols.len();
    let ctx = egui::Context::default();
    let mut ed = Editor { insert: Some(clip), ..Default::default() };
    ed.set_tool(Tool::Insert);
    // Frames without a click keep the macro (regression: it was taken on the first frame).
    let at = pos2(600.0, 400.0);
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    frame(&mut ed, &ctx, &mut prj, page, vec![Event::PointerMoved(at)]);
    assert!(ed.insert.is_some());
    assert_eq!(prj.pages[page].symbols.len(), before);
    // A click inserts it once and returns to the select tool.
    frame(&mut ed, &ctx, &mut prj, page, vec![button(at, true)]);
    frame(&mut ed, &ctx, &mut prj, page, vec![button(at, false)]);
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    assert!(ed.insert.is_none());
    assert_eq!(ed.tool, Tool::Select);
    assert_eq!(prj.pages[page].symbols.len(), before + sel.len());
    assert_eq!(ed.selection.len(), sel.len());
}

#[test]
fn the_handle_of_a_macro_is_picked_on_a_released_page_too() {
    let mut prj = demo_project();
    prj.pages[0].locked = true;
    let before = prj.clone();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::MacroHandle);
    click(&mut ed, &ctx, &mut prj, 0, p(40.0, 60.0));
    let handle = ed.macro_handle.take().expect("the click gives the point");
    assert!((handle - p(40.0, 60.0)).len() < 5.0 && ed.tool == Tool::Select, "{handle:?}");
    // Another page ends the tool without a point, as Esc does.
    ed.set_tool(Tool::MacroHandle);
    ed.leave_page();
    assert!(ed.tool == Tool::Select && ed.macro_handle.is_none());
    assert_eq!(prj, before);
}

#[test]
fn released_pages_are_not_edited() {
    let mut prj = demo_project();
    let page = 1;
    prj.pages[page].locked = true;
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ed.set_tool(Tool::Place("coil"));
    let before = prj.pages[page].symbols.len();
    let at = pos2(600.0, 400.0);
    frame(&mut ed, &ctx, &mut prj, page, vec![Event::PointerMoved(at)]);
    frame(&mut ed, &ctx, &mut prj, page, vec![button(at, true)]);
    frame(&mut ed, &ctx, &mut prj, page, vec![button(at, false)]);
    assert_eq!(prj.pages[page].symbols.len(), before);
    // Unlocked, the same click places the coil.
    prj.pages[page].locked = false;
    frame(&mut ed, &ctx, &mut prj, page, vec![button(at, true)]);
    frame(&mut ed, &ctx, &mut prj, page, vec![button(at, false)]);
    assert_eq!(prj.pages[page].symbols.len(), before + 1);
}

#[test]
fn pages_locked_by_other_users_are_not_edited() {
    let mut prj = demo_project();
    let page = 1;
    let ctx = egui::Context::default();
    let mut ed = Editor { read_only: true, ..Editor::default() };
    ed.set_tool(Tool::Place("coil"));
    let before = prj.pages[page].symbols.len();
    let at = pos2(600.0, 400.0);
    frame(&mut ed, &ctx, &mut prj, page, vec![Event::PointerMoved(at)]);
    frame(&mut ed, &ctx, &mut prj, page, vec![button(at, true)]);
    frame(&mut ed, &ctx, &mut prj, page, vec![button(at, false)]);
    assert_eq!(prj.pages[page].symbols.len(), before);
    ed.read_only = false;
    frame(&mut ed, &ctx, &mut prj, page, vec![button(at, true)]);
    frame(&mut ed, &ctx, &mut prj, page, vec![button(at, false)]);
    assert_eq!(prj.pages[page].symbols.len(), before + 1);
}

#[test]
fn review_tools_work_on_released_pages() {
    let mut prj = demo_project();
    let page = 1;
    prj.pages[page].locked = true;
    let ctx = egui::Context::default();
    let mut ed = Editor { read_only: true, ..Editor::default() };
    ed.set_tool(Tool::Comment);
    let at = pos2(600.0, 400.0);
    frame(&mut ed, &ctx, &mut prj, page, vec![Event::PointerMoved(at)]);
    frame(&mut ed, &ctx, &mut prj, page, vec![button(at, true)]);
    let out = frame(&mut ed, &ctx, &mut prj, page, vec![button(at, false)]);
    assert!(matches!(out.review, Some(ReviewInput::Comment(_))));

    // Markup rectangles take two clicks.
    ed.set_tool(Tool::Markup(MarkupKind::Rect, Pen::Green));
    let b = pos2(700.0, 450.0);
    frame(&mut ed, &ctx, &mut prj, page, vec![button(at, true)]);
    let out = frame(&mut ed, &ctx, &mut prj, page, vec![button(at, false)]);
    assert!(out.review.is_none());
    frame(&mut ed, &ctx, &mut prj, page, vec![Event::PointerMoved(b), button(b, true)]);
    let out = frame(&mut ed, &ctx, &mut prj, page, vec![button(b, false)]);
    match out.review {
        Some(ReviewInput::Markup(MarkupKind::Rect, Pen::Green, a, b)) => assert!(b.x > a.x && b.y > a.y),
        other => panic!("{other:?}"),
    }
}

const SCREEN: Rect = Rect { min: pos2(0.0, 0.0), max: pos2(1200.0, 800.0) };

/// Clicks at the page point `q`.
fn click(ed: &mut Editor, ctx: &egui::Context, prj: &mut Project, page: usize, q: P) {
    let at = ed.w2s(SCREEN, q);
    frame(ed, ctx, prj, page, vec![Event::PointerMoved(at)]);
    frame(ed, ctx, prj, page, vec![button(at, true)]);
    frame(ed, ctx, prj, page, vec![button(at, false)]);
    // Moving away avoids double clicks with the next click.
    frame(ed, ctx, prj, page, vec![Event::PointerMoved(at + vec2(300.0, 0.0))]);
}

fn ready(ed: &mut Editor, ctx: &egui::Context, prj: &mut Project) {
    frame(ed, ctx, prj, 0, vec![]);
    frame(ed, ctx, prj, 0, vec![]);
}

#[test]
fn dimension_tool_takes_three_clicks() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Dimension(DimKind::Horizontal));
    click(&mut ed, &ctx, &mut prj, 0, p(40.0, 40.0));
    click(&mut ed, &ctx, &mut prj, 0, p(80.0, 48.0));
    assert!(prj.pages[0].graphics().dimensions().is_empty());
    click(&mut ed, &ctx, &mut prj, 0, p(60.0, 28.0));
    let d = &prj.pages[0].graphics().dimensions()[0];
    assert_eq!((d.a, d.b), (p(40.0, 40.0), p(80.0, 48.0)));
    assert!((d.offset - 12.0).abs() < 1e-4);
    assert_eq!(openecraft_core::graphics::dim_text(d), "40");
}

#[test]
fn a_radius_takes_three_clicks_and_an_angle_four() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Dimension(DimKind::Radius));
    for q in [p(40.0, 40.0), p(60.0, 40.0), p(72.0, 40.0)] {
        click(&mut ed, &ctx, &mut prj, 0, q);
    }
    let d = prj.pages[0].graphics().dimensions()[0].clone();
    assert_eq!((openecraft_core::graphics::dim_text(&d), d.offset), ("R20".to_string(), 12.0));
    ed.set_tool(Tool::Dimension(DimKind::Angle));
    for q in [p(40.0, 80.0), p(80.0, 80.0), p(40.0, 120.0)] {
        click(&mut ed, &ctx, &mut prj, 0, q);
        assert_eq!(prj.pages[0].graphics().dimensions().len(), 1);
    }
    click(&mut ed, &ctx, &mut prj, 0, p(60.0, 100.0));
    assert_eq!(openecraft_core::graphics::dim_text(&prj.pages[0].graphics().dimensions()[1]), "90°");
}

#[test]
fn a_chain_goes_on_with_every_click_until_it_is_ended() {
    for (baseline, texts, offsets) in [(false, ["20", "40"], [12.0, 20.0]), (true, ["20", "60"], [12.0, 19.0])] {
        let mut prj = Project::default();
        let ctx = egui::Context::default();
        let mut ed = Editor::default();
        ready(&mut ed, &ctx, &mut prj);
        ed.set_tool(Tool::DimensionChain { baseline });
        // The place of the line above the points makes it horizontal. The last click has no distance in that direction.
        for q in [p(40.0, 40.0), p(60.0, 48.0), p(52.0, 28.0), p(100.0, 48.0), p(100.0, 60.0)] {
            click(&mut ed, &ctx, &mut prj, 0, q);
        }
        let made = prj.pages[0].graphics().dimensions().to_vec();
        let n = if baseline { 3 } else { 2 };
        assert_eq!(made.len(), n, "baseline {baseline}");
        for (d, (text, offset)) in made.iter().zip(texts.into_iter().zip(offsets)) {
            assert_eq!((d.kind, openecraft_core::graphics::dim_text(d).as_str()), (DimKind::Horizontal, text));
            assert!((d.offset - offset).abs() < 1e-3, "{} instead of {offset}", d.offset);
        }
        assert!(ed.cancel_step() && !ed.busy(), "Esc ends the chain, the tool stays");
        assert_eq!(ed.tool, Tool::DimensionChain { baseline });
    }
}

#[test]
fn a_mounting_layout_page_takes_every_dimension_tool() {
    let mut prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|pg| matches!(pg.kind, PageKind::Mounting(_))).unwrap();
    prj.pages[page].locked = false;
    let mut ed = Editor::default();
    for tool in [Tool::Dimension(DimKind::Radius), Tool::DimensionChain { baseline: false }, Tool::DimensionChain { baseline: true }] {
        ed.set_tool(tool.clone());
        assert!(ed.may_edit(&prj, page), "{tool:?}");
    }
    ed.set_tool(Tool::Wire);
    assert!(!ed.may_edit(&prj, page));
}

#[test]
fn cable_definition_tool_makes_a_new_cable_for_every_line() {
    let mut prj = Project::default();
    for (i, x) in [40.0, 48.0, 80.0, 88.0, 96.0].into_iter().enumerate() {
        prj.pages[0].wires.push(Wire { id: 100 + i as u64, a: p(x, 40.0), b: p(x, 100.0), ..Default::default() });
    }
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::CableDef);
    click(&mut ed, &ctx, &mut prj, 0, p(36.0, 60.0));
    click(&mut ed, &ctx, &mut prj, 0, p(52.0, 60.0));
    assert_eq!(prj.cables.len(), 1);
    assert_eq!(prj.pages[0].cable_defs.len(), 1);
    assert!(prj.pages[0].wires[..2].iter().all(|w| w.cable == prj.cables[0].tag && !w.core.is_empty()));
    // The new cable has no free core left, so the tool stays for a new cable (#373).
    assert_eq!(ed.tool, Tool::CableDef);
    assert_eq!(ed.cable_target, "");
    click(&mut ed, &ctx, &mut prj, 0, p(76.0, 60.0));
    click(&mut ed, &ctx, &mut prj, 0, p(100.0, 60.0));
    assert_eq!(prj.cables.len(), 2);
    assert_ne!(prj.cables[0].tag, prj.cables[1].tag);
    let defs: Vec<&str> = prj.pages[0].cable_defs.iter().map(|d| d.cable.as_str()).collect();
    assert_eq!(defs, [prj.cables[0].tag.as_str(), prj.cables[1].tag.as_str()]);
    assert!(prj.pages[0].wires[2..].iter().all(|w| w.cable == prj.cables[1].tag && !w.core.is_empty()));
    assert!(cabledef::problems(&prj).is_empty(), "{:?}", cabledef::problems(&prj));
}

#[test]
fn cable_definition_tool_continues_a_cable_with_free_cores() {
    let mut prj = Project::default();
    for (i, x) in [40.0, 48.0, 80.0, 88.0].into_iter().enumerate() {
        prj.pages[0].wires.push(Wire { id: 100 + i as u64, a: p(x, 40.0), b: p(x, 100.0), ..Default::default() });
    }
    prj.cables.push(Cable { id: 90, tag: "-W1".into(), cores: "1 2 3".into(), ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::CableDef);
    ed.cable_target = "-W1".into();
    click(&mut ed, &ctx, &mut prj, 0, p(36.0, 60.0));
    click(&mut ed, &ctx, &mut prj, 0, p(52.0, 60.0));
    // Core 3 is free: the next line extends the same cable.
    assert_eq!(ed.cable_target, "-W1");
    assert!(ed.hint().contains("-W1"), "{}", ed.hint());
    click(&mut ed, &ctx, &mut prj, 0, p(76.0, 60.0));
    click(&mut ed, &ctx, &mut prj, 0, p(84.0, 60.0));
    assert_eq!(prj.cables.len(), 1);
    assert_eq!(prj.pages[0].wires[2].core, "3");
    // All cores are used now: the line after it makes a new cable.
    assert_eq!(ed.cable_target, "");
}

#[test]
fn polygon_ends_with_enter() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Polygon);
    for q in [p(40.0, 40.0), p(80.0, 40.0), p(60.0, 80.0)] {
        click(&mut ed, &ctx, &mut prj, 0, q);
    }
    let enter = Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::default() };
    frame(&mut ed, &ctx, &mut prj, 0, vec![enter]);
    let s = &prj.pages[0].graphics().shapes()[0];
    assert_eq!((s.kind, s.pts.len()), (ShapeKind::Polygon, 3));
}

#[test]
fn the_sector_tool_draws_a_pie_from_its_centre_start_and_end() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Sector);
    for q in [p(60.0, 60.0), p(80.0, 60.0), p(60.0, 40.0)] {
        click(&mut ed, &ctx, &mut prj, 0, q);
    }
    let s = &prj.pages[0].graphics().shapes()[0];
    assert_eq!((s.kind, s.pie, s.a, s.b), (ShapeKind::Arc, true, p(60.0, 60.0), p(80.0, 60.0)));
    assert!((s.sweep - 90.0).abs() < 0.01, "{}", s.sweep);
}

#[test]
fn tag_block_is_dragged_into_place() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: "coil".into(), pos: p(100.0, 100.0), tag: "-K1".into(), pins: vec!["A1".into(), "A2".into()], ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.selection.insert(7);
    let def = prj.symbol("coil").unwrap();
    let block = render::tag_block_bounds(&prj, &Index::build(&prj), 0, &def, &prj.pages[0].symbols[0]).unwrap();
    let from = ed.w2s(SCREEN, block.center());
    let to = ed.w2s(SCREEN, block.center() + p(-20.0, 10.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(from, true)]);
    for i in 1..=5 {
        let t = i as f32 / 5.0;
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from + (to - from) * t)]);
    }
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(to, false)]);
    let s = &prj.pages[0].symbols[0];
    assert_eq!(s.pos, p(100.0, 100.0), "the symbol stays");
    let o = s.tag_offset.expect("tag placed");
    let expect = block.min - s.pos + p(-20.0, 10.0);
    assert!(o.dist(expect) < 0.6, "{o:?} {expect:?}");
}

/// The tag block of a selected symbol is not picked on a layer that is hidden or locked.
#[test]
fn a_tag_block_on_a_hidden_or_locked_layer_is_not_picked() {
    let mut prj = Project::default();
    let mut tag = openecraft_core::model::TagText::default();
    tag.text.layer = "Tags".into();
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: "coil".into(), pos: p(100.0, 100.0), tag: "-K1".into(), pins: vec!["A1".into(), "A2".into()], tag_text: Some(tag), ..Default::default() });
    prj.layers.push(graphics::Layer::new("Tags"));
    prj.fix_next_id();
    let mut ed = Editor::default();
    ed.selection.insert(7);
    let idx = Index::build(&prj);
    let def = prj.symbol("coil").unwrap();
    let at = render::tag_block_bounds(&prj, &idx, 0, &def, &prj.pages[0].symbols[0]).unwrap().center();
    let picked = |prj: &Project| matches!(ed.prop_hit(prj, &idx, 0, at), Some(PropHandle(7, FieldKey::Tag)));
    assert!(picked(&prj));
    prj.layers[0].visible = false;
    assert!(!picked(&prj), "hidden");
    prj.layers[0].visible = true;
    prj.layers[0].locked = true;
    assert!(!picked(&prj), "locked");
}

#[test]
fn contact_image_is_dragged_into_place() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: "coil".into(), pos: p(100.0, 100.0), tag: "-K1".into(), pins: vec!["A1".into(), "A2".into()], ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 8, sym: "no".into(), pos: p(300.0, 60.0), tag: "-K1".into(), pins: vec!["13".into(), "14".into()], ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.selection.insert(7);
    let def = prj.symbol("coil").unwrap();
    let image = render::contact_image(&prj, &Index::build(&prj), 0, &def, &prj.pages[0].symbols[0]).unwrap();
    let grab = image.row_at(0) + p(1.0, 0.0);
    let (from, to) = (ed.w2s(SCREEN, grab), ed.w2s(SCREEN, grab + p(-40.0, 20.0)));
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(from, true)]);
    for i in 1..=5 {
        let t = i as f32 / 5.0;
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from + (to - from) * t)]);
    }
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(to, false)]);
    let s = &prj.pages[0].symbols[0];
    assert_eq!((s.pos, s.tag_offset), (p(100.0, 100.0), None), "the symbol and its tag stay");
    let o = s.contact_image_offset.expect("contact image placed");
    let expect = image.origin - s.pos + p(-40.0, 20.0);
    assert!(o.dist(expect) < 0.6, "{o:?} {expect:?}");
}

#[test]
fn connection_point_designation_is_dragged_into_place() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: "coil".into(), pos: p(100.0, 100.0), rot: 1, tag: "-K1".into(), pins: vec!["A1".into(), "A2".into()], ..Default::default() });
    prj.fix_next_id();
    let before = prj.pages[0].symbols[0].clone();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.selection.insert(7);
    let def = prj.symbol("coil").unwrap();
    let label = render::pin_label_places(&prj, &Index::build(&prj), 0, &def, &prj.pages[0].symbols[0])[1].clone();
    let from = ed.w2s(SCREEN, label.bounds.center());
    let to = ed.w2s(SCREEN, label.bounds.center() + p(3.0, -2.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(from, true)]);
    for i in 1..=5 {
        let t = i as f32 / 5.0;
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from + (to - from) * t)]);
    }
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(to, false)]);
    let s = &prj.pages[0].symbols[0];
    assert_eq!((s.pos, &s.pins, s.tag_offset), (before.pos, &before.pins, None), "symbol, designations and tag stay");
    assert!(s.pin_placement(0).is_auto());
    let placed = s.pin_placement(1);
    assert_eq!(placed.side, Some(label.side), "the side it had");
    // Stored in the symbol's orientation: the quarter turn maps it back to the drag.
    assert!((placed.offset - label.shift).transform(1, false).dist(p(3.0, -2.0)) < 0.6, "{placed:?}");
    let moved = render::pin_label_places(&prj, &Index::build(&prj), 0, &def, s)[1].clone();
    assert!((moved.pos - label.pos).dist(p(3.0, -2.0)) < 0.6);
}

#[test]
fn designation_of_poles_on_one_point_is_dragged_together() {
    use openecraft_core::symlib::{UserPin, UserSymbol};
    let mut prj = Project::default();
    let (top, bottom) = (p(0.0, -4.0), p(0.0, 4.0));
    prj.symbols.push(UserSymbol {
        key: "user:poles".into(),
        prims: vec![openecraft_core::symbols::Prim::Line { a: top, b: bottom, dashed: Default::default(), color: None, width: 0.0 }],
        pins: [top, bottom, top, bottom, top, bottom].iter().enumerate().map(|(i, q)| UserPin { pos: *q, label: (i + 1).to_string(), internal: false, ..Default::default() }).collect(),
        ..Default::default()
    });
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: "user:poles".into(), pos: p(100.0, 100.0), tag: "-Q1".into(), pins: (1..=6).map(|i| i.to_string()).collect(), ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.selection.insert(7);
    let def = prj.symbol("user:poles").unwrap();
    let idx = Index::build(&prj);
    // Every pin of the point leads to the one place drawn for it.
    let head = render::stack_head(&def, &prj.pages[0].symbols[0], 5);
    let label = render::pin_label_places(&prj, &idx, 0, &def, &prj.pages[0].symbols[0]).into_iter().find(|l| l.pin == head).unwrap();
    assert_eq!((label.pin, label.text.as_str()), (1, "2/4/6"));
    let from = ed.w2s(SCREEN, label.bounds.center());
    let to = ed.w2s(SCREEN, label.bounds.center() + p(3.0, -2.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(from, true)]);
    for i in 1..=5 {
        let t = i as f32 / 5.0;
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from + (to - from) * t)]);
    }
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(to, false)]);
    let s = &prj.pages[0].symbols[0];
    assert_eq!(s.pin_placement(1).side, Some(label.side), "stored on the first pin of the point");
    assert!([0, 2, 3, 4, 5].iter().all(|&i| s.pin_placement(i).is_auto()));
    let moved = render::pin_label_places(&prj, &Index::build(&prj), 0, &def, s).into_iter().find(|l| l.pin == 1).unwrap();
    assert!((moved.pos - label.pos).dist(p(3.0, -2.0)) < 0.6, "{moved:?}");
}

#[test]
fn interruption_name_and_cross_reference_are_dragged_on_their_own() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    for (page, id) in [(0, 7), (1, 8)] {
        prj.pages[page].symbols.push(SymbolInst { id, sym: "intr".into(), pos: p(100.0, 100.0), rot: 3, label: "L1_OUT".into(), ..Default::default() });
    }
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.selection.insert(7);
    let def = prj.symbol("intr").unwrap();
    for (text, moved) in [(render::IntrText::Xref, p(8.0, 12.0)), (render::IntrText::Label, p(-12.0, -8.0))] {
        let s = prj.pages[0].symbols[0].clone();
        let idx = Index::build(&prj);
        let area = render::interruption_text_bounds(&prj, &idx, 0, &def, &s).into_iter().find(|t| t.0 == text).unwrap().1;
        let before = render::interruption_places(&def, &s);
        let from = ed.w2s(SCREEN, area.center());
        let to = ed.w2s(SCREEN, area.center() + moved);
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from)]);
        frame(&mut ed, &ctx, &mut prj, 0, vec![button(from, true)]);
        for i in 1..=5 {
            let t = i as f32 / 5.0;
            frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from + (to - from) * t)]);
        }
        frame(&mut ed, &ctx, &mut prj, 0, vec![button(to, false)]);
        let s = &prj.pages[0].symbols[0];
        assert_eq!((s.pos, s.rot), (p(100.0, 100.0), 3), "the symbol stays");
        let (old, new, other) = match text {
            render::IntrText::Label => (before.0, s.label_place.expect("name placed"), (before.1, s.xref_place)),
            render::IntrText::Xref => (before.1, s.xref_place.expect("cross reference placed"), (before.0, s.label_place)),
        };
        assert_eq!(new.anchor, old.anchor);
        assert!(new.offset.dist(old.offset + moved) < 0.6, "{text:?}: {new:?} {old:?}");
        if text == render::IntrText::Xref {
            assert_eq!(other.1, None, "the name stays automatic");
        } else {
            assert_eq!(other.1.map(|t| t.offset), Some(other.0.offset), "the cross reference stays where it was dragged");
        }
    }
}

fn key(key: Key) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::default() }
}

/// Drags with the primary button from page point `a` to `b`.
fn drag(ed: &mut Editor, ctx: &egui::Context, prj: &mut Project, page: usize, a: P, b: P) {
    drag_with(ed, ctx, prj, page, a, b, Modifiers::default());
}

/// Drags from `a` to `b` with the modifier keys `m` held.
fn drag_with(ed: &mut Editor, ctx: &egui::Context, prj: &mut Project, page: usize, a: P, b: P, m: Modifiers) {
    let (from, to) = (ed.w2s(SCREEN, a), ed.w2s(SCREEN, b));
    frame_with(ed, ctx, prj, page, vec![Event::PointerMoved(from)], m);
    frame_with(ed, ctx, prj, page, vec![Event::PointerButton { pos: from, button: PointerButton::Primary, pressed: true, modifiers: m }], m);
    for i in 1..=5 {
        let t = i as f32 / 5.0;
        frame_with(ed, ctx, prj, page, vec![Event::PointerMoved(from + (to - from) * t)], m);
    }
    frame_with(ed, ctx, prj, page, vec![Event::PointerButton { pos: to, button: PointerButton::Primary, pressed: false, modifiers: m }], m);
    frame_with(ed, ctx, prj, page, vec![], m);
}

fn coil(id: u64, pos: P, tag: &str) -> SymbolInst {
    SymbolInst { id, sym: "coil".into(), pos, tag: tag.into(), pins: vec!["A1".into(), "A2".into()], ..Default::default() }
}

#[test]
fn window_from_the_right_selects_what_it_crosses() {
    let window = R::from_points(p(10.0, 10.0), p(50.0, 50.0));
    let inside = R::from_points(p(20.0, 20.0), p(30.0, 30.0));
    let across = R::from_points(p(40.0, 20.0), p(90.0, 20.0));
    let outside = R::from_points(p(60.0, 20.0), p(90.0, 30.0));
    assert!(box_selects(window, false, inside) && box_selects(window, true, inside));
    assert!(!box_selects(window, false, across) && box_selects(window, true, across));
    assert!(!box_selects(window, false, outside) && !box_selects(window, true, outside));

    // On the page: a long wire is caught by a crossing window over its middle.
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 5, a: p(40.0, 60.0), b: p(200.0, 60.0), ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 40.0), p(120.0, 80.0));
    assert!(ed.selection.is_empty(), "left to right needs the whole wire");
    drag(&mut ed, &ctx, &mut prj, 0, p(120.0, 40.0), p(100.0, 80.0));
    assert_eq!(ed.selection, BTreeSet::from([5]));
}

#[test]
fn window_and_crossing_selection_edge_cases() {
    let window = R::from_points(p(10.0, 10.0), p(50.0, 50.0));
    // A window larger than the item contains it; an item larger than the window is only crossed.
    let big = R::from_points(p(0.0, 0.0), p(100.0, 100.0));
    assert!(!box_selects(window, false, big) && box_selects(window, true, big));
    assert!(box_selects(big, false, window));
    // An item touching the edge counts as crossed, and an item above the window is not.
    let touching = R::from_points(p(50.0, 20.0), p(70.0, 30.0));
    assert!(box_selects(window, true, touching) && !box_selects(window, false, touching));
    let above = R::from_points(p(20.0, 0.0), p(30.0, 9.0));
    assert!(!box_selects(window, true, above));

    // Shift adds the window to the selection, otherwise it replaces it.
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 5, a: p(40.0, 60.0), b: p(60.0, 60.0), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 6, a: p(40.0, 160.0), b: p(60.0, 160.0), ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    drag(&mut ed, &ctx, &mut prj, 0, p(30.0, 40.0), p(70.0, 80.0));
    assert_eq!(ed.selection, BTreeSet::from([5]));
    drag(&mut ed, &ctx, &mut prj, 0, p(30.0, 140.0), p(70.0, 180.0));
    assert_eq!(ed.selection, BTreeSet::from([6]));
    drag_with(&mut ed, &ctx, &mut prj, 0, p(30.0, 40.0), p(70.0, 80.0), Modifiers::SHIFT);
    assert_eq!(ed.selection, BTreeSet::from([5, 6]));
}

#[test]
fn a_crossing_window_selects_structure_boxes_and_regions_only_across_their_outline() {
    use openecraft_core::model::region::Region;
    use openecraft_core::structure::StructureBox;
    let mut prj = Project::default();
    prj.pages[0].structure_boxes.push(StructureBox { id: 7, a: p(20.0, 20.0), b: p(80.0, 80.0), ..Default::default() });
    // An L with the bottom right cut away.
    let l = vec![p(100.0, 100.0), p(200.0, 100.0), p(200.0, 150.0), p(150.0, 150.0), p(150.0, 200.0), p(100.0, 200.0)];
    prj.pages[0].regions.push(Region { id: 8, polygon: l, ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    // From the right inside the box and inside the region: neither is selected.
    drag(&mut ed, &ctx, &mut prj, 0, p(60.0, 40.0), p(40.0, 60.0));
    assert!(ed.selection.is_empty(), "{:?}", ed.selection);
    drag(&mut ed, &ctx, &mut prj, 0, p(130.0, 110.0), p(110.0, 130.0));
    assert!(ed.selection.is_empty(), "{:?}", ed.selection);
    // In the cut-away corner of the region: inside its bounds, outside its outline.
    drag(&mut ed, &ctx, &mut prj, 0, p(190.0, 170.0), p(170.0, 190.0));
    assert!(ed.selection.is_empty(), "{:?}", ed.selection);
    // Across the outlines: selected.
    drag(&mut ed, &ctx, &mut prj, 0, p(90.0, 40.0), p(70.0, 60.0));
    assert_eq!(ed.selection, BTreeSet::from([7]));
    drag(&mut ed, &ctx, &mut prj, 0, p(160.0, 90.0), p(140.0, 110.0));
    assert_eq!(ed.selection, BTreeSet::from([8]));
}

#[test]
fn hints_name_the_device_and_the_users_keys() {
    let mut ed = Editor::default();
    ed.set_tool(Tool::Place("coil"));
    assert!(ed.hint().contains("R rotate"), "{}", ed.hint());
    ed.place_tag = Some("-K7".into());
    assert!(ed.hint().contains("-K7"), "{}", ed.hint());
    ed.shortcuts.set("rotate", vec![crate::shortcuts::Shortcut::parse("Ctrl+R").unwrap()]);
    assert!(ed.hint().contains("Ctrl+R rotate"), "{}", ed.hint());
    ed.set_tool(Tool::Wire);
    assert!(ed.hint().contains("Space") && ed.hint().contains("Enter"), "{}", ed.hint());
}

#[test]
fn the_device_and_part_of_a_placement_end_with_the_place_tool() {
    let mut ed = Editor::default();
    ed.set_tool(Tool::Place("coil"));
    ed.place_tag = Some("-K1".into());
    ed.place_part = Some("3RT2016".into());
    // Another symbol keeps the device, but not the part.
    ed.set_tool(Tool::Place("no"));
    assert_eq!(ed.place_tag.as_deref(), Some("-K1"));
    assert_eq!(ed.place_part, None);
    ed.set_tool(Tool::Select);
    assert_eq!(ed.place_tag, None);

    // Esc on the page ends the placement too.
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Place("coil"));
    ed.place_tag = Some("-K1".into());
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Escape)]);
    assert_eq!((ed.tool.clone(), ed.place_tag.clone()), (Tool::Select, None));
}

#[test]
fn read_only_pages_can_be_selected_but_not_changed() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(coil(7, p(100.0, 100.0), "-K1"));
    prj.pages[0].locked = true;
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    click(&mut ed, &ctx, &mut prj, 0, p(100.0, 100.0));
    assert_eq!(ed.selection, BTreeSet::from([7]));
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 100.0), p(140.0, 100.0));
    assert_eq!(prj.pages[0].symbols[0].pos, p(100.0, 100.0), "no moves");
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Delete)]);
    assert_eq!(prj.pages[0].symbols.len(), 1, "no deletes");
    // A typed point selects too.
    ed.selection.clear();
    ed.typed = Some(p(100.0, 100.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    assert_eq!(ed.selection, BTreeSet::from([7]));
}

#[test]
fn dragged_symbols_keep_their_wires_square() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(coil(7, p(100.0, 100.0), "-K1"));
    let top = prj.symbol("coil").unwrap().pin_world(0, p(100.0, 100.0), 0, false);
    prj.pages[0].wires.push(Wire { id: 8, a: p(20.0, 40.0), b: p(300.0, 40.0), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 9, a: p(100.0, 40.0), b: top, ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 100.0), p(140.0, 108.0));
    assert_eq!(prj.pages[0].symbols[0].pos, p(140.0, 108.0));
    let w = prj.pages[0].wires.iter().find(|w| w.id == 9).unwrap();
    assert_eq!((w.a, w.b), (p(140.0, 40.0), top + p(40.0, 8.0)), "still vertical, still on the rail");
    assert_eq!(prj.pages[0].wires.len(), 2);
}

#[test]
fn right_click_rotates_a_component_while_its_drag_continues() {
    for (shift, rotation) in [(false, 1), (true, 3)] {
        let mut prj = Project::default();
        prj.pages[0].symbols.push(coil(7, p(100.0, 100.0), "-K1"));
        prj.fix_next_id();
        let ctx = egui::Context::default();
        let mut ed = Editor::default();
        ready(&mut ed, &ctx, &mut prj);
        let (from, intermediate, to) = (
            ed.w2s(SCREEN, p(100.0, 100.0)),
            ed.w2s(SCREEN, p(140.0, 100.0)),
            ed.w2s(SCREEN, p(160.0, 100.0)),
        );

        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from)]);
        frame(&mut ed, &ctx, &mut prj, 0, vec![button(from, true)]);
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(intermediate)]);
        let out = frame(
            &mut ed,
            &ctx,
            &mut prj,
            0,
            vec![secondary_button(intermediate, true, Modifiers { shift, ..Default::default() })],
        );
        assert!(out.response.is_none(), "no context popover while the primary button is held");
        let out = frame(&mut ed, &ctx, &mut prj, 0, vec![secondary_button(intermediate, false, Modifiers::default())]);
        assert!(out.response.is_none(), "no context popover on right-click release during a drag");
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(to)]);
        frame(&mut ed, &ctx, &mut prj, 0, vec![button(to, false)]);

        let symbol = &prj.pages[0].symbols[0];
        assert_eq!(symbol.rot, rotation, "Shift={shift}");
        assert_eq!(symbol.pos, p(160.0, 100.0), "the component follows the cursor through rotation");
    }
}

#[test]
fn dragging_one_of_several_selected_symbols_moves_them_all() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(coil(7, p(100.0, 100.0), "-K1"));
    prj.pages[0].symbols.push(coil(8, p(200.0, 100.0), "-K2"));
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.selection = BTreeSet::from([7, 8]);
    let def = prj.symbol("coil").unwrap();
    let block = render::tag_block_bounds(&prj, &Index::build(&prj), 0, &def, &prj.pages[0].symbols[0]).unwrap();
    drag(&mut ed, &ctx, &mut prj, 0, block.center(), block.center() + p(0.0, 20.0));
    let s = &prj.pages[0].symbols;
    assert_eq!((s[0].pos, s[1].pos), (p(100.0, 120.0), p(200.0, 120.0)));
    assert_eq!(s[0].tag_offset, None);
}

#[test]
fn enter_ends_the_wire() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Wire);
    click(&mut ed, &ctx, &mut prj, 0, p(40.0, 40.0));
    click(&mut ed, &ctx, &mut prj, 0, p(80.0, 40.0));
    assert!(ed.busy(), "the wire goes on from the corner");
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    assert!(!ed.busy());
    assert_eq!(ed.tool, Tool::Wire);
    assert_eq!(prj.pages[0].wires.len(), 1);
}

#[test]
fn a_second_click_on_the_start_of_a_markup_line_keeps_it() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Markup(MarkupKind::Line, Pen::Red));
    let mut clicks = Vec::new();
    for q in [p(40.0, 40.0), p(40.0, 40.0), p(80.0, 40.0)] {
        let at = ed.w2s(SCREEN, q);
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(at)]);
        frame(&mut ed, &ctx, &mut prj, 0, vec![button(at, true)]);
        clicks.push(frame(&mut ed, &ctx, &mut prj, 0, vec![button(at, false)]).review);
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(at + vec2(0.0, 300.0))]);
    }
    assert_eq!(clicks[..2], [None, None]);
    match clicks[2] {
        Some(ReviewInput::Markup(MarkupKind::Line, Pen::Red, a, b)) => assert!(a.dist(p(40.0, 40.0)) < 0.5 && b.dist(p(80.0, 40.0)) < 0.5, "{a:?} {b:?}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn typed_points_place_connection_definitions() {
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 5, a: p(40.0, 60.0), b: p(200.0, 60.0), ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::ConnDef);
    ed.typed = Some(p(100.0, 60.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    assert_eq!(prj.pages[0].conn_defs.len(), 1);
    assert_eq!(prj.pages[0].conn_defs[0].pos, p(100.0, 60.0));
    assert_eq!((prj.pages[0].conn_defs[0].line, prj.pages[0].conn_defs[0].t), (5, 0.375), "bound to the wire clicked");
    assert_eq!(ed.tool, Tool::ConnDef, "the tool stays for the next point");
}

/// F06.5: the tool dragged across wires places a point on each and selects them.
#[test]
fn a_drag_across_wires_places_a_definition_point_on_each() {
    let mut prj = Project::default();
    for (i, y) in [40.0, 60.0, 80.0].into_iter().enumerate() {
        prj.pages[0].wires.push(Wire { id: i as u64 + 1, a: p(40.0, y), b: p(120.0, y), ..Default::default() });
    }
    prj.next_id = prj.next_id.max(100);
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::ConnDef);
    drag(&mut ed, &ctx, &mut prj, 0, p(80.0, 30.0), p(80.0, 90.0));
    let points = &prj.pages[0].conn_defs;
    assert_eq!(points.iter().map(|c| (c.line, c.pos)).collect::<Vec<_>>(), [(1, p(80.0, 40.0)), (2, p(80.0, 60.0)), (3, p(80.0, 80.0))]);
    assert_eq!(ed.selection, points.iter().map(|c| c.id).collect());
    assert_eq!(ed.tool, Tool::ConnDef, "the tool stays for the next line");
    // Beside the wires nothing is placed.
    drag(&mut ed, &ctx, &mut prj, 0, p(140.0, 30.0), p(140.0, 90.0));
    assert_eq!(prj.pages[0].conn_defs.len(), 3);
}

/// F06.8: connections chosen in their pane go onto the wires clicked, one after the other, or crossed by a drag.
#[test]
fn chosen_connections_are_placed_on_the_wires_clicked() {
    let mut prj = Project::default();
    for (i, y) in [40.0, 60.0, 80.0, 100.0, 120.0].into_iter().enumerate() {
        let color = ["RD", "BU", "BK", "", ""][i];
        prj.pages[0].wires.push(Wire { id: i as u64 + 1, a: p(40.0, y), b: p(120.0, y), color: color.into(), ..Default::default() });
    }
    prj.next_id = prj.next_id.max(100);
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.place_connections(vec![1]);
    click(&mut ed, &ctx, &mut prj, 0, p(80.0, 140.0));
    assert!(prj.pages[0].conn_defs.is_empty() && ed.tool == Tool::ConnDef, "beside a wire it waits");
    click(&mut ed, &ctx, &mut prj, 0, p(80.0, 100.0));
    assert_eq!((prj.pages[0].wires[3].color.as_str(), ed.tool.clone()), ("RD", Tool::Select));
    ed.place_connections(vec![2, 3]);
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 90.0), p(100.0, 130.0));
    assert_eq!([3, 4].map(|i: usize| prj.pages[0].wires[i].color.clone()), ["RD", "BK"], "the point placed first counts on");
    assert_eq!((prj.pages[0].conn_defs.len(), ed.selection.len(), ed.tool.clone()), (3, 2, Tool::Select));
}

#[test]
fn texts_are_placed_one_after_the_other() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Text);
    ed.text_proto = Some(TextItem { text: "{page}".into(), ..Default::default() });
    click(&mut ed, &ctx, &mut prj, 0, p(40.0, 40.0));
    click(&mut ed, &ctx, &mut prj, 0, p(80.0, 40.0));
    assert_eq!(ed.tool, Tool::Text);
    assert_eq!(prj.pages[0].texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["{page}", "{page}"]);
    assert_eq!(ed.selection, BTreeSet::from([prj.pages[0].texts[1].id]));
}

#[test]
fn a_ladder_is_placed_and_selected_at_any_of_its_rungs() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Text);
    ed.text_proto = Some(TextItem { text: "{rung}".into(), rungs: Some(Default::default()), ..Default::default() });
    click(&mut ed, &ctx, &mut prj, 0, p(40.0, 40.0));
    ed.set_tool(Tool::Select);
    let id = prj.pages[0].texts[0].id;
    click(&mut ed, &ctx, &mut prj, 0, p(200.0, 200.0));
    assert!(ed.selection.is_empty());
    click(&mut ed, &ctx, &mut prj, 0, p(41.0, 180.0));
    assert_eq!(ed.selection, BTreeSet::from([id]));
    // A copy keeps its rungs.
    let clip = ops::copy(&prj.pages[0], &ed.selection);
    assert_eq!(clip.texts[0].rungs, prj.pages[0].texts[0].rungs);
}

#[test]
fn paste_goes_to_the_cursor_then_to_the_last_click() {
    let mut ed = Editor::default();
    let corner = ed.paste_point();
    ed.last_point = Some(p(40.0, 40.0));
    assert_eq!(ed.paste_point(), p(40.0, 40.0));
    ed.hover = Some(p(101.0, 99.0));
    assert_eq!(ed.paste_point(), p(100.0, 100.0), "snapped to the grid");
    ed.last_point = None;
    ed.hover = None;
    assert_eq!(ed.paste_point(), corner);
}

#[test]
fn new_items_never_go_onto_a_hidden_or_locked_layer() {
    let mut prj = Project::default();
    let mut hidden = openecraft_core::graphics::Layer::new("Hidden");
    hidden.visible = false;
    prj.layers.push(hidden);
    prj.layers.push(openecraft_core::graphics::Layer::new("Notes"));
    assert!(!layer_usable(&prj, "Hidden"));
    assert!(layer_usable(&prj, "Notes") && layer_usable(&prj, ""));
    let ctx = egui::Context::default();
    let mut ed = Editor { active_layer: "Hidden".into(), ..Default::default() };
    ready(&mut ed, &ctx, &mut prj);
    assert_eq!(ed.active_layer, "");
    ed.set_tool(Tool::Line);
    click(&mut ed, &ctx, &mut prj, 0, p(40.0, 40.0));
    click(&mut ed, &ctx, &mut prj, 0, p(80.0, 40.0));
    assert_eq!(prj.pages[0].graphics().shapes()[0].layer, "");
}

#[test]
fn arrow_keys_connect_facing_points_like_a_drag() {
    let mut prj = Project::default();
    // A2 of -K1 at (100, 104) faces A1 of -K2 at (104, 136) once -K2 moves left.
    prj.pages[0].symbols.push(coil(7, p(100.0, 100.0), "-K1"));
    prj.pages[0].symbols.push(coil(8, p(104.0, 140.0), "-K2"));
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.selection = BTreeSet::from([8]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::ArrowLeft)]);
    assert_eq!(prj.pages[0].symbols[1].pos, p(100.0, 140.0));
    assert_eq!(prj.pages[0].wires.len(), 1, "connected");
}

#[test]
fn zoom_commands_keep_the_middle_of_the_canvas() {
    let mut ed = Editor { zoom: 2.0, ..Editor::default() };
    let rect = Rect::from_min_size(Pos2::ZERO, ed.canvas_size);
    let middle = ed.s2w(rect, rect.center());
    ed.zoom_center(1.25);
    assert!((ed.zoom - 2.5).abs() < 1e-4);
    let after = ed.s2w(rect, rect.center());
    assert!((after.x - middle.x).abs() < 1e-3 && (after.y - middle.y).abs() < 1e-3);
    ed.zoom_center(ZOOM_ACTUAL / ed.zoom);
    assert!((ed.zoom - ZOOM_ACTUAL).abs() < 1e-4, "Zoom 100 %");
}

#[test]
fn black_is_black_on_paper_and_the_line_colour_on_a_dark_canvas() {
    let black = Ink::Color([20, 20, 20]);
    let light = Palette::new(false);
    assert_eq!(light.ink(black), Color32::from_rgb(20, 20, 20), "a black wire is not drawn blue");
    let dark = Palette::with_sheet(true, Sheet::DarkGrey);
    assert_eq!(dark.ink(black), dark.line, "visible on a dark canvas");
    assert_eq!(dark.ink(Ink::Color([200, 0, 0])), Color32::from_rgb(200, 0, 0), "other colours stay");
}

#[test]
fn the_dark_theme_keeps_the_sheets_white_on_its_dark_canvas() {
    let white = Palette::with_sheet(true, Sheet::White);
    assert_eq!((white.paper, white.line, white.dark), (Color32::WHITE, Color32::BLACK, false), "a white sheet as in the light theme");
    assert_eq!(white.canvas, Palette::with_sheet(true, Sheet::DarkGrey).canvas, "the canvas around it stays dark");
    assert_eq!(white.ink(Ink::Color([20, 20, 20])), Color32::from_rgb(20, 20, 20), "black stays black on white paper");
    assert_eq!(Palette::with_sheet(false, Sheet::White).canvas, Palette::new(false).canvas, "the light theme is unchanged");
    assert_eq!(crate::env::sheet(), crate::env::Sheet::White, "white sheets are the default");
}

/// Contrast of two opaque colours (WCAG), 1 (none) to 21.
fn contrast(a: Color32, b: Color32) -> f32 {
    let light = |c: Color32| {
        let c = egui::Rgba::from(c);
        0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b()
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// #2612: lines, texts and wire colours stay readable at every brightness of the sheet: no wire
/// colour is harder to see than yellow is on white paper.
#[test]
fn lines_texts_and_wire_colours_are_readable_on_every_sheet() {
    for sheet in Sheet::ALL {
        for dark in [false, true] {
            let pal = Palette::with_sheet(dark, sheet);
            assert_eq!(pal.canvas, Palette::on_ui(dark).canvas, "the canvas is the theme's");
            assert_eq!(pal.line.intensity() > 0.5, sheet.is_dark(), "{sheet:?}: light lines on dark sheets only");
            for ink in [Ink::Line, Ink::Text] {
                assert!(contrast(pal.ink(ink), pal.paper) > 11.0, "{sheet:?}: {ink:?}");
            }
            for (code, _, rgb) in openecraft_core::potentials::COLORS {
                let c = contrast(pal.ink(Ink::Color(rgb)), pal.paper);
                assert!(c > 1.5, "{sheet:?}: {code} {c}");
            }
            for (what, color) in [("wire", pal.wire), ("frame", pal.frame), ("selected", pal.selected), ("highlight", pal.highlight), ("pin", pal.pin), ("crossref", pal.crossref), ("error", pal.error)] {
                assert!(contrast(color, pal.paper) > 2.2, "{sheet:?}: {what} {}", contrast(color, pal.paper));
            }
            for s in crate::grid::Strength::ALL {
                assert!(contrast(s.color(pal.paper, pal.line), pal.paper) > 1.5, "{sheet:?}: grid {s:?}");
            }
        }
    }
    let papers = Sheet::ALL.map(|s| Palette::with_sheet(true, s).paper.intensity());
    assert!(papers.is_sorted_by(|a, b| a > b), "each darker than the one before: {papers:?}");
    assert_eq!(Palette::with_sheet(true, Sheet::DarkGrey).paper, Color32::from_rgb(32, 34, 38), "the dark sheets of before");
}

/// The colours of the lines `symbol_icon` draws.
fn icon_lines(theme: egui::Theme) -> Vec<Color32> {
    fn lines(shape: &egui::Shape, out: &mut Vec<Color32>) {
        match shape {
            egui::Shape::Vec(v) => v.iter().for_each(|s| lines(s, out)),
            egui::Shape::LineSegment { stroke, .. } => out.push(stroke.color),
            _ => {}
        }
    }
    let ctx = egui::Context::default();
    ctx.set_theme(theme);
    let prj = Project::default();
    let mut out = Vec::new();
    let full = ctx.run_ui(egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 200.0))), ..Default::default() }, |ui| {
        symbol_icon(ui, &prj, "coil", vec2(64.0, 48.0));
    });
    full.shapes.iter().for_each(|s| lines(&s.shape, &mut out));
    full.drop_without_applying_deltas();
    out
}

/// #1536, #1539: the previews stand on the pane, not on a sheet.
#[test]
fn symbol_previews_are_light_on_the_dark_theme_with_white_sheets() {
    assert_eq!(crate::env::sheet(), crate::env::Sheet::White, "white sheets are the default");
    let brightness = |c: Color32| u32::from(c.r()) + u32::from(c.g()) + u32::from(c.b());
    let dark = icon_lines(egui::Theme::Dark);
    assert!(!dark.is_empty() && dark.iter().all(|c| brightness(*c) > 450), "{dark:?}");
    let light = icon_lines(egui::Theme::Light);
    assert!(!light.is_empty() && light.iter().all(|c| brightness(*c) < 300), "{light:?}");
}

#[test]
fn the_junction_tool_takes_its_direction_from_the_wires() {
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 5, a: p(40.0, 60.0), b: p(200.0, 60.0), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 6, a: p(100.0, 60.0), b: p(100.0, 20.0), ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Junction(JunctionKind::Tee));
    // Where the three wires meet the stem is found; elsewhere the tool's direction
    // (turned by R) is used.
    ed.typed = Some(p(100.0, 60.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    ed.symbol_proto.turn();
    ed.typed = Some(p(160.0, 100.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    let js = &prj.pages[0].junctions;
    assert_eq!(js.len(), 2);
    assert_eq!((js[0].pos, js[0].dir, js[0].variant), (p(100.0, 60.0), TeeDir::Up, 3));
    assert_eq!((js[1].pos, js[1].dir), (p(160.0, 100.0), TeeDir::Left));
    assert_eq!(ed.tool, Tool::Junction(JunctionKind::Tee), "the tool stays for the next junction");
    assert!(ed.selection.is_empty(), "the placed junction is not selected, so changes go to the next one");
    // The same point takes no second junction.
    ed.typed = Some(p(100.0, 60.0));
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    assert_eq!(prj.pages[0].junctions.len(), 2);
    assert!(out.message.is_some());
    // The select tool picks it.
    ed.set_tool(Tool::Select);
    assert_eq!(ed.hit(&prj, 0, p(100.4, 60.0)), Some(prj.pages[0].junctions[0].id));
}

#[test]
fn the_tee_tool_turns_to_a_rail_and_the_pin_facing_it() {
    // Regression (#395): on a rail the T-junction kept its stem down, so a contact
    // above got no wire and the T did not fit the rail.
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 5, a: p(20.0, 80.0), b: p(120.0, 80.0), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "no".into(), pos: p(60.0, 40.0), ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Junction(JunctionKind::Tee));
    assert_eq!(ed.symbol_proto.dir, TeeDir::Down);
    ed.typed = Some(p(60.0, 80.0));
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    let j = &prj.pages[0].junctions[0];
    assert_eq!((j.dir, j.variant), (TeeDir::Up, 3), "the stem turns to the contact, the routing stays");
    assert_eq!(out.message.as_deref(), Some("1 connection drawn automatically"));
    assert!(junctions::fits(&prj, &prj.pages[0], j));
    assert_eq!(ed.symbol_proto.dir, TeeDir::Down, "the tool keeps its direction");
    // Nothing faces a T on a vertical wire: it still turns across the wire, and the
    // message says Auto-connect found nothing.
    prj.pages[0].wires.push(Wire { id: 6, a: p(200.0, 20.0), b: p(200.0, 140.0), ..Default::default() });
    ed.typed = Some(p(200.0, 100.0));
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    assert_eq!(prj.pages[0].junctions[1].dir, TeeDir::Left);
    assert!(out.message.is_some_and(|m| m.starts_with("Auto-connect found no free connection point")));
}

#[test]
fn the_corner_tool_wires_facing_pins_in_with_autoconnect() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "no".into(), pos: p(60.0, 40.0), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 2, sym: "coil".into(), pos: p(120.0, 80.0), rot: 1, ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Junction(JunctionKind::Corner));
    // R turns the corner: down / right becomes down / left, then up / left.
    assert_eq!(ed.symbol_proto.arms(), [TeeDir::Down, TeeDir::Right]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Key { key: Key::R, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::default() }]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Key { key: Key::R, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::default() }]);
    assert_eq!(ed.symbol_proto.arms(), [TeeDir::Up, TeeDir::Left]);
    ed.symbol_proto = Junction::corner(P::default(), TeeDir::Up, TeeDir::Right);
    ed.typed = Some(p(60.0, 80.0));
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    assert_eq!(prj.pages[0].junctions.len(), 1);
    assert!(prj.pages[0].junctions[0].is_corner());
    assert_eq!(prj.pages[0].wires.len(), 2, "both facing pins are wired to the corner");
    assert_eq!(out.message.as_deref(), Some("2 connections drawn automatically"));
    assert_eq!(ed.tool, Tool::Junction(JunctionKind::Corner));
}

/// F06.9: two diagonal connections change the places of two wires; they cross without joining.
#[test]
fn diagonal_connections_run_straight_between_two_points() {
    let mut prj = Project::default();
    for (i, (x, y)) in [(100.0, 20.0), (120.0, 20.0), (100.0, 80.0), (120.0, 80.0)].into_iter().enumerate() {
        prj.pages[0].wires.push(Wire { id: i as u64 + 1, a: p(x, y), b: p(x, y + 40.0), ..Default::default() });
    }
    prj.next_id = prj.next_id.max(100);
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Diagonal);
    for q in [p(100.0, 60.0), p(120.0, 80.0), p(120.0, 60.0), p(100.0, 80.0)] {
        click(&mut ed, &ctx, &mut prj, 0, q);
    }
    assert_eq!(prj.pages[0].wires.len(), 6);
    assert_eq!(ed.tool, Tool::Diagonal, "the tool stays for the next one");
    let open = openecraft_core::netlist::Netlist::build(&prj, false);
    assert_eq!((open.wire_net[&1], open.wire_net[&2]), (open.wire_net[&4], open.wire_net[&3]));
    assert_ne!(open.wire_net[&1], open.wire_net[&2]);
    click(&mut ed, &ctx, &mut prj, 0, p(160.0, 60.0));
    click(&mut ed, &ctx, &mut prj, 0, p(160.0, 60.0));
    assert_eq!(prj.pages[0].wires.len(), 6, "no wire without length");
}

/// F06.9: the tools begin with the dot where the user's settings say so; what is chosen since counts for all of them.
#[test]
fn new_connection_symbols_are_dots_where_the_user_says_so() {
    use openecraft_core::settings::{with_levels, Levels, JUNCTIONS_AS_DOTS};
    let dot = |ed: &mut Editor, kind| {
        ed.set_tool(Tool::Junction(kind));
        ed.symbol_proto.dot
    };
    let mut ed = Editor::default();
    assert!(!dot(&mut ed, JunctionKind::Tee));
    let user = Levels { user: [(JUNCTIONS_AS_DOTS.to_string(), "true".to_string())].into(), ..Levels::default() };
    with_levels(user, || {
        assert!(dot(&mut ed, JunctionKind::Tee) && dot(&mut ed, JunctionKind::Bridge) && !dot(&mut ed, JunctionKind::Corner));
        ed.dots = Some(false);
        assert!(!dot(&mut ed, JunctionKind::Crossing));
    });
}

/// F06.9: the T-junction tool on a corner replaces it, with the wire to the connection point its new arm faces.
#[test]
fn the_tee_tool_replaces_a_corner() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 1, sym: "no".into(), pos: p(60.0, 40.0), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 2, sym: "coil".into(), pos: p(120.0, 80.0), rot: 1, ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Junction(JunctionKind::Corner));
    ed.symbol_proto = Junction::corner(P::default(), TeeDir::Up, TeeDir::Right);
    ed.typed = Some(p(60.0, 80.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    let corner = prj.pages[0].junctions[0].id;
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), pos: p(60.0, 120.0), ..Default::default() });
    ed.set_tool(Tool::Junction(JunctionKind::Tee));
    ed.typed = Some(p(60.0, 80.0));
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    let js = &prj.pages[0].junctions;
    assert_eq!((js.len(), js[0].id, js[0].kind, js[0].dir), (1, corner, JunctionKind::Tee, TeeDir::Right), "{:?}", out.message);
    assert_eq!(prj.pages[0].wires.len(), 3);
    assert!(junctions::fits(&prj, &prj.pages[0], &js[0]));
}

#[test]
fn the_crossing_tool_connects_crossing_wires_and_turns_with_r() {
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 5, a: p(100.0, 40.0), b: p(100.0, 80.0), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 6, a: p(80.0, 60.0), b: p(120.0, 60.0), ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Junction(JunctionKind::Crossing));
    assert_eq!((ed.symbol_proto.kind, ed.symbol_proto.dir), (JunctionKind::Crossing, TeeDir::Up));
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Key { key: Key::R, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::default() }]);
    assert_eq!(ed.symbol_proto.dir, TeeDir::Left, "R turns the line");
    ed.typed = Some(p(100.0, 60.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    let j = &prj.pages[0].junctions[0];
    assert_eq!((j.kind, j.dir, j.pos), (JunctionKind::Crossing, TeeDir::Left, p(100.0, 60.0)));
    let nl = openecraft_core::netlist::Netlist::build(&prj, true);
    assert_eq!(nl.wire_net[&5], nl.wire_net[&6], "the crossing connects the wires");
    // The bridge tool starts from its own prototype.
    ed.set_tool(Tool::Junction(JunctionKind::Bridge));
    assert_eq!((ed.symbol_proto.kind, ed.symbol_proto.dir), (JunctionKind::Bridge, TeeDir::Up));
}

/// F06.1: the tool removes the connection drawn through the point clicked.
#[test]
fn the_break_point_tool_interrupts_a_wire() {
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 5, a: p(40.0, 60.0), b: p(120.0, 60.0), ..Default::default() });
    prj.next_id = prj.next_id.max(100);
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Junction(JunctionKind::Break));
    ed.typed = Some(p(80.0, 60.0));
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    assert!(prj.pages[0].wires.is_empty());
    assert_eq!(prj.pages[0].junctions.iter().map(|j| (j.kind, j.pos)).collect::<Vec<_>>(), [(JunctionKind::Break, p(80.0, 60.0))]);
    assert!(out.message.is_some());
}

#[test]
fn a_placed_connection_symbol_keeps_its_routing_when_the_next_one_changes() {
    // Regression (#96): changing the orientation after a placement changed the
    // corner just placed instead of the next one.
    let mut prj = Project::new_default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ed.set_tool(Tool::Junction(JunctionKind::Corner));
    let click = |ed: &mut Editor, prj: &mut Project, at: Pos2| {
        frame(ed, &ctx, prj, 0, vec![Event::PointerMoved(at)]);
        frame(ed, &ctx, prj, 0, vec![button(at, true)]);
        frame(ed, &ctx, prj, 0, vec![button(at, false)]);
    };
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(pos2(500.0, 400.0))]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(pos2(500.0, 400.0), true)]);
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![button(pos2(500.0, 400.0), false)]);
    assert!(out.open_properties, "the properties with the next symbol are shown again");
    let first = prj.pages[0].junctions.last().cloned().unwrap();
    assert!(ed.selection.is_empty(), "the placed symbol is not selected while the tool stays");
    ed.next_routing();
    ed.symbol_proto.turn();
    click(&mut ed, &mut prj, pos2(700.0, 400.0));
    let page = &prj.pages[0];
    assert_eq!(page.junctions.len(), 2);
    assert_eq!(page.junctions[0], first, "the first corner keeps its arms");
    assert_ne!(page.junctions[1].links(), first.links(), "the second one has the new arms");
    // The next routing only changes the tool's symbol.
    let before = ed.symbol_proto.clone();
    ed.next_routing();
    assert_ne!(ed.symbol_proto.links(), before.links());
    assert_eq!(prj.pages[0].junctions[0], first);
}

#[test]
fn device_boxes_are_drawn_and_take_their_points_along() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor { autoconnect: false, ..Default::default() };
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::DeviceBox);
    click(&mut ed, &ctx, &mut prj, 0, p(80.0, 80.0));
    click(&mut ed, &ctx, &mut prj, 0, p(120.0, 104.0));
    let b = prj.pages[0].symbols[0].clone();
    assert_eq!((b.sym.as_str(), b.tag.as_str(), b.pos, b.size), ("devbox", "-A1", p(80.0, 80.0), Some(p(40.0, 24.0))));
    assert_eq!(ed.selection, BTreeSet::from([b.id]));
    // Points on the top and the right edge lead away from them and are numbered on.
    ed.set_tool(Tool::Place(openecraft_core::symbols::DEVICE_POINT));
    assert!(ed.hint().contains("device box"), "{}", ed.hint());
    click(&mut ed, &ctx, &mut prj, 0, p(88.0, 80.0));
    click(&mut ed, &ctx, &mut prj, 0, p(120.0, 92.0));
    let points: Vec<(String, String, u8)> = prj.pages[0].symbols[1..].iter().map(|s| (s.tag.clone(), s.pins[0].clone(), s.rot)).collect();
    assert_eq!(points, vec![("-A1".into(), "1".into(), 0), ("-A1".into(), "2".into(), 1)]);
    // Inside the box nothing is hit; its outline picks the box.
    ed.set_tool(Tool::Select);
    assert_eq!(ed.hit(&prj, 0, p(100.0, 96.0)), None);
    assert_eq!(ed.hit(&prj, 0, p(100.0, 104.0)), Some(b.id));
    // Dragging the box moves its points with it.
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 104.0), p(140.0, 120.0));
    let pg = &prj.pages[0];
    assert_eq!(pg.symbols[0].pos, p(120.0, 96.0));
    assert_eq!((pg.symbols[1].pos, pg.symbols[2].pos), (p(128.0, 96.0), p(160.0, 108.0)));
    // Delete takes them too.
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Delete)]);
    assert!(prj.pages[0].symbols.is_empty());
}

#[test]
fn the_designation_of_a_device_connection_point_is_dragged_into_place() {
    let mut prj = Project::default();
    let b = openecraft_core::device_boxes::add_box(&mut prj, 0, p(80.0, 80.0), p(120.0, 104.0), "", "").unwrap();
    let id = openecraft_core::device_boxes::place_point(&mut prj, 0, p(88.0, 80.0), 0, "", "PE").unwrap();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.selection.insert(id);
    let s = prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().clone();
    let def = prj.symbol(&s.sym).unwrap();
    let label = render::pin_label_places(&prj, &openecraft_core::index::Index::build(&prj), 0, &def, &s)[0].bounds;
    drag(&mut ed, &ctx, &mut prj, 0, label.center(), label.center() + p(6.0, 10.0));
    let s = prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
    assert_eq!(s.pos, p(88.0, 80.0), "the point stays");
    let l = s.pin_label.expect("designation placed");
    let (auto, anchor, _) = render::pin_label_at(&def, &SymbolInst { pin_label: None, ..s.clone() }, 0);
    assert!(l.offset.dist(auto - s.pos + p(6.0, 10.0)) < 0.6, "{l:?}");
    assert_eq!(l.anchor, anchor);
    assert_eq!(openecraft_core::device_boxes::box_of(&prj, &prj.pages[0], s), Some(b));
}

#[test]
fn placed_and_moved_symbols_snap_their_connection_points_to_lines_off_the_grid() {
    let mut prj = Project::default();
    // Wires off the grid at x = 120.5 and 133.5, away from where the coil goes.
    prj.pages[0].wires.push(Wire { id: 1, a: p(120.5, 20.0), b: p(120.5, 40.0), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 2, a: p(133.5, 20.0), b: p(133.5, 40.0), ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor { autoconnect: false, ..Default::default() };
    ready(&mut ed, &ctx, &mut prj);
    let def = prj.symbol("coil").unwrap();
    // Turned, its connection points lie beside the insertion point.
    let o = snap_lines::pins_at_origin(&def, &SymbolInst { rot: 1, ..Default::default() })[0];
    assert_ne!(o.x, 0.0);
    let pin_xs = |prj: &Project| -> Vec<f32> {
        let sel = prj.pages[0].symbols.iter().map(|s| s.id).collect();
        snap_lines::points_of(prj, &prj.pages[0], &sel).iter().map(|q| q.x).collect()
    };
    // Placed with its connection point 0.2 mm beside the wire, which is nearer than the grid.
    ed.set_tool(Tool::Place("coil"));
    ed.place_rot = 1;
    click(&mut ed, &ctx, &mut prj, 0, p(120.3, 80.2) - o);
    assert!(pin_xs(&prj).iter().any(|x| (x - 120.5).abs() < 0.01), "{:?}", pin_xs(&prj));
    assert_eq!(prj.pages[0].symbols[0].pos.y, 80.0 - o.y, "no line across: the grid");
    // Moved 12.8 mm right, the point lands on the other wire.
    ed.set_tool(Tool::Select);
    let s = prj.pages[0].symbols[0].clone();
    let c = s.bounds(&def).center();
    drag(&mut ed, &ctx, &mut prj, 0, c, c + p(12.8, 0.0));
    assert!(pin_xs(&prj).iter().any(|x| (x - 133.5).abs() < 0.01), "{:?}", pin_xs(&prj));
}

#[test]
fn cable_core_texts_of_a_selected_wire_are_dragged_into_place() {
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 7, a: p(100.0, 100.0), b: p(160.0, 100.0), ..Default::default() });
    prj.fix_next_id();
    cabledef::add(&mut prj, 0, p(120.0, 95.0), p(120.0, 105.0), "");
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.selection.insert(7);
    let before = prj.pages[0].wires[0].clone();
    for which in [render::CoreText::Core, render::CoreText::Cable] {
        let orig = render::core_labels(&prj, 0).into_iter().find(|l| l.wire == 7 && l.which == which).unwrap().offset;
        let at = render::core_text_bounds(&render::core_labels(&prj, 0), &prj.pages[0].wires[0], which).unwrap().center();
        drag(&mut ed, &ctx, &mut prj, 0, at, at + p(6.0, 4.0));
        let w = &prj.pages[0].wires[0];
        let o = which.offset(w).expect("text placed");
        assert!(o.dist(orig + p(6.0, 4.0)) < 0.6, "{which:?} {o:?}");
        assert_eq!((w.a, w.b, &w.cable, &w.core), (before.a, before.b, &before.cable, &before.core), "the wire and its core stay");
    }
}

#[test]
fn cable_core_texts_drag_directly_without_selecting_the_wire_first() {
    for which in [render::CoreText::Core, render::CoreText::Cable] {
        for multiple in [false,true] {
            let mut prj=Project::default();
            prj.pages[0].wires.push(Wire {id:7,a:p(100.,60.),b:p(100.,140.),..Default::default()});
            prj.fix_next_id(); cabledef::add(&mut prj,0,p(90.,100.),p(120.,100.),"");
            let ctx=egui::Context::default();
            let mut ed=Editor::default();ready(&mut ed,&ctx,&mut prj);
            if multiple { ed.selection=BTreeSet::from([999,998]); }
            let original=prj.pages[0].wires[0].clone();
            let label=render::core_labels(&prj,0).into_iter().find(|l|l.which==which).unwrap();
            let at=label.bounds.center();
            drag(&mut ed,&ctx,&mut prj,0,at,at+p(6.,4.));
            let w=&prj.pages[0].wires[0];
            assert!(which.offset(w).unwrap().dist(label.offset+p(6.,4.))<0.6);
            assert_eq!((w.a,w.b,&w.cable,&w.core),(original.a,original.b,&original.cable,&original.core));
            assert_eq!(ed.selection,BTreeSet::from([7]));
        }
    }
}

#[test]
fn cable_core_text_drag_respects_released_and_remote_read_only_pages() {
    for released in [true,false] {
        let mut prj=Project::default();
        prj.pages[0].wires.push(Wire{id:7,a:p(100.,60.),b:p(100.,140.),..Default::default()});
        prj.fix_next_id();cabledef::add(&mut prj,0,p(90.,100.),p(120.,100.),"");
        prj.pages[0].locked=released;
        let original=prj.clone();
        let ctx=egui::Context::default();
        let mut ed=Editor{read_only:!released,..Default::default()};ready(&mut ed,&ctx,&mut prj);
        let at=render::core_labels(&prj,0).into_iter().find(|l|l.which==render::CoreText::Core).unwrap().bounds.center();
        drag(&mut ed,&ctx,&mut prj,0,at,at+p(6.,4.));
        assert_eq!(prj,original);
    }
}

#[test]
fn cable_core_text_drag_targets_match_the_drawn_galley_at_different_scales() {
    for pixels in [1.,1.25,1.5,2.] {
        for which in [render::CoreText::Core,render::CoreText::Cable] {
            let mut prj=Project::default();
            prj.pages[0].wires.push(Wire{id:7,a:p(100.,60.),b:p(100.,140.),..Default::default()});
            prj.fix_next_id();cabledef::add(&mut prj,0,p(90.,100.),p(120.,100.),"");
            prj.pages[0].wires[0].core="BK-WWWW".into();
            let ctx=egui::Context::default();ctx.set_pixels_per_point(pixels);
            let mut ed=Editor{zoom:5.,fit_pending:false,..Default::default()};
            ready(&mut ed,&ctx,&mut prj);
            let r=ed.core_label_hits.iter().find(|(id,k,_)|*id==7&&*k==which).unwrap().2;
            // Grab near the end of the actual drawn text, with no selection.
            let at=p(r.max.x-0.05,r.center().y);
            let original=prj.pages[0].wires[0].clone();
            drag(&mut ed,&ctx,&mut prj,0,at,at+p(4.,-3.));
            let w=&prj.pages[0].wires[0];
            assert!(which.offset(w).is_some(),"{pixels} {which:?}");
            assert_eq!((w.a,w.b,&w.cable,&w.core),(original.a,original.b,&original.cable,&original.core));
        }
    }
}

#[test]
fn cable_core_text_clicks_and_drags_use_the_same_galley_without_covering_a_nearby_symbol() {
    for pixels in [1., 1.5, 2.] {
        for zoom in [3., 5., 10.] {
            let mut prj = Project::default();
            prj.pages[0].wires.push(Wire { id: 7, a: p(100., 60.), b: p(100., 140.), ..Default::default() });
            prj.fix_next_id();
            cabledef::add(&mut prj, 0, p(90., 100.), p(120., 100.), "");
            prj.pages[0].wires[0].core = "iiiiiiiiiiiiiiii".into();
            prj.pages[0].wires[0].core_offset = Some(p(20., -10.));
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(pixels);
            let mut ed = Editor { zoom, fit_pending: false, ..Default::default() };
            ready(&mut ed, &ctx, &mut prj);
            let label = ed.core_labels.iter().find(|l| l.which == render::CoreText::Core).unwrap();
            let r = ed.core_label_hits.iter().find(|(_, k, _)| *k == render::CoreText::Core).unwrap().2;
            let beside = p(label.bounds.max.x - 0.1, r.center().y);
            assert!(!r.expand((2. / zoom).max(0.3)).contains(beside), "fixture distinguishes estimate and galley");
            prj.pages[0].symbols.push(coil(900, beside, "-K1"));
            ready(&mut ed, &ctx, &mut prj);
            let idx = Index::build(&prj);
            assert_eq!(ed.hit(&prj, 0, r.center()), Some(7));
            assert!(matches!(ed.prop_hit(&prj, &idx, 0, r.center()), Some(PropHandle(7, FieldKey::Core(render::CoreText::Core)))));
            assert_eq!(ed.hit(&prj, 0, beside), Some(900), "the estimate must not steal the symbol click at {pixels}/{zoom}");
            assert!(!ed.prop_hit(&prj, &idx, 0, beside).is_some_and(PropHandle::is_wire));
        }
    }
}

#[test]
fn polylines_are_stroked_without_miter_spikes() {
    let q = |pts: &[(f32, f32)]| pts.iter().map(|&(x, y)| pos2(x, y)).collect::<Vec<_>>();
    // An outline without sharp turns stays one closed line.
    let square = q(&[(0., 0.), (10., 0.), (10., 10.), (0., 10.)]);
    assert_eq!(stroke_runs(square.clone(), true), Runs::Loop(square));
    // A line that turns back is split there; repeated points are dropped.
    let back = q(&[(0., 0.), (10., 0.), (10., 0.), (2., 0.5)]);
    assert_eq!(stroke_runs(back, false), Runs::Open(vec![q(&[(0., 0.), (10., 0.)]), q(&[(10., 0.), (2., 0.5)])]));
    // A closed outline along a line (an open polyline drawn closed) is no loop either.
    let flat = q(&[(0., 0.), (5., 0.), (10., 0.)]);
    assert_eq!(stroke_runs(flat, true), Runs::Open(vec![q(&[(0., 0.), (5., 0.), (10., 0.)]), q(&[(10., 0.), (0., 0.)])]));
}

/// A coil with a wire from its upper connection point straight up to a free end.
fn coil_with_wire() -> (Project, P) {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(coil(7, p(100.0, 100.0), "-K1"));
    let top = prj.symbol("coil").unwrap().pin_world(0, p(100.0, 100.0), 0, false);
    prj.pages[0].wires.push(Wire { id: 9, a: p(100.0, 40.0), b: top, ..Default::default() });
    prj.fix_next_id();
    (prj, top)
}

fn ends_at(prj: &Project, q: P) -> usize {
    prj.pages[0].wires.iter().filter(|w| w.a.same(q) || w.b.same(q)).count()
}

#[test]
fn a_dragged_wire_stays_on_its_connection_point_unless_alt_is_held() {
    let ctx = egui::Context::default();
    let (mut prj, top) = coil_with_wire();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 60.0), p(140.0, 60.0));
    let w = prj.pages[0].wires.iter().find(|w| w.id == 9).unwrap();
    assert_eq!((w.a, w.b), (p(140.0, 40.0), top + p(40.0, 0.0)), "where it was dragged to");
    assert_eq!(ends_at(&prj, top), 1, "a leg from the connection point");
    assert_eq!(prj.pages[0].wires.len(), 2);

    for alt in [true, false] {
        let (mut prj, top) = coil_with_wire();
        let mut ed = Editor::default();
        ready(&mut ed, &ctx, &mut prj);
        ed.keep_connections = alt;
        drag_with(&mut ed, &ctx, &mut prj, 0, p(100.0, 60.0), p(140.0, 60.0), if alt { Modifiers::ALT } else { Modifiers::default() });
        let w = prj.pages[0].wires.iter().find(|w| w.id == 9).unwrap();
        assert_eq!((w.a, w.b), (p(140.0, 40.0), top + p(40.0, 0.0)), "alt {alt}");
        assert_eq!(ends_at(&prj, top), 0, "alt {alt}: off the connection point");
        assert_eq!(prj.pages[0].wires.len(), 1, "alt {alt}");
    }
}

#[test]
fn the_end_of_a_selected_wire_is_dragged_alone() {
    let ctx = egui::Context::default();
    let (mut prj, top) = coil_with_wire();
    prj.pages[0].wires.push(Wire { id: 20, a: p(20.0, 40.0), b: p(300.0, 40.0), ..Default::default() });
    prj.fix_next_id();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    click(&mut ed, &ctx, &mut prj, 0, p(100.0, 60.0));
    assert_eq!(ed.selection, BTreeSet::from([9]));
    drag(&mut ed, &ctx, &mut prj, 0, top, top + p(-40.0, 0.0));
    assert_eq!(prj.pages[0].symbols[0].pos, p(100.0, 100.0), "the coil stays");
    assert_eq!(ends_at(&prj, top), 0, "disconnected");
    assert!(prj.pages[0].wires.iter().all(|w| w.a.x == w.b.x || w.a.y == w.b.y), "square: {:?}", prj.pages[0].wires);
    assert_eq!(ends_at(&prj, top + p(-40.0, 0.0)), 1);
    let w = prj.pages[0].wires.iter().find(|w| w.id == 9).unwrap();
    assert!(w.a.y == 40.0 || w.b.y == 40.0, "the other end stays on the rail: {w:?}");
}

#[test]
fn grips_show_the_direction_they_resize_in() {
    use egui::CursorIcon as C;
    assert_eq!(grip_cursor(Grip::Frame(-1, -1), 0.0, false), C::ResizeNwSe);
    assert_eq!(grip_cursor(Grip::Frame(1, -1), 0.0, false), C::ResizeNeSw);
    assert_eq!(grip_cursor(Grip::Frame(0, 1), 0.0, false), C::ResizeVertical);
    assert_eq!(grip_cursor(Grip::Frame(-1, 0), 0.0, false), C::ResizeHorizontal);
    assert_eq!(grip_cursor(Grip::Radius(0), 0.0, false), C::ResizeHorizontal);
    assert_eq!(grip_cursor(Grip::Radius(3), 0.0, false), C::ResizeVertical);
    // The arrows turn with the item.
    assert_eq!(grip_cursor(Grip::Frame(1, 0), 90.0, false), C::ResizeVertical);
    assert_eq!(grip_cursor(Grip::Frame(1, 0), 45.0, false), C::ResizeNeSw);
    assert_eq!(grip_cursor(Grip::Frame(1, 1), 45.0, false), C::ResizeHorizontal);
    // Points are grabbed, never the crosshair of the empty page.
    assert_eq!(grip_cursor(Grip::Point(2), 0.0, false), C::Grab);
    assert_eq!(grip_cursor(Grip::ArcEnd, 0.0, true), C::Grabbing);
}

#[test]
fn directions_are_counted_counter_clockwise_on_the_page() {
    assert_eq!(direction(p(0.0, 0.0), p(10.0, 0.0)), 0.0);
    assert_eq!(direction(p(0.0, 0.0), p(0.0, -10.0)), 90.0);
}

#[test]
fn concealed_wire_selected_and_bent_as_one_item() {
    let mut project = Project::default();
    let wire = Wire { id: 5, a: p(100., 52.), b: p(140., 52.), ..Default::default() };
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    project.pages[0].wires.push(wire.clone());
    ready(&mut ed, &ctx, &mut project);
    let mid = wire.point_at(0.5);
    let top = mid + p(0., -12.);
    drag_with(&mut ed, &ctx, &mut project, 0, mid, top, Modifiers::CTRL);
    assert!(project.pages[0].wires[0].point_at(0.5).dist(top) < 0.01);
    click(&mut ed, &ctx, &mut project, 0, top);
    assert_eq!(ed.selection, BTreeSet::from([wire.id]));
    let next = top + p(4., -4.);
    drag(&mut ed, &ctx, &mut project, 0, top, next);
    let saved = serde_json::to_vec(&project).unwrap();
    let mut reopened: Project = serde_json::from_slice(&saved).unwrap();
    let after = &reopened.pages[0].wires[0];
    assert_eq!(reopened.pages[0].wires.len(), 1);
    assert_eq!((after.a, after.b), (wire.a, wire.b));
    assert!(after.point_at(0.5).dist(next) < 0.01);
    assert_eq!(ed.hit(&reopened, 0, next), Some(wire.id));
    drag(&mut ed, &ctx, &mut reopened, 0, next, mid);
    assert_eq!(reopened.pages[0].wires[0].bend, None);
}

/// Drags a symbol from a list beside the page (Insert center, navigator) to `at` and
/// releases it there.
fn drop_symbol(ed: &mut Editor, ctx: &egui::Context, prj: &mut Project, page: usize, payload: PlacePayload, at: Pos2) -> CanvasOutput {
    let source = std::cell::Cell::new(Rect::NOTHING);
    let paint = |ed: &mut Editor, prj: &mut Project, events: Vec<Event>| {
        let idx = Index::build(prj);
        let an = Analysis::build(prj);
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200., 800.))), events, ..Default::default() };
        let mut canvas = CanvasOutput::default();
        let mut out = ctx.run_ui(input, |ui| {
            egui::Panel::left("list").show(ui, |ui| {
                source.set(ui.dnd_drag_source(ui.make_persistent_id("entry"), payload.clone(), |ui| ui.allocate_response(vec2(80., 20.), egui::Sense::click())).response.rect);
            });
            canvas = ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(prj), page, &idx, &an);
        });
        out.textures_delta.clear();
        canvas
    };
    paint(ed, prj, vec![]);
    let start = source.get().center();
    paint(ed, prj, vec![Event::PointerMoved(start), button(start, true)]);
    for i in 1..=10 {
        paint(ed, prj, vec![Event::PointerMoved(start + (at - start) * i as f32 / 10.)]);
    }
    paint(ed, prj, vec![button(at, false)])
}

#[test]
fn a_dropped_symbol_is_placed_once_and_the_tool_stays() {
    let ctx = egui::Context::default();
    let mut prj = demo_project();
    let page = 1;
    let payload = || PlacePayload { symbol: "term", tag: String::new(), label: String::new(), pins: Vec::new(), stored: 0 };
    let terminals = |prj: &Project| prj.pages[page].symbols.iter().filter(|s| s.sym == "term").count();
    // Regression: the snapping took the released payload, so the drop placed nothing.
    let mut ed = Editor::default();
    let before = terminals(&prj);
    let out = drop_symbol(&mut ed, &ctx, &mut prj, page, payload(), pos2(600., 400.));
    assert_eq!(terminals(&prj), before + 1);
    assert_eq!(ed.tool, Tool::Select);
    assert_eq!(ed.selection, out.placed.into_iter().collect());
    // Another tool stays in use with its settings; the drop is not turned like it.
    for (tool, y) in [(Tool::Wire, 300.), (Tool::Place("coil"), 340.)] {
        let mut ed = Editor::default();
        ed.set_tool(tool.clone());
        ed.place_rot = 1;
        let before = terminals(&prj);
        let out = drop_symbol(&mut ed, &ctx, &mut prj, page, payload(), pos2(700., y));
        let placed = out.placed.expect("dropped symbol placed");
        assert_eq!(terminals(&prj), before + 1);
        assert_eq!(prj.pages[page].symbols.iter().find(|s| s.id == placed).map(|s| s.rot), Some(0));
        assert_eq!(ed.tool, tool);
        assert_eq!(ed.place_rot, 1);
        assert!(ed.place_once.is_none());
        assert!(ed.selection.is_empty());
    }
}

#[test]
fn ctrl_click_on_a_cross_reference_leads_to_the_counterpart() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    for (page, id) in [(0, 7), (1, 8)] {
        prj.pages[page].symbols.push(SymbolInst { id, sym: "intr".into(), pos: p(100.0, 100.0), label: "L1_OUT".into(), ..Default::default() });
    }
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    let def = prj.symbol("intr").unwrap();
    let idx = Index::build(&prj);
    let s = prj.pages[0].symbols[0].clone();
    let area = render::interruption_text_bounds(&prj, &idx, 0, &def, &s).into_iter().find(|t| t.0 == render::IntrText::Xref).unwrap().1;
    assert_eq!(ed.link_at(&prj, &idx, 0, area.center()), Some((1, 8)), "the reference names the counterpart on page 2");
    assert_eq!(ed.link_at(&prj, &idx, 0, p(300.0, 200.0)), None, "nothing beside it");

    let at = ed.w2s(SCREEN, area.center());
    let press = |ed: &mut Editor, prj: &mut Project, modifiers: Modifiers| {
        frame_with(ed, &ctx, prj, 0, vec![Event::PointerMoved(at)], modifiers);
        frame_with(ed, &ctx, prj, 0, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers }], modifiers);
        let out = frame_with(ed, &ctx, prj, 0, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers }], modifiers);
        frame_with(ed, &ctx, prj, 0, vec![Event::PointerMoved(at + vec2(300.0, 0.0))], Modifiers::default());
        out.goto
    };
    assert_eq!(press(&mut ed, &mut prj, Modifiers::default()), None, "a plain click only selects");
    assert_eq!(press(&mut ed, &mut prj, Modifiers::COMMAND | Modifiers::CTRL), Some((1, 8)));
}

#[test]
fn ctrl_click_opens_a_collected_file_where_the_application_has_the_project_and_a_path_never() {
    let mut prj = Project::default();
    prj.pages[0].texts.push(TextItem { id: 7, text: "Manual of the drive".into(), pos: p(100.0, 100.0), link: "document:manual.pdf".into(), ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    let bounds = openecraft_core::text::bounds(&prj.pages[0].texts[0], "Manual of the drive");
    let at = ed.w2s(SCREEN, bounds.center());
    let press = |ed: &mut Editor, prj: &mut Project| {
        let modifiers = Modifiers::COMMAND | Modifiers::CTRL;
        frame_with(ed, &ctx, prj, 0, vec![Event::PointerMoved(at)], modifiers);
        frame_with(ed, &ctx, prj, 0, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers }], modifiers);
        let out = frame_with(ed, &ctx, prj, 0, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers }], modifiers);
        frame_with(ed, &ctx, prj, 0, vec![Event::PointerMoved(at + vec2(300.0, 0.0))], Modifiers::default());
        (out.open_url, out.message.is_some())
    };
    assert_eq!(press(&mut ed, &mut prj), (None, true), "the website has no project to open it from");
    openecraft_ui::links::offer(&ctx, 0);
    assert_eq!(press(&mut ed, &mut prj), (Some("document:manual.pdf".into()), false));
    prj.pages[0].texts[0].link = "C:/tools/setup.exe".into();
    assert_eq!(press(&mut ed, &mut prj), (None, true));
}

#[test]
fn every_reference_of_a_multiple_interruption_point_leads_to_its_own_page() {
    let mut prj = Project::default();
    for name in ["2", "3", "4", "5"] {
        let id = prj.new_id();
        prj.pages.push(Page::new(id, name, "", PageKind::Schematic));
    }
    // Two of the counterparts are on the same page.
    for (page, id, y) in [(0, 7, 100.0), (1, 8, 100.0), (2, 9, 100.0), (2, 10, 160.0), (3, 11, 100.0)] {
        prj.pages[page].symbols.push(SymbolInst { id, sym: "intr".into(), pos: p(100.0, y), label: "L1_OUT".into(), ..Default::default() });
    }
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    let idx = Index::build(&prj);
    let s = prj.pages[0].symbols[0].clone();
    let links = render::symbol_links(&prj, &idx, 0, &prj.symbol(&s.sym).unwrap(), &s);
    assert_eq!(links.iter().map(|l| l.1).collect::<Vec<_>>(), vec![1, 2, 2, 3], "one link per counterpart: {links:?}");
    let targets: Vec<_> = links.iter().map(|(r, _)| ed.link_at(&prj, &idx, 0, r.center())).collect();
    assert_eq!(targets, vec![Some((1, 8)), Some((2, 9)), Some((2, 10)), Some((3, 11))], "each reference leads to its own counterpart");
    // Also at its very edges, within the tolerance of its neighbours.
    for ((r, _), target) in links.iter().zip(&targets) {
        for x in [r.min.x + 0.05, r.max.x - 0.05] {
            assert_eq!(&ed.link_at(&prj, &idx, 0, p(x, r.center().y)), target);
        }
    }
}

#[test]
fn the_cross_references_of_a_coil_and_its_contacts_lead_to_each_other() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    prj.pages[0].symbols.push(coil(7, p(100.0, 100.0), "-K1"));
    for (id, x) in [(8, 60.0), (9, 200.0)] {
        prj.pages[1].symbols.push(SymbolInst { id, sym: "no".into(), pos: p(x, 100.0), tag: "-K1".into(), pins: vec!["13".into(), "14".into()], ..Default::default() });
    }
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    let idx = Index::build(&prj);
    let links = |prj: &Project, page: usize, id: u64| {
        let s = prj.pages[page].symbols.iter().find(|s| s.id == id).unwrap().clone();
        render::symbol_links(prj, &idx, page, &prj.symbol(&s.sym).unwrap(), &s)
    };
    let coil = links(&prj, 0, 7);
    assert_eq!(coil.iter().filter(|l| l.1 == 1).count(), 2, "{coil:?}");
    let targets: Vec<_> = coil.iter().map(|(r, _)| ed.link_at(&prj, &idx, 0, r.center())).collect();
    assert_eq!(targets, vec![Some((1, 8)), Some((1, 9))], "each reference names its contact");
    // Page 2 drawn: its contacts lead back to the coil.
    frame(&mut ed, &ctx, &mut prj, 1, vec![]);
    let contact = links(&prj, 1, 9);
    assert_eq!(ed.link_at(&prj, &idx, 1, contact[0].0.center()), Some((0, 7)));
}

#[test]
fn a_cross_reference_of_a_function_drawn_more_than_once_leads_to_the_symbol_it_names() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Overview));
    let symbol = |id: u64, sym: &str, tag: &str, x: f32, function: u64| SymbolInst { id, sym: sym.into(), pos: p(x, 100.0), tag: tag.into(), function, ..Default::default() };
    prj.pages[0].symbols.extend([coil(7, p(60.0, 100.0), "-K1"), symbol(8, "no", "-K1", 140.0, 0), symbol(9, "no", "-K1", 220.0, 0)]);
    prj.pages[1].symbols.extend([symbol(17, "coil", "-K1", 60.0, 7), symbol(19, "no", "-K1", 100.0, 9), symbol(18, "no", "-K1", 140.0, 8)]);
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    let idx = Index::build(&prj);
    let targets = |ed: &Editor, page: usize, id: u64| -> Vec<_> {
        let s = prj.pages[page].symbols.iter().find(|s| s.id == id).unwrap();
        let links = render::symbol_links(&prj, &idx, page, &prj.symbol(&s.sym).unwrap(), s);
        links.iter().map(|(r, _)| ed.link_at(&prj, &idx, page, r.center())).collect()
    };
    assert_eq!(targets(&ed, 0, 7), [Some((1, 17)), Some((0, 8)), Some((0, 9))], "the tag block, then the contact image");
    assert_eq!(targets(&ed, 0, 8), [Some((0, 7)), Some((1, 18))]);
    assert_eq!(targets(&ed, 0, 9), [Some((0, 7)), Some((1, 19))]);
    let mut shown = prj.clone();
    frame(&mut ed, &ctx, &mut shown, 1, vec![]);
    assert_eq!(targets(&ed, 1, 19), [Some((0, 9))], "not the coil");
}

/// A building with one room of 4 × 3 m, a socket outlet on a wall of it and the
/// installation plan page of its level; the room, the socket and the page.
fn planned_room() -> (Project, usize, u64, usize) {
    use openecraft_core::panel::{self, buildings};
    let mut prj = demo_project();
    let bi = buildings::add_building(&mut prj, "+B9").unwrap();
    let level = prj.layout.buildings[bi].levels[0].id;
    let ri = buildings::add_room(&mut prj, "+R9", Some(level)).unwrap();
    let w = panel::walls(&prj.layout.enclosures[ri])[0];
    let before = panel::site_poses(&prj)[ri].apply([(w.a[0] + w.b[0]) / 2.0 + w.normal[0] * 200.0, 0.0, (w.a[1] + w.b[1]) / 2.0 + w.normal[1] * 200.0]);
    let socket = openecraft_core::installation::place(&mut prj, ri, "GEN.SOCKET-F-UP", [before[0], before[2]]).unwrap();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "IP1", "Plan", PageKind::InstallationPlan(level)));
    let page = prj.pages.len() - 1;
    (prj, ri, socket, page)
}

#[test]
fn devices_and_walls_are_dragged_on_an_installation_plan_page() {
    use openecraft_core::installation::items;
    use openecraft_core::panel::{self, Face};
    let (mut prj, ri, socket, page) = planned_room();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    let map = |prj: &Project| render::installation_plan::page_map(prj, &Analysis::build(prj), page).unwrap();
    let on_page = |prj: &Project, q: [f32; 2]| map(prj).at(q);
    let plant = |prj: &Project, q: [f32; 2]| { let v = panel::site_poses(prj)[ri].apply([q[0], 0.0, q[1]]); [v[0], v[2]] };
    let socket_at = |prj: &Project| items(prj, &panel::site_poses(prj)).into_iter().find(|i| i.item == socket).unwrap().at;

    // The socket goes from its wall to the wall it is dragged to.
    assert_eq!(prj.layout.enclosures[ri].item(socket).unwrap().face, Face::Wall(0));
    let w = panel::walls(&prj.layout.enclosures[ri])[1];
    let target = plant(&prj, [(w.a[0] + w.b[0]) / 2.0 + w.normal[0] * 100.0, (w.a[1] + w.b[1]) / 2.0 + w.normal[1] * 100.0]);
    // It is grabbed on its symbol, which stands on the wall into the room, not at the
    // wall: a few millimetres of the page beside the point it hangs at.
    let w0 = panel::walls(&prj.layout.enclosures[ri])[0];
    let into = { let (o, n) = (plant(&prj, [0.0, 0.0]), plant(&prj, w0.normal)); p(n[0] - o[0], n[1] - o[1]) };
    let symbol = render::installation_plan::symbol_radius(&prj.pages[page]);
    let (a, b) = (on_page(&prj, socket_at(&prj)) + into * (symbol * 1.5), on_page(&prj, target));
    // Under the pointer it is marked; a click keeps it marked.
    let over = ed.w2s(SCREEN, a);
    frame(&mut ed, &ctx, &mut prj, page, vec![Event::PointerMoved(over)]);
    assert_eq!(ed.plan_marks.len(), 1);
    frame(&mut ed, &ctx, &mut prj, page, vec![button(over, true)]);
    frame(&mut ed, &ctx, &mut prj, page, vec![button(over, false)]);
    assert!(matches!(ed.plan_selected, Some(openecraft_core::installation::PlanHit::Item { item, .. }) if item == socket));
    frame(&mut ed, &ctx, &mut prj, page, vec![Event::PointerMoved(over + vec2(300.0, 300.0))]);
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    drag(&mut ed, &ctx, &mut prj, page, a, b);
    assert_eq!(prj.layout.enclosures[ri].item(socket).unwrap().face, Face::Wall(1));
    assert!(prj.pages[page].symbols.is_empty() && ed.selection.is_empty());

    // A wall follows the pointer across itself: the room gets smaller.
    let w = panel::walls(&prj.layout.enclosures[ri])[2];
    let third = [w.a[0] + (w.b[0] - w.a[0]) / 3.0, w.a[1] + (w.b[1] - w.a[1]) / 3.0];
    let (a, b) = (on_page(&prj, plant(&prj, third)), on_page(&prj, plant(&prj, [third[0] + w.normal[0] * 500.0, third[1] + w.normal[1] * 500.0])));
    let size = |prj: &Project| prj.layout.enclosures[ri].width + prj.layout.enclosures[ri].depth;
    let before = size(&prj);
    drag(&mut ed, &ctx, &mut prj, page, a, b);
    assert!((before - size(&prj) - 500.0).abs() <= 20.0, "{} {}", before, size(&prj));

    // A door is grabbed on the line of its swing, also with a device lying in the
    // swing, and follows the pointer by as much as the pointer moves.
    let door = panel::add_opening(&mut prj, ri, panel::Opening::Door, Face::Wall(3), Some(600.0), None, None).unwrap();
    let w = panel::walls(&prj.layout.enclosures[ri])[3];
    let width = prj.layout.enclosures[ri].item(door).unwrap().w;
    let hinged_left = !prj.layout.enclosures[ri].item(door).unwrap().swing.right();
    let (hinge, turn) = if hinged_left { (600.0, 1.0) } else { (600.0 + width, -1.0) };
    let at_wall = |along: f32, into: f32| { let (s, r, n) = (w.start(), w.right(), w.normal); [s[0] + r[0] * along + n[0] * into, s[1] + r[1] * along + n[1] * into] };
    let in_swing = plant(&prj, at_wall(600.0 + width * 0.4, width * 0.4));
    let alarm = openecraft_core::installation::place(&mut prj, ri, "GEN.SMOKE-ALARM", in_swing).unwrap();
    let alarm_at = |prj: &Project| items(prj, &panel::site_poses(prj)).into_iter().find(|i| i.item == alarm).unwrap().at;
    let before = alarm_at(&prj);
    let on_arc = at_wall(hinge + turn * width * 0.6, width * 0.8);
    let (a, b) = (on_page(&prj, plant(&prj, on_arc)), on_page(&prj, plant(&prj, [on_arc[0] + w.right()[0] * 500.0, on_arc[1] + w.right()[1] * 500.0])));
    drag(&mut ed, &ctx, &mut prj, page, a, b);
    assert!((prj.layout.enclosures[ri].item(door).unwrap().x - 1100.0).abs() <= 20.0, "{}", prj.layout.enclosures[ri].item(door).unwrap().x);
    assert_eq!(alarm_at(&prj), before);
    assert!(matches!(ed.plan_selected, Some(openecraft_core::installation::PlanHit::Opening { item, .. }) if item == door));

    // A locked page stays as it is.
    prj.pages[page].locked = true;
    let at = socket_at(&prj);
    let (a, b) = (on_page(&prj, at), on_page(&prj, plant(&prj, [2000.0, 1500.0])));
    drag(&mut ed, &ctx, &mut prj, page, a, b);
    assert_eq!(socket_at(&prj), at);
}

#[test]
fn placed_views_are_dragged_on_a_mounting_layout_page_with_those_of_their_enclosure() {
    use openecraft_core::model::FaceView;
    use openecraft_core::panel::Face;
    let mut prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    // Beside the views of a page with automatic places nothing is dragged; a view takes its own place with the first drag.
    drag(&mut ed, &ctx, &mut prj, page, p(2.0, 2.0), p(30.0, 30.0));
    assert!(prj.pages[page].mounting_views.is_empty());
    let (count, r) = (render::mounting_views(&prj, page).len(), render::placed_view_rects(&prj, page)[0]);
    let grab = r.min + p(4.0, r.height() * 0.5);
    click(&mut ed, &ctx, &mut prj, page, grab);
    assert!(ed.selected_view(&prj, page) == Some(0) && prj.pages[page].mounting_views.is_empty(), "a click changes nothing");
    drag(&mut ed, &ctx, &mut prj, page, grab, grab + p(0.0, 13.0));
    assert!(prj.pages[page].mounting_views.len() == count && render::placed_view_rects(&prj, page)[0].min.y > r.min.y + 5.0);
    let view = |face, at, independent| FaceView { face, at, scale: 20.0, independent, ..FaceView::default() };
    prj.pages[page].mounting_views = vec![view(Face::Plate, [80.0, 100.0], true), view(Face::Roof, [200.0, 60.0], false), view(Face::Bottom, [200.0, 130.0], false)];
    let at = |prj: &Project| prj.pages[page].mounting_views.iter().map(|v| v.at).collect::<Vec<_>>();
    let grab = render::placed_view_rects(&prj, page)[1].center() + p(3.0, 2.0);
    drag(&mut ed, &ctx, &mut prj, page, grab, grab + p(12.0, 7.0));
    // The middle of the two comes in line with the middle of the view that stays.
    assert_eq!(at(&prj), [[80.0, 100.0], [212.0, 65.0], [212.0, 135.0]]);
    prj.pages[page].mounting_views[1].at = [200.0, 60.0];
    prj.pages[page].mounting_views[2].at = [200.0, 130.0];
    // With Alt nothing snaps.
    drag_with(&mut ed, &ctx, &mut prj, page, grab, grab + p(12.0, 7.0), Modifiers::ALT);
    assert_eq!(at(&prj), [[80.0, 100.0], [212.0, 67.0], [212.0, 137.0]]);
    assert!(ed.view_drag.is_none() && ed.selection.is_empty());
    assert_eq!(ed.selected_view(&prj, page), Some(1), "its settings show in the Properties pane");
    // Beside the views, and on a locked page, nothing moves.
    let before = at(&prj);
    drag(&mut ed, &ctx, &mut prj, page, p(2.0, 2.0), p(30.0, 30.0));
    prj.pages[page].locked = true;
    drag(&mut ed, &ctx, &mut prj, page, grab + p(12.0, 7.0), grab);
    assert_eq!(at(&prj), before);
}

#[test]
fn a_view_of_a_mounting_layout_page_is_dimensioned_by_dragging() {
    use openecraft_core::model::FaceView;
    use openecraft_core::panel::Face;
    let mut prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    prj.pages[page].mounting_views = vec![FaceView { face: Face::Plate, at: [120.0, 110.0], scale: 10.0, ..FaceView::default() }];
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    let r = render::placed_view_rects(&prj, page)[0];
    ed.view_selected = Some((prj.pages[page].id, 0));
    ed.measure_view(&prj, page);
    // From corner to corner, then the place of the line.
    drag(&mut ed, &ctx, &mut prj, page, r.min, p(r.max.x, r.min.y));
    assert!(prj.pages[page].mounting_views[0].dims.is_empty(), "the line is not placed yet");
    click(&mut ed, &ctx, &mut prj, page, p(r.center().x, r.min.y - 10.0));
    let dim = prj.pages[page].mounting_views[0].dims[0].clone();
    // The line is drawn where the click was, above the title of the view.
    let line = |prj: &Project| {
        let view = render::face_dims::placed(prj, page, 0).unwrap();
        graphics::dim_geom(&view.dimension(&prj.pages[page].mounting_views[0].dims[0])).line.0.y
    };
    assert!((render::face_dims::length(&dim) - r.width() * 10.0).abs() < 1.0 && (line(&prj) - (r.min.y - 10.0)).abs() < 0.6, "{dim:?}");
    assert_eq!(prj.pages[page].mounting_views[0].at, [120.0, 110.0], "the view stays while measuring");
    // Escape ends it; then the line is dragged.
    frame(&mut ed, &ctx, &mut prj, page, vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::default() }]);
    assert!(!ed.measures_view());
    let on = p(r.min.x + 5.0, line(&prj));
    drag(&mut ed, &ctx, &mut prj, page, on, on + p(0.0, -5.0));
    let moved = prj.pages[page].mounting_views[0].dims[0].clone();
    assert!((moved.offset - (dim.offset + 5.0)).abs() < 0.6 && moved.a == dim.a, "{moved:?}");
    assert_eq!(prj.pages[page].mounting_views[0].at, [120.0, 110.0]);
}

#[test]
fn a_region_drawn_on_a_view_becomes_a_detail_or_limits_the_view() {
    use openecraft_core::model::FaceView;
    use openecraft_core::panel::Face;
    let mut prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    prj.pages[page].mounting_views = vec![FaceView { face: Face::Plate, at: [120.0, 110.0], scale: 10.0, ..FaceView::default() }];
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    let r = render::placed_view_rects(&prj, page)[0];
    ed.view_selected = Some((prj.pages[page].id, 0));
    ed.pick_region(&prj, page, true);
    drag(&mut ed, &ctx, &mut prj, page, r.min, r.min + p(20.0, 15.0));
    let views = prj.pages[page].mounting_views.clone();
    assert!(views.len() == 2 && views[1].detail == "A" && views[1].scale == 4.0, "{views:?}");
    let [x, y, w, h] = views[1].region.unwrap();
    assert!(x == 0.0 && y == 0.0 && (w - 200.0).abs() < 25.0 && (h - 150.0).abs() < 25.0, "{:?}", views[1].region);
    assert!(ed.selected_view(&prj, page) == Some(1) && ed.picks_region().is_none() && ed.selection.is_empty());
    ed.view_selected = Some((prj.pages[page].id, 0));
    ed.pick_region(&prj, page, false);
    drag(&mut ed, &ctx, &mut prj, page, r.min, r.min + p(20.0, 15.0));
    assert!(prj.pages[page].mounting_views.len() == 2 && prj.pages[page].mounting_views[0].region.is_some());
}

#[test]
fn the_legend_of_a_mounting_layout_page_is_dragged() {
    use openecraft_core::model::FaceView;
    use openecraft_core::panel::Face;
    let mut prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    prj.pages[page].mounting_views = vec![FaceView { face: Face::Plate, at: [80.0, 100.0], scale: 50.0, ..FaceView::default() }];
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    let (at, area) = render::placed_legend(&prj, page).unwrap();
    let grab = area.min + p(5.0, 3.0);
    drag(&mut ed, &ctx, &mut prj, page, grab, grab + p(-40.0, 10.0));
    let to = prj.pages[page].tag_legend_at.unwrap();
    assert!((to[0] - at[0] + 40.0).abs() <= 1.0 && (to[1] - at[1] - 10.0).abs() <= 1.0, "{at:?} {to:?}");
    assert_eq!(prj.pages[page].mounting_views[0].at, [80.0, 100.0]);
}

/// Horizontal extent (min, max) of the text mesh drawn for `style`, in screen pixels.
fn drawn_text_extent(style: &TextStyle) -> (f32, f32) {
    let ctx = egui::Context::default();
    let mut extent = (0.0, 0.0);
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 700.))), ..Default::default() };
    let run = |extent: &mut (f32, f32)| {
        ctx.run_ui(input.clone(), |ui| {
            let pal = Palette::new(false);
            let painter = ui.painter().clone();
            let mut d = EguiDraw { painter: &painter, origin: Pos2::ZERO, zoom: 4.0, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
            d.styled_text(p(100., 50.), "WIDE LETTERS", style, Ink::Line);
            let layer = ui.layer_id();
            let shapes: Vec<EShape> = ui.ctx().graphics(|g| g.get(layer).map(|l| l.all_entries().map(|c| c.shape.clone()).collect()).unwrap_or_default());
            let mut bounds = Rect::NOTHING;
            for shape in shapes {
                if let EShape::Mesh(mesh) = shape {
                    bounds = bounds.union(mesh.calc_bounds());
                }
            }
            *extent = (bounds.min.x, bounds.max.x);
        }).drop_without_applying_deltas();
    };
    // The first frame loads the fonts.
    run(&mut extent);
    run(&mut extent);
    extent
}

#[test]
fn width_factor_narrows_the_text_on_screen_around_its_anchor() {
    for h in [Anchor::Left, Anchor::Center, Anchor::Right] {
        let plain = TextStyle { width: 1.0, ..TextStyle::plain(5.0, h, VAnchor::Middle) };
        let narrow = TextStyle { width: 0.5, ..plain };
        // A plain text takes the mesh path only for an italic one: shear by 0 keeps the same layout.
        let plain = TextStyle { italic: true, ..plain };
        let narrow = TextStyle { italic: true, ..narrow };
        let (a0, a1) = drawn_text_extent(&plain);
        let (b0, b1) = drawn_text_extent(&narrow);
        let anchor = 400.0;
        assert!(((b1 - b0) / (a1 - a0) - 0.5).abs() < 0.05, "{h:?}: width {} against {}", b1 - b0, a1 - a0);
        let at = |lo: f32, hi: f32| match h { Anchor::Left => lo, Anchor::Center => (lo + hi) / 2.0, Anchor::Right => hi };
        assert!((at(a0, a1) - anchor).abs() < 8.0, "{h:?}: plain text anchored at {}", at(a0, a1));
        assert!((at(b0, b1) - anchor).abs() < 8.0, "{h:?}: narrow text anchored at {}", at(b0, b1));
    }
}

#[test]
fn object_snaps_pull_the_pointer_onto_points_of_the_drawing_when_on() {
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 1, a: p(10.3, 20.7), b: p(50.3, 20.7), ..Default::default() });
    let mut ed = Editor::default();
    let grid_point = ed.snap_pointer(&prj, 0, 1, p(30.9, 40.1), None);
    assert_eq!(grid_point, p(32.0, 40.0), "off by default: the grid");
    assert_eq!(ed.snap_found, None);
    ed.snap_kinds = ed.snap_kinds.toggled(SnapKind::Endpoint).toggled(SnapKind::Midpoint);
    assert_eq!(ed.snap_pointer(&prj, 0, 1, p(10.9, 21.1), None), p(10.3, 20.7));
    assert_eq!(ed.snap_found.map(|s| s.kind), Some(SnapKind::Endpoint));
    assert_eq!(ed.snap_pointer(&prj, 0, 1, p(30.0, 21.0), None), p(30.3, 20.7));
    assert_eq!(ed.snap_found.map(|s| s.kind), Some(SnapKind::Midpoint));
    assert_eq!(ed.snap_pointer(&prj, 0, 1, p(100.0, 100.0), None), p(100.0, 100.0), "nothing near: the grid");
}

#[test]
fn hit_test_on_a_page_of_50000_objects_stays_under_1_ms() {
    let mut prj = Project::default();
    prj.pages[0].wires = (0..50_000u64).map(|i| {
        let a = p((i % 250) as f32 * 8.0, (i / 250) as f32 * 8.0);
        Wire { id: i + 1, a, b: a + p(4.0, 0.0), ..Default::default() }
    }).collect();
    let ed = Editor { index_analysis: Some(1), ..Default::default() };
    assert_eq!(ed.hit(&prj, 0, p(2.0, 0.0)), Some(1));
    let started = std::time::Instant::now();
    let mut hits = 0;
    for i in 0..1000u64 {
        hits += ed.hit(&prj, 0, p((i % 250) as f32 * 8.0 + 2.0, (i / 250) as f32 * 8.0 + 0.2)).is_some() as usize;
    }
    let each = started.elapsed().as_secs_f64(); // 1000 hits: seconds in total are ms each
    assert_eq!(hits, 1000);
    let limit = if cfg!(debug_assertions) { 25.0 } else { 1.0 };
    assert!(each < limit, "{each} ms per hit test");
}

#[test]
fn paste_on_another_page_keeps_the_coordinates() {
    let mut prj = Project::default();
    let b = ops::add_page(&mut prj, PageKind::Schematic, 1);
    let c = ops::add_page(&mut prj, PageKind::Schematic, 2);
    prj.pages[0].wires.push(Wire { id: 500, a: p(100.0, 100.0), b: p(100.0, 140.0), ..Default::default() });
    prj.fix_next_id();
    let mut ed = Editor::default();
    let copied = ops::copy(&prj.pages[0], &BTreeSet::from([500]));
    let text = copied.to_text();
    ed.copied(copied, text.clone(), prj.pages[0].id);
    ed.hover = Some(p(200.0, 200.0));
    // What comes back from the clipboard: read from its text, with a line end added.
    let pasted_text = format!("{text}\r\n");
    let clip = Clip::from_text(&pasted_text).unwrap();
    let wire = |prj: &Project, page: usize, ids: &BTreeSet<u64>| prj.pages[page].wires.iter().find(|w| ids.contains(&w.id)).map(|w| (w.a, w.b)).unwrap();
    // On its own page at the pointer, as before.
    assert_eq!(ed.paste_at(&prj, 0, &clip, &pasted_text), p(200.0, 200.0));
    // On another page where it was on its own; there again at the pointer.
    let ids = ed.paste(&mut prj, b, &clip, &pasted_text);
    assert_eq!(wire(&prj, b, &ids), (p(100.0, 100.0), p(100.0, 140.0)));
    assert_eq!(ed.paste_at(&prj, b, &clip, &pasted_text), p(200.0, 200.0));
    // Back on the page it was copied from: at the pointer, not on top of the original.
    let ids = ed.paste(&mut prj, 0, &clip, &pasted_text);
    assert_eq!(wire(&prj, 0, &ids).0, p(200.0, 200.0));
    // A third page: its own coordinates again.
    assert_eq!(ed.paste_at(&prj, c, &clip, &pasted_text), p(100.0, 100.0));
    // A clip of another program keeps its coordinates on any page, but not beyond the
    // drawing area.
    let mut other = clip.clone();
    other.wires[0].b = p(100.0, 120.0);
    let other_text = other.to_text();
    assert_eq!(ed.paste_at(&prj, 0, &other, &other_text), p(100.0, 100.0));
    other.wires[0].b = p(100.0, 900.0);
    assert_eq!(ed.paste_at(&prj, 0, &other, &other.to_text()), p(200.0, 200.0));
    // Pasted, it lies there: on that page again at the pointer.
    other.wires[0].b = p(100.0, 120.0);
    ed.paste(&mut prj, c, &other, &other_text);
    assert_eq!(ed.paste_at(&prj, c, &other, &other_text), p(200.0, 200.0));
    assert_eq!(ed.paste_at(&prj, b, &other, &other_text), p(100.0, 100.0));
}

#[test]
fn paste_after_undo_goes_to_the_coordinates_again() {
    let mut prj = Project::default();
    let b = ops::add_page(&mut prj, PageKind::Schematic, 1);
    prj.pages[0].wires.push(Wire { id: 500, a: p(100.0, 100.0), b: p(100.0, 140.0), ..Default::default() });
    prj.fix_next_id();
    let mut ed = Editor::default();
    let clip = ops::copy(&prj.pages[0], &BTreeSet::from([500]));
    let text = clip.to_text();
    ed.copied(clip.clone(), text.clone(), prj.pages[0].id);
    ed.hover = Some(p(200.0, 200.0));
    let before = prj.clone();
    ed.paste(&mut prj, b, &clip, &text);
    assert_eq!(ed.paste_at(&prj, b, &clip, &text), p(200.0, 200.0));
    // Undo restores the project as it was: the page holds no copy of the clip any more.
    prj = before;
    assert_eq!(ed.paste_at(&prj, b, &clip, &text), p(100.0, 100.0));
    let ids = ed.paste(&mut prj, b, &clip, &text);
    assert!(prj.pages[b].wires.iter().any(|w| ids.contains(&w.id) && w.a == p(100.0, 100.0)));
    // Deleted by hand: the same.
    ops::delete(&mut prj.pages[b], &ids);
    assert_eq!(ed.paste_at(&prj, b, &clip, &text), p(100.0, 100.0));
}

#[test]
fn the_page_copied_from_is_forgotten_with_its_project() {
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 500, a: p(100.0, 100.0), b: p(100.0, 140.0), ..Default::default() });
    prj.fix_next_id();
    let mut ed = Editor::default();
    let clip = ops::copy(&prj.pages[0], &BTreeSet::from([500]));
    let text = clip.to_text();
    ed.copied(clip.clone(), text.clone(), prj.pages[0].id);
    ed.hover = Some(p(200.0, 200.0));
    assert_eq!(ed.paste_at(&prj, 0, &clip, &text), p(200.0, 200.0));
    // Another project, its first page with the same id.
    let other = Project::default();
    assert_eq!(other.pages[0].id, prj.pages[0].id);
    ed.project_replaced();
    assert_eq!(ed.paste_at(&other, 0, &clip, &text), p(100.0, 100.0));
}

#[test]
fn a_symbol_whose_graphic_leaves_the_drawing_area_is_pasted_at_the_pointer() {
    let mut prj = Project::default();
    let b = ops::add_page(&mut prj, PageKind::Schematic, 1);
    let area = openecraft_core::frame::of_page(&prj, b).area();
    let graphic = prj.symbol("coil").expect("coil").bounds;
    assert!(graphic.max.x > 1.0);
    let ed = Editor { hover: Some(p(200.0, 200.0)), ..Default::default() };
    let place = |prj: &mut Project, x: f32| {
        prj.pages[0].symbols = vec![coil(500, p(x, area.min.y + 100.0), "-K1")];
        ops::copy(&prj.pages[0], &BTreeSet::from([500]))
    };
    // Its insertion point lies in the drawing area, its graphic beyond the border.
    let over = place(&mut prj, area.max.x - graphic.max.x / 2.0);
    assert_eq!(ed.paste_at(&prj, b, &over, &over.to_text()), p(200.0, 200.0));
    let inside = place(&mut prj, area.max.x - graphic.max.x - 1.0);
    assert_eq!(ed.paste_at(&prj, b, &inside, &inside.to_text()), inside.bounds().min);
}

#[test]
fn ctrl_c_and_ctrl_v_paste_on_another_page_at_the_coordinates() {
    let ctx = egui::Context::default();
    let mut prj = Project::default();
    let b = ops::add_page(&mut prj, PageKind::Schematic, 1);
    let (a, z) = (p(100.0, 100.0), p(100.0, 140.0));
    prj.pages[0].wires.push(Wire { id: 500, a, b: z, ..Default::default() });
    prj.fix_next_id();
    let mut ed = Editor { selection: BTreeSet::from([500]), ..Default::default() };
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Copy]);
    let text = ed.clip_text.clone();
    assert!(!text.is_empty());
    frame(&mut ed, &ctx, &mut prj, b, vec![Event::Paste(format!("{text}\r\n"))]);
    assert_eq!(prj.pages[b].wires.iter().map(|w| (w.a, w.b)).collect::<Vec<_>>(), [(a, z)]);
    // Once more on that page: not on top of the first copy.
    frame(&mut ed, &ctx, &mut prj, b, vec![Event::Paste(text)]);
    assert_eq!(prj.pages[b].wires.len(), 2);
    assert_ne!((prj.pages[b].wires[1].a, prj.pages[b].wires[1].b), (a, z));
}

/// #850: Ctrl + C and Ctrl + V copy a device with all its parts, in the project and into
/// another project that lacks the parts.
#[test]
fn ctrl_c_and_ctrl_v_keep_the_parts_of_a_device() {
    let ctx = egui::Context::default();
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 500, sym: "coil".into(), tag: "-K1".into(), pos: p(100.0, 100.0), ..Default::default() });
    prj.parts.extend(["X.1", "X.2"].map(|n| Part { number: n.into(), ..Default::default() }));
    let parts = vec![PartRef { number: "X.1".into(), count: 1, total: false, ..Default::default() }, PartRef { number: "X.2".into(), count: 2, total: false, ..Default::default() }];
    prj.devices.insert("-K1".into(), DeviceData { parts: parts.clone(), ..Default::default() });
    prj.fix_next_id();
    let mut ed = Editor { selection: BTreeSet::from([500]), ..Default::default() };
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Copy]);
    let text = ed.clip_text.clone();
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Paste(text.clone())]);
    assert_eq!(prj.devices.get("-K2").map(|d| PartRef::materials(&d.parts)), Some(PartRef::materials(&parts)));
    assert_eq!(PartRef::materials(&prj.devices["-K1"].parts), PartRef::materials(&parts));
    let mut other = Project::default();
    frame(&mut Editor::default(), &ctx, &mut other, 0, vec![Event::Paste(text)]);
    assert_eq!(other.devices.get("-K1").map(|d| PartRef::materials(&d.parts)), Some(PartRef::materials(&parts)));
    assert_eq!(other.parts.iter().map(|p| p.number.as_str()).collect::<Vec<_>>(), ["X.1", "X.2"]);
}

/// Review of #863: a contact copied without its coil becomes a device of its own with no
/// parts; the bill of materials does not count the contactor again.
#[test]
fn a_contact_copied_without_its_coil_brings_no_parts() {
    let ctx = egui::Context::default();
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 500, sym: "coil".into(), tag: "-K1".into(), pos: p(100.0, 100.0), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 501, sym: "no".into(), tag: "-K1".into(), pos: p(200.0, 100.0), ..Default::default() });
    let parts = vec![PartRef { number: "X.1".into(), count: 1, total: false, ..Default::default() }];
    prj.devices.insert("-K1".into(), DeviceData { parts: parts.clone(), ..Default::default() });
    prj.fix_next_id();
    let mut ed = Editor { selection: BTreeSet::from([501]), ..Default::default() };
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Copy]);
    let text = ed.clip_text.clone();
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Paste(text)]);
    let copy = prj.pages[0].symbols.iter().find(|s| ed.selection.contains(&s.id)).unwrap().tag.clone();
    assert_ne!(copy, "-K1");
    assert!(prj.devices.get(&copy).is_none_or(|d| d.parts.is_empty()));
    assert_eq!(PartRef::materials(&prj.devices["-K1"].parts), PartRef::materials(&parts));
}

/// Review of #863: Ctrl + X and Ctrl + V in one project move the items: the device keeps
/// its tag and parts and the wires their cable, with no second cable or device.
#[test]
fn ctrl_x_and_ctrl_v_move_a_device_and_the_wires_of_a_cable() {
    let ctx = egui::Context::default();
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 500, sym: "coil".into(), tag: "-K1".into(), pos: p(100.0, 100.0), ..Default::default() });
    let parts = vec![PartRef { number: "X.1".into(), count: 1, total: false, ..Default::default() }];
    prj.devices.insert("-K1".into(), DeviceData { parts: parts.clone(), ..Default::default() });
    prj.cables.push(Cable { id: 400, tag: "-W1".into(), part: "C.1".into(), length: 5.0, ..Default::default() });
    let mut w = Wire { id: 501, a: p(200.0, 100.0), b: p(200.0, 140.0), ..Default::default() };
    w.set_cable("-W1");
    prj.pages[0].wires.push(w);
    prj.fix_next_id();
    let mut ed = Editor { selection: BTreeSet::from([500, 501]), ..Default::default() };
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Cut]);
    assert!(prj.pages[0].symbols.is_empty());
    let text = ed.clip_text.clone();
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Paste(text)]);
    assert_eq!(prj.pages[0].symbols.iter().map(|s| s.tag.as_str()).collect::<Vec<_>>(), ["-K1"]);
    assert_eq!(prj.devices.keys().map(String::as_str).collect::<Vec<_>>(), ["-K1"]);
    assert_eq!(PartRef::materials(&prj.devices["-K1"].parts), PartRef::materials(&parts));
    assert_eq!(prj.cables.iter().map(|c| c.tag.as_str()).collect::<Vec<_>>(), ["-W1"]);
    assert_eq!(prj.pages[0].wires.iter().map(|w| w.cable.as_str()).collect::<Vec<_>>(), ["-W1"]);
}

/// Review of #863: a coil cut and pasted while its contacts stay placed is moved: it keeps
/// its tag, and no second device with the parts of the contactor appears.
#[test]
fn ctrl_x_and_ctrl_v_move_a_coil_whose_contacts_stay() {
    let ctx = egui::Context::default();
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 500, sym: "coil".into(), tag: "-K1".into(), pos: p(100.0, 100.0), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 501, sym: "no".into(), tag: "-K1".into(), pos: p(200.0, 100.0), ..Default::default() });
    let parts = vec![PartRef { number: "X.1".into(), count: 1, total: false, ..Default::default() }];
    prj.devices.insert("-K1".into(), DeviceData { parts: parts.clone(), ..Default::default() });
    prj.fix_next_id();
    let mut ed = Editor { selection: BTreeSet::from([500]), ..Default::default() };
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Cut]);
    let text = ed.clip_text.clone();
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Paste(text)]);
    assert_eq!(prj.pages[0].symbols.iter().map(|s| s.tag.as_str()).collect::<Vec<_>>(), ["-K1", "-K1"]);
    assert_eq!(prj.devices.keys().map(String::as_str).collect::<Vec<_>>(), ["-K1"]);
    assert_eq!(PartRef::materials(&prj.devices["-K1"].parts), PartRef::materials(&parts));
}

/// A main function cut beside an auxiliary one of its device comes back as the main function of the same device, though
/// the edit of the cut made the other one the main function meanwhile.
#[test]
fn ctrl_x_and_ctrl_v_move_a_main_function_beside_an_auxiliary_one() {
    let ctx = egui::Context::default();
    let mut prj = Project::default();
    let coil = |id: u64, x: f32, auxiliary: bool| SymbolInst { id, sym: "coil".into(), tag: "-K1".into(), pos: p(x, 100.0), auxiliary, ..Default::default() };
    prj.pages[0].symbols.extend([coil(500, 100.0, false), coil(501, 200.0, true)]);
    prj.devices.insert("-K1".into(), DeviceData { parts: vec![PartRef { number: "X.1".into(), count: 1, total: false, ..Default::default() }], ..Default::default() });
    prj.fix_next_id();
    let before = prj.clone();
    let mut ed = Editor { selection: BTreeSet::from([500]), ..Default::default() };
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Cut]);
    openecraft_core::placements::changes(&prj, &before).apply(&mut prj, &before);
    assert!(!prj.pages[0].symbols[0].auxiliary);
    let text = ed.clip_text.clone();
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Paste(text.clone())]);
    let roles = |prj: &Project| prj.pages[0].symbols.iter().map(|s| (s.tag.clone(), s.auxiliary)).collect::<Vec<_>>();
    assert_eq!(roles(&prj), [("-K1".to_string(), true), ("-K1".to_string(), false)]);
    // Pasted again it is a copy.
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Paste(text)]);
    assert_eq!(roles(&prj)[2], ("-K2".to_string(), false));
}

/// Review of #429: a symbol being placed snaps from its connection points (they land on
/// the grid and on the snap lines of wire ends); object snaps do not move its origin.
#[test]
fn object_snaps_leave_the_pin_snap_of_a_symbol_being_placed() {
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 1, a: p(10.3, 20.7), b: p(50.3, 20.7), ..Default::default() });
    let mut ed = Editor::default();
    let near_midpoint = p(30.0, 21.0);
    let by_pins = ed.snap_pointer(&prj, 0, 1, near_midpoint, Some(("coil", true)));
    ed.snap_kinds = SnapKinds::default().toggled(SnapKind::Midpoint).toggled(SnapKind::Endpoint).toggled(SnapKind::Intersection);
    for placing in [Some(("coil", true)), Some(("coil", false)), Some(("no", true))] {
        let off = { let mut plain = Editor::default(); plain.snap_pointer(&prj, 0, 1, near_midpoint, placing) };
        assert_eq!(ed.snap_pointer(&prj, 0, 1, near_midpoint, placing), off, "{placing:?}");
        assert_eq!(ed.snap_found, None, "no snap marker while placing");
    }
    assert_eq!(ed.snap_pointer(&prj, 0, 1, near_midpoint, Some(("coil", true))), by_pins);
    assert_ne!(by_pins, p(30.3, 20.7), "the origin is not pulled onto the midpoint");
    // Without a symbol the snap still applies.
    assert_eq!(ed.snap_pointer(&prj, 0, 1, near_midpoint, None), p(30.3, 20.7));
}

/// Review of #429: an edit that is not committed yet keeps the analysis (the pointer is
/// down or a field has the focus); hits still find the items where they are now.
#[test]
fn hits_follow_an_edit_not_committed_yet() {
    let ctx = egui::Context::default();
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 1, a: p(10.0, 10.0), b: p(50.0, 10.0), ..Default::default() });
    let idx = Index::build(&prj);
    let an = Analysis::build(&prj);
    let mut ed = Editor::default();
    let run = |ed: &mut Editor, prj: &mut Project, events: Vec<Event>| {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(prj), 0, &idx, &an);
        });
        out.textures_delta.clear();
    };
    run(&mut ed, &mut prj, vec![]);
    assert_eq!(ed.hit(&prj, 0, p(30.0, 10.0)), Some(1));
    // The pointer goes down; meanwhile the wire moves (as a field of the properties
    // would move it) without a new analysis.
    run(&mut ed, &mut prj, vec![Event::PointerMoved(pos2(1190.0, 790.0)), button(pos2(1190.0, 790.0), true)]);
    prj.pages[0].wires[0].a = p(10.0, 80.0);
    prj.pages[0].wires[0].b = p(50.0, 80.0);
    run(&mut ed, &mut prj, vec![]);
    assert_eq!(ed.hit(&prj, 0, p(30.0, 80.0)), Some(1), "found where it is now");
    assert_eq!(ed.hit(&prj, 0, p(30.0, 10.0)), None, "not where it was");
}

#[test]
fn a_running_simulation_colours_the_wires_and_draws_the_conducting_paths() {
    use openecraft_core::simulation::{live, Circuit, Run};
    let mut prj = openecraft_core::sample::example("self_holding_relay").unwrap();
    let page = prj.pages.iter().position(|p| p.kind == PageKind::Schematic).unwrap();
    let idx = Index::build(&prj);
    let an = Analysis::build(&prj);
    let run = Run::new(Circuit::build(&prj, &an.netlist));
    let state = live::page(&run, &prj, &an.netlist, page);
    assert!(!state.paths.is_empty(), "the stop button conducts at rest");
    let (mut ed, ctx) = (Editor::default(), egui::Context::default());
    let color = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
    let lines = |ed: &mut Editor, prj: &mut Project, c: [u8; 3], wide: bool| {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(prj), page, &idx, &an);
        });
        out.textures_delta.clear();
        let width = render::WIRE_W * ed.zoom * 1.5;
        out.shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == color(c) && (stroke.width > width) == wide)).count()
    };
    assert_eq!(lines(&mut ed, &mut prj, live::LIVE, false), 0);
    ed.selection = prj.pages[page].wires.iter().map(|w| w.id).collect();
    ed.live = Some(state.clone());
    assert!(lines(&mut ed, &mut prj, live::LIVE, false) > 0, "live wires, also the selected ones");
    assert!(lines(&mut ed, &mut prj, live::RETURN, false) > 0);
    assert_eq!(lines(&mut ed, &mut prj, live::LIVE, true), state.paths.iter().filter(|p| p.2 == Ink::Color(live::LIVE)).count());
}

#[test]
fn a_second_page_gets_the_settings_and_takes_over_the_tool() {
    let mut main = Editor { show_grid: false, grid: 2.0, autoroute: true, active_layer: "EPLAN100".into(), ..Default::default() };
    main.zoom = 7.0;
    main.selection.insert(5);
    main.clip_text = "copied".into();
    let mut second = main.for_second_page();
    assert_eq!((second.show_grid, second.grid, second.autoroute), (false, 2.0, true));
    assert_eq!(second.active_layer, "EPLAN100");
    assert_eq!(second.clip_text, "copied", "copy on one page, paste on the other");
    assert!(second.selection.is_empty() && second.fit_pending, "a view and a selection of its own");

    // The wire tool chosen on the page goes along when the second page is clicked.
    main.set_tool(Tool::Wire);
    main.place_tag = Some("-K1".into());
    second.selection.insert(9);
    second.linked.insert(3);
    second.zoom = 1.5;
    main.hand_over(&mut second);
    assert_eq!(second.tool, Tool::Wire);
    assert_eq!(second.place_tag.as_deref(), Some("-K1"));
    assert!(second.selection.is_empty(), "a tool other than selecting starts without a selection");
    assert!(second.linked.is_empty(), "the page worked in shows its own selection");
    assert_eq!(second.zoom, 1.5, "the view stays");
    assert_eq!(main.tool, Tool::Select);
    assert_eq!(main.place_tag, None);
    assert_eq!(main.zoom, 7.0);

    // Selecting: the selection of the page clicked stays.
    second.set_tool(Tool::Select);
    second.selection.insert(9);
    second.hand_over(&mut main);
    assert_eq!(second.selection, BTreeSet::from([9]));

    // Picking the base point and the coordinate window go along like the tool.
    main.coords.picking_base = true;
    main.coords.open_entry();
    main.hand_over(&mut second);
    assert!(second.coords.picking_base && second.coords.entry.is_some());
    assert!(!main.coords.picking_base && main.coords.entry.is_none());
}

#[test]
fn the_arrow_keys_step_by_the_increment() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(coil(8, p(104.0, 140.0), "-K2"));
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor { autoconnect: false, ..Default::default() };
    ready(&mut ed, &ctx, &mut prj);
    ed.selection = BTreeSet::from([8]);
    ed.coords.increment = Some(0.5);
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::ArrowRight)]);
    assert_eq!(prj.pages[0].symbols[0].pos, p(104.5, 140.0));
    ed.coords.increment = None;
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::ArrowLeft)]);
    assert_eq!(prj.pages[0].symbols[0].pos, p(100.5, 140.0), "the grid size without an increment");
}

#[test]
fn a_base_point_picked_while_placing_snaps_to_the_point_not_to_the_symbol() {
    let mut prj = Project::default();
    // A wire end off the grid: the pointer snaps onto it, a symbol to place by its pins.
    prj.pages[0].wires.push(Wire { id: 500, a: p(101.0, 99.0), b: p(101.0, 140.0), ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Place("coil"));
    ed.coords.picking_base = true;
    click(&mut ed, &ctx, &mut prj, 0, p(101.0, 99.0));
    assert_eq!(ed.coords.base_on(prj.pages[0].id), Some(p(101.0, 99.0)));
    assert!(prj.pages[0].symbols.is_empty(), "nothing placed");
}

#[test]
fn cancel_step_cancels_picking_then_the_shape_then_nothing() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Wire);
    click(&mut ed, &ctx, &mut prj, 0, p(40.0, 40.0));
    ed.coords.picking_base = true;
    assert!(ed.cancel_step() && !ed.coords.picking_base);
    assert!(ed.busy(), "the wire stays started");
    assert!(ed.cancel_step() && !ed.busy(), "the wire is dropped");
    assert_eq!(ed.tool, Tool::Wire, "the tool stays");
    assert!(!ed.cancel_step(), "nothing left: the window closes");
}

#[test]
fn another_tool_or_cancel_ends_picking_the_base_point() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.coords.picking_base = true;
    ed.set_tool(Tool::Line);
    assert!(!ed.coords.picking_base);
    // The new tool gets the first click.
    click(&mut ed, &ctx, &mut prj, 0, p(40.0, 40.0));
    assert!(ed.busy() && ed.coords.base.is_none());
    ed.coords.picking_base = true;
    ed.cancel();
    assert!(!ed.coords.picking_base && !ed.busy());
}

#[test]
fn a_picked_base_point_belongs_to_its_page_and_no_tool_sees_the_click() {
    let mut prj = Project::default();
    ops::add_page(&mut prj, PageKind::Schematic, 1);
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Line);
    ed.coords.picking_base = true;
    click(&mut ed, &ctx, &mut prj, 0, p(40.0, 40.0));
    let (first, second) = (prj.pages[0].id, prj.pages[1].id);
    assert_eq!(ed.coords.base_on(first), Some(p(40.0, 40.0)));
    assert_eq!(ed.coords.base_on(second), None, "the origin on the other pages");
    assert!(!ed.coords.picking_base);
    // The line tool did not take the click as its start point.
    click(&mut ed, &ctx, &mut prj, 0, p(80.0, 40.0));
    assert!(prj.pages[0].graphics().shapes().is_empty());
    // A typed base point is one too, measured from the base point shown before.
    ed.coords.picking_base = true;
    ed.typed = ed.coords.parse(first, "10 0", None);
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    assert_eq!(ed.coords.base_on(first), Some(p(50.0, 40.0)));
    assert!(prj.pages[0].graphics().shapes().is_empty());
    // Select tool: the click is no click for the application (simulation, review).
    ed.set_tool(Tool::Select);
    ed.coords.picking_base = true;
    let at = ed.w2s(SCREEN, p(60.0, 60.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(at)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(at, true)]);
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![button(at, false)]);
    assert_eq!(out.clicked, None);
    assert_eq!(ed.coords.base_on(first), Some(p(60.0, 60.0)));
}

#[test]
fn enter_on_the_empty_coordinate_field_ends_the_polyline() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Polyline);
    for q in [p(40.0, 40.0), p(80.0, 40.0), p(80.0, 80.0)] {
        click(&mut ed, &ctx, &mut prj, 0, q);
    }
    ed.coords.finish = true;
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    assert!(!ed.coords.finish);
    assert_eq!(prj.pages[0].graphics().shapes().len(), 1);
}

#[test]
fn a_new_project_forgets_the_base_point() {
    let mut ed = Editor::default();
    ed.coords.set_base(1, p(40.0, 40.0));
    ed.coords.picking_base = true;
    ed.coords.open_entry();
    ed.coords.increment = Some(1.0);
    ed.project_replaced();
    assert_eq!((ed.coords.base, ed.coords.picking_base, ed.coords.entry.is_none()), (None, false, true));
    assert_eq!(ed.coords.increment, Some(1.0), "the user's setting stays");
}

#[test]
fn symbols_of_the_devices_selected_elsewhere_are_drawn_highlighted() {
    let ctx = egui::Context::default();
    let mut prj = demo_project();
    let page = prj.pages.iter().position(|p| !p.symbols.is_empty()).unwrap();
    let id = prj.pages[page].symbols[0].id;
    let mut ed = Editor::default();
    ed.linked.insert(id);
    frame(&mut ed, &ctx, &mut prj, page, Vec::new());
    assert!(ed.linked.contains(&id) && ed.selection.is_empty(), "drawn without selecting it");
}

#[test]
fn drawn_items_are_hit_framed_and_found_in_a_clip_through_the_graphics_accessors() {
    let mut prj = Project::default();
    let pg = &mut prj.pages[0];
    pg.graphics_mut().shapes_mut().push(Shape { id: 1, kind: ShapeKind::Rect, a: p(10., 10.), b: p(30., 20.), ..Default::default() });
    pg.graphics_mut().dimensions_mut().push(Dimension { id: 2, a: p(10., 60.), b: p(50., 60.), ..Default::default() });
    pg.graphics_mut().images_mut().push(ImageItem { id: 3, a: p(100., 100.), b: p(140., 130.), ..Default::default() });
    pg.texts.push(TextItem { id: 4, pos: p(200., 200.), text: "A".into(), ..Default::default() });
    pg.symbols.push(coil(5, p(250., 100.), "-K1"));
    let ed = Editor { zoom: 8., ..Default::default() };
    let line = graphics::dim_geom(&prj.pages[0].graphics().dimensions()[0]).line;
    for (at, id, what) in [(p(10., 15.), 1, "shape outline"), ((line.0 + line.1) * 0.5, 2, "dimension line"), (p(120., 115.), 3, "image"), (p(250., 100.), 5, "symbol")] {
        assert_eq!(ed.hit(&prj, 0, at), Some(id), "hover hit: {what}");
        assert_eq!(ed.hit_for_action(&prj, 0, at), Some(id), "action hit: {what}");
    }
    let symbols = prj.symbol_table();
    let page = &prj.pages[0];
    assert_eq!(ready_bounds(&symbols, page, 1), Some(R::from_points(p(10., 10.), p(30., 20.))), "frame of the shape");
    let dim = ready_bounds(&symbols, page, 2).expect("frame of the dimension");
    for q in [p(10., 60.), p(50., 60.), line.0, line.1] {
        assert!(dim.expand(0.001).contains(q), "the frame of the dimension holds its ends and its line");
    }
    assert_eq!(ready_bounds(&symbols, page, 3), Some(R::from_points(p(100., 100.), p(140., 130.))), "frame of the image");
    for id in [4, 5] {
        assert!(ready_bounds(&symbols, page, id).is_some(), "item {id} is framed");
        assert_eq!(ready_bounds(&symbols, page, id), ops::item_bounds(&symbols, page, id), "item {id} is framed as ops frames it");
    }
    assert_eq!(ready_bounds(&symbols, page, 99), None, "no item, no frame");
    let drawn = ops::copy(page, &BTreeSet::from([1, 3]));
    assert!(holds_copy(page, &drawn) && holds_drawn_copy(page, &drawn), "a clip of drawn items on the page holds a drawn copy");
    let text = ops::copy(page, &BTreeSet::from([4]));
    assert!(holds_copy(page, &text), "the text is on the page");
    assert!(!holds_drawn_copy(page, &text), "a clip without drawn items holds no drawn copy");
}

// While the drawn fields of a page are loaded (always, until a later part of PR 7 can keep
// them on disk), `ready_bounds` is `ops::item_bounds`; its branch for fields that are not
// loaded cannot be reached by a test yet, as `graphics_ready` never returns none. The hit
// test is covered for that state through `hit_with`.

/// Each kind of item known today, framed as ops frames it (a new kind is not seen here).
#[test]
fn ready_bounds_frames_each_kind_of_item_of_today_as_ops_does() {
    let mut prj = Project::default();
    let pg = &mut prj.pages[0];
    pg.symbols.push(coil(1, p(250., 100.), "-K1"));
    pg.wires.push(Wire { id: 2, a: p(10., 150.), b: p(60., 150.), ..Default::default() });
    pg.texts.push(TextItem { id: 3, pos: p(200., 200.), text: "A".into(), ..Default::default() });
    pg.junctions.push(Junction { id: 4, pos: p(30., 150.), ..Default::default() });
    pg.conn_defs.push(ConnDef { id: 5, pos: p(50., 150.), ..Default::default() });
    pg.structure_boxes.push(StructureBox { id: 6, a: p(300., 10.), b: p(380., 60.), ..Default::default() });
    pg.cable_defs.push(CableDef { id: 7, a: p(100., 180.), b: p(140., 180.), ..Default::default() });
    pg.graphics_mut().shapes_mut().push(Shape { id: 8, kind: ShapeKind::Rect, a: p(10., 10.), b: p(30., 20.), ..Default::default() });
    pg.graphics_mut().dimensions_mut().push(Dimension { id: 9, a: p(10., 60.), b: p(50., 60.), ..Default::default() });
    pg.graphics_mut().images_mut().push(ImageItem { id: 10, a: p(100., 100.), b: p(140., 130.), ..Default::default() });
    pg.regions.push(openecraft_core::model::region::Region { id: 11, polygon: vec![p(400., 10.), p(480., 10.), p(440., 70.)], ..Default::default() });
    let symbols = prj.symbol_table();
    let page = &prj.pages[0];
    let ids = ops::all_ids(page);
    assert_eq!(ids.iter().copied().collect::<BTreeSet<_>>(), (1..=11).collect(), "the page holds an item of every kind ops knows");
    for id in ids {
        let bounds = ops::item_bounds(&symbols, page, id);
        assert!(bounds.is_some(), "ops frames item {id}");
        assert_eq!(ready_bounds(&symbols, page, id), bounds, "item {id} is framed as ops frames it");
    }
}

#[test]
fn ready_bounds_frames_an_id_shared_by_a_shape_and_a_connection_definition_as_ops_does() {
    let mut prj = Project::default();
    let pg = &mut prj.pages[0];
    pg.graphics_mut().shapes_mut().push(Shape { id: 5, kind: ShapeKind::Rect, a: p(10., 10.), b: p(30., 20.), ..Default::default() });
    pg.conn_defs.push(ConnDef { id: 5, pos: p(200., 150.), ..Default::default() });
    let symbols = prj.symbol_table();
    let page = &prj.pages[0];
    assert_eq!(ready_bounds(&symbols, page, 5), ops::item_bounds(&symbols, page, 5));
    assert_eq!(ready_bounds(&symbols, page, 5), Some(R::from_points(p(10., 10.), p(30., 20.))), "the shape is framed, as before Verify renumbers");
}

#[test]
fn without_the_drawn_fields_the_hit_test_skips_drawn_items_and_finds_the_others() {
    let mut prj = Project::default();
    let pg = &mut prj.pages[0];
    pg.graphics_mut().shapes_mut().push(Shape { id: 1, kind: ShapeKind::Rect, a: p(10., 10.), b: p(30., 20.), ..Default::default() });
    pg.graphics_mut().images_mut().push(ImageItem { id: 3, a: p(100., 100.), b: p(140., 130.), ..Default::default() });
    pg.symbols.push(coil(5, p(250., 100.), "-K1"));
    let ed = Editor { zoom: 8., ..Default::default() };
    let drawn = Some(prj.pages[0].graphics());
    for (at, id) in [(p(10., 15.), 1), (p(120., 115.), 3)] {
        assert_eq!(ed.hit_with(&prj, 0, at, drawn), Some(id), "item {id} with the drawn fields");
        assert_eq!(ed.hit_with(&prj, 0, at, None), None, "item {id} without the drawn fields");
    }
    assert_eq!(ed.hit_with(&prj, 0, p(250., 100.), None), Some(5), "a symbol is hit without the drawn fields");
}

#[test]
fn leaving_the_page_ends_the_wire_begun_and_the_selection() {
    let mut ed = Editor { tool: Tool::Wire, wire_start: Some(p(10., 10.)), pts: vec![p(20., 20.)], ..Default::default() };
    ed.selection.insert(7);
    assert!(ed.busy());
    ed.leave_page();
    assert!(!ed.busy() && ed.selection.is_empty());
    assert_eq!(ed.tool, Tool::Wire, "the tool stays chosen");
}

#[test]
fn the_region_tool_draws_an_outline_of_any_shape_and_selects_it() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Region);
    assert!(ed.hint().contains("region"), "{}", ed.hint());
    // An L of six corners; clicking the first corner again closes the outline without a seventh.
    for q in [p(40.0, 40.0), p(120.0, 40.0), p(120.0, 80.0), p(80.0, 80.0), p(80.0, 120.0), p(40.0, 120.0), p(40.0, 40.0)] {
        click(&mut ed, &ctx, &mut prj, 0, q);
    }
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    let r = &prj.pages[0].regions[0];
    assert_eq!(r.polygon.len(), 6);
    assert_eq!(ed.selection, BTreeSet::from([r.id]));
    assert!(out.open_properties);
    // Two corners are no region: nothing is added and the reason is told.
    for q in [p(200.0, 40.0), p(240.0, 40.0)] {
        click(&mut ed, &ctx, &mut prj, 0, q);
    }
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    assert_eq!(prj.pages[0].regions.len(), 1);
    assert_eq!(out.message, Some(openecraft_core::model::region::Fault::TooFewCorners.message()));
}

#[test]
fn a_region_is_picked_at_its_outline_and_reshaped_by_its_corners() {
    use openecraft_core::model::region::Region;
    let mut prj = Project::default();
    prj.pages[0].regions.push(Region { id: 8, polygon: vec![p(40.0, 40.0), p(120.0, 40.0), p(120.0, 100.0), p(40.0, 100.0)], ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    // Inside, away from the outline, a click picks nothing; on the outline the region.
    click(&mut ed, &ctx, &mut prj, 0, p(80.0, 70.0));
    assert!(ed.selection.is_empty(), "{:?}", ed.selection);
    click(&mut ed, &ctx, &mut prj, 0, p(80.0, 40.0));
    assert_eq!(ed.selection, BTreeSet::from([8]));
    // Its corner grip moves that corner only.
    drag(&mut ed, &ctx, &mut prj, 0, p(120.0, 100.0), p(140.0, 120.0));
    assert_eq!(prj.pages[0].regions[0].polygon, vec![p(40.0, 40.0), p(120.0, 40.0), p(140.0, 120.0), p(40.0, 100.0)]);
}

/// Regions review: the region drawn last stayed selected while the next one was drawn, and
/// Backspace there deleted it.
#[test]
fn keys_pressed_while_a_region_is_drawn_leave_the_one_before_alone() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Region);
    for q in [p(40.0, 40.0), p(120.0, 40.0), p(120.0, 120.0)] {
        click(&mut ed, &ctx, &mut prj, 0, q);
    }
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    assert_eq!(ed.selection.len(), 1);
    click(&mut ed, &ctx, &mut prj, 0, p(200.0, 40.0));
    assert!(ed.selection.is_empty(), "{:?}", ed.selection);
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Backspace)]);
    assert_eq!(prj.pages[0].regions.len(), 1);
}

/// Regions review: an outline whose closing edge crosses it was dropped with all its corners.
#[test]
fn a_refused_region_keeps_its_corners_to_be_continued() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Region);
    // The edge back from the last corner to the first crosses the one at x = 120.
    for q in [p(40.0, 40.0), p(120.0, 40.0), p(120.0, 120.0), p(200.0, 140.0)] {
        click(&mut ed, &ctx, &mut prj, 0, q);
    }
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    assert!(prj.pages[0].regions.is_empty());
    assert_eq!(out.message, Some(openecraft_core::model::region::Fault::Crosses.message()));
    // Led around below it the outline is a region.
    for q in [p(200.0, 160.0), p(40.0, 160.0)] {
        click(&mut ed, &ctx, &mut prj, 0, q);
    }
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    assert_eq!(prj.pages[0].regions[0].polygon.len(), 6);
    assert!(!ed.busy());
}

#[test]
fn the_status_line_names_the_region_under_the_pointer() {
    use openecraft_core::model::region::Region;
    let mut prj = Project::default();
    prj.pages[0].regions.push(Region { id: 8, name: "Field".into(), polygon: vec![p(40.0, 40.0), p(120.0, 40.0), p(120.0, 100.0), p(40.0, 100.0)], ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    let at = ed.w2s(SCREEN, p(80.0, 40.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(at)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(at)]);
    assert!(ed.status.ends_with("Region Field"), "{}", ed.status);
}

#[test]
fn the_status_line_names_a_further_placement_with_the_number_of_its_terminal() {
    use openecraft_core::model::SymbolInst;
    let mut prj = Project::default();
    let symbol = |id: u64, x: f32| SymbolInst { id, sym: "term".into(), tag: "-X1".into(), pos: p(x, 60.0), ..Default::default() };
    prj.pages[0].symbols = vec![SymbolInst { label: "47".into(), ..symbol(8, 60.0) }, SymbolInst { function: 8, ..symbol(9, 120.0) }];
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    for x in [60.0, 120.0] {
        let at = ed.w2s(SCREEN, p(x, 60.0));
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(at)]);
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(at)]);
        assert!(ed.status.contains("-X1") && ed.status.ends_with(" 47"), "{}", ed.status);
    }
}

#[test]
fn leaving_the_page_hides_the_keyboard_cursor_so_the_next_toggle_shows_it() {
    let mut ed = Editor::default();
    ed.key_cursor.toggle();
    ed.key_cursor.at = Some((1, p(10., 10.)));
    ed.leave_page();
    assert!(!ed.key_cursor.active(), "the command is not drawn as on over the next page");
    assert_eq!(ed.key_cursor.on(1), None, "coming back does not bring the old point");
    ed.key_cursor.toggle();
    assert!(ed.key_cursor.active(), "one toggle shows it on the next page");
}

fn shift_key(key: Key) -> Event {
    Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::SHIFT }
}

/// The keyboard cursor of page 0 put at `q`.
fn cursor_at(ed: &mut Editor, prj: &Project, q: P) {
    ed.key_cursor.at = Some((prj.pages[0].id, q));
}

#[test]
fn arrows_without_a_selection_show_and_move_the_keyboard_cursor_by_the_increment() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    let page = prj.pages[0].id;
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::ArrowRight)]);
    let first = ed.key_cursor.on(page).expect("the first arrow shows the cursor");
    assert_eq!(first, first.snap(ed.grid), "on the steps of the grid");
    assert_eq!(ed.hover, Some(first), "the status bar follows the cursor");
    ed.coords.increment = Some(1.0);
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::ArrowRight)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::ArrowDown)]);
    assert_eq!(ed.key_cursor.on(page), Some(first + p(1.0, 1.0)));
    assert!(prj.pages[0].symbols.is_empty() && prj.pages[0].wires.is_empty());
}

#[test]
fn arrows_move_the_selection_until_the_keyboard_cursor_is_shown() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(coil(7, p(100.0, 100.0), "-K1"));
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.selection = BTreeSet::from([7]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::ArrowLeft)]);
    assert_eq!(prj.pages[0].symbols[0].pos, p(96.0, 100.0), "the selection moves");
    assert!(ed.key_cursor.at.is_none());
    cursor_at(&mut ed, &prj, p(40.0, 40.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::ArrowLeft)]);
    assert_eq!(prj.pages[0].symbols[0].pos, p(96.0, 100.0), "the cursor takes the arrows");
    assert_eq!(ed.key_cursor.on(prj.pages[0].id), Some(p(36.0, 40.0)));
}

#[test]
fn shift_and_an_arrow_jump_to_the_next_point() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(coil(7, p(100.0, 100.0), "-K1"));
    prj.pages[0].wires.push(Wire { id: 8, a: p(40.0, 60.0), b: p(40.0, 160.0), ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    let page = prj.pages[0].id;
    cursor_at(&mut ed, &prj, p(20.0, 100.0));
    frame_with(&mut ed, &ctx, &mut prj, 0, vec![shift_key(Key::ArrowRight)], Modifiers::SHIFT);
    assert_eq!(ed.key_cursor.on(page), Some(p(100.0, 100.0)), "the insertion point of the coil");
    frame_with(&mut ed, &ctx, &mut prj, 0, vec![shift_key(Key::ArrowLeft)], Modifiers::SHIFT);
    let left = ed.key_cursor.on(page).unwrap();
    assert!(left.x == 40.0 && (left.y == 60.0 || left.y == 160.0), "a wire end: {left:?}");
    frame_with(&mut ed, &ctx, &mut prj, 0, vec![shift_key(Key::ArrowLeft)], Modifiers::SHIFT);
    assert_eq!(ed.key_cursor.on(page), Some(left), "nothing further left: it stays");
}

#[test]
fn enter_at_the_keyboard_cursor_draws_a_polygon_from_the_keyboard_alone() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Polygon);
    cursor_at(&mut ed, &prj, p(40.0, 40.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    for k in [Key::ArrowRight, Key::ArrowDown] {
        for _ in 0..5 {
            frame(&mut ed, &ctx, &mut prj, 0, vec![key(k)]);
        }
        frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    }
    assert!(prj.pages[0].graphics().shapes().is_empty(), "still drawn");
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    let s = &prj.pages[0].graphics().shapes()[0];
    assert_eq!((s.kind, s.pts.clone()), (ShapeKind::Polygon, vec![p(40.0, 40.0), p(60.0, 40.0), p(60.0, 60.0)]), "Enter again on the last point ends it");
}

#[test]
fn enter_at_the_keyboard_cursor_places_a_symbol_and_selects() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Place("coil"));
    cursor_at(&mut ed, &prj, p(80.0, 80.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    assert_eq!(prj.pages[0].symbols.len(), 1);
    assert_eq!(prj.pages[0].symbols[0].pos, p(80.0, 80.0));
    let id = prj.pages[0].symbols[0].id;
    ed.set_tool(Tool::Select);
    ed.selection.clear();
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    assert_eq!(ed.selection, BTreeSet::from([id]), "Enter selects what is at the cursor");
}

#[test]
fn moving_the_mouse_gives_the_page_back_to_the_pointer() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(pos2(500.0, 400.0))]);
    cursor_at(&mut ed, &prj, p(40.0, 40.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    assert!(ed.key_cursor.at.is_some(), "a pointer that stays leaves the cursor");
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(pos2(520.0, 410.0))]);
    assert!(ed.key_cursor.at.is_none());
    assert_eq!(ed.hover, Some(ed.s2w(SCREEN, pos2(520.0, 410.0))));
}

#[test]
fn keys_of_the_keyboard_cursor_stay_with_a_text_field() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    let (idx, an) = (Index::build(&prj), Analysis::build(&prj));
    let mut text = String::new();
    for events in [vec![], vec![key(Key::ArrowRight), shift_key(Key::ArrowRight), key(Key::Enter)]] {
        let input = RawInput { screen_rect: Some(SCREEN), events, ..Default::default() };
        let _ = ctx.run_ui(input, |ui| {
            let r = ui.text_edit_singleline(&mut text);
            r.request_focus();
            ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(&mut prj), 0, &idx, &an);
        });
    }
    assert!(ed.key_cursor.at.is_none() && ed.typed.is_none());
}

/// Review of #848: a field drawn before the page gives up the keys in the frame of its Enter.
#[test]
fn enter_that_ends_a_field_drawn_before_the_page_does_not_click_at_the_cursor() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Place("coil"));
    cursor_at(&mut ed, &prj, p(80.0, 80.0));
    let (idx, an) = (Index::build(&prj), Analysis::build(&prj));
    let mut text = String::new();
    let mut typing = Vec::new();
    for (n, events) in [vec![], vec![], vec![key(Key::Enter)], vec![]].into_iter().enumerate() {
        let input = RawInput { screen_rect: Some(SCREEN), events, ..Default::default() };
        let _ = ctx.run_ui(input, |ui| {
            let r = ui.text_edit_singleline(&mut text);
            if n == 0 {
                r.request_focus();
            }
            typing.push(ui.ctx().egui_wants_keyboard_input());
            ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(&mut prj), 0, &idx, &an);
        });
    }
    assert!(typing[0] && !typing[typing.len() - 1], "the field had the keys and gave them up: {typing:?}");
    assert!(prj.pages[0].symbols.is_empty() && ed.typed.is_none());
    // The next Enter is for the page.
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    assert_eq!(prj.pages[0].symbols.len(), 1);
}

#[test]
fn a_jump_key_pressed_while_dragging_does_not_take_the_items_along() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(coil(7, p(100.0, 100.0), "-K1"));
    prj.pages[0].symbols.push(coil(8, p(200.0, 100.0), "-K2"));
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor { autoconnect: false, ..Default::default() };
    ready(&mut ed, &ctx, &mut prj);
    let (a, b) = (ed.w2s(SCREEN, p(100.0, 100.0)), ed.w2s(SCREEN, p(120.0, 100.0)));
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(a)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(a, true)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(b)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(b)]);
    let dragged = prj.pages[0].symbols[0].pos;
    assert_ne!(dragged, p(100.0, 100.0));
    frame_with(&mut ed, &ctx, &mut prj, 0, vec![shift_key(Key::ArrowRight)], Modifiers::SHIFT);
    assert!(ed.key_cursor.at.is_none());
    assert_eq!(prj.pages[0].symbols[0].pos, dragged);
}

#[test]
fn the_shape_of_the_mouse_pointer_stays_outside_the_page() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor { full_crosshair: true, ..Default::default() };
    ready(&mut ed, &ctx, &mut prj);
    cursor_at(&mut ed, &prj, p(80.0, 80.0));
    let (idx, an) = (Index::build(&prj), Analysis::build(&prj));
    let input = RawInput { screen_rect: Some(SCREEN), ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| {
        ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(&mut prj), 0, &idx, &an);
    });
    out.textures_delta.clear();
    assert!(ed.key_cursor.at.is_some());
    assert_eq!(out.platform_output.cursor_icon, egui::CursorIcon::Default, "not hidden over the panes");
}

#[test]
fn enter_on_the_last_point_sets_the_base_point_while_it_is_picked() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Wire);
    cursor_at(&mut ed, &prj, p(40.0, 40.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    assert!(ed.wire_start.is_some());
    ed.coords.picking_base = true;
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    assert_eq!(ed.coords.base_on(prj.pages[0].id), Some(p(40.0, 40.0)));
    assert!(ed.wire_start.is_some() && !ed.coords.picking_base, "the wire goes on");
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    assert!(ed.wire_start.is_none(), "Enter on its last point ends it");
}

#[test]
fn enter_with_the_select_tool_is_a_click_for_the_application() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor { read_only: true, ..Default::default() };
    ready(&mut ed, &ctx, &mut prj);
    cursor_at(&mut ed, &prj, p(80.0, 80.0));
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    assert_eq!(out.clicked, Some(p(80.0, 80.0)), "it operates a device of the simulation");
}

#[test]
fn enter_at_the_keyboard_cursor_draws_and_ends_a_region() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Region);
    let mut out = CanvasOutput::default();
    for q in [p(40.0, 40.0), p(80.0, 40.0), p(80.0, 80.0), p(80.0, 80.0)] {
        cursor_at(&mut ed, &prj, q);
        out = frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    }
    assert_eq!(prj.pages[0].regions[0].polygon, vec![p(40.0, 40.0), p(80.0, 40.0), p(80.0, 80.0)]);
    assert!(out.open_properties);
}

#[test]
fn the_spline_tool_draws_a_curve_through_the_clicked_points() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Spline);
    let pts = [p(40.0, 40.0), p(60.0, 60.0), p(80.0, 40.0), p(100.0, 60.0)];
    for q in pts {
        click(&mut ed, &ctx, &mut prj, 0, q);
    }
    assert!(prj.pages[0].graphics().shapes().is_empty(), "open ended until it is finished");
    let enter = Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::default() };
    frame(&mut ed, &ctx, &mut prj, 0, vec![enter]);
    let s = &prj.pages[0].graphics().shapes()[0];
    assert_eq!((s.kind, s.spline, s.pts.as_slice()), (ShapeKind::Polyline, true, pts.as_slice()));
    assert_eq!(ed.tool, Tool::Spline, "the tool stays for the next spline");
}

/// Review of #849: with the keyboard cursor (#848) Enter on the last point ended every other
/// drawing but the spline.
#[test]
fn enter_at_the_keyboard_cursor_draws_and_ends_a_spline() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Spline);
    for q in [p(40.0, 40.0), p(80.0, 40.0), p(80.0, 80.0), p(80.0, 80.0)] {
        cursor_at(&mut ed, &prj, q);
        frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    }
    let s = &prj.pages[0].graphics().shapes()[0];
    assert_eq!((s.kind, s.spline, s.pts.clone()), (ShapeKind::Polyline, true, vec![p(40.0, 40.0), p(80.0, 40.0), p(80.0, 80.0)]));
    assert!(!ed.busy());
}

/// Review of #849: a filled spline was cut into triangles from a point every half
/// millimetre, at any zoom and in every frame.
#[test]
fn a_filled_spline_takes_the_points_its_zoom_needs() {
    // A star of 20 points, so that the area is not convex.
    let star: Vec<P> = (0..20)
        .map(|i| {
            let (r, t) = (if i % 2 == 0 { 40.0 } else { 30.0 }, i as f32 * std::f32::consts::TAU / 20.0);
            p(60.0 + r * t.cos(), 60.0 + r * t.sin())
        })
        .collect();
    let pieces = openecraft_core::geom::catmull_rom(&star, true);
    let vertices = |zoom: f32| {
        let ctx = egui::Context::default();
        let mut n = 0usize;
        let input = RawInput { screen_rect: Some(SCREEN), ..Default::default() };
        ctx.run_ui(input, |ui| {
            let pal = Palette::new(false);
            let painter = ui.painter().clone();
            let mut d = EguiDraw { painter: &painter, origin: Pos2::ZERO, zoom, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
            d.curve(&pieces, true, 0.0, Ink::Line, true);
            let layer = ui.layer_id();
            let shapes: Vec<EShape> = ui.ctx().graphics(|g| g.get(layer).map(|l| l.all_entries().map(|c| c.shape.clone()).collect()).unwrap_or_default());
            n = shapes.iter().map(|s| if let EShape::Mesh(m) = s { m.vertices.len() } else { 0 }).sum();
        })
        .drop_without_applying_deltas();
        n
    };
    let every_half = openecraft_core::geom::cubic_points(&pieces).len();
    let (near, far) = (vertices(40.0), vertices(1.0));
    assert!(far >= 40 && far * 2 < every_half, "{far} of {every_half}");
    assert!(near > far, "finer when zoomed in: {near} {far}");
}

/// A source whose loads wait for the front end (the browser), with a rectangle on every page.
#[derive(Default)]
struct Deferred {
    loads: std::sync::atomic::AtomicUsize,
}

impl openecraft_core::model::page_graphics::GraphicsSource for Deferred {
    fn load(&self, _page: u64, hash: &str) -> Result<(openecraft_core::model::page_graphics::Drawing, String), String> {
        self.loads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let shapes = vec![Shape { id: 1, kind: ShapeKind::Rect, a: p(10., 10.), b: p(30., 20.), ..Default::default() }];
        Ok((openecraft_core::model::page_graphics::Drawing { shapes, ..Default::default() }, hash.to_string()))
    }

    fn deferred(&self) -> bool {
        true
    }
}

/// Plan 3.27 PR 12: the hover hit and the snap of a frame index a page whose drawing loads
/// without it and never load it; once loaded between frames, its items are hit.
#[test]
fn the_hover_of_a_page_whose_drawing_loads_loads_nothing() {
    use openecraft_core::model::page_graphics;
    let source = std::sync::Arc::new(Deferred::default());
    let mut prj = Project::default();
    prj.pages[0].put_on_disk(source.clone(), "h".into(), page_graphics::Summary::default());
    let mut ed = Editor { zoom: 8., ..Default::default() };
    for analysis in [None, Some(1)] {
        ed.index_analysis = analysis;
        assert_eq!(ed.hit(&prj, 0, p(10., 15.)), None, "not hit while it loads");
        assert_eq!(source.loads.load(std::sync::atomic::Ordering::SeqCst), 0, "the frame loads nothing");
    }
    assert!(page_graphics::loads_requested());
    assert_eq!(page_graphics::load_requested(), 1);
    assert_eq!(ed.hit(&prj, 0, p(10., 15.)), Some(1), "hit in the next frame");
    assert_eq!(source.loads.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn leaving_the_page_forgets_the_key_point_held() {
    let mut ed = Editor { tool: Tool::Wire, ..Default::default() };
    let found = Snap { point: p(10., 10.), kind: SnapKind::Endpoint };
    assert_eq!(crate::env::held_key_point(Some(found), &mut ed.snap_held, 1.0, 3.0), Some(found));
    ed.snap_found = Some(found);
    ed.leave_page();
    assert_eq!((ed.snap_found, ed.snap_held), (None, None));
    assert_eq!(crate::env::held_key_point(ed.snap_found, &mut ed.snap_held, 1.5, 3.0), None, "no marker of the page before");
}

#[test]
fn the_handle_size_of_the_user_sets_how_near_the_grips_take_the_pointer() {
    use openecraft_core::settings::{with_levels, Levels, HANDLE_SIZE};
    let mut prj = Project::default();
    prj.pages[0].graphics_mut().dimensions_mut().push(Dimension { id: 2, a: p(10., 60.), b: p(50., 60.), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 1, a: p(10., 20.), b: p(50., 20.), ..Default::default() });
    let mut ed = Editor { zoom: 1., ..Default::default() };
    // 8 px beside the grip and the wire end: beyond the default 5 px, within 9 px of 15 px grips.
    let (at_grip, at_end) = (p(2., 60.), p(2., 20.));
    ed.selection.insert(2);
    assert_eq!(ed.grip_hit(&prj, 0, at_grip), None);
    ed.selection = [1].into_iter().collect();
    assert_eq!(ed.wire_end_hit(&prj, 0, at_end), None);
    let large = Levels { user: [(HANDLE_SIZE.to_string(), "15".to_string())].into_iter().collect(), ..Default::default() };
    with_levels(large, || {
        assert_eq!(ed.wire_end_hit(&prj, 0, at_end).map(|(id, a, _)| (id, a)), Some((1, true)));
        ed.selection = [2].into_iter().collect();
        assert_eq!(ed.grip_hit(&prj, 0, at_grip), Some((2, Grip::Point(0))));
    });
}

#[test]
fn the_key_point_radius_of_the_user_sets_how_near_the_pointer_snaps() {
    use openecraft_core::settings::{with_levels, Levels, KEY_POINT_RADIUS};
    let mut prj = Project::default();
    prj.pages[0].wires.push(Wire { id: 1, a: p(10.3, 20.7), b: p(50.3, 20.7), ..Default::default() });
    let mut ed = Editor { snap_kinds: SnapKinds::default().toggled(SnapKind::Endpoint), ..Default::default() };
    // 20 px left of the end of the wire: beyond the default 10 px, within 30 px.
    let w = p(10.3 - 20.0 / ed.zoom, 20.7);
    ed.snap_pointer(&prj, 0, 1, w, None);
    assert_eq!(ed.snap_found, None);
    let levels = Levels { user: [(KEY_POINT_RADIUS.to_string(), "30".to_string())].into(), ..Default::default() };
    with_levels(levels, || assert_eq!(ed.snap_pointer(&prj, 0, 1, w, None), p(10.3, 20.7)));
    assert_eq!(ed.snap_found.map(|s| s.kind), Some(SnapKind::Endpoint));
}

#[test]
fn the_colours_of_the_user_paint_the_selection_the_highlight_and_new_objects() {
    use openecraft_core::settings::{with_levels, Levels, HIGHLIGHT_COLOR, NEW_OBJECT_COLOR, SELECTION_COLOR};
    let theme = Palette::new(false);
    let user = [(SELECTION_COLOR, "#00ff00"), (HIGHLIGHT_COLOR, "#0000ff"), (NEW_OBJECT_COLOR, "#ff0000")];
    let levels = Levels { user: user.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(), ..Default::default() };
    with_levels(levels, || {
        for dark in [false, true] {
            let pal = Palette::new(dark);
            assert_eq!(pal.ink(Ink::Selected), Color32::from_rgb(0, 255, 0));
            assert_eq!(pal.ink(Ink::Highlight), Color32::from_rgb(0, 0, 255));
            assert_eq!(pal.ink(Ink::Ghost), Color32::from_rgba_unmultiplied(255, 0, 0, theme.ghost.a()));
        }
    });
    assert_eq!(Palette::new(false).selected, theme.selected, "without a colour of the user: the theme's");
}

#[test]
fn delete_key_takes_everything_on_a_page_and_the_frame_after_draws_it() {
    // #1123 (and #1015): the key deletes in the middle of a frame, and the app draws with the
    // analysis of before until it has analysed the change: every frame here keeps that one.
    for (name, original) in [("demo", demo_project())] {
        let (idx, an) = (Index::build(&original), Analysis::build(&original));
        for page in (0..original.pages.len()).filter(|&pg| original.pages[pg].is_editable() && !ops::all_ids(&original.pages[pg]).is_empty()) {
            let mut prj = original.clone();
            let ctx = egui::Context::default();
            let mut ed = Editor::default();
            let run = |ed: &mut Editor, prj: &mut Project, events: Vec<Event>| {
                let input = RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))), events, ..Default::default() };
                ctx.run_ui(input, |ui| _ = ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(prj), page, &idx, &an)).drop_without_applying_deltas();
            };
            run(&mut ed, &mut prj, vec![]);
            run(&mut ed, &mut prj, vec![]);
            ed.selection = ops::all_ids(&prj.pages[page]).into_iter().collect();
            run(&mut ed, &mut prj, vec![key(Key::Delete)]);
            assert!(ed.selection.is_empty(), "{name} page {page}");
            assert!(prj.pages[page].symbols.is_empty() && prj.pages[page].wires.is_empty(), "{name} page {page}: deleted");
            run(&mut ed, &mut prj, vec![]);
        }
    }
}

/// One frame of the editor on `page`: the paint callbacks among its shapes.
fn gpu_frame(ctx: &egui::Context, ed: &mut Editor, prj: &mut Project, page: usize) -> usize {
    let (idx, an) = (Index::build(prj), Analysis::build(prj));
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), ..Default::default() };
    let mut output = ctx.run_ui(input, |ui| {
        ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(prj), page, &idx, &an);
    });
    output.textures_delta.clear();
    output.shapes.iter().filter(|s| matches!(s.shape, EShape::Callback(_))).count()
}

#[test]
fn pages_are_drawn_by_the_graphics_card_only_when_asked_and_while_it_works() {
    let mut prj = demo_project();
    let ctx = egui::Context::default();
    let mut ed = Editor { zoom: 2.0, offset: Vec2::ZERO, fit_pending: false, ..Default::default() };
    assert_eq!(gpu_frame(&ctx, &mut ed, &mut prj, 0), 0, "the painter without the graphics card");
    assert!(ed.scene_stats.is_none());
    ed.gpu_pages = true;
    assert!(gpu_frame(&ctx, &mut ed, &mut prj, 0) > 0);
    let first = ed.scene_stats.expect("stats of the scene");
    assert!(first.bytes > 0 && first.draw_calls > 0 && first.texts.texts > 0, "{first:?}");
    // A pan sends no geometry and lays out no text again.
    ed.offset = vec2(37.5, -12.25);
    gpu_frame(&ctx, &mut ed, &mut prj, 0);
    let pan = ed.scene_stats.expect("stats of the scene");
    assert_eq!((pan.bytes, pan.draw_calls), (0, first.draw_calls));
    assert_eq!(pan.texts, Default::default());
    // After a GL error the page is the painter's again.
    ed.page_gpu.fail();
    assert_eq!(gpu_frame(&ctx, &mut ed, &mut prj, 0), 0);
    assert!(ed.scene_stats.is_none());
}

#[test]
fn the_frame_the_card_cannot_draw_is_the_painters() {
    let mut k = Kept::new(kept_page());
    let painter = k.frame(false);
    // A page that has to be sent, and the card has no room for it.
    k.scene.ed.selection.insert(20);
    k.scene.ed.page_gpu.refuse_next();
    k.frame(true);
    assert!(k.scene.ed.gpu_failed() && k.scene.ed.scene_stats.is_none() && k.scene.ed.scenes.is_empty());
    k.scene.ed.page_gpu = Default::default();
    k.scene.ed.selection.clear();
    k.scene.ed.page_gpu.refuse_next();
    assert!(k.frame(true) == painter, "the same frame has the page");
    // It stays the painter's, without a frame asked for again and again.
    assert!(k.frame(true) == painter && k.scene.ed.gpu_failed());
}

#[test]
fn a_page_shown_before_is_kept_and_drawn_as_the_project_is_now() {
    let mut k = Kept::new(kept_page());
    assert!(k.shows("another page", |k| k.page = 1));
    assert!(!k.shows("back to the page", |k| k.page = 0));
    // An edit of the page while another is shown.
    k.page = 1;
    k.frame(true);
    k.edit(|prj| prj.pages[0].symbols[1].pos = p(150., 110.));
    k.frame(true);
    assert!(k.shows("the page edited meanwhile", |k| k.page = 0));
    // Its light picture, and another size of its texts.
    k.page = 1;
    k.frame(true);
    k.page = 0;
    assert!(!k.shows("the light canvas at another zoom", |k| {
        k.page = 0;
        k.dark = false;
        k.each(|ed| ed.zoom = 3.0);
    }));
}

#[test]
fn the_pages_kept_are_limited_by_their_bytes() {
    let prj = demo_project();
    let pages = prj.pages.len();
    let mut k = Kept::new(prj);
    let show = |k: &mut Kept, page| {
        k.page = page;
        k.frame(true);
        k.scene.ed.scene_stats.expect("drawn from the scene")
    };
    let all: Vec<_> = (0..pages).map(|i| show(&mut k, i)).collect();
    assert!(all.iter().all(|s| s.page_bytes > 0));
    assert_eq!(all.last().unwrap().kept_pages, pages - 1, "the demo fits");
    assert!(!show(&mut k, 0).recorded, "the first page again");
    // Room for the two shown last, not for a third.
    let (a, b, c) = (show(&mut k, 1).page_bytes, show(&mut k, 2).page_bytes, show(&mut k, 3).page_bytes);
    assert!(a > 1 && c > 0);
    k.scene.ed.kept_bytes = b + c + a / 2;
    let now = show(&mut k, 4);
    assert_eq!((now.kept_pages, now.kept_bytes), (2, b + c));
    assert!(!show(&mut k, 3).recorded && show(&mut k, 1).recorded, "the oldest went first");
    // The page shown stays, however large.
    k.scene.ed.kept_bytes = 0;
    assert_eq!(show(&mut k, 1).kept_pages, 0);
    assert!(!show(&mut k, 1).recorded);
}

#[test]
fn every_editor_draws_with_the_graphics_card_or_none_does() {
    let mut k = Kept::new(kept_page());
    let ed = &mut k.scene.ed;
    let mut second = ed.for_second_page();
    assert!(second.gpu_pages && second.page_gpu.same(&ed.page_gpu));
    second.page_gpu.fail();
    assert!(ed.gpu_failed());
    // The setting turned off: nothing is kept.
    ed.use_graphics_card(None);
    assert!(!ed.gpu_pages && ed.scenes.is_empty());
    second.share_graphics_card(ed);
    assert!(!second.gpu_pages);
}

#[test]
fn cross_references_lead_to_the_same_pages_after_a_pan_with_the_scene() {
    let mut prj = demo_project();
    let links = |gpu: bool, prj: &mut Project, page: usize| {
        let mut ed = Editor { zoom: 2.0, offset: vec2(-15.0, 8.0), fit_pending: false, gpu_pages: gpu, ..Default::default() };
        let ctx = egui::Context::default();
        gpu_frame(&ctx, &mut ed, prj, page);
        ed.offset += vec2(40.0, 25.0);
        gpu_frame(&ctx, &mut ed, prj, page);
        ed.page_links.clone()
    };
    let page = (0..prj.pages.len()).find(|&i| !links(false, &mut prj, i).is_empty()).expect("a page with cross references");
    let painter = links(false, &mut prj, page);
    assert_eq!(links(true, &mut prj, page), painter);
}

// ------------------------------------------------------------ the scene kept between frames

/// A page editor with its window and the textures of all its frames.
struct Window {
    ctx: egui::Context,
    ed: Editor,
    textures: crate::raster::Textures,
    time: f64,
}

impl Window {
    /// The window after its next frame, drawn by `draw`. The rasteriser runs no paint callbacks: the
    /// triangles of the shader's twin take the place of the first.
    fn frame(&mut self, dark: bool, events: Vec<Event>, draw: impl FnOnce(&mut Editor, &mut egui::Ui)) -> crate::raster::Picture {
        self.ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
        self.time += 1.0;
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0))), events, time: Some(self.time), ..Default::default() };
        let mut twin = None;
        let (ed, mut draw) = (&mut self.ed, Some(draw));
        let mut out = self.ctx.run_ui(input, |ui| {
            let Some(draw) = draw.take() else { return };
            draw(ed, ui);
            let pal = Palette::new(dark);
            let view = crate::scene2d::View::of(ui.painter(), ed.screen.min + ed.offset, ed.zoom, &pal);
            twin = ed.scenes.last().map(|k| k.scene.expand(&view));
        });
        for s in out.shapes.iter_mut().filter(|s| matches!(s.shape, EShape::Callback(_))) {
            s.shape = twin.take().map_or(EShape::Noop, EShape::mesh);
        }
        self.textures.set(&out.textures_delta);
        let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        let mut pic = crate::raster::Picture::new(1000, 700, [0, 0, 0, 255]);
        pic.paint(&prims, &self.textures, out.pixels_per_point);
        self.textures.free(&mut out.textures_delta);
        pic
    }
}

/// The page worked in, in two windows: drawn from the scene kept between frames, and by the painter.
struct Kept {
    prj: Project,
    idx: Index,
    an: Analysis,
    /// What `Session::shown_state` gives.
    state: (u64, u64),
    page: usize,
    dark: bool,
    pointer: Option<P>,
    lang: openecraft_i18n::Lang,
    settings: openecraft_core::settings::Levels,
    scene: Window,
    painter: Window,
}

impl Kept {
    /// The page shown until its scene is kept.
    fn new(prj: Project) -> Kept {
        let window = |gpu_pages| {
            let ctx = egui::Context::default();
            openecraft_ui::fonts::install(&ctx, &[]);
            let ed = Editor { zoom: 2.0, offset: vec2(20.0, 10.0), fit_pending: false, gpu_pages, ..Default::default() };
            Window { ctx, ed, textures: Default::default(), time: 0.0 }
        };
        let (idx, an) = (Index::build(&prj), openecraft_analysis::builtin_analysis(&prj));
        let mut k = Kept { prj, idx, an, state: (1, 1), page: 0, dark: true, pointer: None, lang: openecraft_i18n::Lang::En, settings: Default::default(), scene: window(true), painter: window(false) };
        // The first frames know the frame of the page and fill the font atlas.
        for _ in 0..3 {
            k.frame(true);
            k.each(|ed| (ed.zoom, ed.offset, ed.fit_pending) = (2.0, vec2(20.0, 10.0), false));
        }
        assert!(!k.recorded(), "the page is kept");
        k
    }

    /// Sets the same in both windows.
    fn each(&mut self, f: impl Fn(&mut Editor)) {
        f(&mut self.scene.ed);
        f(&mut self.painter.ed);
    }

    /// Changes the project as an edit of the session does, which analyses it afterwards.
    fn edit(&mut self, f: impl FnOnce(&mut Project)) {
        f(&mut self.prj);
        (self.idx, self.an) = (Index::build(&self.prj), openecraft_analysis::builtin_analysis(&self.prj));
        self.state = (self.state.0 + 1, self.state.1 + 1);
    }

    /// The window of the scene, or the painter's, after its next frame.
    fn frame(&mut self, scene: bool) -> crate::raster::Picture {
        let Kept { prj, idx, an, state, page, dark, pointer, lang, settings, .. } = self;
        let w = if scene { &mut self.scene } else { &mut self.painter };
        let events = pointer.map(|q| Event::PointerMoved(w.ed.w2s(w.ed.screen, q))).into_iter().collect();
        openecraft_i18n::with_lang(*lang, || {
            openecraft_core::settings::with_levels(settings.clone(), || {
                w.frame(*dark, events, |ed, ui| {
                    ed.shown_state = Some(*state);
                    ed.ui(ui, &mut CopyOnWrite::with_copy(prj, None), *page, idx, an);
                })
            })
        })
    }

    /// Whether the last frame recorded the page.
    fn recorded(&self) -> bool {
        self.scene.ed.scene_stats.expect("drawn from the scene").recorded
    }

    /// The next frame shows what the painter shows, with `f` done to it before, and something else than
    /// the frame before; gives whether the page was recorded. The frames after it, panned, record nothing.
    fn shows(&mut self, what: &str, f: impl FnOnce(&mut Kept)) -> bool {
        let same = |k: &mut Kept, what: &str| {
            let (scene, painter) = (k.frame(true), k.frame(false));
            crate::raster::compare_in(&crate::raster::pictures_dir(), "kept-scene", &painter, &scene).unwrap_or_else(|e| panic!("{what}: {e}"));
            scene
        };
        let before = same(self, "before");
        assert!(!self.recorded(), "{what}: kept before");
        f(self);
        let after = same(self, what);
        let recorded = self.recorded();
        assert!(before != after, "{what}: nothing to see");
        self.each(|ed| ed.offset += vec2(7.0, 3.0));
        same(self, "panned");
        let stats = self.scene.ed.scene_stats.expect("drawn from the scene");
        assert_eq!((stats.recorded, stats.bytes), (false, 0), "{what}: a pan records and sends nothing");
        recorded
    }
}

/// Two coils with two wires in a row between them, a symbol of the library, a cable, a contact of the first coil
/// on a second page, a line on a layer, a macro box and a text that shows a setting.
fn kept_page() -> Project {
    use openecraft_core::{symbols::Prim, symlib::UserSymbol};
    let mut prj = Project::default();
    prj.layers.push(openecraft_core::model::graphics::Layer { name: "Notes".into(), ..Default::default() });
    prj.symbols.push(UserSymbol { key: "user:box".into(), prims: vec![Prim::Line { a: p(0., 0.), b: p(20., 0.), dashed: Default::default(), color: None, width: 0.0 }], ..Default::default() });
    prj.cables.push(Cable { id: 90, tag: "-W1".into(), cores: "BN BU".into(), ..Default::default() });
    let top = |x: f32| prj.symbol("coil").unwrap().pin_world(0, p(x, 100.), 0, false);
    let (a, b) = (top(60.), top(140.));
    let pg = &mut prj.pages[0];
    pg.symbols.extend([coil(10, p(60., 100.), "-K1"), coil(11, p(140., 100.), "-K2"), SymbolInst { id: 12, sym: "user:box".into(), pos: p(180., 100.), ..Default::default() }]);
    let middle = p(100., a.y);
    pg.wires.extend([Wire { id: 20, a, b: middle, ..Default::default() }, Wire { id: 21, a: middle, b, ..Default::default() }]);
    pg.graphics_mut().shapes_mut().push(Shape { id: 30, kind: ShapeKind::Line, a: p(20., 150.), b: p(200., 170.), layer: "Notes".into(), width: 0.5, ..Default::default() });
    pg.texts.push(TextItem { id: 40, pos: p(200., 60.), text: "{page.type} {prop:project.warn_moved}".into(), size: 5.0, ..Default::default() });
    pg.macro_boxes.push(openecraft_core::model::macro_box::MacroBox { id: 50, name: "Starter".into(), items: vec![10, 11], ..Default::default() });
    let mut second = Page::new(2, "2", "", PageKind::Schematic);
    second.symbols.push(SymbolInst { id: 13, sym: "no".into(), pos: p(80., 100.), tag: "-K1".into(), ..Default::default() });
    prj.pages[0].id = 1;
    prj.pages.push(second);
    prj.fix_next_id();
    prj
}

/// Defines the cable of [`kept_page`] across both wires: the first takes its first core, the second shows
/// that of the connection once it is analysed.
fn define_cable(prj: &mut Project) {
    let y = prj.pages[0].wires[0].a.y;
    let def = |id, x| CableDef { id, a: p(x, y - 10.), b: p(x, y + 10.), cable: "-W1".into(), ..Default::default() };
    prj.pages[0].cable_defs.extend([def(60, 80.), def(61, 120.)]);
    assert_eq!(openecraft_core::cabledef::apply(prj, 0, 60), 1);
}

/// The wires of the page that show a core.
fn cores(k: &Kept) -> Vec<u64> {
    k.scene.ed.core_labels.iter().filter(|l| l.text == "BN").map(|l| l.wire).collect()
}

#[test]
fn a_kept_scene_draws_every_change_of_the_project() {
    let mut k = Kept::new(kept_page());
    assert!(k.shows("the core of a cable", |k| k.edit(define_cable)));
    assert_eq!(cores(&k), [20, 21]);
    assert!(k.shows("a symbol moved", |k| k.edit(|prj| prj.pages[0].symbols[1].pos = p(150., 110.))));
    let diagonal = openecraft_core::symbols::Prim::Line { a: p(0., 0.), b: p(20., 20.), dashed: Default::default(), color: None, width: 0.0 };
    assert!(k.shows("a symbol of the library", |k| k.edit(|prj| prj.symbols[0].prims = vec![diagonal])));
    assert!(k.shows("the colour of a layer", |k| k.edit(|prj| prj.layers[0].color = Some([200, 40, 40]))));
    assert!(k.shows("a hidden layer", |k| k.edit(|prj| prj.layers[0].visible = false)));
    assert!(k.shows("a contact on another page", |k| k.edit(|prj| prj.pages[1].symbols[0].pos = p(300., 100.))));
    assert!(k.shows("the title block", |k| k.edit(|prj| prj.info.name = "Another name of the project".into())));
    openecraft_core::revision::create(&mut k.prj, "A", "2026-12-24", "", "", false);
    k.edit(|_| {});
    k.frame(true);
    assert!(k.shows("a change since the revision", |k| k.edit(|prj| prj.pages[0].symbols[0].pos = p(60., 120.))));
    assert!(k.shows("no revision marks", |k| k.each(|ed| ed.show_revision_marks = false)));
    assert!(k.shows("another page", |k| k.page = 1));
}

#[test]
fn a_kept_scene_draws_every_change_of_what_is_shown() {
    use openecraft_core::simulation::live::Live;
    let mut k = Kept::new(kept_page());
    assert!(k.shows("a selected wire", |k| k.each(|ed| ed.selection = BTreeSet::from([20]))));
    assert!(k.shows("a selected symbol", |k| k.each(|ed| ed.selection = BTreeSet::from([11]))));
    assert!(k.shows("the selection given up", |k| k.each(|ed| ed.selection.clear())));
    assert!(k.shows("a linked device", |k| k.each(|ed| ed.linked = BTreeSet::from([10]))));
    assert!(k.shows("connection points", |k| k.each(|ed| ed.show_pins = true)));
    assert!(k.shows("no macro boxes", |k| k.each(|ed| ed.show_macro_boxes = false)));
    k.edit(|prj| prj.review.comments.push(openecraft_core::review::Comment { id: 70, rev: 1, page: 1, pos: p(250., 60.), text: "Check".into(), ..Default::default() }));
    k.each(|ed| ed.review_layer = false);
    k.frame(true);
    assert!(k.shows("the review layer", |k| k.each(|ed| ed.review_layer = true)));
    assert!(k.shows("a selected comment", |k| k.each(|ed| ed.review_selected = Some(openecraft_core::review::Hit::Comment(70)))));
    let live = |ink| Some(Live { wires: [(20, ink)].into(), ..Default::default() });
    assert!(k.shows("a simulation", |k| k.each(|ed| ed.live = live(Ink::Color([220, 0, 0])))));
    assert!(k.shows("the simulation goes on", |k| k.each(|ed| ed.live = live(Ink::Color([0, 0, 220])))));
    assert!(k.shows("the simulation over", |k| k.each(|ed| ed.live = None)));
    // Drawn over the scene or by its uniforms: nothing to record.
    assert!(!k.shows("the pointer over a symbol", |k| k.pointer = Some(p(60., 100.))));
    k.pointer = Some(p(300., 200.));
    assert!(!k.shows("the light canvas", |k| k.dark = false));
}

#[test]
fn a_kept_scene_draws_changes_that_leave_project_and_analysis_as_they_are() {
    use openecraft_core::{ext::Report, model::page_graphics, settings::{Levels, WARN_MOVED}, table::Table};
    let mut k = Kept::new(kept_page());
    // A drag shows the devices in the index before they are analysed.
    let mut moved = k.prj.clone();
    moved.pages[1].symbols.clear();
    assert!(k.shows("the device index", |k| (k.idx, k.state.1) = (Index::build(&moved), k.state.1 + 1)));
    assert!(k.shows("the language", |k| k.lang = openecraft_i18n::Lang::De));
    assert!(k.shows("a setting of this computer", |k| k.settings = Levels { user: [(WARN_MOVED.to_string(), "true".to_string())].into(), ..Default::default() }));

    // Reports are made and given after the analysis they belong to.
    let report = |text: &'static str| {
        let run = move |_: &Project, _: &Analysis| Ok(Table { headers: vec!["Message".into()], widths: vec![1.0], rows: vec![vec![text.into()]], targets: vec![None], ..Default::default() });
        Report { name: "messages".into(), title: "Messages".into(), keywords: Vec::new(), run: Arc::new(run), reads: None, areas: Vec::new(), stamp: None, key: None }
    };
    let mut prj = kept_page();
    prj.pages[0].kind = PageKind::Report(ReportId::new("messages"));
    let mut k = Kept::new(prj);
    assert!(k.shows("a report that is there now", |k| k.an.set_reports([report("No contact")])));
    assert!(k.shows("another table of the report", |k| k.an.set_reports([report("The coil has no contact")])));

    // The drawing of a page on disk is loaded between two frames.
    let mut prj = Project::default();
    prj.pages[0].put_on_disk(Arc::new(Deferred::default()), "h".into(), page_graphics::Summary::default());
    let mut k = Kept::new(prj);
    assert!(k.shows("the drawing loaded", |_| assert_eq!(page_graphics::load_requested(), 1)));
}

#[test]
fn a_kept_scene_draws_an_edit_before_and_after_it_is_analysed() {
    let mut k = Kept::new(kept_page());
    // The project alone: the analysis is built beside the window.
    assert!(k.shows("the project", |k| {
        define_cable(&mut k.prj);
        k.state.0 += 1;
    }));
    assert_eq!(cores(&k), [20]);
    // Then the analysis alone, which knows the core of the second wire.
    assert!(k.shows("the analysis", |k| k.an = openecraft_analysis::builtin_analysis(&k.prj)));
    assert_eq!(cores(&k), [20, 21]);
}

#[test]
fn a_scene_is_kept_only_while_its_state_is_known() {
    let mut k = Kept::new(kept_page());
    // The drag of a symbol writes the project: the frame shows it before the front end has a number for it.
    let frame = |k: &mut Kept, state, write: bool| {
        let Window { ctx, ed, .. } = &mut k.scene;
        let mut prj = CopyOnWrite::new(&k.prj);
        ctx.run_ui(RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 700.0))), ..Default::default() }, |ui| {
            if write {
                prj.write_page(0).pages[0].symbols[1].pos.x += 4.0;
            }
            ed.shown_state = state;
            ed.ui(ui, &mut prj, 0, &k.idx, &k.an);
        }).drop_without_applying_deltas();
        k.recorded()
    };
    let known = Some(k.state);
    assert!(!frame(&mut k, known, false));
    assert!(frame(&mut k, known, true), "written in the frame");
    assert!(frame(&mut k, known, false), "without the write again");
    assert!(!frame(&mut k, known, false));
    assert!(frame(&mut k, None, false) && frame(&mut k, None, false), "a front end that gives no state");
}

/// A page dragged on with the mouse in two windows, each with a session that runs as the app's does:
/// drawn from the scene, and by the painter.
struct Dragged {
    windows: [(Window, openecraft_session::session::Session, openecraft_session::session::HeldCopy); 2],
    plugins: openecraft_api::Plugins,
    /// The picture of the last frame.
    shown: crate::raster::Picture,
}

impl Dragged {
    fn new(prj: &Project) -> Dragged {
        let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
        let windows = [true, false].map(|gpu_pages| {
            let mut session = openecraft_session::session::Session::new(prj.clone(), None);
            session.wait_opened(&plugins);
            let ctx = egui::Context::default();
            openecraft_ui::fonts::install(&ctx, &[]);
            let ed = Editor { gpu_pages, ..Default::default() };
            (Window { ctx, ed, textures: Default::default(), time: 0.0 }, session, Default::default())
        });
        let mut d = Dragged { windows, plugins, shown: crate::raster::Picture::new(1, 1, [0; 4]) };
        for _ in 0..3 {
            d.windows.iter_mut().for_each(|(w, ..)| (w.ed.zoom, w.ed.offset, w.ed.fit_pending) = (2.0, vec2(20.0, 10.0), false));
            d.frame("the page", false, &[]);
        }
        d
    }

    /// The next frame of both windows with `events` (at places of the page) shows the same; whether it is
    /// another picture than the one before.
    fn frame(&mut self, what: &str, down: bool, events: &[(Option<P>, Event)]) -> bool {
        let [scene, painter] = [0, 1].map(|i| self.frame_of(i, 0, down, events));
        crate::raster::compare_in(&crate::raster::pictures_dir(), "dragged-scene", &painter, &scene).unwrap_or_else(|e| panic!("{what}: {e}"));
        std::mem::replace(&mut self.shown, scene) != self.shown
    }

    /// The next frame of one window, which shows the page `page_i`.
    fn frame_of(&mut self, window: usize, page_i: usize, down: bool, events: &[(Option<P>, Event)]) -> crate::raster::Picture {
        let (w, session, held) = &mut self.windows[window];
        let at = |q: P| w.ed.w2s(w.ed.screen, q);
        let events = events.iter().map(|(q, e)| match (q, e.clone()) {
            (Some(q), Event::PointerMoved(_)) => Event::PointerMoved(at(*q)),
            (Some(q), Event::PointerButton { button, pressed, modifiers, .. }) => Event::PointerButton { pos: at(*q), button, pressed, modifiers },
            (_, e) => e,
        });
        let events = events.collect();
        let idx = std::mem::take(&mut session.index);
        let picture = w.frame(true, events, |ed, ui| {
            let mut prj = CopyOnWrite::with_copy(&session.prj, held.take(&session.prj));
            ed.shown_state = Some(session.shown_state());
            ed.ui(ui, &mut prj, page_i, &idx, &session.analysis);
            let ops = prj.ops();
            let copy = prj.into_copy().filter(|_| ed.busy());
            session.apply_typed(ops).expect("the ops of a frame fit the project");
            held.keep(&session.prj, copy);
        });
        session.index = idx;
        session.commit(!down);
        session.refresh(&self.plugins, down);
        picture
    }

    fn button(at: P, pressed: bool) -> (Option<P>, Event) {
        (Some(at), Event::PointerButton { pos: Pos2::ZERO, button: PointerButton::Primary, pressed, modifiers: Default::default() })
    }

    fn moved(at: P) -> (Option<P>, Event) {
        (Some(at), Event::PointerMoved(Pos2::ZERO))
    }

    /// Where the selected objects are in the project of each window.
    fn places(&self) -> [Vec<Option<R>>; 2] {
        self.windows.each_ref().map(|(w, session, _)| w.ed.selection.iter().map(|id| ops::item_bounds(&session.prj.symbol_table(), &session.prj.pages[0], *id)).collect())
    }

    /// Presses at `from` and moves by `steps`, two frames each: the second shows what the session made of the first.
    /// Every selected object moves in every step.
    fn drag(&mut self, what: &str, from: P, steps: &[P]) {
        self.frame(what, false, &[Self::moved(from)]);
        self.frame(what, true, &[Self::button(from, true)]);
        for (i, step) in steps.iter().enumerate() {
            let before = self.places();
            assert!(self.frame(&format!("{what}, step {i}"), true, &[Self::moved(from + *step)]), "{what}, step {i}: nothing moved");
            let after = self.places();
            assert!(!after[0].is_empty() && after[0] == after[1], "{what}, step {i}: {after:?}");
            assert!(before[0].iter().zip(&after[0]).all(|(a, b)| b.is_some() && a != b), "{what}, step {i}: {before:?} {after:?}");
            self.frame(&format!("{what}, after step {i}"), true, &[]);
        }
    }

    /// Lets go at `at`, then takes the drag back.
    fn drop_and_undo(&mut self, what: &str, at: P) {
        self.frame(&format!("{what}, the drop"), false, &[Self::button(at, false)]);
        self.frame(&format!("{what}, after the drop"), false, &[]);
        self.windows.iter_mut().for_each(|(_, session, _)| {
            assert!(session.can_undo(), "{what}: no step");
            session.undo();
            session.refresh(&self.plugins, false);
        });
        assert!(self.frame(&format!("{what}, undo"), false, &[]), "{what}: undo shows nothing");
        self.frame(&format!("{what}, after undo"), false, &[]);
    }
}

/// [`kept_page`] with its cable, a contact of the first coil beside it, a wire crossed by an arc, one that joins the
/// others with a dot, and a colour set on a wire.
fn dragged_page() -> Project {
    let mut prj = kept_page();
    prj.wire_colors = true;
    prj.wire_settings.jump = openecraft_core::model::JumpStyle::Arc;
    let y = prj.pages[0].wires[0].a.y;
    let pg = &mut prj.pages[0];
    pg.symbols.push(SymbolInst { id: 14, sym: "no".into(), pos: p(80., 130.), tag: "-K1".into(), pins: vec!["13".into(), "14".into()], ..Default::default() });
    pg.wires.push(Wire { id: 22, a: p(90., y - 30.), b: p(90., y + 20.), color: "RD".into(), ..Default::default() });
    pg.wires.push(Wire { id: 23, a: p(110., y - 30.), b: p(110., y), ..Default::default() });
    define_cable(&mut prj);
    prj.fix_next_id();
    prj
}

#[test]
fn a_dragged_page_is_drawn_as_by_the_painter_in_every_step() {
    let prj = dragged_page();
    let y = prj.pages[0].wires[0].a.y;
    // Away, across the crossing wire and the cable, and back to where it was.
    let there_and_back = [p(4., 0.), p(12., 8.), p(32., 8.), p(32., 0.), p(0., -4.), p(0., 0.)];
    let away = &there_and_back[..4];
    let mut d = Dragged::new(&prj);
    for (what, from, select) in [
        ("a coil with its wires, contacts and macro box", p(60., 100.), vec![]),
        ("a contact", p(80., 130.), vec![]),
        ("both coils", p(60., 100.), vec![10, 11]),
        ("a coil with a wire and the cable", p(60., 100.), vec![10, 20, 60]),
        ("a cable definition", p(80., y - 7.), vec![60]),
        ("the crossing wire", p(90., y - 20.), vec![22]),
        ("everything", p(60., 100.), vec![10, 11, 12, 14, 20, 21, 22, 23, 30, 40, 60, 61]),
    ] {
        let select: BTreeSet<u64> = select.into_iter().collect();
        d.windows.iter_mut().for_each(|(w, ..)| w.ed.selection.clone_from(&select));
        d.drag(what, from, away);
        d.drop_and_undo(what, from + away[3]);
        d.windows.iter_mut().for_each(|(w, ..)| w.ed.selection.clone_from(&select));
        d.drag(what, from, &there_and_back);
        d.frame(&format!("{what}, dropped where it was"), false, &[Dragged::button(from, false)]);
        d.frame(&format!("{what}, after it"), false, &[]);
    }
}

#[test]
fn escape_in_a_drag_is_drawn_as_by_the_painter() {
    let mut d = Dragged::new(&dragged_page());
    let from = p(60., 100.);
    d.drag("a coil", from, &[p(8., 0.), p(8., 12.)]);
    let escape = Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    d.frame("escape", true, &[(None, escape)]);
    d.frame("after escape", true, &[Dragged::moved(from + p(20., 12.))]);
    d.drop_and_undo("a coil after escape", from + p(20., 12.));
}

/// [`dragged_page`] among so many items that a move is previewed, without its macro box, whose frame follows at the
/// drop.
fn crowded_page() -> Project {
    let mut prj = dragged_page();
    let from = prj.next_id;
    let pg = &mut prj.pages[0];
    pg.macro_boxes.clear();
    pg.texts.extend((0..preview::MANY as u64).map(|i| TextItem { id: from + i, pos: p(3000. + (i % 100) as f32 * 5., 5. + (i / 100) as f32 * 5.), text: "x".into(), ..Default::default() }));
    prj.fix_next_id();
    prj
}

impl Dragged {
    /// Whether the window of the scene shows the move without its page written, as the window of the painter, which
    /// writes it in every step, has it: the picture is compared by [`Dragged::frame`].
    fn previewed(&self, page: &std::sync::Weak<Page>) -> bool {
        let (w, session, _) = &self.windows[0];
        matches!(w.ed.drag, Drag::Move { preview: Some(_), .. }) && std::ptr::eq(page.as_ptr(), Arc::as_ptr(&session.prj.pages.as_arcs()[0]))
    }

    /// Lets go: the page previewed is the one moved in every step, taken back by one undo.
    fn drop_previewed(&mut self, what: &str, at: P, before: &Page) {
        self.frame(&format!("{what}, the drop"), false, &[Self::button(at, false)]);
        self.frame(&format!("{what}, after the drop"), false, &[]);
        let [previewed, stepped] = self.windows.each_ref().map(|(_, session, _)| &session.prj.pages[0]);
        assert!(previewed == stepped, "{what}: another page than by the steps");
        self.windows.iter_mut().for_each(|(_, session, _)| {
            if session.can_undo() {
                session.undo();
                session.refresh(&self.plugins, false);
            }
            assert!(session.prj.pages[0] == *before && !session.can_undo(), "{what}: one step");
        });
        self.frame(&format!("{what}, after undo"), false, &[]);
    }
}

#[test]
fn a_move_on_a_crowded_page_is_previewed_and_written_at_the_drop() {
    let prj = crowded_page();
    let y = prj.pages[0].wires[0].a.y;
    let mut d = Dragged::new(&prj);
    let steps = [p(4., 0.), p(12., 8.), p(32., 8.), p(40., 40.), p(32., 0.), p(0., -4.), p(0., 0.)];
    for (what, from, select) in [
        ("a coil with its wires and contacts", p(60., 100.), vec![]),
        ("a contact", p(80., 130.), vec![]),
        ("both coils", p(60., 100.), vec![10, 11]),
        ("a coil with a wire and the cable", p(60., 100.), vec![10, 20, 60]),
        ("a cable definition", p(80., y - 7.), vec![60]),
        ("the crossing wire", p(90., y - 20.), vec![22]),
        ("everything", p(60., 100.), vec![10, 11, 12, 14, 20, 21, 22, 23, 30, 40, 60, 61]),
    ] {
        for steps in [&steps[..5], &steps[..]] {
            d.windows.iter_mut().for_each(|(w, ..)| w.ed.selection = select.iter().copied().collect());
            let before = d.windows[0].1.prj.pages[0].clone();
            d.frame(what, false, &[Dragged::moved(from)]);
            d.frame(what, true, &[Dragged::button(from, true)]);
            let page = Arc::downgrade(&d.windows[0].1.prj.pages.as_arcs()[0]);
            for (i, step) in steps.iter().enumerate() {
                assert!(d.frame(&format!("{what}, step {i}"), true, &[Dragged::moved(from + *step)]), "{what}, step {i}: nothing moved");
                assert!(d.previewed(&page), "{what}, step {i}");
                d.frame(&format!("{what}, after step {i}"), true, &[]);
            }
            d.drop_previewed(what, from + steps[steps.len() - 1], &before);
        }
    }
}

#[test]
fn a_previewed_move_survives_escape_and_is_written_for_a_rotation() {
    let mut d = Dragged::new(&crowded_page());
    let from = p(60., 100.);
    let key = |key| (None, Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() });
    let right = |pressed| (Some(from + p(8., 12.)), Event::PointerButton { pos: Pos2::ZERO, button: PointerButton::Secondary, pressed, modifiers: Default::default() });
    // What a key does to the page the move knows nothing of: it goes on by steps on the page.
    for (what, events, written, again) in [("escape", vec![key(Key::Escape)], false, true), ("a rotation by the mouse", vec![right(true), right(false)], true, true), ("a rotation by a key", vec![key(Key::R)], true, false)] {
        d.windows.iter_mut().for_each(|(w, ..)| w.ed.selection.clear());
        let before = d.windows[0].1.prj.pages[0].clone();
        d.frame(what, false, &[Dragged::moved(from)]);
        d.frame(what, true, &[Dragged::button(from, true)]);
        let page = Arc::downgrade(&d.windows[0].1.prj.pages.as_arcs()[0]);
        d.frame(what, true, &[Dragged::moved(from + p(8., 0.))]);
        d.frame(what, true, &[Dragged::moved(from + p(8., 12.))]);
        assert!(d.previewed(&page), "{what}: before it");
        d.frame(what, true, &events);
        assert_eq!(d.previewed(&page), !written, "{what}");
        d.frame(&format!("{what}, after it"), true, &[]);
        d.frame(&format!("{what}, moved on"), true, &[Dragged::moved(from + p(20., 12.))]);
        assert_eq!(matches!(d.windows[0].0.ed.drag, Drag::Move { preview: Some(_), .. }), again, "{what}: previewed again");
        d.frame(&format!("{what}, after moving on"), true, &[]);
        d.drop_previewed(what, from + p(20., 12.), &before);
    }
}

#[test]
fn a_previewed_move_cut_off_leaves_the_page_and_a_failed_card_writes_it() {
    let mut d = Dragged::new(&crowded_page());
    let from = p(60., 100.);
    let before = d.windows[0].1.prj.pages[0].clone();
    let start = |d: &mut Dragged| {
        d.frame("a coil", false, &[Dragged::moved(from)]);
        d.frame("a coil", true, &[Dragged::button(from, true)]);
        d.frame("a coil", true, &[Dragged::moved(from + p(8., 0.))]);
    };
    start(&mut d);
    // Both let go, the painter's window goes back to the page before.
    d.windows.iter_mut().for_each(|(w, session, _)| {
        w.ed.cancel();
        session.give_up_gesture();
    });
    assert!(d.windows[0].1.prj.pages[0] == before);
    d.frame("cut off", false, &[Dragged::button(from + p(8., 0.), false)]);
    d.frame("after it", false, &[]);

    start(&mut d);
    d.windows[0].0.ed.page_gpu.fail();
    let (w, session, _) = &mut d.windows[0];
    // The frame in which the card fails shows the page as it is; the next writes the move.
    for _ in 0..2 {
        let idx = std::mem::take(&mut session.index);
        w.frame(true, vec![Event::PointerMoved(w.ed.w2s(w.ed.screen, from + p(8., 0.)))], |ed, ui| {
            let mut prj = CopyOnWrite::new(&session.prj);
            ed.shown_state = Some(session.shown_state());
            ed.ui(ui, &mut prj, 0, &idx, &session.analysis);
            let ops = prj.ops();
            session.apply_typed(ops).unwrap();
        });
        session.index = idx;
    }
    assert!(matches!(w.ed.drag, Drag::Move { preview: None, .. }));
    let [failed, stepped] = d.windows.each_ref().map(|(_, session, _)| &session.prj.pages[0]);
    assert!(failed == stepped);
}

/// What something else than the drag, as another user of a shared project, does to the project between two frames.
fn meanwhile(d: &mut Dragged, change: impl FnOnce(&mut Project)) {
    let (_, session, _) = &mut d.windows[0];
    session.edit(openecraft_core::engine::Origin::Editor, "meanwhile", change);
    session.refresh(&d.plugins, true);
}

/// A window with the coil 10 selected and pressed, moved by 8 mm when `moved`, with the project before it.
fn previewed_coil(moved: bool) -> (Dragged, P, Project) {
    let mut d = Dragged::new(&crowded_page());
    let from = p(60., 100.);
    (d.windows[0].0.ed.selection, d.windows[0].0.ed.autoconnect) = (BTreeSet::from([10]), false);
    d.frame_of(0, 0, false, &[Dragged::moved(from)]);
    d.frame_of(0, 0, true, &[Dragged::button(from, true)]);
    if moved {
        d.frame_of(0, 0, true, &[Dragged::moved(from + p(8., 0.))]);
        assert!(matches!(d.windows[0].0.ed.drag, Drag::Move { preview: Some(_), .. }));
    }
    let before = d.windows[0].1.prj.clone();
    (d, from, before)
}

/// The project after the coil 10 was moved by `by` on the page 1 of `prj`, as without a preview.
fn with_coil_moved(prj: &Project, by: P) -> Project {
    let mut out = prj.clone();
    let page_i = out.pages.iter().position(|pg| pg.id == 1).unwrap();
    routing::move_selection(&mut out, page_i, &BTreeSet::from([10]), by);
    out
}

#[test]
fn a_previewed_move_follows_a_page_that_comes_meanwhile() {
    let (mut d, from, _) = previewed_coil(true);
    // The contact image of the coil now lists a contact on a page the preview was made without.
    meanwhile(&mut d, |prj| {
        let mut third = Page::new(3, "3", "", PageKind::Schematic);
        third.symbols.push(SymbolInst { id: 900_001, sym: "no".into(), pos: p(80., 100.), tag: "-K1".into(), pins: vec!["23".into(), "24".into()], ..Default::default() });
        prj.pages.push(third);
        prj.fix_next_id();
    });
    let before = d.windows[0].1.prj.clone();
    d.frame_of(0, 0, true, &[]);
    assert!(matches!(d.windows[0].0.ed.drag, Drag::Move { preview: Some(_), .. }), "previewed on");
    let shown = d.frame_of(0, 0, true, &[Dragged::moved(from + p(12., 8.))]);
    assert!(d.windows[0].1.prj.pages == before.pages, "written at the drop only");
    d.frame_of(0, 0, false, &[Dragged::button(from + p(12., 8.), false)]);
    assert!(d.windows[0].1.prj.pages == with_coil_moved(&before, p(12., 8.)).pages);
    // The preview showed what the page shows now.
    let after = d.frame_of(0, 0, false, &[]);
    crate::raster::compare_in(&crate::raster::pictures_dir(), "previewed-meanwhile", &after, &shown).unwrap();
}

#[test]
fn a_move_keeps_what_another_user_did_to_the_page_meanwhile() {
    // Before the first movement, whose moving would put the wires of before back, and with a preview.
    for moved in [false, true] {
        let (mut d, from, _) = previewed_coil(moved);
        meanwhile(&mut d, |prj| {
            prj.pages[0].wires.push(Wire { id: 900_001, a: p(20., 200.), b: p(60., 200.), ..Default::default() });
            // One of the items is gone too.
            prj.pages[0].symbols.retain(|s| s.id != 11);
        });
        let before = d.windows[0].1.prj.clone();
        d.windows[0].0.ed.selection.insert(11);
        d.frame_of(0, 0, true, &[]);
        d.frame_of(0, 0, true, &[Dragged::moved(from + p(12., 8.))]);
        assert!(d.windows[0].1.prj.pages == before.pages && matches!(d.windows[0].0.ed.drag, Drag::Move { preview: Some(_), .. }), "previewed on");
        d.frame_of(0, 0, false, &[Dragged::button(from + p(12., 8.), false)]);
        assert!(d.windows[0].1.prj.pages[0].wires.iter().any(|w| w.id == 900_001), "the wire of the other user, moved {moved}");
        assert!(d.windows[0].1.prj.pages == with_coil_moved(&before, p(12., 8.)).pages, "moved {moved}");
    }
}

#[test]
fn a_move_ends_on_another_page_and_follows_its_own() {
    for follows in [false, true] {
        let (mut d, from, _) = previewed_coil(true);
        // The second page has the wires the first had: nothing of the drag may reach it.
        meanwhile(&mut d, |prj| {
            let mut first = Page::new(3, "0", "", PageKind::Schematic);
            first.symbols.extend((0..20).map(|i| coil(900_010 + i, p(20. * i as f32, 200.), "")));
            first.wires.push(Wire { id: 900_001, a: p(20., 60.), b: p(60., 60.), ..Default::default() });
            prj.pages.insert(0, first);
            prj.fix_next_id();
        });
        let before = d.windows[0].1.prj.clone();
        // The window shows the place of the page, or the page where it is now.
        let page_i = usize::from(follows);
        d.frame_of(0, page_i, true, &[]);
        assert_eq!(matches!(d.windows[0].0.ed.drag, Drag::Move { .. }), follows);
        d.frame_of(0, page_i, true, &[Dragged::moved(from + p(12., 8.))]);
        d.frame_of(0, page_i, false, &[Dragged::button(from + p(12., 8.), false)]);
        let expected = if follows { with_coil_moved(&before, p(12., 8.)) } else { before };
        assert!(d.windows[0].1.prj.pages == expected.pages, "follows {follows}");
    }
}

#[test]
fn a_previewed_move_writes_nothing_on_a_page_that_became_read_only() {
    let (mut d, from, before) = previewed_coil(true);
    d.windows[0].0.ed.read_only = true;
    d.frame_of(0, 0, true, &[]);
    d.frame_of(0, 0, false, &[Dragged::button(from + p(8., 0.), false)]);
    assert!(d.windows[0].1.prj.pages == before.pages);
}

// ------------------------------------------------------------ text fields and text mode

/// A coil -K1 (id 7) at (100, 100) with a placed device description without a value, and a
/// wire (id 9) far from it with a colour label.
fn texts_sample() -> Project {
    use openecraft_core::model::wiring::{WireLabel, WireLabelKind};
    let mut prj = Project::default();
    let mut c = coil(7, p(100.0, 100.0), "-K1");
    openecraft_core::props::add(&prj.symbol_table(), &mut c, "device.description");
    prj.pages[0].symbols.push(c);
    let labels = vec![WireLabel { kind: WireLabelKind::Color, offset: p(0.0, -2.0), ..Default::default() }];
    prj.pages[0].wires.push(Wire { id: 9, a: p(200.0, 60.0), b: p(260.0, 60.0), color: "BU".into(), labels, ..Default::default() });
    prj.fix_next_id();
    prj
}

fn field(ed: &Editor, owner: u64, key: FieldKey) -> TextField {
    ed.text_fields.iter().find(|f| f.owner == owner && f.key == key).cloned().unwrap_or_else(|| panic!("{key:?} of {owner} not among {:?}", ed.text_fields.iter().map(|f| (f.owner, f.key)).collect::<Vec<_>>()))
}

fn click_with(ed: &mut Editor, ctx: &egui::Context, prj: &mut Project, q: P, m: Modifiers) {
    let at = ed.w2s(SCREEN, q);
    frame_with(ed, ctx, prj, 0, vec![Event::PointerMoved(at)], m);
    frame_with(ed, ctx, prj, 0, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: true, modifiers: m }], m);
    frame_with(ed, ctx, prj, 0, vec![Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: m }], m);
    frame_with(ed, ctx, prj, 0, vec![Event::PointerMoved(at + vec2(300.0, 300.0))], m);
}

#[test]
fn a_placed_wire_label_is_dragged_like_a_core_text() {
    let mut prj = texts_sample();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    let label = ed.wire_labels.iter().find(|l| l.wire == 9).cloned().expect("label drawn");
    let at = label.bounds().center();
    assert_eq!(ed.hit(&prj, 0, at), Some(9), "a click on the label selects its wire");
    let before = prj.pages[0].wires[0].clone();
    drag(&mut ed, &ctx, &mut prj, 0, at, at + p(6.0, 4.0));
    let w = &prj.pages[0].wires[0];
    assert!(w.labels[0].offset.dist(p(6.0, 2.0)) < 0.6, "{:?}", w.labels[0].offset);
    assert_eq!((w.a, w.b, &w.color), (before.a, before.b, &before.color), "the wire stays");
    assert_eq!(ed.selection, BTreeSet::from([9]));
}

#[test]
fn text_mode_shows_every_field_of_the_selection_also_the_empty_ones() {
    let mut prj = texts_sample();
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([7, 9]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    let desc = field(&ed, 7, FieldKey::Prop(0));
    assert!(desc.empty && !desc.name.is_empty());
    field(&ed, 7, FieldKey::Tag);
    field(&ed, 9, FieldKey::Label(0));
    // Only the selection: another symbol has no fields shown.
    prj.pages[0].symbols.push(coil(8, p(150.0, 150.0), "-K2"));
    ready(&mut ed, &ctx, &mut prj);
    assert!(ed.text_fields.iter().all(|f| f.owner != 8));
}

#[test]
fn text_mode_moves_one_field_on_the_grid_and_several_together() {
    let mut prj = texts_sample();
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([7, 9]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    let tag = field(&ed, 7, FieldKey::Tag);
    let label = field(&ed, 9, FieldKey::Label(0));
    click_with(&mut ed, &ctx, &mut prj, tag.bounds.center(), Modifiers::default());
    assert_eq!(ed.text_active, vec![PropHandle(7, FieldKey::Tag)], "a click gives the field the handle");
    assert!(ed.text_mode);
    click_with(&mut ed, &ctx, &mut prj, label.bounds.center(), Modifiers::COMMAND);
    assert_eq!(ed.text_active.len(), 2, "Ctrl-click adds a field");
    let tag_from = text_fields::origin(&prj, &Index::build(&prj), 0, 7, FieldKey::Tag, &[]).offset;
    let at = tag.bounds.center();
    drag(&mut ed, &ctx, &mut prj, 0, at, at + p(7.0, 3.0));
    let near = |a: P, b: P| assert!(a.dist(b) < 0.01, "{a:?} {b:?}");
    // The text taken hold of lands on the grid of the page, wherever it stood before.
    assert!(tag.baseline.dist(tag.baseline.snap(4.0)) > 0.1, "off the grid before: {:?}", tag.baseline);
    // Taken hold of, the tag is set down in its place first, left-aligned there.
    let down = {
        let mut prj = prj.clone();
        prj.pages[0].symbols[0].tag_offset = Some(tag_from);
        let def = prj.symbol("coil").unwrap();
        openecraft_core::render::tag_block_baseline(&prj, &Index::build(&prj), 0, &def, &prj.pages[0].symbols[0]).0
    };
    assert!((down.y - tag.baseline.y).abs() < 0.01 && down.x < tag.baseline.x - 3.0, "{down:?} {:?}", tag.baseline);
    let to = (down + p(7.0, 3.0)).snap(4.0);
    near(field(&ed, 7, FieldKey::Tag).baseline, to);
    let delta = prj.pages[0].symbols[0].tag_offset.unwrap() - tag_from;
    near(delta, to - down);
    near(prj.pages[0].wires[0].labels[0].offset, p(0.0, -2.0) + delta);
    assert_eq!(prj.pages[0].symbols[0].pos, p(100.0, 100.0), "the symbol stays");
    // Alt: free placement.
    let at = field(&ed, 9, FieldKey::Label(0)).bounds.center();
    let from = prj.pages[0].wires[0].labels[0].offset;
    ed.text_active.clear();
    ready(&mut ed, &ctx, &mut prj);
    drag_with(&mut ed, &ctx, &mut prj, 0, at, at + p(5.3, 0.0), Modifiers::ALT);
    let moved = prj.pages[0].wires[0].labels[0].offset - from;
    assert!((moved.x - 5.3).abs() < 0.05, "{moved:?}");
}

/// Texts of different objects, each off the grid by another amount, share the grid of the page.
#[test]
fn texts_of_different_objects_dragged_in_text_mode_line_up_on_the_page_grid() {
    let mut prj = texts_sample();
    prj.pages[0].symbols[0].tag_offset = Some(p(-13.3, -5.7));
    let mut other = coil(8, p(140.0, 100.0), "-K2");
    other.tag_offset = Some(p(-11.1, -4.2));
    prj.pages[0].symbols.push(other);
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([7, 8]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    for id in [7, 8] {
        let f = field(&ed, id, FieldKey::Tag);
        let at = f.bounds.center();
        let to = p(f.baseline.x, 72.0) + p(1.0, 1.0);
        drag(&mut ed, &ctx, &mut prj, 0, at, at + (to - f.baseline));
        ed.text_active.clear();
    }
    let (a, b) = (field(&ed, 7, FieldKey::Tag).baseline, field(&ed, 8, FieldKey::Tag).baseline);
    for q in [a, b] {
        assert!(q.dist(q.snap(4.0)) < 0.01, "on the grid of 4 mm: {q:?}");
    }
    assert!((a.y - b.y).abs() < 0.01, "on one line: {a:?} {b:?}");
}

/// Texts at an angle share the grid of the page turned by it: separate texts dragged roughly
/// onto one slanted line stand on one baseline, also after an arrow key along it.
#[test]
fn slanted_texts_of_different_objects_line_up_on_the_turned_page_grid() {
    let mut prj = texts_sample();
    prj.pages[0].symbols[0].tag_offset = Some(p(-13.3, -5.7));
    let mut other = coil(8, p(140.0, 100.0), "-K2");
    other.tag_offset = Some(p(-11.1, -4.2));
    prj.pages[0].symbols.push(other);
    for id in [7, 8] {
        text_fields::set_format(&mut prj, 0, id, FieldKey::Tag, &text_fields::Format { angle: Some(30.0), ..Default::default() });
    }
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([7, 8]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    // A line of the grid turned by 30°, along and across the text.
    let along = |t: f32| openecraft_core::text::rotate(p(t, 0.0), 30.0);
    // Far enough from where the text stands that the press becomes a drag.
    let start = crate::text_frames::snap_turned(field(&ed, 7, FieldKey::Tag).baseline + p(-12.0, -8.0), 4.0, 30.0);
    for (id, t, off) in [(7, 0.0, p(0.7, -0.6)), (8, 40.0, p(-0.5, 0.8))] {
        let f = field(&ed, id, FieldKey::Tag);
        let at = f.bounds.center();
        ed.text_active.clear();
        drag(&mut ed, &ctx, &mut prj, 0, at, at + (start + along(t) + off - f.baseline));
    }
    let across = |a: P, b: P| openecraft_core::text::rotate(b - a, -30.0);
    let ends = |ed: &Editor| (field(ed, 7, FieldKey::Tag).baseline, field(ed, 8, FieldKey::Tag).baseline);
    let (a, b) = ends(&ed);
    let d = across(a, b);
    assert!(d.y.abs() < 0.01 && (d.x - 40.0).abs() < 0.01, "on one slanted baseline: {d:?}");
    // The arrow key goes one step along the baseline.
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::ArrowRight)]);
    ready(&mut ed, &ctx, &mut prj);
    let step = across(b, ends(&ed).1);
    assert!(step.dist(p(4.0, 0.0)) < 0.01, "{step:?}");
}

#[test]
fn a_frame_in_text_mode_gives_the_fields_inside_a_handle() {
    let mut prj = texts_sample();
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([7, 9]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    let label = field(&ed, 9, FieldKey::Label(0));
    drag(&mut ed, &ctx, &mut prj, 0, label.bounds.min - p(3.0, 3.0), label.bounds.max + p(3.0, 3.0));
    assert_eq!(ed.text_active, vec![PropHandle(9, FieldKey::Label(0))]);
    assert_eq!(prj.pages[0].wires[0].labels[0].offset, p(0.0, -2.0), "nothing moved");
}

#[test]
fn only_esc_ends_text_mode_a_click_beside_the_fields_shows_none_a_click_on_another_field_moves_the_handle() {
    let mut prj = texts_sample();
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([7, 9]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    let (tag, label) = (field(&ed, 7, FieldKey::Tag), field(&ed, 9, FieldKey::Label(0)));
    click_with(&mut ed, &ctx, &mut prj, tag.bounds.center(), Modifiers::default());
    click_with(&mut ed, &ctx, &mut prj, label.bounds.center(), Modifiers::default());
    assert!(ed.text_mode);
    assert_eq!(ed.text_active, vec![PropHandle(9, FieldKey::Label(0))]);
    click_with(&mut ed, &ctx, &mut prj, p(30.0, 180.0), Modifiers::default());
    ready(&mut ed, &ctx, &mut prj);
    assert!(ed.text_mode, "a click on empty space keeps it on");
    assert!(ed.text_active.is_empty() && ed.selection.is_empty() && ed.text_fields.is_empty(), "and shows no fields");
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Escape)]);
    assert!(!ed.text_mode, "Esc ends it");
}

#[test]
fn tab_moves_the_handle_through_the_fields_in_reading_order() {
    let mut prj = texts_sample();
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([7, 9]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    let order: Vec<PropHandle> = ed.text_fields.iter().map(|f| PropHandle(f.owner, f.key)).collect();
    assert!(order.len() >= 3);
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Tab)]);
    assert_eq!(ed.text_active, vec![order[0]]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Tab)]);
    assert_eq!(ed.text_active, vec![order[1]]);
    let back = Event::Key { key: Key::Tab, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::SHIFT };
    frame_with(&mut ed, &ctx, &mut prj, 0, vec![back], Modifiers::SHIFT);
    assert_eq!(ed.text_active, vec![order[0]]);
}

#[test]
fn the_turning_handle_turns_a_field_and_the_side_grip_makes_its_box_narrower() {
    let mut prj = texts_sample();
    prj.pages[0].wires[0].color = "BU GNYE BK".into();
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([9]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    ed.text_active = vec![PropHandle(9, FieldKey::Label(0))];
    ready(&mut ed, &ctx, &mut prj);
    let h = ed.field_handles(&prj, 0, SCREEN).expect("handles");
    let (_, knob, pivot) = h.turn.expect("a wire label turns");
    // From above the middle to its left: a quarter turn counter-clockwise.
    let to = ed.w2s(SCREEN, pivot) + vec2(-80.0, 0.0);
    let path = [knob, knob + (to - knob) * 0.5, to];
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(knob)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(knob, true)]);
    for q in path {
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(q)]);
    }
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(to, false)]);
    let angle = prj.pages[0].wires[0].labels[0].angle;
    assert!((angle - 90.0).abs() <= 2.0, "{angle}");
    // Back straight, then the grip at the end of the text makes the box narrower: it wraps.
    prj.pages[0].wires[0].labels[0].angle = 0.0;
    ready(&mut ed, &ctx, &mut prj);
    let h = ed.field_handles(&prj, 0, SCREEN).expect("handles");
    let (grip, _) = *h.grips.iter().find(|(_, right)| *right).expect("a side grip");
    let f = field(&ed, 9, FieldKey::Label(0));
    let to = ed.w2s(SCREEN, f.corners[0] + p(6.0, 0.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(grip)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(grip, true)]);
    for i in 1..=4 {
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(grip + (to - grip) * (i as f32 / 4.0))]);
    }
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(to, false)]);
    let l = &prj.pages[0].wires[0].labels[0];
    assert_eq!(l.width, 6.0);
    assert_eq!(l.offset, p(0.0, -2.0), "the start of the text stays");
    ready(&mut ed, &ctx, &mut prj);
    let drawn = ed.wire_labels.iter().find(|l| l.wire == 9).unwrap();
    assert!(drawn.lines.len() > 1, "{:?}", drawn.lines);
}

#[test]
fn a_click_into_an_empty_field_types_its_text() {
    let mut prj = texts_sample();
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([7]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    let desc = field(&ed, 7, FieldKey::Prop(0));
    click_with(&mut ed, &ctx, &mut prj, desc.bounds.center(), Modifiers::default());
    let tf = ed.text_frame.as_ref().expect("the frame opens");
    assert_eq!((tf.id, tf.field), (7, Some(FieldKey::Prop(0))));
    ed.text_frame.as_mut().unwrap().text = "Pump on".into();
    let mut cow = openecraft_core::engine::CopyOnWrite::direct(&mut prj);
    assert_eq!(ed.write_text_frame(&mut cow, 0), None);
    assert_eq!(text_fields::value_of(&prj, 0, 7, FieldKey::Prop(0)), "Pump on");
}

#[test]
fn a_dragged_text_shows_a_line_to_what_it_belongs_to_while_it_is_dragged() {
    let mut prj = texts_sample();
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([7, 9]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    let label = field(&ed, 9, FieldKey::Label(0));
    let (from, to) = (ed.w2s(SCREEN, label.bounds.center()), ed.w2s(SCREEN, label.bounds.center() + p(12.0, -12.0)));
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(from, true)]);
    for i in 1..=4 {
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from + (to - from) * (i as f32 / 4.0))]);
    }
    let (idx, an) = (Index::build(&prj), Analysis::build(&prj));
    let lines = ed.drag_anchor_lines(&prj, &idx, &an, 0);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].1, p(230.0, 60.0), "to where the label hangs on the wire");
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(to, false)]);
    assert!(ed.drag_anchor_lines(&prj, &idx, &an, 0).is_empty(), "gone when the drag ends");
}

#[test]
fn a_wire_label_dropped_beside_another_wire_of_its_connection_goes_over_to_it() {
    use openecraft_core::model::wiring::{WireLabel, WireLabelKind};
    let mut prj = Project::default();
    let label = WireLabel { kind: WireLabelKind::Color, offset: p(0.0, -2.0), ..Default::default() };
    prj.pages[0].wires.push(Wire { id: 1, a: p(60.0, 40.0), b: p(140.0, 40.0), color: "BU".into(), labels: vec![label], ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 2, a: p(140.0, 40.0), b: p(140.0, 160.0), ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([1]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    let f = field(&ed, 1, FieldKey::Label(0));
    let at = f.bounds.center();
    // Next to the middle of the vertical wire: the line during the drag leads there.
    let to = p(144.0, 100.0);
    let (from, end) = (ed.w2s(SCREEN, at), ed.w2s(SCREEN, to));
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(from, true)]);
    for i in 1..=5 {
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from + (end - from) * (i as f32 / 5.0))]);
    }
    let lines = ed.drag_anchor_lines(&prj, &Index::build(&prj), &Analysis::build(&prj), 0);
    assert_eq!(lines.iter().map(|l| l.1).collect::<Vec<_>>(), vec![p(140.0, 100.0)]);
    let dropped = prj.pages[0].wires[0].labels[0].position(&prj.pages[0].wires[0]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(end, false)]);
    assert!(prj.pages[0].wires[0].labels.is_empty());
    let l = &prj.pages[0].wires[1].labels[0];
    assert_eq!(l.along, 0.5);
    assert!(l.position(&prj.pages[0].wires[1]).dist(dropped) < 1e-4, "the text stays where it was dropped");
    assert_eq!(ed.text_active, vec![PropHandle(2, FieldKey::Label(0))], "the handle follows it");
    assert!(ed.text_mode && ed.selection.contains(&2));
}

#[test]
fn text_mode_is_switched_on_with_or_without_a_selection_and_shows_the_object_clicked() {
    let mut prj = texts_sample();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    assert!(ed.text_mode && ed.text_fields.is_empty(), "on without a selection, no fields yet");
    // A click on the coil's graphic, not on one of its texts: its fields are shown.
    let body = prj.pages[0].symbols[0].bounds(&prj.symbol("coil").unwrap()).center();
    click_with(&mut ed, &ctx, &mut prj, body, Modifiers::default());
    ready(&mut ed, &ctx, &mut prj);
    assert_eq!(ed.selection, BTreeSet::from([7]));
    assert!(!ed.text_fields.is_empty() && ed.text_fields.iter().all(|f| f.owner == 7), "the fields of the coil alone");
    ed.set_text_mode(false);
    ed.selection = BTreeSet::from([9]);
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    assert!(!ed.text_fields.is_empty() && ed.text_fields.iter().all(|f| f.owner == 9), "the fields of the selected wire alone");
}

#[test]
fn the_arrow_keys_bring_the_baseline_of_a_field_onto_the_grid_alt_by_a_tenth() {
    let mut prj = texts_sample();
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([7, 9]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    ed.text_active = vec![PropHandle(9, FieldKey::Label(0)), PropHandle(7, FieldKey::Tag)];
    let b0 = field(&ed, 9, FieldKey::Label(0)).baseline;
    let tag0 = prj.pages[0].symbols[0].tag_offset;
    let press = |ed: &mut Editor, prj: &mut Project, k: Key, m: Modifiers| {
        frame_with(ed, &ctx, prj, 0, vec![Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: m }], m);
        frame(ed, &ctx, prj, 0, vec![]);
    };
    press(&mut ed, &mut prj, Key::ArrowRight, Modifiers::default());
    let b1 = field(&ed, 9, FieldKey::Label(0)).baseline;
    assert!(b1.x > b0.x && (b1.x / 4.0 - (b1.x / 4.0).round()).abs() < 1e-3, "{b0:?} -> {b1:?}");
    assert!((b1.y - b0.y).abs() < 1e-4);
    press(&mut ed, &mut prj, Key::ArrowRight, Modifiers::default());
    assert!((field(&ed, 9, FieldKey::Label(0)).baseline.x - b1.x - 4.0).abs() < 1e-3, "then one grid step");
    press(&mut ed, &mut prj, Key::ArrowDown, Modifiers::default());
    let b2 = field(&ed, 9, FieldKey::Label(0)).baseline;
    assert!(b2.y > b1.y && (b2.y / 4.0 - (b2.y / 4.0).round()).abs() < 1e-3, "{b2:?}");
    press(&mut ed, &mut prj, Key::ArrowLeft, Modifiers::ALT);
    let b3 = field(&ed, 9, FieldKey::Label(0)).baseline;
    assert!((b2.x - b3.x - 0.1).abs() < 1e-3, "{b2:?} -> {b3:?}");
    assert_ne!(prj.pages[0].symbols[0].tag_offset, tag0, "the other field with a handle moves too");
    assert_eq!(prj.pages[0].symbols[0].pos, p(100.0, 100.0));
}

#[test]
fn ctrl_click_on_another_object_in_text_mode_shows_its_fields_too() {
    let mut prj = texts_sample();
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([9]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    assert!(ed.text_fields.iter().all(|f| f.owner == 9));
    // On the coil's graphic, not on one of its texts.
    let body = prj.pages[0].symbols[0].bounds(&prj.symbol("coil").unwrap()).center();
    assert!(ed.text_field_at(body).is_none());
    click_with(&mut ed, &ctx, &mut prj, body, Modifiers::COMMAND);
    assert!(ed.text_mode && ed.selection.contains(&7));
    ready(&mut ed, &ctx, &mut prj);
    field(&ed, 7, FieldKey::Tag);
    field(&ed, 9, FieldKey::Label(0));
}

/// Frames enough for the next click not to count as a double click.
fn pause(ed: &mut Editor, ctx: &egui::Context, prj: &mut Project) {
    for _ in 0..30 {
        frame(ed, ctx, prj, 0, vec![]);
    }
}

/// Text mode on the coil and the wire of [`texts_sample`] with the tag, the description and the
/// colour label given a handle by clicks as the user gives them: a click on the first, Ctrl
/// and a click on the others.
fn three_by_ctrl_click(ed: &mut Editor, ctx: &egui::Context, prj: &mut Project) -> [PropHandle; 3] {
    ed.selection = BTreeSet::from([7, 9]);
    ed.set_text_mode(true);
    ready(ed, ctx, prj);
    let hs = [PropHandle(7, FieldKey::Tag), PropHandle(7, FieldKey::Prop(0)), PropHandle(9, FieldKey::Label(0))];
    // The description is empty: give it a text, so that a click does not open it for typing.
    openecraft_core::text_fields::set_text(prj, 0, 7, FieldKey::Prop(0), "Pump").unwrap();
    ready(ed, ctx, prj);
    for (i, h) in hs.iter().enumerate() {
        let c = field(ed, h.0, h.1).bounds.center();
        click_with(ed, ctx, prj, c, if i == 0 { Modifiers::default() } else { Modifiers::COMMAND });
        pause(ed, ctx, prj);
    }
    assert_eq!(ed.text_active, hs.to_vec());
    hs
}

#[test]
fn several_fields_given_a_handle_by_ctrl_click_move_together_when_one_is_clicked_and_dragged() {
    let mut prj = texts_sample();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    let hs = three_by_ctrl_click(&mut ed, &ctx, &mut prj);
    let before: Vec<P> = hs.iter().map(|h| field(&ed, h.0, h.1).bounds.center()).collect();
    // A click on one of them first (as one grabs it), then the drag: all of them move.
    let grab = before[1];
    click_with(&mut ed, &ctx, &mut prj, grab, Modifiers::default());
    assert_eq!(ed.text_active.len(), 3, "a click on one of several keeps the others");
    assert_eq!(ed.text_active.last(), Some(&hs[1]));
    drag(&mut ed, &ctx, &mut prj, 0, grab, grab + p(8.0, 4.0));
    ready(&mut ed, &ctx, &mut prj);
    // The baseline of the one taken hold of is on the grid, the others moved by as much.
    let base = field(&ed, hs[1].0, hs[1].1).baseline;
    assert!(base.dist(base.snap(4.0)) < 0.01, "{base:?}");
    let by = field(&ed, hs[1].0, hs[1].1).bounds.center() - before[1];
    assert!(by.dist(p(8.0, 4.0)) < 3.0, "{by:?}");
    for (h, b) in hs.iter().zip(&before) {
        let now = field(&ed, h.0, h.1).bounds.center();
        assert!((now - *b - by).len() < 0.6, "{h:?}: {b:?} -> {now:?}");
    }
}

#[test]
fn the_turning_handle_and_the_format_bar_act_on_every_field_with_a_handle() {
    let mut prj = texts_sample();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    let hs = three_by_ctrl_click(&mut ed, &ctx, &mut prj);
    let h = ed.field_handles(&prj, 0, SCREEN).expect("handles on the field clicked last");
    assert_eq!(h.handle, hs[2]);
    let (_, knob, pivot) = h.turn.expect("a turning handle");
    let baselines = |ed: &Editor| hs.iter().map(|h| field(ed, h.0, h.1).baseline).collect::<Vec<P>>();
    let before = baselines(&ed);
    let to = ed.w2s(SCREEN, pivot) + vec2(-80.0, 0.0);
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(knob)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(knob, true)]);
    for q in [knob, knob + (to - knob) * 0.5, to] {
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(q)]);
    }
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(to, false)]);
    for h in hs {
        let a = text_fields::format_of(&prj, 0, h.0, h.1).angle.unwrap();
        assert!((a - 90.0).abs() <= 2.0, "{h:?} turned to {a}");
    }
    // They turn as a group: each baseline goes round the middle of the frame around them, on the grid.
    ready(&mut ed, &ctx, &mut prj);
    for ((h, b), now) in hs.iter().zip(&before).zip(baselines(&ed)) {
        let to = crate::text_frames::turned(*b, pivot, 90.0);
        assert!(now.dist(to) < 0.05, "{h:?}: {b:?} -> {now:?}, not {to:?}");
    }
    // The format bar sets a value on all of them (each that has the setting).
    for h in hs {
        text_fields::set_format(&mut prj, 0, h.0, h.1, &text_fields::Format { size: Some(4.0), ..Default::default() });
    }
    let merged = crate::text_frames::merged(hs.iter().map(|h| text_fields::format_of(&prj, 0, h.0, h.1)));
    assert_eq!((merged.size, merged.anchor.is_some(), merged.layer.is_some()), (Some(4.0), true, true));
}

/// Place in another representation (2.19 PR 5b): a click asks for the armed function once more, on an overview page with
/// its own symbol, and changes nothing itself; a drop places what is dropped and keeps the arm.
#[test]
fn a_click_asks_for_the_armed_function_in_another_representation() {
    use openecraft_core::geom::p;
    let page = |id: u64, kind: PageKind| Page::new(id, &id.to_string(), "", kind);
    let mut prj = Project { pages: vec![page(1, PageKind::Schematic), page(2, PageKind::Schematic), page(3, PageKind::Overview)].into(), next_id: 1000, ..Default::default() };
    let mut q1 = SymbolInst { id: 100, sym: "cb3".into(), pos: p(100.0, 100.0), ..Default::default() };
    q1.set_tag("-Q1");
    prj.pages[0].symbols.push(q1);
    prj.normalize();
    let before = prj.clone();
    let mut ed = Editor::default();
    let arm = |ed: &mut Editor| {
        ed.set_tool(Tool::Place("sl_cb"));
        ed.place_function = Some(100);
    };
    arm(&mut ed);
    let mut out = CanvasOutput::default();
    ed.place_at(&mut prj, 1, "sl_cb", &[p(60.0, 60.0)], &mut out);
    let asked = out.place_function.expect("a placement is asked for");
    assert_eq!((asked.function, asked.page, asked.symbol.as_str(), asked.at), (100, 1, "sl_cb", p(60.0, 60.0)));
    assert_eq!((ed.tool.clone(), ed.place_function), (Tool::Select, None), "one placement, then Select");
    assert_eq!(prj, before, "the command makes the change");
    arm(&mut ed);
    let mut out = CanvasOutput::default();
    ed.place_at(&mut prj, 2, "sl_cb", &[p(60.0, 60.0)], &mut out);
    assert_eq!(out.place_function.map(|a| a.symbol).as_deref(), Some("cb3"), "an overview page draws the function's own symbol");
    // On the point of another symbol it is refused like any other, and stays armed.
    prj.pages[1].symbols.push(coil(200, p(60.0, 60.0), "-K1"));
    arm(&mut ed);
    let mut out = CanvasOutput::default();
    ed.place_at(&mut prj, 1, "sl_cb", &[p(60.0, 60.0)], &mut out);
    assert!(out.place_function.is_none() && out.message.is_some_and(|m| m.contains("-K1")));
    assert_eq!((ed.tool.clone(), ed.place_function), (Tool::Place("sl_cb"), Some(100)));
    let payload = PlacePayload { symbol: "coil", tag: String::new(), label: String::new(), pins: Vec::new(), stored: 0 };
    let mut out = CanvasOutput::default();
    ed.drop_at(&mut prj, 1, &payload, None, p(120.0, 60.0), &mut out);
    assert!(out.place_function.is_none() && prj.pages[1].symbols.iter().any(|s| s.sym == "coil"), "a drop places what is dropped");
    assert_eq!(ed.place_function, Some(100), "and keeps the arm");
    ed.cancel();
    assert_eq!((ed.tool.clone(), ed.place_function), (Tool::Select, None), "undo ends the tool with it: the Place tool alone would place a new device");
}

/// The function is placed on another page than its own: turning to it or clicking into a second page keeps it.
#[test]
fn the_armed_function_goes_along_to_another_page() {
    let mut prj = Project { pages: vec![Page::new(1, "1", "", PageKind::Schematic), Page::new(2, "2", "", PageKind::Overview)].into(), next_id: 1000, ..Default::default() };
    let mut q1 = SymbolInst { id: 100, sym: "cb3".into(), pos: p(100.0, 100.0), ..Default::default() };
    q1.set_tag("-Q1");
    prj.pages[0].symbols.push(q1);
    prj.normalize();
    let mut ed = Editor::default();
    ed.set_tool(Tool::Place("sl_cb"));
    ed.place_function = Some(100);
    ed.leave_page();
    ed.show_item(&prj, 1, 0);
    assert_eq!((ed.tool.clone(), ed.place_function), (Tool::Place("sl_cb"), Some(100)), "the page is turned");
    let mut second = ed.for_second_page();
    ed.hand_over(&mut second);
    assert_eq!((second.tool.clone(), second.place_function), (Tool::Place("sl_cb"), Some(100)), "a second page is clicked");
    assert_eq!((ed.tool.clone(), ed.place_function), (Tool::Select, None));
    // Snapped and previewed as what is placed there.
    assert_eq!((second.placed_key(&prj, 0, "sl_cb"), second.placed_key(&prj, 1, "sl_cb")), ("sl_cb", "cb3"));
    assert_eq!(second.armed_function(&prj).map(|s| s.tag.as_str()), Some("-Q1"));
    second.set_tool(Tool::Wire);
    assert_eq!((second.place_function, second.placed_key(&prj, 1, "sl_cb")), (None, "sl_cb"), "another tool ends it");
}

/// A text stands on the screen on the baseline the exports draw it on, straight and turned.
#[test]
fn a_text_stands_on_the_baseline_of_the_exports() {
    let ctx = egui::Context::default();
    openecraft_ui::fonts::install(&ctx, &[]);
    let input = RawInput { screen_rect: Some(SCREEN), ..Default::default() };
    let zoom = 20.0;
    let at = p(10.0, 15.0);
    for v in [VAnchor::Top, VAnchor::Middle, VAnchor::Bottom] {
        for angle in [0.0, 30.0] {
            let style = TextStyle { angle, ..TextStyle::plain(2.5, Anchor::Left, v) };
            let mut stands = None;
            // The first frame loads the fonts.
            for _ in 0..2 {
                ctx.run_ui(input.clone(), |ui| {
                    let pal = Palette::new(false);
                    let painter = ui.painter().clone();
                    let mut d = EguiDraw { painter: &painter, origin: Pos2::ZERO, zoom, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
                    d.styled_text(at, "HK1", &style, Ink::Line);
                    let layer = ui.layer_id();
                    let shapes: Vec<EShape> = ui.ctx().graphics(|g| g.get(layer).map(|l| l.all_entries().map(|c| c.shape.clone()).collect()).unwrap_or_default());
                    stands = shapes.iter().find_map(|s| {
                        let EShape::Text(t) = s else { return None };
                        let row = &t.galley.rows[0];
                        // The lower edge of the letters as they are drawn.
                        let foot = row.pos.y + row.visuals.mesh_bounds.max.y;
                        Some(t.pos + Rot2::from_angle(t.angle) * vec2(0.0, foot))
                    });
                })
                .drop_without_applying_deltas();
            }
            let (base, _) = render::readability::baseline_of(at, &style);
            let (stands, base) = (stands.expect("the text is drawn"), pos2(base.x * zoom, base.y * zoom));
            // Within the soft edge of the letters: 0.1 mm.
            assert!(stands.distance(base) <= 2.0, "{v:?} {angle}: {stands:?}, not {base:?}");
        }
    }
}

#[test]
fn select_all_in_text_mode_moves_every_text_by_the_first_one_of_the_object_selected_first() {
    let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
    let press = |key: Key, modifiers: Modifiers| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
    let mut prj = Project::default();
    for (id, at, offset) in [(7, p(100.0, 100.0), p(-13.3, -9.7)), (8, p(160.0, 120.0), p(-11.1, -7.2))] {
        prj.pages[0].symbols.push(SymbolInst { tag_offset: Some(offset), ..coil(id, at, &format!("-K{id}")) });
    }
    prj.fix_next_id();
    let ctx = egui::Context::default();
    // The lower one first, which comes last in reading order.
    let mut ed = Editor { selection: BTreeSet::from([8]), ..Default::default() };
    ready(&mut ed, &ctx, &mut prj);
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    let tag = field(&ed, 8, FieldKey::Tag).bounds.center();
    click_with(&mut ed, &ctx, &mut prj, tag, Modifiers::default());
    pause(&mut ed, &ctx, &mut prj);
    click_with(&mut ed, &ctx, &mut prj, p(100.0, 100.0), ctrl);
    pause(&mut ed, &ctx, &mut prj);
    assert_eq!(ed.text_owners, BTreeSet::from([7, 8]));
    frame_with(&mut ed, &ctx, &mut prj, 0, vec![press(Key::A, ctrl)], ctrl);
    ready(&mut ed, &ctx, &mut prj);
    let shown: BTreeSet<_> = ed.text_fields.iter().filter(|f| !f.empty).map(|f| (f.owner, format!("{:?}", f.key))).collect();
    assert_eq!(ed.text_active.iter().map(|h| (h.0, format!("{:?}", h.1))).collect::<BTreeSet<_>>(), shown, "every text with a value");
    let lead = ed.text_lead.expect("a text that leads");
    let first = ed.text_fields.iter().find(|f| f.owner == 8 && !f.empty).unwrap();
    assert_eq!(lead, PropHandle(8, first.key), "the first text of the object selected first");

    // Taken hold of at a text of the other object.
    let places = |ed: &Editor| ed.text_active.iter().map(|h| (*h, field(ed, h.0, h.1).baseline)).collect::<Vec<_>>();
    let all_moved_with_lead = |ed: &Editor, before: &[(PropHandle, P)]| {
        let at = field(ed, lead.0, lead.1).baseline;
        assert!(at.dist(at.snap(4.0)) < 0.01, "{at:?} on the grid");
        let by = at - before.iter().find(|b| b.0 == lead).unwrap().1;
        assert!(by.len() > 1.0, "{by:?}");
        for (h, b) in before {
            let now = field(ed, h.0, h.1).baseline;
            assert!((now - *b).dist(by) < 0.05, "{h:?}: {b:?} -> {now:?}, not by {by:?}");
        }
    };
    let before = places(&ed);
    let grab = field(&ed, 7, FieldKey::Tag).bounds.center();
    drag(&mut ed, &ctx, &mut prj, 0, grab, grab + p(9.0, -13.0));
    ready(&mut ed, &ctx, &mut prj);
    all_moved_with_lead(&ed, &before);
    // The arrow keys go by the same text.
    let before = places(&ed);
    frame(&mut ed, &ctx, &mut prj, 0, vec![press(Key::ArrowRight, Modifiers::default())]);
    ready(&mut ed, &ctx, &mut prj);
    all_moved_with_lead(&ed, &before);
    // A click beside every object ends the group.
    click_with(&mut ed, &ctx, &mut prj, p(250.0, 200.0), Modifiers::default());
    ready(&mut ed, &ctx, &mut prj);
    assert_eq!((ed.text_active.len(), ed.text_lead), (0, None));
}

#[test]
fn text_mode_drags_the_number_of_one_terminal_onto_the_grid() {
    let mut prj = Project::default();
    for (id, x, label) in [(7, 100.0, "1"), (8, 180.0, "2")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "term".into(), pos: p(x, 100.0), tag: "-X1".into(), label: label.into(), pins: vec!["1".into(), "2".into()], ..Default::default() });
    }
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([7]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    let number = |ed: &Editor| ed.text_fields.iter().find(|f| matches!(f.key, FieldKey::Symbol(_)) && f.text == "1").cloned().expect("the number of the terminal");
    let was = number(&ed);
    let grab = was.bounds.center();
    drag(&mut ed, &ctx, &mut prj, 0, grab, grab + p(11.0, -9.0));
    ready(&mut ed, &ctx, &mut prj);
    let now = number(&ed);
    assert!(now.baseline.dist(now.baseline.snap(4.0)) < 0.01 && now.baseline.dist(was.baseline) > 5.0, "{:?} -> {:?}", was.baseline, now.baseline);
    assert!(!prj.pages[0].symbols[0].user_defined.is_empty() && prj.pages[0].symbols[1].user_defined.is_empty());
}

#[test]
fn text_mode_applies_the_texts_of_the_object_selected_first_to_the_selection() {
    let mut prj = Project::default();
    for (id, x, sym) in [(6, 60.0, "lamp"), (7, 100.0, "term"), (8, 180.0, "term")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), pos: p(x, 100.0), tag: "-X1".into(), label: format!("{id}"), pins: vec!["1".into(), "2".into()], ..Default::default() });
    }
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([8]), ..Default::default() };
    ed.set_text_mode(true);
    ready(&mut ed, &ctx, &mut prj);
    assert_eq!(ed.text_template(&prj, 0), None, "nothing to apply it to");
    ed.selection.extend([6, 7]);
    ed.text_owners.extend([6, 7]);
    ready(&mut ed, &ctx, &mut prj);
    // The one selected first, wherever the handle is.
    ed.text_active = vec![PropHandle(7, FieldKey::Tag)];
    assert_eq!(ed.text_template(&prj, 0), Some((8, "-X1:8".to_string())));
    // Selected together: the one whose text has the handle.
    ed.first_selected = None;
    assert_eq!(ed.text_template(&prj, 0), Some((7, "-X1:7".to_string())));
}

/// A page with a tool in use, its line begun at 40/40 and the pointer 60 mm right of it.
fn drawing(tool: Tool) -> (egui::Context, Editor, Project) {
    let mut prj = Project::default();
    let (ctx, mut ed) = (egui::Context::default(), Editor::default());
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(tool);
    ed.typed = Some(p(40.0, 40.0));
    let at = ed.to_screen(p(100.0, 40.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(at)]);
    (ctx, ed, prj)
}

fn text(t: &str) -> Event {
    Event::Text(t.into())
}

#[test]
fn a_length_typed_over_the_page_draws_the_line() {
    let (ctx, mut ed, mut prj) = drawing(Tool::Line);
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("5")]);
    assert_eq!(ed.dynamic.typing.as_deref(), Some("5"), "the first digit opens the field");
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("0")]);
    // Tab goes on to the angle and stays in the field.
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Tab)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("90")]);
    assert_eq!(ed.dynamic.typing.as_deref(), Some("50<90"));
    assert!(prj.pages[0].graphics().shapes().is_empty());
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    let shapes = prj.pages[0].graphics().shapes().to_vec();
    assert_eq!(shapes.len(), 1);
    assert!(shapes[0].a.same(p(40.0, 40.0)) && (shapes[0].b.x - 40.0).abs() < 0.01 && (shapes[0].b.y + 10.0).abs() < 0.01, "{:?}", shapes[0]);
    assert!(ed.dynamic.typing.is_none() && ed.tool == Tool::Line);
}

#[test]
fn wires_go_on_from_one_length_typed_to_the_next() {
    let (ctx, mut ed, mut prj) = drawing(Tool::Wire);
    // All in one frame, as a slow frame gives it.
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("2"), text("0"), key(Key::Enter)]);
    assert_eq!(prj.pages[0].wires.len(), 1);
    assert!(prj.pages[0].wires[0].b.same(p(60.0, 40.0)) || prj.pages[0].wires[0].a.same(p(60.0, 40.0)), "{:?}", prj.pages[0].wires);
    // The next begins in the frame after an Enter that ended the field.
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("12")]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("8")]);
    assert_eq!(ed.dynamic.typing.as_deref(), Some("8"));
    let end = prj.pages[0].wires.iter().flat_map(|w| [w.a.x, w.b.x]).fold(0.0, f32::max);
    assert!((end - 72.0).abs() < 0.01, "{:?}", prj.pages[0].wires);
}

#[test]
fn escape_and_a_click_end_the_field_and_not_the_shape() {
    let (ctx, mut ed, mut prj) = drawing(Tool::Rect);
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("4")]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Escape)]);
    assert!(ed.dynamic.typing.is_none() && ed.pts.len() == 1);
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("4")]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("0")]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Escape)]);
    assert!(ed.dynamic.typing.is_none() && ed.pts.len() == 1, "also later than its first frame");
    // Tab right after the first digit stays in the field.
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("4")]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Tab)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("2")]);
    assert_eq!(ed.dynamic.typing.as_deref(), Some("4 2"));
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Escape)]);
    assert!(ed.pts.len() == 1);
    // With the field closed Esc is the page's again.
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Escape)]);
    assert!(ed.pts.is_empty());
    ed.typed = Some(p(40.0, 40.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    // No point: it is said, and the text stays to be corrected.
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("4x")]);
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    assert!(out.message.is_some() && ed.dynamic.typing.as_deref() == Some("4x"));
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    // The keys of the page stay with the field.
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Backspace)]);
    assert_eq!(ed.dynamic.typing.as_deref(), Some("4"));
    click(&mut ed, &ctx, &mut prj, 0, p(80.0, 60.0));
    assert!(ed.dynamic.typing.is_none());
    let shapes = prj.pages[0].graphics().shapes().to_vec();
    assert!(shapes.len() == 1 && shapes[0].b.same(p(80.0, 60.0)), "the click counts: {shapes:?}");
}

#[test]
fn digits_stay_with_the_page_where_nothing_waits_for_a_point() {
    let (ctx, mut ed, mut prj) = drawing(Tool::Line);
    // A character with a command of the user is no entry.
    ed.shortcuts.set("fit_page", vec![crate::shortcuts::Shortcut::parse("5").unwrap()]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("5")]);
    assert!(ed.dynamic.typing.is_none());
    ed.dynamic.on = false;
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("6")]);
    assert!(ed.dynamic.typing.is_none(), "switched off");
    ed.dynamic.on = true;
    ed.set_tool(Tool::Select);
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("6")]);
    assert!(ed.dynamic.typing.is_none(), "the pointer waits for no point");
    ed.set_tool(Tool::Line);
    prj.pages[0].locked = true;
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("6")]);
    assert!(ed.dynamic.typing.is_none(), "a released page");
    // The setting goes along to a second page.
    ed.dynamic.on = false;
    assert!(!ed.for_second_page().dynamic.on);
}

#[test]
fn a_minus_typed_over_the_page_opens_the_field() {
    let (ctx, mut ed, mut prj) = drawing(Tool::Line);
    frame(&mut ed, &ctx, &mut prj, 0, vec![text("-")]);
    assert_eq!(ed.dynamic.typing.as_deref(), Some("-"));
}

#[test]
fn the_corner_tool_draws_a_device_box_of_any_shape() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::DeviceBoxOutline);
    assert!(ed.hint().contains("corners of the device box"), "{}", ed.hint());
    for q in [p(40.0, 40.0), p(120.0, 40.0), p(120.0, 80.0), p(80.0, 80.0), p(80.0, 120.0), p(40.0, 120.0), p(40.0, 40.0)] {
        click(&mut ed, &ctx, &mut prj, 0, q);
    }
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    let b = prj.pages[0].symbols[0].clone();
    assert_eq!((b.sym.as_str(), b.tag.as_str(), b.outline.len()), ("devbox", "-A1", 6));
    assert_eq!(ed.selection, BTreeSet::from([b.id]));
    assert!(out.open_properties);
    // Two corners are no box: nothing is added and the reason is told.
    for q in [p(200.0, 40.0), p(240.0, 40.0)] {
        click(&mut ed, &ctx, &mut prj, 0, q);
    }
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Enter)]);
    assert_eq!(prj.pages[0].symbols.len(), 1);
    assert!(out.message.unwrap().contains("at least 3 corners"));
    // It is picked at its outline, not at an edge of its extent.
    ed.set_tool(Tool::Select);
    assert_eq!(ed.hit(&prj, 0, p(80.0, 100.0)), Some(b.id));
    assert_eq!(ed.hit(&prj, 0, p(120.0, 104.0)), None);
    // Its corner grip moves that corner.
    click(&mut ed, &ctx, &mut prj, 0, p(80.0, 100.0));
    drag(&mut ed, &ctx, &mut prj, 0, p(80.0, 80.0), p(60.0, 60.0));
    assert_eq!(openecraft_core::device_boxes::corners(&prj, &prj.pages[0].symbols[0]).unwrap()[3], p(60.0, 60.0));
}

#[test]
fn functions_placed_in_sequence_follow_each_other_and_a_drop_between_leaves_them() {
    let mut prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| p.is_editable() && !p.symbols.is_empty()).unwrap();
    let mut ed = Editor { autoconnect: false, ..Default::default() };
    let of = |symbol: &'static str, pins: &str| PlacePayload { symbol, tag: "-K77".into(), label: String::new(), pins: pins.split('-').map(String::from).collect(), stored: 0 };
    ed.place_in_sequence(vec![of("coil", "A1-A2"), of("no", "13-14"), of("nc", "21-22")]);
    let mut placed = Vec::new();
    for n in 0..3 {
        let Tool::Place(key) = ed.tool.clone() else { panic!("{n} are placed, the tool ended") };
        let mut out = CanvasOutput::default();
        ed.place_at(&mut prj, page, key, &[p(40.0 + 20.0 * n as f32, 200.0)], &mut out);
        placed.push(out.placed.unwrap());
        if n == 0 {
            // A symbol dropped in between is no part of the sequence.
            ed.drop_at(&mut prj, page, &PlacePayload { symbol: "lamp", tag: String::new(), label: String::new(), pins: Vec::new(), stored: 0 }, None, p(40.0, 240.0), &mut CanvasOutput::default());
            assert_eq!(ed.queued(), 1);
        }
    }
    assert_eq!(ed.tool, Tool::Select);
    let found: Vec<(String, String, String)> = placed.iter().map(|id| prj.pages[page].symbols.iter().find(|s| s.id == *id).unwrap()).map(|s| (s.tag.clone(), s.sym.clone(), s.pins.join("-"))).collect();
    let want = [("-K77", "coil", "A1-A2"), ("-K77", "no", "13-14"), ("-K77", "nc", "21-22")].map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()));
    assert_eq!(found, want);
    // A function kept with its data is asked for, and the next one follows it.
    ed.place_in_sequence(vec![PlacePayload { stored: 7, ..of("no", "33-34") }, of("nc", "41-42")]);
    let mut out = CanvasOutput::default();
    ed.place_at(&mut prj, page, "no", &[p(120.0, 200.0)], &mut out);
    assert_eq!((out.place_stored.map(|f| f.function), out.placed, ed.tool.clone()), (Some(7), None, Tool::Place("nc")));
    let mut out = CanvasOutput::default();
    ed.place_at(&mut prj, page, "nc", &[p(140.0, 200.0)], &mut out);
    assert!(out.place_stored.is_none() && out.placed.is_some());
}

#[test]
fn spikes_on_an_outline_do_not_fill_its_notch() {
    // A HATCH drawn over points of the grid, which are spikes of 0.005 mm on its boundary.
    let pts = [(298.0, 179.0), (270.0, 139.0), (270.005, 139.0), (270.0, 139.0), (302.0, 111.0), (302.0, 111.005), (302.0, 111.0), (302.005, 111.0), (302.0, 111.0), (302.0, 110.995), (302.0, 111.0), (246.0, 67.0), (350.0, 87.0), (349.995, 87.0), (350.0, 87.0), (298.0, 179.0), (298.0, 178.995)].map(|(x, y)| p(x, -y));
    assert!(!convex(&pts) && unfit_for_egui(&pts));
    let v: Vec<Pos2> = pts.iter().map(|q| pos2(q.x, q.y)).collect();
    let mesh = fill_mesh(&pts, &v, Color32::WHITE);
    let filled: f32 = mesh.indices.chunks(3).map(|t| {
        let [a, b, c] = [0, 1, 2].map(|k| v[t[k] as usize]);
        ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() / 2.0
    }).sum();
    assert!((filled - 4344.0).abs() < 1.0, "{filled}");
}

/// Outside text mode the tag and the number of a selected terminal are dragged like the tag of a coil.
#[test]
fn the_tag_and_the_number_of_a_selected_terminal_are_dragged_into_place() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: "term".into(), pos: p(100.0, 100.0), tag: "-X1".into(), label: "12".into(), pins: vec!["1".into(), "2".into()], ..Default::default() });
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor { selection: BTreeSet::from([7]), ..Default::default() };
    ready(&mut ed, &ctx, &mut prj);
    let areas = |prj: &Project| text_fields::tag_and_label(prj, 0, &prj.symbol("term").unwrap(), &prj.pages[0].symbols[0]);
    for i in 0..2 {
        // The first drag from the field, the second from the place by hand.
        for hand in [false, true] {
            if hand {
                let s = &mut prj.pages[0].symbols[0];
                s.user_defined = Default::default();
                s.tag_offset = Some(p(-24.0, -8.0));
                s.label_place = Some(openecraft_core::model::TextPlace { offset: p(12.0, 8.0), anchor: Anchor::Left, angle: 0.0 });
            }
            let from = areas(&prj)[i].1.center();
            drag(&mut ed, &ctx, &mut prj, 0, from, from + p(-12.0, 10.0));
            let to = areas(&prj)[i].1.center();
            assert!((to - from).dist(p(-12.0, 10.0)) < 0.6, "{i} {hand}: {from:?} -> {to:?}");
            let s = &prj.pages[0].symbols[0];
            assert_eq!(s.pos, p(100.0, 100.0), "the symbol stays");
            assert_eq!(s.user_defined.is_empty(), hand, "kept where it was placed: {s:?}");
        }
        let s = &mut prj.pages[0].symbols[0];
        (s.tag_offset, s.label_place, s.user_defined) = (None, None, Default::default());
    }
    assert!(ed.texts_left().contains(&7), "a text dropped where it was is cleaned up");
    // Not without the symbol selected.
    ed.selection.clear();
    let at = areas(&prj)[1].1.center();
    assert!(ed.prop_hit(&prj, &Index::build(&prj), 0, at).is_none());
}

/// Six coils at y = 60, 8 mm apart, each with its connection points up and down.
fn six_coils() -> Project {
    let mut prj = Project::default();
    prj.pages[0].symbols = (0..6).map(|i| coil(i + 1, p(100.0 + 8.0 * i as f32, 60.0), &format!("-K{}", i + 1))).collect();
    prj.fix_next_id();
    prj
}

/// Place, tag and label of the symbols `key` of the first page.
fn placed(prj: &Project, key: &str) -> Vec<(P, String, String)> {
    prj.pages[0].symbols.iter().filter(|s| s.sym == key).map(|s| (s.pos, s.tag.clone(), s.label.clone())).collect()
}

#[test]
fn a_drag_with_the_place_tool_places_and_joins_a_row_of_terminals() {
    let mut prj = six_coils();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Place("term"));
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 100.0), p(133.0, 102.0));
    let xs = [100.0, 108.0, 116.0, 124.0, 132.0];
    let want: Vec<_> = xs.iter().enumerate().map(|(i, x)| (p(*x, 100.0), "-X1".to_string(), (i + 1).to_string())).collect();
    assert_eq!(placed(&prj, "term"), want);
    // Each is joined with the coil above it, the sixth coil stays open.
    let mut wires: Vec<(f32, f32, f32, f32)> = prj.pages[0].wires.iter().map(|w| (w.a.x, w.b.x, w.a.y.min(w.b.y), w.a.y.max(w.b.y))).collect();
    wires.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(wires, xs.map(|x| (x, x, 64.0, 96.0)));
    // The tool goes on; a click places one with the next number.
    assert_eq!((ed.tool.clone(), ed.busy()), (Tool::Place("term"), false));
    click(&mut ed, &ctx, &mut prj, 0, p(200.0, 100.0));
    assert_eq!(placed(&prj, "term")[5..], [(p(200.0, 100.0), "-X1".to_string(), "6".to_string())]);
}

#[test]
fn a_row_is_one_step_to_undo() {
    let mut d = Dragged::new(&six_coils());
    d.windows.iter_mut().for_each(|(w, ..)| w.ed.set_tool(Tool::Place("term")));
    let before = d.windows[0].1.prj.to_json();
    d.frame("over the page", false, &[Dragged::moved(p(100.0, 100.0))]);
    d.frame("the press", true, &[Dragged::button(p(100.0, 100.0), true)]);
    for x in [112.0, 124.0] {
        assert!(d.frame("the ghosts", true, &[Dragged::moved(p(x, 100.0))]), "the ghosts follow");
        assert_eq!(d.windows[0].1.prj.to_json(), before, "nothing is placed before the button is let go");
    }
    d.frame("the drop", false, &[Dragged::button(p(124.0, 100.0), false)]);
    d.frame("after the drop", false, &[]);
    for (_, session, _) in &mut d.windows {
        assert_eq!(placed(&session.prj, "term").len(), 4);
        session.undo();
        assert!(placed(&session.prj, "term").is_empty() && session.prj.pages[0].wires.is_empty());
    }
}

#[test]
fn a_row_of_devices_numbers_on_and_contacts_stay_with_their_device() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Place("coil"));
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 60.0), p(132.0, 60.0));
    let tags = |prj: &Project, key: &str| placed(prj, key).into_iter().map(|s| s.1).collect::<Vec<_>>();
    assert_eq!(tags(&prj, "coil"), ["-K1", "-K2", "-K3"]);
    // Contacts of -K1, down the page: joined with each other.
    ed.set_tool(Tool::Place("no"));
    ed.place_tag = Some("-K1".into());
    drag(&mut ed, &ctx, &mut prj, 0, p(200.0, 60.0), p(200.0, 92.0));
    assert_eq!(tags(&prj, "no"), ["-K1"; 3]);
    let pins: Vec<_> = prj.pages[0].symbols.iter().filter(|s| s.sym == "no").map(|s| s.pins.join("/")).collect();
    assert_eq!(pins, ["13/14", "23/24", "33/34"]);
    assert_eq!(prj.pages[0].wires.len(), 2);
    // A device placed for a tag gives it to the first only; the next free number was counted for it.
    ed.set_tool(Tool::Place("coil"));
    ed.place_tag = Some("-K9".into());
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 160.0), p(116.0, 160.0));
    assert_eq!((tags(&prj, "coil")[3..].to_vec(), ed.place_tag.as_deref()), (vec!["-K9".to_string(), "-K5".to_string()], Some("-K9")));
}

/// A project opened anew: no device was placed that the contacts could go to.
#[test]
fn a_row_of_contacts_or_terminals_is_of_one_device_or_strip() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Place("no"));
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 60.0), p(132.0, 60.0));
    let row: Vec<_> = prj.pages[0].symbols.iter().map(|s| (s.tag.as_str(), s.pins.join("/"))).collect();
    assert_eq!(row, [("-K1", "13/14".to_string()), ("-K1", "23/24".to_string()), ("-K1", "33/34".to_string())]);
    assert_eq!(ed.place_tag, None);
    // The next row is of a device of its own, as two clicks are.
    drag(&mut ed, &ctx, &mut prj, 0, p(200.0, 60.0), p(216.0, 60.0));
    assert!(prj.pages[0].symbols[3..].iter().all(|s| s.tag == "-K2"));
    // A strip given numbers on in itself, not in the one placed last.
    ed.set_tool(Tool::Place("term"));
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 120.0), p(116.0, 120.0));
    ed.place_tag = Some("-X9".into());
    drag(&mut ed, &ctx, &mut prj, 0, p(200.0, 120.0), p(208.0, 120.0));
    let strip: Vec<_> = placed(&prj, "term")[3..].iter().map(|s| (s.1.clone(), s.2.clone())).collect();
    assert_eq!(strip, [("-X9".to_string(), "1".to_string()), ("-X9".to_string(), "2".to_string())]);
    // With a search direction each contact takes the device above it, the last one that of the first.
    prj.pages[0].values.insert(ops::PAGE_SEARCH_DIRECTION.into(), "Up".into());
    prj.pages[0].symbols = vec![coil(900, p(100.0, 60.0), "-K7"), coil(901, p(116.0, 60.0), "-K8")];
    prj.fix_next_id();
    ed.place_tag = None;
    ed.set_tool(Tool::Place("no"));
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 160.0), p(132.0, 160.0));
    assert_eq!(placed(&prj, "no").into_iter().map(|s| s.1).collect::<Vec<_>>(), ["-K7", "-K8", "-K7"]);
}

#[test]
fn a_row_of_plc_cards_or_channels_takes_new_cards() {
    let mut prj = Project::default();
    *prj.symbols = plc_symbols();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    let (card, channel) = (prj.symbol("user:card").unwrap().key, prj.symbol("user:c0").unwrap().key);
    ed.set_tool(Tool::Place(card));
    ed.place_tag = Some("-K5".into());
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 60.0), p(116.0, 60.0));
    let tags = |prj: &Project, from: usize| prj.pages[0].symbols[from..].iter().map(|s| s.tag.clone()).collect::<Vec<_>>();
    let cards = tags(&prj, 0);
    assert!(cards.len() == 2 && cards[0] == "-K5" && cards[1] != "-K5", "{cards:?}");
    // Two channels on a card: the third goes to the next one.
    ed.set_tool(Tool::Place(channel));
    ed.place_tag = Some("-K20".into());
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 120.0), p(132.0, 120.0));
    let row = tags(&prj, 2);
    assert!(row.len() == 3 && row[..2] == ["-K20", "-K20"] && row[2] != "-K20", "{row:?}");
    assert_eq!(prj.pages[0].symbols[2..].iter().map(|s| s.sym.as_str()).collect::<Vec<_>>(), ["user:c0", "user:c1", "user:c0"]);
}

/// A PLC card in one symbol, and one of two channels with a symbol each.
fn plc_symbols() -> Vec<openecraft_core::symlib::UserSymbol> {
    use openecraft_core::symbols::{PlcChannel, PlcChannelDef};
    use openecraft_core::symlib::UserSymbol;
    let symbol = |key: &str| UserSymbol { key: format!("user:{key}"), letter: "K".into(), func: Func::Plc, ..Default::default() };
    let channel = |index: u16| UserSymbol {
        plc_channel: Some(PlcChannel { family: "two".into(), input: true, index, designation: String::new(), address: String::new(), function_text: String::new(), analog: None, digital_terminal: None }),
        ..symbol(&format!("c{index}"))
    };
    let card = UserSymbol { plc_channels: vec![PlcChannelDef { key: "c0".into(), input: Some(true), ..Default::default() }], ..symbol("card") };
    vec![card, channel(0), channel(1)]
}

#[test]
fn a_turned_row_runs_down_and_each_wire_across_it_takes_a_symbol() {
    let mut prj = Project::default();
    for (id, y) in [(1, 100.0), (2, 108.0), (3, 116.0)] {
        prj.pages[0].wires.push(Wire { id, a: p(40.0, y), b: p(200.0, y), ..Default::default() });
    }
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Place("term"));
    (ed.place_rot, ed.place_mirror) = (1, true);
    drag(&mut ed, &ctx, &mut prj, 0, p(120.0, 100.0), p(120.0, 116.0));
    assert_eq!(placed(&prj, "term").iter().map(|s| s.0).collect::<Vec<_>>(), [100.0, 108.0, 116.0].map(|y| p(120.0, y)));
    assert!(prj.pages[0].symbols.iter().all(|s| s.rot == 1 && s.mirror));
    assert_eq!(prj.pages[0].wires.len(), 6, "every wire is cut: {:?}", prj.pages[0].wires);
}

#[test]
fn a_symbol_on_a_taken_point_is_refused_alone_and_in_a_row() {
    let mut prj = six_coils();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Place("term"));
    let before = prj.to_json();
    let at = ed.w2s(SCREEN, p(100.0, 60.0));
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(at)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(at, true)]);
    let out = frame(&mut ed, &ctx, &mut prj, 0, vec![button(at, false)]);
    assert!(out.message.is_some_and(|m| m.contains("-K1")) && out.placed.is_none());
    assert_eq!(prj.to_json(), before);
    // The third of the row lies on -K1.
    drag(&mut ed, &ctx, &mut prj, 0, p(84.0, 60.0), p(100.0, 60.0));
    assert_eq!(prj.to_json(), before, "no part of the row is placed");
    // Beside it, the row ends before.
    drag(&mut ed, &ctx, &mut prj, 0, p(84.0, 60.0), p(92.0, 60.0));
    assert_eq!(placed(&prj, "term").len(), 2);
}

#[test]
fn escape_ends_the_row_and_keeps_the_tool() {
    let mut prj = six_coils();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Place("term"));
    let (from, to) = (ed.w2s(SCREEN, p(100.0, 100.0)), ed.w2s(SCREEN, p(132.0, 100.0)));
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(from, true)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(to)]);
    assert!(ed.busy());
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Escape)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(from)]);
    frame(&mut ed, &ctx, &mut prj, 0, vec![button(from, false)]);
    assert!(placed(&prj, "term").is_empty() && prj.pages[0].wires.is_empty());
    assert_eq!((ed.tool.clone(), ed.busy()), (Tool::Place("term"), false));
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Escape)]);
    assert_eq!(ed.tool, Tool::Select);
}

#[test]
fn a_row_ends_at_the_edge_of_the_page_and_places_nothing_on_a_released_one() {
    let mut prj = six_coils();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Place("term"));
    prj.pages[0].locked = true;
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 100.0), p(132.0, 100.0));
    assert!(placed(&prj, "term").is_empty() && !ed.busy());
    prj.pages[0].locked = false;
    let width = ed.frame.width();
    drag(&mut ed, &ctx, &mut prj, 0, p(width - 20.0, 100.0), p(width + 12.0, 100.0));
    let row = placed(&prj, "term");
    assert!(row.len() == 3 && row.iter().all(|s| s.0.x < width), "{row:?}");
}

#[test]
fn a_function_or_part_that_is_placed_once_makes_no_row() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Place("coil"));
    ed.place_once = Some((String::new(), Vec::new()));
    drag(&mut ed, &ctx, &mut prj, 0, p(100.0, 100.0), p(180.0, 100.0));
    assert_eq!(placed(&prj, "coil").iter().map(|s| s.0).collect::<Vec<_>>(), [p(100.0, 100.0)]);
    assert_eq!(ed.tool, Tool::Select);
}

#[test]
fn a_pump_dropped_on_a_pipe_turns_to_its_flow() {
    // The pipe leads left, to the suction port of a pump.
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: "pid_pump".into(), pos: p(60.0, 100.0), rot: 2, tag: "-GP1".into(), pins: vec!["S".into(), "P".into()], ..Default::default() });
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a: p(68.0, 100.0), b: p(240.0, 100.0), ..Default::default() });
    let mut ed = Editor::default();
    let mut out = CanvasOutput::default();
    ed.drop_at(&mut prj, 0, &PlacePayload { symbol: "pid_pump", tag: String::new(), label: String::new(), pins: Vec::new(), stored: 0 }, None, p(160.0, 100.0), &mut out);
    let s = prj.pages[0].symbols.last().unwrap();
    assert_eq!((Some(s.id), s.rot), (out.placed, 2));
    assert_eq!(prj.pages[0].wires.len(), 3, "cut, with the step to the outlet: {:?}", prj.pages[0].wires);
    // The tool does the same.
    let ctx = egui::Context::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Place("pid_check_valve"));
    click(&mut ed, &ctx, &mut prj, 0, p(108.0, 100.0));
    assert_eq!(prj.pages[0].symbols.last().unwrap().rot, 2);
}

#[test]
fn ctrl_click_adds_to_the_selection_and_takes_out_of_it() {
    let mut prj = Project::default();
    for (id, y) in [(5, 60.0), (6, 100.0), (7, 160.0)] {
        prj.pages[0].wires.push(Wire { id, a: p(40.0, y), b: p(60.0, y), ..Default::default() });
    }
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    click(&mut ed, &ctx, &mut prj, 0, p(50.0, 60.0));
    click_with(&mut ed, &ctx, &mut prj, p(50.0, 100.0), Modifiers::COMMAND);
    assert_eq!(ed.selection, BTreeSet::from([5, 6]));
    // A click beside everything keeps what is selected.
    click_with(&mut ed, &ctx, &mut prj, p(150.0, 130.0), Modifiers::COMMAND);
    assert_eq!(ed.selection, BTreeSet::from([5, 6]));
    click_with(&mut ed, &ctx, &mut prj, p(50.0, 60.0), Modifiers::COMMAND);
    assert_eq!(ed.selection, BTreeSet::from([6]));
    drag_with(&mut ed, &ctx, &mut prj, 0, p(30.0, 140.0), p(70.0, 180.0), Modifiers::COMMAND);
    assert_eq!(ed.selection, BTreeSet::from([6, 7]));
}

#[test]
fn incoming_and_outgoing_points_with_arrows_to_the_right_connect() {
    let mut prj = Project::default();
    prj.pages.push(openecraft_core::model::Page::default());
    let page = prj.pages.len() - 1;
    let mut editor = Editor { autoconnect: true, ..Default::default() };
    // Turned for the symbol before; the arrow of a point starts to the right.
    editor.place_rot = 2;
    editor.set_tool(Tool::Place(interruption::POINT));
    assert!(editor.places_point() && editor.place_outgoing);
    editor.next_routing();
    assert!(!editor.place_outgoing);
    let mut out = CanvasOutput::default();
    editor.place_at(&mut prj, page, interruption::POINT, &[p(40.0, 40.0)], &mut out);
    editor.next_routing();
    editor.place_at(&mut prj, page, interruption::POINT, &[p(200.0, 40.0)], &mut out);
    let types: Vec<_> = prj.pages[page].symbols.iter().map(|s| references::chain_direction(&prj, s)).collect();
    assert_eq!(types, [Some(false), Some(true)]);
    let away: Vec<f32> = prj.pages[page].symbols.iter().map(|s| p(0.0, 1.0).transform(s.rot, s.mirror).x).collect();
    assert!(away[0] < -0.5 && away[1] > 0.5, "{away:?}");
    let [wire] = &prj.pages[page].wires[..] else { panic!("{:?}", prj.pages[page].wires) };
    assert_eq!((wire.a.x.min(wire.b.x), wire.a.x.max(wire.b.x)), (40.0, 200.0));
}

/// #2567: with the whole page in view the grid was too fine to be drawn at all.
#[test]
fn the_grid_of_a_page_zoomed_out_is_coarser_and_stays_on_the_page() {
    let mut prj = Project::default();
    let ctx = egui::Context::default();
    let mut ed = Editor { grid: 4.0, ..Default::default() };
    ready(&mut ed, &ctx, &mut prj);
    for (zoom, step) in [(3.0, 12.0), (1.0, 8.0), (0.5, 8.0)] {
        (ed.zoom, ed.offset) = (zoom, vec2(20.0, 20.0));
        let (idx, an) = (Index::build(&prj), Analysis::build(&prj));
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(&mut prj), 0, &idx, &an);
        });
        out.textures_delta.clear();
        let grid = out.shapes.iter().find_map(|s| if let EShape::Mesh(m) = &s.shape { Some(m.clone()) } else { None }).expect("a grid");
        let dots: Vec<Pos2> = grid.vertices.chunks(4).map(|v| v[0].pos + (v[3].pos - v[0].pos) / 2.0).collect();
        assert!((dots[1].y - dots[0].y - step).abs() < 0.01, "zoom {zoom}: {} apart", dots[1].y - dots[0].y);
        let page = Rect::from_min_size(dots[0], vec2(ed.frame.width(), ed.frame.height()) * zoom).expand(0.1);
        assert!(dots.iter().all(|q| page.contains(*q)), "zoom {zoom}: only on the page");
    }
}

/// The outlines of the copies the frame with the pointer at `at` draws, and how many shapes it draws in all.
fn copies_shown(ed: &mut Editor, ctx: &egui::Context, prj: &mut Project, at: Pos2) -> (usize, usize) {
    let (idx, an) = (Index::build(prj), Analysis::build(prj));
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))), events: vec![Event::PointerMoved(at)], ..Default::default() };
    let mut out = ctx.run_ui(input, |ui| {
        ed.ui(ui, &mut openecraft_core::engine::CopyOnWrite::direct(prj), 0, &idx, &an);
    });
    out.textures_delta.clear();
    let stroke = |c: Color32| [true, false].map(|dark| Palette::on_ui(dark).ghost.gamma_multiply(0.5)).contains(&c);
    (out.shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::Rect(r) if stroke(r.stroke.color))).count(), out.shapes.len())
}

fn hang_copies(ed: &mut Editor, prj: &Project, items: BTreeSet<u64>, count: usize) {
    ed.set_tool(Tool::Insert);
    ed.insert = Some(ops::copy(&prj.pages[0], &items));
    ed.insert_copies = Some((items, count));
}

#[test]
fn copies_hang_on_the_pointer_until_a_click_gives_their_distance() {
    let (mut prj, _) = coil_with_wire();
    let before = prj.clone();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    let items = BTreeSet::from([7, 9]);
    hang_copies(&mut ed, &prj, items.clone(), 3);
    assert!(ed.hint().contains("first copy"));
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    let at = |ed: &Editor, q: P| ed.w2s(SCREEN, q);
    // The top left corner of the items is at 100 / 40: 21 / 9 further snaps to 20 / 8.
    let to = at(&ed, p(121.0, 49.0));
    assert_eq!(copies_shown(&mut ed, &ctx, &mut prj, to).0, 3, "every copy is previewed");
    // On the items themselves there is no distance: the copies go on hanging.
    let own = at(&ed, p(100.0, 40.0));
    let click = |ed: &mut Editor, prj: &mut Project, at: Pos2| {
        frame(ed, &ctx, prj, 0, vec![Event::PointerMoved(at), button(at, true)]);
        frame(ed, &ctx, prj, 0, vec![button(at, false)])
    };
    assert_eq!(click(&mut ed, &mut prj, own).place_copies, None);
    assert!(ed.insert_copies.is_some());
    let asked = click(&mut ed, &mut prj, to).place_copies;
    assert_eq!(asked, Some(PlaceCopies { items, count: 3, by: p(20.0, 8.0) }));
    assert_eq!((ed.tool.clone(), ed.insert.is_none(), ed.insert_copies.is_none()), (Tool::Select, true, true));
    assert_eq!(prj, before, "the application makes the copies");
}

#[test]
fn escape_a_right_click_undo_and_another_page_end_the_hanging_copies() {
    let (mut prj, _) = coil_with_wire();
    let before = prj.clone();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    let at = pos2(600.0, 400.0);
    for way in 0..5 {
        hang_copies(&mut ed, &prj, BTreeSet::from([7]), 2);
        frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(at)]);
        assert_eq!(ed.tool, Tool::Insert);
        match way {
            0 => drop(frame(&mut ed, &ctx, &mut prj, 0, vec![Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }])),
            1 => {
                frame(&mut ed, &ctx, &mut prj, 0, vec![secondary_button(at, true, Modifiers::NONE)]);
                frame(&mut ed, &ctx, &mut prj, 0, vec![secondary_button(at, false, Modifiers::NONE)]);
            }
            2 => ed.cancel(),
            3 => ed.leave_page(),
            _ => {
                let mut second = ed.for_second_page();
                ed.hand_over(&mut second);
                assert_eq!((second.tool.clone(), second.insert_copies.is_none()), (Tool::Select, true));
            }
        }
        assert_eq!((ed.tool.clone(), ed.insert_copies.is_none()), (Tool::Select, true), "way {way}");
    }
    assert_eq!(prj, before);
}

#[test]
fn duplicates_are_placed_one_after_the_other_until_escape_or_a_right_click() {
    let (mut prj, _) = coil_with_wire();
    let clip = ops::copy_with_data(&prj, 0, &BTreeSet::from([7, 9]));
    let places = [p(200.0, 40.0), p(260.0, 40.0)];
    let mut pasted = prj.clone();
    for at in places {
        ops::paste(&mut pasted, 0, &clip, at);
    }
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    let hang = |ed: &mut Editor| {
        ed.set_tool(Tool::Insert);
        ed.insert = Some(clip.clone());
        ed.insert_again = true;
    };
    let click = |ed: &mut Editor, prj: &mut Project, q: P| {
        let at = ed.w2s(SCREEN, q);
        frame(ed, &ctx, prj, 0, vec![Event::PointerMoved(at), button(at, true)]);
        frame(ed, &ctx, prj, 0, vec![button(at, false)]);
    };
    hang(&mut ed);
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    for at in places {
        click(&mut ed, &mut prj, at);
        assert_eq!((ed.tool.clone(), ed.insert.is_some()), (Tool::Insert, true), "the next one hangs");
    }
    assert_eq!(prj.pages[0].symbols, pasted.pages[0].symbols, "as an ordinary paste");
    assert_eq!(prj.pages[0].symbols.iter().map(|s| &s.tag).collect::<BTreeSet<_>>().len(), 3, "each with its own tag");
    // The second click of a double click puts none onto the one just placed.
    click(&mut ed, &mut prj, places[1]);
    assert_eq!(prj.pages[0].symbols.len(), 3);
    // Undo and another page leave them hanging; on a second page they go along.
    ed.cancel();
    ed.leave_page();
    assert!(ed.tool == Tool::Insert && ed.insert_again);
    let mut second = ed.for_second_page();
    ed.hand_over(&mut second);
    assert_eq!((second.tool.clone(), second.insert_again, ed.tool.clone(), ed.insert_again), (Tool::Insert, true, Tool::Select, false));
    let at = pos2(600.0, 400.0);
    for right_click in [false, true] {
        hang(&mut ed);
        if right_click {
            frame(&mut ed, &ctx, &mut prj, 0, vec![Event::PointerMoved(at), secondary_button(at, true, Modifiers::NONE)]);
            frame(&mut ed, &ctx, &mut prj, 0, vec![secondary_button(at, false, Modifiers::NONE)]);
        } else {
            frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Escape)]);
        }
        assert_eq!((ed.tool.clone(), ed.insert_again), (Tool::Select, false), "right click: {right_click}");
    }
    assert_eq!(prj.pages[0].symbols.len(), 3);
}

#[test]
fn many_copies_of_a_large_selection_show_as_outlines() {
    let mut prj = Project::default();
    for i in 0..2_000 {
        let x = 40.0 + (i % 50) as f32;
        let y = 40.0 + (i / 50) as f32;
        prj.pages[0].wires.push(Wire { id: 100 + i, a: p(x, y), b: p(x, y + 0.5), ..Default::default() });
    }
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    hang_copies(&mut ed, &prj, (100..2_100).collect(), 100);
    frame(&mut ed, &ctx, &mut prj, 0, vec![]);
    let near = ed.w2s(SCREEN, p(48.0, 40.0));
    let (boxes, shapes) = copies_shown(&mut ed, &ctx, &mut prj, near);
    // The copies beyond the right edge of the canvas are not drawn.
    assert!((40..60).contains(&boxes), "{boxes}");
    assert!((4_000..12_000).contains(&shapes), "two copies with their wires, the rest as outlines: {shapes}");
}

#[test]
fn delete_takes_the_dimension_selected_then_the_view() {
    use openecraft_core::model::{DimKind, DimRef, DimSide, FaceDim, FaceView};
    use openecraft_core::panel::Face;
    let mut prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let dim = FaceDim { kind: DimKind::Horizontal, a: [0.0, 0.0], b: [300.0, 0.0], offset: 12.0, ..FaceDim::default() };
    let plate = FaceView { face: Face::Plate, at: [120.0, 110.0], scale: 10.0, overall: true, dims: vec![dim], ..FaceView::default() };
    prj.pages[page].mounting_views = vec![plate, FaceView { face: Face::Roof, at: [260.0, 60.0], scale: 10.0, ..FaceView::default() }];
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    let r = render::placed_view_rects(&prj, page)[0];
    let delete = |ed: &mut Editor, prj: &mut Project| {
        frame(ed, &ctx, prj, page, vec![Event::Key { key: Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::default() }]);
    };
    click(&mut ed, &ctx, &mut prj, page, p(r.min.x + 5.0, r.min.y - 19.0));
    assert_eq!(ed.selected_dimension(&prj, page), Some((0, DimRef::Own(0))));
    delete(&mut ed, &mut prj);
    assert!(prj.pages[page].mounting_views.len() == 2 && prj.pages[page].mounting_views[0].dims.is_empty());
    // The overall height is one too; dragged over the view it stands at the other side.
    let on = p(r.min.x - 6.0, r.min.y + 5.0);
    drag(&mut ed, &ctx, &mut prj, page, on, p(r.max.x + 9.0, on.y));
    let height = prj.pages[page].mounting_views[0].overall_height.clone();
    assert!(height.side == Some(DimSide::Far) && (height.offset.unwrap() - 9.0).abs() < 0.6, "{height:?}");
    delete(&mut ed, &mut prj);
    let v = &prj.pages[page].mounting_views[0];
    assert!(v.overall && v.overall_height.side == Some(DimSide::None) && v.overall_width.side.is_none());
    click(&mut ed, &ctx, &mut prj, page, r.center());
    assert_eq!((ed.selected_view(&prj, page), ed.selected_dimension(&prj, page)), (Some(0), None));
    delete(&mut ed, &mut prj);
    assert!(prj.pages[page].mounting_views.len() == 1 && prj.pages[page].mounting_views[0].face == Face::Roof);
}

#[test]
fn a_mounting_layout_page_takes_texts_and_graphics_but_no_symbols() {
    use openecraft_core::model::FaceView;
    use openecraft_core::panel::Face;
    let mut prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    prj.pages[page].mounting_views = vec![FaceView { face: Face::Plate, at: [120.0, 110.0], scale: 10.0, ..FaceView::default() }];
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    let c = render::placed_view_rects(&prj, page)[0].center();
    ed.set_tool(Tool::Line);
    click(&mut ed, &ctx, &mut prj, page, c - p(20.0, 0.0));
    click(&mut ed, &ctx, &mut prj, page, c + p(20.0, 0.0));
    assert_eq!(prj.pages[page].graphics().shapes().len(), 1);
    // Over the view the line is taken first; the view stays.
    ed.set_tool(Tool::Select);
    let views = prj.pages[page].mounting_views.clone();
    click(&mut ed, &ctx, &mut prj, page, c + p(10.0, 0.0));
    assert!(ed.selection.len() == 1 && ed.selected_view(&prj, page).is_none());
    drag(&mut ed, &ctx, &mut prj, page, c + p(10.0, 0.0), c + p(10.0, 15.0));
    assert_eq!(prj.pages[page].mounting_views, views);
    click(&mut ed, &ctx, &mut prj, page, c - p(0.0, 20.0));
    assert!(ed.selection.is_empty() && ed.selected_view(&prj, page) == Some(0));
    ed.set_tool(Tool::Place("no_contact"));
    click(&mut ed, &ctx, &mut prj, page, c);
    ed.set_tool(Tool::Wire);
    drag(&mut ed, &ctx, &mut prj, page, c, c + p(20.0, 0.0));
    assert!(prj.pages[page].symbols.is_empty() && prj.pages[page].wires.is_empty());
}

#[test]
fn ctrl_selects_several_views_or_dimensions_of_a_mounting_layout_page() {
    use openecraft_core::model::{DimKind, DimRef, FaceDim, FaceView};
    use openecraft_core::panel::Face;
    let mut prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let dim = |offset| FaceDim { kind: DimKind::Horizontal, a: [0.0, 0.0], b: [300.0, 0.0], offset, ..FaceDim::default() };
    let plate = FaceView { face: Face::Plate, at: [120.0, 110.0], scale: 10.0, dims: vec![dim(12.0), dim(24.0)], ..FaceView::default() };
    let roof = FaceView { face: Face::Roof, at: [260.0, 60.0], scale: 10.0, ..FaceView::default() };
    prj.pages[page].mounting_views = vec![plate, roof.clone(), FaceView { at: [260.0, 160.0], ..roof }];
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    frame(&mut ed, &ctx, &mut prj, page, vec![]);
    let ctrl = Modifiers::COMMAND | Modifiers::CTRL;
    let add = |ed: &mut Editor, prj: &mut Project, q: P| {
        let at = ed.w2s(SCREEN, q);
        let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: ctrl };
        for event in [Event::PointerMoved(at), press(true), press(false), Event::PointerMoved(at + vec2(300.0, 0.0))] {
            frame_with(ed, &ctx, prj, page, vec![event], ctrl);
        }
    };
    let r = render::placed_view_rects(&prj, page);
    click(&mut ed, &ctx, &mut prj, page, r[1].center());
    add(&mut ed, &mut prj, r[2].center());
    assert_eq!(ed.selected_items(&prj, page), [(2, None), (1, None)], "the one clicked last comes first");
    add(&mut ed, &mut prj, r[2].center());
    assert_eq!(ed.selected_items(&prj, page), [(1, None)]);
    // A dimension starts a selection of its own.
    add(&mut ed, &mut prj, p(r[0].min.x + 5.0, r[0].min.y - 19.0));
    add(&mut ed, &mut prj, p(r[0].min.x + 5.0, r[0].min.y - 31.0));
    assert_eq!(ed.selected_items(&prj, page), [(0, Some(DimRef::Own(1))), (0, Some(DimRef::Own(0)))]);
    assert!(ed.views_without_selected(&prj, page).unwrap()[0].dims.is_empty());
    ed.select_view_items(prj.pages[page].id, &[(1, None), (2, None)]);
    assert_eq!(ed.views_without_selected(&prj, page).unwrap().len(), 1);
    click(&mut ed, &ctx, &mut prj, page, r[1].center());
    assert_eq!(ed.selected_items(&prj, page), [(1, None)], "a click without Ctrl selects one");
}

/// #2756: on a cover sheet with its own layout the mouse and the keys draw, move and delete; the built-in one stays as it is.
#[test]
fn a_cover_sheet_with_its_own_layout_is_drawn_on() {
    let mut prj = demo_project();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    ed.set_tool(Tool::Rect);
    drag(&mut ed, &ctx, &mut prj, 0, p(40.0, 40.0), p(80.0, 60.0));
    assert!(prj.pages[0].graphics().shapes().is_empty(), "the built-in layout");
    openecraft_core::cover::edit_layout(&mut prj, 0).unwrap();
    let frame_box = prj.pages[0].graphics().shapes()[0].id;
    ed.cancel();
    ed.set_tool(Tool::Rect);
    click(&mut ed, &ctx, &mut prj, 0, p(40.0, 40.0));
    click(&mut ed, &ctx, &mut prj, 0, p(80.0, 60.0));
    assert_eq!(prj.pages[0].graphics().shapes().len(), 2);
    ed.cancel();
    ed.set_tool(Tool::Select);
    let title = prj.pages[0].texts.iter().find(|t| t.text == "{project}").unwrap().clone();
    drag(&mut ed, &ctx, &mut prj, 0, title.pos, title.pos + p(0.0, 20.0));
    let y = prj.pages[0].texts.iter().find(|t| t.id == title.id).unwrap().pos.y;
    assert!((y - title.pos.y - 20.0).abs() < 4.0, "moved from {} to {y}", title.pos.y);
    ed.selection = [frame_box].into();
    frame(&mut ed, &ctx, &mut prj, 0, vec![key(Key::Delete)]);
    assert!(prj.pages[0].graphics().shapes().iter().all(|s| s.id != frame_box));
}

/// Three wires with a cable definition line (id 30) over the first two, seen and selected.
fn cable_line() -> (Project, Editor, egui::Context) {
    let mut prj = Project::default();
    for (id, x) in [(100, 40.0), (101, 48.0), (102, 56.0)] {
        prj.pages[0].wires.push(Wire { id, a: p(x, 40.0), b: p(x, 100.0), ..Default::default() });
    }
    prj.cables.push(Cable { id: 90, tag: "-W1".into(), cores: "BN BU GNYE".into(), ..Default::default() });
    prj.fix_next_id();
    let id = cabledef::add(&mut prj, 0, p(36.0, 72.0), p(52.0, 72.0), "-W1");
    let mut ed = Editor { selection: BTreeSet::from([id]), ..Default::default() };
    let ctx = egui::Context::default();
    ready(&mut ed, &ctx, &mut prj);
    (prj, ed, ctx)
}

#[test]
fn the_text_of_a_cable_definition_line_is_dragged_without_the_line() {
    let (mut prj, mut ed, ctx) = cable_line();
    let before = prj.clone();
    let at = render::cable_def_text_bounds(&prj, &prj.pages[0], &prj.pages[0].cable_defs[0])[0].center();
    drag(&mut ed, &ctx, &mut prj, 0, at, at + p(20.0, 12.0));
    let def = prj.pages[0].cable_defs[0].clone();
    assert!(def.text_offset.dist(p(20.0, 12.0)) < 3.0, "{:?}", def.text_offset);
    prj.pages[0].cable_defs[0].text_offset = P::default();
    assert_eq!(prj, before, "nothing else moved");
}

#[test]
fn dragging_the_end_of_a_cable_definition_line_assigns_the_wire_it_reaches() {
    let (mut prj, mut ed, ctx) = cable_line();
    drag(&mut ed, &ctx, &mut prj, 0, p(52.0, 72.0), p(60.0, 72.0));
    let def = &prj.pages[0].cable_defs[0];
    assert_eq!((def.a, def.b), (p(36.0, 72.0), p(60.0, 72.0)));
    assert_eq!(prj.pages[0].wires.iter().map(|w| w.core.as_str()).collect::<Vec<_>>(), ["BN", "BU", "GNYE"]);
}

#[test]
fn a_moved_shield_is_dragged_by_its_grip_and_clicked_at_its_outline() {
    let (mut prj, mut ed, ctx) = cable_line();
    prj.pages[0].cable_defs[0].shield = true;
    ready(&mut ed, &ctx, &mut prj);
    let before = prj.clone();
    drag(&mut ed, &ctx, &mut prj, 0, p(44.0, 72.0), p(44.0, 88.0));
    let def = prj.pages[0].cable_defs[0].clone();
    assert_eq!((def.a, def.b, def.shield_offset), (p(36.0, 72.0), p(52.0, 72.0), p(0.0, 16.0)));
    assert_eq!(prj.pages[0].wires, before.pages[0].wires);
    // Zoomed in, so that the wire beside it is out of reach of the click.
    ed.zoom = 8.0;
    let at = def.shield_outline()[0];
    assert_eq!(ed.hit(&prj, 0, at), Some(def.id));
    assert_ne!(ed.hit(&before, 0, at), Some(def.id));
}

#[test]
fn a_cross_reference_of_a_cable_line_leads_to_the_line_on_the_other_page() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    prj.cables.push(openecraft_core::model::Cable { id: 90, tag: "-W1".into(), cores: "1 2".into(), ..Default::default() });
    for (page, id) in [(0, 7), (1, 8)] {
        prj.pages[page].cable_defs.push(openecraft_core::model::CableDef { id, a: p(60., 100.), b: p(100., 100.), cable: "-W1".into(), ..Default::default() });
    }
    prj.fix_next_id();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    let idx = Index::build(&prj);
    let area = render::cable_reference_targets(&prj, &idx, 0, &prj.pages[0].cable_defs[0])[0].0;
    assert_eq!(ed.link_at(&prj, &idx, 0, area.center()), Some((1, 8)));
}

/// F04.4: only the place of the drop counts, not the rows passed on the way.
#[test]
fn a_dragged_terminal_adopts_the_strip_where_it_is_dropped() {
    let mut prj = Project::default();
    for (id, tag, x, y) in [(1, "-X1", 40.0, 40.0), (2, "-X2", 40.0, 80.0), (3, "-X3", 40.0, 120.0), (7, "-X1", 100.0, 40.0)] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "term".into(), tag: tag.into(), label: id.to_string(), pos: p(x, y), adopted: id == 7, ..Default::default() });
    }
    prj.fix_next_id();
    openecraft_core::settings::set(&mut prj, openecraft_core::settings::SEARCH_DIRECTION, "Left").unwrap();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    let to_row = |ed: &mut Editor, prj: &mut Project, from: f32, to: f32| {
        drag(ed, &ctx, prj, 0, p(100.0, from), p(100.0, to));
        let s = prj.pages[0].symbols.iter().find(|s| s.id == 7).unwrap();
        (s.pos.y, s.tag.clone())
    };
    assert_eq!(to_row(&mut ed, &mut prj, 40.0, 160.0), (160.0, "-X1".into()), "no strip there: it keeps its own");
    assert_eq!(to_row(&mut ed, &mut prj, 160.0, 120.0), (120.0, "-X3".into()));
}

#[test]
fn shift_at_the_drop_keeps_the_tag_of_a_dragged_terminal() {
    let mut prj = Project::default();
    for (id, tag, x, y) in [(1, "-X1", 40.0, 40.0), (2, "-X2", 40.0, 120.0), (7, "-X1", 100.0, 40.0)] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "term".into(), tag: tag.into(), label: id.to_string(), pos: p(x, y), adopted: id == 7, ..Default::default() });
    }
    prj.fix_next_id();
    openecraft_core::settings::set(&mut prj, openecraft_core::settings::SEARCH_DIRECTION, "Left").unwrap();
    let ctx = egui::Context::default();
    let mut ed = Editor::default();
    ready(&mut ed, &ctx, &mut prj);
    drag_with(&mut ed, &ctx, &mut prj, 0, p(100.0, 40.0), p(100.0, 120.0), Modifiers::SHIFT);
    let s = prj.pages[0].symbols.iter().find(|s| s.id == 7).unwrap();
    assert_eq!((s.pos.y, s.tag.as_str(), s.adopted), (120.0, "-X1", false));
}

#[test]
fn a_tracked_connection_ends_with_its_project() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let wire = prj.pages.iter().find_map(|p| p.wires.first()).unwrap().id;
    let mut ed = Editor { tracking: Some(Tracking::new(&prj, &an, wire, potentials::Extent::Net)), ..Default::default() };
    ed.project_replaced();
    assert_eq!(ed.tracking, None);
}
