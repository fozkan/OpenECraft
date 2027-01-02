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
    app.undo(1);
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
        app.undo(1);
        assert_eq!(app.session.prj.layers, before.layers, "{name}: undo takes the layer back too");
        assert_eq!(app.session.prj.pages[1].graphics().shapes(), before.pages[1].graphics().shapes());
    }
    let (ctx, mut app) = opened_demo();
    app.file_loaded(&ctx, loaded("plan.dxf", b"no drawing"));
    assert!(app.drawing_insert.is_none());
}

#[test]
fn a_drawing_picked_among_the_macros_is_asked_for_its_size_and_saved_as_a_macro() {
    let dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nPLAN\n10\n0\n20\n0\n11\n100\n21\n50\n0\nENDSEC\n0\nEOF\n";
    let (ctx, mut app) = opened_demo();
    let rev = app.session.history.rev;
    app.file_loaded(&ctx, Loaded { purpose: crate::io::Purpose::Macros, name: "C:\\plans\\Pump.dxf".into(), bytes: dxf.as_bytes().to_vec(), folder: None, handle: None });
    ctx.run_ui(egui::RawInput::default(), |ui| app.drawing_insert_ask(ui.ctx())).drop_without_applying_deltas();
    app.drawing_insert.as_mut().expect("asks for the size").scale = 2.0;
    app.place_drawing(&ctx);
    assert!(app.drawing_insert.is_none() && app.eng.saving_drawing);
    // The dialog draws and keeps the handle.
    ctx.run_ui(egui::RawInput::default(), |ui| app.save_macro_dialog(ui.ctx())).drop_without_applying_deltas();
    let m = app.eng.saving.take().unwrap();
    assert_eq!((m.name.as_str(), m.data.reference.as_str(), m.clip.anchor), ("Pump", "Pump.dxf", Some(Default::default())));
    assert!((m.clip.shapes[0].b.x - 200.0).abs() < 0.01 && m.clip.layers.iter().any(|l| l.name == "PLAN"));
    assert_eq!(app.session.history.rev, rev, "the project stays as it is");
}

#[test]
fn two_selected_devices_exchange_their_tags_as_one_undo_step() {
    let (ctx, mut app) = opened_demo();
    let page = app.session.page;
    let mut seen = std::collections::BTreeSet::new();
    let two: Vec<(u64, String)> = app.session.prj.pages[page].symbols.iter().filter(|s| !s.tag.is_empty() && app.session.prj.cable(&s.tag).is_none() && seen.insert(s.tag.clone())).map(|s| (s.id, s.tag.clone())).take(3).collect();
    let select = |app: &mut App, n: usize| app.editor.selection = two[..n].iter().map(|t| t.0).collect();
    for n in [1, 3] {
        select(&mut app, n);
        assert!(!app.cmd_enabled(crate::commands::Cmd::ExchangeDeviceTags), "{n} devices");
    }
    select(&mut app, 2);
    assert!(app.cmd_enabled(crate::commands::Cmd::ExchangeDeviceTags));
    app.run(&ctx, crate::commands::Cmd::ExchangeDeviceTags);
    let tag = |app: &App, i: usize| app.session.prj.pages[page].symbols.iter().find(|s| s.id == two[i].0).unwrap().tag.clone();
    assert_eq!((tag(&app, 0), tag(&app, 1)), (two[1].1.clone(), two[0].1.clone()));
    app.undo(1);
    assert_eq!((tag(&app, 0), tag(&app, 1)), (two[0].1.clone(), two[1].1.clone()));
}

#[test]
fn a_device_created_without_a_symbol_is_placed_from_the_navigator() {
    let (ctx, mut app) = opened_demo();
    app.open_new_device();
    let new = app.new_device.as_mut().unwrap();
    let offered = new.spec.first.clone();
    new.take_part(&app.session.prj, &app.parts_db, "GEN.LMP-GN-24");
    assert_ne!(new.spec.first, offered, "the letters of the part");
    new.spec.first = "-P90".into();
    new.take_part(&app.session.prj, &app.parts_db, "GEN.LMP-GN-24");
    assert_eq!(new.spec.first, "-P90", "a typed tag stays");
    assert_eq!(create_devices(&mut app.session, &app.parts_db, &new.spec).unwrap(), ["-P90"]);
    app.device_action(&ctx, "-P90", DeviceAction::Place);
    assert!(matches!(app.editor.tool, Tool::Place(_)), "the symbol of its part hangs at the pointer");
    assert_eq!((app.editor.place_tag.as_deref(), app.editor.place_part.as_deref()), (Some("-P90"), None));
    app.device_action(&ctx, "-P90", DeviceAction::Delete);
    assert!(!app.session.prj.devices.contains_key("-P90"));
    app.undo(1);
    assert!(app.session.prj.devices.contains_key("-P90"));
    app.undo(1);
    assert!(!app.session.prj.devices.contains_key("-P90"));
}

