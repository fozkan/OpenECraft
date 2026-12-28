use super::*;
use openecraft_core::structure::Dt;
use openecraft_core::structure::notation::Notation;
// uses of the module

#[test]
fn device_tag_field_applies_a_complete_tag_once() {
    let here = Dt { function: "A1".into(), ..Default::default() };
    // Typed relative to the page: the page structure completes it.
    assert_eq!(tag_edit("-K2", "=A1-K1", &here, false), TagEdit::Move("=A1-K2".into()));
    assert_eq!(tag_edit(" -K2 ", "=A1-K1", &here, false), TagEdit::Move("=A1-K2".into()));
    // The same device, Esc and an empty field change nothing.
    assert_eq!(tag_edit("-K1", "=A1-K1", &here, false), TagEdit::Keep);
    assert_eq!(tag_edit("-K2", "=A1-K1", &here, true), TagEdit::Keep);
    assert_eq!(tag_edit("", "=A1-K1", &here, false), TagEdit::Keep);
    assert_eq!(tag_edit("  ", "", &here, false), TagEdit::Keep);
    // Another structure typed in full is kept.
    assert_eq!(tag_edit("=B2-K1", "=A1-K1", &here, false), TagEdit::Move("=B2-K1".into()));
}

#[test]
fn device_tag_note_warns_of_an_empty_tag() {
    let here = Dt::default();
    let idx = Index::default();
    let n = Notation::default();
    assert!(tag_note_of(&n, "", "-K1", &here, &idx).is_some_and(|(_, error)| error));
    assert!(tag_note_of(&n, "-K1", "-K1", &here, &idx).is_none());
    assert!(tag_note_of(&n, "-K9", "-K1", &here, &idx).is_some_and(|(_, error)| !error));
}

#[test]
fn device_tag_note_reads_and_shows_the_project_notation() {
    let here = Dt { function: "A1".into(), ..Default::default() };
    let mut n = Notation::default();
    n.set(openecraft_core::structure::Aspect::Function, Some("!"), None);
    // The stored tag in the notation of the project is the same device.
    assert!(tag_note_of(&n, "!A1-K1", "=A1-K1", &here, &Index::default()).is_none());
    let (note, _) = tag_note_of(&n, "!B2-K1", "=A1-K1", &here, &Index::default()).unwrap();
    assert!(note.contains("!B2-K1"), "{note}");
}

/// A stored tag holding a sign of the notation (an import) reads back as another tag:
/// leaving the field without typing keeps it.
#[test]
fn the_device_tag_as_shown_keeps_a_tag_holding_a_sign_of_the_notation() {
    let here = Dt::default();
    let mut n = Notation::default();
    n.set(openecraft_core::structure::Aspect::Location, Some("@"), None);
    assert_eq!(n.read(&n.show("-K@1")), "-K+1");
    assert_eq!(typed_tag_edit(&n, "-K@1", "-K@1", &here, false), TagEdit::Keep);
    assert!(tag_note_of(&n, "-K@1", "-K@1", &here, &Index::default()).is_none());
    // Typed in the notation, it is read back.
    assert_eq!(typed_tag_edit(&n, "@CAB1-K2", "-K@1", &here, false), TagEdit::Move("+CAB1-K2".into()));
}

#[test]
fn connection_point_fields_fit_their_designations() {
    // One connection point (a device connection point): as wide as the other fields,
    // wider for a longer designation (padding 6: 12 points of frame, 2 for the cursor).
    assert_eq!(pin_column_widths(&[40.0], 6.0, 60.0), [120.0]);
    assert_eq!(pin_column_widths(&[150.0], 6.0, 60.0), [164.0]);
    // Several: short pins keep the narrow fields of the rows of four, longer ones
    // grow with their text up to a quarter of the row, never below two characters.
    assert_eq!(pin_column_widths(&[12.0, 45.0, 300.0], 6.0, 100.0), [32.0, 59.0, 100.0]);
    assert_eq!(pin_column_widths(&[45.0, 8.0], 6.0, 20.0), [32.0, 32.0]);
    // A larger padding (tablet mode) widens the fields by its frame.
    assert_eq!(pin_column_widths(&[45.0, 8.0], 12.0, 100.0), [71.0, 44.0]);
}

