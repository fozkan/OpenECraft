use super::*;
use crate::model::panel::InnerWall;
use crate::panel::{face_frame, mirrors, new_room, pairs, place_point, site_poses, to_enclosure, SitePlace};
use crate::parts::{Mesh3d, Part};

fn close(a: V3, b: V3) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
}

fn item(id: u64, kind: ItemKind, [x, y, w, h, d]: [f32; 5]) -> PanelItem {
    PanelItem { id, kind, x, y, w, h, d, ..Default::default() }
}

/// A cabinet with a plate 50 mm in front of its mounting plate, one in front of its left side,
/// and a room with a wall inside.
fn spaces(prj: &mut Project) -> [Enclosure; 2] {
    prj.layout.enclosures.push(Enclosure { id: 1, name: "+CAB1".into(), ..Default::default() });
    for base in [Face::Plate, Face::Left] {
        let plane = crate::panel::MountingPlane { base, x: 20.0, y: 100.0, w: 150.0, h: 400.0, distance: 50.0, thickness: 3.0, ..Default::default() };
        crate::panel::add_plane(prj, 0, plane).unwrap();
    }
    let mut room = new_room(prj, "+R1", 5000.0, 4000.0, 2500.0);
    room.inner_walls.push(InnerWall { id: 77, a: [2000.0, 500.0], b: [2000.0, 3000.0], thickness: 100.0 });
    prj.layout.enclosures.push(room);
    [prj.layout.enclosures[0].clone(), prj.layout.enclosures[1].clone()]
}

fn faces(e: &Enclosure) -> Vec<Face> {
    if e.is_room() {
        let walls = (0..4).flat_map(|n| [Face::Wall(n), Face::Outside(n)]);
        return walls.chain([Face::Inner(77, 0), Face::Inner(77, 1), Face::Bottom, Face::Roof, Face::RoofTop]).collect();
    }
    let sides = e.planes.iter().flat_map(|p| [Face::Plane(p.id, 0), Face::Plane(p.id, 1)]);
    Face::ALL.into_iter().chain([Face::RoofTop]).chain(sides).collect()
}

#[test]
fn a_model_lies_in_the_pose_as_the_3d_view_places_it() {
    let mut prj = Project::default();
    let size = [40.0, 90.0, 60.0];
    let mut mesh = Mesh3d::default();
    mesh.add_box([0.0; 3], size);
    prj.parts.push(Part { number: "ACME-1".into(), width: size[0], height: size[1], depth: size[2], model_3d: Some(mesh.clone().into()), ..Default::default() });
    let (mut mirrored, mut plain) = (0, 0);
    for e in spaces(&mut prj) {
        for face in faces(&e) {
            let (across, down, deep) = if face == Face::Bottom { (size[0], size[2], size[1]) } else { (size[0], size[1], size[2]) };
            for (rotation, quarter) in [(None, false), (None, true), (Some(PanelRotation::Deg0), false), (Some(PanelRotation::Deg90), true), (Some(PanelRotation::Deg180), false), (Some(PanelRotation::Deg270), true)] {
                let (w, h) = if quarter { (down, across) } else { (across, down) };
                let it = PanelItem { part: "ACME-1".into(), z: 5.0, face, rotation, ..item(9, ItemKind::Device, [30.0, 70.0, w, h, deep]) };
                let (pose, own) = pose(&prj, &e, &it);
                assert!(close(own, size), "{face:?} {rotation:?} {own:?}");
                let mirror = face != Face::Door && mirrors(&face_frame(&e, face));
                *(if mirror { &mut mirrored } else { &mut plain }) += 1;
                for v in [[0.0; 3], [40.0, 0.0, 0.0], [0.0, 90.0, 0.0], [0.0, 0.0, 60.0], [10.0, 20.0, 50.0]] {
                    let drawn = to_enclosure(&e, &it, place_point(&mesh, &it, v));
                    // The view draws the model left to right the other way round there.
                    let x = if mirror { size[0] - v[0] } else { v[0] };
                    let posed = pose.apply([x, v[1], v[2]]);
                    assert!(close(posed, [drawn[0], e.height - drawn[1], drawn[2]]), "{} {face:?} {rotation:?} {quarter} {v:?}: {posed:?} {drawn:?}", e.name);
                }
            }
        }
    }
    assert!(mirrored > 0 && plain > 0);
}

