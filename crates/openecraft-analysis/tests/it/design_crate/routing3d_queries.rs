use openecraft_core::routing3d::queries::*;
// uses of the module
use openecraft_core::routing3d::{Job, Routing, ROUTING_THREADS};
use openecraft_core::model::Project;
use openecraft_core::panel::{self, RoutedWire};
use openecraft_query::{Db, Error, Query};
use std::collections::{BTreeMap, BTreeSet};
use openecraft_core::netlist::{Connection, NetQueries, Netlist};
use openecraft_core::sample::EXAMPLES;

fn inputs(prj: &Project) -> (Vec<RoutedWire>, Vec<Connection>, Netlist) {
    let mut q = NetQueries::default();
    q.sync(prj);
    let (nl, open) = q.netlists(prj);
    let conns = Vec::clone(&q.connections(prj, &nl, &open));
    let (wiring, _) = panel::virtual_wiring(prj, &conns);
    (wiring, conns, Netlist::clone(&open))
}

/// The routing by components and by the router on the whole project, with the wires.
fn both(prj: &Project, queries: &mut RouteQueries) -> ((Routing, Vec<RoutedWire>), (Routing, Vec<RoutedWire>)) {
    let (wiring, conns, open) = inputs(prj);
    let jobs = openecraft_core::routing3d::jobs(prj, &wiring, &conns, &open);
    let mut old = wiring.clone();
    let oracle = openecraft_core::routing3d::route_straight_out(prj, &mut old, jobs.clone(), &|_, _| {}, openecraft_core::parallel::threads().min(ROUTING_THREADS));
    let mut new = wiring;
    let routing = queries.routing(prj, &mut new, jobs, &|_, _| {});
    ((routing, new), (oracle, old))
}

fn jobs_of(prj: &Project) -> Vec<Job> {
    let (w, c, o) = inputs(prj);
    openecraft_core::routing3d::jobs(prj, &w, &c, &o)
}

/// The project with the devices of its smallest group of routes moved to an enclosure
/// of their own outside every room, so that it has one more component.
fn split(prj: &Project) -> Project {
    let mut parent: BTreeMap<u64, u64> = BTreeMap::new();
    fn root(p: &mut BTreeMap<u64, u64>, x: u64) -> u64 {
        let q = *p.entry(x).or_insert(x);
        if q == x {
            return x;
        }
        let r = root(p, q);
        p.insert(x, r);
        r
    }
    for j in &jobs_of(prj) {
        let ids: Vec<u64> = j.ends.iter().filter_map(|e| e.item).collect();
        for id in &ids {
            let (a, b) = (root(&mut parent, ids[0]), root(&mut parent, *id));
            parent.insert(a.max(b), a.min(b));
        }
    }
    let mut groups: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for k in parent.keys().copied().collect::<Vec<_>>() {
        groups.entry(root(&mut parent, k)).or_default().push(k);
    }
    let smallest = groups.into_values().min_by_key(|g| g.len()).expect("a project with routes");
    let mut prj = prj.clone();
    let from = prj.layout.enclosures.iter().position(|e| e.items.iter().any(|i| smallest.contains(&i.id))).unwrap();
    let mut other = prj.layout.enclosures[from].clone();
    (other.id, other.name, other.bayed_to, other.room) = (prj.new_id(), "+SPLIT".into(), 0, 0);
    other.items.clear();
    let items = std::mem::take(&mut prj.layout.enclosures[from].items);
    let (moved, kept): (Vec<_>, Vec<_>) = items.into_iter().partition(|i| smallest.contains(&i.id));
    prj.layout.enclosures[from].items = kept;
    other.items = moved;
    prj.layout.enclosures.push(other);
    prj
}

fn components_of(prj: &Project) -> usize {
    let jobs = jobs_of(prj);
    components(prj, &jobs).0.into_iter().collect::<BTreeSet<_>>().len()
}

