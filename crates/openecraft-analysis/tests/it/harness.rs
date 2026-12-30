use openecraft_core::analysis::{Analysis, QueryDb};
use openecraft_core::harness::*;
use openecraft_core::model::Project;
use openecraft_core::netlist::ConnectionKey;
use openecraft_core::sample::demo_project;


#[test]
fn door_harness_of_the_demo() {
    let prj = demo_project();
    let an = openecraft_analysis::checked_analysis(&prj);
    let ws = wires(&prj, &an, "-WH1");
    assert!(!ws.is_empty());
    // Every wire has a door device at least on one connection of its potential, and
    // all of them have a length (routed in the panel or the harness length).
    assert!(ws.iter().all(|w| w.length > 0.0));
    assert!(ws.iter().any(|w| w.routed));
    let cons = connectors(&ws);
    assert!(cons.iter().any(|c| c.device == "-S1"));
    // Each wire appears at both of its ends.
    assert_eq!(cons.iter().map(|c| c.pins.len()).sum::<usize>(), 2 * ws.len());
    let d = bundle_diameter(&ws);
    assert!(d > outer_diameter("1.5 mm²") && d < 50.0);
    // Report and check.
    let t = &an.report(&prj, openecraft_core::model::ReportKind::HarnessData).unwrap();
    assert_eq!(t.rows.len(), ws.len() + 1);
    assert!(!an.issues.iter().any(|i| i.message().contains("harness")));
}

#[test]
fn renamed_devices_keep_and_stale_assignments_are_reported() {
    let mut prj = demo_project();
    let before = wires(&prj, &openecraft_analysis::checked_analysis(&prj), "-WH1").len();
    openecraft_core::ops::rename_device(&mut prj, "-S1", "-S11");
    let an = openecraft_analysis::checked_analysis(&prj);
    assert_eq!(wires(&prj, &an, "-WH1").len(), before);
    assert!(stale(&prj, &an).is_empty());
    // A wire whose connection does not exist: its symbols are gone.
    prj.harnesses[0].wires.push("999001:0-999002:1".parse().unwrap());
    let an = openecraft_analysis::checked_analysis(&prj);
    assert_eq!(stale(&prj, &an), vec![("-WH1".to_string(), key("999001:0", "999002:1"))]);
    assert!(an.issues.iter().any(|i| i.message().contains("999001:0 – 999002:1 does not exist")));
    // A harness without connections.
    prj.harnesses.push(Harness { id: 999, tag: "-WH2".into(), ..Default::default() });
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(an.issues.iter().any(|i| i.message() == "Harness -WH2 has no wires"));
}

/// The connections of an older file: those of -WH1 by the texts of their ends, one a core of -W1
/// carries and one that names no connection point.
fn older_file() -> (openecraft_core::model::Project, Vec<ConnectionKey>, u64, ConnectionKey) {
    let mut prj = demo_project();
    let w1 = prj.cables.iter().find(|c| c.tag == "-W1").unwrap();
    let (line, carried) = (w1.id, w1.core_rows.iter().find_map(|r| r.connection).expect("a core of -W1 carries a connection"));
    let h = prj.harnesses.iter().position(|h| h.tag == "-WH1").unwrap();
    let wires = std::mem::take(&mut prj.harnesses[h].wires);
    let mut texts: Vec<[String; 2]> = wires.iter().chain([&carried]).map(|&k| ends_of(&prj, k)).collect();
    texts.push(["-K99:1".into(), "-X99:2".into()]);
    prj.harnesses[h].connections = texts.into_iter().map(|[a, b]| key(&a, &b).map(Into::into)).collect();
    (openecraft_core::model::Project::from_json(&prj.to_json()).unwrap(), wires, line, carried)
}

#[test]
fn an_older_files_connections_become_lines_and_wires_when_it_is_opened() {
    let (mut prj, wires, line, carried) = older_file();
    let before = wires_of(&demo_project());
    assert!(openecraft_core::line::migrate(&mut prj));
    let h = prj.harnesses.iter().find(|h| h.tag == "-WH1").unwrap();
    assert_eq!((&h.wires, &h.lines), (&wires, &vec![line]));
    assert!(!h.wires.contains(&carried));
    assert_eq!(h.connections.iter().map(texts).collect::<Vec<_>>(), vec![key("-K99:1", "-X99:2")], "one that names nothing stays");
    let an = openecraft_analysis::checked_analysis(&prj);
    assert_eq!(stale(&prj, &an), vec![("-WH1".to_string(), key("-K99:1", "-X99:2"))]);
    // Its wires are those of before and every connection -W1 carries.
    let w1 = prj.cables.iter().find(|c| c.id == line).unwrap().core_rows.iter().filter(|r| r.connection.is_some()).count();
    assert_eq!(wires_of(&prj), before + w1);
    assert!(!openecraft_core::line::migrate(&mut prj), "once");
}

