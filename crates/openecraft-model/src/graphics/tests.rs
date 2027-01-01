use super::*;

#[test]
fn the_built_in_line_types_keep_the_names_layers_stored_before_the_table() {
    for t in LineType::ALL {
        assert_eq!(find_line_type(&[], t.name()).map(|d| d.name.as_str()), Some(t.name()));
    }
    let dash_dot = find_line_type(&[], "dash_dot").unwrap().dashes(0.0, 0.25).unwrap();
    let close = |a: f64, b: f64| (a - b).abs() < 1e-5;
    assert!(close(dash_dot.period, 8.8) && dash_dot.marks.len() == 2, "{dash_dot:?}");
    assert!(close(dash_dot.marks[0].1, 6.0) && close(dash_dot.marks[1].0, 7.2) && close(dash_dot.marks[1].1, 0.4), "{dash_dot:?}");
    assert!(find_line_type(&[], "solid").unwrap().is_solid());
    // A table entry with a built-in name is not used.
    let own = [LineTypeDef { name: "dashed".into(), pattern: vec![9.0, -1.0], ..Default::default() }];
    assert_eq!(find_line_type(&own, "dashed").unwrap().pattern, [1.5, -1.0]);
}

#[test]
fn a_pattern_is_stretched_to_its_length_and_dots_are_as_long_as_the_line_is_wide() {
    let t = LineTypeDef { name: "Centre".into(), pattern: vec![4.0, -1.0, 0.0, -1.0], ..Default::default() };
    assert_eq!(t.drawn_length(0.0), 6.0);
    let d = t.dashes(12.0, 0.5).unwrap();
    assert_eq!(d.period, 12.0);
    assert_eq!(d.marks, [(0.0, 8.0), (10.0, 0.5)]);
    // The length of the line type, then the one of the object.
    let t = LineTypeDef { length: 3.0, ..t };
    assert_eq!(t.dashes(0.0, 0.5).unwrap().period, 3.0);
    assert_eq!(t.dashes(9.0, 0.5).unwrap().period, 9.0);
    // Without a gap, of gaps alone (it would draw nothing), too short or not numbers: solid.
    assert!(LineTypeDef { pattern: vec![-2.0], ..Default::default() }.is_solid());
    assert!(LineTypeDef { pattern: vec![2.0, 1.0], ..Default::default() }.is_solid());
    assert!(LineTypeDef { pattern: vec![0.05, -0.05], ..Default::default() }.is_solid());
    assert!(LineTypeDef { pattern: vec![f32::NAN, -1.0], ..Default::default() }.is_solid());
}

#[test]
fn patterns_are_read_and_written_as_text() {
    assert_eq!(parse_pattern("6 -1.2, 0.4;-1.2"), Some(vec![6.0, -1.2, 0.4, -1.2]));
    assert_eq!(parse_pattern("6 x"), None);
    assert_eq!(parse_pattern("inf -1"), None);
    assert_eq!(pattern_text(&[6.0, -1.2, 0.0]), "6 -1.2 0");
}

