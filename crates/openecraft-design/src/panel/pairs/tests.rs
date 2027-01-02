use super::*;
use crate::model::Project;
use crate::panel::{align, AlignTo, Face};

fn rail(id: u64, x: f32, y: f32, w: f32, h: f32) -> PanelItem {
    PanelItem { id, kind: ItemKind::Rail, x, y, w, h, d: 7.5, ..Default::default() }
}

/// A device 40 x 90 whose clip is 5 mm below its middle and 2 mm deep.
fn device(id: u64, x: f32, y: f32) -> PanelItem {
    let rail_mount = crate::parts::RailMount { center_offset: 5.0, clip_on: 2.0 };
    PanelItem { id, kind: ItemKind::Device, tag: format!("-K{id}"), x, y, w: 40.0, h: 90.0, d: 60.0, rail_mount, ..Default::default() }
}

/// A rail across (1), one down (2) and a loose device (3).
fn plate() -> Enclosure {
    Enclosure { id: 9, items: vec![rail(1, 50.0, 100.0, 400.0, 35.0), rail(2, 500.0, 50.0, 35.0, 600.0), device(3, 200.0, 300.0)], ..Default::default() }
}

fn point(list: Vec<MountPoint>, key: &str) -> [f32; 3] {
    list.into_iter().find(|p| p.key == key).unwrap().at
}

#[test]
fn every_handle_comes_to_lie_on_every_mounting_point_it_can() {
    for (rail, vertical) in [(1, false), (2, true)] {
        for (handle, receiver, fits) in [
            (START, START, true),
            (CENTER, START, true),
            (END, START, false),
            (START, CENTER, true),
            (CENTER, CENTER, true),
            (END, CENTER, true),
            (START, END, false),
            (CENTER, END, true),
            (END, END, true),
        ] {
            let mut e = plate();
            let before = e.clone();
            let done = mount(&mut e, &[], 3, Some(rail), handle, receiver, None);
            assert_eq!(done.is_ok(), fits, "{handle} on {receiver} of {rail}: {done:?}");
            if !fits {
                assert_eq!(e, before);
                continue;
            }
            let (item, r) = (e.item(3).unwrap(), e.item(rail).unwrap());
            assert_eq!(point(handles(item, vertical, &[]), handle), point(receivers(r, &[]), receiver));
            assert!(item.seated_on(r) && item.seated_on_rail);
            assert_eq!((item.mounted_on, holds(&e, item, &[])), (rail, Some(true)));
        }
    }
}

#[test]
fn the_line_of_a_rail_gives_the_place_snapping_gives_and_keeps_no_pair() {
    let mut e = plate();
    let mut snapped = PanelItem { y: 80.0, ..device(3, 200.0, 0.0) };
    crate::panel::snap_to_rail(&e, &mut snapped);
    mount(&mut e, &[], 3, None, CENTER, LINE, None).unwrap();
    assert_eq!(e.item(3).unwrap(), &snapped);
    // A handle at a place along the line.
    mount(&mut e, &[], 3, Some(1), START, LINE, Some(120.0)).unwrap();
    assert_eq!((e.item(3).unwrap().x, holds(&e, e.item(3).unwrap(), &[])), (170.0, None));
    mount(&mut e, &[], 3, Some(2), END, LINE, Some(120.0)).unwrap();
    assert_eq!(e.item(3).unwrap().y, 50.0 + 120.0 - 90.0);
    // Beside the rail: the nearest place on it.
    e.items[2].y = 3000.0;
    mount(&mut e, &[], 3, Some(2), CENTER, LINE, None).unwrap();
    assert_eq!(e.item(3).unwrap().center().y, 650.0);
}

