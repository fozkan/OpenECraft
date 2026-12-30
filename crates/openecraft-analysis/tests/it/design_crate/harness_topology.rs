use openecraft_core::analysis::Analysis;
use openecraft_core::harness::topology::*;
// uses of the module
use openecraft_core::harness::{joined, HarnessWire, Place};


use openecraft_core::model::Project;

use openecraft_core::harness::{space, wires};
use openecraft_core::model::routing3d::{RouteRule, RouteStep, RuleTarget, Take};
use openecraft_core::panel::{self, network::Steps};
use openecraft_core::parts::vec3::{dist, sub};
use openecraft_core::sample::demo_project;
use std::collections::BinaryHeap;

fn wire(n: &str, a: &str, b: &str, length: f32) -> HarnessWire {
    HarnessWire { number: n.into(), from: (a.into(), "1".into()), to: (b.into(), n.into()), cross_section: "0.75 mm²".into(), length, ..Default::default() }
}

#[test]
fn branch_lengths_fit_the_wire_lengths() {
    let b = branch_lengths(3, &[(0, 1, 1000.0), (0, 2, 700.0), (1, 2, 900.0)]);
    assert!((b[0].0 - 400.0).abs() < 1.0 && (b[1].0 - 600.0).abs() < 1.0 && (b[2].0 - 300.0).abs() < 1.0, "{b:?}");
}

#[test]
fn a_harness_outside_the_layout_is_a_star() {
    let prj = Project::default();
    let an = Analysis::default();
    let ws = vec![wire("1", "-A1", "-B1", 1000.0), wire("2", "-A1", "-C1", 700.0), wire("3", "-B1", "-C1", 900.0)];
    let t = derive(&prj, &an, &ws);
    assert_eq!(t.source, Source::Generated);
    // Three connectors and the common node, a branch to each connector.
    assert_eq!(t.nodes.len(), 4);
    assert_eq!(t.segments.len(), 3);
    assert!(t.nodes[3].connectors.is_empty());
    let a = t.node_of("-A1").unwrap();
    let branch = t.segments.iter().find(|s| s.end == a).unwrap();
    assert!((branch.length - 400.0).abs() < 1.0, "{}", branch.length);
    // Each wire runs over two branches; its length along the topology fits.
    assert_eq!(t.routes[0].as_ref().unwrap().len(), 2);
    assert!((t.wire_length(0).unwrap() - 1000.0).abs() < 2.0);
    assert!(t.segments.iter().all(|s| s.wires.len() == 2 && s.diameter > 0.0));
}

#[test]
fn the_demo_harness_follows_the_panel_routes() {
    let prj = demo_project();
    let an = Analysis::build(&prj);
    let t = of(&prj, &an, "-WH1").unwrap();
    assert_eq!(t.source, Source::Layout);
    let ws = wires(&prj, &an, "-WH1");
    // Every connector is at a node, every wire is routed through connected segments.
    for w in &ws {
        assert!(t.node_of(&w.from.0).is_some() && t.node_of(&w.to.0).is_some());
    }
    for (i, r) in t.routes.iter().enumerate() {
        let r = r.as_ref().unwrap_or_else(|| panic!("wire {} not routed", ws[i].number));
        let mut at = t.node_of(&ws[i].from.0).unwrap();
        for &s in r {
            let seg = &t.segments[s];
            assert!(seg.start == at || seg.end == at, "wire {}: segment {} does not continue at {}", ws[i].number, seg.id, t.nodes[at].id);
            at = if seg.start == at { seg.end } else { seg.start };
        }
        assert!(t.nodes[at].connectors.contains(&ws[i].to.0), "wire {} ends at {}", ws[i].number, t.nodes[at].name);
    }
    // Shared stretches: some segment carries more than one wire, none is empty.
    assert!(t.segments.iter().any(|s| s.wires.len() > 1));
    assert!(t.segments.iter().all(|s| !s.wires.is_empty() && s.points.len() >= 2));
    // Unique ids.
    let mut ids: Vec<&str> = t.nodes.iter().map(|n| n.name.as_str()).chain(t.segments.iter().map(|s| s.name.as_str())).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), t.nodes.len() + t.segments.len());
    let (min, max) = t.bounds();
    assert!(max[0] > min[0]);
}

