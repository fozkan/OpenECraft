use super::super::LeftTab;
use super::*;
use super::super::tests::opened_demo;
use openecraft_core::engine::Object;
use openecraft_core::index::Index;
use openecraft_panes::app::drawing_ui::steps::drawing_step;
use openecraft_panes::app::properties_panel::PropertiesState;

// App level: what drawing the panes does to the project.

fn frame(ctx: &egui::Context, app: &mut App, mut f: impl FnMut(&mut App, &mut egui::Ui)) {
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 900.))), ..Default::default() }, |ui| f(app, ui)).drop_without_applying_deltas();
}

/// Draws a part of the Properties pane and does what it asked.
fn part<R>(app: &mut App, ctx: &egui::Context, draw: impl FnOnce(&mut PropertiesState) -> R) -> R {
    let mut state = app.properties_state();
    let drawn = draw(&mut state);
    let out = state.asked;
    app.properties_asked(ctx, out);
    drawn
}

fn unchanged(app: &App, before: &Project, rev: u64, writes: u64) {
    assert_eq!(&*app.session.prj, before);
    assert_eq!((app.session.history.rev, app.session.has_open_ops(), app.session.prj.writes()), (rev, false, writes));
}

/// A wire across which a cable is defined, a point on it and a text on a layer no definition names.
fn with_objects(app: &mut App) -> (u64, u64, u64) {
    let page = app.session.page;
    let (wire_page, name, points, wire) = {
        let prj = &app.session.prj;
        prj.pages
            .iter()
            .enumerate()
            .find_map(|(p, pg)| {
                pg.wires.iter().find(|w| w.a.y == w.b.y && (w.a.x - w.b.x).abs() > 10.0 && w.cable.is_empty() && w.core.is_empty()).map(|w| {
                    let x = (w.a.x + w.b.x) / 2.0;
                    (p, pg.name.clone(), serde_json::json!([[x, w.a.y - 2.0], [x, w.a.y + 2.0]]), w.id)
                })
            })
            .expect("a horizontal wire")
    };
    app.session.page = wire_page;
    let Done::Id(point) = drawing_step(&mut app.session, &app.plugins, Step::NewConnDef(wire_page, wire)).unwrap() else { panic!("an id") };
    let Done::Tag(tag) = drawing_step(&mut app.session, &app.plugins, Step::NewCable(String::new())).unwrap() else { panic!("a tag") };
    let line = super::super::plugins_ui::run_named(&mut app.session, &app.plugins, "add_cable_definition", serde_json::json!({ "page": name, "points": points, "cable": tag })).unwrap();
    super::super::edit_copy(&mut app.session, "add_note", |prj| {
        prj.pages[page].texts.push(TextItem { id: 777_001, layer: "Notes".into(), text: "Note".into(), ..Default::default() });
        Ok(())
    })
    .unwrap();
    (point, line["id"].as_u64().unwrap(), 777_001)
}

#[test]
fn drawing_the_properties_twice_writes_nothing() {
    let (ctx, mut app) = opened_demo();
    let (point, line, text) = with_objects(&mut app);
    let (pi, si) = app.session.prj.pages.iter().enumerate().find_map(|(p, pg)| (!pg.symbols.is_empty()).then_some((p, 0))).unwrap();
    app.session.page = pi;
    let before = Project::clone(&app.session.prj);
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    for _ in 0..2 {
        frame(&ctx, &mut app, |app, ui| _ = layers_pane(&mut app.session, &app.plugins, &mut app.editor, ui));
        unchanged(&app, &before, rev, writes);
        frame(&ctx, &mut app, |app, ui| app.navigator(ui, &Index::default(), LeftTab::Connections));
        frame(&ctx, &mut app, |app, ui| app.navigator(ui, &Index::default(), LeftTab::Cables));
        frame(&ctx, &mut app, |app, ui| part(app, &ctx, |p| p.placement_properties(ui, pi, si)));
        frame(&ctx, &mut app, |app, ui| part(app, &ctx, |p| p.interruption_texts(ui, pi, &[0])));
        for id in [text, point, line] {
            let page = app.session.prj.pages.iter().position(|pg| pg.texts.iter().any(|t| t.id == id) || pg.conn_defs.iter().any(|c| c.id == id) || pg.cable_defs.iter().any(|c| c.id == id)).unwrap();
            app.session.page = page;
            frame(&ctx, &mut app, |app, ui| {
                assert!(part(app, &ui.ctx().clone(), |p| p.graphic_properties(ui, id)));
            });
            unchanged(&app, &before, rev, writes);
        }
        app.session.page = pi;
        unchanged(&app, &before, rev, writes);
    }
    assert!(app.session.prj.layers.iter().all(|l| l.name != "Notes"), "the layer only the text names stays undefined");
}

