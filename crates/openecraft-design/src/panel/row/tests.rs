use super::*;
use crate::panel::placement::End;
use crate::model::DeviceData;
use crate::panel::{collisions, devices_to_place, outside};
use crate::part_macros::place_devices;
use crate::parts::{Part, PartRef};

/// A cabinet with a rail of 300 mm from x = 50 and devices of 40 x 80 x 60 mm to place.
fn project(devices: usize) -> (Project, Vec<String>) {
    let mut prj = Project { next_id: 100, ..Default::default() };
    prj.parts.push(Part { number: "WIDE".into(), width: 40.0, height: 80.0, depth: 60.0, ..Default::default() });
    let tags: Vec<String> = (1..=devices).map(|n| format!("-K{n}")).collect();
    for tag in &tags {
        prj.devices.insert(tag.clone(), DeviceData { parts: vec![PartRef { number: "WIDE".into(), count: 1, ..Default::default() }], ..Default::default() });
    }
    let rail = PanelItem { id: 1, kind: ItemKind::Rail, x: 50.0, y: 100.0, w: 300.0, h: 35.0, d: 7.5, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 2, name: "+CAB1".into(), width: 600.0, height: 800.0, depth: 250.0, items: vec![rail], ..Default::default() });
    (prj, tags)
}

/// Places the devices with the first one at `at`: the ids and what is left.
fn place(prj: &mut Project, tags: &[String], at: (f32, f32), to: End, gap: f32) -> (Vec<u64>, Vec<String>) {
    let Row { items, left } = row(prj, 0, tags, p(at.0, at.1), Face::Plate, PlaceOptions { to, gap, ..Default::default() });
    (place_devices(prj, 0, items).0, left)
}

fn xs(prj: &Project, ids: &[u64]) -> Vec<f32> {
    ids.iter().map(|id| prj.layout.enclosures[0].item(*id).unwrap().x).collect()
}

#[test]
fn a_row_on_a_rail_stands_side_by_side_and_ends_with_the_rail() {
    let (mut prj, tags) = project(8);
    // Put down over the start of the rail: it begins at the rail.
    let (ids, left) = place(&mut prj, &tags, (35.0, 80.0), End::Right, 2.5);
    assert_eq!(xs(&prj, &ids), [50.0, 92.5, 135.0, 177.5, 220.0, 262.5, 305.0]);
    assert_eq!(left, ["-K8"]);
    let e = &prj.layout.enclosures[0];
    assert!(ids.iter().all(|id| e.item(*id).unwrap().seated_on(e.item(1).unwrap())));
    assert!(collisions(e, &prj.parts).is_empty());
    assert_eq!(devices_to_place(&prj).iter().map(|d| d.tag.as_str()).collect::<Vec<_>>(), ["-K8"]);
}

#[test]
fn a_row_passes_over_what_stands_in_its_way() {
    // One stands from 140 to 180 already.
    let with_one = || {
        let (mut prj, tags) = project(4);
        let there = place(&mut prj, &tags[3..], (140.0, 80.0), End::Right, 0.0).0;
        assert_eq!(xs(&prj, &there), [140.0]);
        (prj, tags)
    };
    let (mut prj, tags) = with_one();
    // 55 + 40 + 10 = 105 reaches into it: the next one stands 10 mm behind it.
    let (ids, left) = place(&mut prj, &tags[..3], (55.0, 80.0), End::Right, 10.0);
    assert_eq!((xs(&prj, &ids), left.len()), (vec![55.0, 190.0, 240.0], 0));
    let (mut prj, tags) = with_one();
    let (ids, left) = place(&mut prj, &tags[..3], (220.0, 80.0), End::Left, 0.0);
    assert_eq!((xs(&prj, &ids), left.len()), (vec![220.0, 180.0, 100.0], 0));
    // A cable duct across the rail.
    let (mut prj, tags) = project(4);
    prj.layout.enclosures[0].items.push(PanelItem { id: 3, kind: ItemKind::Duct, x: 200.0, w: 40.0, h: 400.0, d: 60.0, ..Default::default() });
    let (ids, left) = place(&mut prj, &tags, (55.0, 80.0), End::Right, 0.0);
    assert_eq!((xs(&prj, &ids), left.len()), (vec![55.0, 95.0, 135.0, 240.0], 0));
}

#[test]
fn a_column_beside_the_rail_keeps_its_line_and_ends_with_the_plate() {
    let (mut prj, tags) = project(9);
    let (ids, left) = place(&mut prj, &tags, (400.0, 200.0), End::Bottom, 0.0);
    let e = &prj.layout.enclosures[0];
    let at: Vec<_> = ids.iter().map(|id| e.item(*id).unwrap()).map(|i| (i.x, i.y, i.z)).collect();
    assert!(at.iter().enumerate().all(|(n, q)| *q == (400.0, 200.0 + 80.0 * n as f32, 0.0)), "{at:?}");
    assert_eq!(ids.len() + left.len(), 9);
    assert!(ids.len() > 1 && outside(e).is_empty() && !left.is_empty());
}