#[test]
fn stored_topology_is_edited_and_routed() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let derived = of(&prj, &an, "-WH1").unwrap();
    assert_eq!(store(&mut prj, &an, "-WH1"), Some((derived.nodes.len(), derived.segments.len())));
    let t = of(&prj, &an, "-WH1").unwrap();
    assert_eq!(t.source, Source::Stored);
    assert_eq!(t.routes.iter().filter(|r| r.is_some()).count(), derived.routes.iter().filter(|r| r.is_some()).count());
    assert!((t.length() - derived.length()).abs() < 1.0);
    assert!(problems(&prj, &an, &prj.harnesses[0]).is_empty(), "{:?}", problems(&prj, &an, &prj.harnesses[0]));
    // A formboard length overrides the centre curve.
    prj.harnesses[0].segments[0].length = 1234.0;
    let t = of(&prj, &an, "-WH1").unwrap();
    assert_eq!(t.segments[0].length, 1234.0);
    assert!(t.segments[0].physical != 1234.0);
    assert!(clear(&mut prj, "-WH1"));
    assert!(!clear(&mut prj, "-WH1"));
    assert_eq!(of(&prj, &an, "-WH1").unwrap().source, Source::Layout);
    assert_eq!(store(&mut prj, &an, "-WH9"), None);
}

#[test]
fn problems_of_a_stored_topology() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    store(&mut prj, &an, "-WH1").unwrap();
    let h = &mut prj.harnesses[0];
    let connector = h.nodes.iter().find(|n| !n.connectors.is_empty()).unwrap().connectors[0].to_string();
    for n in &mut h.nodes {
        n.connectors.retain(|c| *c != connector);
    }
    h.segments[0].end = "N99".into();
    let dup = h.nodes[1].name.clone();
    h.nodes[0].name = dup.clone();
    h.nodes[2].bend_radius = 0.5;
    h.protections.push(openecraft_core::harness::Protection { id: 9001, name: "P1".into(), segment: "S99".into(), start: 0.0, end: 2.0, ..Default::default() });
    h.fixings.push(openecraft_core::harness::Fixing { id: 9002, name: "F1".into(), segment: Place::Id(h.segments[1].id), location: 0.5, ..Default::default() });
    let p = problems(&prj, &an, &prj.harnesses[0]);
    assert!(p.contains(&Problem::DuplicateId(dup)), "{p:?}");
    assert!(p.contains(&Problem::UnknownNode("S1".into(), "N99".into())), "{p:?}");
    assert!(p.contains(&Problem::UnknownSegment("P1".into(), "S99".into())));
    assert!(p.contains(&Problem::OutOfRange("P1".into())));
    assert!(p.contains(&Problem::ConnectorWithoutNode(connector)));
    assert!(p.iter().any(|x| matches!(x, Problem::BendRadius(..))), "{p:?}");
    assert!(!p.iter().any(|x| matches!(x, Problem::UnknownSegment(id, _) if id == "F1")));
}

#[derive(PartialEq)]
struct Visit(f32, usize);

impl Eq for Visit {}

impl PartialOrd for Visit {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Visit {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other.0.total_cmp(&self.0).then(other.1.cmp(&self.1))
    }
}

/// The search before roadmap 2.42 PR 4, to compare.
fn shortest(nodes: &[Node], segments: &[Segment], from: usize, to: usize) -> Option<Vec<usize>> {
    let mut best = vec![f32::MAX; nodes.len()];
    let mut via: Vec<Option<usize>> = vec![None; nodes.len()];
    let mut heap = BinaryHeap::new();
    best[from] = 0.0;
    heap.push(Visit(0.0, from));
    while let Some(Visit(d, n)) = heap.pop() {
        if n == to {
            break;
        }
        if d > best[n] {
            continue;
        }
        for (si, s) in segments.iter().enumerate() {
            let other = if s.start == n { s.end } else if s.end == n { s.start } else { continue };
            let nd = d + s.length.max(0.0);
            if nd < best[other] {
                best[other] = nd;
                via[other] = Some(si);
                heap.push(Visit(nd, other));
            }
        }
    }
    if best[to] == f32::MAX {
        return None;
    }
    let mut route = Vec::new();
    let mut n = to;
    while n != from {
        let si = via[n]?;
        route.push(si);
        n = if segments[si].start == n { segments[si].end } else { segments[si].start };
    }
    route.reverse();
    Some(route)
}