#[test]
fn old_layers_and_shapes_read_unchanged_and_new_ones_keep_a_look_for_older_versions() {
    let old: Layer = serde_json::from_str(r#"{"name":"Hidden","line_type":"dash_dot"}"#).unwrap();
    assert_eq!((old.line_type, old.line_type_key()), (LineType::DashDot, "dash_dot"));
    let shape: Shape = serde_json::from_str(r#"{"id":1,"dashed":true}"#).unwrap();
    assert_eq!(shape_line_type_key(&shape), "dashed");
    let table = [LineTypeDef { name: "Phantom".into(), pattern: vec![10.0, -2.0], ..Default::default() }];
    let mut layer = Layer::new("Hidden");
    layer.set_line_type("Phantom", &table);
    let json = serde_json::to_value(&layer).unwrap();
    assert_eq!((json["line_type"].as_str(), json["line_type_name"].as_str()), (Some("dashed"), Some("Phantom")));
    // Back to a built-in one: stored as before.
    layer.set_line_type("dash_dot", &table);
    assert_eq!(serde_json::to_value(&layer).unwrap(), serde_json::json!({ "name": "Hidden", "visible": true, "locked": false, "print": true, "line_type": "dash_dot" }));
    let mut s = Shape::default();
    set_shape_line_type(&mut s, "Phantom", &table);
    assert!(s.dashed && s.line_type == "Phantom");
    set_shape_line_type(&mut s, "dashed", &table);
    assert!(s.dashed && s.line_type.is_empty());
    set_shape_line_type(&mut s, "", &table);
    assert!(!s.dashed && shape_line_type_key(&s).is_empty());
}

#[test]
fn the_table_is_defined_and_removed_with_its_users() {
    let mut prj = Project::default();
    assert!(define_line_type(&mut prj, LineTypeDef { name: "dotted".into(), ..Default::default() }).is_err());
    assert!(define_line_type(&mut prj, LineTypeDef { name: " ".into(), ..Default::default() }).is_err());
    assert!(define_line_type(&mut prj, LineTypeDef { name: "Long".into(), length: -1.0, ..Default::default() }).is_err());
    define_line_type(&mut prj, LineTypeDef { name: " Long ".into(), pattern: vec![2.0], ..Default::default() }).unwrap();
    assert_eq!(prj.line_types[0].name, "Long");
    let mut layer = Layer::new("A");
    layer.set_line_type("Long", &prj.line_types);
    assert_eq!(layer.line_type, LineType::Solid);
    prj.layers.push(layer);
    prj.pages[0].graphics_mut().shapes_mut().push(Shape { id: 1, line_type: "Long".into(), ..Default::default() });
    // A gap now: the look for older versions follows.
    define_line_type(&mut prj, LineTypeDef { name: "Long".into(), pattern: vec![2.0, -1.0], ..Default::default() }).unwrap();
    assert_eq!(prj.line_types.len(), 1);
    assert_eq!(prj.layers[0].line_type, LineType::Dashed);
    assert!(prj.pages[0].graphics().shapes()[0].dashed);
    assert_eq!(line_type_names(&prj.line_types).last().map(String::as_str), Some("Long"));
    assert!(remove_line_type(&mut prj, "dashed").is_err());
    assert_eq!(remove_line_type(&mut prj, "Long"), Ok(2));
    assert!(prj.line_types.is_empty() && prj.layers[0].line_type_name.is_empty() && prj.pages[0].graphics().shapes()[0].line_type.is_empty());
    assert!(prj.pages[0].graphics().shapes()[0].dashed, "drawn dashed as older versions do");
    assert!(remove_line_type(&mut prj, "Long").is_err());
}

/// #2557: whatever names the line type follows its new name.
#[test]
fn a_renamed_line_type_keeps_everything_that_uses_it() {
    use crate::model::macros::{Macro, MacroRepresentation, MacroVariant};
    use crate::model::ops::Clip;
    use crate::model::options::SwitchedOff;
    use crate::model::page_templates::PageTemplate;
    use crate::model::revision_style::{Change, Mark, Object, RevisionStyle, Rule};
    let shape = |id: u64, line_type: &str| Shape { id, line_type: line_type.into(), ..Default::default() };
    let clip = || Clip { shapes: vec![shape(1, "Long"), shape(2, "dotted")], ..Default::default() };
    let template = || PageTemplate { name: "T".into(), content: clip(), ..Default::default() };
    let class = || Macro {
        name: "M".into(),
        clip: clip(),
        variants: vec![MacroVariant { clip: clip(), ..Default::default() }],
        representations: vec![MacroRepresentation { clip: clip(), ..Default::default() }],
        ..Default::default()
    };
    let style = || {
        let mark = || Mark { line_type: Some("Long".into()), ..Default::default() };
        let rule = Rule { mark: mark(), objects: [(Object::Wire, mark())].into(), ..Default::default() };
        RevisionStyle { name: "S".into(), rules: [(Change::Added, rule)].into(), ..Default::default() }
    };
    let line_types = ["Long", "Other"].map(|n| LineTypeDef { name: n.into(), pattern: vec![2.0, -1.0], ..Default::default() }).to_vec();
    let mut prj = Project { line_types, ..Default::default() };
    prj.layers.push(Layer { line_type_name: "Long".into(), line_type: LineType::Dashed, ..Layer::new("A") });
    prj.pages[0].graphics_mut().shapes_mut().extend([shape(11, "Long"), shape(12, "Other")]);
    prj.pages[0].switched_off.push(SwitchedOff { index: 0, item: Item::Shape(shape(13, "Long")) });
    prj.page_templates.push(template());
    prj.component_classes.push(class().into());
    prj.revision_marking.styles.push(style());
    let library = prj.standards.libraries.entry("acme".into()).or_default();
    library.page_template.push(template());
    library.component_class.push(class().into());
    library.revision_style.push(style());

    let written = |prj: &Project| serde_json::to_string(prj).unwrap();
    let before = written(&prj);
    assert_eq!(before.matches("\"Long\"").count(), 16, "{before}");
    rename_line_type(&mut prj, "Long", " Spare \u{e4} ").unwrap();
    let after = written(&prj);
    assert_eq!(after, before.replace("\"Long\"", "\"Spare \u{e4}\""), "the names change and nothing else");
    assert_eq!(Look::of(&prj, "A").line_type().name, "Spare \u{e4}");
}

#[test]
fn a_line_type_takes_no_name_that_is_empty_taken_or_built_in() {
    let line_types = ["Long", "Cabinet"].map(|n| LineTypeDef { name: n.into(), ..Default::default() }).to_vec();
    let mut prj = Project { line_types, ..Default::default() };
    let before = prj.clone();
    for (old, new, says) in [
        ("Long", "  ", "needs a name"),
        ("Long", "cabinet ", "already used"),
        ("Long", "DASHED", "built in"),
        ("Long", "Dash-dot", "built in"),
        ("dashed", "Mine", "built in"),
        ("Gone", "Mine", "No line type Gone"),
    ] {
        let e = rename_line_type(&mut prj, old, new).unwrap_err();
        assert!(e.contains(says), "{old} to {new}: {e}");
    }
    rename_line_type(&mut prj, "Long", "Long ").unwrap();
    assert_eq!(prj, before);
    rename_line_type(&mut prj, "Long", "LONG").unwrap();
    assert_eq!(prj.line_types[0].name, "LONG", "only the case changes");
}

#[test]
fn the_look_resolves_the_line_type_of_a_shape() {
    let mut prj = Project::default();
    prj.line_types.push(LineTypeDef { name: "Long".into(), pattern: vec![2.0, -1.0], ..Default::default() });
    let mut layer = Layer::new("A");
    layer.set_line_type("Long", &prj.line_types);
    prj.layers.push(layer);
    prj.layers.push(Layer { line_type: LineType::DashDot, line_type_name: "Gone".into(), ..Layer::new("B") });
    let on = |layer: &str, s: &Shape| Look::of(&prj, layer).shape_line_type(s).name.clone();
    assert_eq!(on("A", &Shape::default()), "Long");
    assert_eq!(on("A", &Shape { dashed: true, ..Default::default() }), "dashed");
    assert_eq!(on("A", &Shape { line_type: "dotted".into(), ..Default::default() }), "dotted");
    assert_eq!(on("B", &Shape::default()), "dash_dot", "a name the table lacks: the stored line type");
    assert_eq!(on("", &Shape { line_type: "Gone".into(), ..Default::default() }), "solid");
    assert_eq!(Look::NONE.line_type().name, "solid");
}

#[test]
fn the_line_of_a_radius_and_a_diameter_ends_on_the_circle_or_outside_at_the_text() {
    let d = |kind, offset| Dimension { kind, a: p(50.0, 50.0), b: p(70.0, 50.0), offset, ..Default::default() };
    let g = dim_geom(&d(DimKind::Radius, 10.0));
    assert_eq!((g.line, g.arrows.len(), g.text_side), ((p(50.0, 50.0), p(80.0, 50.0)), 1, Some(true)));
    assert_eq!(g.arrows[0][0], p(70.0, 50.0), "the arrow touches the circle");
    let g = dim_geom(&d(DimKind::Diameter, -5.0));
    assert_eq!((g.line, g.arrows.len()), ((p(30.0, 50.0), p(70.0, 50.0)), 2));
    assert!(g.text_pos.dist(p(50.0, 48.8)) < 1e-3, "above the middle of the line: {:?}", g.text_pos);
    assert!((dim_offset_through(&d(DimKind::Radius, 0.0), p(83.0, 55.0)) - 13.0).abs() < 1e-3);
}

#[test]
fn the_place_of_the_line_tells_the_direction_of_a_distance() {
    let (a, b) = (p(40.0, 40.0), p(80.0, 60.0));
    for (place, kind) in [(p(60.0, 20.0), DimKind::Horizontal), (p(60.0, 75.0), DimKind::Horizontal), (p(20.0, 50.0), DimKind::Vertical), (p(95.0, 50.0), DimKind::Vertical)] {
        assert_eq!(dim_kind_at(a, b, place), kind, "{place:?}");
    }
    assert_eq!(dim_kind_at(a, p(80.0, 40.0), p(95.0, 40.0)), DimKind::Horizontal, "points side by side have no height");
    assert_eq!(dim_kind_at(a, p(40.0, 80.0), p(40.0, 20.0)), DimKind::Vertical, "points above each other have no width");
}

#[test]
fn an_angle_is_measured_on_the_side_its_arc_lies_on() {
    let mut d = Dimension { kind: DimKind::Angle, a: p(50.0, 50.0), b: p(90.0, 50.0), leg: p(0.0, 10.0), ..Default::default() };
    for (place, text) in [(p(65.0, 65.0), "90\u{b0}"), (p(35.0, 35.0), "270\u{b0}"), (p(65.0, 35.0), "270\u{b0}")] {
        d.offset = dim_offset_through(&d, place);
        assert_eq!(dim_text(&d), text, "{place:?}");
        let g = dim_geom(&d);
        assert!(g.arc.iter().all(|q| (q.dist(d.a) - place.dist(d.a)).abs() < 1e-2));
        assert!(dim_hit(&d, place, 0.2), "the arc goes through {place:?}");
        assert!(dim_bounds(&d).contains(place));
    }
    assert_eq!(dim_geom(&d).ext.len(), 1, "only the leg that ends before the arc goes on to it");
    // The legs the other way round measure the same.
    (d.b, d.leg) = (p(50.0, 60.0), p(40.0, 0.0));
    d.offset = dim_offset_through(&d, p(65.0, 65.0));
    assert_eq!(dim_text(&d), "90\u{b0}");
}
