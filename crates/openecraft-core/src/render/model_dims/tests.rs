use super::*;
use crate::model::{PageKind, ViewDir, ViewPlace};

fn model_page(dir: ViewDir, scale: f32) -> (Project, usize) {
    let mut prj = crate::sample::demo_project();
    let id = prj.layout.enclosures[0].id;
    let at = prj.pages.len();
    let pi = crate::ops::add_page(&mut prj, PageKind::Model(id), at);
    prj.pages[pi].model.placed = vec![ViewPlace {
        dir,
        at: Some([150.0, 100.0]),
        scale: Some(scale),
        overall: true,
        title: Some(String::new()),
        ..ViewPlace::default()
    }];
    (prj, pi)
}

#[test]
fn a_model_view_dimension_states_the_real_length_at_every_scale() {
    for scale in [5.0, 10.0, 20.0] {
        let (prj, pi) = model_page(ViewDir::Front, scale);
        let v = placed(&prj, pi, 0).unwrap();
        let (a, b) = ([v.part.min.x, v.part.min.y], [v.part.max.x, v.part.min.y]);
        assert_eq!(v.snap(v.to_page(a) + p(-0.3, -0.3), 1.0), (a, Some(SnapKind::Endpoint)), "1:{scale}");
        let dim = v.through(a, b, v.to_page(a) + p(1.0, -12.0));
        assert_eq!((dim.kind, dim.offset), (DimKind::Horizontal, 12.0));
        assert!((face_dims::length(&dim) - v.part.width()).abs() < 0.1);
        let drawn = v.dimension(&dim);
        assert!((graphics::dim_length(&drawn) - v.part.width() / scale).abs() < 0.05);
    }
}

#[test]
fn isometric_views_skip_overall_dimensions_but_keep_own_dimensions() {
    let (mut prj, pi) = model_page(ViewDir::Iso, 10.0);
    prj.pages[pi].model.placed[0].dims.push(face_dims::between([0.0, 0.0], [100.0, 0.0], 8.0));
    let v = placed(&prj, pi, 0).unwrap();
    let dims = v.dims();
    assert_eq!(dims.len(), 1);
    assert_eq!(dims[0].0, DimRef::Own(0));
}

#[test]
fn moving_overall_dimension_switches_sides_and_updates_offset() {
    let (prj, pi) = model_page(ViewDir::Front, 10.0);
    let v = placed(&prj, pi, 0).unwrap();
    let mut next = v.view.clone();
    let top = v.to_page([v.part.min.x, v.part.min.y]) - p(0.0, 12.0);
    v.move_line(&mut next, DimRef::Width, top);
    assert_eq!(next.overall_width.side, Some(DimSide::Far));
    assert!(next.overall_width.offset.is_some_and(|o| (o - 12.0).abs() < 1.0));
}
