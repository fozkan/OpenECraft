use super::*;
use openecraft_core::geom::p;
use openecraft_core::graphics::Layer;
use super::super::properties_panel::PropertiesOut;
use super::super::testkit::{click, click_icon, click_nth, frame, PropertiesKit};

/// Shows the segment table and the arc angles of `s` in two frames.
fn shown(s: &mut Shape, origin: openecraft_core::geom::P) {
    let ctx = egui::Context::default();
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 900.))), ..Default::default() }, |ui| {
            segment_table(ui, s, origin, 2.0);
        })
        .drop_without_applying_deltas();
    }
}

#[test]
fn the_segment_table_of_every_kind_shows_without_changing_the_shape() {
    let kinds = [
        Shape { kind: ShapeKind::Line, b: p(30.0, 10.0), ..Default::default() },
        Shape { kind: ShapeKind::Rect, b: p(30.0, 10.0), angle: 15.0, ..Default::default() },
        Shape { kind: ShapeKind::Circle, a: p(5.0, 5.0), b: p(10.0, 5.0), ..Default::default() },
        Shape { kind: ShapeKind::Ellipse, b: p(30.0, 10.0), ..Default::default() },
        Shape { kind: ShapeKind::Arc, b: p(10.0, 0.0), sweep: 90.0, ..Default::default() },
        Shape { kind: ShapeKind::Arc, b: p(10.0, 0.0), sweep: -45.0, pie: true, ..Default::default() },
        Shape { kind: ShapeKind::Polyline, pts: vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0)], ..Default::default() },
        Shape { kind: ShapeKind::Polygon, spline: true, pts: vec![p(0.0, 0.0), p(10.0, 0.0), p(10.0, 10.0)], ..Default::default() },
        Shape { kind: ShapeKind::Other("cloud"), ..Default::default() },
    ];
    for before in kinds {
        let mut s = before.clone();
        shown(&mut s, p(4.0, 8.0));
        assert_eq!(s, before);
    }
}

#[test]
fn the_points_of_the_table_are_named_by_their_role() {
    use graphics::segments::Role;
    let rect = Shape { kind: ShapeKind::Rect, ..Default::default() };
    let line = Shape::default();
    assert_eq!(point_title(&rect, Role::Corner(0)), "Corner 1");
    assert_eq!(point_title(&line, Role::Corner(2)), "Point 3");
    assert_eq!(point_title(&line, Role::ArcEnd), "End of the arc");
}

#[test]
fn the_layers_pane_adds_a_layer_in_one_step_and_asks_the_window_for_files() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(openecraft_core::sample::demo_project(), None);
    let (ctx, mut editor, rev, layers) = (egui::Context::default(), Editor::default(), session.history.rev, session.prj.layers.len());
    let out = click(&ctx, "Import…", egui::Modifiers::NONE, &mut |ui| layers_pane(&mut session, &plugins, &mut editor, ui));
    assert!(out.import && session.history.rev == rev);
    let out = click(&ctx, "Layer", egui::Modifiers::NONE, &mut |ui| layers_pane(&mut session, &plugins, &mut editor, ui));
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    assert_eq!((session.prj.layers.len(), session.history.rev), (layers + 1, rev + 1));
}

