use super::*;
// uses of the module
use openecraft_core::model::Project;
use openecraft_core::strips;

#[test]
fn a_number_left_typed_is_handed_over_after_the_selection_changed() {
    // A key being typed for terminal 7 is kept in the slot, as its field keeps it.
    let ctx = egui::Context::default();
    let slot = egui::Id::unique("terminal_number");
    ctx.run_ui(Default::default(), |ui| {
        ui.data_mut(|d| d.insert_temp(slot, (7u64, "3@2".to_string())));
    })
    .drop_without_applying_deltas();
    // The next frame shows terminal 8 (its key 4@2) inside a grid, as the properties do: its field leaves
    // the text of 7 alone, and pending_number hands that text over once.
    let mut shown = None;
    let mut pending = None;
    ctx.run_ui(Default::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            egui::Grid::new("sprops").show(ui, |ui| {
                shown = shown.take().or(number_field(ui, slot, 8, "4@2", 50.0));
                // egui may run a frame in two passes: the text is handed over in the first.
                pending = pending.take().or(pending_number(ui, slot, |id| id == 8));
            });
        });
    })
    .drop_without_applying_deltas();
    assert_eq!(shown, None);
    assert_eq!(pending, Some((7, "3@2".to_string())));
    assert!(ctx.data(|d| d.get_temp::<(u64, String)>(slot)).is_none());
}

#[test]
fn a_designation_typed_in_the_strip_window_refits_a_placed_strip() {
    // Terminal 1 drawn on levels 1 and 2 (one block); the lower 1 renamed to 77 makes a
    // block more, and the strip placed whole is as long as its blocks afterwards.
    let mut prj = openecraft_core::sample::demo_project();
    let t = strips::terminals(&prj, "-X1").into_iter().find(|t| t.label == "1").unwrap();
    let mut upper = prj.pages[t.page].symbols[t.sym].clone();
    upper.id = prj.new_id();
    upper.level = Some(2);
    prj.pages[t.page].symbols.push(upper);
    let (ei, item) = prj.layout.find_device("-X1").map(|(e, it)| (e, it.id)).unwrap();
    let before = strips::strip_length(&prj, "-X1");
    prj.layout.enclosures[ei].items.iter_mut().find(|i| i.id == item).unwrap().w = before;
    let id = prj.pages[t.page].symbols[t.sym].id;
    commit_number(&mut prj, id, "77").unwrap();
    let after = strips::strip_length(&prj, "-X1");
    assert!(after > before + 0.01, "{before} -> {after}");
    let w = prj.layout.enclosures[ei].item(item).unwrap().w;
    assert!((w - after).abs() < 0.01, "placed {w}, blocks {after}");
}

#[test]
fn the_values_typed_in_the_macro_list_survive_the_question_about_the_definitions() {
    use openecraft_core::properties::{AcceptProperties, PropDef};
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    prj.accept_properties_from_macros = AcceptProperties::Ask;
    app.replace_project(prj, None);
    let mut m = macros::from_page(&app.session.prj.pages[2], "Control");
    m.page_description = "Control {NAME}".into();
    m.properties.push(PropDef { key: "user.colour_code".into(), name: "Colour code".into(), ..Default::default() });
    app.macro_lib.macros.push(m);
    app.eng.macro_values.insert("NAME".into(), "pump".into());
    let rev = app.session.history.rev;
    app.insert_listed_macro(&ctx, 0);
    assert_eq!(app.session.history.rev, rev, "asking changes nothing");
    assert_eq!(app.eng.macro_values.get("NAME").map(String::as_str), Some("pump"));
    let (m, _) = app.eng.accepting.take().expect("the question");
    app.insert_macro_now(&ctx, m, true);
    assert_eq!(app.session.history.rev, rev + 1, "definitions and page are one step");
    assert_eq!(app.session.prj.pages[app.session.page].description, "Control pump");
}

/// One frame of `pane` in a window wide and high enough for the whole of it.
fn draw(app: &mut App, ctx: &egui::Context, pane: fn(&mut App, &mut egui::Ui)) {
    // The pointer moves over the pane: a frame with input, as the user makes them.
    let events = vec![egui::Event::PointerMoved(egui::pos2(100., 100.))];
    ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), events, ..Default::default() }, |ui| pane(app, ui))
        .drop_without_applying_deltas();
}

fn strips(app: &mut App, ui: &mut egui::Ui) {
    let out = strips_pane(&mut app.session, &app.plugins, &mut app.eng, true, &[], ui);
    assert!(out.errors.is_empty() && out.steps.is_empty() && !out.new_strip && out.jump.is_none());
}

fn macros(app: &mut App, ui: &mut egui::Ui) {
    let source = app.representation_source();
    let out = macros_pane(&app.session, &mut app.macro_lib, &mut app.eng, true, &source, &[], ui);
    assert!(out.save.is_none() && out.action.is_none() && out.take.is_none());
}

