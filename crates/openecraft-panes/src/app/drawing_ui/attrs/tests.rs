use super::*;
use crate::app::properties_panel::{properties_pane, PropertiesOut};
use crate::app::testkit::{click, click_nth, frame, PropertiesKit};
use openecraft_core::geom::p;
use openecraft_core::model::{Junction, ShapeKind, TeeDir, TextItem, Wire};
use openecraft_core::symbols::Anchor;

const RED: Option<[u8; 3]> = Some([255, 0, 0]);

/// A page with two T-junctions (901, 902), a crossing (903), a wire (904), two lines (905, 906), a rectangle (907), two
/// texts (908, 909) and two more wires (910, 911).
fn kit(selection: &[u64]) -> PropertiesKit {
    let mut prj = openecraft_core::model::Project::default();
    let mut pg = Page::default();
    pg.id = 100;
    pg.junctions = vec![
        Junction { id: 901, pos: p(40.0, 40.0), kind: JunctionKind::Tee, dir: TeeDir::Down, variant: 3, dot: false },
        Junction { id: 902, pos: p(80.0, 40.0), kind: JunctionKind::Tee, dir: TeeDir::Up, variant: 1, dot: true },
        Junction { id: 903, pos: p(120.0, 40.0), kind: JunctionKind::Crossing, dir: TeeDir::Up, variant: 1, dot: false },
    ];
    let wire = |id, y, color: &str| Wire { id, a: p(40.0, y), b: p(80.0, y), color: color.into(), wire_type: "H07V-K".into(), ..Default::default() };
    pg.wires = vec![wire(904, 40.0, ""), wire(910, 60.0, "BK"), wire(911, 70.0, "BU")];
    let shape = |id, kind, color| Shape { id, kind, pts: vec![p(10.0, 100.0), p(30.0, 110.0)], color, ..Default::default() };
    *pg.graphics_mut().shapes_mut() = vec![shape(905, ShapeKind::Line, RED), shape(906, ShapeKind::Line, None), shape(907, ShapeKind::Rect, None)];
    let text = |id, text: &str, size| TextItem { id, text: text.into(), size, pos: p(10.0, 150.0), align: Anchor::Left, ..Default::default() };
    pg.texts = vec![text(908, "One", 2.5), text(909, "Two", 5.0)];
    prj.pages.push(pg);
    let page = prj.pages.len() - 1;
    let mut kit = PropertiesKit::new(prj, page);
    kit.editor.selection = selection.iter().copied().collect();
    kit
}

fn pane(kit: &mut PropertiesKit, ui: &mut egui::Ui) -> PropertiesOut {
    let idx = kit.session.index.clone();
    properties_pane(kit.state(), &idx, ui)
}

fn page(kit: &PropertiesKit) -> &Page {
    &kit.session.prj.pages[kit.session.page]
}

const NONE: egui::Modifiers = egui::Modifiers::NONE;

#[test]
fn showing_a_selection_changes_nothing() {
    for ids in [&[901, 902][..], &[901, 903], &[905, 906, 907], &[908, 909], &[905, 908], &[901, 902, 903, 904, 905, 906, 907, 908, 909], &[901], &[903], &[905], &[907], &[908]] {
        let mut kit = kit(ids);
        let (before, ctx) = (page(&kit).clone(), egui::Context::default());
        for _ in 0..3 {
            frame(&ctx, Vec::new(), &mut |ui| pane(&mut kit, ui));
        }
        assert_eq!(*page(&kit), before, "{ids:?}");
        assert!(!kit.session.has_open_ops(), "{ids:?}");
    }
}