/// #2557: the name of a line type is typed in the table, renamed once when the field is left.
#[test]
fn a_line_type_is_renamed_in_the_layers_pane_in_one_step() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.layers.clear();
    prj.line_types = ["Kind 1", "Kind 2"].map(|n| graphics::LineTypeDef { name: n.into(), pattern: vec![3.0, -1.5], ..Default::default() }).to_vec();
    prj.pages[1].graphics_mut().shapes_mut().push(Shape { id: 880_020, line_type: "Kind 1".into(), dashed: true, ..Default::default() });
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(prj, None);
    let (ctx, mut editor) = (egui::Context::default(), Editor::default());
    // Types `text` over the name `old` and leaves the field by Enter, or by a click on the text `leave`.
    let mut typed = |session: &mut Session, old: &str, text: &str, leave: Option<&str>| {
        let mut draw = |ui: &mut egui::Ui| layers_pane(session, &plugins, &mut editor, ui);
        click(&ctx, old, egui::Modifiers::NONE, &mut draw);
        let key = |key, modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        frame(&ctx, vec![key(egui::Key::A, egui::Modifiers::COMMAND)], &mut draw);
        for c in text.chars() {
            assert!(frame(&ctx, vec![egui::Event::Text(c.into())], &mut draw).0.errors.is_empty(), "no message while typing");
        }
        match leave {
            None => frame(&ctx, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &mut draw).0.errors,
            Some(to) => click(&ctx, to, egui::Modifiers::NONE, &mut draw).errors,
        }
    };
    let names = |s: &Session| s.prj.line_types.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
    let used = |s: &Session| s.prj.pages[1].graphics().shapes().iter().find(|x| x.id == 880_020).unwrap().line_type.clone();
    let (rev, before) = (session.history.rev, Project::clone(&session.prj));

    assert_eq!(typed(&mut session, "Kind 1", "Spare", None), Vec::<String>::new());
    assert_eq!((names(&session), used(&session)), (vec!["Spare".to_string(), "Kind 2".into()], "Spare".to_string()));
    assert_eq!(session.history.rev, rev + 1, "one step, not one for each letter");
    session.undo();
    assert_eq!(*session.prj, before);
    session.redo();

    let rev = session.history.rev;
    for (text, says) in [("kind 2", "already used"), ("Solid", "built in"), (" ", "needs a name")] {
        let errors = typed(&mut session, "Spare", text, None);
        assert!(errors.len() == 1 && errors[0].contains(says), "{text}: {errors:?}");
        assert_eq!((names(&session)[0].as_str(), session.history.rev), ("Spare", rev));
    }
    // Leaving the field by a click renames too.
    typed(&mut session, "Spare", "Border", Some("Colour index"));
    frame(&ctx, Vec::new(), &mut |ui| layers_pane(&mut session, &plugins, &mut Editor::default(), ui));
    assert_eq!((names(&session)[0].as_str(), used(&session).as_str(), session.history.rev), ("Border", "Border", rev + 1));
}

/// Runs the commands of one frame of the Layers pane on a project with layers B and A.
fn after_frame(rename: Option<(&str, &str)>, remove: Option<&str>, moved: Option<(usize, bool)>) -> Vec<String> {
    let mut prj = openecraft_core::sample::demo_project();
    prj.layers = ["B", "A"].map(Layer::new).to_vec();
    let names: Vec<String> = prj.layers.iter().map(|l| l.name.clone()).collect();
    let mut s = crate::session::Session::new(prj, None);
    let plugins = openecraft_api::Plugins::new(Vec::<String>::new());
    for (name, args) in layer_commands(&names, rename.map(|(a, b)| (a.into(), b.into())), remove.map(Into::into), moved) {
        run_named(&mut s, &plugins, name, args).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    s.prj.layers.iter().map(|l| l.name.clone()).collect()
}

/// #577 review: a click on a row's button also ends the editing of its name, so a rename
/// and a move or a delete come in one frame; the move and the delete took the old name.
#[test]
fn a_rename_and_a_move_or_delete_in_one_frame_both_happen() {
    assert_eq!(after_frame(Some(("A", "Walls")), None, Some((1, true))), ["Walls", "B"]);
    assert_eq!(after_frame(Some(("B", "Walls")), None, Some((1, true))), ["A", "Walls"]);
    assert_eq!(after_frame(Some(("A", "Walls")), Some("A"), None), ["B"]);
    assert_eq!(after_frame(None, None, Some((0, false))), ["A", "B"]);
}

/// The demo project with what `add` puts on its second page.
fn kit(add: impl FnOnce(&mut Page)) -> PropertiesKit {
    let mut prj = openecraft_core::sample::demo_project();
    add(&mut prj.pages[1]);
    PropertiesKit::new(prj, 1)
}

/// Draws the properties of the object `id`: what they ask of the window.
fn graphic(kit: &mut PropertiesKit, id: u64, ui: &mut egui::Ui) -> PropertiesOut {
    let mut st = kit.state();
    assert!(st.graphic_properties(ui, id), "{id}");
    st.asked
}

#[test]
fn a_text_and_a_dimension_are_edited_without_the_window() {
    let mut kit = kit(|pg| {
        pg.texts.push(TextItem { id: 880_001, text: "Note".into(), ..Default::default() });
        pg.graphics_mut().dimensions_mut().push(Dimension { id: 880_002, a: p(10.0, 10.0), b: p(50.0, 40.0), ..Default::default() });
    });
    let ctx = egui::Context::default();
    click(&ctx, "180°", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, 880_001, ui));
    assert_eq!(kit.session.prj.pages[1].texts.iter().find(|t| t.id == 880_001).unwrap().angle, 180.0);
    kit.one_step();
    let ctx = egui::Context::default();
    click(&ctx, "Aligned", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, 880_002, ui));
    let out = click(&ctx, "Horizontal", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, 880_002, ui));
    assert!(out.messages.is_empty());
    assert_eq!(kit.session.prj.pages[1].graphics().dimensions().iter().find(|d| d.id == 880_002).unwrap().kind, DimKind::Horizontal);
    kit.one_step();
}

