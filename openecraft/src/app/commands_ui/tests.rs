use super::*;
use super::super::tests::{errors, one_named_step, snapshot};
// uses of the module

#[test]
fn commands_in_settings_keep_the_window_contents_open() {
    let ctx = egui::Context::default();
    let mut open = true;
    for frame in 0..4 {
        ctx.run_ui(egui::RawInput { time: Some(frame as f64), ..Default::default() }, |ui| {
            let response = egui::Window::new(tr("Settings")).collapsible(false).open(&mut open).show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Updates"));
                    close_command_menu(ui);
                    assert!(!ui.will_parent_close());
                });
            }).unwrap();
            assert!(response.inner.is_some(), "Settings lost its contents in frame {frame}");
        }).textures_delta.clear();
        assert!(open);
    }
}

#[test]
fn commands_in_menus_still_close_the_menu() {
    let ctx = egui::Context::default();
    let mut open = true;
    let mut shown = false;
    ctx.run_ui(egui::RawInput::default(), |ui| {
        let button = ui.button(tr("Help"));
        egui::Popup::menu(&button).open_bool(&mut open).show(|ui| {
            shown = true;
            ui.horizontal(|ui| {
                close_command_menu(ui);
                assert!(ui.will_parent_close());
            });
        });
    }).textures_delta.clear();
    assert!(shown);
    assert!(!open);
}

#[test]
fn home_paste_keeps_the_coordinates_on_another_page_and_in_another_project() {
    use openecraft_core::model::{PageKind, Wire};
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let blank = || {
        let mut prj = Project::default();
        ops::add_page(&mut prj, PageKind::Schematic, 1);
        prj
    };
    let (a, b) = (openecraft_core::geom::p(100.0, 100.0), openecraft_core::geom::p(100.0, 140.0));
    let mut prj = blank();
    prj.pages[0].wires.push(Wire { id: 500, a, b, ..Default::default() });
    prj.fix_next_id();
    app.replace_project(prj, None);
    app.active_doc = Pane::Page;
    app.session.page = 0;
    app.editor.selection = std::collections::BTreeSet::from([500]);
    app.exec(&ctx, Cmd::Copy);
    let wires = |app: &App, page: usize| app.session.prj.pages[page].wires.iter().map(|w| (w.a, w.b)).collect::<Vec<_>>();
    app.session.page = 1;
    app.exec(&ctx, Cmd::Paste);
    assert_eq!(wires(&app, 1), [(a, b)]);
    // Its first page has the id of the page copied from, but it is another page.
    let other = blank();
    let copied_from = app.session.prj.pages[0].id;
    assert_eq!(other.pages[0].id, copied_from);
    app.replace_project(other, None);
    app.session.page = 0;
    app.exec(&ctx, Cmd::Paste);
    assert_eq!(wires(&app, 0), [(a, b)]);
}

#[test]
fn undo_analyses_the_project_before_the_panes_read_it() {
    use openecraft_core::installation as inst;
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::example("electrical_room").expect("example"), None);
    app.session.refresh(&app.plugins, false);
    while app.session.opening().is_some() {
        app.session.opening_shown();
        app.session.refresh(&app.plugins, false);
    }
    // A socket outlet put into a room and into the schematic of a circuit.
    let breaker = inst::breakers(&app.session.prj, &app.session.analysis.netlist).into_iter().next().expect("breaker").tag;
    {
        let mut prj = app.session.prj.test_edit();
        let ri = prj.layout.enclosures.iter().position(|e| e.is_room()).expect("room");
        let (lo, _) = openecraft_core::panel::bounds(&openecraft_core::panel::outline(&prj.layout.enclosures[ri]));
        let q = openecraft_core::panel::site_poses(&prj)[ri].apply([lo[0] + 10.0, 0.0, lo[1] + 1000.0]);
        let id = inst::place_at(&mut prj, ri, "GEN.SOCKET-F-UP", [q[0], q[2]], None).expect("placed");
        inst::into_schematic(&mut prj, &breaker, id, &inst::Options::default()).expect("in the schematic");
    }
    app.session.commit(true);
    app.session.refresh(&app.plugins, false);
    app.run(&ctx, Cmd::Undo);
    let an = &app.session.analysis;
    inst::circuits(&app.session.prj, &an.netlist, &an.connections, None);
    app.run(&ctx, Cmd::Redo);
    let an = &app.session.analysis;
    inst::circuits(&app.session.prj, &an.netlist, &an.connections, None);
}

#[test]
fn undo_from_the_ribbon_leaves_the_device_index_to_the_next_frame() {
    use openecraft_core::installation as inst;
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::example("electrical_room").expect("example"), None);
    app.session.refresh(&app.plugins, false);
    while app.session.opening().is_some() {
        app.session.opening_shown();
        app.session.refresh(&app.plugins, false);
    }
    let devices = |app: &App| app.session.index.devices.keys().cloned().collect::<Vec<String>>();
    let before = devices(&app);
    let breaker = inst::breakers(&app.session.prj, &app.session.analysis.netlist).into_iter().next().expect("breaker").tag;
    {
        let mut prj = app.session.prj.test_edit();
        let ri = prj.layout.enclosures.iter().position(|e| e.is_room()).expect("room");
        let (lo, _) = openecraft_core::panel::bounds(&openecraft_core::panel::outline(&prj.layout.enclosures[ri]));
        let q = openecraft_core::panel::site_poses(&prj)[ri].apply([lo[0] + 10.0, 0.0, lo[1] + 1000.0]);
        let id = inst::place_at(&mut prj, ri, "GEN.SOCKET-F-UP", [q[0], q[2]], None).expect("placed");
        inst::into_schematic(&mut prj, &breaker, id, &inst::Options::default()).expect("in the schematic");
    }
    app.session.commit(true);
    app.session.refresh(&app.plugins, false);
    let placed = devices(&app);
    assert_ne!(before, placed);
    // As in `ui`: the index is held while the ribbon runs the command, put back after.
    let frame =|app: &mut App, cmd| {
        let idx = std::mem::take(&mut app.session.index);
        app.run(&ctx, cmd);
        app.session.index = idx;
        app.session.refresh(&app.plugins, false);
    };
    frame(&mut app, Cmd::Undo);
    assert_eq!(devices(&app), before);
    frame(&mut app, Cmd::Redo);
    assert_eq!(devices(&app), placed);
}

/// An app with the demo project whose page editor has a view to go back to.
fn app_with_a_view_left() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    app.active_doc = Pane::Page;
    app.session.page = 0;
    app.editor.fit_pending = false;
    app.editor.track_view(&app.session.prj, 0, 0.0);
    app.editor.zoom *= 2.0;
    app.editor.track_view(&app.session.prj, 0, 1.0);
    assert!(app.cmd_enabled(Cmd::ViewBack));
    (app, ctx)
}

/// A key pressed while the text field `hello world` has the keyboard with its cursor at
/// `at`: the text and the cursor after it.
fn typed_key(app: &mut App, ctx: &egui::Context, key: egui::Key, modifiers: egui::Modifiers, at: usize) -> (String, usize) {
    use egui::text::{CCursor, CCursorRange, CharIndex};
    use egui::text_edit::TextEditState;
    let id = egui::Id::unique("typed");
    let mut text = String::from("hello world");
    let screen = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0)));
    ctx.run_ui(egui::RawInput { screen_rect: screen, ..Default::default() }, |ui| {
        ui.add(egui::TextEdit::singleline(&mut text).id(id)).request_focus();
    })
    .textures_delta
    .clear();
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(CharIndex(at)))));
    state.store(ctx, id);
    let event = egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
    let input = egui::RawInput { screen_rect: screen, events: vec![egui::Event::ModifiersChanged(modifiers), event], ..Default::default() };
    ctx.run_ui(input, |ui| {
        app.command_keys(ui.ctx());
        ui.add(egui::TextEdit::singleline(&mut text).id(id));
    })
    .textures_delta
    .clear();
    let cursor = TextEditState::load(ctx, id).and_then(|s| s.cursor.char_range()).expect("cursor");
    (text, cursor.primary.index.0)
}

#[test]
fn view_back_leaves_alt_left_to_a_text_field_with_the_keyboard() {
    let (mut app, ctx) = app_with_a_view_left();
    let zoom = app.editor.zoom;
    let (_, cursor) = typed_key(&mut app, &ctx, egui::Key::ArrowLeft, egui::Modifiers::ALT, 11);
    assert_eq!(cursor, 6, "a word to the left");
    assert_eq!(app.editor.zoom, zoom);
    assert!(!app.editor.can_step_view(&app.session.prj, true), "no step was made");
}

#[test]
fn delete_completely_leaves_ctrl_delete_to_a_text_field_with_the_keyboard() {
    let (mut app, ctx) = app_with_a_view_left();
    let id = app.session.prj.pages.iter().flat_map(|p| &p.symbols).map(|s| s.id).next().expect("a symbol");
    let page = app.session.prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.id == id)).unwrap();
    app.session.page = page;
    app.editor.selection = std::collections::BTreeSet::from([id]);
    assert!(app.cmd_enabled(Cmd::DeleteCompletely));
    let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    let (text, _) = typed_key(&mut app, &ctx, egui::Key::Delete, ctrl, 0);
    assert!(!text.starts_with("hello"), "the next word went: {text:?}");
    assert!(app.session.prj.pages[page].symbols.iter().any(|s| s.id == id), "the device stays");
}

#[test]
fn ctrl_delete_still_deletes_completely_while_a_checkbox_has_the_keyboard() {
    let (mut app, ctx) = app_with_a_view_left();
    let id = app.session.prj.pages.iter().flat_map(|p| &p.symbols).map(|s| s.id).next().expect("a symbol");
    let page = app.session.prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.id == id)).unwrap();
    app.session.page = page;
    app.editor.selection = std::collections::BTreeSet::from([id]);
    let screen = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0)));
    let mut on = false;
    ctx.run_ui(egui::RawInput { screen_rect: screen, ..Default::default() }, |ui| {
        ui.checkbox(&mut on, tr("Grid")).request_focus();
    })
    .textures_delta
    .clear();
    let ctrl = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    let event = egui::Event::Key { key: egui::Key::Delete, physical_key: None, pressed: true, repeat: false, modifiers: ctrl };
    let input = egui::RawInput { screen_rect: screen, events: vec![egui::Event::ModifiersChanged(ctrl), event], ..Default::default() };
    ctx.run_ui(input, |ui| {
        assert!(ui.ctx().egui_wants_keyboard_input() && !ui.ctx().text_edit_focused());
        app.command_keys(ui.ctx());
        ui.checkbox(&mut on, tr("Grid"));
    })
    .textures_delta
    .clear();
    assert!(!app.session.prj.pages[page].symbols.iter().any(|s| s.id == id), "no text field: the device went");
}