/// The segments of the shortest way.
fn way(nodes: &[Node], segments: &[Segment], from: usize, to: usize) -> Option<Vec<usize>> {
    Bundle::new(nodes.len(), segments).way(from, to, &Steps::default()).map(|w| w.0)
}

fn node(name: &str) -> Node {
    Node { id: 0, name: name.into(), pos: [0.0; 3], connectors: Vec::new(), bend_radius: 0.0 }
}

fn seg(id: u64, start: usize, end: usize, length: f32) -> Segment {
    Segment { id, name: String::new(), start, end, closed: false, points: Vec::new(), physical: length, length, wires: Vec::new(), diameter: 0.0 }
}

#[test]
fn shortest_way_through_the_segments() {
    let nodes = vec![node("A"), node("B"), node("C"), node("D")];
    // A–B–D is 2 + 2, A–C–D is 1 + 1.
    let mut segments = vec![seg(1, 0, 1, 2.0), seg(2, 1, 3, 2.0), seg(3, 0, 2, 1.0), seg(4, 2, 3, 1.0)];
    assert_eq!(way(&nodes, &segments, 0, 3), Some(vec![2, 3]));
    assert_eq!(way(&nodes, &segments, 3, 0), Some(vec![3, 2]));
    assert_eq!(way(&nodes, &segments[..1], 0, 3), None);
    assert_eq!(way(&nodes, &segments, 1, 1), Some(vec![]));
    // Closed, a segment is not used.
    segments[3].closed = true;
    assert_eq!(way(&nodes, &segments, 0, 3), Some(vec![0, 1]));
    segments[1].closed = true;
    assert_eq!(way(&nodes, &segments, 0, 3), None);
}

#[test]
fn of_two_equal_ways_the_one_of_the_segment_listed_first_is_taken_whatever_its_id() {
    let nodes = vec![node("A"), node("B")];
    for ids in [[5, 9, 7], [9, 7, 5], [7, 5, 9]] {
        let segments: Vec<Segment> = ids.iter().map(|&id| seg(id, 0, 1, 3.0)).collect();
        assert_eq!(way(&nodes, &segments, 0, 1), Some(vec![0]));
    }
}

#[test]
fn a_way_is_led_through_segments_in_order_and_round_others() {
    // A ladder: A–B–C above, D–E–F below, rungs A–D, B–E, C–F.
    let nodes: Vec<Node> = ["A", "B", "C", "D", "E", "F"].map(node).into();
    let segments = vec![seg(1, 0, 1, 1.0), seg(2, 1, 2, 1.0), seg(3, 3, 4, 1.0), seg(4, 4, 5, 1.0), seg(5, 0, 3, 1.0), seg(6, 1, 4, 1.0), seg(7, 2, 5, 1.0)];
    let bundle = Bundle::new(nodes.len(), &segments);
    let led = |through: &[u64], avoid: &[u64]| bundle.way(0, 2, &Steps { through: through.into(), avoid: avoid.into() }).map(|(w, l)| (w.iter().map(|&i| segments[i].id).collect::<Vec<_>>(), l));
    assert_eq!(led(&[], &[]), Some((vec![1, 2], 2000)));
    assert_eq!(led(&[], &[1]), Some((vec![5, 3, 6, 2], 4000)));
    assert_eq!(led(&[3], &[]), Some((vec![5, 3, 6, 2], 4000)));
    assert_eq!(led(&[3, 7], &[]), Some((vec![5, 3, 4, 7], 4000)));
    // Against the way, or gone: there is none.
    assert_eq!(led(&[2, 1], &[]), None);
    assert_eq!(led(&[99], &[]), None);
}

