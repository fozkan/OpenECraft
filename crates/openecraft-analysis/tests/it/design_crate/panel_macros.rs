#![allow(unused_imports)]
use openecraft_core::panel::macros::*;
// uses of the module
use openecraft_core::panel::EnclosureExt;
use openecraft_core::panel::placement::AnchorExt;
use openecraft_core::panel::{apply_one_anchor, part_by_number, snap_to_rail, Align, Anchor, Face, ItemKind, PanelItem, DUCT_PART, DUCT_PROFILE, RAIL_PART, RAIL_PROFILE};
use openecraft_core::geom::P;
use openecraft_core::model::Project;
use openecraft_i18n::{tr, tr_const};
use std::collections::HashSet;
use openecraft_core::model::panel::{ItemGroup, PanelMacro};
use openecraft_core::geom::p;
use openecraft_core::panel::{collisions, outside};
use openecraft_core::sample::demo_project;

fn find(prj: &Project, name: &str) -> PanelMacro {
    builtin_macros(prj).into_iter().find(|m| m.name == name).unwrap()
}

#[test]
fn reusable_panel_macros_clear_external_material_owners_and_keep_exclusion() {
    let mut prj=demo_project();
    let item=&mut prj.layout.enclosures[0].items[0];item.owner_device="-X1".into();item.bom_excluded=true;
    let id=item.id;let saved=macro_from_items(&prj.layout.enclosures[0],&[id],"Reusable").unwrap();
    assert!(saved.items[0].owner_device.is_empty());assert!(saved.items[0].tag.is_empty());
    assert!(saved.items[0].bom_excluded);
}

#[test]
fn builtin_macros_are_named_and_fit() {
    let prj = demo_project();
    let all = builtin_macros(&prj);
    assert_eq!(all.len(), BUILTIN.len());
    for m in &all {
        assert!(m.is_builtin() && !m.items.is_empty(), "{}", m.name);
        for it in m.items.iter().filter(|i| !i.part.is_empty()) {
            assert!(part_by_number(&prj, &it.part).is_some(), "{}: {}", m.name, it.part);
        }
    }
}

#[test]
fn duct_frame_adapts_to_the_plate() {
    let mut prj = demo_project();
    prj.layout.enclosures[0].items.clear();
    let m = find(&prj, "Duct frame with rails");
    let ids = insert_macro(&mut prj, 0, &m, Face::Plate, p(0.0, 0.0));
    let e = &prj.layout.enclosures[0];
    assert_eq!(ids.len(), 7);
    let (pw, ph) = e.plate_size();
    let top = e.item(ids[0]).unwrap();
    assert_eq!((top.x, top.y, top.w), (0.0, 0.0, pw));
    let right = e.item(ids[3]).unwrap();
    assert_eq!((right.x + right.w, right.h), (pw, ph - 2.0 * DUCT_PROFILE.0));
    // One group named after the macro, nothing outside or colliding.
    assert_eq!(e.groups.len(), 1);
    assert!(e.items.iter().all(|i| i.group == e.groups[0].id));
    assert!(outside(e).is_empty(), "{:?}", outside(e));
    assert!(collisions(e, &prj.parts).is_empty(), "{:?}", collisions(e, &prj.parts));
}

#[test]
fn macros_on_several_faces() {
    let mut prj = demo_project();
    let m = find(&prj, "Filter fan with outlet filter");
    let ids = insert_macro(&mut prj, 0, &m, Face::Left, p(0.0, 0.0));
    let e = &prj.layout.enclosures[0];
    let faces: Vec<Face> = ids.iter().map(|id| e.item(*id).unwrap().face).collect();
    assert_eq!(faces, vec![Face::Left, Face::Right]);
    let fan = e.item(ids[0]).unwrap();
    assert_eq!(fan.y + fan.h, e.height - 150.0);
    assert!(fan.z < 0.0, "the fan grille sticks out");
    // Their cutouts are part of the NC data of the sides.
    assert_eq!(openecraft_core::production::openings(e, &prj.parts, Face::Left).len(), 1);
}

#[test]
fn relative_items_follow_the_insertion_point() {
    let mut prj = demo_project();
    let m = find(&prj, "Cable entry 5 x M25");
    let ids = insert_macro(&mut prj, 0, &m, Face::Bottom, p(100.0, 80.0));
    let e = &prj.layout.enclosures[0];
    let xs: Vec<f32> = ids.iter().map(|id| e.item(*id).unwrap().x).collect();
    assert_eq!(xs, vec![100.0, 150.0, 200.0, 250.0, 300.0]);
    assert!(ids.iter().all(|id| e.item(*id).unwrap().y == 80.0));
}