#[test]
fn the_rungs_of_a_ladder_are_edited_without_the_window() {
    let mut kit = kit(|pg| pg.texts.push(TextItem { id: 880_001, text: "{rung}".into(), rungs: Some(Default::default()), ..Default::default() }));
    let ctx = egui::Context::default();
    click(&ctx, "After the page (page 20: 2001)", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, 880_001, ui));
    let rungs = kit.session.prj.pages[1].texts.iter().find(|t| t.id == 880_001).unwrap().rungs;
    assert_eq!(rungs, Some(frame::Rungs { page_prefix: false, ..Default::default() }));
    kit.one_step();
}

#[test]
fn a_shape_takes_a_line_type_without_the_window() {
    let mut kit = kit(|pg| pg.graphics_mut().shapes_mut().push(Shape { id: 880_003, kind: ShapeKind::Rect, b: p(30.0, 10.0), ..Default::default() }));
    let ctx = egui::Context::default();
    // After the colour and the line width, which come from the layer too.
    click_nth(&ctx, "From the layer", 2, egui::PointerButton::Primary, egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, 880_003, ui));
    click(&ctx, "Dashed", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, 880_003, ui));
    let g = kit.session.prj.pages[1].graphics();
    assert_eq!(graphics::shape_line_type_key(g.shapes().iter().find(|s| s.id == 880_003).unwrap()), "dashed");
    kit.one_step();
}

#[test]
fn a_structure_box_and_a_region_are_edited_without_the_window() {
    use openecraft_core::model::region::Region;
    let mut kit = kit(|pg| {
        pg.structure_boxes.push(structure::StructureBox { id: 880_010, a: p(5.0, 5.0), b: p(90.0, 70.0), ..Default::default() });
        pg.regions.push(Region { id: 880_011, polygon: vec![p(10.0, 10.0), p(60.0, 10.0), p(60.0, 50.0)], ..Default::default() });
    });
    let ctx = egui::Context::default();
    click(&ctx, "Dash-dot", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, 880_010, ui));
    let out = click(&ctx, "Dashed", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, 880_010, ui));
    assert!(out.messages.is_empty());
    assert_eq!(kit.session.prj.pages[1].structure_boxes.iter().find(|b| b.id == 880_010).unwrap().line, structure::BoxLine::Dashed);
    kit.one_step();
    let ctx = egui::Context::default();
    click_nth(&ctx, "Structure box", 0, egui::PointerButton::Primary, egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, 880_011, ui));
    click(&ctx, "Mounting panel", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, 880_011, ui));
    assert_eq!(kit.session.prj.pages[1].regions.iter().find(|r| r.id == 880_011).unwrap().kind(), "mounting_panel");
    kit.one_step();
}

/// The demo project with a definition point and a cable definition on its first cabled wire and their ids.
fn with_definitions() -> (PropertiesKit, u64, u64) {
    let mut prj = openecraft_core::sample::demo_project();
    let pi = prj.pages.iter().position(|pg| pg.wires.iter().any(|w| !w.cable.is_empty())).expect("a cabled wire");
    let pg = &mut prj.pages[pi];
    let w = pg.wires.iter().find(|w| !w.cable.is_empty()).unwrap().clone();
    let mid = p((w.a.x + w.b.x) / 2.0, (w.a.y + w.b.y) / 2.0);
    let mut cd = ConnDef { id: 880_020, pos: mid, color: "BU".into(), ..Default::default() };
    cd.bind(&pg.wires);
    pg.conn_defs.push(cd);
    let mut def = CableDef { id: 880_021, a: mid - p(2.0, 2.0), b: mid + p(2.0, 2.0), ..Default::default() };
    def.set_cable(w.cable.clone());
    pg.cable_defs.push(def);
    pg.junctions.push(Junction { id: 880_022, pos: p(60.0, 60.0), kind: JunctionKind::Tee, ..Default::default() });
    (PropertiesKit::new(prj, pi), 880_020, 880_021)
}