/// A routing as a set of what it holds, bundles by the keys of their items.
fn canon(r: &Routing) -> Vec<String> {
    let mut out: Vec<String> = r.items.iter().map(|i| format!("{i:?}")).collect();
    out.extend(r.bundles.iter().map(|b| format!("bundle {:?} {:?} {:?}", b.items.iter().map(|&i| &r.items[i].key).collect::<Vec<_>>(), b.points, b.ties)));
    out.extend(r.branches.iter().map(|b| format!("branch {:?} {:?}", b.at, b.bundles.iter().map(|&i| &r.bundles[i].points).collect::<Vec<_>>())));
    out.extend(r.shields.iter().map(|s| format!("{s:?}")));
    out.extend(r.paths.iter().map(|p| format!("{p:?}")));
    out.extend(r.changes.iter().map(|c| format!("{c:?}")));
    out.extend(r.problems.iter().map(|p| format!("problem {p:?}")));
    out[r.items.len()..].sort();
    out
}

/// Asserts equality, naming what differs first.
fn same(a: &Routing, b: &Routing, what: &str) {
    assert_eq!(a.items.len(), b.items.len(), "{what}: items");
    for (x0, y0) in a.items.iter().zip(&b.items) {
        let (x, y) = (format!("{x0:?}"), format!("{y0:?}"));
        let at = x.chars().zip(y.chars()).position(|(p, q)| p != q).unwrap_or(0);
        assert!(x == y, "{what}: item differs at {at}: {} / {}", &x[at.saturating_sub(150)..(at + 100).min(x.len())], &y[at.saturating_sub(150)..(at + 100).min(y.len())]);
    }
    assert_eq!(canon(a), canon(b), "{what}");
    assert!(a == b, "{what}: same content, other order");
}

#[test]
fn the_components_route_as_the_router_does_on_the_samples() {
    let mut routed = 0;
    for e in EXAMPLES.iter() {
        let prj = (e.build)();
        if jobs_of(&prj).is_empty() {
            continue;
        }
        routed += 1;
        let (new, old) = both(&prj, &mut RouteQueries::default());
        same(&new.0, &old.0, e.key);
        assert!(new.1 == old.1, "{}: wires", e.key);
    }
    assert!(routed >= 8, "samples with 3D routes: {routed}");
}

#[test]
fn several_components_route_as_the_router_does() {
    let prj = split(&openecraft_core::sample::example("industrial_main_distribution").unwrap());
    assert_eq!(components_of(&prj), 2);
    let (new, old) = both(&prj, &mut RouteQueries::default());
    assert!(new.1 == old.1, "wires");
    assert!(new.0.items == old.0.items);
    assert!(canon(&new.0) == canon(&old.0));
}

#[test]
fn a_routing_path_and_a_reservation_route_their_component_only() {
    let mut prj = split(&openecraft_core::sample::example("industrial_main_distribution").unwrap());
    let mut q = RouteQueries::default();
    both(&prj, &mut q);
    let runs = q.recomputed("routing_component");
    let id = prj.new_id();
    let e = prj.layout.enclosures.last_mut().unwrap();
    e.paths.push(openecraft_core::routing3d::RoutingPath { id, points: vec![[100.0, 100.0, 150.0], [100.0, 500.0, 150.0]], width: 40.0, ..Default::default() });
    let (new, old) = both(&prj, &mut q);
    assert_eq!(q.recomputed("routing_component"), runs + 1);
    assert!(new.1 == old.1 && new.0.items == old.0.items);
    prj.layout.enclosures.last_mut().unwrap().reservations.push(openecraft_core::routing3d::Reservation { id: id + 1, max: [50.0; 3], ..Default::default() });
    both(&prj, &mut q);
    assert_eq!(q.recomputed("routing_component"), runs + 2);
}