#[test]
fn macro_from_selection_and_back() {
    let mut prj = demo_project();
    let e = &prj.layout.enclosures[0];
    // The rail with K1 on it.
    let k1 = prj.layout.find_device("-K1").unwrap().1.clone();
    let rail = e.items.iter().find(|i| i.kind == ItemKind::Rail && i.rect().contains(k1.center())).unwrap();
    let ids = [rail.id, k1.id];
    let m = macro_from_items(e, &ids, "Rail with contactor").unwrap();
    assert_eq!(m.face, Face::Plate);
    assert!(m.items.iter().all(|i| i.tag.is_empty()));
    assert_eq!(m.items.iter().map(|i|i.id).collect::<Vec<_>>(),(1..=m.items.len() as u64).collect::<Vec<_>>());
    assert!(m.items.iter().filter(|i|i.mounted_on!=0).all(|i|m.items.iter().any(|p|p.id==i.mounted_on)));
    assert_eq!(m.items.iter().map(|i| i.x).fold(f32::INFINITY, f32::min), 0.0);
    // K1 is placed already: the device of the copy becomes an accessory with its part.
    let new = insert_macro(&mut prj, 0, &m, Face::Plate, p(50.0, 650.0));
    let e = &prj.layout.enclosures[0];
    let dev = new.iter().filter_map(|id| e.item(*id)).find(|i| i.part == k1.part).unwrap();
    assert_eq!(dev.kind, ItemKind::Accessory);
    // It sits on the rail of the copy.
    let rail = new.iter().filter_map(|id| e.item(*id)).find(|i| i.kind == ItemKind::Rail).unwrap();
    assert!((dev.center().y - rail.center().y).abs() < 0.01);
    assert_eq!(dev.mounted_on,rail.id);
    assert_eq!(group_members(e, dev.group).len(), 2);
}

#[test]
fn updating_a_macro_changes_every_placement_where_it_is() {
    let mut prj = demo_project();
    let e = &prj.layout.enclosures[0];
    let k1 = prj.layout.find_device("-K1").unwrap().1.clone();
    let rail = e.items.iter().find(|i| i.kind == ItemKind::Rail && i.rect().contains(k1.center())).unwrap().clone();
    let mut m = macro_from_items(e, &[rail.id, k1.id], "Rail with contactor").unwrap();
    save_macro(&mut prj, m.clone()).unwrap();
    let other = find(&prj, "Cable entry 5 x M25");
    let first = insert_macro(&mut prj, 0, &m, Face::Plate, p(50.0, 650.0));
    let second = insert_macro(&mut prj, 0, &m, Face::Door, p(20.0, 30.0));
    let glands = insert_macro(&mut prj, 0, &other, Face::Bottom, p(100.0, 80.0));
    // The second placement moved by hand; the device of the first given a tag.
    let e = &mut prj.layout.enclosures[0];
    for id in &second {
        e.items.iter_mut().find(|i| i.id == *id).unwrap().x += 15.0;
    }
    let dev = e.items.iter_mut().find(|i| first.contains(&i.id) && i.part == k1.part).unwrap();
    (dev.kind, dev.tag) = (ItemKind::Device, "-K9".into());
    let dev_id = dev.id;
    let before = prj.clone();
    // The macro gains a gland under the rail.
    m.items.push(PanelItem { kind: ItemKind::Accessory, part: "GEN.GLAND-M25".into(), x: 0.0, y: 60.0, w: 25.0, h: 25.0, ..Default::default() });
    save_macro(&mut prj, m.clone()).unwrap();
    assert_eq!(changed_with_placements(&before, &prj).iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["Rail with contactor"]);
    let done = update_placements(&mut prj, &m);
    assert_eq!(done, Updated { groups: 2, enclosures: vec!["+CAB1".into()] });
    let e = &prj.layout.enclosures[0];
    let groups: Vec<u64> = e.groups.iter().filter(|g| g.source == m.name).map(|g| g.id).collect();
    assert_eq!(groups.len(), 2);
    for g in &groups {
        assert_eq!(group_members(e, *g).len(), 3);
    }
    // Ids and the tag kept, each where it was: the corner of the moved one moved too.
    let kept = e.item(dev_id).unwrap();
    assert_eq!((kept.kind, kept.tag.as_str()), (ItemKind::Device, "-K9"));
    let corner = |ids: &[u64], e: &openecraft_core::model::panel::Enclosure| ids.iter().filter_map(|id| e.item(*id)).map(|i| (i.x, i.face)).fold((f32::INFINITY, Face::Plate), |a, b| if b.0 < a.0 { b } else { a });
    let old = &before.layout.enclosures[0];
    assert_eq!(corner(&first, e), corner(&first, old));
    assert_eq!(corner(&second, e), corner(&second, old));
    assert_eq!(corner(&second, e).1, Face::Door);
    let gland = e.items.iter().find(|i| i.group == e.item(second[0]).unwrap().group && i.part == "GEN.GLAND-M25").unwrap();
    assert_eq!((gland.face, gland.x), (Face::Door, corner(&second, old).0));
    // The other macro's placement is untouched; nothing left to update.
    assert!(glands.iter().all(|id| e.item(*id) == old.item(*id)));
    assert!(changed_with_placements(&prj, &prj).is_empty());
    assert_eq!(placements(&prj, &m.name), 2);
}

