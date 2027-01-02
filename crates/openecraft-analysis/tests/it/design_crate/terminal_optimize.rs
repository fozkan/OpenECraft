//! Optimising terminals drawn in pieces (roadmap F08.9).

use openecraft_core::analysis::Analysis;
use openecraft_core::geom::p;
use openecraft_core::model::{JumperLink, Project, SymbolInst, Wire};
use openecraft_core::netlist::Netlist;
use openecraft_core::parts::{FnKind, FunctionTemplate, Part, PartsDb};
use openecraft_core::terminal_optimize::{optimize, Class, Optimized, Options};
use openecraft_core::{placement_ops, strips};

fn part(prj: &mut Project, number: &str, points: &str) {
    prj.parts.push(Part { number: number.into(), functions: vec![FunctionTemplate::new(FnKind::Terminal, points)], ..Default::default() });
}

fn add(prj: &mut Project, sym: &str, tag: &str, label: &str, x: f32, y: f32) -> u64 {
    let id = prj.new_id();
    let count = prj.symbol(sym).unwrap().pins.len();
    prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), label: label.into(), pos: p(x, y), pins: vec![String::new(); count], ..Default::default() });
    id
}

/// A wire between two connection points (symbol, pin).
fn wire(prj: &mut Project, a: (u64, usize), b: (u64, usize)) {
    let at = |(id, pin): (u64, usize)| {
        let s = prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
        prj.symbol(&s.sym).unwrap().pin_world(pin, s.pos, s.rot, s.mirror)
    };
    let (a, b) = (at(a), at(b));
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
}

/// Wires the first connection point of a coil of its own to the second of the drawing `id`.
fn load(prj: &mut Project, id: u64, n: usize) -> u64 {
    let at = prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().pos;
    let coil = add(prj, "coil", &format!("-K{n}"), "", at.x, at.y + 40.0);
    wire(prj, (id, 1), (coil, 0));
    coil
}

/// Terminal -X1:1 drawn `count` times, each drawing with a coil. The terminal and the coils.
fn drawn(count: usize) -> (Project, u64, Vec<u64>) {
    let mut prj = Project::new_default();
    let x1 = add(&mut prj, "term", "-X1", "1", 20.0, 40.0);
    let mut all = vec![x1];
    for i in 1..count {
        all.push(placement_ops::place(&mut prj, x1, 0, "term", p(20.0 + 20.0 * i as f32, 40.0), 0, false).unwrap().id);
    }
    let coils = all.iter().enumerate().map(|(i, id)| load(&mut prj, *id, i + 1)).collect();
    prj.sync_device_ids();
    (prj, x1, coils)
}

fn run(prj: &mut Project, only: &[u64], o: &Options) -> Result<Optimized, String> {
    let an = Analysis::build(prj);
    optimize(prj, &PartsDb::default(), (&an.netlist, &an.connections), "-X1", only, o)
}

/// Each terminal of -X1 with the designations of the connected points of its drawings.
fn shown(prj: &Project) -> Vec<(String, Vec<String>)> {
    let of = prj.pieces();
    let list = strips::terminals(prj, "-X1");
    let pins = |t: &strips::Terminal| {
        let further = of.get(&t.id).into_iter().flatten().map(|&(page, sym)| &prj.pages[page].symbols[sym]);
        std::iter::once(&prj.pages[t.page].symbols[t.sym]).chain(further).map(|s| s.pins.concat()).collect()
    };
    list.iter().map(|t| (t.label.clone(), pins(t))).collect()
}

fn ids_of(done: &Optimized) -> Vec<u64> {
    done.made.iter().map(|m| m.id).collect()
}

fn one_net(prj: &Project, ids: &[u64]) -> bool {
    let nl = Netlist::build(prj, true);
    ids.iter().all(|id| nl.pin_net[&(*id, 0)] == nl.pin_net[&(ids[0], 0)])
}

fn anew() -> Options {
    Options { keep_designations: false, keep_points: false, ..Options::default() }
}

fn texts(list: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    list.iter().map(|(label, pins)| (label.to_string(), pins.iter().map(|p| p.to_string()).collect())).collect()
}

