use super::*;

fn app(prj: openecraft_core::model::Project) -> (egui::Context, App) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(prj, None);
    app.session.commit(true);
    app.session.page = 1;
    (ctx, app)
}

/// A frame of the page pane with `events`.
fn frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) {
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))), events, ..Default::default() };
    ctx.run_ui(input, |ui| {
        let idx = std::mem::take(&mut app.session.index);
        app.page_pane(ui, &idx);
        app.session.index = idx;
    })
    .drop_without_applying_deltas();
}

fn right() -> egui::Event {
    egui::Event::Key { key: egui::Key::ArrowRight, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }
}

#[test]
fn drawing_the_page_writes_nothing() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    let (prj, rev, writes) = (app.session.prj.clone(), app.session.history.rev, app.session.prj.writes());
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    assert!(!app.session.has_open_ops());
    assert_eq!(app.session.prj.writes(), writes, "an idle frame copies and writes nothing");
    assert!(!app.session.commit(true));
    assert_eq!((app.session.prj.clone(), app.session.history.rev), (prj, rev));
}

#[test]
fn the_scene_of_a_page_is_recorded_again_only_after_a_change() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    app.editor.gpu_pages = true;
    app.editor.keys_active = true;
    let symbol = app.session.prj.pages[1].symbols[0].id;
    app.editor.selection.insert(symbol);
    let recorded = |app: &mut App, events| {
        frame(app, &ctx, events);
        app.editor.scene_stats.expect("drawn from the scene").recorded
    };
    recorded(&mut app, vec![]);
    recorded(&mut app, vec![]);
    assert!(!recorded(&mut app, vec![]), "nothing changed");
    assert!(recorded(&mut app, vec![right()]), "moved in the frame");
    assert!(recorded(&mut app, vec![]), "the change is in the project");
    assert!(!recorded(&mut app, vec![]));
    app.session.commit(true);
    app.session.undo();
    assert!(recorded(&mut app, vec![]), "undone");
    assert!(!recorded(&mut app, vec![]));
}

/// Moves the first symbol of the page shown by the arrow key: one undo step, undone and redone exactly.
fn nudge_is_one_step(prj: openecraft_core::model::Project) {
    let ids: Vec<u64> = prj.pages.iter().map(|p| p.id).collect();
    let (ctx, mut app) = app(prj);
    assert_eq!(app.session.prj.pages.iter().map(|p| p.id).collect::<Vec<_>>(), ids, "opened as it was");
    let page = app.session.page;
    let sym = app.session.prj.pages[page].symbols[0].clone();
    app.editor.selection.insert(sym.id);
    app.editor.keys_active = true;
    let (before, rev) = (app.session.prj.clone(), app.session.history.rev);
    frame(&mut app, &ctx, vec![right()]);
    assert!(app.session.has_open_ops(), "the move stays open until the frame commits");
    assert!(app.session.commit(true));
    assert_eq!(app.session.history.rev, rev + 1, "one undo step");
    let after = app.session.prj.clone();
    assert!(after.pages[page].symbols[0].pos.x > sym.pos.x, "moved right");
    app.session.undo();
    assert_eq!(app.session.prj, before, "undone");
    app.session.redo();
    assert_eq!(app.session.prj, after, "redone");
}

#[test]
fn a_move_on_the_page_is_one_step_with_exact_undo_and_redo() {
    nudge_is_one_step(openecraft_core::sample::demo_project());
}

#[test]
fn a_move_on_a_page_of_an_old_project_with_repeated_page_ids_and_names_is_one_step() {
    let mut prj = openecraft_core::sample::demo_project();
    for page in &mut prj.pages {
        page.id = 0;
        page.name = "1".into();
    }
    nudge_is_one_step(prj);
}

/// A whole frame of the application, as the window draws it.
fn app_frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>, time: f64) {
    let mut frame = eframe::Frame::_new_kittest();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))), events, time: Some(time), ..Default::default() };
    ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut frame)).drop_without_applying_deltas();
}

/// Whether the copy of the page drag is kept, as the next frame takes it; it stays kept.
fn copy_kept(app: &mut App) -> bool {
    let copy = app.page_copy.take(&app.session.prj);
    let kept = copy.is_some();
    app.page_copy.keep(&app.session.prj, copy);
    kept
}

#[test]
fn the_frames_of_a_drag_in_the_application_copy_the_project_once() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    app.session.wait_opened(&app.plugins);
    for i in 0..3 {
        app_frame(&mut app, &ctx, vec![], f64::from(i));
    }
    let page = app.session.page;
    let sym = app.session.prj.pages[page].symbols[0].clone();
    let at = openecraft_core::ops::item_bounds(&app.session.prj.symbol_table(), &app.session.prj.pages[page], sym.id).expect("drawn").center();
    let from = app.editor.to_screen(at);
    let (before, rev) = (app.session.prj.clone(), app.session.history.rev);
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let mut time = 3.0;
    let mut next = |app: &mut App, events| {
        time += 0.1;
        app_frame(app, &ctx, events, time);
    };
    next(&mut app, vec![egui::Event::PointerMoved(from)]);
    next(&mut app, vec![button(from, true)]);
    for i in 1..=6 {
        next(&mut app, vec![egui::Event::PointerMoved(from + egui::vec2(15.0 * i as f32, 0.0))]);
        if i > 1 {
            assert!(copy_kept(&mut app), "frame {i} of the drag: the copy of the project is kept for the next one");
        }
    }
    let to = from + egui::vec2(90.0, 0.0);
    next(&mut app, vec![button(to, false)]);
    next(&mut app, vec![]);
    assert!(!copy_kept(&mut app), "the end of the drag drops the copy");
    assert_eq!(app.session.history.rev, rev + 1, "the drag is one undo step");
    let moved = app.session.prj.pages[page].symbols.iter().find(|s| s.id == sym.id).unwrap().pos;
    assert!(moved.x > sym.pos.x, "moved right");
    let after = app.session.prj.clone();
    app.session.undo();
    assert_eq!(app.session.prj, before);
    app.session.redo();
    assert_eq!(app.session.prj, after);
}

/// #1123: objects copied, pasted twice and deleted by the key on the page, in whole frames of the application.
#[test]
fn objects_pasted_and_deleted_by_the_key_go_in_one_step() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    app.session.wait_opened(&app.plugins);
    let mut time = 0.0;
    let mut next = |app: &mut App, events| {
        time += 0.1;
        app_frame(app, &ctx, events, time);
    };
    for _ in 0..3 {
        next(&mut app, vec![]);
    }
    let page = app.session.page;
    let all: std::collections::BTreeSet<u64> = openecraft_core::ops::all_ids(&app.session.prj.pages[page]).into_iter().collect();
    let text = openecraft_core::ops::copy_with_data(&app.session.prj, page, &all).to_text();
    let over = app.editor.to_screen(openecraft_core::geom::p(100.0, 100.0));
    next(&mut app, vec![egui::Event::PointerMoved(over)]);
    for _ in 0..2 {
        next(&mut app, vec![egui::Event::Paste(text.clone())]);
        next(&mut app, vec![]);
    }
    let pasted = app.editor.selection.clone();
    assert!(pasted.len() > 10, "pasted: {}", pasted.len());
    let rev = app.session.history.rev;
    let delete = egui::Event::Key { key: egui::Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    next(&mut app, vec![delete]);
    for _ in 0..3 {
        next(&mut app, vec![]);
    }
    let left: Vec<u64> = openecraft_core::ops::all_ids(&app.session.prj.pages[page]);
    assert!(pasted.iter().all(|id| !left.contains(id)), "the pasted objects are gone");
    assert_eq!(left.len(), all.len() * 2, "the objects of before and of the first paste stay");
    assert_eq!(app.session.history.rev, rev + 1, "one undo step");
}

