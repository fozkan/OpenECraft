use openecraft_core::cabledef;
use openecraft_core::core_rules::{apply, draw, plan, Misfit, Place};
use openecraft_core::geom::p;
use openecraft_core::model::*;
use openecraft_core::netlist::{connections, Connection, Netlist};
use openecraft_core::testkit::Kit;

const CABLE: &str = "-W1";

/// Terminals above a motor wired to U1, V1, W1 and PE, the wires on the cable -W1 whose rows put
/// them on `on` of the cores `cores`, in that order.
fn motor(cores: &str, cross_section: &str, on: [&str; 4]) -> Project {
    let mut k = Kit::new();
    let m = k.sym("motor3", 60.0, 150.0, "-M1", "");
    let def = k.prj.symbol("motor3").unwrap();
    k.cable(CABLE, cores, cross_section, 5.0);
    let mut wires = Vec::new();
    for (i, pin) in def.pins.iter().enumerate() {
        let x = def.pin_world(i, p(60.0, 150.0), 0, false).x;
        let t = k.sym("term", x, 60.0, "-X1", &(i + 1).to_string());
        let point = k.prj.pages[0].symbols.iter().find(|s| s.id == t).unwrap().pins[1].clone();
        wires.push((pin.label.to_string(), k.wire((t, &point), (m, pin.label))));
    }
    let mut prj = k.prj;
    let conns = drawn(&prj);
    for (label, core) in ["U1", "V1", "W1", "PE"].iter().zip(on) {
        let wire = wires.iter().find(|w| w.0 == *label).unwrap().1;
        let key = conns.iter().find(|c| c.wires.iter().any(|w| w.1 == wire)).unwrap().key;
        prj.pages[0].wires.iter_mut().find(|w| w.id == wire).unwrap().set_cable(CABLE);
        if !core.is_empty() {
            let id = prj.new_id();
            prj.cables[0].core_row_mut(core, || id).unwrap().connection = Some(key);
        }
    }
    prj
}

fn drawn(prj: &Project) -> Vec<Connection> {
    connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false))
}

/// The core of each point of the motor, as the connections read it.
fn cores(prj: &Project) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = drawn(prj).iter().filter(|c| c.cable == CABLE).map(|c| {
        let at = if prj.pages[0].symbols[c.a.sym].tag == "-M1" { c.a } else { c.b };
        (prj.pages[0].symbols[at.sym].pins[at.pin].clone(), c.core.clone())
    }).collect();
    v.sort();
    v
}

fn run(prj: &mut Project, keep: bool) -> Vec<Place> {
    let plan = plan(prj, &drawn(prj), CABLE, keep);
    apply(prj, CABLE, &plan);
    plan
}

