use super::*;

#[test]
fn the_largest_closed_outline_of_a_drawing_is_found() {
    let dxf = |entities: &str| format!("0\nSECTION\n2\nENTITIES\n{entities}0\nENDSEC\n0\nEOF\n");
    let line = |a: (i32, i32), b: (i32, i32)| format!("0\nLINE\n8\n0\n10\n{}\n20\n{}\n11\n{}\n21\n{}\n", a.0, a.1, b.0, b.1);
    // Lines in any order and direction, a small circle and a loose line.
    let l = [line((0, 0), (50, 0)), line((50, 30), (50, 0)), line((0, 30), (0, 0)), line((50, 30), (0, 30)), line((100, 0), (200, 0)), "0\nCIRCLE\n8\n0\n10\n5\n20\n5\n40\n2\n".to_string()].concat();
    let r = largest_outline(&dxf(&l)).unwrap();
    assert_eq!(r.len(), 4, "{r:?}");
    for q in [p(0.0, 0.0), p(50.0, 0.0), p(50.0, 30.0), p(0.0, 30.0)] {
        assert!(r.iter().any(|c| c.dist(q) < 1e-3));
    }
    // Loose lines at the corners, a line drawn twice and one across from corner to corner change nothing.
    let more = [line((0, 0), (-90, -5)), l.clone(), line((50, 0), (90, 0)), line((50, 0), (0, 0)), line((50, 30), (0, 0)), line((0, 30), (0, 90))].concat();
    for drawing in [more.clone(), [line((50, 30), (70, 70)), more].concat()] {
        let r = largest_outline(&dxf(&drawing)).unwrap();
        assert!(r.len() == 4 && r.iter().all(|q| [0.0, 50.0].contains(&q.x) && [0.0, 30.0].contains(&q.y)), "{r:?}");
    }
    // A line there and back encloses nothing.
    assert!(largest_outline(&dxf(&[line((0, 0), (50, 0)), line((50, 0), (0, 0))].concat())).is_err());
    assert!(largest_outline(&dxf(&line((0, 0), (50, 0)))).unwrap_err().contains("no closed outline"));
}