#[test]
fn a_pair_follows_its_rail_and_ends_when_the_device_is_moved_off_the_point() {
    let mut e = plate();
    mount(&mut e, &[], 3, Some(1), START, START, None).unwrap();
    let before = e.items.clone();
    (e.items[0].x, e.items[0].y) = (70.0, 160.0);
    carry_mounts(&mut e, &before, &[1]);
    assert_eq!((e.items[2].x, holds(&e, &e.items[2], &[])), (70.0, Some(true)));
    // Snapping where it is keeps the pair.
    let mut item = e.items[2].clone();
    crate::panel::snap_to_rail(&e, &mut item);
    assert_eq!(item, e.items[2]);
    // Moved along the rail.
    item.x += 30.0;
    crate::panel::snap_to_rail(&e, &mut item);
    assert_eq!((item.mounted_on, item.pair.is_empty()), (1, true));
    // Aligned with the other rail.
    let mut other = e.clone();
    align(&mut other, &[2, 3], AlignTo::Right);
    assert!(other.items[2].pair.is_empty());
    // The rail made longer: the device stays, and the pair says it is off its point.
    mount(&mut e, &[], 3, Some(1), END, END, None).unwrap();
    e.items[0].w += 50.0;
    assert_eq!(holds(&e, &e.items[2], &[]), Some(false));
    // Without its rail.
    crate::panel::remove_items(&mut e, &[1]);
    assert!(e.item(3).unwrap().pair.is_empty());
}

#[test]
fn a_middle_on_an_end_of_the_rail_does_not_hang_on_the_last_digit() {
    let on = |w: f32| Enclosure { id: 9, items: vec![rail(1, 3.7, 100.0, 400.0, 35.0), PanelItem { w, ..device(3, 200.0, 300.0) }], ..Default::default() };
    // The middle comes out at 3.6999998.
    let mut e = on(17.0);
    mount(&mut e, &[], 3, Some(1), CENTER, START, None).unwrap();
    assert_eq!(holds(&e, &e.items[1], &[]), Some(true));
    // The rail ends at 500, the middle of the device moved with it at 500.00003.
    let mut e = on(40.3);
    mount(&mut e, &[], 3, Some(1), CENTER, END, None).unwrap();
    let before = e.items.clone();
    e.items[0].x = 100.0;
    carry_mounts(&mut e, &before, &[1]);
    assert_eq!(holds(&e, &e.items[1], &[]), Some(true));
    let mut item = e.items[1].clone();
    crate::panel::snap_to_rail(&e, &mut item);
    assert_eq!((item.mounted_on, item.seated_on_rail, item.pair.is_empty()), (1, true, false));
    // Clearly beyond the end it is off the rail.
    item.x += 0.5;
    crate::panel::snap_to_rail(&e, &mut item);
    assert_eq!((item.mounted_on, item.pair.is_empty()), (0, true));
}

#[test]
fn items_written_directly_are_released_from_the_point_they_left() {
    let mut e = plate();
    mount(&mut e, &[], 3, Some(1), START, START, None).unwrap();
    release_moved(&mut e, &[1, 3], &[]);
    assert!(!e.items[2].pair.is_empty());
    e.items[2].x += 5.0;
    release_moved(&mut e, &[1], &[]);
    assert!(!e.items[2].pair.is_empty(), "not among the moved ones");
    release_moved(&mut e, &[3], &[]);
    assert!(e.items[2].pair.is_empty());
}

#[test]
fn a_device_of_a_macro_that_becomes_an_accessory_has_no_pair() {
    let mut prj = Project::default();
    prj.layout.enclosures.push(plate());
    mount(&mut prj.layout.enclosures[0], &[], 3, Some(1), START, START, None).unwrap();
    let m = crate::panel::macro_from_items(&prj.layout.enclosures[0], &[1, 3], "Rail").unwrap();
    crate::panel::insert_macro(&mut prj, 0, &m, Face::Plate, crate::geom::p(50.0, 400.0));
    let placed = &prj.layout.enclosures[0].items[3..];
    assert_eq!((placed.len(), placed[1].kind), (2, ItemKind::Accessory));
    assert!(placed[1].pair.is_empty());
}

