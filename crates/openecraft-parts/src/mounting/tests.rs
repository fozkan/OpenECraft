use super::*;

#[test]
fn dimensions_read_typed_and_legacy_values_without_accepting_invalid_units() {
    let mut part=Part {tech_data:"Outer diameter: 6,3 MM\nOffset: -2 mm\nBad: NaN\nWrong unit: 1 cm".into(),..Default::default()};
    assert_eq!(part.dimension_mm("Outer diameter"),Some(6.3));
    assert_eq!(part.dimension_mm("Offset"),Some(-2.));
    assert_eq!(part.dimension_mm("Bad"),None);
    assert_eq!(part.dimension_mm("Wrong unit"),None);
    assert_eq!(part.dimension_mm("Missing"),None);
    assert!(part.mounting_data.set("Clearance top","12 mm"));
    assert_eq!(part.dimension_mm("Clearance top"),Some(12.));
}

#[test]
fn values_round_trip_through_text() {
    let mut m = MountingData::default();
    assert!(m.set("Power loss", "7.5 W"));
    assert!(m.set("clearance top", "50 mm"));
    assert!(m.set("Mounting holes", "M4: 6,8; 42,8"));
    assert!(m.set("Door cutout", "Ø22.5"));
    assert!(m.set("Cutout", "92 x 92"));
    assert!(m.set("Faces", "Left, Right"));
    assert_eq!(m.get("Power loss").as_deref(), Some("7.5"));
    assert_eq!(m.get("Clearance top").as_deref(), Some("50"));
    assert_eq!(m.get("Mounting holes").as_deref(), Some("M4: 6,8; 42,8"));
    assert_eq!(m.get("Door cutout").as_deref(), Some("Ø22.5"));
    assert_eq!(m.get("Cutout").as_deref(), Some("92 x 92"));
    assert_eq!(m.get("Faces").as_deref(), Some("Left, Right"));
    assert_eq!(m.get("Clearance left"), None);
    assert!(m.set("Power loss", ""));
    assert_eq!(m.get("Power loss"), None);
}

#[test]
fn lengths_are_read_with_their_unit() {
    let lengths = [("2 m", 2000.0), ("2000 mm", 2000.0), ("2000", 2000.0), ("2,5cm", 25.0), ("0.1 KM", 100_000.0), ("10 ft", 3048.0), ("2 in", 50.8), ("2\"", 50.8)];
    let texts = [("25 mm (above and below)", 25.0), ("5 cm (above)", 50.0), ("25 (above)", 25.0), ("25 in front", 25.0), ("-2 mm", -2.0)];
    for (text, mm) in lengths.into_iter().chain(texts) {
        assert!(length_mm(text).is_some_and(|v| (v - mm).abs() < 0.01), "{text}: {:?}", length_mm(text));
    }
    assert_eq!((length_mm("long"), length_mm("")), (None, None));
    let mut m = MountingData::default();
    assert!(m.set("Clearance", "5 cm") && m.set("Outside", "0.03 m") && m.set("Power loss", "7.5 W"));
    assert_eq!((m.clearance_top, m.clearance_bottom, m.outside, m.power_loss), (50.0, 50.0, 30.0, 7.5));
}

#[test]
fn bad_values_and_unknown_keys_are_refused() {
    let mut m = MountingData::default();
    assert!(!m.set("Power loss", "a lot"));
    assert!(!m.set("Mounting holes", "M4 6,8"));
    assert!(!m.set("Door cutout", "round"));
    assert!(!m.set("Colour", "grey"));
    assert!(m.is_empty());
    assert!(m.set("Clearance", "100"));
    assert_eq!((m.clearance_top, m.clearance_bottom), (100.0, 100.0));
}

#[test]
fn cutouts_parse_round_and_rectangular() {
    assert_eq!(Cutout::parse("Ø30.5"), Some(Cutout::Round { d: 30.5 }));
    assert_eq!(Cutout::parse("22,5 mm"), Some(Cutout::Round { d: 22.5 }));
    assert_eq!(Cutout::parse("177 × 177"), Some(Cutout::Rect { w: 177.0, h: 177.0 }));
    assert_eq!(Cutout::parse("0"), None);
}