fn plc_overview(app: &mut App, ui: &mut egui::Ui) {
    let out = plc_overview_pane(&mut app.session, &app.plugins, &mut app.eng, &[], ui);
    assert!(out.error.is_none() && out.notes.is_empty() && out.step.is_none());
}

#[test]
fn showing_the_engineering_panes_writes_nothing() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    let mut m = macros::from_page(&app.session.prj.pages[2], "Control");
    m.page_description = "Control {NAME}".into();
    app.macro_lib.macros.push(m);
    app.eng.macro_sel = Some("Control".into());
    let before = openecraft_core::model::Project::clone(&app.session.prj);
    let shown = app.messages.len();
    let panes: [fn(&mut App, &mut egui::Ui); 4] = [macros, strips, App::marking_body, plc_overview];
    for pane in panes {
        // Twice: the second frame sees what the first one left behind.
        draw(&mut app, &ctx, pane);
        draw(&mut app, &ctx, pane);
        assert!(!app.session.has_open_ops());
    }
    // Every card shown alone too.
    for card in openecraft_core::plc::cards(&app.session.prj) {
        app.eng.card = card;
        draw(&mut app, &ctx, plc_overview);
        draw(&mut app, &ctx, plc_overview);
        assert!(!app.session.has_open_ops());
    }
    assert_eq!(openecraft_core::model::Project::clone(&app.session.prj), before);
    assert!(!app.session.can_undo());
    assert_eq!(app.messages.len(), shown, "no refusal shown");
}

#[test]
fn a_refused_step_of_a_pane_is_shown_and_changes_nothing() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    app.plugins.set_enabled("terminals", false);
    let before = openecraft_core::model::Project::clone(&app.session.prj);
    app.engineering_step(&ctx, Step::Renumber("-X1".into()));
    assert_eq!(openecraft_core::model::Project::clone(&app.session.prj), before);
    assert_eq!(app.messages.last().unwrap().text, steps::terminals_off());
}

#[test]
fn showing_a_scheme_selected_by_a_name_with_blanks_around_it_writes_nothing() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    let base = marking::scheme(&prj, None).unwrap_or_default();
    prj.marking.schemes.push(marking::Scheme { name: " Mine".into(), ..base });
    prj.marking.scheme = " Mine".into();
    app.session = crate::session::Session::new(prj, None);
    let before = openecraft_core::model::Project::clone(&app.session.prj);
    draw(&mut app, &ctx, App::marking_body);
    draw(&mut app, &ctx, App::marking_body);
    assert!(!app.session.has_open_ops());
    assert_eq!(openecraft_core::model::Project::clone(&app.session.prj), before);
    assert!(!app.session.can_undo());
}

#[test]
fn the_strips_pane_gives_back_its_clicks_and_writes_a_number_left_typed() {
    use super::super::test_steps::{click, one_step, project};
    let ctx = egui::Context::default();
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let mut session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    session.refresh(&plugins, false);
    let mut st = EngineeringUi { strip: "-X1".into(), ..Default::default() };
    let before = project(&session);
    let out = click(&ctx, tr("Renumber 1 … n"), |ui| strips_pane(&mut session, &plugins, &mut st, true, &[], ui));
    assert_eq!(out.steps, [Step::Renumber("-X1".into())]);
    assert_eq!(project(&session), before);
    // A number typed for a terminal of another strip goes to it first, as one step.
    let prj = openecraft_core::sample::EXAMPLES.iter().map(|e| (e.build)()).find(|p| strips::strip_tags(p).len() > 1).expect("an example with two strips");
    let tags = strips::strip_tags(&prj);
    let id = strips::terminals(&prj, &tags[1])[0].id;
    let mut session = crate::session::Session::new(prj, None);
    st.strip = tags[0].clone();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("strip_number"), (id, "77".to_string())));
    one_step(&mut session, "set_terminal_number", |s| {
        ctx.run_ui(egui::RawInput::default(), |ui| assert!(strips_pane(s, &plugins, &mut st, true, &[], ui).errors.is_empty())).drop_without_applying_deltas();
    });
    // Without strips the pane offers the dialog of a new one, unless none may be made.
    let mut empty = crate::session::Session::new(Project::default(), None);
    assert!(click(&ctx, tr("New terminal strip…"), |ui| strips_pane(&mut empty, &plugins, &mut st, true, &[], ui)).new_strip);
    assert!(!click(&ctx, tr("New terminal strip…"), |ui| strips_pane(&mut empty, &plugins, &mut st, false, &[], ui)).new_strip);
}

