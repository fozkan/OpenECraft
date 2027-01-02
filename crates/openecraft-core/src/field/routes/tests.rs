use super::super::{place_of, plan, problems, FieldCable, Node, Place, Plan, Segment, SegmentKind, Status};
use super::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// The planning before roadmap 2.27 PR 4, with a search of its own: what [`plan`] is compared with.
mod before {
    use super::*;

    /// Number of connected parts of the network (nodes without segments count alone).
    fn islands(f: &Field) -> usize {
        let idx: HashMap<u64, usize> = f.nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        let mut parent: Vec<usize> = (0..f.nodes.len()).collect();
        fn root(p: &mut [usize], mut i: usize) -> usize {
            while p[i] != i {
                p[i] = p[p[i]];
                i = p[i];
            }
            i
        }
        for s in &f.segments {
            if let (Some(&a), Some(&b)) = (idx.get(&s.a), idx.get(&s.b)) {
                let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
                parent[ra] = rb;
            }
        }
        (0..f.nodes.len()).filter(|&i| root(&mut parent, i) == i).count()
    }

    /// Shortest path from `a` to `b` over the allowed segments; `cost` of a segment or
    /// `None` if it may not be used. Returns nodes and segments.
    fn shortest(f: &Field, a: u64, b: u64, cost: &dyn Fn(&Segment) -> Option<f32>) -> Option<(Vec<u64>, Vec<u64>)> {
        if a == b {
            return Some((vec![a], Vec::new()));
        }
        let mut adj: HashMap<u64, Vec<(u64, u64, f32)>> = HashMap::new();
        for s in &f.segments {
            let Some(c) = cost(s) else { continue };
            adj.entry(s.a).or_default().push((s.b, s.id, c));
            adj.entry(s.b).or_default().push((s.a, s.id, c));
        }
        // Costs in micrometres keep the heap ordered on integers.
        let mut dist: HashMap<u64, u64> = HashMap::from([(a, 0)]);
        let mut prev: HashMap<u64, (u64, u64)> = HashMap::new();
        let mut heap = BinaryHeap::from([Reverse((0u64, a))]);
        while let Some(Reverse((d, n))) = heap.pop() {
            if n == b {
                break;
            }
            if dist.get(&n).is_some_and(|&x| x < d) {
                continue;
            }
            for &(m, sid, c) in adj.get(&n).map(Vec::as_slice).unwrap_or(&[]) {
                let nd = d + (c * 1e6) as u64;
                if dist.get(&m).is_none_or(|&x| nd < x) {
                    dist.insert(m, nd);
                    prev.insert(m, (n, sid));
                    heap.push(Reverse((nd, m)));
                }
            }
        }
        let mut nodes = vec![b];
        let mut segs = Vec::new();
        let mut n = b;
        while n != a {
            let &(p, s) = prev.get(&n)?;
            nodes.push(p);
            segs.push(s);
            n = p;
        }
        nodes.reverse();
        segs.reverse();
        Some((nodes, segs))
    }

