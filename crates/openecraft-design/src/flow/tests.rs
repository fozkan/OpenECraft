use super::*;
use crate::routing;
use std::collections::BTreeSet;

fn sym(prj: &mut Project, key: &str, pos: P, rot: u8) -> u64 {
    let id = prj.new_id();
    let def = prj.symbol(key).unwrap();
    prj.pages[0].symbols.push(SymbolInst { id, sym: key.into(), pos, rot, pins: def.pins.iter().map(|x| x.label.to_string()).collect(), ..Default::default() });
    id
}

fn wire(prj: &mut Project, a: P, b: P) {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
}

fn turned(prj: &Project, key: &str, pos: P, rot: u8, mirror: bool) -> Option<u8> {
    let def = prj.symbol(key).unwrap();
    rotation(&prj.symbol_table(), &prj.pages[0], &def, &SymbolInst { sym: key.into(), pos, rot, mirror, ..Default::default() }, 0.01)
}

/// Where the outlet of a symbol placed so lies from its inlet, along the pipe.
fn leads(prj: &Project, key: &str, pos: P, rot: u8, mirror: bool) -> P {
    let def = prj.symbol(key).unwrap();
    let (i, o) = through(&def).unwrap();
    def.pin_world(o, pos, rot, mirror) - def.pin_world(i, pos, rot, mirror)
}

/// A pump delivering to the right, or to the left, into a pipe with a shut-off valve in it.
fn pipe(right: bool) -> Project {
    let mut prj = Project::default();
    let (from, k) = if right { (40.0, 1.0) } else { (360.0, -1.0) };
    sym(&mut prj, "pid_pump", p(from, 104.0), if right { 0 } else { 2 });
    let out = prj.pages[0].symbols[0].clone();
    let q = prj.symbol("pid_pump").unwrap().pin_world(1, out.pos, out.rot, false);
    let valve = p(q.x + 40.0 * k, q.y);
    wire(&mut prj, q, p(valve.x - 8.0 * k, q.y));
    sym(&mut prj, "pid_valve", valve, 0);
    wire(&mut prj, p(valve.x + 8.0 * k, q.y), p(valve.x + 168.0 * k, q.y));
    prj
}

#[test]
fn a_pump_on_a_pipe_turns_to_the_flow_through_the_valve_before_it() {
    for right in [true, false] {
        let prj = pipe(right);
        let w = prj.pages[0].wires[1].clone();
        let at = w.a + p((w.b.x - w.a.x) / 2.0, 0.0);
        for key in ["pid_pump", "fl_pump", "pid_check_valve"] {
            for (rot, mirror) in (0..4).flat_map(|r| [(r, false), (r, true)]) {
                let got = turned(&prj, key, at, rot, mirror).unwrap_or_else(|| panic!("{key} {rot} {mirror}"));
                assert_eq!(leads(&prj, key, at, got, mirror).x > 0.0, right, "{key} {rot} {mirror}");
            }
        }
    }
}

#[test]
fn the_end_that_takes_tells_the_flow_and_two_that_give_do_not() {
    // Drawn from right to left: the direction of the wire says nothing.
    let mut prj = Project::default();
    wire(&mut prj, p(200.0, 100.0), p(40.0, 100.0));
    let w = prj.pages[0].wires[0].clone();
    let at = p(120.0, 100.0);
    let flow = |prj: &Project| direction(&prj.symbol_table(), &prj.pages[0], &w, at);
    assert_eq!(flow(&prj), None);
    // The suction port of a pump on the right: the pipe leads to it.
    sym(&mut prj, "pid_pump", p(208.0, 100.0), 0);
    assert_eq!(flow(&prj), Some(p(1.0, 0.0)));
    // A supply on the left agrees; one on the pipe between the pump and the point does not.
    sym(&mut prj, "fl_source", p(40.0, 96.0), 0);
    assert_eq!(flow(&prj), Some(p(1.0, 0.0)));
    sym(&mut prj, "fl_source", p(160.0, 96.0), 0);
    assert_eq!(flow(&prj), None);
}

#[test]
fn without_a_flow_a_symbol_along_the_pipe_stays_and_one_across_turns() {
    let mut prj = Project::default();
    wire(&mut prj, p(40.0, 100.0), p(200.0, 100.0));
    let at = p(120.0, 100.0);
    assert_eq!((turned(&prj, "pid_valve", at, 0, false), turned(&prj, "pid_valve", at, 2, false)), (Some(0), Some(2)));
    assert_eq!(turned(&prj, "pid_valve", at, 1, false), Some(2));
    // Beside the pipe, a cylinder and a relay coil are not turned.
    assert_eq!(turned(&prj, "pid_valve", p(120.0, 112.0), 1, false), None);
    assert_eq!(turned(&prj, "fl_cylinder", p(120.0, 96.0), 0, false), None);
    assert_eq!(turned(&prj, "coil", at, 0, false), None);
}

#[test]
fn a_pump_put_on_a_pipe_is_joined_at_both_ports() {
    for mirror in [false, true] {
        let mut prj = Project::default();
        wire(&mut prj, p(40.0, 100.0), p(200.0, 100.0));
        let rot = turned(&prj, "pid_pump", p(120.0, 100.0), 0, mirror).unwrap();
        let id = sym(&mut prj, "pid_pump", p(120.0, 100.0), rot);
        prj.pages[0].symbols[0].mirror = mirror;
        assert_eq!(routing::insert_into_wires(&mut prj, 0, &BTreeSet::from([id])), 1);
        let def = prj.symbol("pid_pump").unwrap();
        let pg = &prj.pages[0];
        for i in 0..2 {
            let q = def.pin_world(i, p(120.0, 100.0), rot, mirror);
            assert!(pg.wires.iter().any(|w| w.a.same(q) || w.b.same(q)), "port {i}: {:?}", pg.wires);
        }
        assert_eq!(pg.wires.len(), 3, "both parts of the pipe and the step to the outlet");
        assert!(pg.wires.iter().all(|w| !w.contact_inside(p(120.0, 100.0))));
    }
}
