use super::*;
use crate::model::PageKind;
use crate::panel::{Face, ItemKind};

/// The demo with one view of the mounting plate at `scale`, its page, and the rectangle of a device on the plate.
fn plate(scale: f32) -> (Project, usize, R) {
    let mut prj = crate::sample::demo_project();
    let pi = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    prj.pages[pi].mounting_views = vec![FaceView { face: Face::Plate, at: [150.0, 100.0], scale, title: Some(String::new()), ..FaceView::default() }];
    let v = placed(&prj, pi, 0).unwrap();
    let m = v.e.face_offset(Face::Plate);
    let it = v.e.items.iter().find(|i| i.face == Face::Plate && i.kind == ItemKind::Device).unwrap();
    let r = R::from_points(p(it.x + m.x, it.y + m.y), p(it.x + m.x + it.w, it.y + m.y + it.h));
    (prj, pi, r)
}

#[test]
fn a_dimension_states_the_real_length_at_every_scale() {
    for scale in [2.0, 10.0, 25.0] {
        let (prj, pi, r) = plate(scale);
        let v = placed(&prj, pi, 0).unwrap();
        let (a, b) = ([r.min.x, r.min.y], [r.max.x, r.min.y]);
        // Half a millimetre beside the corner on the page: the corner.
        assert_eq!(v.snap(v.to_page(a) + p(0.3, -0.3), 1.0), (a, Some(SnapKind::Endpoint)), "1:{scale}");
        let dim = v.through(a, b, v.to_page(a) + p(1.0, -12.0));
        assert_eq!((dim.kind, dim.offset), (DimKind::Horizontal, 12.0), "above the points");
        assert_eq!(length(&dim), r.width());
        let drawn = v.dimension(&dim);
        assert_eq!(graphics::dim_text(&drawn), ((r.width() * 10.0).round() / 10.0).to_string());
        assert!((graphics::dim_length(&drawn) - r.width() / scale).abs() < 0.01);
    }
}

#[test]
fn the_pointer_beside_the_points_measures_the_height() {
    let (prj, pi, r) = plate(5.0);
    let v = placed(&prj, pi, 0).unwrap();
    let (a, b) = ([r.min.x, r.min.y], [r.max.x, r.max.y]);
    let dim = v.through(a, b, v.to_page(b) + p(20.0, -1.0));
    assert_eq!((dim.kind, length(&dim)), (DimKind::Vertical, r.height()));
}

#[test]
fn a_dimension_outside_the_region_is_not_shown() {
    let part = R::from_points(p(0.0, 0.0), p(100.0, 100.0));
    assert!(shown(&part, &between([0.0, 0.0], [100.0, 0.0], OFFSET)));
    assert!(!shown(&part, &between([0.0, 0.0], [101.0, 0.0], OFFSET)));
}

#[test]
fn a_point_snaps_to_the_middle_of_an_edge_and_the_centre() {
    let (prj, page, _) = plate(10.0);
    let v = placed(&prj, page, 0).unwrap();
    let it = v.e.items.iter().find(|i| i.face == Face::Plate && i.w > 300.0).unwrap();
    let m = v.e.face_offset(Face::Plate);
    let (x, y) = (it.x + m.x, it.y + m.y);
    let near = |q: [f32; 2]| v.snap(v.to_page(q), 0.2);
    let ([cx, cy], kind) = near([x + it.w / 2.0, y + it.h / 2.0]);
    assert!(kind == Some(SnapKind::Centre) && (cx - x - it.w / 2.0).abs() < 0.1 && (cy - y - it.h / 2.0).abs() < 0.1);
    assert_eq!(near([x + it.w / 2.0, y]).1, Some(SnapKind::Midpoint));
}

#[test]
fn the_text_of_a_dimension_reads_from_below_or_from_the_right() {
    let (prj, page, _) = plate(10.0);
    let v = placed(&prj, page, 0).unwrap();
    for (kind, a, b, angle) in [(DimKind::Horizontal, [300.0, 0.0], [0.0, 0.0], 0.0), (DimKind::Vertical, [0.0, 0.0], [0.0, 300.0], 90.0), (DimKind::Vertical, [0.0, 300.0], [0.0, 0.0], 90.0)] {
        let dim = FaceDim { kind, a, b, offset: 10.0, ..FaceDim::default() };
        let dm = v.dimension(&dim);
        let (line, (at, turned)) = (graphics::dim_geom(&dm).line, text_place(&dm, &dim.look));
        assert_eq!(turned, angle, "{dim:?}");
        let middle = (line.0 + line.1) * 0.5;
        let above = if angle == 0.0 { middle.y - at.y } else { middle.x - at.x };
        assert!(above > 1.0, "above or left of the line: {at:?} {middle:?}");
    }
}

#[derive(Default)]
struct Ends {
    lines: Vec<(P, P)>,
    polys: Vec<(Vec<P>, bool)>,
    dots: usize,
}

impl Draw for Ends {
    fn line(&mut self, a: P, b: P, _: f32, _: Ink, _: bool) {
        self.lines.push((a, b));
    }
    fn poly(&mut self, pts: &[P], _: bool, _: f32, _: Ink, fill: bool) {
        self.polys.push((pts.to_vec(), fill));
    }
    fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {
        self.dots += 1;
    }
    fn text(&mut self, _: P, _: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {}
}

#[test]
fn a_dimension_has_the_line_ends_of_its_look() {
    let drawn = |len: f32, end: DimEnd, size: Option<f32>| {
        let g = graphics::dim_geom(&Dimension { kind: DimKind::Horizontal, a: p(0.0, 0.0), b: p(len, 0.0), offset: 10.0, scale: 1.0, ..Dimension::default() });
        let mut d = Ends::default();
        draw_lines(&mut d, &g, &DimLook { end: Some(end), end_size: size, ..DimLook::default() }, Ink::Line);
        d
    };
    let wide = |d: &Ends| {
        let xs: Vec<f32> = d.polys.iter().flat_map(|q| q.0.iter().map(|q| q.x)).collect();
        (xs.iter().copied().fold(f32::MAX, f32::min), xs.iter().copied().fold(f32::MIN, f32::max))
    };
    let filled = drawn(50.0, DimEnd::Filled, None);
    assert!(filled.polys.len() == 2 && filled.polys.iter().all(|q| q.1) && wide(&filled) == (0.0, 50.0));
    assert!(drawn(50.0, DimEnd::Closed, None).polys.iter().all(|q| !q.1));
    assert!(drawn(50.0, DimEnd::Dot, None).dots == 2 && drawn(50.0, DimEnd::Oblique, None).lines.len() == 5 && drawn(50.0, DimEnd::None, None).lines.len() == 3);
    // Arrows that do not fit stand outside; smaller ones fit.
    let (lo, hi) = wide(&drawn(3.0, DimEnd::Filled, None));
    assert!(lo < -2.0 && hi > 5.0, "{lo} {hi}");
    assert_eq!(wide(&drawn(3.0, DimEnd::Filled, Some(1.5))), (0.0, 3.0));
}
