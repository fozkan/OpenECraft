use super::*;

fn page() -> (Project, PageKind, Vec<FaceView>) {
    let prj = crate::sample::demo_project();
    let kind = prj.pages.iter().find(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap().kind;
    let view = |face, at| FaceView { face, at, scale: 10.0, ..FaceView::default() };
    let views = vec![view(Face::Plate, [60.0, 100.0]), view(Face::Roof, [200.0, 60.0]), view(Face::Bottom, [203.0, 150.0])];
    (prj, kind, views)
}

fn rect(prj: &Project, kind: PageKind, v: &FaceView) -> R {
    let half = view_extent(prj, kind, v) * 0.5;
    R::from_points(p(v.at[0], v.at[1]) - half, p(v.at[0], v.at[1]) + half)
}

#[test]
fn the_gaps_of_a_group_hold_at_every_scale() {
    let (prj, kind, mut views) = page();
    let gaps = |views: &[FaceView]| {
        let r: Vec<R> = views.iter().map(|v| rect(&prj, kind, v)).collect();
        (r[1].min.x.min(r[2].min.x) - r[0].max.x, r[2].min.y - r[1].max.y)
    };
    let first = views[0].at;
    set_gaps(&prj, kind, &MountingDefaults::default(), &mut views, 1, [Some(Gap::Mm(20.0)), Some(Gap::Mm(12.0))]);
    let (x, y) = gaps(&views);
    assert!((x - 20.0).abs() < 0.1 && (y - 12.0).abs() < 0.1, "{x} {y}");
    assert_eq!(views[0].at, first, "the first view stays");
    scale_to(&prj, kind, &MountingDefaults::default(), &mut views, 1, 5.0);
    let (x, y) = gaps(&views);
    assert!(views[0].scale == 5.0 && (x - 20.0).abs() < 0.1 && (y - 12.0).abs() < 0.1, "{x} {y}");
    // A view moved alone stays where it is put: the gaps are gone.
    FaceView::move_alone(&MountingDefaults::default(), &mut views, 2, [300.0, 200.0]);
    assert!(views.iter().all(|v| v.gaps == [Some(Gap::Placed); 2]) && views[2].at == [300.0, 200.0]);
}

#[test]
fn a_view_leaves_its_group_and_comes_back() {
    let (prj, kind, mut views) = page();
    set_gaps(&prj, kind, &MountingDefaults::default(), &mut views, 0, [None, Some(Gap::Mm(12.0))]);
    let at = views[2].at;
    set_independent(&prj, kind, &MountingDefaults::default(), &mut views, 2, true);
    assert!(views[2].at == at && views[2].gaps == [None; 2]);
    scale_to(&prj, kind, &MountingDefaults::default(), &mut views, 0, 5.0);
    assert_eq!(views[2].scale, 10.0);
    set_independent(&prj, kind, &MountingDefaults::default(), &mut views, 2, false);
    assert!(views[2].scale == 5.0 && views[2].gaps == [None, Some(Gap::Mm(12.0))]);
}

#[test]
fn the_fields_of_a_title_are_filled_in() {
    let (prj, kind, mut views) = page();
    let e = view_enclosure(&prj, kind, &views[1]).unwrap();
    let t = Titles { enclosure: false, scale: false, hide_scale: false };
    let v = &mut views[1];
    assert_eq!(t.title(e, v), "Roof");
    assert_eq!(Titles { scale: true, ..t }.title(e, v), "Roof  -  Scale 1:10");
    v.title = Some("{view} - {scale}".into());
    assert_eq!(t.title(e, v), "Roof - Scale 1:10");
    assert_eq!(Titles { hide_scale: true, ..t }.title(e, v), "Roof");
    v.title = Some("{enclosure}: open".into());
    assert_eq!(t.title(e, v), format!("{}: open", e.name));
    (v.title, v.detail) = (Some(String::new()), "A".into());
    assert_eq!(t.title(e, v), "A");
}

#[test]
fn a_group_takes_the_gaps_of_its_page() {
    let (prj, kind, mut views) = page();
    let before = views.clone();
    let mut defaults = MountingDefaults::default();
    arrange_all(&prj, kind, &defaults, &mut views);
    assert_eq!(views, before, "without a gap nothing moves");
    defaults.gaps = [Some(Gap::Mm(20.0)), None];
    arrange_all(&prj, kind, &defaults, &mut views);
    let r: Vec<R> = views.iter().map(|v| rect(&prj, kind, v)).collect();
    assert!((r[1].min.x.min(r[2].min.x) - r[0].max.x - 20.0).abs() < 0.1);
    assert!(views.iter().all(|v| v.gaps == [None; 2]));
    // Moved alone, a view keeps its place though the page has a gap; along the other axis the page still decides.
    FaceView::move_alone(&defaults, &mut views, 2, [300.0, 200.0]);
    arrange_all(&prj, kind, &defaults, &mut views);
    assert!(views[2].at == [300.0, 200.0] && views.iter().all(|v| v.gaps == [Some(Gap::Placed), None]));
    // The page takes the gaps of a view.
    set_gaps(&prj, kind, &defaults, &mut views, 0, [Some(Gap::Mm(7.0)), None]);
    defaults.take_view(&mut views[0]);
    assert!(defaults.gaps == [Some(Gap::Mm(7.0)), None] && views[0].gaps == [None; 2]);
}

#[test]
fn several_views_take_what_changed_in_one() {
    use crate::model::{DimEnd, DimRef, FaceDim};
    let before = FaceView { dims: vec![FaceDim { offset: 8.0, ..FaceDim::default() }], ..FaceView::default() };
    let mut of = FaceView { hide_tags: true, title_below: "A".into(), ..before.clone() };
    let mut other = FaceView { title: Some("Own".into()), tag_height: Some(3.0), at: [5.0, 5.0], dims: vec![FaceDim { offset: -4.0, ..FaceDim::default() }], ..FaceView::default() };
    other.take_settings(&of, Some(&before));
    assert!(other.hide_tags && other.title_below == "A" && other.title.as_deref() == Some("Own") && other.tag_height == Some(3.0));
    // All settings; the place and the description stay.
    of.title_below = "B".into();
    other.take_settings(&of, None);
    assert!(other.title.is_none() && other.tag_height.is_none() && other.at == [5.0, 5.0] && other.title_below == "A");
    of.dims[0].offset = 10.0;
    of.dims[0].look.end = Some(DimEnd::Dot);
    other.dims[0].look.height = Some(5.0);
    other.take_dim_settings(DimRef::Own(0), &mut of, DimRef::Own(0), Some(&mut before.clone()));
    let d = &other.dims[0];
    assert!(d.offset == -10.0 && d.look.end == Some(DimEnd::Dot) && d.look.height == Some(5.0), "{d:?}");
}
