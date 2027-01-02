use super::*;
use crate::projects::MAIN;

/// The demo project in the main window and an empty project in a window of its own.
fn two_projects() -> (App, egui::Context, u32) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.own_windows = true;
    *app.session.prj.test_edit() = openecraft_core::sample::demo_project();
    let mut prj = Project::new_default();
    prj.info.name = "Target".into();
    app.open_project_window(prj, None);
    let n = *app.projects.ids().last().unwrap();
    (app, ctx, n)
}

#[test]
fn copy_to_project_offers_the_other_open_projects() {
    let (mut app, _ctx, n) = two_projects();
    assert_eq!(app.copy_targets().iter().map(|(p, _)| *p).collect::<Vec<_>>(), vec![n]);
    assert!(app.cmd_enabled(Cmd::CopyToProject));
    app.activate(n);
    assert_eq!(app.copy_targets().iter().map(|(p, _)| *p).collect::<Vec<_>>(), vec![MAIN]);
    app.activate(MAIN);
    app.projects.close(n);
    app.parked.retain(|p| p.project != n);
    assert!(!app.cmd_enabled(Cmd::CopyToProject));
}

#[test]
fn a_page_copied_to_another_window_arrives_there_and_the_source_stays() {
    let (mut app, ctx, n) = two_projects();
    let before = app.session.prj.clone();
    let page = app.session.prj.pages.iter().find(|p| p.kind == PageKind::Schematic && !p.symbols.is_empty()).unwrap().clone();
    let first_free = app.session_of(n).unwrap().prj.next_id;
    app.copy_pages_to(&ctx, &[page.id], n);
    assert_eq!(app.session.prj, before, "the source is unchanged");
    let target = app.session_of(n).unwrap();
    assert_eq!(target.prj.pages.len(), 2);
    let copy = &target.prj.pages[1];
    assert_eq!(copy.symbols.len(), page.symbols.len());
    assert!(copy.id >= first_free && copy.symbols.iter().all(|s| s.id >= first_free), "ids of the target");
    assert_eq!(target.page, 1, "the copy is shown there");
    assert!(target.dirty() && target.history.can_undo(), "one step to undo in the target");

    // The selection goes onto the current page of the other project, selected there.
    let i = app.session.prj.pages.iter().position(|p| p.id == page.id).unwrap();
    let one: BTreeSet<u64> = [page.symbols[0].id].into();
    app.copy_objects_to(&ctx, page.id, &one, n);
    let target = app.parked.iter().find(|p| p.project == n).unwrap();
    assert_eq!(target.editor.selection.len(), 1);
    assert!(target.session.prj.pages[1].symbols.iter().any(|s| target.editor.selection.contains(&s.id)));
    assert_eq!(app.session.prj.pages[i], before.pages[i]);
}

/// The last note shown and whether it is an error.
fn last_note(app: &App) -> (String, bool) {
    let m = app.messages.last().unwrap();
    (m.text.clone(), m.level == crate::style::Level::Error)
}

#[test]
fn a_copy_shows_the_copy_in_the_other_window_as_a_change_of_its_page_does() {
    let (mut app, ctx, n) = two_projects();
    let target = app.parked.iter_mut().find(|p| p.project == n).unwrap();
    target.editor.selection.insert(424242);
    let page = app.session.prj.pages.iter().find(|p| p.kind == PageKind::Schematic && !p.symbols.is_empty()).unwrap().id;
    app.copy_pages_to(&ctx, &[page], n);
    let target = app.parked.iter().find(|p| p.project == n).unwrap();
    assert!(target.editor.selection.is_empty(), "the selection of the page before is gone");
    assert!(!target.editor.busy());
    // The note names the project without the mark of unsaved changes.
    let (note, error) = last_note(&app);
    assert!(!error && note.contains("Target") && !note.contains('*'), "{note}");
}

