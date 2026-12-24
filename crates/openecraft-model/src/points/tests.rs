use super::*;
use crate::geom::p;
use crate::model::prop_value::PropValue;
use crate::model::symlib::{UserPin, UserSymbol};
use crate::model::{Page, PageKind, Project};
use crate::schema::path;

fn user_symbol(labels: &[&str]) -> UserSymbol {
    let pins = labels.iter().enumerate().map(|(i, l)| UserPin { pos: p(0.0, i as f32 * 4.0), label: l.to_string(), internal: false, ..Default::default() }).collect();
    UserSymbol { key: "user:box".into(), name: "Box".into(), pins, ..Default::default() }
}

/// A project with the user symbol `user:box` of three points placed as -A1 (id 10).
fn project() -> Project {
    let mut prj = Project { pages: vec![Page::new(1, "1", "Schematic", PageKind::Schematic)].into(), ..Project::default() };
    prj.symbols.push(user_symbol(&["1", "2", "3"]));
    let mut s = SymbolInst { id: 10, sym: "user:box".into(), pins: vec!["1".into(), "2".into(), "3".into()], ..Default::default() };
    s.set_tag("-A1");
    prj.pages[0].symbols.push(s);
    prj.normalize();
    prj
}

#[test]
fn points_are_numbered_in_pin_order_and_keep_their_numbers_when_pins_go_and_come() {
    let mut s = SymbolInst { pins: vec!["1".into(), "2".into(), "3".into()], ..Default::default() };
    assert_eq!((0..3).map(|pin| s.point_id(pin)).collect::<Vec<_>>(), [1, 2, 3]);
    assert!(s.fit_points(3).is_empty());
    assert!(s.point_ids.is_empty(), "numbers in pin order are not stored");

    s.set_point_value(2, "direction", "out").unwrap();
    assert_eq!(s.fit_points(2), [3]);
    s.pins.truncate(2);
    assert!(s.point_values.is_empty(), "the values of a dropped point go with it");
    assert_eq!(s.point_max, 3);
    assert_eq!((s.point_id(2), s.pin_of_point(3)), (4, None), "a pin added before the next fit does not take the dropped number");
    // A new third point gets a number never given before.
    assert!(s.fit_points(3).is_empty());
    assert_eq!((0..3).map(|pin| s.point_id(pin)).collect::<Vec<_>>(), [1, 2, 4]);
    assert_eq!((s.pin_of_point(4), s.pin_of_point(3)), (Some(2), None));

    // Repeated numbers (a hand-edited file) are made unique.
    let mut s = SymbolInst { point_ids: vec![5, 5, 0], ..Default::default() };
    s.fit_points(3);
    assert_eq!(s.point_ids, [5, 6, 7]);
}

#[test]
fn attributes_are_checked_set_and_reset() {
    let prj = project();
    let def = prj.symbol("user:box").unwrap();
    let mut s = prj.pages[0].symbols[0].clone();
    assert_eq!(s.point_value(&def, 0, "type").as_deref(), Some("electrical"));
    assert_eq!(s.point_value(&def, 0, "direction").as_deref(), Some(""));
    assert_eq!(s.point_value(&def, 0, "nothing"), None);

    s.set_point_value(0, "direction", "in").unwrap();
    s.set_point_value(0, "max_targets", "2").unwrap();
    s.set_point_value(0, "jumper_kinds", "comb , bridge,").unwrap();
    s.set_point_value(0, "designation", "A1").unwrap();
    assert_eq!(s.point_value(&def, 0, "jumper_kinds").as_deref(), Some("comb,bridge"));
    assert_eq!(s.point_value(&def, 0, "designation").as_deref(), Some("A1"));
    assert_eq!(s.pins[0], "A1");
    for (name, value) in [("direction", "sideways"), ("max_targets", "-1"), ("potential_transfer", "yes"), ("type", "fluid"), ("colour", "red")] {
        assert!(s.set_point_value(0, name, value).is_err(), "{name} = {value}");
    }
    s.set_point_value(0, "direction", "").unwrap();
    assert_eq!(s.point_value(&def, 0, "direction").as_deref(), Some(""));
    s.set_point_value(0, "max_targets", "").unwrap();
    s.set_point_value(0, "jumper_kinds", " ").unwrap();
    assert!(s.point_values.is_empty(), "a point with nothing set holds no entry");
}