    /// Plans the field cables: every cable with at least one end placed in the plant
    /// layout is routed through the network, power first and thick cables before thin
    /// ones; segments that would be overfilled are avoided while there is another way.
    pub fn plan(prj: &Project, conns: &[Connection]) -> Plan {
        let f = &prj.field;
        let rules = &f.rules;
        let mut out = Plan { islands: islands(f), ..Default::default() };
        if f.is_empty() {
            return out;
        }
        struct Job {
            cable: String,
            class: Class,
            ends: [String; 2],
            places: [Option<(usize, bool)>; 2],
            diameter: f32,
            shielded: bool,
        }
        let mut jobs: Vec<Job> = Vec::new();
        for c in &prj.cables {
            let cores: Vec<&Connection> = conns.iter().filter(|x| x.cable == c.tag).collect();
            let Some((a, b)) = routing3d::cable_end_tags(prj, c, &cores) else { continue };
            let places = [place_of(prj, &a), place_of(prj, &b)];
            if places == [None, None] {
                continue;
            }
            jobs.push(Job {
                cable: c.tag.clone(),
                class: routing3d::class_of_cable(prj, c, &cores),
                ends: [a, b],
                places,
                diameter: routing3d::cable_diameter(c),
                shielded: routing3d::is_shielded(c),
            });
        }
        jobs.sort_by(|a, b| a.class.cmp(&b.class).then(b.diameter.total_cmp(&a.diameter)).then(crate::model::natural_cmp(&a.cable, &b.cable)));

        let mut used: BTreeMap<u64, SegmentUse> = BTreeMap::new();
        for job in jobs {
            let area = std::f32::consts::PI * (job.diameter / 2.0).powi(2);
            let def = f.routes.iter().find(|r| r.cable == job.cable);
            let avoid: &[u64] = def.map(|d| d.avoid.as_slice()).unwrap_or(&[]);
            let cost = |s: &Segment| {
                if (s.classes != 0 && s.classes & job.class.bit() == 0) || avoid.contains(&s.id) {
                    return None;
                }
                let full = match (s.capacity(rules.fill), used.get(&s.id)) {
                    (Some(cap), Some(u)) => u.area + area > cap,
                    (Some(cap), None) => area > cap,
                    _ => false,
                };
                Some(f.segment_length(s).max(0.001) * s.kind.factor() * if full { 20.0 } else { 1.0 })
            };
            let mut fc = FieldCable {
                cable: job.cable.clone(),
                class: job.class,
                ends: job.ends.clone(),
                places: job.places.map(|p| p.map(|x| x.0)),
                nodes: Vec::new(),
                segments: Vec::new(),
                network: 0.0,
                extra: [0.0; 2],
                length: 0.0,
                cut: 0.0,
                known: None,
                diameter: job.diameter,
                shielded: job.shielded,
                in_enclosure: job.places.map(|p| p.is_some_and(|x| x.1)),
                status: Status::Routed,
            };
            let (Some((pa, _)), Some((pb, _))) = (job.places[0], job.places[1]) else {
                let missing = if job.places[0].is_none() { &job.ends[0] } else { &job.ends[1] };
                fc.status = Status::NotPlaced(missing.clone());
                out.cables.push(fc);
                continue;
            };
            let mut stops = vec![f.places[pa].node];
            stops.extend(def.map(|d| d.via.clone()).unwrap_or_default());
            stops.push(f.places[pb].node);
            let mut route: Option<(Vec<u64>, Vec<u64>)> = Some((vec![stops[0]], Vec::new()));
            for w in stops.windows(2) {
                route = route.and_then(|(mut nodes, mut segs)| {
                    let (n, s) = shortest(f, w[0], w[1], &cost)?;
                    nodes.extend(n.into_iter().skip(1));
                    segs.extend(s);
                    Some((nodes, segs))
                });
            }
            let Some((nodes, segs)) = route else {
                fc.status = Status::NoPath;
                out.cables.push(fc);
                continue;
            };
            fc.network = segs.iter().filter_map(|&s| f.segment(s)).map(|s| f.segment_length(s)).sum();
            let drops = f.places[pa].drop + f.places[pb].drop;
            let cabinets = fc.in_enclosure.iter().filter(|e| **e).count() as f32 * rules.cabinet;
            fc.length = fc.network + drops + cabinets + 2.0 * rules.reserve;
            fc.cut = if rules.cut > 0.0 { (fc.length / rules.cut - 1e-4).ceil() * rules.cut } else { fc.length };
            for &s in &segs {
                let u = used.entry(s).or_insert_with(|| SegmentUse {
                    segment: s,
                    cables: Vec::new(),
                    area: 0.0,
                    capacity: f.segment(s).and_then(|x| x.capacity(rules.fill)),
                    classes: 0,
                });
                if !u.cables.contains(&job.cable) {
                    u.cables.push(job.cable.clone());
                    u.area += area;
                    u.classes |= job.class.bit();
                }
            }
            fc.nodes = nodes;
            fc.segments = segs;
            out.cables.push(fc);
        }
        out.cables.sort_by(|a, b| crate::model::natural_cmp(&a.cable, &b.cable));
        out.segments = used.into_values().collect();
        out.issues = problems(prj, &out);
        out
    }
}

fn conns_of(prj: &Project) -> Vec<Connection> {
    use crate::netlist::{connections, Netlist};
    connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false))
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

/// Lays a network of two halls under a project, no two ways in it equally long: trays, ladders and
/// free runs with sizes and classes, most ends of its cables placed, some routes with nodes to pass
/// and segments to avoid.
fn lay_network(prj: &mut Project, conns: &[Connection], rng: &mut Rng) {
    let mut nodes = Vec::new();
    for i in 0..40u64 {
        let id = prj.new_id();
        let (hall, x, y) = (i / 20, i % 5, i % 20 / 5);
        let off = |rng: &mut Rng| rng.below(3000) as f32 / 1000.0;
        prj.field.nodes.push(Node { id, x: (hall * 200 + x * 10) as f32 + off(rng), y: (y * 8) as f32 + off(rng), z: off(rng), ..Default::default() });
        nodes.push(id);
    }
    for i in 0..40usize {
        for (to, there) in [(i + 1, i % 5 < 4), (i + 5, i % 20 < 15), (i + 6, i % 5 < 4 && i % 20 < 15 && i % 3 == 0)] {
            if there && rng.below(10) > 0 {
                let id = prj.new_id();
                let kind = SegmentKind::ALL[rng.below(7) as usize];
                let classes = if rng.below(6) == 0 { Class::Power.bit() } else { 0 };
                let size = [0.0, 20.0, 40.0, 100.0][rng.below(4) as usize];
                prj.field.segments.push(Segment { id, a: nodes[i], b: nodes[to], kind, classes, width: size, height: size, ..Default::default() });
            }
        }
    }
    for c in prj.cables.clone() {
        let cores: Vec<&Connection> = conns.iter().filter(|x| x.cable == c.tag).collect();
        let Some((a, b)) = routing3d::cable_end_tags(prj, &c, &cores) else { continue };
        // Seldom from one hall into the other: there is no way.
        let hall = 20 * rng.below(2);
        for tag in [a, b] {
            if rng.below(8) > 0 && prj.field.places.iter().all(|p| p.tag != tag) {
                let hall = if rng.below(12) == 0 { 20 - hall } else { hall };
                let node = nodes[(hall + rng.below(20)) as usize];
                prj.field.places.push(Place { tag, node, drop: rng.below(5) as f32, ..Default::default() });
            }
        }
        if rng.below(4) == 0 {
            let (via, avoid) = (nodes[(hall + rng.below(20)) as usize], prj.field.segments[rng.below(40) as usize].id);
            let def = prj.field.route_mut(&c.tag);
            (def.via, def.avoid) = (vec![via], vec![avoid]);
        }
    }
}

