use super::*;
use openecraft_i18n::{with_lang, Lang};

#[test]
fn the_model_of_a_mounting_plate_gives_its_size() {
    let mut part = Part { number: "RIT.1050000".into(), group: "Enclosure".into(), width: 500.0, height: 500.0, depth: 210.0, ..Default::default() };
    // A plate of 450 × 475 mm lying on its back, 2.5 mm thick.
    let obj = "v 0 0 0
v 450 0 0
v 450 2.5 475
v 0 2.5 475
f 1 2 3
f 1 3 4
";
    let msg = with_lang(Lang::En, || apply_model(&mut part, ModelKind::MountingPlate, "CAD_MPL_1050.000.obj", obj.as_bytes())).unwrap();
    assert_eq!(msg, "CAD_MPL_1050.000.obj: mounting plate of 450 × 475 mm for RIT.1050000");
    assert_eq!((part.tech_value("Mounting size"), part.model_3d.is_none()), (Some("450 x 475"), true));
    // The model of the enclosure is no plate of it.
    let body = "v 0 0 0
v 500 0 0
v 500 504 216
f 1 2 3
";
    let msg = with_lang(Lang::En, || apply_model(&mut part, ModelKind::MountingPlate, "1050.000.obj", body.as_bytes())).unwrap();
    assert!(msg.contains("does not fit"), "{msg}");
    assert_eq!(part.tech_value("Mounting size"), Some("450 x 475"));
    assert_eq!(ModelKind::MountingPlate.filter().1, ModelKind::Mesh3d.filter().1);
}

#[test]
fn models_are_assigned_to_the_part() {
    let mut part = Part { number: "NEW.PART".into(), ..Default::default() };
    let svg = r#"<svg width="45mm" height="74mm" viewBox="0 0 45 74"><rect x="0" y="0" width="45" height="74"/></svg>"#;
    let msg = apply_model(&mut part, ModelKind::Front2d, "C:\\drawings\\front.svg", svg.as_bytes()).unwrap();
    assert!(msg.starts_with("front.svg"), "{msg}");
    assert_eq!(part.model_2d.as_ref().unwrap().prims.len(), 1);

    // Without mounting data the part takes the model size.
    let obj = "v 0 0 0\nv 30 0 0\nv 30 20 0\nv 0 20 10\nf 1 2 3\nf 1 3 4\n";
    let msg = apply_model(&mut part, ModelKind::Mesh3d, "/models/part.obj", obj.as_bytes()).unwrap();
    assert!(msg.contains("part.obj") && msg.contains("NEW.PART"), "{msg}");
    assert_eq!((part.width, part.height, part.depth), (30.0, 20.0, 10.0));
    assert_eq!(part.model_3d.as_ref().unwrap().triangles.len(), 2);

    // Existing mounting data is kept.
    part.width = 45.0;
    apply_model(&mut part, ModelKind::Mesh3d, "part.obj", obj.as_bytes()).unwrap();
    assert_eq!(part.width, 45.0);

    // Broken files are reported, the part keeps its model.
    assert!(apply_model(&mut part, ModelKind::Mesh3d, "bad.stl", b"garbage").is_err());
    assert!(part.model_3d.is_some());
}

#[test]
fn faces_a_model_lacks_are_told() {
    // One face of the cuboid on a surface that is not read.
    let step = include_str!("../../../openecraft-step/src/import/cuboid_mm.step").replace("#18 = ADVANCED_FACE('', (#19), #80, .T.);", "#18 = ADVANCED_FACE('', (#19), #990, .T.);\n#990 = OFFSET_SURFACE('', #80, 0., .F.);");
    let mut part = Part { number: "NEW.PART".into(), ..Default::default() };
    let msg = with_lang(Lang::En, || apply_model(&mut part, ModelKind::Mesh3d, "part.stp", step.as_bytes())).unwrap();
    assert_eq!(msg, "part.stp: 3D model with 10 triangles (10.0 × 20.0 × 30.0 mm) assigned to NEW.PART – unreadable faces left out: 1 (OFFSET_SURFACE)");
    assert_eq!(part.model_3d.unwrap().triangles.len(), 10);

    // Without types only the number, of many types the first ones.
    let lacks = |faces, types: std::ops::Range<char>| left_out(&Missing { faces, types: types.map(String::from).collect() });
    assert_eq!(lacks(0, 'a'..'a'), None);
    assert_eq!(lacks(3, 'a'..'a').as_deref(), Some("3"));
    assert_eq!(lacks(9, 'a'..'h').as_deref(), Some("9 (a, b, c, d, e, …)"));
}

#[test]
fn model_file_filters() {
    assert_eq!(ModelKind::Front2d.filter().1, &["svg", "dxf"]);
    assert_eq!(ModelKind::Picture.filter().1, &["png", "jpg", "jpeg"]);
    assert_eq!(ModelKind::Mesh3d.filter().1, &["stl", "obj", "step", "stp", "igs", "iges", "x_t", "x_b", "xmt_txt", "xmt_bin", "ifc", "jt", "sc"]);
}

