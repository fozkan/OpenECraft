use super::*;

/// Two triangles of the quad `a b c d`, counter-clockwise seen from outside.
fn quad(a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]) -> [Tri; 2] {
    [[a, b, c], [a, c, d]]
}

/// A box of 10 × 20 × 30 mm, its faces pointing outwards.
pub(in crate::export3d) fn cuboid() -> Vec<Tri> {
    let (x, y, z) = (10.0, 20.0, 30.0);
    let p = |i: u8| {
        [
            if i & 1 != 0 { x } else { 0.0 },
            if i & 2 != 0 { y } else { 0.0 },
            if i & 4 != 0 { z } else { 0.0 },
        ]
    };
    [
        quad(p(0), p(2), p(3), p(1)),
        quad(p(4), p(5), p(7), p(6)),
        quad(p(0), p(1), p(5), p(4)),
        quad(p(2), p(6), p(7), p(3)),
        quad(p(0), p(4), p(6), p(2)),
        quad(p(1), p(3), p(7), p(5)),
    ]
    .concat()
}

#[test]
fn a_box_becomes_six_closed_rectangles() {
    let mesh = planar_faces(&cuboid(), |_| [1, 2, 3]);
    assert_eq!(mesh.points.len(), 8);
    let [shell] = &mesh.shells[..] else {
        panic!("one shell")
    };
    assert!(shell.closed);
    assert_eq!(shell.faces.len(), 6);
    for f in &shell.faces {
        assert_eq!(f.loops.len(), 1);
        assert_eq!(f.loops[0].len(), 4);
        assert!(area(&mesh.points, &f.loops[0], f.normal) > 0.0);
    }
}

#[test]
fn triangles_of_another_colour_stay_a_face_of_their_own() {
    let mesh = planar_faces(&cuboid(), |i| if i == 0 { [255, 0, 0] } else { [1, 2, 3] });
    assert_eq!(mesh.shells[0].faces.len(), 7);
    assert!(mesh.shells[0].closed);
}

#[test]
fn an_open_mesh_is_not_closed() {
    let tris = quad([0.0; 3], [5.0, 0.0, 0.0], [5.0, 5.0, 0.0], [0.0, 5.0, 0.0]);
    let mesh = planar_faces(&tris, |_| [0; 3]);
    assert!(!mesh.shells[0].closed);
    assert_eq!(mesh.shells[0].faces.len(), 1);
    assert_eq!(mesh.shells[0].faces[0].loops[0].len(), 4);
}

#[test]
fn a_plate_with_a_hole_has_an_outer_loop_and_a_hole() {
    let o = |x: f32, y: f32| [x, y, 0.0];
    let tris = [
        quad(o(0.0, 0.0), o(9.0, 0.0), o(6.0, 3.0), o(3.0, 3.0)),
        quad(o(9.0, 0.0), o(9.0, 9.0), o(6.0, 6.0), o(6.0, 3.0)),
        quad(o(9.0, 9.0), o(0.0, 9.0), o(3.0, 6.0), o(6.0, 6.0)),
        quad(o(0.0, 9.0), o(0.0, 0.0), o(3.0, 3.0), o(3.0, 6.0)),
    ]
    .concat();
    let mesh = planar_faces(&tris, |_| [0; 3]);
    assert_eq!(mesh.shells[0].faces.len(), 1);
    let f = &mesh.shells[0].faces[0];
    assert_eq!(f.loops.iter().map(Vec::len).collect::<Vec<_>>(), [4, 4]);
    assert!((area(&mesh.points, &f.loops[0], f.normal) - 81.0).abs() < 1e-3);
    assert!((area(&mesh.points, &f.loops[1], f.normal) + 9.0).abs() < 1e-3);
}

#[test]
fn separate_boxes_are_separate_closed_shells_beside_an_open_one() {
    let moved = |d: f32| {
        cuboid()
            .into_iter()
            .map(|t| t.map(|p| [p[0] + d, p[1], p[2]]))
            .collect::<Vec<_>>()
    };
    let sheet = quad(
        [0.0, 0.0, 50.0],
        [5.0, 0.0, 50.0],
        [5.0, 5.0, 50.0],
        [0.0, 5.0, 50.0],
    );
    let tris = [moved(0.0), moved(100.0), sheet.to_vec()].concat();
    let mesh = planar_faces(&tris, |_| [0; 3]);
    let mut kinds: Vec<(bool, usize)> = mesh
        .shells
        .iter()
        .map(|s| (s.closed, s.faces.len()))
        .collect();
    kinds.sort();
    assert_eq!(kinds, [(false, 1), (true, 6), (true, 6)]);
}

#[test]
fn boxes_touching_at_an_edge_stay_two_solids() {
    // The second box sits on the diagonal of the first: they share the edge x = 10, y = 20.
    let moved = cuboid()
        .into_iter()
        .map(|t| t.map(|p| [p[0] + 10.0, p[1] + 20.0, p[2]]))
        .collect::<Vec<_>>();
    let mesh = planar_faces(&[cuboid(), moved].concat(), |_| [0; 3]);
    assert_eq!(
        mesh.shells
            .iter()
            .map(|s| (s.closed, s.faces.len()))
            .collect::<Vec<_>>(),
        [(true, 6), (true, 6)]
    );
}
