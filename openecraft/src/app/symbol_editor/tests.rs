use super::*;
// uses of the module
use super::super::App;
use openecraft_core::geom::p;
use openecraft_core::symbols::{self, PictureSource, Prim};
use openecraft_core::symlib::{self, UserPin, UserSymbol};
use egui::vec2;

const BOARD: &str = r#"<svg width="40mm" height="20mm" viewBox="0 0 20 10"><rect x="0" y="0" width="20" height="10" fill="none" stroke="black"/></svg>"#;

/// Draws the pane as the dock does.
fn pane(app: &mut App, ui: &mut egui::Ui) {
    let out = symbol_editor_pane(&mut app.session, &mut app.symed, &mut app.shell.drawing_export, &[], ui);
    app.symbols_asked(ui.ctx(), out);
}

/// Answers the question about a drawing as the pane does.
fn answer(app: &mut App, ctx: &egui::Context, new: bool) {
    let told = import_asked_drawing(&mut app.session, &mut app.symed, new);
    app.tell(ctx, told);
}

/// Loads `BOARD` as a symbol, draws the pane at `width` x `height` and checks the symbol fills most of the canvas.
fn picture_is_fitted(ctx: &egui::Context, app: &mut App, width: f32, height: f32) {
    // The canvas was zoomed in and panned elsewhere before.
    (app.symed.zoom, app.symed.pan) = (40.0, vec2(300.0, -200.0));
    app.symbol_image_loaded(ctx, "board.svg", BOARD.as_bytes());
    answer(app, ctx, true);
    ctx.run_ui(screen(width, height), |ui| pane(app, ui)).drop_without_applying_deltas();
    let se = &app.symed;
    let u = app.session.prj.symbols.iter().find(|u| se.sel.as_ref() == Some(&u.key)).expect("selected");
    let b = symbols::bounds_of(&u.prims, u.pins.iter().map(|pin| pin.pos));
    let view = se.view.size();
    for q in [b.min, b.max] {
        let s = view / 2.0 + se.pan + vec2(q.x, q.y) * se.zoom;
        assert!((0.0..=view.x).contains(&s.x) && (0.0..=view.y).contains(&s.y), "{q:?} at {s:?} in {view:?}");
    }
    let (w, h) = ((b.max.x - b.min.x) * se.zoom, (b.max.y - b.min.y) * se.zoom);
    assert!(w > view.x / 2.0 || h > view.y / 2.0, "{w}x{h} in {view:?}");
}

#[test]
fn a_symbol_made_from_a_picture_is_shown_whole() {
    let (ctx, mut app) = app_with_symbols();
    picture_is_fitted(&ctx, &mut app, 1400.0, 1000.0);
}

#[test]
fn the_first_symbol_of_a_project_is_fitted_to_the_canvas_drawn_after_it() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    prj.symbols.clear();
    app.replace_project(prj, None);
    app.session.commit(true);
    // No canvas was drawn yet: it is the large one of the window that counts, not the default.
    picture_is_fitted(&ctx, &mut app, 1800.0, 1200.0);
    assert!(app.symed.view.size().x > CANVAS.x * 2.0);
}

fn app_with_symbols() -> (egui::Context, App) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    prj.symbols.clear();
    let def = symbols::library().first().expect("a built-in symbol");
    let u = symlib::from_def(def, &prj.symbols);
    prj.symbols.push(u);
    let mut pic = prj.symbols[0].clone();
    pic.key = "picture".into();
    pic.prims.push(Prim::PartPicture { corners: [p(-4.0, -4.0), p(4.0, -4.0), p(4.0, 4.0), p(-4.0, 4.0)], source: PictureSource::Part(1), name: String::new(), data: Default::default() });
    prj.symbols.push(pic);
    app.replace_project(prj, None);
    app.session.commit(true);
    (ctx, app)
}

fn frame(app: &mut App, ctx: &egui::Context) {
    let input = egui::RawInput { time: Some(0.0), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 1000.))), ..Default::default() };
    ctx.run_ui(input, |ui| pane(app, ui)).drop_without_applying_deltas();
}

/// Runs `act`, checks it was one undo step with the name `command` that undoes and redoes exactly.
fn one_step(app: &mut App, command: &str, act: impl FnOnce(&mut App)) {
    let (before, rev) = (app.session.prj.clone(), app.session.history.rev);
    let told = app.messages.len();
    act(app);
    assert_eq!(app.messages.len(), told, "{command} refused");
    assert_eq!(app.session.history.rev, rev + 1, "{command} is one undo step");
    assert_eq!(app.session.history.log().entries().last().unwrap().txn.command, command);
    let after = app.session.prj.clone();
    assert_ne!(after, before);
    app.session.undo();
    assert_eq!(app.session.prj, before, "{command} undone");
    app.session.redo();
    assert_eq!(app.session.prj, after, "{command} redone");
}