#[test]
fn view_back_waits_while_the_panel_layout_is_worked_in() {
    let (mut app, ctx) = app_with_a_view_left();
    app.active_doc = Pane::LayoutView;
    let workspace = app.workspace;
    assert!(!app.cmd_enabled(Cmd::ViewBack));
    app.run(&ctx, Cmd::ViewBack);
    assert_eq!((app.active_doc, app.workspace, app.session.page), (Pane::LayoutView, workspace, 0));
    assert!(!app.editor.can_step_view(&app.session.prj, true), "no step was made");
}

/// A frame of the second page (pane 1) on page `i`, as its draw records it.
fn draw_second(app: &mut App, i: usize, t: f64) {
    let slot = app.views.slots.iter_mut().find(|s| s.view == 1).expect("second page");
    slot.editor.fit_pending = false;
    slot.editor.track_view(&app.session.prj, i, t);
}

/// The demo project with its page frozen on page 0, which sent two cross references
/// to the second page: to page 1, then to page 2.
fn frozen_page_with_two_jumps() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    app.active_doc = Pane::Page;
    app.session.page = 0;
    app.editor.fit_pending = false;
    app.editor.track_view(&app.session.prj, 0, 0.0);
    assert!(!app.cmd_enabled(Cmd::ViewBack));
    app.run(&ctx, Cmd::FreezePage);
    app.goto(1, 0);
    draw_second(&mut app, 1, 3.0);
    app.goto(2, 0);
    draw_second(&mut app, 2, 4.0);
    assert_eq!(app.session.page, 0, "the frozen page stays");
    (app, ctx)
}

fn page_of_second(app: &App) -> Option<u64> {
    app.views_to_store().into_iter().find(|s| s.0 == 1).map(|s| s.1)
}

#[test]
fn view_back_acts_on_the_page_pane_a_frozen_page_sent_a_cross_reference_to() {
    let (mut app, ctx) = frozen_page_with_two_jumps();
    app.views.slots.iter_mut().find(|s| s.view == 1).unwrap().editor.selection.insert(1);
    // View back undoes the jump in the second page, not in the frozen one.
    assert!(app.cmd_enabled(Cmd::ViewBack));
    app.run(&ctx, Cmd::ViewBack);
    assert_eq!(app.session.page, 0);
    assert_eq!(page_of_second(&app), Some(app.session.prj.pages[1].id));
    assert!(app.views.slots.iter().find(|s| s.view == 1).unwrap().editor.selection.is_empty(), "another page: nothing selected");
    draw_second(&mut app, 1, 5.0);
    assert!(app.cmd_enabled(Cmd::ViewForward));
    // Working in another page pane ends it: the frozen page has no view to go back to.
    assert_eq!(app.enter_page_view(Pane::PageView(1), true), None);
    assert_eq!(app.enter_page_view(Pane::Page, true), None);
    assert_eq!(app.views.state.focus, 0);
    assert!(!app.cmd_enabled(Cmd::ViewBack) && !app.cmd_enabled(Cmd::ViewForward));
}

#[test]
fn view_back_leaves_a_closed_second_page_closed() {
    let (mut app, ctx) = frozen_page_with_two_jumps();
    crate::dock::close(&mut app.dock, Pane::PageView(1));
    assert!(!app.cmd_enabled(Cmd::ViewBack), "the frozen page has no view to go back to");
    app.run(&ctx, Cmd::ViewBack);
    assert!(crate::dock::find(&app.dock, Pane::PageView(1)).is_none());
    assert_eq!(page_of_second(&app), Some(app.session.prj.pages[2].id));
}

#[test]
fn a_page_turned_in_the_frozen_page_takes_view_back_again() {
    let (mut app, ctx) = frozen_page_with_two_jumps();
    app.run(&ctx, Cmd::NextPage);
    // Its frame: the page worked in records the turn.
    app.editor.track_view(&app.session.prj, app.session.page, 5.0);
    app.leave_page_view(None);
    app.run(&ctx, Cmd::ViewBack);
    assert_eq!(app.session.page, 0, "the frozen page went back");
    assert_eq!(page_of_second(&app), Some(app.session.prj.pages[2].id), "the second page stays");
}

#[test]
fn view_back_in_the_window_of_another_project_acts_on_its_own_page() {
    let (mut app, ctx) = frozen_page_with_two_jumps();
    app.open_project_window(openecraft_core::sample::demo_project(), None);
    let n = *app.projects.ids().last().unwrap();
    app.activate(n);
    app.active_doc = Pane::Project(n);
    assert!(!app.cmd_enabled(Cmd::ViewBack), "its page has no view left; the jumps of the main project are not its own");
    app.editor.fit_pending = false;
    app.editor.track_view(&app.session.prj, 0, 0.0);
    app.editor.zoom *= 2.0;
    app.editor.track_view(&app.session.prj, 0, 1.0);
    assert!(app.cmd_enabled(Cmd::ViewBack));
    app.run(&ctx, Cmd::ViewBack);
    assert!(app.editor.can_step_view(&app.session.prj, true), "its own page stepped back");
    app.activate(crate::projects::MAIN);
    assert_eq!(page_of_second(&app), Some(app.session.prj.pages[2].id), "the second page of the main project stays");
}

fn app_with(prj: Project) -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.session = crate::session::Session::new(prj, None);
    app.closed = false;
    (app, ctx)
}

/// Checks that `f` told an error and changed nothing, not even by a step.
fn changes_nothing(app: &mut App, what: &str, f: impl FnOnce(&mut App)) {
    let (before, rev, writes) = (snapshot(app), app.session.history.rev, app.session.prj.writes());
    app.messages.clear();
    f(app);
    assert!(!errors(app).is_empty(), "{what}: no error told");
    assert!(snapshot(app) == before && app.session.history.rev == rev && app.session.prj.writes() == writes, "{what} changed the project");
}

/// Checks that `f` neither changed the project nor made a step.
fn no_step(app: &mut App, what: &str, f: impl FnOnce(&mut App)) {
    let (before, rev) = (snapshot(app), app.session.history.rev);
    f(app);
    assert!(snapshot(app) == before && app.session.history.rev == rev, "{what} made a step");
}

fn blank_page(prj: &mut Project) -> usize {
    let at = prj.pages.len();
    ops::add_page(prj, PageKind::Schematic, at)
}

#[test]
fn the_page_commands_are_one_named_step_each() {
    let (mut app, ctx) = app_with(openecraft_core::sample::demo_project());
    app.session.page = 0;
    one_named_step(&mut app, "add_subpage", |app| app.exec(&ctx, Cmd::NewSubPage));
    assert_eq!(app.session.page, 1, "the sub-page is shown");
    let id = app.session.prj.pages[1].id;
    one_named_step(&mut app, "move_page", |app| app.exec(&ctx, Cmd::MovePageDown));
    assert_eq!(app.session.prj.pages[app.session.page].id, id, "the page moved is still shown");
    one_named_step(&mut app, "move_page", |app| app.exec(&ctx, Cmd::MovePageUp));
    one_named_step(&mut app, "move_page", |app| app.exec(&ctx, Cmd::MovePageDown));
    one_named_step(&mut app, "sort_pages", |app| app.exec(&ctx, Cmd::SortPages));
    assert_eq!(app.session.prj.pages[app.session.page].id, id, "the page sorted is still shown");
    no_step(&mut app, "sorting sorted pages", |app| app.exec(&ctx, Cmd::SortPages));
    let pages = app.session.prj.pages.len();
    one_named_step(&mut app, "delete_page", |app| app.delete_page(&ctx, 1));
    assert_eq!(app.session.prj.pages.len(), pages - 1);
}

#[test]
fn a_refused_page_command_changes_nothing() {
    let (mut app, ctx) = app_with(openecraft_core::sample::demo_project());
    // A released page.
    app.session.prj.test_edit().pages[1].locked = true;
    app.session = crate::session::Session::new(snapshot(&app), None);
    changes_nothing(&mut app, "deleting a released page", |app| app.delete_page(&ctx, 1));
    // The last page.
    let mut prj = openecraft_core::sample::demo_project();
    prj.pages.truncate(1);
    let (mut app, ctx) = app_with(prj);
    changes_nothing(&mut app, "deleting the last page", |app| app.delete_page(&ctx, 0));
}

/// The demo whose pages are changed by `f`, in the reverse order, with the wires of a page of symbols taken away;
/// that page.
fn demo_with(f: impl FnOnce(&mut Project)) -> (Project, usize) {
    let mut prj = openecraft_core::sample::demo_project();
    f(&mut prj);
    prj.pages.reverse();
    let page = prj.pages.iter().position(|pg| !pg.symbols.is_empty() && !pg.wires.is_empty()).unwrap();
    prj.pages[page].wires.clear();
    (prj, page)
}

#[test]
fn sorting_deleting_and_connecting_address_the_page_by_its_place_as_before() {
    let projects = [
        ("repeated ids", demo_with(|prj| prj.pages.iter_mut().for_each(|pg| pg.id = 0))),
        ("a name used twice", demo_with(|prj| prj.pages[1].name = prj.pages[0].name.clone())),
        ("a name with a blank", demo_with(|prj| prj.pages[0].name = "3 ".into())),
    ];
    for (what, (prj, page)) in projects {
        let (mut app, ctx) = app_with(prj);
        app.session.page = page;
        app.editor.selection = app.session.prj.pages[page].symbols.iter().map(|s| s.id).collect();
        one_named_step(&mut app, "autoconnect", |app| app.exec(&ctx, Cmd::AutoConnectSelection));
        app.session.page = 0;
        one_named_step(&mut app, "sort_pages", |app| app.exec(&ctx, Cmd::SortPages));
        let pages = app.session.prj.pages.len();
        one_named_step(&mut app, "delete_page", |app| app.delete_page(&ctx, 1));
        assert_eq!(app.session.prj.pages.len(), pages - 1, "{what}");
    }
}