#[test]
fn the_search_gives_the_ways_of_the_one_before_except_for_ties() {
    let compare = |nodes: &[Node], segments: &[Segment], a: usize, b: usize| {
        let (new, old) = (way(nodes, segments, a, b), shortest(nodes, segments, a, b));
        let length = |w: &Option<Vec<usize>>| w.as_ref().map(|w| w.iter().map(|&i| f64::from(segments[i].length)).sum::<f64>());
        assert!(new == old || length(&new).zip(length(&old)).is_some_and(|(x, y)| (x - y).abs() < 0.01), "{new:?} {old:?}");
    };
    let mut seen = 0;
    for e in openecraft_core::sample::EXAMPLES {
        let mut prj = (e.build)();
        if prj.harnesses.is_empty() {
            continue;
        }
        let an = Analysis::build(&prj);
        for tag in prj.harnesses.iter().map(|h| h.tag.clone()).collect::<Vec<_>>() {
            store(&mut prj, &an, &tag);
            let t = of(&prj, &an, &tag).unwrap();
            for w in wires(&prj, &an, &tag) {
                if let (Some(a), Some(b)) = (t.node_of(&w.from.0), t.node_of(&w.to.0)) {
                    compare(&t.nodes, &t.segments, a, b);
                    seen += 1;
                }
            }
        }
    }
    let demo = dressed().0;
    let t = of(&demo, &Analysis::build(&demo), "-WH1").unwrap();
    (0..t.nodes.len()).for_each(|b| compare(&t.nodes, &t.segments, 0, b));
    // Networks with loops, which no example has.
    let nodes: Vec<Node> = (0..12).map(|i| node(&i.to_string())).collect();
    let mut n = 7u64;
    let mut next = |of: u64| {
        n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (n >> 33) % of
    };
    for _ in 0..200 {
        let segments: Vec<Segment> = (0..20).map(|i| seg(i + 1, next(12) as usize, next(12) as usize, (next(40) + 1) as f32 * 12.5)).collect();
        compare(&nodes, &segments, next(12) as usize, next(12) as usize);
    }
    assert!(seen > 0 || t.nodes.len() > 1);
}

#[test]
fn polylines() {
    let p = vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]];
    assert_eq!(polyline_length(&p), 20.0);
    assert_eq!(point_at(&p, 0.75), [10.0, 5.0, 0.0]);
    assert_eq!(point_at(&p, 0.0), [0.0; 3]);
    assert_eq!(simplify(vec![[0.0; 3], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 3.0, 0.0]]), vec![[0.0; 3], [10.0, 0.0, 0.0], [10.0, 3.0, 0.0]]);
    // The cells of a stretch are the same in both directions.
    let a = cells(&[[0.0; 3], [37.0, 81.0, 5.0]], 10.0);
    let mut b = cells(&[[37.0, 81.0, 5.0], [0.0; 3]], 10.0);
    b.reverse();
    assert_eq!(a, b);
}

/// The demo project with the topology of -WH1 stored, a sleeve and a clip on one of its segments.
fn dressed() -> (Project, Analysis, u64) {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    store(&mut prj, &an, "-WH1").unwrap();
    let segment = prj.harnesses[0].segments.last().unwrap().id;
    let h = &mut prj.harnesses[0];
    h.protections.push(openecraft_core::harness::Protection { id: 9001, name: "P1".into(), segment: Place::Id(segment), end: 1.0, ..Default::default() });
    h.fixings.push(openecraft_core::harness::Fixing { id: 9002, name: "F1".into(), segment: Place::Id(segment), location: 0.25, ..Default::default() });
    (prj, an, segment)
}

#[test]
fn storing_the_topology_again_keeps_the_ids_so_a_clip_stays_on_its_segment() {
    let (mut prj, an, segment) = dressed();
    let before = prj.harnesses[0].clone();
    let all = prj.object_ids();
    assert!(before.record_ids().all(|id| all.contains(&id)), "they are among the IDs of the project");
    // The list in another order, a name of the user, a moved branch point, a segment gone.
    let h = &mut prj.harnesses[0];
    h.segments.reverse();
    h.segments[0].name = "Door".into();
    if let Some(n) = h.nodes.iter_mut().find(|n| n.connectors.is_empty()) {
        n.pos[0] += 25.0;
    }
    let gone = h.segments.pop().filter(|s| s.id != segment).unwrap();
    store(&mut prj, &an, "-WH1").unwrap();
    let h = &prj.harnesses[0];
    let ends = |h: &openecraft_core::harness::Harness, id: u64| h.segments.iter().find(|s| s.id == id).map(|s| (s.name.clone(), s.start.clone(), s.end.clone(), s.points.clone()));
    let kept = ends(h, segment).unwrap();
    let old = ends(&before, segment).unwrap();
    assert_eq!((kept.0.as_str(), &kept.1, &kept.2, &kept.3), ("Door", &old.1, &old.2, &old.3));
    assert_eq!(h.fixings[0].segment, Place::Id(segment));
    let ids = |h: &openecraft_core::harness::Harness| h.nodes.iter().map(|n| n.id).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(ids(h), ids(&before), "every node is known again");
    // The one that comes back is a new segment: an ID is not given again, a name is free again.
    assert_eq!(h.segments.len(), before.segments.len());
    assert!(ends(h, gone.id).is_none());
    let mut names: Vec<&str> = h.segments.iter().map(|s| s.name.as_str()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), h.segments.len());
    assert!(problems(&prj, &an, h).is_empty(), "{:?}", problems(&prj, &an, h));
}