#[test]
fn files_go_to_the_reader_of_their_format() {
    let mut part = Part::default();
    for (name, format) in [("Model.STEP", "STEP"), ("model.stp", "STEP"), ("model.IGS", "IGES"), ("model.iges", "IGES"), ("model.x_t", "Parasolid"), ("model.X_B", "Parasolid"), ("model.ifc", "IFC"), ("model.jt", "JT"), ("model.sc", "SolidCraft")] {
        let err = apply_model(&mut part, ModelKind::Mesh3d, name, b"garbage").unwrap_err();
        assert!(err.contains(format), "{name}: {err}");
    }
    assert!(part.model_3d.is_none());
}

#[test]
fn jt_and_ifc_models_are_assigned() {
    let tris = [[[0.0, 0.0, 0.0], [12.0, 0.0, 0.0], [0.0, 8.0, 3.0]]];
    let jt = openecraft_jt::write_jt("part", &[openecraft_jt::Group { name: "g", bodies: vec![openecraft_jt::Body { name: "b", color: [0; 3], transparent: false, triangles: &tris }] }]);
    let mut part = Part::default();
    apply_model(&mut part, ModelKind::Mesh3d, "part.jt", &jt).unwrap();
    assert_eq!((part.width, part.height, part.depth), (12.0, 8.0, 3.0));
    let ifc = "ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n#1=IFCCARTESIANPOINT((0.,0.,0.));\n#2=IFCAXIS2PLACEMENT3D(#1,$,$);\n#3=IFCBLOCK(#2,5.,6.,7.);\n#4=IFCSHAPEREPRESENTATION($,'Body','CSG',(#3));\n#5=IFCPRODUCTDEFINITIONSHAPE($,$,(#4));\n#6=IFCBUILDINGELEMENTPROXY('x',$,$,$,$,$,#5,$,$);\nENDSEC;\nEND-ISO-10303-21;\n";
    apply_model(&mut part, ModelKind::Mesh3d, "part.ifc", ifc.as_bytes()).unwrap();
    assert_eq!(part.model_3d.as_ref().unwrap().size(), [5.0, 6.0, 7.0]);
    let design = r#"{"format": "solidcraft/76", "features": [{"id": 1, "type": "mesh_import", "meshes": [{"name": "m",
        "positions": [0, 0, 0, 4, 0, 0, 0, 9, 0, 0, 0, 2], "triangles": [0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3]}]}]}"#;
    apply_model(&mut part, ModelKind::Mesh3d, "part.sc", design.as_bytes()).unwrap();
    assert_eq!(part.model_3d.as_ref().unwrap().size(), [4.0, 9.0, 2.0]);
}

#[test]
fn the_3d_preview_glides_the_shorter_way_round() {
    use std::f32::consts::PI;
    // From just left of the rear to just right of it: across the rear, not the front.
    let (yaw, _, goal) = glide_angles((PI - 0.1, 0.0), (-PI + 0.1, 0.0), 0.01);
    assert!(yaw > PI - 0.1 && goal.is_some(), "{yaw}");
    let mut at = (0.6, 0.35);
    let mut goal = Some((0.0, 1.5));
    for _ in 0..200 {
        let Some(g) = goal else { break };
        let (y, p, next) = glide_angles(at, g, 1.0 / 60.0);
        (at, goal) = ((y, p), next);
    }
    assert_eq!((at, goal), ((0.0, 1.5), None));
}

#[test]
fn the_view_cube_of_the_3d_preview_turns_the_model() {
    let mut mesh = Mesh3d::default();
    mesh.add_box([0.0; 3], [100.0, 50.0, 20.0]);
    let ctx = egui::Context::default();
    let size = vec2(180.0, 160.0);
    let cube = ViewCube::compact();
    // The preview at the top left of the screen: its cube in the top right corner.
    let at = egui::pos2(size.x - cube.size().x / 2.0 - 2.0, cube.size().y / 2.0 + 2.0);
    let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let mut events = vec![vec![], vec![egui::Event::PointerMoved(at)], vec![press(true)], vec![press(false)]];
    events.extend((0..120).map(|_| vec![]));
    let mut id = None;
    for ev in events {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 300.0))), events: ev, predicted_dt: 1.0 / 60.0, ..Default::default() };
        ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
                id = Some(ui.next_auto_id().with("angles"));
                mesh_preview(ui, &mesh, size);
            });
        })
        .textures_delta
        .clear();
    }
    // The model is now seen from the part of the cube clicked.
    let (yaw, pitch) = PREVIEW_VIEW;
    let clicked = crate::view_cube::region_at(&crate::view_cube::Projection::new(yaw, pitch, at, cube.half).regions(), at).unwrap();
    let (yaw, pitch) = view_from(clicked, yaw);
    let angles: Option<(f32, f32)> = ctx.data(|d| d.get_temp(id.unwrap()));
    assert_eq!(angles, Some((yaw, pitch)));
}

