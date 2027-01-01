use super::*;

fn shape(prj: &mut Project, kind: ShapeKind, a: P, b: P) -> u64 {
    let id = prj.new_id();
    prj.pages[0].graphics_mut().shapes_mut().push(Shape { id, kind, a, b, ..Default::default() });
    id
}

fn shape_of(prj: &Project, id: u64) -> &Shape {
    prj.pages[0].graphics().shapes().iter().find(|s| s.id == id).unwrap()
}

/// Drags grip `grip` of item `id` on the first page to `to`.
fn pull(prj: &mut Project, id: u64, grip: Grip, to: P) -> Result<(), String> {
    let g = grab(prj, 0, id, grip).unwrap();
    drag(prj, 0, &g, to)
}

fn close(a: P, b: P) -> bool {
    a.dist(b) < 0.01
}

#[test]
fn a_rectangle_has_grips_at_its_corners_and_edges() {
    let mut prj = Project::default();
    let id = shape(&mut prj, ShapeKind::Rect, p(30.0, 20.0), p(10.0, 40.0));
    let g = grips(&prj, 0, id);
    assert_eq!(g.len(), 8);
    assert!(g.contains(&(Grip::Frame(-1, -1), p(10.0, 20.0))));
    assert!(g.contains(&(Grip::Frame(0, 1), p(20.0, 40.0))));
    assert!(g.contains(&(Grip::Frame(1, 0), p(30.0, 30.0))));
    // Texts, symbols and wires have none.
    assert!(grips(&prj, 0, 999).is_empty());
}

#[test]
fn a_corner_grip_moves_two_edges_and_an_edge_grip_one() {
    let mut prj = Project::default();
    let id = shape(&mut prj, ShapeKind::Rect, p(10.0, 20.0), p(30.0, 40.0));
    let corner = grab(&prj, 0, id, Grip::Frame(1, 1)).unwrap();
    drag(&mut prj, 0, &corner, p(50.0, 45.0)).unwrap();
    assert_eq!((shape_of(&prj, id).a, shape_of(&prj, id).b), (p(10.0, 20.0), p(50.0, 45.0)));
    // Every step starts from the shape at the start of the drag.
    drag(&mut prj, 0, &corner, p(40.0, 30.0)).unwrap();
    assert_eq!(shape_of(&prj, id).b, p(40.0, 30.0));
    let left = grab(&prj, 0, id, Grip::Frame(-1, 0)).unwrap();
    drag(&mut prj, 0, &left, p(0.0, 99.0)).unwrap();
    assert_eq!((shape_of(&prj, id).a, shape_of(&prj, id).b), (p(0.0, 20.0), p(40.0, 30.0)));
    // An edge dragged over the opposite one stops short of it.
    drag(&mut prj, 0, &left, p(60.0, 0.0)).unwrap();
    assert_eq!(shape_of(&prj, id).a, p(40.0 - MIN_SIZE, 20.0));
}

#[test]
fn lines_polygons_and_dimensions_move_their_points() {
    let mut prj = Project::default();
    let line = shape(&mut prj, ShapeKind::Line, p(0.0, 0.0), p(10.0, 0.0));
    pull(&mut prj, line, Grip::Point(1), p(10.0, 10.0)).unwrap();
    assert_eq!(shape_of(&prj, line).b, p(10.0, 10.0));
    let poly = shape(&mut prj, ShapeKind::Polygon, p(0.0, 0.0), p(0.0, 0.0));
    prj.pages[0].graphics_mut().shapes_mut().last_mut().unwrap().pts = vec![p(0.0, 0.0), p(10.0, 0.0), p(5.0, 8.0)];
    assert_eq!(grips(&prj, 0, poly).len(), 3);
    pull(&mut prj, poly, Grip::Point(2), p(5.0, 20.0)).unwrap();
    assert_eq!(shape_of(&prj, poly).pts[2], p(5.0, 20.0));
    assert!(grab(&prj, 0, poly, Grip::Point(3)).is_none());
    let id = prj.new_id();
    prj.pages[0].graphics_mut().dimensions_mut().push(Dimension { id, a: p(0.0, 50.0), b: p(20.0, 50.0), ..Default::default() });
    pull(&mut prj, id, Grip::Point(0), p(-10.0, 50.0)).unwrap();
    assert_eq!(prj.pages[0].graphics().dimensions()[0].a, p(-10.0, 50.0));
}