#[test]
fn drawing_the_pane_writes_nothing() {
    let (ctx, mut app) = app_with_symbols();
    let (prj, rev) = (app.session.prj.clone(), app.session.history.rev);
    frame(&mut app, &ctx);
    frame(&mut app, &ctx);
    assert!(!app.session.has_open_ops());
    assert_eq!((app.session.prj.clone(), app.session.history.rev), (prj, rev));
}

fn file() -> openecraft_core::document::Document {
    openecraft_core::document::Document { name: "a.png".into(), data: "AAAA".to_string().into() }
}

#[test]
fn each_library_action_is_one_named_undo_step() {
    let (ctx, mut app) = app_with_symbols();
    let key = app.session.prj.symbols[0].key.clone();
    one_step(&mut app, "copy_user_symbol", |app| app.symbol_step(&ctx, Step::Copy { index: 0, key }));
    assert_eq!(app.session.prj.symbols.len(), 3);
    assert_eq!(app.symed.sel.as_ref(), Some(&app.session.prj.symbols[2].key));
    let copy = app.session.prj.symbols[2].key.clone();
    one_step(&mut app, "remove_user_symbol", |app| app.symbol_step(&ctx, Step::Remove { index: 2, key: copy }));
    // New and Copy built-in: the symbols the pane builds while it is drawn.
    for (command, name) in [("new_user_symbol", "Symbol"), ("copy_builtin_symbol", "Built-in")] {
        let mut u = UserSymbol::default();
        u.name = name.into();
        u.key = symlib::new_key(&app.session.prj.symbols, &u.name);
        let key = u.key.clone();
        one_step(&mut app, command, |app| app.symbol_step(&ctx, Step::Add { command, symbol: Box::new(u) }));
        assert_eq!(app.symed.sel, Some(key));
    }
    let svg = r#"<svg viewBox="0 0 20 10"><rect x="0" y="0" width="20" height="10"/></svg>"#;
    let u = openecraft_core::symbol_image::symbol(&app.session.prj.symbols, "board", "board.svg", svg.as_bytes(), openecraft_core::symbol_image::WIDTH, None, Vec::new()).unwrap();
    one_step(&mut app, "create_symbol_from_image", |app| app.symbol_step(&ctx, Step::Add { command: "create_symbol_from_image", symbol: Box::new(u) }));
}

#[test]
fn the_fallback_image_goes_to_the_part_picture_chosen_when_the_dialog_opened() {
    let (ctx, mut app) = app_with_symbols();
    let prim = app.session.prj.symbols[1].prims.len() - 1;
    app.symed.picture_target = Some(("picture".into(), prim));
    one_step(&mut app, "set_part_picture", |app| app.symbol_picture_loaded(&ctx, file()));
    let Prim::PartPicture { name, data, .. } = &app.session.prj.symbols[1].prims[prim] else { panic!("part picture") };
    assert_eq!((name.as_str(), data.as_str()), ("a.png", "AAAA"));
    assert!(app.symed.picture_target.is_none());
}

#[test]
fn the_fallback_image_goes_to_a_part_picture_with_a_condition() {
    let (ctx, mut app) = app_with_symbols();
    let prim = app.session.prj.symbols[1].prims.len() - 1;
    app.session.edit(openecraft_core::engine::Origin::Editor, "condition", |prj| {
        let draw = Box::new(prj.symbols[1].prims[prim].clone());
        prj.symbols[1].prims[prim] = Prim::When { when: "usb".into(), draw };
    });
    app.symed.picture_target = Some(("picture".into(), prim));
    app.symbol_picture_loaded(&ctx, file());
    let picture = &app.session.prj.symbols[1].prims[prim];
    assert!(matches!(picture, Prim::When { when, .. } if when == "usb"));
    let Prim::PartPicture { name, .. } = picture.plain() else { panic!("part picture") };
    assert_eq!(name, "a.png");
}

#[test]
fn a_part_picture_removed_while_the_dialog_was_open_is_refused() {
    let (ctx, mut app) = app_with_symbols();
    let prim = app.session.prj.symbols[1].prims.len() - 1;
    app.symed.picture_target = Some(("picture".into(), prim));
    app.session.edit(openecraft_core::engine::Origin::Editor, "remove_prim", |prj| { prj.symbols[1].prims.truncate(prim); });
    let (prj, rev, told) = (app.session.prj.clone(), app.session.history.rev, app.messages.len());
    app.symbol_picture_loaded(&ctx, file());
    assert_eq!(app.messages.len(), told + 1, "an error is told");
    assert_eq!((app.session.prj.clone(), app.session.history.rev), (prj, rev));
    // No dialog was opened for it either: told, not silent.
    app.symbol_picture_loaded(&ctx, file());
    assert_eq!(app.messages.len(), told + 2);
    assert_eq!(app.session.history.rev, rev);
}

