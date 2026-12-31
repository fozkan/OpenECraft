use super::*;
use crate::model::panel::{ItemKind, LayoutUnits, MountingPlane, PanelRotation};
use crate::model::DimKind;
use crate::panel;

const RAIL: u64 = 11;
const DEVICE: u64 = 12;

/// A rail and a device 80 mm right of its left end, 160 mm below its top.
fn project() -> Project {
    let mut prj = Project::default();
    let device = PanelItem { id: DEVICE, kind: ItemKind::Device, tag: "-K1".into(), x: 100.0, y: 210.0, w: 40.0, h: 90.0, d: 60.0, rotation: Some(PanelRotation::Deg0), ..Default::default() };
    let rail = PanelItem { id: RAIL, kind: ItemKind::Rail, x: 20.0, y: 50.0, w: 400.0, h: 35.0, d: 7.5, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 10, name: "+C1".into(), items: vec![rail, device], ..Default::default() });
    prj
}

fn on(prj: &Project, face: Face, item: u64, key: &str) -> DimensionEnd {
    end_on(&prj.parts, &prj.layout.enclosures[0], face, item, key).unwrap()
}

fn between(prj: &Project, kind: DimKind) -> LayoutDimension {
    LayoutDimension { id: 20, kind, a: on(prj, Face::Plate, RAIL, "top_left"), b: on(prj, Face::Plate, DEVICE, "top_left"), offset: 30.0, ..Default::default() }
}

fn text(prj: &Project) -> String {
    let e = &prj.layout.enclosures[0];
    drawn(prj, e, &e.face_dimensions[0]).text
}

#[test]
fn a_dimension_measures_in_its_direction_and_in_the_units_of_the_layout() {
    let mut prj = project();
    let mut texts = Vec::new();
    for kind in [DimKind::Horizontal, DimKind::Vertical, DimKind::Aligned] {
        prj.layout.enclosures[0].face_dimensions = vec![between(&prj, kind)];
        for units in LayoutUnits::ALL {
            prj.layout.units = units;
            texts.push(text(&prj));
        }
    }
    assert_eq!(texts, ["80", "3.15 in", "3 1/8\"", "160", "6.30 in", "6 5/16\"", "178.9", "7.04 in", "7 1/16\""]);
}

#[test]
fn an_end_on_an_item_follows_it_when_it_is_moved_or_gets_longer() {
    let mut prj = project();
    let mut d = between(&prj, DimKind::Horizontal);
    d.a = on(&prj, Face::Plate, RAIL, "bottom_right");
    prj.layout.enclosures[0].face_dimensions = vec![d];
    assert_eq!(text(&prj), "320");
    prj.layout.enclosures[0].items[1].x += 50.0;
    assert_eq!(text(&prj), "270");
    prj.layout.enclosures[0].items[0].w += 10.0;
    assert_eq!(text(&prj), "280");
    // An end on the mounting plate follows its size.
    let end = on(&prj, Face::Plate, 0, "bottom_right");
    prj.layout.enclosures[0].width += 100.0;
    assert_eq!(place(&[], &prj.layout.enclosures[0], Face::Plate, &end), end.at + p(100.0, 0.0));
}

#[test]
fn the_ends_on_an_item_that_goes_stay_where_they_are() {
    let mut prj = project();
    let mut d = between(&prj, DimKind::Horizontal);
    prj.layout.enclosures[0].face_dimensions = vec![d.clone()];
    let e = &mut prj.layout.enclosures[0];
    e.items[1].x += 50.0;
    panel::remove_items(e, &[DEVICE]);
    d.b = DimensionEnd { at: p(150.0, 210.0), on: None };
    assert_eq!(e.face_dimensions, [d]);
    assert_eq!(text(&prj), "130");
}

#[test]
fn a_device_placed_anew_keeps_its_dimensions() {
    let mut prj = project();
    prj.layout.enclosures[0].face_dimensions = vec![between(&prj, DimKind::Horizontal)];
    let e = &mut prj.layout.enclosures[0];
    e.items[1].id = 77;
    panel::constraints::replace_item(e, DEVICE, 77);
    assert_eq!(e.face_dimensions[0].b.on.as_ref().unwrap().item, 77);
    e.items[1].x = 120.0;
    assert_eq!(text(&prj), "100");
}

#[test]
fn an_end_snaps_to_the_nearest_point_in_reach_else_to_the_grid() {
    let prj = project();
    let e = &prj.layout.enclosures[0];
    let end = |q, reach| end_at(&prj.parts, e, Face::Plate, &|_| true, q, reach);
    assert_eq!(end(p(141.0, 212.0), 5.0), on(&prj, Face::Plate, DEVICE, "top_right"));
    assert_eq!(end(p(419.0, 86.0), 5.0), on(&prj, Face::Plate, RAIL, "bottom_right"));
    assert_eq!(end(p(1.0, 1.0), 5.0), on(&prj, Face::Plate, 0, "top_left"));
    let corner = p(0.0, 0.0) - e.face_offset(Face::Plate);
    assert_eq!(end(corner + p(1.0, 1.0), 5.0), DimensionEnd { at: corner, on: None }, "the corner of the enclosure");
    let free = end(p(300.2, 400.4), 5.0);
    assert_eq!((free.at, free.on), (p(snap(300.2), snap(400.4)), None));
    let hidden = end_at(&prj.parts, e, Face::Plate, &|i| i.id != DEVICE, p(141.0, 212.0), 5.0);
    assert_eq!(hidden.on, None);
    assert_eq!(end_on(&prj.parts, e, Face::Plate, DEVICE, "nose"), None);
    assert_eq!(end_on(&prj.parts, e, Face::Plate, 99, "top"), None);
}

#[test]
fn dimensions_of_a_mounting_plane_go_with_it() {
    let mut prj = project();
    let e = &mut prj.layout.enclosures[0];
    e.planes.push(MountingPlane { id: 30, name: "P1".into(), w: 200.0, h: 200.0, distance: 100.0, thickness: 2.0, ..Default::default() });
    e.face_dimensions = vec![LayoutDimension { id: 20, ..Default::default() }, LayoutDimension { id: 21, face: Face::Plane(30, 0), ..Default::default() }];
    assert!(panel::planes::remove_plane(e, 30));
    assert_eq!(e.face_dimensions.iter().map(|d| d.id).collect::<Vec<_>>(), [20]);
}
