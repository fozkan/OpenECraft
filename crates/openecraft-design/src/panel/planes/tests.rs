use crate::production::SheetExt;
use super::*;
use crate::panel::{components, face_point, layout_material, mounting_area, outside, validate, PanelItem, Role, PLATE_Z};
use crate::production::{drilling, holes_on, sheet_from_key, sheets};

/// A cabinet 600 x 800 x 250 (walls 2 mm, plate at 25 / 25 / 20).
fn cabinet() -> (Project, usize) {
    let mut prj = Project::default();
    prj.layout.enclosures.push(Enclosure { id: 1, ..Default::default() });
    (prj, 0)
}

/// A plate 300 x 400 at 50 / 100 of the mounting plate, 50 mm in front of it.
fn plate(prj: &mut Project) -> u64 {
    let pl = MountingPlane { base: Face::Plate, x: 50.0, y: 100.0, w: 300.0, h: 400.0, distance: 50.0, thickness: 3.0, ..Default::default() };
    add_plane(prj, 0, pl).unwrap()
}

fn item(id: u64, face: Face) -> PanelItem {
    PanelItem { id, kind: ItemKind::Device, tag: format!("-K{id}"), x: 10.0, y: 20.0, w: 40.0, h: 50.0, z: 0.0, d: 30.0, face, ..Default::default() }
}