#[test]
fn what_cannot_be_mounted_is_refused_and_changes_nothing() {
    let mut e = plate();
    e.items.push(PanelItem { face: Face::Door, ..rail(4, 0.0, 0.0, 100.0, 35.0) });
    e.items.push(PanelItem { face: Face::Left, ..device(5, 0.0, 0.0) });
    let before = e.clone();
    for (id, rail, handle, receiver, offset) in [
        (1, Some(2), CENTER, LINE, None),
        (3, Some(4), CENTER, LINE, None),
        (3, Some(3), CENTER, LINE, None),
        (3, Some(77), CENTER, LINE, None),
        (77, None, CENTER, LINE, None),
        (5, None, CENTER, LINE, None),
        (3, Some(1), "top", LINE, None),
        (3, Some(1), CENTER, "top", None),
        (3, Some(1), CENTER, START, Some(5.0)),
        (3, Some(1), CENTER, LINE, Some(401.0)),
        (3, Some(1), CENTER, LINE, Some(f32::NAN)),
    ] {
        assert!(mount(&mut e, &[], id, rail, handle, receiver, offset).is_err(), "{id} {rail:?} {handle} {receiver} {offset:?}");
        assert_eq!(e, before);
    }
}

#[test]
fn a_project_with_a_pair_reloads_as_it_was() {
    let mut prj = Project::default();
    prj.layout.enclosures.push(plate());
    mount(&mut prj.layout.enclosures[0], &[], 3, Some(1), CENTER, LINE, None).unwrap();
    assert!(!prj.to_json().contains("\"pair\""));
    mount(&mut prj.layout.enclosures[0], &[], 3, Some(1), START, START, None).unwrap();
    let read = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(read.layout.enclosures[0].items, prj.layout.enclosures[0].items);
    // In a macro too, and in the items inserted from it.
    let mut m = crate::panel::macro_from_items(&prj.layout.enclosures[0], &[1, 3], "Rail").unwrap();
    assert_eq!(m.items[1].pair, prj.layout.enclosures[0].items[2].pair);
    let e = Enclosure { items: m.items.clone(), ..Default::default() };
    assert_eq!(holds(&e, &e.items[1], &[]), Some(true));
    // Without its rail the device of a macro is loose.
    m = crate::panel::macro_from_items(&read.layout.enclosures[0], &[3], "Device").unwrap();
    assert!(m.items[0].pair.is_empty());
}

#[test]
fn the_points_in_reach_come_nearest_first_and_are_ones_a_device_can_be_mounted_on() {
    let e = plate();
    let item = e.item(3).unwrap().clone();
    // Near the right end of the rail across (450 / 117.5), by the right edge.
    let found = candidate_receivers(&e, &[], &item, END, [440.0, 120.5], 50.0);
    assert_eq!(found.iter().map(|c| (c.support, c.receiver.as_ref())).collect::<Vec<_>>(), [(1, END), (1, LINE)]);
    assert_eq!((found[0].at, found[0].offset, found[0].place), ([450.0, 117.5, 7.5], None, [410.0, 67.5, 5.5]));
    assert!((found[0].distance - 10f32.hypot(3.0)).abs() < 1e-3);
    assert_eq!((found[1].at, found[1].offset, found[1].distance), ([440.0, 117.5, 7.5], Some(390.0), 3.0));
    // A handle the device would hang off the rail by is not offered; on the line it stops before.
    let start = candidate_receivers(&e, &[], &item, START, [450.0, 117.5], 50.0);
    assert_eq!(start.iter().map(|c| (c.receiver.as_ref(), c.offset)).collect::<Vec<_>>(), [(LINE, Some(380.0))]);
    assert!(candidate_receivers(&e, &[], &item, START, [450.0, 117.5], 19.0).is_empty());
    // Every one is mounted as said, over the whole plate.
    let mut kinds = std::collections::BTreeSet::new();
    for (handle, x, y) in HANDLES.into_iter().flat_map(|h| (0..12).flat_map(move |x| (0..14).map(move |y| (h, x as f32 * 50.0, y as f32 * 50.0)))) {
        let all = candidate_receivers(&e, &[], &item, handle, [x, y], 120.0);
        let (points, lines): (Vec<_>, Vec<_>) = all.iter().partition(|c| c.offset.is_none());
        assert!(all.iter().take(points.len()).all(|c| c.offset.is_none()));
        assert!([points, lines].iter().all(|l| l.windows(2).all(|w| w[0].distance <= w[1].distance)));
        for c in all {
            assert!(c.distance <= 120.0 && ((c.at[0] - x).hypot(c.at[1] - y) - c.distance).abs() < 0.01, "{c:?}");
            let mut done = e.clone();
            mount(&mut done, &[], 3, Some(c.support), handle, &c.receiver, c.offset).unwrap();
            let it = done.item(3).unwrap();
            assert_eq!([it.x, it.y, it.z], c.place, "{c:?}");
            assert_eq!(point(handles(it, c.support == 2, &[]), handle), c.at, "{c:?}");
            kinds.insert((c.support, c.receiver.to_string()));
        }
    }
    assert_eq!(kinds.len(), 8, "{kinds:?}");
}