/// Roadmap F08.7: a line drawn between two neighbours of the strip is offered, and the click makes a jumper of it.
#[test]
fn the_strips_pane_makes_jumpers_of_drawn_lines() {
    use super::super::test_steps::click;
    use openecraft_core::model::{Page, PageKind, SymbolInst, Wire};
    let p = openecraft_core::geom::p;
    let mut prj = Project::default();
    let page = prj.new_id();
    prj.pages = vec![Page::new(page, "1", "", PageKind::Schematic)].into();
    for (x, label) in [(100.0, "1"), (120.0, "2")] {
        let id = prj.new_id();
        prj.pages[0].symbols.push(SymbolInst { id, sym: "term".into(), tag: "-X1".into(), label: label.into(), pos: p(x, 100.0), ..Default::default() });
    }
    for (a, b) in [(p(100.0, 96.0), p(100.0, 88.0)), (p(100.0, 88.0), p(120.0, 88.0)), (p(120.0, 88.0), p(120.0, 96.0))] {
        let id = prj.new_id();
        prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
    }
    let ctx = egui::Context::default();
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let mut session = crate::session::Session::new(prj, None);
    session.wait_opened(&plugins);
    session.refresh(&plugins, false);
    let mut st = EngineeringUi { strip: "-X1".into(), ..Default::default() };
    click(&ctx, &tr_fmt!("Lines drawn between terminals: {}", 1), |ui| _ = strips_pane(&mut session, &plugins, &mut st, true, &[], ui));
    for _ in 0..30 {
        // The header opens over a few frames.
        draw_strips(&ctx, &mut session, &plugins, &mut st);
    }
    let out = click(&ctx, tr("Make jumpers of the lines"), |ui| strips_pane(&mut session, &plugins, &mut st, true, &[], ui));
    assert_eq!(out.steps, [Step::DrawnJumpers { strip: "-X1".into(), kind: openecraft_core::model::JumperKind::Saddle }]);
}

fn draw_strips(ctx: &egui::Context, session: &mut crate::session::Session, plugins: &openecraft_api::Plugins, st: &mut EngineeringUi) {
    let time = ctx.input(|i| i.time) + 0.1;
    ctx.run_ui(egui::RawInput { time: Some(time), ..Default::default() }, |ui| _ = strips_pane(session, plugins, st, true, &[], ui)).drop_without_applying_deltas();
}

/// Roadmap F08.11: the findings of the check about the strip are listed once, and a click goes to the terminal.
#[test]
fn the_strips_pane_lists_the_findings_of_its_strip() {
    use super::super::test_steps::click;
    let ctx = egui::Context::default();
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let mut prj = openecraft_core::sample::demo_project();
    let second = &strips::terminals(&prj, "-X1")[1];
    let (page, sym, id) = (second.page, second.sym, second.id);
    strips::set_symbol_level(&mut prj, "-X1", page, sym, 3).unwrap();
    let without_data = prj.clone();
    prj.strips.entry("-X1".into()).or_default();
    let mut session = crate::session::Session::new(prj, None);
    let mut st = EngineeringUi { strip: "-X1".into(), ..Default::default() };
    // Before the first check nothing is said to be fine.
    click(&ctx, tr("The findings are those of an earlier state of the project"), |ui| _ = strips_pane(&mut session, &plugins, &mut st, true, &[], ui));
    session.wait_opened(&plugins);
    session.refresh(&plugins, false);
    assert!(session.issues_current());
    let (message, ids) = strips::level_findings(&session.prj, "-X1").into_iter().find(|(m, _)| m.contains("uses 3 levels")).unwrap();
    assert!(ids.contains(&id) && session.analysis.issues.iter().filter(|i| i.message() == message).count() == 1);
    let out = click(&ctx, &message, |ui| strips_pane(&mut session, &plugins, &mut st, true, &[], ui));
    assert!(out.jump.is_some_and(|(_, at)| ids.contains(&at)) && out.steps.is_empty());
    // The check leaves out a strip without data: the window names the problem, and does not say that nothing was found.
    let mut session = crate::session::Session::new(without_data, None);
    session.wait_opened(&plugins);
    session.refresh(&plugins, false);
    assert!(session.issues_current() && session.analysis.issues.iter().all(|i| i.message() != message));
    let ctx = egui::Context::default();
    let seen = super::super::test_steps::texts_seen(&ctx, |ui| _ = strips_pane(&mut session, &plugins, &mut st, true, &[], ui));
    assert!(!seen.iter().any(|t| t == tr("The check found nothing about the terminals of this strip")), "{seen:?}");
}

#[test]
fn the_plc_overview_gives_back_its_clicks_and_writes_nothing_itself() {
    use super::super::test_steps::{click, project};
    let ctx = egui::Context::default();
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    let mut session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    session.refresh(&plugins, false);
    let before = project(&session);
    let card = openecraft_core::plc::cards(&session.prj)[0].clone();
    let mut st = EngineeringUi { card: card.clone(), ..Default::default() };
    let mut clicked = |text: &str| click(&ctx, text, |ui| plc_overview_pane(&mut session, &plugins, &mut st, &[], ui));
    assert_eq!(clicked(tr("Readdress card")).step, Some(Step::Readdress(card)));
    assert!(clicked(tr("Export symbol table (CSV)…")).csv);
    let an = openecraft_core::analysis::Analysis::build(&before);
    assert!(openecraft_core::plc::symbol_table(&before, &an.netlist).contains("Logical Address"));
    assert!(clicked(tr("Import symbol table…")).import);
    assert_eq!(project(&session), before);
}

