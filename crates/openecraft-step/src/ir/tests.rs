use super::*;
use monstertruck_io::cadmpeg::to_bodies;
use std::f64::consts::{FRAC_PI_2, PI};

fn near(a: V3, b: V3) -> bool {
    length(sub(a, b)) < 1e-9
}

/// The ends of an edge on the curve the model got.
fn ends(geometry: EdgeGeometry, range: [f64; 2]) -> [V3; 2] {
    let (geometry, range) = curve(geometry, Some(range)).unwrap();
    let range = range.unwrap();
    assert!(range[0] < range[1], "{range:?}");
    range.map(|t| {
        let p = curve_point_solved(EvaluationAdmission::Standard, &geometry, t).unwrap().get();
        [p.x, p.y, p.z]
    })
}

#[test]
fn edges_against_their_curve_keep_their_ends() {
    let circle = EdgeGeometry::Circle { center: [1.0, 0.0, 0.0], axis: [0.0, 0.0, 1.0], x_axis: [1.0, 0.0, 0.0], radius: 2.0 };
    let [start, end] = ends(circle.clone(), [PI, FRAC_PI_2]);
    assert!(near(start, [-1.0, 0.0, 0.0]) && near(end, [1.0, 2.0, 0.0]), "{start:?} {end:?}");
    let [start, end] = ends(circle, [FRAC_PI_2, PI]);
    assert!(near(start, [1.0, 2.0, 0.0]) && near(end, [-1.0, 0.0, 0.0]), "{start:?} {end:?}");
    // A quadratic from (0, 0, 0) to (2, 0, 0) with a weight, from its middle to its start.
    let spline = Spline { degree: 2, knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], poles: vec![[0.0, 0.0, 0.0, 1.0], [2.0, 2.0, 0.0, 2.0], [2.0, 0.0, 0.0, 1.0]] };
    let middle = spline.at(0.5);
    let [start, end] = ends(EdgeGeometry::Nurbs(spline), [0.5, 0.0]);
    assert!(near(start, middle) && near(end, [0.0; 3]), "{start:?} {end:?}");
}

#[test]
fn frames_of_a_file_are_made_square() {
    // As far off as a file with six digits.
    let x = [0.600001, 0.8, 1e-6];
    assert!(plane([0.0; 3], [0.0, 0.0, 1.000001], x).is_some());
    assert!(cylinder([0.0; 3], [0.0, 0.0, 1.0], x, 5.0).is_some());
    // No direction at all is refused.
    assert!(plane([0.0; 3], [0.0, 0.0, 1.0], [0.0, 0.0, 2.0]).is_none());
    assert!(cylinder([0.0; 3], [0.0; 3], x, 5.0).is_none());
}

/// A half disc of the radius 10 whose vertices lie `off` outside its arc.
fn half_disc(off: f64) -> CadIr {
    let mut model = Model::new();
    let r = 10.0 + off;
    let (a, b) = (model.vertex([r, 0.0, 0.0]).unwrap(), model.vertex([-r, 0.0, 0.0]).unwrap());
    let arc = EdgeGeometry::Circle { center: [0.0; 3], axis: [0.0, 0.0, 1.0], x_axis: [1.0, 0.0, 0.0], radius: 10.0 };
    let arc = model.edge((arc, Some([0.0, PI])), a.clone(), b.clone()).unwrap();
    let chord = model.edge((EdgeGeometry::Line { origin: [-r, 0.0, 0.0], direction: [1.0, 0.0, 0.0] }, None), b, a).unwrap();
    model.face(plane([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]).unwrap(), true, vec![vec![(arc, Sense::Forward), (chord, Sense::Forward)]]).unwrap();
    model.body();
    model.ir
}

#[test]
fn curves_may_end_beside_their_vertices() {
    // Within the tolerance of a file; the vertices are kept where the curve meets them.
    let mut exact = half_disc(0.0);
    loosen(&mut exact);
    assert_eq!(exact.model.vertices.len(), 2);
    let mut ir = half_disc(1e-4);
    assert!(to_bodies(&ir, "test").is_err());
    loosen(&mut ir);
    assert_eq!(to_bodies(&ir, "test").unwrap().len(), 1);
}

#[test]
fn values_that_are_not_finite_are_refused() {
    let mut model = Model::new();
    assert!(model.vertex([f64::NAN, 0.0, 0.0]).is_none());
    let (a, b) = (model.vertex([0.0; 3]).unwrap(), model.vertex([1.0, 0.0, 0.0]).unwrap());
    assert!(model.edge((EdgeGeometry::Line { origin: [f64::INFINITY; 3], direction: [1.0, 0.0, 0.0] }, None), a, b).is_none());
    model.body();
    assert!(model.ir.model.bodies.is_empty());
}
