// uses of the parents
use openecraft_core::netlist::*;
use openecraft_core::netlist::queries::NetQueries;
use openecraft_core::geom::P;
use openecraft_core::model::{Page, PageKind, Project, SymbolInst};
use openecraft_core::symbols::Func;
use std::collections::HashSet;
use std::sync::Arc;
// uses of the module
use openecraft_core::changes::ChangeSet;
use openecraft_core::geom::p;

/// What the queries give for `prj`.
fn queried(q: &mut NetQueries, prj: &Project) -> (Arc<Netlist>, Arc<Netlist>, Vec<Connection>) {
    q.sync(prj);
    let (nl, open) = q.netlists(prj);
    let conns = Vec::clone(&q.connections(prj, &nl, &open));
    (nl, open, conns)
}

/// What the build without queries gives.
fn legacy(prj: &Project) -> (Netlist, Netlist, Vec<Connection>) {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let conns = connections(prj, &nl, &open);
    (nl, open, conns)
}

fn assert_same(prj: &Project, q: &mut NetQueries, what: &str) {
    let (a, b) = (queried(q, prj), legacy(prj));
    assert!(*a.0 == b.0, "{what}: bridged netlist");
    assert!(*a.1 == b.1, "{what}: open netlist");
    assert!(a.2 == b.2, "{what}: connections");
}

fn schematic(prj: &Project) -> usize {
    prj.pages.iter().position(|p| p.kind == PageKind::Schematic && p.symbols.iter().any(|s| prj.symbol(&s.sym).is_some_and(|d| !d.pins.is_empty()))).unwrap()
}

/// An interruption point with a name of its own: nothing connects to it.
fn lonely(prj: &mut Project, page: usize) -> usize {
    let def = openecraft_core::symbols::builtin("intr").unwrap();
    let id = prj.new_id();
    prj.pages[page].symbols.push(openecraft_core::model::SymbolInst {
        id,
        sym: "intr".into(),
        pos: p(500.0, 300.0),
        label: "LONELY".into(),
        pins: def.pins.iter().map(|x| x.label.to_string()).collect(),
        ..Default::default()
    });
    prj.pages[page].symbols.len() - 1
}

#[test]
fn the_queries_give_what_the_legacy_build_gives() {
    let mut q = NetQueries::default();
    assert_same(&openecraft_core::sample::demo_project(), &mut q, "demo");
    for e in openecraft_core::sample::EXAMPLES {
        let prj = (e.build)();
        assert_same(&prj, &mut NetQueries::default(), e.key);
        // Nothing changed: nothing runs again.
        let mut q = NetQueries::default();
        queried(&mut q, &prj);
        let ran: Vec<usize> = ["page_scan", "netlist", "page_connections", "connections"].iter().map(|n| q.recomputed(n)).collect();
        queried(&mut q, &prj);
        assert_eq!(ran, ["page_scan", "netlist", "page_connections", "connections"].map(|n| q.recomputed(n)), "{}", e.key);
        assert_eq!(q.scanned(), 0);
    }
}

#[test]
fn moving_a_symbol_that_connects_to_nothing_scans_the_page_but_not_the_connections() {
    let mut prj = openecraft_core::sample::demo_project();
    let page = schematic(&prj);
    let at = lonely(&mut prj, page);
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let (scans, nets, conns) = (q.recomputed("page_scan"), q.recomputed("netlist"), q.recomputed("connections"));

    prj.pages[page].symbols[at].pos = p(520.0, 320.0);
    assert_same(&prj, &mut q, "moved");
    assert_eq!(q.recomputed("page_scan") - scans, 2, "the page is scanned again, for both netlists");
    assert_eq!(q.scanned(), 2);
    assert_eq!(q.recomputed("netlist"), nets, "both scans came out equal: no netlist is joined");
    assert_eq!(q.recomputed("connections"), conns, "the connections are not computed again");
}

#[test]
fn moving_a_symbol_that_connects_computes_the_connections_again() {
    let mut prj = openecraft_core::sample::demo_project();
    let page = schematic(&prj);
    let (nl, ..) = legacy(&prj);
    let wired = prj.pages[page].symbols.iter().position(|s| prj.symbol(&s.sym).is_some_and(|d| (0..d.pins.len()).any(|i| nl.pin_net.get(&(s.id, i)).is_some_and(|&n| nl.nets[n].pins.len() > 1)))).unwrap();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let conns = q.recomputed("connections");
    prj.pages[page].symbols[wired].pos = prj.pages[page].symbols[wired].pos + p(0.0, 7.0);
    assert_same(&prj, &mut q, "moved");
    assert_eq!(q.recomputed("connections"), conns + 1);
}

#[test]
fn symbols_sharing_an_id_on_two_pages_are_told_apart() {
    let mut prj = openecraft_core::sample::demo_project();
    let page = schematic(&prj);
    let (nl, ..) = legacy(&prj);
    let wired = prj.pages[page].symbols.iter().position(|s| prj.symbol(&s.sym).is_some_and(|d| (0..d.pins.len()).any(|i| nl.pin_net.get(&(s.id, i)).is_some_and(|&n| nl.nets[n].pins.len() > 1)))).unwrap();
    let later = (page + 1..prj.pages.len()).find(|&i| prj.pages[i].kind == PageKind::Schematic).expect("a later schematic page");
    let at = lonely(&mut prj, later);
    prj.pages[later].symbols[at].id = prj.pages[page].symbols[wired].id;
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let conns = q.recomputed("connections");
    prj.pages[page].symbols[wired].pos = prj.pages[page].symbols[wired].pos + p(0.0, 7.0);
    assert_same(&prj, &mut q, "moved");
    assert_eq!(q.recomputed("connections"), conns + 1);
}

#[test]
fn a_copy_of_the_queries_keeps_the_scans() {
    let prj = openecraft_core::sample::demo_project();
    let mut q = NetQueries::default();
    queried(&mut q, &prj);
    let mut copy = q.clone();
    let scans = copy.recomputed("page_scan");
    assert_same(&prj, &mut copy, "copy");
    assert_eq!(copy.recomputed("page_scan"), scans);
}

#[test]
fn every_symbol_moved_alone_gives_what_the_legacy_build_gives() {
    let mut prj = openecraft_core::sample::demo_project();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "demo");
    for page in 0..prj.pages.len().min(6) {
        for s in 0..prj.pages[page].symbols.len() {
            let before = prj.pages[page].symbols[s].pos;
            prj.pages[page].symbols[s].pos = before + p(10.0, 0.0);
            assert_same(&prj, &mut q, "moved");
            prj.pages[page].symbols[s].pos = before;
        }
    }
    assert_same(&prj, &mut q, "restored");
}

#[test]
fn a_change_of_the_rest_of_the_project_leaves_the_scans_alone() {
    let mut prj = openecraft_core::sample::demo_project();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    prj.wire_defaults.color.push_str("BU");
    assert_same(&prj, &mut q, "after");
    assert_eq!(q.scanned(), 0);
    assert!(q.recomputed("connections") >= 2);
}

#[test]
fn removed_and_reordered_pages_and_repeated_ids_follow() {
    let mut prj = openecraft_core::sample::demo_project();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let gone = prj.pages.iter().position(|p| p.kind == PageKind::Schematic).unwrap();
    let copy = prj.pages[gone].clone();
    prj.pages.swap(0, gone);
    assert_same(&prj, &mut q, "reordered");
    // A page of the same id twice (an old file) is two pages.
    prj.pages.push(copy);
    assert_same(&prj, &mut q, "repeated id");
    prj.pages.remove(gone);
    assert_same(&prj, &mut q, "removed");
}

#[test]
fn a_changed_symbol_library_scans_every_page_again() {
    let mut prj = openecraft_core::sample::demo_project();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    prj.symbols.push(openecraft_core::symlib::UserSymbol { key: "user:extra".into(), ..Default::default() });
    assert_same(&prj, &mut q, "library");
    assert_eq!(q.scanned(), 2 * prj.pages.iter().filter(|p| p.kind == PageKind::Schematic).count());
}

#[test]
fn a_changed_symbol_of_a_standard_scans_every_page_again() {
    use openecraft_core::symlib::{from_def, UserSymbol};
    let mut prj = openecraft_core::sample::demo_project();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let shipped = legacy(&prj);
    // A coil of the company that joins its two points: the nets on both sides become one.
    let coil = UserSymbol { key: "coil".into(), bridges: vec![(0, 1)], ..from_def(openecraft_core::symbols::builtin("coil").unwrap(), &[]) };
    prj.standards.order = vec!["acme".into()];
    prj.standards.libraries.entry("acme".into()).or_default().symbol.push(coil);
    assert!(legacy(&prj).0 != shipped.0, "the coil changes the nets");
    assert_same(&prj, &mut q, "a symbol of a standard");
    prj.standards.libraries.get_mut("acme").unwrap().symbol[0].bridges.clear();
    assert_same(&prj, &mut q, "the symbol changed");
    prj.standards.libraries.get_mut("acme").unwrap().symbol[0].bridges.push((0, 1));
    assert_same(&prj, &mut q, "and back");
    prj.standards.order.clear();
    assert_same(&prj, &mut q, "taken off the list");
    assert!(*queried(&mut q, &prj).0 == shipped.0);
}

#[test]
fn a_project_without_its_pages_is_the_project_with_none() {
    let prj = openecraft_core::sample::demo_project();
    let mut bare = prj.clone();
    bare.pages.clear();
    assert!(prj.without_pages() == bare);
}

/// `cargo test -p openecraft-core --release bench_edit -- --ignored --nocapture`
#[test]
#[ignore = "timing, run by hand"]
fn bench_edit_against_the_legacy_build() {
    use std::time::Instant;
    let mut prj = openecraft_core::sample::bench_project(200, 1);
    let page = schematic(&prj);
    let at = lonely(&mut prj, page);
    let mut q = NetQueries::default();
    let t = Instant::now();
    queried(&mut q, &prj);
    println!("queries, cold: {:?}", t.elapsed());
    let t = Instant::now();
    legacy(&prj);
    println!("legacy, cold: {:?}", t.elapsed());
    prj.pages[page].symbols[at].pos = p(520.0, 320.0);
    let t = Instant::now();
    queried(&mut q, &prj);
    println!("queries, unconnected move: {:?}", t.elapsed());
    let wired = prj.pages[page].symbols.iter().position(|s| s.id != prj.pages[page].symbols[at].id).unwrap();
    prj.pages[page].symbols[wired].pos = prj.pages[page].symbols[wired].pos + p(0.0, 7.0);
    let t = Instant::now();
    queried(&mut q, &prj);
    println!("queries, other move: {:?}", t.elapsed());
    let t = Instant::now();
    legacy(&prj);
    println!("legacy, any edit (no warm scans): {:?}", t.elapsed());
}

/// What a database that saw only `prj` holds.
fn fresh_entries(prj: &Project) -> (usize, usize) {
    let mut q = NetQueries::default();
    queried(&mut q, prj);
    q.entries()
}

#[test]
fn removed_pages_take_their_inputs_and_results_along() {
    let mut prj = openecraft_core::sample::bench_project(40, 1);
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let before = q.entries();
    prj.pages.drain(5..25);
    assert_same(&prj, &mut q, "removed");
    assert!(q.entries().0 < before.0 && q.entries().1 < before.1);
    assert_eq!(q.entries(), fresh_entries(&prj));
}

#[test]
fn a_page_that_comes_back_under_its_key_is_scanned_from_its_new_content() {
    let mut prj = openecraft_core::sample::demo_project();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let at = schematic(&prj);
    let page = prj.pages.remove(at);
    assert_same(&prj, &mut q, "removed");
    // Another page's content under the removed page's id.
    let other = prj.pages.iter().rposition(|p| p.kind == PageKind::Schematic && p.symbols.len() != page.symbols.len()).unwrap();
    let mut back = prj.pages[other].clone();
    back.id = page.id;
    prj.pages.insert(at, back);
    assert_same(&prj, &mut q, "back with other content");
    assert_eq!(q.scanned(), 2);
    assert_eq!(q.entries(), fresh_entries(&prj));
}

#[test]
fn a_project_replaced_by_a_smaller_one_keeps_nothing_of_the_old_pages() {
    let mut q = NetQueries::default();
    assert_same(&openecraft_core::sample::bench_project(40, 1), &mut q, "large");
    let small = openecraft_core::sample::bench_project(8, 2);
    assert_same(&small, &mut q, "small");
    assert_eq!(q.entries(), fresh_entries(&small));
}

