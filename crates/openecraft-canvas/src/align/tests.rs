use super::*;

fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R::from_points(p(x, y), p(x + w, y + h))
}

fn on(moving: R, to: R, on: On) -> (P, Vec<Guide>) {
    aligned(&[Pair { moving, to, on }], 2.0)
}

#[test]
fn a_rectangle_lines_up_with_the_edges_beside_it() {
    // Cabinets side by side: the left edge at the right one, the lower edges in line.
    let (by, guides) = on(r(51.5, 19.0, 40.0, 20.0), r(10.0, 10.0, 40.0, 30.0), On::All);
    assert!((by.x + 1.5).abs() < 1e-4 && (by.y - 1.0).abs() < 1e-4, "{by:?}");
    assert!(guides.len() == 2 && guides.iter().all(|g| !g.middle));
    assert!(on(r(60.0, 60.0, 5.0, 5.0), r(10.0, 10.0, 40.0, 30.0), On::All).1.is_empty());
}

#[test]
fn a_group_stands_in_the_middle_of_the_page_in_one_direction() {
    let page = r(0.0, 0.0, 400.0, 250.0);
    let (by, guides) = on(r(149.0, 30.0, 100.0, 80.0), page, On::Inside);
    assert!((by.x - 1.0).abs() < 1e-4 && by.y == 0.0, "{by:?}");
    assert!(guides.len() == 1 && guides[0].middle && guides[0].line == [p(200.0, 0.0), p(200.0, 250.0)]);
    // From outside the edge of the page is no target, from inside it is.
    assert!(on(r(-101.0, 30.0, 100.0, 80.0), page, On::Inside).1.is_empty());
    assert!((on(r(1.0, 30.0, 100.0, 80.0), page, On::Inside).0.x + 1.0).abs() < 1e-4);
}

#[test]
fn only_the_middle_counts_where_asked() {
    let to = r(10.0, 10.0, 40.0, 30.0);
    assert!(on(r(11.0, 100.0, 60.0, 20.0), to, On::Middle).1.is_empty());
    assert!(on(r(11.0, 100.0, 40.0, 20.0), to, On::Middle).1[0].middle);
}