#[test]
fn the_3d_preview_finds_the_edges_and_splits_large_faces() {
    let mut mesh = Mesh3d::default();
    mesh.add_box([0.0; 3], [100.0, 50.0, 20.0]);
    let normals: Vec<[f32; 3]> = mesh.triangles.iter().map(|t| {
        let v = t.map(|i| mesh.vertices[i as usize]);
        norm(cross(sub(v[1], v[0]), sub(v[2], v[0])))
    }).collect();
    // The 12 edges of the box, not the diagonals of its faces.
    assert_eq!(sharp_edges(&mesh, &normals).len(), 12);
    let mut pieces = Vec::new();
    split_triangle([[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [0.0, 50.0, 0.0]], 30.0, &mut pieces);
    let area = |v: &[[f32; 3]; 3]| {
        let c = cross(sub(v[1], v[0]), sub(v[2], v[0]));
        dot(c, c).sqrt() / 2.0
    };
    assert!(pieces.len() > 4);
    assert!((pieces.iter().map(area).sum::<f32>() - 2500.0).abs() < 0.1);
    // Each piece keeps the turning direction of the face.
    assert!(pieces.iter().all(|v| cross(sub(v[1], v[0]), sub(v[2], v[0]))[2] > 0.0));
}

#[test]
fn wire_and_clearance_summaries() {
    openecraft_i18n::with_lang(openecraft_i18n::Lang::En, || {
        let point = |min, max, wires| ConnectionPoint { pin: "1".into(), min_cross_section: min, max_cross_section: max, max_wires: wires, ..Default::default() };
        let mut p = Part::default();
        assert_eq!(wire_summary(&p), "");
        p.connection_points = vec![point(0.2, 1.5, 1), point(0.5, 4.0, 2), ConnectionPoint::default()];
        assert_eq!(wire_summary(&p), "0.2 – 4 mm², 2 wires per connection point");
        p.connection_points = vec![point(0.0, 2.5, 0)];
        assert_eq!(wire_summary(&p), "up to 2.5 mm²");
        p.connection_points = vec![point(0.0, 0.0, 3)];
        assert_eq!(wire_summary(&p), "3 wires per connection point");
        let md = MountingData { clearance_top: 25.0, clearance_bottom: 25.0, clearance_front: 12.5, ..Default::default() };
        assert_eq!(clearance_summary(&md), "25 mm above, 25 mm below, 12.5 mm in front");
        assert_eq!(clearance_summary(&MountingData::default()), "");
    });
}

#[test]
fn the_preview_shows_the_front_cutouts() {
    let mut part = Part { number: "MCCB".into(), width: 105.0, height: 161.0, ..Default::default() };
    part.mounting_data.front_cutouts = vec![PlacedCutout { offset: [0.0, -10.0], ..PlacedCutout::centered(Cutout::Rect { w: 95.0, h: 77.0 }) }];
    let lists = preview_cutouts(&part, Color32::BLUE);
    let front = lists.iter().find(|(_, c, _)| *c == FRONT_CUTOUT).unwrap();
    assert_eq!(front.0, part.mounting_data.front_cutouts);
    assert_ne!(FRONT_CUTOUT, DOOR_CUTOUT);
}

#[test]
fn a_light_distribution_is_assigned_to_the_part() {
    let ies = "IESNA:LM-63-2002\n[LUMINAIRE] Test downlight\nTILT=NONE\n1 1000 1 3 1 1 2 0.1 0.1 0\n1 1 10\n0 45 90\n0\n300 200 0\n";
    let mut part = Part { number: "NEW.LAMP".into(), ..Default::default() };
    let msg = with_lang(Lang::En, || apply_model(&mut part, ModelKind::Photometry, "C:\\light\\lamp.ies", ies.as_bytes())).unwrap();
    assert!(msg.starts_with("lamp.ies: light distribution with ") && msg.ends_with(" lm assigned to NEW.LAMP"), "{msg}");
    let light = part.photometry.as_ref().unwrap();
    assert_eq!((light.name.as_str(), light.max_intensity(), light.power), ("Test downlight", 300.0, 10.0));
    assert_eq!((part.width, part.model_3d.is_none()), (0.0, true), "the part itself stays as it is");
    // Another kind of file is refused, the part keeps its light distribution.
    assert!(apply_model(&mut part, ModelKind::Photometry, "lamp.obj", ies.as_bytes()).is_err());
    assert!(apply_model(&mut part, ModelKind::Photometry, "lamp.ldt", b"garbage").is_err());
    assert!(part.photometry.is_some());
    assert_eq!(ModelKind::Photometry.filter().1, &["ldt", "ies"]);
}

#[test]
fn a_summary_wraps_long_values_to_its_width() {
    // Values in the grid were laid out on one line and widened every window showing
    // the summary (data portal, part selection) beyond the screen (#774).
    let long = "Contactor, 3 main contacts, 1 auxiliary contact, coil 24 V DC, screw terminals, AC-3".repeat(4);
    let part = Part { number: "SIE.3RT2015".into(), mounting: long.clone(), accessories: vec![long], ..Default::default() };
    let ctx = egui::Context::default();
    let mut width = 0.0;
    for _ in 0..3 {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 900.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            ui.allocate_ui(egui::vec2(400.0, 800.0), |ui| part_summary(ui, &part));
            width = ui.min_rect().width();
        });
        out.textures_delta.clear();
    }
    assert!(width <= 401.0, "the summary is {width} wide");
}