/// Entries of the netlist and index databases before and after 500 of 2000 pages are
/// removed: `cargo test -p openecraft-analysis --release --test it bench_evict -- --ignored --nocapture`
#[test]
#[ignore = "large project, run by hand in release"]
fn bench_evict_removed_pages() {
    let mut prj = openecraft_core::sample::bench_project(2000, 1);
    let mut q = NetQueries::default();
    let mut idx = openecraft_core::index::query::IndexDb::default();
    queried(&mut q, &prj);
    idx.build(&prj);
    println!("2000 pages: netlist (inputs, results) {:?}, index {:?}", q.entries(), idx.entries());
    prj.pages.drain(1000..1500);
    let t = std::time::Instant::now();
    q.sync(&prj);
    println!("netlist sync (the eviction) after removing 500: {:?}", t.elapsed());
    let t = std::time::Instant::now();
    queried(&mut q, &prj);
    println!("netlist queries after removing 500: {:?}", t.elapsed());
    let t = std::time::Instant::now();
    fresh_entries(&prj);
    println!("netlist queries of a fresh database of 1500 pages: {:?}", t.elapsed());
    let t = std::time::Instant::now();
    idx.build(&prj);
    println!("index build after removing 500: {:?}", t.elapsed());
    println!("1500 pages: netlist {:?}, index {:?}", q.entries(), idx.entries());
    assert_eq!(q.entries(), fresh_entries(&prj));
}


fn keys(prj: &Project) -> Vec<ConnectionKey> {
    let mut keys: Vec<ConnectionKey> = legacy(prj).2.iter().map(|c| c.key).collect();
    keys.sort();
    keys
}

/// A connection of one wire on one page between two connection points of devices.
fn single(prj: &Project) -> Connection {
    legacy(prj).2.into_iter().find(|c| c.cable.is_empty() && c.a.page == c.b.page && c.wires.len() == 1).expect("a single wire in the demo")
}

#[test]
fn a_connection_keeps_its_key_through_edits_that_leave_its_ends_alone() {
    let prj = openecraft_core::sample::demo_project();
    let before = keys(&prj);
    let c = single(&prj);
    assert_eq!(c.key, connection_key(&prj, c.b, c.a), "the key does not depend on the order of the ends");
    assert_eq!(openecraft_core::analysis::Analysis::build(&prj).connection(&c.key), Some(&c));

    let mut edited = prj.clone();
    edited.info.description = "unrelated".into();
    assert_eq!(keys(&edited), before, "an unrelated edit");

    let mut reordered = prj.clone();
    reordered.pages.reverse();
    let moved = legacy(&reordered).2.into_iter().find(|x| x.key == c.key).expect("the connection after a page reorder");
    assert_eq!(moved.wires.iter().map(|w| w.1).collect::<Vec<_>>(), c.wires.iter().map(|w| w.1).collect::<Vec<_>>());

    let reloaded = Project::read_json(&prj.to_json()).unwrap();
    assert_eq!(keys(&reloaded), before, "a save and reload");

    let mut exchanged = prj.clone();
    let (from, to) = (pin_designation(&prj, c.a), pin_designation(&prj, c.b));
    ends::exchange(&mut exchanged, &from, &to).unwrap();
    let swapped = legacy(&exchanged).2.into_iter().find(|x| x.key == c.key).expect("the connection after exchanging its ends");
    assert_eq!((swapped.a, swapped.b), (c.b, c.a), "the ends are exchanged, the key stays");
}

/// The world place of pin `pin` of the symbol `sym` on the first page.
fn pin_at(prj: &Project, sym: usize, pin: usize) -> P {
    let s = &prj.pages[0].symbols[sym];
    prj.symbol(&s.sym).unwrap().pin_world(pin, s.pos, s.rot, s.mirror)
}

/// Two coils (10, 11) and a wire (20) from the second connection point of the one to the first of the other.
fn two_coils() -> Project {
    let mut prj = Project::default();
    for (id, tag, x) in [(10, "-K1", 40.0), (11, "-K2", 120.0)] {
        let def = openecraft_core::symbols::builtin("coil").unwrap();
        let pins = def.pins.iter().map(|x| x.label.to_string()).collect();
        prj.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), pos: p(x, 100.0), tag: tag.into(), pins, ..Default::default() });
    }
    let (from, to) = (pin_at(&prj, 0, 1), pin_at(&prj, 1, 0));
    prj.pages[0].wires.push(openecraft_core::model::Wire { id: 20, a: from, b: to, ..Default::default() });
    prj
}

#[test]
fn a_key_follows_the_connection_points_through_the_queries() {
    use openecraft_core::model::Wire;
    let prj = two_coils();
    let mut q = NetQueries::default();
    let mut of = |prj: &Project, what: &str| -> Vec<String> {
        assert_same(prj, &mut q, what);
        legacy(prj).2.iter().map(|c| c.key.to_string()).collect()
    };
    assert_eq!(of(&prj, "as drawn"), ["10:1-11:0"]);

    let mut renamed = prj.clone();
    renamed.pages[0].symbols[0].tag = "-K9".into();
    assert_eq!(of(&renamed, "a renamed device"), ["10:1-11:0"]);

    let mut moved = prj.clone();
    moved.pages[0].symbols[0].pos = p(60.0, 140.0);
    let (from, to) = (pin_at(&moved, 0, 1), pin_at(&moved, 1, 0));
    let corner = p(90.0, 60.0);
    moved.pages[0].wires = vec![Wire { id: 20, a: from, b: corner, ..Default::default() }, Wire { id: 21, a: corner, b: to, ..Default::default() }];
    assert_eq!(of(&moved, "a moved device, its wire around a corner"), ["10:1-11:0"]);

    // The copy of a page has symbols, and so connections, of its own.
    let mut copied = prj.clone();
    copied.next_id = 100;
    openecraft_core::transfer::duplicate_pages(&mut copied, &[0], None).unwrap();
    let keys = of(&copied, "a copy of the page");
    assert_eq!(keys.len(), 2);
    assert!(keys.contains(&"10:1-11:0".to_string()) && keys[0] != keys[1], "{keys:?}");

    // The points of a net without drawn routes are chained in their order on the page: a device between two others
    // ends their connection.
    let mut three = prj.clone();
    three.pages[0].symbols.push(SymbolInst { id: 12, tag: "-K3".into(), pos: p(80.0, 100.0), ..prj.pages[0].symbols[0].clone() });
    let (a, b) = (pin_at(&three, 2, 0), pin_at(&three, 1, 0));
    three.pages[0].wires.push(Wire { id: 22, a, b, ..Default::default() });
    assert_eq!(of(&three, "a third device in the net"), ["10:1-12:0", "11:0-12:0"]);

    assert_eq!(of(&prj, "the edits taken back"), ["10:1-11:0"]);
}

#[test]
fn reconnecting_an_end_gives_another_key() {
    let mut prj = two_coils();
    let before = legacy(&prj).2;
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].key, ConnectionKey::new((10, 1), (11, 0)));
    prj.pages[0].wires[0].b = pin_at(&prj, 1, 1);
    let after = legacy(&prj).2;
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].key, ConnectionKey::new((10, 1), (11, 1)), "the far end moved to the other connection point");
}

#[test]
fn a_flag_of_a_page_type_reaches_the_incremental_netlist_without_a_page_edit() {
    use openecraft_core::changes::ChangeSet;
    use openecraft_core::engine::Patch;
    use openecraft_core::model::page_types::PageType;
    let mut prj = openecraft_core::sample::demo_project();
    let i = prj.pages.iter().position(|pg| pg.kind == PageKind::Schematic && !pg.symbols.is_empty()).unwrap();
    prj.page_types.push(PageType { key: "draft".into(), base: "schematic".into(), analysed: true, ..Default::default() });
    prj.pages[i].type_key = "draft".into();
    let mut q = NetQueries::default();
    let before = queried(&mut q, &prj).0;
    let on_page = |nl: &Netlist| nl.nets.iter().filter(|n| n.pins.iter().any(|p| p.page == i)).count();
    assert!(on_page(&before) > 0);
    let mut off = prj.clone();
    off.page_types[0].analysed = false;
    let changes = ChangeSet::of_patch(&Patch::between(&prj, &off).unwrap());
    q.sync_changed(&off, Some(&changes));
    let (nl, _) = q.netlists(&off);
    assert_eq!(on_page(&nl), 0, "the page left the netlist");
    assert_eq!(nl.nets.len(), Netlist::build(&off, false).nets.len());
    // Back again, as an undo does.
    let changes = ChangeSet::of_patch(&Patch::between(&off, &prj).unwrap());
    q.sync_changed(&prj, Some(&changes));
    assert_eq!(on_page(&q.netlists(&prj).0), on_page(&before));
}

/// A jumper on an upper level of a block: the queries scan a page alone, and keyed `1+` of the
/// block `1` as `1+@2`, which no jumper names, so the jumper joined nothing there. Also when the
/// bottom terminal of the block is on another page, moved there, renamed and deleted in one
/// database, each scanning only the edited page and the page standing on the block.
#[test]
fn a_jumper_on_an_upper_level_of_a_block_joins_as_in_a_whole_build() {
    use openecraft_core::strips::{set_level, terminals};
    let mut prj = openecraft_core::sample::demo_project();
    for (old, new) in [("2", "1+"), ("3", "1-")] {
        let t = terminals(&prj, "-X1").into_iter().find(|t| t.label == old).unwrap();
        prj.pages[t.page].symbols[t.sym].label = new.into();
    }
    prj.parts.iter_mut().find(|p| p.number == "GEN.TB-2.5").unwrap().tech_data.push_str("\nLevels: 3");
    for (label, level) in [("1+", 2), ("1-", 3)] {
        let t = terminals(&prj, "-X1").into_iter().find(|t| t.label == label).unwrap();
        set_level(&mut prj, "-X1", &t, level).unwrap();
    }
    let data = prj.strips.entry("-X1".into()).or_default();
    data.jumpers.insert("1+".into(), 4);
    data.jumpers.insert("PE".into(), 4);
    // As a file holds them (a jumper by the keys of its terminals), read the way a file is.
    prj.normalize();
    fn node(prj: &Project, nl: &Netlist, label: &str) -> Option<usize> {
        let t = terminals(prj, "-X1").into_iter().find(|t| t.label == label).unwrap();
        nl.pin_net.get(&(prj.pages[t.page].symbols[t.sym].id, 0)).copied()
    }
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "one page");
    let (nl, _, _) = queried(&mut q, &prj);
    assert_eq!(node(&prj, &nl, "1+"), node(&prj, &nl, "PE"), "the jumper joins 1+ and PE");
    // The bottom terminal on a page of its own.
    let bottom = terminals(&prj, "-X1").into_iter().find(|t| t.label == "1").unwrap();
    let sym = prj.pages[bottom.page].symbols.remove(bottom.sym);
    let mut page = Page::default();
    (page.id, page.name, page.kind) = (prj.new_id(), "9".into(), PageKind::Schematic);
    page.symbols.push(sym);
    prj.pages.push(page);
    assert_eq!(terminals(&prj, "-X1").into_iter().find(|t| t.label == "1+").unwrap().key, "1+");
    assert_same(&prj, &mut q, "the bottom terminal on another page");
    assert_eq!(q.scanned(), 4, "the page it left and its new page");
    let (nl, _, _) = queried(&mut q, &prj);
    assert_eq!(node(&prj, &nl, "1+"), node(&prj, &nl, "PE"), "the jumper joins 1+ and PE across pages");
    let last = prj.pages.len() - 1;
    prj.pages[last].symbols[0].label = "B".into();
    assert_same(&prj, &mut q, "the bottom terminal renamed");
    assert_eq!(q.scanned(), 4, "its page and the page standing on its block, not every page");
    // Kept on no page (roadmap F08.10) it still names the block, and no longer once it is deleted.
    let bottom = prj.pages[last].symbols.remove(0);
    let id = bottom.id;
    prj.keep_unplaced(bottom, 0);
    assert_same(&prj, &mut q, "the bottom terminal on no page");
    let (nl, _, _) = queried(&mut q, &prj);
    assert_eq!(node(&prj, &nl, "1+"), node(&prj, &nl, "PE"), "the jumper joins 1+ and PE without 1 on a page");
    prj.take_unplaced(id);
    assert_same(&prj, &mut q, "the bottom terminal deleted");
    assert_eq!(q.scanned(), 2, "the page standing on its block, not every page");
    assert_eq!(q.entries(), fresh_entries(&prj));
}