fn pairs(list: [(&str, &str); 4]) -> Vec<(String, String)> {
    list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

fn wire(prj: &mut Project, x: usize) -> &mut Wire {
    &mut prj.pages[0].wires[x]
}

#[test]
fn a_protective_conductor_goes_to_the_protective_core_and_the_rest_stays() {
    let mut prj = motor("1 2 3 GNYE", "1.5 mm²", ["GNYE", "2", "3", "1"]);
    let done = run(&mut prj, true);
    assert_eq!(cores(&prj), pairs([("PE", "GNYE"), ("U1", "1"), ("V1", "2"), ("W1", "3")]));
    assert_eq!((done.iter().filter(|p| p.moves()).count(), done.iter().filter(|p| p.misfit.is_some()).count()), (2, 0));
    let before = prj.clone();
    assert!(run(&mut prj, true).iter().all(|p| !p.moves()) && prj == before, "a second run finds nothing");
}

/// F06.6: a definition point names the pair of its connection, which goes onto a core of it; one without a pair gives way.
#[test]
fn a_connection_goes_to_a_core_of_the_pair_its_point_names() {
    let mut prj = motor("1 2 3 4 GNYE", "1.5 mm²", ["1", "2", "3", "GNYE"]);
    // The index can count the cores of a pair: 2.1 and 2.2 are pair 2.
    prj.cables[0].set_pairs(["1", "1", "2.1", "2.2"]);
    let ask = |prj: &mut Project, x: usize, pair: &str| {
        let (id, w) = (prj.new_id(), prj.pages[0].wires[x].clone());
        prj.pages[0].conn_defs.push(ConnDef { id, line: w.id, pos: w.at_share(0.5), t: 0.5, pair: pair.into(), cable: CABLE.into(), ..Default::default() });
    };
    ask(&mut prj, 0, "2");
    ask(&mut prj, 1, "2.2");
    let issues = |prj: &Project| openecraft_analysis::checked_analysis(prj).issues.iter().filter(|i| i.message().contains("is not of pair 2")).count();
    assert!(openecraft_analysis::checked_analysis(&prj).issues.iter().all(|i| !i.message().contains("has only the core")));
    assert_eq!(issues(&prj), 2);
    let plan = run(&mut prj, true);
    assert!(plan.iter().all(|p| p.misfit.is_none()), "{plan:?}");
    let on = cores(&prj);
    let core = |pin: &str| on.iter().find(|c| c.0 == pin).unwrap().1.as_str();
    let mut pair = [core("U1"), core("V1")];
    pair.sort_unstable();
    assert_eq!((pair, core("PE")), (["3", "4"], "GNYE"));
    assert!(["1", "2"].contains(&core("W1")));
    assert_eq!(issues(&prj), 0);

    // A pair with no free core left, and one the cable does not have.
    ask(&mut prj, 2, "2");
    let at = |prj: &Project, plan: &[Place], x: usize| {
        let wire = prj.pages[0].wires[x].id;
        let key = drawn(prj).iter().find(|c| c.wires.iter().any(|w| w.1 == wire)).unwrap().key;
        plan.iter().find(|p| p.key == key).unwrap().clone()
    };
    let plan = run(&mut prj, true);
    assert_eq!(at(&prj, &plan, 2).misfit, Some(Misfit::NoneFree));
    prj.pages[0].conn_defs.last_mut().unwrap().pair = "7".into();
    let plan = run(&mut prj, true);
    let place = at(&prj, &plan, 2);
    assert_eq!((place.misfit, place.moves()), (Some(Misfit::Pair), false));
}

#[test]
fn a_protective_conductor_never_lands_on_another_core_nor_another_on_its() {
    // No protective core: the conductor stays where it is and is named, and none takes its core.
    let mut prj = motor("1 2 3 4 5", "1.5 mm²", ["", "2", "3", "1"]);
    let done = run(&mut prj, true);
    assert_eq!(cores(&prj), pairs([("PE", "1"), ("U1", "4"), ("V1", "2"), ("W1", "3")]));
    assert_eq!(done.iter().filter_map(|p| p.misfit).collect::<Vec<_>>(), [Misfit::Kind]);
    // Three conductors, two cores and a protective one: the third gets none.
    let mut prj = motor("1 2 GNYE", "1.5 mm²", ["1", "2", "", "GNYE"]);
    let done = run(&mut prj, false);
    assert_eq!(cores(&prj), pairs([("PE", "GNYE"), ("U1", "1"), ("V1", "2"), ("W1", "")]));
    assert_eq!(done.iter().filter_map(|p| p.misfit).collect::<Vec<_>>(), [Misfit::NoneFree]);
}

/// The done-when of F09.4: a core of 4 mm² takes a connection that states none, a core that
/// states none no connection of 4 mm².
#[test]
fn a_core_without_a_cross_section_is_no_answer_to_a_connection_that_asks_for_one() {
    let mut prj = motor("1 2 3 GNYE", "4 mm²", ["", "", "", ""]);
    assert!(run(&mut prj, true).iter().all(|p| p.misfit.is_none() && p.core.is_some()));
    let mut prj = motor("1 2 3 GNYE", "", ["1", "2", "3", "GNYE"]);
    wire(&mut prj, 0).cross_section = "4 mm²".into();
    let done = run(&mut prj, true);
    assert_eq!(done.iter().filter_map(|p| p.misfit).collect::<Vec<_>>(), [Misfit::CrossSection]);
    assert!(done.iter().all(|p| !p.moves()), "named, not moved");
    // Too thin is no better than unknown; one core of the cable that is thick enough is found.
    let id = prj.new_id();
    prj.cables[0].core_rows.iter_mut().find(|r| r.name == "1").unwrap().cross_section = "2.5 mm²".into();
    assert_eq!(run(&mut prj, true).iter().filter(|p| p.misfit.is_some()).count(), 1);
    prj.cables[0].core_row_mut("3", || id).unwrap().cross_section = "6 mm²".into();
    let done = run(&mut prj, true);
    assert!(done.iter().all(|p| p.misfit.is_none()), "{done:?}");
    assert_eq!(done.iter().filter(|p| p.moves()).count(), 2, "the one on core 3 gives way");
}

#[test]
fn the_colour_a_wire_states_finds_its_core_and_spares_stay_free() {
    let mut prj = motor("BN BK GY BU GNYE", "1.5 mm²", ["BN", "BK", "GY", "GNYE"]);
    wire(&mut prj, 0).color = "BU".into();
    let id = prj.new_id();
    prj.cables[0].core_row_mut("BU", || id).unwrap().spare = true;
    assert_eq!(run(&mut prj, true).iter().filter_map(|p| p.misfit).collect::<Vec<_>>(), [Misfit::NoneFree], "the blue core is reserved");
    prj.cables[0].core_row_mut("BU", || 0).unwrap().spare = false;
    assert!(run(&mut prj, true).iter().all(|p| p.misfit.is_none()));
    assert!(cores(&prj).iter().any(|c| c.1 == "BU"));
}

#[test]
fn all_cores_are_taken_in_the_order_of_the_drawing() {
    let mut prj = motor("1 2 3 GNYE", "1.5 mm²", ["3", "1", "2", "GNYE"]);
    assert!(run(&mut prj, true).iter().all(|p| !p.moves()), "all fit");
    run(&mut prj, false);
    assert_eq!(cores(&prj), pairs([("PE", "GNYE"), ("U1", "1"), ("V1", "2"), ("W1", "3")]));
}

/// The wires of [`motor`] on no cable, with the standard cable `cores`.
fn bare_motor(cores: &str) -> Project {
    let mut prj = motor("1", "", [""; 4]);
    prj.cables.clear();
    prj.pages[0].wires.iter_mut().for_each(|w| w.set_cable(""));
    let part = openecraft_core::parts::Part { number: "STD".into(), group: "Cables".into(), type_number: "T".into(), tech_data: format!("Cores: {cores}\nCross-section: 1.5 mm²"), ..Default::default() };
    prj.parts.push(part);
    prj.wire_settings.standard_cable = "STD".into();
    prj
}

fn across() -> [openecraft_core::geom::P; 2] {
    [p(0.0, 90.0), p(200.0, 90.0)]
}

/// F09.10: the protective conductor gets the protective core wherever it is, and cores left over are not taken.
#[test]
fn a_line_takes_the_fitting_cores_of_the_standard_cable() {
    let mut prj = bare_motor("GNYE BN BK GY BU");
    let id = draw(&mut prj, 0, across(), CABLE);
    assert_eq!(prj.pages[0].cable_defs.iter().find(|d| d.id == id).unwrap().cable, CABLE);
    assert_eq!(cores(&prj), pairs([("PE", "GNYE"), ("U1", "BN"), ("V1", "BK"), ("W1", "GY")]));
    let c = prj.cable(CABLE).unwrap();
    assert_eq!((c.core_list().join(" ").as_str(), c.cross_section.as_str(), c.part.as_str(), c.cable_type.as_str()), ("GNYE BN BK GY", "1.5 mm²", "", ""));
    assert!(cabledef::problems(&prj).is_empty());
}

/// F06.6: the cores bring their pairs along; one whose pair got no other connection is in none.
#[test]
fn the_cores_of_the_standard_cable_keep_their_pairs() {
    let drawn = |cores: &str, core_pairs: &str| {
        let mut prj = bare_motor(cores);
        prj.parts.iter_mut().filter(|p| p.number == "STD").for_each(|p| p.tech_data += &format!("\nCore pairs: {core_pairs}"));
        draw(&mut prj, 0, across(), CABLE);
        let c = prj.cable(CABLE).unwrap();
        c.core_list().iter().map(|n| (n.clone(), c.pair_of(n).to_string())).collect::<Vec<_>>()
    };
    let named = |list: &[(&str, &str)]| list.iter().map(|(c, p)| (c.to_string(), p.to_string())).collect::<Vec<_>>();
    assert_eq!(drawn("GNYE WH BN GN YE", "- 1 1 2 2"), named(&[("GNYE", ""), ("WH", "1"), ("BN", "1"), ("GN", "")]));
    assert_eq!(drawn("WH BN GN YE GNYE", "1 1 1"), named(&[("WH", "1"), ("BN", "1"), ("GN", "1"), ("GNYE", "")]));
}

/// Without a protective core the protective conductor stays without a core, and the check names the line.
#[test]
fn a_connection_the_standard_cable_has_no_core_for_stays_open() {
    let mut prj = bare_motor("BN BK GY BU");
    draw(&mut prj, 0, across(), CABLE);
    assert_eq!(cores(&prj).len(), 3);
    assert_eq!(cabledef::problems(&prj).len(), 1);
}

/// A line over wires of a cable is one of that cable and gives its free cores to the others.
#[test]
fn a_line_over_a_cable_joins_it() {
    let mut prj = motor("1 2 3 GNYE", "1.5 mm²", ["1", "2", "3", "GNYE"]);
    let parts = bare_motor("BN BK GY GNYE");
    (prj.parts, prj.wire_settings) = (parts.parts.clone(), parts.wire_settings.clone());
    let x = |prj: &Project, tag: &str| prj.pages[0].wires.iter().filter(|w| w.cable == tag).map(|w| w.id).max().unwrap();
    let last = x(&prj, CABLE);
    prj.pages[0].wires.iter_mut().filter(|w| w.id == last).for_each(|w| w.set_cable(""));
    let key = drawn(&prj).iter().find(|c| c.wires.iter().any(|w| w.1 == last)).unwrap().key;
    prj.cables[0].core_rows.iter_mut().filter(|r| r.connection == Some(key)).for_each(|r| r.connection = None);
    assert_eq!(cores(&prj).len(), 3);
    draw(&mut prj, 0, across(), "");
    assert_eq!((prj.cables.len(), cores(&prj).len(), prj.pages[0].cable_defs[0].cable.as_str()), (1, 4, CABLE));
}

/// Without a standard cable, or one that is not in the project, the cores are numbered.
#[test]
fn without_a_standard_cable_the_cores_are_numbered() {
    for set in ["", "GONE"] {
        let mut prj = bare_motor("BN BK GY GNYE");
        prj.wire_settings.standard_cable = set.into();
        draw(&mut prj, 0, across(), CABLE);
        assert_eq!(prj.cable(CABLE).unwrap().cores, "1 2 3 4");
    }
}