#[test]
fn a_sleeve_whose_segment_is_gone_covers_nothing_and_is_reported() {
    let (mut prj, an, segment) = dressed();
    let h = &mut prj.harnesses[0];
    let name = h.segments.pop().unwrap().name;
    // Another segment gets the name: the sleeve does not move to it.
    h.segments[0].name = name;
    let t = of(&prj, &an, "-WH1").unwrap();
    let h = &prj.harnesses[0];
    assert_eq!(t.covered(&h.protections[0].segment), Vec::<usize>::new());
    assert_eq!(t.covered(&Place::Unset).len(), t.segments.len());
    assert!(problems(&prj, &an, h).contains(&Problem::UnknownSegment("P1".into(), format!("#{segment}"))));
}

#[test]
fn deriving_again_keeps_a_clip_by_the_name_of_its_segment() {
    let (mut prj, an, segment) = dressed();
    let name = prj.harnesses[0].segments.iter().find(|s| s.id == segment).unwrap().name.clone();
    assert!(clear(&mut prj, "-WH1"));
    assert_eq!(prj.harnesses[0].fixings[0].segment, name.as_str().into());
    let t = of(&prj, &an, "-WH1").unwrap();
    assert_eq!(t.segments[t.segment_index(&prj.harnesses[0].fixings[0].segment).unwrap()].name, name);
    store(&mut prj, &an, "-WH1").unwrap();
    let h = &prj.harnesses[0];
    assert_eq!(h.fixings[0].segment, Place::Id(h.segments.iter().find(|s| s.name == name).unwrap().id));
}

#[test]
fn a_rule_sends_one_wire_the_longer_way_and_is_reported_when_the_segment_goes_or_closes() {
    let (mut prj, an, _) = dressed();
    let ws = wires(&prj, &an, "-WH1");
    let t = of(&prj, &an, "-WH1").unwrap();
    // A segment beside one that several wires run through, ten times as long.
    let (short, runs) = t.segments.iter().enumerate().find(|(_, s)| s.wires.iter().filter(|&&i| ws[i].cable.is_empty()).count() > 1).unwrap();
    let wire = *runs.wires.iter().find(|&&i| ws[i].cable.is_empty()).unwrap();
    let key = format!("{}|{}", joined(&ws[wire].from), joined(&ws[wire].to));
    let same: Vec<usize> = (0..ws.len()).filter(|&i| [format!("{}|{}", joined(&ws[i].from), joined(&ws[i].to)), format!("{}|{}", joined(&ws[i].to), joined(&ws[i].from))].contains(&key)).collect();
    let (id, rule) = (prj.new_id(), prj.new_id());
    let long = openecraft_core::model::harness::Segment { id, name: "SX".into(), length: runs.length * 10.0 + 1.0, ..prj.harnesses[0].segments[short].clone() };
    prj.harnesses[0].segments.push(long);
    let through = |prj: &Project| -> Vec<usize> {
        let t = of(prj, &an, "-WH1").unwrap();
        t.segment_index(&Place::Id(id)).map(|s| t.segments[s].wires.clone()).unwrap_or_default()
    };
    let said = |prj: &Project| openecraft_core::routing3d::manual::rule_problems(prj, &Analysis::build(prj)).iter().map(|i| i.message()).collect::<Vec<_>>();
    assert!(through(&prj).is_empty(), "the short one");
    prj.layout.route_rules.push(RouteRule { id: rule, applies_to: RuleTarget::Route(key.into()), steps: vec![RouteStep::Segment { take: Take::Through, segment: id }], ..Default::default() });
    assert_eq!(through(&prj), same, "this wire only");
    assert_eq!(said(&prj), Vec::<String>::new());
    // The wire routed as before for all but the harness: its cable ducts are not touched.
    assert_eq!(Analysis::build(&prj).wiring, an.wiring);
    // Closed, the wire takes the short way and the step is reported.
    prj.harnesses[0].segments.last_mut().unwrap().closed = true;
    assert!(through(&prj).is_empty());
    assert_eq!(said(&prj), ["Routing rule 1: the segment SX of the harness -WH1 is closed, step 1 is skipped"]);
    prj.harnesses[0].segments.pop();
    assert!(of(&prj, &an, "-WH1").unwrap().routes[wire].as_ref().unwrap().contains(&short));
    assert_eq!(said(&prj), ["Routing rule 1: the harness segment of step 1 is gone, the step is skipped"]);
}