/// What `device_reads` keeps of a row (its parts) gives the connections of the whole row: the
/// description, the values and the fields kept unread are not read.
#[test]
fn the_parts_are_all_the_connections_read_of_a_device() {
    let mut k1 = k1_of_two_parts();
    k1.devices.get_mut("-K1").unwrap().parts.push(openecraft_core::parts::PartRef { number: "SECOND.PART".into(), count: 1, ..Default::default() });
    let mut all = vec![openecraft_core::sample::demo_project(), k1];
    all.extend(openecraft_core::sample::EXAMPLES.iter().map(|e| (e.build)()));
    for prj in &all {
        let (nl, open, conns) = legacy(prj);
        let mut parts = prj.clone();
        for d in parts.devices.values_mut() {
            *d = openecraft_core::model::DeviceData { parts: d.parts.clone(), description: "unread".into(), ..Default::default() };
        }
        assert!(connections(&parts, &nl, &open) == conns);
    }
}

/// The queries synced with the change set of `ops` applied to `prj`, against the legacy build.
fn apply_same(prj: &mut Project, q: &mut NetQueries, ops: Vec<openecraft_core::engine::TypedOp>, what: &str) {
    for op in &ops {
        op.apply(prj).unwrap();
    }
    let ops: Vec<openecraft_core::engine::Op> = ops.into_iter().map(openecraft_core::engine::Op::Typed).collect();
    let changes = ChangeSet::of_ops_in(&ops, prj);
    q.sync_changed(prj, Some(&changes));
    let (nl, open) = q.netlists(prj);
    let conns = Vec::clone(&q.connections(prj, &nl, &open));
    let b = legacy(prj);
    assert!(*nl == b.0 && *open == b.1, "{what}: netlists");
    assert!(conns == b.2, "{what}: connections");
}

/// The op that sets the row of `tag` to what `f` makes of it.
fn device_op(prj: &Project, tag: &str, f: impl FnOnce(&mut openecraft_core::model::DeviceData)) -> openecraft_core::engine::TypedOp {
    let before = prj.devices.get(tag).cloned().unwrap();
    let mut after = before.clone();
    f(&mut after);
    openecraft_core::engine::TypedOp::Device { tag: tag.into(), id: None, before: Some(Box::new(before)), after: Some(Box::new(after)) }
}

/// A device of the demo with parts and a symbol on a page.
fn placed_device(prj: &Project) -> String {
    prj.devices.iter().find(|(tag, d)| !d.parts.is_empty() && prj.pages.iter().any(|pg| pg.symbols.iter().any(|s| s.tag == **tag))).map(|(tag, _)| tag.clone()).unwrap()
}

#[test]
fn a_device_edit_the_connections_do_not_read_computes_no_connections() {
    // Placed part by part: its row is read.
    let mut prj = k1_of_two_parts();
    let tag = "-K1";
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let (reads, conns) = (q.recomputed("device_reads"), q.recomputed("connections"));
    let op = device_op(&prj, tag, |d| {
        d.description.push_str(" (changed)");
        d.values.insert("device.note".into(), "x".into());
    });
    apply_same(&mut prj, &mut q, vec![op], "description");
    assert_eq!(q.recomputed("device_reads"), reads + 1, "the row is read again");
    assert_eq!(q.recomputed("connections"), conns, "the connections are not computed again");
    // The parts of a device placed whole beside it.
    let places = q.recomputed("page_places");
    let other = prj.layout.enclosures.iter().flat_map(|e| &e.items).find(|i| !i.single_part && prj.devices.get(&i.tag).is_some_and(|d| !d.parts.is_empty())).unwrap().tag.clone();
    let op = device_op(&prj, &other, |d| d.parts[0].count += 1);
    apply_same(&mut prj, &mut q, vec![op], "parts of another device");
    assert_eq!((q.recomputed("page_places"), q.recomputed("connections")), (places, conns), "no place is looked up again");
    assert_eq!(q.scanned(), 0);
}

/// The parts are read for the places of the devices placed part by part only: those of another place nothing.
#[test]
fn a_parts_edit_that_places_no_device_computes_no_connections() {
    let mut prj = openecraft_core::sample::demo_project();
    let tag = placed_device(&prj);
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let (places, owned, conns) = (q.recomputed("page_places"), q.recomputed("page_conns"), q.recomputed("connections"));
    let op = device_op(&prj, &tag, |d| {
        let mut extra = d.parts[0].clone();
        extra.number = "END-BRACKET-1".into();
        d.parts.push(extra);
    });
    apply_same(&mut prj, &mut q, vec![op], "accessory");
    assert_eq!(q.recomputed("page_places"), places, "no place is looked up again");
    assert_eq!((q.recomputed("page_conns"), q.recomputed("connections")), (owned, conns));
    assert_eq!(q.scanned(), 0);
}

#[test]
fn a_renamed_device_reaches_the_connections() {
    let mut prj = openecraft_core::sample::demo_project();
    let tag = placed_device(&prj);
    let id = *prj.names.get(tag.as_str()).unwrap();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let conns = q.recomputed("connections");
    let op = openecraft_core::engine::TypedOp::RenameDevice { id, before: tag.clone(), after: format!("{tag}9") };
    apply_same(&mut prj, &mut q, vec![op], "renamed");
    assert!(prj.devices.contains_key(format!("{tag}9").as_str()));
    assert_eq!(q.recomputed("connections"), conns, "the row under another tag places no device elsewhere");
    // Every row compared gives the same.
    assert_same(&prj, &mut q, "all compared");
}

/// The demo with `-K1` placed twice as single parts, the second of another part that its symbols select and its
/// row does not hold yet: the panel layout finds the symbols nowhere until the row gets that part.
fn k1_of_two_parts() -> Project {
    let mut prj = openecraft_core::sample::demo_project();
    let (ei, base) = prj.layout.find_device("-K1").map(|(ei, it)| (ei, it.clone())).unwrap();
    prj.layout.enclosures[ei].items.retain(|i| i.id != base.id);
    let mut first = base.clone();
    first.id = prj.new_id();
    first.single_part = true;
    let mut second = first.clone();
    second.id = prj.new_id();
    second.x += 100.0;
    second.part = "SECOND.PART".into();
    prj.layout.enclosures[ei].items.extend([first, second]);
    let mut part = openecraft_core::panel::part_by_number(&prj, &base.part).unwrap().into_owned();
    part.number = "SECOND.PART".into();
    prj.parts.push(part);
    for s in prj.pages.iter_mut().flat_map(|p| &mut p.symbols).filter(|s| s.tag == "-K1") {
        s.values.insert("function.part_number".into(), "SECOND.PART".into());
    }
    prj
}

#[test]
fn a_part_of_a_device_that_places_its_symbols_reaches_the_connections() {
    let mut prj = k1_of_two_parts();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let before = legacy(&prj).2;
    let conns = q.recomputed("connections");
    let op = device_op(&prj, "-K1", |d| d.parts.push(openecraft_core::parts::PartRef { number: "SECOND.PART".into(), count: 1, ..Default::default() }));
    apply_same(&mut prj, &mut q, vec![op], "part added");
    assert_eq!(q.recomputed("connections"), conns + 1);
    assert_ne!(legacy(&prj).2, before, "the part read places -K1 and changes its connections");
}

/// A parts edit of a device on 500 pages against the connections of the whole build (what the one query of
/// all connections ran before 2.4 E4 part 2). The project has no panel layout, so the edit moves no device and computes
/// no page again: the time of finding that out. `cargo test -p openecraft-analysis --release --test it bench_parts_edit -- --ignored --nocapture`
#[test]
#[ignore = "timing, run by hand"]
fn bench_parts_edit_against_the_legacy_build() {
    use std::time::Instant;
    let mut prj = openecraft_core::sample::bench_project(500, 1);
    let tag = placed_device(&prj);
    let mut q = NetQueries::default();
    queried(&mut q, &prj);
    let (nl, open, _) = legacy(&prj);
    let t = Instant::now();
    connections(&prj, &nl, &open);
    println!("legacy connections: {:?}", t.elapsed());
    let owned = q.recomputed("page_conns");
    let op = device_op(&prj, &tag, |d| d.parts[0].count += 1);
    let t = Instant::now();
    apply_same(&mut prj, &mut q, vec![op], "parts edit");
    println!("queries and legacy check, parts edit: {:?} ({} pages computed again)", t.elapsed(), q.recomputed("page_conns") - owned);
    let op = device_op(&prj, &tag, |d| d.parts[0].count += 1);
    op.apply(&mut prj).unwrap();
    let changes = ChangeSet::of_ops_in(&[openecraft_core::engine::Op::Typed(op)], &prj);
    let t = Instant::now();
    q.sync_changed(&prj, Some(&changes));
    let (nl, open) = q.netlists(&prj);
    q.connections(&prj, &nl, &open);
    println!("queries, parts edit: {:?}", t.elapsed());
}

/// The page owning a net: the first page it runs over.
fn owner(net: &Net) -> usize {
    net.pins.iter().map(|p| p.page).chain(net.wires.iter().map(|w| w.0)).min().unwrap_or(0)
}

/// The pages owning a net with a connection point of a symbol tagged `tag`.
fn owners_of(prj: &Project, tag: &str) -> HashSet<usize> {
    let open = Netlist::build(prj, false);
    open.nets.iter().filter(|n| !n.fluid && n.pins.iter().any(|p| prj.pages[p.page].symbols[p.sym].tag == tag)).map(owner).collect()
}

#[test]
fn a_parts_edit_computes_the_connections_of_the_pages_owning_the_nets_of_its_device_only() {
    let mut prj = k1_of_two_parts();
    let shown: HashSet<usize> = prj.pages.iter().enumerate().filter(|(_, pg)| pg.symbols.iter().any(|s| s.tag == "-K1")).map(|(pi, _)| pi).collect();
    let all: HashSet<usize> = Netlist::build(&prj, false).nets.iter().filter(|n| !n.fluid).map(owner).collect();
    let expected = owners_of(&prj, "-K1");
    assert!(shown.len() > 1 && expected.len() < all.len(), "-K1 on {shown:?}, owners {expected:?} of {all:?}");
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let owned = q.recomputed("page_conns");
    let op = device_op(&prj, "-K1", |d| d.parts.push(openecraft_core::parts::PartRef { number: "SECOND.PART".into(), count: 1, ..Default::default() }));
    apply_same(&mut prj, &mut q, vec![op], "part added");
    assert_eq!(q.recomputed("page_conns") - owned, expected.len(), "the owners {expected:?}");
    assert_eq!(q.scanned(), 0);
    assert_eq!(q.entries(), fresh_entries(&prj));
}

#[test]
fn a_page_edit_computes_the_connections_of_its_owners_again() {
    let mut prj = openecraft_core::sample::bench_project(12, 3);
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let open = Netlist::build(&prj, false);
    let at = 6;
    let (net, pin) = open.nets.iter().filter(|n| !n.fluid && n.pins.len() > 1).find_map(|n| n.pins.iter().find(|p| p.page == at).map(|p| (n, *p))).expect("a net on the page");
    let owners: HashSet<usize> = open.nets.iter().filter(|n| !n.fluid && n.pins.iter().any(|p| p.page == at)).map(owner).collect();
    assert!(owners.contains(&owner(net)));
    let owned = q.recomputed("page_conns");
    prj.pages[at].symbols[pin.sym].pos.x += 40.0;
    assert_same(&prj, &mut q, "moved");
    assert!(q.recomputed("page_conns") - owned >= owners.len());
    assert_eq!(q.entries(), fresh_entries(&prj));
}

/// A device that is only drawn gets its row with its first part or value, and loses it with the last.
#[test]
fn a_new_or_deleted_device_row_that_places_no_device_computes_no_connections() {
    let mut prj = openecraft_core::sample::demo_project();
    let tag = placed_device(&prj);
    let row = prj.devices.remove(tag.as_str()).unwrap();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let (places, owned, conns) = (q.recomputed("page_places"), q.recomputed("page_conns"), q.recomputed("connections"));
    let create = openecraft_core::engine::TypedOp::Device { tag, id: None, before: None, after: Some(Box::new(row)) };
    let delete = create.inverse();
    apply_same(&mut prj, &mut q, vec![create], "row created");
    assert_eq!(q.recomputed("page_places"), places, "no place is looked up again");
    assert_eq!((q.recomputed("page_conns"), q.recomputed("connections")), (owned, conns));
    assert_eq!(q.entries(), fresh_entries(&prj));
    apply_same(&mut prj, &mut q, vec![delete], "row deleted");
    assert_eq!((q.recomputed("page_conns"), q.recomputed("connections")), (owned, conns));
    assert_eq!(q.entries(), fresh_entries(&prj));
}