#[test]
fn connection_point_fields_line_up_in_columns() {
    // `1, 2, X2:15, 4 / 5, X4.24V, 7, 8`: one width per column, the widest of it.
    let widths = pin_column_widths(&[8.0, 8.0, 40.0, 8.0, 8.0, 50.0, 8.0, 8.0, 30.0], 6.0, 100.0);
    assert_eq!(widths, [44.0, 64.0, 54.0, 32.0]);
}

#[test]
fn a_long_designation_gets_a_field_wide_enough() {
    // `X4.24V` in the editor's body font is wider than the old fixed 32 points; its
    // text area (the field less the frame of the button padding on both sides) holds
    // it with the editor's spacing and with the larger one of tablet mode.
    let ctx = egui::Context::default();
    openecraft_shell::style::apply(&ctx);
    for tablet in [false, true] {
        openecraft_shell::style::density(&ctx, if tablet { openecraft_shell::style::Density::Touch } else { openecraft_shell::style::Density::Compact });
        let (mut width, mut padding) = (0.0, 0.0);
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            width = ui.painter().layout_no_wrap("X4.24V".into(), font, egui::Color32::WHITE).size().x;
            padding = ui.spacing().button_padding.x;
        })
        .drop_without_applying_deltas();
        assert!(width > 20.0, "{width}");
        let fields = pin_column_widths(&[8.0, width], padding, 200.0);
        assert!(fields[1] - 2.0 * padding > width, "{tablet}: {fields:?} {width}");
        assert!(pin_column_widths(&[width], padding, 200.0)[0] >= 120.0);
    }
}

fn app() -> (App, egui::Context) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    app.set_workspace(crate::workspaces::Workspace::Schematic);
    (app, ctx)
}

/// One frame of the pane for the selection of the app.
fn draw(app: &mut App, ctx: &egui::Context) {
    // The pointer moves over the pane: a frame with input, as the user makes them.
    let events = vec![egui::Event::PointerMoved(egui::pos2(100., 100.))];
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500., 900.))), events, ..Default::default() }, |ui| {
        let idx = std::mem::take(&mut app.session.index);
        let out = egui::ScrollArea::vertical().show(ui, |ui| properties_pane(app.properties_state(), &idx, ui)).inner;
        app.properties_asked(ui.ctx(), out);
        app.session.index = idx;
    })
    .drop_without_applying_deltas();
}

/// The ids selected: the first symbol with the tag, the wires of the cable, ...
fn select(app: &mut App, ids: &[u64]) {
    app.editor.selection = ids.iter().copied().collect();
}

#[test]
fn showing_the_pane_writes_nothing() {
    let (mut app, ctx) = app();
    let prj = &app.session.prj;
    let page = prj.pages.iter().position(|pg| pg.symbols.iter().any(|s| s.tag == "-K1") && pg.wires.iter().any(|w| w.cable == "-W1")).unwrap_or(1);
    let symbols: Vec<u64> = prj.pages[page].symbols.iter().filter(|s| !s.tag.is_empty()).map(|s| s.id).collect();
    let wires: Vec<u64> = prj.pages[page].wires.iter().map(|w| w.id).collect();
    let cabled: Vec<u64> = prj.pages[page].wires.iter().filter(|w| !w.cable.is_empty()).map(|w| w.id).collect();
    let before = Project::clone(&app.session.prj);
    app.session.page = page;
    let mut selections: Vec<Vec<u64>> = vec![Vec::new(), cabled.clone(), wires.iter().copied().take(3).collect(), symbols.iter().copied().take(2).collect()];
    selections.extend(symbols.iter().map(|&id| vec![id]));
    selections.extend(wires.iter().take(8).map(|&id| vec![id]));
    for selection in selections {
        select(&mut app, &selection);
        for tab in [PropTab::Device, PropTab::Display, PropTab::Parts, PropTab::Properties, PropTab::Connections] {
            app.props_tab = tab;
            // Twice: the second frame sees what the first one left behind.
            draw(&mut app, &ctx);
            draw(&mut app, &ctx);
            assert!(!app.session.has_open_ops(), "{selection:?} {tab:?}");
        }
    }
    assert_eq!(Project::clone(&app.session.prj), before);
    assert!(!app.session.can_undo());
}

