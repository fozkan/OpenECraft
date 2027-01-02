use openecraft_core::cable_selection::{apply, need, plan, Carried, Choices, Found, Lack, Need, Open, Range};
use openecraft_core::cablegen::{self, Options};
use openecraft_core::model::cable_selection::{CableChoice, CableSelection};
use openecraft_core::model::potentials::{PotentialDef, PotentialKind};
use openecraft_core::model::*;
use openecraft_core::netlist::{connections, Connection, Netlist};
use openecraft_core::parts::Part;
use openecraft_core::testkit::Kit;

fn part(prj: &mut Project, number: &str, cores: &str, section: &str, voltage: &str) {
    prj.parts.push(Part { number: number.into(), group: "Cables".into(), voltage: voltage.into(), tech_data: format!("Cores: {cores}\nCross-section: {section}"), ..Default::default() });
}

fn list(parts: &[(&str, f32)]) -> Vec<CableChoice> {
    parts.iter().map(|(part, max_voltage)| CableChoice { part: part.to_string(), max_voltage: *max_voltage }).collect()
}

fn find(prj: &Project, need: &Need, list: &[CableChoice]) -> Option<Found> {
    Choices::of(prj, list).find(need)
}

fn drawn(prj: &Project) -> Vec<Connection> {
    connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false))
}

fn number(prj: &Project, need: &Need, list: &[CableChoice]) -> Option<String> {
    find(prj, need, list).map(|f| f.part.number)
}

/// The done-when of F09.9: 7 cores and a spare one take the first part of the list with 8.
#[test]
fn seven_cores_and_a_spare_take_the_first_part_with_eight() {
    let mut prj = Project::new_default();
    for (n, cores) in [("SEVEN", "1 2 3 4 5 6 7"), ("TWELVE", "1 2 3 4 5 6 7 8 9 10 11 12"), ("EIGHT", "1 2 3 4 5 6 7 8")] {
        part(&mut prj, n, cores, "1.5 mm²", "");
    }
    let seven = Need { cores: 7, spares: 1, ..Default::default() };
    assert_eq!(number(&prj, &seven, &list(&[("SEVEN", 0.0), ("EIGHT", 0.0), ("TWELVE", 0.0)])).as_deref(), Some("EIGHT"));
    assert_eq!(number(&prj, &seven, &list(&[("SEVEN", 0.0), ("TWELVE", 0.0), ("EIGHT", 0.0)])).as_deref(), Some("TWELVE"), "the first of the list");
    assert_eq!(number(&prj, &Need { spares: 0, ..seven.clone() }, &list(&[("SEVEN", 0.0)])).as_deref(), Some("SEVEN"));
    assert_eq!(number(&prj, &seven, &list(&[("SEVEN", 0.0)])), None);
}

#[test]
fn a_protective_core_carries_no_other_conductor() {
    let mut prj = Project::new_default();
    part(&mut prj, "4G", "1 2 3 GNYE", "1.5 mm²", "");
    part(&mut prj, "4X", "1 2 3 4", "1.5 mm²", "");
    part(&mut prj, "5G", "1 2 3 4 GNYE", "1.5 mm²", "");
    let all = list(&[("4G", 0.0), ("4X", 0.0), ("5G", 0.0)]);
    let need = |cores, protective| Need { cores, protective, ..Default::default() };
    assert_eq!(number(&prj, &need(3, 1), &all).as_deref(), Some("4G"));
    assert_eq!(number(&prj, &need(4, 0), &all).as_deref(), Some("4X"));
    assert_eq!(number(&prj, &need(3, 0), &all).as_deref(), Some("4X"), "one without a protective core first");
    assert_eq!(number(&prj, &need(4, 0), &list(&[("4G", 0.0), ("5G", 0.0)])).as_deref(), Some("5G"), "else one with it, its core left free");
    assert_eq!(number(&prj, &need(3, 1), &list(&[("4X", 0.0)])), None);
}

