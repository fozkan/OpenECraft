use super::*;
use crate::model::DeviceData;
use crate::panel::row::row;
use crate::panel::{accessory, device_preview, profile_between, EnclosureExt, Face};
use crate::parts::{DrillingPattern, PartRef};

/// A cabinet of 600 x 800 mm with a rail of 300 mm from x = 50, three devices of 40 x 80 x 60 mm to place and an accessory
/// of 20 x 30 mm.
fn project() -> Project {
    let mut prj = Project { next_id: 100, ..Default::default() };
    prj.parts.push(Part { number: "WIDE".into(), width: 40.0, height: 80.0, depth: 60.0, ..Default::default() });
    prj.parts.push(Part { number: "LAMP".into(), width: 20.0, height: 30.0, depth: 10.0, ..Default::default() });
    for n in 1..=3 {
        prj.devices.insert(format!("-K{n}"), DeviceData { parts: vec![PartRef { number: "WIDE".into(), count: 1, ..Default::default() }], ..Default::default() });
    }
    let rail = PanelItem { id: 1, kind: ItemKind::Rail, x: 50.0, y: 100.0, w: 300.0, h: 35.0, d: 7.5, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 2, name: "+CAB1".into(), width: 600.0, height: 800.0, depth: 250.0, items: vec![rail], ..Default::default() });
    prj
}

fn device(prj: &Project, at: (f32, f32), opt: PlaceOptions) -> PanelItem {
    let e = &prj.layout.enclosures[0];
    let mut items = placed(prj, e, device_preview(prj, e, "-K1", p(at.0, at.1), Face::Plate), opt);
    assert_eq!(items.len(), 1);
    items.remove(0)
}

fn lamps(prj: &Project, at: (f32, f32), opt: PlaceOptions) -> Vec<(f32, f32)> {
    placed(prj, &prj.layout.enclosures[0], accessory(prj, "LAMP", Face::Plate, p(at.0, at.1)), opt).iter().map(|i| (i.x, i.y)).collect()
}

fn profiles(prj: &Project, a: (f32, f32), b: (f32, f32), opt: PlaceOptions) -> Vec<(f32, f32, f32, f32)> {
    let it = profile_between(ItemKind::Rail, "", (35.0, 7.5), p(a.0, a.1), p(b.0, b.1));
    placed(prj, &prj.layout.enclosures[0], it, opt).iter().map(|i| (i.x, i.y, i.w, i.h)).collect()
}

/// A device that stands on the rail.
fn on_rail(prj: &Project, id: u64, x: f32, w: f32) -> PanelItem {
    let mut it = PanelItem { id, x, w, h: 80.0, d: 60.0, tag: format!("-X{id}"), ..Default::default() };
    it.seat_on(prj.layout.enclosures[0].item(1).unwrap());
    it
}

#[test]
fn without_options_an_item_stays_where_it_is() {
    let prj = project();
    let e = &prj.layout.enclosures[0];
    for at in [(60.0, 80.0), (400.0, 300.0)] {
        let it = device_preview(&prj, e, "-K1", p(at.0, at.1), Face::Plate);
        assert_eq!(placed(&prj, e, it.clone(), PlaceOptions::default()), [it]);
    }
}

#[test]
fn an_offset_counts_from_the_place_and_along_the_rail() {
    let prj = project();
    let it = device(&prj, (60.0, 80.0), PlaceOptions { offset: p(12.5, 3.0), ..Default::default() });
    assert_eq!(it.x, 72.5);
    assert!(it.seated_on(prj.layout.enclosures[0].item(1).unwrap()));
    // Off the rail it goes on the face.
    let it = device(&prj, (60.0, 80.0), PlaceOptions { offset: p(0.0, 200.0), ..Default::default() });
    assert_eq!((it.x, it.z, it.mounted_on), (60.0, 0.0, 0));
}

#[test]
fn a_device_is_held_by_any_of_its_handles() {
    let prj = project();
    let it = device_preview(&prj, &prj.layout.enclosures[0], "-K1", p(300.0, 300.0), Face::Plate);
    for (handle, at) in [("top_left", p(200.0, 200.0)), ("middle", p(180.0, 160.0)), ("bottom_right", p(160.0, 120.0))] {
        assert_eq!(corner_at(&it, &prj.parts, handle, p(200.0, 200.0)), Some(at), "{handle}");
    }
    assert_eq!(corner_at(&it, &prj.parts, "nowhere", p(0.0, 0.0)), None);
}

#[test]
fn a_device_is_centred_on_its_rail_and_between_its_neighbours() {
    let mut prj = project();
    let centred = PlaceOptions { centred: true, ..Default::default() };
    assert_eq!(device(&prj, (60.0, 80.0), centred).x, 180.0);
    let neighbour = on_rail(&prj, 3, 250.0, 40.0);
    prj.layout.enclosures[0].items.push(neighbour);
    // From 50 to 250, and from 290 to 350.
    assert_eq!(device(&prj, (60.0, 80.0), centred).x, 130.0);
    assert_eq!(device(&prj, (300.0, 80.0), centred).x, 300.0);
    // Where another one stands it stays where it was put.
    assert_eq!(device(&prj, (255.0, 80.0), centred).x, device(&prj, (255.0, 80.0), PlaceOptions::default()).x);
    // Beside the rail from edge to edge of the plate.
    let (width, _) = prj.layout.enclosures[0].face_size(Face::Plate);
    let it = device(&prj, (60.0, 400.0), centred);
    assert_eq!((it.x, it.y), ((width - 40.0) / 2.0, 400.0));
}