fn wires_of(prj: &openecraft_core::model::Project) -> usize {
    wires(prj, &openecraft_analysis::checked_analysis(prj), "-WH1").len()
}

#[test]
fn a_connection_a_core_carries_goes_to_a_harness_with_its_line() {
    let mut prj = demo_project();
    let w1 = prj.cables.iter().find(|c| c.tag == "-W1").unwrap();
    let (line, keys): (u64, Vec<ConnectionKey>) = (w1.id, w1.core_rows.iter().filter_map(|r| r.connection).collect());
    let wires = prj.harnesses[0].wires.clone();
    assign(&mut prj, keys[0], "-WH1");
    assert_eq!((&prj.harnesses[0].lines, &prj.harnesses[0].wires), (&vec![line], &wires));
    assert!(keys.iter().all(|&k| of(&prj, k) == "-WH1"), "every core of the line");
    assign(&mut prj, keys[keys.len() - 1], "");
    assert!(prj.harnesses[0].lines.is_empty() && keys.iter().all(|&k| of(&prj, k).is_empty()));
    // Taking a single wire out leaves the others.
    assign(&mut prj, wires[0], "");
    assert_eq!(prj.harnesses[0].wires, wires[1..]);
}

#[test]
fn a_device_cut_and_pasted_keeps_its_harness_wires_and_a_copy_does_not_join() {
    use std::collections::BTreeSet;
    let mut prj = demo_project();
    let before = wires_of(&prj);
    let (page, symbol) = prj.pages.iter().enumerate().find_map(|(pi, p)| p.symbols.iter().find(|s| s.tag == "-S1").map(|s| (pi, s.id))).unwrap();
    let sel = BTreeSet::from([symbol]);
    // A copy pasted elsewhere joins no harness.
    let copy = openecraft_core::ops::copy_with_data(&prj, page, &sel);
    let members = prj.harnesses[0].wires.clone();
    let at = copy.bounds().min + openecraft_core::geom::p(0.0, 400.0);
    openecraft_core::ops::paste(&mut prj, page, &copy, at);
    assert_eq!(prj.harnesses[0].wires, members);
    // Cut and pasted where it was: the wires follow the new ids of its symbol.
    let mut prj = demo_project();
    let clip = openecraft_core::ops::cut_with_data(&prj, page, &sel);
    openecraft_core::ops::delete(&mut prj.pages[page], &sel);
    let at = clip.anchor.unwrap_or_else(|| clip.bounds().min);
    openecraft_core::ops::paste(&mut prj, page, &clip, at);
    assert!(prj.harnesses[0].wires.iter().all(|k| !k.ends().iter().any(|e| e.0 == symbol)));
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(stale(&prj, &an).is_empty(), "{:?}", stale(&prj, &an));
    assert_eq!(wires(&prj, &an, "-WH1").len(), before);
}

#[test]
fn harness_wires_follow_symbols_given_new_ids() {
    let mut h = Harness { wires: vec!["5:0-6:1".parse().unwrap(), "5:1-7:0".parse().unwrap()], ..Default::default() };
    h.remap_wires(|id| [(5, 50), (6, 60)].into_iter().find(|(old, _)| *old == id).map(|(_, new)| new));
    assert_eq!(h.wires, vec!["50:0-60:1".parse::<ConnectionKey>().unwrap()], "a wire to a symbol without a new id leaves");
}

#[test]
fn the_connections_of_a_deleted_cable_stay_in_its_harness() {
    let mut prj = demo_project();
    let index = prj.cables.iter().position(|c| c.tag == "-W1").unwrap();
    let id = prj.cables[index].id;
    let keys: Vec<ConnectionKey> = prj.cables[index].core_rows.iter().filter_map(|r| r.connection).collect();
    openecraft_core::harness::assign_line(&mut prj, id, "-WH1");
    openecraft_core::ops::remove_cable(&mut prj, index);
    let h = prj.harnesses.iter().find(|h| h.tag == "-WH1").unwrap();
    assert!(h.lines.is_empty());
    assert!(!keys.is_empty() && keys.iter().all(|k| h.wires.contains(k)));
}

/// `prj` with two more harnesses, each of up to twelve of its connections; the topology of the second is stored.
fn with_harnesses(mut prj: Project) -> Project {
    let keys: Vec<ConnectionKey> = Analysis::build(&prj).connections.iter().filter(|c| c.harness.is_empty()).map(|c| c.key).collect();
    for (tag, keys) in ["-WH98", "-WH99"].into_iter().zip(keys.chunks(12)) {
        let id = prj.new_id();
        prj.harnesses.push(Harness { id, tag: tag.into(), length: 2.5, ..Default::default() });
        keys.iter().for_each(|&key| assign(&mut prj, key, tag));
    }
    let an = Analysis::build(&prj);
    topology::store(&mut prj, &an, "-WH99");
    prj
}