#[test]
fn the_t_junctions_of_a_mixed_selection_are_changed_alone() {
    let mut kit = kit(&[901, 902, 903, 904, 905, 908]);
    let (before, ctx) = (page(&kit).clone(), egui::Context::default());
    click(&ctx, "All (6)", NONE, &mut |ui| pane(&mut kit, ui));
    click(&ctx, "T-junction (2)", NONE, &mut |ui| pane(&mut kit, ui));
    // The direction is the first row that differs.
    click(&ctx, "(several)", NONE, &mut |ui| pane(&mut kit, ui));
    click(&ctx, junctions::side(TeeDir::Left), NONE, &mut |ui| pane(&mut kit, ui));
    let now = page(&kit).clone();
    assert_eq!(now.junctions.iter().map(|j| (j.dir, j.variant, j.dot)).collect::<Vec<_>>(), [(TeeDir::Left, 3, false), (TeeDir::Left, 1, true), (TeeDir::Up, 1, false)]);
    assert_eq!((&now.wires, &now.texts), (&before.wires, &before.texts));
    assert_eq!(kit.editor.selection.len(), 6, "the selection stays");
    kit.one_step();
}

#[test]
fn a_routing_is_given_to_several_t_junctions_in_one_step() {
    let mut kit = kit(&[901, 902]);
    let (rev, before) = (kit.session.history.rev, page(&kit).clone());
    let objects = objects(page(&kit), &kit.editor.selection).unwrap();
    let chosen = [routing(&Junction { kind: JunctionKind::Tee, variant: 4, ..Default::default() })];
    let changed = objects.into_iter().map(|a| {
        let mut b = a.clone();
        visit(&mut b, &On::default(), &mut take_from(&chosen));
        (a, b)
    });
    let step = Step::Several { page: kit.session.page, routing: true, objects: changed.collect() };
    kit.state().drawing_steps(vec![step]);
    let now: Vec<_> = page(&kit).junctions.iter().map(|j| (j.dir, j.variant, j.dot)).collect();
    assert_eq!(now, [(TeeDir::Down, 4, false), (TeeDir::Up, 4, true), (TeeDir::Up, 1, false)], "each keeps its direction and its dot");
    assert_eq!(kit.session.history.rev, rev + 1);
    kit.session.undo();
    assert_eq!(page(&kit).junctions, before.junctions);
}

#[test]
fn texts_and_lines_share_their_layer_and_colour_only() {
    let kit = kit(&[]);
    let of = |ids: &[u64]| {
        let objects = objects(page(&kit), &ids.iter().copied().collect()).unwrap();
        common(objects.into_iter().map(|mut o| collect(|f| visit(&mut o, &On::default(), f)))).into_iter().map(|s| (s.attr, s.varies)).collect::<Vec<_>>()
    };
    assert_eq!(of(&[906, 908]), [(Attr::Color(None), false), (Attr::Layer(String::new()), false)]);
    assert!(of(&[905, 906]).contains(&(Attr::Color(RED), true)));
    assert!(of(&[907]).contains(&(Attr::Fill(false), false)) && !of(&[905, 907]).iter().any(|(a, _)| matches!(a, Attr::Fill(_))), "a line has no fill");
    assert_eq!(of(&[901, 903]), [(Attr::Dot(false), false)]);
    assert!(of(&[904, 905]).is_empty(), "a wire and a line share nothing");
}

#[test]
fn a_line_type_goes_to_all_selected_graphics() {
    let mut kit = kit(&[905, 906, 907]);
    let ctx = egui::Context::default();
    // After the line width, which comes from the layer too.
    click_nth(&ctx, "From the layer", 1, egui::PointerButton::Primary, NONE, &mut |ui| pane(&mut kit, ui));
    click_nth(&ctx, "Dashed", 0, egui::PointerButton::Primary, NONE, &mut |ui| pane(&mut kit, ui));
    let graphics = page(&kit).graphics_ready().unwrap();
    assert!(graphics.shapes().iter().all(|s| graphics::shape_line_type_key(s) == "dashed"));
    assert_eq!(graphics.shapes()[0].color, RED, "what differs stays");
    kit.one_step();
}

