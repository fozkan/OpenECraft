use openecraft_analysis::checked_analysis;
use openecraft_core::cablegen::{self, Options, Outcome, Scope};
use openecraft_core::geom::p;
use openecraft_core::model::*;
use openecraft_core::netlist::{connections, Connection, Netlist};
use openecraft_core::testkit::Kit;
use openecraft_core::{cabledef, ops};
use std::collections::BTreeSet;

const MOTOR: &str = "+FIELD-M1";
const BRAKE: &str = "+FIELD-Y1";
const STRIP: &str = "+CAB-X1";

fn drawn(prj: &Project) -> Vec<Connection> {
    connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false))
}

fn run(prj: &mut Project, o: &Options) -> Outcome {
    let conns = drawn(prj);
    cablegen::generate(prj, &conns, o)
}

/// Four terminals of the strip -X1 above, wired straight down to a motor with its protective
/// conductor, and two more to a brake.
fn field() -> Project {
    let mut k = Kit::new();
    let motor = k.sym("motor3", 60.0, 150.0, MOTOR, "");
    let def = k.prj.symbol("motor3").unwrap();
    for (i, pin) in def.pins.iter().enumerate() {
        let at = def.pin_world(i, p(60.0, 150.0), 0, false);
        terminal(&mut k, at.x, at.y, (i + 1).to_string(), motor, pin.label.to_string());
    }
    let brake = k.sym("coil", 120.0, 150.0, BRAKE, "");
    let def = k.prj.symbol("coil").unwrap();
    // The terminal above the upper point, and one below the lower.
    for (i, pin) in def.pins.iter().enumerate() {
        let at = def.pin_world(i, p(120.0, 150.0), 0, false);
        let y = if at.y < 150.0 { at.y } else { at.y + 80.0 };
        terminal(&mut k, at.x, y, (i + 7).to_string(), brake, pin.label.to_string());
    }
    k.prj
}

fn terminal(k: &mut Kit, x: f32, y: f32, label: String, device: u64, pin: String) {
    let def = k.prj.symbol("term").unwrap();
    let below = y > 150.0;
    // The point of the terminal that faces the device.
    let i = (0..def.pins.len()).max_by(|a, b| { let v = |i: &usize| if below { -def.pins[*i].pos.y } else { def.pins[*i].pos.y }; v(a).total_cmp(&v(b)) }).unwrap();
    let pos = p(x - def.pins[i].pos.x, y - 40.0 - def.pins[i].pos.y);
    k.sym("term", pos.x, pos.y, STRIP, &label);
    let (from, to) = (def.pin_world(i, pos, 0, false), {
        let s = k.prj.pages[0].symbols.iter().find(|s| s.id == device).unwrap();
        let d = k.prj.symbol(&s.sym).unwrap();
        let j = d.pins.iter().position(|q| q.label == pin.as_str()).unwrap();
        d.pin_world(j, s.pos, 0, false)
    });
    let id = k.prj.new_id();
    k.prj.pages[0].wires.push(Wire { id, a: from, b: to, ..Default::default() });
}

fn generated(prj: &Project) -> Vec<&Cable> {
    prj.cables.iter().filter(|c| c.generated).collect()
}

fn definition_problems(prj: &Project) -> Vec<String> {
    let an = checked_analysis(prj);
    let of = ["cable_definitions", "cable_cores", "core_count_mismatch"];
    an.issues.iter().filter(|i| of.contains(&&*i.check)).map(|i| i.message()).chain(cabledef::problems(prj).iter().map(|i| i.message())).collect()
}

#[test]
fn a_motor_gets_one_cable_with_its_protective_conductor_on_the_green_yellow_core() {
    let mut prj = field();
    let out = run(&mut prj, &Options::default());
    assert_eq!(out.cables.len(), 2, "one per device: {out:?}");
    let motor = out.cables.iter().find(|c| c.to == MOTOR || c.from == MOTOR).unwrap();
    assert!(motor.new && motor.changed);
    let names: Vec<&str> = motor.cores.iter().map(|c| c.0.as_str()).collect();
    assert_eq!(names, ["1", "2", "3", "GNYE"], "in the order of the drawing, the protective conductor last");
    assert_eq!(motor.lines, 1, "one definition line crosses the wires side by side");
    // The connections read the cable and its cores.
    let conns = drawn(&prj);
    for (core, key) in &motor.cores {
        let c = conns.iter().find(|c| c.key == *key).unwrap();
        assert_eq!((&c.cable, &c.core), (&motor.tag, core));
    }
    let pe = conns.iter().find(|c| c.cable == motor.tag && c.core == "GNYE").unwrap();
    let s = &prj.pages[0].symbols[pe.a.sym];
    let t = &prj.pages[0].symbols[pe.b.sym];
    assert!([(s, pe.a.pin), (t, pe.b.pin)].iter().any(|(s, pin)| s.tag == MOTOR && s.pins[*pin] == "PE"));
    assert_eq!(definition_problems(&prj), Vec::<String>::new());
}

