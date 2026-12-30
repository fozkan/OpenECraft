use super::*;
use crate::geom::p;
use crate::parts::{FunctionTemplate, PartRef};
use std::cell::Cell;

/// `n` circuits, each on a page of its own: +24V → breaker → cable → PLC card → valve; `direct`: the cable between the
/// potential and the breaker.
fn circuits(n: usize, direct: bool) -> Project {
    let mut prj = Project::new_default();
    for (number, kind, data) in [("CARD", FnKind::Generic, "Current consumption: 50 mA"), ("VALVE", FnKind::Valve, "Current consumption: 500 mA")] {
        prj.parts.push(Part { number: number.into(), functions: vec![FunctionTemplate::new(kind, "")], tech_data: data.into(), ..Default::default() });
    }
    prj.parts.push(Part { number: "FUSE".into(), functions: vec![FunctionTemplate::new(FnKind::Breaker1, "1 2")], current: "6 A".into(), ..Default::default() });
    let empty = prj.pages[0].clone();
    for c in 0..n {
        if c > 0 {
            let mut page = empty.clone();
            page.id = prj.new_id();
            page.name = format!("{}", c + 1);
            prj.pages.push(page);
        }
        let symbols = [("pot_24", 20.0, String::new(), "+24V", ""), ("cb1", 60.0, format!("-F{c}"), "", "FUSE"), ("plcbox_do8", 140.0, format!("-A{c}"), "", "CARD"), ("valve", 220.0, format!("-Y{c}"), "", "VALVE")];
        for (key, y, tag, label, part) in symbols {
            let id = prj.new_id();
            let pins = prj.symbol(key).unwrap().pins.iter().map(|x| x.label.to_string()).collect();
            if !part.is_empty() {
                prj.devices.entry(tag.clone()).or_default().parts.push(PartRef { number: part.into(), count: 1, ..Default::default() });
            }
            prj.pages[c].symbols.push(SymbolInst { id, sym: key.into(), pos: p(60.0, y), tag, label: label.into(), pins, ..Default::default() });
        }
        let at = |prj: &Project, s: usize, pin: &str| {
            let s = &prj.pages[c].symbols[s];
            prj.symbol(&s.sym).unwrap().pin_world(s.pins.iter().position(|x| x == pin).unwrap(), s.pos, s.rot, s.mirror)
        };
        for (a, b, cable) in [((0, ""), (1, "1"), direct), ((1, "2"), (2, "L+"), !direct), ((2, "0"), (3, "A1"), false)] {
            let mut w = Wire { id: prj.new_id(), a: at(&prj, a.0, a.1), b: at(&prj, b.0, b.1), ..Default::default() };
            if cable {
                w.set_cable(format!("-W{c}"));
                w.core = "1".into();
            }
            prj.pages[c].wires.push(w);
        }
        let id = prj.new_id();
        prj.cables.push(Cable { id, tag: format!("-W{c}"), cores: "1 2".into(), cross_section: "1.5 mm²".into(), length: 5.0, ..Default::default() });
    }
    prj
}

#[test]
fn the_work_grows_with_the_project_not_with_its_square() {
    for direct in [false, true] {
        let steps = |n: usize| {
            let prj = circuits(n, direct);
            let conns = crate::netlist::connections(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false));
            STEPS.with(|s| s.set(0));
            let drops = cable_drops(&prj, &conns);
            // Straight on a potential of several pages the drawing does not tell the connections of the cable.
            let right = |d: &CableDrop| if direct { d.untraced } else { d.current.is_some_and(|i| (i - 0.55).abs() < 0.001) };
            assert!(drops.len() == n && drops.iter().all(right), "{:?}", drops[0]);
            STEPS.with(Cell::get)
        };
        let (few, many) = (steps(10), steps(80));
        // Ten points on a common net have nine connections.
        assert!(few > 0 && many <= 9 * few, "{direct}: {few} steps for 10 circuits, {many} for 80");
    }
}