#[test]
fn the_corner_of_an_angle_moves_without_its_legs() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages[0].graphics_mut().dimensions_mut().push(Dimension { id, kind: DimKind::Angle, a: p(50.0, 50.0), b: p(90.0, 50.0), leg: p(0.0, 40.0), ..Default::default() });
    assert_eq!(grips(&prj, 0, id).len(), 3);
    pull(&mut prj, id, Grip::Point(0), p(60.0, 50.0)).unwrap();
    let d = prj.pages[0].graphics().dimensions()[0].clone();
    assert_eq!((d.a, d.b, d.a + d.leg), (p(60.0, 50.0), p(90.0, 50.0), p(50.0, 90.0)));
    pull(&mut prj, id, Grip::Point(2), p(60.0, 90.0)).unwrap();
    assert_eq!(crate::graphics::dim_text(&prj.pages[0].graphics().dimensions()[0]), "90°");
}

#[test]
fn circles_change_their_radius_and_arcs_their_ends() {
    let mut prj = Project::default();
    let c = shape(&mut prj, ShapeKind::Circle, p(50.0, 50.0), p(60.0, 50.0));
    let g = grips(&prj, 0, c);
    assert_eq!(g.len(), 4);
    assert!(close(g[3].1, p(50.0, 40.0)));
    pull(&mut prj, c, Grip::Radius(1), p(50.0, 75.0)).unwrap();
    assert!((shape_of(&prj, c).a.dist(shape_of(&prj, c).b) - 25.0).abs() < 0.01);
    // A quarter arc from the right to the top of its centre.
    let arc = shape(&mut prj, ShapeKind::Arc, p(0.0, 0.0), p(10.0, 0.0));
    prj.pages[0].graphics_mut().shapes_mut().last_mut().unwrap().sweep = 90.0;
    let end = grips(&prj, 0, arc)[1].1;
    assert!(close(end, p(0.0, -10.0)));
    // Its end goes to the left: half a circle.
    pull(&mut prj, arc, Grip::ArcEnd, p(-10.0, 0.0)).unwrap();
    assert!((shape_of(&prj, arc).sweep - 180.0).abs() < 0.01);
    // Its start goes to the bottom, the end stays on the left.
    pull(&mut prj, arc, Grip::Point(1), p(0.0, 10.0)).unwrap();
    let s = shape_of(&prj, arc);
    assert!((s.sweep - 270.0).abs() < 0.01, "{}", s.sweep);
    assert!(close(grips(&prj, 0, arc)[1].1, p(-10.0, 0.0)));
}

#[test]
fn a_sector_has_the_grips_of_an_arc() {
    let mut prj = Project::default();
    let id = shape(&mut prj, ShapeKind::Arc, p(0.0, 0.0), p(10.0, 0.0));
    let s = prj.pages[0].graphics_mut().shapes_mut().last_mut().unwrap();
    (s.sweep, s.pie) = (90.0, true);
    assert_eq!(grips(&prj, 0, id).len(), 2);
    assert!(close(grips(&prj, 0, id)[1].1, p(0.0, -10.0)));
    pull(&mut prj, id, Grip::ArcEnd, p(-10.0, 0.0)).unwrap();
    assert!((shape_of(&prj, id).sweep - 180.0).abs() < 0.01);
    pull(&mut prj, id, Grip::Point(1), p(0.0, 10.0)).unwrap();
    assert!((shape_of(&prj, id).sweep - 270.0).abs() < 0.01);
    assert!(close(shape_of(&prj, id).a, p(0.0, 0.0)), "the centre stays");
    assert!(shape_of(&prj, id).pie, "still a sector");
}

#[test]
fn images_keep_their_aspect_ratio_and_have_corner_grips_only() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages[0].graphics_mut().images_mut().push(ImageItem { id, a: p(10.0, 10.0), b: p(50.0, 30.0), px: [400, 200], ..Default::default() });
    assert_eq!(grips(&prj, 0, id).len(), 4);
    assert!(grab(&prj, 0, id, Grip::Frame(1, 0)).is_none());
    // The bottom right corner pulled to the right: twice as wide, twice as high.
    pull(&mut prj, id, Grip::Frame(1, 1), p(90.0, 20.0)).unwrap();
    let i = &prj.pages[0].graphics().images()[0];
    assert_eq!((i.a, i.b), (p(10.0, 10.0), p(90.0, 50.0)));
    // The top left corner pulled up: the bottom right corner stays.
    pull(&mut prj, id, Grip::Frame(-1, -1), p(70.0, 0.0)).unwrap();
    let i = &prj.pages[0].graphics().images()[0];
    assert_eq!((i.a, i.b), (p(-10.0, 0.0), p(90.0, 50.0)));
}