#[test]
fn tech_data_lines_move_into_typed_fields() {
    let mut p = Part {
        tech_data: "Power loss: 3 W\nClearance: 100 mm (above and below)\nMounting holes: M4: 6,8; 42,8\nCoil voltage: 24 V DC\nDoor cutout: oval".into(),
        ..Default::default()
    };
    assert_eq!(p.data_value("Power loss").as_deref(), Some("3 W"), "free text before");
    assert_eq!(p.migrate_tech_data(), 3);
    assert_eq!(p.tech_data, "Coil voltage: 24 V DC\nDoor cutout: oval", "unknown keys and unreadable values stay");
    assert_eq!(p.mounting_data.power_loss, 3.0);
    assert_eq!(p.mounting_data.clearance_bottom, 100.0);
    assert_eq!(p.mounting_data.holes, vec![[6.0, 8.0], [42.0, 8.0]]);
    assert_eq!(p.data_value("Power loss").as_deref(), Some("3"));
    assert_eq!(p.data_value("Door cutout").as_deref(), Some("oval"), "falls back to the technical data");
    // A front cutout line of the technical data becomes typed data.
    let mut f = Part { number: "F".into(), tech_data: "Front cutout: 45 x 60\nCoil voltage: 24 V DC".into(), ..Default::default() };
    assert_eq!(f.migrate_tech_data(), 1);
    assert_eq!((f.mounting_data.front_cutouts.len(), f.tech_data.as_str()), (1, "Coil voltage: 24 V DC"));
    assert_eq!(p.migrate_tech_data(), 0);
}

#[test]
fn typed_values_win_over_the_technical_data() {
    let mut p = Part { tech_data: "Power loss: 3 W".into(), ..Default::default() };
    p.mounting_data.power_loss = 5.0;
    assert_eq!(p.data_value("Power loss").as_deref(), Some("5"));
    assert_eq!(p.migrate_tech_data(), 0, "a typed value is not overwritten");
    assert_eq!(p.tech_data, "Power loss: 3 W");
}

#[test]
fn empty_data_is_not_serialized() {
    let p = Part::default();
    assert!(!serde_json::to_string(&p).unwrap().contains("mounting_data"));
    let mut q = Part::default();
    q.mounting_data.power_loss = 2.0;
    let json = serde_json::to_string(&q).unwrap();
    assert!(json.contains("\"mounting_data\":{\"power_loss\":2.0}"), "{json}");
    let back: Part = serde_json::from_str(&json).unwrap();
    assert_eq!(back.mounting_data.power_loss, 2.0);
}

#[test]
fn wall_mounting_is_a_typed_flag() {
    let mut m = MountingData::default();
    assert_eq!(m.get("Wall mounting"), None);
    assert!(m.set("Wall mounting", "yes"));
    assert!(m.wall_mount);
    assert_eq!(m.get("Wall mounting").as_deref(), Some("yes"));
    assert!(!m.set("Wall mounting", "maybe"));
    assert!(m.set("Wall mounting", ""));
    assert!(m.is_empty());
    let mut p = Part { tech_data: "Wall mounting: yes".into(), ..Default::default() };
    assert!(p.wall_mountable(), "from the technical data");
    assert_eq!(p.migrate_tech_data(), 1);
    assert!(p.mounting_data.wall_mount && p.wall_mountable());
    assert!(Part { mounting: "Wall mounting".into(), ..Default::default() }.wall_mountable());
    assert!(!Part::default().wall_mountable());
}

