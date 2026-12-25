use super::*;

fn point(x: f32, slant: bool) -> ControlPoint {
    ControlPoint { enclosure: 1, at: [x, 0.0, 0.0], slant, ..Default::default() }
}

#[test]
fn a_turned_route_keeps_the_slant_of_each_stretch() {
    let mut c = RouteControl { points: vec![point(1.0, true), point(2.0, false)], slant_end: false, ..Default::default() };
    c.turn();
    assert_eq!(c.points.iter().map(|p| (p.at[0], p.slant)).collect::<Vec<_>>(), vec![(2.0, false), (1.0, false)]);
    assert!(c.slant_end, "the first stretch is the last one now");
    c.turn();
    assert_eq!((c.points[0].slant, c.points[1].slant, c.slant_end), (true, false, false));
}

/// A layout as files before format 2026.12.24 hold it: a wire over the plate, one with a point on the door only, a
/// cable beside another one with a layer; a general rule, and a rule of its own for each wire.
fn old_layout() -> crate::model::panel::Layout {
    let point = |face: &str| serde_json::json!({ "enclosure": 1, "at": [1.0, 2.0, 0.0], "on": { "Face": face } });
    serde_json::from_value(serde_json::json!({
        "controls": [
            { "key": "-W1", "follow": "-W2", "layer": 1 },
            { "key": "-K1:1|-X1:1", "points": [point("Plate"), point("Plate")], "slant_end": true },
            { "key": "-A1:1|-X1:3", "points": [point("Door")] },
        ],
        "route_rules": [
            { "id": 51, "applies_to": "Wires", "steps": [{ "take": "Avoid", "object": 1 }] },
            { "id": 52, "applies_to": { "Wire": "-X1:1|-K1:1" }, "steps": [{ "object": 2 }] },
            { "id": 53, "applies_to": { "Wire": "-A1:1|-X1:3" }, "steps": [{ "object": 3 }] },
        ],
    }))
    .unwrap()
}

#[test]
fn the_points_of_an_older_file_become_rules_at_the_head_of_the_list() {
    let mut l = old_layout();
    let mut id = 100;
    let mut next = |_: &super::super::device_ref::RouteText| {
        id += 1;
        id
    };
    l.upgrade_points(&mut next);
    // In the order of the routes, the rule of a wire before what lays it; points on the door leave its rule where it is.
    assert_eq!(l.route_rules.iter().map(|r| r.id).collect::<Vec<_>>(), [101, 52, 102, 103, 51, 53]);
    let c = l.control("-K1:1|-X1:1").unwrap();
    assert_eq!((c.points.len(), c.slant_end, c.follow), (2, true, None));
    let c = l.control("-W1").unwrap();
    assert_eq!((c.points.len(), c.layer, c.follow.as_ref().map(|f| f.as_str())), (0, 1, Some("-W2")));
    assert_eq!(l.controls.iter().map(|s| (s.key.as_str(), s.layer)).collect::<Vec<_>>(), [("-W1", 1)], "the layer is no step");
    // Written and read, it is the same, and there is nothing left to convert.
    let text = serde_json::to_string(&l).unwrap();
    let mut again: crate::model::panel::Layout = serde_json::from_str(&text).unwrap();
    again.upgrade_points(&mut |_| unreachable!("nothing to convert"));
    assert!(again == l, "{text}");
}

#[test]
fn a_revision_gets_the_ids_of_the_rules_for_the_same_routes() {
    let old = crate::model::Project { layout: old_layout(), next_id: 200, ..Default::default() };
    let mut prj = old.clone();
    let mut then = old;
    then.layout.controls.push(RouteSetting { key: "-W9".into(), follow: Some("-W2".into()), ..Default::default() });
    prj.revisions.push(crate::model::revision::Revision { project: crate::model::compare::Stored(std::sync::Arc::new(then)), ..Default::default() });
    prj.upgrade_route_points();
    let ids = prj.layout.route_ids();
    let then = prj.revisions[0].project.0.layout.route_ids();
    assert!(ids.len() == 3 && ids.values().all(|id| *id >= 200) && then.len() == 4, "{ids:?} {then:?}");
    assert!(ids.iter().all(|(route, id)| then[route] == *id) && !ids.values().any(|id| *id == then["-W9"]), "{ids:?} {then:?}");
}