#[test]
fn showing_the_pane_writes_nothing_in_a_project_with_numbers_that_are_not_numbers() {
    let (mut app, ctx) = app();
    let mut prj = Project::clone(&app.session.prj);
    let page = 1;
    prj.pages[page].symbols[0].pos = openecraft_core::geom::p(f32::NAN, 0.0);
    let (wire, symbol) = (prj.pages[page].wires[0].id, prj.pages[page].symbols.iter().find(|s| !s.tag.is_empty()).unwrap().id);
    prj.pages[page].wires[0].core_offset = Some(openecraft_core::geom::p(f32::NAN, 1.0));
    app.session = crate::session::Session::new(prj, None);
    app.session.page = page;
    for id in [wire, symbol] {
        select(&mut app, &[id]);
        for tab in [PropTab::Device, PropTab::Properties] {
            app.props_tab = tab;
            draw(&mut app, &ctx);
            draw(&mut app, &ctx);
            assert!(!app.session.has_open_ops(), "{id} {tab:?}");
        }
    }
    assert!(!app.session.can_undo());
}

#[test]
fn the_pane_with_the_devices_and_properties_plugins_off_writes_nothing_and_draws() {
    let (mut app, ctx) = app();
    app.plugins.set_enabled("devices", false);
    app.plugins.set_enabled("properties", false);
    let prj = &app.session.prj;
    let (page, id) = prj.pages.iter().enumerate().find_map(|(i, pg)| pg.symbols.iter().find(|s| s.tag == "-K1").map(|s| (i, s.id))).unwrap();
    let before = Project::clone(prj);
    app.session.page = page;
    select(&mut app, &[id]);
    for tab in [PropTab::Device, PropTab::Properties] {
        app.props_tab = tab;
        draw(&mut app, &ctx);
        draw(&mut app, &ctx);
    }
    assert!(!app.session.has_open_ops() && !app.session.can_undo());
    assert_eq!(Project::clone(&app.session.prj), before);
}
/// The middles of the texts `text` in a frame of the pane with `events`.
fn frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>, text: &str) -> Vec<egui::Pos2> {
    fn find(shape: &egui::Shape, text: &str, at: &mut Vec<egui::Pos2>) {
        match shape {
            egui::Shape::Text(t) if t.galley.text() == text => at.push(t.pos + t.galley.rect.center().to_vec2()),
            egui::Shape::Vec(v) => v.iter().for_each(|s| find(s, text, at)),
            _ => {}
        }
    }
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600., 1600.))), events, ..Default::default() };
    let mut full = ctx.clone().run_ui(input, |ui| {
        let idx = std::mem::take(&mut app.session.index);
        let out = properties_pane(app.properties_state(), &idx, ui);
        app.session.index = idx;
        app.properties_asked(ui.ctx(), out);
    });
    let mut at = Vec::new();
    full.shapes.iter().for_each(|c| find(&c.shape, text, &mut at));
    full.textures_delta.clear();
    at
}

/// Clicks the first text `text` of the pane, or in an open list the last one: the list is drawn above the pane.
fn click(app: &mut App, ctx: &egui::Context, text: &str, list: bool) {
    for _ in 0..3 {
        frame(app, ctx, Vec::new(), text);
    }
    let found = frame(app, ctx, Vec::new(), text);
    let pos = *if list { found.last() } else { found.first() }.unwrap_or_else(|| panic!("{text} is not in the pane"));
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(app, ctx, vec![egui::Event::PointerMoved(pos), button(true)], text);
    frame(app, ctx, vec![button(false)], text);
    frame(app, ctx, Vec::new(), text);
}