#[test]
fn moving_a_part_routes_its_component_only() {
    let prj = split(&openecraft_core::sample::example("industrial_main_distribution").unwrap());
    let mut q = RouteQueries::default();
    let first = both(&prj, &mut q).0;
    assert_eq!(q.recomputed("routing_component"), 2);
    // The same project again: nothing runs.
    assert!(both(&prj, &mut q).0 == first);
    assert_eq!(q.recomputed("routing_component"), 2);
    // A device of the split enclosure moves: it alone is routed again.
    let jobs = jobs_of(&prj);
    let mut moved = prj.clone();
    let split_at = moved.layout.enclosures.len() - 1;
    let id = moved.layout.enclosures[split_at].items.iter().find(|i| jobs.iter().any(|j| j.ends.iter().any(|e| e.item == Some(i.id)))).unwrap().id;
    moved.layout.enclosures[split_at].items.iter_mut().find(|i| i.id == id).unwrap().x += 40.0;
    let after = both(&moved, &mut q);
    assert_eq!(q.recomputed("routing_component"), 3);
    same(&after.0 .0, &after.1 .0, "moved");
    // And the other enclosure: only its component again.
    let id = moved.layout.enclosures[0].items.iter().find(|i| jobs.iter().any(|j| j.ends.iter().any(|e| e.item == Some(i.id)))).unwrap().id;
    moved.layout.enclosures[0].items.iter_mut().find(|i| i.id == id).unwrap().x += 40.0;
    both(&moved, &mut q);
    assert_eq!(q.recomputed("routing_component"), 4);
}


#[test]
fn a_component_that_is_gone_takes_its_input_and_results_along() {
    let prj = openecraft_core::sample::example("industrial_main_distribution").unwrap();
    let mut q = RouteQueries::default();
    both(&split(&prj), &mut q);
    let (inputs, results) = (q.db.inputs(), q.db.memos());
    let (new, old) = both(&prj, &mut q);
    same(&new.0, &old.0, "joined again");
    let mut fresh = RouteQueries::default();
    both(&prj, &mut fresh);
    assert_eq!((q.db.inputs(), q.db.memos()), (fresh.db.inputs(), fresh.db.memos()));
    assert!(q.db.inputs() < inputs && q.db.memos() < results);
}

/// Reads the length of a route only, as a check or a report would.
const DEPENDENT: Query<(u64, String), u32> = Query { name: "dependent", run: dependent };

fn dependent(db: &Db, arg: (u64, String)) -> Result<u32, Error> {
    Ok(db.get(&LENGTH, arg)?.unwrap_or(0))
}

fn read_lengths(q: &RouteQueries, keys: &[String]) -> Vec<u32> {
    keys.iter().map(|k| *q.db.get(&DEPENDENT, (q.owner[k], k.clone())).unwrap()).collect()
}

#[test]
fn a_route_that_stays_as_it_is_stops_what_reads_its_length() {
    let prj = openecraft_core::sample::example("industrial_main_distribution").unwrap();
    let mut q = RouteQueries::default();
    both(&prj, &mut q);
    let keys: Vec<String> = jobs_of(&prj).into_iter().map(|j| j.key).collect();
    let before: Vec<_> = keys.iter().map(|k| (q.route(k), q.route_length(k))).collect();
    let lengths_before = read_lengths(&q, &keys);
    let (routes, lengths, readers) = (q.recomputed("route"), q.recomputed("route_length"), q.recomputed("dependent"));
    assert_eq!((routes, lengths, readers), (keys.len(), keys.len(), keys.len()));
    // The device the last route ends at moves: the routes before it stay as they were.
    let last = jobs_of(&prj).pop().unwrap();
    let id = last.ends.iter().find_map(|e| e.item).unwrap();
    let mut moved = prj.clone();
    let it = moved.layout.enclosures.iter_mut().flat_map(|e| &mut e.items).find(|i| i.id == id).unwrap();
    it.x += 40.0;
    both(&moved, &mut q);
    assert_eq!(q.recomputed("routing_component"), 2);
    let after: Vec<_> = keys.iter().map(|k| (q.route(k), q.route_length(k))).collect();
    let changed = before.iter().zip(&after).filter(|(b, a)| b.0 != a.0).count();
    assert!(changed >= 1 && changed < keys.len(), "{changed} of {} routes changed", keys.len());
    assert_eq!(q.recomputed("route") - routes, keys.len(), "every route reads its component");
    assert_eq!(q.recomputed("route_length") - lengths, changed, "the lengths of the routes that did not change are not read again");
    // What reads a length runs again only where the length differs, not where only the points do.
    let lengths_after = read_lengths(&q, &keys);
    let differs = lengths_before.iter().zip(&lengths_after).filter(|(b, a)| b != a).count();
    assert!(differs >= 1, "a length changed");
    assert_eq!(q.recomputed("dependent") - readers, differs, "readers of equal lengths are not run again");
    assert!(differs <= changed);
}