#[test]
fn the_macros_pane_runs_without_the_app_and_gives_back_what_the_window_does() {
    use super::super::test_steps::click;
    use openecraft_panes::app::engineering::representations;
    let ctx = egui::Context::default();
    let session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    let mut lib = openecraft_core::macros::MacroLibrary::default();
    lib.upsert_variant(macros::from_page(&session.prj.pages[2], "Control"), "");
    let mut st = EngineeringUi { macro_sel: Some("Control".into()), ..Default::default() };
    let source = representations::Source { page: macros::SINGLE_LINE, segment: false };
    let out = click(&ctx, tr("Take single-line from the open page"), |ui| macros_pane(&session, &mut lib, &mut st, false, &source, &[], ui));
    assert_eq!(out.take, Some((0, macros::SINGLE_LINE)));
    let out = click(&ctx, tr("Save page as macro…"), |ui| macros_pane(&session, &mut lib, &mut st, false, &source, &[], ui));
    assert_eq!(out.save, Some(true));
    let out = click(&ctx, tr("➕ Insert as new page"), |ui| macros_pane(&session, &mut lib, &mut st, false, &source, &[], ui));
    assert!(matches!(out.action, Some(MacroAction::Insert(0))));
    // The library is the pane's own: it deletes a macro itself.
    let out = click(&ctx, tr("Delete macro"), |ui| macros_pane(&session, &mut lib, &mut st, false, &source, &[], ui));
    assert!(out.save.is_none() && out.action.is_none());
    assert!(lib.macros.is_empty() && st.macro_sel.is_none());
}

/// The number typed for a macro is its own once the field is left; one another macro has is refused with the reason.
#[test]
fn a_macro_takes_the_item_number_typed_in_the_pane_unless_another_has_it() {
    use openecraft_panes::app::engineering::representations;
    let session = crate::session::Session::new(openecraft_core::sample::demo_project(), None);
    let mut lib = openecraft_core::macros::MacroLibrary::default();
    for name in ["Control", "Motor"] {
        lib.upsert_variant(macros::from_page(&session.prj.pages[2], name), "");
    }
    let source = representations::Source { page: macros::SINGLE_LINE, segment: false };
    let mut typed = |name: &str| {
        let ctx = egui::Context::default();
        let mut st = EngineeringUi { macro_sel: Some(name.into()), ..Default::default() };
        let enter = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
        let mut refused = Vec::new();
        for events in [vec![], vec![], vec![egui::Event::Text("1.10".into())], vec![enter], vec![]] {
            ctx.memory_mut(|m| m.request_focus(egui::Id::unique(("macro_number", name)).with("field")));
            ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| refused.extend(macros_pane(&session, &mut lib, &mut st, false, &source, &[], ui).refused)).drop_without_applying_deltas();
        }
        (lib.get(name).unwrap().number.clone(), refused)
    };
    assert_eq!(typed("Control"), ("1.10".to_string(), Vec::new()));
    let (number, refused) = typed("Motor");
    assert!(number.is_empty() && !refused.is_empty() && refused[0].contains("Control"), "{refused:?}");
}

#[test]
fn a_macro_with_parameters_is_armed_with_the_values_of_the_list_or_refused() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    let mut m: Macro = serde_json::from_value(serde_json::json!({
        "name": "Socket",
        "clip": {"symbols": [{"id": 1, "sym": "inst_socket_outlet", "tag": "-X90", "pins": ["1"]}]},
        "parameters": [{"name": "outlets", "kind": "number", "default": "1"}, {"name": "usb", "kind": "bool", "default": "false"}],
        "combinations": [{"values": {"outlets": "1", "usb": "false"}, "part": "SO-1"}, {"values": {"outlets": "3", "usb": "true"}, "part": "SO-3U"}]
    }))
    .unwrap();
    m.name_children();
    app.macro_lib.macros = vec![m];
    app.eng.macro_values.insert("outlets".into(), "2".into());
    app.insert_listed_macro(&ctx, 0);
    assert!(app.editor.insert.is_none());
    app.eng.macro_values.insert("outlets".into(), "3".into());
    app.insert_listed_macro(&ctx, 0);
    assert_eq!(app.editor.insert.as_ref().unwrap().symbols[0].sym, "inst_socket_outlet?outlets=3&usb=true");
    // The standards of the project have one of this name: the preview and the box are of that one.
    let mut acme = app.macro_lib.macros[0].clone();
    acme.combinations[1].part = "SO-A".into();
    let mut prj = openecraft_core::sample::demo_project();
    prj.standards.order = vec!["acme".into()];
    prj.standards.libraries.entry("acme".into()).or_default().component_class.push(acme.clone().into());
    app.replace_project(prj, None);
    app.eng.macro_values.insert("outlets".into(), "3".into());
    app.insert_listed_macro(&ctx, 0);
    assert_eq!(app.editor.insert_macro.as_ref().unwrap().0.combinations, acme.combinations);
    assert_eq!(app.editor.insert.as_ref().unwrap().devices["-X90"].parts[0].number, "SO-A");
}