#[test]
fn structure_boxes_and_device_boxes_are_resized() {
    let mut prj = Project::default();
    let sb_id = prj.new_id();
    prj.pages[0].structure_boxes.push(structure::StructureBox { id: sb_id, a: p(100.0, 100.0), b: p(200.0, 150.0), ..Default::default() });
    pull(&mut prj, sb_id, Grip::Frame(0, 1), p(0.0, 180.0)).unwrap();
    let b = &prj.pages[0].structure_boxes[0];
    assert_eq!((b.a, b.b), (p(100.0, 100.0), p(200.0, 180.0)));
    // The connection points on the moved edge of a device box go with it.
    let dbox = device_boxes::add_box(&mut prj, 0, p(40.0, 40.0), p(80.0, 64.0), "", "").unwrap();
    let pt = device_boxes::place_point(&mut prj, 0, p(80.0, 48.0), 1, "", "").unwrap();
    let g = grab(&prj, 0, dbox, Grip::Frame(1, 0)).unwrap();
    drag(&mut prj, 0, &g, p(97.0, 0.0)).unwrap();
    let s = prj.pages[0].symbols.iter().find(|s| s.id == dbox).unwrap();
    assert_eq!(device_boxes::rect(&prj, s), Some(R::from_points(p(40.0, 40.0), p(96.0, 64.0))));
    assert_eq!(prj.pages[0].symbols.iter().find(|s| s.id == pt).unwrap().pos, p(96.0, 48.0));
}

#[test]
fn rectangles_turn_about_their_middle() {
    let mut prj = Project::default();
    let id = shape(&mut prj, ShapeKind::Rect, p(0.0, 0.0), p(20.0, 10.0));
    assert_eq!(turn_handle(&prj.pages[0], id), Some((p(10.0, 5.0), p(10.0, 0.0))));
    let t = start_turn(&prj.pages[0], id).unwrap();
    turn(&mut prj.pages[0], &t, 90.0);
    let s = shape_of(&prj, id);
    assert_eq!((s.a, s.b, s.angle), (p(0.0, 0.0), p(20.0, 10.0), 90.0));
    // Counter-clockwise: the long sides stand upright now, the top looks left.
    let r = graphics::shape_bounds(s);
    assert!(close(r.min, p(5.0, -5.0)) && close(r.max, p(15.0, 15.0)), "{r:?}");
    assert!(close(turn_handle(&prj.pages[0], id).unwrap().1, p(5.0, 5.0)));
    // Every step starts from the shape at the start of the turn.
    turn(&mut prj.pages[0], &t, -30.0);
    assert_eq!(shape_of(&prj, id).angle, 330.0);
    // Circles do not turn.
    let c = shape(&mut prj, ShapeKind::Circle, p(50.0, 50.0), p(60.0, 50.0));
    assert!(start_turn(&prj.pages[0], c).is_none());
}

#[test]
fn turned_rectangles_are_resized_along_their_sides() {
    let mut prj = Project::default();
    let id = shape(&mut prj, ShapeKind::Rect, p(0.0, 0.0), p(20.0, 10.0));
    prj.pages[0].graphics_mut().shapes_mut()[0].angle = 90.0;
    let g = grips(&prj, 0, id);
    let right = g.iter().find(|(g, _)| *g == Grip::Frame(1, 0)).unwrap().1;
    let left = g.iter().find(|(g, _)| *g == Grip::Frame(-1, 0)).unwrap().1;
    assert!(close(right, p(10.0, -5.0)) && close(left, p(10.0, 15.0)));
    // The right side (now on top) is pulled up by 6 mm: 6 mm longer, the left side stays.
    pull(&mut prj, id, Grip::Frame(1, 0), p(10.0, -11.0)).unwrap();
    let s = shape_of(&prj, id);
    assert!(close(s.b - s.a, p(26.0, 10.0)));
    let g = grips(&prj, 0, id);
    assert!(close(g.iter().find(|(g, _)| *g == Grip::Frame(-1, 0)).unwrap().1, left));
    assert!(close(g.iter().find(|(g, _)| *g == Grip::Frame(1, 0)).unwrap().1, p(10.0, -11.0)));
}