#[test]
fn a_row_is_centred_as_a_whole() {
    let mut prj = project();
    let tags: Vec<String> = (1..=3).map(|n| format!("-K{n}")).collect();
    let xs = |prj: &Project, to: End, x: f32| -> Vec<f32> {
        row(prj, 0, &tags, p(x, 80.0), Face::Plate, PlaceOptions { to, gap: 10.0, centred: true, ..Default::default() }).items.iter().map(|i| i.x).collect()
    };
    // 3 x 40 + 2 x 10 = 140 of 300 mm.
    assert_eq!(xs(&prj, End::Right, 300.0), [130.0, 180.0, 230.0]);
    assert_eq!(xs(&prj, End::Left, 60.0), [230.0, 180.0, 130.0]);
    // What does not fit in between goes as without the option.
    let neighbour = on_rail(&prj, 3, 170.0, 40.0);
    prj.layout.enclosures[0].items.push(neighbour);
    assert_eq!(xs(&prj, End::Right, 50.0), [50.0, 100.0, 220.0]);
    assert_eq!(xs(&prj, End::Right, 220.0), [210.0, 260.0, 310.0]);
}

#[test]
fn an_accessory_is_repeated_as_often_as_there_is_room() {
    let mut prj = project();
    let opt = PlaceOptions { count: 3, gap: 30.0, ..Default::default() };
    assert_eq!(lamps(&prj, (100.0, 400.0), opt), [(100.0, 400.0), (150.0, 400.0), (200.0, 400.0)]);
    assert_eq!(lamps(&prj, (100.0, 400.0), PlaceOptions { to: End::Top, ..opt }), [(100.0, 400.0), (100.0, 340.0), (100.0, 280.0)]);
    let (width, _) = prj.layout.enclosures[0].face_size(Face::Plate);
    assert_eq!(lamps(&prj, (width - 75.0, 400.0), opt).len(), 2);
    // 3 x 20 + 2 x 30 = 120 in the middle.
    let first = lamps(&prj, (100.0, 400.0), PlaceOptions { centred: true, ..opt })[0];
    assert_eq!(first, ((width - 120.0) / 2.0, 400.0));
    // Past a duct across the way.
    prj.layout.enclosures[0].items.push(PanelItem { id: 4, kind: ItemKind::Duct, x: 140.0, y: 300.0, w: 40.0, h: 300.0, d: 60.0, ..Default::default() });
    assert_eq!(lamps(&prj, (100.0, 400.0), opt), [(100.0, 400.0), (210.0, 400.0), (260.0, 400.0)]);
    // A device is there once.
    device(&prj, (400.0, 400.0), opt);
}

#[test]
fn rails_are_repeated_side_by_side() {
    let prj = project();
    let opt = PlaceOptions { to: End::Bottom, gap: 115.0, count: 3, ..Default::default() };
    assert_eq!(profiles(&prj, (100.0, 300.0), (400.0, 300.0), opt), [(100.0, 282.5, 300.0, 35.0), (100.0, 432.5, 300.0, 35.0), (100.0, 582.5, 300.0, 35.0)]);
}

#[test]
fn a_rail_takes_the_length_of_the_free_space_or_of_its_neighbour() {
    let mut prj = project();
    let of = |length| PlaceOptions { length, ..Default::default() };
    // Beside the rail from 50 to 350, in line with it and too long for the room there.
    assert_eq!(profiles(&prj, (100.0, 300.0), (150.0, 300.0), of(Length::Neighbour)), [(50.0, 282.5, 300.0, 35.0)]);
    prj.layout.enclosures[0].items[0].w = 200.0;
    assert_eq!(profiles(&prj, (300.0, 117.5), (350.0, 117.5), of(Length::Neighbour)), [(300.0, 100.0, 200.0, 35.0)]);
    assert_eq!(profiles(&prj, (500.0, 117.5), (550.0, 117.5), of(Length::Neighbour)), [(500.0, 100.0, 50.0, 35.0)]);
    // None runs from top to bottom.
    assert_eq!(profiles(&prj, (300.0, 300.0), (300.0, 400.0), of(Length::Neighbour)), [(282.5, 300.0, 35.0, 100.0)]);
    // Between two ducts.
    for (id, x) in [(4, 20.0), (5, 500.0)] {
        prj.layout.enclosures[0].items.push(PanelItem { id, kind: ItemKind::Duct, x, y: 0.0, w: 40.0, h: 700.0, d: 60.0, ..Default::default() });
    }
    assert_eq!(profiles(&prj, (100.0, 300.0), (150.0, 300.0), of(Length::Free)), [(60.0, 282.5, 440.0, 35.0)]);
    // As drawn in the middle between them.
    assert_eq!(profiles(&prj, (100.0, 300.0), (200.0, 300.0), PlaceOptions { centred: true, ..Default::default() }), [(230.0, 282.5, 100.0, 35.0)]);
}