#[test]
fn a_macro_is_saved_with_the_handle_that_was_clicked_and_hangs_there() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    prj.info.name = "Standards".into();
    app.replace_project(prj, None);
    app.goto_page(1, 0);
    app.editor.selection = [app.session.prj.pages[1].symbols[0].id].into();
    app.save_as_macro(&ctx, false);
    assert_eq!(app.eng.saving.as_ref().unwrap().data.source_project, "Standards");
    // The dialog waits while the page is clicked, and takes the point afterwards.
    let dialog = |app: &mut App| ctx.run_ui(Default::default(), |ui| app.save_macro_dialog(ui.ctx())).drop_without_applying_deltas();
    let at = openecraft_core::geom::p(40.0, 60.0);
    app.editor.set_tool(Tool::MacroHandle);
    app.editor.macro_handle = Some(at);
    dialog(&mut app);
    assert_eq!(app.eng.saving.as_ref().unwrap().clip.anchor, None);
    app.editor.set_tool(Tool::Select);
    dialog(&mut app);
    let m = app.eng.saving.take().unwrap();
    assert_eq!(m.clip.anchor, Some(at));
    app.window_macro_ready(&ctx, m);
    let clip = app.editor.insert.as_ref().unwrap();
    assert!(openecraft_core::ops::paste_offset(clip, at).same(Default::default()), "the handle is at the cursor");
}

/// The macros pane used with the mouse and the keyboard.
struct Pane {
    ctx: egui::Context,
    app: App,
}

impl Pane {
    /// One frame; gives the middles of the texts `text` in it.
    fn frame(&mut self, events: Vec<egui::Event>, text: &str) -> Vec<egui::Pos2> {
        fn find(shape: &egui::Shape, text: &str, at: &mut Vec<egui::Pos2>) {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == text => at.push(t.pos + t.galley.rect.center().to_vec2()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| find(s, text, at)),
                _ => {}
            }
        }
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600., 2400.))), events, ..Default::default() };
        let app = &mut self.app;
        let source = app.representation_source();
        let mut full = self.ctx.clone().run_ui(input, |ui| {
            let out = macros_pane(&app.session, &mut app.macro_lib, &mut app.eng, false, &source, &[], ui);
            app.macros_asked(ui.ctx(), out);
        });
        let mut at = Vec::new();
        full.shapes.iter().for_each(|c| find(&c.shape, text, &mut at));
        full.textures_delta.clear();
        at
    }

    /// Clicks the text `text` that `after` others like it follow (the first one if there are fewer), `right` of its middle.
    fn click_at(&mut self, text: &str, after: usize, right: f32) {
        for _ in 0..3 {
            self.frame(Vec::new(), text);
        }
        let found = self.frame(Vec::new(), text);
        assert!(!found.is_empty(), "{text} is in the pane");
        let pos = found[(found.len() - 1).saturating_sub(after)] + egui::vec2(right, 0.0);
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(pos), button(true)], text);
        self.frame(vec![button(false)], text);
        self.frame(Vec::new(), text);
    }

    fn click(&mut self, text: &str) {
        self.click_at(text, 0, 0.0);
    }

    fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }], "");
    }

    /// Types `new` over the text of the field that was clicked and leaves the cursor in it.
    fn type_in(&mut self, new: &str) {
        self.key(egui::Key::A, egui::Modifiers::COMMAND);
        self.frame(vec![egui::Event::Text(new.into())], "");
    }

    /// [`Self::type_in`], and leaves the field.
    fn type_over(&mut self, new: &str) {
        self.type_in(new);
        self.key(egui::Key::Enter, egui::Modifiers::NONE);
        self.frame(Vec::new(), "");
    }

    /// Clicks the field that shows `old` (its hint when it is empty) and types `new`.
    fn retype(&mut self, old: &str, new: &str) {
        self.click(old);
        self.type_over(new);
    }

    /// Names the parameter `old`: its field is the first text, the lists below show the name too.
    fn name(&mut self, old: &str, new: &str) {
        self.click_at(old, usize::MAX, 0.0);
        self.type_over(new);
    }

    /// Chooses `new` in the last list that shows `old`.
    fn choose(&mut self, old: &str, new: &str) {
        self.click(old);
        self.click(new);
    }
}