#[test]
fn the_lowest_voltage_that_suffices_and_no_thinner_cable() {
    let mut prj = Project::new_default();
    for (n, cs) in [("V300", "1.5 mm²"), ("V1000", "1.5 mm²"), ("V500", "1.5 mm²"), ("THIN", "0.75 mm²")] {
        part(&mut prj, n, "1 2", cs, "");
    }
    let all = list(&[("V300", 300.0), ("V1000", 1000.0), ("V500", 500.0)]);
    let at = |v| Need { cores: 2, voltage: Some(v), cross_section: Some(1.5), ..Default::default() };
    assert_eq!(number(&prj, &at(300.0), &all).as_deref(), Some("V300"));
    assert_eq!(number(&prj, &at(400.0), &all).as_deref(), Some("V500"));
    assert_eq!(number(&prj, &at(1500.0), &all), None);
    assert_eq!(number(&prj, &at(24.0), &list(&[("THIN", 0.0)])), None);
    // What nobody states is named, never a pass.
    let open = find(&prj, &Need { cores: 2, ..Default::default() }, &all).unwrap().open;
    assert!(open.contains(&Open::Voltage) && open.contains(&Open::CrossSection));
    assert!(find(&prj, &at(300.0), &all).unwrap().open.is_empty());
}

/// Why no part fits is the first thing none of them has.
#[test]
fn what_no_part_has_is_named() {
    let mut prj = Project::new_default();
    part(&mut prj, "THIN", "1 2 3", "1.5 mm²", "450/750 V");
    part(&mut prj, "LOW", "1 2 3", "2.5 mm²", "300 V");
    let need = |cores, section, volts| Need { cores, cross_section: Some(section), voltage: Some(volts), ..Default::default() };
    let all = list(&[("THIN", 0.0), ("LOW", 0.0)]);
    let choices = Choices::of(&prj, &all);
    for (of, lack) in [(need(4, 1.5, 24.0), Lack::Cores), (need(3, 4.0, 24.0), Lack::CrossSection), (need(3, 2.5, 400.0), Lack::Voltage)] {
        assert!(choices.find(&of).is_none(), "{lack:?}");
        assert_eq!(choices.lack(&of), lack);
    }
    assert!(choices.find(&need(3, 2.5, 230.0)).is_some());
}

/// Three wires and a protective conductor from the terminals to a motor, on a generated cable.
fn motor() -> Project {
    let mut k = Kit::new();
    let m = k.sym("motor3", 60.0, 150.0, "+FIELD-M1", "");
    let def = k.prj.symbol("motor3").unwrap();
    for (i, pin) in def.pins.iter().enumerate() {
        let x = def.pin_world(i, openecraft_core::geom::p(60.0, 150.0), 0, false).x;
        let t = k.sym("term", x, 60.0, "+CAB-X1", &(i + 1).to_string());
        let point = k.prj.pages[0].symbols.iter().find(|s| s.id == t).unwrap().pins[1].clone();
        k.wire((t, &point), (m, pin.label));
    }
    let conns = drawn(&k.prj);
    cablegen::generate(&mut k.prj, &conns, &Options::default());
    k.prj
}

#[test]
fn a_run_gives_the_parts_and_the_cores_keep_their_conductors() {
    let mut prj = motor();
    part(&mut prj, "PE_FIRST", "GNYE BN BK GY BU", "1.5 mm²", "");
    let set = CableSelection { list: list(&[("PE_FIRST", 0.0)]), ..Default::default() };
    let conns = drawn(&prj);
    let tag = prj.cables[0].tag.clone();
    let wanted = need(&prj, &Carried::of(&prj, &conns), &prj.cables[0], 0, 0);
    assert_eq!((wanted.cores, wanted.protective), (3, 1));
    let run = plan(&prj, &conns, &set, &Range::default());
    assert_eq!(run.len(), 1);
    apply(&mut prj, &conns, &tag, &run[0].found.as_ref().unwrap().part);
    let conns = drawn(&prj);
    let on: Vec<&Connection> = conns.iter().filter(|c| c.cable == tag).collect();
    assert_eq!(on.len(), 4, "every connection has a core");
    for c in on {
        let pe = [c.a, c.b].iter().any(|p| prj.pages[p.page].symbols[p.sym].pins[p.pin] == "PE");
        assert_eq!(c.core == "GNYE", pe, "{}", c.core);
    }
    assert_eq!(prj.cables[0].part, "PE_FIRST");
    // Chosen by hand only: no run touches it; one made by hand is taken when asked for.
    prj.cables[0].manual_part = true;
    assert!(plan(&prj, &conns, &set, &Range { manual: true, ..Default::default() }).is_empty());
    (prj.cables[0].manual_part, prj.cables[0].generated) = (false, false);
    assert!(plan(&prj, &conns, &set, &Range::default()).is_empty());
    assert_eq!(plan(&prj, &conns, &set, &Range { manual: true, ..Default::default() }).len(), 1);
}

