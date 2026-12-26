use super::*;
use openecraft_core::geom::p;
use openecraft_core::symlib::UserPin;

const RED: Option<[u8; 3]> = Some([255, 0, 0]);
const BLUE: Option<[u8; 3]> = Some([0, 0, 255]);

fn line(x: f32, dashed: bool) -> Prim {
    Prim::Line { a: p(x, 0.0), b: p(x + 3.0, 0.0), dashed, color: None, width: 0.0 }
}

fn circle(fill: bool, paint: Paint) -> Prim {
    Prim::Circle { c: p(0.0, 0.0), r: 1.0, fill, color: RED, width: 0.0, dashed: false, paint }
}

fn rect() -> Prim {
    Prim::Poly { pts: vec![p(0.0, 0.0), p(4.0, 0.0), p(4.0, 2.0), p(0.0, 2.0)], closed: true, fill: false, color: None, width: 0.0, dashed: false, paint: Paint::default() }
}

fn text(text: &str, size: f32) -> Prim {
    Prim::Text { pos: p(0.0, 0.0), text: text.into(), size, anchor: Anchor::Left, angle: None, color: None, width_factor: 1.0 }
}

fn symbol(prims: Vec<Prim>) -> UserSymbol {
    UserSymbol { prims, pins: vec![UserPin::default(), UserPin::default()], ..Default::default() }
}

fn all(u: &UserSymbol) -> Vec<Hit> {
    (0..u.prims.len()).map(Hit::Prim).collect()
}

#[test]
fn a_selection_has_the_attributes_all_its_elements_have() {
    let of = |prims: Vec<Prim>| {
        let mut u = symbol(prims);
        let group = all(&u);
        shared(&mut u, &group)
    };
    let outline = [Attr::Color(None), Attr::LineWidth(0.0), Attr::Dashed(true)];
    assert_eq!(of(vec![line(0.0, true), rect()]), outline, "a line has no fill");
    assert_eq!(of(vec![line(0.0, true), line(9.0, false)]), [&[Attr::Length(3.0)], &outline[..]].concat(), "with the values of the first");
    let shapes = of(vec![rect(), circle(true, Paint::default())]);
    assert_eq!(shapes, [Attr::Stroke(true), Attr::Color(None), Attr::LineWidth(0.0), Attr::Dashed(false), Attr::Fill(false), Attr::FillColor(None)]);
    assert_eq!(of(vec![text("A", 2.0), text("B", 3.0)]), [Attr::Text("A".into()), Attr::TextSize(2.0), Attr::TextWidth(1.0), Attr::Align(Anchor::Left), Attr::Angle(0.0), Attr::Color(None)]);
    let field = Prim::Field { kind: FieldKind::Tag, pos: p(0.0, 0.0), size: 2.2, anchor: Anchor::Left, angle: None };
    assert_eq!(of(vec![text("A", 2.0), field]), [Attr::TextSize(2.0), Attr::Align(Anchor::Left), Attr::Angle(0.0)]);
    assert_eq!(of(vec![text("A", 2.0), line(0.0, false), rect()]), [Attr::Color(None)]);

    let mut u = symbol(vec![line(0.0, false)]);
    assert_eq!(shared(&mut u, &[Hit::Pin(0), Hit::Pin(1)]).len(), 3);
    assert!(shared(&mut u, &[Hit::Pin(0), Hit::Prim(0)]).is_empty(), "a line and a connection point have nothing in common");
    assert!(shared(&mut u, &[]).is_empty());
}

#[test]
fn a_change_goes_to_the_whole_selection_and_leaves_the_rest() {
    let mut u = symbol(vec![text("A", 2.0), text("B", 3.0), line(0.0, true)]);
    set(&mut u, &[Hit::Prim(0), Hit::Prim(1), Hit::Prim(2)], &[Attr::Color(BLUE)]);
    set(&mut u, &[Hit::Prim(0), Hit::Prim(1)], &[Attr::Angle(90.0), Attr::TextWidth(0.8)]);
    for (i, (name, height)) in [("A", 2.0), ("B", 3.0)].into_iter().enumerate() {
        assert_eq!(u.prims[i], Prim::Text { pos: p(0.0, 0.0), text: name.into(), size: height, anchor: Anchor::Left, angle: Some(90.0), color: BLUE, width_factor: 0.8 });
    }
    assert_eq!(u.prims[2], Prim::Line { a: p(0.0, 0.0), b: p(3.0, 0.0), dashed: true, color: BLUE, width: 0.0 });

    set(&mut u, &[Hit::Pin(0), Hit::Pin(1)], &[Attr::Directions(1), Attr::Side(Some(LabelSide::ALL[0]))]);
    assert_eq!((u.pin_directions.len(), u.pin_label_sides.len()), (2, 2));
    set(&mut u, &[Hit::Pin(0)], &[Attr::Directions(15), Attr::Side(None)]);
    assert_eq!((u.pin_directions.len(), u.pin_label_sides.len()), (1, 1), "the default is not stored");
}