#[test]
fn a_run_of_steps_stops_at_the_first_that_fails_and_shows_why() {
    let (ctx, mut app) = opened_demo();
    let tags = app.session.prj.all_tags();
    let (rev, shown) = (app.session.history.rev, app.messages.len());
    let steps = vec![Step::RenameDevice("-NOT-THERE".into(), "-Q98".into()), Step::AddLayer];
    let made = app.drawing_steps(&ctx, steps);
    assert!(made.is_empty());
    assert_eq!((app.session.history.rev, app.messages.len()), (rev, shown + 1), "the second step did not run");
    assert!(matches!(app.messages.last().unwrap().level, crate::style::Level::Error));
    assert_eq!(app.session.prj.all_tags(), tags);
    // A step that works is one step of the history, which the run reports.
    let made = app.drawing_steps(&ctx, vec![Step::AddLayer]);
    assert_eq!(made, [Done::Nothing]);
    assert_eq!(app.session.history.rev, rev + 1);
}

#[test]
fn what_a_cable_definition_assigned_is_shown_as_a_message() {
    let (ctx, mut app) = opened_demo();
    let (_, line, _) = with_objects(&mut app);
    let page = app.session.prj.pages.iter().position(|pg| pg.cable_defs.iter().any(|c| c.id == line)).unwrap();
    let shown = app.messages.len();
    let made = app.drawing_steps(&ctx, vec![Step::NumberCores(page, line)]);
    assert!(made.is_empty(), "a message, not a result");
    assert_eq!(app.messages.len(), shown + 1);
}

fn plugin(app: &mut App, name: &str, args: serde_json::Value) {
    // Some commands refuse a symbol that has no such place: only what they make is drawn.
    _ = super::super::plugins_ui::run_named(&mut app.session, &app.plugins, name, args);
}

/// One of each graphic, structure box and connection symbol on the page; their ids.
fn with_graphics(app: &mut App) -> Vec<u64> {
    use openecraft_core::geom::p;
    let page = app.session.page;
    let mut ids = Vec::new();
    super::super::edit_copy(&mut app.session, "add_graphics", |prj| {
        let mut id = 880_000;
        let mut next = || {
            id += 1;
            ids.push(id);
            id
        };
        for kind in [ShapeKind::Line, ShapeKind::Rect, ShapeKind::Circle, ShapeKind::Ellipse, ShapeKind::Arc, ShapeKind::Polyline, ShapeKind::Polygon] {
            let pts = vec![p(10.0, 10.0), p(30.0, 12.0), p(20.0, 30.0)];
            prj.pages[page].graphics_mut().shapes_mut().push(Shape { id: next(), kind, a: p(10.0, 10.0), b: p(40.0, 30.0), pts, sweep: 90.0, ..Default::default() });
        }
        for kind in DimKind::ALL {
            prj.pages[page].graphics_mut().dimensions_mut().push(Dimension { id: next(), kind, a: p(10.0, 10.0), b: p(50.0, 40.0), leg: p(0.0, 20.0), ..Default::default() });
        }
        let file = openecraft_core::document::Document::new("x.png", &[1, 2, 3]);
        prj.pages[page].graphics_mut().images_mut().push(ImageItem { id: next(), a: p(10.0, 10.0), b: p(30.0, 20.0), file, px: [20, 10], ..Default::default() });
        for kind in [JunctionKind::Tee, JunctionKind::Corner, JunctionKind::Crossing, JunctionKind::Bridge] {
            prj.pages[page].junctions.push(Junction { id: next(), pos: p(60.0, 60.0), kind, ..Default::default() });
        }
        let b = openecraft_core::structure::StructureBox { id: next(), a: p(5.0, 5.0), b: p(90.0, 70.0), description: "Box".into(), ..Default::default() };
        prj.pages[page].structure_boxes.push(b);
        Ok(())
    })
    .unwrap();
    ids
}

