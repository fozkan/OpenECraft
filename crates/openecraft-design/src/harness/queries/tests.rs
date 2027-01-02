use super::*;
use crate::harness::wires as wires_of;
use crate::model::harness::{Node, Place, Segment};
use crate::model::routing3d::{RouteRule, RouteStep, RuleTarget, Take};
use crate::model::{Page, PageKind, SymbolInst};
use crate::netlist::{connection_key, Connection, Netlist, PinRef};
use crate::panel::RoutedWire;
use crate::routing3d::Routing;
use std::time::{Duration, Instant};

/// An analysis of connections alone.
#[derive(Default)]
struct Conns(Vec<Connection>, Netlist, Routing);

impl Wired for Conns {
    fn connections(&self) -> &[Connection] {
        &self.0
    }

    fn open(&self) -> &Netlist {
        &self.1
    }

    fn wiring(&self) -> &[RoutedWire] {
        &[]
    }

    fn routing(&self) -> &Routing {
        &self.2
    }

    fn harness_wires(&self, prj: &Project, h: &Harness) -> Arc<Vec<HarnessWire>> {
        Arc::new(wires_of(prj, self, &h.tag))
    }

    fn harness_topology(&self, prj: &Project, h: &Harness) -> Arc<Topology> {
        Arc::new(topology::build(prj, self, h, &wires_of(prj, self, &h.tag)))
    }
}

/// `n` harnesses of 200 wires between 20 connectors, each on a line of 60 segments.
fn harnesses(n: u64) -> (Project, Conns) {
    let mut prj = Project::default();
    let (mut page, mut conns) = (Page::new(1, "1", "", PageKind::Schematic), Vec::new());
    for h in 0..n {
        let first = page.symbols.len();
        let tag = |d: usize| format!("-A{h}X{d}");
        for i in 0..400 {
            page.symbols.push(SymbolInst { id: 10_000 + page.symbols.len() as u64, sym: "coil".into(), tag: tag(if i < 200 { i % 20 } else { (i * 7 + 3) % 20 }), ..Default::default() });
        }
        conns.extend((0..200).map(|i| (h, first + i, first + 200 + i)));
        let node = |i: usize| Node { id: 1000 + i as u64, name: format!("N{i}"), pos: [i as f32 * 100.0, 0.0, 0.0], connectors: if i.is_multiple_of(3) && i < 60 { vec![tag(i / 3).into()] } else { Vec::new() }, bend_radius: 0.0, ..Default::default() };
        let segment = |i: usize| Segment { id: 2000 + i as u64, name: format!("S{i}"), start: Place::Id(1000 + i as u64), end: Place::Id(1001 + i as u64), ..Default::default() };
        prj.harnesses.push(Harness { id: h + 1, tag: format!("-WH{h}"), nodes: (0..61).map(node).collect(), segments: (0..60).map(segment).collect(), ..Default::default() });
    }
    prj.pages = vec![page].into();
    let at = |sym: usize| PinRef { page: 0, sym, pin: 0 };
    let conns = conns.into_iter().enumerate().map(|(i, (h, a, b))| Connection {
        key: connection_key(&prj, at(a), at(b)),
        net: String::new(),
        potential: String::new(),
        a: at(a),
        b: at(b),
        color: "BK".into(),
        cross_section: "1.5".into(),
        wire_type: String::new(),
        feedthroughs: Vec::new(),
        number: (i + 1).to_string(),
        cable: String::new(),
        core: String::new(),
        harness: format!("-WH{h}"),
        joint: "",
        wires: Arc::new([]),
        part: String::new(),
        length: 0.0,
        description: String::new(),
        route_traced: false,
        planned: false,
    });
    let an = Conns(conns.collect(), Netlist::default(), Routing::default());
    (prj, an)
}