/// A symbol moved with its wires, moved off them or given another tag, one after the other: the routing is kept
/// exactly where everything to be routed is the same, and for some of them that is told without listing it.
#[test]
fn the_routing_is_kept_while_what_is_routed_stays_the_same() {
    use openecraft_core::ops;
    use openecraft_core::routing3d::{analyse_cached, jobs, kept, Cache};
    use std::sync::Arc;
    let (mut spared, mut listed, mut other) = (0, 0, 0);
    for key in ["pneumatic_press", "conveyor"] {
        let start = openecraft_core::sample::example(key).unwrap();
        let (wiring, conns, open) = inputs(&start);
        let (conns, open) = (Arc::new(conns), Arc::new(open));
        let before = jobs(&start, &wiring, &conns, &open);
        let mut cache = Cache::default();
        let routing = analyse_cached(&start, &mut wiring.clone(), &conns, &open, &mut cache, &|_, _| {});
        assert_eq!(cache.recomputed("route_jobs"), 1, "{key}");
        let symbols: Vec<(usize, usize)> = start.pages.iter().enumerate().flat_map(|(pi, pg)| (0..pg.symbols.len()).map(move |si| (pi, si))).step_by(5).collect();
        for (n, (pi, si)) in symbols.into_iter().enumerate() {
            let mut prj = start.clone();
            match n % 4 {
                3 => prj.pages[pi].symbols[si].set_tag("-Q987".to_string()),
                2 => prj.pages[pi].symbols[si].pos.x += 10.0,
                _ => {
                    let sel = BTreeSet::from([prj.pages[pi].symbols[si].id]);
                    let ends = ops::attached_wire_ends(&prj.symbol_table(), &prj.pages[pi], &sel);
                    ops::translate(&mut prj.pages[pi], &sel, &ends, openecraft_core::geom::p(2.0, 0.0));
                }
            }
            let (now, conns, open) = inputs(&prj);
            let (conns, open) = (Arc::new(conns), Arc::new(open));
            let same = now == wiring && jobs(&prj, &now, &conns, &open) == before;
            let ran = cache.recomputed("route_jobs");
            let given = kept(&prj, &mut now.clone(), &conns, &open, &mut cache);
            assert_eq!(given.is_some(), same, "{key}: symbol {si} on page {pi}");
            assert!(given.is_none_or(|r| r == routing), "{key}: symbol {si} on page {pi}");
            match (same, cache.recomputed("route_jobs") - ran) {
                (true, 0) => spared += 1,
                (true, _) => listed += 1,
                (false, _) => other += 1,
            }
        }
    }
    assert!(spared > 0, "kept without a list {spared}, after listing {listed}, not kept {other}");
}