#[test]
fn a_symbol_still_placed_is_not_removed() {
    let (ctx, mut app) = app_with_symbols();
    let key = app.session.prj.symbols[0].key.clone();
    app.session.edit(openecraft_core::engine::Origin::Editor, "place", |prj| prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { sym: key.clone(), ..Default::default() }));
    assert_eq!(symlib::usage(&app.session.prj, &key), 1);
    let (prj, rev, told) = (app.session.prj.clone(), app.session.history.rev, app.messages.len());
    app.symbol_step(&ctx, Step::Remove { index: 0, key });
    assert_eq!(app.messages.len(), told + 1);
    assert_eq!((app.session.prj.clone(), app.session.history.rev), (prj, rev));
}

#[test]
fn a_stale_target_is_refused_and_changes_nothing() {
    let (ctx, mut app) = app_with_symbols();
    let file = file;
    let stale = vec![
        Step::Copy { index: 0, key: "other".into() },
        Step::Copy { index: 9, key: "other".into() },
        Step::Remove { index: 1, key: "other".into() },
        Step::PartPicture { key: "gone".into(), prim: 0, file: file() },
        Step::PartPicture { key: "picture".into(), prim: 0, file: file() },
        Step::PartPicture { key: "picture".into(), prim: 99, file: file() },
    ];
    for step in stale {
        let (prj, rev, told) = (app.session.prj.clone(), app.session.history.rev, app.messages.len());
        app.symbol_step(&ctx, step);
        assert_eq!(app.messages.len(), told + 1, "an error is told");
        assert_eq!((app.session.prj.clone(), app.session.history.rev), (prj, rev));
    }
}

fn screen(width: f32, height: f32) -> egui::RawInput {
    egui::RawInput { time: Some(0.0), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, height))), ..Default::default() }
}

fn canvas_after_frame(width: f32, height: f32) -> egui::Rect {
    let (ctx, mut app) = app_with_symbols();
    ctx.run_ui(screen(width, height), |ui| pane(&mut app, ui)).drop_without_applying_deltas();
    app.symed.view
}

#[test]
fn the_canvas_grows_with_the_window() {
    let (small, large) = (canvas_after_frame(900.0, 600.0).size(), canvas_after_frame(1800.0, 1200.0).size());
    assert!(large.x > small.x + 500.0 && large.y > small.y + 300.0, "{small:?} -> {large:?}");
    assert!(large.x > CANVAS.x && large.y > CANVAS.y);
}

#[test]
fn the_canvas_leaves_the_properties_alone_in_a_narrow_pane() {
    for width in [400.0, 435.0, 550.0, 700.0] {
        let (ctx, mut app) = app_with_symbols();
        ctx.run_ui(screen(width, 700.0), |ui| pane(&mut app, ui)).drop_without_applying_deltas();
        let se = &app.symed;
        assert!(se.list.max.x <= se.props.min.x + 0.5, "{width}: list {:?} over properties {:?}", se.list, se.props);
        assert!(se.view.max.x <= se.props.min.x + 0.5, "{width}: canvas {:?} over properties {:?}", se.view, se.props);
        assert!(se.view.width() > 20.0 || width < 500.0, "{width}: canvas {:?}", se.view);
    }
}

#[test]
fn a_floating_window_does_not_grow_by_itself() {
    let (ctx, mut app) = app_with_symbols();
    let mut sizes = Vec::new();
    for i in 0..6 {
        let mut input = screen(1400.0, 1000.0);
        input.time = Some(f64::from(i) * 0.1);
        let mut size = egui::Vec2::ZERO;
        ctx.run_ui(input, |ui| {
            let r = egui::Window::new("symbols").default_size([960.0, 640.0]).max_size([1300.0, 900.0]).show(ui.ctx(), |ui| pane(&mut app, ui));
            size = r.map(|r| r.response.rect.size()).unwrap_or_default();
        })
        .drop_without_applying_deltas();
        sizes.push(size);
    }
    assert!(sizes.windows(2).all(|w| (w[1] - w[0]).abs().max_elem() < 1.0), "{sizes:?}");
}