#[test]
fn a_route_laid_by_hand_gets_its_rule_below_its_own_rules() {
    let key = "-K1:1|-X1:1";
    let object = |id: u64, applies_to: RuleTarget| RouteRule { id, applies_to, steps: vec![RouteStep::Object { take: Take::Through, object: 1 }], ..Default::default() };
    let mut l = crate::model::panel::Layout { route_rules: vec![object(1, RuleTarget::Wires), object(2, RuleTarget::Route("-X1:1|-K1:1".into())), object(3, RuleTarget::Cables)], ..Default::default() };
    let ids = |l: &crate::model::panel::Layout| l.route_rules.iter().map(|r| r.id).collect::<Vec<_>>();
    l.set_control(RouteControl { key: key.into(), points: vec![point(1.0, false)], ..Default::default() }, 9);
    assert_eq!(ids(&l), [1, 2, 9, 3]);
    // One without a rule of its own: before the general ones.
    l.set_control(RouteControl { key: "-W1".into(), points: vec![point(1.0, false)], layer: 1, ..Default::default() }, 8);
    assert_eq!(ids(&l), [8, 1, 2, 9, 3]);
    // Changed, it keeps its place and ID; without points it is gone, the layer stays.
    l.set_control(RouteControl { points: vec![point(2.0, true)], ..l.control(key).unwrap() }, 0);
    assert_eq!((ids(&l), l.control(key).unwrap().points), (vec![8, 1, 2, 9, 3], vec![point(2.0, true)]));
    l.set_control(RouteControl { points: Vec::new(), ..l.control("-W1").unwrap() }, 0);
    assert_eq!((ids(&l), l.control("-W1").unwrap().layer), (vec![1, 2, 9, 3], 1));
}

/// A rule may run its route beside several others, one after the other; the stretches between are its own. Turned
/// round, the routes it runs beside come the other way round.
#[test]
fn a_rule_runs_its_route_beside_several_routes_in_order() {
    let joint = |x: f32, j: Joint| ControlPoint { joint: Some(j), ..point(x, false) };
    let points = vec![point(1.0, false), joint(2.0, Joint::From), joint(3.0, Joint::To), point(4.0, false), joint(5.0, Joint::From), joint(6.0, Joint::To), point(7.0, false)];
    assert_eq!(joint_stretches(&points), [None, Some(0), Some(0), None, Some(1), Some(1), None]);
    let mut rule = RouteRule { id: 1, applies_to: RuleTarget::Route("-K1:1|-X1:1".into()), ..Default::default() };
    rule.lay(points.clone(), false, Some("A".into()), vec!["B".into()]);
    let kinds: Vec<&str> = rule.steps.iter().map(|s| if let RouteStep::Beside { beside } = s { beside.route.as_str() } else { "point" }).collect();
    assert_eq!(kinds, ["point", "A", "point", "B", "point"]);
    assert_eq!(rule.leaders().map(|l| l.as_str()).collect::<Vec<_>>(), ["A", "B"]);
    let (laid, _, follow) = rule.laid();
    assert_eq!((laid, follow.as_ref().map(|f| f.as_str())), (points.clone(), Some("A")));
    // Through the layout: the control of the route names both, and setting it again changes nothing.
    let mut l = crate::model::panel::Layout { route_rules: vec![rule.clone()], ..Default::default() };
    let c = l.control("-K1:1|-X1:1").unwrap();
    assert_eq!((c.follow.as_ref().map(|f| f.as_str()), c.then.len(), c.joint_in(1, Joint::From)), (Some("A"), 1, Some(4)));
    l.set_control(c.clone(), 0);
    assert_eq!(l.route_rules, vec![rule]);
    let mut turned = c.clone();
    turned.turn();
    assert_eq!(turned.leaders().map(|l| l.as_str()).collect::<Vec<_>>(), ["B", "A"]);
    assert_eq!(joint_stretches(&turned.points), [None, Some(0), Some(0), None, Some(1), Some(1), None]);
    turned.turn();
    assert_eq!(turned, c);
}