/// Drags the tab of the tabs of `pane` to `to` in whole frames of the application, with
/// `modifiers` held, and lets go there.
fn drag_tab(app: &mut App, ctx: &egui::Context, pane: Pane, to: impl Fn(&App) -> egui::Pos2, modifiers: egui::Modifiers) {
    let mut time = 0.0;
    let mut next = |app: &mut App, events: Vec<egui::Event>| {
        time += 0.1;
        let mut frame = eframe::Frame::_new_kittest();
        let events = std::iter::once(egui::Event::ModifiersChanged(modifiers)).chain(events).collect();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))), events, time: Some(time), ..Default::default() };
        ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut frame)).drop_without_applying_deltas();
    };
    app.session.wait_opened(&app.plugins);
    for _ in 0..3 {
        next(app, vec![]);
    }
    let tabs = dock::find(&app.dock, pane).and_then(|id| app.dock.tiles.parent_of(id)).unwrap();
    let from = app.dock.tiles.rect(tabs).expect("the tabs drawn").left_top() + egui::vec2(12.0, 12.0);
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers };
    next(app, vec![egui::Event::PointerMoved(from)]);
    next(app, vec![button(from, true)]);
    let end = to(app);
    for i in 1..=8 {
        next(app, vec![egui::Event::PointerMoved(from + (end - from) * (i as f32 / 8.0))]);
    }
    next(app, vec![egui::Event::PointerMoved(end)]);
    next(app, vec![button(end, false)]);
    next(app, vec![]);
}

#[test]
fn a_tab_let_go_on_a_marker_of_the_cross_docks_there() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    let page_tabs = |app: &App| dock::find(&app.dock, Pane::Page).and_then(|id| app.dock.tiles.parent_of(id)).unwrap();
    // The right marker of the cross over the page's tabs.
    let right = |app: &App| app.dock.tiles.rect(page_tabs(app)).unwrap().center() + egui::vec2(dock::MARKER_SIZE + 4.0, 0.0);
    drag_tab(&mut app, &ctx, Pane::Properties, right, egui::Modifiers::NONE);
    let page = page_tabs(&app);
    let props = dock::find(&app.dock, Pane::Properties).and_then(|id| app.dock.tiles.parent_of(id)).unwrap();
    let row = app.dock.tiles.parent_of(page).unwrap();
    let Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(l))) = app.dock.tiles.get(row) else { panic!("a row") };
    let at = |id| l.children.iter().position(|c| *c == id);
    assert_eq!(l.dir, egui_tiles::LinearDir::Horizontal);
    assert_eq!(at(props), at(page).map(|i| i + 1), "the properties right beside the page");
    assert!(app.shell.windows.is_empty());
}

#[test]
fn a_tab_dragged_with_ctrl_undocks() {
    // The test draws the windows inside the main one (`embed_viewports`), as the browser
    // does: the pane floats in the editor.
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    drag_tab(&mut app, &ctx, Pane::Library, |_| egui::pos2(700.0, 400.0), egui::Modifiers::COMMAND);
    assert!(dock::find(&app.dock, Pane::Library).is_none(), "out of the dock");
    assert!(app.floating.contains(&Pane::Library));
    assert!(app.shell.windows.is_empty());
}

#[test]
fn a_tab_dragged_out_of_the_window_undocks_with_windows_of_their_own_only() {
    // Without windows of their own (the browser, this test) it stays where it was.
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    drag_tab(&mut app, &ctx, Pane::Library, |_| egui::pos2(1600.0, 400.0), egui::Modifiers::NONE);
    assert!(dock::find(&app.dock, Pane::Library).is_some());
    assert!(app.floating.is_empty() && app.shell.windows.is_empty());

    // The drag as the system's windows give it: the pointer right of the window.
    let (ctx, mut app) = self::app(openecraft_core::sample::demo_project());
    app.session.wait_opened(&app.plugins);
    let mut tree = app.dock.clone();
    let library = dock::find(&tree, Pane::Library).unwrap();
    let mut time = 100.0;
    let mut asked = None;
    let mut next = |app: &mut App, tree: &mut egui_tiles::Tree<Pane>, events: Vec<egui::Event>| {
        time += 0.1;
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))), events, time: Some(time), ..Default::default() };
        ctx.run_ui(input, |ui| {
            let idx = Index::default();
            app.own_windows = true;
            asked = app.tree_ui(ui, &idx, tree, None).or(asked.take());
        })
        .drop_without_applying_deltas();
    };
    next(&mut app, &mut tree, vec![]);
    let tabs = tree.tiles.parent_of(library).unwrap();
    let from = tree.tiles.rect(tabs).unwrap().left_top() + egui::vec2(12.0, 12.0);
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    next(&mut app, &mut tree, vec![egui::Event::PointerMoved(from)]);
    next(&mut app, &mut tree, vec![button(from, true)]);
    for x in [from.x + 40.0, 1300.0, 1600.0, 1600.0] {
        next(&mut app, &mut tree, vec![egui::Event::PointerMoved(egui::pos2(x, 400.0))]);
    }
    next(&mut app, &mut tree, vec![button(egui::pos2(1600.0, 400.0), false)]);
    assert!(matches!(asked, Some(PaneRequest::Undock(..))), "let go outside the window");
}

#[test]
fn the_pane_in_use_opens_in_a_window_of_its_own_by_command() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    app.session.wait_opened(&app.plugins);
    app.closed = false;
    app.own_windows = true;
    app.active_pane = Some(Pane::Properties);
    assert!(app.cmd_enabled(Cmd::PaneInWindow));
    app.run(&ctx, Cmd::PaneInWindow);
    assert!(app.shell.windows.find(Pane::Properties).is_some());
    assert!(dock::find(&app.dock, Pane::Properties).is_none());
    assert!(!app.cmd_enabled(Cmd::PaneInWindow), "alone in its window already");
    app.own_windows = false;
    app.active_pane = Some(Pane::Library);
    assert!(!app.cmd_enabled(Cmd::PaneInWindow), "the browser has no windows of its own");
}

#[test]
fn the_properties_in_a_window_of_their_own_are_used_instead_of_a_second_view() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    app.own_windows = true;
    app.open_in_window(Pane::Properties);
    let id = app.shell.windows.find(Pane::Properties);
    app.raise_window = None;
    app.active_pane = Some(Pane::Page);
    app.show_symbol_tool_properties();
    assert_eq!((app.raise_window, app.active_pane), (None, Some(Pane::Page)), "placing a symbol leaves the page in front");
    app.open_properties(&ctx);
    assert!(!app.props_window, "no window over the page");
    assert_eq!(app.raise_window, id);
}