#[test]
fn lines_texts_and_images_turn() {
    let mut prj = Project::default();
    let line = shape(&mut prj, ShapeKind::Line, p(0.0, 0.0), p(10.0, 0.0));
    let t = start_turn(&prj.pages[0], line).unwrap();
    turn(&mut prj.pages[0], &t, 90.0);
    let s = shape_of(&prj, line);
    assert!(close(s.a, p(5.0, 5.0)) && close(s.b, p(5.0, -5.0)) && s.angle == 0.0);
    let text = prj.new_id();
    prj.pages[0].texts.push(TextItem { id: text, pos: p(30.0, 30.0), text: "A".into(), size: 3.0, angle: 30.0, ..Default::default() });
    let t = start_turn(&prj.pages[0], text).unwrap();
    assert_eq!(t.pivot, p(30.0, 30.0));
    turn(&mut prj.pages[0], &t, 340.0);
    assert_eq!(prj.pages[0].texts[0].angle, 10.0);
    // An image turned by a quarter: its corners, what it covers and where it is hit.
    let id = prj.new_id();
    prj.pages[0].graphics_mut().images_mut().push(ImageItem { id, a: p(0.0, 0.0), b: p(40.0, 20.0), px: [400, 200], ..Default::default() });
    let t = start_turn(&prj.pages[0], id).unwrap();
    turn(&mut prj.pages[0], &t, 90.0);
    let img = &prj.pages[0].graphics().images()[0];
    assert!(close(graphics::image_corners(img)[0], p(10.0, 30.0)));
    let r = graphics::image_bounds(img);
    assert!(close(r.min, p(10.0, -10.0)) && close(r.max, p(30.0, 30.0)));
    assert!(graphics::image_hit(img, p(20.0, -8.0)) && !graphics::image_hit(img, p(2.0, 10.0)));
    // Its corner grips keep the aspect ratio along its turned sides.
    pull(&mut prj, id, Grip::Frame(1, 1), p(30.0, -30.0)).unwrap();
    let img = &prj.pages[0].graphics().images()[0];
    assert!(close(img.b - img.a, p(60.0, 30.0)), "{:?}", img.b - img.a);
    assert!(close(graphics::image_corners(img)[0], p(10.0, 30.0)));
}

#[test]
fn a_quarter_turn_keeps_the_size_of_images() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages[0].graphics_mut().images_mut().push(ImageItem { id, a: p(0.0, 0.0), b: p(40.0, 20.0), px: [400, 200], ..Default::default() });
    let symbols = prj.symbol_table();
    crate::ops::rotate(&symbols, &mut prj.pages[0], &std::collections::BTreeSet::from([id]));
    let img = &prj.pages[0].graphics().images()[0];
    assert!(close(img.b - img.a, p(40.0, 20.0)));
    assert_eq!(img.angle, 270.0);
    // Clockwise on the page: it stands upright.
    let r = graphics::image_bounds(img);
    assert!(close(p(r.width(), r.height()), p(20.0, 40.0)));
}

#[test]
fn turned_frames_change_their_size_in_grid_steps() {
    let mut prj = Project::default();
    // A size off the grid comes onto it.
    let id = shape(&mut prj, ShapeKind::Rect, p(0.0, 0.0), p(20.3, 12.9));
    prj.pages[0].graphics_mut().shapes_mut()[0].angle = 30.0;
    let g = grab(&prj, 0, id, Grip::Frame(1, 1)).unwrap();
    drag_on_grid(&mut prj, 0, &g, p(31.3, 9.7), 4.0).unwrap();
    let s = shape_of(&prj, id);
    let size = s.b - s.a;
    assert!(close(size, size.snap(4.0)) && size.x > 20.0, "{size:?}");
    // Without an angle the grip goes to the grid point.
    let r = shape(&mut prj, ShapeKind::Rect, p(0.0, 0.0), p(20.0, 12.0));
    let g = grab(&prj, 0, r, Grip::Frame(1, 1)).unwrap();
    drag_on_grid(&mut prj, 0, &g, p(30.9, 17.1), 4.0).unwrap();
    assert_eq!(shape_of(&prj, r).b, p(32.0, 16.0));
}

