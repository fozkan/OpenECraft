use super::*;
use crate::geom::p;
use crate::model::routing3d::{ControlPoint, PathKind, RouteStep, RoutingPath, Surface};
use crate::panel::network::{Carried, Network};
use crate::panel::{PanelItem, Route, WireEnd};

const WIRE: Carried = Carried { kind: RouteKind::Wire, class: Class::Control };

fn duct(id: u64, x: f32, y: f32, w: f32, h: f32) -> PanelItem {
    PanelItem { id, kind: ItemKind::Duct, x, y, w, h, d: 60.0, ..Default::default() }
}

/// A frame of ducts: 1 at the top, 2 at the bottom, 3 on the left (the short way), 4 on the
/// right (the long one), and 5, which ends blind at the top one.
fn frame() -> Enclosure {
    let items = vec![duct(1, 0.0, 100.0, 600.0, 40.0), duct(2, 0.0, 500.0, 600.0, 40.0), duct(3, 0.0, 100.0, 40.0, 440.0), duct(4, 560.0, 100.0, 40.0, 440.0), duct(5, 300.0, 140.0, 40.0, 200.0)];
    Enclosure { width: 700.0, height: 700.0, items, ..Default::default() }
}

fn way(e: &Enclosure, steps: &Steps) -> Option<Route> {
    Network::new(e).led(WireEnd::at(p(100.0, 80.0)), WireEnd::at(p(100.0, 560.0)), Some(WIRE), &|_, _, _| 1.0, steps)
}

fn ducts(r: &Route) -> Vec<u64> {
    r.runs.iter().map(|d| d.duct).collect()
}

fn steps(through: &[u64], avoid: &[u64]) -> Steps {
    Steps { through: through.to_vec(), avoid: avoid.to_vec() }
}

fn wire<'a>(from: &'a str, to: &'a str) -> RuledWire<'a> {
    RuledWire { from, to, potential: "24V", class: Class::Control, enclosures: (0, 0), at: (p(100.0, 80.0), p(100.0, 560.0)), usable: true }
}

fn rule(id: u64, wire: &str, steps: &[(Take, u64)]) -> RouteRule {
    RouteRule { id, applies_to: RuleTarget::Route(wire.into()), steps: steps.iter().map(|&(take, object)| RouteStep::Object { take, object }).collect(), ..Default::default() }
}

#[test]
fn a_way_is_led_through_a_duct_or_round_it() {
    let e = frame();
    let short = way(&e, &Steps::default()).unwrap();
    assert_eq!(ducts(&short), [1, 3, 2]);
    assert_eq!(short, Network::new(&e).route(WireEnd::at(p(100.0, 80.0)), WireEnd::at(p(100.0, 560.0)), Some(WIRE), &|_, _, _| 1.0));
    for led in [steps(&[4], &[]), steps(&[], &[3]), steps(&[1, 4, 2], &[3])] {
        let long = way(&e, &led).unwrap();
        assert_eq!(ducts(&long), [1, 4, 2], "{led:?}");
        // Into the duct, along the three ducts, out of the last.
        assert!((long.plate_length - (40.0 + 480.0 + 400.0 + 480.0 + 40.0)).abs() < 0.5, "{led:?}: {}", long.plate_length);
        assert_eq!((long.points[0], long.points[long.points.len() - 1]), (p(100.0, 80.0), p(100.0, 560.0)));
    }
}

#[test]
fn a_way_does_not_only_dip_into_a_duct() {
    let e = frame();
    assert!(way(&e, &steps(&[5], &[])).is_none(), "it ends blind: there is no way on out of it");
    assert_eq!(way(&e, &steps(&[4, 3], &[])).map(|r| ducts(&r)), Some(vec![1, 3, 2, 4, 1, 3, 2]), "round by the long one first, then down the short one");
    assert!(way(&e, &steps(&[99], &[])).is_none(), "no such duct");
    assert!(way(&e, &steps(&[], &[1, 2, 3, 4, 5])).is_none(), "no duct left, and without the steps there is a way");
}