#[test]
fn an_undocked_pane_opens_its_window_where_it_was_let_go() {
    let (_ctx, mut app) = app(openecraft_core::sample::demo_project());
    app.own_windows = true;
    let at = crate::pane_windows::Geometry::of([660.0, 386.0], [480.0, 560.0], 1.5);
    app.pane_request(PaneRequest::Undock(Pane::Properties, at), None);
    assert!(dock::find(&app.dock, Pane::Properties).is_none(), "out of the dock");
    let id = app.shell.windows.find(Pane::Properties).expect("a window of its own");
    assert_eq!(app.shell.windows.get(id).unwrap().geometry, Some(at));
}

#[test]
fn ctrl_undocks_what_the_pane_menu_would() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    app.own_windows = false;
    let tree = app.dock.clone();
    assert!(matches!(app.undock_request(&ctx, &tree, Pane::Properties, None), Some(PaneRequest::Float(Pane::Properties))));
    assert!(app.undock_request(&ctx, &tree, Pane::Page, None).is_none(), "the page stays in the main window");
    app.own_windows = true;
    assert!(matches!(app.undock_request(&ctx, &tree, Pane::Page, None), Some(PaneRequest::Undock(Pane::Page, _))));
    let alone = egui_tiles::Tree::new_tabs(egui::Id::unique("w"), vec![Pane::Library]);
    assert!(app.undock_request(&ctx, &alone, Pane::Library, Some(2)).is_none(), "alone in its window already");
}

/// Moves the number of the terminal `id` on the page shown by `d`, as one undo step.
fn move_number(app: &mut App, id: u64, d: openecraft_core::geom::P) {
    let page = app.session.page;
    let key = text_fields::page_fields(&app.session.prj, page, Some(&BTreeSet::from([id]))).into_iter().find(|f| f.text == "71").expect("the number").key;
    app.session
        .edit_typed(Origin::Editor, "", |prj| {
            let mut copy = openecraft_core::engine::CopyOnWrite::new(prj);
            text_fields::move_by(copy.write(), page, id, key, d);
            Ok(copy.ops())
        })
        .unwrap();
}

#[test]
fn leaving_text_mode_drops_what_is_as_the_symbol_gives_it_without_a_step_of_its_own() {
    use openecraft_core::geom::p;
    let mut prj = openecraft_core::sample::demo_project();
    let id = prj.pages[1].symbols.iter().map(|s| s.id).max().unwrap() + 100_000;
    prj.pages[1].symbols.push(openecraft_core::model::SymbolInst { id, sym: "term".into(), pos: p(200.0, 240.0), tag: "-X71".into(), label: "71".into(), pins: vec!["1".into(), "2".into()], ..Default::default() });
    prj.fix_next_id();
    let (ctx, mut app) = app(prj);
    let set = |app: &App| !app.session.prj.pages[1].symbols.iter().find(|s| s.id == id).unwrap().user_defined.is_empty();
    app.editor.selection = BTreeSet::from([id]);
    app.editor.set_text_mode(true);
    frame(&mut app, &ctx, vec![]);
    move_number(&mut app, id, p(8.0, 4.0));
    let moved = app.session.prj.clone();
    move_number(&mut app, id, p(-8.0, -4.0));
    frame(&mut app, &ctx, vec![]);
    assert!(set(&app), "kept while text mode is on");

    // Left with a step to redo, nothing is touched: the step stays.
    app.session.undo();
    app.editor.set_text_mode(false);
    frame(&mut app, &ctx, vec![]);
    assert!(app.session.history.can_redo());
    app.session.redo();
    assert!(set(&app));

    frame(&mut app, &ctx, vec![]);
    assert!(!set(&app), "dropped once text mode is left");
    let left = app.session.prj.clone();
    app.session.undo();
    assert_eq!(app.session.prj, moved, "one undo takes the last move back too");
    app.session.redo();
    assert_eq!(app.session.prj, left);
}

/// The demo project with windows of their own and the 3D view in one, right of the main
/// window on a monitor of 100 % (the main window's has 150 %); the number of that window.
fn app_with_window() -> (egui::Context, App, u32) {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    app.closed = false;
    app.own_windows = true;
    app.page_tabs = app.session.prj.pages.iter().take(2).map(|p| p.id).collect();
    app.open_in_window(Pane::LayoutView);
    let id = app.shell.windows.find(Pane::LayoutView).unwrap();
    app.raise_window = None;
    (ctx, app, id)
}

/// Drags the tab of the first page to `to` (points of the main window) in frames of the
/// page pane and lets go there; `held` come with every frame of the drag and the release.
fn drag_page_tab(app: &mut App, ctx: &egui::Context, to: egui::Pos2, modifiers: egui::Modifiers, held: &[egui::Event]) {
    let page = &app.session.prj.pages[0];
    let label = dock::truncate_label(&format!("{}  {}", openecraft_core::structure::page_full_name(page), page.description), 28);
    let window = app.shell.windows.find(Pane::LayoutView).unwrap();
    let mut tab = None;
    let mut next = |app: &mut App, events: Vec<egui::Event>| {
        let mut input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))), ..Default::default() };
        input.events = std::iter::once(egui::Event::ModifiersChanged(modifiers)).chain(events).collect();
        // Pixels 0..2100 and 2400..3400.
        let info = |x: f32, w: f32, scale: f32| egui::ViewportInfo { inner_rect: Some(egui::Rect::from_min_size(egui::pos2(x, 0.0), egui::vec2(w, 900.0))), native_pixels_per_point: Some(scale), ..Default::default() };
        input.viewports.insert(egui::ViewportId::ROOT, info(0.0, 1400.0, 1.5));
        input.viewports.insert(crate::app::pane_windows_ui::viewport_id(window), info(2400.0, 1000.0, 1.0));
        let out = ctx.run_ui(input, |ui| {
            let idx = std::mem::take(&mut app.session.index);
            app.page_pane(ui, &idx);
            app.session.index = idx;
        });
        tab = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        });
        out.drop_without_applying_deltas();
        tab
    };
    next(app, vec![]);
    let from = next(app, vec![]).expect("the tab of the page");
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers };
    next(app, vec![egui::Event::PointerMoved(from)]);
    next(app, vec![button(from, true)]);
    for at in [from + egui::vec2(20.0, 0.0), to, to] {
        next(app, std::iter::once(egui::Event::PointerMoved(at)).chain(held.iter().cloned()).collect());
    }
    next(app, std::iter::once(button(to, false)).chain(held.iter().cloned()).collect());
    next(app, vec![]);
}

#[test]
fn a_page_tab_let_go_outside_the_window_opens_its_page_in_a_window_there() {
    let (ctx, mut app, _) = app_with_window();
    drag_page_tab(&mut app, &ctx, egui::pos2(700.0, 1000.0), egui::Modifiers::NONE, &[]);
    let id = app.shell.windows.find(Pane::PageView(1)).expect("a window of its own");
    let w = app.shell.windows.get(id).unwrap();
    assert_eq!(w.panes(), [Pane::PageView(1)]);
    assert_eq!(w.geometry.unwrap().pixels, [660.0 * 1.5, 986.0 * 1.5], "its title bar under the pointer");
    assert_eq!(app.raise_window, Some(id));
    assert_eq!(app.views_to_store(), [(1, app.session.prj.pages[0].id)]);
    assert_eq!(app.session.page, 1, "the page worked in stays");
    assert_eq!(app.page_tabs.len(), 2, "and the tab");
    // Both windows show the one project: an edit is seen in the other window.
    app.session.prj.test_edit().pages[0].name = "Renamed".into();
    assert!(app.view_page_name(1).ends_with("Renamed"));
}

