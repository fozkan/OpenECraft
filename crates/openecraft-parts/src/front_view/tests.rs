use super::*;
use std::time::{Duration, Instant};

const GREY: [u8; 3] = [120, 120, 120];

fn boxes(all: &[(V3, V3)]) -> Mesh3d {
    let mut m = Mesh3d::default();
    all.iter().for_each(|(min, max)| m.add_box(*min, *max));
    m
}

/// The straight stretches of a view, each from its lower end, sorted, to a tenth of a millimetre.
fn stretches(m: &Model2d) -> Vec<[i32; 4]> {
    let mut out = Vec::new();
    let mut add = |a: P2, b: P2| {
        let [a, b] = [a, b].map(|q| q.map(|v| (v * 10.0).round() as i32));
        let (a, b) = (a.min(b), a.max(b));
        out.push([a[0], a[1], b[0], b[1]]);
    };
    for prim in &m.prims {
        match prim {
            Prim2d::Line { a, b } => add(*a, *b),
            Prim2d::Polyline { pts, closed, .. } => {
                pts.windows(2).for_each(|w| add(w[0], w[1]));
                if *closed {
                    add(pts[pts.len() - 1], pts[0]);
                }
            }
            other => panic!("{other:?}"),
        }
    }
    out.sort_unstable();
    out
}

fn rectangle(x: i32, y: i32, u: i32, v: i32) -> [[i32; 4]; 4] {
    [[x, y, x, v], [x, y, u, y], [x, v, u, v], [u, y, u, v]].map(|s| s.map(|v| v * 10))
}

fn sorted(mut all: Vec<[i32; 4]>) -> Vec<[i32; 4]> {
    all.sort_unstable();
    all
}

#[test]
fn a_box_is_its_outline() {
    // Away from the origin: the view starts at the corner of the model.
    let m = front_view(&boxes(&[([5.0, -3.0, 2.0], [45.0, 77.0, 32.0])])).unwrap();
    assert_eq!((m.width, m.height, m.prims.len()), (40.0, 80.0, 1));
    assert!(matches!(&m.prims[0], Prim2d::Polyline { pts, closed: true, fill: false } if pts.len() == 4), "{:?}", m.prims);
    assert_eq!(stretches(&m), rectangle(0, 0, 40, 80));
}

/// The front is +z and the top +y; y of the drawing runs down.
#[test]
fn it_looks_at_the_front_with_the_top_up() {
    // A knob in front at the top left, another one at the back.
    let m = front_view(&boxes(&[([0.0, 0.0, 10.0], [100.0, 200.0, 20.0]), ([10.0, 170.0, 20.0], [30.0, 190.0, 25.0]), ([60.0, 20.0, 0.0], [80.0, 40.0, 10.0])])).unwrap();
    assert_eq!(stretches(&m), sorted([rectangle(0, 0, 100, 200), rectangle(10, 10, 30, 30)].concat()));
}

#[test]
fn hidden_parts_of_edges_are_left_out() {
    // A bar behind a plate, wider than it.
    let m = front_view(&boxes(&[([20.0, 0.0, 10.0], [60.0, 80.0, 12.0]), ([0.0, 30.0, 0.0], [80.0, 40.0, 5.0])])).unwrap();
    let mut expected = rectangle(20, 0, 60, 80).to_vec();
    expected.extend([[0, 400, 0, 500], [0, 400, 200, 400], [0, 500, 200, 500], [600, 400, 800, 400], [600, 500, 800, 500], [800, 400, 800, 500]]);
    let found = stretches(&m);
    assert_eq!(found.len(), 10, "{found:?}");
    // An edge ends a pixel of the buffer beside the plate at most.
    let near = |s: &[i32; 4], t: &[i32; 4]| s.iter().zip(t).all(|(a, b)| (a - b).abs() <= 1);
    assert!(expected.iter().all(|t| found.iter().any(|s| near(s, t))), "{found:?}");
}

/// A plate of 100 × 100 × 20 with a pocket of 40 × 40, 10 deep, wound as a CAD program does.
fn recess() -> Mesh3d {
    let mut m = Mesh3d::default();
    let mut quad = |q: [V3; 4]| {
        let base = m.vertices.len() as u32;
        m.vertices.extend(q);
        m.triangles.extend([[base, base + 1, base + 2], [base, base + 2, base + 3]]);
    };
    let ring = |lo: f32, hi: f32, z: f32| [[lo, lo, z], [hi, lo, z], [hi, hi, z], [lo, hi, z]];
    let (outer, inner, floor, back) = (ring(0.0, 100.0, 20.0), ring(30.0, 70.0, 20.0), ring(30.0, 70.0, 10.0), ring(0.0, 100.0, 0.0));
    for i in 0..4 {
        let j = (i + 1) % 4;
        quad([outer[i], outer[j], inner[j], inner[i]]);
        quad([inner[i], inner[j], floor[j], floor[i]]);
        quad([back[i], back[j], outer[j], outer[i]]);
    }
    quad(floor);
    quad([back[3], back[2], back[1], back[0]]);
    m
}