#[test]
fn a_region_has_a_grip_at_each_corner_and_keeps_a_valid_outline() {
    use crate::model::region::Region;
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages[0].regions.push(Region { id, polygon: vec![p(0.0, 0.0), p(40.0, 0.0), p(40.0, 30.0), p(0.0, 30.0)], ..Default::default() });
    let g = grips(&prj, 0, id);
    assert_eq!(g.len(), 4);
    assert!(g.contains(&(Grip::Point(2), p(40.0, 30.0))));
    let corners = |prj: &Project| prj.pages[0].regions[0].polygon.clone();
    // A corner dragged out: the outline follows.
    pull(&mut prj, id, Grip::Point(2), p(60.0, 50.0)).unwrap();
    assert_eq!(corners(&prj)[2], p(60.0, 50.0));
    // Dragged across the opposite edge the outline would cross itself: it stays as it was.
    let g = grab(&prj, 0, id, Grip::Point(1)).unwrap();
    drag(&mut prj, 0, &g, p(30.0, 10.0)).unwrap();
    assert_eq!(corners(&prj)[1], p(30.0, 10.0));
    drag(&mut prj, 0, &g, p(30.0, 60.0)).unwrap();
    assert_eq!(corners(&prj)[1], p(30.0, 10.0), "a crossing outline is refused, the last valid one stays");
}

#[test]
fn a_spline_has_a_grip_at_every_point_it_runs_through() {
    let mut prj = Project::default();
    let id = shape(&mut prj, ShapeKind::Polyline, p(0.0, 0.0), p(0.0, 0.0));
    let s = prj.pages[0].graphics_mut().shapes_mut().last_mut().unwrap();
    (s.pts, s.spline) = (vec![p(0.0, 0.0), p(10.0, 5.0), p(20.0, 0.0)], true);
    let at: Vec<P> = grips(&prj, 0, id).into_iter().map(|(_, q)| q).collect();
    assert_eq!(at, vec![p(0.0, 0.0), p(10.0, 5.0), p(20.0, 0.0)]);
    pull(&mut prj, id, Grip::Point(1), p(10.0, -5.0)).unwrap();
    assert_eq!(shape_of(&prj, id).pts[1], p(10.0, -5.0));
    assert!(shape_of(&prj, id).spline, "still a spline");
    let (curve, _) = crate::graphics::outline(shape_of(&prj, id));
    assert!(curve.iter().any(|q| close(*q, p(10.0, -5.0))), "the curve follows the grip");
}

#[test]
fn a_shape_of_a_later_version_has_no_grips() {
    let mut prj = Project::default();
    let id = shape(&mut prj, ShapeKind::named("Hatch"), p(0.0, 0.0), p(10.0, 0.0));
    assert!(grips(&prj, 0, id).is_empty());
}

#[test]
fn a_corner_of_a_device_box_with_corners_moves_alone() {
    let mut prj = Project::default();
    let corners = vec![p(40.0, 40.0), p(80.0, 40.0), p(80.0, 60.0), p(120.0, 60.0), p(120.0, 100.0), p(40.0, 100.0)];
    let id = device_boxes::add_outline_box(&mut prj, 0, &corners, "", "").unwrap();
    let pt = device_boxes::place_point(&mut prj, 0, p(100.0, 60.0), 0, "", "").unwrap();
    assert_eq!(grips(&prj, 0, id).len(), 6);
    let before = prj.to_json();
    let at = |prj: &Project| device_boxes::corners(prj, prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap()).unwrap();
    let grip = grab(&prj, 0, id, Grip::Point(4)).unwrap();
    drag(&mut prj, 0, &grip, p(140.0, 120.0)).unwrap();
    assert_eq!((at(&prj)[4], at(&prj)[3]), (p(140.0, 120.0), p(120.0, 60.0)));
    // Where the outline would cross itself the corner stays at its last valid place.
    drag(&mut prj, 0, &grip, p(60.0, 20.0)).unwrap();
    assert_eq!(at(&prj)[4], p(140.0, 120.0));
    drag(&mut prj, 0, &grip, p(120.0, 100.0)).unwrap();
    assert_eq!(prj.to_json(), before, "back where it was");
    assert!(prj.pages[0].symbols.iter().any(|s| s.id == pt && s.pos == p(100.0, 60.0)));
}