#[test]
fn objects_go_onto_an_editable_drawing_page_of_the_other_project_only() {
    let (mut app, ctx, n) = two_projects();
    let page = app.session.prj.pages.iter().find(|p| p.kind == PageKind::Schematic && !p.symbols.is_empty()).unwrap().clone();
    let one: BTreeSet<u64> = [page.symbols[0].id].into();
    // The page shown there is a report: nothing is pasted onto it.
    let target = app.parked.iter_mut().find(|p| p.project == n).unwrap();
    let report = Page::new(9001, "R1", "", PageKind::Report(openecraft_core::model::ReportKind::BillOfMaterials.into()));
    target.session.edit(openecraft_core::engine::Origin::Editor, "test", |prj| prj.pages.push(report));
    target.session.page = target.session.prj.pages.len() - 1;
    let before = target.session.prj.clone();
    app.copy_objects_to(&ctx, page.id, &one, n);
    assert_eq!(app.session_of(n).unwrap().prj, before);
    assert!(last_note(&app).1);
    // A project without pages says so.
    let target = app.parked.iter_mut().find(|p| p.project == n).unwrap();
    target.session.edit(openecraft_core::engine::Origin::Editor, "test", |prj| prj.pages.clear());
    let count = app.messages.len();
    app.copy_objects_to(&ctx, page.id, &one, n);
    assert_eq!(app.messages.len(), count + 1);
    assert!(last_note(&app).1);
}

#[test]
fn nothing_is_copied_into_a_shared_main_project_the_user_may_only_view_or_onto_a_page_another_user_holds() {
    use openecraft_core::collab::{Lock, Opened, ProjectRight, Session as User, Shared, Target};
    let (mut app, ctx, n) = two_projects();
    let demo = openecraft_core::sample::demo_project();
    let page = demo.pages.iter().find(|p| p.kind == PageKind::Schematic && !p.symbols.is_empty()).unwrap().clone();
    // The target is the main project, shared on a project server; the source the other one.
    let opened = Opened { session: User { user: "anna".into(), session: "s1".into() }, rights: vec![ProjectRight::View], ..Default::default() };
    app.remote.shared = Some(Shared::open("plant", opened).0);
    app.remote.rights = vec![ProjectRight::View];
    app.activate(n);
    app.session.edit(openecraft_core::engine::Origin::Editor, "test", |prj| *prj = demo.clone());
    assert!(app.remote.viewer());
    let main = app.session_of(MAIN).unwrap().prj.clone();
    app.copy_pages_to(&ctx, &[page.id], MAIN);
    assert_eq!(app.session_of(MAIN).unwrap().prj, main, "a viewer adds no pages");
    assert!(last_note(&app).1);
    let one: BTreeSet<u64> = [page.symbols[0].id].into();
    app.copy_objects_to(&ctx, page.id, &one, MAIN);
    assert_eq!(app.session_of(MAIN).unwrap().prj, main);

    // An editor may, but not onto the page another user holds.
    app.remote.rights = vec![ProjectRight::View, ProjectRight::EditPages, ProjectRight::EditProject];
    let shown = app.session_of(MAIN).unwrap();
    let held = shown.prj.pages[shown.page].id;
    app.remote.shared.as_mut().unwrap().locks.push(Lock { target: Target::Page(held), user: "ben".into(), session: "s2".into() });
    app.copy_objects_to(&ctx, page.id, &one, MAIN);
    assert_eq!(app.session_of(MAIN).unwrap().prj, main);
    let (note, error) = last_note(&app);
    assert!(error && note.contains("ben"), "{note}");
    app.copy_pages_to(&ctx, &[page.id], MAIN);
    assert_eq!(app.session_of(MAIN).unwrap().prj.pages.len(), main.pages.len() + 1, "new pages are no page held");
    // The project data held by another user: neither pages nor objects come in.
    let main = app.session_of(MAIN).unwrap().prj.clone();
    app.remote.shared.as_mut().unwrap().locks.push(Lock { target: Target::Project, user: "carl".into(), session: "s3".into() });
    app.copy_pages_to(&ctx, &[page.id], MAIN);
    assert_eq!(app.session_of(MAIN).unwrap().prj, main);
    let (note, error) = last_note(&app);
    assert!(error && note.contains("carl"), "{note}");
    assert!(app.describe_copy(page_dnd::Dragged::Page(app.session.prj.pages.iter().position(|p| p.id == page.id).unwrap()), MAIN).is_err(), "the drag shows it");
    app.remote.shared.as_mut().unwrap().locks.retain(|l| l.target != Target::Page(held));
    app.copy_objects_to(&ctx, page.id, &one, MAIN);
    assert_eq!(app.session_of(MAIN).unwrap().prj, main);
}

#[test]
fn nothing_is_copied_into_the_main_project_while_it_is_closed() {
    let (mut app, ctx, n) = two_projects();
    app.close_project();
    app.activate(n);
    app.session.edit(openecraft_core::engine::Origin::Editor, "test", |prj| *prj = openecraft_core::sample::demo_project());
    assert!(app.copy_targets().is_empty(), "the main window shows the welcome page");
    let i = app.session.prj.pages.iter().position(|p| p.kind == PageKind::Schematic && !p.symbols.is_empty()).unwrap();
    assert!(app.describe_copy(page_dnd::Dragged::Page(i), MAIN).is_err());
    let before = app.session_of(MAIN).unwrap().prj.clone();
    let id = app.session.prj.pages[i].id;
    app.copy_pages_to(&ctx, &[id], MAIN);
    assert_eq!(app.session_of(MAIN).unwrap().prj, before);
    assert!(last_note(&app).1);
}