/// A net over several pages is owned by the first of them: another one when that page is removed or moved.
#[test]
fn a_net_whose_first_page_is_removed_or_moved_gets_another_owner() {
    let mut prj = openecraft_core::sample::demo_project();
    let open = Netlist::build(&prj, false);
    let first = open.nets.iter().filter(|n| !n.fluid).find(|n| n.pins.iter().any(|p| p.page != owner(n))).map(owner).expect("a net over several pages");
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let before = legacy(&prj).2;
    let page = prj.pages.remove(first);
    assert_same(&prj, &mut q, "its first page removed");
    prj.pages.push(page);
    assert_same(&prj, &mut q, "its first page put at the end");
    let page = prj.pages.pop().unwrap();
    prj.pages.insert(first, page);
    assert_same(&prj, &mut q, "its first page back");
    assert!(legacy(&prj).2 == before);
}

/// A jumper from the first terminal of the strip `tag` to the last.
fn link_terminals(prj: &mut Project, tag: &str) {
    let on = openecraft_core::strips::terminals(prj, tag);
    let link = openecraft_core::model::jumper_links::JumperLink::new(on[0].id, on.last().unwrap().id, Default::default());
    prj.strips.entry(tag.into()).or_default().links.push(link);
}

/// The pages that own the nets of `prj` for which `f` holds.
fn owners_where(prj: &Project, f: impl Fn(&Net) -> bool) -> HashSet<usize> {
    Netlist::build(prj, false).nets.iter().filter(|n| !n.fluid && f(n)).map(owner).collect()
}

/// A symbol off its wires splits nets, which shifts the index and the made up name of every net after them: the other
/// pages are not computed again.
#[test]
fn a_symbol_off_its_wires_computes_the_connections_of_its_nets_again() {
    let mut prj = openecraft_core::sample::bench_project(40, 3);
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let at = 21;
    let si = prj.pages[at].symbols.iter().position(|s| s.tag.starts_with("-P")).unwrap();
    let id = prj.pages[at].symbols[si].id;
    let wires: HashSet<u64> = Netlist::build(&prj, false).nets.iter().filter(|n| n.pins.iter().any(|p| prj.pages[p.page].symbols[p.sym].id == id)).flat_map(|n| n.wires.iter().map(|w| w.1)).collect();
    let touched = |prj: &Project| owners_where(prj, |n| n.wires.iter().any(|w| wires.contains(&w.1)) || n.pins.iter().any(|p| prj.pages[p.page].symbols[p.sym].id == id));
    let before = legacy(&prj);
    let mut owners = touched(&prj);
    for (what, dx) in [("off its wires", 7.0), ("back", -7.0)] {
        prj.pages[at].symbols[si].pos.x += dx;
        owners.extend(touched(&prj));
        let ran = q.recomputed("page_conns");
        assert_same(&prj, &mut q, what);
        let ran = q.recomputed("page_conns") - ran;
        assert!(ran > 0 && ran <= owners.len(), "{what}: {ran} pages, the nets are on {owners:?}");
        assert_eq!(q.entries(), fresh_entries(&prj), "{what}");
    }
    assert!(owners.len() < 5 && legacy(&prj) == before);
}

/// Another tag of a symbol changes its page only: what the connections read of the nets is taken again for the pages owning
/// a net on it whose wires have a cable or values of their own, not for every page, and the nets themselves for none.
#[test]
fn a_retagged_symbol_reads_the_nets_of_the_owners_on_its_page_again_only() {
    let mut prj = openecraft_core::sample::bench_project(40, 3);
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let at = 21;
    let si = prj.pages[at].symbols.iter().position(|s| s.tag.starts_with("-P")).unwrap();
    let owners = owners_where(&prj, |n| n.pins.iter().any(|p| p.page == at) || n.wires.iter().any(|w| w.0 == at));
    assert!(owners.contains(&at) && owners.len() < 5, "{owners:?}");
    let names = ["page_nets", "page_paths", "page_joints"];
    let (ran, owned) = (names.map(|n| q.recomputed(n)), q.recomputed("page_conns"));
    prj.pages[at].symbols[si].set_tag("-P987".to_string());
    assert_same(&prj, &mut q, "retagged");
    assert_eq!(names.map(|n| q.recomputed(n)), ran, "the connections do not read this tag: {names:?}");
    let again = q.recomputed("page_conns") - owned;
    assert!(again <= owners.len(), "{again} pages, the nets are on {owners:?}");
    // The source of a connection by the order of the tags: every tag is read.
    prj.wire_settings.source_by = openecraft_core::model::SourceBy::TagOrder;
    assert_same(&prj, &mut q, "by tag order");
    let ran = names.map(|n| q.recomputed(n));
    prj.pages[at].symbols[si].set_tag("-A1".to_string());
    assert_same(&prj, &mut q, "retagged, by tag order");
    for (name, ran) in names.into_iter().zip(ran) {
        let again = q.recomputed(name) - ran;
        assert!(again <= owners.len(), "{name}: {again} pages, the nets are on {owners:?}");
    }
    assert!(q.recomputed("page_nets") > ran[0], "the owners are read again");
    assert_eq!(q.entries(), fresh_entries(&prj));
}

/// `after`, a state edited from `prj` on page `at` alone, with what a step of the editor adds at its end: the ids of new
/// devices, and what follows the wires, cores and terminals.
fn step_ended(prj: &Project, mut after: Project, at: usize) -> Project {
    let pages = [prj.pages[at].id];
    after.sync_device_ids();
    openecraft_core::conndef::follow(&mut after, prj, Some(&pages));
    openecraft_core::line::follow(&mut after, prj, Some(&pages));
    openecraft_core::model::jumper_links::follow(&mut after, prj, Some(&pages));
    after.sync_device_ids();
    after
}

/// Another tag of a device whose tag the connections do not read costs what a move costs: nothing about the whole project
/// runs again, the places of the devices are looked up on its page only, and a potential over every page is not gone through.
#[test]
fn a_retagged_device_computes_no_connections_of_other_pages() {
    use openecraft_core::engine::{PropRef, TypedOp, Value};
    let mut prj = openecraft_core::sample::scale_project(30);
    let schematics: Vec<usize> = (0..prj.pages.len()).filter(|&i| prj.pages[i].kind == PageKind::Schematic).collect();
    let last = *schematics.last().unwrap();
    // A symbol without wires, the one the benchmark tags.
    let free = SymbolInst { id: prj.new_id(), sym: "coil".into(), pos: p(500.0, 300.0), tag: "-K9".into(), ..Default::default() };
    prj.pages[last].symbols.push(free);
    prj.sync_device_ids();
    let mut held = NetQueries::default();
    assert_same(&prj, &mut held, "before");
    let entries = held.entries();
    let whole = ["conn_project", "undrawn_project", "traced", "planned_points", "read_tags", "place_host", "joints", "scan_paths", "page_nets", "page_paths", "page_joints", "connections"];
    let special: HashSet<u64> = prj.pages.iter().flat_map(|p| &p.wires).filter(|w| !w.cable.is_empty() || w.sets_values()).map(|w| w.id).collect();
    let read_on = |at: usize| owners_where(&prj, |n| n.wires.iter().any(|w| w.0 == at) && n.wires.iter().any(|w| special.contains(&w.1)));
    // The symbol of a cable gives its tag to the cable.
    let tagged = |s: &SymbolInst| !s.tag.is_empty() && !s.is_cable_symbol() && prj.cable(&s.tag).is_none() && prj.symbol(&s.sym).is_some_and(|d| s.func(&d).has_tag());
    let strips: HashSet<&str> = prj.strips.iter().filter(|(_, d)| d.pe_rail || !d.links.is_empty()).map(|(t, _)| t.as_str()).collect();
    let mut retagged = 0;
    for &at in schematics.iter().rev().take(3) {
        let read = read_on(at);
        for si in (0..prj.pages[at].symbols.len()).filter(|&si| tagged(&prj.pages[at].symbols[si]) && !strips.contains(prj.pages[at].symbols[si].tag.as_str())) {
            let mut after = prj.clone();
            let op = TypedOp::set(&prj, prj.pages[at].symbols[si].id, PropRef::SymbolTag, Value::Text(format!("-K9{si:04}"))).expect("symbol");
            op.apply(&mut after).unwrap();
            let after = step_ended(&prj, after, at);
            let changes = ChangeSet::of_patch(&openecraft_core::engine::Patch::between(&prj, &after).unwrap());
            let mut q = held.clone();
            let (ran, owned, placed) = (whole.map(|n| q.recomputed(n)), q.recomputed("page_conns"), ["page_places", "owner_places"].map(|n| q.recomputed(n)));
            q.sync_changed(&after, Some(&changes));
            let (nl, open) = q.netlists(&after);
            let conns = q.connections(&after, &nl, &open);
            assert_eq!(whole.map(|n| q.recomputed(n)), ran, "symbol {si} on page {at}: {whole:?}");
            assert_eq!(q.recomputed("page_places") - placed[0], 1, "symbol {si} on page {at}: the places on its page");
            assert_eq!(q.recomputed("owner_places"), placed[1], "symbol {si} on page {at}: no device of a copy is placed");
            let again = q.recomputed("page_conns") - owned;
            assert!(again <= read.len(), "symbol {si} on page {at}: {again} pages, wires with values are on {read:?}");
            let b = legacy(&after);
            assert!(*nl == b.0 && *open == b.1 && *conns == b.2, "symbol {si} on page {at}");
            assert_eq!(q.entries(), entries, "symbol {si} on page {at}");
            retagged += 1;
        }
    }
    assert!(retagged > 10, "{retagged}");
}

/// The tags the connections do read: of a strip with a jumper, of an end of an exchanged connection, of a placed device and,
/// with sources by tag order, all. Tags given at random between edits of what makes them read give what the whole build gives.
#[test]
fn random_tags_give_what_the_legacy_build_gives() {
    use openecraft_core::model::{panel::ConnectionSource, SourceBy};
    let samples = openecraft_core::sample::EXAMPLES.iter().take(3).map(|e| (e.build)());
    let mut exchanged = 0;
    for (n, mut prj) in [openecraft_core::sample::demo_project(), k1_of_two_parts()].into_iter().chain(samples).enumerate() {
        let mut q = NetQueries::default();
        assert_same(&prj, &mut q, "before");
        let mut seed: u64 = 97 + n as u64;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n.max(1)
        };
        let drawn: Vec<usize> = (0..prj.pages.len()).filter(|&i| prj.pages[i].symbols.iter().any(|s| !s.tag.is_empty())).collect();
        let tags: Vec<String> = prj.pages.iter().flat_map(|p| &p.symbols).map(|s| s.tag.clone()).filter(|t| !t.is_empty()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        for step in 0..60 {
            let at = drawn[next(drawn.len())];
            let kind = next(10);
            let mut after = prj.clone();
            match kind {
                0 => after.wire_settings.source_by = if after.wire_settings.source_by == SourceBy::TagOrder { SourceBy::Placement } else { SourceBy::TagOrder },
                1 => {
                    let conns = legacy(&prj).2;
                    if let Some(c) = (!conns.is_empty()).then(|| &conns[next(conns.len())]) {
                        let (source, target) = (pin_designation(&prj, c.b), pin_designation(&prj, c.a));
                        after.layout.connection_sources.push(ConnectionSource { source: source.into(), target: target.into() });
                        exchanged += 1;
                    }
                }
                2 => drop(after.layout.connection_sources.pop()),
                3 => {
                    let strip = tags.iter().find(|t| openecraft_core::strips::terminals(&prj, t).len() > 1);
                    if let Some(strip) = strip {
                        link_terminals(&mut after, strip);
                    }
                }
                4 => after.strips.values_mut().for_each(|s| s.links.clear()),
                5 => after.strips.values_mut().for_each(|s| s.pe_rail = !s.pe_rail),
                _ => {
                    // Another device of the project, a new one, or the tag it had.
                    let with: Vec<usize> = (0..prj.pages[at].symbols.len()).filter(|&i| !prj.pages[at].symbols[i].tag.is_empty()).collect();
                    let Some(&si) = with.get(next(with.len())) else { continue };
                    let tag = if next(3) == 0 { format!("-N{step}") } else { tags[next(tags.len())].clone() };
                    after.pages[at].symbols[si].set_tag(tag);
                    after = step_ended(&prj, after, at);
                }
            }
            // The tag it had, or nothing there to take back.
            if after == prj {
                continue;
            }
            becomes_same(&mut prj, after, &mut q, &format!("project {n}, step {step}, edit {kind}"));
        }
        assert_eq!(q.entries(), fresh_entries(&prj), "project {n}");
    }
    assert!(exchanged > 5, "{exchanged}");
}

