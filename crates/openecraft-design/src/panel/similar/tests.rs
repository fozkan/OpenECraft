use super::*;
use crate::panel::EnclosureKind;
use crate::parts::Part;

fn item(id: u64, part: &str, x: f32, y: f32) -> PanelItem {
    PanelItem { id, kind: ItemKind::Accessory, part: part.into(), x, y, w: 60.0, h: 80.0, d: 70.0, ..Default::default() }
}

fn cabinet(id: u64, width: f32, items: Vec<PanelItem>) -> Enclosure {
    Enclosure { id, name: format!("+C{id}"), width, height: 800.0, depth: 300.0, items, ..Default::default() }
}

fn project(enclosures: Vec<Enclosure>) -> Project {
    let mut prj = Project { next_id: 1000, ..Default::default() };
    prj.layout.enclosures = enclosures.into();
    let part = |number: &str, description: &str| Part { number: number.into(), description: description.into(), ..Default::default() };
    prj.parts = vec![part("T-1", "Transformer 230 V, 100 VA"), part("T-2", "Transformer 230 V, 160 VA"), part("X-9", "Socket")];
    prj
}

fn order(prj: &Project, ei: usize) -> Vec<(usize, u8)> {
    rank(prj, ei).unwrap().iter().map(|s| (s.enclosure, s.percent)).collect()
}

#[test]
fn the_cabinet_with_the_same_items_comes_first() {
    let items = |k: u64| vec![item(k + 1, "T-1", 100.0, 100.0), item(k + 2, "X-9", 300.0, 400.0)];
    let mut far = items(50);
    far[1].x = 20.0;
    let room = Enclosure { kind: EnclosureKind::Room, ..cabinet(6, 600.0, items(60)) };
    let prj = project(vec![cabinet(1, 600.0, items(10)), cabinet(2, 600.0, Vec::new()), cabinet(3, 600.0, items(30)), cabinet(4, 600.0, items(40)[..1].to_vec()), cabinet(5, 600.0, far), room]);
    // Neither itself nor a room; of the empty one only the size is the same.
    assert_eq!(order(&prj, 0), [(2, 100), (4, 87), (3, 62), (1, 25)]);
    let first = rank(&prj, 0).unwrap()[0];
    assert_eq!((first.pairs, first.items), (2, 2));
    assert!(rank(&prj, 5).is_err() && rank(&prj, 9).is_err());
}

#[test]
fn equally_similar_cabinets_are_in_the_order_of_the_layout() {
    let items = |k: u64| (0..7).map(|n| item(k + n, ["T-1", "T-2", "X-9"][n as usize % 3], 70.0 * n as f32, 31.0 * n as f32)).collect::<Vec<_>>();
    let turned = |k: u64| items(k).into_iter().rev().collect::<Vec<_>>();
    let prj = project(vec![cabinet(1, 600.0, items(10)), cabinet(4, 600.0, turned(40)), cabinet(2, 600.0, items(20)), cabinet(3, 600.0, turned(30))]);
    assert_eq!(order(&prj, 0), [(1, 100), (2, 100), (3, 100)]);
}

#[test]
fn empty_cabinets_are_compared_by_their_size_and_ten_are_listed() {
    let prj = project((0..14).map(|k| cabinet(k + 1, 600.0 + 100.0 * k as f32, Vec::new())).collect());
    let list = order(&prj, 0);
    assert_eq!(list.iter().map(|s| s.0).collect::<Vec<_>>(), (1..=LISTED).collect::<Vec<_>>());
    assert!(list[0].1 < 100);
}

#[test]
fn a_part_with_a_similar_description_is_more_alike_than_another_one() {
    let with = |k: u64, part: &str| cabinet(k, 600.0, vec![item(10 * k, part, 100.0, 100.0)]);
    let prj = project(vec![with(1, "T-1"), with(2, "X-9"), with(3, "T-2")]);
    let list = order(&prj, 0);
    assert!(list[0].0 == 2 && list[1].0 == 1 && list[0].1 > list[1].1 && list[0].1 < 100, "{list:?}");
}