#[test]
fn floor_mounting_is_a_typed_flag() {
    let mut m = MountingData::default();
    assert!(m.set("Floor mounting", "yes"));
    assert!(m.floor_mount && !m.wall_mount);
    assert_eq!(m.get("Floor mounting").as_deref(), Some("yes"));
    let json = serde_json::to_string(&m).unwrap();
    assert_eq!(json, "{\"floor_mount\":true}");
    assert_eq!(serde_json::from_str::<MountingData>(&json).unwrap(), m);
    assert!(m.set("Floor mounting", "no"));
    assert!(m.is_empty());
    let mut p = Part { tech_data: "Floor mounting: yes".into(), ..Default::default() };
    assert!(p.floor_standing(), "from the technical data");
    assert_eq!(p.migrate_tech_data(), 1);
    assert!(p.mounting_data.floor_mount && p.tech_data.is_empty());
    assert!(Part { mounting: "Floor".into(), ..Default::default() }.floor_standing());
    assert!(!Part::default().floor_standing());
}

#[test]
fn placed_cutouts_in_their_text_form() {
    let c = PlacedCutout::parse("197 x 141 @ 0/-6,5 R3 15°").unwrap();
    assert_eq!(c, PlacedCutout { shape: Cutout::Rect { w: 197.0, h: 141.0 }, offset: [0.0, -6.5], angle: 15.0, radius: 3.0 });
    assert_eq!(c.text(), "197 x 141 @ 0/-6.5 R3 15°");
    assert_eq!(PlacedCutout::parse("92 x 92 R2").unwrap().radius, 2.0, "radius without a place");
    assert_eq!(PlacedCutout::parse("22,5 mm").unwrap(), PlacedCutout::centered(Cutout::Round { d: 22.5 }));
    assert!(PlacedCutout::parse("92 x 92 @ 10").is_none(), "x and y");
    let list = parse_cutouts("197 x 141 @ 0/-6.5; Ø16 @ 80/60").unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(cutouts_text(&list), "197 x 141 @ 0/-6.5; Ø16 @ 80/60");
    let mut m = MountingData::default();
    assert!(m.set("Cutout", "197 x 141 @ 0/-6.5; Ø16 @ 80/60"));
    assert_eq!(m.cutouts, list);
    assert!(m.set("Cutout", ""));
    assert!(m.cutouts.is_empty());
    assert!(!m.set("Cutout", "92 x 92; oval"), "all or nothing");
}