#[test]
fn an_edit_of_a_cable_or_strip_computes_the_connections_that_read_it_again() {
    let mut prj = openecraft_core::sample::bench_project(40, 3);
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let tag = prj.cables.iter().map(|c| c.tag.clone()).find(|t| prj.pages.iter().any(|p| p.wires.iter().any(|w| w.cable == *t))).expect("a cable drawn on wires");
    let drawn: HashSet<u64> = prj.pages.iter().flat_map(|p| &p.wires).filter(|w| w.cable == tag).map(|w| w.id).collect();
    let owners = owners_where(&prj, |n| n.wires.iter().any(|w| drawn.contains(&w.1)));
    let ran = q.recomputed("page_conns");
    let mut after = prj.clone();
    after.cables.iter_mut().find(|c| c.tag == tag).unwrap().cross_section = "50".into();
    becomes_same(&mut prj, after, &mut q, "cross section");
    let again = q.recomputed("page_conns") - ran;
    assert!(again > 0 && again <= owners.len() && owners.len() < 5, "{again} pages, {tag} is on {owners:?}");

    // Strips of several terminals, the one on the fewest pages of nets first.
    let strips_of = |prj: &Project| {
        let on = |tag: &str| -> HashSet<usize> {
            let ids: HashSet<u64> = openecraft_core::strips::terminals(prj, tag).iter().map(|t| t.id).collect();
            owners_where(prj, |n| n.pins.iter().any(|p| ids.contains(&prj.pages[p.page].symbols[p.sym].id)))
        };
        let tags: std::collections::BTreeSet<String> = prj.pages.iter().flat_map(|p| &p.symbols).map(|s| s.tag.clone()).filter(|t| openecraft_core::strips::terminals(prj, t).len() > 1).collect();
        let mut strips: Vec<(HashSet<usize>, String)> = tags.into_iter().map(|t| (on(&t), t)).collect();
        strips.sort_by_key(|(on, _)| on.len());
        strips
    };
    let several = |prj: &Project| strips_of(prj).first().is_some_and(|(on, _)| on.len() < owners_where(prj, |_| true).len()) && strips_of(prj).len() > 1;
    let mut prj = openecraft_core::sample::EXAMPLES.iter().map(|e| (e.build)()).find(several).expect("an example with two strips");
    prj.strips.values_mut().for_each(|s| s.links.clear());
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "strips");
    let strips = strips_of(&prj);
    let [(owners, strip), .., (_, other)] = &strips[..] else { panic!("two strips") };
    let mut after = prj.clone();
    let row = after.strips.entry(strip.clone()).or_default();
    row.same_number = !row.same_number;
    row.spares += 1;
    let ran = q.recomputed("page_conns");
    becomes_same(&mut prj, after, &mut q, "strip option");
    assert_eq!(q.recomputed("page_conns"), ran, "strip option");
    // The first joint of a project changes how the wires of every net are chained; the next one only those on it.
    let mut after = prj.clone();
    link_terminals(&mut after, other);
    becomes_same(&mut prj, after, &mut q, "first jumper");
    let ran = q.recomputed("page_conns");
    let mut after = prj.clone();
    link_terminals(&mut after, strip);
    becomes_same(&mut prj, after, &mut q, "second jumper");
    let again = q.recomputed("page_conns") - ran;
    assert!(again > 0 && again <= owners.len() && owners.len() < owners_where(&prj, |_| true).len(), "{again} pages, {strip} is on {owners:?}");
}

/// Edits of what the queries of the nets of a page read, each synced with its change set, some taken back.
#[test]
fn random_edits_of_pages_cables_and_strips_give_what_the_legacy_build_gives() {
    let samples = openecraft_core::sample::EXAMPLES.iter().take(5).map(|e| (e.build)());
    for (n, mut prj) in [k1_of_two_parts(), openecraft_core::sample::layout_bench_project(14, 5)].into_iter().chain(samples).enumerate() {
        let mut q = NetQueries::default();
        assert_same(&prj, &mut q, "before");
        let mut seed: u64 = 23 + n as u64;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n.max(1)
        };
        let mut back = prj.clone();
        for step in 0..40 {
            let mut after = prj.clone();
            let pi = next(after.pages.len());
            let kind = next(16);
            match kind {
                0 | 1 if !after.pages[pi].symbols.is_empty() => {
                    let si = next(after.pages[pi].symbols.len());
                    after.pages[pi].symbols[si].pos.x += [7.0, 10.0, -20.0][next(3)];
                }
                2 if !after.pages[pi].wires.is_empty() => drop(after.pages[pi].wires.remove(next(prj.pages[pi].wires.len()))),
                3 if !after.pages[pi].wires.is_empty() && !after.cables.is_empty() => {
                    let (wi, tag) = (next(after.pages[pi].wires.len()), after.cables[next(prj.cables.len())].tag.clone());
                    (after.pages[pi].wires[wi].cable, after.pages[pi].wires[wi].core) = (tag, "1".into());
                }
                4 if after.pages.iter().filter(|p| p.kind == PageKind::Schematic).count() > 2 => drop(after.pages.remove(pi)),
                5 if after.pages.len() > 1 => {
                    let page = after.pages.remove(pi);
                    after.pages.insert(next(after.pages.len() + 1), page);
                }
                6 => {
                    let mut page = Page::clone(&after.pages[pi]);
                    page.id = after.new_id();
                    page.symbols.iter_mut().for_each(|s| s.id = after.new_id());
                    page.wires.iter_mut().for_each(|w| w.id = after.new_id());
                    after.pages.insert(pi, page);
                }
                7 if !after.cables.is_empty() => {
                    let ci = next(after.cables.len());
                    match next(3) {
                        0 => after.cables[ci].cross_section = "2.5".into(),
                        1 => drop(after.cables.remove(ci)),
                        _ => after.cables[ci].tag.push('x'),
                    }
                }
                8 => {
                    let strips: Vec<String> = after.pages[pi].symbols.iter().map(|s| s.tag.clone()).filter(|t| openecraft_core::strips::terminals(&after, t).len() > 1).collect();
                    match strips.get(next(strips.len())) {
                        Some(tag) => link_terminals(&mut after, tag),
                        None => after.strips.values_mut().for_each(|s| s.links.clear()),
                    }
                }
                9 if !after.layout.enclosures.is_empty() => {
                    let ei = next(after.layout.enclosures.len());
                    after.layout.enclosures[ei].items.pop();
                }
                // What makes the nets of a page read the whole project.
                12 | 13 => {
                    let flag = ["page.cable_per_connection", "page.use_drawn_wire_targets"][kind - 12];
                    let on = after.pages[pi].values.get(flag).is_some_and(|v| v == "true");
                    after.pages[pi].values.insert(flag.into(), if on { "false" } else { "true" }.into());
                }
                14 => {
                    let terminals: Vec<(usize, usize)> = after.pages.iter().enumerate().flat_map(|(p, pg)| pg.symbols.iter().enumerate().map(move |(s, sym)| (p, s, sym))).filter(|(.., s)| after.symbol(&s.sym).is_some_and(|d| d.func == Func::Terminal)).map(|(p, s, _)| (p, s)).collect();
                    if !terminals.is_empty() {
                        let ((p, s), (on, bottom)) = (terminals[next(terminals.len())], terminals[next(terminals.len())]);
                        let (id, tag) = (after.pages[on].symbols[bottom].id, after.pages[on].symbols[bottom].tag.clone());
                        let s = &mut after.pages[p].symbols[s];
                        (s.block, s.level, s.tag) = (id, Some(2), tag);
                    }
                }
                15 if !after.pages[pi].symbols.is_empty() => {
                    // An id used twice, as old files have it.
                    let other = next(after.pages.len());
                    if let Some(id) = after.pages[other].symbols.first().map(|s| s.id) {
                        let si = next(after.pages[pi].symbols.len());
                        after.pages[pi].symbols[si].id = id;
                    }
                }
                _ => after = back.clone(),
            }
            back = prj.clone();
            if after != prj {
                becomes_same(&mut prj, after, &mut q, &format!("sample {n}, step {step}, kind {kind}, page {pi}"));
            }
        }
        assert_eq!(q.entries(), fresh_entries(&prj), "sample {n}");
    }
}

/// The bottom terminal of a block names the terminals on it, on whatever page it is drawn: its label decides here
/// whether an exchanged source and target is that of the connection.
#[test]
fn a_connection_follows_the_bottom_terminal_of_a_block_on_another_page() {
    let mut prj = openecraft_core::sample::demo_project();
    let mut q = NetQueries::default();
    let terminal = |p: PinRef| prj.symbol(&prj.pages[p.page].symbols[p.sym].sym).is_some_and(|d| d.func == Func::Terminal);
    let c = legacy(&prj).2.into_iter().find(|c| terminal(c.b) && !terminal(c.a)).expect("a connection to a terminal");
    let mut bottom = prj.pages[c.b.page].symbols[c.b.sym].clone();
    bottom.id = prj.new_id();
    let mut page = Page::default();
    (page.id, page.name, page.kind) = (prj.new_id(), "99".into(), PageKind::Schematic);
    let top = &mut prj.pages[c.b.page].symbols[c.b.sym];
    (top.block, top.level) = (bottom.id, Some(2));
    page.symbols.push(bottom);
    prj.pages.push(page);
    let source = openecraft_core::model::panel::ConnectionSource { source: pin_designation(&prj, c.b).into(), target: pin_designation(&prj, c.a).into() };
    prj.layout.connection_sources.push(source);
    let ends = |prj: &Project| legacy(prj).2.iter().find(|x| x.key == c.key).map(|x| (x.a, x.b));
    assert_same(&prj, &mut q, "on a block");
    assert_eq!(ends(&prj), Some((c.b, c.a)));
    prj.pages.last_mut().unwrap().symbols[0].label = "other".into();
    assert_same(&prj, &mut q, "bottom terminal renamed");
    assert_eq!(ends(&prj), Some((c.a, c.b)));
}

/// On a page with a cable of each connection, a core on a connection counts for its net where no wire of any page
/// shows the core.
#[test]
fn a_connection_on_a_page_with_a_cable_of_each_follows_the_cores_drawn_on_other_pages() {
    let mut prj = openecraft_core::sample::demo_project();
    let mut q = NetQueries::default();
    let tag = |prj: &Project, p: PinRef| prj.pages[p.page].symbols[p.sym].tag.clone();
    let (nl, open, conns) = legacy(&prj);
    drop(nl);
    let alone = |c: &Connection| open.nets.iter().any(|n| n.pins.len() == 2 && !n.wires.is_empty() && n.pins.contains(&c.a) && n.pins.contains(&c.b));
    let c = conns.iter().find(|c| c.cable.is_empty() && alone(c) && tag(&prj, c.a) != tag(&prj, c.b)).expect("a net of two points").clone();
    prj.pages[c.a.page].values.insert("page.cable_per_connection".into(), "true".into());
    let (id, core) = (prj.new_id(), prj.new_id());
    let row = openecraft_core::model::line::Core { id: core, name: "1".into(), connection: Some(c.key), ..Default::default() };
    prj.cables.push(openecraft_core::model::Cable { id, tag: "-W77".into(), cores: "2".into(), core_rows: vec![row], ..Default::default() });
    // The cable runs the other way than the connection is drawn.
    let (from, to) = (tag(&prj, c.b), tag(&prj, c.a));
    prj.put_cable_value("-W77", "cable.source", &from);
    prj.put_cable_value("-W77", "cable.target", &to);
    let ends = |prj: &Project| legacy(prj).2.iter().find(|x| x.key == c.key).map(|x| (x.a, x.b));
    assert_same(&prj, &mut q, "a core no wire shows");
    assert_eq!(ends(&prj), Some((c.b, c.a)));
    let mut page = Page::default();
    (page.id, page.name, page.kind) = (prj.new_id(), "99".into(), PageKind::Schematic);
    page.wires.push(openecraft_core::model::Wire { id: prj.new_id(), a: p(10.0, 10.0), b: p(50.0, 10.0), cable: "-W77".into(), core: "1".into(), ..Default::default() });
    prj.pages.push(page);
    assert_same(&prj, &mut q, "the core on a wire of another page");
    assert_eq!(ends(&prj), Some((c.a, c.b)));
    prj.pages.last_mut().unwrap().wires[0].core = "2".into();
    assert_same(&prj, &mut q, "another core on that wire");
    assert_eq!(ends(&prj), Some((c.b, c.a)));
}