/// The done-when of roadmap 2.43 at the level of the model: a point keeps its number and its
/// attributes when the library symbol loses a pin and the project is saved and opened again.
#[test]
fn a_point_keeps_its_id_and_attributes_through_a_library_change_and_a_reopen() {
    let mut prj = project();
    let s = &mut prj.pages[0].symbols[0];
    s.set_point_value(1, "direction", "out").unwrap();
    s.set_point_value(2, "signal_type", "24 V DC").unwrap();
    prj.symbols[0] = user_symbol(&["1", "2"]);
    prj.normalize();
    let s = &prj.pages[0].symbols[0];
    assert_eq!((s.pins.len(), s.point_id(1), s.point_max), (2, 2, 3));
    assert_eq!(s.point_values.keys().copied().collect::<Vec<_>>(), [2], "the third point is gone with its value");

    prj.symbols[0] = user_symbol(&["1", "2", "3"]);
    prj.normalize();
    let mut prj = Project::from_json(&prj.to_json()).unwrap();
    let s = &prj.pages[0].symbols[0];
    assert_eq!((0..3).map(|pin| s.point_id(pin)).collect::<Vec<_>>(), [1, 2, 4]);
    assert_eq!(path::pin_value(&prj, 10, 1, "direction"), Some(PropValue::Text("out".into())));
    assert_eq!(path::pin_value(&prj, 10, 2, "id"), Some(PropValue::Int(4)));
    assert_eq!(path::pin_value(&prj, 10, 2, "signal_type"), Some(PropValue::Text(String::new())));

    // Old files have no numbers: they load and save as before.
    prj.pages[0].symbols[0] = SymbolInst { id: 10, sym: "user:box".into(), ..Default::default() };
    prj.normalize();
    let json = prj.to_json();
    assert!(!json.contains("point_ids") && !json.contains("point_max") && !json.contains("point_values"));
}

#[test]
fn the_format_language_reads_the_attributes_of_a_point() {
    let mut prj = project();
    prj.pages[0].symbols[0].set_point_value(0, "max_targets", "1").unwrap();
    prj.pages[0].symbols[0].set_point_value(0, "potential_transfer", "true").unwrap();
    assert_eq!(path::pin_value(&prj, 10, 0, "max_targets"), Some(PropValue::Int(1)));
    assert_eq!(path::pin_value(&prj, 10, 0, "potential_transfer"), Some(PropValue::Bool(true)));
    assert_eq!(path::pin_value(&prj, 10, 1, "max_targets"), Some(PropValue::None));
    assert_eq!(path::pin_value(&prj, 10, 0, "type"), Some(PropValue::Text("electrical".into())));
    assert!(path::is_element_property("connection_points", "direction"));
    assert!(path::navigates(&["connection_points".into(), "id".into()]));
}

/// A library symbol that loses a pin in the middle: the points stay with the pins of their
/// designations, not with their places.
#[test]
fn points_follow_their_designations_when_the_library_symbol_loses_a_middle_pin() {
    let mut prj = project();
    prj.symbols[0] = user_symbol(&["13", "14", "21"]);
    let s = &mut prj.pages[0].symbols[0];
    s.pins = vec!["13".into(), "14".into(), "21".into()];
    s.set_point_value(1, "description", "NO").unwrap();
    s.set_point_value(2, "direction", "out").unwrap();
    s.pin_ends.insert(2, crate::model::ConnectionEnd::Target);
    prj.normalize();
    assert!(prj.pages[0].symbols[0].point_ids.is_empty(), "nothing changed: the numbers are those of the order");

    prj.symbols[0] = user_symbol(&["13", "21"]);
    prj.normalize();
    let s = &prj.pages[0].symbols[0];
    assert_eq!(s.pins, ["13", "21"]);
    assert_eq!((s.point_id(0), s.point_id(1), s.point_max), (1, 3, 3));
    assert_eq!(path::pin_value(&prj, 10, 1, "direction"), Some(PropValue::Text("out".into())));
    assert_eq!(s.point_values.keys().copied().collect::<Vec<_>>(), [3], "point 14 is gone with its value");
    assert_eq!(s.pin_ends.keys().copied().collect::<Vec<_>>(), [1], "the wire end goes with its pin");

    // Designations of its own, matching none of the library: by place.
    let mut s = SymbolInst { pins: vec!["A".into(), "B".into(), "C".into()], ..Default::default() };
    assert_eq!(s.fit_points_to(&["13", "21"]), [3]);
    assert_eq!(s.pins, ["A", "B", "C"], "designations by place are fitted by the caller");
}

/// A symbol whose designations are its own order of the library's pins (a switch drawn with its
/// outputs first) keeps them at their places when it is read: there is nothing to fit.
#[test]
fn designations_of_its_own_in_another_order_stay_at_their_places() {
    let mut prj = project();
    prj.pages[0].symbols[0].pins = vec!["3".into(), "1".into(), "2".into()];
    prj.normalize();
    let s = &prj.pages[0].symbols[0];
    assert_eq!(s.pins, ["3", "1", "2"]);
    assert!(s.point_ids.is_empty(), "the numbers are those of the order");
}