#[test]
fn a_way_is_led_along_a_path_that_admits_it() {
    let mut e = frame();
    let points = [p(450.0, 120.0), p(450.0, 520.0)].map(|q| e.plate_point(q, 50.0)).to_vec();
    e.paths.push(RoutingPath { id: 9, points, width: 40.0, ..Default::default() });
    let r = way(&e, &steps(&[9], &[])).unwrap();
    assert!(r.points.contains(&p(450.0, 120.0)) && r.points.contains(&p(450.0, 520.0)), "{:?}", r.points);
    assert_eq!(ducts(&way(&e, &steps(&[], &[3])).unwrap()), [1, 2], "round the left duct by the path");
    assert_eq!(ducts(&way(&e, &steps(&[], &[3, 9])).unwrap()), [1, 4, 2]);
    // Hard limits: no rule overrules them.
    for change in [|x: &mut RoutingPath| x.closed = true, |x: &mut RoutingPath| x.kind = PathKind::Cables, |x: &mut RoutingPath| x.classes = vec![Class::Power]] {
        let mut e = e.clone();
        change(&mut e.paths[0]);
        assert!(way(&e, &steps(&[9], &[])).is_none());
    }
}

#[test]
fn a_duct_that_is_full_is_taken_by_rule_and_costs_choose_the_rest() {
    let e = frame();
    let net = Network::new(&e);
    let full = |d: u64, _: f32, _: f32| if d == 3 { 100.0 } else { 1.0 };
    let (from, to) = (WireEnd::at(p(100.0, 80.0)), WireEnd::at(p(100.0, 560.0)));
    assert_eq!(ducts(&net.route(from, to, Some(WIRE), &full)), [1, 4, 2]);
    assert_eq!(ducts(&net.led(from, to, Some(WIRE), &full, &steps(&[3], &[])).unwrap()), [1, 3, 2]);
}

#[test]
fn the_higher_rule_wins_and_the_others_hold() {
    let (key, through, avoid) = ("-K1:2|-X1:1", Take::Through, Take::Avoid);
    let e = frame();
    let led = |rules: &[RouteRule]| {
        let layout = Layout { route_rules: rules.to_vec(), ..Default::default() };
        let steps = WireRules::new(&layout).steps(&wire("-K1:2", "-X1:1"));
        let (r, ruled) = follow(&steps, true, |s| way(&e, s));
        (r.map(|r| ducts(&r)), ruled.skipped.iter().map(|(s, by)| (s.rule, s.index, *by)).collect::<Vec<_>>())
    };
    let (a, b) = (rule(11, key, &[(through, 3)]), rule(12, key, &[(avoid, 3), (avoid, 5)]));
    assert_eq!(led(&[a.clone(), b.clone()]), (Some(vec![1, 3, 2]), vec![(12, 0, Some(11))]));
    assert_eq!(led(&[b, a]), (Some(vec![1, 4, 2]), vec![(11, 0, Some(12))]));
    // Steps there is no way for are skipped, the others still hold.
    assert_eq!(led(&[rule(11, key, &[(through, 5), (through, 4)])]), (Some(vec![1, 4, 2]), vec![(11, 0, None)]));
    assert_eq!(led(&[rule(11, key, &[(through, 99)])]), (None, vec![(11, 0, None)]));
    assert_eq!(led(&[rule(11, "-K1:4|-X1:1", &[(through, 4)])]), (None, vec![]), "another wire");
}

#[test]
fn a_rule_goes_before_a_preferred_duct_but_not_through_a_closed_one() {
    let mut e = frame();
    let way = |e: &Enclosure, steps: &Steps| Network::new(e).led(WireEnd::at(p(280.0, 80.0)), WireEnd::at(p(280.0, 560.0)), Some(WIRE), &|_, _, _| 1.0, steps);
    assert_eq!(ducts(&way(&e, &Steps::default()).unwrap()), [1, 3, 2]);
    e.items[3].preferred = true;
    assert_eq!(ducts(&way(&e, &Steps::default()).unwrap()), [1, 4, 2]);
    assert_eq!(ducts(&way(&e, &steps(&[3], &[])).unwrap()), [1, 3, 2]);
    assert_eq!(ducts(&way(&e, &steps(&[], &[4])).unwrap()), [1, 3, 2]);
    e.items[2].closed = true;
    assert!(way(&e, &steps(&[3], &[])).is_none());
}