/// Two jumpers that meet at a terminal connect the outer ones too: also where the terminal between them is on another net.
#[test]
fn the_joints_of_some_terminals_are_those_of_the_whole_project() {
    use openecraft_core::model::{jumper_links::JumperLink, JumperKind};
    let mut prj = openecraft_core::sample::demo_project();
    let on = openecraft_core::strips::terminals(&prj, "-X1");
    prj.strips.entry("-X1".into()).or_default().links = vec![JumperLink::new(on[0].id, on[1].id, JumperKind::PlugIn), JumperLink::new(on[1].id, on[2].id, JumperKind::Saddle)];
    let whole = openecraft_core::strips::Joints::new(&prj);
    let pin = |i: usize| PinRef { page: on[i].page, sym: on[i].sym, pin: 0 };
    assert!(whole.between(&prj, pin(0), pin(2)).is_some());
    for (a, b) in [(0, 1), (1, 2), (0, 2), (0, 3)] {
        let part = whole.of_pins(&prj, [pin(a), pin(b)].into_iter());
        assert_eq!(part.between(&prj, pin(a), pin(b)), whole.between(&prj, pin(a), pin(b)), "{a} and {b}");
    }
}

/// Parts added and removed, symbols moved and wires deleted at random, on several pages: the connections stay
/// those of the whole build.
#[test]
fn random_edits_give_what_the_legacy_build_gives() {
    let mut prj = k1_of_two_parts();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let mut seed: u64 = 7;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n.max(1)
    };
    let tags: Vec<String> = prj.devices.keys().cloned().collect();
    for step in 0..40 {
        match next(4) {
            0 | 1 => {
                let tag = tags[next(tags.len())].clone();
                let op = device_op(&prj, &tag, |d| if d.parts.len() > 1 || tag != "-K1" && !d.parts.is_empty() { d.parts.pop(); } else { d.parts.push(openecraft_core::parts::PartRef { number: "SECOND.PART".into(), count: 1, ..Default::default() }); });
                apply_same(&mut prj, &mut q, vec![op], &format!("step {step}: parts of {tag}"));
            }
            2 => {
                let pi = next(prj.pages.len());
                if let Some(s) = prj.pages[pi].symbols.get_mut(next(8)) {
                    s.pos.x += 20.0;
                }
                assert_same(&prj, &mut q, &format!("step {step}: symbol moved on page {pi}"));
            }
            _ => {
                let pi = next(prj.pages.len());
                if !prj.pages[pi].wires.is_empty() {
                    let wi = next(prj.pages[pi].wires.len());
                    prj.pages[pi].wires.remove(wi);
                }
                assert_same(&prj, &mut q, &format!("step {step}: wire deleted on page {pi}"));
            }
        }
    }
}

#[test]
fn a_core_row_changed_alone_reaches_the_connections() {
    let mut prj = openecraft_core::sample::demo_project();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let before = legacy(&prj).2;
    let alone = |c: &&Connection| c.cable.is_empty() && c.joint.is_empty() && before.iter().filter(|o| o.key == c.key).count() == 1;
    // On wires without a colour of their own: the core gives it.
    let plain = |c: &&Connection| !c.wires.is_empty() && c.wires.iter().all(|w| prj.pages[w.0].wires.iter().any(|x| x.id == w.1 && x.color.is_empty()));
    let free: Vec<ConnectionKey> = before.iter().filter(alone).filter(plain).map(|c| c.key).take(2).collect();
    let id = prj.new_id();
    // A core no wire names: assigned to a connection, then to another one, then without its row.
    for (what, carried) in [("assigned", Some(free[0])), ("another connection", Some(free[1])), ("row removed", None)] {
        let mut after = prj.clone();
        let cable = &mut after.cables[0];
        match carried {
            Some(key) => {
                cable.cores = format!("{} X9", cable.cores.trim_end_matches(" X9"));
                let row = cable.core_row_mut("X9", || id).unwrap();
                (row.connection, row.color) = (Some(key), "VT".into());
            }
            None => cable.core_rows.retain(|r| r.name != "X9"),
        }
        let ran = q.recomputed("connections");
        let ops = openecraft_core::engine::diff(&prj, &after);
        apply_same(&mut prj, &mut q, ops, what);
        assert_eq!(q.recomputed("connections"), ran + 1, "{what}");
        assert_eq!(q.scanned(), 0, "{what}");
        let (nl, open) = q.netlists(&prj);
        let on: Vec<ConnectionKey> = q.connections(&prj, &nl, &open).iter().filter(|c| c.core == "X9" && c.cable == prj.cables[0].tag && c.color == "VT").map(|c| c.key).collect();
        assert_eq!(on, carried.into_iter().collect::<Vec<_>>(), "{what}");
    }
    assert!(legacy(&prj).2 == before);
}

#[test]
fn a_deleted_device_row_and_its_undo_reach_the_connections() {
    let mut prj = k1_of_two_parts();
    prj.devices.get_mut("-K1").unwrap().parts.push(openecraft_core::parts::PartRef { number: "SECOND.PART".into(), count: 1, ..Default::default() });
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let placed = legacy(&prj).2;
    let row = prj.devices.get("-K1").cloned().unwrap();
    let delete = openecraft_core::engine::TypedOp::Device { tag: "-K1".into(), id: None, before: Some(Box::new(row)), after: None };
    let undo = delete.inverse();
    apply_same(&mut prj, &mut q, vec![delete], "row deleted");
    assert_ne!(legacy(&prj).2, placed, "without its row -K1 is placed nowhere");
    apply_same(&mut prj, &mut q, vec![undo], "deleted row back");
    assert!(legacy(&prj).2 == placed);
}

/// The queries synced with what differs between `prj` and `after`, against the legacy build.
fn becomes_same(prj: &mut Project, after: Project, q: &mut NetQueries, what: &str) {
    let changes = ChangeSet::of_patch(&openecraft_core::engine::Patch::between(prj, &after).unwrap());
    *prj = after;
    q.sync_changed(prj, Some(&changes));
    let (nl, open) = q.netlists(prj);
    let conns = Vec::clone(&q.connections(prj, &nl, &open));
    let b = legacy(prj);
    assert!(*nl == b.0 && *open == b.1, "{what}: netlists");
    assert!(conns == b.2, "{what}: connections");
}

/// An edit with what it is.
type Edit = (&'static str, fn(&mut Project));

#[test]
fn an_edit_of_what_the_connections_do_not_read_computes_no_connections() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.strips.entry("-X1".into()).or_default();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let names = ["conn_project", "undrawn_project", "page_places", "assigned", "joints", "page_conns", "connections"];
    let ran = names.map(|n| q.recomputed(n));
    let edits: [Edit; 7] = [
        ("cable length", |p| p.cables[0].length += 5.0),
        ("cable description", |p| p.cables[0].description.push('x')),
        ("cable diameter", |p| p.cables[0].diameter += 1.0),
        ("spare terminals", |p| p.strips.get_mut("-X1").unwrap().spares += 1),
        ("project description", |p| p.info.description.push('x')),
        ("wire colours shown", |p| p.wire_colors = !p.wire_colors),
        ("new id", |p| p.next_id += 1),
    ];
    for (what, edit) in edits {
        let mut after = prj.clone();
        edit(&mut after);
        assert!(after != prj, "{what}");
        becomes_same(&mut prj, after, &mut q, what);
        assert_eq!(names.map(|n| q.recomputed(n)), ran, "{what}");
    }
    // What they do read of a cable and a strip.
    let mut after = prj.clone();
    after.cables[0].cross_section = "50".into();
    becomes_same(&mut prj, after, &mut q, "cross section");
    assert!(q.recomputed("page_conns") > ran[5], "cross section");
    let ran = q.recomputed("page_conns");
    let mut after = prj.clone();
    link_terminals(&mut after, "-X1");
    becomes_same(&mut prj, after, &mut q, "strip link");
    assert!(q.recomputed("page_conns") > ran, "strip link");
}

/// Which rows are read follows the layout: a device placed part by part from now on has its parts read, and an edit of
/// them before that is not missed.
#[test]
fn a_device_placed_part_by_part_later_has_its_parts_read() {
    let by_parts = k1_of_two_parts();
    let mut prj = by_parts.clone();
    prj.layout.enclosures.iter_mut().flat_map(|e| &mut e.items).for_each(|i| i.single_part = false);
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "placed whole");
    let op = device_op(&prj, "-K1", |d| d.parts.push(openecraft_core::parts::PartRef { number: "SECOND.PART".into(), count: 1, ..Default::default() }));
    apply_same(&mut prj, &mut q, vec![op], "part added");
    let whole = prj.layout.clone();
    let mut after = prj.clone();
    after.layout = by_parts.layout.clone();
    becomes_same(&mut prj, after, &mut q, "placed part by part");
    let op = device_op(&prj, "-K1", |d| drop(d.parts.pop()));
    apply_same(&mut prj, &mut q, vec![op], "part removed");
    let mut after = prj.clone();
    after.layout = whole;
    becomes_same(&mut prj, after, &mut q, "placed whole again");
    assert_eq!(q.entries(), fresh_entries(&prj));
}

/// `prj` with the symbol `si` of page `at` moved by `d`, the ends of the wires at it with it.
fn moved_with_wires(prj: &Project, at: usize, si: usize, d: P) -> Project {
    let mut after = prj.clone();
    let sel = std::collections::BTreeSet::from([after.pages[at].symbols[si].id]);
    let ends = openecraft_core::ops::attached_wire_ends(&after.symbol_table(), &after.pages[at], &sel);
    openecraft_core::ops::translate(&mut after.pages[at], &sel, &ends, d);
    after
}

/// A symbol moved with its wires joins what it joined before: nothing about the whole project runs again, and of the nets
/// on its page only those with a wire that has a cable or values of its own are gone through again, not a potential
/// over every page.
#[test]
fn a_symbol_moved_with_its_wires_computes_no_connections_of_other_pages() {
    let prj = openecraft_core::sample::scale_project(30);
    let mut held = NetQueries::default();
    assert_same(&prj, &mut held, "before");
    let before = legacy(&prj);
    let entries = held.entries();
    let whole = ["conn_project", "undrawn_project", "traced", "planned_points", "place_host", "owner_places", "joints", "scan_paths", "page_nets", "page_paths", "page_joints", "connections"];
    let (mut moves, mut of_potentials) = (0, 0);
    // The pages of the last copy of the demo.
    let schematics: Vec<usize> = (0..prj.pages.len()).filter(|&i| prj.pages[i].kind == PageKind::Schematic).collect();
    let mut kept_points = 0;
    for &at in schematics.iter().rev().take(3) {
        let on_page = owners_where(&prj, |n| n.wires.iter().any(|w| w.0 == at) || n.pins.iter().any(|p| p.page == at));
        let special: HashSet<u64> = prj.pages.iter().flat_map(|p| &p.wires).filter(|w| !w.cable.is_empty() || w.sets_values()).map(|w| w.id).collect();
        let read = owners_where(&prj, |n| n.wires.iter().any(|w| w.0 == at) && n.wires.iter().any(|w| special.contains(&w.1)));
        for si in 0..prj.pages[at].symbols.len() {
            let mut after = moved_with_wires(&prj, at, si, if si % 2 == 0 { p(0.0, 2.0) } else { p(2.0, 0.0) });
            // As every step of the editor ends: a definition point beside its wire, which runs at an angle now, goes back
            // onto it. Left there it would no longer count for its connection.
            let beside = after.pages[at].conn_defs.clone();
            openecraft_core::conndef::follow(&mut after, &prj, Some(&[prj.pages[at].id]));
            let on = |pg: &Page| pg.conn_defs.iter().map(|c| pg.wires.iter().any(|w| w.id == c.line && c.lies_on(w))).collect::<Vec<bool>>();
            assert_eq!(on(&after.pages[at]), on(&prj.pages[at]), "symbol {si} on page {at}: the points on their wires");
            // Moved onto another wire, or past another connection point of a net: other connections.
            if after.pages[at].wires == prj.pages[at].wires || legacy(&after) != before {
                continue;
            }
            let mut q = held.clone();
            let ran = whole.map(|n| q.recomputed(n));
            let owned = q.recomputed("page_conns");
            assert_same(&after, &mut q, "moved");
            assert_eq!(whole.map(|n| q.recomputed(n)), ran, "symbol {si} on page {at}: {whole:?}");
            let again = q.recomputed("page_conns") - owned;
            assert!(again <= read.len(), "symbol {si} on page {at}: {again} pages, wires with values are on {read:?}");
            assert_eq!(q.entries(), entries, "symbol {si} on page {at}");
            moves += 1;
            kept_points += usize::from(beside.iter().zip(&after.pages[at].conn_defs).any(|(a, b)| a.pos != b.pos));
            let id = prj.pages[at].symbols[si].id;
            let far = before.1.nets.iter().any(|n| !n.fluid && owner(n) != at && n.pins.iter().any(|p| prj.pages[p.page].symbols[p.sym].id == id));
            of_potentials += usize::from(far && read.len() < on_page.len());
        }
    }
    assert!(moves > 5 && of_potentials > 0 && kept_points > 0, "{moves} moves, {of_potentials} of them on a net of another page, {kept_points} with a point that follows its wire");
}