#[test]
fn an_edit_in_the_symbol_stays_open_and_is_one_step_when_the_gesture_ends() {
    let (ctx, mut app) = app_with_symbols();
    let (before, rev) = (app.session.prj.clone(), app.session.history.rev);
    // Two frames of typing the name: one open edit.
    for name in ["M", "Motor"] {
        let mut u = app.session.prj.symbols[0].clone();
        u.name = name.into();
        open_symbol(&mut app.session, 0, u).unwrap();
        frame(&mut app, &ctx);
    }
    assert!(app.session.has_open_ops());
    assert_eq!(app.session.history.rev, rev, "nothing committed while typing");
    assert!(app.session.commit(true));
    assert_eq!(app.session.history.rev, rev + 1);
    let after = app.session.prj.clone();
    assert_eq!(after.symbols[0].name, "Motor");
    app.session.undo();
    assert_eq!(app.session.prj, before);
    app.session.redo();
    assert_eq!(app.session.prj, after);
}

#[test]
fn an_edit_of_a_symbol_a_standard_shadows_is_refused_and_changes_nothing() {
    let (_, mut app) = app_with_symbols();
    let mut prj = openecraft_panes::test_steps::project(&app.session);
    let own = prj.symbols[0].clone();
    prj.standards.libraries.entry("acme".into()).or_default().symbol.push(own.clone());
    prj.standards.order = vec!["acme".into()];
    app.replace_project(prj, None);
    app.session.commit(true);
    let before = app.session.prj.clone();
    let edited = UserSymbol { name: "Motor".into(), ..own };
    let e = open_symbol(&mut app.session, 0, edited).unwrap_err();
    assert!(e.contains("acme"), "{e}");
    assert!(!app.session.has_open_ops());
    assert_eq!(app.session.prj, before);
}

#[test]
fn an_edit_of_a_symbol_no_longer_there_is_refused_and_changes_nothing() {
    let (_, mut app) = app_with_symbols();
    let before = app.session.prj.clone();
    let mut u = app.session.prj.symbols[0].clone();
    u.key = "gone".into();
    assert!(open_symbol(&mut app.session, 0, u).is_err());
    let first = app.session.prj.symbols[0].clone();
    assert!(open_symbol(&mut app.session, 7, first).is_err());
    assert!(!app.session.has_open_ops());
    assert_eq!(app.session.prj, before);
}

#[test]
fn a_symbol_with_a_measure_that_is_not_a_number_is_drawn_without_writing() {
    let (ctx, mut app) = app_with_symbols();
    let mut prj = openecraft_core::model::Project::clone(&app.session.prj);
    prj.symbols[0].prims.push(Prim::Line { a: p(f32::NAN, 0.0), b: p(1.0, 1.0), dashed: Default::default(), color: None, width: 0.0 });
    app.replace_project(prj, None);
    app.session.commit(true);
    app.symed.sel = Some(app.session.prj.symbols[0].key.clone());
    let (writes, rev) = (app.session.prj.writes(), app.session.history.rev);
    frame(&mut app, &ctx);
    frame(&mut app, &ctx);
    assert!(!app.session.has_open_ops());
    assert_eq!((app.session.prj.writes(), app.session.history.rev), (writes, rev));
}

#[test]
fn selecting_a_field_or_text_does_not_overflow_the_properties_panel() {
    use openecraft_core::symbols::{Anchor, BlockAlign, BlockRow, FieldKind, PropertyBlock};
    use openecraft_core::symlib::Hit;

    let cases: [(&str, Prim); 3] = [
        ("field", Prim::Field { kind: FieldKind::Tag, pos: p(4.0, 4.0), size: 2.5, anchor: Anchor::Left, angle: None }),
        ("text", Prim::Text { pos: p(0.0, 0.0), text: "Sample".into(), size: 2.5, anchor: Anchor::Left, angle: None, color: None, width_factor: 1.0 }),
        ("block", Prim::PropertyBlock(PropertyBlock {
            rows: vec![BlockRow::Field(FieldKind::FunctionText)],
            pos: p(4.0, 4.0), step: p(0.0, 3.0), size: 2.5, anchor: Anchor::Left, angle: 0.0, align: BlockAlign::Start, color: None,
        })),
    ];

    for width in [700.0, 960.0] {
        for (name, prim) in cases.clone() {
            let (ctx, mut app) = app_with_symbols();
            let mut prj = openecraft_core::model::Project::clone(&app.session.prj);
            let idx = prj.symbols[0].prims.len();
            prj.symbols[0].prims.push(prim);
            let key = prj.symbols[0].key.clone();
            app.replace_project(prj, None);
            app.session.commit(true);
            app.symed.sel = Some(key);

            // First two frames with nothing selected to establish baseline panel width.
            for i in 0..2 {
                let mut input = screen(width, 700.0);
                input.time = Some(f64::from(i) * 0.1);
                ctx.run_ui(input, |ui| pane(&mut app, ui)).drop_without_applying_deltas();
            }
            let baseline_props = app.symed.props;

            // Now select the element and render three more frames.
            app.symed.hit = Some(Hit::Prim(idx));
            for i in 2..5 {
                let mut input = screen(width, 700.0);
                input.time = Some(f64::from(i) * 0.1);
                ctx.run_ui(input, |ui| pane(&mut app, ui)).drop_without_applying_deltas();
            }
            let se = &app.symed;
            assert!(se.view.max.x <= se.props.min.x + 0.5, "{width}/{name}: canvas {:?} overlaps props {:?}", se.view, se.props);
            assert!(se.props.max.x <= width + 0.5, "{width}/{name}: props {:?} overflow right edge {width}", se.props);
            assert!(
                se.props.width() <= baseline_props.width() + 5.0,
                "{width}/{name}: props widened from {:.1} to {:.1} (baseline={baseline_props:?}, now={:?})",
                baseline_props.width(),
                se.props.width(),
                se.props,
            );
        }
    }
}

