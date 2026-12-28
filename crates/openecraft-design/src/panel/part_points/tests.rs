use super::*;
use crate::model::panel::{Enclosure, ItemKind, PanelRotation};
use crate::panel::pairs::{holds, mount};

fn part(number: &str, points: &str) -> Part {
    let mut p = Part { number: number.into(), width: 40.0, height: 90.0, depth: 60.0, ..Default::default() };
    assert!(p.mounting_data.set("Mounting points", points));
    p
}

fn item(id: u64, part: &str) -> PanelItem {
    PanelItem { id, kind: ItemKind::Accessory, part: part.into(), x: 100.0, y: 200.0, w: 40.0, h: 90.0, d: 60.0, ..Default::default() }
}

fn at(points: &[MountPoint], key: &str) -> [f32; 3] {
    points.iter().find(|p| p.key == key).unwrap_or_else(|| panic!("{key}")).at
}

#[test]
fn the_points_of_a_part_turn_with_its_item() {
    let parts = [part("P", "handle foot 10/80/5; receiver front 0/0/60 40 x 30")];
    let mut it = PanelItem { z: 7.0, ..item(1, "P") };
    assert_eq!(at(&of(&it, &parts, PointRole::Handle), "point:foot"), [110.0, 280.0, 12.0]);
    let front = of(&it, &parts, PointRole::Receiver);
    assert_eq!((front.len(), at(&front, "area:front:bottom_right")), (9, [140.0, 230.0, 67.0]));
    it.rotation = Some(PanelRotation::Deg180);
    assert_eq!(at(&of(&it, &parts, PointRole::Handle), "point:foot"), [130.0, 210.0, 12.0]);
    assert!(of(&item(1, "none"), &parts, PointRole::Handle).is_empty());
}

#[test]
fn a_part_is_mounted_by_its_handle_on_the_area_of_another() {
    let parts = [part("BASE", "receiver top 5/-20/60 30 x 20; receiver plug 20/45/50"), part("P", "handle pin 20/90/-4")];
    let mut e = Enclosure { width: 600.0, height: 800.0, depth: 300.0, items: vec![item(1, "BASE"), item(2, "P")], ..Default::default() };
    // Above the base: its middle would not be there, the maker says it fits.
    mount(&mut e, &parts, 2, Some(1), "point:pin", "area:top:bottom", None).unwrap();
    let it = e.item(2).unwrap();
    assert_eq!((it.x, it.y, it.z, it.mounted_on), (100.0, 110.0, 64.0, 1));
    assert_eq!(holds(&e, it, &parts), Some(true));
    // The pin goes into the base: the item stands 4 mm in front of it.
    assert_eq!(at(&of(it, &parts, PointRole::Handle), "point:pin"), [120.0, 200.0, 60.0]);
    mount(&mut e, &parts, 2, Some(1), "point:pin", "point:plug", None).unwrap();
    assert_eq!(e.item(2).unwrap().z, 54.0);
    assert!(mount(&mut e, &parts, 2, Some(1), "point:none", "point:plug", None).is_err());
}

#[test]
fn a_name_is_read_from_a_key() {
    assert_eq!(named("point:foot"), Some(("foot", None)));
    assert_eq!(named("area:front plate:top_left"), Some(("front plate", Some("top_left"))));
    for other in ["center", "hole1", "area:front", "area:front:nowhere", "point:"] {
        assert!(!is_key(other), "{other}");
    }
}

#[test]
fn a_point_beside_the_part_that_has_it_catches_an_item() {
    let parts = [part("BASE", "receiver top 5/-20/60 30 x 20"), part("P", "handle pin 20/90/0")];
    let e = Enclosure { width: 600.0, height: 800.0, depth: 300.0, items: vec![item(1, "BASE"), item(2, "P")], ..Default::default() };
    // 20 mm above the base, farther than the reach.
    let found = crate::panel::pairs::candidate_receivers(&e, &parts, e.item(2).unwrap(), "point:pin", [120.0, 180.0], 5.0);
    assert!(found.iter().any(|c| c.support == 1 && c.receiver == "area:top:top"), "{found:?}");
}