#[test]
fn the_plan_of_the_demo_and_every_example_is_the_one_before() {
    let mut all = vec![("demo", crate::sample::demo_project())];
    all.extend(crate::sample::EXAMPLES.iter().map(|e| (e.key, (e.build)())));
    let mut rng = Rng(27);
    let (mut shipped, mut cables, mut routed, mut overfull) = (0, 0, 0, 0);
    for (key, prj) in all {
        let conns = conns_of(&prj);
        // As it ships: none has a plant network so far.
        shipped += prj.field.segments.len();
        assert!(plan(&prj, &conns) == before::plan(&prj, &conns), "{key} as it ships");
        for _ in 0..8 {
            let mut prj = prj.clone();
            lay_network(&mut prj, &conns, &mut rng);
            let (new, old) = (plan(&prj, &conns), before::plan(&prj, &conns));
            for (n, o) in new.cables.iter().zip(&old.cables) {
                assert_eq!(n, o, "{key}: route and length");
            }
            assert_eq!(new.segments, old.segments, "{key}: fill");
            assert!(new == old, "{key}: islands and problems");
            cables += new.cables.len();
            routed += new.cables.iter().filter(|c| c.routed()).count();
            overfull += new.segments.iter().filter(|u| u.capacity.is_some_and(|c| u.area > c)).count();
        }
    }
    println!("segments shipped {shipped}; with a network: {cables} cables, {routed} routed, {overfull} segments overfull");
    assert!(routed > 100 && routed < cables && overfull > 0, "{routed} of {cables} cables, {overfull} overfull");
}

fn way(id: u64, a: u64, b: u64, cost: f32) -> Way {
    Way { id, a, b, cost, classes: 0, capacity: None }
}

fn run(stops: &[u64]) -> Run {
    Run { cable: "-W1".into(), class: Class::Power, area: 100.0, stops: stops.to_vec(), avoid: Vec::new() }
}

#[test]
fn of_equal_ways_the_segment_ids_decide_not_the_records() {
    // From 1 to 4 over 2 or over 3, both 0.3 m, added up in another order.
    let mut ways = vec![way(14, 1, 2, 0.1), way(11, 2, 4, 0.2), way(12, 1, 3, 0.2), way(13, 3, 4, 0.1)];
    for _ in 0..4 {
        ways.rotate_left(1);
        for (stops, segments) in [([1, 4], [14, 11]), ([4, 1], [11, 14])] {
            let laid = lay(&Part { ways: ways.clone(), runs: vec![run(&stops)] });
            assert_eq!(laid.routes[0].as_ref().unwrap().1, segments, "{ways:?}");
        }
    }
    // A segment beside another.
    let laid = lay(&Part { ways: vec![way(9, 1, 2, 5.0), way(8, 1, 2, 5.0)], runs: vec![run(&[2, 1])] });
    assert_eq!(laid.routes[0], Some((vec![2, 1], vec![8])));
}

#[test]
fn the_parts_of_the_network_are_found_by_their_smallest_node() {
    let g = groups([(5, 9), (7, 3), (9, 7), (20, 10)].into_iter());
    assert_eq!([3, 5, 7, 9, 10, 20].map(|n| g[&n]), [3, 3, 3, 3, 10, 10]);
}

#[test]
fn a_cable_between_two_parts_or_at_a_missing_node_has_no_way() {
    let part = Part { ways: vec![way(1, 1, 2, 5.0)], runs: vec![run(&[1, 7]), run(&[7, 7]), run(&[1, 2])] };
    let laid = lay(&part);
    assert_eq!(laid.routes, [None, Some((vec![7], vec![])), Some((vec![1, 2], vec![1]))]);
}