#[test]
fn copy_to_project_is_off_in_the_panel_layout_like_copy() {
    let (mut app, _ctx, _n) = two_projects();
    assert!(app.cmd_enabled(Cmd::CopyToProject));
    app.active_doc = Pane::LayoutView;
    assert!(!app.cmd_enabled(Cmd::CopyToProject));
}


#[test]
fn a_page_held_over_another_projects_window_is_described_as_a_copy() {
    let (mut app, _ctx, n) = two_projects();
    let i = app.session.prj.pages.iter().position(|p| p.kind == PageKind::Schematic).unwrap();
    // Released in the main project: it cannot be moved there, but it can be copied.
    app.session.edit(openecraft_core::engine::Origin::Editor, "test", |prj| prj.pages[i].locked = true);
    let text = app.describe_copy(page_dnd::Dragged::Page(i), n).unwrap().unwrap();
    assert!(text.contains("Target"), "{text}");
    assert!(app.describe_drop(page_dnd::Dragged::Page(i), None).is_err(), "a move it is not");
    // A page of the panel layout stays in its project.
    let mounting = app.session.prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    assert!(app.describe_copy(page_dnd::Dragged::Page(mounting), n).is_err());
}

#[test]
fn copy_to_project_is_not_offered_for_a_page_of_the_panel_layout() {
    let (mut app, _ctx, _n) = two_projects();
    let mounting = app.session.prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    app.session.page = mounting;
    app.editor.selection.clear();
    assert!(!app.copy_source_ok());
    assert!(!app.cmd_enabled(Cmd::CopyToProject));
    app.session.page = app.session.prj.pages.iter().position(|p| p.kind == PageKind::Schematic).unwrap();
    assert!(app.copy_source_ok());
}

#[test]
fn the_note_of_a_copy_names_the_tags_that_were_taken() {
    let (mut app, ctx, n) = two_projects();
    let page = app.session.prj.pages.iter().find(|p| p.kind == PageKind::Schematic && p.symbols.iter().any(|s| !s.tag.is_empty())).unwrap().id;
    app.copy_pages_to(&ctx, &[page], n);
    assert!(!last_note(&app).0.contains("taken"));
    app.copy_pages_to(&ctx, &[page], n);
    let (note, error) = last_note(&app);
    assert!(!error && note.contains("taken"), "{note}");
}

#[test]
fn minimized_and_hidden_windows_take_no_page() {
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
    let info = |minimized: Option<bool>, occluded: Option<bool>| egui::ViewportInfo { inner_rect: Some(rect), native_pixels_per_point: Some(1.0), minimized, occluded, ..Default::default() };
    let mut viewports = egui::ViewportIdMap::default();
    viewports.insert(egui::ViewportId::ROOT, info(Some(false), None));
    viewports.insert(egui::ViewportId::from_hash_of("minimized"), info(Some(true), None));
    viewports.insert(egui::ViewportId::from_hash_of("covered"), info(None, Some(true)));
    assert_eq!(drop_rects(&viewports, 1.0).iter().map(|(id, _)| *id).collect::<Vec<_>>(), [egui::ViewportId::ROOT]);
}

fn target(app: &mut App, n: u32) -> &mut Session {
    &mut app.parked.iter_mut().find(|p| p.project == n).unwrap().session
}