#[test]
fn no_point_is_offered_that_a_device_cannot_take() {
    let mut e = plate();
    let near = |e: &Enclosure, item: &PanelItem, handle: &str| candidate_receivers(e, &[], item, handle, [250.0, 117.5], 30.0).len();
    let item = e.item(3).unwrap().clone();
    assert_eq!(near(&e, &item, CENTER), 2);
    // A device not placed yet.
    assert_eq!(near(&e, &PanelItem { id: 0, ..item.clone() }, CENTER), 2);
    // An unknown handle, another item, another face, a face without devices on rails.
    assert_eq!(near(&e, &item, "top"), 0);
    assert_eq!(near(&e, &e.item(2).unwrap().clone(), CENTER), 0);
    assert_eq!(near(&e, &PanelItem { face: Face::Left, ..item.clone() }, CENTER), 0);
    let mut side = e.clone();
    side.items.iter_mut().for_each(|i| i.face = Face::Left);
    assert_eq!(near(&side, &PanelItem { face: Face::Left, ..item.clone() }, CENTER), 0);
    // A rail that is mounted on the device.
    e.items[0].mounted_on = 3;
    assert_eq!(near(&e, &item, CENTER), 0);
}

/// A part 60 x 40 with drill holes 5 mm from its left top corner and 10 mm from its right edge.
fn drilled(number: &str) -> Part {
    Part { number: number.into(), width: 60.0, height: 40.0, depth: 20.0, tech_data: "Mounting holes: M4: 5,5; 50,30".into(), ..Default::default() }
}

/// A mounting plate item (1), a loose rail (2), a device (3), an accessory with drill holes (4)
/// and a second device (5) on the plate face, and a plane 80 mm before it.
fn surfaces() -> Enclosure {
    let plate = PanelItem { id: 1, kind: ItemKind::MountingPlate, x: 100.0, y: 100.0, w: 300.0, h: 400.0, d: 3.0, ..Default::default() };
    let accessory = PanelItem { id: 4, kind: ItemKind::Accessory, part: "P".into(), x: 600.0, y: 600.0, w: 60.0, h: 40.0, d: 20.0, ..Default::default() };
    let plane = crate::model::panel::MountingPlane { id: 7, x: 50.0, y: 50.0, w: 500.0, h: 600.0, distance: 80.0, thickness: 3.0, ..Default::default() };
    let items = vec![plate, rail(2, 450.0, 700.0, 200.0, 35.0), device(3, 500.0, 200.0), accessory, device(5, 600.0, 200.0)];
    Enclosure { id: 9, width: 800.0, height: 1000.0, depth: 300.0, items, planes: vec![plane], ..Default::default() }
}

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < TOLERANCE)
}

#[test]
fn a_rail_goes_with_its_left_end_onto_the_corner_of_a_plate_a_face_and_a_plane() {
    let mut e = surfaces();
    mount(&mut e, &[], 2, Some(1), "left", "top_left", None).unwrap();
    let it = e.item(2).unwrap();
    assert_eq!((it.x, it.y, it.z, it.mounted_on, it.mounting_explicit), (100.0, 82.5, 3.0, 1, true));
    assert_eq!(holds(&e, it, &[]), Some(true));
    // It goes with the plate and stays on its corner; moved itself it leaves it.
    let before = e.items.clone();
    e.items[0].x += 50.0;
    carry_mounts(&mut e, &before, &[1]);
    assert_eq!((e.items[1].x, holds(&e, &e.items[1], &[])), (150.0, Some(true)));
    // The corner of the face, then of a side of the plane.
    mount(&mut e, &[], 2, Some(0), "left", "top_left", None).unwrap();
    let it = e.item(2).unwrap();
    let corner = mounting_area(&e, Face::Plate).min;
    assert_eq!((it.x, it.y, it.z, it.mounted_on), (corner.x, corner.y - 17.5, 0.0, 0));
    assert_eq!(holds(&e, it, &[]), Some(true));
    e.items[1].face = Face::Plane(7, 0);
    mount(&mut e, &[], 2, None, "left", "bottom_left", None).unwrap();
    let it = e.item(2).unwrap();
    assert_eq!((it.x, it.center().y, it.z, holds(&e, it, &[])), (0.0, 600.0, 0.0, Some(true)));
}