#[test]
fn ten_connected_drawings_become_three_terminals_of_four_points() {
    let (mut prj, _, coils) = drawn(10);
    part(&mut prj, "ACME.4", "a b c d");
    let o = Options { parts: [(Class::Normal, "ACME.4".to_string())].into(), ..anew() };
    assert!(one_net(&prj, &coils));
    let done = run(&mut prj, &[], &o).unwrap();
    assert_eq!((done.made.len(), done.new_jumpers, done.left.len()), (3, 2, 0));
    let three = texts(&[("1", &["a", "b", "c", "d"]), ("2", &["a", "b", "c", "d"]), ("3", &["a", "b"])]);
    assert_eq!(shown(&prj), three);
    assert!(one_net(&prj, &coils), "the potential is whole");
    assert_eq!(strips::chains(&prj, "-X1")[0].ids, ids_of(&done));
    // Three terminals of the part in the bill of materials, no problem on the strip.
    let bill = strips::device_parts(&prj, "-X1", true, &|_| false);
    assert!(bill.contains(&("ACME.4".into(), 3.0)), "{bill:?}");
    assert!(strips::distributed::findings(&prj, "-X1", &prj.pieces()).is_empty());
    // A second time nothing is left to do.
    let before = serde_json::to_value(&prj.pages).unwrap();
    let again = run(&mut prj, &[], &o).unwrap();
    assert_eq!((ids_of(&again), again.new_jumpers), (ids_of(&done), 0));
    assert!(again.made.iter().all(|m| !m.changed) && !again.sorted, "{again:?}");
    assert!(done.made.iter().all(|m| m.changed && m.was == ["1"] && m.part == "ACME.4"), "{done:?}");
    assert_eq!(serde_json::to_value(&prj.pages).unwrap(), before);
}

/// The strip keeps its order unless the user asks for the connected terminals side by side.
#[test]
fn the_order_of_the_strip_stays_unless_asked() {
    let mut prj = Project::new_default();
    let ids = [("1", 20.0), ("2", 40.0), ("3", 60.0)].map(|(label, x)| add(&mut prj, "term", "-X1", label, x, 40.0));
    for (i, id) in ids.iter().enumerate() {
        load(&mut prj, *id, i + 1);
    }
    prj.sync_device_ids();
    prj.strips.entry("-X1".into()).or_default().links = vec![JumperLink::new(ids[0], ids[2], Default::default())];
    let order = |prj: &Project| strips::terminals(prj, "-X1").iter().map(|t| t.id).collect::<Vec<_>>();
    for unite_pe in [false, true] {
        let mut copy = prj.clone();
        let done = run(&mut copy, &ids, &Options { points: Some(4), unite_pe, ..Options::default() }).unwrap();
        assert_eq!((order(&copy), done.made.len(), done.sorted), (ids.to_vec(), 3, false));
    }
    let done = run(&mut prj, &ids, &Options { points: Some(4), unite: true, ..Options::default() }).unwrap();
    assert_eq!((order(&prj), done.sorted), (vec![ids[0], ids[2], ids[1]], true));
}

#[test]
fn kept_designations_put_equal_terminals_together_and_take_none_apart() {
    let mut prj = Project::new_default();
    part(&mut prj, "ACME.4", "a b c d");
    let ids: Vec<u64> = [("1", 20.0), ("1", 40.0), ("2", 60.0)].map(|(label, x)| add(&mut prj, "term", "-X1", label, x, 40.0)).to_vec();
    let coils: Vec<u64> = ids.iter().enumerate().map(|(i, id)| load(&mut prj, *id, i + 1)).collect();
    prj.pages[0].symbols.iter_mut().find(|s| s.id == ids[1]).unwrap().function_text = "Supply".into();
    prj.sync_device_ids();
    // A wire between the two terminals 1, a jumper from the second to terminal 2.
    wire(&mut prj, (ids[0], 0), (ids[1], 0));
    prj.strips.entry("-X1".into()).or_default().links = vec![JumperLink::new(ids[1], ids[2], Default::default())];
    let o = Options { parts: [(Class::Normal, "ACME.4".to_string())].into(), ..Options::default() };
    // Nothing is drawn in pieces: only terminals that are named take part.
    assert_eq!(run(&mut prj.clone(), &[], &o).unwrap(), Optimized::default());
    let done = run(&mut prj, &ids, &o).unwrap();
    assert_eq!(ids_of(&done), [ids[0], ids[2]]);
    assert_eq!(shown(&prj), texts(&[("1", &["ab", "cd"]), ("2", &["a"])]));
    assert_eq!(prj.strips["-X1"].links, [JumperLink::new(ids[0], ids[2], Default::default())], "the jumper goes to the terminal");
    assert_eq!(prj.pages[0].symbols.iter().find(|s| s.id == ids[0]).unwrap().function_text, "Supply");
    assert!(one_net(&prj, &coils));

    let (mut four, x1, _) = drawn(4);
    part(&mut four, "ACME.3", "a b c");
    let o = Options { parts: [(Class::Normal, "ACME.3".to_string())].into(), ..Options::default() };
    let before = serde_json::to_value(&four.pages).unwrap();
    let done = run(&mut four, &[], &o).unwrap();
    assert_eq!(done.left.iter().map(|l| l.id).collect::<Vec<_>>(), [x1]);
    assert_eq!(serde_json::to_value(&four.pages).unwrap(), before);
}