/// What the queries give for every harness, against the functions; returns the runs of both queries so far.
fn ask(q: &mut HarnessQueries, prj: &Project, an: &Conns, analysis: u64) -> (usize, usize) {
    for h in &prj.harnesses {
        let ws = wires_of(prj, an, &h.tag);
        assert_eq!(*q.wires(prj, an, analysis, h).unwrap(), ws, "{}", h.tag);
        assert_eq!(*q.topology(prj, an, analysis, h).unwrap(), topology::build(prj, an, h, &ws), "{}", h.tag);
    }
    (q.recomputed("harness_wires"), q.recomputed("harness_topology"))
}

#[test]
fn an_edit_of_one_harness_computes_no_other_one() {
    let (mut prj, mut an) = harnesses(3);
    let mut q = HarnessQueries::default();
    assert_eq!(ask(&mut q, &prj, &an, 1), (3, 3));
    // A moved node shows with the same analysis, and the next analysis of equal connections computes nothing.
    prj.harnesses[1].nodes[3].pos[1] = 250.0;
    assert_eq!(ask(&mut q, &prj, &an, 1), (4, 4));
    assert_eq!(ask(&mut q, &prj, &an, 2), (4, 4));
    // Its description, ends and protections are none of these results.
    prj.harnesses[1].description = "x".into();
    prj.harnesses[1].ends.push(Default::default());
    prj.harnesses[1].protections.push(Default::default());
    assert_eq!(ask(&mut q, &prj, &an, 3), (4, 4));
    // A wire that leaves a harness, and one whose colour changes.
    an.0[0].harness.clear();
    assert_eq!(ask(&mut q, &prj, &an, 4), (5, 5));
    an.0[450].color = "BU".into();
    assert_eq!(ask(&mut q, &prj, &an, 5), (6, 6));
    // Without its stored topology it is derived (a star, as nothing is routed), and a longer one is another star.
    (prj.harnesses[2].nodes, prj.harnesses[2].segments) = Default::default();
    assert_eq!(ask(&mut q, &prj, &an, 5), (7, 7));
    prj.harnesses[2].length = 3.0;
    assert_eq!(ask(&mut q, &prj, &an, 5), (8, 8));
    // A deleted harness takes its results along.
    let gone = prj.harnesses.remove(0);
    assert_eq!(ask(&mut q, &prj, &an, 6), (8, 8));
    assert!(!q.held.contains(&gone.id) && q.db.memos() == 4);
}

#[test]
fn a_harness_in_an_enclosure_moves_with_it_and_only_it_is_computed_again() {
    let (mut prj, an) = harnesses(3);
    let enclosure = |id: u64, name: &str| crate::panel::Enclosure { id, name: name.into(), width: 600.0, height: 800.0, depth: 250.0, ..Default::default() };
    prj.layout.enclosures = vec![enclosure(9001, "+A"), enclosure(9002, "+B")].into();
    let mut q = HarnessQueries::default();
    assert_eq!(ask(&mut q, &prj, &an, 1), (3, 3));
    prj.harnesses[1].space = 9002;
    let own = prj.harnesses[1].nodes[3].pos;
    assert_eq!(ask(&mut q, &prj, &an, 1), (4, 4));
    prj.layout.enclosures[0].width += 250.0;
    assert_eq!(ask(&mut q, &prj, &an, 2), (5, 5));
    let t = q.topology(&prj, &an, 2, &prj.harnesses[1]).unwrap();
    assert_eq!(t.nodes[3].pos[0], own[0] + 850.0 + crate::panel::LINEUP_GAP);
    // A moved node shows with the same analysis, in the enclosure too.
    prj.harnesses[1].nodes[3].pos[1] = 40.0;
    assert_eq!(ask(&mut q, &prj, &an, 2), (6, 6));
}

#[test]
fn a_changed_routing_rule_shows_with_the_same_analysis() {
    let (mut prj, an) = harnesses(1);
    let mut q = HarnessQueries::default();
    assert_eq!(ask(&mut q, &prj, &an, 1), (1, 1));
    prj.layout.route_rules.push(RouteRule { id: 1, applies_to: RuleTarget::Wires, steps: vec![RouteStep::Segment { take: Take::Avoid, segment: 2005 }], ..Default::default() });
    assert_eq!(ask(&mut q, &prj, &an, 1), (2, 2));
    assert!(!q.topology(&prj, &an, 1, &prj.harnesses[0]).unwrap().skipped.is_empty(), "the line has no other way");
    // A rule that names no segment is none of these results.
    prj.layout.route_rules.push(RouteRule { id: 2, applies_to: RuleTarget::Wires, ..Default::default() });
    assert_eq!(ask(&mut q, &prj, &an, 1), (2, 2));
}