/// `n` pairs of cards behind a cable, both cards of a pair feeding both of the next: the ways to the last pair double
/// with every pair.
fn meshed(n: usize) -> Project {
    let mut prj = circuits(1, false);
    let card = |prj: &mut Project, i: usize, side: usize| {
        let (id, tag) = (prj.new_id(), format!("-B{i}.{side}"));
        let pins = prj.symbol("plcbox_do8").unwrap().pins.iter().map(|x| x.label.to_string()).collect();
        prj.devices.entry(tag.clone()).or_default().parts.push(PartRef { number: "CARD".into(), count: 1, ..Default::default() });
        // No two rows at the same height, so that no wire ends on another one.
        let pos = p(400.0 + 300.0 * i as f32, 100.0 + 410.0 * side as f32 + 7.0 * i as f32);
        prj.pages[0].symbols.push(SymbolInst { id, sym: "plcbox_do8".into(), pos, tag, pins, ..Default::default() });
        prj.pages[0].symbols.len() - 1
    };
    let mut before = vec![2];
    for i in 0..n {
        let pair = vec![card(&mut prj, i, 0), card(&mut prj, i, 1)];
        for (out, &to) in pair.iter().enumerate() {
            for &from in &before {
                let at = |s: usize, pin: &str| {
                    let s = &prj.pages[0].symbols[s];
                    prj.symbol(&s.sym).unwrap().pin_world(s.pins.iter().position(|x| x == pin).unwrap(), s.pos, s.rot, s.mirror)
                };
                let (a, b) = (at(from, ["1", "2"][out]), at(to, "L+"));
                let id = prj.new_id();
                prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
            }
        }
        before = pair;
    }
    prj
}

#[test]
fn the_work_grows_with_the_devices_not_with_the_ways_to_them() {
    let steps = |n: usize| {
        let prj = meshed(n);
        let conns = crate::netlist::connections(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false));
        STEPS.with(|s| s.set(0));
        cable_drops(&prj, &conns);
        STEPS.with(Cell::get)
    };
    // Few pairs: without the memory of the walk 12 of them already take far too long.
    let (few, many) = (steps(3), steps(12));
    assert!(few > 0 && many <= 8 * few, "{few} steps for 3 pairs of cards, {many} for 12");
}

#[test]
fn devices_that_feed_each_other_leave_no_load_out() {
    // The outputs of both cards of a pair are joined, so that each of them is met behind the other one.
    for n in 1..5 {
        let prj = meshed(n);
        let _kept = crate::ratings::keep_device_symbols(&prj);
        let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
        let conns = crate::netlist::connections(&prj, &nl, &open);
        let (joined, turned) = (Joined::new(&prj, &conns), fed_at_even(&prj, &nl));
        let search = Search::new(&prj, &conns, &joined, &turned, &nl, &open, None);
        let on: Vec<&Connection> = conns.iter().filter(|c| c.cable == "-W0").collect();
        let found = search.behind("-W0", &on);
        let mut tags: Vec<&str> = found.draws.iter().map(|d| d.tag).collect();
        tags.sort_unstable();
        // The first card, its valve and all cards of the pairs, each once.
        let mut all: Vec<String> = (0..n).flat_map(|i| [format!("-B{i}.0"), format!("-B{i}.1")]).chain(["-A0".into(), "-Y0".into()]).collect();
        all.sort_unstable();
        assert_eq!(tags, all, "{:?}", found.open);
    }
}

#[test]
fn the_fed_side_is_looked_for_on_the_page_not_on_the_net_of_all_pages() {
    let steps = |n: usize| {
        let prj = circuits(n, true);
        let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
        let conns = crate::netlist::connections(&prj, &nl, &open);
        let (joined, turned) = (Joined::new(&prj, &conns), fed_at_even(&prj, &nl));
        let search = Search::new(&prj, &conns, &joined, &turned, &nl, &open, None);
        STEPS.with(|s| s.set(0));
        let on: Vec<&Connection> = conns.iter().filter(|c| !c.cable.is_empty()).collect();
        on.iter().for_each(|c| _ = search.drawn_side(c));
        (on.len(), STEPS.with(Cell::get))
    };
    let ((a, few), (b, many)) = (steps(10), steps(80));
    // As much for each cable, however many pages have the potential.
    assert!(a > 0 && few > 0 && many * a <= few * b, "{few} steps for {a} cables, {many} for {b}");
}

