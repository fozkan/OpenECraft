use super::*;
use crate::model::{Gap, MountingDefaults, PageKind, ViewDir, ViewPlace};

fn page() -> (Project, PageKind, Vec<ViewPlace>) {
    let prj = crate::sample::demo_project();
    let id = prj.layout.enclosures[0].id;
    let kind = PageKind::Model(id);
    let view = |dir, at| ViewPlace { dir, at: Some(at), scale: Some(10.0), ..ViewPlace::default() };
    let views = vec![view(ViewDir::Front, [60.0, 100.0]), view(ViewDir::Top, [200.0, 60.0]), view(ViewDir::Bottom, [203.0, 150.0])];
    (prj, kind, views)
}

fn rect(prj: &Project, kind: PageKind, v: &ViewPlace) -> R {
    let at = v.at_value();
    let half = view_extent(prj, kind, v) * 0.5;
    R::from_points(p(at[0], at[1]) - half, p(at[0], at[1]) + half)
}

#[test]
fn the_gaps_of_a_model_view_group_hold_at_every_scale() {
    let (prj, kind, mut views) = page();
    let gaps = |views: &[ViewPlace]| {
        let r: Vec<R> = views.iter().map(|v| rect(&prj, kind, v)).collect();
        (r[1].min.x.min(r[2].min.x) - r[0].max.x, r[2].min.y - r[1].max.y)
    };
    let first = views[0].at;
    set_gaps(&prj, kind, &MountingDefaults::default(), &mut views, 1, [Some(Gap::Mm(20.0)), Some(Gap::Mm(12.0))]);
    let (x, y) = gaps(&views);
    assert!((x - 20.0).abs() < 0.2 && (y - 12.0).abs() < 0.2, "{x} {y}");
    assert_eq!(views[0].at, first);
    scale_to(&prj, kind, &MountingDefaults::default(), &mut views, 1, 5.0);
    let (x, y) = gaps(&views);
    assert!(views[0].scale == Some(5.0) && (x - 20.0).abs() < 0.2 && (y - 12.0).abs() < 0.2, "{x} {y}");
    ViewPlace::move_alone(&MountingDefaults::default(), &mut views, 2, [300.0, 200.0]);
    assert!(views.iter().all(|v| v.gaps == [Some(Gap::Placed); 2]) && views[2].at == Some([300.0, 200.0]));
}

#[test]
fn a_model_view_leaves_its_group_and_comes_back() {
    let (prj, kind, mut views) = page();
    set_gaps(&prj, kind, &MountingDefaults::default(), &mut views, 0, [None, Some(Gap::Mm(12.0))]);
    let at = views[2].at;
    set_independent(&prj, kind, &MountingDefaults::default(), &mut views, 2, true);
    assert!(views[2].at == at && views[2].gaps == [None; 2]);
    scale_to(&prj, kind, &MountingDefaults::default(), &mut views, 0, 5.0);
    assert_eq!(views[2].scale, Some(10.0));
    set_independent(&prj, kind, &MountingDefaults::default(), &mut views, 2, false);
    assert!(views[2].scale == Some(5.0) && views[2].gaps == [None, Some(Gap::Mm(12.0))]);
}

#[test]
fn the_fields_of_a_model_view_title_are_filled_in() {
    let (prj, kind, mut views) = page();
    let e = view_enclosure(&prj, kind, &views[0]).unwrap();
    let t = Titles { enclosure: false, scale: false, hide_scale: false };
    let v = &mut views[0];
    assert_eq!(t.title(e, v), "Front");
    assert_eq!(Titles { scale: true, ..t }.title(e, v), "Front  -  Scale 1:10");
    v.title = Some("{view} - {scale}".into());
    assert_eq!(t.title(e, v), "Front - Scale 1:10");
    assert_eq!(Titles { hide_scale: true, ..t }.title(e, v), "Front");
    (v.title, v.detail) = (Some(String::new()), "A".into());
    assert_eq!(t.title(e, v), "A");
}

