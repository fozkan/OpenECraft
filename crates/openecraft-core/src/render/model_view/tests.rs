use super::*;
use crate::model::{Axis3, HandDim, SectionPlane, ViewDir, ViewPlace};
use crate::sample::demo_project;

fn page_with(view: ModelView) -> String {
    page_scaled(view, 1.0)
}

fn page_scaled(view: ModelView, scale: f32) -> String {
    let mut prj = demo_project();
    let id = prj.layout.enclosures[0].id;
    let at = { let n = prj.pages.len(); crate::ops::add_page(&mut prj, PageKind::Model(id), n) };
    assert!(prj.pages[at].description.contains(&prj.layout.enclosures[0].name));
    prj.pages[at].model = view;
    prj.pages[at].scale = scale;
    crate::svg::page_svg_with(&prj, &Analysis::build(&prj), at)
}

/// Draws the page into a list of the texts with their places.
fn texts(view: ModelView) -> Vec<(P, String)> {
    #[derive(Default)]
    struct Texts(Vec<(P, String)>);
    impl Draw for Texts {
        fn line(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
        fn poly(&mut self, _: &[P], _: bool, _: f32, _: Ink, _: bool) {}
        fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
        fn text(&mut self, pos: P, text: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {
            self.0.push((pos, text.to_string()));
        }
    }
    let mut prj = demo_project();
    let id = prj.layout.enclosures[0].id;
    let at = crate::ops::add_page(&mut prj, PageKind::Model(id), 0);
    prj.pages[at].model = view;
    let frame = crate::frame::of_page(&prj, at);
    let mut t = Texts::default();
    draw_page(&mut t, &prj, id, at, &frame);
    t.0
}

fn polygons(svg: &str) -> usize {
    svg.matches("<polygon").count() + svg.matches("<path").count()
}

#[test]
fn a_model_view_page_draws_the_enclosure() {
    let svg = page_with(ModelView::default());
    assert!(polygons(&svg) > 50, "{}", polygons(&svg));
    assert!(svg.contains("(1:"));
}

#[test]
fn a_section_view_leaves_out_what_lies_beyond_the_plane_and_marks_the_cut() {
    let whole = page_with(ModelView { dir: ViewDir::Front, ..ModelView::default() });
    let cut = page_with(ModelView { dir: ViewDir::Front, section: Some(SectionPlane { axis: Axis3::Z, at: 100.0, flip: false }), ..ModelView::default() });
    assert_ne!(whole, cut);
    assert!(polygons(&cut) < polygons(&whole), "{} < {}", polygons(&cut), polygons(&whole));
    assert!(cut.contains("section at z = 100 mm"));
}

#[test]
fn an_exploded_view_spreads_the_parts_over_a_larger_drawing() {
    let whole = page_with(ModelView::default());
    let exploded = page_with(ModelView { explode: 1.0, explode_axis: Axis3::Z, ..ModelView::default() });
    assert_ne!(whole, exploded);
    assert!(exploded.contains("exploded"));
}

#[test]
fn a_hand_dimension_shows_the_distance_of_its_points() {
    let plain = page_with(ModelView::default());
    let dim = page_with(ModelView { dir: ViewDir::Front, dimensions: vec![HandDim { a: [0.0, 0.0, 0.0], b: [123.0, 0.0, 0.0] }], ..ModelView::default() });
    assert!(dim.contains(">123<"), "no 123");
    assert!(!plain.contains(">123<"));
}

#[test]
fn old_files_load_without_a_model_view_and_new_ones_keep_it() {
    let mut prj = demo_project();
    let id = prj.layout.enclosures[0].id;
    let at = crate::ops::add_page(&mut prj, PageKind::Model(id), 0);
    let json = serde_json::to_value(&prj.pages[at]).unwrap();
    assert!(json.get("model").is_none());
    prj.pages[at].model.explode = 0.5;
    prj.pages[at].model.section = Some(SectionPlane { axis: Axis3::X, at: 12.0, flip: true });
    let back: crate::model::Page = serde_json::from_value(serde_json::to_value(&prj.pages[at]).unwrap()).unwrap();
    assert_eq!(back.model, prj.pages[at].model);
}

#[test]
fn a_model_view_without_its_enclosure_says_so() {
    let mut prj = demo_project();
    let at = { let n = prj.pages.len(); crate::ops::add_page(&mut prj, PageKind::Model(9_999_999), n) };
    assert!(crate::svg::page_svg_with(&prj, &Analysis::build(&prj), at).contains("Enclosure not found"));
}

#[test]
fn several_views_stand_side_by_side_at_one_scale_with_their_captions() {
    let iso = ViewPlace { dir: ViewDir::Iso, ..ViewPlace::default() };
    let t = texts(ModelView { dir: ViewDir::Front, views: vec![iso], ..ModelView::default() });
    let at = |s: &str| t.iter().find(|(_, x)| x == s).map(|(p, _)| *p).unwrap_or_else(|| panic!("no {s} in {t:?}"));
    let (front, iso) = (at("Front"), at("Isometric"));
    assert!(front.x + 20.0 < iso.x, "{front:?} {iso:?}");
    assert_eq!(t.iter().filter(|(_, x)| x.contains("(1:")).count(), 1);
    // The first view alone is drawn larger than two views.
    let one = page_with(ModelView { dir: ViewDir::Front, ..ModelView::default() });
    let two = page_with(ModelView { dir: ViewDir::Front, views: vec![ViewPlace { dir: ViewDir::Iso, ..ViewPlace::default() }], ..ModelView::default() });
    let scale = |svg: &str| svg.split("(1:").nth(1).and_then(|r| r.split(')').next()).and_then(|n| n.parse::<f32>().ok()).unwrap();
    assert!(scale(&two) >= scale(&one), "{} {}", scale(&two), scale(&one));
}

#[test]
fn a_view_from_the_back_or_the_left_is_drawn() {
    for dir in [ViewDir::Back, ViewDir::Left] {
        let svg = page_with(ModelView { dir, ..ModelView::default() });
        assert!(polygons(&svg) > 50, "{dir:?}");
        assert!(svg.contains(tr(dir.title())), "{dir:?}");
    }
}

#[test]
fn overall_dimensions_measure_the_view_and_not_an_isometric_one() {
    let prj = demo_project();
    let e = &prj.layout.enclosures[0];
    let solids = crate::export3d::lineup_solids(&prj, e, false);
    let parts = crate::modelview::shown(&solids, &ModelView::default(), false);
    let xs = parts.iter().flat_map(|s| s.triangles.iter().flatten()).map(|q| q[0]);
    let width = xs.clone().fold(f32::MIN, f32::max) - xs.fold(f32::MAX, f32::min);
    let label = format!("{width:.0}");
    let front = texts(ModelView { dir: ViewDir::Front, overall: true, ..ModelView::default() });
    assert!(front.iter().any(|(_, x)| *x == label), "{label} not in {front:?}");
    let plain = texts(ModelView { dir: ViewDir::Front, ..ModelView::default() });
    assert!(!plain.iter().any(|(_, x)| *x == label));
    let iso = texts(ModelView { dir: ViewDir::Iso, overall: true, ..ModelView::default() });
    assert!(!iso.iter().any(|(_, x)| *x == label));
}

#[test]
fn closed_doors_cover_the_inside() {
    let open = page_with(ModelView { dir: ViewDir::Front, ..ModelView::default() });
    let closed = page_with(ModelView { dir: ViewDir::Front, doors: true, ..ModelView::default() });
    assert_ne!(open, closed);
    // Interior devices behind the opaque door leaf are culled in closed-door front views.
    assert!(polygons(&closed) < polygons(&open), "{} < {}", polygons(&closed), polygons(&open));
    assert!(polygons(&closed) > 0);
}

#[test]
fn closed_doors_keep_protruding_roof_items_visible() {
    use crate::panel::{Face, ItemKind, PanelItem};
    let mut prj = demo_project();
    let e = &mut prj.layout.enclosures[0];
    let id = e.id;
    let without = {
        let mut p = prj.clone();
        let n = p.pages.len();
        let at = crate::ops::add_page(&mut p, PageKind::Model(id), n);
        p.pages[at].model = ModelView { dir: ViewDir::Front, doors: true, ..ModelView::default() };
        crate::svg::page_svg_with(&p, &Analysis::build(&p), at)
    };
    let fan_id = prj.new_id();
    // Roof fan extending above the roof (negative z protrudes outside the roof face).
    prj.layout.enclosures[0].items.push(PanelItem {
        id: fan_id,
        kind: ItemKind::Accessory,
        part: "GEN.ROOF-FAN".into(),
        face: Face::Roof,
        x: 100.0,
        y: 100.0,
        z: -60.0,
        w: 160.0,
        h: 160.0,
        d: 80.0,
        ..Default::default()
    });
    let n = prj.pages.len();
    let at = crate::ops::add_page(&mut prj, PageKind::Model(id), n);
    prj.pages[at].model = ModelView { dir: ViewDir::Front, doors: true, ..ModelView::default() };
    let with_fan = crate::svg::page_svg_with(&prj, &Analysis::build(&prj), at);
    assert!(polygons(&with_fan) > polygons(&without), "protruding roof fan must stay visible with doors closed");
}

#[test]
fn door_inside_and_lineup_outlines_render() {
    let mut prj = demo_project();
    let id = prj.layout.enclosures[0].id;
    let n = prj.pages.len();
    let at = crate::ops::add_page(&mut prj, PageKind::Model(id), n);
    prj.pages[at].model = ModelView { dir: ViewDir::DoorInside, ..ModelView::default() };
    let inside = crate::svg::page_svg_with(&prj, &Analysis::build(&prj), at);
    assert!(inside.contains("Door (inside)"), "door inside caption rendered");
    assert!(polygons(&inside) > 0, "door leaf and door items rendered");

    // A bayed line-up draws crisp outline lines separating adjacent cabinets.
    let mut second = prj.layout.enclosures[0].clone();
    (second.id, second.name) = (prj.new_id(), "+B2".into());
    prj.layout.enclosures.push(second);
    let n = prj.layout.enclosures.len();
    assert!(crate::panel::bay_right_of(&mut prj, n - 1, 0));
    let np = prj.pages.len();
    let at2 = crate::ops::add_page(&mut prj, PageKind::Model(id), np);
    prj.pages[at2].model = ModelView { dir: ViewDir::Front, lineup: true, ..ModelView::default() };
    let open_lu = crate::svg::page_svg_with(&prj, &Analysis::build(&prj), at2);
    assert!(open_lu.matches("<line").count() >= 8, "open lineup draws cabinet front outlines");
    prj.pages[at2].model.doors = true;
    let closed_lu = crate::svg::page_svg_with(&prj, &Analysis::build(&prj), at2);
    assert!(closed_lu.matches("<line").count() >= 8, "closed lineup draws cabinet door feature edges");
}

#[test]
fn the_scale_of_the_page_is_kept_and_a_placed_view_stands_where_it_is_put() {
    assert!(page_scaled(ModelView::default(), 50.0).contains("(1:50)"));
    let t = texts(ModelView { dir: ViewDir::Front, at: Some([100.0, 80.0]), ..ModelView::default() });
    let (caption, _) = t.iter().find(|(_, x)| x == "Front").unwrap();
    let prj = demo_project();
    let left = crate::frame::of_page(&prj, 0).area().min.x;
    assert!((caption.x - (left + 100.0)).abs() < 0.5, "{caption:?}");
}

#[test]
fn a_line_up_page_names_all_its_enclosures() {
    let mut prj = demo_project();
    let mut second = prj.layout.enclosures[0].clone();
    (second.id, second.name) = (prj.new_id(), "+B2".into());
    prj.layout.enclosures.push(second);
    let n = prj.layout.enclosures.len();
    assert!(crate::panel::bay_right_of(&mut prj, n - 1, 0));
    let id = prj.layout.enclosures[0].id;
    let at = crate::ops::add_page(&mut prj, PageKind::Model(id), 0);
    prj.pages[at].model = ModelView { dir: ViewDir::Front, lineup: true, ..ModelView::default() };
    let svg = crate::svg::page_svg_with(&prj, &Analysis::build(&prj), at);
    assert!(svg.contains(&format!("{}, +B2 (1:", prj.layout.enclosures[0].name)), "no line-up title");
}

#[test]
fn new_view_settings_are_kept_and_old_pages_stay_as_they_were() {
    let m = ModelView { overall: true, doors: true, lineup: true, at: Some([1.0, 2.0]), views: vec![ViewPlace { dir: ViewDir::Back, overall: true, ..ViewPlace::default() }], ..ModelView::default() };
    let back: ModelView = serde_json::from_value(serde_json::to_value(&m).unwrap()).unwrap();
    assert_eq!(back, m);
    let old: ModelView = serde_json::from_str(r#"{"dir":"front","explode_axis":"x"}"#).unwrap();
    assert_eq!(old.places(), vec![ViewPlace { dir: ViewDir::Front, explode_axis: Axis3::X, ..ViewPlace::default() }]);
    assert_eq!(serde_json::to_value(ModelView::default()).unwrap(), serde_json::json!({ "dir": "iso", "explode_axis": "y" }));
}

#[test]
fn the_top_stands_above_the_bottom_beside_the_front() {
    let mut m = ModelView { dir: ViewDir::Iso, at: Some([10.0, 10.0]), overall: true, ..ModelView::default() };
    m.front_top_bottom();
    assert_eq!(m.places().iter().map(|v| (v.dir, v.at)).collect::<Vec<_>>(), [ViewDir::Front, ViewDir::Top, ViewDir::Bottom].map(|d| (d, None)));
    let again = m.clone();
    m.front_top_bottom();
    assert_eq!(m, again, "a second time changes nothing");
    let t = texts(m);
    let at = |s: &str| t.iter().find(|(_, x)| x == s).map(|(p, _)| *p).unwrap_or_else(|| panic!("no {s} in {t:?}"));
    let (front, top, bottom) = (at("Front"), at("Top"), at("Bottom"));
    assert!(front.x + 20.0 < top.x, "{front:?} {top:?}");
    assert!((top.x - bottom.x).abs() < 0.1, "{top:?} {bottom:?}");
    assert!(top.y + 10.0 < bottom.y, "{top:?} {bottom:?}");
}

#[test]
fn placed_model_views_render_crops_details_custom_titles_and_tags() {
    let mut prj = demo_project();
    let id = prj.layout.enclosures[0].id;
    let at = prj.pages.len();
    let pi = crate::ops::add_page(&mut prj, PageKind::Model(id), at);
    prj.pages[pi].model.placed = vec![
        ViewPlace {
            dir: ViewDir::Front,
            at: Some([110.0, 120.0]),
            scale: Some(10.0),
            overall: true,
            title: Some("Main {view}".into()),
            title_below: "Cabinet front".into(),
            ..ViewPlace::default()
        },
        ViewPlace {
            dir: ViewDir::Front,
            at: Some([260.0, 120.0]),
            scale: Some(4.0),
            independent: true,
            region: Some([100.0, 100.0, 200.0, 200.0]),
            detail: "A".into(),
            ..ViewPlace::default()
        },
    ];
    let svg = crate::svg::page_svg_with(&prj, &Analysis::build(&prj), pi);
    assert!(svg.contains("Main Front"), "custom title rendered");
    assert!(svg.contains("Cabinet front"), "description below rendered");
    assert!(svg.contains("A  -  Front"), "detail title rendered");
    assert!(svg.contains(">A<"), "detail callout letter rendered on parent view");
    // Hide enclosure info removes the bottom caption.
    prj.pages[pi].hide_enclosure_info = true;
    let hidden = crate::svg::page_svg_with(&prj, &Analysis::build(&prj), pi);
    assert_ne!(svg, hidden);
}