/// A blank page with two pieces of a wire in a line, two symbols whose ends face each other, and a connection
/// definition on the wire.
fn drawing_project() -> (Project, usize) {
    let mut prj = openecraft_core::sample::demo_project();
    let page = blank_page(&mut prj);
    let p = openecraft_core::geom::p;
    let pg = &mut prj.pages[page];
    pg.wires.push(Wire { id: 9001, a: p(40.0, 200.0), b: p(80.0, 200.0), ..Default::default() });
    pg.wires.push(Wire { id: 9002, a: p(80.0, 200.0), b: p(120.0, 200.0), ..Default::default() });
    pg.conn_defs.push(ConnDef { id: 9003, pos: p(60.0, 200.0), color: "RD".into(), ..Default::default() });
    prj.fix_next_id();
    (prj, page)
}

#[test]
fn reset_text_position_is_one_step_and_offered_where_a_text_was_placed() {
    let (mut prj, page) = drawing_project();
    let p = openecraft_core::geom::p;
    for (id, sym) in [(9101, "term"), (9102, "coil")] {
        prj.pages[page].symbols.push(openecraft_core::model::SymbolInst { id, sym: sym.into(), pos: p(id as f32 - 9001.0, 100.0), tag: format!("-T{id}"), label: "1".into(), ..Default::default() });
    }
    prj.fix_next_id();
    let plain = prj.pages[page].symbols.clone();
    prj.pages[page].symbols.iter_mut().for_each(|s| s.tag_offset = Some(p(-20.0, 4.0)));
    let (mut app, ctx) = app_with(prj);
    app.session.page = page;
    app.active_doc = Pane::Page;
    assert!(!app.cmd_enabled(Cmd::ResetTextPosition), "nothing selected");
    app.editor.selection = std::collections::BTreeSet::from([9101, 9102]);
    assert!(app.cmd_enabled(Cmd::ResetTextPosition));
    one_named_step(&mut app, "reset_text", |app| app.exec(&ctx, Cmd::ResetTextPosition));
    assert!(app.session.prj.pages[page].symbols.iter().zip(&plain).all(|(s, was)| s.tag_offset == was.tag_offset && s.user_defined == was.user_defined));
    assert!(!app.cmd_enabled(Cmd::ResetTextPosition), "all at their automatic place");
}

#[test]
fn the_drawing_commands_are_one_named_step_each() {
    let (prj, page) = drawing_project();
    let (mut app, ctx) = app_with(prj);
    app.session.page = page;
    app.active_doc = Pane::Page;
    one_named_step(&mut app, "set_wire_colors", |app| app.exec(&ctx, Cmd::WireColours));
    one_named_step(&mut app, "apply_connection_definitions", |app| app.exec(&ctx, Cmd::ApplyConnDefs));
    one_named_step(&mut app, "join_collinear", |app| app.exec(&ctx, Cmd::JoinCollinear));
    no_step(&mut app, "joining joined wires", |app| app.exec(&ctx, Cmd::JoinCollinear));
    // A symbol of the demo turned and mirrored.
    let page = app.session.prj.pages.iter().position(|pg| !pg.symbols.is_empty()).unwrap();
    app.session.page = page;
    app.editor.selection = std::collections::BTreeSet::from([app.session.prj.pages[page].symbols[0].id]);
    one_named_step(&mut app, "rotate", |app| app.exec(&ctx, Cmd::Rotate));
    one_named_step(&mut app, "mirror", |app| app.exec(&ctx, Cmd::Mirror));
    // The symbols of a page of the demo with its wires taken away: connected again.
    let (mut app, ctx) = app_with(openecraft_core::sample::demo_project());
    let page = app.session.prj.pages.iter().position(|pg| !pg.symbols.is_empty() && !pg.wires.is_empty()).unwrap();
    app.session.prj.test_edit().pages[page].wires.clear();
    app.session = crate::session::Session::new(snapshot(&app), None);
    app.session.page = page;
    app.editor.selection = app.session.prj.pages[page].symbols.iter().map(|s| s.id).collect();
    one_named_step(&mut app, "autoconnect", |app| app.exec(&ctx, Cmd::AutoConnectSelection));
}

#[test]
fn a_refused_drawing_command_changes_nothing() {
    let (prj, page) = drawing_project();
    let (mut app, ctx) = app_with(prj);
    app.session.page = page;
    app.editor.selection = std::collections::BTreeSet::from([9001]);
    // The plugin switched off.
    app.plugins.set_enabled("potentials", false);
    assert!(app.plugins.command("set_wire_colors").is_none());
    changes_nothing(&mut app, "switching the wire colours", |app| app.exec(&ctx, Cmd::WireColours));
    // A protected symbol refuses the steps written on a copy.
    let mut prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|pg| !pg.symbols.is_empty()).unwrap();
    let id = prj.pages[page].symbols[0].id;
    prj.protection.objects.insert(id, openecraft_core::model::protection::Source::Manual);
    let (mut app, ctx) = app_with(prj);
    app.session.page = page;
    app.editor.selection = std::collections::BTreeSet::from([id]);
    // The session takes the edit of the protected object back and the reason is told.
    for cmd in [Cmd::Rotate, Cmd::Mirror] {
        let before = snapshot(&app);
        app.messages.clear();
        app.exec(&ctx, cmd);
        assert_eq!(snapshot(&app), before, "{cmd:?} changed a protected symbol");
        assert!(!errors(&app).is_empty(), "{cmd:?}: no reason told");
    }
}

#[test]
fn the_model_view_commands_are_one_named_step_each() {
    let mut prj = openecraft_core::sample::demo_project();
    let id = prj.layout.enclosures[0].id;
    let at = prj.pages.len();
    let page = ops::add_page(&mut prj, PageKind::Model(id), at);
    let (mut app, ctx) = app_with(prj);
    app.session.page = page;
    one_named_step(&mut app, "set_model_view", |app| app.exec(&ctx, Cmd::ModelViewSection));
    assert!(app.session.prj.pages[page].model.section.is_some());
    one_named_step(&mut app, "set_model_view", |app| app.exec(&ctx, Cmd::ModelViewExplode));
    assert!(app.session.prj.pages[page].model.explode > 0.0);
}

#[test]
fn a_view_is_added_to_a_model_view_page_from_the_ribbon() {
    use openecraft_core::model::ViewDir;
    let mut prj = openecraft_core::sample::demo_project();
    let id = prj.layout.enclosures[0].id;
    let at = prj.pages.len();
    let page = ops::add_page(&mut prj, PageKind::Model(id), at);
    let (mut app, ctx) = app_with(prj);
    app.session.page = page;
    assert!(app.cmd_enabled(Cmd::ModelViewAdd) && !app.cmd_enabled(Cmd::ModelViewDimension));
    one_named_step(&mut app, "set_model_view", |app| app.add_model_view(id, ViewDir::Top, false).unwrap());
    let views = app.session.prj.pages[page].model.placed.clone();
    assert!(views.len() > 1 && views.last().unwrap().dir == ViewDir::Top);
    assert_eq!(app.editor.selected_view(&app.session.prj, page), Some(views.len() - 1));
    app.exec(&ctx, Cmd::ModelViewDimension);
    assert!(app.editor.measures_view());
    one_named_step(&mut app, "set_model_view", |app| app.exec(&ctx, Cmd::ModelViewAutomatic));
    assert!(app.session.prj.pages[page].model.placed.is_empty());
    app.editor.view_selected = None;
    one_named_step(&mut app, "set_model_view", |app| app.exec(&ctx, Cmd::ModelViewTagLegend));
    assert!(app.session.prj.pages[page].model.placed.iter().all(|v| v.own_tags));
    app.editor.view_selected = Some((app.session.prj.pages[page].id, 0));
    app.exec(&ctx, Cmd::ModelViewDetail);
    assert_eq!(app.editor.picks_region(), Some(true));
    one_named_step(&mut app, "set_model_view", |app| app.exec(&ctx, Cmd::ModelViewTags));
    assert!(app.session.prj.pages[page].model.placed[0].hide_tags && !app.command_state(Cmd::ModelViewTags).on);
    one_named_step(&mut app, "set_model_view", |app| app.exec(&ctx, Cmd::ModelViewIndependent));
    assert!(app.session.prj.pages[page].model.placed[0].independent && app.command_state(Cmd::ModelViewIndependent).on);
    while !app.session.prj.pages[page].model.placed.is_empty() {
        app.active_doc = Pane::Page;
        app.editor.select_view(Some((app.session.prj.pages[page].id, 0)));
        assert!(app.cmd_enabled(Cmd::Delete));
        one_named_step(&mut app, "set_model_view", |app| app.exec(&ctx, Cmd::Delete));
    }
    assert!(!app.cmd_enabled(Cmd::Delete));
    // New model view pages receive model_defaults, separate from mounting_defaults.
    app.shell.model_defaults.tag_min = Some(1.5);
    app.add_page(PageKind::Model(id));
    assert_eq!(app.session.prj.pages[app.session.page].model.defaults.tag_min, Some(1.5));
}