#[test]
fn a_copy_is_one_named_step_of_the_other_project_and_a_refused_one_changes_nothing() {
    use super::super::test_steps::{last_step, project};
    let (mut app, ctx, n) = two_projects();
    let schematic = |prj: &Project| prj.pages.iter().find(|p| p.kind == PageKind::Schematic && !p.symbols.is_empty()).unwrap().clone();
    let page = schematic(&app.session.prj);
    let (before, rev) = (project(target(&mut app, n)), target(&mut app, n).history.rev);
    app.copy_pages_to(&ctx, &[page.id], n);
    let t = target(&mut app, n);
    assert_eq!((t.history.rev, last_step(t)), (rev + 1, "copy_pages_from_project".to_string()));
    let after = project(t);
    t.undo();
    assert_eq!(project(t), before);
    t.redo();
    assert_eq!(project(t), after);

    let one: BTreeSet<u64> = [page.symbols[0].id].into();
    let rev = t.history.rev;
    app.copy_objects_to(&ctx, page.id, &one, n);
    let t = target(&mut app, n);
    assert_eq!((t.history.rev, last_step(t)), (rev + 1, "copy_objects_to_project".to_string()));
    t.undo();
    assert_eq!(project(t), after);
    t.redo();

    // Nothing chosen: refused, the other project stays as it is.
    let (now, rev, writes) = (project(target(&mut app, n)), target(&mut app, n).history.rev, target(&mut app, n).prj.writes());
    app.copy_pages_to(&ctx, &[], n);
    app.copy_objects_to(&ctx, page.id, &BTreeSet::new(), n);
    let t = target(&mut app, n);
    assert_eq!((project(t), t.history.rev, t.prj.writes()), (now, rev, writes));
    assert!(last_note(&app).1, "the refusal is told");
}

/// One symbol of the demo project dragged out of the main window to `to` (points of the main window) and
/// released there; the window of the target lies to the right of the main one. Gives the project before,
/// the symbol and where it was taken hold of.
fn drag_out(app: &mut App, n: u32, to: egui::Pos2) -> (Project, SymbolInst, openecraft_core::geom::P) {
    let size = egui::vec2(1000.0, 800.0);
    let window = app.shell.windows.of_project(n).unwrap();
    let info = |x: f32| egui::ViewportInfo { inner_rect: Some(egui::Rect::from_min_size(egui::pos2(x, 0.0), size)), native_pixels_per_point: Some(1.0), ..Default::default() };
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut frame = |app: &mut App, events: Vec<egui::Event>| {
        time += 0.1;
        let viewports = [(egui::ViewportId::ROOT, info(0.0)), (viewport_id(window), info(1100.0))].into_iter().collect();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)), viewports, events, time: Some(time), ..Default::default() };
        ctx.run_ui(input, |ui| {
            let idx = app.session.index.clone();
            app.page_pane(ui, &idx);
        }).drop_without_applying_deltas();
    };
    // The page view of the target, as its window draws it.
    app.activate(n);
    (0..3).for_each(|_| frame(app, vec![]));
    app.activate(MAIN);
    app.projects.raise(Some(window));
    app.projects.raise(None);
    app.session.page = app.session.prj.pages.iter().position(|p| p.kind == PageKind::Schematic && !p.symbols.is_empty()).unwrap();
    (0..3).for_each(|_| frame(app, vec![]));
    let sym = app.session.prj.pages[app.session.page].symbols[0].clone();
    let held = ops::item_bounds(&app.session.prj.symbol_table(), &app.session.prj.pages[app.session.page], sym.id).unwrap().center();
    let from = app.editor.to_screen(held);
    let before = app.session.prj.clone();
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    frame(app, vec![egui::Event::PointerMoved(from)]);
    frame(app, vec![button(from, true)]);
    frame(app, vec![egui::Event::PointerMoved(from + egui::vec2(40.0, 0.0))]);
    frame(app, vec![egui::Event::PointerMoved(to)]);
    assert!(app.editor.move_held_at().is_some(), "the symbol is held");
    frame(app, vec![button(to, false)]);
    frame(app, vec![]);
    assert!(!app.editor.busy());
    (before, sym, held)
}

#[test]
fn a_symbol_dragged_into_the_window_of_another_project_is_copied_under_the_pointer() {
    let (mut app, _ctx, n) = two_projects();
    let steps = app.session.history.undo_steps();
    let to = egui::pos2(1100.0 + 500.0, 400.0);
    let (before, sym, held) = drag_out(&mut app, n, to);
    assert_eq!(app.session.prj, before, "the source is unchanged");
    assert_eq!(app.session.history.undo_steps(), steps, "no step of the source");
    let target = app.parked.iter().find(|p| p.project == n).unwrap();
    let page = &target.session.prj.pages[target.session.page];
    assert_eq!(page.symbols.len(), 1);
    let under = target.editor.page_point(egui::pos2(500.0, 400.0)).unwrap();
    let expected = sym.pos + (under - held);
    assert!(page.symbols[0].pos.dist(expected) < 5.0, "{:?} for {expected:?}", page.symbols[0].pos);
    assert!(target.editor.selection.contains(&page.symbols[0].id));
}