#[test]
fn an_accessory_goes_with_a_drill_hole_onto_a_plate_and_a_device() {
    let parts = [drilled("P")];
    let mut e = surfaces();
    for (support, receiver) in [(1, "middle"), (1, "right"), (3, "middle"), (0, "middle")] {
        mount(&mut e, &parts, 4, Some(support), "hole2", receiver, None).unwrap();
        let it = e.item(4).unwrap();
        let hole = crate::production::part_hole_places(it, &parts).unwrap().1[1];
        let to = if support == 0 { point(face_points(&e, Face::Plate), receiver) } else { point(receivers(e.item(support).unwrap(), &parts), receiver) };
        assert!(near([hole.x, hole.y, it.z], to), "{support} {receiver}");
        assert_eq!((it.mounted_on, holds(&e, it, &parts)), (support, Some(true)));
    }
    assert!(mount(&mut e, &parts, 4, Some(1), "hole3", "middle", None).is_err());
    assert!(mount(&mut e, &[], 4, Some(1), "hole1", "middle", None).is_err(), "a part without holes");
    // A hole takes a corner.
    e.items[2].part = "P".into();
    (e.items[2].w, e.items[2].h) = (60.0, 40.0);
    mount(&mut e, &parts, 4, Some(3), "top_left", "hole1", None).unwrap();
    assert_eq!((e.items[3].x, e.items[3].y, e.items[3].z), (505.0, 205.0, 60.0));
}

#[test]
fn a_drill_hole_is_found_where_it_is_drilled_however_the_item_is_turned() {
    let parts = [drilled("P")];
    let mut e = surfaces();
    for _ in 0..4 {
        mount(&mut e, &parts, 4, Some(1), "hole1", "middle", None).unwrap();
        let it = e.item(4).unwrap().clone();
        assert_eq!(holds(&e, &it, &parts), Some(true), "{:?}", it.rotation);
        assert!(crate::production::item_holes(&PanelItem { part: "P".into(), ..it.clone() }, &crate::model::Project { parts: parts.to_vec(), ..Default::default() }).iter().any(|h| near([h.pos.x, h.pos.y, 0.0], [250.0, 300.0, 0.0])), "{:?}", it.rotation);
        crate::panel::rotate_items(&mut e, &[4]);
        assert!(e.item(4).unwrap().pair.is_empty(), "a turn takes the hole off the point");
    }
}

#[test]
fn every_point_of_a_back_goes_on_every_point_of_a_surface_where_the_middle_stays_on_it() {
    let e = surfaces();
    for support in [0, 1, 3] {
        for (h, r) in (0..9).flat_map(|h| (0..9).map(move |r| (h, r))) {
            // The middle is beyond an edge when the handle is on the far side of the item.
            let fits = |h: usize, r: usize| !(r == 0 && h == 2 || r == 2 && h == 0);
            let mut done = e.clone();
            let ok = mount(&mut done, &[], 5, Some(support), SURFACE[h], SURFACE[r], None);
            assert_eq!(ok.is_ok(), fits(h % 3, r % 3) && fits(h / 3, r / 3), "{} on {} of {support}: {ok:?}", SURFACE[h], SURFACE[r]);
            if ok.is_err() {
                assert_eq!(done, e);
                continue;
            }
            let it = done.item(5).unwrap();
            assert_eq!((it.mounted_on, holds(&done, it, &[])), (support, Some(true)));
            assert!(!it.seated_on_rail);
        }
    }
}

