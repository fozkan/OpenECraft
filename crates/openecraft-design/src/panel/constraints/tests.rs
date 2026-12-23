use super::*;
use crate::model::panel::{Face, ItemKind, PanelRotation};

const R: u64 = 11;
const A: u64 = 12;
const B: u64 = 13;

/// A rail and two devices beside each other, 100 mm between their left edges.
fn project() -> Project {
    let mut prj = Project::default();
    let device = |id, tag: &str, x| PanelItem { id, kind: ItemKind::Device, tag: tag.into(), x, y: 200.0, w: 40.0, h: 90.0, d: 60.0, rotation: Some(PanelRotation::Deg0), ..Default::default() };
    let rail = PanelItem { id: R, kind: ItemKind::Rail, x: 20.0, y: 50.0, w: 400.0, h: 35.0, d: 7.5, ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 10, name: "+C1".into(), items: vec![rail, device(A, "-K1", 100.0), device(B, "-K2", 200.0)], ..Default::default() });
    prj
}

fn constraint(kind: ConstraintKind, refs: &[(u64, &str)], value: f32, axis: Option<Axis>) -> Constraint {
    let refs = refs.iter().map(|(item, point)| ConstraintRef { item: *item, point: point.to_string() }).collect();
    Constraint { id: 20, kind, refs, value, axis, ..Default::default() }
}

fn measure(prj: &Project, c: &Constraint) -> Option<(f32, f32)> {
    evaluate(prj, &prj.layout.enclosures[0], c).map(|f| (f.measured, f.off))
}

#[test]
fn every_kind_is_measured_on_the_places_of_the_items() {
    use ConstraintKind::*;
    let mut prj = project();
    let pair = [(A, ORIGIN), (B, ORIGIN)];
    assert_eq!(measure(&prj, &constraint(Distance, &pair, 90.0, None)), Some((100.0, 10.0)));
    assert_eq!(measure(&prj, &constraint(Distance, &pair, 0.0, Some(Axis::Y))), Some((0.0, 0.0)));
    assert_eq!(measure(&prj, &constraint(Offset, &pair, 100.0, Some(Axis::X))), Some((100.0, 0.0)));
    assert_eq!(measure(&prj, &constraint(Offset, &[pair[1], pair[0]], 100.0, Some(Axis::X))), Some((-100.0, 200.0)), "an offset has a direction");
    assert_eq!(measure(&prj, &constraint(Align, &pair, 0.0, Some(Axis::Y))), Some((0.0, 0.0)));
    assert_eq!(measure(&prj, &constraint(Coincide, &pair, 0.0, None)), Some((100.0, 100.0)));
    // The right end of one clip and the left end of the other.
    assert_eq!(measure(&prj, &constraint(Coincide, &[(A, pairs::END), (B, pairs::START)], 0.0, None)), Some((60.0, 60.0)));
    assert_eq!(measure(&prj, &constraint(Offset, &[(R, pairs::START), (A, pairs::START)], 80.0, Some(Axis::X))), Some((80.0, 0.0)));
    prj.layout.enclosures[0].items[2].rotation = Some(PanelRotation::Deg270);
    assert_eq!(measure(&prj, &constraint(Angle, &pair, 0.0, None)), Some((270.0, 90.0)), "off by the shorter way round");
    assert_eq!(measure(&prj, &constraint(Angle, &[(R, ORIGIN), (A, ORIGIN)], 0.0, None)), Some((0.0, 0.0)));
    // A rail is turned as it runs, not by a rotation set on it.
    prj.layout.enclosures[0].items[0].rotation = Some(PanelRotation::Deg90);
    assert_eq!(measure(&prj, &constraint(Angle, &[(R, ORIGIN), (A, ORIGIN)], 0.0, None)), Some((0.0, 0.0)));
    let place = point(&prj.layout.enclosures[0], &prj.layout.enclosures[0].items[1], ORIGIN);
    let fix = Constraint { at: place, ..constraint(Fix, &pair[..1], 0.0, None) };
    assert_eq!(measure(&prj, &fix), Some((0.0, 0.0)));
    prj.layout.enclosures[0].items[1].y += 3.0;
    assert_eq!(measure(&prj, &fix), Some((3.0, 3.0)));
}

#[test]
fn places_are_those_in_the_enclosure_whatever_the_face() {
    let mut prj = project();
    let e = &mut prj.layout.enclosures[0];
    e.items[2].face = Face::Left;
    let (e, b) = (&prj.layout.enclosures[0], &prj.layout.enclosures[0].items[2]);
    assert_eq!(point(e, b, ORIGIN), Some(face_point(e, Face::Left, [b.x, b.y, b.z])));
}

#[test]
fn what_is_not_there_is_not_measured() {
    use ConstraintKind::*;
    let prj = project();
    for c in [
        constraint(Coincide, &[(A, ORIGIN), (99, ORIGIN)], 0.0, None),
        constraint(Coincide, &[(A, ORIGIN), (B, "corner")], 0.0, None),
        constraint(Coincide, &[(R, pairs::LINE), (B, ORIGIN)], 0.0, None),
        constraint(Coincide, &[(A, ORIGIN)], 0.0, None),
        constraint(Coincide, &[], 0.0, None),
        constraint(Align, &[(A, ORIGIN), (B, ORIGIN)], 0.0, None),
        constraint(Fix, &[(A, ORIGIN)], 0.0, None),
    ] {
        assert_eq!(measure(&prj, &c), None, "{c:?}");
    }
}

#[test]
fn the_check_names_driving_constraints_that_do_not_hold() {
    use ConstraintKind::*;
    let mut prj = project();
    let pair = [(A, ORIGIN), (B, ORIGIN)];
    prj.layout.enclosures[0].constraints = vec![constraint(Distance, &pair, 100.0, None)];
    assert!(problems(&prj).is_empty());
    prj.layout.enclosures[0].items[2].x = 205.0;
    let found = problems(&prj);
    assert_eq!(found.len(), 1);
    assert!(found[0].message().contains("-K1, -K2") && found[0].message().contains("5 mm"), "{}", found[0].message());
    let key = found[0].finding_key();
    prj.layout.enclosures[0].items[2].x = 210.0;
    assert_eq!(problems(&prj)[0].finding_key(), key, "an accepted finding stays the same one");
    prj.layout.enclosures[0].constraints[0].driving = false;
    assert!(problems(&prj).is_empty(), "it only measures");
    // A deleted item leaves the constraint, which is reported.
    prj.layout.enclosures[0].constraints[0].driving = true;
    crate::panel::remove_items(&mut prj.layout.enclosures[0], &[B]);
    assert_eq!((prj.layout.enclosures[0].constraints.len(), problems(&prj).len()), (1, 1));
}

#[test]
fn only_a_project_with_a_constraint_needs_the_newest_format() {
    let mut prj = project();
    assert!(prj.file_format() < crate::model::NEWEST_FORMAT);
    prj.layout.enclosures[0].constraints = vec![constraint(ConstraintKind::Coincide, &[(A, ORIGIN), (B, ORIGIN)], 0.0, None)];
    assert_eq!(prj.file_format(), crate::model::NEWEST_FORMAT, "0.1.7 would drop it on a save");
    assert!(prj.object_ids().contains(&20), "no new object gets its id");
}
