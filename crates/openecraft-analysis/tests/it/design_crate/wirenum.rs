use openecraft_core::wirenum::*;
// uses of the module
use openecraft_core::model::*;
use openecraft_core::model::designation_schemes::{Extent, GroupBy, GroupDevice, NumberGroup, SubCounter, SubScope};
use openecraft_core::model::plc_hw::PointGroup;
use openecraft_core::netlist::{Net, Netlist};
use std::collections::{HashMap, HashSet};
use openecraft_core::sample::demo_project;
use openecraft_core::symbols::{Func};

fn nets(prj: &Project) -> (Netlist, Netlist) {
    (Netlist::build(prj, false), Netlist::build(prj, true))
}

fn numbered(open: &Netlist) -> Vec<&Net> {
    open.nets.iter().filter(|n| !n.wires.is_empty() && !n.pins.is_empty()).collect()
}

/// Number of the connection at a pin of the first symbol matching `pred`.
fn number_at(prj: &Project, pred: impl Fn(&SymbolInst) -> bool, pin: usize) -> String {
    let open = Netlist::build(prj, false);
    let s = prj.pages.iter().flat_map(|p| p.symbols.iter()).find(|s| pred(s)).expect("symbol");
    number_of(prj, &open.nets[open.pin_net[&(s.id, pin)]])
}

fn is_terminal(s: &SymbolInst, label: &str) -> bool {
    openecraft_core::symbols::builtin(&s.sym).map(|d| d.func) == Some(Func::Terminal) && s.label == label
}

#[test]
fn sequential_numbers_are_unique_per_connection() {
    let mut prj = demo_project();
    let (open, bridged) = nets(&prj);
    let n = renumber(&mut prj, &open, &bridged, false);
    assert_eq!(n, numbered(&open).len());
    let mut seen = HashSet::new();
    let points = openecraft_core::model::connection::Index::all(&prj);
    for net in numbered(&open) {
        let numbers = numbers_in(&prj, &points, net);
        assert_eq!(numbers.len(), 1, "one number for all wires of a connection");
        assert!(seen.insert(numbers[0].clone()), "{} used twice", numbers[0]);
    }
    assert!(seen.contains("1"));
    // Both sides of a terminal are separate connections.
    let top = number_at(&prj, |s| is_terminal(s, "1"), 0);
    let bottom = number_at(&prj, |s| is_terminal(s, "1"), 1);
    assert!(!top.is_empty() && top != bottom);
}

#[test]
fn page_column_and_potential_schemes() {
    let mut prj = demo_project();
    let (open, bridged) = nets(&prj);
    prj.wire_numbering.scheme = NumberScheme::PageColumn;
    renumber(&mut prj, &open, &bridged, false);
    let first = number_at(&prj, |s| s.tag == "-Q1", 0);
    assert!(first.starts_with("2.") && first.ends_with(".1"), "{first}");

    prj.wire_numbering = WireNumbering { scheme: NumberScheme::Potential, prefix: "W".into(), start: 100, ..Default::default() };
    renumber(&mut prj, &open, &bridged, false);
    // -Q1 is fed from the L1 rail; the motor side of the terminal is not a named potential.
    assert_eq!(number_at(&prj, |s| s.tag == "-Q1", 0), "L1");
    assert!(number_at(&prj, |s| is_terminal(s, "1"), 1).starts_with('W'));
}

#[test]
fn manual_numbers_are_kept_unless_overwritten() {
    let mut prj = demo_project();
    let (open, bridged) = nets(&prj);
    let target = &open.nets[open.pin_net[&(prj.pages[1].symbols.iter().find(|s| s.tag == "-M1").unwrap().id, 0)]];
    set(&mut prj, target, "MOTOR-U", true);
    renumber(&mut prj, &open, &bridged, false);
    assert_eq!(number_of(&prj, target), "MOTOR-U");
    let points = |prj: &Project| prj.pages.iter().flat_map(|p| &p.conn_defs).cloned().collect::<Vec<_>>();
    let automatic = points(&prj).iter().filter(|c| !c.number.is_empty() && !c.fixes_number()).count();
    assert!(points(&prj).iter().all(|c| c.hidden), "numbers on points placed for them");
    assert_eq!(clear(&mut prj, false), automatic);
    assert_eq!(number_of(&prj, target), "MOTOR-U");
    renumber(&mut prj, &open, &bridged, true);
    assert_ne!(number_of(&prj, target), "MOTOR-U");
    assert!(clear(&mut prj, true) > 0);
    assert!(points(&prj).is_empty(), "they go with their numbers");
}