#[test]
fn a_recess_shows_and_what_is_behind_does_not() {
    let expected = sorted([rectangle(0, 0, 100, 100), rectangle(30, 30, 70, 70)].concat());
    let mut m = recess();
    assert_eq!(stretches(&front_view(&m).unwrap()), expected);
    // Inside the body, behind the floor of the recess.
    m.add_box([40.0, 40.0, 2.0], [60.0, 60.0, 8.0]);
    assert_eq!(stretches(&front_view(&m).unwrap()), expected);
    // In the recess it shows.
    m.add_box([45.0, 45.0, 10.0], [55.0, 55.0, 15.0]);
    assert_eq!(stretches(&front_view(&m).unwrap()), sorted([expected, rectangle(45, 45, 55, 55).to_vec()].concat()));
}

/// A groove with steep walls: its bottom line lies deeper than all around it.
#[test]
fn the_bottom_of_a_groove_shows() {
    let mut m = Mesh3d::default();
    let profile = [[0.0, 50.0], [48.0, 50.0], [50.0, 10.0], [52.0, 50.0], [100.0, 50.0]];
    m.vertices = profile.iter().flat_map(|[x, z]| [[*x, 0.0, *z], [*x, 100.0, *z]]).collect();
    m.triangles = (0..4).flat_map(|i| [[2 * i, 2 * i + 2, 2 * i + 3], [2 * i, 2 * i + 3, 2 * i + 1]]).collect();
    let found = stretches(&front_view(&m).unwrap());
    for x in [480, 500, 520] {
        assert!(found.contains(&[x, 0, x, 1000]), "{x}: {found:?}");
    }
}

#[test]
fn a_cylinder_has_no_facet_lines() {
    for n in [12, 24, 64] {
        let mut m = Mesh3d::default();
        m.add_cylinder([0.0, 0.0, 0.0], 2, 20.0, 50.0, n, GREY);
        let end = front_view(&m).unwrap();
        assert!(matches!(&end.prims[..], [Prim2d::Polyline { pts, closed: true, .. }] if pts.len() == n), "{n}: {:?}", end.prims);
        // Lying along x: a rectangle, whichever way its facets are turned.
        let mut m = Mesh3d::default();
        m.add_cylinder([0.0, 0.0, 0.0], 0, 20.0, 50.0, n, GREY);
        let side = front_view(&m).unwrap();
        assert_eq!(side.prims.len(), 1, "{n}: {:?}", side.prims);
        assert_eq!(stretches(&side), rectangle(0, 0, 50, 40), "{n}");
    }
    let mut m = Mesh3d::default();
    m.add_cylinder([0.0, 0.0, 0.0], 0, 20.0, 50.0, 25, GREY);
    assert_eq!(stretches(&front_view(&m).unwrap()).len(), 4);
}

/// The triangles of `m` with vertices of their own, off by `noise`, every other one turned inside out.
fn soup(m: &Mesh3d, noise: f32) -> Mesh3d {
    let mut out = Mesh3d::default();
    for (i, t) in m.triangles.iter().enumerate() {
        let base = out.vertices.len() as u32;
        out.vertices.extend(t.iter().enumerate().map(|(k, v)| m.vertices[*v as usize].map(|c| c + noise * ((i * 7 + k * 5) % 3) as f32)));
        out.triangles.push(if i % 2 == 0 { [base, base + 1, base + 2] } else { [base, base + 2, base + 1] });
    }
    out
}

#[test]
fn a_mesh_without_shared_vertices_gives_the_same_lines() {
    assert_eq!(stretches(&front_view(&soup(&recess(), 1e-5)).unwrap()), stretches(&front_view(&recess()).unwrap()));
}

#[test]
fn the_border_of_an_open_shell_shows() {
    // A sheet, and one with its triangles twice, one for each side.
    let sheet = Mesh3d { vertices: vec![[0.0, 0.0, 0.0], [30.0, 0.0, 0.0], [30.0, 20.0, 0.0], [0.0, 20.0, 0.0]], triangles: vec![[0, 1, 2], [0, 2, 3]], colors: Vec::new() };
    let mut both = sheet.clone();
    both.triangles.extend([[0, 2, 1], [0, 3, 2]]);
    for m in [sheet, both] {
        assert_eq!(stretches(&front_view(&m).unwrap()), rectangle(0, 0, 30, 20));
    }
}