#[test]
fn only_connected_terminals_are_put_together() {
    let mut prj = Project::new_default();
    let ids: Vec<u64> = [20.0, 40.0].map(|x| add(&mut prj, "term", "-X1", "1", x, 40.0)).to_vec();
    for (i, id) in ids.iter().enumerate() {
        load(&mut prj, *id, i + 1);
    }
    prj.sync_device_ids();
    let done = run(&mut prj, &ids, &Options { points: Some(4), ..anew() }).unwrap();
    assert_eq!((ids_of(&done), done.new_jumpers), (ids, 0));
    assert_eq!(shown(&prj).iter().map(|t| t.0.as_str()).collect::<Vec<_>>(), ["1", "2"]);
}

#[test]
fn kept_point_designations_stay_and_the_free_ones_fill_the_rest() {
    let (mut prj, x1, _) = drawn(3);
    part(&mut prj, "ACME.4", "a b c d");
    prj.pages[0].symbols.iter_mut().find(|s| s.id == x1).unwrap().pins = vec![String::new(), "b".into()];
    run(&mut prj, &[], &Options { parts: [(Class::Normal, "ACME.4".to_string())].into(), ..Options::default() }).unwrap();
    assert_eq!(shown(&prj), texts(&[("1", &["b", "a", "c"])]));
}

#[test]
fn what_cannot_take_part_is_named_and_stays() {
    let (mut prj, x1, _) = drawn(3);
    // The part names no points and no number is given.
    let done = run(&mut prj, &[], &anew()).unwrap();
    assert_eq!((done.made.len(), done.left[0].id), (0, x1));
    prj.pages[0].symbols.iter_mut().find(|s| s.id == x1).unwrap().opened = true;
    let done = run(&mut prj, &[], &Options { points: Some(2), ..anew() }).unwrap();
    assert_eq!((done.made.len(), done.left[0].id), (0, x1));
    assert_eq!(shown(&prj).len(), 1);
    // No terminal of the strip, no part, a part that is no terminal or names the designation.
    assert!(run(&mut prj, &[4711], &anew()).is_err());
    let with = |number: &str| Options { parts: [(Class::Normal, number.to_string())].into(), ..anew() };
    assert!(run(&mut prj, &[], &with("NONE")).is_err());
    let mut named = FunctionTemplate::new(FnKind::Terminal, "a b");
    named.designation = "7".into();
    prj.parts.push(Part { number: "ACME.7".into(), functions: vec![named], ..Default::default() });
    assert!(run(&mut prj, &[], &with("ACME.7")).is_err());
}

/// The nets as sets of connection points.
fn nets(prj: &Project) -> std::collections::BTreeSet<Vec<(u64, usize)>> {
    let mut of: std::collections::BTreeMap<usize, Vec<(u64, usize)>> = Default::default();
    for (point, net) in &Netlist::build(prj, true).pin_net {
        of.entry(*net).or_default().push(*point);
    }
    of.into_values().map(|mut points| { points.sort_unstable(); points }).collect()
}