/// A cable definition line over the first two of three wires, its cable with three cores.
fn cable_line() -> (Project, u64) {
    let mut prj = Project::default();
    for (id, x) in [(100, 20.0), (101, 28.0), (102, 36.0)] {
        prj.pages[0].wires.push(Wire { id, a: p(x, 20.0), b: p(x, 80.0), ..Default::default() });
    }
    prj.cables.push(Cable { id: 90, tag: "-W1".into(), cores: "BN BU GNYE".into(), ..Default::default() });
    prj.fix_next_id();
    let id = cabledef::add(&mut prj, 0, p(16.0, 48.0), p(32.0, 48.0), "-W1");
    (prj, id)
}

fn cores(prj: &Project) -> Vec<&str> {
    prj.pages[0].wires.iter().map(|w| w.core.as_str()).collect()
}

#[test]
fn a_longer_cable_definition_line_gives_the_wires_it_now_crosses_their_cores() {
    let (mut prj, id) = cable_line();
    assert_eq!((cores(&prj), grips(&prj, 0, id)), (vec!["BN", "BU", ""], vec![(Grip::Point(0), p(16.0, 48.0)), (Grip::Point(1), p(32.0, 48.0))]));
    let g = grab(&prj, 0, id, Grip::Point(1)).unwrap();
    assert!(finish(&mut prj, 0, &g).is_none(), "not moved");
    drag(&mut prj, 0, &g, p(40.0, 48.0)).unwrap();
    assert_eq!(cores(&prj), ["BN", "BU", ""], "only the end of the drag assigns");
    assert_eq!(finish(&mut prj, 0, &g).unwrap().unassigned(), 0);
    assert_eq!(cores(&prj), ["BN", "BU", "GNYE"]);
    // Shorter again: the wires no longer crossed keep their cores.
    let g = grab(&prj, 0, id, Grip::Point(1)).unwrap();
    drag(&mut prj, 0, &g, p(24.0, 48.0)).unwrap();
    assert_eq!(finish(&mut prj, 0, &g).unwrap().crossed, [100]);
    assert_eq!(cores(&prj), ["BN", "BU", "GNYE"]);
}

#[test]
fn a_cable_definition_line_keeps_its_length_and_a_missing_core_changes_no_wire() {
    let (mut prj, id) = cable_line();
    let g = grab(&prj, 0, id, Grip::Point(1)).unwrap();
    drag(&mut prj, 0, &g, p(16.0, 48.0)).unwrap();
    assert_eq!(prj.pages[0].cable_defs[0].b, p(32.0, 48.0), "an end never lands on the other one");
    prj.cables[0].cores = "BN BU".into();
    let g = grab(&prj, 0, id, Grip::Point(1)).unwrap();
    drag(&mut prj, 0, &g, p(40.0, 48.0)).unwrap();
    let plan = finish(&mut prj, 0, &g).unwrap();
    assert_eq!((plan.missing, cores(&prj)), (vec![102], vec!["BN", "BU", ""]));
}

#[test]
fn the_shield_of_a_cable_definition_line_is_moved_on_its_own() {
    let (mut prj, id) = cable_line();
    assert!(grab(&prj, 0, id, Grip::Point(2)).is_none(), "no shield, no grip");
    prj.pages[0].cable_defs[0].shield = true;
    let before = prj.clone();
    let g = grab(&prj, 0, id, Grip::Point(2)).unwrap();
    assert_eq!(grips(&prj, 0, id)[2].1, p(24.0, 48.0), "at the middle of the line");
    drag(&mut prj, 0, &g, p(24.0, 60.0)).unwrap();
    drag(&mut prj, 0, &g, p(28.0, 64.0)).unwrap();
    assert!(finish(&mut prj, 0, &g).is_none(), "no wire is assigned");
    assert_eq!(grips(&prj, 0, id)[2].1, p(28.0, 64.0));
    assert_eq!(std::mem::take(&mut prj.pages[0].cable_defs[0].shield_offset), p(4.0, 16.0));
    assert_eq!(prj, before, "nothing else changed");
}