#[test]
fn a_second_run_leaves_one_set_of_generated_cables_and_no_manual_one_is_touched() {
    let mut prj = field();
    // The brake has a cable made by hand.
    let first = run(&mut prj, &Options::default());
    let by_hand = first.cables.iter().find(|c| c.to == BRAKE || c.from == BRAKE).unwrap().tag.clone();
    assert_eq!(cablegen::keep(&mut prj, Some(&BTreeSet::from([by_hand.clone()]))), (vec![by_hand.clone()], Vec::new()));
    let manual = (prj.cable(&by_hand).unwrap().clone(), prj.pages[0].cable_defs.iter().filter(|d| d.cable == by_hand).cloned().collect::<Vec<_>>());
    let motor = generated(&prj)[0].tag.clone();
    prj.cables.iter_mut().find(|c| c.tag == motor).unwrap().length = 12.0;

    let before = prj.clone();
    let again = run(&mut prj, &Options::default());
    assert!(again.cables.iter().all(|c| !c.changed) && again.removed.is_empty(), "{again:?}");
    assert!(prj == before, "the same settings change nothing");

    // Other settings: without lines, then with them again.
    let bare = run(&mut prj, &Options { draw: false, ..Default::default() });
    assert_eq!(bare.cables.iter().filter(|c| c.changed).count(), 1);
    assert!(!prj.pages[0].cable_defs.iter().any(|d| d.cable == motor) && !prj.pages[0].wires.iter().any(|w| w.cable == motor));
    run(&mut prj, &Options::default());
    assert_eq!(generated(&prj).iter().map(|c| (c.tag.as_str(), c.length)).collect::<Vec<_>>(), [(motor.as_str(), 12.0)], "one set, the length entered stays");
    assert_eq!(prj.pages[0].cable_defs.iter().filter(|d| d.cable == motor).count(), 1);
    assert_eq!((prj.cable(&by_hand).unwrap().clone(), prj.pages[0].cable_defs.iter().filter(|d| d.cable == by_hand).cloned().collect::<Vec<_>>()), manual);
    assert_eq!(definition_problems(&prj), Vec::<String>::new());
}

#[test]
fn a_wire_added_and_one_deleted_change_the_generated_cable() {
    let mut prj = field();
    run(&mut prj, &Options::default());
    let tag = drawn(&prj).iter().find(|c| c.core == "GNYE").unwrap().cable.clone();
    let at = prj.pages[0].wires.iter().position(|w| w.cable == tag).unwrap();
    let wire = prj.pages[0].wires.remove(at);
    let out = run(&mut prj, &Options::default());
    assert_eq!(out.cables.iter().find(|c| c.tag == tag).map(|c| (c.changed, c.cores.len())), Some((true, 3)));
    assert_eq!(prj.cable(&tag).unwrap().core_list().len(), 3, "without a part it has the cores it needs");
    prj.pages[0].wires.push(Wire { cable: String::new(), cable_ref: Default::default(), ..wire });
    let out = run(&mut prj, &Options::default());
    assert_eq!(out.cables.iter().find(|c| c.tag == tag).map(|c| (c.changed, c.cores.len(), c.lines)), Some((true, 4, 1)));
    // Nothing of the drawing left: the generated cables go.
    prj.pages[0].wires.clear();
    let out = run(&mut prj, &Options::default());
    assert_eq!((out.cables.len(), out.removed.len()), (0, 2));
    assert!(prj.cables.is_empty() && prj.pages[0].cable_defs.is_empty());
}

#[test]
fn the_scope_and_the_split_by_function_choose_the_cables() {
    let mut prj = field();
    let none = run(&mut prj.clone(), &Options { scope: Scope::Pages(BTreeSet::from([987_654])), ..Default::default() });
    assert!(none.cables.is_empty());
    let one = run(&mut prj.clone(), &Options { scope: Scope::Devices(BTreeSet::from([MOTOR.to_string()])), ..Default::default() });
    assert_eq!(one.cables.len(), 1);
    // The brake as a further symbol of the motor: with it on one cable, or on one of its own.
    for s in prj.pages[0].symbols.iter_mut().filter(|s| s.tag == BRAKE) {
        s.set_tag(MOTOR);
    }
    let together = run(&mut prj, &Options::default());
    assert_eq!(together.cables.iter().map(|c| c.cores.len()).collect::<Vec<_>>(), [6]);
    let apart = run(&mut prj, &Options { per_function: true, ..Default::default() });
    let mut sizes: Vec<usize> = apart.cables.iter().map(|c| c.cores.len()).collect();
    sizes.sort();
    assert_eq!(sizes, [2, 4]);
    let back = run(&mut prj, &Options::default());
    assert_eq!((back.cables.len(), back.removed.len(), generated(&prj).len()), (1, 1, 1));
    assert_eq!(definition_problems(&prj), Vec::<String>::new());
}

