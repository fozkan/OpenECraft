use super::*;
use crate::geom::p;

/// The net of symbols (`pot_24`, `intr`) with these labels, joined by wires.
fn joined(prj: &mut Project, symbols: &[(&str, &str)]) -> Net {
    prj.pages[0].symbols.clear();
    prj.pages[0].wires.clear();
    let mut first = None;
    for (i, (key, label)) in symbols.iter().enumerate() {
        let def = prj.symbol(key).unwrap();
        let pos = p(40.0 + 20.0 * i as f32, 100.0);
        let at = def.pin_world(0, pos, 0, false);
        let pins = def.pins.iter().map(|x| x.label.to_string()).collect();
        let (id, wire) = (prj.new_id(), prj.new_id());
        prj.pages[0].symbols.push(SymbolInst { id, sym: (*key).into(), pos, label: (*label).into(), pins, ..Default::default() });
        let a = *first.get_or_insert(at);
        if i > 0 {
            prj.pages[0].wires.push(Wire { id: wire, a, b: at, ..Default::default() });
        }
    }
    let nl = Netlist::build(prj, true);
    assert_eq!(nl.nets.len(), 1, "{symbols:?}");
    nl.nets[0].clone()
}

fn define(prj: &mut Project, name: &str, kind: PotentialKind, voltage: &str) {
    prj.potentials.push(PotentialDef { name: name.into(), kind, voltage: voltage.into(), ..Default::default() });
}

#[test]
fn interruption_points_of_different_potentials_are_a_short_circuit_and_keep_the_name_of_the_net() {
    let mut prj = Project::new_default();
    let mut short = |symbols: &[(&str, &str)]| {
        let net = joined(&mut prj, symbols);
        (net.name.clone(), short_name(&prj, &net), short_between(&prj, &net).map(|(a, b)| format!("{a}-{b}")))
    };
    assert_eq!(short(&[("intr", "+24V"), ("intr", "0V")]), ("+24V".into(), Some("+24V / 0V".into()), Some("+24V-0V".into())));
    assert_eq!(short(&[("pot_24", "+24V"), ("intr", "0V")]), ("+24V".into(), Some("+24V / 0V".into()), Some("+24V-0V".into())));
    assert_eq!(short(&[("intr", "L2"), ("intr", "L1")]).1, Some("L1 / L2".into()));
    assert_eq!(short(&[("intr", "PE"), ("intr", "L1")]).1, Some("L1 / PE".into()));
    assert_eq!(short(&[("intr", "+24V"), ("intr", "L1")]).1, Some("+24V / L1".into()));
    // Potential symbols keep their joined name; a signal between the points is not named.
    assert_eq!(short(&[("pot_l1", "L1"), ("pot_l2", "L2"), ("intr", "ENABLE")]), ("L1 / L2".into(), Some("L1 / L2".into()), Some("L1-L2".into())));
}

#[test]
fn signals_spellings_and_common_nets_are_no_short_circuit() {
    let mut prj = Project::new_default();
    define(&mut prj, "24V+", PotentialKind::DcPlus, "24 V DC");
    define(&mut prj, "L+", PotentialKind::DcPlus, "");
    define(&mut prj, "0V_T2", PotentialKind::DcMinus, "24 V DC");
    define(&mut prj, "PEN", PotentialKind::Pe, "");
    define(&mut prj, "2L1", PotentialKind::L, "230 V AC");
    define(&mut prj, "L", PotentialKind::L, "230 V AC");
    define(&mut prj, "START", PotentialKind::Signal, "24 V DC");
    for (a, b) in [("SIG_A", "SIG_B"), ("+24V", "ENABLE"), ("0V", "START"), ("+24V", "24V+"), ("+24V", "L+"), ("N", "PE"), ("N", "PEN"), ("0V", "PE"), ("0V", "0V_T2"), ("L1", "2L1"), ("L2", "L")] {
        let net = joined(&mut prj, &[("intr", a), ("intr", b)]);
        assert_eq!(short_name(&prj, &net), None, "{a} {b}");
        assert_eq!(net.name, a.min(b), "the first name stays");
    }
    // Potential symbols that share a net of the same level are none either.
    for (a, b) in [("N", "PE"), ("0V", "PE"), ("0V", "0V_T2"), ("+24V", "24V+")] {
        let net = joined(&mut prj, &[("pot_n", a), ("pot_pe", b)]);
        assert_eq!((net.name.clone(), short_name(&prj, &net)), (format!("{a} / {b}"), None));
        assert_eq!(common_name(&prj, &net), Some(if b == "PE" { "PE" } else { a }));
    }
    // One name at a symbol and at a point is one potential.
    assert_eq!(joined(&mut prj, &[("pot_24", "+24V"), ("intr", "+24V")]).labels, [("+24V".to_string(), true)]);
}