#[test]
fn a_copy_and_a_symbol_of_another_library_have_no_place_in_the_manual_order() {
    let (ctx, mut app) = app_with_symbols();
    let key = app.session.prj.symbols[0].key.clone();
    app.session.edit(openecraft_core::engine::Origin::Editor, "order", |prj| prj.symbols[0].sort_key = "V".into());
    app.symbol_step(&ctx, Step::Copy { index: 0, key });
    assert!(app.session.prj.symbols.last().unwrap().sort_key.is_empty());
    let mut u = app.session.prj.symbols[0].clone();
    u.name = "Motor".into();
    open_symbol(&mut app.session, 0, u.clone()).unwrap();
    assert_eq!(app.session.prj.symbols[0].sort_key, "V", "another name keeps the place");
    u.library = "Another library".into();
    open_symbol(&mut app.session, 0, u).unwrap();
    assert!(app.session.prj.symbols[0].sort_key.is_empty());
}

#[test]
fn editing_a_built_in_symbol_puts_its_copy_in_the_place_of_all_its_placements() {
    let (ctx, mut app) = app_with_symbols();
    // The first page of the demo is its cover sheet, which takes no symbols.
    let page = app.session.prj.pages.iter().find(|p| p.is_editable()).unwrap().id;
    app.session.edit(openecraft_core::engine::Origin::Editor, "place", |prj| {
        let pg = prj.pages.iter_mut().find(|p| p.id == page).unwrap();
        for id in [901, 902] {
            pg.symbols.push(openecraft_core::model::SymbolInst { id, sym: "heater".into(), pins: vec!["1".into(), "2".into()], ..Default::default() });
        }
    });
    one_step(&mut app, "edit_builtin_symbol", |app| app.symbol_step(&ctx, Step::EditBuiltin { key: "heater".into(), name: "Heater 1 kW".into(), held: Default::default(), outside: None }));
    let key = app.symed.sel.clone().unwrap();
    assert_eq!(app.session.prj.symbols.iter().find(|u| u.key == key).map(|u| (u.name.as_str(), u.based_on.as_str())), Some(("Heater 1 kW", "heater")));
    let pg = app.session.prj.pages.iter().find(|p| p.id == page).unwrap();
    assert!(pg.symbols.iter().filter(|s| [901, 902].contains(&s.id)).all(|s| s.sym == key));
    assert_eq!(symlib::usage(&app.session.prj, "heater"), 0);
    assert_eq!(app.symed.sel.as_deref(), Some(key.as_str()));
    app.undo(1);
    assert_eq!(symlib::usage(&app.session.prj, "heater"), 2);
    assert!(app.session.prj.symbols.iter().all(|u| u.key != key));
}

#[test]
fn a_name_another_symbol_has_is_refused() {
    let (_, mut app) = app_with_symbols();
    let mut other = app.session.prj.symbols[1].clone();
    other.name = "Heater 1 kW".into();
    open_symbol(&mut app.session, 1, other).unwrap();
    app.session.commit(true);
    let before = app.session.prj.clone();
    let mut u = app.session.prj.symbols[0].clone();
    u.name = " Heater 1 kW ".into();
    assert!(open_symbol(&mut app.session, 0, u.clone()).is_err());
    assert_eq!(app.session.prj, before);
    // The name in another library, and a change that keeps the name, are taken.
    u.library = "Other".into();
    open_symbol(&mut app.session, 0, u).unwrap();
    let mut same = app.session.prj.symbols[1].clone();
    same.letter = "E".into();
    open_symbol(&mut app.session, 1, same).unwrap();
}

