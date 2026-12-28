use super::*;
use super::super::test_steps::{no_step, one_step_of_any_name, project};
use crate::session::Session;
use openecraft_core::macros::{self, Macro};
use openecraft_core::parts::Part;
use openecraft_core::properties::{AcceptProperties, PropDef};
use openecraft_core::symlib::ema;
// uses of the module

fn list_frame(ctx: &egui::Context, offset: f32, count: usize) -> (Vec<(usize, egui::Id, f32)>, f32) {
    let mut rows = Vec::new();
    let mut content_height = 0.0;
    let mut output = ctx.run_ui(egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(320.0, 240.0))),
        ..Default::default()
    }, |ui| {
        rows.clear();
        ui.spacing_mut().item_spacing.y = 3.0;
        let output = egui::ScrollArea::vertical().vertical_scroll_offset(offset).show(ui, |ui| {
            visible_rows(ui, 26.0, count, |ui, index| {
                let response = ui.button(index.to_string());
                rows.push((index, response.id, response.rect.top()));
            });
        });
        content_height = output.content_size.y;
    });
    output.textures_delta.clear();
    (rows, content_height)
}

#[test]
fn long_lists_create_only_visible_widgets_and_keep_the_full_scroll_range() {
    let ctx = egui::Context::default();
    let (top, height) = list_frame(&ctx, 0.0, 50_000);
    assert!(!top.is_empty() && top.len() < 12, "{} widgets", top.len());
    assert_eq!(top[0].0, 0);
    assert!(height > 1_000_000.0);
    let (middle, _) = list_frame(&ctx, 100_000.0, 50_000);
    assert!(!middle.is_empty() && middle.len() < 12);
    assert!(middle[0].0 > 3_000);
    let (last, _) = list_frame(&ctx, height, 50_000);
    assert_eq!(last.last().unwrap().0, 49_999);
    assert!(last.len() < 12);
    assert!(list_frame(&ctx, 0.0, 0).0.is_empty());
}

#[test]
fn scrolling_preserves_widget_identity_and_row_pitch() {
    let ctx = egui::Context::default();
    let (before, _) = list_frame(&ctx, 0.0, 100);
    let (after, _) = list_frame(&ctx, 29.0, 100);
    let common = before.iter().find(|a| after.iter().any(|b| b.0 == a.0)).unwrap();
    let shifted = after.iter().find(|row| row.0 == common.0).unwrap();
    assert_eq!(common.1, shifted.1, "scrolling must not transfer focus to another entry");
    assert!((common.2 - shifted.2 - 29.0).abs() < 0.1);
    for pair in after.windows(2) {
        assert!((pair[1].2 - pair[0].2 - 29.0).abs() < 0.1);
    }
}

fn session() -> Session {
    Session::new(openecraft_core::sample::demo_project(), None)
}

fn session_with(setting: AcceptProperties) -> Session {
    let mut prj = openecraft_core::sample::demo_project();
    prj.accept_properties_from_macros = setting;
    Session::new(prj, None)
}

fn page_macro(session: &Session) -> Macro {
    let mut m = macros::from_page(&session.prj.pages[2], "Control circuit");
    m.category = "Tests".into();
    m
}

fn window_macro(session: &Session) -> Macro {
    let page = &session.prj.pages[1];
    let sel = page.symbols.iter().filter(|s| s.tag == "-K1").map(|s| s.id).collect();
    macros::from_selection(page, &sel, "Contactor")
}

/// A macro that brings a property definition the demo project does not have.
fn with_definition(mut m: Macro) -> Macro {
    m.properties.push(PropDef { key: "user.colour_code".into(), name: "Colour code".into(), ..Default::default() });
    m
}

fn definitions(session: &Session) -> usize {
    session.prj.property_db.properties.iter().filter(|d| d.key == "user.colour_code").count()
}

/// A part with one representation whose symbol the project does not have.
fn card() -> (Part, Vec<ema::Variant>) {
    let source = r#"<EplanPxfRoot Name="Card" Type="WindowMacro"><MacroVariant MacroFuncType="1" VariantId="0" ReferencePoint="0/0/0">
        <ESymLib ID="0" Name="SPECIAL"/><O4><O26>
        <O17 A1261="0" A1262="13" A1263="0" A1381="300" A1382="3" A1383="7" A185="GND"><S61x183 A1061="1"/><S40x1201 A762="8/0"/></O17>
        <O17 A1261="0" A1262="13" A1263="0" A1381="300" A1382="1" A1383="2" A185="1"><S61x183 A1061="1"/><P11 P20405="BOOL" P20407="Channel 1"/></O17>
        </O26></O4></MacroVariant></EplanPxfRoot>"#;
    let variants = ema::decode(source).unwrap();
    let part = Part { number: "Card".into(), eplan_variants: variants.iter().map(|v| serde_json::json!(v).into()).collect(), ..Default::default() };
    (part, ema::decode(source).unwrap())
}