#[test]
fn a_row_across_its_rail_has_one_device() {
    for to in [End::Top, End::Bottom] {
        let (mut prj, tags) = project(3);
        let (ids, left) = place(&mut prj, &tags, (60.0, 80.0), to, 0.0);
        assert_eq!((xs(&prj, &ids), left), (vec![60.0], vec!["-K2".to_string(), "-K3".to_string()]), "{to:?}");
    }
    // Where another one stands there already the row does not go on beside the rail.
    let (mut prj, tags) = project(3);
    place(&mut prj, &tags[2..], (60.0, 80.0), End::Right, 0.0);
    assert_eq!(place(&mut prj, &tags[..2], (60.0, 80.0), End::Bottom, 0.0), (Vec::new(), tags[..2].to_vec()));
}

#[test]
fn a_device_with_its_clip_far_off_the_middle_does_not_snap_back_over_the_first() {
    let (mut prj, tags) = project(2);
    let mut tall = Part { number: "TALL".into(), width: 40.0, height: 200.0, depth: 60.0, ..Default::default() };
    // The clip is 20 mm below its top: under the first device it is still in reach of the rail.
    tall.mounting_data.rail.center_offset = -80.0;
    prj.parts.push(tall);
    prj.devices.insert(tags[1].clone(), DeviceData { parts: vec![PartRef { number: "TALL".into(), count: 1, ..Default::default() }], ..Default::default() });
    let (ids, left) = place(&mut prj, &tags, (60.0, 80.0), End::Bottom, 0.0);
    assert_eq!((xs(&prj, &ids), left), (vec![60.0], vec!["-K2".to_string()]));
}

#[test]
fn a_device_placed_before_moves_into_the_row() {
    let (mut prj, tags) = project(2);
    let first = place(&mut prj, &tags[1..], (300.0, 400.0), End::Right, 0.0).0;
    let (ids, _) = place(&mut prj, &tags, (60.0, 80.0), End::Right, 0.0);
    assert_eq!(xs(&prj, &ids), [60.0, 100.0]);
    let e = &prj.layout.enclosures[0];
    assert!(e.item(first[0]).is_none());
    assert_eq!(e.items.iter().filter(|i| i.tag == "-K2").count(), 1);
    // Placed again with another gap they are not in their own way.
    let (ids, left) = place(&mut prj, &tags, (60.0, 80.0), End::Right, 5.0);
    assert_eq!((xs(&prj, &ids), left.len()), (vec![60.0, 105.0], 0));
}

#[test]
fn a_device_placed_before_that_finds_no_room_is_in_the_way_of_the_others() {
    let (mut prj, tags) = project(3);
    let there = place(&mut prj, &tags[2..], (290.0, 80.0), End::Right, 0.0).0;
    let (ids, left) = place(&mut prj, &tags, (250.0, 80.0), End::Right, 0.0);
    assert_eq!((xs(&prj, &ids), left), (vec![250.0], vec!["-K2".to_string(), "-K3".to_string()]));
    assert_eq!(xs(&prj, &there), [290.0]);
}

#[test]
fn a_row_keeps_the_clearances_of_its_devices() {
    use crate::panel::OwnClearances;
    let laid = |prj: &Project, tags: &[String], x: f32, opt: PlaceOptions| row(prj, 0, tags, p(x, 80.0), Face::Plate, opt).items;
    let at = |items: Vec<PanelItem>| items.iter().map(|i| i.x).collect::<Vec<_>>();
    let (mut prj, tags) = project(3);
    // By hand: the larger one of the two beside each other, or the gap where that is more.
    let clearances = OwnClearances { left: Some(5.0), right: Some(15.0), ..Default::default() };
    let opt = PlaceOptions { gap: 10.0, clearances, ..Default::default() };
    let items = laid(&prj, &tags, 60.0, opt);
    assert!(items.iter().all(|i| i.clearances == clearances));
    assert_eq!(at(items), [60.0, 115.0, 170.0]);
    assert_eq!(at(laid(&prj, &tags, 300.0, PlaceOptions { to: End::Left, ..opt })), [300.0, 245.0, 190.0]);
    // In the middle of the rail from 50 to 350 the row is 150 mm long.
    assert_eq!(at(laid(&prj, &tags, 60.0, PlaceOptions { centred: true, ..opt })), [125.0, 180.0, 235.0]);
    // That of the part, until one is given by hand.
    prj.parts[0].tech_data = "Clearance right: 20 mm".into();
    assert_eq!(at(laid(&prj, &tags, 60.0, PlaceOptions::default())), [60.0, 120.0, 180.0]);
    let none = PlaceOptions { clearances: OwnClearances { right: Some(0.0), ..Default::default() }, ..Default::default() };
    assert_eq!(at(laid(&prj, &tags, 60.0, none)), [60.0, 100.0, 140.0]);
}