#[test]
fn a_change_of_colour_shows() {
    let vertices = vec![[0.0, 0.0, 0.0], [20.0, 0.0, 0.0], [40.0, 0.0, 0.0], [0.0, 20.0, 0.0], [20.0, 20.0, 0.0], [40.0, 20.0, 0.0]];
    let mut m = Mesh3d { vertices, triangles: vec![[0, 1, 4], [0, 4, 3], [1, 2, 5], [1, 5, 4]], colors: Vec::new() };
    assert_eq!(stretches(&front_view(&m).unwrap()), rectangle(0, 0, 40, 20));
    m.paint(2, GREY);
    assert!(stretches(&front_view(&m).unwrap()).contains(&[200, 0, 200, 200]));
}

/// A flat triangle between two faces has any direction: it must not draw a line.
#[test]
fn slivers_draw_nothing() {
    let m = Mesh3d {
        vertices: vec![[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [100.0, 100.0, 0.0], [0.0, 100.0, 0.0], [50.0, 50.0, 0.012]],
        // The diagonal bulges at its middle on one side only.
        triangles: vec![[0, 1, 2], [0, 2, 4], [0, 4, 3], [4, 2, 3]],
        colors: Vec::new(),
    };
    assert_eq!(stretches(&front_view(&m).unwrap()), rectangle(0, 0, 100, 100));
}

#[test]
fn a_mesh_without_an_extent_has_no_front_view() {
    let empty = Err(NoFrontView::Empty);
    assert_eq!(front_view(&Mesh3d::default()), empty);
    // Flat as seen from the front, a line, no triangles, measures no file can hold.
    assert_eq!(front_view(&boxes(&[([0.0, 0.0, 0.0], [10.0, 0.0, 10.0])])), empty);
    let vertices = vec![[0.0, 0.0, 0.0], [10.0, 10.0, 0.0], [20.0, 20.0, 0.0]];
    assert_eq!(front_view(&Mesh3d { vertices: vertices.clone(), triangles: vec![[0, 1, 2]], colors: Vec::new() }), empty);
    assert_eq!(front_view(&Mesh3d { vertices: vertices.clone(), ..Default::default() }), empty);
    assert_eq!(front_view(&boxes(&[([0.0, 0.0, 0.0], [f32::INFINITY, 1.0, 1.0])])), empty);
    // Triangles of vertices it does not have are left out.
    assert_eq!(front_view(&Mesh3d { vertices, triangles: vec![[0, 1, 9]], colors: Vec::new() }), empty);
}

/// A wavy field of `n` × `n` squares with bumps of up to `bumps`, another one at each vertex.
fn field(n: u32, bumps: f32) -> Mesh3d {
    let mut m = Mesh3d::default();
    for y in 0..=n {
        for x in 0..=n {
            let (u, v) = (x as f32 * 0.5, y as f32 * 0.5);
            m.vertices.push([u, v, 5.0 * (u * 0.1).sin() * (v * 0.1).cos() + bumps * ((x * x * 31 + y * y * 17 + x * y * 7) % 11) as f32 / 11.0]);
        }
    }
    let at = |x: u32, y: u32| y * (n + 1) + x;
    m.triangles = (0..n).flat_map(|y| (0..n).flat_map(move |x| [[at(x, y), at(x + 1, y), at(x + 1, y + 1)], [at(x, y), at(x + 1, y + 1), at(x, y + 1)]])).collect();
    m
}

/// The largest mesh the imports take is drawn, and one with an edge at every triangle refused, in a moment.
/// This crate has no `openecraft_base::timing`: the limit is that of a hang.
#[test]
fn a_large_mesh_takes_a_moment() {
    let start = Instant::now();
    let smooth = field(316, 0.0);
    assert!(smooth.triangles.len() > MAX_TRIANGLES - 1000);
    assert_eq!(stretches(&front_view(&soup(&smooth, 0.0)).unwrap()), rectangle(0, 0, 158, 158));
    assert_eq!(front_view(&field(316, 2.0)), Err(NoFrontView::TooFine));
    assert!(start.elapsed() < Duration::from_secs(60));
    let one_more = Mesh3d { triangles: vec![[0, 1, 2]; MAX_TRIANGLES + 1], ..field(1, 0.0) };
    assert_eq!(front_view(&one_more), Err(NoFrontView::TooFine));
}