#[test]
fn a_page_tab_let_go_over_another_window_opens_its_page_there() {
    let (ctx, mut app, id) = app_with_window();
    // Pixel 2700: in points of the main window (1800) left of the other window's 2400. macOS places windows in points.
    let x = if openecraft_ui::io::screens_in_points() { 2700.0 } else { 1800.0 };
    drag_page_tab(&mut app, &ctx, egui::pos2(x, 300.0), egui::Modifiers::NONE, &[]);
    assert_eq!(app.shell.windows.find(Pane::PageView(1)), Some(id));
    assert_eq!(app.shell.windows.list.len(), 1, "no new window");
    assert_eq!(dock::visible(&app.shell.windows.get(id).unwrap().tree), [Pane::LayoutView, Pane::PageView(1)]);
    assert_eq!(app.raise_window, Some(id));
}

#[test]
fn a_page_tab_dragged_in_its_window_opens_a_window_with_ctrl_only() {
    let (ctx, mut app, _) = app_with_window();
    let over_page = egui::pos2(700.0, 400.0);
    drag_page_tab(&mut app, &ctx, over_page, egui::Modifiers::NONE, &[]);
    assert_eq!((app.shell.windows.list.len(), app.session.page), (1, 1), "nothing happens, no click either");
    drag_page_tab(&mut app, &ctx, over_page, egui::Modifiers::COMMAND, &[]);
    assert_eq!(app.shell.windows.list.len(), 2);
    assert!(app.shell.windows.find(Pane::PageView(1)).is_some());
}

#[test]
fn a_page_tab_is_not_dragged_out_by_escape_a_finger_or_without_windows_of_their_own() {
    let outside = egui::pos2(700.0, 1000.0);
    let (ctx, mut app, _) = app_with_window();
    let escape = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    drag_page_tab(&mut app, &ctx, outside, egui::Modifiers::NONE, &[escape]);
    assert_eq!(app.shell.windows.list.len(), 1);

    let (ctx, mut app, _) = app_with_window();
    let finger = egui::Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(0), phase: egui::TouchPhase::End, pos: outside, force: None };
    drag_page_tab(&mut app, &ctx, outside, egui::Modifiers::NONE, &[finger]);
    assert_eq!(app.shell.windows.list.len(), 1);

    let (ctx, mut app, _) = app_with_window();
    app.own_windows = false;
    drag_page_tab(&mut app, &ctx, outside, egui::Modifiers::NONE, &[]);
    assert_eq!(app.shell.windows.list.len(), 1);
    assert!(dock::find(&app.dock, Pane::PageView(1)).is_none());
}

/// Where a page tab of the window `from` (`None`: the main window) let go at `at` (points of
/// that window) opens its page, with the windows `placed` (left edge and width in pixels).
fn let_go(app: &mut App, ctx: &egui::Context, from: Option<u32>, at: egui::Pos2, placed: &[(Option<u32>, f32, f32)]) -> Option<Place> {
    let viewport = |w: Option<u32>| w.map_or(egui::ViewportId::ROOT, crate::app::pane_windows_ui::viewport_id);
    let mut input = egui::RawInput { viewport_id: viewport(from), events: vec![egui::Event::PointerMoved(at)], ..Default::default() };
    for (w, x, width) in placed {
        let inner = egui::Rect::from_min_size(egui::pos2(*x, 0.0), egui::vec2(*width, 900.0));
        input.viewports.insert(viewport(*w), egui::ViewportInfo { inner_rect: Some(inner), native_pixels_per_point: Some(1.0), ..Default::default() });
        if *w == from {
            input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, inner.size()));
        }
    }
    let mut place = None;
    ctx.run_ui(input, |ui| place = app.page_tab_drag(ui.ctx(), true)).drop_without_applying_deltas();
    place
}

#[test]
fn a_page_tab_of_another_window_goes_to_the_main_window() {
    let (ctx, mut app, id) = app_with_window();
    // Pixel 400, left of the window the tab is dragged from.
    let place = let_go(&mut app, &ctx, Some(id), egui::pos2(-1600.0, 300.0), &[(None, 0.0, 1400.0), (Some(id), 2000.0, 1000.0)]);
    assert_eq!(place, Some(Place::Into(crate::pane_windows::MAIN_WINDOW)));
    let page = app.session.prj.pages[0].id;
    // As the panes ask for it while they are drawn: it waits for the end of the frame.
    app.in_dock = true;
    app.open_second_page(place.unwrap(), page);
    app.in_dock = false;
    assert!(dock::find(&app.dock, Pane::PageView(1)).is_none());
    app.run_deferred(&ctx);
    let shown = dock::visible(&app.dock);
    assert!(shown.contains(&Pane::Page) && shown.contains(&Pane::PageView(1)), "side by side: {shown:?}");
    assert!(app.raise_main);
}

#[test]
fn a_page_tab_let_go_over_another_project_or_an_unclear_window_opens_nothing() {
    let (ctx, mut app, id) = app_with_window();
    let project = app.shell.windows.open(&mut app.dock, Pane::Project(1)).unwrap();
    let at = egui::pos2(2100.0, 300.0);
    assert_eq!(let_go(&mut app, &ctx, None, at, &[(None, 0.0, 1400.0), (Some(project), 2000.0, 1000.0)]), None);
    // Neither window had the focus yet: which is on top is not known, and it says so.
    let both = [(None, 0.0, 1400.0), (Some(id), 2000.0, 1000.0), (Some(project), 2000.0, 1000.0)];
    let told = app.messages.len();
    assert_eq!(let_go(&mut app, &ctx, None, at, &both), None);
    assert_eq!(app.messages.len(), told + 1);
    app.projects.raise(Some(project));
    app.projects.raise(Some(id));
    app.projects.raise(None);
    assert_eq!(let_go(&mut app, &ctx, None, at, &both), Some(Place::Into(id)));
}

#[test]
fn a_finger_dragged_over_the_page_tabs_scrolls_them() {
    let (ctx, mut app, _) = app_with_window();
    app.page_tabs = app.session.prj.pages.iter().map(|p| p.id).collect();
    let page = &app.session.prj.pages[1];
    let label = dock::truncate_label(&format!("{}  {}", openecraft_core::structure::page_full_name(page), page.description), 28);
    // The left edge of the tab after a frame of a narrow page pane with `events`.
    let mut tab = |events: Vec<egui::Event>| {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500., 900.))), events, ..Default::default() };
        let out = ctx.run_ui(input, |ui| {
            let idx = std::mem::take(&mut app.session.index);
            app.page_pane(ui, &idx);
            app.session.index = idx;
        });
        let at = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos),
            _ => None,
        });
        out.drop_without_applying_deltas();
        at.expect("the tab of the page")
    };
    for _ in 0..30 {
        tab(vec![]);
    }
    let before = tab(vec![]);
    let from = before + egui::vec2(60.0, 5.0);
    let touch = |phase, pos| egui::Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(0), phase, pos, force: None };
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    tab(vec![touch(egui::TouchPhase::Start, from), egui::Event::PointerMoved(from), button(from, true)]);
    let mut to = from;
    for _ in 0..4 {
        to.x -= 10.0;
        tab(vec![touch(egui::TouchPhase::Move, to), egui::Event::PointerMoved(to)]);
    }
    tab(vec![touch(egui::TouchPhase::End, to), button(to, false), egui::Event::PointerGone]);
    let after = tab(vec![]);
    assert!(after.x < before.x - 20.0, "{before:?} {after:?}");
}