#[test]
fn wires_take_the_same_way_as_everything_else() {
    let mut kit = kit(&[910, 911]);
    let ctx = egui::Context::default();
    let (_, texts) = frame(&ctx, Vec::new(), &mut |ui| pane(&mut kit, ui));
    assert_eq!(texts.iter().filter(|(t, _)| t == "(several)").count(), 1, "only the colour differs: {texts:?}");
    let objects = objects(page(&kit), &kit.editor.selection).unwrap();
    let chosen = [Attr::CrossSection("1.5".into())];
    let changed = objects.into_iter().map(|a| {
        let mut b = a.clone();
        visit(&mut b, &On::default(), &mut take_from(&chosen));
        (a, b)
    });
    let step = Step::Several { page: kit.session.page, routing: false, objects: changed.collect() };
    kit.state().drawing_steps(vec![step]);
    let now: Vec<_> = page(&kit).wires.iter().map(|w| (w.color.as_str(), w.cross_section.as_str())).collect();
    assert_eq!(now, [("", ""), ("BK", "1.5"), ("BU", "1.5")]);
    kit.one_step();
}

#[test]
fn only_actions_all_objects_have_are_offered() {
    let kit = kit(&[]);
    let of = |ids: &[u64]| common_actions(&objects(page(&kit), &ids.iter().copied().collect()).unwrap());
    assert_eq!(of(&[910, 911]), [Action::Cable, Action::Harness]);
    assert!(of(&[901, 910]).is_empty() && of(&[905]).is_empty() && common_actions(&[]).is_empty());
}

#[test]
fn closed_shapes_take_a_fill_colour_and_can_lose_their_outline() {
    let kit = kit(&[]);
    let mut shape = objects(page(&kit), &[907].into()).unwrap().remove(0);
    let chosen = [Attr::Fill(true), Attr::FillColor(RED), Attr::Stroke(false)];
    visit(&mut shape, &On::default(), &mut take_from(&chosen));
    let Object::Shape(s) = &shape else { panic!() };
    assert_eq!((s.fill, s.fill_color, s.no_stroke), (true, RED, true));
    let shown = collect(|f| visit(&mut shape, &On::default(), f));
    assert!(chosen.iter().all(|a| shown.contains(a)), "{shown:?}");
}

/// `shape` with the attributes `chosen` on a page with the scale 1:10 and the base point (100, 50).
fn with(shape: &Shape, chosen: &[Attr]) -> Shape {
    let mut object = Object::Shape(Box::new(shape.clone()));
    visit(&mut object, &On { origin: p(100.0, 50.0), scale: 10.0, ..Default::default() }, &mut take_from(chosen));
    let Object::Shape(s) = object else { panic!() };
    *s
}

#[test]
fn one_coordinate_or_size_is_given_and_the_other_stays() {
    let line = |a, b| Shape { kind: ShapeKind::Line, a, b, ..Default::default() };
    let (one, two) = (line(p(110.0, 60.0), p(140.0, 60.0)), line(p(120.0, 80.0), p(120.0, 90.0)));
    let start = [Attr::X(Spot::Start, 5.0)];
    assert_eq!((with(&one, &start).a, with(&one, &start).b), (p(105.0, 60.0), p(140.0, 60.0)));
    assert_eq!((with(&two, &start).a, with(&two, &start).b), (p(105.0, 80.0), p(120.0, 90.0)));
    assert_eq!(with(&two, &[Attr::Y(Spot::End, 10.0)]).b, p(120.0, 60.0));
    // 200 mm at 1:10 are 20 mm on the page; the start and the direction stay.
    let length = [Attr::Length(200.0)];
    assert_eq!((with(&one, &length).b, with(&two, &length).b), (p(130.0, 60.0), p(120.0, 100.0)));
    let rect = Shape { kind: ShapeKind::Rect, a: p(110.0, 60.0), b: p(130.0, 70.0), ..Default::default() };
    let wide = with(&rect, &[Attr::Width(300.0)]);
    assert_eq!((wide.a, wide.b), (p(110.0, 60.0), p(140.0, 70.0)));
    let moved = with(&rect, &[Attr::X(Spot::Position, 0.0)]);
    assert_eq!((moved.a, moved.b), (p(100.0, 60.0), p(120.0, 70.0)));
    let circle = Shape { kind: ShapeKind::Circle, a: p(110.0, 60.0), b: p(115.0, 60.0), ..Default::default() };
    let circle = with(&circle, &[Attr::X(Spot::Centre, 20.0), Attr::Radius(80.0)]);
    assert_eq!((circle.a, circle.a.dist(circle.b)), (p(120.0, 60.0), 8.0));
    let arc = Shape { kind: ShapeKind::Arc, a: p(110.0, 60.0), b: p(120.0, 60.0), sweep: 90.0, ..Default::default() };
    let turned = graphics::segments::arc_angles(&with(&arc, &[Attr::EndAngle(180.0)])).unwrap();
    assert!((turned.0 - graphics::segments::arc_angles(&arc).unwrap().0).abs() < 0.01 && (turned.1 - 180.0).abs() < 0.01, "{turned:?}");
    for s in [one, two, rect, arc] {
        assert_eq!(with(&s, &[]), s);
    }
}

