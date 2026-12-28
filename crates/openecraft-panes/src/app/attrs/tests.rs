use super::super::testkit::{click, frame};
use super::*;

const RED: Option<[u8; 3]> = Some([255, 0, 0]);
const BLUE: Option<[u8; 3]> = Some([0, 0, 255]);

#[test]
fn a_selection_has_what_all_have_and_says_what_differs() {
    let line = |color, width| vec![Attr::Color(color), Attr::LineWidth(width), Attr::Layer("A".into())];
    let shared = common([line(RED, 0.5), line(BLUE, 0.5), line(RED, 0.5)]);
    let of = |attr, varies| Shared { attr, varies };
    assert_eq!(shared, [of(Attr::Color(RED), true), of(Attr::LineWidth(0.5), false), of(Attr::Layer("A".into()), false)]);
    let text = vec![Attr::Text("K1".into()), Attr::Color(RED), Attr::Layer("B".into())];
    assert_eq!(common([line(RED, 0.5), text]), [of(Attr::Color(RED), false), of(Attr::Layer("A".into()), true)]);
    assert!(common([]).is_empty());
    // The variants of two kinds of connection symbols are not the same attribute.
    let of = |kind| vec![routing(&Junction { kind, variant: 1, ..Default::default() })];
    assert_eq!(common([of(JunctionKind::Tee), of(JunctionKind::Tee)]).len(), 1);
    assert!(common([of(JunctionKind::Tee), of(JunctionKind::Crossing)]).is_empty());
}

#[test]
fn drawing_different_values_chooses_none() {
    let mut attrs: Vec<Shared> = [
        Attr::Text("K1".into()), Attr::TextSize(2.5), Attr::Bold(true), Attr::Align(Anchor::Right), Attr::Color(RED), Attr::FillColor(BLUE), Attr::Fill(true),
        Attr::Stroke(true), Attr::LineWidth(0.5), Attr::LineType(Dash::Dashed), Attr::Layer("A".into()), Attr::Dot(true), Attr::Direction(TeeDir::Left),
        routing(&Junction { kind: JunctionKind::Tee, variant: 2, ..Default::default() }), Attr::Directions(3), Attr::Field(FieldKind::Tag), Attr::RowStep(P::default()),
    ]
    .map(|attr| Shared { attr, varies: true })
    .into();
    let ctx = egui::Context::default();
    for _ in 0..3 {
        assert_eq!(frame(&ctx, Vec::new(), &mut |ui| cards(ui, &mut attrs, None, &Env::default())).0, []);
    }
}

#[test]
fn the_value_shown_first_can_be_chosen_for_all() {
    let ctx = egui::Context::default();
    let mut draw = |ui: &mut egui::Ui| {
        // Read again in every frame, as a panel does.
        let mut attrs = vec![Shared { attr: Attr::LineType(Dash::Dashed), varies: true }];
        cards(ui, &mut attrs, None, &Env::default())
    };
    click(&ctx, "(several)", egui::Modifiers::NONE, &mut draw);
    assert_eq!(click(&ctx, "Dashed", egui::Modifiers::NONE, &mut draw), [Attr::LineType(Dash::Dashed)]);
    let mut draw = |ui: &mut egui::Ui| cards(ui, &mut [Shared { attr: Attr::Align(Anchor::Left), varies: true }], None, &Env::default());
    assert_eq!(click(&egui::Context::default(), "Left", egui::Modifiers::NONE, &mut draw), [Attr::Align(Anchor::Left)]);
}

#[test]
fn a_chosen_kind_holds_until_something_else_is_selected() {
    let ctx = egui::Context::default();
    let kinds = [("Line".to_string(), 3), ("Text".to_string(), 2)];
    let mut draw = |ui: &mut egui::Ui| kind_filter(ui, &[1, 2, 3, 4, 5], &kinds);
    assert_eq!(frame(&ctx, Vec::new(), &mut draw).0, None);
    click(&ctx, "All (5)", egui::Modifiers::NONE, &mut draw);
    assert_eq!(click(&ctx, "Text (2)", egui::Modifiers::NONE, &mut draw).as_deref(), Some("Text"));
    assert_eq!(frame(&ctx, Vec::new(), &mut draw).0.as_deref(), Some("Text"));
    // Nothing selected for a moment, then the same elements again.
    frame(&ctx, Vec::new(), &mut |_| ());
    assert_eq!(frame(&ctx, Vec::new(), &mut draw).0, None);
    click(&ctx, "All (5)", egui::Modifiers::NONE, &mut draw);
    assert_eq!(click(&ctx, "Text (2)", egui::Modifiers::NONE, &mut draw).as_deref(), Some("Text"));
    assert_eq!(frame(&ctx, Vec::new(), &mut |ui| kind_filter(ui, &[1, 2, 3, 4, 6], &kinds)).0, None);
    assert_eq!(frame(&ctx, Vec::new(), &mut |ui| kind_filter(ui, &[1, 2], &kinds[..1])).0, None);
}

#[test]
fn colours_that_are_not_drawn_do_not_differ() {
    let texts = |fill, stroke| {
        let mut attrs = common([RED, BLUE].map(|c| vec![Attr::Stroke(stroke), Attr::Color(c), Attr::Fill(fill), Attr::FillColor(c)]));
        let (_, texts) = frame(&egui::Context::default(), Vec::new(), &mut |ui| cards(ui, &mut attrs, None, &Env::default()));
        let count = |text: &str| texts.iter().filter(|(t, _)| t == text).count();
        (count("(several)"), count("None"))
    };
    assert_eq!(texts(true, true), (2, 0));
    assert_eq!(texts(false, true), (1, 1), "only the outlines differ");
    assert_eq!(texts(true, false), (1, 1), "only the fills differ");
}

#[test]
fn the_angle_of_a_shape_is_geometry_and_that_of_a_text_is_not() {
    let headers = |attrs: Vec<Attr>| {
        let mut attrs = common([attrs]);
        let (_, texts) = frame(&egui::Context::default(), Vec::new(), &mut |ui| cards(ui, &mut attrs, None, &Env::default()));
        ["Geometry", "Text"].map(|header| texts.iter().any(|(t, _)| t == header))
    };
    assert_eq!(headers(vec![Attr::Width(3.0), Attr::Angle(0.0)]), [true, false]);
    assert_eq!(headers(vec![Attr::TextSize(2.5), Attr::Angle(0.0)]), [false, true]);
}

#[test]
fn the_geometry_is_the_last_card() {
    let mut attrs = common([vec![Attr::Width(3.0), Attr::TextSize(2.5), Attr::Fill(true)]]);
    let (_, texts) = frame(&egui::Context::default(), Vec::new(), &mut |ui| cards(ui, &mut attrs, None, &Env::default()));
    let at = |header: &str| texts.iter().position(|(t, _)| t == header).expect(header);
    assert!(at("Text") < at("Fill and stroke") && at("Fill and stroke") < at("Geometry"));
}