#[test]
fn every_potential_has_the_same_points_before_and_after() {
    // Two potentials on one strip, each drawn four times, in pieces of terminals 1 and 2.
    let (mut prj, _, _) = drawn(4);
    let x2 = add(&mut prj, "term", "-X1", "2", 20.0, 140.0);
    let mut all = vec![x2];
    for i in 1..4 {
        all.push(placement_ops::place(&mut prj, x2, 0, "term", p(20.0 + 20.0 * i as f32, 140.0), 0, false).unwrap().id);
    }
    for (i, id) in all.iter().enumerate() {
        load(&mut prj, *id, 10 + i);
    }
    prj.sync_device_ids();
    let before = nets(&prj);
    for points in [1, 2, 3, 8] {
        for keep_points in [false, true] {
            let mut copy = prj.clone();
            let done = run(&mut copy, &[], &Options { points: Some(points), keep_points, ..anew() }).unwrap();
            assert_eq!((nets(&copy), done.left.len()), (before.clone(), 0), "{points} points");
        }
    }
}

#[test]
fn a_run_after_which_the_nets_differ_is_refused() {
    let (mut prj, x1, _) = drawn(2);
    let other = add(&mut prj, "term", "-X1", "9", 20.0, 140.0);
    load(&mut prj, other, 20);
    prj.sync_device_ids();
    let an = Analysis::build(&prj);
    // Nets that say the two are one potential stand for a run that parts them.
    let mut wrong = Netlist::clone(&an.netlist);
    let net = wrong.pin_net[&(x1, 0)];
    let far = wrong.pin_net[&(other, 0)];
    wrong.pin_net.values_mut().filter(|n| **n == far).for_each(|n| *n = net);
    let result = optimize(&mut prj.clone(), &PartsDb::default(), (&wrong, &an.connections), "-X1", &[], &Options { points: Some(4), ..anew() });
    assert!(result.unwrap_err().contains("parted"));
    // And nets that have one potential in two, for a run that connects them.
    let mut wrong = Netlist::clone(&an.netlist);
    let coil = prj.pages[0].symbols.iter().find(|s| s.tag == "-K2").unwrap().id;
    wrong.pin_net.insert((coil, 0), usize::MAX);
    let result = optimize(&mut prj.clone(), &PartsDb::default(), (&wrong, &an.connections), "-X1", &[], &Options { points: Some(4), ..anew() });
    assert!(result.unwrap_err().contains("connected"));
}

#[test]
fn an_open_and_a_closed_terminal_stay_two() {
    let mut prj = Project::new_default();
    let ids: Vec<u64> = [20.0, 40.0, 60.0].map(|x| add(&mut prj, "term", "-X1", "1", x, 40.0)).to_vec();
    for (i, id) in ids.iter().enumerate() {
        load(&mut prj, *id, i + 1);
    }
    wire(&mut prj, (ids[0], 0), (ids[1], 0));
    wire(&mut prj, (ids[1], 0), (ids[2], 0));
    prj.pages[0].symbols.iter_mut().find(|s| s.id == ids[1]).unwrap().opened = true;
    prj.sync_device_ids();
    let done = run(&mut prj, &ids, &Options { points: Some(9), ..Options::default() }).unwrap();
    assert_eq!((ids_of(&done), done.left[0].id), (vec![ids[0]], ids[1]));
    let open = prj.pages[0].symbols.iter().find(|s| s.id == ids[1]).unwrap();
    assert!(open.opened && !open.is_piece());
}

#[test]
fn terminals_of_different_safety_circuits_are_not_put_together() {
    use openecraft_core::model::safety::{SafetyFunction, Subsystem};
    let (mut prj, _, coils) = drawn(4);
    // Channel 1: -K1 and -K2, channel 2: -K3; -K4 is in none.
    let logic = Subsystem { devices: vec!["-K1".into(), "-K2".into()], channel2: vec!["-K3".into()], ..Default::default() };
    prj.electrical.safety.push(SafetyFunction { name: "E-stop".into(), subsystems: vec![logic], ..Default::default() });
    let done = run(&mut prj, &[], &Options { points: Some(9), ..anew() }).unwrap();
    let mut drawings: Vec<usize> = done.made.iter().map(|m| m.drawings).collect();
    drawings.sort_unstable();
    assert_eq!((drawings, done.new_jumpers), (vec![1, 1, 2], 2));
    assert!(one_net(&prj, &coils));
}