#[test]
fn drawing_the_pane_writes_nothing() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let s = session();
    let (m, w) = (page_macro(&s), with_definition(window_macro(&s)));
    app.macro_lib.macros.extend([m, w]);
    let mut prj = project(&s);
    prj.parts.push(card().0);
    app.replace_project(prj, None);
    app.insert_center.variant_part = Some("Card".into());
    let (before, rev) = (project(&app.session), app.session.history.rev);
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600., 900.))), ..Default::default() }, |ui| app.pane_content(ui, Pane::Library, &Index::default())).drop_without_applying_deltas();
        app.session.commit(true);
    }
    assert_eq!(app.session.history.rev, rev);
    assert_eq!(project(&app.session), before);
}

#[test]
fn a_page_macro_is_one_step_and_a_new_page() {
    let mut s = session();
    let (m, pages) = (page_macro(&s), s.prj.pages.len());
    let done = one_step_of_any_name(&mut s, |s| insert_center_step(s, Step::Macro(1, m, BTreeMap::new()))).unwrap();
    assert!(matches!(done, Done::Page(2)));
    assert_eq!(s.prj.pages.len(), pages + 1);
}

#[test]
fn a_macro_takes_its_definitions_over_as_the_project_says() {
    let m = with_definition(window_macro(&session()));
    let run = |s: &mut Session| insert_center_step(s, Step::Macro(1, m.clone(), BTreeMap::new()));
    let mut s = session_with(AcceptProperties::Never);
    assert!(matches!(no_step(&mut s, run), Ok(Done::Window)));
    assert_eq!(definitions(&s), 0);
    let mut s = session_with(AcceptProperties::Ask);
    let Ok(Done::Missing(missing)) = no_step(&mut s, run) else { panic!("asks first") };
    assert_eq!(missing.len(), 1);
    assert_eq!(definitions(&s), 0);
    let mut s = session_with(AcceptProperties::Always);
    assert!(matches!(one_step_of_any_name(&mut s, run), Ok(Done::Window)));
    assert_eq!(definitions(&s), 1);
    // A page macro with definitions: the definitions and the page are one step.
    let mut s = session_with(AcceptProperties::Always);
    let m = with_definition(page_macro(&s));
    let done = one_step_of_any_name(&mut s, |s| insert_center_step(s, Step::Macro(0, m, BTreeMap::new()))).unwrap();
    assert!(matches!(done, Done::Page(1)));
    assert_eq!(definitions(&s), 1);
}

#[test]
fn a_page_macro_after_the_question_is_one_step_and_a_window_macro_is_refused() {
    let mut s = session();
    let m = page_macro(&s);
    let values = BTreeMap::from([("NAME".to_string(), "pump".to_string())]);
    let done = one_step_of_any_name(&mut s, |s| insert_center_step(s, Step::InsertPage(0, m, values, false))).unwrap();
    assert!(matches!(done, Done::Page(1)));
    let window = window_macro(&s);
    let error = no_step(&mut s, |s| insert_center_step(s, Step::InsertPage(0, window.clone(), BTreeMap::new(), true)));
    assert_eq!(error.err(), Some(tr_fmt!("The macro {} does not hold a whole page", "Contactor")));
}

#[test]
fn the_symbols_of_a_part_come_in_as_one_step_and_only_once() {
    let mut s = session();
    let (part, variants) = card();
    let key = variants[0].symbol.key.clone();
    assert!(s.prj.symbol(&key).is_none());
    one_step_of_any_name(&mut s, |s| insert_center_step(s, Step::Install(variants))).unwrap();
    assert!(s.prj.symbol(&key).is_some());
    let (_, again) = card();
    no_step(&mut s, |s| insert_center_step(s, Step::Install(again))).unwrap();

    let mut s = session();
    let Ok(Done::Symbol(Some((symbol, pins)))) = one_step_of_any_name(&mut s, |s| insert_center_step(s, Step::PartSymbol(Box::new(part.clone()), None))) else { panic!("the symbol of the part") };
    assert_eq!(symbol, key);
    assert_eq!(pins, ["GND", "1"]);
    let Ok(Done::Symbol(Some((again, _)))) = no_step(&mut s, |s| insert_center_step(s, Step::PartSymbol(Box::new(part), None))) else { panic!("the symbol is there") };
    assert_eq!(again, key);
    let none = no_step(&mut s, |s| insert_center_step(s, Step::PartSymbol(Box::default(), None)));
    assert!(matches!(none, Ok(Done::Symbol(None))));
}