#[test]
fn common_nets_that_are_often_a_mistake_are_told_apart_from_the_usual_ones() {
    let mut prj = Project::new_default();
    define(&mut prj, "PEN", PotentialKind::Pe, "");
    define(&mut prj, "2N", PotentialKind::N, "");
    define(&mut prj, "2L1", PotentialKind::L, "230 V AC");
    define(&mut prj, "0V_T2", PotentialKind::DcMinus, "24 V DC");
    define(&mut prj, "24V_T2", PotentialKind::DcPlus, "24 V DC");
    let mut told = |names: &[&str]| {
        let symbols: Vec<(&str, &str)> = names.iter().map(|n| ("pot_n", *n)).collect();
        let net = joined(&mut prj, &symbols);
        doubtful_between(&prj, &net).is_some()
    };
    for names in [["N", "PE"], ["PE", "N"], ["0V", "N"], ["N", "2N"], ["0V", "0V_T2"], ["+24V", "24V_T2"]] {
        assert!(told(&names), "{names:?}");
    }
    // Usual, or a short circuit that is an error anyway.
    for names in [&["PE", "PEN"][..], &["N", "PEN"], &["N", "PE", "PEN"], &["0V", "PE"], &["0V", "0V_T2", "PE"], &["L1", "2L1"], &["+24V", "0V"]] {
        assert!(!told(names), "{names:?}");
    }
    // Interruption points alone never counted.
    let net = joined(&mut prj, &[("intr", "N"), ("intr", "PE")]);
    assert_eq!(doubtful_between(&prj, &net), None);
}

#[test]
fn a_minus_on_the_protective_conductor_is_grounded() {
    let mut prj = Project::new_default();
    define(&mut prj, "0V_T2", PotentialKind::DcMinus, "24 V DC");
    let mut grounded = |names: &[&str], symbol: &str| {
        let symbols: Vec<(&str, &str)> = names.iter().map(|n| (symbol, *n)).collect();
        let net = joined(&mut prj, &symbols);
        grounded_minus(&prj, &net).map(|(minus, pe)| (minus.to_string(), pe.to_string()))
    };
    assert_eq!(grounded(&["PE", "0V"], "pot_n"), Some(("0V".into(), "PE".into())));
    assert_eq!(grounded(&["0V", "0V_T2", "PE"], "pot_n"), Some(("0V".into(), "PE".into())));
    for names in [&["0V", "0V_T2"][..], &["N", "PE"], &["+24V", "PE"], &["0V", "+24V", "PE"]] {
        assert_eq!(grounded(names, "pot_n"), None, "{names:?}");
    }
    assert_eq!(grounded(&["0V", "PE"], "intr"), None);
}

/// The joined name `2L1 / L1` has no definition: the net is one of the mains all the same.
#[test]
fn a_net_of_two_names_of_one_phase_stays_fed() {
    let mut prj = Project::new_default();
    define(&mut prj, "2L1", PotentialKind::L, "230 V AC");
    let net = joined(&mut prj, &[("pot_l1", "L1"), ("pot_l1", "2L1")]);
    assert_eq!(short_name(&prj, &net), None);
    let nl = Netlist::build(&prj, true);
    assert_eq!(crate::electrical::mains(&prj, &nl).len(), 1);
}