#[test]
fn a_view_is_added_to_a_mounting_layout_page_from_the_ribbon() {
    use openecraft_core::panel::Face;
    let prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let (mut app, ctx) = app_with(prj);
    app.session.page = page;
    assert!(app.cmd_enabled(Cmd::MountingViewAdd) && !app.cmd_enabled(Cmd::MountingViewDimension));
    let id = app.mounting_page().unwrap().id;
    one_named_step(&mut app, "set_mounting_view", |app| app.add_mounting_view(id, Face::Roof, false).unwrap());
    let views = app.session.prj.pages[page].mounting_views.clone();
    assert!(views.len() > 1 && views.last().unwrap().face == Face::Roof, "beside the views the page showed");
    assert_eq!(app.editor.selected_view(&app.session.prj, page), Some(views.len() - 1));
    app.exec(&ctx, Cmd::MountingViewDimension);
    assert!(app.editor.measures_view());
    one_named_step(&mut app, "set_mounting_view", |app| app.exec(&ctx, Cmd::MountingViewsAutomatic));
    assert!(app.session.prj.pages[page].mounting_views.is_empty());
    // The numbers of all views without one selected, else of that one.
    app.editor.view_selected = None;
    one_named_step(&mut app, "set_mounting_view", |app| app.exec(&ctx, Cmd::MountingTagLegend));
    assert!(app.session.prj.pages[page].mounting_views.iter().all(|v| v.own_tags));
    app.editor.view_selected = Some((app.session.prj.pages[page].id, 0));
    app.exec(&ctx, Cmd::MountingDetail);
    assert_eq!(app.editor.picks_region(), Some(true));
    // Tags and the independence of the view selected; Delete takes it, the last one brings the automatic places back.
    one_named_step(&mut app, "set_mounting_view", |app| app.exec(&ctx, Cmd::MountingTags));
    assert!(app.session.prj.pages[page].mounting_views[0].hide_tags && !app.command_state(Cmd::MountingTags).on);
    one_named_step(&mut app, "set_mounting_view", |app| app.exec(&ctx, Cmd::MountingIndependent));
    assert!(app.session.prj.pages[page].mounting_views[0].independent && app.command_state(Cmd::MountingIndependent).on);
    while !app.session.prj.pages[page].mounting_views.is_empty() {
        app.active_doc = Pane::Page;
        app.editor.select_view(Some((app.session.prj.pages[page].id, 0)));
        assert!(app.cmd_enabled(Cmd::Delete));
        one_named_step(&mut app, "set_mounting_view", |app| app.exec(&ctx, Cmd::Delete));
    }
    assert!(!app.cmd_enabled(Cmd::Delete), "nothing is selected any more");
}

#[test]
fn the_layout_commands_are_one_named_step_each() {
    let (mut app, ctx) = app_with(openecraft_core::sample::demo_project());
    // Cut in the panel layout: the item is on the clipboard.
    app.active_doc = Pane::LayoutView;
    app.panel_ui.enclosure = 0;
    let item = app.session.prj.layout.enclosures[0].items.iter().find(|i| i.kind != openecraft_core::panel::ItemKind::Device).unwrap().id;
    app.panel_ui.selection = std::collections::BTreeSet::from([item]);
    one_named_step(&mut app, "cut", |app| app.exec(&ctx, Cmd::Cut));
    assert!(app.panel_ui.clip.is_some() && app.panel_ui.selection.is_empty());
    no_step(&mut app, "cutting nothing", |app| app.exec(&ctx, Cmd::Cut));
    // A new room is shown.
    let rooms = app.session.prj.layout.enclosures.len();
    one_named_step(&mut app, "add_room", |app| app.exec(&ctx, Cmd::NewRoom));
    assert_eq!(app.panel_ui.enclosure, rooms);
    // The covers of a project that has panels with one.
    // A Striebel & John cabinet with a distribution panel in its field grid.
    let mut prj = openecraft_core::sample::demo_project();
    prj.parts.push(openecraft_core::parts::bundled::load("striebel_john").unwrap().parts.into_iter().find(|p| p.number == "SJ.2CPX052032R9999").unwrap());
    let (mut app, ctx) = app_with(prj);
    let run = |app: &mut App, name: &str, args: serde_json::Value| super::super::plugins_ui::run_named(&mut app.session, &app.plugins, name, args).unwrap();
    run(&mut app, "add_enclosure", serde_json::json!({ "name": "+Z1", "part": "SJ.2CPX052032R9999" }));
    run(&mut app, "place_accessory", serde_json::json!({ "enclosure": "+Z1", "part": "SJ.2CPX054002R9999", "face": "plate", "x": 250, "y": 0 }));
    assert_ne!(openecraft_core::panel::fit::covers(&app.session.prj, None), (0, 0));
    one_named_step(&mut app, "set_covers", |app| app.exec(&ctx, Cmd::LayoutCoversOff));
    one_named_step(&mut app, "set_covers", |app| app.exec(&ctx, Cmd::LayoutCoversOff));
    app.plugins.set_enabled("panel", false);
    assert!(app.plugins.command("set_covers").is_none());
    changes_nothing(&mut app, "taking the covers off", |app| app.exec(&ctx, Cmd::LayoutCoversOff));
}

#[test]
fn every_menu_of_the_layout_space_writes_one_named_step() {
    use crate::panel_ui::MenuWrite;
    use openecraft_core::panel::{self, ElectrodeKind, Face, PlaneKind};
    let mut prj = openecraft_core::sample::demo_project();
    panel::save_macro(&mut prj, panel::PanelMacro { name: "Mine".into(), ..Default::default() }).unwrap();
    let b = panel::buildings::add_building(&mut prj, "B1").unwrap();
    let (mut app, ctx) = app_with(prj);
    let run = |app: &mut App, write: MenuWrite| app.layout_menu_write(&ctx, Some(write));
    one_named_step(&mut app, "remove_panel_macro", |app| run(app, MenuWrite::RemoveMacro("Mine".into())));
    let socket = openecraft_core::parts::Part { number: "TEST.SOCKET".into(), ..Default::default() };
    one_named_step(&mut app, "place_installation", |app| run(app, MenuWrite::Installation(Box::new(socket.clone()))));
    assert_eq!(app.panel_ui.tool, crate::panel_ui::Tool::Accessory("TEST.SOCKET".into()), "the tool places it");
    one_named_step(&mut app, "add_earth_electrode", |app| run(app, MenuWrite::AddElectrode { building: b, kind: ElectrodeKind::Ring }));
    one_named_step(&mut app, "set_earth_electrode", |app| run(app, MenuWrite::RemoveElectrode { building: b, index: 0 }));
    one_named_step(&mut app, "set_lightning_protection", |app| run(app, MenuWrite::Lightning { building: b, lightning: Some(panel::Lightning::default()) }));
    let cabinet = 0;
    one_named_step(&mut app, "add_mounting_plane", |app| run(app, MenuWrite::AddPlane { enclosure: cabinet, kind: PlaneKind::Partition, base: Face::Left }));
    let plane = app.session.prj.layout.enclosures[cabinet].planes[0].clone();
    assert_eq!(app.panel_ui.face, Face::Plane(plane.id, 0), "the new plane is shown");
    one_named_step(&mut app, "remove_mounting_plane", |app| run(app, MenuWrite::RemovePlane { enclosure: cabinet, id: plane.id, name: plane.name.clone() }));
    // A rack with a 19-inch part of the catalog.
    super::super::plugins_ui::run_named(&mut app.session, &app.plugins, "add_rack", serde_json::json!({ "name": "+R1" })).unwrap();
    let rack = app.session.prj.layout.enclosures.iter().position(panel::is_rack).unwrap();
    let part = openecraft_core::parts::catalog().iter().find(|p| p.tech_value("Rack units").is_some()).unwrap().number.clone();
    one_named_step(&mut app, "mount_in_rack", |app| run(app, MenuWrite::MountInRack { rack, number: part.clone(), face: Face::Plate }));
    // What no longer fits is refused, and the panel stays as it was.
    let panel_state = |app: &App| (app.panel_ui.enclosure, app.panel_ui.face, app.panel_ui.view, app.panel_ui.tool.clone(), app.panel_ui.selection.clone(), app.panel_ui.status.clone());
    let shown = panel_state(&app);
    changes_nothing(&mut app, "an electrode of a building that is gone", |app| run(app, MenuWrite::AddElectrode { building: 9, kind: ElectrodeKind::Ring }));
    changes_nothing(&mut app, "lightning protection of a building that is gone", |app| run(app, MenuWrite::Lightning { building: 9, lightning: None }));
    changes_nothing(&mut app, "a part mounted in a cabinet", |app| run(app, MenuWrite::MountInRack { rack: cabinet, number: part.clone(), face: Face::Plate }));
    changes_nothing(&mut app, "a plane of a cabinet that is gone", |app| run(app, MenuWrite::AddPlane { enclosure: 99, kind: PlaneKind::Plate, base: Face::Plate }));
    assert_eq!(panel_state(&app), shown, "a refused menu changed the panel");
    no_step(&mut app, "a menu not clicked", |app| app.layout_menu_write(&ctx, None));
}

/// Issue #851: the pages marked in the page list are duplicated, or copied with Ctrl+C there and
/// pasted after the current page with Ctrl+V, as one named step each; also where page ids and
/// names repeat (old projects).
#[test]
fn pages_are_duplicated_copied_and_pasted_by_their_place() {
    let projects = [
        ("the demo", demo_with(|_| {})),
        ("repeated ids", demo_with(|prj| prj.pages.iter_mut().for_each(|pg| pg.id = 0))),
        ("a name used twice", demo_with(|prj| prj.pages[1].name = prj.pages[0].name.clone())),
    ];
    for (what, (prj, page)) in projects {
        let (mut app, ctx) = app_with(prj);
        let pages = app.session.prj.pages.len();
        app.session.page = page;
        assert_eq!(app.chosen_pages(), vec![page], "{what}");
        one_named_step(&mut app, "duplicate_pages", |app| app.exec(&ctx, Cmd::DuplicatePage));
        assert_eq!(app.session.prj.pages.len(), pages + 1, "{what}");
        assert_eq!(app.session.page, page + 1, "{what}: the copy is shown");
        assert_eq!(app.session.prj.pages[page + 1].symbols.len(), app.session.prj.pages[page].symbols.len(), "{what}");
        assert_ne!(app.session.prj.pages[page + 1].name, app.session.prj.pages[page].name, "{what}");

        // Ctrl+C and Ctrl+V while the page list is worked in: two marked pages after the current one.
        let copied: Vec<usize> = (0..app.session.prj.pages.len()).filter(|&i| openecraft_core::transfer::copies(app.session.prj.pages[i].kind)).take(2).collect();
        let (a, b) = (copied[0], copied[1]);
        app.session.page = a;
        let rows: Vec<usize> = (0..app.session.prj.pages.len()).collect();
        app.page_marks.click(b, a, app.page_stamp(), &rows, true, false);
        assert_eq!(app.chosen_pages(), vec![a, b], "{what}");
        app.show_pane(Pane::Navigator(LeftTab::Pages));
        app.active_pane = Some(Pane::Navigator(LeftTab::Pages));
        let key = |app: &mut App, event: egui::Event| {
            ctx.run_ui(egui::RawInput { events: vec![event], ..Default::default() }, |ui| app.command_keys(ui.ctx())).textures_delta.clear();
        };
        no_step(&mut app, "copying pages", |app| key(app, egui::Event::Copy));
        assert!(app.page_clip.is_some(), "{what}");
        let count = app.session.prj.pages.len();
        app.session.page = count - 1;
        let text = app.page_clip.as_ref().unwrap().text.clone();
        one_named_step(&mut app, "paste_pages", |app| key(app, egui::Event::Paste(text)));
        assert_eq!(app.session.prj.pages.len(), count + 2, "{what}");
        assert_eq!(app.session.prj.pages[count].description, app.session.prj.pages[a].description, "{what}");
        assert_eq!(app.session.prj.pages[count + 1].description, app.session.prj.pages[b].description, "{what}");
    }
}