/// Roadmap 2.41: a view of the project chosen in the Devices and the Pages pane shows there after a
/// restart, with its groups and titles; without it the panes show the shipped views.
#[test]
fn the_views_chosen_show_again_after_a_restart() {
    use openecraft_core::forms::{LevelKey, ReportRoot, ViewDef, ViewLevel};
    let mut prj = openecraft_core::sample::demo_project();
    let view = |name: &str, root, level: &str, leaf: &str| ViewDef { name: name.into(), root, levels: vec![ViewLevel { by: LevelKey::Format(level.into()) }], leaf: leaf.into(), ..Default::default() };
    prj.forms.view_defs = vec![view("my_devices", ReportRoot::Device, "device.location", "\"D \" & device.tag"), view("my_pages", ReportRoot::Page, "page.description", "\"P \" & page.name")];
    let mut shell = super::super::ShellState::default();
    shell.pane_views.choose(&ReportRoot::Device, "my_devices");
    shell.pane_views.choose(&ReportRoot::Page, "my_pages");
    let stored = serde_json::to_string(&shell).unwrap();
    let texts = |ctx: &egui::Context, app: &mut App, tab: LeftTab| {
        let mut texts = Vec::new();
        for _ in 0..3 {
            app.devices_pane.update(ctx, &mut app.session, &app.plugins, &app.shell.pane_views, "");
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(700., 2000.))), ..Default::default() };
            let out = ctx.run_ui(input, |ui| {
                let idx = std::mem::take(&mut app.session.index);
                app.view_menu(ui, tab);
                app.navigator(ui, &idx, tab);
                app.session.index = idx;
            });
            texts = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
            out.drop_without_applying_deltas();
        }
        texts
    };
    let (ctx, mut again) = app(prj);
    again.shell = serde_json::from_str(&stored).unwrap();
    let devices = texts(&ctx, &mut again, LeftTab::Devices);
    assert!(devices.iter().any(|t| t.starts_with("D ")), "{devices:?}");
    let pages = texts(&ctx, &mut again, LeftTab::Pages);
    assert!(pages.iter().any(|t| t.starts_with("P ")), "{pages:?}");
    again.session.edit(openecraft_core::engine::Origin::Editor, "gone", |p| p.forms.view_defs.clear());
    for (tab, start) in [(LeftTab::Devices, "D "), (LeftTab::Pages, "P ")] {
        let shipped = texts(&ctx, &mut again, tab);
        assert!(shipped.len() > 3 && !shipped.iter().any(|t| t.starts_with(start)), "{shipped:?}");
    }
}

/// A filter that fails keeps no row: the pane says why it is empty.
#[test]
fn the_pages_messages_and_review_panes_show_why_a_format_of_their_view_failed() {
    use openecraft_core::forms::{ReportRoot, ViewDef};
    let mut prj = openecraft_core::sample::demo_project();
    let page = prj.pages[0].id;
    openecraft_core::review::add_comment(&mut prj, page, openecraft_core::geom::p(1.0, 1.0), "user", "2026-12-24", "text");
    let panes = [(LeftTab::Pages, ReportRoot::Page, "no_page"), (LeftTab::Check, ReportRoot::Issue, "no_issue"), (LeftTab::Review, ReportRoot::Comment, "no_comment")];
    prj.forms.view_defs = panes.iter().map(|(_, root, name)| ViewDef { name: name.to_string(), root: root.clone(), filter: name.to_string(), ..Default::default() }).collect();
    let (ctx, mut app) = app(prj);
    app.session.analysis.issues = vec![openecraft_core::issue::Issue::plain(openecraft_core::issue::Severity::Error, "message", None)];
    for (tab, root, name) in panes {
        app.shell.pane_views.choose(&root, name);
        let mut texts = Vec::new();
        for _ in 0..2 {
            app.check_ui.update(&mut app.session, &app.plugins, &app.shell.pane_views);
            app.review_ui.update(&mut app.session, &app.plugins, &app.shell.pane_views);
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 900.))), ..Default::default() };
            let out = ctx.run_ui(input, |ui| {
                let idx = std::mem::take(&mut app.session.index);
                app.navigator(ui, &idx, tab);
                app.session.index = idx;
            });
            texts = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
            out.drop_without_applying_deltas();
        }
        assert!(texts.iter().any(|t| t.contains(name)), "{name}: {texts:?}");
    }
}

/// F25.8: Ctrl+V on the page gives the pasted devices their tags by the setting of the project, as Home › Paste does.
#[test]
fn the_paste_key_follows_the_setting_of_the_project() {
    use openecraft_core::{ops, ops::PasteTags};
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    let (page, id) = app.session.prj.pages.iter().enumerate().find_map(|(i, p)| Some((i, p.symbols.iter().find(|s| s.tag == "-Q1")?.id))).unwrap();
    app.session.page = page;
    app.editor.keys_active = true;
    let text = ops::copy_with_data(&app.session.prj, page, &std::collections::BTreeSet::from([id])).to_text();
    for (paste, name) in [(PasteTags::New, "new"), (PasteTags::Keep, "kept"), (PasteTags::Later, "later")] {
        app.session.prj.test_edit().device_tags.paste = paste;
        let rev = app.session.history.rev;
        frame(&mut app, &ctx, vec![egui::Event::Paste(text.clone())]);
        app.session.commit(true);
        assert_eq!(app.session.history.rev, rev + 1, "one undo step");
        let new = *app.editor.selection.first().expect("pasted");
        let tag = app.session.prj.pages[page].symbols.iter().find(|s| s.id == new).unwrap().tag.clone();
        assert_eq!(if tag == "-Q1" { "kept" } else if tag.ends_with('?') { "later" } else { "new" }, name, "{tag}");
        app.session.undo();
    }
}

/// A frame of 0.4 s of `pane` alone in the window with `events`.
fn pane_frame(app: &mut App, ctx: &egui::Context, pane: Pane, events: Vec<egui::Event>) -> Vec<String> {
    app.session.commit(true);
    app.refresh_session(ctx, false);
    app.update_panes(ctx);
    openecraft_ui::tree::open_all(ctx);
    let time = Some(ctx.input(|i| i.time) + 0.4);
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 1600.))), events, time, ..Default::default() };
    let out = ctx.run_ui(input, |ui| {
        let idx = std::mem::take(&mut app.session.index);
        app.pane_content(ui, pane, &idx);
        app.session.index = idx;
    });
    let texts = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
    out.drop_without_applying_deltas();
    texts
}