/// Regression (plan 2.20 PR 4): a number set by hand that an older file kept on every wire of a
/// connection is kept on one point after numbering; on a released page nothing changes.
#[test]
fn a_fixed_number_of_an_older_file_collapses_onto_one_point() {
    let mut prj = demo_project();
    let (open, bridged) = nets(&prj);
    let net = units(&prj, &open).into_iter().find(|n| n.wires.len() > 1 && !n.pins.is_empty() && n.wires.iter().all(|w| w.0 == n.wires[0].0)).expect("a connection of several wires").into_owned();
    let pi = net.wires[0].0;
    // As an older file: no points of its own, a number on every wire.
    prj.pages[pi].conn_defs.retain(|c| !net.wires.iter().any(|w| w.1 == c.line));
    for &(_, line) in &net.wires {
        let (id, w) = (prj.new_id(), prj.pages[pi].wires.iter().find(|w| w.id == line).unwrap().clone());
        prj.pages[pi].conn_defs.push(ConnDef { id, pos: w.point_at(0.5), line, t: 0.5, hidden: true, fixed: true, number: "X9".into(), ..Default::default() });
    }
    let on_net = |prj: &Project| prj.pages[pi].conn_defs.iter().filter(|c| net.wires.iter().any(|w| w.1 == c.line)).map(|c| (c.number.clone(), c.fixed)).collect::<Vec<_>>();
    prj.pages[pi].locked = true;
    renumber(&mut prj, &open, &bridged, false);
    assert_eq!(on_net(&prj).len(), net.wires.len(), "a released page keeps them");
    prj.pages[pi].locked = false;
    renumber(&mut prj, &open, &bridged, false);
    assert_eq!(on_net(&prj), [("X9".to_string(), true)]);
    assert_eq!(number_of(&prj, &net), "X9");
}

#[test]
fn numbers_are_labelled_on_the_longest_wire() {
    let prj = demo_project();
    let open = Netlist::build(&prj, false);
    let net = numbered(&open).into_iter().find(|n| n.wires.len() > 1).unwrap();
    let pi = net.wires[0].0;
    let w = label_wire(&prj.pages[pi], pi, net).unwrap();
    let len = |w: &Wire| (w.b - w.a).len();
    assert!(net.wires.iter().filter(|x| x.0 == pi).all(|(_, id)| len(prj.pages[pi].wires.iter().find(|x| x.id == *id).unwrap()) <= len(w)));
}

#[test]
fn format_digits_step_and_skipped_kinds() {
    use openecraft_core::model::potentials::PotentialKind;
    use openecraft_core::model::designation_schemes::ConnectionFilter;
    let mut prj = demo_project();
    let (open, bridged) = nets(&prj);
    prj.wire_numbering = WireNumbering { scheme: NumberScheme::Format, format: "{page}-{n}".into(), digits: 3, step: 10, start: 10, ..Default::default() };
    renumber(&mut prj, &open, &bridged, false);
    let page2: Vec<String> = numbered(&open).iter().map(|n| number_of(&prj, n)).filter(|n| n.starts_with("2-")).collect();
    assert!(page2.contains(&"2-010".to_string()) && page2.contains(&"2-020".to_string()), "{page2:?}");
    assert!(page2.iter().all(|n| n.len() == 5), "{page2:?}");

    // Without {n} the connections with the same text share the number.
    prj.wire_numbering.format = "{potential}".into();
    prj.wire_numbering.prefix = "P".into();
    renumber(&mut prj, &open, &bridged, false);
    assert_eq!(number_at(&prj, |s| s.tag == "-Q1", 0), "PL1");

    // Connections of PE potentials get no number.
    prj.potentials.push(openecraft_core::model::potentials::PotentialDef { name: "PE".into(), kind: PotentialKind::Pe, ..Default::default() });
    prj.wire_numbering = WireNumbering { filter: ConnectionFilter { skip_kinds: vec![PotentialKind::Pe], ..Default::default() }, ..Default::default() };
    renumber(&mut prj, &open, &bridged, false);
    let mut pe = 0;
    for net in numbered(&open) {
        if potential_of(&prj, net, &bridged).is_some_and(|p| p.named && p.name == "PE") {
            pe += 1;
            assert_eq!(number_of(&prj, net), "", "PE connection numbered");
        }
    }
    assert!(pe > 0, "the demo project has PE connections");
    assert_eq!(kind_code(PotentialKind::Pe), "PE");
}

/// -K1:A1 looped over -K2:A1 to -K3:A1, with -K4:A1 on a T-junction of the first
/// wire.
pub(crate) fn looped() -> Project {
    use openecraft_core::geom::p;
    let mut prj = Project::default();
    let page = &mut prj.pages[0];
    for (id, x, tag) in [(1, 100.0, "-K1"), (2, 200.0, "-K2"), (3, 300.0, "-K3"), (4, 150.0, "-K4")] {
        let def = openecraft_core::symbols::builtin("coil").unwrap();
        let pins = def.pins.iter().map(|x| x.label.to_string()).collect();
        page.symbols.push(SymbolInst { id, sym: "coil".into(), pos: p(x, 100.0), tag: tag.into(), pins, ..Default::default() });
    }
    for (id, a, b) in [(20, (100.0, 96.0), (100.0, 80.0)), (21, (100.0, 80.0), (200.0, 80.0)), (22, (200.0, 80.0), (200.0, 96.0)), (23, (200.0, 96.0), (300.0, 96.0)), (24, (150.0, 80.0), (150.0, 96.0))] {
        page.wires.push(Wire { id, a: p(a.0, a.1), b: p(b.0, b.1), ..Default::default() });
    }
    prj
}

fn wire_number(prj: &Project, id: u64) -> String {
    wire_numbers(prj, &Netlist::build(prj, false), None).get(&id).cloned().unwrap_or_default()
}