#[test]
fn a_text_is_limited_to_a_language_like_any_other_attribute() {
    use openecraft_core::model::arrangement::PropLanguages;
    let mut object = Object::Text(Default::default());
    let german = PropLanguages::One("de".into());
    visit(&mut object, &On::default(), &mut take_from(&[Attr::Languages(german.clone())]));
    assert!(matches!(&object, Object::Text(t) if t.languages == german));
}

#[test]
fn symbols_are_told_apart_and_show_only_what_all_of_them_have() {
    let mut kit = kit(&[921, 922, 923]);
    let page = kit.session.page;
    let mut prj = kit.session.prj.clone();
    let symbol = |id, sym: &str, x| SymbolInst { id, sym: sym.into(), pos: p(x, 200.0), label: "L1".into(), pins: vec![String::new(); 2], ..Default::default() };
    prj.pages[page].symbols = vec![symbol(921, "coil", 20.0), symbol(922, "intr", 60.0), symbol(923, "intr", 90.0)];
    let found = kinds(&prj, &prj.pages[page], &[921, 922, 923].into());
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[Func::Interruption.title()], [922, 923]);
    let selection = kit.editor.selection.clone();
    kit = PropertiesKit::new(prj, page);
    kit.editor.selection = selection;
    let ctx = egui::Context::default();
    let shows = |kit: &mut PropertiesKit, text: &str| frame(&ctx, Vec::new(), &mut |ui| _ = pane(kit, ui)).1.iter().any(|(t, _)| t == text);
    let direction = "Incoming";
    // A coil has no direction; the points alone have.
    assert!(!shows(&mut kit, direction));
    kit.editor.selection = [922, 923].into();
    assert!(shows(&mut kit, direction));
}

// The layers of the context menu (#2707).

/// The kit with the layers `Lane`, `Hidden` and `Locked`, a dimension (912) and an image (913).
fn layers_kit(selection: &[u64]) -> PropertiesKit {
    use openecraft_core::graphics::Layer;
    use openecraft_core::model::{Dimension, ImageItem};
    let mut prj = openecraft_core::model::Project::clone(&kit(&[]).session.prj);
    prj.layers = vec![Layer::new("Lane"), Layer { visible: false, ..Layer::new("Hidden") }, Layer { locked: true, ..Layer::new("Locked") }];
    let page = prj.pages.len() - 1;
    prj.pages[page].graphics_mut().dimensions_mut().push(Dimension { id: 912, a: p(10.0, 10.0), b: p(50.0, 10.0), ..Default::default() });
    prj.pages[page].graphics_mut().images_mut().push(ImageItem { id: 913, a: p(10.0, 10.0), b: p(30.0, 20.0), px: [20, 10], ..Default::default() });
    let mut kit = PropertiesKit::new(prj, page);
    kit.editor.selection = selection.iter().copied().collect();
    kit
}