/// Issue #2024: a page the list does not show, opened for other pages, is no longer marked.
#[test]
fn a_list_of_chosen_pages_forgets_hidden_marks() {
    let (mut app, _ctx) = app_with(openecraft_core::sample::demo_project());
    let rows: Vec<usize> = (0..app.session.prj.pages.len()).collect();
    app.page_marks.click(1, 0, app.page_stamp(), &rows, true, false);
    assert_eq!(app.page_marks.chosen(0, rows.len(), app.page_stamp()), [0, 1]);
    app.page_list.list_only(Some([app.session.prj.pages[2].id].into()));
    assert_eq!(app.page_marks.chosen(0, rows.len(), app.page_stamp()), [0]);
}

/// Issue #2024: a working section limits Previous and Next page, and the pages it hides are no longer marked.
#[test]
fn the_page_filter_limits_turning_pages_and_forgets_hidden_marks() {
    let mut prj = openecraft_core::sample::demo_project();
    let (first, kept) = (prj.pages[0].name.clone(), prj.pages[2].name.clone());
    prj.forms.view_defs.push(openecraft_core::forms::ViewDef { name: "some".into(), filter: format!("page.name = \"{kept}\""), working_section: true, ..Default::default() });
    let (mut app, ctx) = app_with(prj);
    app.active_doc = Pane::Page;
    app.session.page = 0;
    let rows: Vec<usize> = (0..app.session.prj.pages.len()).collect();
    app.page_marks.click(1, 0, app.page_stamp(), &rows, true, false);
    app.page_filter = page_filter_ui::PageFilter::new("some".into());
    for _ in 0..500 {
        app.page_filter.follow(&app.session, &ctx);
        if app.page_filter.kept().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!app.page_marks.chosen(0, rows.len(), app.page_stamp()).contains(&1));
    assert!(!app.cmd_enabled(Cmd::PreviousPage), "{first} has no kept page before it");
    app.exec(&ctx, Cmd::NextPage);
    assert_eq!(app.session.page, 2);
    assert!(!app.cmd_enabled(Cmd::NextPage) && !app.cmd_enabled(Cmd::PreviousPage));
}

/// Runs the keys of the commands with `events` in one frame; the events left for the page.
fn keys_left(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) -> Vec<egui::Event> {
    let mut left = Vec::new();
    ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
        app.command_keys(ui.ctx());
        left = ui.input(|i| i.events.clone());
    })
    .textures_delta
    .clear();
    left
}

/// Ctrl+C and Ctrl+V of objects stay with the page after a click into the page list: a
/// paste takes pages only while the clipboard holds what Copy pages put there, and a page
/// list that is not shown takes no key.
#[test]
fn objects_copied_after_pages_are_pasted_as_objects_from_the_page_list() {
    let (prj, page) = demo_with(|_| {});
    let (mut app, ctx) = app_with(prj);
    let list = Pane::Navigator(LeftTab::Pages);
    app.show_pane(list);
    app.session.page = page;
    app.active_pane = Some(list);
    assert!(keys_left(&mut app, &ctx, vec![egui::Event::Copy]).is_empty(), "Ctrl+C in the page list copies pages");
    assert!(app.page_clip.is_some());
    // Objects copied since: their text is on the clipboard, and Ctrl+V in the page list pastes them.
    app.editor.selection = app.session.prj.pages[page].symbols.iter().map(|s| s.id).collect();
    app.exec(&ctx, Cmd::Copy);
    let text = app.editor.clip_text.clone();
    assert!(!app.pastes_pages(&text));
    let mut left = Vec::new();
    no_step(&mut app, "a paste of objects in the page list", |app| left = keys_left(app, &ctx, vec![egui::Event::Paste(text.clone())]));
    assert_eq!(left, vec![egui::Event::Paste(text)], "left for the page editor");
    // The page list hidden: Ctrl+C stays with the page too.
    crate::dock::close(&mut app.dock, list);
    assert_eq!(keys_left(&mut app, &ctx, vec![egui::Event::Copy]), vec![egui::Event::Copy]);
}

/// Pages pasted after another project was opened in the window: the paths of their reference
/// drawings follow the folder of the new project (decided by folder, not by window).
#[test]
fn pages_pasted_into_a_project_of_another_folder_rebase_their_reference_drawings() {
    let mut prj = openecraft_core::sample::demo_project();
    let id = prj.new_id();
    let page = prj.pages.iter().position(|pg| openecraft_core::transfer::copies(pg.kind)).unwrap();
    prj.pages[page].graphics_mut().ref_drawings_mut().push(openecraft_core::model::RefDrawing { id, path: "plans/floor.dxf".into(), ..Default::default() });
    let (mut app, ctx) = app_with(prj.clone());
    let base = std::env::temp_dir().join("openecraft-page-paste");
    app.session.file_name = Some(base.join("a").join("one.oec").display().to_string());
    app.session.page = page;
    app.copy_pages(&ctx);
    // The same folder: the path stays.
    app.paste_pages(&ctx);
    assert_eq!(app.session.prj.pages[page + 1].graphics().ref_drawings()[0].path, "plans/floor.dxf");
    // File › Open of a project in another folder, in the same window.
    app.replace_project(prj, Some(base.join("b").join("two.oec").display().to_string()));
    app.session.page = page;
    app.paste_pages(&ctx);
    let path = &app.session.prj.pages[page + 1].graphics().ref_drawings()[0].path;
    assert_ne!(path, "plans/floor.dxf");
    assert!(path.replace('\\', "/").ends_with("a/plans/floor.dxf"), "{path}");
}

/// A folder of the browser another tab edits is shown read only: the commands a viewer of a
/// shared project may not run are off for it too.
#[test]
fn a_folder_another_tab_edits_runs_no_edits_of_the_project() {
    let (mut app, _ctx) = app_with_a_view_left();
    let id = app.session.prj.pages.iter().flat_map(|p| &p.symbols).map(|s| s.id).next().expect("a symbol");
    app.session.page = app.session.prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.id == id)).unwrap();
    app.editor.selection = std::collections::BTreeSet::from([id]);
    let edits = [Cmd::NewTerminalStrip, Cmd::DeleteCompletely];
    assert!(edits.iter().all(|&cmd| app.cmd_enabled(cmd)));
    app.browser_read_only = true;
    for cmd in edits {
        assert!(!app.cmd_enabled(cmd), "{cmd:?}");
    }
    assert!(app.copy_refused(crate::projects::MAIN, None).is_some(), "nothing is copied into it");
}

#[test]
fn ctrl_tab_switches_the_tabs_of_the_dialog_in_front_before_the_page_tabs() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.closed = false;
    app.settings.open();
    let ctrl_tab = |shift: bool| egui::Event::Key {
        key: Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: if shift { egui::Modifiers::CTRL | egui::Modifiers::COMMAND | egui::Modifiers::SHIFT } else { egui::Modifiers::CTRL | egui::Modifiers::COMMAND },
    };
    let frame = |app: &mut App, events: Vec<egui::Event>| -> bool {
        let raw = egui::RawInput { events, ..Default::default() };
        let mut left = false;
        ctx.run_ui(raw, |ui| {
            app.command_keys(ui.ctx());
            left = ui.input(|i| i.events.iter().any(|e| openecraft_ui::tabs::ctrl_tab(e).is_some()));
            app.settings_window(ui.ctx());
        })
        .textures_delta
        .clear();
        left
    };
    frame(&mut app, vec![]);
    let first = app.settings.node;
    assert!(!frame(&mut app, vec![ctrl_tab(false)]), "taken from Next page tab");
    assert_ne!(app.settings.node, first);
    frame(&mut app, vec![ctrl_tab(true)]);
    assert_eq!(app.settings.node, first, "Ctrl+Shift+Tab goes back");
    // The docked Properties pane worked in, with no dialog open, takes it too.
    app.settings.open = false;
    frame(&mut app, vec![]);
    frame(&mut app, vec![]);
    app.active_pane = Some(Pane::Properties);
    assert_eq!(app.tabbed_front(), Some(Tabbed::Properties));
    app.dialogs.top = Some(dialog::dialog_id("format"));
    assert_eq!(app.tabbed_front(), Some(Tabbed::Format), "the dialog on top before the pane");
    app.active_pane = Some(Pane::Navigator(LeftTab::Pages));
    app.dialogs.top = None;
    assert_eq!(app.tabbed_front(), None, "Ctrl+Tab stays with the page tabs");
}

#[test]
fn edit_symbol_opens_the_symbol_editor_on_the_selected_symbol() {
    use openecraft_core::model::SymbolInst;
    use symlib::{Hit, UserSymbol};
    let mut prj = Project::default();
    for key in ["user:a", "user:b"] {
        prj.symbols.push(UserSymbol { key: key.into(), name: key.into(), ..Default::default() });
    }
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: "user:b@0.5".into(), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 8, sym: "coil".into(), ..Default::default() });
    let (mut app, ctx) = app_with(prj);
    // A built-in symbol has no definition in the project.
    app.editor.selection = [8].into();
    assert!(!app.cmd_enabled(Cmd::EditSymbol));
    app.editor.selection = [7].into();
    assert!(app.cmd_enabled(Cmd::EditSymbol));
    app.symed.hit = Some(Hit::Prim(0));
    no_step(&mut app, "edit_symbol", |app| app.exec(&ctx, Cmd::EditSymbol));
    assert_eq!(app.symed.sel.as_deref(), Some("user:b"));
    assert!(app.symed.hit.is_none(), "an element of the symbol shown before is not selected");
    assert!(app.symed.fit_pending, "the symbol is shown whole");
    assert!(app.pane_shown(Pane::Tool(ToolPane::SymbolEditor)));
}