#[test]
fn a_rule_holds_for_the_wire_either_way_round() {
    let rules = [rule(11, "-X1:1|-K1:2", &[(Take::Through, 1), (Take::Through, 2)])];
    let layout = Layout { route_rules: rules.to_vec(), ..Default::default() };
    let rules = WireRules::new(&layout);
    let order = |a: &str, b: &str| rules.steps(&wire(a, b)).iter().map(|s| (s.object, s.index)).collect::<Vec<_>>();
    assert_eq!(order("-X1:1", "-K1:2"), [(1, 0), (2, 1)]);
    assert_eq!(order("-K1:2", "-X1:1"), [(2, 1), (1, 0)]);
    let applies = |to: &str| rules.applies(0, "-K1:2", to, "", Class::default);
    assert!(applies("-X1:1") && !applies("-X1:2"));
}

/// Two cabinets apart from each other with the ducts 1 to 5 and 11 to 15.
fn two_cabinets(rules: Vec<RouteRule>) -> Layout {
    let mut far = Enclosure { id: 102, ..frame() };
    far.items.iter_mut().for_each(|i| i.id += 10);
    Layout { enclosures: vec![Enclosure { id: 101, ..frame() }, far].into(), route_rules: rules, ..Default::default() }
}

fn general(id: u64, applies_to: RuleTarget, steps: &[(Take, u64)]) -> RouteRule {
    RouteRule { applies_to, ..rule(id, "", steps) }
}

fn objects(layout: &Layout, w: &RuledWire) -> Vec<u64> {
    WireRules::new(layout).steps(w).iter().map(|s| s.object).collect()
}

#[test]
fn a_general_rule_holds_for_what_it_names_in_its_line_up() {
    let avoid = |id: u64, target: RuleTarget, duct: u64| general(id, target, &[(Take::Avoid, duct)]);
    let layout = two_cabinets(vec![
        avoid(51, RuleTarget::Potential("24V".into()), 1),
        avoid(52, RuleTarget::Class(Class::Signal), 2),
        avoid(53, RuleTarget::Cables, 3),
        avoid(54, RuleTarget::Wires, 4),
        avoid(55, RuleTarget::Wires, 14),
        avoid(56, RuleTarget::Wires, 99),
        avoid(57, RuleTarget::Potential(String::new()), 5),
    ]);
    let w = wire("-K1:2", "-X1:1");
    assert_eq!(objects(&layout, &w), [1, 4], "nothing of the other cabinet, of a duct that is gone or of another potential");
    assert_eq!(objects(&layout, &RuledWire { enclosures: (1, 1), ..wire("-K1:2", "-X1:1") }), [14]);
    assert_eq!(objects(&layout, &RuledWire { potential: "", class: Class::Signal, ..wire("-K1:2", "-X1:1") }), [2, 4]);
    assert_eq!(objects(&layout, &RuledWire { usable: false, ..wire("-K1:2", "-X1:1") }), [0; 0], "it cannot be led");
    let cable = |potential: &str, class: Class| cable_steps(&layout, "-W1", potential, class).iter().map(|s| s.object).collect::<Vec<_>>();
    assert_eq!(cable("24V", Class::Control), [1, 3]);
    assert_eq!(cable("", Class::Signal), [2, 3]);
}

/// Laid by hand by the rule `id`, with one point on `on`.
fn laid(id: u64, key: &str, on: Option<Surface>) -> RouteRule {
    let mut r = RouteRule { id, applies_to: RuleTarget::Route(key.into()), ..Default::default() };
    r.lay(vec![ControlPoint { on, ..Default::default() }], false, None, Vec::new());
    r
}

