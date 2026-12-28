use super::*;
use openecraft_core::geom::p;

const CABINET: &str = "SJ.2CPX052032R9999";

/// The editor with the demo project open and `db` holding a catalog part that has a symbol.
fn app() -> (App, String) {
    let mut app = App::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    app.session.commit(true);
    let part = parts::catalog().iter().find(|p| openecraft_core::unplaced::part_symbol(p).is_some()).expect("a part with a symbol").clone();
    let number = part.number.clone();
    app.parts_db.upsert(part);
    (app, number)
}

fn project(app: &App) -> Project {
    Project::clone(&app.session.prj)
}

fn page(app: &App) -> (usize, u64) {
    (0, app.session.prj.pages[0].id)
}

/// Runs `f`, checks that it wrote one undo step that takes the project back exactly, and redoes it.
fn one_step<T>(app: &mut App, f: impl FnOnce(&mut App) -> T) -> T {
    let before = project(app);
    let rev = app.session.history.rev;
    let out = f(app);
    let after = project(app);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(app.session.history.rev, rev + 1, "one undo step");
    app.session.undo();
    assert_eq!(project(app), before, "undone");
    app.session.redo();
    assert_eq!(project(app), after, "redone");
    out
}

/// Runs `f`, checks that it changed nothing and recorded no step.
fn no_step<T>(app: &mut App, f: impl FnOnce(&mut App) -> T) -> T {
    let before = project(app);
    let rev = app.session.history.rev;
    let out = f(app);
    assert_eq!(project(app), before, "nothing changed");
    assert_eq!(app.session.history.rev, rev, "no step");
    out
}

fn place(app: &mut App, page: (usize, u64), number: &str) -> Result<u64, PlaceError> {
    place_at(app, page, number, p(120.0, 80.0))
}

fn place_at(app: &mut App, page: (usize, u64), number: &str, at: P) -> Result<u64, PlaceError> {
    place_part_step(&mut app.session, &mut app.editor, &app.parts_db, page, number, at)
}

#[test]
fn placing_a_part_is_one_named_undo_step_with_the_symbol_it_brings() {
    let (mut app, number) = app();
    let at = page(&app);
    let id = one_step(&mut app, |app| place(app, at, &number).unwrap());
    assert!(app.session.prj.pages[0].symbols.iter().any(|s| s.id == id), "the symbol is on the page");
    assert_eq!(app.session.history.log().entries().last().unwrap().txn.command, "place_dropped_part");
    assert!(!openecraft_api::builtin::TYPED.contains(&"place_dropped_part"));
    assert!(!openecraft_api::builtin::TYPED.contains(&"drop_enclosure"));
}

#[test]
fn a_dropped_part_is_one_undo_step_with_its_symbol_and_its_part_row() {
    let (mut app, number) = app();
    let pi = app.session.prj.pages.iter().position(|p| p.is_editable()).expect("a page to draw on");
    let ids: Vec<u64> = app.session.prj.pages[pi].symbols.iter().map(|s| s.id).collect();
    let ctx = egui::Context::default();
    let (before, rev) = (project(&app), app.session.history.rev);
    app.place_dropped(&ctx, pi, &number, p(120.0, 80.0), false);
    assert_eq!(app.session.history.rev, rev + 1, "one undo step");
    let s = app.session.prj.pages[pi].symbols.iter().find(|s| !ids.contains(&s.id)).expect("the symbol is on the page");
    assert_eq!(s.values.get("function.part_number"), Some(&number));
    assert!(app.session.prj.devices[&s.tag].parts.iter().any(|r| r.number == number), "the device has the part row");
    app.session.undo();
    assert_eq!(project(&app), before, "one undo takes the symbol and the part row");
}