#[test]
fn numbered_per_wire_a_looped_connection_gets_a_number_per_wire() {
    let mut prj = looped();
    let (open, bridged) = nets(&prj);
    assert_eq!(numbered(&open).len(), 1);
    assert_eq!(renumber(&mut prj, &open, &bridged, false), 1);
    assert!((20..=24).all(|id| wire_number(&prj, id) == "1"));

    prj.wire_numbering.per = NumberPer::Wire;
    let parts = split(&prj, &open.nets[0]);
    assert_eq!(parts.len(), 2, "split at -K2, not at the corners or the T-junction");
    let tags = |n: &Net| {
        let mut v: Vec<String> = n.pins.iter().map(|p| prj.pages[0].symbols[p.sym].tag.clone()).collect();
        v.sort();
        v
    };
    assert_eq!(tags(&parts[0]), ["-K1", "-K2", "-K4"]);
    assert_eq!(tags(&parts[1]), ["-K2", "-K3"]);
    assert_eq!(units(&prj, &open).iter().filter(|u| !u.wires.is_empty()).count(), 2);
    assert_eq!(unit_of_wire(&prj, &open, 23).unwrap().wires, vec![(0, 23)]);

    assert_eq!(renumber(&mut prj, &open, &bridged, false), 2);
    assert!([20, 21, 22, 24].iter().all(|&id| wire_number(&prj, id) == "1"));
    assert_eq!(wire_number(&prj, 23), "2");
    // The wire list takes the number of the wire between its connection points.
    for c in openecraft_core::netlist::connections(&prj, &bridged, &open) {
        let ends = (prj.pages[0].symbols[c.a.sym].tag.as_str(), prj.pages[0].symbols[c.b.sym].tag.as_str());
        assert_eq!(c.number, if ends == ("-K2", "-K3") { "2" } else { "1" }, "{ends:?}");
    }
}

#[test]
fn numbered_per_wire_a_wire_over_an_interruption_point_keeps_one_number() {
    use openecraft_core::geom::p;
    let mut prj = looped();
    prj.wire_numbering.per = NumberPer::Wire;
    let mut second = prj.pages[0].clone();
    second.id = 2;
    second.name = "2".into();
    prj.pages.push(second);
    // -K3 is reached over interruption points: the end of the wire from -K2 on page 1
    // and the start of the wire to -K3 on page 2.
    for (page, sym, x) in [(0, 30, 250.0), (1, 31, 250.0)] {
        let def = openecraft_core::symbols::builtin("intr").unwrap();
        let pins = def.pins.iter().map(|x| x.label.to_string()).collect();
        let at = p(x, 96.0) - def.pins[0].pos;
        prj.pages[page].symbols.push(SymbolInst { id: sym, sym: "intr".into(), pos: at, label: "X".into(), pins, ..Default::default() });
    }
    prj.pages[0].wires.iter_mut().find(|w| w.id == 23).unwrap().b = p(250.0, 96.0);
    prj.pages[0].symbols.retain(|s| s.tag != "-K3");
    let page2 = &mut prj.pages[1];
    page2.symbols.retain(|s| s.tag == "-K3" || s.id == 31);
    page2.symbols.iter_mut().find(|s| s.tag == "-K3").unwrap().id = 33;
    page2.wires = vec![Wire { id: 40, a: p(250.0, 96.0), b: p(300.0, 96.0), ..Default::default() }];
    let (open, bridged) = nets(&prj);
    let net = open.net_of_wire(40).unwrap();
    assert_eq!(open.net_of_wire(23).map(|n| n.wires.len()), Some(net.wires.len()));
    let parts = Parts::of(&prj, &open).units_of(&prj, net);
    assert_eq!(parts.len(), 2, "{parts:?}");
    renumber(&mut prj, &open, &bridged, false);
    assert_eq!(wire_number(&prj, 23), wire_number(&prj, 40));
    assert_ne!(wire_number(&prj, 23), wire_number(&prj, 20));
}

#[test]
fn wire_numbers_by_column_follow_the_column_numbering_of_the_frame() {
    use openecraft_core::frame::{self, ColumnNumbering};
    let mut prj = demo_project();
    // A schematic page in front whose columns the later pages count on from.
    let id = prj.new_id();
    prj.pages.insert(0, Page::new(id, "0", "", PageKind::Schematic));
    let (open, bridged) = nets(&prj);
    let page = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-Q1")).unwrap();
    let numbers = |prj: &mut Project, scheme: NumberScheme, format: &str| {
        prj.wire_numbering = WireNumbering { scheme, format: format.into(), ..Default::default() };
        renumber(prj, &open, &bridged, false);
        number_at(prj, |s| s.tag == "-Q1", 0)
    };
    let per_page = numbers(&mut prj, NumberScheme::PageColumn, "");
    let column: usize = per_page.split('.').nth(1).unwrap().parse().unwrap();
    let mut continued = frame::project_default(&prj);
    continued.name = "Paths".into();
    continued.column_numbering = ColumnNumbering::Project;
    frame::set(&mut prj, continued).unwrap();
    prj.forms.default_frame = "Paths".into();
    let offset = frame::column_offset(&prj, page, ColumnNumbering::Project);
    assert!(offset > 0, "earlier pages have columns");
    let name = prj.pages[page].name.clone();
    assert_eq!(numbers(&mut prj, NumberScheme::PageColumn, ""), format!("{name}.{}.1", column + offset));
    assert_eq!(numbers(&mut prj, NumberScheme::Format, "{page}.{column}"), format!("{name}.{}", column + offset));
}