#[test]
fn the_socket_outlet_with_its_parameters_is_made_in_the_pane() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.replace_project(openecraft_core::sample::demo_project(), None);
    let clip = serde_json::json!({"symbols": [{"id": 1, "sym": "inst_socket_outlet", "tag": "-X1", "pins": ["1"]}]});
    app.macro_lib.macros = vec![serde_json::from_value(serde_json::json!({"name": "Socket outlet", "clip": clip})).unwrap()];
    app.eng.macro_sel = Some("Socket outlet".into());
    let plain = app.macro_lib.to_json();
    let mut p = Pane { ctx, app };
    p.frame(Vec::new(), "");
    p.frame(Vec::new(), "");
    assert_eq!(p.app.macro_lib.to_json(), plain, "showing a macro without parameters changes nothing");

    p.click("Add parameter");
    p.name("parameter1", "outlets");
    p.choose("Yes / no", "Number");
    p.retype("Any", "1; 2; 3; 4");
    p.choose("None", "1");
    p.click("Add parameter");
    p.name("parameter1", "usb");
    p.click("Add combination");
    p.retype("None", "SO-1");
    p.click("Add combination");
    p.retype("None", "SO-3U");
    p.choose("1", "3");
    p.choose("no", "yes");
    p.click("Add binding");
    p.retype("Expression", "if(usb, \"Socket with USB\", \"Socket\")");
    // The preset gives the outlets alone: the rest follows from the one combination that has them.
    p.click_at("outlets", 0, 120.0);
    p.type_over("3");
    p.click("Value set");
    // The values to insert with are those of the new set, so the menu below shows its name too.
    p.name("Set 1", "Triple with USB");

    let made: serde_json::Value = serde_json::to_value(&p.app.macro_lib.macros[0]).unwrap();
    assert_eq!(made["parameters"], serde_json::json!([
        {"name": "outlets", "kind": "number", "default": "1", "values": ["1", "2", "3", "4"]},
        {"name": "usb", "kind": "bool", "default": "false"}
    ]));
    assert_eq!(made["children"], serde_json::json!({"x1": {"kind": "symbol", "item": 1}}));
    assert_eq!(made["bindings"], serde_json::json!([{"child": "x1", "property": "function.function_text", "value": "if(usb, \"Socket with USB\", \"Socket\")"}]));
    assert_eq!(made["combinations"], serde_json::json!([
        {"values": {"outlets": "1", "usb": "false"}, "part": "SO-1"},
        {"values": {"outlets": "3", "usb": "true"}, "part": "SO-3U"}
    ]));
    let preset = p.app.macro_lib.macros[0].value_sets[0].clone();
    assert_eq!((preset.name.as_str(), serde_json::to_value(&preset.values).unwrap()), ("Triple with USB", serde_json::json!({"outlets": "3", "usb": ""})));
    let m = &p.app.macro_lib.macros[0];
    assert_eq!(m.problems(&p.app.session.prj), [""; 0]);
    // The preview is what is inserted.
    let ctx = p.ctx.clone();
    p.app.insert_listed_macro(&ctx, 0);
    let inserted = p.app.editor.insert.as_ref().unwrap();
    let previewed = &p.app.eng.macro_checked.placed.as_ref().unwrap().as_ref().unwrap().clip;
    assert_eq!(previewed.symbols[0].sym, "inst_socket_outlet?outlets=3&usb=true");
    assert_eq!((&inserted.symbols[0].sym, &inserted.symbols[0].function_text), (&previewed.symbols[0].sym, &"Socket with USB".to_string()));
    assert_eq!(inserted.devices["-X1"].parts[0].number, "SO-3U");

    // Values without a combination show why they are refused, and a wrong name is refused with a message.
    p.click_at("outlets", 0, 120.0);
    p.type_over("2");
    assert!(p.app.eng.macro_checked.placed.as_ref().unwrap().is_err());
    let told = p.app.messages.len();
    let before = p.app.macro_lib.to_json();
    p.name("usb", "USB C");
    assert_eq!((p.app.messages.len(), p.app.macro_lib.to_json()), (told + 1, before));

    // Text still in its field counts when a button is clicked next: another change, and the insertion.
    let old = "if(usb, \"Socket with USB\", \"Socket\")";
    p.click(old);
    p.type_in("\"Outlet\"");
    p.click("Add binding");
    let bindings = |p: &Pane| p.app.macro_lib.macros[0].bindings.iter().map(|b| b.value.clone()).collect::<Vec<_>>();
    assert_eq!(bindings(&p), ["\"Outlet\"", ""]);
    p.app.macro_lib.macros[0].bindings.pop();
    p.app.eng.macro_values.insert("outlets".into(), "3".into());
    p.click("\"Outlet\"");
    p.type_in("\"Triple\"");
    p.click(tr("➕ Insert (click into the page)"));
    assert_eq!(bindings(&p), ["\"Triple\""]);
    assert_eq!(p.app.editor.insert.as_ref().unwrap().symbols[0].function_text, "Triple");
    p.click("\"Triple\"");
    p.type_in("\"Socket\"");
    let row = p.app.macro_lib.macros[0].clone();
    p.app.macro_lib.macros.push(Macro { name: "Other".into(), ..row });
    p.click("☐ Other");
    assert_eq!((bindings(&p), p.app.eng.macro_sel.as_deref()), (vec!["\"Socket\"".to_string()], Some("Other")));
}