#[test]
fn a_placement_whose_items_all_changed_keeps_its_face_and_place() {
    let mut prj = demo_project();
    let item = PanelItem { kind: ItemKind::Accessory, part: "GEN.LIGHT-LED-350".into(), w: 40.0, h: 20.0, ..Default::default() };
    let mut m = PanelMacro { name: "Lamp".into(), description: String::new(), face: Face::Plate, items: vec![item] };
    save_macro(&mut prj, m.clone()).unwrap();
    let ids = insert_macro(&mut prj, 0, &m, Face::Door, p(120.0, 80.0));
    let placed = prj.layout.enclosures[0].item(ids[0]).unwrap().clone();
    // The only item of the macro gets another part: no item of the placement matches it.
    m.items[0].part = "GEN.DOC-HOLDER-A4".into();
    save_macro(&mut prj, m.clone()).unwrap();
    assert_eq!(update_placements(&mut prj, &m).groups, 1);
    let e = &prj.layout.enclosures[0];
    let new = e.items.iter().find(|i| i.group == placed.group).unwrap();
    assert_eq!((new.part.as_str(), new.face, new.x, new.y), ("GEN.DOC-HOLDER-A4", Face::Door, placed.x, placed.y));
}

#[test]
fn items_mounted_on_an_item_gone_from_the_macro_stay_where_they_are() {
    let mut prj = demo_project();
    let e = &prj.layout.enclosures[0];
    let k1 = prj.layout.find_device("-K1").unwrap().1.clone();
    let rail = e.items.iter().find(|i| i.kind == ItemKind::Rail && i.rect().contains(k1.center())).unwrap().clone();
    let mut m = macro_from_items(e, &[rail.id], "Bare rail").unwrap();
    save_macro(&mut prj, m.clone()).unwrap();
    let ids = insert_macro(&mut prj, 0, &m, Face::Plate, p(50.0, 650.0));
    let id = prj.new_id();
    let outside = PanelItem { id, kind: ItemKind::Accessory, part: "GEN.CLIP".into(), x: 60.0, y: 650.0, w: 10.0, h: 10.0, mounted_on: ids[0], seated_on_rail: true, ..Default::default() };
    prj.layout.enclosures[0].items.push(outside.clone());
    // The rail of the macro gets another part: the placed rail is gone.
    m.items[0].part = "OTHER.RAIL".into();
    save_macro(&mut prj, m.clone()).unwrap();
    update_placements(&mut prj, &m);
    let e = &prj.layout.enclosures[0];
    assert!(e.item(ids[0]).is_none());
    let it = e.item(id).unwrap();
    assert_eq!((it.mounted_on, it.seated_on_rail, it.mounting_explicit, it.x, it.y), (0, false, true, outside.x, outside.y));
}

#[test]
fn an_item_that_names_a_waiting_device_becomes_that_device() {
    let mut prj = demo_project();
    let k1 = prj.layout.find_device("-K1").unwrap().1.clone();
    let parts = prj.devices.get("-K1").unwrap().parts.clone();
    for tag in ["-K91", "-K92"] {
        prj.devices.insert(tag.into(), openecraft_core::model::DeviceData { parts: parts.clone(), ..Default::default() });
    }
    let mut m = macro_from_items(&prj.layout.enclosures[0], &[k1.id], "Contactor").unwrap();
    m.items[0].set_tag("-K92");
    let new = insert_macro(&mut prj, 0, &m, Face::Plate, p(50.0, 650.0));
    assert_eq!(prj.layout.enclosures[0].item(new[0]).unwrap().tag, "-K92");
}