/// Whether a right click somewhere in `pane` opens a menu.
fn has_menu(app: &mut App, ctx: &egui::Context, pane: Pane) -> bool {
    (0..4).for_each(|_| _ = pane_frame(app, ctx, pane, vec![]));
    // Threads make the rows, of the analysis and its checks or of the library: a click before they are there finds no menu.
    let waits = |app: &App| {
        let s = &app.session;
        !s.analysis_current() || s.checking() || s.analysis.routes_pending || (pane == Pane::Tool(ToolPane::LibraryItems) && app.library_items.listing().is_none())
            || (pane == Pane::Tool(ToolPane::Machining) && app.machining_ui.sheets.is_none())
            || (pane == Pane::Tool(ToolPane::BillOfMaterials) && !app.bill_ui.ready(app.current))
    };
    let start = std::time::Instant::now();
    while waits(app) {
        assert!(start.elapsed() < openecraft_base::timing::limit(std::time::Duration::from_secs(120)), "the rows of {pane:?} do not come");
        pane_frame(app, ctx, pane, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    // The pane asks for its rows while it is drawn and has them in the next frame.
    (0..2).for_each(|_| _ = pane_frame(app, ctx, pane, vec![]));
    let click = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    for y in (6..1600).step_by(14) {
        for x in [40., 95., 150., 220., 290., 420., 700.] {
            let pos = egui::pos2(x, y as f32);
            pane_frame(app, ctx, pane, vec![egui::Event::PointerMoved(pos)]);
            pane_frame(app, ctx, pane, vec![click(pos, true)]);
            pane_frame(app, ctx, pane, vec![click(pos, false)]);
            pane_frame(app, ctx, pane, vec![]);
            if egui::Popup::is_any_open(ctx) {
                return true;
            }
        }
    }
    false
}

/// The project and the state of the application `pane` is looked at with: rows it has a menu for.
fn app_with_rows(pane: Pane) -> (egui::Context, App) {
    use openecraft_core::model;
    use ToolPane as T;
    let example = match pane {
        Pane::Tool(T::Plugs | T::Structure | T::LibraryItems) => "pump_station",
        Pane::Tool(T::Process) => "pneumatic_press",
        Pane::Tool(T::Revisions | T::ChangeRequests) => "engineering_workflow",
        Pane::LightingView | Pane::Tool(T::Buildings) => "plant_buildings",
        Pane::LayoutProperties | Pane::Tool(T::Lighting | T::LightingResults | T::LightingYear) => "office_lighting",
        _ => "conveyor",
    };
    let mut prj = openecraft_core::sample::example(example).unwrap();
    let name = || "Menu test".to_string();
    match pane {
        Pane::Navigator(LeftTab::Layers) => prj.layers.push(openecraft_core::graphics::Layer::new("Notes")),
        Pane::Navigator(LeftTab::Review) => {
            let page = prj.pages[0].id;
            openecraft_core::review::add_comment(&mut prj, page, openecraft_core::geom::p(1.0, 1.0), "user", "2026-12-27", "text");
        }
        Pane::Tool(T::ConnectionClasses) => prj.connection_classes.push(model::potentials::ConnectionClass { name: name(), ..Default::default() }),
        Pane::Tool(T::Preplanning) => {
            let id = prj.new_id();
            prj.preplanning.segments.push(model::preplanning::Segment { id, name: name(), ..Default::default() });
        }
        Pane::Tool(T::PlcHardware) => {
            let id = prj.new_id();
            prj.plc.stations.push(model::plc_hw::Station { id, name: name(), ..Default::default() });
        }
        Pane::Tool(T::MonitoredParts) => prj.monitored_parts.push(model::monitored::MonitoredPart { part: name(), allowed: 1, ..Default::default() }),
        Pane::Tool(T::Integration) => prj.integration.profiles.push(model::integration::Profile { name: name(), ..Default::default() }),
        Pane::Tool(T::Languages) => prj.languages.targets.push("de".into()),
        Pane::Tool(T::Configurator) => prj.configuration.options.push(model::config::ConfigOption { name: name(), ..Default::default() }),
        Pane::Tool(T::ProjectTemplate) => prj.template.parameters.push(model::project_template::TemplateParameter { name: name(), ..Default::default() }),
        Pane::Tool(T::ReportBlocks) => prj.report_blocks.push(model::report_blocks::ReportBlock { name: name(), ..Default::default() }),
        Pane::Tool(T::WorkingSections) => prj.forms.view_defs.push(openecraft_core::forms::ViewDef { name: "menu_test".into(), root: openecraft_core::forms::ReportRoot::Page, working_section: true, ..Default::default() }),
        Pane::Tool(T::Forms) => {
            let mut form = openecraft_core::forms::builtin().remove(0);
            form.name = name();
            prj.forms.title_blocks.push(form);
        }
        Pane::Tool(T::Lighting) => {
            let id = prj.new_id();
            let room = prj.layout.enclosures.iter_mut().find(|e| e.is_room()).unwrap();
            room.task_areas.push(model::lighting::TaskArea { id, ..Default::default() });
        }
        Pane::Tool(T::PropertyDatabase) => {
            let own = openecraft_core::properties::PropDef { key: "user.menu_test".into(), name: name(), ..Default::default() };
            openecraft_core::properties::merge_library(&mut prj, openecraft_core::properties::Library { properties: vec![own], ..Default::default() });
        }
        _ => {}
    }
    let (ctx, mut app) = app(prj);
    app.session.page = app.session.prj.pages.iter().position(|p| p.symbols.len() > 3).unwrap_or(0);
    let prj = &app.session.prj;
    let symbols = &prj.pages[app.session.page].symbols;
    let with_part = symbols.iter().find(|s| prj.devices.get(&s.tag).is_some_and(|d| !d.parts.is_empty()));
    app.editor.selection = with_part.or(symbols.first()).map(|s| s.id).into_iter().collect();
    match pane {
        Pane::Properties => app.props_tab = properties_panel::PropTab::Parts,
        Pane::Navigator(LeftTab::Review) => app.review_ui.all_pages = true,
        Pane::Tool(T::PagePreview) => app.page_preview.show(vec![prj.pages[0].id], &app.page_marks),
        Pane::Tool(T::PropertyDatabase) => app.properties_ui.filter = name(),
        Pane::Tool(T::Find) => {
            let query = openecraft_core::search::Query { text: "a".into(), ..Default::default() };
            (app.find_ui.hits, app.find_ui.searched) = (openecraft_core::search::find(prj, &query).unwrap(), true);
        }
        Pane::Tool(T::Macros) => app.macro_lib.macros = vec![openecraft_core::macros::Macro { name: name(), ..Default::default() }],
        Pane::Tool(T::Compare) => {
            app.compare_ui.runner = Some(openecraft_jobs::Runner::inline());
            app.compare_ui.set_source(name(), openecraft_core::sample::example("pump_station").unwrap());
        }
        Pane::Tool(T::Electrical) => app.electrical_ui.tab = electrical_ui::Tab::Loads,
        Pane::Tool(T::Integration) => app.integration_ui.tab = integration_ui::Tab::Profiles,
        Pane::Tool(T::Projects) => app.projects_ui.db.entries.push(openecraft_core::projects::Entry { path: "plant.oecproj".into(), name: name(), ..Default::default() }),
        Pane::Tool(T::Forms) => app.forms_ui.form = name(),
        Pane::Tool(T::SessionLog) => app.session_log.add(0, &Message { text: name(), detail: String::new(), level: crate::style::Level::Info }),
        Pane::Tool(T::BulkReplace) => app.bulk_replace.source = symbols.iter().find(|s| !s.tag.is_empty()).map(|s| s.sym.to_string()),
        Pane::Tool(T::Parts) => app.parts_ui.filter.text = "contactor".into(),
        Pane::Tool(T::PluginCommands) => app.plugin_cmds.query = "statistics".into(),
        Pane::Tool(T::Lighting) => {
            let room = prj.layout.enclosures.iter().position(|e| !e.task_areas.is_empty()).unwrap();
            app.lighting.view.show_room(prj, room);
        }
        _ => {}
    }
    (ctx, app)
}

/// Why `pane` has no menu of a right click with the rows of [`app_with_rows`]; `None`: it must have one.
fn no_menu(pane: Pane) -> Option<&'static str> {
    use ToolPane as T;
    let Pane::Tool(tool) = pane else { return None };
    match tool {
        T::Help => Some("sections of a text, nothing to do with one"),
        T::PageProperties => Some("a form"),
        T::Timing => Some("a diagram: a click on the name of a probe takes it away"),
        T::Assistant => Some("the messages of a chat; the rows need a service that answers"),
        T::PluginPanes => Some("a plugin draws it"),
        T::PlcProgram => Some("rows (with a menu) only while the simulation runs"),
        T::ImportPreview => Some("rows (with a menu) only once a file is read"),
        T::ReplayConflicts => Some("rows (with a menu) only for conflicts of the operation journal"),
        T::Branches | T::History => Some("rows (with a menu) only in a project folder"),
        T::Git => Some("rows (with a menu) only in a project folder under git"),
        T::DataPortal | T::ProjectServer | T::Vault => Some("rows (with a menu) only once signed in to a server"),
        _ => None,
    }
}

/// #221, roadmap 1.16: a new pane needs a menu for its rows, or a reason in [`no_menu`].
#[test]
fn a_right_click_opens_a_menu_in_every_pane_with_rows() {
    let mut wrong = Vec::new();
    for pane in Pane::all() {
        let (ctx, mut app) = app_with_rows(pane);
        let menu = has_menu(&mut app, &ctx, pane);
        if menu == no_menu(pane).is_some() {
            let mut shown = pane_frame(&mut app, &ctx, pane, vec![]);
            shown.truncate(40);
            wrong.push(format!("{pane:?}, a menu: {menu}, shown: {shown:?}"));
        }
    }
    assert!(wrong.is_empty(), "a menu of a right click is missing, or there is one now (true) although `no_menu` tells why not:\n{}", wrong.join("\n"));
}

/// The texts of the context menu of the page.
fn context_menu(app: &mut App, ctx: &egui::Context) -> Vec<String> {
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600., 3000.))), ..Default::default() };
    let out = ctx.run_ui(input, |ui| app.page_context_menu(ui));
    let texts = out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect();
    out.drop_without_applying_deltas();
    texts
}

