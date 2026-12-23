use super::*;

/// Parameter ranges of circular edges from their vertices: a unit circle about z with
/// vertices at 0°, 90° and 180°.
#[test]
fn arcs_get_their_range_from_their_vertices() {
    use cadmpeg_ir::features::FinitePoint3;
    use cadmpeg_ir::geometry::{analytic::CircleCurve, Curve};
    use cadmpeg_ir::ids::{CurveId, EdgeId, PointId, VertexId};
    use cadmpeg_ir::topology::{Edge, EdgeCarrier, Point, Vertex};
    use std::f64::consts::{FRAC_PI_2, PI, TAU};
    let mut ir = CadIr::empty();
    let point = |k: usize| PointId::mint(format!("test:brep:point#{k}")).unwrap();
    let vertex = |k: usize| VertexId::mint(format!("test:brep:vertex#{k}")).unwrap();
    let circle = CurveId::mint("test:brep:curve#0").unwrap();
    for (k, (x, y)) in [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)].into_iter().enumerate() {
        ir.model.points.push(Point::new(point(k), FinitePoint3::new(IrPoint::new(x, y, 0.0)).unwrap(), None));
        ir.model.vertices.push(Vertex { id: vertex(k), point: point(k), tolerance: None });
    }
    ir.model.curves.push(Curve {
        id: circle.clone(),
        geometry: CurveGeometry::Solved(SolvedCurveGeometry::Circle(CircleCurve::try_new(IrPoint::new(0.0, 0.0, 0.0), IrVector::new(0.0, 0.0, 1.0), IrVector::new(1.0, 0.0, 0.0), 1.0).unwrap())),
        parameter_range: None,
        source_object: None,
    });
    let edges = [(0, 1), (1, 0), (2, 2), (1, 2)];
    for (k, (start, end)) in edges.into_iter().enumerate() {
        let id = EdgeId::mint(format!("test:brep:edge#{k}")).unwrap();
        ir.model.edges.push(Edge { id, carrier: EdgeCarrier::unbounded(Some(circle.clone())), start: vertex(start), end: vertex(end), tolerance: None });
    }
    fill_arc_ranges(&mut ir);
    let ranges: Vec<[f64; 2]> = ir.model.edges.iter().map(|e| e.param_range().unwrap().get()).collect();
    // Counter-clockwise from start to end; a closed edge once round.
    for (got, want) in ranges.iter().zip([[0.0, FRAC_PI_2], [FRAC_PI_2, TAU], [PI, PI + TAU], [FRAC_PI_2, PI]]) {
        assert!((got[0] - want[0]).abs() < 1e-9 && (got[1] - want[1]).abs() < 1e-9, "{got:?} != {want:?}");
    }
}

#[test]
fn placements_written_from_the_assembly_to_the_part_are_found() {
    use super::super::tests::turned_assembly;
    // As SolidWorks writes them: the transformation from the placement in the assembly
    // to the origin of the part (`import::tests`).
    let mut file = turned_assembly()
        .replacen("#10 = SHAPE_REPRESENTATION('', (#16), #11);", "#10 = SHAPE_REPRESENTATION('', (#16,#980), #11);\n#980 = AXIS2_PLACEMENT_3D('',#1006,#1007,#1008);", 1)
        .replace("REPRESENTATION_RELATIONSHIP('','',#10,#1004)", "REPRESENTATION_RELATIONSHIP('','',#1004,#10)");
    for placement in [1101, 1111] {
        file = file.replacen(&format!("ITEM_DEFINED_TRANSFORMATION('','',#1009,#{placement});"), &format!("ITEM_DEFINED_TRANSFORMATION('','',#{placement},#980);"), 1);
    }
    assert_eq!(reversed_placements(&entities(&file)), HashSet::from([1102, 1112]));
    assert!(reversed_placements(&entities(&turned_assembly())).is_empty());
    assert_size(&read(file.as_bytes(), &|_| false, &ImportOptions::default()).unwrap().0, [50.0, 20.0, 30.0]);
}

/// cadmpeg goes by the order of the two representations in the relationship, which need not
/// be the one of the two placements.
#[test]
fn placements_are_read_by_what_they_belong_to() {
    use super::super::tests::turned_assembly;
    let size = |file: &str| read(file.as_bytes(), &|_| false, &ImportOptions::default()).unwrap().0;
    // The representation of the assembly first, both placements from the assembly.
    let swapped = turned_assembly().replace("REPRESENTATION_RELATIONSHIP('','',#10,#1004)", "REPRESENTATION_RELATIONSHIP('','',#1004,#10)");
    assert!(reversed_placements(&entities(&swapped)).is_empty());
    assert_eq!(decoded_reversed(&entities(&swapped)), HashSet::from([1102, 1112]));
    assert_size(&size(&swapped), [50.0, 20.0, 30.0]);
    // The representation of the part first, the placement in the assembly before the origin.
    let mut file = turned_assembly().replacen("#10 = SHAPE_REPRESENTATION('', (#16), #11);", "#10 = SHAPE_REPRESENTATION('', (#16,#980), #11);\n#980 = AXIS2_PLACEMENT_3D('',#1006,#1007,#1008);", 1);
    for placement in [1101, 1111] {
        file = file.replacen(&format!("ITEM_DEFINED_TRANSFORMATION('','',#1009,#{placement});"), &format!("ITEM_DEFINED_TRANSFORMATION('','',#{placement},#980);"), 1);
    }
    assert_eq!(reversed_placements(&entities(&file)), HashSet::from([1102, 1112]));
    assert!(decoded_reversed(&entities(&file)).is_empty());
    assert_size(&size(&file), [50.0, 20.0, 30.0]);
}

#[test]
fn products_linked_through_a_further_representation_are_found() {
    use super::super::tests::{assembly_file, CUBOID_MM};
    // As CADENAS and CATIA write them (`import::tests`).
    let indirect = CUBOID_MM.replacen(
        "#10 = SHAPE_REPRESENTATION('', (#16), #11);",
        "#10 = SHAPE_REPRESENTATION('', (#990), #11);\n#990 = AXIS2_PLACEMENT_3D('',#993,#994,#995);\n#993 = CARTESIAN_POINT('',(0.,0.,0.));\n#994 = DIRECTION('',(0.,0.,1.));\n#995 = DIRECTION('',(1.,0.,0.));\n#991 = ADVANCED_BREP_SHAPE_REPRESENTATION('',(#16),#11);\n#992 = SHAPE_REPRESENTATION_RELATIONSHIP('','',#10,#991);",
        1,
    );
    assert_ne!(indirect, CUBOID_MM);
    assert_eq!(representation_links(&entities(&indirect)).get(&7), Some(&vec![990, 16]));
    assert_size(&read(assembly_file(&indirect, &[0.0, 50.0]).as_bytes(), &|_| false, &ImportOptions::default()).unwrap().0, [60.0, 20.0, 30.0]);
}

fn assert_size(mesh: &Mesh3d, expected: [f32; 3]) {
    for (actual, expected) in mesh.size().into_iter().zip(expected) {
        assert!((actual - expected).abs() < 0.05, "{:?}", mesh.size());
    }
}