#[test]
fn a_net_fed_by_many_supplies_is_walked_once() {
    let steps = |n: usize| {
        let mut prj = circuits(n, false);
        for c in 0..n {
            let pins = prj.symbol("psu").unwrap().pins.iter().map(|x| x.label.to_string()).collect();
            let def = prj.symbol("psu").unwrap();
            let plus = def.pins.iter().position(|x| x.label == "L+" || x.label == "+").unwrap();
            // Its plus on the connection point of the potential of the page.
            let pot = &prj.pages[c].symbols[0];
            let (at, own) = (prj.symbol(&pot.sym).unwrap().pin_world(0, pot.pos, pot.rot, pot.mirror), def.pin_world(plus, p(300.0, 200.0), 0, false));
            let id = prj.new_id();
            prj.pages[c].symbols.push(SymbolInst { id, sym: "psu".into(), pos: p(300.0, 200.0), tag: format!("-T{c}"), pins, ..Default::default() });
            let id = prj.new_id();
            prj.pages[c].wires.push(Wire { id, a: at, b: own, ..Default::default() });
        }
        let nl = Netlist::build(&prj, true);
        let plus = nl.nets.iter().find(|x| x.name == "+24V").unwrap();
        assert!(plus.pins.len() >= 3 * n, "{} points on +24V for {n} supplies", plus.pins.len());
        STEPS.with(|s| s.set(0));
        fed_at_even(&prj, &nl);
        STEPS.with(Cell::get)
    };
    let (few, many) = (steps(10), steps(80));
    assert!(few > 0 && many <= 9 * few, "{few} steps for 10 supplies, {many} for 80");
}

#[test]
fn a_motor_is_looked_up_once_not_in_all_symbols() {
    let steps = |n: usize| {
        let mut prj = Project::new_default();
        prj.parts.push(Part { number: "MOTOR".into(), functions: vec![FunctionTemplate::new(FnKind::Motor3, "")], current: "3 A".into(), ..Default::default() });
        prj.parts.push(Part { number: "SWITCH".into(), functions: vec![FunctionTemplate::new(FnKind::MotorProtection, "")], current: "2.5 - 4 A".into(), ..Default::default() });
        for c in 0..n {
            let x = 60.0 + 100.0 * c as f32;
            for (key, y, tag, part) in [("mps3", 60.0, format!("-Q{c}"), "SWITCH"), ("motor3", 160.0, format!("-M{c}"), "MOTOR")] {
                let id = prj.new_id();
                let pins = prj.symbol(key).unwrap().pins.iter().map(|x| x.label.to_string()).collect();
                prj.devices.entry(tag.clone()).or_default().parts.push(PartRef { number: part.into(), count: 1, ..Default::default() });
                prj.pages[0].symbols.push(SymbolInst { id, sym: key.into(), pos: p(x, y), tag, pins, ..Default::default() });
            }
            let at = |s: usize, pin: &str| {
                let s = &prj.pages[0].symbols[2 * c + s];
                prj.symbol(&s.sym).unwrap().pin_world(s.pins.iter().position(|x| x == pin).unwrap(), s.pos, s.rot, s.mirror)
            };
            let (a, b) = (at(0, "2"), at(1, "U1"));
            let id = prj.new_id();
            prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
        }
        let nl = Netlist::build(&prj, true);
        STEPS.with(|s| s.set(0));
        let found = motor_overloads(&prj, &nl);
        assert!(found.len() == n && found.iter().all(|o| o.motors.len() == 1), "{found:?}");
        let all = STEPS.with(Cell::get);
        all - count_fed(&prj, &nl)
    };
    let (few, many) = (steps(10), steps(80));
    assert!(few > 0 && many <= 9 * few, "{few} steps for 10 motors, {many} for 80");
}

/// The steps of [`fed_at_even`] alone.
fn count_fed(prj: &Project, nl: &Netlist) -> usize {
    let before = STEPS.with(Cell::get);
    fed_at_even(prj, nl);
    STEPS.with(Cell::get) - before
}

/// Which point of a supply is its output is told by its symbol, also by a copy of it in the project.
#[test]
fn copied_supplies_have_the_outputs_of_the_ones_they_are_copies_of() {
    let mut prj = Project::new_default();
    let mut other = Vec::new();
    for d in crate::symbols::library().iter().filter(|d| crate::parts::kind_of_symbol(d.key) == Some(FnKind::PowerSupply)) {
        let copy = crate::symlib::from_def(d, &prj.symbols);
        let key = copy.key.clone();
        prj.symbols.push(copy);
        let outputs = |key: &str| {
            let s = SymbolInst { id: 1, sym: key.into(), pins: d.pins.iter().map(|p| p.label.to_string()).collect(), ..Default::default() };
            (0..s.pins.len()).filter(|&i| super::supply_output(&prj, &s, i)).collect::<Vec<_>>()
        };
        if outputs(d.key) != outputs(&key) {
            other.push(d.key);
        }
    }
    assert!(other.is_empty(), "{other:?}");
}
