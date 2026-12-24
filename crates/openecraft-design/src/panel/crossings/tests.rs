use super::*;
use crate::model::panel::EnclosureKind;
use crate::panel::DoorHinge;

fn crossing(id: u64, leaf: usize, y: f32, width: f32) -> DoorCrossing {
    DoorCrossing { id, name: format!("C{id}"), leaf, y, width, ..Default::default() }
}

fn said(e: &Enclosure) -> Vec<String> {
    let mut prj = Project::default();
    prj.layout.enclosures = vec![e.clone()];
    problems(&prj).iter().map(|i| i.message()).collect()
}

#[test]
fn a_crossing_beyond_its_leaf_or_over_another_one_is_reported() {
    let mut e = Enclosure { name: "+S1".into(), width: 800.0, height: 1000.0, ..Default::default() };
    assert!(doors::set(&mut e, "2"));
    // To the edges of the leaf, side by side, and at one height on two leaves.
    e.door_crossings = vec![crossing(1, 0, 25.0, 50.0), crossing(2, 0, 75.0, 50.0), crossing(3, 1, 25.0, 50.0), crossing(4, 1, 975.0, 50.0)];
    assert_eq!(said(&e), [""; 0]);
    e.door_crossings[1].y = 70.0;
    e.door_crossings[2].y = 20.0;
    e.door_crossings[3].y = 980.0;
    assert_eq!(said(&e), [
        "+S1: the door crossings C1 and C2 of door leaf 1 overlap",
        "+S1: the door crossing C3 reaches beyond door leaf 2",
        "+S1: the door crossing C4 reaches beyond door leaf 2",
    ]);
}

#[test]
fn a_crossing_of_a_door_leaf_that_is_gone_is_reported() {
    let mut e = Enclosure { name: "+S1".into(), ..Default::default() };
    assert!(doors::set(&mut e, "2"));
    e.door_crossings = vec![crossing(1, 0, 100.0, 50.0), crossing(2, 1, 100.0, 50.0)];
    assert_eq!(said(&e), [""; 0]);
    assert!(doors::set(&mut e, ""));
    assert_eq!(said(&e), ["+S1: the door crossing C2 is on door leaf 2, which does not exist"]);
    for doorless in [
        Enclosure { kind: EnclosureKind::Room, ..e.clone() },
        Enclosure { kind: EnclosureKind::Assembly, ..e.clone() },
        Enclosure { build: crate::panel::Build { system: rack::RACK_SYSTEM.into(), ..e.build.clone() }, ..e.clone() },
    ] {
        assert_eq!(said(&doorless).len(), 2);
    }
}

#[test]
fn crossings_go_along_with_their_hinge_when_the_leaves_change() {
    let leaves = |e: &Enclosure| e.door_crossings.iter().map(|c| c.leaf).collect::<Vec<_>>();
    // One leaf hinged on the right: its hinge is that of the right leaf of a double door.
    let mut e = Enclosure { width: 800.0, door_hinge: DoorHinge::Right, door_crossings: vec![crossing(1, 0, 100.0, 50.0)], ..Default::default() };
    doors::split(&mut e, Some(400.0));
    assert_eq!(leaves(&e), [1]);
    e.door_crossings.push(crossing(2, 0, 100.0, 50.0));
    // The joint moved, or the enclosure wider.
    doors::split(&mut e, Some(300.0));
    e.width = 1000.0;
    doors::fit_width(&mut e, 800.0);
    assert!(doors::set(&mut e, "500 + 500"));
    assert_eq!((leaves(&e), said(&e).len()), (vec![1, 0], 0));
    // One leaf again: the left hinge is gone, and its crossing is not put on the right one.
    doors::split(&mut e, None);
    assert_eq!((leaves(&e), said(&e).len()), (vec![0, 1], 1));
    // Nor is it taken for one of the right leaf when there are two again.
    doors::split(&mut e, Some(500.0));
    assert_eq!((leaves(&e), said(&e).len()), (vec![1, 2], 1));

    // A leaf more in the middle, and the hinge of a leaf changed to its other edge.
    e.door_crossings = vec![crossing(1, 0, 100.0, 50.0), crossing(2, 1, 100.0, 50.0)];
    assert!(doors::set(&mut e, "300 + 400 + 300"));
    assert_eq!(leaves(&e), [0, 2]);
    assert!(doors::set(&mut e, "300 right + 400 + 300"));
    assert_eq!((leaves(&e), said(&e).len()), (vec![3, 2], 1));
    // What cannot be read changes nothing.
    assert!(!doors::set(&mut e, "wide"));
    assert_eq!(leaves(&e), [3, 2]);
}