#[test]
fn a_symbol_dropped_onto_a_released_page_or_beside_every_window_is_not_copied() {
    let (mut app, _ctx, n) = two_projects();
    target(&mut app, n).edit(openecraft_core::engine::Origin::Editor, "test", |prj| prj.pages[0].locked = true);
    let there = app.session_of(n).unwrap().prj.clone();
    let (before, ..) = drag_out(&mut app, n, egui::pos2(1600.0, 400.0));
    assert_eq!(app.session.prj, before, "refused: the symbol is back in its place");
    assert_eq!(app.session_of(n).unwrap().prj, there);
    assert!(last_note(&app).1);
    // Between the windows it is a move as before.
    let (before, sym, _) = drag_out(&mut app, n, egui::pos2(1050.0, 400.0));
    assert_ne!(app.session.prj, before);
    assert!(app.session.prj.pages[app.session.page].symbols.iter().any(|s| s.id == sym.id && s.pos != sym.pos));
}

/// A frame with the two windows of a copy between projects.
fn copy_frame(app: &mut App, ctx: &egui::Context) {
    ctx.run_ui(egui::RawInput::default(), |ui| {
        app.copy_between_window(ui.ctx());
        app.adapt_pages_window(ui.ctx());
    })
    .textures_delta
    .clear();
}

/// F02.4: from the project in front into another open one, through the dialog that adapts the pages, as one step there.
#[test]
fn pages_chosen_in_the_window_of_two_projects_are_adapted_and_go_into_the_target() {
    use super::super::test_steps::{last_step, project};
    let (mut app, ctx, n) = two_projects();
    app.exec(&ctx, Cmd::CopyPagesBetween);
    let window = app.copy_between.as_ref().unwrap();
    assert_eq!((window.source(), window.target()), (Some(Source::Open(n)), MAIN), "into the project in front");

    let source = app.session.prj.clone();
    let page = source.pages.iter().find(|p| p.kind == PageKind::Schematic && !p.symbols.is_empty()).unwrap();
    let mut window = CopyBetween::new(Some(MAIN), n);
    window.ticked.insert(page.id);
    app.adapt_copies(&ctx, &window);
    app.copy_between = Some(Box::new(window));
    app.adapt_pages.as_mut().expect("the dialog is open").1.rows[0].structure.function = "COPIED".into();
    let before = project(target(&mut app, n));
    let rev = target(&mut app, n).history.rev;
    copy_frame(&mut app, &ctx);
    let (to, dialog) = app.adapt_pages.take().expect("it is shown with another project in front");
    assert_eq!((to, dialog.error(), dialog.preview().pages.len()), (n, None, 1));
    assert!(app.with_project(to, |app| app.insert_adapted(&ctx, &dialog)));
    assert_eq!(app.current, MAIN);
    assert_eq!(app.session.prj, source, "the source is unchanged");
    let t = target(&mut app, n);
    assert_eq!((t.history.rev, last_step(t)), (rev + 1, "paste_pages".to_string()));
    assert_eq!((t.prj.pages.len(), t.prj.pages[1].function.as_str(), t.prj.pages[1].symbols.len()), (2, "COPIED", page.symbols.len()));
    t.undo();
    assert_eq!(project(t), before);
}

#[test]
fn a_project_file_is_read_as_the_source_and_nothing_goes_into_a_closed_project() {
    let (mut app, ctx, n) = two_projects();
    let demo = app.session.prj.clone();
    app.copy_between = Some(Box::new(CopyBetween::new(None, n)));
    app.file_loaded(&ctx, io::Loaded { name: "elsewhere/plant.oec".into(), purpose: io::Purpose::CopyPages, bytes: demo.to_json().into_bytes(), folder: None, handle: None });
    let mut window = app.copy_between.take().unwrap();
    assert_eq!(window.source(), Some(Source::File));
    assert_eq!(window.file().unwrap().name, "plant.oec");
    assert_eq!(app.projects.ids().len(), 2, "no window is opened for it");
    app.adapt_copies(&ctx, &window);
    assert!(app.adapt_pages.is_none(), "nothing is ticked");
    window.ticked.insert(demo.pages.iter().find(|p| p.kind == PageKind::Schematic).unwrap().id);
    app.adapt_copies(&ctx, &window);
    assert_eq!(app.adapt_pages.take().map(|(to, _)| to), Some(n));

    app.close_project();
    app.activate(n);
    let mut window = CopyBetween::new(Some(n), MAIN);
    window.ticked.insert(app.session.prj.pages[0].id);
    app.adapt_copies(&ctx, &window);
    assert!(app.adapt_pages.is_none() && last_note(&app).1);
}