#[test]
fn a_rule_that_lays_a_route_by_hand_stands_alone() {
    let key = "-K1:2|-X1:1";
    let general = || vec![general(51, RuleTarget::Wires, &[(Take::Avoid, 1)]), general(52, RuleTarget::Cables, &[(Take::Avoid, 1)])];
    let steps = |rules: Vec<RouteRule>| WireRules::new(&two_cabinets(rules)).steps(&wire("-K1:2", "-X1:1")).iter().map(|s| (s.object, s.below)).collect::<Vec<_>>();
    // Its own rule above the points leads it, and the general ones hold beside that one.
    let own = || rule(53, key, &[(Take::Avoid, 2)]);
    let mut rules = vec![own(), laid(61, key, None)];
    rules.extend(general());
    assert_eq!(steps(rules), [(2, false), (1, true)]);
    // Above the points, a general rule leads it as well.
    let mut rules = general();
    rules.extend([own(), laid(61, key, None)]);
    assert_eq!(steps(rules), [(1, false), (2, false)]);
    let mut rules = vec![laid(61, key, None), laid(62, "-W1", None)];
    rules.extend(general());
    let layout = two_cabinets(rules);
    assert_eq!(objects(&layout, &wire("-K1:4", "-X1:2")), [1]);
    assert!(cable_steps(&layout, "-W1", "", Class::Power).is_empty() && !cable_steps(&layout, "-W2", "", Class::Power).is_empty());
    // A general rule above the points leads the cable too.
    let mut rules = general();
    rules.push(laid(62, "-W1", None));
    assert!(!cable_steps(&two_cabinets(rules), "-W1", "", Class::Power).is_empty());
    // Points on the door say nothing of the plate.
    let mut rules = vec![laid(61, key, Some(Surface::Face(Face::Door)))];
    rules.extend(general());
    rules.push(own());
    assert_eq!(steps(rules), [(1, false), (2, false)]);
}

#[test]
fn the_order_of_the_list_decides_between_general_and_special_rules() {
    let e = frame();
    let led = |rules: Vec<RouteRule>| {
        let layout = two_cabinets(rules);
        let (r, ruled) = follow(&WireRules::new(&layout).steps(&wire("-K1:2", "-X1:1")), true, |s| way(&e, s));
        (ducts(&r.unwrap()), ruled.skipped.iter().map(|(s, by)| (s.rule, *by)).collect::<Vec<_>>())
    };
    let (all, one) = (general(51, RuleTarget::Potential("24V".into()), &[(Take::Avoid, 3)]), rule(52, "-K1:2|-X1:1", &[(Take::Through, 3)]));
    assert_eq!(led(vec![all.clone()]), (vec![1, 4, 2], vec![]));
    assert_eq!(led(vec![one.clone(), all.clone()]), (vec![1, 3, 2], vec![(51, Some(52))]));
    assert_eq!(led(vec![all, one]), (vec![1, 4, 2], vec![(52, Some(51))]));
}

#[test]
fn the_ducts_of_general_rules_are_taken_in_the_order_they_come() {
    let through = |id: u64, ducts: &[u64]| general(id, RuleTarget::Wires, &ducts.iter().map(|&d| (Take::Through, d)).collect::<Vec<_>>());
    let order = |rules: Vec<RouteRule>, turned: bool| {
        let layout = two_cabinets(rules);
        let (a, b) = (p(100.0, 80.0), p(100.0, 560.0));
        let w = RuledWire { at: if turned { (b, a) } else { (a, b) }, ..wire("-K1:2", "-X1:1") };
        joined(&WireRules::new(&layout).steps(&w)).through
    };
    // The steps of one rule: from whichever end the wire starts.
    assert_eq!(order(vec![through(51, &[1, 4, 2])], false), [1, 4, 2]);
    assert_eq!(order(vec![through(51, &[1, 4, 2])], true), [2, 4, 1]);
    // Those of two rules: along the way, not by their priority.
    assert_eq!(order(vec![through(51, &[2]), through(52, &[1])], false), [1, 2]);
    assert_eq!(order(vec![through(51, &[2]), through(52, &[1])], true), [2, 1]);
}