/// The queries of the harnesses of `prj` against the functions.
fn assert_queries(prj: &Project, an: &Analysis, what: &str) {
    for h in &prj.harnesses {
        let ws = wires(prj, an, &h.tag);
        assert_eq!(*an.harness_wires(prj, h), ws, "{what}: wires of {}", h.tag);
        assert_eq!(*an.harness_topology(prj, h), topology::build(prj, an, h, &ws), "{what}: topology of {}", h.tag);
    }
}

#[test]
fn the_queries_give_what_the_functions_give_in_every_example() {
    assert_queries(&demo_project(), &Analysis::build(&demo_project()), "the demo as it is");
    let mut sources = std::collections::BTreeSet::new();
    for (key, prj) in std::iter::once(("demo", demo_project())).chain(openecraft_core::sample::EXAMPLES.iter().map(|e| (e.key, (e.build)()))) {
        let prj = with_harnesses(prj);
        let an = Analysis::build(&prj);
        assert_queries(&prj, &an, key);
        sources.extend(prj.harnesses.iter().filter(|h| !an.harness_wires(&prj, h).is_empty()).map(|h| an.harness_topology(&prj, h).source.key()));
    }
    assert_eq!(sources.into_iter().collect::<Vec<_>>(), ["generated", "layout", "stored"]);
}

/// The edits of one harness, each with the change set of its step in the history, as the session gives them to the
/// queries: no page and no enclosure is compared.
#[test]
fn an_edit_of_a_harness_computes_no_other_one_and_no_wiring() {
    let mut prj = with_harnesses(demo_project());
    prj.normalize();
    let mut h = openecraft_core::history::History::new(&prj);
    let mut step = |prj: &mut Project, db: &mut QueryDb| {
        let rev = h.rev;
        assert!(crate::model_crate::commit(&mut h, prj));
        db.set_changes(h.changes_since(rev));
        let an = db.analyse(prj);
        assert_eq!(db.compared(), 0, "the change set names the harnesses only");
        an
    };
    let at = prj.harnesses.iter().position(|h| h.tag == "-WH99").unwrap();
    let mut db = QueryDb::default();
    let first = db.analyse(&prj);
    assert_queries(&prj, &first, "the start");
    let (wiring, connections) = (first.wiring.clone(), first.connections.clone());
    let mut routes = openecraft_core::routing3d::Cache::default();
    openecraft_core::routing3d::analyse_cached(&prj, &mut first.wiring.clone(), &connections, &first.open, &mut routes, &|_, _| ());
    type Edit = (&'static str, usize, fn(&mut Harness));
    let edits: [Edit; 6] = [
        ("a moved node", 1, |h| h.nodes[0].pos[0] += 40.0),
        ("a set length", 1, |h| h.segments[0].length = 777.0),
        ("a description", 0, |h| h.description.push('x')),
        ("an end", 0, |h| h.ends.push(openecraft_core::model::harness::End { device: "-K1".into(), terminal: "RING-M4".into(), ..Default::default() })),
        ("a protection", 0, |h| h.protections.push(Protection { id: 9001, name: "P1".into(), end: 1.0, ..Default::default() })),
        ("a longer field length", 1, |h| h.length += 1.0),
    ];
    let elsewhere = ["page_scan", "netlist", "assigned", "page_conns", "connections", "wire_conns", "wiring_of", "wiring", "ends", "enclosure_weight", "field_plan"];
    for (what, runs, edit) in edits {
        let counts = |db: &QueryDb| (elsewhere.map(|n| db.recomputed(n)), db.recomputed("harness_wires"), db.recomputed("harness_topology"));
        let (others, ws, ts) = counts(&db);
        edit(&mut prj.harnesses[at]);
        let an = step(&mut prj, &mut db);
        assert_queries(&prj, &an, what);
        assert_eq!(counts(&db), (others, ws + runs, ts + runs), "{what}");
        assert!(std::sync::Arc::ptr_eq(&an.connections, &connections) && an.wiring == wiring, "{what}");
        assert!(openecraft_core::routing3d::kept(&prj, &mut wiring.clone(), &connections, &first.open, &mut routes).is_some(), "{what}: the 3D routing is kept");
    }
    // A connection taken from another harness is read by the connections, and by the data of these two only.
    let key = Analysis::build(&prj).connections.iter().find(|c| c.harness == "-WH98").unwrap().key;
    let (ws, wired) = (db.recomputed("harness_wires"), db.recomputed("wiring_of"));
    assign(&mut prj, key, "-WH99");
    let an = step(&mut prj, &mut db);
    assert_queries(&prj, &an, "an assigned connection");
    assert_eq!((db.recomputed("harness_wires"), db.recomputed("wiring_of")), (ws + 2, wired));
    assert!(an.connections.iter().any(|c| c.key == key && c.harness == "-WH99"));
}