/// The first part of what is asked of roadmap 2.49: another value in Properties, with tag and wires kept.
#[test]
fn a_placed_single_outlet_becomes_a_triple_one_with_usb() {
    use openecraft_core::geom::p;
    use openecraft_core::macro_boxes;
    use openecraft_core::model::{SymbolInst, Wire};
    let mut prj = openecraft_core::sample::demo_project();
    let mut m: openecraft_core::macros::Macro = serde_json::from_value(serde_json::json!({
        "name": "Socket outlet",
        "clip": {
            "symbols": [{"id": 1, "sym": "user:tap", "tag": "-X90", "pos": {"x": 10, "y": 10}, "pins": ["1", "2"]}],
            "symbol_defs": [{
                "key": "user:tap", "name": "Tap", "letter": "X", "func": {"Main": {"mirror": false}},
                "inputs": [{"name": "outlets", "kind": "number", "default": "1"}, {"name": "usb", "kind": "bool", "default": "false"}],
                "pins": [{"label": "1", "pos": {"x": 0, "y": 0}}, {"label": "2", "pos": {"x": 10, "y": 0}, "when": "usb"}]
            }],
            "parts": [{"number": "SO-1"}, {"number": "SO-3U"}]
        },
        "parameters": [{"name": "outlets", "kind": "number", "default": "1", "values": ["1", "2", "3", "4"]}, {"name": "usb", "kind": "bool", "default": "false"}],
        "combinations": [{"values": {"outlets": "1", "usb": "false"}, "part": "SO-1"}, {"values": {"outlets": "3", "usb": "true"}, "part": "SO-3U"}]
    }))
    .unwrap();
    openecraft_core::macro_class::MacroClassExt::name_children(&mut m);
    // Both values were given: one of them alone has no combination with the other as it is.
    let given = [("outlets".to_string(), "1".to_string()), ("usb".to_string(), "false".to_string())].into();
    macro_boxes::place(&mut prj, 1, &m, &given, p(40.0, 250.0)).unwrap();
    let s = prj.pages[1].symbols.last().unwrap().clone();
    assert_eq!(s.sym, "user:tap?outlets=1&usb=false");
    let ids = (prj.new_id(), prj.new_id(), prj.new_id());
    prj.pages[1].wires.push(Wire { id: ids.0, a: s.pos, b: s.pos + p(0.0, 20.0), ..Default::default() });
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.session = crate::session::Session::new(prj, None);
    app.session.page = 1;
    select(&mut app, &[s.id]);
    for _ in 0..3 {
        // The outlets that have no combination are not offered, and what is shown is not written.
        assert_eq!(frame(&mut app, &ctx, Vec::new(), "2"), []);
    }
    assert!(!app.session.can_undo());
    let before = Project::clone(&app.session.prj);
    let rev = app.session.history.rev;

    click(&mut app, &ctx, "1", false);
    assert_eq!((frame(&mut app, &ctx, Vec::new(), "2").len(), frame(&mut app, &ctx, Vec::new(), "4").len()), (0, 0));
    click(&mut app, &ctx, "3", true);

    let now = app.session.prj.pages[1].symbols.iter().find(|x| x.id == s.id).unwrap().clone();
    assert_eq!((now.sym.as_str(), &now.tag), ("user:tap?outlets=3&usb=true", &s.tag));
    assert_eq!(app.session.prj.devices[&s.tag].parts[0].number, "SO-3U");
    assert_eq!(app.session.prj.pages[1].wires, before.pages[1].wires);
    assert_eq!(app.session.history.rev, rev + 1, "one step");
    assert_eq!(app.editor.selection, [s.id].into());
    assert_eq!(frame(&mut app, &ctx, Vec::new(), "SO-3U").len(), 1);
    app.session.undo();
    assert_eq!(Project::clone(&app.session.prj), before);
    app.session.redo();

    // The way back is refused while a wire ends at the point that would go.
    let mut prj = Project::clone(&app.session.prj);
    let at = s.pos + p(10.0, 0.0);
    prj.pages[1].symbols.push(SymbolInst { id: ids.1, sym: "lamp".into(), tag: "-P90".into(), pos: at + p(0.0, 40.0), pins: vec!["1".into(), "2".into()], ..Default::default() });
    prj.pages[1].wires.push(Wire { id: ids.2, a: at, b: at + p(0.0, 20.0), ..Default::default() });
    app.session = crate::session::Session::new(prj, None);
    app.session.page = 1;
    let (before, told) = (Project::clone(&app.session.prj), app.messages.len());
    click(&mut app, &ctx, "3", false);
    click(&mut app, &ctx, "1", true);
    assert!(Project::clone(&app.session.prj) == before, "refused: nothing changes");
    assert_eq!(app.messages.len(), told + 1);
    assert!(app.messages.last().unwrap().text.contains(&format!("{}:2", s.tag)), "{}", app.messages.last().unwrap().text);
}