#[test]
fn items_on_mounting_planes_are_compared_by_the_name_of_the_plane() {
    let plane = |id: u64, name: &str| MountingPlane { id, name: name.into(), w: 300.0, h: 300.0, distance: 50.0, thickness: 2.0, ..Default::default() };
    let on = |id: u64, plane: u64| vec![PanelItem { face: Face::Plane(plane, 0), ..item(id, "T-1", 100.0, 100.0) }];
    let (mut a, mut b) = (cabinet(1, 600.0, on(11, 12)), cabinet(2, 600.0, on(21, 22)));
    a.planes = vec![plane(12, "Relays"), plane(13, "Fuses")];
    b.planes = vec![plane(23, "Fuses"), plane(22, "Relays")];
    let mut prj = project(vec![a, b]);
    assert_eq!(rank(&prj, 0).unwrap()[0].pairs, 1);
    prj.layout.enclosures[1].items[0].face = Face::Plane(23, 0);
    assert_eq!(rank(&prj, 0).unwrap()[0].pairs, 0);
}

#[test]
fn what_the_template_has_is_added_and_what_the_cabinet_states_stays() {
    let mut mine = cabinet(1, 800.0, vec![item(11, "T-1", 150.0, 100.0), item(12, "T-1", 150.0, 500.0), item(13, "X-9", 600.0, 640.0)]);
    mine.items[1].fastening = Fastening::Through;
    mine.planes.push(MountingPlane { id: 19, name: "Kept".into(), w: 50.0, h: 50.0, thickness: 2.0, ..Default::default() });
    let mut template = cabinet(2, 600.0, vec![item(21, "T-1", 100.0, 100.0), item(22, "T-1", 100.0, 500.0)]);
    for it in &mut template.items {
        it.fastening = Fastening::Tapped;
    }
    template.mounting_size = Some([500.0, 700.0]);
    let sheet = |id, name: &str| MountingPlane { id, name: name.into(), x: 20.0, y: 30.0, w: 300.0, h: 200.0, distance: 60.0, thickness: 2.0, part: "SHEET".into(), ..Default::default() };
    template.planes = vec![sheet(28, "Kept"), sheet(29, "Upper")];
    let mut prj = project(vec![mine, template]);
    let before = prj.clone();
    let done = take_over(&mut prj, 0, 1).unwrap();
    let e = &prj.layout.enclosures[0];
    // 200 wider, as the cabinet is; not the sheet of that part any more.
    assert_eq!(e.mounting_size, Some([700.0, 700.0]));
    let upper = &e.planes[1];
    assert!(done.plate && done.planes == [upper.id] && upper.id >= 1000 && upper.name == "Upper", "{done:?}");
    assert!((upper.x, upper.y, upper.w, upper.h, upper.distance) == (20.0, 30.0, 500.0, 200.0, 60.0) && upper.part.is_empty(), "{upper:?}");
    assert_eq!(e.planes[0], before.layout.enclosures[0].planes[0]);
    assert_eq!((done.items.as_slice(), e.items[0].fastening, e.items[1].fastening), (&[11][..], Fastening::Tapped, Fastening::Through));
    // Item 13 is below the smaller plate, the sheet needs a part, and item 13 has no counterpart.
    assert_eq!(done.open.iter().map(|o| o.items.clone()).collect::<Vec<_>>(), [vec![13], vec![], vec![13]], "{:?}", done.open);
    let places = |e: &Enclosure| e.items.iter().map(|i| (i.id, i.x, i.y)).collect::<Vec<_>>();
    assert_eq!(places(e), places(&before.layout.enclosures[0]), "no item is added or moved");
    assert_eq!(prj.layout.enclosures[1], before.layout.enclosures[1]);
    // Once more there is nothing left to take over.
    let once = prj.clone();
    assert!(take_over(&mut prj, 0, 1).unwrap().is_empty());
    assert_eq!(prj, once);
}