/// #2707: every item has its properties in its context menu, what is on a layer the layers too.
#[test]
fn the_context_menu_of_an_item_has_its_properties_and_its_layer() {
    use openecraft_core::model::{Shape, TextItem};
    let mut prj = openecraft_core::sample::demo_project();
    prj.layers.push(openecraft_core::graphics::Layer::new("Lane"));
    prj.pages[1].texts.push(TextItem { id: 890_001, text: "Note".into(), ..Default::default() });
    prj.pages[1].graphics_mut().shapes_mut().push(Shape { id: 890_002, ..Default::default() });
    let (symbol, wire) = (prj.pages[1].symbols[0].id, prj.pages[1].wires[0].id);
    let (ctx, mut app) = app(prj);
    let layer = |app: &App, id| openecraft_core::graphics::item_layer(&app.session.prj.pages[1], id).map(String::from);
    for (ids, layered) in [(vec![890_001], true), (vec![890_002], true), (vec![symbol], false), (vec![wire], false), (vec![890_001, symbol, wire], true)] {
        app.editor.selection = ids.iter().copied().collect();
        let texts = context_menu(&mut app, &ctx);
        let count = |text: &str| texts.iter().filter(|t| *t == text).count();
        assert_eq!((count("Properties…"), count("F2"), count("Layer")), (1, 1, usize::from(layered)), "{ids:?}: {texts:?}");
    }
    app.editor.selection = [890_001, 890_002, symbol].into();
    let rev = app.session.history.rev;
    test_steps::click(&ctx, "Layer", |ui| app.page_context_menu(ui));
    test_steps::click(&ctx, "Lane", |ui| app.page_context_menu(ui));
    app.session.commit(true);
    assert_eq!((layer(&app, 890_001).as_deref(), layer(&app, 890_002).as_deref()), (Some("Lane"), Some("Lane")));
    assert_eq!(app.session.history.rev, rev + 1, "one step");
    app.session.undo();
    assert_eq!((layer(&app, 890_001).as_deref(), layer(&app, 890_002).as_deref()), (Some(""), Some("")));
    test_steps::click(&ctx, "Properties…", |ui| app.page_context_menu(ui));
    assert!(app.props_window || app.focus_pane == Some(Pane::Properties));
    // On a page that cannot be edited the layer cannot be changed.
    app.simulation.sim.start(&app.session.prj, &app.session.analysis, &app.plugins);
    let texts = context_menu(&mut app, &ctx);
    assert!(texts.iter().any(|t| t == "Properties…") && !texts.iter().any(|t| t == "Layer"), "{texts:?}");
}

/// The texts of a whole frame of the application with `events`, with their places.
fn app_texts(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>, time: f64) -> Vec<(String, egui::Rect)> {
    fn find(shape: &egui::Shape, at: &mut Vec<(String, egui::Rect)>) {
        match shape {
            egui::Shape::Text(t) => at.push((t.galley.text().to_string(), t.galley.rect.translate(t.pos.to_vec2()))),
            egui::Shape::Vec(v) => v.iter().for_each(|s| find(s, at)),
            _ => {}
        }
    }
    let mut frame = eframe::Frame::_new_kittest();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))), events, time: Some(time), ..Default::default() };
    let mut full = ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut frame));
    let mut at = Vec::new();
    full.shapes.iter().for_each(|c| find(&c.shape, &mut at));
    full.textures_delta.clear();
    at
}

#[test]
fn a_button_of_a_docked_pane_opens_another_pane() {
    // Issue #2799: the request made while the pane was drawn was forgotten at the end of the frame.
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    let cables = Pane::Tool(ToolPane::Cables);
    app.close_pane(cables);
    app.show_tab(LeftTab::Cables);
    app.session.refresh(&app.plugins, false);
    while app.session.opening().is_some() {
        app.session.opening_shown();
        app.session.refresh(&app.plugins, false);
    }
    let mut time = 0.0;
    let mut frame = |app: &mut App, events: Vec<egui::Event>| {
        time += 0.1;
        app_texts(app, &ctx, events, time)
    };
    let texts = (0..4).map(|_| frame(&mut app, Vec::new())).last().unwrap();
    assert!(!app.pane_shown(cables));
    let pos = texts.iter().find(|(t, _)| t == "Cables…").unwrap_or_else(|| panic!("no button in {texts:?}")).1.center();
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(&mut app, vec![egui::Event::PointerMoved(pos), button(true)]);
    frame(&mut app, vec![button(false)]);
    frame(&mut app, Vec::new());
    assert!(app.pane_shown(cables), "the button opened it");
    // Closed, it stays closed.
    app.close_pane(cables);
    app.forget_request(cables);
    frame(&mut app, Vec::new());
    assert!(!app.pane_shown(cables));
}