#[test]
fn a_pair_on_a_face_stays_while_the_item_does_and_is_not_copied() {
    let mut prj = Project::default();
    prj.layout.enclosures.push(surfaces());
    let e = &mut prj.layout.enclosures[0];
    mount(e, &[], 3, Some(0), "middle", "middle", None).unwrap();
    let mut item = e.item(3).unwrap().clone();
    // A rail across its middle does not take it off the point.
    let c = item.center();
    e.items[1] = rail(2, c.x - 100.0, c.y - 17.5, 200.0, 35.0);
    crate::panel::snap_to_rail(e, &mut item);
    assert_eq!(&item, e.item(3).unwrap());
    mount(e, &[], 4, Some(0), "middle", "middle", None).unwrap();
    let clip = crate::panel::copy_items(e, &[4]);
    item.x += 5.0;
    crate::panel::snap_to_rail(e, &mut item);
    assert!(item.pair.is_empty());
    let new = crate::panel::paste_items(&mut prj, 0, &clip, Face::Plate, crate::geom::p(20.0, 20.0));
    assert!(prj.layout.enclosures[0].item(new[0]).unwrap().pair.is_empty());
    // Of the surface of an item the copy of both keeps it.
    mount(&mut prj.layout.enclosures[0], &[], 2, Some(1), "left", "top_left", None).unwrap();
    let m = crate::panel::macro_from_items(&prj.layout.enclosures[0], &[1, 2], "Plate").unwrap();
    assert_eq!(m.items[1].pair.receiver, "top_left");
    let read = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(read.layout.enclosures[0].items, prj.layout.enclosures[0].items);
}

#[test]
fn a_pair_by_a_hole_goes_with_its_support_and_ends_when_only_the_item_moves() {
    let parts = [drilled("P")];
    let mut e = surfaces();
    mount(&mut e, &parts, 4, Some(1), "hole1", "middle", None).unwrap();
    let before = e.items.clone();
    e.items[0].x += 20.0;
    carry_mounts(&mut e, &before, &[1]);
    assert_eq!(holds(&e, &e.items[3], &parts), Some(true));
    // A larger plate has its middle elsewhere: nothing moves, the pair does not hold.
    e.items[0].w += 100.0;
    assert_eq!(holds(&e, &e.items[3], &parts), Some(false));
    e.items[0].w -= 100.0;
    let before = e.items.clone();
    e.items[3].x += 5.0;
    carry_mounts(&mut e, &before, &[4]);
    assert!(e.items[3].pair.is_empty());
}

#[test]
fn what_no_surface_takes_is_refused_and_changes_nothing() {
    let mut e = surfaces();
    e.planes[0].kind = crate::model::panel::PlaneKind::Barrier;
    e.items.push(PanelItem { id: 6, kind: ItemKind::Cutout, w: 50.0, h: 50.0, ..Default::default() });
    e.items.push(PanelItem { face: Face::Plane(7, 0), ..device(8, 0.0, 0.0) });
    e.items.push(PanelItem { mounted_on: 1, mounting_explicit: true, ..e.items[0].clone() });
    e.items.last_mut().unwrap().id = 10;
    let before = e.clone();
    for (id, support, handle, receiver, offset) in [
        (6, Some(0), "middle", "middle", None),
        (8, Some(0), "middle", "middle", None),
        (8, None, "middle", "middle", None),
        (3, Some(4), "middle", LINE, None),
        (3, Some(2), "middle", CENTER, None),
        (3, Some(2), "middle", "middle", None),
        (3, Some(1), CENTER, "middle", None),
        (2, Some(3), "middle", "middle", None),
        (2, Some(1), CENTER, LINE, None),
        (3, Some(1), "middle", "middle", Some(5.0)),
        (3, Some(3), "middle", "middle", None),
        (1, Some(10), "middle", "middle", None),
        (3, Some(1), "hole0", "middle", None),
        (3, Some(1), "middle", "hole1", None),
    ] {
        assert!(mount(&mut e, &[], id, support, handle, receiver, offset).is_err(), "{id} {support:?} {handle} {receiver} {offset:?}");
        assert_eq!(e, before);
    }
}

