use crate::panel::EnclosureExt;
use super::*;
use crate::sample::demo_project;

#[test]
fn the_scene_has_walls_door_plate_and_items() {
    let prj = demo_project();
    let s = scene(&prj);
    assert_eq!(s.len(), prj.layout.enclosures.len());
    let e = &prj.layout.enclosures[0];
    let solids = &s[0].solids;
    let parts = panel::components(e).iter().filter(|c| !c.boxes.is_empty()).count();
    assert_eq!(parts, 7, "door, five walls, mounting plate");
    assert_eq!(solids.len(), parts + e.items.iter().filter(|i| i.kind != ItemKind::Cutout).count());
    assert!(solids.iter().any(|x| x.transparent && x.name.ends_with("door")));
    assert!(solids.iter().any(|x| x.name == "-K1"));
    // Everything lies inside the enclosure (the door in front of it), but the cable
    // gland in the bottom, standing out of it.
    let standing = standing_out(e);
    assert!(standing > 20.0, "{standing}");
    // The fronts of the door devices stand out of the door as far as their parts say.
    let front = |name: &str| {
        e.items.iter().filter(|i| i.face == crate::panel::Face::Door && i.tag == name).filter_map(|i| crate::panel::part_by_number(&prj, &i.part)).filter_map(|p| crate::panel::tech_number(&p, "Outside")).fold(0.0, f32::max)
    };
    for x in solids {
        let m = if x.name == "Accessory" { standing } else { 0.0 } + 0.01;
        let out = front(&x.name);
        for v in x.triangles.iter().flatten() {
            assert!(v[0] >= -m && v[0] <= e.width + m && v[1] >= -m && v[1] <= e.height + m, "{} {v:?}", x.name);
            assert!(v[2] >= -m && v[2] <= e.depth + crate::panel::WALL + out + m, "{} {v:?}", x.name);
        }
    }
}

#[test]
fn floor_standing_system_with_frame_and_plinth() {
    let mut prj = demo_project();
    panel::apply_system(&mut prj.layout.enclosures[0], "baying", Some((800.0, 2000.0, 600.0)));
    let s = scene(&prj);
    let solids = &s[0].solids;
    let plinth = solids.iter().find(|x| x.name.contains("plinth")).unwrap();
    // y up: the plinth is below the enclosure.
    assert!(plinth.triangles.iter().flatten().all(|v| v[1] <= 0.01 && v[1] >= -100.01));
    assert!(solids.iter().any(|x| x.name.contains("GEN.TS-800X2000X600")));
    assert!(solids.iter().any(|x| x.name.contains("GEN.TS-SP-2000X600")));
}

#[test]
fn bayed_enclosures_touch_and_stand_on_the_floor() {
    let mut prj = demo_project();
    panel::apply_system(&mut prj.layout.enclosures[0], "baying", Some((800.0, 2000.0, 600.0)));
    let mut e = panel::new_enclosure(&mut prj, "", "+CAB2");
    e.build.plinth = 0.0;
    prj.layout.enclosures.push(e);
    let mut lone = panel::new_enclosure(&mut prj, "", "+CAB3");
    lone.build.plinth = 0.0;
    prj.layout.enclosures.push(lone);
    panel::bay_right_of(&mut prj, 1, 0);
    let s = scene(&prj);
    assert_eq!(s[1].offset, [800.0, 0.0, 0.0]);
    assert_eq!(s[0].offset[1], 100.0, "lifted by its plinth");
    assert_eq!(s[2].offset[0], 800.0 + 600.0 + panel::LINEUP_GAP);
}

/// How far the cable glands in the bottom of an enclosure stand out of it.
fn standing_out(e: &crate::panel::Enclosure) -> f32 {
    e.items.iter().filter(|i| i.kind == ItemKind::Accessory && i.face == crate::panel::Face::Bottom).map(|i| (-i.z - e.wall()).max(0.0)).fold(0.0, f32::max)
}