#[test]
fn replace_symbol_opens_the_picker_and_replaces_the_selected_symbols() {
    use openecraft_core::model::{Page, PageKind, SymbolInst};
    let mut prj = Project::new_default();
    let mut page = Page::new(prj.new_id(), "1", "", PageKind::Schematic);
    for x in [60.0, 120.0] {
        page.symbols.push(SymbolInst { id: prj.new_id(), sym: "coil".into(), pos: openecraft_core::geom::p(x, 100.0), tag: "-K1".into(), ..Default::default() });
    }
    let ids: Vec<u64> = page.symbols.iter().map(|s| s.id).collect();
    prj.pages = vec![page].into();
    let (mut app, ctx) = app_with(prj);
    app.session.page = 0;
    assert!(!app.cmd_enabled(Cmd::ReplaceSymbol), "nothing selected");
    app.editor.selection = ids.iter().copied().collect();
    assert!(app.cmd_enabled(Cmd::ReplaceSymbol));
    no_step(&mut app, "replace_symbol", |app| app.exec(&ctx, Cmd::ReplaceSymbol));
    let picker = app.replace_symbol.take().expect("the picker is open");
    assert_eq!(picker.ids, ids);
    let (before, steps) = (snapshot(&app), app.session.history.undo_steps());
    assert_eq!(replace_symbol::replace_step(&mut app.session, &app.plugins, &picker, "coil_on"), Ok(2));
    assert!(app.session.prj.pages[0].symbols.iter().all(|s| s.sym == "coil_on" && s.tag == "-K1"));
    assert_eq!(app.session.history.undo_steps(), steps + 1, "both in one undo step");
    app.session.undo();
    assert_eq!(snapshot(&app), before);
}

#[test]
fn place_in_another_representation_arms_the_place_tool_with_the_counterpart() {
    use openecraft_core::model::SymbolInst;
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: "cb3".into(), tag: "-Q1".into(), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 8, sym: "coil".into(), tag: "-K1".into(), ..Default::default() });
    let (mut app, ctx) = app_with(prj);
    app.session.page = 0;
    assert!(!app.cmd_enabled(Cmd::PlaceInAnotherRepresentation), "nothing selected");
    app.editor.selection = [7, 8].into();
    assert!(!app.cmd_enabled(Cmd::PlaceInAnotherRepresentation), "one function at a time");
    app.editor.selection = [7].into();
    assert!(app.cmd_enabled(Cmd::PlaceInAnotherRepresentation));
    no_step(&mut app, "place_in_another_representation", |app| app.exec(&ctx, Cmd::PlaceInAnotherRepresentation));
    assert_eq!((app.editor.tool.clone(), app.editor.place_function), (Tool::Place("sl_cb"), Some(7)), "the single-line symbol of a breaker");
    app.editor.selection = [8].into();
    app.exec(&ctx, Cmd::PlaceInAnotherRepresentation);
    assert_eq!((app.editor.tool.clone(), app.editor.place_function), (Tool::Place("coil"), Some(8)), "no counterpart: its own symbol");
}

#[test]
fn place_in_another_representation_runs_place_function_as_one_step() {
    use openecraft_core::model::{Page, PageKind, SymbolInst};
    let mut prj = Project { pages: vec![Page::new(1, "1", "", PageKind::Schematic), Page::new(2, "2", "", PageKind::Schematic)].into(), next_id: 1000, ..Default::default() };
    let mut q1 = SymbolInst { id: 100, sym: "cb3".into(), pos: openecraft_core::geom::p(100.0, 100.0), ..Default::default() };
    q1.set_tag("-Q1");
    prj.pages[0].symbols.push(q1);
    prj.normalize();
    let (mut app, ctx) = app_with(prj);
    let req = |at: f32| crate::editor::PlaceFunction { function: 100, page: 1, symbol: "sl_cb".into(), at: openecraft_core::geom::p(at, 60.0), rot: 0, mirror: false };
    let steps = app.session.history.undo_steps();
    app.place_function(&ctx, req(60.0));
    let placed = app.session.prj.pages[1].symbols.first().expect("placed").clone();
    assert_eq!((placed.sym.as_str(), placed.function), ("sl_cb", 100));
    assert_eq!(app.editor.selection, [placed.id].into());
    assert_eq!(app.session.history.undo_steps(), steps + 1, "one undo step");
    let before = snapshot(&app);
    app.place_function(&ctx, req(120.0));
    assert_eq!(snapshot(&app), before, "a second single-line symbol is refused and changes nothing");
    assert!(errors(&app).iter().any(|e| e.contains("-Q1")), "and says why");
}

/// Roadmap F08.9: with a terminal the tool draws a piece of it on a schematic page.
#[test]
fn place_in_another_representation_draws_a_terminal_in_pieces() {
    let (mut app, ctx) = app_with(openecraft_core::sample::demo_project());
    let t = openecraft_core::strips::terminals(&app.session.prj, "-X1").remove(0);
    (app.session.page, app.editor.selection) = (t.page, [t.id].into());
    app.exec(&ctx, Cmd::PlaceInAnotherRepresentation);
    let Tool::Place(symbol) = app.editor.tool.clone() else { panic!("{:?}", app.editor.tool) };
    assert_eq!(app.editor.place_function, Some(t.id));
    app.place_function(&ctx, crate::editor::PlaceFunction { function: t.id, page: t.page, symbol: symbol.into(), at: openecraft_core::geom::p(20.0, 20.0), rot: 0, mirror: false });
    let placed = app.session.prj.pages[t.page].symbols.last().unwrap();
    assert!(placed.is_piece() && placed.function == t.id, "{:?}", errors(&app));
}

/// Roadmap F08.9: the tool stays for the next piece until all connection points of the part are drawn.
#[test]
fn the_tool_stays_while_a_terminal_has_points_to_draw() {
    use openecraft_core::parts::{FnKind, FunctionTemplate, Part};
    let mut prj = openecraft_core::sample::demo_project();
    let t = openecraft_core::strips::terminals(&prj, "-X1").remove(0);
    prj.parts.push(Part { number: "ACME.POT".into(), functions: vec![FunctionTemplate::new(FnKind::Terminal, "a b c d e")], ..Default::default() });
    openecraft_core::strips::areas::set_part(&mut prj, "-X1", t.id, "ACME.POT").unwrap();
    prj.pages[t.page].symbols[t.sym].pins = vec!["a".into(), "b".into()];
    let symbol = prj.pages[t.page].symbols[t.sym].sym.clone();
    let (mut app, ctx) = app_with(prj);
    let place = |app: &mut App, x: f32| {
        app.set_tool(Tool::Select);
        app.place_function(&ctx, crate::editor::PlaceFunction { function: t.id, page: t.page, symbol: symbol.clone(), at: openecraft_core::geom::p(x, 20.0), rot: 0, mirror: false });
        (matches!(app.editor.tool, Tool::Place(_)), app.editor.place_function)
    };
    assert_eq!(place(&mut app, 20.0), (true, Some(t.id)), "e is left");
    assert_eq!(place(&mut app, 40.0), (false, None), "all are drawn");
}

#[test]
fn place_in_another_representation_places_where_the_pointer_snapped() {
    use openecraft_core::model::{Page, PageKind, SymbolInst};
    let mut prj = Project { pages: vec![Page::new(1, "1", "", PageKind::Schematic), Page::new(2, "2", "", PageKind::Schematic)].into(), next_id: 1000, ..Default::default() };
    let mut q1 = SymbolInst { id: 100, sym: "cb3".into(), pos: openecraft_core::geom::p(100.0, 100.0), ..Default::default() };
    q1.set_tag("-Q1");
    prj.pages[0].symbols.push(q1);
    prj.normalize();
    let (mut app, ctx) = app_with(prj);
    let at = openecraft_core::geom::p(61.0, 62.0);
    app.place_function(&ctx, crate::editor::PlaceFunction { function: 100, page: 1, symbol: "sl_cb".into(), at, rot: 0, mirror: false });
    assert_eq!(app.session.prj.pages[1].symbols.first().map(|s| s.pos), Some(at), "a page with a grid of 1 mm");
}

/// The multi-line symbol takes the function over from the single-line one: its page changes too.
#[test]
fn place_in_another_representation_leaves_a_function_on_a_page_another_user_holds() {
    use openecraft_core::collab::{Lock, Opened, Shared, Target};
    use openecraft_core::model::{Page, PageKind, SymbolInst};
    let mut prj = Project { pages: vec![Page::new(1, "1", "", PageKind::Schematic), Page::new(2, "2", "", PageKind::Schematic)].into(), next_id: 1000, ..Default::default() };
    let mut q1 = SymbolInst { id: 100, sym: "sl_cb".into(), pos: openecraft_core::geom::p(100.0, 100.0), ..Default::default() };
    q1.set_tag("-Q1");
    prj.pages[0].symbols.push(q1);
    prj.normalize();
    let (mut app, ctx) = app_with(prj);
    app.remote.shared = Some(Shared::open("plant", Opened::default()).0);
    app.remote.shared.as_mut().unwrap().locks.push(Lock { target: Target::Page(1), user: "ben".into(), session: "s2".into() });
    let req = || crate::editor::PlaceFunction { function: 100, page: 1, symbol: "cb3".into(), at: openecraft_core::geom::p(60.0, 60.0), rot: 0, mirror: false };
    let before = snapshot(&app);
    app.place_function(&ctx, req());
    assert_eq!(snapshot(&app), before);
    assert!(errors(&app).iter().any(|e| e.contains("ben")), "{:?}", errors(&app));
    app.remote.shared.as_mut().unwrap().locks.clear();
    app.place_function(&ctx, req());
    assert_eq!(app.session.prj.pages[1].symbols.first().map(|s| s.function), Some(0), "the new symbol holds the function");
}