#[test]
fn released_pages_stay() {
    let (mut prj, x1, _) = drawn(4);
    let o = Options { points: Some(3), ..anew() };
    assert_eq!(run(&mut prj.clone(), &[], &o).unwrap().made.len(), 2);
    // Released: the terminal is left and named, its page is as it was.
    prj.pages[0].locked = true;
    let before = serde_json::to_value(&prj.pages).unwrap();
    let done = run(&mut prj, &[], &o).unwrap();
    assert_eq!((done.made.len(), done.left[0].id), (0, x1));
    assert_eq!(serde_json::to_value(&prj.pages).unwrap(), before);
}

/// The wires by their ends (symbol, point), each once, and what the checks say of the clamps of -X1.
fn at_clamps(prj: &Project) -> (Vec<[(u64, usize); 2]>, Vec<String>) {
    let an = openecraft_analysis::checked_analysis(prj);
    let id = |at: openecraft_core::netlist::PinRef| (prj.pages[at.page].symbols[at.sym].id, at.pin);
    let mut wires: Vec<_> = an.connections.iter().filter(|c| c.joint.is_empty()).map(|c| { let mut ends = [id(c.a), id(c.b)]; ends.sort_unstable(); ends }).collect();
    wires.sort_unstable();
    let said = an.issues.iter().filter(|i| i.check == "terminal_clamps" || i.check == "clamp_wires").map(|i| i.message()).collect();
    (wires, said)
}

/// Optimising moves no wire, and each connection point of the part is a clamp of its own afterwards: the wires at it are
/// counted once, those of the others not with them. The same with a copy of the symbol in the project.
#[test]
fn the_wires_at_the_clamps_are_the_same_before_and_after() {
    for own in [false, true] {
        let (mut prj, x1, coils) = drawn(10);
        if own {
            let copy = openecraft_core::symlib::from_def(&prj.symbol("term").unwrap(), &prj.symbols);
            prj.pages[0].symbols.iter_mut().filter(|s| s.sym == "term").for_each(|s| s.sym.clone_from(&copy.key));
            prj.symbols.push(copy);
        }
        part(&mut prj, "ACME.4", "a b c d");
        // Ten wires at drawings that name no point: all at one clamp.
        let (wires, said) = at_clamps(&prj);
        assert_eq!((wires.len(), said.len()), (10, 1), "{said:?}");
        assert!(said[0].starts_with("-X1:1 (2): 10 wires at one clamp"), "{said:?}");
        let o = Options { parts: [(Class::Normal, "ACME.4".to_string())].into(), ..anew() };
        run(&mut prj, &[], &o).unwrap();
        assert_eq!(at_clamps(&prj), (wires.clone(), Vec::new()), "a clamp for each");
        // A second wire at the point c, drawn once more at a piece of its own.
        let piece = placement_ops::place(&mut prj, x1, 0, "term", p(20.0, 140.0), 0, false).unwrap().id;
        prj.pages[0].symbols.iter_mut().find(|s| s.id == piece).unwrap().pins = vec![String::new(), "c".into()];
        load(&mut prj, piece, 20);
        prj.sync_device_ids();
        let (now, said) = at_clamps(&prj);
        assert_eq!((now.len(), said.len()), (11, 1), "{said:?}");
        assert!(said[0].starts_with("-X1:1 (c): 2 wires at one clamp"), "{said:?}");
        assert!(one_net(&prj, &coils));
    }
}