/// Symbols moved with their wires at random, between edits of all that makes the connections read more of the drawing than
/// the order of the connection points: the connections stay those of the whole build.
#[test]
fn random_moves_with_wires_give_what_the_legacy_build_gives() {
    use openecraft_core::model::{ConnDef, Junction, NumberPer};
    let samples = openecraft_core::sample::EXAMPLES.iter().take(3).map(|e| (e.build)());
    for (n, mut prj) in [openecraft_core::sample::demo_project(), openecraft_core::sample::bench_project(8, 2)].into_iter().chain(samples).enumerate() {
        let mut q = NetQueries::default();
        assert_same(&prj, &mut q, "before");
        let mut seed: u64 = 41 + n as u64;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n.max(1)
        };
        let wired: Vec<usize> = (0..prj.pages.len()).filter(|&i| !prj.pages[i].wires.is_empty() && !prj.pages[i].symbols.is_empty()).collect();
        for step in 0..60 {
            let pi = wired[next(wired.len())];
            let mut after = prj.clone();
            let id = after.new_id();
            let wi = next(after.pages[pi].wires.len());
            let kind = next(16);
            match kind {
                0 => after.pages[pi].wires[wi].color = ["BU", ""][next(2)].into(),
                1 => after.pages[pi].wires[wi].cross_section = ["4", ""][next(2)].into(),
                2 => {
                    let tag = after.cables.first().map(|c| c.tag.clone()).unwrap_or_default();
                    let w = &mut after.pages[pi].wires[wi];
                    (w.cable, w.core) = if w.cable.is_empty() { (tag, "1".into()) } else { Default::default() };
                }
                3 | 4 => {
                    // On its wire or beside it.
                    let w = &after.pages[pi].wires[wi];
                    let (line, pos) = (w.id, (w.a + w.b) * 0.5 + p(0.0, [0.0, 0.0, 5.0][next(3)]));
                    let number = format!("P{step}");
                    after.pages[pi].conn_defs.push(ConnDef { id, line, pos, t: 0.5, number, hidden: next(4) == 0, ..Default::default() });
                }
                5 => {
                    let w = &after.pages[pi].wires[wi];
                    let pos = [w.a, w.b][next(2)];
                    after.pages[pi].junctions.push(Junction { id, pos, ..Default::default() });
                }
                6 => {
                    let w = &mut after.pages[pi].wires[wi];
                    w.explicit_junctions = if w.explicit_junctions.is_none() { Some(next(2) == 0) } else { None };
                }
                7 => {
                    let flag = ["page.cable_per_connection", "page.use_drawn_wire_targets", "page.explicit_wire_junctions"][next(3)];
                    let on = after.pages[pi].values.get(flag).is_some_and(|v| v == "true");
                    after.pages[pi].values.insert(flag.into(), if on { "false" } else { "true" }.into());
                }
                8 => after.wire_numbering.per = if after.wire_numbering.per == NumberPer::Wire { NumberPer::Connection } else { NumberPer::Wire },
                _ => {
                    let si = next(after.pages[pi].symbols.len());
                    after = moved_with_wires(&after, pi, si, [p(2.0, 0.0), p(0.0, 2.0), p(-10.0, 0.0), p(0.0, 30.0)][next(4)]);
                }
            }
            if after != prj {
                becomes_same(&mut prj, after, &mut q, &format!("sample {n}, step {step}, kind {kind}, page {pi}"));
            }
        }
        assert_eq!(q.entries(), fresh_entries(&prj), "sample {n}");
    }
}

/// A page whose nets need all pages as drawn, then none again: the database holds what a new one does each time.
#[test]
fn the_pages_as_drawn_are_held_only_while_a_net_needs_them() {
    let mut prj = openecraft_core::sample::demo_project();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let at = schematic(&prj);
    let si = (0..prj.pages[at].symbols.len()).find(|&si| moved_with_wires(&prj, at, si, p(0.0, 2.0)).pages[at].wires != prj.pages[at].wires).expect("a symbol with wires");
    for flag in ["page.use_drawn_wire_targets", "page.cable_per_connection"] {
        for (on, dy) in [("true", 2.0), ("false", -2.0)] {
            let mut after = prj.clone();
            after.pages[at].values.insert(flag.into(), on.into());
            becomes_same(&mut prj, after, &mut q, &format!("{flag} {on}"));
            assert_eq!(q.entries(), fresh_entries(&prj), "{flag} {on}");
            let ran = q.recomputed("conn_project");
            let after = moved_with_wires(&prj, at, si, p(0.0, dy));
            becomes_same(&mut prj, after, &mut q, &format!("{flag} {on}, moved"));
            assert_eq!(q.recomputed("conn_project") - ran, usize::from(on == "true"), "{flag} {on}: the pages as drawn");
        }
    }
}

/// The queries that go over all pages for the netlists.
const WHOLE_NETS: [&str; 3] = ["page_scans", "pin_views", "netlist"];

/// Both netlists of page `at` alone, no two of its potentials and interruption points of one name: what its wires join
/// where they are drawn.
fn alone(prj: &Project, at: usize) -> (Netlist, Netlist) {
    let mut one = prj.clone();
    let mut page = prj.pages[at].clone();
    for s in &mut page.symbols {
        s.label = format!("L{}", s.id);
    }
    one.pages.clear();
    one.pages.push(page);
    (Netlist::build(&one, true), Netlist::build(&one, false))
}

/// A symbol moved with its wires, or one without wires, joins what it joined before: its page is scanned again, no netlist
/// is joined and no page is gone through for the jumpers and the PE rails.
#[test]
fn a_moved_symbol_joins_no_netlist_again() {
    use openecraft_core::strips::walks;
    let mut prj = openecraft_core::sample::scale_project(30);
    link_terminals(&mut prj, "-X1");
    let schematics: Vec<usize> = (0..prj.pages.len()).filter(|&i| prj.pages[i].kind == PageKind::Schematic).collect();
    let last = *schematics.last().unwrap();
    let free = lonely(&mut prj, last);
    let mut held = NetQueries::default();
    assert_same(&prj, &mut held, "before");
    let (mut wired, mut unwired) = (0, 0);
    // The first page has the strip with the jumper, the last ones are copies.
    let with_strip = openecraft_core::strips::terminals(&prj, "-X1")[0].page;
    for at in [with_strip, schematics[schematics.len() - 2], last] {
        let before = alone(&prj, at);
        for si in 0..prj.pages[at].symbols.len() {
            let mut after = moved_with_wires(&prj, at, si, if si % 2 == 0 { p(0.0, 2.0) } else { p(2.0, 0.0) });
            // As every step of the editor ends.
            openecraft_core::conndef::follow(&mut after, &prj, Some(&[prj.pages[at].id]));
            // Moved onto another wire or connection point: another scan of the page.
            if alone(&after, at) != before {
                continue;
            }
            let changes = ChangeSet::of_patch(&openecraft_core::engine::Patch::between(&prj, &after).unwrap());
            let mut q = held.clone();
            let (ran, walked) = (WHOLE_NETS.map(|n| q.recomputed(n)), walks());
            q.sync_changed(&after, Some(&changes));
            assert_eq!(walks(), walked, "symbol {si} on page {at}: the terminals of the strips");
            let (nl, open) = q.netlists(&after);
            assert_eq!(q.scanned(), 2, "symbol {si} on page {at}: its page, for both netlists");
            assert_eq!(WHOLE_NETS.map(|n| q.recomputed(n)), ran, "symbol {si} on page {at}: {WHOLE_NETS:?}");
            assert!(*nl == Netlist::build(&after, true) && *open == Netlist::build(&after, false), "symbol {si} on page {at}");
            if after.pages[at].wires == prj.pages[at].wires { unwired += 1 } else { wired += 1 }
        }
    }
    assert!(wired > 5 && unwired > 0, "{wired} with wires, {unwired} without");
    // Moved to the end of a wire it is joined to it.
    let mut q = held.clone();
    let mut after = prj.clone();
    let (at, end) = (prj.pages[last].symbols[free].pos, prj.pages[last].wires[0].a);
    after.pages[last].symbols[free].pos = at + (end - prj.symbol("intr").unwrap().pin_world(0, at, 0, false));
    let ran = q.recomputed("netlist");
    becomes_same(&mut prj, after, &mut q, "at the end of a wire");
    assert_eq!(q.recomputed("netlist") - ran, 2, "both netlists");
}

/// Another tag of a device changes what a pin view could show and nothing a netlist joins while there is none.
#[test]
fn another_device_tag_joins_no_netlist_while_there_is_no_pin_view() {
    let mut prj = openecraft_core::sample::bench_project(40, 3);
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let at = 21;
    let si = prj.pages[at].symbols.iter().position(|s| s.tag.starts_with("-P")).unwrap();
    let ran = ["page_scan", "pin_views", "netlist"].map(|n| q.recomputed(n));
    for tag in ["-P987", "-P988"] {
        let mut after = prj.clone();
        after.pages[at].symbols[si].set_tag(tag.to_string());
        becomes_same(&mut prj, after, &mut q, tag);
    }
    let now = ["page_scan", "pin_views", "netlist"].map(|n| q.recomputed(n));
    assert_eq!(now, [ran[0] + 4, ran[1], ran[2]], "scans, pin views and netlists");
    assert_eq!(q.entries(), fresh_entries(&prj));
}

/// Pin views join by the tags and designations of devices, which the scans kept for equal ones do not follow: a view that
/// comes, goes, shows another device or loses its wire gives the netlists of the whole build, also after a new tag that
/// no view showed when it was given. A move with the wires joins nothing.
#[test]
fn pin_views_follow_the_tags_and_wires_of_their_devices() {
    use crate::design_crate::device_boxes::{continuing, sym, with_second_page};
    use openecraft_core::device_boxes::{place_point, points_of, show_pins};
    use openecraft_core::model::{DeviceBoxRole, Wire};
    let mut prj = with_second_page();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "no view");
    let source = prj.pages[0].symbols.iter().find(|s| s.pins.first().is_some_and(|d| d == "L")).unwrap().id;
    let retag = |prj: &Project, tag: &str| {
        let mut after = prj.clone();
        after.pages[0].symbols.iter_mut().filter(|s| s.id == source).for_each(|s| s.set_tag(tag.to_string()));
        after
    };
    let after = retag(&prj, "-A7");
    becomes_same(&mut prj, after, &mut q, "another tag before there is a view");
    let after = retag(&prj, "-A1");
    becomes_same(&mut prj, after, &mut q, "the tag back");

    let mut after = prj.clone();
    let v = continuing(&mut after, DeviceBoxRole::View);
    show_pins(&mut after, 1, v, &["L".to_string()]).unwrap();
    let point = points_of(&after, &after.pages[1], v)[0];
    let far = sym(&after, point).pos + p(40.0, -20.0);
    let other = place_point(&mut after, 1, far, 2, "-A9", "1").unwrap();
    becomes_same(&mut prj, after, &mut q, "a view without a wire");
    let open = |q: &NetQueries, prj: &Project| q.netlists(prj).0.unconnected.iter().any(|u| u.1 == source);
    assert!(open(&q, &prj));

    let end = |s: &SymbolInst| prj.symbol(&s.sym).unwrap().pin_world(0, s.pos, s.rot, s.mirror);
    let (a, b) = (end(sym(&prj, point)), end(sym(&prj, other)));
    let mut after = prj.clone();
    let id = after.new_id();
    after.pages[1].wires.push(Wire { id, a, b, ..Default::default() });
    becomes_same(&mut prj, after, &mut q, "a wire at the view");
    assert!(!open(&q, &prj), "wired through the view");

    let at = prj.pages[1].symbols.iter().position(|s| s.id == other).unwrap();
    let ran = q.recomputed("netlist");
    let after = moved_with_wires(&prj, 1, at, p(4.0, 0.0));
    assert_ne!(after.pages[1].wires, prj.pages[1].wires);
    becomes_same(&mut prj, after, &mut q, "moved with its wire");
    assert_eq!(q.recomputed("netlist"), ran, "the netlists of the move");

    let after = retag(&prj, "-A7");
    becomes_same(&mut prj, after, &mut q, "the device shown has another tag");
    assert!(open(&q, &prj));
    let after = retag(&prj, "-A1");
    becomes_same(&mut prj, after, &mut q, "and its own again");
    assert!(!open(&q, &prj));
    let mut after = prj.clone();
    after.pages[1].wires.clear();
    becomes_same(&mut prj, after, &mut q, "the wire deleted");
    assert!(open(&q, &prj));
    // A connection point left free on purpose is not open.
    let mut after = prj.clone();
    after.pages[0].symbols.iter_mut().filter(|s| s.id == source).for_each(|s| s.values.set_unused_pins("L"));
    becomes_same(&mut prj, after, &mut q, "left free on purpose");
    assert!(!open(&q, &prj));
    let mut after = prj.clone();
    after.pages.remove(1);
    becomes_same(&mut prj, after, &mut q, "the page of the view removed");
    assert_eq!(q.entries(), fresh_entries(&prj));
}