fn routed(from: &str, to: &str, potential: &str, skipped: Vec<(Step, Option<u64>)>) -> RoutedWire {
    let mut w: RoutedWire = serde_json::from_value(serde_json::json!({
        "enclosure": 0, "from": from, "to": to, "net": potential, "potential": potential, "color": "", "cross_section": "", "number": "", "cable": "",
        "route": { "points": [], "plate_length": 0.0, "via_ducts": true, "runs": [] }, "length": 0.0, "items": [0, 0], "ends": ["Centre", "Centre"], "door": [null, null], "door_routes": [null, null],
        "terminals": [null, null], "axes": [null, null], "legs": [],
    }))
    .unwrap();
    w.ruled = Ruled { led: skipped.is_empty(), skipped, ..Default::default() };
    w
}

#[test]
fn a_general_rule_is_reported_once_for_each_reason() {
    let mut layout = two_cabinets(vec![
        rule(50, "-K1:2|-X1:1", &[(Take::Avoid, 3)]),
        general(51, RuleTarget::Potential("24V".into()), &[(Take::Through, 3), (Take::Avoid, 1), (Take::Avoid, 99)]),
        general(52, RuleTarget::Potential("N14".into()), &[(Take::Avoid, 1)]),
        general(53, RuleTarget::Cables, &[(Take::Through, 9)]),
    ]);
    layout.enclosures[0].paths.push(RoutingPath { id: 9, name: "P1".into(), kind: PathKind::Wires, ..Default::default() });
    // The second one is in the other cabinet, which the rules have nothing to do with.
    layout.route_rules.splice(0..0, [laid(61, "-K9:1|-X1:9", None), laid(62, "-K8:1|-X1:8", None)]);
    let step = |rule: u64, index: usize, take: Take, object: u64| Step { rule, index, take, object, at: 0.0, below: false };
    let mut wiring: Vec<RoutedWire> = (1..=5).map(|n| routed(&format!("-K{n}:2"), &format!("-X1:{n}"), "24V", vec![(step(51, 1, Take::Avoid, 1), None)])).collect();
    wiring[0].ruled.skipped.push((step(51, 0, Take::Through, 3), Some(50)));
    wiring.push(routed("-K9:1", "-X1:9", "24V", Vec::new()));
    wiring.push(RoutedWire { enclosure: 1, ..routed("-K8:1", "-X1:8", "24V", Vec::new()) });
    // What lays them by hand leads them, no rule for ducts.
    wiring[5..].iter_mut().for_each(|w| w.ruled.led = false);
    let refused = Ruled { led: false, skipped: vec![(step(53, 0, Take::Through, 9), None)], ..Default::default() };
    let prj = Project { layout, ..Default::default() };
    let cables = [RuledCable { tag: "-W1", class: Class::Power, enclosures: &[0], ruled: &refused }];
    let said: Vec<String> = problems(&prj, &wiring, &cables, &|_| false, &|_| false).iter().map(|i| i.message()).filter(|m| !m.starts_with("Routing rule 3:")).collect();
    let name = prj.layout.enclosures[0].name.clone();
    assert_eq!(said, [
        "Routing rule 4: what has control points or follows another route is not led by it: -K9:1 – -X1:9".to_string(),
        "Routing rule 4: step 1 is overruled by routing rule 3 for -K1:2 – -X1:1".to_string(),
        format!("Routing rule 4: no way avoids the cable duct at 300 / 120 mm ({name}), step 2 is skipped for -K1:2 – -X1:1, -K2:2 – -X1:2, -K3:2 – -X1:3, … (+2)"),
        "Routing rule 4: the cable duct, routing path or door crossing of step 3 is gone, the step is skipped".to_string(),
        "Routing rule 5: it applies to nothing in the panel layout (potential N14)".to_string(),
        format!("Routing rule 6: the routing path P1 ({name}) does not admit them, step 1 is skipped for -W1"),
    ]);
}