fn page_of(app: &App, id: u64) -> usize {
    let has = |pg: &Page| pg.texts.iter().any(|t| t.id == id) || pg.graphics().shapes().iter().any(|t| t.id == id) || pg.graphics().dimensions().iter().any(|t| t.id == id) || pg.graphics().images().iter().any(|t| t.id == id) || pg.junctions.iter().any(|t| t.id == id) || pg.structure_boxes.iter().any(|t| t.id == id);
    app.session.prj.pages.iter().position(has).unwrap()
}

#[test]
fn drawing_every_kind_of_graphic_and_every_placement_writes_nothing() {
    let (ctx, mut app) = opened_demo();
    let ids = with_graphics(&mut app);
    // Properties, pin labels and a contact image placed at the symbols of the page.
    let page = app.session.page;
    let symbols: Vec<u64> = app.session.prj.pages[page].symbols.iter().map(|s| s.id).collect();
    let name = app.session.prj.pages[page].name.clone();
    for id in &symbols {
        plugin(&mut app, "place_property", serde_json::json!({ "id": id, "key": "device.rated_power" }));
        plugin(&mut app, "place_pin_label", serde_json::json!({ "page": name, "id": id, "pin": "1", "side": "left", "dx": 1.0 }));
        plugin(&mut app, "place_contact_image", serde_json::json!({ "page": name, "id": id, "place": "symbol" }));
    }
    let before = Project::clone(&app.session.prj);
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    for _ in 0..2 {
        for &id in &ids {
            let page = page_of(&app, id);
            app.session.page = page;
            frame(&ctx, &mut app, |app, ui| {
                assert!(part(app, &ui.ctx().clone(), |p| p.graphic_properties(ui, id)), "{id}");
            });
            unchanged(&app, &before, rev, writes);
        }
        for pi in 0..app.session.prj.pages.len() {
            app.session.page = pi;
            for si in 0..app.session.prj.pages[pi].symbols.len() {
                frame(&ctx, &mut app, |app, ui| part(app, &ctx, |p| p.placement_properties(ui, pi, si)));
                unchanged(&app, &before, rev, writes);
            }
        }
    }
}

#[test]
fn drawing_the_interruption_points_of_an_example_writes_nothing() {
    let (ctx, mut app) = opened_demo();
    let project = openecraft_core::sample::EXAMPLES.iter().map(|e| (e.build)()).find(|p| p.pages.iter().any(|pg| pg.symbols.iter().any(|s| s.sym == "intr"))).expect("an example with interruption points");
    app.replace_project(project, None);
    let before = Project::clone(&app.session.prj);
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    for pi in 0..app.session.prj.pages.len() {
        let rows: Vec<usize> = app.session.prj.pages[pi].symbols.iter().enumerate().filter(|(_, s)| s.sym == "intr").map(|(i, _)| i).collect();
        if rows.is_empty() {
            continue;
        }
        app.session.page = pi;
        for _ in 0..2 {
            frame(&ctx, &mut app, |app, ui| part(app, &ctx, |p| p.interruption_texts(ui, pi, &rows)));
            frame(&ctx, &mut app, |app, ui| part(app, &ctx, |p| p.interruption_texts(ui, pi, &rows[..1])));
            unchanged(&app, &before, rev, writes);
        }
    }
}