#[test]
fn the_need_takes_the_highest_voltage_and_the_spares_from_their_limit() {
    let mut prj = motor();
    let conns = drawn(&prj);
    let c = prj.cables[0].clone();
    let open = need(&prj, &Carried::of(&prj, &conns), &c, 2, 5);
    assert_eq!((open.spares, open.voltage, open.voltage_open), (0, None, true), "4 cores in use, spares from 5");
    assert_eq!(need(&prj, &Carried::of(&prj, &conns), &c, 2, 4).spares, 2);
    let names: Vec<String> = conns.iter().filter(|k| k.cable == c.tag).map(|k| k.net.clone()).collect();
    for (name, voltage) in names.iter().zip(["230 V AC", "400 V AC", "24 V DC", "24 V DC"]) {
        prj.potentials.push(PotentialDef { name: name.clone(), kind: PotentialKind::Other, voltage: voltage.into(), ..Default::default() });
    }
    let known = need(&prj, &Carried::of(&prj, &conns), &c, 0, 0);
    assert!(known.voltage.is_some_and(|v| v >= 230.0) && !known.voltage_open);
}

/// The insulation does not care for the polarity: -48 V needs a cable for 48 V.
#[test]
fn a_negative_potential_needs_a_cable_for_its_size() {
    let mut prj = motor();
    let conns = drawn(&prj);
    let c = prj.cables[0].clone();
    for name in conns.iter().filter(|k| k.cable == c.tag).map(|k| k.net.clone()).collect::<std::collections::BTreeSet<_>>() {
        prj.potentials.push(PotentialDef { name, kind: PotentialKind::Other, voltage: "-48 V DC".into(), ..Default::default() });
    }
    for (n, volts) in [("LOW", "24 V"), ("FIT", "60 V")] {
        part(&mut prj, n, "1 2 3 4 GNYE", "2.5 mm²", volts);
    }
    let need = need(&prj, &Carried::of(&prj, &conns), &c, 0, 0);
    assert_eq!((need.voltage, need.voltage_open), (Some(48.0), false));
    assert_eq!(number(&prj, &need, &list(&[("LOW", 0.0), ("FIT", 0.0)])).as_deref(), Some("FIT"));
}

/// A phase on the green-yellow core has its colour, but needs a core for a phase.
#[test]
fn a_phase_on_the_protective_core_counts_as_a_phase() {
    let mut prj = motor();
    let (phase, pe) = {
        let rows = &prj.cables[0].core_rows;
        let on = |name: &str| rows.iter().find(|r| r.name == name).unwrap().connection;
        (on("1"), on("GNYE"))
    };
    for r in &mut prj.cables[0].core_rows {
        r.connection = match r.name.as_str() { "1" => pe, "GNYE" => phase, _ => r.connection };
    }
    let conns = drawn(&prj);
    let wanted = need(&prj, &Carried::of(&prj, &conns), &prj.cables[0], 0, 0);
    assert_eq!((wanted.cores, wanted.protective), (3, 1));
    let part = Part { number: "4G".into(), group: "Cables".into(), tech_data: "Cores: 1 2 3 GNYE".into(), ..Default::default() };
    let tag = prj.cables[0].tag.clone();
    apply(&mut prj, &conns, &tag, &part);
    assert_eq!(prj.cables[0].core_row("GNYE").unwrap().connection, pe, "each is on its kind of core now");
}

/// The cores of the cable its connections are on.
fn on_cores(prj: &Project, tag: &str) -> Vec<String> {
    let mut v: Vec<String> = drawn(prj).iter().filter(|c| c.cable == tag).map(|c| c.core.clone()).collect();
    v.sort();
    v
}