#[test]
fn taking_the_definitions_over_after_the_question_is_one_step_with_the_page() {
    // The default setting asks, the click changes nothing; the answer yes is one step with the page.
    let mut s = session_with(AcceptProperties::Ask);
    let m = with_definition(page_macro(&s));
    assert!(matches!(no_step(&mut s, |s| insert_center_step(s, Step::Macro(0, m.clone(), BTreeMap::new()))), Ok(Done::Missing(_))));
    let done = one_step_of_any_name(&mut s, |s| insert_center_step(s, Step::InsertPage(0, m.clone(), BTreeMap::new(), true))).unwrap();
    assert!(matches!(done, Done::Page(1)));
    assert_eq!(definitions(&s), 1);
    // The answer no leaves them out.
    let mut s = session_with(AcceptProperties::Ask);
    one_step_of_any_name(&mut s, |s| insert_center_step(s, Step::InsertPage(0, m, BTreeMap::new(), false))).unwrap();
    assert_eq!(definitions(&s), 0);
    // A window macro: the definitions alone are one step.
    let mut s = session_with(AcceptProperties::Ask);
    let w = with_definition(window_macro(&s));
    one_step_of_any_name(&mut s, |s| insert_center_step(s, Step::TakeProperties(w))).unwrap();
    assert_eq!(definitions(&s), 1);
}

#[test]
fn a_part_whose_symbol_the_project_has_needs_no_step() {
    let (part, variants) = card();
    let mut s = session();
    assert_eq!(ema::part_symbol_ready(&s.prj, &part, None), ema::Ready::NeedsInstall);
    assert_eq!(ema::part_symbol_ready(&s.prj, &Part::default(), None), ema::Ready::Symbol(None));
    let Ok(Done::Symbol(Some(found))) = one_step_of_any_name(&mut s, |s| insert_center_step(s, Step::PartSymbol(Box::new(part.clone()), None))) else { panic!("installed") };
    assert_eq!(ema::part_symbol_ready(&s.prj, &part, None), ema::Ready::Symbol(Some(found)));
    drop(variants);
}

/// An editor with the part of [`card`] in its project, nothing of it in the project's symbols.
fn card_app() -> (App, egui::Context, String) {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let (part, variants) = card();
    let mut prj = project(&session());
    prj.parts.push(part);
    app.replace_project(prj, None);
    let key = variants[0].symbol.key.clone();
    assert!(app.session.prj.symbol(&key).is_none());
    (app, ctx, key)
}

#[test]
fn looking_at_a_part_leaves_no_symbols_behind() {
    let (mut app, ctx, key) = card_app();
    let undo = app.session.history.undo_steps();
    app.insert_entry(&ctx, Entry::Part("Card".into()));
    assert!(app.session.prj.symbol(&key).is_some(), "its symbols are there while it is placed");
    app.end_symbol_trial();
    assert!(app.session.prj.symbol(&key).is_some(), "the place tool is still armed");
    app.set_tool(Tool::Select);
    app.end_symbol_trial();
    assert!(app.session.prj.symbol(&key).is_none());
    assert_eq!(app.session.history.undo_steps(), undo);
    assert!(app.symbol_trial.is_none());
}

#[test]
fn a_change_after_the_symbols_of_a_part_keeps_them() {
    let (mut app, ctx, key) = card_app();
    app.insert_entry(&ctx, Entry::Part("Card".into()));
    app.session.prj.test_edit().pages[0].description = "Placed".into();
    app.session.commit(true);
    app.set_tool(Tool::Select);
    app.end_symbol_trial();
    assert!(app.session.prj.symbol(&key).is_some());
}

/// Roadmap 4.5: the maker's macro of a part is placed as a window, with the part and its accessories.
#[test]
fn a_part_with_a_macro_is_placed_as_its_window() {
    let (mut app, ctx, _) = card_app();
    let number = "Card";
    let m = window_macro(&app.session);
    let symbols = m.clip.symbols.len();
    let mut prj = app.session.prj.clone();
    part_macros::set(prj.parts.iter_mut().find(|p| p.number == number).unwrap(), Some(m)).unwrap();
    app.replace_project(prj, None);
    app.arm_part(&ctx, number, None);
    assert!(matches!(app.editor.tool, Tool::Insert));
    let clip = app.editor.insert.as_ref().unwrap();
    assert_eq!(clip.symbols.len(), symbols);
    assert!(clip.parts.iter().any(|p| p.number == number) && clip.devices.values().any(|d| d.parts.iter().any(|r| r.number == number)));
    assert!(app.editor.insert_macro.is_some());
}