#[test]
fn a_structure_box_and_a_junction_are_edited_as_one_step_when_the_gesture_ends() {
    let (ctx, mut app) = opened_demo();
    let ids = with_graphics(&mut app);
    let page = app.session.page;
    let start = Project::clone(&app.session.prj);
    let rev = app.session.history.rev;
    let (junction, boxed) = (ids[ids.len() - 5], ids[ids.len() - 1]);
    for text in ["B", "Box 2"] {
        let b = app.session.prj.pages[page].structure_boxes.iter().find(|b| b.id == boxed).unwrap().clone();
        let after = openecraft_core::structure::StructureBox { description: text.into(), ..b.clone() };
        part(&mut app, &ctx, |p| p.open_object(page, Object::StructureBox(Box::new(b)), Object::StructureBox(Box::new(after))));
        let j = app.session.prj.pages[page].junctions.iter().find(|j| j.id == junction).unwrap().clone();
        let after = Junction { dot: !j.dot, ..j.clone() };
        part(&mut app, &ctx, |p| p.open_object(page, Object::Junction(Box::new(j)), Object::Junction(Box::new(after))));
    }
    assert_eq!(app.session.history.rev, rev, "still open");
    app.session.commit(true);
    assert_eq!(app.session.history.rev, rev + 1, "one undo step");
    assert_eq!(app.session.prj.pages[page].structure_boxes.iter().find(|b| b.id == boxed).unwrap().description, "Box 2");
    assert!(app.session.prj.pages[page].junctions.iter().find(|j| j.id == junction).is_some_and(|j| !j.dot));
    let after = Project::clone(&app.session.prj);
    app.session.undo();
    assert_eq!(*app.session.prj, start);
    app.session.redo();
    assert_eq!(*app.session.prj, after);
}

/// Regions review: the typed copy of a region's property value stayed in memory when the field
/// lost the focus in a frame without the panel, was shown again with the region and was stored
/// when the field was next left without typing.
#[test]
fn a_typed_region_value_left_without_the_panel_is_dropped_not_stored_later() {
    use openecraft_core::model::properties::{ObjectClass, PropDef};
    use openecraft_core::model::region::Region;
    let (ctx, mut app) = opened_demo();
    let page = app.session.page;
    let id = 987_654_000;
    super::super::edit_copy(&mut app.session, "add_region", |prj| {
        openecraft_core::properties::define(prj, PropDef { key: "user.zone".into(), name: "Zone".into(), class: ObjectClass::Function, inherit_from_region: true, ..Default::default() }).unwrap();
        let polygon = vec![openecraft_core::geom::p(10.0, 10.0), openecraft_core::geom::p(60.0, 10.0), openecraft_core::geom::p(60.0, 50.0)];
        prj.pages[page].regions.push(Region { id, polygon, ..Default::default() });
        Ok(())
    })
    .unwrap();
    let typed = region_value_id(id, "user.zone");
    ctx.data_mut(|m| m.insert_temp(typed, "Z9".to_string()));
    let before = Project::clone(&app.session.prj);
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    for _ in 0..2 {
        frame(&ctx, &mut app, |app, ui| assert!(part(app, &ui.ctx().clone(), |p| p.graphic_properties(ui, id))));
        assert_eq!(ctx.data(|m| m.get_temp::<String>(typed)), None);
        unchanged(&app, &before, rev, writes);
    }
}

#[test]
fn a_drawing_is_asked_for_its_size_and_placed_at_the_next_click_as_one_step() {
    let dxf = "0\nSECTION\n2\nTABLES\n0\nTABLE\n2\nLAYER\n0\nLAYER\n2\nPLAN\n70\n0\n62\n1\n0\nENDTAB\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nPLAN\n10\n0\n20\n0\n11\n1000\n21\n500\n0\nENDSEC\n0\nEOF\n";
    let dwg = openecraft_dwg::dwg::from_dxf(dxf).unwrap();
    let loaded = |name: &str, bytes: &[u8]| Loaded { purpose: crate::io::Purpose::InsertDrawing, name: name.into(), bytes: bytes.to_vec(), folder: None, handle: None };
    for (name, bytes) in [("plan.dxf", dxf.as_bytes()), ("plan.dwg", &dwg)] {
        let (ctx, mut app) = opened_demo();
        app.session.page = 1;
        let (before, rev) = (Project::clone(&app.session.prj), app.session.history.rev);
        app.file_loaded(&ctx, loaded(name, bytes));
        assert_eq!(app.drawing_insert.as_ref().expect("asks for the size").scale, 1.0, "never scaled unasked");
        // The dialog draws and changes nothing.
        ctx.run_ui(egui::RawInput::default(), |ui| app.drawing_insert_ask(ui.ctx())).drop_without_applying_deltas();
        app.drawing_insert.as_mut().expect("still asked").scale = 0.1;
        app.place_drawing(&ctx);
        assert!(app.drawing_insert.is_none() && app.editor.tool == Tool::Insert);
        assert_eq!((&*app.session.prj, app.session.history.rev), (&before, rev), "nothing before the click");
        let clip = app.editor.insert.take().unwrap();
        let mut prj = openecraft_core::engine::CopyOnWrite::new(&app.session.prj);
        ops::paste(prj.write(), 1, &clip, openecraft_core::geom::p(40.0, 40.0));
        let ops = prj.ops();
        app.session.apply_typed(ops).unwrap();
        app.session.commit(true);
        let page = &app.session.prj.pages[1];
        let line = page.graphics().shapes().last().unwrap().clone();
        assert!((line.b.x - line.a.x - 100.0).abs() < 0.01 && line.layer == "PLAN", "{name}: {line:?}");
        assert_eq!(app.session.prj.pages.len(), before.pages.len());
        assert!(app.session.prj.layers.iter().any(|l| l.name == "PLAN"));
        app.session.undo();
        assert_eq!(app.session.prj.layers, before.layers, "{name}: undo takes the layer back too");
        assert_eq!(app.session.prj.pages[1].graphics().shapes(), before.pages[1].graphics().shapes());
    }
    let (ctx, mut app) = opened_demo();
    app.file_loaded(&ctx, loaded("plan.dxf", b"no drawing"));
    assert!(app.drawing_insert.is_none());
}