#[test]
fn planes_keep_their_distance_to_what_holds_them() {
    let mut template = cabinet(2, 600.0, Vec::new());
    for (id, name, kind) in [(28, "Partition", PlaneKind::Partition), (29, "Frame", PlaneKind::SwingFrame)] {
        let pl = planes::default_plane(&template, kind, Face::Left);
        template.planes.push(MountingPlane { id, name: name.into(), ..pl });
    }
    assert_eq!(separation::compartments(&template).count, 2);
    let larger = Enclosure { height: 1000.0, depth: 400.0, mounting_origin: Some([40.0, 60.0, 30.0]), ..cabinet(1, 800.0, Vec::new()) };
    let mut named = larger.clone();
    named.planes.push(MountingPlane { id: 39, name: "Frame".into(), w: 50.0, h: 50.0, thickness: 2.0, ..Default::default() });
    let mut prj = project(vec![larger, template, cabinet(3, 200.0, Vec::new()), named]);
    let done = take_over(&mut prj, 0, 1).unwrap();
    let (e, t) = (&prj.layout.enclosures[0], &prj.layout.enclosures[1]);
    assert!(done.planes.len() == 2 && done.open.is_empty(), "{done:?}");
    // The partition still divides the cabinet, the frame is as far behind the door.
    assert_eq!(separation::compartments(e).count, 2);
    let to_door = |e: &Enclosure| e.depth - planes::sheet_box(e, &e.planes[1]).1[2];
    assert!((to_door(e) - to_door(t)).abs() < 0.01);
    // The partition is almost 300 mm from the left: outside a cabinet 200 mm wide.
    let done = take_over(&mut prj, 2, 1).unwrap();
    assert!(done.planes.len() == 1 && done.open.len() == 1 && done.open[0].reason.contains("Partition"), "{done:?}");
    // Another plane has the name of the frame already.
    let done = take_over(&mut prj, 3, 1).unwrap();
    assert!(done.planes.len() == 1 && done.open.len() == 1 && done.open[0].reason.contains("Frame"), "{done:?}");
}

#[test]
fn a_mounting_plate_that_does_not_fit_is_left_out() {
    let mut template = cabinet(2, 600.0, Vec::new());
    (template.mounting_origin, template.mounting_size) = (Some([250.0, 350.0, 20.0]), Some([100.0, 100.0]));
    let mut prj = project(vec![cabinet(1, 450.0, Vec::new()), template]);
    let before = prj.clone();
    let done = take_over(&mut prj, 0, 1).unwrap();
    assert!(done.is_empty() && done.open.len() == 1, "{done:?}");
    assert_eq!(prj, before);
}

#[test]
fn the_data_of_the_own_part_and_a_preferred_duct_stay() {
    let duct = |id: u64, y: f32| PanelItem { id, kind: ItemKind::Duct, y, w: 400.0, h: 40.0, d: 60.0, ..Default::default() };
    let mine = vec![item(11, "X-9", 100.0, 500.0), duct(12, 20.0), PanelItem { preferred: true, ..duct(13, 300.0) }];
    let mut theirs = vec![PanelItem { fastening: Fastening::Tapped, class: "signal".into(), pattern: "Rear".into(), ..item(21, "T-1", 100.0, 500.0) }, duct(22, 20.0), duct(23, 300.0)];
    theirs[1].closed = true;
    theirs[2].closed = true;
    let mut prj = project(vec![cabinet(1, 600.0, mine), cabinet(2, 600.0, theirs)]);
    prj.parts[2].tech_data = "Collision class: power".into();
    let done = take_over(&mut prj, 0, 1).unwrap();
    assert_eq!((done.items.as_slice(), done.open.len()), (&[11, 12][..], 0));
    let e = &prj.layout.enclosures[0];
    assert_eq!((e.items[0].fastening, e.items[0].class.as_str(), e.items[0].pattern.as_str()), (Fastening::Tapped, "", ""));
    assert!(e.items[1].closed && !e.items[2].closed && e.items[2].preferred);
}

#[test]
fn only_another_cabinet_is_a_template() {
    let mut prj = project(vec![cabinet(1, 600.0, Vec::new()), Enclosure { kind: EnclosureKind::Room, ..cabinet(2, 600.0, Vec::new()) }]);
    let before = prj.clone();
    for (to, from) in [(0, 0), (0, 1), (1, 0), (0, 7), (7, 0)] {
        assert!(take_over(&mut prj, to, from).is_err(), "{to} {from}");
    }
    assert_eq!(prj, before);
}

#[test]
fn many_large_cabinets_are_compared_in_time() {
    let items = |k: u64| (0..200).map(|n| item(1000 * k + n, &format!("P-{}", (n + k) % 40), 25.0 * (n % 20) as f32, 70.0 * (n / 20) as f32)).collect();
    let mut prj = project((1..=150).map(|k| cabinet(k, 600.0, items(k))).collect());
    prj.parts = (0..40).map(|n| Part { number: format!("P-{n}"), description: format!("Relay {n} V, {} contacts", n % 4), ..Default::default() }).collect();
    let start = std::time::Instant::now();
    assert_eq!(rank(&prj, 0).unwrap().len(), LISTED);
    let took = start.elapsed();
    assert!(took < openecraft_base::timing::limit(std::time::Duration::from_secs(10)), "{took:?}");
}