#[test]
fn closed_doors_occlude_internal_devices_for_3d_tags() {
    use crate::panel::Face;
    let prj = crate::sample::demo_project();
    let e = &prj.layout.enclosures[0];
    let open = ViewPlace { dir: ViewDir::Front, doors: false, scale: Some(10.0), ..ViewPlace::default() };
    let closed = ViewPlace { dir: ViewDir::Front, doors: true, scale: Some(10.0), ..ViewPlace::default() };
    let vis_open = visible_devices(&prj, e, &open);
    let vis_closed = visible_devices(&prj, e, &closed);
    assert!(!vis_open.is_empty(), "open front view exposes internal devices");
    assert!(vis_open.iter().all(|d| d.item.face != Face::Door), "open front view hides door-mounted devices");
    assert!(!vis_closed.is_empty(), "closed front view exposes door-mounted devices");
    assert!(vis_closed.iter().all(|d| d.item.face == Face::Door), "closed front view hides internal mounting-plate devices");
}

#[test]
fn tag_background_defaults_differ_between_2d_and_3d_views() {
    let empty = std::collections::BTreeMap::new();
    let v3d = ViewPlace::default();
    assert!(!PageTags::of_model_view(&v3d, &empty).tag_background, "3D model views default to transparent tags");
    let v3d_filled = ViewPlace { tag_background: Some(true), ..ViewPlace::default() };
    assert!(PageTags::of_model_view(&v3d_filled, &empty).tag_background);

    let v2d = FaceView::default();
    assert!(PageTags::of_view(&v2d, &empty).tag_background, "2D mounting layouts default to filled tags");
    let v2d_transparent = FaceView { tag_background: Some(false), ..FaceView::default() };
    assert!(!PageTags::of_view(&v2d_transparent, &empty).tag_background);
}

#[test]
fn door_inside_2d_mounting_view_renders_title_and_mirrors() {
    use crate::model::FaceView;
    use crate::panel::Face;
    let mut prj = crate::sample::demo_project();
    let id = prj.layout.enclosures[0].id;
    let n = prj.pages.len();
    let at = crate::ops::add_page(&mut prj, PageKind::Mounting(id), n);
    prj.pages[at].mounting_views = vec![FaceView { face: Face::Door, at: [120.0, 120.0], scale: 10.0, ..FaceView::default() }];
    let front = crate::svg::page_svg_with(&prj, &Analysis::build(&prj), at);
    prj.pages[at].mounting_views[0].door_inside = true;
    let inside = crate::svg::page_svg_with(&prj, &Analysis::build(&prj), at);
    assert!(inside.contains("Door (inside)"), "2D mounting layout renders Door (inside) heading");
    assert_ne!(front, inside, "mirrored door inside differs from front door");
}

#[test]
fn a_kept_view_is_made_again_when_its_model_changes() {
    let (mut prj, kind, mut views) = page();
    let first = |prj: &Project, v: &ViewPlace| cached_view(prj, view_enclosure(prj, kind, v).unwrap(), v);
    let before = first(&prj, &views[0]);
    // Another place and scale on the page are the same picture.
    (views[0].at, views[0].scale) = (Some([10.0, 10.0]), Some(5.0));
    assert!(Arc::ptr_eq(&before, &first(&prj, &views[0])));
    let e = &mut prj.layout.enclosures[0];
    e.no_implicit_plate = !e.no_implicit_plate;
    let plate = first(&prj, &views[0]);
    assert!(!Arc::ptr_eq(&before, &plate));
    let item = prj.layout.enclosures[0].items.iter().position(|i| i.kind == ItemKind::Device).unwrap();
    let it = &mut prj.layout.enclosures[0].items[item];
    it.single_part = !it.single_part;
    let single = first(&prj, &views[0]);
    assert!(!Arc::ptr_eq(&plate, &single));
    prj.parts.push(crate::parts::Part { number: "NEW.1".into(), ..Default::default() });
    let part = first(&prj, &views[0]);
    assert!(!Arc::ptr_eq(&single, &part));
    assert!(Arc::ptr_eq(&part, &first(&prj, &views[0])));
}