// The dialog that renames a device, and merges it with the device that has the tag already.

/// A frame of the rename dialog with `events`; gives the texts it drew.
fn rename_dialog(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) -> Vec<String> {
    fn texts(shape: &egui::Shape, all: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(t) => all.push(t.galley.text().to_string()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, all)),
            _ => {}
        }
    }
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600., 3000.))), events, ..Default::default() };
    let egui::FullOutput { shapes, mut textures_delta, .. } = ctx.run_ui(input, |ui| app.rename_device_window(&ui.ctx().clone()));
    textures_delta.clear();
    let mut all = Vec::new();
    shapes.iter().for_each(|c| texts(&c.shape, &mut all));
    all
}

/// Opens the dialog with `new` typed for the device `old`; gives the texts it shows.
fn open_rename(ctx: &egui::Context, app: &mut App, old: &str, new: &str) -> Vec<String> {
    app.rename_device = Some((old.to_string(), new.to_string()));
    // The first frame only measures the window.
    for _ in 0..2 {
        rename_dialog(ctx, app, Vec::new());
    }
    rename_dialog(ctx, app, Vec::new())
}

fn click_in_rename(ctx: &egui::Context, app: &mut App, text: &str) {
    super::super::test_steps::click(ctx, text, |ui| app.rename_device_window(&ui.ctx().clone()));
}

/// Enter in the field of the dialog, which shows `text`.
fn enter_in_rename(ctx: &egui::Context, app: &mut App, text: &str) {
    click_in_rename(ctx, app, text);
    let key = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
    rename_dialog(ctx, app, vec![key(true)]);
    rename_dialog(ctx, app, vec![key(false)]);
}

fn placed(prj: &Project, tag: &str) -> usize {
    prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.tag == tag).count()
}

/// Two placed devices the dialog offers to merge.
fn two_devices(prj: &Project) -> (String, String) {
    let tags: Vec<String> = prj.all_tags().iter().filter(|t| placed(prj, t) > 0).cloned().collect();
    let pair = |a: &String, b: &String| {
        placement_ops::meets_device(prj, a, b) && ops::rename_problem_split(prj, a, b).0.is_some() && placement_ops::merge_problem(prj, a, b).is_none()
    };
    tags.iter().find_map(|a| tags.iter().find(|b| pair(a, b)).map(|b| (a.clone(), b.clone()))).expect("two devices")
}