/// A device with a new tag has a new name in the project too. The routing is kept when the router reads nothing of the
/// device, and what is kept is always what a full routing gives.
#[test]
fn the_routing_is_kept_when_a_device_it_does_not_read_gets_another_tag() {
    use openecraft_core::routing3d::{analyse_cached, kept, Cache};
    use std::sync::Arc;
    for key in ["pneumatic_press", "conveyor"] {
        let mut start = openecraft_core::sample::example(key).unwrap();
        let id = start.new_id();
        let mut free = openecraft_core::model::SymbolInst { id, sym: "coil".into(), pos: openecraft_core::geom::p(900.0, 900.0), ..Default::default() };
        free.set_tag("-Q901");
        start.pages[0].symbols.push(free);
        start.devices.entry("-Q901".into()).or_default().description = "Free".into();
        start.sync_device_ids();
        let of = |prj: &Project| {
            let (wiring, conns, open) = inputs(prj);
            (wiring, Arc::new(conns), Arc::new(open))
        };
        let (mut wiring, conns, open) = of(&start);
        let mut cache = Cache::default();
        let routing = analyse_cached(&start, &mut wiring, &conns, &open, &mut cache, &|_, _| {});

        let mut prj = start.clone();
        prj.pages[0].symbols.last_mut().unwrap().set_tag("-Q902");
        let data = prj.devices.remove("-Q901").unwrap();
        prj.devices.insert("-Q902".into(), data);
        prj.new_id();
        prj.sync_device_ids();
        assert!(prj.names != start.names && prj.devices != start.devices);
        let (mut wiring, conns, open) = of(&prj);
        let (listed, routed) = (cache.recomputed("route_jobs"), cache.recomputed("routing_component"));
        assert!(kept(&prj, &mut wiring, &conns, &open, &mut cache) == Some(routing.clone()), "{key}: another tag");
        assert_eq!(cache.recomputed("route_jobs") - listed, 1, "{key}: the jobs read more devices, so they are listed");
        assert!(kept(&prj, &mut of(&prj).0, &conns, &open, &mut cache).is_some(), "{key}: again");
        assert_eq!(cache.recomputed("route_jobs") - listed, 1, "{key}: the next analysis is compared with this project");
        assert_eq!(cache.recomputed("routing_component"), routed, "{key}: nothing is routed again");

        // The row of a device in the panel layout is read, and that of one in a fluid device group: the press has no layout.
        let placed = prj.layout.enclosures.iter().flat_map(|e| &e.items).map(|i| i.tag.clone());
        let grouped = prj.fluid.groups.iter().flat_map(|g| &g.members).map(|t| t.as_str().to_string());
        let read = placed.chain(grouped).find(|t| prj.devices.contains_key(t.as_str())).unwrap_or_else(|| panic!("{key}: a device the router reads"));
        let mut other = prj.clone();
        other.devices.entry(read).or_default().description.push('x');
        assert!(kept(&other, &mut of(&other).0, &conns, &open, &mut cache).is_none(), "{key}: a device the router reads");

        // Any symbol: where the routing is kept, it is the one found anew.
        let symbols: Vec<(usize, usize)> = start.pages.iter().enumerate().flat_map(|(pi, pg)| (0..pg.symbols.len()).map(move |si| (pi, si))).collect();
        for (pi, si) in symbols.iter().copied().step_by((symbols.len() / 8).max(1)) {
            let mut prj = start.clone();
            let old = prj.pages[pi].symbols[si].tag.clone();
            prj.pages[pi].symbols[si].set_tag("-Q903");
            if let Some(data) = prj.devices.remove(old.as_str()) {
                prj.devices.insert("-Q903".into(), data);
            }
            prj.sync_device_ids();
            let (wiring, conns, open) = of(&prj);
            let (mut held, mut anew) = (wiring.clone(), wiring);
            if let Some(routing) = kept(&prj, &mut held, &conns, &open, &mut cache.clone()) {
                assert!(routing == analyse_cached(&prj, &mut anew, &conns, &open, &mut Cache::default(), &|_, _| {}), "{key}: {old}");
                assert!(held == anew, "{key}: the wires with {old}");
            }
        }
    }
}