#[test]
fn a_makers_enclosure_is_exported_with_its_model() {
    use crate::parts::vec3::box_triangles;
    // A maker's enclosure part with a model of its body (left wall) and door leaf.
    let mut prj = Project::default();
    let mut part = crate::parts::Part { number: "RIT.1360000".into(), width: 600.0, height: 600.0, depth: 350.0, ..Default::default() };
    let mut mesh = crate::parts::Mesh3d::default();
    for tri in [box_triangles([0.0, 0.0, 0.0], [1.5, 600.0, 345.0]), box_triangles([25.0, 12.5, 17.5], [575.0, 587.5, 20.0]), box_triangles([2.0, 2.0, 334.0], [598.0, 598.0, 350.0])].concat() {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend(tri);
        mesh.triangles.push([base, base + 1, base + 2]);
    }
    part.model_3d = Some(mesh.into());
    prj.parts.push(part);
    let e = crate::panel::new_enclosure(&mut prj, "RIT.1360000", "+A1");
    prj.layout.enclosures.push(e);
    let solids = enclosure_solids(&prj, &prj.layout.enclosures[0]);
    let names: Vec<(&str, bool, usize)> = solids.iter().map(|s| (s.name.as_str(), s.transparent, s.triangles.len())).collect();
    assert_eq!(names, [("+A1 enclosure RIT.1360000", false, 22), ("+A1 door", true, 14)]);
}

#[test]
fn a_view_shows_the_door_crossings_and_an_exchange_file_does_not() {
    let mut prj = crate::sample::demo_project();
    let without = lineup_solids(&prj, &prj.layout.enclosures[0], true);
    let id = prj.new_id();
    prj.layout.enclosures[0].door_crossings.push(crate::model::routing3d::DoorCrossing { id, name: "C1".into(), y: 100.0, width: 50.0, ..Default::default() });
    let e = &prj.layout.enclosures[0];
    let with = lineup_solids(&prj, e, true);
    let new: Vec<&Solid> = with.iter().filter(|s| s.color == CROSSING && s.name == "Door crossing C1").collect();
    assert!(with.len() == without.len() + 1 && new.len() == 1);
    let ys: Vec<f32> = new[0].triangles.iter().flatten().map(|q| q[1]).collect();
    assert_eq!((ys.iter().copied().fold(f32::MAX, f32::min), ys.iter().copied().fold(f32::MIN, f32::max)), (e.height - 125.0, e.height - 75.0));
    assert!(new[0].triangles.iter().flatten().all(|q| q[2] <= e.depth), "on the inside of the door");
    // Without the doors a view leaves it out too.
    let drawn = |doors: bool| crate::modelview::shown(&with, &crate::model::ModelView::default(), doors).iter().filter(|s| s.color == CROSSING).count();
    assert_eq!((drawn(false), drawn(true)), (0, 1));
    assert!(scene(&prj).iter().flat_map(|s| &s.solids).all(|s| !s.name.starts_with("Door crossing")));
}

#[test]
fn a_line_up_brings_the_enclosures_bayed_beside_it() {
    let mut prj = crate::sample::demo_project();
    let mut second = prj.layout.enclosures[0].clone();
    (second.id, second.name) = (prj.new_id(), "+B2".into());
    second.bayed_to = 0;
    prj.layout.enclosures.push(second);
    let n = prj.layout.enclosures.len();
    assert!(crate::panel::bay_right_of(&mut prj, n - 1, 0));
    let e = prj.layout.enclosures[0].clone();
    let alone = lineup_solids(&prj, &e, false);
    let lineup = lineup_solids(&prj, &e, true);
    assert_eq!(lineup.len(), alone.len() + enclosure_solids(&prj, &prj.layout.enclosures[n - 1]).len());
    // The enclosure keeps its place; the one bayed to its right stands beyond its width.
    assert_eq!(lineup[..alone.len()], alone[..]);
    let x = |s: &[Solid]| s.iter().flat_map(|s| s.triangles.iter().flatten()).map(|q| q[0]).fold(f32::MIN, f32::max);
    assert!(x(&lineup) >= e.width + 0.9 * prj.layout.enclosures[n - 1].width, "{} {}", x(&lineup), e.width);
    // An enclosure alone has no line-up to add.
    let mut single = crate::sample::demo_project();
    single.layout.enclosures.truncate(1);
    let e = single.layout.enclosures[0].clone();
    assert_eq!(lineup_solids(&single, &e, true), lineup_solids(&single, &e, false));
}