#[test]
fn a_rename_onto_a_tag_that_exists_asks_and_merges_by_a_click_in_one_undo_step() {
    use super::super::test_steps::one_step;
    let (ctx, mut app) = opened_demo();
    let (old, new) = two_devices(&app.session.prj);
    let functions = placed(&app.session.prj, &old) + placed(&app.session.prj, &new);
    let before = Project::clone(&app.session.prj);
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());

    let shown = open_rename(&ctx, &mut app, &old, &new);
    let has = |text: &str| shown.iter().any(|t| t == text);
    assert!(has(&tr_fmt!("Device {} exists: {} joins it with its functions, parts and places.", new, old)), "{shown:?}");
    assert!(has(tr("Merge devices")) && !has(tr("Rename")), "{shown:?}");
    unchanged(&app, &before, rev, writes);

    // Enter does not merge: it could be meant for a rename.
    enter_in_rename(&ctx, &mut app, &new);
    unchanged(&app, &before, rev, writes);
    assert_eq!(app.rename_device, Some((old.clone(), new.clone())), "the dialog stays open");

    // The click merges as one undo step.
    let mut session = std::mem::replace(&mut app.session, crate::session::Session::new(Project::default(), None));
    one_step(&mut session, "rename_device", |s| {
        std::mem::swap(&mut app.session, s);
        click_in_rename(&ctx, &mut app, tr("Merge devices"));
        std::mem::swap(&mut app.session, s);
    });
    app.session = session;
    assert_eq!((placed(&app.session.prj, &old), placed(&app.session.prj, &new)), (0, functions));
    assert!(app.rename_device.is_none(), "the dialog is closed");
}

#[test]
fn enter_renames_a_device_to_a_free_tag_and_cancel_leaves_a_merge() {
    let (ctx, mut app) = opened_demo();
    let (old, new) = two_devices(&app.session.prj);
    let before = Project::clone(&app.session.prj);
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    open_rename(&ctx, &mut app, &old, &new);
    click_in_rename(&ctx, &mut app, tr("Cancel"));
    assert!(app.rename_device.is_none());
    unchanged(&app, &before, rev, writes);

    let functions = placed(&app.session.prj, &old);
    let shown = open_rename(&ctx, &mut app, &old, "-Q99");
    assert!(shown.iter().any(|t| t == tr("Rename")) && !shown.iter().any(|t| t == tr("Merge devices")), "{shown:?}");
    enter_in_rename(&ctx, &mut app, "-Q99");
    assert_eq!((placed(&app.session.prj, &old), placed(&app.session.prj, "-Q99")), (0, functions));
    assert_eq!(app.session.history.rev, rev + 1);
    assert!(app.rename_device.is_none());
}

#[test]
fn two_devices_that_cannot_be_merged_show_why_and_the_button_does_nothing() {
    let (ctx, mut app) = opened_demo();
    // Both were tested: their results are never mixed.
    let mut prj = openecraft_core::sample::demo_project();
    let (old, new) = two_devices(&prj);
    for tag in [&old, &new] {
        prj.inspection.results.push(openecraft_core::model::inspection::TestResult { circuit: tag.as_str().into(), polarity: "ok".into(), ..Default::default() });
    }
    app.replace_project(prj, None);
    let problem = placement_ops::merge_problem(&app.session.prj, &old, &new).unwrap();
    let before = Project::clone(&app.session.prj);
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    let shown = open_rename(&ctx, &mut app, &old, &new);
    assert!(shown.contains(&problem), "{shown:?}");
    click_in_rename(&ctx, &mut app, tr("Merge devices"));
    unchanged(&app, &before, rev, writes);
    assert_eq!(app.rename_device, Some((old, new)), "the dialog stays open");
}

#[test]
fn a_merge_on_released_pages_asks_for_the_next_revision_first() {
    let (ctx, mut app) = opened_demo();
    let mut prj = openecraft_core::sample::demo_project();
    openecraft_core::revision::create(&mut prj, "A", "2026-10-01", "T. Tester", "First release", true);
    app.replace_project(prj, None);
    let (old, new) = two_devices(&app.session.prj);
    let functions = placed(&app.session.prj, &old) + placed(&app.session.prj, &new);
    let before = Project::clone(&app.session.prj);
    let (rev, writes) = (app.session.history.rev, app.session.prj.writes());
    open_rename(&ctx, &mut app, &old, &new);
    click_in_rename(&ctx, &mut app, tr("Merge devices"));
    unchanged(&app, &before, rev, writes);
    assert!(app.rename_device.is_none());
    // Yes: the revision and the merge are one undo step.
    let prompt = app.released.take().expect("the question about the released pages");
    app.start_revision(&prompt).unwrap();
    assert_eq!((app.session.history.rev, app.session.prj.revisions.len()), (rev + 1, 2));
    assert_eq!((placed(&app.session.prj, &old), placed(&app.session.prj, &new)), (0, functions));
    app.session.undo();
    assert_eq!(&*app.session.prj, &before);
}