/// `n` wires between terminals of two strips in different places.
fn strips(n: usize) -> Kit {
    let mut k = Kit::new();
    for i in 0..n {
        wire(&mut k, i);
    }
    k
}

fn wire(k: &mut Kit, i: usize) {
    let (x, label) = (60.0 + 20.0 * i as f32, (i + 1).to_string());
    let (a, b) = (k.sym("term", x, 60.0, "+CAB-X1", &label), k.sym("term", x, 150.0, "+FIELD-X2", &label));
    let pin = |k: &Kit, id: u64, i: usize| k.prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().pins[i].clone();
    let (from, to) = (pin(k, a, 1), pin(k, b, 0));
    k.wire((a, &from), (b, &to));
}

#[test]
fn a_shield_core_carries_no_conductor() {
    let mut k = strips(3);
    part(&mut k.prj, "TWO", "1 2 SH", "1.5 mm²", "");
    part(&mut k.prj, "THREE", "SH 1 2 3", "1.5 mm²", "");
    let conns = drawn(&k.prj);
    cablegen::generate(&mut k.prj, &conns, &Options::default());
    let conns = drawn(&k.prj);
    let wanted = need(&k.prj, &Carried::of(&k.prj, &conns), &k.prj.cables[0], 0, 0);
    assert_eq!((wanted.cores, wanted.shields), (3, 0));
    assert_eq!(number(&k.prj, &wanted, &list(&[("TWO", 0.0)])), None, "a shield is no conductor");
    let found = find(&k.prj, &wanted, &list(&[("TWO", 0.0), ("THREE", 0.0)])).unwrap();
    assert_eq!(found.part.number, "THREE");
    let tag = k.prj.cables[0].tag.clone();
    apply(&mut k.prj, &conns, &tag, &found.part);
    assert!(on_cores(&k.prj, &tag).iter().all(|core| core != "SH"), "{:?}", on_cores(&k.prj, &tag));
    // A shield asks for a shield core where the part has one, else for one more conductor.
    let shielded = Need { cores: 2, shields: 1, ..Default::default() };
    assert_eq!(number(&k.prj, &shielded, &list(&[("TWO", 0.0)])).as_deref(), Some("TWO"));
    part(&mut k.prj, "PLAIN", "1 2", "1.5 mm²", "");
    assert_eq!(number(&k.prj, &shielded, &list(&[("PLAIN", 0.0)])), None);
}

#[test]
fn a_further_run_leaves_the_shield_core_of_the_part_free() {
    let mut k = strips(2);
    part(&mut k.prj, "TWO", "1 2 SH", "1.5 mm²", "");
    let conns = drawn(&k.prj);
    cablegen::generate(&mut k.prj, &conns, &Options::default());
    let (tag, conns) = (k.prj.cables[0].tag.clone(), drawn(&k.prj));
    let two = k.prj.parts.iter().find(|p| p.number == "TWO").unwrap().clone();
    apply(&mut k.prj, &conns, &tag, &two);
    wire(&mut k, 2);
    let conns = drawn(&k.prj);
    cablegen::generate(&mut k.prj, &conns, &Options::default());
    let on = on_cores(&k.prj, &tag);
    assert_eq!(on.len(), 3);
    assert!(on.iter().all(|core| core != "SH"), "{on:?}");
}

/// A core whose connection is not drawn: nothing but the core says what it is.
#[test]
fn a_protective_conductor_between_symbols_not_drawn_stays_on_the_protective_core() {
    let mut k = strips(1);
    k.cable("-W1", "1 2 GNYE", "1.5 mm²", 5.0);
    part(&mut k.prj, "SEVEN", "1 2 3 4 5 6 GNYE", "1.5 mm²", "");
    let keys = ["90001:0-90002:0", "90003:0-90004:0", "90005:0-90006:0"].map(|t| t.parse().unwrap());
    for (core, key) in ["1", "2", "GNYE"].into_iter().zip(keys) {
        let id = k.prj.new_id();
        k.prj.cables[0].core_row_mut(core, || id).unwrap().connection = Some(key);
    }
    let conns = drawn(&k.prj);
    let run = plan(&k.prj, &conns, &CableSelection { list: list(&[("SEVEN", 0.0)]), ..Default::default() }, &Range { manual: true, ..Default::default() });
    let choice = run.iter().find(|c| c.tag == "-W1").unwrap();
    assert_eq!((choice.need.cores, choice.need.protective), (2, 1));
    apply(&mut k.prj, &conns, "-W1", &choice.found.as_ref().unwrap().part);
    assert_eq!(k.prj.cables[0].core_row("GNYE").unwrap().connection, Some(keys[2]));
}