#[test]
fn a_listed_variant_the_macro_of_the_standard_lacks_is_not_replaced_by_another_drawing() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let drawn = |sym: &str| serde_json::json!({"symbols": [{"id": 1, "sym": sym, "tag": "-K90"}]});
    let m: Macro = serde_json::from_value(serde_json::json!({"name": "Motor", "variant": "DOL", "clip": drawn("coil"), "variants": [{"name": "SD", "clip": drawn("lamp")}]})).unwrap();
    let mut prj = openecraft_core::sample::demo_project();
    prj.standards.libraries.entry("acme".into()).or_default().component_class.push(Macro { variants: vec![], ..m.clone() }.into());
    app.replace_project(prj.clone(), None);
    app.macro_lib.macros = vec![m];
    app.eng.macro_variant = "SD".into();
    app.insert_listed_macro(&ctx, 0);
    assert_eq!(app.editor.insert.take().unwrap().symbols[0].sym, "lamp", "acme is not in the list");
    prj.standards.order = vec!["acme".into()];
    app.replace_project(prj, None);
    app.eng.macro_variant = "SD".into();
    let told = app.messages.len();
    app.insert_listed_macro(&ctx, 0);
    assert_eq!((app.editor.insert.is_none(), app.messages.len()), (true, told + 1));
}

#[test]
fn the_list_of_macro_boxes_stays_open_while_its_filter_is_typed() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    let items: Vec<u64> = prj.pages[1].symbols.iter().take(2).map(|s| s.id).collect();
    for (name, item) in ["Pump", "Lamp"].into_iter().zip(items) {
        let id = prj.new_id();
        prj.pages[1].macro_boxes.push(macro_boxes::MacroBox { id, name: name.into(), items: vec![item], ..Default::default() });
    }
    let page = prj.pages[1].name.clone();
    app.replace_project(prj, None);
    let mut p = Pane { ctx, app };
    p.click("Macro boxes (2)");
    let row = |name: &str| format!("Page {page}: {name}");
    assert!(!p.frame(Vec::new(), &row("Pump")).is_empty());
    p.retype("Filter…", "lamp");
    assert_eq!(p.app.eng.boxes_filter, "lamp");
    assert!(p.frame(Vec::new(), &row("Pump")).is_empty());
    assert!(!p.frame(Vec::new(), &row("Lamp")).is_empty(), "the list is still open");
}

#[test]
fn the_data_of_a_macro_box_are_changed_in_the_list() {
    for released in [false, true] {
        let ctx = egui::Context::default();
        let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        let mut prj = openecraft_core::sample::demo_project();
        let (id, item) = (prj.new_id(), prj.pages[1].symbols[0].id);
        let data = macros::MacroData { version: "1.0".into(), ..Default::default() };
        prj.pages[1].macro_boxes.push(macro_boxes::MacroBox { id, name: "Pump".into(), items: vec![item], data, ..Default::default() });
        prj.pages[1].locked = released;
        app.replace_project(prj, None);
        let mut p = Pane { ctx, app };
        let version = |p: &Pane| p.app.session.prj.pages[1].macro_boxes[0].data.version.clone();
        p.click("Macro boxes (1)");
        p.click("Data");
        p.click("1.0");
        p.type_in("1.1");
        p.click("Apply");
        // Refused on a released page, the form keeps what was typed.
        assert_eq!((version(&p).as_str(), p.app.eng.box_data.is_some()), if released { ("1.0", true) } else { ("1.1", false) });
        if !released {
            p.app.undo(1);
            assert_eq!(version(&p), "1.0");
        }
    }
}

#[test]
fn the_macro_boxes_are_a_tree_by_macro_or_page_filtered_by_state() {
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    for (page, name) in [(2, "Pump"), (1, "Pump"), (1, "Lamp")] {
        let id = prj.new_id();
        prj.pages[page].macro_boxes.push(macro_boxes::MacroBox { id, name: name.into(), ..Default::default() });
    }
    // The library has one of them, in another version than the box.
    prj.pages[1].macro_boxes[1].data.version = "1".into();
    app.macro_lib.macros = vec![macros::Macro { name: "Lamp".into(), data: macros::MacroData { version: "2".into(), ..Default::default() }, ..Default::default() }];
    let row = |page: usize, name: &str| format!("Page {}: {name}", prj.pages[page].name);
    let rows = [row(1, "Pump"), row(2, "Pump"), row(1, "Lamp")];
    let page = format!("Page {} (2)", prj.pages[1].full_name());
    app.replace_project(prj, None);
    let mut p = Pane { ctx, app };
    p.click("Macro boxes (3)");
    for level in ["Pump (2)", "Lamp (1)"] {
        assert!(!p.frame(Vec::new(), level).is_empty(), "{level}");
    }
    p.click("By page");
    assert!(p.app.eng.boxes_by_page);
    let shown = |p: &mut Pane| rows.iter().map(|r| !p.frame(Vec::new(), r).is_empty()).collect::<Vec<_>>();
    assert_eq!(shown(&mut p), [true, true, true]);
    assert!(!p.frame(Vec::new(), &page).is_empty(), "{page}");
    // The button above the two rows that say the same.
    p.click_at("not in the library", 2, 0.0);
    assert_eq!(p.app.eng.boxes_state, Some(macro_boxes::State::Missing));
    assert_eq!(shown(&mut p), [true, true, false]);
    p.app.eng.boxes_state = Some(macro_boxes::State::Outdated);
    assert_eq!(shown(&mut p), [false, false, true]);
    p.app.eng.boxes_state = Some(macro_boxes::State::Current);
    assert_eq!(shown(&mut p), [false, false, false]);
    assert!(!p.frame(Vec::new(), "No macro box fits the filter.").is_empty());
}