#[test]
fn generated_cables_are_deleted_and_a_released_page_keeps_its_own() {
    let mut prj = field();
    ops::add_cable(&mut prj, "");
    let manual = prj.cables[0].clone();
    run(&mut prj, &Options::default());
    prj.pages[0].locked = true;
    let (gone, stay) = cablegen::delete(&mut prj, None);
    assert_eq!((gone.len(), stay.len()), (0, 2));
    let before = prj.clone();
    assert_eq!(run(&mut prj, &Options { draw: false, ..Default::default() }).released.len(), 2);
    assert!(prj == before);
    prj.pages[0].locked = false;
    let (gone, _) = cablegen::delete(&mut prj, None);
    assert_eq!(gone.len(), 2);
    assert_eq!(prj.cables, [manual]);
    assert!(prj.pages[0].cable_defs.is_empty() && prj.pages[0].wires.iter().all(|w| w.cable.is_empty()));
}

/// A phase put on the green-yellow core by hand has its colour, but is no protective conductor: a
/// run that changes the cable gives the core to the protective one.
#[test]
fn a_phase_on_the_protective_core_is_not_taken_for_a_protective_conductor() {
    let mut prj = field();
    let first = run(&mut prj, &Options::default());
    let motor = first.cables.iter().find(|c| c.cores.len() == 4).unwrap().clone();
    let (phase, pe) = (motor.cores[0].1, motor.cores[3].1);
    // The protective conductor is taken off, the phase put on its core.
    for r in &mut prj.cables.iter_mut().find(|c| c.tag == motor.tag).unwrap().core_rows {
        r.connection = match r.name.as_str() { "1" => None, "GNYE" => Some(phase), _ => r.connection };
    }
    let conns = drawn(&prj);
    assert_eq!(conns.iter().find(|c| c.key == phase).unwrap().color, "GNYE");
    let out = run(&mut prj, &Options::default());
    let cores = &out.cables.iter().find(|c| c.tag == motor.tag).unwrap().cores;
    assert_eq!(cores.iter().find(|c| c.1 == pe).unwrap().0, "GNYE", "{cores:?}");
    assert_ne!(cores.iter().find(|c| c.1 == phase).unwrap().0, "GNYE");
}

/// The shield core of a part carries no other conductor, also where an earlier step put one there.
#[test]
fn no_conductor_is_on_the_shield_core_of_a_part() {
    let mut prj = field();
    let first = run(&mut prj, &Options::default());
    let brake = first.cables.iter().find(|c| c.cores.len() == 2).unwrap().clone();
    let keys = [brake.cores[0].1, brake.cores[1].1];
    let c = prj.cables.iter_mut().find(|c| c.tag == brake.tag).unwrap();
    (c.part, c.cores) = ("TEST.3".into(), "1 SH 2".into());
    c.core_rows[1].name = "SH".into();
    let out = run(&mut prj, &Options::default());
    let now = out.cables.iter().find(|c| c.tag == brake.tag).unwrap();
    assert!(now.changed);
    assert_eq!(now.cores.iter().map(|(core, key)| (core.as_str(), *key)).collect::<Vec<_>>(), [("1", keys[0]), ("2", keys[1])]);
}

/// The core of a connection that ends on a released page is part of the release: it gets no cable,
/// and a generated cable that carries it stays.
#[test]
fn connections_that_end_on_a_released_page_are_left_as_they_are() {
    let mut prj = field();
    // The terminals on a released page of their own.
    let strip: Vec<SymbolInst> = prj.pages[0].symbols.iter().filter(|s| s.tag == STRIP).cloned().collect();
    let conns = drawn(&prj);
    let made = run(&mut prj.clone(), &Options::default());
    let bare = prj.clone();
    let mut with_cables = prj.clone();
    run(&mut with_cables, &Options { draw: false, ..Default::default() });
    for p in [&mut prj, &mut with_cables] {
        let mut page = Page::default();
        (page.id, page.symbols, page.locked) = (p.new_id(), strip.clone(), true);
        p.pages[0].symbols.retain(|s| s.tag != STRIP);
        p.pages.push(page);
    }
    // The connections as they were drawn, their strip now on the second page.
    let moved: Vec<Connection> = conns.iter().cloned().map(|mut c| {
        for at in [&mut c.a, &mut c.b] {
            let id = bare.pages[at.page].symbols[at.sym].id;
            (at.page, at.sym) = prj.pages.iter().enumerate().find_map(|(i, pg)| Some((i, pg.symbols.iter().position(|s| s.id == id)?))).unwrap();
        }
        c
    }).collect();
    let before = prj.clone();
    let out = cablegen::generate(&mut prj, &moved, &Options::default());
    assert_eq!((out.cables.len(), out.held), (0, made.cables.iter().map(|c| c.cores.len()).sum()));
    assert!(prj == before);
    let (gone, stay) = cablegen::delete(&mut with_cables, None);
    assert_eq!((gone.len(), stay.len()), (0, 2));
    assert_eq!(cablegen::keep(&mut with_cables, None), (Vec::new(), stay));
}

/// The connections of a large net share its wires; comparing them wire by wire took 54 s here.
#[test]
fn a_large_project_is_looked_through_quickly() {
    let mut prj = openecraft_core::sample::bench_project(500, 1);
    let conns = drawn(&prj);
    let started = std::time::Instant::now();
    cablegen::generate(&mut prj, &conns, &Options::default());
    assert!(started.elapsed() < openecraft_base::timing::limit(std::time::Duration::from_secs(3)), "{:?}", started.elapsed());
}