/// The terminals a jumper joins are looked for again when a symbol of its strip changed beyond its place or the list of
/// the pages did.
#[test]
fn an_edit_of_a_terminal_reaches_the_jumper_on_it() {
    use openecraft_core::strips::{jumper_groups, terminals, walks};
    let mut prj = openecraft_core::sample::demo_project();
    link_terminals(&mut prj, "-X1");
    assert!(!jumper_groups(&prj).is_empty());
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let t = terminals(&prj, "-X1")[0].clone();
    let step = |prj: &mut Project, q: &mut NetQueries, what: &str, edit: &dyn Fn(&mut Project)| {
        let mut after = prj.clone();
        edit(&mut after);
        let changes = ChangeSet::of_patch(&openecraft_core::engine::Patch::between(prj, &after).unwrap());
        let walked = walks();
        q.sync_changed(&after, Some(&changes));
        let walked = walks() - walked;
        *prj = after;
        let (nl, open) = q.netlists(prj);
        assert!(*nl == Netlist::build(prj, true) && *open == Netlist::build(prj, false), "{what}");
        walked
    };
    assert_eq!(step(&mut prj, &mut q, "moved", &|prj| prj.pages[t.page].symbols[t.sym].pos.x += 3.0), 0);
    assert!(step(&mut prj, &mut q, "another designation", &|prj| prj.pages[t.page].symbols[t.sym].label = "99".into()) > 0);
    assert!(step(&mut prj, &mut q, "on another strip", &|prj| prj.pages[t.page].symbols[t.sym].set_tag("-X77".to_string())) > 0);
    assert!(step(&mut prj, &mut q, "back", &|prj| prj.pages[t.page].symbols[t.sym].set_tag("-X1".to_string())) > 0);
    assert!(step(&mut prj, &mut q, "deleted", &|prj| _ = prj.pages[t.page].symbols.remove(t.sym)) > 0);
    assert!(step(&mut prj, &mut q, "its page removed", &|prj| _ = prj.pages.remove(t.page)) > 0);
}

/// F06.10: a conductor that starts or stops passing through a current transformer gives the connections of a full computation.
#[test]
fn a_conductor_through_a_transformer_reaches_the_connections() {
    let mut k = openecraft_core::testkit::Kit::new();
    let (q, ct, coil) = (k.sym("cb1", 100.0, 60.0, "-Q1", ""), k.sym("ct", 100.0, 100.0, "-T1", ""), k.sym("coil", 100.0, 140.0, "-K1", ""));
    k.wire_at((q, 1), (ct, 0));
    k.wire_at((ct, 1), (coil, 0));
    let mut prj = k.prj;
    let mut queries = NetQueries::default();
    assert_same(&prj, &mut queries, "wired to the transformer");
    for (value, count) in [("true", 1), ("", 2)] {
        prj.pages[0].symbols.iter_mut().find(|s| s.id == ct).unwrap().values.insert(openecraft_core::functions::CONDUCTOR_PASSES.into(), value.into());
        assert_same(&prj, &mut queries, value);
        assert_eq!(legacy(&prj).2.len(), count);
    }
}

/// F06.10, F08.8: a terminal drawn open parts the net as drawn also where the conductor runs on through a current
/// transformer; the calculations go through both.
#[test]
fn an_open_terminal_parts_a_net_with_a_conductor_through_a_transformer() {
    let mut k = openecraft_core::testkit::Kit::new();
    let (q, x) = (k.sym("cb1", 100.0, 60.0, "-Q1", ""), k.sym("term", 100.0, 100.0, "-X1", "1"));
    let (ct, coil) = (k.sym("ct", 100.0, 140.0, "-T1", ""), k.sym("coil", 100.0, 180.0, "-K1", ""));
    k.wire_at((q, 1), (x, 0));
    k.wire_at((x, 1), (ct, 0));
    k.wire_at((ct, 1), (coil, 0));
    let mut prj = k.prj;
    let mut queries = NetQueries::default();
    for opened in [false, true] {
        for s in &mut prj.pages[0].symbols {
            s.opened = opened && s.id == x;
            if s.id == ct {
                s.values.insert(openecraft_core::functions::CONDUCTOR_PASSES.into(), "true".into());
            }
        }
        assert_same(&prj, &mut queries, "opened or closed");
        let nl = Netlist::build(&prj, true);
        let drawn = openecraft_core::netlist::as_drawn(&prj, &nl);
        let joined = |nl: &Netlist, a: (u64, usize), b: (u64, usize)| nl.pin_net[&a] == nl.pin_net[&b];
        assert!(joined(&nl, (q, 1), (coil, 0)), "the calculations reckon with it closed");
        assert_eq!(joined(&drawn, (q, 1), (coil, 0)), !opened);
        assert!(joined(&drawn, (x, 1), (coil, 0)), "through the transformer");
        // From terminal to coil in one piece, whether the terminal is open or not.
        let all = legacy(&prj).2;
        assert_eq!(all.iter().map(|c| c.feedthroughs.as_slice()).collect::<Vec<_>>(), [&[][..], &["-T1".to_string()][..]]);
    }
}

/// F06.13: the wiring order of a net set and taken off gives the connections of a full computation each time.
#[test]
fn a_wiring_order_reaches_the_connections_of_its_net() {
    let mut prj = openecraft_core::sample::demo_project();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let open = Netlist::build(&prj, false);
    let net = open.nets.iter().find(|n| !n.fluid && !n.wires.is_empty() && openecraft_core::netlist::order::joined(&prj, n).len() > 2).unwrap();
    let (page, wire) = net.wires[0];
    let mut order: Vec<_> = openecraft_core::netlist::order::joined(&prj, net).iter().map(|p| openecraft_core::model::connection::PinKey(prj.pages[p.page].symbols[p.sym].id, p.pin)).collect();
    order.reverse();
    let hub = order[0].0;
    openecraft_core::conndef::set_order(&mut prj, &open, page, wire, order, true, false).unwrap();
    assert_same(&prj, &mut q, "ordered");
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let all = openecraft_core::netlist::connections(&prj, &nl, &open);
    let own = all.iter().filter(|c| c.wires.contains(&(page, wire)));
    assert!(own.clone().count() > 1 && own.clone().all(|c| [c.a, c.b].iter().any(|p| prj.pages[p.page].symbols[p.sym].id == hub)), "all from the first");
    openecraft_core::conndef::set_order(&mut prj, &open, page, wire, Vec::new(), false, false).unwrap();
    assert_same(&prj, &mut q, "as drawn");
}

/// D-H8: a release keeps the order of a net nobody set one for: a device moved to another enclosure does not rewire it while
/// its pages are released, by a full computation and by the queries; a changed page follows the layout again.
#[test]
fn a_release_keeps_the_wiring_order_of_its_nets() {
    let coils = [("-K1", 60.0), ("-K2", 80.0), ("-K3", 100.0)];
    let mut k = openecraft_core::testkit::Kit::new();
    let ids = coils.map(|(tag, x)| k.sym("coil", x, 80.0, tag, ""));
    k.wire_at((ids[0], 0), (ids[1], 0));
    k.wire_at((ids[1], 0), (ids[2], 0));
    let mut prj = k.prj;
    let item = |i: usize| openecraft_core::panel::PanelItem { id: 900 + i as u64, kind: openecraft_core::panel::ItemKind::Device, tag: coils[i].0.into(), x: 100.0 * (i + 1) as f32, y: 200.0, w: 40.0, h: 40.0, d: 40.0, ..Default::default() };
    let enclosure = |name: &str, items| openecraft_core::panel::Enclosure { name: name.into(), items, ..Default::default() };
    prj.layout.enclosures = vec![enclosure("+C1", vec![item(0), item(1), item(2)]), enclosure("+C2", Vec::new())].into();
    let pairs = |prj: &Project| {
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        let tag = |p: openecraft_core::netlist::PinRef| prj.pages[p.page].symbols[p.sym].tag.clone();
        openecraft_core::netlist::connections(prj, &nl, &open).iter().map(|c| format!("{}{}", tag(c.a), tag(c.b))).collect::<Vec<_>>()
    };
    let move_first = |prj: &mut Project| {
        let first = prj.layout.enclosures[0].items.remove(0);
        prj.layout.enclosures[1].items.push(first);
    };
    let before = pairs(&prj);
    let mut moved = prj.clone();
    move_first(&mut moved);
    assert_ne!(pairs(&moved), before, "the enclosures order an open net");

    let page = prj.pages[0].clone();
    openecraft_core::revision::create(&mut prj, "A", "2026-12-28", "Kim", "", true);
    assert_eq!((prj.revisions[0].wiring.len(), &prj.pages[0].conn_defs), (1, &page.conn_defs), "kept with the release, not on the page");
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "released");
    move_first(&mut prj);
    assert_eq!(pairs(&prj), before);
    assert_same(&prj, &mut q, "released and moved");
    let open = Netlist::build(&prj, false);
    assert!(openecraft_core::conndef::changed_released(&prj, &open).is_empty());

    // A connection point that is gone is named; the rest keeps its order.
    let mut lost = prj.clone();
    lost.pages[0].symbols.retain(|s| s.tag != "-K2");
    let open = Netlist::build(&lost, false);
    assert_eq!(openecraft_core::conndef::changed_released(&lost, &open).len(), 1);
    assert_eq!(pairs(&lost), ["-K1-K3"]);

    let id = prj.pages[0].id;
    openecraft_core::revision::start_next(&mut prj, &[id], "2026-12-28", "Kim").unwrap();
    assert_eq!(pairs(&prj), pairs(&moved), "the page is changed: as the layout says");
    assert_same(&prj, &mut q, "next revision");
    // The next release keeps the order of now, not the one before.
    openecraft_core::revision::create(&mut prj, "C", "2026-12-28", "Kim", "", true);
    assert_eq!(pairs(&prj), pairs(&moved));
}

/// Which nets have a number for each wire follows the device of a group by wire, its project and the group itself.
#[test]
fn the_connections_follow_what_a_group_by_wire_takes() {
    use openecraft_core::model::designation_schemes::{Extent, GroupBy, GroupDevice, NumberGroup};
    let mut prj = openecraft_core::sample::demo_project();
    prj.set_id("one".into());
    prj.sync_device_ids();
    let mut q = NetQueries::default();
    assert_same(&prj, &mut q, "before");
    let device = Some(GroupDevice::of(&prj, "-Q1").unwrap());
    type Edit = Box<dyn Fn(&mut Project)>;
    let edits: [(&str, Edit); 5] = [
        ("a group", Box::new(move |prj| prj.wire_numbering.groups = vec![NumberGroup { by: GroupBy::Device, device: device.clone(), extent: Extent::Wire, prefix: "G".into(), ..Default::default() }])),
        ("numbered", Box::new(|prj| {
            let (open, bridged) = (Netlist::build(prj, false), Netlist::build(prj, true));
            openecraft_core::wirenum::renumber(prj, &open, &bridged, true);
        })),
        ("renamed", Box::new(|prj| openecraft_core::ops::rename_device(prj, "-Q1", "-Q9"))),
        ("everything", Box::new(|prj| prj.wire_numbering.groups[0].by = GroupBy::General)),
        ("no group", Box::new(|prj| prj.wire_numbering.groups.clear())),
    ];
    for (what, edit) in edits {
        let mut after = prj.clone();
        edit(&mut after);
        becomes_same(&mut prj, after, &mut q, what);
        assert_eq!(q.entries(), fresh_entries(&prj), "{what}");
    }
}
