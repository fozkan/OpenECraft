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
            let done = mount(&mut e, 3, Some(rail), handle, receiver, None);
            assert_eq!(done.is_ok(), fits, "{handle} on {receiver} of {rail}: {done:?}");
            if !fits {
                assert_eq!(e, before);
                continue;
            }
            let (item, r) = (e.item(3).unwrap(), e.item(rail).unwrap());
            assert_eq!(point(handles(item, vertical), handle), point(receivers(r), receiver));
            assert!(item.seated_on(r) && item.seated_on_rail);
            assert_eq!((item.mounted_on, holds(&e, item)), (rail, Some(true)));
        }
    }
}

#[test]
fn the_line_of_a_rail_gives_the_place_snapping_gives_and_keeps_no_pair() {
    let mut e = plate();
    let mut snapped = PanelItem { y: 80.0, ..device(3, 200.0, 0.0) };
    crate::panel::snap_to_rail(&e, &mut snapped);
    mount(&mut e, 3, None, CENTER, LINE, None).unwrap();
    assert_eq!(e.item(3).unwrap(), &snapped);
    // A handle at a place along the line.
    mount(&mut e, 3, Some(1), START, LINE, Some(120.0)).unwrap();
    assert_eq!((e.item(3).unwrap().x, holds(&e, e.item(3).unwrap())), (170.0, None));
    mount(&mut e, 3, Some(2), END, LINE, Some(120.0)).unwrap();
    assert_eq!(e.item(3).unwrap().y, 50.0 + 120.0 - 90.0);
    // Beside the rail: the nearest place on it.
    e.items[2].y = 3000.0;
    mount(&mut e, 3, Some(2), CENTER, LINE, None).unwrap();
    assert_eq!(e.item(3).unwrap().center().y, 650.0);
}

#[test]
fn a_pair_follows_its_rail_and_ends_when_the_device_is_moved_off_the_point() {
    let mut e = plate();
    mount(&mut e, 3, Some(1), START, START, None).unwrap();
    let before = e.items.clone();
    (e.items[0].x, e.items[0].y) = (70.0, 160.0);
    carry_mounts(&mut e, &before, &[1]);
    assert_eq!((e.items[2].x, holds(&e, &e.items[2])), (70.0, Some(true)));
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
    mount(&mut e, 3, Some(1), END, END, None).unwrap();
    e.items[0].w += 50.0;
    assert_eq!(holds(&e, &e.items[2]), Some(false));
    // Without its rail.
    crate::panel::remove_items(&mut e, &[1]);
    assert!(e.item(3).unwrap().pair.is_empty());
}

#[test]
fn a_middle_on_an_end_of_the_rail_does_not_hang_on_the_last_digit() {
    let on = |w: f32| Enclosure { id: 9, items: vec![rail(1, 3.7, 100.0, 400.0, 35.0), PanelItem { w, ..device(3, 200.0, 300.0) }], ..Default::default() };
    // The middle comes out at 3.6999998.
    let mut e = on(17.0);
    mount(&mut e, 3, Some(1), CENTER, START, None).unwrap();
    assert_eq!(holds(&e, &e.items[1]), Some(true));
    // The rail ends at 500, the middle of the device moved with it at 500.00003.
    let mut e = on(40.3);
    mount(&mut e, 3, Some(1), CENTER, END, None).unwrap();
    let before = e.items.clone();
    e.items[0].x = 100.0;
    carry_mounts(&mut e, &before, &[1]);
    assert_eq!(holds(&e, &e.items[1]), Some(true));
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
    mount(&mut e, 3, Some(1), START, START, None).unwrap();
    release_moved(&mut e, &[1, 3]);
    assert!(!e.items[2].pair.is_empty());
    e.items[2].x += 5.0;
    release_moved(&mut e, &[1]);
    assert!(!e.items[2].pair.is_empty(), "not among the moved ones");
    release_moved(&mut e, &[3]);
    assert!(e.items[2].pair.is_empty());
}

#[test]
fn a_device_of_a_macro_that_becomes_an_accessory_has_no_pair() {
    let mut prj = Project::default();
    prj.layout.enclosures.push(plate());
    mount(&mut prj.layout.enclosures[0], 3, Some(1), START, START, None).unwrap();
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
        assert!(mount(&mut e, id, rail, handle, receiver, offset).is_err(), "{id} {rail:?} {handle} {receiver} {offset:?}");
        assert_eq!(e, before);
    }
}