#[test]
fn reading_the_attributes_changes_nothing() {
    let mut u = symbol(vec![text("A", 2.0), line(0.0, true), rect(), circle(true, Paint { fill_color: BLUE, no_stroke: true })]);
    let before = u.clone();
    for hit in all(&u).into_iter().chain([Hit::Pin(0)]) {
        let attrs = shared(&mut u, &[hit]);
        set(&mut u, &[hit], &attrs);
    }
    assert_eq!(u, before);
}

#[test]
fn a_shape_without_its_fill_shows_its_outline_again() {
    let mut u = symbol(vec![circle(true, Paint { fill_color: BLUE, no_stroke: true })]);
    set(&mut u, &[Hit::Prim(0)], &[Attr::Fill(false)]);
    assert_eq!(u.prims[0], circle(false, Paint { fill_color: BLUE, no_stroke: false }));
}

#[test]
fn the_size_of_a_selection_is_set_on_each() {
    let mut u = symbol(vec![rect(), rect(), line(0.0, false), line(10.0, false)]);
    set(&mut u, &[Hit::Prim(0), Hit::Prim(1)], &[Attr::Width(8.0)]);
    set(&mut u, &[Hit::Prim(2), Hit::Prim(3)], &[Attr::Length(5.0)]);
    let shapes = shared(&mut u, &[Hit::Prim(1)]);
    assert!(shapes.contains(&Attr::Width(8.0)) && shapes.contains(&Attr::Height(2.0)), "{shapes:?}");
    assert_eq!(u.prims[3], Prim::Line { a: p(10.0, 0.0), b: p(15.0, 0.0), dashed: false, color: None, width: 0.0 });
}

#[test]
fn the_pen_gives_a_graphic_the_attributes_it_has() {
    let pen = Pen(vec![Attr::Stroke(false), Attr::Color(RED), Attr::LineWidth(0.5), Attr::Dashed(true), Attr::Fill(true), Attr::FillColor(BLUE)]);
    let drawn = Prim::Circle { c: p(0.0, 0.0), r: 1.0, fill: true, color: RED, width: 0.5, dashed: true, paint: Paint { fill_color: BLUE, no_stroke: true } };
    assert_eq!(pen.draw(circle(false, Paint::default())), drawn);
    assert_eq!(pen.draw(line(0.0, false)), Prim::Line { a: p(0.0, 0.0), b: p(3.0, 0.0), dashed: true, color: RED, width: 0.5 });
    let pts = vec![p(0.0, 0.0), p(4.0, 0.0), p(4.0, 4.0)];
    let open = |color, width, dashed| Prim::Poly { pts: pts.clone(), closed: false, fill: false, color, width, dashed, paint: Paint::default() };
    assert_eq!(pen.draw(open(None, 0.0, false)), open(RED, 0.5, true), "an open line is not filled");
}

#[test]
fn the_default_width_of_a_path_is_written_out() {
    let path = |width| Prim::Path { pts: vec![p(0.0, 0.0), p(1.0, 1.0)], closed: false, fill: false, color: None, width, dashed: false, paint: Paint::default() };
    let mut u = symbol(vec![path(0.7), line(0.0, false)]);
    set(&mut u, &[Hit::Prim(0), Hit::Prim(1)], &[Attr::LineWidth(0.0)]);
    assert_eq!(u.prims, [path(render::SYMBOL_W), line(0.0, false)]);
}

#[test]
fn the_panel_draws_every_kind_of_element_and_changes_nothing() {
    let pts = vec![p(0.0, 0.0), p(1.0, 1.0)];
    let mut before = symbol(vec![
        text("A", 2.0),
        line(0.0, true),
        rect(),
        circle(true, Paint { fill_color: BLUE, no_stroke: true }),
        Prim::Path { pts, closed: false, fill: false, color: RED, width: 0.7, dashed: true, paint: Paint::default() },
        Prim::Field { kind: FieldKind::Tag, pos: p(0.0, 0.0), size: 2.2, anchor: Anchor::Left, angle: None },
        Prim::PropertyBlock(openecraft_core::symbols::PropertyBlock {
            rows: vec![openecraft_core::symbols::BlockRow::Text("B".into())],
            pos: p(0.0, 0.0),
            step: p(0.0, 3.0),
            size: 2.5,
            anchor: Anchor::Left,
            angle: 0.0,
            align: BlockAlign::Start,
            color: None,
        }),
    ]);
    before.pins = vec![UserPin { pos: p(4.0, 8.0), ..Default::default() }];
    let prj = openecraft_core::model::Project::default();
    let single = all(&before).into_iter().chain([Hit::Pin(0)]).map(|hit| vec![hit]);
    for group in single.chain([all(&before), vec![Hit::Prim(1), Hit::Prim(2)]]) {
        let mut u = before.clone();
        let mut se = super::super::SymbolEditor { hit: group.first().copied(), group: group.clone(), ..Default::default() };
        assert!(se.shows_elements());
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            assert!(super::super::element_properties(ui, &prj, &mut se, &mut u).is_none());
        });
        out.textures_delta.clear();
        assert_eq!(u, before, "{group:?}");
    }
    assert!(!super::super::SymbolEditor::default().shows_elements(), "nothing selected: the symbol");
}