#[test]
fn a_harness_that_cannot_be_told_from_another_one_is_left_to_the_functions() {
    let (mut prj, an) = harnesses(2);
    let mut q = HarnessQueries::default();
    assert!(q.wires(&prj, &an, 0, &prj.harnesses[0]).is_none(), "an analysis that was not built");
    prj.harnesses[1].id = 1;
    assert!(q.wires(&prj, &an, 1, &prj.harnesses[0]).is_none());
    prj.harnesses[1].id = 0;
    assert!(q.wires(&prj, &an, 1, &prj.harnesses[0]).is_some() && q.wires(&prj, &an, 1, &prj.harnesses[1]).is_none());
    (prj.harnesses[1].id, prj.harnesses[1].tag) = (2, "-WH0".into());
    assert!(q.topology(&prj, &an, 1, &prj.harnesses[1]).is_none());
}

/// The target of roadmap 2.42: 5 ms from a moved node to the routes and lengths of a harness of 200 wires and 60
/// segments among 20, in an optimised build; a debug build gets ten times as long.
#[test]
fn a_moved_node_gives_the_routes_and_lengths_in_time() {
    let (mut prj, an) = harnesses(20);
    let mut q = HarnessQueries::default();
    let runs = ask(&mut q, &prj, &an, 1);
    let took = (0..5u8)
        .map(|i| {
            prj.harnesses[7].nodes[30].pos[1] = 10.0 + f32::from(i);
            let start = Instant::now();
            let h = &prj.harnesses[7];
            let (ws, t) = (q.wires(&prj, &an, 1, h).unwrap(), q.topology(&prj, &an, 1, h).unwrap());
            let took = start.elapsed();
            assert!(ws.len() == 200 && t.routes.iter().all(Option::is_some));
            took
        })
        .min()
        .unwrap();
    assert_eq!((q.recomputed("harness_wires"), q.recomputed("harness_topology")), (runs.0 + 5, runs.1 + 5), "that harness only");
    println!("a moved node: {took:?}");
    assert!(took < openecraft_base::timing::limit(Duration::from_millis(if cfg!(debug_assertions) { 50 } else { 5 })), "{took:?}");
}

/// The same for a harness laid out in an enclosure: the ways its line-up is wired with.
#[test]
fn a_moved_node_gives_the_ways_of_the_wires_in_time() {
    use crate::panel::{Enclosure, ItemKind, PanelItem};
    let (mut prj, an) = harnesses(20);
    let item = |d: usize| PanelItem { id: 5000 + d as u64, kind: ItemKind::Device, tag: format!("-A7X{d}"), x: 20.0 + 50.0 * d as f32, y: 300.0, w: 40.0, h: 60.0, d: 50.0, ..Default::default() };
    prj.layout.enclosures = vec![Enclosure { id: 9001, name: "+A".into(), width: 1200.0, height: 800.0, depth: 250.0, items: (0..20).map(item).collect(), ..Default::default() }].into();
    prj.harnesses[7].space = 9001;
    let own: Vec<Connection> = an.0.iter().filter(|c| c.harness == "-WH7").cloned().collect();
    let took = (0..5u8)
        .map(|i| {
            prj.harnesses[7].nodes[30].pos[1] = 10.0 + f32::from(i);
            let start = Instant::now();
            let ways = crate::harness::routes::of(&prj, &own, &prj.harnesses[7]);
            let took = start.elapsed();
            assert_eq!(ways.len(), own.len());
            took
        })
        .min()
        .unwrap();
    println!("the ways: {took:?}");
    assert!(took < openecraft_base::timing::limit(Duration::from_millis(if cfg!(debug_assertions) { 50 } else { 5 })), "{took:?}");
}