#[test]
fn per_wire_split_skips_pins_of_symbols_removed_since_the_netlist_was_built() {
    let mut prj = Project::new_default();
    let mut page = Page::default();
    page.kind = PageKind::Schematic;
    prj.pages.push(page);
    let mut add = |key: &str, x: f32, y: f32, tag: &str| {
        let def = prj.symbol(key).unwrap();
        let id = prj.new_id();
        prj.pages[0].symbols.push(SymbolInst {
            id, sym: key.into(), pos: openecraft_core::geom::p(x, y), tag: tag.into(),
            pins: def.pins.iter().map(|pin| pin.label.to_string()).collect(),
            ..Default::default()
        });
        id
    };
    let first = add("pot_pe", 40.0, 40.0, "");
    add("cb3", 80.0, 80.0, "-Q1");
    add("pot_pe", 80.0, 40.0, "");
    let pin4 = prj.symbol("cb3").unwrap().pin_world(4, openecraft_core::geom::p(80.0, 80.0), 0, false);
    let wid = prj.new_id();
    prj.pages[0].wires.push(Wire {
        id: wid, a: pin4, b: openecraft_core::geom::p(pin4.x, pin4.y + 20.0), ..Default::default()
    });
    prj.wire_numbering.per = NumberPer::Wire;
    let open = Netlist::build(&prj, false);

    prj.pages[0].symbols.retain(|s| s.id != first);
    let parts = units(&prj, &open);
    assert!(parts.iter().any(|n| n.wires.contains(&(0, wid))));
}

#[test]
fn feed_through_terminals_pass_the_number_on() {
    // #998: a strip with `same_number` gives the wires on both sides of each terminal one number.
    let mut prj = demo_project();
    let strip = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| is_terminal(s, "1")).unwrap().tag.clone();
    let terminal = |s: &SymbolInst| s.tag == strip && is_terminal(s, "1");
    let (open, bridged) = nets(&prj);
    let total = renumber(&mut prj, &open, &bridged, false);
    assert_ne!(number_at(&prj, terminal, 0), number_at(&prj, terminal, 1));
    let warned = |prj: &Project| {
        openecraft_analysis::checks::check_wires(prj, &bridged, &open, &[]).iter().filter(|i| i.message().contains("through the terminals of")).count()
    };
    assert_eq!(warned(&prj), 0);

    prj.strips.entry(strip.clone()).or_default().same_number = true;
    assert!(warned(&prj) > 0, "the sides still carry their own numbers");
    assert_eq!(renumber(&mut prj, &open, &bridged, false), total, "still one number per connection");
    let top = number_at(&prj, terminal, 0);
    assert!(!top.is_empty() && top == number_at(&prj, terminal, 1));
    assert_eq!(warned(&prj), 0);
    // Shared only through the terminals of the strip.
    let mut by_number: HashMap<String, usize> = HashMap::new();
    for net in numbered(&open) {
        *by_number.entry(number_of(&prj, net)).or_default() += 1;
    }
    assert_eq!(by_number[&top], 2);
    let joined: usize = through(&prj, &units(&prj, &open)).iter().map(|t| t.units.len()).sum();
    assert_eq!(by_number.values().filter(|&&n| n > 1).sum::<usize>(), joined);

    // A number set by hand on one side is taken by the other.
    let bottom = open.pin_net[&(prj.pages.iter().flat_map(|p| &p.symbols).find(|s| terminal(s)).unwrap().id, 1)];
    set(&mut prj, &open.nets[bottom], "X9", true);
    renumber(&mut prj, &open, &bridged, false);
    assert_eq!((number_at(&prj, terminal, 0).as_str(), number_at(&prj, terminal, 1).as_str()), ("X9", "X9"));

    // Per wire too, and off again: the sides apart.
    prj.wire_numbering.per = NumberPer::Wire;
    renumber(&mut prj, &open, &bridged, true);
    assert_eq!(wire_number(&prj, open.nets[bottom].wires[0].1), number_at(&prj, terminal, 0));
    prj.strips.get_mut(&strip).unwrap().same_number = false;
    prj.wire_numbering.per = NumberPer::Connection;
    renumber(&mut prj, &open, &bridged, true);
    assert_ne!(number_at(&prj, terminal, 0), number_at(&prj, terminal, 1));
}

#[test]
fn the_wires_of_a_net_are_found_in_any_order() {
    let prj = openecraft_core::sample::demo_project();
    let mut net = openecraft_core::netlist::Net { wires: prj.pages.iter().enumerate().flat_map(|(i, pg)| pg.wires.iter().map(move |w| (i, w.id))).collect(), ..Default::default() };
    let mut ids: Vec<u64> = net.wires.iter().map(|w| w.1).collect();
    ids.sort_unstable();
    // A wire deleted since the netlist was built is left out.
    net.wires.insert(1, (0, u64::MAX));
    for _ in 0..2 {
        assert_eq!(openecraft_core::wirenum::wires_of(&prj, &net).iter().map(|w| w.id).collect::<Vec<_>>(), ids);
        net.wires.reverse();
    }
}

#[test]
#[allow(deprecated)]
fn a_number_comes_from_a_point_on_the_wire_else_from_the_wire_of_the_lowest_id() {
    let p = openecraft_core::geom::p;
    let mut prj = Project::default();
    for (id, number) in [(8, "W8"), (7, "W7"), (9, "W9")] {
        prj.pages[0].wires.push(Wire { id, a: p(10., 10. * id as f32), b: p(50., 10. * id as f32), number: number.into(), ..Default::default() });
    }
    let net = Net { wires: vec![(0, 8), (0, 7), (0, 9)], ..Default::default() };
    assert_eq!(number_of(&prj, &net), "W7");
    // A point that names a wire it does not lie on gives nothing.
    prj.pages[0].conn_defs.push(ConnDef { id: 20, pos: p(30., 200.), line: 8, t: 0.5, number: "P".into(), ..Default::default() });
    assert_eq!(number_of(&prj, &net), "W7");
    prj.pages[0].conn_defs[0].pos = p(30., 80.);
    assert_eq!(number_of(&prj, &net), "P");
}

