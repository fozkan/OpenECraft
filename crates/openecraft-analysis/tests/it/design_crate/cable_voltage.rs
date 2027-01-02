use openecraft_core::cable_voltage::{cables, problems, rating, CableVoltage, Status, PROPERTY};
use openecraft_core::issue::Severity;
use openecraft_core::model::potentials::{PotentialDef, PotentialKind};
use openecraft_core::model::*;
use openecraft_core::netlist::{connections, Connection, Netlist};
use openecraft_core::parts::Part;
use openecraft_core::testkit::Kit;

/// A cable -W1 with a core on each of the potentials `names`; `volts`: what their definitions state.
fn cable(names: &[&str], volts: &str) -> Project {
    let mut k = Kit::new();
    let cores: Vec<String> = (1..=names.len()).map(|n| n.to_string()).collect();
    for (i, name) in names.iter().enumerate() {
        let x = 60.0 + 30.0 * i as f32;
        let (pot, term) = (k.sym("pot_l1", x, 40.0, "", name), k.sym("term", x, 60.0, "-X1", &cores[i]));
        let load = k.sym("term", x, 160.0, "-X2", &cores[i]);
        for t in k.prj.pages[0].symbols.iter_mut().filter(|s| s.id == term || s.id == load) {
            t.pins = vec!["in".into(), "out".into()];
        }
        k.wire((pot, ""), (term, "in"));
        k.core((term, "out"), (load, "in"), "-W1", &cores[i]);
    }
    k.cable("-W1", &cores.join(" "), "1.5 mm²", 10.0);
    for name in names {
        k.prj.potentials.retain(|d| d.name != *name);
        k.prj.potentials.push(PotentialDef { name: name.to_string(), kind: PotentialKind::L, voltage: volts.into(), ..Default::default() });
    }
    k.prj
}

fn drawn(prj: &Project) -> Vec<Connection> {
    connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false))
}

fn rated(mut prj: Project, volts: &str) -> CableVoltage {
    prj.cables[0].values.insert(PROPERTY.into(), volts.into());
    cables(&prj, &drawn(&prj)).remove(0)
}

#[test]
fn a_cable_is_compared_with_the_voltage_of_its_potentials() {
    let prj = cable(&["L1", "L2"], "400 V AC");
    let c = rated(prj.clone(), "300/500 V");
    assert_eq!((c.rated, c.carried.stated, c.carried.between, c.carried.connections, c.status()), (Some(500.0), Some(400.0), Some(400.0), 2, Status::Pass));
    assert_eq!(rated(prj.clone(), "300 V").status(), Status::Fail);
    // Missing data is no pass: no rated voltage, one that cannot be read.
    assert_eq!(rated(prj.clone(), "").status(), Status::NotVerified);
    assert_eq!(rated(prj, "high").status(), Status::NotVerified);
    // A potential without a voltage.
    let mut open = cable(&["L1", "L2"], "400 V AC");
    open.potentials.iter_mut().find(|d| d.name == "L2").unwrap().voltage.clear();
    let c = rated(open.clone(), "300/500 V");
    assert_eq!((c.carried.open, c.status()), (1, Status::NotVerified));
    assert_eq!(rated(open, "300 V").status(), Status::Fail, "what is known is too much already");
}

/// 230 V of two phases may be that to earth: 400 V between them.
#[test]
fn two_phases_may_have_a_higher_voltage_between_them() {
    let two = cable(&["L1", "L2"], "230 V AC");
    assert_eq!(rated(two.clone(), "300 V").status(), Status::NotVerified);
    assert_eq!(rated(two.clone(), "300/500 V").status(), Status::Pass);
    assert_eq!(rated(two, "60 V").status(), Status::Fail);
    assert_eq!(rated(cable(&["L1"], "230 V AC"), "300 V").status(), Status::Pass, "one phase alone");
    assert_eq!(rated(cable(&["L1", "2L1"], "230 V AC"), "300 V").status(), Status::Pass, "the same phase twice");
}

#[test]
fn the_neutral_and_protective_conductors_need_no_voltage() {
    let mut prj = cable(&["L1", "N", "PE"], "230 V AC");
    for (name, kind) in [("N", PotentialKind::N), ("PE", PotentialKind::Pe)] {
        let d = prj.potentials.iter_mut().find(|d| d.name == name).unwrap();
        (d.kind, d.voltage) = (kind, String::new());
    }
    let c = rated(prj, "300/300 V");
    assert_eq!((c.carried.open, c.status()), (0, Status::Pass));
}

#[test]
fn the_part_gives_the_rated_voltage_where_none_is_entered() {
    let mut prj = cable(&["L1"], "400 V AC");
    let part = |number: &str, voltage: &str| Part { number: number.into(), group: "Cables".into(), voltage: voltage.into(), ..Default::default() };
    prj.parts.push(part("P1", "300/500 V"));
    prj.cables[0].part = "P1".into();
    assert_eq!(rating(&prj, &prj.cables[0]), ("300/500 V", true));
    assert_eq!(cables(&prj, &drawn(&prj))[0].status(), Status::Pass);
    prj.cables[0].values.insert(PROPERTY.into(), "48 V".into());
    assert_eq!(rating(&prj, &prj.cables[0]), ("48 V", false));
    openecraft_core::ops::apply_cable_part(&mut prj.cables[0], &part("P1", "300/500 V"));
    assert_eq!(rating(&prj, &prj.cables[0]), ("48 V", false), "the same part again");
    // Another part: its voltage counts, not the one entered for the cable before.
    openecraft_core::ops::apply_cable_part(&mut prj.cables[0], &part("P2", ""));
    assert!(prj.cables[0].values.contains_key(PROPERTY), "the part states none");
    openecraft_core::ops::apply_cable_part(&mut prj.cables[0], &part("P1", "300/500 V"));
    assert_eq!(rating(&prj, &prj.cables[0]), ("300/500 V", true));
}

#[test]
fn the_check_reports_a_voltage_too_high_and_what_it_cannot_compare() {
    let mut prj = cable(&["L1"], "400 V AC");
    let found = |prj: &Project| -> Vec<(Severity, String)> { problems(prj, &drawn(prj)).iter().map(|i| (i.severity, i.message())).collect() };
    let open = found(&prj);
    assert!(open.len() == 1 && open[0].0 == Severity::Info && open[0].1.ends_with(": -W1"), "{open:?}");
    prj.cables[0].values.insert(PROPERTY.into(), "300 V".into());
    assert_eq!(found(&prj), [(Severity::Error, "-W1: rated voltage 300 V, its connections carry 400 V".to_string())]);
    assert!(problems(&prj, &drawn(&prj))[0].target.is_some());
    prj.cables[0].values.insert(PROPERTY.into(), "300/500 V".into());
    assert!(found(&prj).is_empty());
    // A cable without a connection carries nothing.
    prj.cables.push(Cable { id: 900, tag: "-W9".into(), ..Default::default() });
    assert!(found(&prj).is_empty());
}