/// The terminals of a strip across busbars are solids the routes keep clear of, also those nothing is connected to: another
/// one on the bars, or one less, is another routing although all that is to be routed is the same.
#[test]
fn a_terminal_that_comes_to_a_strip_on_busbars_or_leaves_it_has_the_routes_searched() {
    use openecraft_core::routing3d::{analyse_cached, jobs, kept, Cache};
    use std::sync::Arc;
    fn add(prj: &mut Project, page: usize, tag: &str, label: &str) {
        let id = prj.new_id();
        let at = openecraft_core::geom::p(900.0 + 40.0 * prj.pages[page].symbols.len() as f32, 900.0);
        let mut s = openecraft_core::model::SymbolInst { id, sym: "term".into(), label: label.into(), pos: at, ..Default::default() };
        s.set_tag(tag);
        prj.pages[page].symbols.push(s);
        prj.sync_device_ids();
    }
    fn retag(prj: &mut Project, page: usize, from: &str, label: &str, to: &str) {
        prj.pages[page].symbols.iter_mut().find(|s| s.tag == from && s.label == label).unwrap().set_tag(to);
        prj.sync_device_ids();
    }
    let of = |prj: &Project| {
        let (wiring, conns, open) = inputs(prj);
        (wiring, Arc::new(conns), Arc::new(open))
    };
    // A strip of its own beside =NA+HV1-X31, across the same three bars, that nothing is connected to.
    let mut start = openecraft_core::sample::example("industrial_main_distribution").unwrap();
    let (ei, x31) = panel::locate(&start, "=NA+HV1-X31").map(|(ei, it)| (ei, it.clone())).unwrap();
    let page = start.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "=NA+HV1-X31")).unwrap();
    let mut strip = panel::PanelItem { id: start.new_id(), x: x31.x - 110.0, ..x31 };
    strip.set_tag("-X97");
    let item = strip.id;
    start.layout.enclosures[ei].items.push(strip);
    add(&mut start, page, "-X97", "1");
    add(&mut start, page, "-X98", "2");
    let on_bars = |prj: &Project| {
        let it = prj.layout.enclosures[ei].items.iter().find(|i| i.id == item).unwrap();
        panel::busbars::terminals_on_bars(prj, it).map_or(0, |t| t.len())
    };
    let mut two = start.clone();
    add(&mut two, page, "-X98", "3");
    let mut full = start.clone();
    retag(&mut full, page, "-X98", "2", "-X97");

    // The nets without a name are numbered through the pages: only a new terminal behind all others leaves the wires the
    // names of their nets.
    let last = (0..start.pages.len()).rev().find(|i| start.analysed(&start.pages[*i])).unwrap();

    type Edit<'a> = (&'a str, &'a Project, [usize; 2], &'a dyn Fn(&mut Project));
    let edits: [Edit; 5] = [
        ("the only terminal of another strip comes to it", &start, [1, 2], &|prj| retag(prj, page, "-X98", "2", "-X97")),
        ("one leaves it for a new strip", &full, [2, 1], &|prj| retag(prj, page, "-X97", "2", "-X98")),
        ("a new one is placed", &start, [1, 2], &|prj| add(prj, last, "-X97", "3")),
        // No name comes or goes, so nothing but the terminals tells it.
        ("one of two comes to it", &two, [1, 2], &|prj| retag(prj, page, "-X98", "2", "-X97")),
        ("a strip that is not placed gets another tag", &start, [1, 1], &|prj| retag(prj, page, "-X98", "2", "-X99")),
    ];
    for (name, before, terminals, edit) in edits {
        let (wiring, conns, open) = of(before);
        let to_route = jobs(before, &wiring, &conns, &open);
        let mut cache = Cache::default();
        analyse_cached(before, &mut wiring.clone(), &conns, &open, &mut cache, &|_, _| {});
        let mut prj = before.clone();
        edit(&mut prj);
        assert_eq!([on_bars(before), on_bars(&prj)], terminals, "{name}: terminals on the bars");
        let (now, conns, open) = of(&prj);
        assert!(now == wiring, "{name}: the same wires");
        assert!(jobs(&prj, &now, &conns, &open) == to_route, "{name}: the same is to be routed");
        let given = kept(&prj, &mut now.clone(), &conns, &open, &mut cache);
        assert_eq!(given.is_some(), terminals[0] == terminals[1], "{name}");
        let (mut held, mut anew) = (now.clone(), now);
        let routing = analyse_cached(&prj, &mut held, &conns, &open, &mut cache, &|_, _| {});
        assert!(routing == analyse_cached(&prj, &mut anew, &conns, &open, &mut Cache::default(), &|_, _| {}), "{name}: as routed anew");
        assert!(held == anew, "{name}: the wires as routed anew");
    }
}