/// The page clicked is meant, also when pages of other structures have its name.
#[test]
fn place_in_another_representation_finds_its_page_among_pages_of_one_name() {
    use openecraft_core::model::{Page, PageKind, SymbolInst};
    let mut prj = Project { pages: vec![Page::new(1, "1", "", PageKind::Schematic), Page::new(2, "1", "", PageKind::Schematic), Page::new(3, "1", "", PageKind::Schematic)].into(), next_id: 1000, ..Default::default() };
    (prj.pages[1].location, prj.pages[2].location) = ("A1".into(), "A2".into());
    let mut q1 = SymbolInst { id: 100, sym: "cb3".into(), pos: openecraft_core::geom::p(100.0, 100.0), ..Default::default() };
    q1.set_tag("-Q1");
    prj.pages[0].symbols.push(q1);
    prj.normalize();
    let (mut app, ctx) = app_with(prj);
    app.place_function(&ctx, crate::editor::PlaceFunction { function: 100, page: 2, symbol: "sl_cb".into(), at: openecraft_core::geom::p(60.0, 60.0), rot: 0, mirror: false });
    assert_eq!(app.session.prj.pages.iter().map(|p| p.symbols.len()).collect::<Vec<_>>(), [1, 0, 1]);
}

#[test]
fn bulk_replace_symbols_opens_its_pane_without_a_selection() {
    use openecraft_core::model::{Page, PageKind, SymbolInst};
    let mut prj = Project::new_default();
    let mut page = Page::new(prj.new_id(), "1", "", PageKind::Schematic);
    page.symbols.push(SymbolInst { id: prj.new_id(), sym: "coil".into(), pos: openecraft_core::geom::p(60.0, 100.0), tag: "-K1".into(), ..Default::default() });
    prj.pages = vec![page].into();
    let (mut app, ctx) = app_with(prj);
    assert!(app.editor.selection.is_empty());
    assert!(app.cmd_enabled(Cmd::BulkReplaceSymbols));
    no_step(&mut app, "bulk_replace_symbols", |app| app.run(&ctx, Cmd::BulkReplaceSymbols));
    assert!(app.pane_shown(Pane::Tool(ToolPane::BulkReplace)));
    // A project opened afterwards starts with nothing chosen.
    app.bulk_replace.choose(Some("coil".into()));
    app.replace_project(Project::new_default(), None);
    assert_eq!(app.bulk_replace.source, None);
}

#[test]
fn copy_symbol_to_project_copies_a_built_in_symbol_and_opens_the_copy() {
    use openecraft_core::model::SymbolInst;
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: "coil".into(), tag: "-K1".into(), ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 8, sym: "no".into(), tag: "-K1".into(), ..Default::default() });
    let (mut app, ctx) = app_with(prj);
    app.editor.selection = [7, 8].into();
    assert!(!app.cmd_enabled(Cmd::CopySymbolToProject), "two symbols");
    app.editor.selection = [7].into();
    assert!(app.cmd_enabled(Cmd::CopySymbolToProject));
    one_named_step(&mut app, "copy_symbol_to_project", |app| app.exec(&ctx, Cmd::CopySymbolToProject));
    let key = app.session.prj.pages[0].symbols[0].sym.clone();
    assert!(key.starts_with("user:"));
    assert_eq!(app.symed.sel.as_deref(), Some(key.as_str()));
    assert!(app.pane_shown(Pane::Tool(ToolPane::SymbolEditor)));
    // A project symbol is edited, not copied.
    assert!(!app.cmd_enabled(Cmd::CopySymbolToProject));
    assert!(app.cmd_enabled(Cmd::EditSymbol));
}

#[test]
fn undo_the_rest_can_be_chosen_once_another_user_changed_a_part_of_the_last_step() {
    use openecraft_core::engine::{ClientId, Who};
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    let second = app.session.prj.pages[1].name.clone();
    app.session.edit(openecraft_core::engine::Origin::Editor, "rename", |p| {
        p.pages[0].name = "Mine 1".into();
        p.pages[1].name = "Mine 2".into();
    });
    assert!(app.cmd_enabled(Cmd::Undo) && !app.cmd_enabled(Cmd::UndoRest));
    let theirs = |p: &openecraft_core::model::Project| {
        let mut p = p.clone();
        p.pages.iter_mut().take(1).for_each(|p| p.name = "Theirs".into());
        p
    };
    app.session.sync_others(theirs, theirs, &|_| Some((ClientId(0), Who { author: "Ann".into(), time: String::new() })));
    app.run(&ctx, Cmd::Undo);
    assert_eq!(app.session.prj.pages[1].name, "Mine 2", "refused");
    assert!(app.cmd_enabled(Cmd::UndoRest));
    app.run(&ctx, Cmd::UndoRest);
    assert_eq!((app.session.prj.pages[0].name.as_str(), app.session.prj.pages[1].name.as_str()), ("Theirs", second.as_str()));
    assert!(!app.cmd_enabled(Cmd::UndoRest));
}

#[test]
fn devices_pasted_to_number_later_have_a_question_mark_until_the_run() {
    let (ctx, mut app) = crate::app::tests::opened_demo();
    let (page, id) = app.session.prj.pages.iter().enumerate().find_map(|(i, p)| Some((i, p.symbols.iter().find(|s| s.tag == "-Q1")?.id))).unwrap();
    app.active_doc = Pane::Page;
    app.session.page = page;
    app.editor.selection = std::collections::BTreeSet::from([id]);
    app.exec(&ctx, Cmd::Copy);
    let (rev, before) = (app.session.history.rev, app.session.prj.all_tags().len());
    app.exec(&ctx, Cmd::PasteNumberLater);
    let open = |app: &App| app.session.prj.all_tags().into_iter().filter(|t| openecraft_core::structure::is_open_tag(t)).count();
    assert_eq!((app.session.history.rev, open(&app), app.session.prj.all_tags().len()), (rev + 1, 1, before + 1), "one undo step");
    let how = openecraft_core::numbering::DeviceNumbering { only_open: true, ..Default::default() };
    assert_eq!(openecraft_panes::app::numbering_ui::number_devices(&mut app.session, &app.plugins, &how), Ok(1));
    assert_eq!((app.session.history.rev, open(&app)), (rev + 2, 0));
}

/// F25.8: Paste follows the setting of the project, the other paste commands do what they say.
#[test]
fn paste_follows_the_setting_of_the_project_and_the_other_paste_commands_do_not() {
    use openecraft_core::ops::PasteTags;
    let (ctx, mut app) = crate::app::tests::opened_demo();
    let (page, id) = app.session.prj.pages.iter().enumerate().find_map(|(i, p)| Some((i, p.symbols.iter().find(|s| s.tag == "-Q1")?.id))).unwrap();
    app.active_doc = Pane::Page;
    app.session.page = page;
    app.editor.selection = std::collections::BTreeSet::from([id]);
    app.exec(&ctx, Cmd::Copy);
    let mut pasted = |paste, cmd| {
        app.session.prj.test_edit().device_tags.paste = paste;
        let rev = app.session.history.rev;
        app.exec(&ctx, cmd);
        assert_eq!(app.session.history.rev, rev + 1, "one undo step");
        let id = *app.editor.selection.first().unwrap();
        let tag = app.session.prj.pages[page].symbols.iter().find(|s| s.id == id).unwrap().tag.clone();
        app.exec(&ctx, Cmd::Undo);
        if tag == "-Q1" { "kept" } else if tag.ends_with('?') { "later" } else { "new" }
    };
    for (paste, name) in [(PasteTags::New, "new"), (PasteTags::Keep, "kept"), (PasteTags::Later, "later")] {
        assert_eq!(pasted(paste, Cmd::Paste), name);
        assert_eq!(pasted(paste, Cmd::PasteNewTags), "new");
        assert_eq!(pasted(paste, Cmd::PasteKeepTags), "kept");
        assert_eq!(pasted(paste, Cmd::PasteNumberLater), "later");
    }
}

#[test]
fn a_mounting_layout_page_offers_the_commands_of_texts_and_graphics() {
    let mut prj = openecraft_core::sample::demo_project();
    let page = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    prj.pages[page].mounting_views = vec![openecraft_core::model::FaceView { at: [120.0, 110.0], scale: 10.0, ..Default::default() }];
    let (mut app, ctx) = app_with(prj);
    app.session.page = page;
    app.active_doc = Pane::Page;
    assert!(app.cmd_enabled(Cmd::TextTool) && app.cmd_enabled(Cmd::LineTool) && app.cmd_enabled(Cmd::InsertImage));
    assert!(!app.cmd_enabled(Cmd::WireTool) && !app.cmd_enabled(Cmd::DeviceBoxTool));
    // F2 on a view shows the Properties pane.
    app.editor.select_view(Some((app.session.prj.pages[page].id, 0)));
    app.exec(&ctx, Cmd::Properties);
    assert_eq!(app.focus_pane, Some(Pane::Properties));
    assert!(!app.props_window);
    app.session.prj.test_edit().pages[page].locked = true;
    assert!(!app.cmd_enabled(Cmd::TextTool) && !app.cmd_enabled(Cmd::MountingViewAdd));
}

#[test]
fn a_new_mounting_layout_page_gets_the_defaults_of_the_settings() {
    let (mut app, _) = app_with(openecraft_core::sample::demo_project());
    let id = app.session.prj.layout.enclosures[0].id;
    app.shell.mounting_defaults.tag_min = Some(1.2);
    app.add_page(PageKind::Mounting(id));
    assert_eq!(app.session.prj.pages[app.session.page].mounting_defaults.tag_min, Some(1.2));
    assert!(app.session.prj.pages.iter().filter(|p| p.mounting_defaults == Default::default()).count() > 1, "the pages that exist keep theirs");
    app.add_page(PageKind::Graphic);
    assert_eq!(app.session.prj.pages[app.session.page].mounting_defaults, Default::default());
}

