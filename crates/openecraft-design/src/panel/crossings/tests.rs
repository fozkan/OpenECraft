use super::*;
use crate::model::panel::EnclosureKind;
use crate::model::routing3d::{Class, RouteKind};
use crate::panel::DoorHinge;

fn crossing(id: u64, leaf: usize, y: f32, width: f32) -> DoorCrossing {
    DoorCrossing { id, name: format!("C{id}"), leaf, y, width, ..Default::default() }
}

fn said(e: &Enclosure) -> Vec<String> {
    let mut prj = Project::default();
    prj.layout.enclosures = vec![e.clone()].into();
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

#[test]
fn what_goes_to_the_door_takes_the_crossing_meant_for_it_then_the_nearest() {
    let mut e = Enclosure { width: 800.0, height: 1000.0, ..Default::default() };
    assert!(doors::set(&mut e, "2"));
    let of = |id, y, kind, classes: &[Class]| DoorCrossing { kind, classes: classes.to_vec(), ..crossing(id, 0, y, 50.0) };
    e.door_crossings = vec![
        of(1, 100.0, PathKind::Any, &[]),
        of(2, 500.0, PathKind::Any, &[]),
        of(3, 900.0, PathKind::Cables, &[]),
        of(4, 700.0, PathKind::Any, &[Class::Signal]),
        DoorCrossing { leaf: 1, ..of(5, 300.0, PathKind::Any, &[]) },
        // Its leaf is gone.
        DoorCrossing { leaf: 2, ..of(6, 300.0, PathKind::Any, &[]) },
    ];
    let wire = Carried { kind: RouteKind::Wire, class: Class::Power };
    let at = |x: f32, y: f32, carried: Carried, led| taken(&e, x, y, carried.into(), led).0.map(|(c, y)| (c.id, y));
    // The nearest one, at the edge that is nearer or where it comes to it.
    assert_eq!(at(100.0, 200.0, wire, false), Some((1, 125.0)));
    assert_eq!(at(100.0, 510.0, wire, false), Some((2, 510.0)));
    assert_eq!(at(100.0, 990.0, wire, false), Some((2, 525.0)), "neither that for cables nor that for signals");
    assert_eq!(at(700.0, 990.0, wire, false), Some((5, 325.0)), "the other leaf");
    // One for its kind or class goes before nearer ones open to all.
    assert_eq!(at(100.0, 100.0, Carried { kind: RouteKind::Cable, ..wire }, false), Some((3, 875.0)));
    assert_eq!(at(100.0, 100.0, Carried { class: Class::Signal, ..wire }, false), Some((4, 675.0)));
    // Laid by hand it stays where it is.
    assert_eq!(at(100.0, 200.0, wire, true), None);
    assert_eq!(at(100.0, 110.0, wire, true), Some((1, 110.0)));
    e.door_crossings.retain(|c| c.id == 3);
    assert!(taken(&e, 100.0, 200.0, wire.into(), false).0.is_none(), "none admits it");
    // What reaches beyond the leaf ends at its edge; one all beyond it takes nothing.
    e.door_crossings = vec![crossing(7, 0, 990.0, 50.0)];
    assert_eq!(taken(&e, 100.0, 1000.0, wire.into(), false).0.map(|t| t.1), Some(1000.0));
    e.door_crossings[0].y = 1100.0;
    assert!(taken(&e, 100.0, 1000.0, wire.into(), false).0.is_none());
}

#[test]
fn the_routing_rules_choose_among_the_crossings_that_admit_it() {
    let mut e = Enclosure { width: 800.0, height: 1000.0, ..Default::default() };
    assert!(doors::set(&mut e, "2"));
    let cables = DoorCrossing { kind: PathKind::Cables, ..crossing(4, 0, 900.0, 50.0) };
    e.door_crossings = vec![crossing(1, 0, 100.0, 50.0), crossing(2, 0, 500.0, 50.0), crossing(3, 0, 700.0, 50.0), cables, crossing(5, 1, 100.0, 50.0)];
    let (yes, no) = (Take::Through, Take::Avoid);
    // The steps as (rule, take, crossing): the crossing taken, the crossings of the steps that decided it, and those of the
    // steps skipped with the rule above.
    let by = |steps: &[(u64, Take, u64)], y: f32, led: bool| {
        let steps: Vec<Step> = steps.iter().map(|&(rule, take, object)| Step { rule, index: 0, take, object, at: 0.0, below: false }).collect();
        let who = Crosser { carried: Carried { kind: RouteKind::Wire, class: Class::Power }, steps: &steps };
        let (taken, ruled) = taken(&e, 100.0, y, who, led);
        assert!(!ruled.led, "nothing about its way in the cabinet");
        (taken.map(|t| t.0.id), ruled.crossings.iter().map(|s| s.object).collect::<Vec<_>>(), ruled.skipped.iter().map(|(s, by)| (s.object, *by)).collect::<Vec<_>>())
    };
    assert_eq!(by(&[], 100.0, false), (Some(1), vec![], vec![]));
    assert_eq!(by(&[(9, yes, 2)], 100.0, false), (Some(2), vec![2], vec![]));
    assert_eq!(by(&[(9, no, 1)], 100.0, false), (Some(2), vec![1], vec![]), "round it to the next one");
    // Of several one rule takes the nearest.
    assert_eq!(by(&[(9, yes, 2), (9, yes, 3)], 900.0, false), (Some(3), vec![3], vec![]));
    // The higher rule wins; one below may choose among what it leaves.
    assert_eq!(by(&[(8, yes, 2), (9, yes, 3)], 100.0, false), (Some(2), vec![2], vec![(3, Some(8))]));
    assert_eq!(by(&[(8, no, 2), (9, yes, 2)], 500.0, false), (Some(3), vec![2], vec![(2, Some(8))]));
    assert_eq!(by(&[(8, yes, 2), (9, no, 2)], 100.0, false), (Some(2), vec![2], vec![(2, Some(8))]));
    assert_eq!(by(&[(8, yes, 2), (8, yes, 3), (9, no, 2)], 500.0, false), (Some(3), vec![3, 2], vec![]));
    // One that does not admit it, and one of the other leaf, which is no matter of this one.
    assert_eq!(by(&[(9, yes, 4)], 100.0, false), (Some(1), vec![], vec![(4, None)]));
    assert_eq!(by(&[(9, yes, 5)], 100.0, false), (Some(1), vec![], vec![]));
    assert_eq!(by(&[(9, no, 4)], 100.0, false), (Some(1), vec![], vec![]), "not open to it anyway");
    // All avoided: as on a door without crossings.
    assert_eq!(by(&[(9, no, 1), (9, no, 2), (9, no, 3)], 100.0, false), (None, vec![1, 2, 3], vec![]));
    // Laid by hand it crosses where it is laid.
    assert_eq!(by(&[(9, yes, 2)], 100.0, true), (Some(1), vec![], vec![(2, None)]));
    assert_eq!(by(&[(9, no, 1)], 100.0, true), (Some(1), vec![], vec![(1, None)]));
}

#[test]
fn a_crossing_is_drawn_at_the_hinge_of_its_leaf() {
    let mut e = Enclosure { width: 800.0, height: 1000.0, depth: 300.0, ..Default::default() };
    assert!(doors::set(&mut e, "2"));
    let at = |c: &DoorCrossing| place(&e, c).map(|(lo, hi)| (lo[0], hi[0], lo[1], hi[1]));
    assert_eq!(at(&crossing(1, 0, 100.0, 50.0)), Some((0.0, HINGE_RADIUS, 75.0, 125.0)));
    assert_eq!(at(&crossing(2, 1, 990.0, 50.0)), Some((800.0 - HINGE_RADIUS, 800.0, 965.0, 1000.0)), "not beyond the door");
    assert_eq!(at(&crossing(3, 2, 100.0, 50.0)), None, "no such leaf");
    assert_eq!(at(&crossing(4, 0, 1100.0, 50.0)), None);
}

#[test]
fn a_loop_shorter_than_the_hinge_needs_is_reported() {
    let mut e = Enclosure { name: "+S1".into(), width: 800.0, height: 1000.0, ..Default::default() };
    assert!(doors::set(&mut e, "2"));
    for leaf in 0..2 {
        let needs = needed(&e, &doors::leaves(&e)[leaf]);
        assert!(needs > 100.0 && needs < 200.0, "{needs}");
        e.door_crossings = vec![DoorCrossing { length: 10.0, ..crossing(1, leaf, 100.0, 50.0) }];
        assert_eq!(said(&e), [format!("+S1: the door crossing C1 has a loop of 10 mm, the hinge needs {:.0} mm", needs.ceil())]);
        // Worked out, or long enough.
        for length in [0.0, needs, 400.0] {
            e.door_crossings[0].length = length;
            assert_eq!(said(&e), [""; 0], "{length}");
        }
    }
}