fn choose(kit: &PropertiesKit, name: &str) -> Option<String> {
    let current = super::super::selected_layers(page(kit), &kit.editor.selection);
    click(&egui::Context::default(), name, NONE, &mut |ui| super::super::layer_choices(ui, &kit.session.prj, &current))
}

#[test]
fn a_layer_goes_to_every_selected_item_that_is_on_one_in_one_step() {
    // A junction and a wire are on no layer.
    let mut kit = layers_kit(&[901, 904, 905, 907, 908, 912, 913]);
    let before = page(&kit).clone();
    let layer = choose(&kit, "Lane").unwrap();
    let step = layer_step(&kit.session.prj, kit.session.page, &kit.editor.selection, &layer).unwrap();
    kit.state().drawing_steps(vec![step]);
    let on = |id| graphics::item_layer(page(&kit), id).map(String::from);
    assert!([905, 907, 908, 912, 913].iter().all(|id| on(*id).as_deref() == Some("Lane")));
    assert!([906, 909].iter().all(|id| on(*id).as_deref() == Some("")), "not selected");
    assert_eq!((&page(&kit).junctions, &page(&kit).wires), (&before.junctions, &before.wires));
    // Nothing but the layer changed.
    let mut rest = page(&kit).clone();
    rest.texts.iter_mut().for_each(|t| t.layer.clear());
    rest.graphics_mut().shapes_mut().iter_mut().for_each(|s| s.layer.clear());
    rest.graphics_mut().dimensions_mut().iter_mut().for_each(|d| d.layer.clear());
    rest.graphics_mut().images_mut().iter_mut().for_each(|i| i.layer.clear());
    assert_eq!(rest, before);
    // The layer they are on already is no step, and items without a layer have none.
    assert!(layer_step(&kit.session.prj, kit.session.page, &kit.editor.selection, "Lane").is_none());
    assert!(super::super::selected_layers(page(&kit), &[901, 904].into()).is_empty());
    kit.one_step();
}

#[test]
fn a_hidden_or_locked_layer_cannot_be_chosen_in_the_menu() {
    let kit = layers_kit(&[908]);
    assert_eq!(choose(&kit, "(default)").as_deref(), Some(""));
    assert_eq!((choose(&kit, "Hidden"), choose(&kit, "Locked")), (None, None));
}

#[test]
fn the_check_mark_is_at_the_layer_all_selected_items_are_on() {
    let kit = layers_kit(&[]);
    let marks = |current: &[&str]| {
        let current = current.iter().map(|l| l.to_string()).collect();
        let ctx = egui::Context::default();
        let mut marks = 0;
        for _ in 0..3 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 900.))), ..Default::default() };
            let out = ctx.run_ui(input, |ui| _ = super::super::layer_choices(ui, &kit.session.prj, &current));
            marks = out.shapes.iter().filter(|s| matches!(s.shape, egui::Shape::Path(_))).count();
            out.drop_without_applying_deltas();
        }
        marks
    };
    assert_eq!((marks(&["Lane"]), marks(&[""]), marks(&["", "Lane"])), (1, 1, 0));
}

#[test]
fn a_menu_of_very_many_layers_scrolls() {
    let layers = (0..300).map(|i| openecraft_core::graphics::Layer::new(&format!("L{i}"))).collect();
    let prj = openecraft_core::model::Project { layers, ..Default::default() };
    let ctx = egui::Context::default();
    let height = |ui: &mut egui::Ui| ui.scope(|ui| super::super::layer_choices(ui, &prj, &BTreeSet::new())).response.rect.height();
    frame(&ctx, Vec::new(), &mut |ui| height(ui));
    let (height, _) = frame(&ctx, Vec::new(), &mut |ui| height(ui));
    assert!(height <= 420.0, "{height}");
}