#[test]
fn floating_pane_uses_left_top_pivot_and_converts_legacy_right_top_state() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    let pane = Pane::Tool(ToolPane::Tables);
    let id = egui::Id::unique(("floating", pane));
    let layer = egui::LayerId::new(egui::Order::Middle, id);
    app.floating.push(pane);
    ctx.memory_mut(|mem| {
        mem.areas_mut().set_state(layer, egui::AreaState { pivot: egui::Align2::RIGHT_TOP, pivot_pos: Some(egui::pos2(1200.0, 140.0)), size: Some(egui::vec2(500.0, 300.0)), interactable: true, last_became_visible_at: None });
    });
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| {
        app.floating_panes(ui.ctx());
    }).drop_without_applying_deltas();
    let area = egui::AreaState::load(&ctx, id).unwrap();
    assert_eq!(area.pivot, egui::Align2::LEFT_TOP);
    assert!((area.left_top_pos().x - 700.0).abs() < 1.0, "{:?}", area.left_top_pos());
}

#[test]
fn double_clicking_floating_title_bar_docks_pane_and_symbol_editor_opens_docked() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    let editor = Pane::Tool(ToolPane::SymbolEditor);

    // Full-page editors open docked by default and auto-hide schematic side panels.
    app.show_pane(editor);
    assert!(!app.floating.contains(&editor) && crate::dock::find(&app.dock, editor).is_some());
    assert!(!crate::dock::visible(&app.dock).contains(&Pane::Navigator(LeftTab::Pages)));
    assert!(!crate::dock::visible(&app.dock).contains(&Pane::Properties));
    assert_eq!(app.cmd_checked(Cmd::ToggleLeftPanel), Some(false));
    assert_eq!(app.cmd_checked(Cmd::ToggleRightPanel), Some(false));
    assert_eq!(app.cmd_checked(Cmd::ToggleBottomPanel), Some(true));

    // Floating it restores side panels; double-clicking its title bar docks it back instead of collapsing.
    app.pane_request(PaneRequest::Float(editor), None);
    assert!(app.floating.contains(&editor));
    assert!(crate::dock::visible(&app.dock).contains(&Pane::Properties));
    assert_eq!(app.cmd_checked(Cmd::ToggleRightPanel), Some(true));
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    let run = |app: &mut App, t: f64, events: Vec<egui::Event>| {
        ctx.run_ui(egui::RawInput { time: Some(t), screen_rect: Some(screen), events, ..Default::default() }, |ui| {
            app.floating_panes(ui.ctx());
        }).drop_without_applying_deltas();
    };
    run(&mut app, 0.0, Vec::new());
    let id = egui::Id::unique(("floating", editor));
    let area = egui::AreaState::load(&ctx, id).unwrap();
    let title_pos = area.left_top_pos() + egui::vec2(80.0, 12.0);
    let click = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    run(&mut app, 0.1, vec![egui::Event::PointerMoved(title_pos), click(title_pos, true)]);
    run(&mut app, 0.12, vec![click(title_pos, false)]);
    run(&mut app, 0.18, vec![click(title_pos, true)]);
    run(&mut app, 0.20, vec![click(title_pos, false)]);
    assert!(!app.floating.contains(&editor), "double-clicking title bar should dock the pane");
    assert!(crate::dock::find(&app.dock, editor).is_some());
}

#[test]
fn a_double_click_on_what_lies_over_a_title_bar_docks_nothing() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    let editor = Pane::Tool(ToolPane::SymbolEditor);
    app.pane_request(PaneRequest::Float(editor), None);
    assert!(app.floating.contains(&editor));
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    let run = |app: &mut App, t: f64, over: Option<egui::Pos2>, events: Vec<egui::Event>| {
        ctx.run_ui(egui::RawInput { time: Some(t), screen_rect: Some(screen), events, ..Default::default() }, |ui| {
            app.floating_panes(ui.ctx());
            if let Some(at) = over {
                egui::Area::new(egui::Id::unique("over the title bar")).order(egui::Order::Foreground).fixed_pos(at - egui::vec2(20.0, 10.0)).show(ui.ctx(), |ui| {
                    ui.allocate_space(egui::vec2(200.0, 40.0));
                });
            }
        }).drop_without_applying_deltas();
    };
    run(&mut app, 0.0, None, Vec::new());
    let area = egui::AreaState::load(&ctx, egui::Id::unique(("floating", editor))).unwrap();
    let at = area.left_top_pos() + egui::vec2(80.0, 12.0);
    let click = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    run(&mut app, 0.05, Some(at), Vec::new());
    run(&mut app, 0.1, Some(at), vec![egui::Event::PointerMoved(at), click(true)]);
    run(&mut app, 0.12, Some(at), vec![click(false)]);
    run(&mut app, 0.18, Some(at), vec![click(true)]);
    run(&mut app, 0.20, Some(at), vec![click(false)]);
    assert!(app.floating.contains(&editor));
}

#[test]
fn side_panel_toggle_commands_and_non_canvas_right_panel_auto_hide() {
    let (ctx, mut app) = app(openecraft_core::sample::demo_project());
    let reports = Pane::Tool(ToolPane::Reports);

    // Docked Reports hides only the right side panel; the left panel stays visible.
    app.show_pane(reports);
    assert!(!app.floating.contains(&reports) && crate::dock::find(&app.dock, reports).is_some());
    assert!(crate::dock::visible(&app.dock).contains(&Pane::Navigator(LeftTab::Pages)));
    assert!(!crate::dock::visible(&app.dock).contains(&Pane::Properties));
    assert_eq!(app.cmd_checked(Cmd::ToggleLeftPanel), Some(true));
    assert_eq!(app.cmd_checked(Cmd::ToggleRightPanel), Some(false));

    // ToggleRightPanel reveals the right panel on demand; ToggleLeftPanel/ToggleBottomPanel hide theirs.
    app.run(&ctx, Cmd::ToggleRightPanel);
    assert_eq!(app.cmd_checked(Cmd::ToggleRightPanel), Some(true));
    assert!(crate::dock::visible(&app.dock).contains(&Pane::Properties));
    app.run(&ctx, Cmd::ToggleBottomPanel);
    assert_eq!(app.cmd_checked(Cmd::ToggleBottomPanel), Some(false));
    app.run(&ctx, Cmd::ToggleBottomPanel);
    assert_eq!(app.cmd_checked(Cmd::ToggleBottomPanel), Some(true));

    // Edit in table opens docked and hides both left and right side panels.
    let tables = Pane::Tool(ToolPane::Tables);
    app.show_pane(tables);
    assert!(!app.floating.contains(&tables) && crate::dock::find(&app.dock, tables).is_some());
    assert_eq!(app.cmd_checked(Cmd::ToggleLeftPanel), Some(false));
    assert_eq!(app.cmd_checked(Cmd::ToggleRightPanel), Some(false));

    // Per-pane menu overrides update visibility immediately and reset with Reset pane layout.
    app.pane_request(PaneRequest::AutoHideSide(tables, crate::dock::Edge::Left, false), None);
    assert_eq!(app.cmd_checked(Cmd::ToggleLeftPanel), Some(true));
    assert!(!app.shell.panel_auto_hide.hides(tables, crate::dock::Edge::Left));
    app.reset_layout();
    assert!(app.shell.panel_auto_hide.hides(tables, crate::dock::Edge::Left));
}