#[test]
fn the_accessories_of_a_part_come_with_its_macro_after_the_question_about_its_properties() {
    let (mut app, ctx, _) = card_app();
    let m = with_definition(window_macro(&app.session));
    let mut prj = app.session.prj.clone();
    prj.accept_properties_from_macros = openecraft_core::properties::AcceptProperties::Ask;
    prj.parts.push(parts::Part { number: "Cap".into(), accessory: true, ..Default::default() });
    let part = prj.parts.iter_mut().find(|p| p.number == "Card").unwrap();
    part.required_accessories = vec!["Cap".into()];
    part_macros::set(part, Some(m)).unwrap();
    app.replace_project(prj, None);
    app.arm_part(&ctx, "Card", None);
    let (m, _) = app.eng.accepting.take().expect("the question is open");
    assert!(m.clip.devices.values().any(|d| d.parts.iter().any(|r| r.number == "Cap")));
}

#[test]
fn a_preset_inserts_its_macro_with_its_values_also_after_the_question() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    prj.accept_properties_from_macros = AcceptProperties::Ask;
    app.replace_project(prj, None);
    let mut m: Macro = serde_json::from_value(serde_json::json!({
        "name": "Socket",
        "clip": {"symbols": [{"id": 1, "sym": "inst_socket_outlet", "tag": "-X90", "pins": ["1"]}]},
        "value_sets": [{"name": "Triple", "values": {"outlets": "3"}}],
        "parameters": [{"name": "outlets", "kind": "number", "default": "1"}]
    }))
    .unwrap();
    m.name_children();
    app.macro_lib.macros = vec![m];
    let preset = Entry::Preset("Socket".into(), "Triple".into());
    app.insert_entry(&ctx, preset.clone());
    assert_eq!(app.editor.insert.as_ref().unwrap().symbols[0].sym, "inst_socket_outlet?outlets=3");
    assert_eq!(app.editor.insert_macro.as_ref().unwrap().1["outlets"], "3");
    assert_eq!(app.insert_center.recent(), std::slice::from_ref(&preset));
    // Of one the library has no more nothing is inserted.
    app.editor.insert = None;
    let gone = Entry::Preset("Socket".into(), "Quad".into());
    app.insert_entry(&ctx, gone);
    assert!(app.editor.insert.is_none());

    app.macro_lib.macros[0] = with_definition(app.macro_lib.macros[0].clone());
    app.eng.macro_sel = Some("Other".into());
    app.insert_entry(&ctx, preset);
    assert!(app.editor.insert.is_none());
    assert_eq!(app.eng.macro_sel.as_deref(), Some("Socket"), "the values are not those of the macro shown before");
    let (m, _) = app.eng.accepting.take().expect("the question");
    app.insert_macro_now(&ctx, m, true);
    assert_eq!(app.editor.insert.as_ref().unwrap().symbols[0].sym, "inst_socket_outlet?outlets=3");
}

#[test]
fn a_preset_of_a_macro_without_parameters_chooses_its_variant() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    let drawn = |sym: &str| serde_json::json!({"symbols": [{"id": 1, "sym": sym, "tag": "-K90"}]});
    let m: Macro = serde_json::from_value(serde_json::json!({
        "name": "Motor", "variant": "A", "clip": drawn("coil"),
        "variants": [{"name": "SD", "clip": drawn("lamp")}],
        "value_sets": [{"name": "Star-delta", "values": {"variant": "SD"}}, {"name": "Gone", "values": {"variant": "X"}}]
    }))
    .unwrap();
    app.macro_lib.macros = vec![m];
    app.insert_entry(&ctx, Entry::Preset("Motor".into(), "Star-delta".into()));
    assert_eq!(app.editor.insert.as_ref().unwrap().symbols[0].sym, "lamp");
    assert_eq!(app.editor.insert_macro.as_ref().unwrap().0.variant, "SD");
    // One whose variant is gone inserts nothing instead of another drawing.
    app.editor.insert = None;
    app.insert_entry(&ctx, Entry::Preset("Motor".into(), "Gone".into()));
    assert!(app.editor.insert.is_none());
    // Where `variant` is a placeholder of the macro it is a text.
    app.macro_lib.macros[0].clip.texts.push(serde_json::from_value(serde_json::json!({"id": 2, "text": "{variant}"})).unwrap());
    app.insert_entry(&ctx, Entry::Preset("Motor".into(), "Gone".into()));
    let clip = app.editor.insert.as_ref().unwrap();
    assert_eq!((clip.symbols[0].sym.as_str(), clip.texts[0].text.as_str()), ("coil", "X"));
}