#[test]
fn a_general_rule_leads_the_wires_of_the_harness_and_a_higher_rule_overrules_it() {
    let (mut prj, an, _) = dressed();
    let ws = wires(&prj, &an, "-WH1");
    let segment = of(&prj, &an, "-WH1").unwrap().segments.iter().find(|s| s.wires.iter().filter(|&&i| ws[i].cable.is_empty()).count() > 1).unwrap().id;
    // Twice this segment: the general rule prefers the second one, a rule above it keeps one wire out of it.
    let id = prj.new_id();
    let twin = openecraft_core::model::harness::Segment { id, name: "SX".into(), ..prj.harnesses[0].segments.iter().find(|s| s.id == segment).unwrap().clone() };
    prj.harnesses[0].segments.push(twin);
    let t = of(&prj, &an, "-WH1").unwrap();
    let first = t.segments[t.segment_index(&Place::Id(segment)).unwrap()].wires.clone();
    let single: Vec<usize> = first.iter().copied().filter(|&i| ws[i].cable.is_empty()).collect();
    let key = format!("{}|{}", joined(&ws[single[0]].from), joined(&ws[single[0]].to));
    let rule = |id: u64, applies_to: RuleTarget, take: Take, segment: u64| RouteRule { id, applies_to, steps: vec![RouteStep::Segment { take, segment }], ..Default::default() };
    prj.layout.route_rules = vec![rule(9101, RuleTarget::Route(key.into()), Take::Avoid, id), rule(9102, RuleTarget::Wires, Take::Through, id)];
    let t = of(&prj, &an, "-WH1").unwrap();
    let on = |id: u64| t.segments[t.segment_index(&Place::Id(id)).unwrap()].wires.clone();
    assert!(on(segment).contains(&single[0]) && !on(id).contains(&single[0]));
    assert!(single[1..].iter().all(|i| on(id).contains(i) || on(segment).iter().all(|x| x != i)));
    assert!(t.skipped.iter().any(|(w, s, by)| *w == single[0] && s.rule == 9102 && *by == Some(9101)));
    let said: Vec<String> = openecraft_core::routing3d::manual::rule_problems(&prj, &Analysis::build(&prj)).iter().map(|i| i.message()).collect();
    assert!(said.contains(&"Routing rule 2: step 1 is overruled by routing rule 1".to_string()), "{said:?}");
}

/// The demo project with the topology of -WH1 stored, -WH1 laid out in the first cabinet of the line-up its devices are in,
/// and that topology before it was laid out.
fn laid_out() -> (Project, usize, openecraft_core::harness::Harness) {
    let (mut prj, an, _) = dressed();
    let before = prj.harnesses[0].clone();
    let device = before.nodes.iter().flat_map(|n| &n.connectors).find_map(|c| panel::locate(&prj, c)).unwrap().0;
    let own = panel::lineup_of(&prj.layout, device)[0];
    space::place(&mut prj, &an, "-WH1", own).unwrap();
    (prj, own, before)
}

/// The nodes and curves of -WH1 in coordinates of its enclosure.
fn in_enclosure(prj: &Project) -> Vec<[f32; 3]> {
    let t = of(prj, &Analysis::build(prj), "-WH1").unwrap();
    let o = space::origin(&prj.layout, &prj.harnesses[0]);
    t.nodes.iter().map(|n| n.pos).chain(t.segments.iter().flat_map(|s| s.points.clone())).map(|q| sub(q, o)).collect()
}