#[test]
fn a_long_file_name_is_shortened_in_the_list_of_files() {
    // The file list of the part editor's Data portal tab listed a name on one line, as
    // wide as it is (#774).
    let name = format!("{}.pdf", "Operating_instructions_contactor_3RT2015_all_variants_".repeat(4));
    let files = [Attachment { id: "f1".into(), name, kind: openecraft_parts::portal::AttachmentKind::Manual, size: 2_345_678 }];
    let ctx = egui::Context::default();
    let mut width = 0.0;
    for _ in 0..3 {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 900.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            width = ui.allocate_ui(egui::vec2(400.0, 200.0), |ui| attachment_list(ui, &files)).response.rect.width();
        });
        out.textures_delta.clear();
    }
    assert!(width <= 401.0, "the list is {width} wide");
}

#[test]
fn the_category_tree_changes_the_order_of_the_part_browser() {
    let part = |number: &str, top_group: TopGroup, group: &str, subgroup: &str| Part { number: number.into(), top_group, group: group.into(), subgroup: subgroup.into(), manufacturer: "ACME".into(), ..Default::default() };
    let parts = [
        part("K10", TopGroup::Electrical, "Relays, contactors", "Relay"),
        part("K2", TopGroup::Electrical, "Relays, contactors", "Power contactor"),
        part("F1", TopGroup::Electrical, "Safety devices", "Fuse"),
        part("M1", TopGroup::Mechanics, "Mounting", ""),
        part("V1", TopGroup::Fluid, "Valves", ""),
    ];
    let refs: Vec<&Part> = parts.iter().collect();
    type Shape = Vec<(String, Vec<(String, Vec<String>)>)>;
    let shape = |groups: &PartGroups| -> Shape {
        groups.iter().map(|(top, gs)| (top.clone(), gs.iter().map(|(g, subs)| (g.clone(), subs.iter().map(|(s, list)| format!("{s}:{}", list.iter().map(|p| p.number.as_str()).collect::<Vec<_>>().join(","))).collect())).collect())).collect()
    };
    let tops = |groups: &PartGroups| groups.iter().map(|(t, _)| t.clone()).collect::<Vec<_>>();
    with_lang(Lang::En, || {
        let filter = PartFilter::default();
        let normal = part_groups(&refs, &filter, &CategoryOrder::default());
        assert_eq!(tops(&normal), ["Electrical engineering", "Fluid power", "Mechanics"]);
        assert_eq!(shape(&normal)[0].1, [
            ("Relays, contactors".to_string(), vec!["Power contactor:K2".to_string(), "Relay:K10".to_string()]),
            ("Safety devices".to_string(), vec!["Fuse:F1".to_string()]),
        ]);
        // The categories named come first on every level, in the order of the tree.
        let order = CategoryOrder::parse("Mechanics\nSafety devices; relay");
        let ordered = part_groups(&refs, &filter, &order);
        assert_eq!(tops(&ordered), ["Mechanics", "Electrical engineering", "Fluid power"]);
        assert_eq!(shape(&ordered)[1].1, [
            ("Safety devices".to_string(), vec!["Fuse:F1".to_string()]),
            ("Relays, contactors".to_string(), vec!["Relay:K10".to_string(), "Power contactor:K2".to_string()]),
        ]);
        // The first level of another grouping too; a filter still filters.
        let by_maker = PartFilter { grouping: Grouping::Manufacturer, text: "K".into(), ..Default::default() };
        let made = part_groups(&refs, &by_maker, &order);
        assert_eq!(tops(&made), ["ACME"]);
        assert_eq!(made[0].1.iter().map(|(g, _)| g.as_str()).collect::<Vec<_>>(), ["Relays, contactors"]);
    });
    // Shown names count as well as stored ones.
    with_lang(Lang::De, || {
        let order = CategoryOrder::parse(tr(TopGroup::Fluid.title()));
        assert_eq!(part_groups(&refs, &PartFilter::default(), &order)[0].0, tr(TopGroup::Fluid.title()));
    });
}

#[test]
fn an_stl_file_is_read_in_the_unit_and_with_the_up_axis_of_the_import_settings() {
    use openecraft_parts::import3d::{ModelUnit, UpAxis};
    let stl = "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 2 0\nendloop\nendfacet\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 0 3\nendloop\nendfacet\nendsolid t\n";
    let read = |options: openecraft_step::ImportOptions| parse_model_3d_with("box.stl", stl.as_bytes(), &options).unwrap().0.size();
    assert_eq!(read(Default::default()), [1.0, 2.0, 3.0]);
    assert_eq!(read(openecraft_step::ImportOptions { unit: ModelUnit::Centimetre, ..Default::default() }), [10.0, 20.0, 30.0]);
    assert_eq!(read(openecraft_step::ImportOptions { up: UpAxis::Z, ..Default::default() }), [1.0, 3.0, 2.0]);
}

/// Roadmap 4.4: a typed currency becomes one row when the field is left, not one per letter.
#[test]
fn a_typed_currency_adds_a_price() {
    let ctx = egui::Context::default();
    let mut part = Part { currency: "EUR".into(), price_unit: 10, ..Default::default() };
    let at = egui::pos2(10.0, 10.0);
    let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let enter = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() };
    for (i, events) in [vec![], vec![egui::Event::PointerMoved(at), press(true)], vec![press(false)], vec![egui::Event::Text("us".into())], vec![egui::Event::Text("d".into())], vec![enter], vec![]].into_iter().enumerate() {
        assert_eq!(part.prices.len(), usize::from(i > 5), "frame {i}");
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 300.0))), events, ..Default::default() };
        ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| further_prices(ui, &mut part));
        })
        .textures_delta
        .clear();
    }
    assert_eq!(part.prices.get("USD"), Some(&openecraft_parts::ListPrice { price: 0.0, price_unit: 10 }));
    assert_eq!(part.price_in("USD"), None, "not priced until a price is typed");
}