#[test]
fn both_sides_of_a_plate_are_faces_seen_onto_it() {
    let (mut prj, _) = cabinet();
    let id = plate(&mut prj);
    let e = &mut prj.layout.enclosures[0];
    assert_eq!(e.faces().len(), Face::ALL.len() + 2);
    assert_eq!(sheet_box(e, plane(e, id).unwrap()), ([75.0, 125.0, 70.0], [375.0, 525.0, 73.0]));
    // The front: like the mounting plate, from the sheet towards the door.
    let front = Face::Plane(id, 0);
    assert_eq!(face_frame(e, front), [[75.0, 125.0, 73.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
    assert_eq!(e.face_size(front), (300.0, 400.0));
    assert_eq!(e.face_room(front), 250.0 - 2.0 - 73.0);
    // The back: seen from behind, x from the right edge, towards the mounting plate.
    let back = Face::Plane(id, 1);
    assert_eq!(face_frame(e, back), [[375.0, 125.0, 70.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]]);
    assert_eq!(e.face_room(back), 50.0);
    e.items.push(item(7, front));
    e.items.push(item(8, back));
    assert_eq!(item_box(e, &e.items[0]), ([85.0, 145.0, 73.0], [125.0, 195.0, 103.0]));
    assert_eq!(item_box(e, &e.items[1]), ([325.0, 145.0, 40.0], [365.0, 195.0, 70.0]));
    // Both lie on their sheet and inside the cabinet; one deeper than the gap does not.
    assert_eq!(mounting_area(e, back).max, p(300.0, 400.0));
    assert!(outside(e).is_empty());
    e.items[1].d = 60.0;
    assert_eq!(outside(e), vec![8]);
}

#[test]
fn a_partition_beside_a_wall_has_a_side_to_the_left_and_one_to_the_right() {
    let (mut prj, _) = cabinet();
    let pl = MountingPlane { kind: PlaneKind::Partition, base: Face::Left, x: 20.0, y: 30.0, w: 200.0, h: 700.0, distance: 280.0, thickness: 3.0, ..Default::default() };
    let id = add_plane(&mut prj, 0, pl).unwrap();
    let e = &prj.layout.enclosures[0];
    assert_eq!(sheet_box(e, plane(e, id).unwrap()), ([282.0, 30.0, 20.0], [285.0, 730.0, 220.0]));
    // Side 0 faces away from the left wall: seen from the right, the front on the left.
    assert_eq!(face_frame(e, Face::Plane(id, 0)), [[285.0, 30.0, 220.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]]);
    assert_eq!(face_frame(e, Face::Plane(id, 1)), [[282.0, 30.0, 20.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]]);
    assert_eq!(e.face_room(Face::Plane(id, 0)), 598.0 - 285.0);
    assert_eq!(e.face_room(Face::Plane(id, 1)), 280.0);
    assert_eq!(plane(e, id).unwrap().name, "Partition 1");
    assert_eq!(e.face_title(Face::Plane(id, 0)), "Partition 1 from the right");
    assert_eq!(e.face_title(Face::Plane(id, 1)), "Partition 1 from the left");
    // No stand-offs: it is fixed to the walls.
    assert!(standoff_points(plane(e, id).unwrap()).is_empty());
}

#[test]
fn horizontal_planes_are_seen_from_above_and_from_below() {
    let (mut prj, _) = cabinet();
    let pl = MountingPlane { kind: PlaneKind::Partition, base: Face::Bottom, x: 50.0, y: 40.0, w: 400.0, h: 150.0, distance: 300.0, thickness: 2.0, ..Default::default() };
    let id = add_plane(&mut prj, 0, pl).unwrap();
    let e = &prj.layout.enclosures[0];
    let (lo, hi) = sheet_box(e, plane(e, id).unwrap());
    assert_eq!((lo[1], hi[1]), (496.0, 498.0));
    // The top of the shelf: the front at the bottom of the view, items standing up.
    let [o, u, v, n] = face_frame(e, Face::Plane(id, 0));
    assert_eq!((o, u, v, n), ([lo[0], 496.0, lo[2]], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]));
    assert_eq!(e.face_title(Face::Plane(id, 0)), "Partition 1 from above");
    let [o, _, v, n] = face_frame(e, Face::Plane(id, 1));
    assert_eq!((o, v, n), ([lo[0], 498.0, hi[2]], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]));
    assert_eq!(e.face_title(Face::Plane(id, 1)), "Partition 1 from below");
}

#[test]
fn the_sides_of_a_plane_have_keys_on_the_command_line() {
    let (mut prj, _) = cabinet();
    let a = plate(&mut prj);
    let frame = default_plane(&prj.layout.enclosures[0], PlaneKind::SwingFrame, Face::Left);
    let b = add_plane(&mut prj, 0, frame).unwrap();
    let e = &prj.layout.enclosures[0];
    assert_eq!(e.face_key(Face::Plane(a, 0)), "plane1a");
    assert_eq!(e.face_key(Face::Plane(b, 1)), "plane2b");
    assert_eq!(e.face_from_key("plane1a"), Some(Face::Plane(a, 0)));
    assert_eq!(e.face_from_key("Plane2B"), Some(Face::Plane(b, 1)));
    assert_eq!(e.face_from_key("plane2"), Some(Face::Plane(b, 0)));
    assert_eq!(e.face_from_key("plane3a"), None);
    assert_eq!(e.face_from_key("door"), Some(Face::Door));
    assert_eq!(find_plane(e, "Plate 1"), Some(a));
    assert_eq!(find_plane(e, "2"), Some(b));
    assert_eq!(find_plane(e, "3"), None);
    // A swing frame is always parallel to the front.
    assert_eq!(plane(e, b).unwrap().base, Face::Plate);
    assert_eq!(PlaneKind::from_key("swing-frame"), Some(PlaneKind::SwingFrame));
    assert_eq!(PlaneKind::from_key("shelf"), None);
}

#[test]
fn rooms_and_assemblies_have_no_planes_and_names_are_unique() {
    let (mut prj, _) = cabinet();
    plate(&mut prj);
    let twice = MountingPlane { name: "Plate 1".into(), ..default_plane(&prj.layout.enclosures[0], PlaneKind::Plate, Face::Plate) };
    assert!(add_plane(&mut prj, 0, twice).is_err());
    prj.layout.enclosures[0].kind = crate::panel::EnclosureKind::Assembly;
    assert!(add_plane(&mut prj, 0, MountingPlane::default()).is_err());
    assert!(add_plane(&mut prj, 4, MountingPlane::default()).is_err());
}

#[test]
fn removing_a_plane_removes_what_is_mounted_on_it() {
    let (mut prj, _) = cabinet();
    let id = plate(&mut prj);
    let e = &mut prj.layout.enclosures[0];
    e.items.push(item(7, Face::Plane(id, 0)));
    e.items.push(item(8, Face::Plane(id, 1)));
    e.items.push(item(9, Face::Plate));
    assert!(remove_plane(e, id));
    assert!(!remove_plane(e, id));
    assert_eq!(e.items.iter().map(|i| i.id).collect::<Vec<_>>(), vec![9]);
    assert_eq!(e.faces(), Face::ALL.to_vec());
}

#[test]
fn a_plate_stands_on_stand_offs_that_are_components_and_material() {
    let (mut prj, _) = cabinet();
    let id = plate(&mut prj);
    {
        let pl = prj.layout.enclosures[0].planes.iter_mut().find(|x| x.id == id).unwrap();
        pl.part = "P.SHEET".into();
        pl.standoff = "P.STANDOFF".into();
    }
    let e = &prj.layout.enclosures[0];
    let pl = plane(e, id).unwrap();
    // One near each corner: the plate is shorter than the pitch along both edges.
    let pts = standoff_points(pl);
    assert_eq!(pts, vec![p(65.0, 115.0), p(335.0, 115.0), p(65.0, 485.0), p(335.0, 485.0)]);
    let boxes = standoff_boxes(e, pl);
    assert_eq!(boxes[0], ([84.0, 134.0, PLATE_Z], [96.0, 146.0, PLATE_Z + 50.0]));
    let cs = components(e);
    assert_eq!(cs.iter().find(|c| c.role == Role::Plane(id)).map(|c| (c.part.as_str(), c.boxes.len())), Some(("P.SHEET", 1)));
    assert_eq!(cs.iter().find(|c| c.role == Role::Standoffs(id)).map(|c| (c.part.as_str(), c.count)), Some(("P.STANDOFF", 4)));
    let material = layout_material(&prj);
    assert!(material.iter().any(|m| m.0 == "P.SHEET" && m.1 == 1.0));
    assert!(material.iter().any(|m| m.0 == "P.STANDOFF" && m.1 == 4.0));
    // A plate longer than the pitch gets stand-offs along its edges, none in its middle.
    let long = MountingPlane { w: 1100.0, h: 1100.0, distance: 30.0, ..Default::default() };
    assert_eq!(standoff_points(&long).len(), 12);
    assert!(standoff_points(&MountingPlane { w: 300.0, h: 300.0, ..Default::default() }).is_empty());
}

#[test]
fn the_sheet_of_a_plane_is_drilled_once_for_both_sides() {
    let (mut prj, _) = cabinet();
    let id = plate(&mut prj);
    let e = &mut prj.layout.enclosures[0];
    e.items.push(PanelItem { fastening: crate::panel::Fastening::Tapped, ..item(7, Face::Plane(id, 0)) });
    e.items.push(PanelItem { fastening: crate::panel::Fastening::Tapped, ..item(8, Face::Plane(id, 1)) });
    let e = &prj.layout.enclosures[0];
    let sheet = Face::Plane(id, 0);
    assert_eq!(sheets(e).last().map(|s| s.face), Some(sheet));
    assert_eq!(sheets(e).last().unwrap().key(e), "plane1");
    assert_eq!(sheet_from_key(e, "plane1").map(|s| s.face), Some(sheet));
    assert_eq!(sheet_from_key(e, "plane1b").map(|s| s.face), Some(sheet));
    let holes = holes_on(e, &prj, sheet);
    // Two holes of each device and the four stand-offs.
    assert_eq!(holes.len(), 8);
    // The device on the back, mirrored: its hole at 15 from its left is at 300 - 15.
    assert!(holes.iter().any(|h| h.item == 7 && h.pos == p(15.0, 25.0)));
    assert!(holes.iter().any(|h| h.item == 8 && h.pos == p(285.0, 25.0)));
    assert!(holes.iter().any(|h| h.item == id && h.pos == p(15.0, 15.0) && h.thread.is_empty()));
    // The stand-offs are tapped into the mounting plate under them.
    let base: Vec<_> = holes_on(e, &prj, Face::Plate).into_iter().filter(|h| h.item == id).collect();
    assert_eq!(base.len(), 4);
    assert_eq!((base[0].pos, base[0].thread.as_str()), (p(65.0, 115.0), "M6"));
    let patterns = drilling(e, &prj);
    assert!(patterns.iter().any(|f| f.face == sheet && f.size == (300.0, 400.0)));
    assert_eq!(crate::panel::item_name(e, id), "Plate 1");
}

#[test]
fn planes_outside_the_cabinet_and_pierced_sheets_are_reported() {
    let (mut prj, _) = cabinet();
    let id = plate(&mut prj);
    assert!(validate(&prj, &prj.layout.enclosures[0]).is_empty());
    // A device on the mounting plate 80 deep under the plate 50 above it.
    prj.layout.enclosures[0].items.push(PanelItem { x: 100.0, y: 150.0, d: 80.0, ..item(7, Face::Plate) });
    let found = validate(&prj, &prj.layout.enclosures[0]);
    assert!(found.iter().any(|f| f.kind == CheckKind::Collision && f.items == vec![7] && f.message.contains("reaches into mounting plane Plate 1")), "{found:?}");
    prj.layout.enclosures[0].items.clear();
    // A second sheet crossing the first, and one through the door.
    let cross = MountingPlane { kind: PlaneKind::Partition, base: Face::Left, x: 20.0, y: 200.0, w: 200.0, h: 100.0, distance: 200.0, thickness: 3.0, ..Default::default() };
    add_plane(&mut prj, 0, cross).unwrap();
    prj.layout.enclosures[0].planes.iter_mut().find(|x| x.id == id).unwrap().distance = 60.0;
    let far = MountingPlane { name: "Far".into(), distance: 240.0, ..default_plane(&prj.layout.enclosures[0], PlaneKind::Plate, Face::Plate) };
    add_plane(&mut prj, 0, far).unwrap();
    let found = validate(&prj, &prj.layout.enclosures[0]);
    assert!(found.iter().any(|f| f.message.contains("mounting planes Plate 1 and Partition 1 run into each other")), "{found:?}");
    assert!(found.iter().any(|f| f.kind == CheckKind::Outside && f.message.contains("mounting plane Far reaches outside the enclosure")), "{found:?}");
}

#[test]
fn new_planes_fit_their_cabinet() {
    let (prj, _) = cabinet();
    let e = &prj.layout.enclosures[0];
    let plate = default_plane(e, PlaneKind::Plate, Face::Plate);
    assert_eq!((plate.x, plate.y, plate.w, plate.h, plate.distance), (0.0, 0.0, 550.0, 750.0, 50.0));
    // A partition reaches the roof, the bottom, the mounting plate and the door.
    let side = default_plane(e, PlaneKind::Partition, Face::Left);
    let (lo, hi) = sheet_box(e, &side);
    assert_eq!(([lo[1], lo[2]], [hi[1], hi[2]]), ([2.0, 20.0], [798.0, 248.0]));
    assert_eq!(side.distance, (596.0 - 3.0) / 2.0);
    let frame = default_plane(e, PlaneKind::SwingFrame, Face::Rear);
    assert_eq!(frame.base, Face::Plate);
    assert!(frame.distance >= 78.0 && frame.distance + frame.thickness < 228.0, "{}", frame.distance);
    // Their sheets stay inside the cabinet.
    for pl in [plate, side, frame] {
        let (lo, hi) = sheet_box(e, &pl);
        assert!((0..3).all(|k| lo[k] >= 2.0) && hi[0] <= 598.0 && hi[1] <= 798.0 && hi[2] <= 248.0, "{pl:?}");
    }
}

#[test]
fn projects_without_planes_are_saved_as_before() {
    let (mut prj, _) = cabinet();
    let before = serde_json::to_string(&prj.layout).unwrap();
    assert!(!before.contains("planes"));
    let id = plate(&mut prj);
    prj.layout.enclosures[0].items.push(item(7, Face::Plane(id, 1)));
    let json = serde_json::to_string(&prj.layout).unwrap();
    assert!(json.contains(&format!("\"face\":{{\"Plane\":[{id},1]}}")), "{json}");
    let back: crate::panel::Layout = serde_json::from_str(&json).unwrap();
    assert_eq!(back.enclosures[0].planes, prj.layout.enclosures[0].planes);
    assert_eq!(back.enclosures[0].items[0].face, Face::Plane(id, 1));
    // A point on the back of the sheet is where the frame says.
    let e = &back.enclosures[0];
    assert_eq!(face_point(e, Face::Plane(id, 1), [0.0, 0.0, 10.0]), [375.0, 125.0, 60.0]);
}

#[test]
fn a_swing_frame_needs_room_to_swing_out() {
    let (mut prj, _) = cabinet();
    // 400 wide, hinged on the left 50 mm from the left side: 148 mm to the right side.
    let frame = MountingPlane { kind: PlaneKind::SwingFrame, x: 25.0, y: 25.0, w: 400.0, h: 700.0, distance: 150.0, thickness: 3.0, ..Default::default() };
    let id = add_plane(&mut prj, 0, frame).unwrap();
    let e = &mut prj.layout.enclosures[0];
    e.items.push(item(7, Face::Plane(id, 0)));
    // A device 30 deep at the hinge on its back stays clear, one 250 deep at its free
    // edge does not: its rear corner swings 472 mm from the hinge, 548 are free.
    e.items.push(item(8, Face::Plane(id, 1)));
    e.items[1].x = 350.0;
    assert!(swing_blockers(e, plane(e, id).unwrap()).is_empty());
    e.items.push(PanelItem { x: 0.0, d: 380.0, ..item(9, Face::Plane(id, 1)) });
    assert_eq!(swing_blockers(e, plane(e, id).unwrap()), vec![9]);
    let found = validate(&prj, &prj.layout.enclosures[0]);
    assert!(found.iter().any(|f| f.items == vec![9] && f.message.contains("swing frame Swing frame 1 cannot swing out: -K9 on its back")), "{found:?}");
    // Hinged on the right it turns the other way: the same device is at its hinge then.
    let e = &mut prj.layout.enclosures[0];
    e.planes[0].hinge = DoorHinge::Right;
    assert!(swing_blockers(e, plane(e, id).unwrap()).is_empty());
    // A frame wider than the room beside its hinge cannot turn at all; a plate does not.
    e.planes[0].x = 300.0;
    e.planes[0].w = 250.0;
    e.planes[0].hinge = DoorHinge::Left;
    e.items.clear();
    assert_eq!(swing_blockers(e, plane(e, id).unwrap()), Vec::<u64>::new());
    e.planes[0].x = 0.0;
    e.planes[0].w = 550.0;
    assert_eq!(swing_blockers(e, plane(e, id).unwrap()), Vec::<u64>::new());
    e.planes[0].thickness = 170.0;
    assert_eq!(swing_blockers(e, plane(e, id).unwrap()), vec![0]);
    e.planes[0].kind = PlaneKind::Plate;
    assert!(swing_blockers(e, plane(e, id).unwrap()).is_empty());
}

#[test]
fn ids_given_after_loading_stay_clear_of_the_planes() {
    let (mut prj, _) = cabinet();
    let id = plate(&mut prj);
    let mut back: Project = serde_json::from_str(&serde_json::to_string(&prj).unwrap()).unwrap();
    back.next_id = 1;
    back.normalize();
    assert!(back.new_id() > id);
}

#[test]
fn stand_offs_come_from_the_catalog_by_their_length() {
    let (mut prj, _) = cabinet();
    let id = plate(&mut prj);
    let part = |prj: &Project| standoff_part(plane(&prj.layout.enclosures[0], id).unwrap());
    // 50 mm in front of the mounting plate: the M6 stand-off of that length, four of it.
    assert_eq!(part(&prj), "GEN.STANDOFF-M6X50");
    assert!(crate::parts::catalog().iter().any(|p| p.number == "GEN.STANDOFF-M6X50" && p.subgroup == "Plate standoff"));
    assert!(layout_material(&prj).iter().any(|m| m.0 == "GEN.STANDOFF-M6X50" && m.1 == 4.0));
    // A length the catalog does not have: none, until a part is set.
    prj.layout.enclosures[0].planes[0].distance = 55.0;
    assert_eq!(part(&prj), "");
    assert!(!layout_material(&prj).iter().any(|m| m.0.starts_with("GEN.STANDOFF")));
    prj.layout.enclosures[0].planes[0].standoff = "P.OWN".into();
    assert_eq!(part(&prj), "P.OWN");
    assert!(layout_material(&prj).iter().any(|m| m.0 == "P.OWN" && m.1 == 4.0));
}

#[test]
fn the_view_of_a_side_shows_the_routes_at_that_side() {
    let (mut prj, _) = cabinet();
    let id = plate(&mut prj);
    let e = &prj.layout.enclosures[0];
    // The sheet: x 75 .. 375, y 125 .. 525, z 70 .. 73. A route along the mounting
    // plate, up beside the sheet, over its front and on to the door.
    let route = [[40.0, 300.0, 30.0], [40.0, 300.0, 100.0], [200.0, 300.0, 100.0], [200.0, 300.0, 240.0]];
    let front = route_on_side(e, Face::Plane(id, 0), &route);
    assert_eq!(front.len(), 1);
    // From 25 mm beside the sheet over it, then away from it towards the door.
    assert_eq!(front[0], vec![[-25.0, 175.0, 27.0], [125.0, 175.0, 27.0], [125.0, 175.0, 167.0]]);
    // No further from the sheet than items may stand out (up to the door).
    let far = route_on_side(e, Face::Plane(id, 0), &[[200.0, 300.0, 100.0], [200.0, 300.0, 400.0]]);
    assert!((far[0][1][2] - e.face_room(Face::Plane(id, 0))).abs() < 0.01, "{far:?}");
    // Behind the sheet only what runs between it and the mounting plate.
    let back = route_on_side(e, Face::Plane(id, 1), &[[100.0, 200.0, 40.0], [300.0, 200.0, 40.0], [300.0, 200.0, 200.0]]);
    assert_eq!(back.len(), 1);
    assert_eq!(back[0], vec![[275.0, 75.0, 30.0], [75.0, 75.0, 30.0], [75.0, 75.0, -0.5]]);
    // A route elsewhere in the cabinet is not shown at all.
    assert!(route_on_side(e, Face::Plane(id, 0), &[[40.0, 600.0, 30.0], [500.0, 600.0, 30.0]]).is_empty());
}

#[test]
fn the_grips_of_a_plane_move_it_set_its_distance_and_its_size() {
    let (mut prj, _) = cabinet();
    let id = plate(&mut prj);
    let e = &prj.layout.enclosures[0];
    let pl = plane(e, id).unwrap();
    // The sheet: x 75 .. 375, y 125 .. 525, its front at z 73 of the enclosure.
    let grips = plane_grips(e, pl);
    assert_eq!(grips.len(), 6);
    let at = |g: PlaneGrip| grips.iter().find(|x| x.0 == g).unwrap().1;
    assert_eq!(at(PlaneGrip::Move), [225.0, 325.0, 73.0]);
    assert_eq!(at(PlaneGrip::Distance), [225.0, 325.0, 133.0]);
    assert_eq!((at(PlaneGrip::X0), at(PlaneGrip::X1)), ([75.0, 325.0, 73.0], [375.0, 325.0, 73.0]));
    assert_eq!((at(PlaneGrip::Y0), at(PlaneGrip::Y1)), ([225.0, 125.0, 73.0], [225.0, 525.0, 73.0]));
    // Dragged along the mounting plate, in steps of the snap grid; not along its normal.
    let moved = drag_plane(e, pl, PlaneGrip::Move, [42.0, -18.0, 30.0]);
    assert_eq!((moved.x, moved.y, moved.w, moved.h, moved.distance), (90.0, 80.0, 300.0, 400.0, 50.0));
    // Towards the door and back to the plate, never behind it.
    assert_eq!(drag_plane(e, pl, PlaneGrip::Distance, [10.0, 10.0, 33.0]).distance, 85.0);
    assert_eq!(drag_plane(e, pl, PlaneGrip::Distance, [0.0, 0.0, -90.0]).distance, 0.0);
    // The edges: the opposite one stays, the sheet keeps a size.
    let left = drag_plane(e, pl, PlaneGrip::X0, [-30.0, 0.0, 0.0]);
    assert_eq!((left.x, left.w), (20.0, 330.0));
    let right = drag_plane(e, pl, PlaneGrip::X1, [52.0, 0.0, 0.0]);
    assert_eq!((right.x, right.w), (50.0, 350.0));
    let top = drag_plane(e, pl, PlaneGrip::Y0, [0.0, 500.0, 0.0]);
    assert_eq!((top.y, top.h), (490.0, 10.0));
    let bottom = drag_plane(e, pl, PlaneGrip::Y1, [0.0, -1000.0, 0.0]);
    assert_eq!((bottom.y, bottom.h), (100.0, 10.0));
    // A partition beside the left wall moves along that wall: with the depth and the
    // height of the cabinet, and to the right with its distance.
    let side = MountingPlane { kind: PlaneKind::Partition, base: Face::Left, x: 20.0, y: 30.0, w: 200.0, h: 700.0, distance: 280.0, thickness: 3.0, ..Default::default() };
    let moved = drag_plane(e, &side, PlaneGrip::Move, [100.0, 20.0, 15.0]);
    assert_eq!((moved.x, moved.y, moved.distance), (35.0, 50.0, 280.0));
    assert_eq!(drag_plane(e, &side, PlaneGrip::Distance, [100.0, 20.0, 15.0]).distance, 380.0);
    // The sheet stops at the walls (2 mm) and at the door of the cabinet 600 x 800 x 250.
    let moved = drag_plane(e, pl, PlaneGrip::Move, [1000.0, -1000.0, 0.0]);
    assert_eq!(sheet_box(e, &moved), ([298.0, 2.0, 70.0], [598.0, 402.0, 73.0]));
    assert_eq!(sheet_box(e, &drag_plane(e, pl, PlaneGrip::Distance, [0.0, 0.0, 1000.0])).1[2], 248.0);
    let wide = drag_plane(e, pl, PlaneGrip::X1, [1000.0, 0.0, 0.0]);
    assert_eq!((wide.x, sheet_box(e, &wide).1[0]), (50.0, 598.0));
    let high = drag_plane(e, pl, PlaneGrip::Y0, [0.0, -1000.0, 0.0]);
    assert_eq!((sheet_box(e, &high).0[1], sheet_box(e, &high).1[1]), (2.0, 525.0));
    // A sheet that is outside already is not held there.
    let out = MountingPlane { x: 700.0, ..pl.clone() };
    assert_eq!(drag_plane(e, &out, PlaneGrip::Move, [-20.0, 0.0, 0.0]).x, 680.0);
}

#[test]
fn a_click_in_the_cabinet_finds_the_face_for_a_new_plane_and_the_sheet_of_one() {
    let (mut prj, _) = cabinet();
    let id = plate(&mut prj);
    let e = &prj.layout.enclosures[0];
    // On the surfaces: the mounting plate (z 20), the left wall (x 2), the roof (y 2),
    // the bottom, the rear wall behind the plate's margin.
    assert_eq!(base_at(e, [300.0, 400.0, 20.0]), Some(Face::Plate));
    assert_eq!(base_at(e, [2.0, 400.0, 150.0]), Some(Face::Left));
    assert_eq!(base_at(e, [598.0, 400.0, 150.0]), Some(Face::Right));
    assert_eq!(base_at(e, [300.0, 2.0, 150.0]), Some(Face::Roof));
    assert_eq!(base_at(e, [300.0, 798.0, 150.0]), Some(Face::Bottom));
    assert_eq!(base_at(e, [10.0, 400.0, 2.0]), Some(Face::Rear));
    // On a device in front of the plate: parallel to the plate; outside: nothing.
    assert_eq!(base_at(e, [300.0, 400.0, 110.0]), Some(Face::Plate));
    assert_eq!(base_at(e, [900.0, 400.0, 110.0]), None);
    // The sheet of the plate: x 75 .. 375, y 125 .. 525, z 70 .. 73.
    assert_eq!(plane_at(e, [200.0, 300.0, 73.0], 2.0), Some(id));
    assert_eq!(plane_at(e, [200.0, 300.0, 80.0], 2.0), None);
    assert_eq!(plane_at(e, [400.0, 300.0, 73.0], 2.0), None);
    // A room has no faces for planes.
    let room = Enclosure { kind: crate::panel::EnclosureKind::Room, ..Default::default() };
    assert_eq!(base_at(&room, [100.0, 100.0, 100.0]), None);
}