/// The symbols of [`app_with_symbols`], the first with an input `usb` on which a text and a connection point depend.
fn app_with_inputs() -> (egui::Context, App) {
    use openecraft_core::symlib::{InputKind, SymbolInput};
    let (ctx, mut app) = app_with_symbols();
    let mut prj = openecraft_core::model::Project::clone(&app.session.prj);
    let u = &mut prj.symbols[0];
    u.inputs = vec![
        SymbolInput { name: "usb".into(), default: Some("false".into()), ..Default::default() },
        SymbolInput { name: "outlets".into(), kind: InputKind::Number, default: Some("1".into()), values: ["1", "2", "3"].map(String::from).into() },
        SymbolInput { name: "text".into(), kind: InputKind::Text, ..Default::default() },
    ];
    u.prims.push(Prim::When { when: "usb".into(), draw: Box::new(Prim::Line { a: p(40.0, 40.0), b: p(48.0, 40.0), dashed: Default::default(), color: None, width: 0.0 }) });
    u.pins.push(UserPin { pos: p(40.0, 48.0), label: "D".into(), when: "usb".into(), ..Default::default() });
    let key = u.key.clone();
    app.replace_project(prj, None);
    app.session.commit(true);
    app.symed.show_symbol(Some(key));
    (ctx, app)
}

#[test]
fn a_symbol_with_inputs_is_drawn_without_writing_and_fits_its_panel() {
    use openecraft_core::symlib::Hit;
    for width in [700.0, 1400.0] {
        let (ctx, mut app) = app_with_inputs();
        let (writes, rev) = (app.session.prj.writes(), app.session.history.rev);
        let last = app.session.prj.symbols[0].prims.len() - 1;
        for hit in [None, Some(Hit::Prim(last)), Some(Hit::Pin(app.session.prj.symbols[0].pins.len() - 1))] {
            app.symed.hit = hit;
            for preview in ["true", "false"] {
                app.symed.preview.insert("usb".into(), preview.into());
                for _ in 0..3 {
                    ctx.run_ui(screen(width, 900.0), |ui| pane(&mut app, ui)).drop_without_applying_deltas();
                }
                assert!(app.symed.props.max.x <= width + 0.5, "{width}, {hit:?}: {:?}", app.symed.props);
            }
        }
        assert_eq!((app.session.prj.writes(), app.session.history.rev), (writes, rev));
    }
}

#[test]
fn a_hidden_element_can_still_be_selected_and_copied_with_its_condition() {
    use openecraft_core::symlib::Hit;
    let (_, mut app) = app_with_inputs();
    let mut u = app.session.prj.symbols[0].clone();
    let last = u.prims.len() - 1;
    assert_eq!(symlib::hit(&u, p(44.0, 40.0), 0.5), Some(Hit::Prim(last)));
    app.symed.group = vec![Hit::Prim(last), Hit::Pin(u.pins.len() - 1)];
    duplicate_selection(&mut app.symed, &mut u);
    assert!(matches!(u.prims.last(), Some(Prim::When { when, .. }) if when == "usb"), "{:?}", u.prims.last());
    assert_eq!(u.pins.last().unwrap().when, "usb");
    let text = clip_text(app.symed.clip.as_ref().unwrap());
    assert_eq!(clip_from_text(&text).unwrap().pins[0].when, "usb");
}

#[test]
fn conditions_and_inputs_are_one_undo_step_each_and_refused_with_a_reason() {
    use openecraft_core::symbol_inputs::Definition;
    let (ctx, mut app) = app_with_inputs();
    let key = app.session.prj.symbols[0].key.clone();
    let change = |pin: &str| Definition { pins: [(0, pin.to_string())].into(), ..Default::default() };
    one_step(&mut app, "define_symbol_inputs", |app| app.symbol_step(&ctx, Step::Inputs { key: key.clone(), change: change("outlets >= 2") }));
    assert_eq!(app.session.prj.symbols[0].pins[0].when, "outlets >= 2");
    let (before, told) = (app.session.prj.clone(), app.messages.len());
    app.symbol_step(&ctx, Step::Inputs { key, change: change("nothing_of_the_kind") });
    assert_eq!((app.session.prj.clone(), app.messages.len()), (before, told + 1));
}

#[test]
fn a_condition_is_taken_when_its_field_is_left() {
    use openecraft_panes::app::symbol_inputs_ui::typed;
    let ctx = egui::Context::default();
    let id = egui::Id::unique("condition");
    let mut taken = Vec::new();
    ctx.memory_mut(|m| m.request_focus(id.with("field")));
    let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    for events in [vec![], vec![egui::Event::Text("us".into())], vec![egui::Event::Text("b".into())], vec![key(egui::Key::Enter)], vec![]] {
        let input = egui::RawInput { events, ..screen(400.0, 300.0) };
        ctx.run_ui(input, |ui| taken.push(typed(ui, id, "", 100.0, ""))).drop_without_applying_deltas();
    }
    assert_eq!(taken.into_iter().flatten().collect::<Vec<_>>(), ["usb"]);
}