#[test]
fn a_rail_takes_the_length_of_the_whole_face() {
    let mut prj = project();
    // A duct in the way does not count.
    prj.layout.enclosures[0].items.push(PanelItem { id: 4, kind: ItemKind::Duct, x: 300.0, y: 200.0, w: 40.0, h: 300.0, d: 60.0, ..Default::default() });
    let (width, height) = prj.layout.enclosures[0].face_size(Face::Plate);
    let opt = PlaceOptions { length: Length::Face, ..Default::default() };
    assert_eq!(profiles(&prj, (100.0, 300.0), (150.0, 300.0), opt), [(0.0, 282.5, width, 35.0)]);
    assert_eq!(profiles(&prj, (100.0, 300.0), (100.0, 400.0), opt), [(82.5, 0.0, 35.0, height)]);
}

#[test]
fn a_device_keeps_the_drilling_pattern_it_is_placed_with() {
    let mut prj = project();
    let md = &mut prj.parts[0].mounting_data;
    md.holes = vec![[5.0, 5.0]];
    md.patterns = vec![DrillingPattern { name: "REAR".into(), holes: vec![[10.0, 10.0], [30.0, 70.0]], ..Default::default() }];
    let preview = |prj: &Project, x: f32| device_preview(prj, &prj.layout.enclosures[0], "-K1", p(x, 300.0), Face::Plate);
    let mut it = preview(&prj, 300.0);
    assert!(!fit_pattern(&prj, &mut it, "TURNED") && it.pattern.is_empty());
    assert!(fit_pattern(&prj, &mut it, "REAR"));
    let (ids, _) = crate::part_macros::place_devices(&mut prj, 0, vec![it]);
    // Those are the holes that are drilled.
    let placed = prj.layout.enclosures[0].item(ids[0]).unwrap();
    let (_, holes) = crate::production::part_hole_places(placed, &prj.parts).unwrap();
    assert_eq!(holes, [p(310.0, 310.0), p(330.0, 370.0)]);
    // Placed again it has it still, until the part's own is chosen or it has another part.
    let mut again = preview(&prj, 400.0);
    assert_eq!(again.pattern, "REAR");
    assert!(fit_pattern(&prj, &mut again, "") && again.pattern.is_empty());
    prj.devices.get_mut("-K1").unwrap().parts[0].number = "LAMP".into();
    assert_eq!(preview(&prj, 400.0).pattern, "");
}

#[test]
fn clearances_given_by_hand_keep_repeated_items_apart_and_stay() {
    let mut prj = project();
    let clearances = OwnClearances { above: Some(25.0), ..Default::default() };
    let opt = PlaceOptions { to: End::Bottom, count: 3, clearances, ..Default::default() };
    assert_eq!(lamps(&prj, (100.0, 200.0), opt), [(100.0, 200.0), (100.0, 255.0), (100.0, 310.0)]);
    // Beside each other they need nothing.
    assert_eq!(lamps(&prj, (100.0, 200.0), PlaceOptions { to: End::Right, ..opt }), [(100.0, 200.0), (120.0, 200.0), (140.0, 200.0)]);
    // A device placed again keeps them; the options change the sides they name.
    let it = device(&prj, (400.0, 300.0), opt);
    crate::part_macros::place_devices(&mut prj, 0, vec![it]);
    let left = PlaceOptions { clearances: OwnClearances { left: Some(8.0), ..Default::default() }, ..Default::default() };
    assert_eq!(device(&prj, (400.0, 400.0), left).clearances, OwnClearances { above: Some(25.0), left: Some(8.0), ..Default::default() });
    prj.devices.get_mut("-K1").unwrap().parts[0].number = "LAMP".into();
    assert!(device(&prj, (400.0, 400.0), PlaceOptions::default()).clearances.is_empty());
}

#[test]
fn an_item_takes_the_size_of_its_part_again() {
    use crate::panel::{take_part_size, PanelRotation};
    let prj = project();
    let e = &prj.layout.enclosures[0];
    let mut it = device(&prj, (60.0, 80.0), PlaceOptions::default());
    let as_placed = it.clone();
    (it.w, it.h, it.d) = (55.0, 90.0, 70.0);
    assert!(take_part_size(&prj, e, &mut it));
    assert_eq!(it, as_placed, "in the middle of its rail again");
    it.rotation = PanelRotation::from_degrees(90);
    it.seated_on_rail = false;
    assert!(take_part_size(&prj, e, &mut it));
    assert_eq!((it.w, it.h, it.d), (80.0, 40.0, 60.0));
    it.part = "NONE".into();
    assert!(!take_part_size(&prj, e, &mut it));
}