/// #2756: the commands offered on a cover sheet with its own layout are those of a graphics page, each edit one step
/// that undo takes back; with the built-in layout they are greyed out and say what makes the page editable.
#[test]
fn a_cover_sheet_with_its_own_layout_offers_the_commands_of_a_graphics_page() {
    use openecraft_core::engine::Origin;
    use openecraft_core::model::PageKind;
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    app.closed = false;
    app.session.page = 0;
    assert_eq!(app.session.prj.pages[0].kind, PageKind::Cover);
    assert!(!app.cmd_enabled(Cmd::RectTool));
    assert!(app.cmd_refusal(Cmd::RectTool).unwrap().contains("edit_cover_layout"));
    assert_eq!(app.cmd_refusal(Cmd::NextPage), None, "only commands that change the page");
    app.session.edit(Origin::Editor, "edit_cover_layout", |prj| _ = openecraft_core::cover::edit_layout(prj, 0).unwrap());
    let ids: Vec<u64> = openecraft_core::ops::all_ids(&app.session.prj.pages[0]).into_iter().collect();
    app.editor.selection = ids.iter().copied().collect();
    let offered = |app: &App| commands::ALL.iter().map(|d| d.cmd).filter(|c| commands::changes_page(*c) && app.cmd_enabled(*c)).collect::<Vec<_>>();
    let on_cover = offered(&app);
    for cmd in [Cmd::RectTool, Cmd::TextTool, Cmd::DimAligned, Cmd::Delete, Cmd::Cut, Cmd::MoveBy] {
        assert!(on_cover.contains(&cmd), "{cmd:?}");
    }
    assert_eq!(app.cmd_refusal(Cmd::RectTool), None);
    let texts = app.session.prj.pages[0].texts.len();
    app.run(&ctx, Cmd::Delete);
    assert!(app.session.prj.pages[0].texts.is_empty());
    app.session.undo();
    assert_eq!(app.session.prj.pages[0].texts.len(), texts);
    app.session.edit(Origin::Editor, "set_page", |prj| prj.pages[0].set_kind(PageKind::Graphic));
    app.editor.selection = ids.into_iter().collect();
    assert_eq!(offered(&app), on_cover);
}

#[test]
fn esc_closes_a_menu_before_the_dialog_under_it() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.settings.open();
    let menu = egui::Id::unique("a menu of the dialog");
    let frame = |app: &mut App, esc: bool, open: bool| {
        let key = egui::Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        ctx.run_ui(egui::RawInput { events: if esc { vec![key] } else { vec![] }, ..Default::default() }, |ui| {
            app.command_keys(ui.ctx());
            app.settings_window(ui.ctx());
            if open {
                egui::Popup::open_id(ui.ctx(), menu);
            }
        })
        .textures_delta
        .clear();
    };
    frame(&mut app, false, true);
    frame(&mut app, true, false);
    assert!(app.settings.open, "Esc went to the menu");
    frame(&mut app, false, false);
    frame(&mut app, true, false);
    assert!(!app.settings.open, "without a menu it closes the dialog");
}

/// A frame with the dialog that adapts pasted pages.
fn adapt_frame(app: &mut App, ctx: &egui::Context) {
    ctx.run_ui(egui::RawInput::default(), |ui| app.adapt_pages_window(ui.ctx())).textures_delta.clear();
}

/// F02.4: the copied pages are pasted with another structure through the dialog, as one step.
#[test]
fn pages_are_pasted_with_the_structure_given_in_the_dialog() {
    let (prj, page) = demo_with(|prj| prj.pages.iter_mut().for_each(|pg| pg.function = "PLANT".into()));
    let (mut app, ctx) = app_with(prj);
    app.session.page = page;
    app.exec(&ctx, Cmd::CopyPages);
    let count = app.session.prj.pages.len();
    no_step(&mut app, "the dialog", |app| {
        app.exec(&ctx, Cmd::PastePagesAdapted);
        adapt_frame(app, &ctx);
    });
    let dialog = &mut app.adapt_pages.as_mut().expect("the dialog is open").1;
    dialog.rows[0].structure.function = "PASTED".into();
    dialog.rows[0].description = "Adapted".into();
    // Not before these changes were shown, and not when the project changed since.
    let (_, dialog) = app.adapt_pages.take().unwrap();
    changes_nothing(&mut app, "changes that were not shown", |app| assert!(!app.insert_adapted(&ctx, &dialog)));
    app.adapt_pages = Some((app.current, dialog));
    adapt_frame(&mut app, &ctx);
    let (_, mut dialog) = app.adapt_pages.take().unwrap();
    app.session.edit(openecraft_core::engine::Origin::Editor, "set_page", |prj| prj.pages[page].description = "Since".into());
    changes_nothing(&mut app, "a project that changed since", |app| assert!(!app.insert_adapted(&ctx, &dialog)));
    dialog.plan(app.adapt_target(), || None);
    one_named_step(&mut app, "paste_pages", |app| assert!(app.insert_adapted(&ctx, &dialog)));
    let made = &app.session.prj.pages[page + 1];
    assert_eq!((app.session.prj.pages.len(), made.function.as_str(), made.description.as_str()), (count + 1, "PASTED", "Adapted"));
}

/// F02.4: pages of another project whose structure aspects this one does not use open the dialog by themselves; it
/// belongs to the window it was opened in.
#[test]
fn foreign_pages_with_other_structure_aspects_open_the_dialog() {
    let (prj, page) = demo_with(|prj| prj.pages.iter_mut().for_each(|pg| pg.function = "PLANT".into()));
    let (mut app, ctx) = app_with(prj);
    app.session.page = page;
    app.exec(&ctx, Cmd::CopyPages);
    let mut other = openecraft_core::sample::demo_project();
    other.structures.aspects = vec![openecraft_core::structure::Aspect::Location];
    other.pages.truncate(1);
    app.replace_project(other, Some("elsewhere/other.oec".into()));
    no_step(&mut app, "pasting", |app| app.exec(&ctx, Cmd::PastePages));
    let (project, dialog) = app.adapt_pages.as_mut().expect("the dialog is open");
    assert_eq!((dialog.rows[0].structure.function.as_str(), dialog.adapt().is_plain()), ("", false));
    *project += 1;
    adapt_frame(&mut app, &ctx);
    assert!(app.adapt_pages.as_ref().is_some_and(|(_, dialog)| dialog.preview().pages.is_empty()), "it waits for its window");
}

#[test]
fn select_same_type_adds_the_same_symbols_of_the_page_and_changes_nothing() {
    use openecraft_core::model::{Page, PageKind, Project, SymbolInst};
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut page = Page::new(1, "1", "", PageKind::Schematic);
    page.symbols = [(11, "no"), (12, "nc"), (13, "no")].map(|(id, sym)| SymbolInst { id, sym: sym.into(), ..Default::default() }).to_vec();
    app.replace_project(Project { pages: vec![page].into(), ..Default::default() }, None);
    app.closed = false;
    app.editor.selection.clear();
    assert!(!app.cmd_enabled(Cmd::SelectSameType), "nothing selected");
    app.editor.selection = [11].into();
    assert!(app.cmd_enabled(Cmd::SelectSameType));
    let rev = app.session.history.rev;
    app.run(&ctx, Cmd::SelectSameType);
    assert_eq!(app.editor.selection, [11, 13].into());
    assert_eq!(app.session.history.rev, rev);
}

#[test]
fn select_same_type_in_frame_needs_a_frame_around_the_selection() {
    use openecraft_core::model::{Page, PageKind, Project, SymbolInst};
    use openecraft_core::structure::StructureBox;
    let p = openecraft_core::geom::p;
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut page = Page::new(1, "1", "", PageKind::Schematic);
    page.symbols = [(11, 20.0), (12, 40.0), (13, 200.0)].map(|(id, x)| SymbolInst { id, sym: "no".into(), pos: p(x, 20.0), ..Default::default() }).to_vec();
    page.structure_boxes = vec![StructureBox { id: 20, a: p(0.0, 0.0), b: p(100.0, 100.0), ..Default::default() }];
    app.replace_project(Project { pages: vec![page].into(), ..Default::default() }, None);
    app.closed = false;
    for (selected, enabled) in [(vec![], false), (vec![13], false), (vec![11, 13], false), (vec![11], true)] {
        app.editor.selection = selected.iter().copied().collect();
        assert_eq!(app.cmd_enabled(Cmd::SelectSameTypeInFrame), enabled, "{selected:?}");
    }
    let rev = app.session.history.rev;
    app.run(&ctx, Cmd::SelectSameTypeInFrame);
    assert_eq!(app.editor.selection, [11, 12].into());
    assert_eq!(app.session.history.rev, rev);
}

/// #3134: each click places a copy of its own as one undo step, and the clipboard keeps what was copied before.
#[test]
fn duplicate_places_copies_as_steps_of_their_own_and_leaves_the_clipboard() {
    use openecraft_core::model::{Page, PageKind, Project, SymbolInst, Wire};
    let p = openecraft_core::geom::p;
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut page = Page::new(1, "1", "", PageKind::Schematic);
    let mut coil = SymbolInst { id: 11, sym: "coil".into(), pos: p(100.0, 100.0), ..Default::default() };
    coil.set_tag("-K1");
    page.symbols = vec![coil];
    page.wires.push(Wire { id: 12, a: p(40.0, 40.0), b: p(40.0, 80.0), ..Default::default() });
    let mut prj = Project { pages: vec![page].into(), ..Default::default() };
    prj.fix_next_id();
    app.replace_project(prj, None);
    app.closed = false;
    app.active_doc = Pane::Page;
    app.editor.selection = [12].into();
    app.exec(&ctx, Cmd::Copy);
    let clipboard = |app: &App| (app.editor.clip.as_ref().map(|c| c.to_text()), app.editor.clip_text.clone(), app.editor.clip_page);
    let copied = clipboard(&app);

    app.editor.selection.clear();
    assert!(!app.cmd_enabled(Cmd::Duplicate), "nothing selected");
    app.editor.selection = [11].into();
    app.session.prj.test_edit().pages[0].locked = true;
    assert!(!app.cmd_enabled(Cmd::Duplicate), "a released page");
    app.session.prj.test_edit().pages[0].locked = false;
    app.session.commit(true);

    app.run(&ctx, Cmd::Duplicate);
    let tags = |app: &App| app.session.prj.pages[0].symbols.iter().map(|s| s.tag.to_string()).collect::<Vec<_>>();
    let place = |app: &mut App, at| {
        app.editor.typed = Some(at);
        let idx = openecraft_core::index::Index::build(&app.session.prj);
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))), ..Default::default() };
        ctx.run_ui(input, |ui| app.page_pane(ui, &idx)).drop_without_applying_deltas();
        app.session.commit(true);
    };
    let rev = app.session.history.rev;
    place(&mut app, p(200.0, 100.0));
    place(&mut app, p(260.0, 100.0));
    assert_eq!((app.session.history.rev, tags(&app)), (rev + 2, vec!["-K1".to_string(), "-K2".into(), "-K3".into()]));
    assert_eq!(clipboard(&app), copied);
    app.undo(1);
    assert_eq!(tags(&app), ["-K1", "-K2"]);
    assert_eq!(app.editor.tool, Tool::Insert, "the next copy still hangs");
    app.undo(1);
    assert_eq!(tags(&app), ["-K1"]);
}