/// F06.9: what is chosen counts for the tools of the other connection symbols too; nothing changes in the project.
#[test]
fn the_symbol_tools_draw_dots_from_the_choice_in_their_properties() {
    use openecraft_canvas::editor::Tool;
    let mut kit = kit(|_| {});
    let rev = kit.session.history.rev;
    kit.editor.set_tool(Tool::Junction(JunctionKind::Tee));
    let ctx = egui::Context::default();
    click(&ctx, "Dot", egui::Modifiers::NONE, &mut |ui| kit.state().junction_tool_properties(ui));
    assert!(kit.editor.symbol_proto.dot);
    kit.editor.set_tool(Tool::Junction(JunctionKind::Bridge));
    assert!(kit.editor.symbol_proto.dot);
    kit.editor.set_tool(Tool::Junction(JunctionKind::Corner));
    assert!(!kit.editor.symbol_proto.dot, "a corner has none");
    assert_eq!(kit.session.history.rev, rev);
}

#[test]
fn the_definitions_and_the_connection_symbols_are_edited_without_the_window() {
    let (mut kit, point, line) = with_definitions();
    let rev = kit.session.history.rev;
    let ctx = egui::Context::default();
    let out = click(&ctx, "Apply to the connection", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, point, ui));
    assert!(out.messages.is_empty());
    assert_eq!(kit.session.history.rev, rev + 1, "a click is a step of its own");
    let ctx = egui::Context::default();
    click(&ctx, "Dot", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, 880_022, ui));
    kit.one_step();
    // What the window does it is asked for: nothing changes.
    let rev = kit.session.history.rev;
    let cable = kit.session.prj.pages[kit.session.page].cable_defs.iter().find(|c| c.id == line).map(|c| c.cable.clone()).unwrap();
    let cable = kit.session.prj.cable(&cable).unwrap().id;
    let ctx = egui::Context::default();
    let out = click(&ctx, "Rename cable…", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, line, ui));
    assert_eq!(out.rename_cable, Some(cable));
    let out = click(&ctx, "Align core labels…", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, line, ui));
    assert!(out.align_core_labels && out.rename_cable.is_none());
    assert_eq!((kit.session.history.rev, kit.session.has_open_ops()), (rev, false));
}

/// Regression: a planned definition point names the connection it plans, also when an end is gone.
#[test]
fn a_planned_point_names_the_two_ends_of_its_connection() {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 900, sym: "lamp".into(), tag: "-H1".into(), ..Default::default() });
    let cd = ConnDef { id: 901, from: Some(conndef::PinKey(900, 0)), to: Some(conndef::PinKey(77, 1)), ..Default::default() };
    let ends = planned_ends(&prj, &cd).unwrap();
    assert!(ends.contains("-H1") && ends.ends_with("– 77:1"), "{ends}");
    assert_eq!(planned_ends(&prj, &ConnDef { line: 5, ..cd }), None);
}

/// A size typed in the panel is a text changed at the symbol: placing the arrangement again keeps it.
#[test]
fn a_size_changed_in_the_panel_stays_when_the_arrangement_is_placed_again() {
    let mut prj = openecraft_core::sample::demo_project();
    let entry = |key: &str, size: f32| PlacedProp { key: key.into(), size, ..Default::default() };
    let scheme = openecraft_core::model::props::Scheme { name: "Mine".into(), entries: vec![entry("device.description", 3.3), entry("device.parts", 5.5)], ..Default::default() };
    props::define_scheme(&mut prj, scheme).unwrap();
    let pi = prj.pages.iter().position(|pg| pg.is_editable() && pg.symbols.iter().any(|s| !s.tag.is_empty())).unwrap();
    let si = prj.pages[pi].symbols.iter().position(|s| !s.tag.is_empty()).unwrap();
    let id = prj.pages[pi].symbols[si].id;
    props::apply_to(&mut prj, "Mine", &[id]).unwrap();
    let mut kit = PropertiesKit::new(prj, pi);
    let ctx = egui::Context::default();
    let mut draw = |ui: &mut egui::Ui| kit.state().placement_properties(ui, pi, si);
    // The unit is a text of its own.
    click(&ctx, "3.3", egui::Modifiers::NONE, &mut draw);
    frame(&ctx, Vec::new(), &mut draw);
    frame(&ctx, vec![egui::Event::Text("4.4".into())], &mut draw);
    let enter = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    frame(&ctx, vec![enter], &mut draw);
    let texts = |prj: &Project| prj.pages[pi].symbols[si].props.iter().map(|pp| (pp.size, pp.local)).collect::<Vec<_>>();
    assert_eq!(texts(&kit.session.prj), [(4.4, true), (5.5, false)]);
    let mut prj = Project::clone(&kit.session.prj);
    assert_eq!(props::reapply(&mut prj, "Mine"), 1);
    assert_eq!(texts(&prj), [(4.4, true), (5.5, false)]);
}