#[test]
fn a_macro_file_with_one_window_macro_becomes_the_macro_of_the_part() {
    let mut part = Part { number: "P.1".into(), ..Default::default() };
    let one = br#"{"macros":[{"name":"Drive","kind":"Window","clip":{"parts":[{"number":"P.1","native_macro":{"name":"old"}}]}}]}"#;
    let msg = with_lang(Lang::En, || apply_model(&mut part, ModelKind::Macro, "drive.json", one)).unwrap();
    assert_eq!(msg, "drive.json: macro Drive assigned to P.1");
    let m = part.native_macro.clone().unwrap();
    assert_eq!(m["clip"]["parts"], serde_json::json!([{ "number": "P.1" }]));
    for bad in [&br#"{"macros":[]}"#[..], br#"{"name":"Page","kind":"Page","clip":{}}"#, br#"{"number":"P.1"}"#, b"[]", b"no json"] {
        assert!(apply_model(&mut part, ModelKind::Macro, "bad.json", bad).is_err());
    }
    assert_eq!(part.native_macro, Some(m));
}

#[test]
fn a_collected_datasheet_is_a_link_of_the_summary_in_the_editor_only() {
    let part = Part { number: "P1".into(), datasheet: "document:manual.pdf".into(), ..Default::default() };
    let ctx = egui::Context::default();
    let height = |ctx: &egui::Context| {
        let mut height = 0.0;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            part_summary(ui, &part);
            height = ui.min_rect().height();
        })
        .textures_delta
        .clear();
        height
    };
    let without = height(&ctx);
    crate::links::offer(&ctx, 0);
    assert!(height(&ctx) > without);
}

/// The part editor's General tab in one context, typed into like a user does.
struct Typist {
    ctx: egui::Context,
    state: EditorState,
    part: Part,
}

impl Typist {
    fn new(group: &str, subgroup: &str) -> Typist {
        Typist { ctx: egui::Context::default(), state: EditorState::default(), part: Part { group: group.into(), subgroup: subgroup.into(), ..Default::default() } }
    }

    /// One frame with `events`; every text painted in it.
    fn frame(&mut self, events: Vec<egui::Event>) -> Vec<(String, egui::Rect)> {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 1200.0))), events, ..Default::default() };
        let known = KnownParts { numbers: Vec::new(), ..Default::default() };
        let mut out = self.ctx.run_ui(input, |ui| {
            part_editor(ui, &mut self.part, &mut self.state, &known, false);
        });
        out.textures_delta.clear();
        out.shapes.iter().filter_map(|s| match &s.shape {
            Shape::Text(t) => Some((t.galley.text().to_string(), t.visual_bounding_rect())),
            _ => None,
        }).collect()
    }

    fn shows(&mut self, text: &str) -> bool {
        self.frame(Vec::new());
        self.frame(Vec::new()).iter().any(|(t, _)| t == text)
    }

    fn click(&mut self, pos: Pos2) {
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]);
    }

    /// Clicks into the field showing `text` and marks all of it.
    fn enter(&mut self, text: &str) {
        self.frame(Vec::new());
        let at = self.frame(Vec::new()).into_iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("no field shows {text}")).1.center();
        self.click(at);
        self.key(egui::Key::A, egui::Modifiers::COMMAND);
    }

    fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) {
        self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
    }

    /// Types `text` a character a frame; the field shows what was typed after each.
    fn types(&mut self, text: &str) {
        let mut typed = String::new();
        for c in text.chars() {
            self.frame(vec![egui::Event::Text(c.to_string())]);
            typed.push(c);
            assert!(self.shows(&typed), "the field does not show {typed}");
        }
    }
}

#[test]
fn the_group_fields_show_and_store_translated_names() {
    with_lang(Lang::De, || {
        let mut t = Typist::new("Terminals", "Feed-through terminal");
        assert!(t.shows("Klemmen") && t.shows("Durchgangsklemme") && !t.shows("Terminals") && !t.shows("Feed-through terminal"));
        assert_eq!((t.part.group.as_str(), t.part.subgroup.as_str()), ("Terminals", "Feed-through terminal"), "showing changes nothing");
        // Switching the language shows the other name at once.
        with_lang(Lang::Fr, || assert!(t.shows("Bornes") && !t.shows("Klemmen")));

        // A German name is stored in English, in the letters typed until the field is left.
        t.enter("Klemmen");
        t.types("ventile");
        assert_eq!(t.part.group, "Valves");
        t.click(Pos2::new(900.0, 1100.0));
        assert!(t.shows("Ventile") && !t.shows("ventile"));
        // An English name on the way to another text does not turn into the German one.
        t.enter("Ventile");
        t.types("Valves XL");
        assert_eq!(t.part.group, "Valves XL");
        t.click(Pos2::new(900.0, 1100.0));
        assert!(t.shows("Valves XL"));
        // Pasted at once.
        t.enter("Durchgangsklemme");
        t.frame(vec![egui::Event::Paste("Endhalter".into())]);
        assert_eq!(t.part.subgroup, "End bracket");
    });
}