#[test]
fn the_routing_is_the_same_on_every_build() {
    let prj = split(&openecraft_core::sample::example("industrial_main_distribution").unwrap());
    let (wiring, conns, open) = inputs(&prj);
    let jobs = openecraft_core::routing3d::jobs(&prj, &wiring, &conns, &open);
    let run = |q: &mut RouteQueries, prj: &Project| {
        let mut w = wiring.clone();
        (q.routing(prj, &mut w, jobs.clone(), &|_, _| {}), w)
    };
    let first = run(&mut RouteQueries::default(), &prj);
    assert!(run(&mut RouteQueries::default(), &prj) == first, "repeated");
    // Every component routed again on a warm database: parts moved, then back.
    let mut moved = prj.clone();
    for e in &mut moved.layout.enclosures {
        e.items.iter_mut().for_each(|i| i.x += 40.0);
    }
    let mut q = RouteQueries::default();
    assert!(run(&mut q, &prj) == first, "warm");
    run(&mut q, &moved);
    assert!(run(&mut q, &prj) == first, "moved and back");
}

#[test]
fn a_route_that_cannot_be_laid_costs_its_own_component_the_straight_ways_out_only() {
    let prj = split(&openecraft_core::sample::example("industrial_main_distribution").unwrap());
    let (wiring, conns, open) = inputs(&prj);
    let jobs = openecraft_core::routing3d::jobs(&prj, &wiring, &conns, &open);
    let (of_job, _) = components(&prj, &jobs);
    let run = |jobs: Vec<Job>| {
        let mut w = wiring.clone();
        RouteQueries::default().routing(&prj, &mut w, jobs, &|_, _| {})
    };
    let clean = run(jobs.clone());
    let mut broken = jobs.clone();
    // The first route ends at a place no route can come to.
    broken[0].ends.iter_mut().for_each(|e| e.point = e.point.map(|p| [p[0] + 1.0e6, p[1], p[2]]));
    let routing = run(broken);
    assert!(routing.items.iter().any(|i| !i.routed()), "one route is stuck");
    let others: Vec<&Job> = jobs.iter().enumerate().filter(|(n, _)| of_job[*n] != of_job[0]).map(|(_, j)| j).collect();
    assert!(!others.is_empty());
    for j in &others {
        assert!(routing.item(&j.key) == clean.item(&j.key), "{}: the other component keeps its straight ways out", j.key);
    }
}