#[test]
fn potential_symbols_no_definition_tells_apart_stay_a_short_circuit() {
    let mut prj = Project::new_default();
    prj.potentials.clear();
    let net = joined(&mut prj, &[("pot_24", "+24V"), ("pot_0v", "0V")]);
    assert_eq!(short_name(&prj, &net), Some("+24V / 0V".into()));
    // -15V beside its 0V may not pass as a common net.
    define(&mut prj, "-15V", PotentialKind::DcMinus, "15 V DC");
    define(&mut prj, "0V", PotentialKind::DcMinus, "15 V DC");
    let net = joined(&mut prj, &[("pot_24", "-15V"), ("pot_0v", "0V")]);
    assert_eq!(short_name(&prj, &net), Some("-15V / 0V".into()));
}

#[test]
fn a_potential_of_another_voltage_is_another_one() {
    let mut prj = Project::new_default();
    let mut short = |a: (PotentialKind, &str), b: (PotentialKind, &str)| {
        prj.potentials.clear();
        define(&mut prj, "A.L1", a.0, a.1);
        define(&mut prj, "B.L1", b.0, b.1);
        let net = joined(&mut prj, &[("intr", "A.L1"), ("intr", "B.L1")]);
        short_name(&prj, &net).is_some()
    };
    use PotentialKind::{DcPlus, L};
    assert!(short((DcPlus, "24 V DC"), (DcPlus, "48 V DC")));
    assert!(short((L, "690 V AC"), (L, "400 V AC")));
    assert!(short((L, "400 V AC"), (L, "24 V AC")));
    assert!(short((L, "230 V AC"), (DcPlus, "")));
    assert!(!short((L, "24 V DC"), (DcPlus, "24 V DC")));
    assert!(!short((L, "400 V AC"), (L, "230 V AC")));
    assert!(!short((L, "480 V AC"), (L, "277 V AC")));
    assert!(!short((L, "400 V AC"), (L, "")));
    assert_eq!([phase_of("L1"), phase_of("2L3"), phase_of("L1.2"), phase_of("L12"), phase_of("L")], [Some('1'), Some('3'), Some('1'), None, None]);
}

#[test]
fn potential_symbols_whose_definitions_lack_what_tells_them_apart_stay_a_short_circuit() {
    use PotentialKind::{DcPlus, L};
    let mut prj = Project::new_default();
    for (a, b) in [(("R", L, "400 V AC"), ("S", L, "400 V AC")), (("+24V", DcPlus, "24 V DC"), ("+48V", DcPlus, "")), (("L1", L, "400 V AC"), ("U", L, "400 V AC"))] {
        prj.potentials.clear();
        define(&mut prj, a.0, a.1, a.2);
        define(&mut prj, b.0, b.1, b.2);
        let net = joined(&mut prj, &[("pot_l1", a.0), ("pot_l2", b.0)]);
        assert_eq!(short_name(&prj, &net), Some(format!("{} / {}", a.0, b.0)));
        // Interruption points of such names may be one potential.
        let net = joined(&mut prj, &[("intr", a.0), ("intr", b.0)]);
        assert_eq!(short_name(&prj, &net), None, "{} {}", a.0, b.0);
    }
}

#[test]
fn a_negative_supply_is_a_short_circuit_with_a_plus_and_a_phase() {
    let mut prj = Project::new_default();
    define(&mut prj, "-24V", PotentialKind::DcMinus, "24 V DC");
    define(&mut prj, "-15V", PotentialKind::DcPlus, "15 V DC");
    define(&mut prj, "+15V", PotentialKind::DcPlus, "15 V DC");
    let mut short = |a: (&str, &str), b: (&str, &str)| {
        let net = joined(&mut prj, &[a, b]);
        short_name(&prj, &net)
    };
    assert_eq!(short(("intr", "+24V"), ("intr", "-24V")), Some("+24V / -24V".into()));
    assert_eq!(short(("pot_24", "+24V"), ("intr", "-24V")), Some("+24V / -24V".into()));
    assert_eq!(short(("intr", "-24V"), ("intr", "L1")), Some("-24V / L1".into()));
    assert_eq!(short(("intr", "-15V"), ("intr", "+15V")), Some("+15V / -15V".into()));
    // It may be the 0V of +24V.
    assert_eq!(short(("intr", "-24V"), ("intr", "0V")), None);
    assert_eq!(short(("pot_24", "-24V"), ("pot_0v", "0V")), Some("-24V / 0V".into()));
}