#[test]
fn a_dxf_drawing_is_a_new_symbol_or_appended_in_one_step_and_refused_without_a_change() {
    let (ctx, mut app) = app_with_inputs();
    let mut prj = openecraft_core::model::Project::clone(&app.session.prj);
    (prj.symbols[0].number, prj.symbols[0].sort_key) = ("100".into(), "5".into());
    app.replace_project(prj, None);
    app.session.commit(true);
    let shown = app.session.prj.symbols[0].clone();
    let dxf = openecraft_core::dxf::symbol_dxf(&shown);
    app.symed.show_symbol(None);
    one_step(&mut app, "import_dxf_symbol", |app| app.import_dxf_symbol(&ctx, "file", &dxf, |_| None));
    let new = app.session.prj.symbols.last().unwrap().clone();
    assert_eq!(app.symed.sel.as_ref(), Some(&new.key));
    assert_eq!((&new.inputs, new.pins.len(), new.prims.len()), (&shown.inputs, shown.pins.len(), shown.prims.len()));
    assert!(new.name != shown.name && new.number.is_empty() && new.sort_key.is_empty(), "beside the exported symbol");
    // With a symbol open that has objects, the pane asks first.
    let rev = app.session.history.rev;
    app.import_dxf_symbol(&ctx, "file", &dxf, |_| None);
    assert_eq!(app.session.history.rev, rev);
    assert!(!app.symed.drawing_ask.as_ref().expect("asked").parts.scalable(), "connection points stay on their grid");
    one_step(&mut app, "import_dxf_symbol_append", |app| answer(app, &ctx, false));
    assert_eq!(app.session.prj.symbols.last().unwrap().pins.len(), 2 * shown.pins.len());
    let (before, rev) = (app.session.prj.clone(), app.session.history.rev);
    app.import_dxf_symbol(&ctx, "file", "no drawing", |_| None);
    assert!(app.symed.drawing_ask.is_none());
    assert_eq!((app.session.prj.clone(), app.session.history.rev), (before, rev));
}

#[test]
fn a_plain_drawing_is_imported_at_the_scale_chosen_from_dxf_dwg_and_svg() {
    let dxf = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n100\n21\n50\n0\nENDSEC\n0\nEOF\n";
    let dwg = openecraft_dwg::dwg::from_dxf(dxf).unwrap();
    let size = |app: &App| {
        let u = app.session.prj.symbols.last().unwrap();
        openecraft_core::dxf_geometry::SymbolParts::of(u.prims.clone()).size()
    };
    for (file, bytes) in [("part.dxf", dxf.as_bytes()), ("part.dwg", &dwg)] {
        let (ctx, mut app) = app_with_symbols();
        app.symed.show_symbol(None);
        app.import_drawing_symbol(&ctx, file, bytes);
        let ask = app.symed.drawing_ask.as_mut().expect("asks for the size");
        assert!(ask.open.is_none() && (ask.size.x - 100.0).abs() < 0.01, "{file}: {:?}", ask.size);
        ask.scale = 0.2;
        // The dialog draws.
        frame(&mut app, &ctx);
        one_step(&mut app, "import_dxf_symbol", |app| answer(app, &ctx, true));
        assert!(size(&app).dist(p(20.0, 10.0)) < 0.01, "{file}: {:?}", size(&app));
        assert_eq!(app.session.prj.symbols.last().unwrap().name, "part");
    }
    // An SVG drawing, and into the open symbol.
    let (ctx, mut app) = app_with_symbols();
    let key = app.session.prj.symbols[0].key.clone();
    let before = app.session.prj.symbols[0].prims.len();
    app.symed.show_symbol(Some(key));
    app.symbol_image_loaded(&ctx, "board.svg", BOARD.as_bytes());
    let ask = app.symed.drawing_ask.as_mut().unwrap();
    assert!(ask.size.dist(p(40.0, 20.0)) < 1e-3 && !ask.picture, "its own size, with a scale: {:?}", ask.size);
    ask.scale = 0.5;
    one_step(&mut app, "import_dxf_symbol_append", |app| answer(app, &ctx, false));
    let added = openecraft_core::dxf_geometry::SymbolParts::of(app.session.prj.symbols[0].prims[before..].to_vec());
    assert!(added.size().dist(p(20.0, 10.0)) < 0.01, "{:?}", added.size());
    // Another size is not made 40 mm wide.
    app.symbol_image_loaded(&ctx, "small.svg", BOARD.replace("40mm", "12mm").replace("20mm", "6mm").as_bytes());
    let size = app.symed.drawing_ask.as_ref().unwrap().size;
    assert!(size.dist(p(12.0, 6.0)) < 1e-3, "{size:?}");
}

