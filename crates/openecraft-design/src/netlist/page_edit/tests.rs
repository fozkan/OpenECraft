use super::*;
use crate::geom::p;

fn symbol(prj: &mut Project, sym: &str, pos: P, rot: u8, tag: &str) -> usize {
    let pins = crate::symbols::builtin(sym).unwrap().pins.iter().map(|x| x.label.to_string()).collect();
    let id = prj.new_id();
    prj.pages[0].symbols.push(SymbolInst { id, sym: sym.into(), pos, rot, tag: tag.into(), pins, ..Default::default() });
    prj.pages[0].symbols.len() - 1
}

fn wire(prj: &mut Project, a: P, b: P, cable: &str) {
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a, b, cable: cable.into(), ..Default::default() });
}

/// Where the first connection point of symbol `at` is.
fn first_pin(prj: &Project, at: usize) -> P {
    let s = &prj.pages[0].symbols[at];
    prj.symbol(&s.sym).unwrap().pin_world(0, s.pos, s.rot, s.mirror)
}

/// -K1 and -K2 joined by the two wires of -W1, and -K3 beside them.
fn project() -> Project {
    let mut prj = Project::default();
    for (x, tag) in [(60.0, "-K1"), (140.0, "-K2"), (220.0, "-K3")] {
        symbol(&mut prj, "coil", p(x, 70.0), 0, tag);
    }
    wire(&mut prj, p(60.0, 66.0), p(140.0, 66.0), "-W1");
    wire(&mut prj, p(60.0, 74.0), p(140.0, 74.0), "-W1");
    prj
}

/// [`same_connections`] of the first page after `edit`.
fn same(prj: &Project, edit: impl FnOnce(&mut Project)) -> bool {
    let mut now = prj.clone();
    edit(&mut now);
    same_connections(&now, &prj.pages[0], &now.pages[0])
}

/// -K2 at `x` with the ends of its wires.
fn move_second(prj: &mut Project, x: f32) {
    let page = &mut prj.pages[0];
    page.symbols[1].pos.x = x;
    page.wires[0].b.x = x;
    page.wires[1].b.x = x;
}

#[test]
fn a_move_that_keeps_the_wires_connected_keeps_the_connections() {
    let prj = project();
    assert!(same(&prj, |_| {}));
    assert!(same(&prj, |now| move_second(now, 150.0)));
    // Beside the cable: a symbol moved, and one wired.
    assert!(same(&prj, |now| now.pages[0].symbols[2].pos.x = 230.0));
    assert!(same(&prj, |now| wire(now, p(220.0, 66.0), p(220.0, 40.0), "")));
}

#[test]
fn an_edit_of_what_the_wires_of_a_cable_join_is_seen() {
    let prj = project();
    // Another order of the connection points, a symbol moved off its wires, a wire deleted, one reconnected.
    assert!(!same(&prj, |now| move_second(now, 20.0)));
    assert!(!same(&prj, |now| now.pages[0].symbols[1].pos.x = 150.0));
    assert!(!same(&prj, |now| drop(now.pages[0].wires.remove(0))));
    assert!(!same(&prj, |now| now.pages[0].wires[0].b = p(220.0, 66.0)));
    // A third device on the wires, another cable.
    assert!(!same(&prj, |now| wire(now, p(140.0, 66.0), p(220.0, 66.0), "")));
    assert!(!same(&prj, |now| now.pages[0].wires[0].set_cable("-W2")));
}

#[test]
fn a_cable_on_a_potential_looks_at_the_other_places_of_it() {
    let mut prj = project();
    let mut ends = Vec::new();
    for y in [66.0, 120.0] {
        let at = symbol(&mut prj, "pot_24", p(30.0, y), 3, "");
        prj.pages[0].symbols[at].label = "+24V".into();
        ends.push(first_pin(&prj, at));
    }
    // A device wired to the potential at another place: beside the cable, but on its net.
    let other = |now: &mut Project| {
        let device = symbol(now, "coil", p(90.0, 124.0), 0, "-K4");
        let pin = first_pin(now, device);
        wire(now, ends[1], pin, "");
    };
    assert!(same(&prj, other), "the potential is not on the cable yet");
    wire(&mut prj, ends[0], p(60.0, 66.0), "");
    assert!(!same(&prj, other));
    assert!(same(&prj, |now| move_second(now, 150.0)));
}

#[test]
fn a_page_with_drawn_targets_is_left_to_the_netlist_once_its_cable_moves() {
    let mut prj = project();
    prj.pages[0].values.set_use_drawn_wire_targets(true);
    assert!(same(&prj, |now| now.pages[0].symbols[2].pos.x = 230.0));
    assert!(!same(&prj, |now| move_second(now, 150.0)));
}

#[test]
fn an_id_there_twice_is_left_to_the_netlist() {
    let mut prj = project();
    prj.pages[0].symbols[2].id = prj.pages[0].symbols[0].id;
    assert!(!same(&prj, |_| {}));
}
