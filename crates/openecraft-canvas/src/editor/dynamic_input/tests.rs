use super::*;

const A: P = p(100.0, 100.0);

/// The point typed as `text`, with the cursor right of and above `A`.
fn typed(m: Measure, text: &str) -> Option<P> {
    m.point(&Coords::default(), 1, text, Some(p(140.0, 90.0)), Some(A))
}

fn near(q: Option<P>, x: f32, y: f32) -> bool {
    q.is_some_and(|q| (q.x - x).abs() < 0.01 && (q.y - y).abs() < 0.01)
}

#[test]
fn a_length_and_an_angle_start_at_the_last_point() {
    let line = Measure::Line(A);
    assert!(near(typed(line, "50<30"), 100.0 + 50.0 * 0.866_025_4, 75.0));
    assert!(near(typed(line, "20 5"), 120.0, 105.0));
    // Towards the cursor, and away from it.
    let l = 1700.0_f32.sqrt();
    assert!(near(typed(line, "50"), 100.0 + 50.0 * 40.0 / l, 100.0 - 50.0 * 10.0 / l));
    assert!(near(typed(line, "-50"), 100.0 - 50.0 * 40.0 / l, 100.0 + 50.0 * 10.0 / l));
    // An angle alone keeps the reach of the cursor.
    assert!(near(typed(line, "<0"), 140.0, 100.0) && near(typed(line, "<90"), 100.0, 90.0));
    // As in the coordinate window.
    assert!(near(typed(line, "!20 30"), 20.0, 30.0) && near(typed(line, "@3 4"), 103.0, 104.0));
    for text in ["", "0", "<", "50<", "abc", "1 2 3", "nan", "0<30", "0 0"] {
        assert_eq!(typed(line, text), None, "{text}");
    }
    assert_eq!(line.point(&Coords::default(), 1, "50", None, None), None, "no cursor, no direction");
    assert!(near(line.point(&Coords::default(), 1, "50<0", None, None), 150.0, 100.0));
}

#[test]
fn every_tool_reads_a_number_its_own_way() {
    assert!(near(typed(Measure::Wire(A), "50"), 150.0, 100.0), "along the axis of the cursor");
    assert!(near(typed(Measure::Radius(A), "20<0"), 120.0, 100.0));
    // A size goes to the side of the cursor: right and up.
    assert!(near(typed(Measure::Size(A), "40 20"), 140.0, 80.0));
    assert!(near(typed(Measure::Size(A), "30"), 130.0, 70.0));
    assert!(near(typed(Measure::Size(A), "@40 20"), 140.0, 120.0), "as in the coordinate window");
    // Counter-clockwise from the start of the arc.
    let arc = Measure::Sweep(A, p(110.0, 100.0));
    assert!(near(typed(arc, "90"), 100.0, 90.0) && near(typed(arc, "-90"), 100.0, 110.0));
    // Nothing drawn yet: the place on the page, from its base point.
    let mut coords = Coords::default();
    coords.set_base(1, p(10.0, 10.0));
    assert!(near(Measure::Place.point(&coords, 1, "20 30", None, None), 30.0, 40.0));
    assert_eq!(Measure::Place.point(&coords, 1, "20", None, None), None);
    // A length in inches, the angle in degrees.
    let inches = Coords { inches: true, ..Coords::default() };
    assert!(near(Measure::Line(A).point(&inches, 1, "2<90", None, None), 100.0, 100.0 - 2.0 * INCH));
    assert!(near(arc.point(&inches, 1, "90", None, None), 100.0, 90.0));
}

#[test]
fn the_readout_says_what_can_be_typed() {
    let shown = |m: Measure, at: P| m.readout(at, false);
    assert_eq!(shown(Measure::Line(A), p(100.0, 50.0)).as_deref(), Some("50.0 < 90.0°"));
    assert_eq!(shown(Measure::Line(A), p(140.0, 100.01)).as_deref(), Some("40.0 < 0.0°"));
    assert_eq!(shown(Measure::Wire(A), p(60.0, 100.0)).as_deref(), Some("40.0"));
    assert_eq!(shown(Measure::Wire(A), p(60.0, 120.0)).as_deref(), Some("40.0 × 20.0"));
    assert_eq!(shown(Measure::Size(A), p(140.0, 80.0)).as_deref(), Some("40.0 × 20.0"));
    assert_eq!(shown(Measure::Radius(A), p(103.0, 104.0)).as_deref(), Some("R 5.0"));
    assert_eq!(shown(Measure::Sweep(A, p(110.0, 100.0)), p(100.0, 80.0)).as_deref(), Some("90.0°"));
    assert_eq!(Measure::Size(A).readout(p(100.0 + INCH, 100.0), true).as_deref(), Some("1.00 × 0.00"));
    assert_eq!((shown(Measure::Place, A), shown(Measure::Line(A), A)), (None, None));
}