#[test]
fn a_device_as_drawn_on_the_plate_and_in_the_door_is_not_turned() {
    let prj = Project::default();
    let e = Enclosure { id: 1, ..Default::default() };
    for (face, z) in [(Face::Plate, crate::panel::PLATE_Z), (Face::Door, e.depth - 60.0)] {
        let it = PanelItem { face, ..item(2, ItemKind::Device, [10.0, 20.0, 40.0, 90.0, 60.0]) };
        let o = face_frame(&e, face)[0];
        let (pose, size) = pose(&prj, &e, &it);
        assert_eq!((pose.rotation, size), ([0.0, 0.0, 0.0, 1.0], [40.0, 90.0, 60.0]));
        assert!(close(pose.at, [o[0] + 10.0, e.height - o[1] - 110.0, z]), "{face:?} {pose:?}");
    }
}

#[test]
fn an_item_has_its_pose_on_what_it_is_mounted_on() {
    let prj = Project::default();
    let rails = [item(1, ItemKind::Rail, [50.0, 100.0, 400.0, 35.0, 7.5]), item(2, ItemKind::Rail, [500.0, 50.0, 35.0, 600.0, 7.5])];
    let device = |id| item(id, ItemKind::Device, [200.0, 300.0, 40.0, 90.0, 60.0]);
    let mut e = Enclosure { id: 9, items: rails.into_iter().chain([device(3), device(4), device(5)]).collect(), ..Default::default() };
    pairs::mount(&mut e, 3, Some(1), pairs::START, pairs::START, None).unwrap();
    pairs::mount(&mut e, 4, Some(2), pairs::START, pairs::START, None).unwrap();
    let on = |e: &Enclosure, id: u64| {
        let it = e.item(id).unwrap();
        let found = pose_on_support(&prj, e, it)?;
        // Back in the enclosure it is where it was.
        let (own, support) = (pose(&prj, e, it).0, pose(&prj, e, e.item(found.0).unwrap()).0);
        for q in [[0.0; 3], [40.0, 90.0, 60.0]] {
            assert!(close(support.then(&found.1).apply(q), own.apply(q)));
        }
        Some(found)
    };
    // Its left edge on the left end of the rail, 27.5 mm lower than the rail, on top of it.
    let (rail, p) = on(&e, 3).unwrap();
    assert_eq!((rail, p.rotation), (1, [0.0, 0.0, 0.0, 1.0]));
    assert!(close(p.at, [0.0, -27.5, 7.5]), "{p:?}");
    // The rail that runs down has x along it: the top of the device points against it.
    let (rail, p) = on(&e, 4).unwrap();
    assert_eq!(rail, 2);
    assert!(close(p.apply([0.0, 90.0, 0.0]), [0.0, -2.5, 7.5]) && close(p.apply([0.0; 3]), [90.0, -2.5, 7.5]), "{p:?}");
    assert_eq!(on(&e, 5), None);
    // A device of an older project names no support, but sits on its rail.
    let old = e.items.iter_mut().find(|i| i.id == 3).unwrap();
    (old.mounted_on, old.mounting_explicit) = (0, false);
    assert_eq!(on(&e, 3).unwrap().0, 1);
}

#[test]
fn a_line_up_in_a_room_has_its_poses_in_the_room() {
    let mut prj = Project::default();
    let mut room = new_room(&mut prj, "+R1", 5000.0, 4000.0, 2500.0);
    room.site = Some(SitePlace { x: 700.0, z: -300.0, angle: 30.0 });
    let device = PanelItem { face: Face::Door, ..item(20, ItemKind::Device, [10.0, 20.0, 40.0, 90.0, 60.0]) };
    let cabinet = |id: u64, bayed_to: u64, items: Vec<PanelItem>| Enclosure { id, name: format!("+CAB{id}"), bayed_to, items, ..Default::default() };
    let mut first = cabinet(11, 0, Vec::new());
    (first.room, first.site, first.build.plinth) = (room.id, Some(SitePlace { x: 1000.0, z: 2000.0, angle: 90.0 }), 100.0);
    let mut second = cabinet(12, 11, vec![device]);
    second.build.plinth = 100.0;
    prj.layout.enclosures = vec![room, first, second, cabinet(13, 0, Vec::new())];
    let sites = site_poses(&prj);
    let (e, it) = (&prj.layout.enclosures[2], &prj.layout.enclosures[2].items[0]);
    let own = pose(&prj, e, it).0;
    let (r, enclosure) = pose_in_room(&prj, &sites, 2).unwrap();
    assert_eq!(r, 0);
    // A quarter turn to the left: the line-up runs to the rear, one cabinet further.
    assert!(close(enclosure.at, [1000.0, 100.0, 2000.0 - prj.layout.enclosures[1].width]), "{enclosure:?}");
    for q in [[0.0; 3], [40.0, 90.0, 60.0]] {
        assert!(close(enclosure.then(&own).apply(q), sites[0].local(sites[2].apply(own.apply(q)))));
    }
    assert!(pose_in_room(&prj, &sites, 0).is_none() && pose_in_room(&prj, &sites, 3).is_none());
}
