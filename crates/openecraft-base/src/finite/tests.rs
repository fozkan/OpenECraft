use super::*;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, Default)]
struct Part {
    name: String,
    at: [f32; 2],
    limit: Option<f32>,
    by_key: BTreeMap<u32, f64>,
    shapes: Vec<Shape>,
}

#[derive(Serialize)]
enum Shape {
    Nothing,
    Round(f32),
    Line(f32, f32),
    Box { w: f32 },
}

fn path(part: Part) -> Option<String> {
    first_not_finite(&[Part::default(), part])
}

#[test]
fn the_first_number_that_is_not_finite_is_found_by_its_path() {
    let sound = || Part { limit: Some(1.0), by_key: [(7, 1e300)].into(), shapes: vec![Shape::Nothing, Shape::Round(1.0), Shape::Line(0.0, f32::MAX), Shape::Box { w: 1.0 }], ..Part::default() };
    assert_eq!(path(sound()), None);
    assert_eq!(path(Part { at: [0.0, f32::NAN], ..sound() }).as_deref(), Some("[1].at[1]"));
    // Read back as "no limit" without an error, were it written.
    assert_eq!(path(Part { limit: Some(f32::INFINITY), ..sound() }).as_deref(), Some("[1].limit"));
    assert_eq!(path(Part { by_key: [(7, f64::NEG_INFINITY)].into(), ..sound() }).as_deref(), Some("[1].by_key.7"));
    let shapes = |shape| Part { shapes: vec![Shape::Line(1.0, 1.0), Shape::Box { w: 1.0 }, shape], ..sound() };
    assert_eq!(path(shapes(Shape::Round(f32::NAN))).as_deref(), Some("[1].shapes[2].Round"));
    assert_eq!(path(shapes(Shape::Line(0.0, f32::NAN))).as_deref(), Some("[1].shapes[2].Line[1]"));
    assert_eq!(path(shapes(Shape::Box { w: f32::NAN })).as_deref(), Some("[1].shapes[2].Box.w"));
}

#[test]
fn what_holds_such_a_number_already_may_keep_it_but_get_no_other() {
    let part = |limits: &[f32]| limits.iter().map(|l| Part { limit: Some(*l), ..Part::default() }).collect::<Vec<_>>();
    let (nan, inf) = (f32::NAN, f32::INFINITY);
    let brought = |before: &[f32], after: &[f32]| first_brought(Some(&part(before)), &part(after));
    assert_eq!(brought(&[nan, 1.0], &[nan, 2.0]), None);
    assert_eq!(brought(&[1.0, 2.0, nan], &[nan]), None, "another place in the list");
    assert_eq!(brought(&[nan], &[1.0]), None, "repaired");
    assert_eq!(brought(&[1.0], &[inf]).as_deref(), Some("[0].limit"));
    assert_eq!(brought(&[nan, 1.0], &[nan, inf]).as_deref(), Some("[1].limit"));
    assert_eq!(first_brought(None, &part(&[1.0, nan])).as_deref(), Some("[1].limit"));
    let other = [Part { limit: Some(nan), ..Part::default() }];
    let moved = [Part { at: [nan, 0.0], ..Part::default() }];
    assert_eq!(first_brought(Some(&other), &moved).as_deref(), Some("[0].at[0]"), "another field");
}