fn equal(a: &[[f32; 3]], b: &[[f32; 3]]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| dist(*p, *q) < 0.01)
}

#[test]
fn a_harness_put_into_a_cabinet_and_taken_out_has_the_same_places() {
    let (mut prj, own, before) = laid_out();
    let h = &prj.harnesses[0];
    assert_eq!(h.space, prj.layout.enclosures[own].id);
    assert!(h.nodes.iter().any(|n| n.item != 0));
    assert_eq!(problems(&prj, &Analysis::build(&prj), h), Vec::new());
    let an = Analysis::build(&prj);
    assert!(space::release(&mut prj, &an, "-WH1") && !space::release(&mut prj, &an, "-WH1"));
    assert_eq!(prj.harnesses[0], before);
    // A harness without a topology gets the derived one.
    clear(&mut prj, "-WH1");
    space::place(&mut prj, &an, "-WH1", own).unwrap();
    assert!(prj.harnesses[0].nodes.iter().any(|n| n.item != 0) && !prj.harnesses[0].segments.is_empty());
    clear(&mut prj, "-WH1");
    assert_eq!(prj.harnesses[0].space, 0);
}

#[test]
fn a_wider_cabinet_to_the_left_leaves_the_bundle_in_its_cabinet() {
    let (mut prj, own, _) = laid_out();
    let left = panel::new_enclosure(&mut prj, panel::ENCLOSURE_PART, "+LEFT");
    prj.layout.enclosures.push(left);
    let left = prj.layout.enclosures.len() - 1;
    assert!(panel::bay_left_of(&mut prj, left, own));
    let (before, origin) = (in_enclosure(&prj), space::origin(&prj.layout, &prj.harnesses[0]));
    prj.layout.enclosures[left].width += 200.0;
    assert!((space::origin(&prj.layout, &prj.harnesses[0])[0] - origin[0] - 200.0).abs() < 0.01);
    assert!(equal(&in_enclosure(&prj), &before));
    // A device moved over to the neighbour is still reached, and its node stands there.
    let i = prj.harnesses[0].nodes.iter().position(|n| n.item != 0).unwrap();
    let item = prj.harnesses[0].nodes[i].item;
    let from = prj.layout.enclosures.iter().position(|e| e.item(item).is_some()).unwrap();
    let k = prj.layout.enclosures[from].items.iter().position(|it| it.id == item).unwrap();
    let moved = prj.layout.enclosures[from].items.remove(k);
    prj.layout.enclosures[left].items.push(moved);
    let an = Analysis::build(&prj);
    assert!(!problems(&prj, &an, &prj.harnesses[0]).iter().any(|p| matches!(p, Problem::OutOfReach(_) | Problem::ItemGone(_))));
    let (x, start) = (of(&prj, &an, "-WH1").unwrap().nodes[i].pos[0], panel::positions(&prj.layout)[left][0]);
    assert!(x >= start && x <= start + prj.layout.enclosures[left].width, "{x} {start}");
}

#[test]
fn a_moved_device_takes_its_node_along() {
    let (mut prj, _, stored) = laid_out();
    let h = prj.harnesses[0].clone();
    let i = h.nodes.iter().position(|n| n.item != 0).unwrap();
    let nodes = |prj: &Project| of(prj, &Analysis::build(prj), "-WH1").unwrap().nodes.iter().map(|n| n.pos).collect::<Vec<_>>();
    let before = nodes(&prj);
    let item = prj.layout.enclosures.iter_mut().flat_map(|e| &mut e.items).find(|it| it.id == h.nodes[i].item).unwrap();
    item.x += 37.0;
    let after = nodes(&prj);
    assert!((dist(before[i], after[i]) - 37.0).abs() < 0.1, "{:?} {:?}", before[i], after[i]);
    let others = |v: &[[f32; 3]]| h.nodes.iter().zip(v).filter(|(n, _)| n.item != h.nodes[i].item).map(|(_, q)| *q).collect::<Vec<_>>();
    assert!(equal(&others(&before), &others(&after)));
    // The kept results show it with the new analysis.
    let an = Analysis::build(&prj);
    let kept = openecraft_core::harness::Wired::harness_topology(&an, &prj, &prj.harnesses[0]);
    assert_eq!(*kept, build(&prj, &an, &prj.harnesses[0], &wires(&prj, &an, "-WH1")));
    // Taken out of the cabinet, the node stays at the moved device and the others go back.
    let mut out = prj.clone();
    space::release(&mut out, &an, "-WH1");
    let out: Vec<_> = out.harnesses[0].nodes.iter().map(|n| n.pos).collect();
    assert!(dist(out[i], after[i]) < 0.01, "{:?} {:?}", out[i], after[i]);
    assert_eq!(others(&out), others(&stored.nodes.iter().map(|n| n.pos).collect::<Vec<_>>()));
}