#[test]
fn the_wire_numbers_of_a_page_are_those_of_the_project_while_the_netlist_stays() {
    let mut prj = openecraft_core::sample::demo_project();
    let open = Netlist::build(&prj, false);
    let check = |prj: &Project, what: &str| {
        let all = wire_numbers(prj, &open, None);
        for i in 0..prj.pages.len() {
            let of_page: HashMap<u64, String> = prj.pages[i].wires.iter().filter_map(|w| all.get_key_value(&w.id)).map(|(id, n)| (*id, n.clone())).collect();
            assert_eq!(wire_numbers(prj, &open, Some(i)), of_page, "{what}: page {i}");
        }
        for (i, _) in prj.pages.iter().enumerate() {
            let on: Vec<&Net> = open.nets.iter().filter(|n| n.wires.iter().any(|w| w.0 == i)).collect();
            assert!(open.nets_on(i).eq(on), "the nets of page {i} in their order");
        }
    };
    check(&prj, "as built");
    let net = open.nets.iter().find(|n| n.wires.windows(2).any(|w| w[0].0 != w[1].0)).expect("a net on several pages");
    let pages: HashSet<usize> = net.wires.iter().map(|w| w.0).collect();
    for &(page, line) in &net.wires {
        let pos = prj.pages[page].wires.iter().find(|w| w.id == line).unwrap().point_at(0.5);
        let id = prj.new_id();
        prj.pages[page].conn_defs.push(ConnDef { id, pos, line, t: 0.5, number: format!("N{id}"), ..Default::default() });
        check(&prj, "a point on a wire");
        assert!(wire_numbers(&prj, &open, Some(page)).contains_key(&line));
    }
    for &page in &pages {
        prj.pages[page].conn_defs.clear();
    }
    check(&prj, "no points");
    #[allow(deprecated)]
    let number = |prj: &mut Project, (page, id): (usize, u64)| prj.pages[page].wires.iter_mut().find(|w| w.id == id).unwrap().number = "W1".into();
    number(&mut prj, *net.wires.last().unwrap());
    check(&prj, "a number on a wire");
    assert_eq!(wire_numbers(&prj, &open, Some(net.wires[0].0))[&net.wires[0].1], "W1");
}

#[test]
fn a_net_whose_wires_come_back_to_a_page_is_on_it_once() {
    let mut open = Netlist::default();
    open.nets.push(Net { wires: vec![(0, 1), (1, 2), (0, 3)], ..Default::default() });
    assert_eq!([0, 1, 2].map(|page| open.nets_on(page).count()), [1, 1, 0]);
}

/// F06.7: the next number no connection has, drawn or planned.
#[test]
fn the_next_free_number_counts_on_from_the_last_digits() {
    use openecraft_core::geom::p;
    let mut prj = Project::default();
    for (i, number) in ["W01", "W02", "W04", "A9"].into_iter().enumerate() {
        let y = 40.0 + 10.0 * i as f32;
        let line = i as u64 + 1;
        prj.pages[0].wires.push(Wire { id: line, a: p(20.0, y), b: p(100.0, y), ..Default::default() });
        prj.pages[0].conn_defs.push(ConnDef { id: line + 10, pos: p(60.0, y), line, t: 0.5, number: number.into(), ..Default::default() });
    }
    prj.pages[0].conn_defs.push(ConnDef { id: 20, from: Some(connection::PinKey(1, 0)), to: Some(connection::PinKey(2, 0)), number: "W05".into(), ..Default::default() });
    let open = Netlist::build(&prj, false);
    let next = |prj: &Project, after: &str| next_free(prj, &open, after);
    assert_eq!(next(&prj, "W01"), "W03", "as wide as the number");
    assert_eq!(next(&prj, "W03"), "W06", "past a planned connection");
    assert_eq!(next(&prj, "A9"), "A10");
    assert_eq!(next(&prj, "PE"), "PE1", "no digits to count on");
    assert_eq!(next(&prj, ""), "1");
    prj.wire_numbering = WireNumbering { prefix: "W".into(), digits: 2, start: 1, ..Default::default() };
    assert_eq!(next(&prj, ""), "W03");
}

/// The connections by whether the filter keeps them: every kept one is numbered, every other one is not.
fn numbered_by(prj: &Project, filter: openecraft_core::model::designation_schemes::ConnectionFilter) -> (usize, usize) {
    let mut prj = prj.clone();
    let (open, bridged) = nets(&prj);
    clear(&mut prj, true);
    prj.wire_numbering = WireNumbering { filter: filter.clone(), ..Default::default() };
    renumber(&mut prj, &open, &bridged, true);
    let chosen = Chosen::new(&prj, &filter, &bridged);
    let (mut kept, mut left) = (0, 0);
    for net in numbered(&open) {
        assert_eq!(chosen.keeps(net), !number_of(&prj, net).is_empty());
        if chosen.keeps(net) { kept += 1 } else { left += 1 }
    }
    (kept, left)
}

