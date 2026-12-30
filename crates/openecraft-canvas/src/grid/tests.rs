use super::*;
use crate::editor::Palette;

/// Contrast of two opaque colours (WCAG), 1 (none) to 21.
fn contrast(a: Color32, b: Color32) -> f32 {
    let light = |c: Color32| {
        let c = egui::Rgba::from(c);
        0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b()
    };
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The shapes of a grid on an area of 100 × 60 whose origin is its corner at (10, 10).
fn drawn(look: Look, step: f32, major: i32) -> Vec<Shape> {
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
        let area = Rect::from_min_size(pos2(10.0, 10.0), vec2(100.0, 60.0));
        Grid { area, origin: area.min, step, major }.draw_as(ui.painter(), Color32::WHITE, Color32::BLACK, look);
    });
    out.textures_delta.clear();
    out.shapes.into_iter().map(|s| s.shape).filter(|s| !matches!(s, Shape::Noop)).collect()
}

fn points(look: Look, step: f32, major: i32) -> Vec<(Rect, Color32)> {
    let shapes = drawn(look, step, major);
    let [Shape::Mesh(mesh)] = shapes.as_slice() else { panic!("one shape for all points: {}", shapes.len()) };
    mesh.vertices.chunks(4).map(|v| (Rect::from_min_max(v[0].pos, v[3].pos), v[0].color)).collect()
}

#[test]
fn every_strength_is_seen_on_white_and_dark_sheets() {
    for sheet in [Palette::with_sheet(false, crate::env::Sheet::White), Palette::with_sheet(true, crate::env::Sheet::DarkGrey)] {
        let [light, medium, dark] = Strength::ALL.map(|s| contrast(s.color(sheet.paper, sheet.line), sheet.paper));
        assert!(light > 1.6 && medium > light * 1.25 && dark > medium * 1.25, "{light} {medium} {dark}");
    }
    let before = contrast(Color32::from_gray(190), Color32::WHITE);
    let now = contrast(Look::default().strength.color(Color32::WHITE, Color32::BLACK), Color32::WHITE);
    assert!(now > before * 1.3, "the default is darker than the grey it was: {now} instead of {before}");
}

#[test]
fn points_are_one_shape_and_reach_the_edges() {
    let dots = points(Look::default(), 10.0, 1);
    assert_eq!(dots.len(), 11 * 7);
    assert!(dots.iter().any(|(r, _)| r.center().distance(pos2(110.0, 70.0)) < 0.01), "the last point lies on the corner");
    // A step whose multiple misses the edge by a rounding error.
    assert_eq!(points(Look::default(), 100.0 / 3.0 + 1e-5, 1).len(), 4 * 2);
}

#[test]
fn the_size_makes_the_points_larger() {
    for step in [10.0, 30.0] {
        let side = |size| points(Look { size, ..Default::default() }, step, 1)[0].0.width();
        assert!(side(Size::Small) < side(Size::Medium) && side(Size::Medium) < side(Size::Large));
    }
}

#[test]
fn lines_replace_the_points() {
    let shapes = drawn(Look { lines: true, ..Default::default() }, 10.0, 1);
    assert_eq!(shapes.len(), 11 + 7);
    assert!(shapes.iter().all(|s| matches!(s, Shape::LineSegment { .. })));
}

#[test]
fn what_lies_between_the_main_grid_is_fainter() {
    let dots = points(Look::default(), 10.0, 4);
    let full = Strength::Medium.color(Color32::WHITE, Color32::BLACK);
    let main: Vec<_> = dots.iter().filter(|(_, c)| *c == full).map(|(r, _)| r.center()).collect();
    assert_eq!(main.len(), 3 * 2);
}

#[test]
fn a_step_that_is_no_length_draws_nothing() {
    for step in [0.0, -4.0, f32::NAN, f32::INFINITY] {
        assert!(drawn(Look::default(), step, 1).is_empty());
    }
}

#[test]
fn a_stored_look_may_miss_what_is_new() {
    let look: Look = serde_json::from_str(r#"{"strength":"Dark"}"#).unwrap();
    assert_eq!(look, Look { strength: Strength::Dark, ..Default::default() });
    assert_eq!(super::look(), Look::default(), "before the editor sets it: the default");
}