#[test]
fn a_refused_placing_leaves_the_selection() {
    let (mut app, number) = app();
    let at = page(&app);
    app.editor.selection.insert(7);
    assert!(matches!(place(&mut app, (0, at.1 + 1_000), &number), Err(PlaceError::Refused(_))));
    app.parts_db.upsert(parts::Part { number: "X.EMPTY".into(), ..Default::default() });
    assert_eq!(place(&mut app, at, "X.EMPTY"), Err(PlaceError::NoSymbol));
    assert_eq!(app.editor.selection, std::collections::BTreeSet::from([7]));
}

#[test]
fn a_part_with_a_not_a_number_weight_does_not_stop_later_drops() {
    let (mut app, number) = app();
    let at = page(&app);
    let csv = "Part number;Weight
X.NAN;NaN
";
    let mut nan = parts::from_csv(csv).unwrap().remove(0);
    nan.functions = parts::catalog().iter().find(|p| p.number == number).unwrap().functions.clone();
    assert_eq!(nan.weight, 0.0);
    app.parts_db.upsert(nan);
    assert!(place(&mut app, at, "X.NAN").is_ok());
    assert!(place_at(&mut app, at, &number, p(160.0, 80.0)).is_ok());
}

#[test]
fn a_part_dropped_on_a_symbol_is_refused_with_its_name() {
    let (mut app, number) = app();
    let at = page(&app);
    let id = place(&mut app, at, &number).unwrap();
    let tag = app.session.prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().tag.clone();
    let before = project(&app);
    match place(&mut app, at, &number) {
        Err(PlaceError::Refused(why)) => assert!(why.contains(&tag), "{why}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(project(&app), before);
}

#[test]
fn a_part_without_a_symbol_or_a_stale_page_changes_nothing() {
    let (mut app, number) = app();
    let at = page(&app);
    // A part without functions has no symbol.
    app.parts_db.upsert(parts::Part { number: "X.EMPTY".into(), ..Default::default() });
    assert_eq!(no_step(&mut app, |app| place(app, at, "X.EMPTY")), Err(PlaceError::NoSymbol));
    assert_eq!(no_step(&mut app, |app| place(app, at, "NO.SUCH.PART")), Err(PlaceError::Unknown));
    // The id at the row changed.
    assert!(matches!(no_step(&mut app, |app| place(app, (0, at.1 + 1_000), &number)), Err(PlaceError::Refused(_))));
    assert!(matches!(no_step(&mut app, |app| place(app, (99, at.1), &number)), Err(PlaceError::Refused(_))));
    // After the refusals the part still places.
    assert!(place(&mut app, at, &number).is_ok());
}

#[test]
fn dropping_an_enclosure_is_one_named_undo_step() {
    let (mut app, _) = app();
    app.panel_ui.new_room(&mut app.session.prj.test_edit());
    app.session.commit(true);
    let ei = one_step(&mut app, |app| drop_enclosure_step(&mut app.session, &mut app.panel_ui, &PartsDb::default(), CABINET, Some(0)).unwrap());
    assert_eq!(app.session.prj.layout.enclosures[ei].part, CABINET);
    assert_eq!(app.session.history.log().entries().last().unwrap().txn.command, "drop_enclosure");
}

#[test]
fn dropping_what_is_no_enclosure_changes_nothing() {
    let (mut app, number) = app();
    let err = no_step(&mut app, |app| drop_enclosure_step(&mut app.session, &mut app.panel_ui, &PartsDb::default(), &number, None).unwrap_err());
    assert!(!err.is_empty());
    let err = no_step(&mut app, |app| drop_enclosure_step(&mut app.session, &mut app.panel_ui, &PartsDb::default(), "NO.SUCH.PART", None).unwrap_err());
    assert!(!err.is_empty());
}

#[test]
fn an_enclosure_dropped_into_the_navigator_is_made_as_one_step() {
    let (mut app, _) = app();
    app.panel_ui.new_room(&mut app.session.prj.test_edit());
    app.session.commit(true);
    let drop = crate::panel_ui::PartDrop { number: CABINET.into(), room: Some(0) };
    let ctx = egui::Context::default();
    one_step(&mut app, |app| app.drop_enclosure(&ctx, drop));
    assert_eq!(app.session.history.log().entries().last().unwrap().txn.command, "drop_enclosure");
    assert!(app.panel_ui.status.contains("added"));
}

#[test]
fn a_refused_enclosure_drop_leaves_the_panel_as_it_was() {
    let (mut app, number) = app();
    let (enclosure, status) = (app.panel_ui.enclosure, app.panel_ui.status.clone());
    no_step(&mut app, |app| drop_enclosure_step(&mut app.session, &mut app.panel_ui, &PartsDb::default(), &number, None).unwrap_err());
    assert_eq!((app.panel_ui.enclosure, app.panel_ui.status.clone()), (enclosure, status));
}

/// Roadmap F13.4: the editor and the command `place_part` give a device the same rows, the required accessories
/// among them, in one undo step.
#[test]
fn a_placed_part_brings_the_accessories_the_command_line_brings() {
    let (mut app, number) = app();
    let mut main = app.parts_db.get(&number).unwrap().clone();
    main.number = "T.MAIN".into();
    main.accessories = vec!["T.A".into(), "T.B".into()];
    main.required_accessories = vec!["T.A".into()];
    let accessory = |n: &str| parts::Part { number: n.into(), accessory: true, ..Default::default() };
    app.session.prj.test_edit().parts.extend([main, accessory("T.A"), accessory("T.B")]);
    app.session.commit(true);
    let pi = app.session.prj.pages.iter().position(|p| p.is_editable()).expect("a page to draw on");
    let at = (pi, app.session.prj.pages[pi].id);
    let name = openecraft_core::structure::page_full_name(&app.session.prj.pages[pi]);
    let rows = |app: &App, id: u64| {
        let tag = &app.session.prj.pages[pi].symbols.iter().find(|s| s.id == id).unwrap().tag;
        let rows = &app.session.prj.devices[tag].parts;
        rows.iter().map(|r| (r.number.clone(), r.count, r.role, rows.iter().position(|o| o.id == r.accessory_of))).collect::<Vec<_>>()
    };
    let id = one_step(&mut app, |app| place(app, at, "T.MAIN").unwrap());
    let edited = rows(&app, id);
    assert_eq!(edited.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["T.MAIN", "T.A"]);
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let args = serde_json::json!({ "page": name, "part": "T.MAIN", "x": 200.0, "y": 80.0 });
    let mut commanded = project(&app);
    let r = plugins.run(plugins.command("place_part").unwrap(), &mut commanded, args.as_object().unwrap()).unwrap();
    let tag = r["tag"].as_str().unwrap();
    let other = &commanded.devices[tag].parts;
    assert_eq!(other.iter().map(|r| (r.number.clone(), r.count, r.role, other.iter().position(|o| o.id == r.accessory_of))).collect::<Vec<_>>(), edited);
}

/// Roadmap F13.4: a part from the parts server waits for the accessories it requires, which are asked for once.
#[test]
fn a_downloaded_part_is_placed_once_its_accessories_were_asked_for() {
    let (mut app, number) = app();
    let mut main = app.parts_db.get(&number).unwrap().clone();
    (main.number, main.required_accessories) = ("T.MAIN".into(), vec!["T.GONE".into()]);
    app.parts_db.upsert(main);
    let pending = PendingDrop { number: "T.MAIN".into(), page: page(&app).1, at: p(120.0, 80.0), asked: Vec::new() };
    let ctx = egui::Context::default();
    // The server answered and has no such accessory: the part is placed, the check reports what it lacks.
    app.pending_drop = Some(PendingDrop { asked: vec!["T.GONE".into()], ..pending.clone() });
    one_step(&mut app, |app| app.finish_part_drop(&ctx));
    assert_eq!(app.pending_drop, None);
    app.pending_drop = Some(pending.clone());
    no_step(&mut app, |app| app.finish_part_drop(&ctx));
    assert_eq!(app.pending_drop, Some(PendingDrop { asked: vec!["T.GONE".into()], ..pending }));
}