#[test]
fn the_rules_that_decided_a_way_are_told() {
    let mut layout = two_cabinets(vec![
        general(51, RuleTarget::Potential("24V".into()), &[(Take::Avoid, 3), (Take::Through, 5)]),
        general(52, RuleTarget::Potential("N14".into()), &[(Take::Avoid, 1)]),
        rule(53, "-X1:1|-K1:2", &[(Take::Through, 4), (Take::Through, 3)]),
    ]);
    let step = |rule: u64, index: usize, take: Take, object: u64| Step { rule, index, take, object, at: 0.0, below: false };
    let ruled = Ruled { led: true, skipped: vec![(step(51, 1, Take::Through, 5), None), (step(53, 1, Take::Through, 3), Some(51))], ..Default::default() };
    let told = |layout: &Layout, ruled: &Ruled| held(layout, &Laid { kind: RouteKind::Wire, key: "-K1:2|-X1:1", potential: "24V", class: Class::Control, enclosures: &[0], ruled });
    assert_eq!(told(&layout, &ruled), [step(51, 0, Take::Avoid, 3), step(53, 0, Take::Through, 4)]);
    assert!(told(&layout, &Ruled { led: false, ..ruled.clone() }).is_empty());
    // The points of a rule below them change nothing.
    layout.route_rules.push(laid(61, "-K1:2|-X1:1", None));
    assert_eq!(told(&layout, &ruled), [step(51, 0, Take::Avoid, 3), step(53, 0, Take::Through, 4)]);
}

#[test]
fn a_wire_is_led_by_choosing_a_duct() {
    let mut prj = Project { layout: two_cabinets(vec![general(51, RuleTarget::Wires, &[(Take::Avoid, 4)])]), ..Default::default() };
    let id = lead_wire(&mut prj, "-K1:2|-X1:1", ("24V", Class::Control), Take::Through, 4);
    assert_eq!((prj.layout.route_rules[0].id, prj.layout.route_rules.len()), (id, 2), "before the general rules");
    // The same wire from its other end: its rule gets the step.
    assert_eq!(lead_wire(&mut prj, "-X1:1|-K1:2", ("24V", Class::Control), Take::Avoid, 3), id);
    assert_eq!(lead_wire(&mut prj, "-K1:2|-X1:1", ("24V", Class::Control), Take::Avoid, 4), id);
    let steps: Vec<_> = prj.layout.route_rules[0].objects().map(|(_, t, o)| (t, o)).collect();
    assert_eq!(steps, [(Take::Avoid, 4), (Take::Avoid, 3)]);
}

#[test]
fn the_rule_of_a_wire_moves_up_only_past_a_rule_that_disagrees() {
    let lead = |above: RouteRule, by_hand: Option<usize>| {
        let layout = two_cabinets(vec![above, general(52, RuleTarget::Cables, &[(Take::Avoid, 4)]), rule(53, "-X1:1|-K1:2", &[(Take::Avoid, 5)])]);
        let mut prj = Project { layout, ..Default::default() };
        if let Some(n) = by_hand {
            prj.layout.route_rules.insert(n, laid(61, "-K1:2|-X1:1", None));
        }
        assert_eq!(lead_wire(&mut prj, "-K1:2|-X1:1", ("24V", Class::Control), Take::Through, 4), 53);
        let r = prj.layout.route_rules.iter().find(|r| r.id == 53).unwrap();
        assert_eq!(r.objects().map(|(_, t, o)| (t, o)).collect::<Vec<_>>(), [(Take::Avoid, 5), (Take::Through, 4)]);
        prj.layout.route_rules.iter().map(|r| r.id).collect::<Vec<_>>()
    };
    let wires = |potential: &str, steps: &[(Take, u64)]| general(51, RuleTarget::Potential(potential.into()), steps);
    assert_eq!(lead(wires("24V", &[(Take::Avoid, 4)]), None), [53, 51, 52], "the others keep their order");
    assert_eq!(lead(wires("24V", &[(Take::Through, 4), (Take::Avoid, 3)]), None), [51, 52, 53], "it agrees about the duct");
    assert_eq!(lead(wires("N14", &[(Take::Avoid, 4)]), None), [51, 52, 53], "for other wires");
    assert_eq!(lead(wires("24V", &[(Take::Avoid, 4)]), Some(3)), [53, 51, 52, 61], "above what lays it by hand too");
    assert_eq!(lead(wires("N14", &[(Take::Avoid, 4)]), Some(0)), [53, 61, 51, 52], "before its points");
}