#[test]
fn the_pane_runs_its_clicks_without_the_app_and_gives_back_the_rest() {
    use super::super::test_steps::{click, one_step, project};
    use crate::io::Purpose;
    let ctx = egui::Context::default();
    let mut session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    let mut se = SymbolEditor::default();
    let out = one_step(&mut session, "new_user_symbol", |s| click(&ctx, tr("New"), |ui| symbol_editor_pane(s, &mut se, &mut Default::default(), &[], ui)));
    assert!(out.told.is_empty() && out.open.is_none() && out.place.is_none());
    let key = session.prj.symbols.last().unwrap().key.clone();
    assert_eq!(se.sel.as_ref(), Some(&key));
    let (before, rev) = (project(&session), session.history.rev);
    let out = click(&ctx, tr("Place in schematic"), |ui| symbol_editor_pane(&mut session, &mut se, &mut Default::default(), &[], ui));
    assert_eq!(out.place, Some(key.clone()));
    for (entry, purpose) in [(tr("Symbol library file…"), Purpose::Symbols), (tr("Drawing or image (DXF, DWG, SVG, PNG, JPEG)…"), Purpose::SymbolImage)] {
        let out = click(&ctx, tr("Import…"), |ui| symbol_editor_pane(&mut session, &mut se, &mut Default::default(), &[], ui));
        assert_eq!(out.open, None, "a menu");
        let out = click(&ctx, entry, |ui| symbol_editor_pane(&mut session, &mut se, &mut Default::default(), &[], ui));
        assert_eq!(out.open, Some(purpose));
    }
    assert_eq!((project(&session), session.history.rev), (before, rev), "the window places and imports");
    one_step(&mut session, "remove_user_symbol", |s| click(&ctx, tr("Delete"), |ui| symbol_editor_pane(s, &mut se, &mut Default::default(), &[], ui)));
    assert!(session.prj.symbols.iter().all(|u| u.key != key));
}

#[test]
fn the_dxf_of_a_symbol_holds_its_pictures_as_chosen() {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x03\0\0\0\x07".to_vec();
    bytes.resize(600, 9);
    let data = openecraft_core::document::Document::new("", &bytes).data;
    let corners = [p(1.0, 1.0), p(7.0, 1.0), p(7.0, 5.0), p(1.0, 5.0)];
    let u = symlib::UserSymbol { key: "png".into(), name: "Png".into(), prims: vec![symbols::Prim::Image { name: "logo.png".into(), data, corners }], ..Default::default() };
    for (inside, images) in [(false, 1), (true, 0)] {
        let set = super::symbol_dxf_files(&u, DrawingExport { pictures_inside: inside, ..Default::default() }, "part", &|_, _| false).unwrap();
        let dxf = String::from_utf8(set.content).unwrap();
        // The objects only: the classes of the drawing name IMAGE too.
        let objects = openecraft_core::dxf_geometry::pairs(&dxf).unwrap().iter().filter(|(code, value)| *code == 0 && value == "IMAGE").count();
        assert_eq!((objects, set.beside.len()), (images, images), "inside: {inside}");
        // Either way the drawing alone gives the picture back.
        assert_eq!(openecraft_core::dxf_geometry::symbol_parts(&dxf).unwrap().prims, u.prims, "inside: {inside}");
    }
    // The dialog draws and waits for the answer.
    let (ctx, mut app) = app_with_symbols();
    app.symed.export_ask = Some("png".into());
    frame(&mut app, &ctx);
    assert!(app.symed.export_ask.is_some());
}

#[test]
fn an_item_number_typed_for_a_symbol_is_one_step_and_a_wrong_one_is_refused() {
    let (ctx, mut app) = app_with_symbols();
    let (key, points) = (app.session.prj.symbols[0].key.clone(), app.session.prj.symbols[0].pins.len());
    app.symed.show_symbol(Some(key.clone()));
    let asked = |number: &str| SymbolsOut { number: Some((key.clone(), number.into())), ..Default::default() };
    let number = format!("1.10.20.10.{points}.0.1.A");
    one_step(&mut app, "set_item_number", |app| app.symbols_asked(&ctx, asked(&number)));
    assert_eq!(app.session.prj.symbols[0].number, number);
    let (before, told) = (app.session.prj.clone(), app.messages.len());
    app.symbols_asked(&ctx, asked("1.10"));
    assert_eq!((app.session.prj.clone(), app.messages.len()), (before, told + 1), "it does not fit the scheme");
    one_step(&mut app, "set_item_number", |app| app.symbols_asked(&ctx, asked("")));
    assert!(app.session.prj.symbols[0].number.is_empty());
}