#[test]
fn an_item_on_a_face_keeps_its_distance_and_a_device_lies_on_it() {
    let mut e = surfaces();
    e.items[1].z = 15.0;
    e.items[3].z = -8.0;
    e.items[2].z = 4.0;
    for (id, z) in [(2, 15.0), (4, -8.0), (3, 0.0)] {
        mount(&mut e, &[], id, None, "middle", "middle", None).unwrap();
        let it = e.item(id).unwrap();
        assert_eq!((it.z, holds(&e, it, &[])), (z, Some(true)));
    }
    // From a plate back onto the face.
    mount(&mut e, &[], 2, Some(1), "middle", "middle", None).unwrap();
    mount(&mut e, &[], 2, Some(0), "middle", "middle", None).unwrap();
    assert_eq!(e.item(2).unwrap().z, 0.0);
}

#[test]
fn the_points_of_surfaces_in_reach_are_ones_the_item_can_be_mounted_on() {
    let parts = [drilled("P")];
    let mut e = surfaces();
    e.items[2].part = "P".into();
    let mut kinds = std::collections::BTreeSet::new();
    for (id, handle) in [(2, "left"), (4, "hole1"), (5, "bottom_right"), (1, "top_left")] {
        let item = e.item(id).unwrap().clone();
        for (x, y) in (0..9).flat_map(|x| (0..11).map(move |y| (x as f32 * 100.0, y as f32 * 100.0))) {
            let all = candidate_receivers(&e, &parts, &item, handle, [x, y], 80.0);
            assert!(all.windows(2).all(|w| w[0].distance <= w[1].distance));
            for c in all {
                let mut done = e.clone();
                mount(&mut done, &parts, id, Some(c.support), handle, &c.receiver, c.offset).unwrap();
                let it = done.item(id).unwrap();
                assert!(near([it.x, it.y, it.z], c.place) && c.distance <= 80.0, "{c:?}");
                assert_eq!(holds(&done, it, &parts), Some(true), "{c:?}");
                kinds.insert((id, c.support));
            }
        }
    }
    // A plate takes a rail, a device does not; nothing goes onto itself.
    assert!(kinds.contains(&(2, 0)) && kinds.contains(&(2, 1)) && kinds.contains(&(4, 3)) && kinds.contains(&(5, 1)));
    assert!(!kinds.contains(&(2, 3)) && kinds.iter().all(|(id, support)| id != support));
}

#[test]
fn a_device_on_a_point_of_a_face_stays_when_the_rail_under_its_clip_moves() {
    let parts = [Part { width: 40.0, height: 90.0, ..drilled("P") }];
    for handle in ["middle", "hole1"] {
        let mut e = surfaces();
        // Its clip on the axis of the rail and at the height of its top: as a device of an older file is seated.
        e.items[2].part = "P".into();
        e.items[2].rail_mount.clip_on = 7.5;
        mount(&mut e, &parts, 3, Some(0), handle, "middle", None).unwrap();
        let at = e.items[2].rail_anchor_for(false);
        e.items[1] = rail(2, at.x - 100.0, at.y - 17.5, 200.0, 35.0);
        assert!(e.items[2].seated_on(&e.items[1]));
        let (device, before) = (e.items[2].clone(), e.items.clone());
        e.items[1].x += 30.0;
        carry_mounts(&mut e, &before, &[2]);
        assert_eq!((e.items[2].x, e.items[2].y), (device.x, device.y), "{handle}");
        assert_eq!(holds(&e, &e.items[2], &parts), Some(true));
    }
}

#[test]
fn a_device_on_a_point_of_a_face_is_not_seated_on_the_rail_under_its_clip_when_the_project_opens() {
    let mut e = surfaces();
    e.items[2].rail_mount.clip_on = 7.5;
    mount(&mut e, &[], 3, Some(0), "middle", "middle", None).unwrap();
    let at = e.items[2].rail_anchor_for(false);
    e.items[1] = rail(2, at.x - 100.0, at.y - 17.5, 200.0, 35.0);
    assert!(e.items[2].seated_on(&e.items[1]) && !e.items[2].seated_on_rail);
    let mut prj = Project::default();
    prj.layout.enclosures = vec![e.clone()].into();
    prj.refresh_rail_mounts();
    assert_eq!(prj.layout.enclosures[0].items[2], e.items[2]);
}