#[test]
fn the_wires_are_numbered_by_trade_function_definition_and_conductor() {
    use openecraft_core::model::designation_schemes::{ConductorType, ConnectionFilter, Trade};
    let prj = demo_project();
    let total = numbered(&nets(&prj).0).len();
    assert_eq!(numbered_by(&prj, ConnectionFilter::default()), (total, 0), "without a filter every connection as before");
    assert_eq!(numbered_by(&prj, ConnectionFilter { trades: vec![Trade::Electrical], ..Default::default() }), (total, 0));
    assert_eq!(numbered_by(&prj, ConnectionFilter { trades: vec![Trade::Fluid], ..Default::default() }), (0, total));
    // Every connection is carried by one of the three.
    let by = ConductorType::ALL.map(|c| numbered_by(&prj, ConnectionFilter { conductors: vec![c], ..Default::default() }).0);
    assert!(by.iter().all(|n| *n > 0), "the demo has wires, a motor cable and a door harness: {by:?}");
    assert_eq!(by.iter().sum::<usize>(), total);
    let coils = looped();
    let coil = openecraft_core::functions::of_symbol(&coils, &coils.pages[0].symbols[0]).unwrap().key.clone();
    assert_eq!(numbered_by(&coils, ConnectionFilter { functions: vec![coil], ..Default::default() }), (1, 0));
    assert_eq!(numbered_by(&coils, ConnectionFilter { functions: vec!["fn.gone".into()], ..Default::default() }), (0, 1));
}

#[test]
fn a_number_is_not_carried_over_to_connections_the_filter_leaves_out() {
    use openecraft_core::model::designation_schemes::{ConnectionFilter, Trade};
    let mut prj = demo_project();
    let (open, bridged) = nets(&prj);
    let from = numbered(&open).iter().map(|net| number_of(&prj, net)).find(|n| !n.is_empty()).unwrap();
    assert!(!carried(&prj, &open, &bridged, &from, "X1", None).0.is_empty());
    prj.wire_numbering.filter = ConnectionFilter { trades: vec![Trade::Fluid], ..Default::default() };
    assert!(carried(&prj, &open, &bridged, &from, "X1", None).0.is_empty());
}

/// A wire with a number of its own by a group is judged with its whole connection, as a run does it.
#[test]
fn a_number_is_carried_over_to_a_wire_numbered_by_a_group() {
    use openecraft_core::model::designation_schemes::{ConductorType, ConnectionFilter};
    let mut prj = looped();
    prj.pages[0].wires.iter_mut().find(|w| w.id == 20).unwrap().cable = "-W1".into();
    prj.wire_numbering.filter = ConnectionFilter { conductors: vec![ConductorType::Cable], ..Default::default() };
    let wires = NumberGroup { extent: Extent::Wire, ..Default::default() };
    let [first, second] = grouped(&mut prj, vec![wires], [20, 23]);
    assert!(!second.is_empty() && first != second);
    let (open, bridged) = nets(&prj);
    let changes = carried(&prj, &open, &bridged, &second, "X1", None).0;
    assert_eq!(changes.iter().map(|c| c.wires.clone()).collect::<Vec<_>>(), [vec![(0, 23)]]);
}

#[test]
fn hidden_numbers_stay_on_the_connections_and_off_the_pages() {
    let mut prj = demo_project();
    let (open, _) = nets(&prj);
    assert!((0..prj.pages.len()).any(|p| !numbers_drawn(&prj, &open, p).is_empty()));
    let before = wire_numbers(&prj, &open, None);
    prj.wire_numbering.hidden = true;
    assert!((0..prj.pages.len()).all(|p| numbers_drawn(&prj, &open, p).is_empty()));
    assert!(numbers_drawn_by_page(&prj, &open).iter().all(Vec::is_empty) && numbers_drawn_by_page(&prj, &open).len() == prj.pages.len());
    assert_eq!(wire_numbers(&prj, &open, None), before);
}

/// Two PLC inputs of -A1, then the coils -K1 and -K2, each on a wire of its own (20 to 23).
fn inputs_and_coils() -> Project {
    use openecraft_core::geom::p;
    let mut prj = Project::default();
    for (i, (sym, tag)) in [("plc_in", "-A1"), ("plc_in", "-A1"), ("coil", "-K1"), ("coil", "-K2")].into_iter().enumerate() {
        let (def, pos) = (openecraft_core::symbols::builtin(sym).unwrap(), p(60.0 + 40.0 * i as f32, 100.0));
        let (at, pins) = (def.pin_world(0, pos, 0, false), def.pins.iter().map(|x| x.label.to_string()).collect());
        prj.pages[0].symbols.push(SymbolInst { id: i as u64 + 1, sym: sym.into(), pos, tag: tag.into(), pins, ..Default::default() });
        prj.pages[0].wires.push(Wire { id: i as u64 + 20, a: p(at.x, 80.0), b: at, ..Default::default() });
    }
    with_device_ids(prj)
}

/// `prj` built by hand with the IDs of its devices after those of its objects.
fn with_device_ids(mut prj: Project) -> Project {
    prj.info.id = "one".into();
    prj.use_client(0);
    prj.sync_device_ids();
    prj
}

/// The numbers of the wires `ids` after a run with `groups` before the settings of `prj`.
fn grouped<const N: usize>(prj: &mut Project, groups: Vec<NumberGroup>, ids: [u64; N]) -> [String; N] {
    prj.wire_numbering.groups = groups;
    let (open, bridged) = nets(prj);
    renumber(prj, &open, &bridged, false);
    ids.map(|id| wire_number(prj, id))
}