/// Roadmap F08.5 with F08.9: the area of an optimised terminal takes a part of as many points as its drawings name, and its
/// designations go to those; the wires stay, and the terminal is left alone by the next run with a part.
#[test]
fn an_optimised_terminal_takes_the_part_of_an_area() {
    use openecraft_core::strips::{area_parts, areas};
    let (mut prj, _, coils) = drawn(3);
    part(&mut prj, "ACME.3", "a b c");
    part(&mut prj, "ACME.2", "1 2");
    part(&mut prj, "ACME.X", "x y z");
    let o = Options { parts: [(Class::Normal, "ACME.3".to_string())].into(), ..anew() };
    let id = ids_of(&run(&mut prj, &[], &o).unwrap())[0];
    let wires = at_clamps(&prj);
    let fits = |prj: &Project, number: &str| area_parts::wanted(prj, &area_parts::area_from(prj, "-X1", id).unwrap()).fits(prj.parts.iter().find(|p| p.number == number).unwrap());
    assert_eq!((fits(&prj, "ACME.3"), fits(&prj, "ACME.X"), fits(&prj, "ACME.2").is_err()), (Ok(0), Ok(0), true));
    areas::set_part(&mut prj, "-X1", id, "ACME.X").unwrap();
    assert_eq!(area_parts::take_points(&mut prj, "-X1", id).unwrap().len(), 3);
    assert_eq!(shown(&prj), texts(&[("1", &["x", "y", "z"])]));
    assert!(strips::distributed::findings(&prj, "-X1", &prj.pieces()).is_empty());
    assert_eq!(at_clamps(&prj), wires);
    assert!(one_net(&prj, &coils));
    let again = run(&mut prj, &[], &o).unwrap();
    assert!(again.made.is_empty() && again.left.len() == 1, "{again:?}");
    // The part of the area goes before that of the terminal, which counts again without it.
    let of = |prj: &Project| strips::terminals(prj, "-X1").first().and_then(|t| strips::part_of_terminal(prj, &prj.pages[t.page].symbols[t.sym])).map(|p| p.number.clone());
    assert_eq!(of(&prj).as_deref(), Some("ACME.X"));
    areas::set_part(&mut prj, "-X1", id, "").unwrap();
    assert_eq!(of(&prj).as_deref(), Some("ACME.3"));
}

/// A PE terminal drawn with a copy of the symbol in the project gets the PE part, never that of the ordinary terminals.
#[test]
fn a_copied_pe_terminal_takes_the_part_for_pe() {
    let mut prj = Project::new_default();
    part(&mut prj, "ACME.GREY", "a b");
    part(&mut prj, "ACME.PE", "a b");
    let copy = openecraft_core::symlib::from_def(&prj.symbol("term_pe").unwrap(), &prj.symbols);
    let key = copy.key.clone();
    prj.symbols.push(copy);
    let ids = [add(&mut prj, "term", "-X1", "1", 20.0, 40.0), add(&mut prj, &key, "-X1", "PE", 60.0, 40.0)];
    for (n, id) in ids.into_iter().enumerate() {
        load(&mut prj, id, n + 1);
    }
    prj.sync_device_ids();
    let parts = |list: &[(Class, &str)]| Options { parts: list.iter().map(|(c, n)| (*c, n.to_string())).collect(), ..Options::default() };
    let given = |done: &Optimized| done.made.iter().map(|m| (m.key.clone(), m.part.clone())).collect::<Vec<_>>();
    let done = run(&mut prj.clone(), &ids, &parts(&[(Class::Normal, "ACME.GREY"), (Class::Pe, "ACME.PE")])).unwrap();
    assert_eq!(given(&done), [("1".to_string(), "ACME.GREY".to_string()), ("PE".into(), "ACME.PE".into())]);
    // Without a part for PE it is given none: it only falls back to the first of the strip, as any terminal does.
    run(&mut prj, &ids, &parts(&[(Class::Normal, "ACME.GREY")])).unwrap();
    let own = ids.map(|id| prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().values.get("function.part_number").cloned());
    assert_eq!(own, [Some("ACME.GREY".into()), None]);
}

/// A level generated on the block of the terminal that is on no page yet makes it a multi-level terminal too.
#[test]
fn a_terminal_with_a_level_not_placed_yet_is_left_alone() {
    use openecraft_core::terminal_gen::{generate, Pattern};
    let (mut prj, x1, _) = drawn(3);
    generate(&mut prj, "-X1", &Pattern::read("1a", 1, true).unwrap()).unwrap();
    let above = prj.unplaced_functions().next().unwrap().id;
    let s = prj.unplaced_function_mut(above).unwrap();
    (s.level, s.block) = (Some(2), x1);
    part(&mut prj, "ACME.PAIR", "1 2");
    let done = run(&mut prj, &[], &Options { parts: [(Class::Normal, "ACME.PAIR".to_string())].into(), ..Options::default() }).unwrap();
    assert!(done.made.is_empty());
    assert!(done.left.iter().any(|l| l.why.contains("multi-level")));
}