#[test]
fn the_open_functions_of_a_device_are_placed_one_click_after_the_other() {
    let (ctx, mut app) = opened_demo();
    let open = |app: &App| openecraft_core::unplaced::open_functions(&app.session.prj, Some(&app.parts_db), "-K1");
    let n = open(&app).len();
    assert!(n > 1, "the contact block of -K1 has spare contacts");
    app.device_action(&ctx, "-K1", DeviceAction::PlaceAll);
    assert!(matches!(app.editor.tool, Tool::Place(_)));
    assert_eq!((app.editor.place_tag.as_deref(), app.editor.queued()), (Some("-K1"), n - 1));
    app.editor.set_tool(Tool::Select);
    assert_eq!(app.editor.queued(), 0, "another tool ends it");
    app.device_action(&ctx, "-NOT-THERE", DeviceAction::PlaceAll);
    assert_eq!(app.editor.tool, Tool::Select);
}

#[test]
fn a_device_taken_off_its_page_is_listed_and_placed_again_with_its_function() {
    let (ctx, mut app) = opened_demo();
    let page = openecraft_core::structure::page_full_name(&app.session.prj.pages[app.session.page]);
    app.named_step(&ctx, "place_symbol", serde_json::json!({ "page": page, "symbol": "lamp", "x": 20, "y": 20, "tag": "-P90" })).unwrap();
    let id = app.session.prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.tag == "-P90").unwrap().id;
    let listed = |app: &App| openecraft_core::unplaced::devices(&app.session.prj, &app.session.index).iter().any(|t| *t == "-P90");
    assert!(!listed(&app));
    app.named_step(&ctx, "unplace_function", serde_json::json!({ "id": id })).unwrap();
    assert!(listed(&app), "no page shows it");
    app.device_action(&ctx, "-P90", DeviceAction::Place);
    let kept = &openecraft_core::unplaced::stored(&app.session.prj)[0];
    assert_eq!((kept.id, app.editor.place_tag.as_deref()), (id, Some("-P90")));
    assert_eq!(app.editor.tool, Tool::Place(kept.symbol), "the function that was kept, not a new one of the part");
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

#[test]
fn a_symbol_taken_off_the_page_is_placed_again_from_the_unplaced_pane() {
    let (ctx, mut app) = opened_demo();
    let cmd = crate::commands::Cmd::UnplaceFunction;
    let coil = |app: &App| app.session.prj.pages.iter().enumerate().find_map(|(i, p)| p.symbols.iter().find(|s| s.tag == "-K1" && s.sym == "coil").map(|s| (i, s.clone())));
    let (page, was) = coil(&app).unwrap();
    app.goto_page(page, 0);
    app.editor.selection.clear();
    assert!(!app.cmd_enabled(cmd), "nothing is selected");
    app.editor.selection = [was.id].into();
    assert!(app.cmd_enabled(cmd));
    app.run(&ctx, cmd);
    assert!(coil(&app).is_none() && app.session.prj.unplaced_functions().any(|s| s.id == was.id));
    let item = openecraft_core::unplaced::stored(&app.session.prj).remove(0);
    app.editor.place_item(openecraft_panes::app::unplaced_pane::payload(&item));
    assert!(matches!(app.editor.tool, Tool::Place(_)));
    app.place_stored(&ctx, crate::editor::PlaceFunction { function: item.id, page, symbol: item.symbol.to_string(), at: was.pos, rot: was.rot, mirror: was.mirror });
    assert_eq!(coil(&app).unwrap().1, was, "the same function at its place");
    app.undo(2);
    assert_eq!(coil(&app).unwrap().1, was);
    assert_eq!(app.session.prj.unplaced_functions().count(), 0);
}

/// F04.7: a selection leaves the page in one step; what cannot be kept unplaced stays selected and is named.
#[test]
fn the_functions_of_a_selection_leave_the_page_in_one_step() {
    let (ctx, mut app) = opened_demo();
    let mut k = openecraft_core::testkit::Kit::new();
    let (a, b) = (k.sym("coil", 60.0, 60.0, "-K1", ""), k.sym("coil", 100.0, 60.0, "-K2", ""));
    let t = k.sym("term", 140.0, 60.0, "-X1", "1");
    app.replace_project(k.prj, None);
    let cmd = crate::commands::Cmd::UnplaceFunction;
    app.editor.selection = [t].into();
    assert!(!app.cmd_enabled(cmd), "a terminal stays with its strip");
    app.editor.selection = [a, b, t].into();
    assert!(app.cmd_enabled(cmd));
    let (before, rev) = (Project::clone(&app.session.prj), app.session.history.rev);
    app.run(&ctx, cmd);
    assert_eq!(app.session.prj.unplaced_functions().map(|s| s.id).collect::<std::collections::BTreeSet<_>>(), [a, b].into());
    assert_eq!((app.editor.selection.clone(), app.session.history.rev), ([t].into(), rev + 1));
    assert!(app.messages.last().unwrap().detail.contains("-X1"), "the reason the terminal stays");
    app.session.undo();
    assert_eq!(&*app.session.prj, &before);
    // On a released page nothing leaves.
    openecraft_core::revision::create(&mut app.session.prj.test_edit(), "A", "2026-10-01", "T. Tester", "First release", true);
    app.session.commit(true);
    app.editor.selection = [a, b].into();
    let (before, rev) = (Project::clone(&app.session.prj), app.session.history.rev);
    app.run(&ctx, cmd);
    assert_eq!((&*app.session.prj, app.session.history.rev), (&before, rev));
    assert!(before.pages.iter().any(|p| !p.is_editable()), "the page is released");
}