#[test]
fn a_project_with_a_pair_reloads_as_it_was_and_only_it_needs_the_newest_format() {
    use crate::model::NEWEST_FORMAT;
    let mut prj = Project::default();
    prj.layout.enclosures.push(plate());
    mount(&mut prj.layout.enclosures[0], 3, Some(1), CENTER, LINE, None).unwrap();
    assert!(prj.file_format() < NEWEST_FORMAT);
    assert!(!prj.to_json().contains("\"pair\""));
    mount(&mut prj.layout.enclosures[0], 3, Some(1), START, START, None).unwrap();
    assert_eq!(prj.file_format(), NEWEST_FORMAT);
    let read = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(read.layout.enclosures[0].items, prj.layout.enclosures[0].items);
    // In a macro too, and in the items inserted from it.
    let mut m = crate::panel::macro_from_items(&prj.layout.enclosures[0], &[1, 3], "Rail").unwrap();
    assert_eq!(m.items[1].pair, prj.layout.enclosures[0].items[2].pair);
    let e = Enclosure { items: m.items.clone(), ..Default::default() };
    assert_eq!(holds(&e, &e.items[1]), Some(true));
    prj.layout.enclosures.clear();
    prj.layout.macros.push(m.clone());
    assert_eq!(prj.file_format(), NEWEST_FORMAT);
    // Without its rail the device of a macro is loose.
    m = crate::panel::macro_from_items(&read.layout.enclosures[0], &[3], "Device").unwrap();
    assert!(m.items[0].pair.is_empty());
}

#[test]
fn the_points_in_reach_come_nearest_first_and_are_ones_a_device_can_be_mounted_on() {
    let e = plate();
    let item = e.item(3).unwrap().clone();
    // Near the right end of the rail across (450 / 117.5), by the right edge.
    let found = candidate_receivers(&e, &item, END, [440.0, 120.5], 50.0);
    assert_eq!(found.iter().map(|c| (c.rail, c.receiver)).collect::<Vec<_>>(), [(1, END), (1, LINE)]);
    assert_eq!((found[0].at, found[0].offset, found[0].place), ([450.0, 117.5, 7.5], None, [410.0, 67.5, 5.5]));
    assert!((found[0].distance - 10f32.hypot(3.0)).abs() < 1e-3);
    assert_eq!((found[1].at, found[1].offset, found[1].distance), ([440.0, 117.5, 7.5], Some(390.0), 3.0));
    // A handle the device would hang off the rail by is not offered; on the line it stops before.
    let start = candidate_receivers(&e, &item, START, [450.0, 117.5], 50.0);
    assert_eq!(start.iter().map(|c| (c.receiver, c.offset)).collect::<Vec<_>>(), [(LINE, Some(380.0))]);
    assert!(candidate_receivers(&e, &item, START, [450.0, 117.5], 19.0).is_empty());
    // Every one is mounted as said, over the whole plate.
    let mut kinds = std::collections::BTreeSet::new();
    for (handle, x, y) in HANDLES.into_iter().flat_map(|h| (0..12).flat_map(move |x| (0..14).map(move |y| (h, x as f32 * 50.0, y as f32 * 50.0)))) {
        let all = candidate_receivers(&e, &item, handle, [x, y], 120.0);
        let (points, lines): (Vec<_>, Vec<_>) = all.iter().partition(|c| c.offset.is_none());
        assert!(all.iter().take(points.len()).all(|c| c.offset.is_none()));
        assert!([points, lines].iter().all(|l| l.windows(2).all(|w| w[0].distance <= w[1].distance)));
        for c in all {
            assert!(c.distance <= 120.0 && ((c.at[0] - x).hypot(c.at[1] - y) - c.distance).abs() < 0.01, "{c:?}");
            let mut done = e.clone();
            mount(&mut done, 3, Some(c.rail), handle, c.receiver, c.offset).unwrap();
            let it = done.item(3).unwrap();
            assert_eq!([it.x, it.y, it.z], c.place, "{c:?}");
            assert_eq!(point(handles(it, c.rail == 2), handle), c.at, "{c:?}");
            kinds.insert((c.rail, c.receiver));
        }
    }
    assert_eq!(kinds.len(), 8, "{kinds:?}");
}

#[test]
fn no_point_is_offered_that_a_device_cannot_take() {
    let mut e = plate();
    let near = |e: &Enclosure, item: &PanelItem, handle: &str| candidate_receivers(e, item, handle, [250.0, 117.5], 30.0).len();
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