/// F25.4: the first group that takes a connection numbers it, a later one does not number it again, the settings number the rest.
#[test]
fn two_groups_number_the_plc_connections_and_the_rest_in_order() {
    let mut prj = inputs_and_coils();
    let ids = [20, 21, 22, 23];
    prj.wire_numbering.prefix = "W".into();
    assert_eq!(grouped(&mut prj, Vec::new(), ids), ["W1", "W2", "W3", "W4"], "without groups as before");
    let plc = NumberGroup { by: GroupBy::Plc, prefix: "D".into(), ..Default::default() };
    let all = NumberGroup { prefix: "E".into(), start: 10, ..Default::default() };
    assert_eq!(grouped(&mut prj, vec![plc.clone()], ids), ["D1", "D2", "W1", "W2"]);
    assert_eq!(grouped(&mut prj, vec![plc.clone(), all.clone()], ids), ["D1", "D2", "E10", "E11"]);
    assert_eq!(grouped(&mut prj, vec![all, plc.clone()], ids), ["E10", "E11", "E12", "E13"], "the order counts");
    // Two groups that count alike give no number twice.
    let coils = NumberGroup { prefix: "D".into(), ..Default::default() };
    assert_eq!(grouped(&mut prj, vec![plc.clone(), coils], ids), ["D1", "D2", "D3", "D4"]);
    // The supply of the card is no signal.
    prj.put_function_value(1, "plc.function_group", PointGroup::CardSupply.value());
    assert_eq!(grouped(&mut prj, vec![plc], ids), ["W1", "D1", "W2", "W3"]);
}

#[test]
fn a_group_by_device_keeps_it_when_it_is_renamed_and_takes_none_of_another_project() {
    let mut prj = inputs_and_coils();
    let ids = [20, 22, 23];
    let k1 = NumberGroup { by: GroupBy::Device, device: Some(GroupDevice::of(&prj, "-K1").unwrap()), prefix: "C".into(), ..Default::default() };
    assert_eq!(grouped(&mut prj, vec![k1.clone()], ids), ["1", "C1", "3"]);
    openecraft_core::ops::rename_device(&mut prj, "-K1", "-K9");
    openecraft_core::ops::rename_device(&mut prj, "-K2", "-K1");
    assert_eq!(grouped(&mut prj, vec![k1.clone()], ids), ["1", "C1", "3"], "the device, not its tag");
    // In another project the ID can be of another device: no connection is taken by mistake.
    prj.info.id = "two".into();
    assert_eq!(grouped(&mut prj, vec![k1], ids), ["1", "3", "4"]);
    assert_eq!(prj.wire_numbering.without_device(&prj).len(), 1);
}

#[test]
fn a_group_takes_the_connections_with_its_grouping() {
    let mut prj = inputs_and_coils();
    let open = Netlist::build(&prj, false);
    let change = openecraft_core::conndef::Change { group: Some("Safety".into()), ..Default::default() };
    assert!(openecraft_core::conndef::set_values(&mut prj, &open, 21, &change));
    assert_eq!(groupings(&prj, &open), HashMap::from([(21, "Safety".to_string())]));
    let safety = NumberGroup { by: GroupBy::Property, group: "Safety".into(), prefix: "S".into(), ..Default::default() };
    assert_eq!(grouped(&mut prj, vec![safety], [20, 21, 22]), ["1", "S1", "2"]);
    let read = Project::read_json(&prj.to_json()).unwrap();
    assert_eq!((groupings(&read, &open), &read.wire_numbering), (groupings(&prj, &open), &prj.wire_numbering));
}

#[test]
fn a_subcounter_makes_the_identical_designations_of_a_net_differ() {
    let mut prj = looped();
    let wires = NumberGroup { extent: Extent::Wire, scheme: NumberScheme::Format, format: "N".into(), ..Default::default() };
    assert_eq!(grouped(&mut prj, vec![wires.clone()], [20, 23]), ["N", "N"]);
    let with = |scope: SubScope, separator: &str| NumberGroup { sub: Some(SubCounter { scope, separator: separator.into() }), ..wires.clone() };
    assert_eq!(grouped(&mut prj, vec![with(SubScope::Potential, "")], [20, 21, 24, 23]), ["N.1", "N.1", "N.1", "N.2"]);
    assert_eq!(grouped(&mut prj, vec![with(SubScope::Project, "-")], [20, 23]), ["N-1", "N-2"]);

    // The subcounter starts again for every potential: each connection of the other project is one.
    let mut apart = inputs_and_coils();
    let ids = [20, 21, 22];
    assert_eq!(grouped(&mut apart, vec![with(SubScope::Potential, "")], ids), ["N.1", "N.1", "N.1"]);
    assert_eq!(grouped(&mut apart, vec![with(SubScope::Page, "")], ids), ["N.1", "N.2", "N.3"]);
    // A run of some wires goes on beside the numbers that stay.
    let (open, bridged) = nets(&apart);
    clear(&mut apart, true);
    assert_eq!(renumber_only(&mut apart, &open, &bridged, &HashSet::from([21])), 1);
    assert_eq!(renumber_only(&mut apart, &open, &bridged, &HashSet::from([20])), 1);
    assert_eq!(ids.map(|id| wire_number(&apart, id)), ["N.2", "N.1", ""]);
}