/// "300/500 V" of a part is 500 V between two conductors.
#[test]
fn the_rated_voltage_of_a_part_is_compared() {
    let mut prj = Project::new_default();
    part(&mut prj, "CORD", "1 2", "1.5 mm²", "300/500 V");
    let at = |v| Need { cores: 2, voltage: Some(v), cross_section: Some(1.5), ..Default::default() };
    assert!(find(&prj, &at(400.0), &list(&[("CORD", 0.0)])).unwrap().open.is_empty());
    assert_eq!(number(&prj, &at(690.0), &list(&[("CORD", 0.0)])), None);
}

/// Cores the wires name by themselves, as a definition line leaves them on wires several connections share.
#[test]
fn cores_named_by_the_wires_follow_their_kind_too() {
    let mut k = strips(4);
    k.cable("-W1", "1 2 3 4 5 6", "1.5 mm²", 5.0);
    // The fourth wire is the protective conductor and on a core the part does not have.
    for (w, core) in k.prj.pages[0].wires.iter_mut().zip(["2", "3", "4", "6"]) {
        w.set_cable("-W1");
        w.core = core.into();
        if core == "6" {
            w.color = "GNYE".into();
        }
    }
    let tag = "-W1";
    part(&mut k.prj, "FOUR", "BN BK GY GNYE", "1.5 mm²", "");
    let four = k.prj.parts.iter().find(|p| p.number == "FOUR").unwrap().clone();
    let conns = drawn(&k.prj);
    apply(&mut k.prj, &conns, tag, &four);
    let mut cores: Vec<&str> = k.prj.pages[0].wires.iter().map(|w| w.core.as_str()).collect();
    assert_eq!(cores.pop(), Some("GNYE"));
    cores.sort_unstable();
    assert_eq!(cores, ["BK", "BN", "GY"]);
}

/// A wire that leads nowhere has a core too: a part without one for it is too small, and there would be no
/// free core left to sort a protective conductor onto.
#[test]
fn a_core_only_a_wire_names_is_in_use() {
    let mut k = strips(4);
    k.cable("-W1", "1 2 3 4 5 6", "1.5 mm²", 5.0);
    let id = k.prj.new_id();
    k.prj.pages[0].wires.push(Wire { id, a: openecraft_core::geom::p(200.0, 200.0), b: openecraft_core::geom::p(240.0, 200.0), ..Default::default() });
    for (w, core) in k.prj.pages[0].wires.iter_mut().zip(["1", "2", "3", "6", "4"]) {
        w.set_cable("-W1");
        w.core = core.into();
        if core == "6" {
            w.color = "GNYE".into();
        }
    }
    part(&mut k.prj, "FOUR", "BN BK GY GNYE", "1.5 mm²", "");
    part(&mut k.prj, "FIVE", "BN BK GY BU GNYE", "1.5 mm²", "");
    let conns = drawn(&k.prj);
    let needs = need(&k.prj, &Carried::of(&k.prj, &conns), &k.prj.cables[0], 0, 0);
    assert_eq!((needs.cores, needs.protective), (4, 1));
    let found = find(&k.prj, &needs, &list(&[("FOUR", 0.0), ("FIVE", 0.0)])).unwrap().part;
    assert_eq!(found.number, "FIVE");
    apply(&mut k.prj, &conns, "-W1", &found);
    let cores: Vec<&str> = k.prj.pages[0].wires.iter().map(|w| w.core.as_str()).collect();
    assert_eq!(cores[3], "GNYE");
    assert!(cores.iter().all(|c| ["BN", "BK", "GY", "BU", "GNYE"].contains(c)) && cores.iter().filter(|c| **c == "GNYE").count() == 1, "{cores:?}");
}