/// The definition `id` on the page shown and its cable.
fn definition(kit: &PropertiesKit, id: u64) -> (CableDef, Cable) {
    let def = kit.session.prj.pages[kit.session.page].cable_defs.iter().find(|c| c.id == id).unwrap().clone();
    let cable = kit.session.prj.cable(&def.cable).unwrap().clone();
    (def, cable)
}

#[test]
fn a_cable_definition_takes_the_part_of_its_cable_in_its_properties() {
    let (mut kit, _, line) = with_definitions();
    let part = openecraft_core::parts::Part { number: "CABLE.7X1".into(), description: "Cable of the test".into(), manufacturer: "Maker".into(), group: "Cables".into(), ..Default::default() };
    kit.parts_db = openecraft_core::parts::PartsDb::new(vec![part]);
    let rev = kit.session.history.rev;
    let ctx = egui::Context::default();
    // After "Rename cable…" and "Align core labels…".
    click_nth(&ctx, "…", 2, egui::PointerButton::Primary, egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, line, ui));
    let out = click(&ctx, "CABLE.7X1", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, line, ui));
    assert!(out.messages.is_empty());
    assert_eq!(definition(&kit, line).1.part, "CABLE.7X1");
    assert_eq!(kit.session.history.rev, rev + 1, "one step");
    let (_, texts) = frame(&ctx, Vec::new(), &mut |ui| graphic(&mut kit, line, ui));
    assert!(texts.iter().any(|t| t.0 == "Maker") && texts.iter().any(|t| t.0 == "Cable of the test"), "{texts:?}");
    kit.session.undo();
    assert_ne!(definition(&kit, line).1.part, "CABLE.7X1");
}

#[test]
fn a_cable_definition_chooses_what_it_shows() {
    let (kit, _, line) = with_definitions();
    let (mut prj, page) = (Project::clone(&kit.session.prj), kit.session.page);
    // One property, so that there is one button of each kind.
    prj.pages[page].cable_defs.iter_mut().find(|c| c.id == line).unwrap().show(vec!["cable.type".into()]);
    let mut kit = PropertiesKit::new(prj, page);
    let ctx = egui::Context::default();
    let rev = kit.session.history.rev;
    click_icon(&ctx, "Remove", &mut |ui| graphic(&mut kit, line, ui));
    assert!(definition(&kit, line).0.shown_keys().is_empty());
    click(&ctx, "Default", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, line, ui));
    assert_eq!(definition(&kit, line).0.shown, None);
    assert_eq!(kit.session.history.rev, rev + 2, "each click is a step");
    kit.session.undo();
    kit.session.undo();
    assert_eq!(definition(&kit, line).0.shown_keys(), ["cable.type"]);
}

#[test]
fn a_moved_shield_goes_back_to_its_line_by_a_click() {
    let (mut kit, _, line) = with_definitions();
    let mut prj = Project::clone(&kit.session.prj);
    let page = kit.session.page;
    let def = prj.pages[page].cable_defs.iter_mut().find(|c| c.id == line).unwrap();
    (def.shield, def.shield_offset) = (true, p(0.0, 12.0));
    kit = PropertiesKit::new(prj, page);
    let rev = kit.session.history.rev;
    let ctx = egui::Context::default();
    click(&ctx, "Reset shield position", egui::Modifiers::NONE, &mut |ui| graphic(&mut kit, line, ui));
    assert_eq!((definition(&kit, line).0.shield_offset, kit.session.history.rev), (Default::default(), rev + 1));
}