/// A group by wire does not split the numbers of the connections it does not take.
#[test]
fn the_extent_is_that_of_the_group() {
    let mut prj = with_device_ids(looped());
    let k3 = NumberGroup { by: GroupBy::Device, device: Some(GroupDevice::of(&prj, "-K3").unwrap()), prefix: "C".into(), ..Default::default() };
    let gone = NumberGroup { by: GroupBy::Plc, extent: Extent::Wire, ..Default::default() };
    assert_eq!(grouped(&mut prj, vec![gone], [20, 23]), ["1", "1"]);
    assert_eq!(grouped(&mut prj, vec![k3.clone()], [20, 23]), ["C1", "C1"], "the whole connection");
    assert_eq!(grouped(&mut prj, vec![NumberGroup { extent: Extent::Wire, ..k3 }], [20, 23]), ["1", "C1"], "the wire to -K3 alone");

    let mut prj = demo_project();
    let (open, bridged) = nets(&prj);
    let by_potential = |prj: &mut Project, group: NumberGroup| {
        prj.wire_numbering.groups = vec![group];
        renumber(prj, &open, &bridged, true);
        let mut numbers: HashMap<usize, Vec<String>> = HashMap::new();
        for net in numbered(&open).into_iter().filter(|n| !n.fluid) {
            let pin = net.pins[0];
            let potential = bridged.pin_net[&(prj.pages[pin.page].symbols[pin.sym].id, pin.pin)];
            numbers.entry(potential).or_default().push(number_of(prj, net));
        }
        numbers
    };
    let whole = NumberGroup { extent: Extent::Potential, ..Default::default() };
    let numbers = by_potential(&mut prj, whole.clone());
    assert!(numbers.values().any(|n| n.len() > 1) && numbers.values().all(|n| n.iter().all(|x| *x == n[0])));
    assert_eq!(numbers.values().map(|n| n[0].clone()).collect::<HashSet<_>>().len(), numbers.len(), "every potential its own");
    let counted = by_potential(&mut prj, NumberGroup { sub: Some(SubCounter::default()), ..whole });
    for (potential, n) in &counted {
        let parts: HashSet<(&str, &str)> = n.iter().map(|x| x.split_once('.').unwrap()).collect();
        assert!(parts.len() == n.len() && parts.iter().all(|p| p.0 == numbers[potential][0]), "{n:?}");
    }
}

/// A group by wire that takes nothing here.
fn by_wire_elsewhere() -> NumberGroup {
    NumberGroup { by: GroupBy::Plc, extent: Extent::Wire, ..Default::default() }
}

/// A terminal of a strip that passes its number on, with two looped wires at one of its points: a group by wire that does
/// not take them leaves one number on both sides.
#[test]
fn a_group_by_wire_leaves_the_feed_through_terminals_it_does_not_take() {
    use openecraft_core::geom::p;
    let mut prj = looped();
    let def = openecraft_core::symbols::builtin("term").unwrap();
    let tip = p(200.0, 96.0);
    let terminal = prj.pages[0].symbols.iter_mut().find(|s| s.tag == "-K2").unwrap();
    (terminal.sym, terminal.tag, terminal.label) = ("term".into(), "-X1".into(), "1".into());
    terminal.pins = def.pins.iter().map(|x| x.label.to_string()).collect();
    terminal.pos = tip - def.pins[0].pos;
    let far = def.pin_world(1, terminal.pos, 0, false);
    prj.pages[0].wires.push(Wire { id: 25, a: far, b: p(far.x, 140.0), ..Default::default() });
    let pin = openecraft_core::symbols::builtin("coil").unwrap().pins[0].pos;
    prj.pages[0].symbols.push(SymbolInst { id: 6, sym: "coil".into(), pos: p(far.x, 140.0) - pin, tag: "-K6".into(), ..Default::default() });
    prj.strips.entry("-X1".into()).or_default().same_number = true;
    assert_eq!(split(&prj, Netlist::build(&prj, false).net_of_wire(20).unwrap()).len(), 2, "looped at the terminal");
    assert_eq!(grouped(&mut prj, vec![by_wire_elsewhere()], [20, 23, 25]), ["1", "1", "1"]);
}

/// What is typed on a wire of a connection no group by wire takes counts for the whole connection.
#[test]
fn a_group_by_wire_leaves_the_edits_of_the_connections_it_does_not_take() {
    use openecraft_core::conndef::{set_values, Change};
    let mut prj = looped();
    prj.wire_numbering.groups = vec![by_wire_elsewhere()];
    let (open, bridged) = nets(&prj);
    assert_eq!(unit_of_wire(&prj, &open, 23).unwrap().wires.len(), 5);
    assert!(set_values(&mut prj, &open, 23, &Change { number: Some("7".into()), group: Some("Safety".into()), ..Default::default() }));
    assert!((20..=24).all(|id| wire_number(&prj, id) == "7"));
    assert_eq!(groupings(&prj, &open).len(), 5);
    let listed = openecraft_core::netlist::connections(&prj, &bridged, &open);
    assert!(!listed.is_empty() && listed.iter().all(|c| c.number == "7"), "the lists read the same");

    // Taken by a group by wire, each wire has its own.
    prj.wire_numbering.groups = vec![NumberGroup { by: GroupBy::General, ..by_wire_elsewhere() }];
    assert_eq!(unit_of_wire(&prj, &open, 23).unwrap().wires, [(0, 23)]);
}