#[test]
fn a_group_with_the_translation_of_another_keeps_its_name() {
    with_lang(Lang::De, || {
        let mut t = Typist::new("Protection devices", "");
        t.enter("Schutzeinrichtungen");
        t.key(egui::Key::End, egui::Modifiers::NONE);
        t.frame(vec![egui::Event::Text("x".into())]);
        assert_eq!(t.part.group, "Schutzeinrichtungenx");
        t.key(egui::Key::Backspace, egui::Modifiers::NONE);
        assert_eq!(t.part.group, "Protection devices");
    });
}

#[test]
fn the_filter_of_the_part_tree_shows_translated_groups() {
    let part = Part { group: "Terminals".into(), ..Default::default() };
    let mut filter = PartFilter { group: Some("Terminals".into()), top_group: Some(TopGroup::Fluid), ..Default::default() };
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|s| s.animation_time = 0.0);
    let mut frame = |events: Vec<egui::Event>| -> Vec<(String, Pos2)> {
        let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| part_filter(ui, "t", &[&part], &mut filter));
        out.textures_delta.clear();
        out.shapes.iter().filter_map(|s| if let Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect().center())) } else { None }).collect()
    };
    with_lang(Lang::De, || {
        // The criteria are folded at the start.
        frame(Vec::new());
        let pos = frame(Vec::new()).into_iter().find(|(t, _)| t == tr("Filter criteria")).unwrap().1;
        frame(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            frame(vec![egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
        }
        frame(Vec::new());
        let texts = frame(Vec::new());
        assert!(["Klemmen", tr(TopGroup::Fluid.title())].iter().all(|shown| texts.iter().any(|(t, _)| t == shown)), "{texts:?}");
    });
}

#[test]
fn the_graphics_tab_sets_the_default_symbol_variant_and_removes_others() {
    let entry = |key: &str| serde_json::json!({ "function_type": 1, "symbol": { "key": key, "name": key, "pins": [{ "label": "1" }] } }).into();
    let mut part = Part { number: "P.1".into(), eplan_variants: vec![entry("first"), entry("second")], ..Default::default() };
    // Only the first symbol is in the project.
    let mut state = EditorState { tab: PartTab::Graphics, symbols: Some(["first".to_string()].into()), ..Default::default() };
    let ctx = egui::Context::default();
    // Clicks the `nth` text `text` of the tab.
    let click = |part: &mut Part, state: &mut EditorState, text: &str, nth: usize| {
        let mut at = None;
        for events in [None, None, Some(true), Some(false), None] {
            let mut input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 1600.0))), ..Default::default() };
            if let (Some(pressed), Some(pos)) = (events, at) {
                input.events = vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }];
            }
            let mut out = ctx.run_ui(input, |ui| _ = with_lang(Lang::En, || part_editor(ui, part, state, &KnownParts::default(), false)));
            let found: Vec<egui::Pos2> = out.shapes.iter().filter_map(|s| match &s.shape {
                Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() / 2.0),
                _ => None,
            }).collect();
            at = at.or_else(|| found.get(nth).copied());
            out.textures_delta.clear();
        }
        assert!(at.is_some(), "{text} {nth}");
    };
    click(&mut part, &mut state, "Edit symbol", 1);
    assert_eq!(state.edit_symbol, None, "the project does not have it");
    click(&mut part, &mut state, "Edit symbol", 0);
    assert_eq!(state.edit_symbol.as_deref(), Some("first"));
    click(&mut part, &mut state, "Set as default", 1);
    assert_eq!(part.eplan_choices.default, "second");
    click(&mut part, &mut state, "first", 0);
    // The other sections of the tab have no Remove button without their models.
    click(&mut part, &mut state, "Remove", 0);
    assert_eq!((part.eplan_variants.len(), part.eplan_choices.removed.contains("first")), (1, true));
}