#[test]
fn a_profile_of_another_width_keeps_the_pair_of_its_centre_line_only() {
    for (handle, stays) in [("left", true), ("top_left", false)] {
        let mut e = surfaces();
        mount(&mut e, &[], 2, Some(1), handle, "top_left", None).unwrap();
        let mut prj = Project::default();
        prj.parts.push(Part { number: "WIDE".into(), height: 75.0, depth: 15.0, ..Default::default() });
        prj.layout.enclosures = vec![e].into();
        assert!(crate::panel::change_profile(&mut prj, 0, 2, "WIDE"));
        assert_eq!(!prj.layout.enclosures[0].item(2).unwrap().pair.is_empty(), stays, "{handle}");
    }
}

#[test]
fn a_pair_by_a_hole_ends_when_the_device_snaps_onto_a_rail_or_loses_its_support() {
    let parts = [drilled("P")];
    let mut e = surfaces();
    e.items[2].part = "P".into();
    mount(&mut e, &parts, 3, Some(1), "hole1", "middle", None).unwrap();
    let mut item = e.item(3).unwrap().clone();
    (item.x, item.y) = (500.0, 670.0);
    crate::panel::snap_to_rail(&e, &mut item);
    assert_eq!((item.mounted_on, item.pair.is_empty()), (2, true));
    // The plate goes: what was on it is loose, not on the point of the face with that name.
    mount(&mut e, &[], 2, Some(1), "left", "top_left", None).unwrap();
    crate::panel::remove_items(&mut e, &[1]);
    assert!(e.items.iter().all(|i| i.pair.is_empty() && i.mounted_on == 0));
}

#[test]
fn a_device_once_on_a_plate_is_on_the_face_when_it_leaves_a_rail() {
    let mut e = surfaces();
    mount(&mut e, &[], 3, Some(1), "middle", "middle", None).unwrap();
    let mut item = e.item(3).unwrap().clone();
    assert!(item.mounting_explicit);
    (item.x, item.y) = (500.0, 670.0);
    crate::panel::snap_to_rail(&e, &mut item);
    assert_eq!((item.mounted_on, item.z), (2, 5.5));
    (item.x, item.y) = (500.0, 300.0);
    crate::panel::snap_to_rail(&e, &mut item);
    assert_eq!((item.mounted_on, item.z, item.mounting_explicit), (0, 0.0, false));
}

#[test]
fn an_item_moved_off_the_surface_it_was_mounted_on_is_on_the_face_or_a_rail_again() {
    let start = || {
        let mut e = plate();
        e.items.push(PanelItem { id: 4, kind: ItemKind::MountingPlate, x: 100.0, y: 300.0, w: 200.0, h: 200.0, d: 3.0, ..Default::default() });
        mount(&mut e, &[], 3, Some(4), "middle", "middle", None).unwrap();
        assert_eq!((e.item(3).unwrap().mounted_on, e.item(3).unwrap().z), (4, 3.0));
        e
    };
    let from = start().item(3).unwrap().center();
    let moved = |x: f32, y: f32, from: P| {
        let mut e = start();
        let it = e.items.iter_mut().find(|i| i.id == 3).unwrap();
        (it.x, it.y) = (x, y);
        leave_support(&mut e, &[], 3, from);
        let it = e.item(3).unwrap();
        (it.mounted_on, it.z, it.mounting_explicit)
    };
    assert_eq!(moved(400.0, 400.0, from), (0, 0.0, false));
    assert_eq!(moved(200.0, 70.0, from), (1, 5.5, false), "over the rail");
    assert_eq!(moved(120.0, 320.0, from), (4, 3.0, true), "still on the plate");
    assert_eq!(moved(400.0, 400.0, crate::geom::p(400.0, 400.0)), (4, 3.0, true), "held at its side");
}