/// The demo with a wire beside one route and further on beside another one, as in
/// `routing3d_manual::a_wire_follows_one_route_and_further_on_another_one`.
fn beside_two() -> (Project, [&'static str; 3]) {
    use openecraft_core::analysis::Analysis;
    use openecraft_core::model::routing3d::{ControlPoint, Joint, Surface};
    use openecraft_core::routing3d::manual;
    let (lead, first, second) = ("-K1:2|-X1:1", "-K1:4|-X1:2", "-K1:6|-X1:3");
    let mut prj = openecraft_core::sample::demo_project();
    let plate = |prj: &Project, x: f32, y: f32| ControlPoint { enclosure: prj.layout.enclosures[0].id, at: [x, y, 0.0], on: Some(Surface::Face(panel::Face::Plate)), slant: false, auto: false, joint: None };
    for (key, points) in [(lead, &[(140.0, 460.0), (300.0, 460.0), (300.0, 560.0)][..]), (second, &[(420.0, 460.0), (420.0, 560.0)])] {
        let an = Analysis::build(&prj);
        for (n, &(x, y)) in points.iter().enumerate() {
            let p = plate(&prj, x, y);
            manual::insert(&mut prj, &an.routing, key, n, p).unwrap();
        }
    }
    let an = Analysis::build(&prj);
    manual::follow(&mut prj, &an.routing, &an.wiring, first, lead).unwrap();
    let an = Analysis::build(&prj);
    for (joint, x) in [(Joint::From, 140.0), (Joint::To, 300.0)] {
        let p = plate(&prj, x, 460.0);
        manual::join(&mut prj, &an.routing, first, joint, Some(p), 0).unwrap();
    }
    let an = Analysis::build(&prj);
    let (on, off) = (plate(&prj, 420.0, 460.0), plate(&prj, 420.0, 560.0));
    assert_eq!(manual::follow_further(&mut prj, &an.routing, &an.wiring, first, second, on, Some(off)), Ok(1));
    (prj, [lead, first, second])
}

/// A route beside several others is routed with all of them, also when one of those it runs beside further on
/// is in another component, and kept from routing to routing as the router routes it (#1688).
#[test]
fn a_route_beside_several_others_routes_as_the_router_does() {
    let (prj, [lead, first, second]) = beside_two();
    let mut q = RouteQueries::default();
    let (new, old) = both(&prj, &mut q);
    same(&new.0, &old.0, "beside two");
    assert!(new.1 == old.1, "wires");
    // The second one laid another way: what follows it is routed again, as the router does.
    let mut moved = prj.clone();
    let an = openecraft_core::analysis::Analysis::build(&moved);
    for (n, y) in [(0, 460.0), (1, 560.0)] {
        let p = openecraft_core::model::routing3d::ControlPoint { at: [460.0, y, 0.0], ..openecraft_core::routing3d::manual::control(&moved.layout, second).unwrap().points[n] };
        openecraft_core::routing3d::manual::put(&mut moved, &an.routing, second, n, p).unwrap();
    }
    let (new, old) = both(&moved, &mut q);
    same(&new.0, &old.0, "second moved");
    assert!(new.0.item(first) != both(&prj, &mut RouteQueries::default()).0 .0.item(first), "the follower goes along");
    // The second one ends in an enclosure of its own: it is still routed with the one beside it.
    let mut apart = prj.clone();
    let mut other = apart.layout.enclosures[0].clone();
    (other.id, other.name, other.bayed_to, other.room) = (apart.new_id(), "+APART".into(), 0, 0);
    (other.items, other.paths, other.reservations, other.door_crossings) = Default::default();
    apart.layout.enclosures.push(other);
    let mut jobs = jobs_of(&apart);
    let at = apart.layout.enclosures.len() - 1;
    jobs.iter_mut().filter(|j| j.key == second).flat_map(|j| j.ends.iter_mut()).for_each(|e| e.enclosure = Some(at));
    let (of_job, _) = components(&apart, &jobs);
    let of = |key: &str| of_job[jobs.iter().position(|j| j.key == key).unwrap()];
    assert!(of(lead) == of(first) && of(first) == of(second), "{of_job:?}");
    let (wiring, _, _) = inputs(&apart);
    let mut old = wiring.clone();
    let oracle = openecraft_core::routing3d::route_straight_out(&apart, &mut old, jobs.clone(), &|_, _| {}, openecraft_core::parallel::threads().min(ROUTING_THREADS));
    let mut new = wiring;
    let routing = RouteQueries::default().routing(&apart, &mut new, jobs, &|_, _| {});
    same(&routing, &oracle, "apart");
    assert!(new == old, "wires apart");
}