#[test]
fn the_functions_tab_sets_the_symbol_and_the_default_unless_the_part_is_only_looked_at() {
    let entry = serde_json::json!({ "function_type": 1, "symbol": { "key": "user:ema:K:1:0", "name": "Imported coil", "pins": [{ "label": "A1" }, { "label": "A2" }] } });
    let mut part = Part { number: "P.1".into(), functions: vec![FunctionTemplate::new(FnKind::Coil, "A1 A2"), FunctionTemplate::new(FnKind::No, "13 14")], eplan_variants: vec![entry.into()], ..Default::default() };
    let offer = |key: &'static str, name: &'static str, kind, points| FunctionSymbol { key, name, kind, points };
    let function_symbols = vec![offer("coil", "Coil of the library", FnKind::Coil, 2), offer("user:three", "Coil with three", FnKind::Coil, 3), offer("no", "Contact of the library", FnKind::No, 2)];
    let mut state = EditorState { tab: PartTab::Functions, function_symbols, ..Default::default() };
    // Clicks at the place the texts of a frame give, after `clicks` before it; the texts of the last frame.
    let frame = |ctx: &egui::Context, part: &mut Part, state: &mut EditorState, click: Option<egui::Pos2>| -> Vec<(String, egui::Rect)> {
        let mut shown = Vec::new();
        for pressed in [None, Some(true), Some(false), None, None] {
            let mut input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 900.0))), ..Default::default() };
            if let (Some(pressed), Some(pos)) = (pressed, click) {
                input.events = vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }];
            }
            let mut out = ctx.run_ui(input, |ui| _ = with_lang(Lang::En, || part_editor(ui, part, state, &KnownParts::default(), false)));
            shown = out.shapes.iter().filter_map(|s| match &s.shape {
                Shape::Text(t) => Some((t.galley.text().to_string(), egui::Rect::from_min_size(t.pos, t.galley.size()))),
                _ => None,
            }).collect();
            out.textures_delta.clear();
        }
        shown
    };
    let at = |shown: &[(String, egui::Rect)], text: &str, nth: usize| shown.iter().filter(|(t, _)| t == text).nth(nth).unwrap_or_else(|| panic!("{text} {nth} in {shown:?}")).1;
    // The mark of a row is in the column of its title, at the height of its symbol.
    let mark = |shown: &[(String, egui::Rect)], row: usize| egui::pos2(at(shown, "Default", 0).left() + 6.0, at(shown, "(by its kind)", row).center().y);

    let ctx = egui::Context::default();
    state.read_only = true;
    let shown = frame(&ctx, &mut part, &mut state, None);
    let before = part.clone();
    frame(&ctx, &mut part, &mut state, Some(mark(&shown, 1)));
    let shown = frame(&ctx, &mut part, &mut state, Some(at(&shown, "(by its kind)", 0).center()));
    assert!(part == before && !shown.iter().any(|(t, _)| t == "Coil of the library"), "read only");
    state.read_only = false;

    frame(&ctx, &mut part, &mut state, Some(mark(&shown, 1)));
    assert_eq!(part.functions.iter().map(|f| f.default).collect::<Vec<_>>(), [false, true]);
    frame(&ctx, &mut part, &mut state, Some(mark(&shown, 0)));
    assert_eq!(part.functions.iter().map(|f| f.default).collect::<Vec<_>>(), [true, false], "one function has the mark");
    frame(&ctx, &mut part, &mut state, Some(mark(&shown, 0)));
    assert!(part.functions.iter().all(|f| !f.default), "a second click takes it away");

    // The coil is offered the variant of the part and the symbols of its kind with two points.
    let open = frame(&ctx, &mut part, &mut state, Some(at(&shown, "(by its kind)", 0).center()));
    assert!(["Coil with three", "Contact of the library"].iter().all(|n| !open.iter().any(|(t, _)| t == n)));
    frame(&ctx, &mut part, &mut state, Some(at(&open, "Imported coil", 0).center()));
    assert_eq!(part.functions[0].symbol, "user:ema:K:1:0");
    let open = frame(&ctx, &mut part, &mut state, Some(at(&shown, "(by its kind)", 0).center()));
    frame(&ctx, &mut part, &mut state, Some(at(&open, "Coil of the library", 0).center()));
    assert_eq!((part.functions[0].symbol.as_str(), part.functions[1].symbol.as_str()), ("coil", ""));
}

/// A drawing with two blocks of the size 10 × 20 and 20 × 20 side by side.
const TWO_VIEWS: &str = "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nFRONT\n10\n0\n20\n0\n0\nLINE\n10\n0\n20\n0\n11\n10\n21\n20\n0\nENDBLK\n0\nBLOCK\n2\nLEFT\n10\n0\n20\n0\n0\nLINE\n10\n0\n20\n0\n11\n20\n21\n20\n0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nINSERT\n2\nFRONT\n10\n0\n20\n0\n0\nINSERT\n2\nLEFT\n10\n30\n20\n0\n0\nENDSEC\n0\nEOF\n";