#[test]
fn an_update_scheme_chooses_what_the_list_of_the_macro_boxes_updates() {
    use openecraft_core::model::macro_box::MacroUpdateScheme;
    let ctx = egui::Context::default();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    let mut prj = openecraft_core::sample::demo_project();
    let data = |version: &str| macros::MacroData { version: version.into(), ..Default::default() };
    let lib = ["Pump", "Drive"].map(|name| macros::Macro { name: name.into(), data: data("2"), ..Default::default() });
    for (m, item) in lib.iter().zip([0, 1]) {
        let (id, item) = (prj.new_id(), prj.pages[1].symbols[item].id);
        prj.pages[1].macro_boxes.push(macro_boxes::MacroBox { id, name: m.name.clone(), items: vec![item], source: macro_boxes::fingerprint(&m.clip), data: data("1"), ..Default::default() });
    }
    prj.macro_update_schemes.push(MacroUpdateScheme { name: "Drives".into(), macros: vec!["dr*".into(), "Gone".into()], ..Default::default() });
    app.macro_lib.macros = lib.to_vec();
    app.replace_project(prj, None);
    let mut p = Pane { ctx, app };
    let versions = |p: &Pane| p.app.session.prj.pages[1].macro_boxes.iter().map(|b| b.data.version.clone()).collect::<Vec<_>>();
    p.click("Macro boxes (2)");
    assert!(!p.frame(Vec::new(), "Update 2 changed macros").is_empty());
    p.click("Drives");
    assert!(!p.frame(Vec::new(), "Nothing in the project fits: Gone").is_empty());
    p.click("Update 1 changed macros");
    assert_eq!(versions(&p), ["1", "2"]);
    p.app.undo(1);
    assert_eq!(versions(&p), ["1", "1"]);
    // A scheme that is gone updates nothing, and not every box.
    p.app.eng.update_scheme = "Old".into();
    p.click("Macro boxes (2)");
    assert!(!p.frame(Vec::new(), "No update scheme Old").is_empty());
    p.click("Update 0 changed macros");
    assert_eq!(versions(&p), ["1", "1"]);
    p.click("All macro boxes");
    p.click("Update 2 changed macros");
    assert_eq!(versions(&p), ["2", "2"]);
    // The schemes are made and changed in their pane.
    p.click("Macro boxes (2)");
    p.click("New scheme…");
    assert!(p.app.pane_shown(crate::dock::Pane::Tool(ToolPane::Schemes)));
}

/// The marked terminals of the Optimize dialog are ids of its project: with another one it is closed.
#[test]
fn the_optimize_dialog_closes_with_its_project() {
    use openecraft_panes::app::terminal_optimize_ui::OptimizeUi;
    let (mut app, _ctx) = super::super::tests::demo_app();
    let opened = |project: u32| {
        let mut dialog = OptimizeUi::new(&openecraft_core::sample::demo_project(), "-X1", vec![1]);
        dialog.project = Some(project);
        Some(dialog)
    };
    app.eng.optimize = opened(app.current + 1);
    app.replace_project(Project::new_default(), None);
    assert!(app.eng.optimize.is_some(), "that of another open project stays");
    app.eng.optimize = opened(app.current);
    app.replace_project(Project::new_default(), None);
    assert!(app.eng.optimize.is_none());
}

/// The strip of the Generate dialog is one of its project: it would be made anew in another one.
#[test]
fn the_generate_dialog_closes_with_its_project() {
    use openecraft_panes::app::terminal_gen_ui::GenerateUi;
    let (mut app, _ctx) = super::super::tests::demo_app();
    let opened = |project: u32| {
        let mut dialog = GenerateUi::new("-X1");
        dialog.project = Some(project);
        Some(dialog)
    };
    app.eng.generate = opened(app.current + 1);
    app.replace_project(Project::new_default(), None);
    assert!(app.eng.generate.is_some(), "that of another open project stays");
    app.eng.generate = opened(app.current);
    app.replace_project(Project::new_default(), None);
    assert!(app.eng.generate.is_none());
}