#[test]
fn an_items_pose_has_the_box_of_the_3d_view_on_every_face() {
    use crate::panel::{poses::pose, Enclosure, Face, MountingPlane, PanelItem};
    let mut prj = crate::model::Project::default();
    prj.layout.enclosures.push(Enclosure { id: 1, ..Default::default() });
    let plane = |base| MountingPlane { base, x: 20.0, y: 100.0, w: 150.0, h: 400.0, distance: 50.0, thickness: 3.0, ..Default::default() };
    let sides: Vec<Face> = [Face::Plate, Face::Left, Face::Rear].into_iter().flat_map(|base| panel::add_plane(&mut prj, 0, plane(base)).map(|id| [Face::Plane(id, 0), Face::Plane(id, 1)]).unwrap()).collect();
    let room = panel::new_room(&mut prj, "+R1", 5000.0, 4000.0, 2500.0);
    prj.layout.enclosures.push(room);
    let cabinet = Face::ALL.into_iter().chain([Face::RoofTop]).chain(sides);
    let room = (0..4).flat_map(|n| [Face::Wall(n), Face::Outside(n)]).chain([Face::Bottom, Face::Roof, Face::RoofTop]);
    for (ei, face) in cabinet.map(|f| (0, f)).chain(room.map(|f| (1, f))) {
        for (kind, rotation) in [ItemKind::Device, ItemKind::Accessory, ItemKind::Duct].into_iter().flat_map(|k| [None, Some(panel::PanelRotation::Deg90), Some(panel::PanelRotation::Deg180)].map(|r| (k, r))) {
            let it = PanelItem { id: 9, kind, face, rotation, x: 30.0, y: 70.0, z: 5.0, w: 40.0, h: 90.0, d: 60.0, ..Default::default() };
            prj.layout.enclosures[ei].items = vec![it.clone()];
            let e = &prj.layout.enclosures[ei];
            let drawn: Vec<_> = enclosure_item_solids(&prj, e).into_iter().filter(|(id, _)| *id == Some(9)).flat_map(|(_, s)| s.triangles).collect();
            let (p, size) = pose(&prj, e, &it);
            let posed = box_triangles([0.0; 3], size).into_iter().map(|t| t.map(|v| p.apply(v))).collect::<Vec<_>>();
            let (a, b) = (crate::parts::vec3::tri_bounds(&drawn), crate::parts::vec3::tri_bounds(&posed));
            assert!(a.0.iter().chain(&a.1).zip(b.0.iter().chain(&b.1)).all(|(x, y)| (x - y).abs() < 0.01), "{face:?} {kind:?} {rotation:?}: {a:?} {b:?}");
        }
    }
}

/// What the solids of the first enclosure show.
fn sources(prj: &Project) -> Vec<Source> {
    scene_sources(prj).swap_remove(0).1
}

#[test]
fn a_solid_is_named_by_ids_and_not_by_names_or_places() {
    use crate::panel::{MountingPlane, PanelItem};
    let mut prj = demo_project();
    let bar = |id| crate::manufacturing::CopperBar { id, enclosure: prj.layout.enclosures[0].name.clone(), name: format!("L{id}"), width: 30.0, thickness: 10.0, count: 1, segments: vec![200.0], place: Some(Default::default()), ..Default::default() };
    let bars = vec![bar(1), bar(2)];
    prj.layout.manufacturing.bars = bars;
    let plane = panel::add_plane(&mut prj, 0, MountingPlane { x: 20.0, y: 100.0, w: 150.0, h: 400.0, distance: 50.0, thickness: 3.0, ..Default::default() }).unwrap();
    let before = sources(&prj);
    for (i, s) in before.iter().enumerate() {
        assert!(!before[..i].iter().any(|b| (b.object, &b.role) == (s.object, &s.role)), "two solids are {s:?}");
        assert_eq!(s.item.is_some(), prj.layout.enclosures[0].items.iter().any(|it| it.id == s.object && s.role.is_empty()), "{s:?}");
    }
    assert!(before.contains(&Source::of(plane, "")) && before.contains(&Source::of(1, "copper bar")));
    // The enclosure renamed and enlarged, its items moved, a new one in front of them.
    let id = prj.new_id();
    let e = &mut prj.layout.enclosures[0];
    (e.name, e.width) = ("+OTHER".into(), e.width + 200.0);
    for it in &mut e.items {
        (it.x, it.tag) = (it.x + 10.0, format!("{}X", it.tag));
    }
    e.items.insert(0, PanelItem { id, kind: ItemKind::Device, tag: "-K99".into(), w: 20.0, h: 20.0, d: 20.0, ..Default::default() });
    for b in &mut prj.layout.manufacturing.bars {
        b.enclosure = "+OTHER".into();
    }
    let mut after = sources(&prj);
    after.retain(|s| *s != Source::item(id, ""));
    assert_eq!(after, before);
}

#[test]
fn the_walls_of_a_room_are_told_apart() {
    let mut prj = Project::default();
    let room = panel::new_room(&mut prj, "+R1", 5000.0, 4000.0, 2500.0);
    prj.layout.enclosures.push(room);
    let of = sources(&prj);
    let mut roles: Vec<&str> = of.iter().map(|s| s.role.as_str()).collect();
    roles.sort_unstable();
    assert_eq!(roles, ["ceiling", "wall 0", "wall 1", "wall 2", "wall 3"]);
}