#[test]
fn a_dxf_front_view_offers_its_views() {
    let mut part = Part { number: "WAGO.1".into(), ..Default::default() };
    let model = read_model(ModelKind::Front2d, "C:/wago/Views.DXF", TWO_VIEWS.as_bytes()).unwrap();
    let mut state = EditorState::default();
    state.offer_views("WAGO.1", &model);
    let msg = with_lang(Lang::En, || assign_model(&mut part, "C:/wago/Views.DXF", model));
    assert_eq!(msg, "Views.DXF: 2D front view with 2 elements assigned to WAGO.1");
    let size = |m: &Model2d| (m.width, m.height);
    assert_eq!(size(part.model_2d.as_ref().unwrap()), (50.0, 20.0));
    let offered = state.views.as_ref().unwrap();
    let views: Vec<_> = offered.views.iter().map(|(name, m)| (name.clone(), size(m))).collect();
    let block = |name: &str| ViewName::Block(name.into());
    assert_eq!(views, [(ViewName::Drawing, (50.0, 20.0)), (block("FRONT"), (10.0, 20.0)), (block("LEFT"), (20.0, 20.0))]);

    // A damaged file changes nothing; the one view of an SVG file leaves no choice.
    let before = part.clone();
    assert!(apply_model(&mut part, ModelKind::Front2d, "views.dxf", &TWO_VIEWS.as_bytes()[..200]).is_err());
    assert!(apply_model(&mut part, ModelKind::Front2d, "views.dxf", b"").is_err());
    assert!(part == before);
    state.offer_views("WAGO.1", &read_model(ModelKind::Front2d, "a.svg", br#"<svg><line x1="0" y1="0" x2="5" y2="5"/></svg>"#).unwrap());
    assert!(state.views.is_none());
}

/// Clicks the button `text` of the Graphics tab.
fn click_on_graphics(part: &mut Part, state: &mut EditorState, text: &str) -> Option<ModelKind> {
    fn find(s: &Shape, text: &str) -> Option<Pos2> {
        match s {
            Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() / 2.0),
            Shape::Vec(v) => v.iter().find_map(|s| find(s, text)),
            _ => None,
        }
    }
    let ctx = egui::Context::default();
    let (mut at, mut asked) = (None, None);
    for step in 0..4 {
        let button = |pressed| egui::Event::PointerButton { pos: at.unwrap(), button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let events = match step {
            2 => vec![egui::Event::PointerMoved(at.unwrap()), button(true)],
            3 => vec![button(false)],
            _ => vec![],
        };
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(900.0, 1400.0))), events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| asked = graphics_tab(ui, part, state).or(asked));
        out.textures_delta.clear();
        if step == 1 {
            at = out.shapes.iter().find_map(|s| find(&s.shape, text));
            assert!(at.is_some(), "no button {text}");
        }
    }
    asked
}

#[test]
fn the_graphics_tab_turns_and_scales_the_front_view() {
    with_lang(Lang::En, || {
        let mut part = Part { number: "WAGO.1".into(), width: 5.0, height: 2.0, ..Default::default() };
        let mut state = EditorState::default();
        apply_model(&mut part, ModelKind::Front2d, "views.dxf", TWO_VIEWS.as_bytes()).unwrap();
        let size = |p: &Part| p.model_2d.as_ref().map(|m| [m.width, m.height]).unwrap();
        click_on_graphics(&mut part, &mut state, "Scale to the width of the part");
        assert_eq!(size(&part), [5.0, 2.0]);
        click_on_graphics(&mut part, &mut state, "Rotate 90°");
        assert_eq!(size(&part), [2.0, 5.0]);
        click_on_graphics(&mut part, &mut state, "Use drawing size as mounting data");
        assert_eq!((part.width, part.height), (2.0, 5.0));
        assert_eq!(click_on_graphics(&mut part, &mut state, "Import PNG / JPG…"), Some(ModelKind::Picture));
    });
}

#[test]
fn a_code_and_the_name_of_a_manufacturer_are_one_branch_of_the_tree() {
    let part = |number: &str, maker: &str| Part { number: number.into(), manufacturer: maker.into(), supplier: maker.into(), ..Default::default() };
    let parts = [part("K1", "SIE"), part("K2", "Siemens"), part("K3", "ABB")];
    let refs: Vec<&Part> = parts.iter().collect();
    for grouping in [Grouping::Manufacturer, Grouping::Supplier] {
        let filter = PartFilter { grouping, ..Default::default() };
        let tops = |order: &str| part_groups(&refs, &filter, &CategoryOrder::parse(order)).into_iter().map(|(t, _)| t).collect::<Vec<_>>();
        assert_eq!(tops(""), ["ABB", "Siemens"]);
        assert_eq!(tops("SIE"), ["Siemens", "ABB"]);
        assert_eq!(tops("Siemens"), ["Siemens", "ABB"]);
    }
}

#[test]
fn the_front_view_is_drawn_from_the_3d_model() {
    with_lang(Lang::En, || {
        let mut mesh = Mesh3d::default();
        mesh.add_box([0.0; 3], [40.0, 80.0, 30.0]);
        let mut part = Part { number: "WAGO.1".into(), width: 40.0, height: 80.0, depth: 30.0, model_3d: Some(mesh.into()), ..Default::default() };
        let mut state = EditorState::default();
        // The views of a drawing that was removed are not those of the model.
        state.offer_views("WAGO.1", &read_model(ModelKind::Front2d, "views.dxf", TWO_VIEWS.as_bytes()).unwrap());
        click_on_graphics(&mut part, &mut state, "Create from the 3D model");
        let front = part.model_2d.clone().unwrap();
        assert_eq!((front.width, front.height, front.prims.len()), (40.0, 80.0, 1));
        assert!(state.views.is_none());

        // A model without a surface says why there is no front view, until another file is read.
        part.model_2d = None;
        part.model_3d = Some(Mesh3d::default().into());
        click_on_graphics(&mut part, &mut state, "Create from the 3D model");
        assert!(part.model_2d.is_none());
        assert_eq!(state.no_front, Some(("WAGO.1".to_string(), NoFrontView::Empty)));
        click_on_graphics(&mut part, &mut state, "The 3D model has no surface that is visible from the front.");
        state.offer_views("WAGO.1", &read_model(ModelKind::Front2d, "views.dxf", TWO_VIEWS.as_bytes()).unwrap());
        assert_eq!(state.no_front, None);
    });
}