#[test]
fn a_harness_stored_again_keeps_its_enclosure_its_nodes_and_their_devices() {
    let (mut prj, ..) = laid_out();
    let h = prj.harnesses[0].clone();
    // Derived from the ways the panel gives its wires, not from its own bundle.
    let mut free = prj.clone();
    free.harnesses[0].space = 0;
    store(&mut prj, &Analysis::build(&free), "-WH1").unwrap();
    // A connector outside the layout stands at the length of its wires, which the stored bundle gives: it may move.
    let kept = |h: &openecraft_core::harness::Harness| h.nodes.iter().filter(|n| n.item != 0 || n.connectors.is_empty()).cloned().collect::<Vec<_>>();
    assert_eq!((prj.harnesses[0].space, kept(&prj.harnesses[0])), (h.space, kept(&h)));
    assert!(prj.harnesses[0].nodes.iter().map(|n| n.id).eq(h.nodes.iter().map(|n| n.id)));
}

#[test]
fn what_a_harness_in_a_cabinet_misses_there_is_reported() {
    let (prj, own, _) = laid_out();
    let found = |prj: &Project| problems(prj, &Analysis::build(prj), &prj.harnesses[0]);
    let node = prj.harnesses[0].nodes.iter().find(|n| n.item != 0).unwrap().clone();
    // The device leaves the layout: its node stays where it was mounted.
    let mut gone = prj.clone();
    gone.layout.enclosures.iter_mut().for_each(|e| e.items.retain(|it| it.id != node.item));
    assert!(found(&gone).contains(&Problem::ItemGone(node.name.clone())), "{:?}", found(&gone));
    let t = of(&gone, &Analysis::build(&gone), "-WH1").unwrap();
    let at = t.nodes.iter().find(|n| n.id == node.id).unwrap().pos;
    assert!(dist(sub(at, space::origin(&gone.layout, &gone.harnesses[0])), node.pos) < 0.01);
    // It is laid out in a cabinet that stands apart from its devices.
    let mut apart = prj.clone();
    let other = panel::new_enclosure(&mut apart, panel::ENCLOSURE_PART, "+APART");
    apart.harnesses[0].space = other.id;
    apart.layout.enclosures.push(other);
    assert!(found(&apart).iter().any(|p| matches!(p, Problem::OutOfReach(_))), "{:?}", found(&apart));
    // The cabinet is gone.
    let mut without = prj.clone();
    without.harnesses[0].space = without.new_id();
    assert!(found(&without).contains(&Problem::SpaceGone));
    assert!(!found(&prj).contains(&Problem::SpaceGone) && own < prj.layout.enclosures.len());
}

#[test]
fn a_harness_in_a_room_reaches_the_devices_in_its_cabinets() {
    use openecraft_core::routing3d::room::cabinet_in_room;
    let (prj, r, c) = crate::design_crate::routing3d_room::pump_room();
    let cabinet = &prj.layout.enclosures[c];
    let it = cabinet.items.iter().find(|it| it.tag == "-QM1").unwrap();
    let mut h = openecraft_core::harness::Harness { tag: "-WH1".into(), space: prj.layout.enclosures[r].id, ..Default::default() };
    h.nodes.push(openecraft_core::model::harness::Node { id: 1, item: it.id, ..Default::default() });
    let front = panel::face_point(cabinet, it.face, [it.x + it.w / 2.0, it.y + it.h / 2.0, it.z + it.d]);
    let shown = space::in_layout(&prj, &Analysis::build(&prj), &h);
    let want = cabinet_in_room(&prj, &panel::site_poses(&prj), r, c, front);
    assert!(dist(sub(shown.nodes[0].pos, panel::positions(&prj.layout)[r]), want) < 0.1, "{:?} {want:?}", shown.nodes[0].pos);
}