#[test]
fn single_cutouts_of_older_files_are_read_as_a_centred_one() {
    let old: MountingData = serde_json::from_str(r#"{"cutout": {"rect": {"w": 177.0, "h": 177.0}}, "door_cutout": {"round": {"d": 22.5}}}"#).unwrap();
    assert_eq!(old.cutouts, [PlacedCutout::centered(Cutout::Rect { w: 177.0, h: 177.0 })]);
    assert_eq!(old.door_cutouts, [PlacedCutout::centered(Cutout::Round { d: 22.5 })]);
    let mut new = old.clone();
    new.cutouts[0].offset = [0.0, 5.0];
    let text = serde_json::to_string(&new).unwrap();
    assert!(text.contains(r#""cutouts":[{"shape":{"rect""#), "{text}");
    assert_eq!(serde_json::from_str::<MountingData>(&text).unwrap(), new);
    assert!(serde_json::from_str::<MountingData>(r#"{"cutout": null}"#).unwrap().cutouts.is_empty());
}

#[test]
fn cutouts_of_a_part_and_their_outline() {
    let mut p = Part { width: 100.0, height: 50.0, tech_data: "Cutout: 40 x 20 @ 10/0".into(), ..Default::default() };
    assert_eq!(p.cutouts(false)[0].offset, [10.0, 0.0], "from the technical data of older parts");
    assert_eq!(p.cutouts(true), p.cutouts(false), "the door takes the cutouts without door cutouts");
    p.mounting_data.door_cutouts = vec![PlacedCutout::centered(Cutout::Round { d: 22.5 })];
    assert_eq!(p.cutouts(true).len(), 1);
    assert!(matches!(p.cutouts(true)[0].shape, Cutout::Round { .. }));
    let outline = p.cutouts(false)[0].outline(p.width, p.height);
    assert_eq!(outline, [[80.0, 35.0], [40.0, 35.0], [40.0, 15.0], [80.0, 15.0]]);
    let turned = PlacedCutout { angle: 90.0, ..p.cutouts(false)[0] }.outline(p.width, p.height);
    assert!(turned.iter().all(|[x, y]| (x - 60.0).abs() <= 10.0 + 1e-4 && (y - 25.0).abs() <= 20.0 + 1e-4), "{turned:?}");
}

#[test]
fn cutouts_survive_the_app_storage() {
    let m = MountingData {
        cutouts: vec![PlacedCutout { offset: [0.0, -6.5], angle: 15.0, ..PlacedCutout::centered(Cutout::Rect { w: 197.0, h: 141.0 }) }],
        door_cutouts: vec![PlacedCutout::centered(Cutout::Round { d: 22.5 })],
        ..Default::default()
    };
    let text = ron::to_string(&m).unwrap();
    assert_eq!(ron::from_str::<MountingData>(&text).unwrap(), m);
    // Stored by older versions: one optional cutout.
    let old: MountingData = ron::from_str("(cutout: Some(rect(w: 177.0, h: 177.0)), door_cutout: None)").unwrap();
    assert_eq!(old.cutouts, [PlacedCutout::centered(Cutout::Rect { w: 177.0, h: 177.0 })]);
    assert!(old.door_cutouts.is_empty());
}

#[test]
fn restricted_areas_round_trip_through_text_and_csv() {
    let a = RestrictedArea { kind: Restriction::Cutout, face: "left".into(), x: 10.0, y: 20.5, w: 30.0, h: 40.0 };
    assert_eq!(a.text(), "cutout left 10/20.5 30 x 40");
    assert_eq!(RestrictedArea::parse(&a.text()), Some(a.clone()));
    assert_eq!(RestrictedArea::parse("Placing PLATE 0/0 550x20 mm").map(|p| (p.kind, p.face, p.w, p.h)), Some((Restriction::Placing, "plate".into(), 550.0, 20.0)));
    for bad in ["hole plate 0/0 1 x 1", "cutout wall 0/0 1 x 1", "cutout door 0 1 x 1", "cutout door 0/0 0 x 1", "cutout door 0/0 1"] {
        assert_eq!(RestrictedArea::parse(bad), None, "{bad}");
    }
    let mut m = MountingData::default();
    assert!(m.set("Restricted areas", "placing plate 0/0 550 x 20; cutout left 10/20.5 30 x 40"));
    assert_eq!(m.restricted.len(), 2);
    assert_eq!(m.get("restricted areas").as_deref(), Some("placing plate 0/0 550 x 20; cutout left 10/20.5 30 x 40"));
    assert!(!m.set("Restricted areas", "placing nowhere 0/0 1 x 1"));
    assert_eq!(m.restricted.len(), 2, "a bad list leaves the areas");
    assert!(m.set("Restricted areas", ""));
    assert!(m.restricted.is_empty());
    let mut p = Part { number: "RIT.1".into(), ..Default::default() };
    p.mounting_data.restricted = vec![a];
    let csv = crate::csv::to_csv(std::slice::from_ref(&p));
    assert_eq!(crate::csv::from_csv(&csv).unwrap()[0].mounting_data.restricted, p.mounting_data.restricted);
}

#[test]
fn power_loss_from_the_mounting_data_or_the_tech_data() {
    let mut p = Part { tech_data: "Clearance: 25 mm\nPower loss: 7,5 W".into(), ..Default::default() };
    assert_eq!(p.power_loss(), Some(7.5));
    p.mounting_data.power_loss = 13.0;
    assert_eq!(p.power_loss(), Some(13.0));
    assert_eq!(Part::default().power_loss(), None);
}

#[test]
fn power_loss_is_read_with_its_unit() {
    for (text, w) in [("1.2 kW", 1200.0), ("1,2kW (at 40 °C)", 1200.0), ("500 mW", 0.5), ("7.5 W", 7.5), ("7.5 Watt", 7.5), ("7.5", 7.5), ("7.5 (typical)", 7.5)] {
        let mut p = Part { tech_data: format!("Power loss: {text}"), ..Default::default() };
        assert_eq!(p.power_loss(), Some(w), "{text}");
        assert_eq!((p.migrate_tech_data(), p.mounting_data.power_loss), (1, w), "{text}");
        assert_eq!(p.power_loss(), Some(w), "{text}");
    }
    // A unit that is none of power is no power loss in W; the line stays as it is.
    for text in ["40 VA", "100 BTU/h", "3 W/m"] {
        let mut p = Part { tech_data: format!("Power loss: {text}"), ..Default::default() };
        assert_eq!((p.power_loss(), p.migrate_tech_data(), p.power_loss()), (None, 0, None), "{text}");
        assert_eq!(p.tech_data, format!("Power loss: {text}"));
    }
}

#[test]
fn loads_and_temperatures_are_read_with_their_unit() {
    let near = |v: Option<f32>, want: f32| v.is_some_and(|v| (v - want).abs() < 0.01);
    for (text, kg) in [("60 kg", 60.0), ("60", 60.0), ("0.1 t", 100.0), ("100 lb", 45.36), ("100 lbs.", 45.36), ("1500 N", 152.96), ("1.5 kN", 152.96), ("500 g", 0.5)] {
        assert!(near(kilograms(text), kg), "{text}: {:?}", kilograms(text));
    }
    for (text, c) in [("55 °C", 55.0), ("55", 55.0), ("55 °", 55.0), ("55 C (derating above)", 55.0), ("131 °F", 55.0), ("131F", 55.0), ("55 ℃", 55.0), ("131℉", 55.0), ("328.15 K", 55.0)] {
        assert!(near(celsius(text), c), "{text}: {:?}", celsius(text));
    }
    assert_eq!((kilograms("13 daN"), kilograms("heavy"), celsius("55 °R"), celsius("hot")), (None, None, None, None));
}

#[test]
fn mounting_points_round_trip_through_text_json_and_csv() {
    let text = "handle rail foot 10/95/-2; receiver front 0/0/60 45 x 90";
    let mut m = MountingData::default();
    assert!(m.set("Mounting points", "Handle rail foot 10/95/-2 ; receiver front 0/0/60 45x90 mm;"));
    assert_eq!(m.get("mounting points").as_deref(), Some(text));
    assert_eq!((m.points[0].role, m.points[0].name.as_str(), m.points[1].size), (PointRole::Handle, "rail foot", Some([45.0, 90.0])));
    for bad in ["hole a 0/0", "handle 0/0", "handle a", "handle a 0/0/0/0", "handle a:b 0/0", "receiver a 0/0 0 x 9", "receiver a 0/0 9", "handle a 0/0; receiver a 1/1", "handle a nan/0"] {
        assert!(!m.set("Mounting points", bad), "{bad}");
    }
    assert_eq!(m.points.len(), 2, "a bad list leaves the points");
    let p = Part { number: "P.1".into(), mounting_data: m.clone(), native_macro: Some(serde_json::json!({ "name": "M" }).into()), ..Default::default() };
    let csv = crate::csv::to_csv(std::slice::from_ref(&p));
    assert_eq!(crate::csv::from_csv(&csv).unwrap()[0].mounting_data.points, m.points);
    let json = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<Part>(&json).unwrap(), p);
    // A variant has the points and the macro of its base.
    let variant = Part { number: "P.2".into(), variant_of: "P.1".into(), ..Default::default() };
    let whole = crate::variant::resolve(&variant, &|n| (n == "P.1").then_some(&p));
    assert_eq!((&whole.mounting_data.points, &whole.native_macro), (&m.points, &p.native_macro));
    // Data without them is written as before.
    let old = serde_json::to_string(&Part { number: "P.3".into(), ..Default::default() }).unwrap();
    assert!(!old.contains("points") && !old.contains("native_macro"));
    assert!(m.set("Mounting points", "") && m.points.is_empty());
}
