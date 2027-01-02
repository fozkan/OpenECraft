use openecraft_core::sizing::*;

use openecraft_core::model::*;
use openecraft_core::netlist::Netlist;
use openecraft_core::parts::FnKind;
use openecraft_core::issue::Severity;
use openecraft_core::geom::p;
use openecraft_core::testkit::Kit;
use crate::design_crate::sizing::{assign, circuit, sym, wire};

#[test]
fn voltage_drop_of_a_motor_cable() {
    let mut prj = Project::new_default();
    for (i, x) in [100.0, 108.0, 116.0].into_iter().enumerate() {
        sym(&mut prj, "term", x, 100.0, "-X1", &(i + 1).to_string());
        wire(&mut prj, x, 104.0, x, 196.0, "");
        prj.pages[0].wires.last_mut().unwrap().cable = "-W1".into();
        prj.pages[0].wires.last_mut().unwrap().core = ["BN", "BK", "GY"][i].into();
    }
    sym(&mut prj, "motor3", 100.0, 200.0, "-M1", "");
    assign(&mut prj, "-M1", "ACME.MOT", FnKind::Motor3, "U1 V1 W1 PE", "1.9 A", "400 V");
    prj.cables.push(Cable { id: 900, tag: "-W1".into(), cores: "BN BK GY GNYE".into(), cross_section: "1.5 mm²".into(), length: 50.0, ..Default::default() });
    let an = openecraft_analysis::checked_analysis(&prj);
    let d = cable_drops(&prj, &an.connections);
    assert_eq!(d.len(), 1);
    let d = &d[0];
    assert_eq!((d.load.as_str(), d.current, d.voltage, d.three_phase), ("-M1", Some(1.9), Some(400.0), true));
    let du = 3f32.sqrt() * 1.9 * 50.0 * 0.0225 / 1.5;
    let (v, pct) = d.drop.unwrap();
    assert!((v - du).abs() < 1e-3 && (pct - du / 4.0).abs() < 1e-3);
    assert_eq!(d.ampacity, Some(13.5));
    assert!(!an.issues.iter().any(|i| i.message().contains("voltage drop")));
    assert_eq!(an.report(&prj, ReportKind::CableSizing).unwrap().rows.len(), 1);

    // 500 m of 1.5 mm² is too much.
    prj.cables[0].length = 500.0;
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(an.issues.iter().any(|i| i.severity == Severity::Warning && i.message().starts_with("-W1: voltage drop")));
}

#[test]
fn wires_behind_a_breaker_and_its_contacts_must_carry_its_current() {
    let (prj, _, load) = circuit("2.5 mm²", "1.5 mm²", "16 A");
    let nl = Netlist::build(&prj, true);
    let open = Netlist::build(&prj, false);
    let o = overloads(&prj, &nl, &open);
    assert_eq!(o.len(), 1, "{o:?}");
    assert_eq!((o[0].device.as_str(), o[0].rated, o[0].ampacity, o[0].target.1), ("-F1", 16.0, 13.5, load));
    let an = openecraft_analysis::checked_analysis(&prj);
    assert!(an.issues.iter().any(|i| i.severity == Severity::Error && i.message() == "Cross-section 1.5 mm² carries 13.5 A, less than the 16 A of -F1"));
    // A smaller breaker protects them.
    let (prj, _, _) = circuit("2.5 mm²", "1.5 mm²", "10 A");
    assert!(overloads(&prj, &Netlist::build(&prj, true), &Netlist::build(&prj, false)).is_empty());
}

/// L1 → -F1 → contactor -K1 → overload relay -F2 → motor -M1, one phase.
fn starter(breaker: &str, relay: &str, motor: &str, cross_section: &str) -> Kit {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let f1 = k.sym("cb1", 100.0, 40.0, "-F1", "");
    let k1 = k.sym("main1", 100.0, 60.0, "-K1", "");
    let f2 = k.sym("ol3", 100.0, 80.0, "-F2", "");
    let m1 = k.sym("motor3", 100.0, 110.0, "-M1", "");
    k.wire((l1, ""), (f1, "1"));
    for (a, b) in [((f1, "2"), (k1, "1")), ((k1, "2"), (f2, "1")), ((f2, "2"), (m1, "U1"))] {
        k.wire(a, b);
        k.prj.pages[0].wires.last_mut().unwrap().cross_section = cross_section.into();
    }
    k.part("-F1", FnKind::Breaker1, "1 2", |p| {
        p.current = breaker.into();
        p.tech_data = "Characteristic: C\nBreaking capacity: 10 kA\nLet-through energy: 0.1 kA: 5000; 10 kA: 28000".into();
    });
    k.part("-F2", FnKind::Overload, "1 2 3 4 5 6", |p| p.current = relay.into());
    k.part("-M1", FnKind::Motor3, "U1 V1 W1 PE", |p| p.current = motor.into());
    k
}

pub(crate) fn errors(k: &Kit) -> Vec<String> {
    let issues = openecraft_analysis::checked_analysis(&k.prj).issues;
    issues.into_iter().filter(|i| i.severity == Severity::Error && (i.check == "cable_sizing" || i.check == "short_circuit")).map(|i| i.message()).collect()
}

#[test]
fn an_overload_relay_protects_the_wires_before_and_behind_it() {
    // 1.5 mm² carries 13.5 A: enough for the setting of 12 A, not for the breaker of 35 A.
    let k = starter("35 A", "9 - 12 A", "11 A", "1.5 mm²");
    assert_eq!(errors(&k), Vec::<String>::new());
    // Without the relay's setting it is not known; set higher than the wires carry it is wrong.
    let nl = |k: &Kit| (Netlist::build(&k.prj, true), Netlist::build(&k.prj, false));
    let unset = starter("35 A", "", "11 A", "1.5 mm²");
    let (bridged, open) = nl(&unset);
    assert!(unverified(&unset.prj, &bridged, &open).iter().any(|u| u.0.text().starts_with("-F1: not verified, no setting of the overload relay")));
    let high = starter("35 A", "16 - 24 A", "20 A", "1.5 mm²");
    let (bridged, open) = nl(&high);
    let found = overloads(&high.prj, &bridged, &open);
    assert!(found.iter().any(|o| o.rated == 24.0) && found.iter().any(|o| o.rated == 35.0), "{found:?}");
}

/// The kit with the devices of the symbol `key` drawn with a copy of it in the project; `told`: the copy says what it is
/// a copy of.
fn copied(mut k: Kit, key: &str, told: bool) -> Kit {
    let mut own = openecraft_core::symlib::from_def(&k.prj.symbol(key).unwrap(), &k.prj.symbols);
    if !told {
        own.based_on.clear();
        own.function_kind = None;
    }
    k.prj.pages[0].symbols.iter_mut().filter(|s| s.sym == key).for_each(|s| s.sym.clone_from(&own.key));
    k.prj.symbols.push(own);
    k
}

/// The devices whose kind nothing tells.
fn of_unknown_kind(k: &Kit) -> Vec<String> {
    let issues = openecraft_analysis::checked_analysis(&k.prj).issues;
    issues.iter().filter(|i| i.key().is_some_and(|k| k.contains("tells what kind of device it is"))).map(|i| i.message().split(':').next().unwrap().to_string()).collect()
}

#[test]
fn a_motor_drawn_with_a_copied_symbol_is_protected_alike() {
    // The relay can only be set above the current of the motor.
    let k = || starter("63 A", "25 - 40 A", "4.8 A", "10 mm²");
    let found = errors(&k());
    assert!(found.iter().any(|e| e.contains("-M1")), "{found:?}");
    assert_eq!(errors(&copied(k(), "motor3", true)), found);
}

#[test]
fn a_breaker_drawn_with_a_copied_symbol_protects_alike() {
    // 0.75 mm² does not withstand what the breaker lets through.
    let k = || starter("35 A", "2.8 - 4 A", "3.5 A", "0.75 mm²");
    let found = errors(&k());
    assert!(found.iter().any(|e| e.contains("-F1")), "{found:?}");
    assert_eq!(errors(&copied(k(), "cb1", true)), found);
}

#[test]
fn an_overload_relay_drawn_with_a_copied_symbol_protects_alike() {
    // Its setting is above what the wires behind it carry.
    let k = || starter("35 A", "16 - 24 A", "20 A", "1.5 mm²");
    let found = errors(&k());
    assert!(found.iter().any(|e| e.contains("24 A")), "{found:?}");
    assert_eq!(errors(&copied(k(), "ol3", true)), found);
}

#[test]
fn a_device_whose_kind_nothing_tells_is_named_as_not_verified() {
    let k = || starter("35 A", "9 - 12 A", "11 A", "1.5 mm²");
    assert_eq!(of_unknown_kind(&k()), Vec::<String>::new());
    // Told by the symbol it is a copy of, not told by a drawing of its own: the walks stop at the breaker.
    for (key, tag) in [("motor3", "-M1"), ("cb1", "-F1"), ("ol3", "-F2")] {
        assert_eq!(of_unknown_kind(&copied(k(), key, true)), Vec::<String>::new(), "{key}");
        assert_eq!(of_unknown_kind(&copied(k(), key, false)), [tag], "{key}");
    }
    // The definition of its function tells it, and that it is none of the kinds.
    let breaker = |def: &str| {
        let mut k = copied(k(), "cb1", false);
        k.prj.pages[0].symbols.iter_mut().find(|s| s.tag == "-F1").unwrap().function_def = def.into();
        k
    };
    let defs = openecraft_core::functions::all(&k().prj).filter(|d| matches!(d.kind, FnKind::Breaker1 | FnKind::Generic)).map(|d| d.key.clone()).collect::<Vec<_>>();
    assert!(defs.len() > 1);
    for def in defs {
        assert_eq!(of_unknown_kind(&breaker(&def)), Vec::<String>::new(), "{def}");
    }
    // Nothing feeds it.
    let mut unfed = copied(k(), "cb1", false);
    unfed.prj.pages[0].symbols.retain(|s| s.sym != "pot_l1");
    assert_eq!(of_unknown_kind(&unfed), Vec::<String>::new());
}

#[test]
fn devices_drawn_with_symbols_of_the_project_are_calculated_alike() {
    let copied = |k: Kit| ["cb1", "ol3", "motor3"].into_iter().fold(k, |k, key| copied(k, key, true));
    for (breaker, relay, motor, wire) in [("63 A", "25 - 40 A", "4.8 A", "10 mm²"), ("35 A", "2.8 - 4 A", "3.5 A", "0.75 mm²"), ("63 A", "4 - 6 A", "4.8 A", "10 mm²")] {
        let (shipped, own) = (starter(breaker, relay, motor, wire), copied(starter(breaker, relay, motor, wire)));
        assert_eq!(errors(&own), errors(&shipped), "{breaker} {relay} {motor} {wire}");
        assert_eq!(motor_overloads(&own.prj, &Netlist::build(&own.prj, true)).len(), 1);
    }
}

#[test]
fn wires_that_rely_on_a_relay_have_to_withstand_the_short_circuit() {
    // k²S² of 0.75 mm²: 7439 A²s, below what the breaker lets through at 10 kA.
    let k = starter("35 A", "2.8 - 4 A", "3.5 A", "0.75 mm²");
    assert!(errors(&k).iter().any(|m| m == "-F1: lets through 28000 A²s, the wires of 0.75 mm² withstand 7439 A²s"), "{:?}", errors(&k));
}

#[test]
fn an_overload_device_set_far_above_its_motor_does_not_protect_it() {
    let k = starter("63 A", "25 - 40 A", "4.8 A", "10 mm²");
    assert_eq!(errors(&k), ["-F2: set to 25 A or more, -M1 takes 4.8 A: no protection against overload (above 1.2 times the current, a limit of OpenECraft, not of a standard)"]);
    let o = motor_overloads(&k.prj, &Netlist::build(&k.prj, true));
    assert_eq!((o.len(), o[0].device.as_str(), o[0].relay, o[0].setting, o[0].protects()), (1, "-F2", true, Some((25.0, 40.0)), Some(false)));
    assert_eq!(errors(&starter("63 A", "4 - 6 A", "4.8 A", "10 mm²")), Vec::<String>::new());
    // The setting the project states counts before the range, but none the relay does not have.
    let mut wide = starter("63 A", "7 - 40 A", "4.8 A", "10 mm²");
    for key in ["device.current_setting", "device.rated_current"] {
        let mut k = starter("63 A", "25 - 40 A", "4.8 A", "10 mm²");
        openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Device("-F2".into()), key, "4.8").unwrap();
        assert!(errors(&k)[0].starts_with("-F2: set to 25 A, -M1 takes 4.8 A"), "{key}: {:?}", errors(&k));
    }
    assert_eq!(errors(&wide).len(), 1);
    openecraft_core::properties::set(&mut wide.prj, &openecraft_core::properties::Object::Device("-F2".into()), "device.current_setting", "20").unwrap();
    assert!(errors(&wide)[0].starts_with("-F2: set to 20 A, -M1 takes 4.8 A"), "{:?}", errors(&wide));
    let unknown = |k: &Kit| openecraft_analysis::checked_analysis(&k.prj).issues.into_iter().filter(|i| i.severity == Severity::Warning).map(|i| i.message()).collect::<Vec<_>>();
    let cannot = |range: &str| unknown(&starter("63 A", range, "4.8 A", "10 mm²")).iter().any(|m| m.starts_with("-F2: cannot be set to the 4.8 A of -M1"));
    assert_eq!([cannot("4 - 6 A"), cannot("5 - 8 A"), cannot("5.5 - 8 A"), cannot("6 - 9 A")], [false, false, true, false]);
    let missing = "-F2: not verified, rated current of the motor -M1 missing: its overload protection".to_string();
    let mut k = starter("63 A", "4 - 6 A", "", "10 mm²");
    assert!(unknown(&k).contains(&missing));
    // The current stated for the motor itself is enough.
    let set = |k: &mut Kit, a: &str| openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Device("-M1".into()), "device.rated_current", a).unwrap();
    set(&mut k, "4.8");
    assert!(!unknown(&k).contains(&missing) && errors(&k).is_empty());
    set(&mut k, "2");
    assert!(errors(&k)[0].starts_with("-F2: set to 4 A or more, -M1 takes 2 A"), "{:?}", errors(&k));
    // A power alone gives no nameplate current, also where the part has one.
    let mut k = starter("63 A", "4 - 6 A", "4.8 A", "10 mm²");
    openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Device("-M1".into()), "device.rated_power", "2200").unwrap();
    assert!(unknown(&k).contains(&missing), "{:?}", unknown(&k));
}

/// L1 → motor protection switch -Q1 of the setting range → motor -M1, wires of 1.5 mm² (13.5 A).
fn motor_switch(range: &str) -> Kit {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let q1 = k.sym("mps3", 100.0, 60.0, "-Q1", "");
    let m1 = k.sym("motor3", 100.0, 110.0, "-M1", "");
    k.wire((l1, ""), (q1, "1"));
    k.wire((q1, "2"), (m1, "U1"));
    k.prj.pages[0].wires.last_mut().unwrap().cross_section = "1.5 mm²".into();
    k.part("-Q1", FnKind::MotorProtection, "1 2 3 4 5 6", |p| p.current = range.into());
    k.part("-M1", FnKind::Motor3, "U1 V1 W1 PE", |p| p.current = "18 A".into());
    k
}

#[test]
fn a_rated_current_set_by_hand_does_not_go_below_the_setting_range() {
    let rated = |k: &Kit| overloads(&k.prj, &Netlist::build(&k.prj, true), &Netlist::build(&k.prj, false)).iter().map(|o| o.rated).collect::<Vec<_>>();
    let mut k = motor_switch("16 - 20 A");
    assert_eq!(rated(&k), [20.0]);
    let q1 = openecraft_core::properties::Object::Device("-Q1".into());
    openecraft_core::properties::set(&mut k.prj, &q1, "device.rated_current", "18").unwrap();
    assert_eq!(rated(&k), [18.0]);
    // 5 A would pass, but the switch cannot be set to it.
    openecraft_core::properties::set(&mut k.prj, &q1, "device.rated_current", "5").unwrap();
    assert_eq!(rated(&k), [16.0]);
}

/// -F1 of 100 A feeding heater -E1 over the cables (tag, cross-section, length).
fn parallel(cables: &[(&str, &str, f32)]) -> Kit {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let f1 = k.sym("cb1", 100.0, 40.0, "-F1", "");
    let e1 = k.sym("heater", 100.0, 80.0, "-E1", "");
    k.wire((l1, ""), (f1, "1"));
    for (i, (tag, cross_section, length)) in cables.iter().enumerate() {
        if i == 0 {
            k.core((f1, "2"), (e1, "1"), tag, "1");
        } else {
            // Beside the first one, between the same points.
            let (a, b) = (p(100.0, 44.0), k.prj.pages[0].wires.last().unwrap().b);
            for (a, b) in [(a, p(140.0, a.y)), (p(140.0, a.y), p(140.0, b.y)), (p(140.0, b.y), b)] {
                let id = k.prj.new_id();
                let mut w = Wire { id, a, b, core: "1".into(), ..Default::default() };
                w.set_cable(*tag);
                k.prj.pages[0].wires.push(w);
            }
        }
        k.cable(tag, "1 2 GNYE", cross_section, *length);
    }
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "100 A".into());
    k.part("-E1", FnKind::Heater, "1 2", |p| {
        p.current = "95 A".into();
        p.voltage = "230 V AC".into();
    });
    k
}

#[test]
fn conductors_in_parallel_count_together_where_they_are_alike() {
    // 16 mm² carries 60 A, two of them 120 A.
    let sizing = |k: &Kit| -> Vec<String> {
        let issues = openecraft_analysis::checked_analysis(&k.prj).issues;
        issues.into_iter().filter(|i| i.check == "cable_sizing" && i.severity != Severity::Info).map(|i| i.message()).collect()
    };
    assert!(sizing(&parallel(&[("-W1", "16 mm²", 10.0)])).iter().any(|m| m.contains("carries 60.0 A")));
    // One cable with two cores between the breaker and the heater, on a way of its own each.
    let mut k = parallel(&[("-W1", "16 mm²", 10.0)]);
    let (a, b) = (k.prj.pages[0].wires[1].a, k.prj.pages[0].wires[1].b);
    k.prj.pages[0].wires.pop();
    let (c, d) = (p(a.x, a.y + 8.0), p(b.x, b.y - 8.0));
    for (a, b) in [(a, c), (d, b), (c, d), (c, p(140.0, c.y)), (p(140.0, c.y), p(140.0, d.y)), (p(140.0, d.y), d)] {
        let id = k.prj.new_id();
        k.prj.pages[0].wires.push(Wire { id, a, b, explicit_junctions: Some(true), ..Default::default() });
    }
    let ends = (k.prj.pages[0].symbols[1].id, k.prj.pages[0].symbols[2].id);
    let key = openecraft_core::model::connection::ConnectionKey::new((ends.0, 1), (ends.1, 0));
    for core in ["1", "2"] {
        let id = k.prj.new_id();
        k.prj.cables[0].core_row_mut(core, || id).unwrap().connection = Some(key);
    }
    assert_eq!(sizing(&k), Vec::<String>::new());
    k.prj.cables[0].cross_section = "6 mm²".into();
    assert!(sizing(&k).iter().any(|m| m == "-W1: 6 mm² carries 64.0 A, the load -E1 needs 95 A"), "{:?}", sizing(&k));
    // Cables beside each other whose connections the drawing does not tell.
    let two = sizing(&parallel(&[("-W1", "16 mm²", 10.0), ("-W2", "16 mm²", 25.0)]));
    assert!(two.iter().any(|m| m.starts_with("-F1: not verified, conductors of 16 mm² in parallel")), "{two:?}");
    assert!(["-W1", "-W2"].iter().all(|w| two.contains(&format!("{w}: not verified, the drawing does not tell which connections it has"))), "{two:?}");
}

/// -F1 over splice -X1 to heater -E1 (10 A), with heater -E2 (12 A) over -W2 at the third point of the splice; -W1 is the
/// wire before the splice or the one behind it. `through`: the conductor to -E1 runs through the splice in one piece.
fn tapped(before: bool, through: bool) -> Kit {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let f1 = k.sym("cb1", 100.0, 50.0, "-F1", "");
    let x1 = k.sym("splice", 100.0, 120.0, "-X1", "");
    let e1 = k.sym("heater", 100.0, 220.0, "-E1", "");
    let e2 = k.sym("heater", 104.0, 220.0, "-E2", "");
    k.wire((l1, ""), (f1, "1"));
    if before {
        k.core((f1, "2"), (x1, "1"), "-W1", "1");
        k.wire((x1, "2"), (e1, "1"));
    } else {
        k.wire((f1, "2"), (x1, "1"));
        k.core((x1, "2"), (e1, "1"), "-W1", "1");
    }
    k.core((x1, "3"), (e2, "1"), "-W2", "1");
    for (tag, current) in [("-E1", "10 A"), ("-E2", "12 A")] {
        k.part(tag, FnKind::Heater, "1 2", |p| (p.current, p.voltage) = (current.into(), "230 V AC".into()));
    }
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "32 A".into());
    ["-W1", "-W2"].into_iter().for_each(|tag| k.cable(tag, "1 2 GNYE", "2.5 mm²", 40.0));
    if through {
        k.prj.pages[0].symbols.iter_mut().find(|s| s.id == x1).unwrap().values.insert("function.continuous_points".into(), "1:2".into());
    }
    k
}

/// A cable whose conductor runs through a splice feeds what is tapped there too: 22 A, not the 10 A at its end.
#[test]
fn a_load_tapped_at_a_splice_counts_for_the_cable_that_runs_through_it() {
    let currents = |before: bool, through: bool| {
        let k = tapped(before, through);
        let drops = cable_drops(&k.prj, &openecraft_core::analysis::Analysis::build(&k.prj).connections);
        drops.iter().map(|d| (d.cable.clone(), d.current, d.carries)).collect::<Vec<_>>()
    };
    let of = |first: f32, carries: bool| vec![("-W1".to_string(), Some(first), Some(carries)), ("-W2".to_string(), Some(12.0), Some(true))];
    for through in [false, true] {
        assert_eq!(currents(true, through), of(22.0, false), "the cable before the splice, through: {through}");
        assert_eq!(currents(false, through), of(10.0, true), "the cable behind the splice, through: {through}");
    }
}

#[test]
fn a_load_without_a_rated_current_is_named_with_its_cable() {
    let mut k = parallel(&[("-W1", "35 mm²", 10.0)]);
    let e1 = k.prj.parts.len() - 1;
    k.prj.parts[e1].current.clear();
    let drops = |k: &Kit| cable_drops(&k.prj, &openecraft_core::analysis::Analysis::build(&k.prj).connections);
    let d = &drops(&k)[0];
    assert_eq!((d.missing()[0].text().as_str(), d.verdict(5.0)), ("-W1: not verified, rated current of the load -E1 missing", Some(openecraft_core::issue::Verdict::NotVerified)));
    // The current stated for the load itself is enough.
    let heater = openecraft_core::properties::Object::Device("-E1".into());
    openecraft_core::properties::set(&mut k.prj, &heater, "device.rated_current", "40").unwrap();
    assert_eq!((drops(&k)[0].current, drops(&k)[0].missing().len()), (Some(40.0), 0));
    openecraft_core::properties::set(&mut k.prj, &heater, "device.rated_current", "").unwrap();
    // The load drawn as a terminal is one still, a terminal of a strip none.
    k.prj.pages[0].symbols.last_mut().unwrap().sym = "term".into();
    assert_eq!(drops(&k)[0].missing().len(), 1);
    k.prj.devices.remove("-E1");
    let d = &drops(&k)[0];
    assert_eq!((d.missing().len(), d.verdict(5.0)), (0, None));
}

#[test]
fn the_preset_installation_conditions_are_listed_as_assumed() {
    let mut k = parallel(&[("-W1", "50 mm²", 10.0)]);
    let said = "Current-carrying capacities: the preset 40 °C ambient temperature and 1 loaded circuit without others beside it are assumed";
    let has = |k: &Kit| openecraft_analysis::checked_analysis(&k.prj).issues.iter().any(|i| i.severity == Severity::Info && i.message() == said);
    assert!(has(&k));
    k.prj.electrical.conditions.ambient = 35.0;
    assert!(!has(&k));
}

#[test]
fn the_load_of_a_cable_is_the_motor_behind_the_contactor_and_the_relay() {
    let mut k = starter("35 A", "4 - 6 A", "4.8 A", "1.5 mm²");
    // The breaker, and a cable from it to the contactor.
    let w = k.prj.pages[0].wires[1].id;
    k.prj.pages[0].wires.iter_mut().find(|x| x.id == w).unwrap().set_cable("-W1");
    k.cable("-W1", "1 2 GNYE", "1.5 mm²", 10.0);
    let motor = k.prj.parts.len() - 1;
    k.prj.parts[motor].voltage = "400 V AC".into();
    let drops = |k: &Kit| cable_drops(&k.prj, &openecraft_core::analysis::Analysis::build(&k.prj).connections);
    let d = &drops(&k)[0];
    assert_eq!((d.load.as_str(), d.current, d.missing().len()), ("-M1", Some(4.8), 0), "{d:?}");
    // Up to the terminal before a load the load is not at its end, but behind it.
    let mut k = parallel(&[("-W1", "35 mm²", 10.0)]);
    let x1 = k.sym("term", 100.0, 60.0, "-X1", "1");
    let f1 = k.prj.pages[0].symbols[1].id;
    let end = k.prj.pages[0].wires.pop().unwrap().b;
    k.core((f1, "2"), (x1, ""), "-W1", "1");
    let id = k.prj.new_id();
    k.prj.pages[0].wires.push(Wire { id, a: p(100.0, 64.0), b: end, ..Default::default() });
    let d = &drops(&k)[0];
    assert_eq!((d.load.as_str(), d.current, d.missing().len()), ("-E1", Some(95.0), 0), "{d:?}");
}

pub(crate) fn sizing_of(k: &Kit) -> Vec<(Severity, String)> {
    let issues = openecraft_analysis::checked_analysis(&k.prj).issues;
    issues.into_iter().filter(|i| i.check == "cable_sizing" && i.severity <= Severity::Warning).map(|i| (i.severity, i.message())).collect()
}

pub(crate) fn set_f2(k: &mut Kit, value: &str) {
    openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Device("-F2".into()), "device.current_setting", value).unwrap();
}

#[test]
fn a_relay_that_cannot_reach_the_current_of_its_motor_is_told() {
    let has = |k: &Kit, m: &str| sizing_of(k).iter().any(|x| x.0 == Severity::Warning && x.1 == m);
    let mut k = starter("35 A", "2.5 - 4 A", "9 A", "10 mm²");
    assert!(has(&k, "-F2: cannot be set to the 9 A of -M1, its highest setting is 4 A"), "{:?}", sizing_of(&k));
    // Above the range: the top of it counts.
    set_f2(&mut k, "10");
    assert!(has(&k, "-F2: set to 4 A, below the 9 A of -M1: it trips before their rated load"), "{:?}", sizing_of(&k));
    let mut k = starter("35 A", "4 - 12 A", "9 A", "10 mm²");
    assert_eq!(sizing_of(&k), []);
    set_f2(&mut k, "10");
    assert!(has(&k, "-F2: set to 10 A, above the 9 A of -M1"), "{:?}", sizing_of(&k));
    // One current only: it may be the top of a range.
    let mut k = starter("35 A", "10 A", "8 A", "10 mm²");
    assert!(has(&k, "-F2: not verified, its part states 10 A only and no setting range: the overload protection of -M1 with 8 A"), "{:?}", sizing_of(&k));
    set_f2(&mut k, "1");
    assert!(has(&k, "-F2: not verified, 1 A set, but its part states 10 A only and no setting range"), "{:?}", sizing_of(&k));
}

#[test]
fn an_overload_device_without_a_motor_to_check_is_not_verified() {
    let one = |sym: &str, kind: FnKind, tag: &str| {
        let mut k = starter("35 A", "2.5 - 4 A", "3 A", "10 mm²");
        let m1 = k.prj.pages[0].symbols.last().unwrap().id;
        k.prj.pages[0].symbols.last_mut().unwrap().sym = sym.into();
        k.prj.pages[0].symbols.last_mut().unwrap().tag = tag.into();
        k.prj.devices.remove("-M1");
        assert!(m1 > 0);
        if !tag.is_empty() {
            k.part(tag, kind, "", |p| p.current = "3 A".into());
        }
        sizing_of(&k).into_iter().map(|x| x.1).filter(|m| m.starts_with("-F2")).collect::<Vec<_>>()
    };
    assert_eq!(one("motor3", FnKind::Motor3, ""), ["-F2: not verified, a motor behind it has no designation: its overload protection"]);
    assert_eq!(one("heater", FnKind::Heater, "-E1"), ["-F2: not verified, no motor found behind it: its overload protection"]);
}

#[test]
fn the_motor_behind_a_drive_is_named_as_not_followed() {
    for (sym, kind) in [("softstarter", FnKind::SoftStarter), ("vfd", FnKind::FrequencyConverter)] {
        let mut k = starter("35 A", "2.5 - 4 A", "1 A", "10 mm²");
        // The drive takes the place of the motor, which is behind it.
        k.prj.pages[0].symbols.pop();
        k.prj.pages[0].wires.pop();
        let f2 = k.prj.pages[0].symbols.last().unwrap().id;
        let g1 = k.sym(sym, 100.0, 110.0, "-G1", "");
        let pin = k.prj.pages[0].symbols.last().unwrap().pins[0].clone();
        k.wire((f2, "2"), (g1, &pin));
        k.part("-G1", kind, "", |p| p.current = "3 A".into());
        let found: Vec<_> = sizing_of(&k).into_iter().filter(|x| x.1.starts_with("-F2")).collect();
        assert_eq!(found, [(Severity::Warning, "-F2: not verified, the motor behind -G1 is not followed: its overload protection".to_string())], "{sym}");
    }
}

#[test]
fn a_protective_device_beside_the_load_of_a_cable_is_not_left_out() {
    // -W1 feeds the heater and, from the same point, the breaker -F3.
    let mut k = parallel(&[("-W1", "35 mm²", 10.0)]);
    let last = k.prj.parts.len() - 1;
    k.prj.parts[last].current = "1 A".into();
    let drops = |k: &Kit| cable_drops(&k.prj, &openecraft_core::analysis::Analysis::build(&k.prj).connections);
    assert_eq!(drops(&k)[0].verdict(5.0), Some(openecraft_core::issue::Verdict::Pass));
    let e1 = k.prj.pages[0].symbols[2].id;
    let f3 = k.sym("cb1", 140.0, 100.0, "-F3", "");
    k.part("-F3", FnKind::Breaker1, "1 2", |p| p.current = "16 A".into());
    k.wire((e1, "1"), (f3, "1"));
    // The most that flows over it is not too much: 1 A and the 16 A of -F3.
    let d = &drops(&k)[0];
    assert_eq!((d.current, d.at_most, d.behind.as_deref(), d.verdict(5.0)), (Some(17.0), true, None, Some(openecraft_core::issue::Verdict::Pass)), "{d:?}");
    // Too much for a longer cable: whether it flows is not known, and only the heater fails nothing.
    k.prj.cables[0].length = 1000.0;
    let d = &drops(&k)[0];
    assert_eq!((d.current, d.at_most, d.behind.as_deref(), d.verdict(5.0)), (Some(1.0), false, Some("-F3"), Some(openecraft_core::issue::Verdict::NotVerified)), "{d:?}");
    // Nor is it known without the rated current of -F3.
    k.prj.cables[0].length = 10.0;
    k.prj.parts.last_mut().unwrap().current.clear();
    assert_eq!(drops(&k)[0].behind.as_deref(), Some("-F3"));
}

#[test]
fn the_protective_device_in_front_limits_what_those_behind_a_cable_draw() {
    // -F1 (16 A) in front of a cable to two breakers of 16 A: not 32 A.
    let (mut k, ends) = feeder(&["L1"]);
    k.prj.cables[0].length = 10.0;
    for (i, tag) in ["-F8", "-F9"].into_iter().enumerate() {
        let f = k.sym("cb1", 60.0 + 60.0 * i as f32, 140.0, tag, "");
        k.part(tag, FnKind::Breaker1, "1 2", |p| p.current = "16 A".into());
        behind(&mut k, ends[0], f, "1");
    }
    let d = &drops_of(&k)[0];
    assert_eq!((d.current, d.voltage.map(f32::round), d.verdict(5.0)), (Some(16.0), Some(231.0), Some(openecraft_core::issue::Verdict::Pass)), "{d:?}");
    let said: Vec<String> = openecraft_analysis::checked_analysis(&k.prj).issues.iter().map(|i| i.message()).filter(|m| m.starts_with("-W1: voltage drop")).collect();
    assert_eq!(said, ["-W1: voltage drop checked with 16.0 A, the most that flows by the rated currents of -F8 and of the protective device in front"]);
}

#[test]
fn the_rated_voltage_set_for_a_device_is_that_of_the_load() {
    // A PV string is at the voltage of its modules together, which no part states.
    let mut k = Kit::new();
    let g1 = k.sym("pv", 100.0, 40.0, "-G1", "");
    let x1 = k.sym("term", 100.0, 120.0, "-X1", "1");
    k.core((g1, "+"), (x1, ""), "-W1", "1");
    k.cable("-W1", "1 2", "6 mm²", 30.0);
    k.part("-G1", FnKind::PvGenerator, "+ -", |p| p.current = "13.9 A".into());
    let missing = |k: &Kit| drops_of(k)[0].missing().iter().any(|t| t.text().contains("voltage of the load -G1 missing"));
    assert!(missing(&k));
    openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Device("-G1".into()), "device.rated_voltage", "293").unwrap();
    let d = &drops_of(&k)[0];
    assert!(!missing(&k) && d.voltage == Some(293.0) && d.drop.is_some(), "{d:?}");
}

/// A heater of `current` at 230 V.
pub(crate) fn heater(k: &mut Kit, x: f32, y: f32, tag: &str, current: &str) -> u64 {
    let id = k.sym("heater", x, y, tag, "");
    k.part(tag, FnKind::Heater, "1 2", |p| (p.current, p.voltage) = (current.into(), "230 V AC".into()));
    id
}

pub(crate) fn drops_of(k: &Kit) -> Vec<CableDrop> {
    cable_drops(&k.prj, &openecraft_core::analysis::Analysis::build(&k.prj).connections)
}

/// Breakers on the phases, each with a core of -W1 behind it that ends at a terminal of -X1: the ids of the terminals.
pub(crate) fn feeder(phases: &[&str]) -> (Kit, Vec<u64>) {
    let mut k = Kit::new();
    let mut ends = Vec::new();
    for (i, phase) in phases.iter().enumerate() {
        let x = 60.0 + 60.0 * i as f32;
        let l = k.sym(&format!("pot_{}", phase.to_lowercase()), x, 20.0, "", phase);
        let f = k.sym("cb1", x, 40.0, &format!("-F{}", i + 1), "");
        k.part(&format!("-F{}", i + 1), FnKind::Breaker1, "1 2", |p| p.current = "16 A".into());
        let t = k.sym("term", x, 80.0, "-X1", &(i + 1).to_string());
        k.wire((l, ""), (f, "1"));
        let pin = k.prj.pages[0].symbols.last().unwrap().pins[0].clone();
        k.core((f, "2"), (t, &pin), "-W1", &(i + 1).to_string());
        ends.push(t);
    }
    k.cable("-W1", "1 2 3 GNYE", "2.5 mm²", 50.0);
    (k, ends)
}

/// Wires a load at pin `pin` to a terminal, down and then across.
pub(crate) fn behind(k: &mut Kit, terminal: u64, load: u64, pin: &str) {
    let out = k.prj.pages[0].symbols.iter().find(|s| s.id == terminal).unwrap().pins.last().unwrap().clone();
    k.wire((terminal, &out), (load, pin));
    let w = k.prj.pages[0].wires.pop().unwrap();
    let corner = p(w.b.x, w.a.y);
    for (a, b) in [(w.a, corner), (corner, w.b)].into_iter().filter(|(a, b)| a != b) {
        let id = k.prj.new_id();
        k.prj.pages[0].wires.push(Wire { id, a, b, ..Default::default() });
    }
}

#[test]
fn the_loads_behind_a_cable_are_added() {
    let (mut k, ends) = feeder(&["L1"]);
    let e1 = heater(&mut k, 60.0, 120.0, "-E1", "10 A");
    behind(&mut k, ends[0], e1, "1");
    let one = drops_of(&k)[0].clone();
    assert_eq!((one.current, one.load.as_str(), one.carries), (Some(10.0), "-E1", Some(true)));
    // A second one from the same point: 20 A, more than 2.5 mm² carries, and twice the voltage drop.
    let e2 = heater(&mut k, 100.0, 120.0, "-E2", "10 A");
    k.wire((e1, "1"), (e2, "1"));
    let two = drops_of(&k)[0].clone();
    assert_eq!((two.current, two.load.as_str(), two.carries), (Some(20.0), "-E1, -E2", Some(false)));
    assert!((two.drop.unwrap().1 - 2.0 * one.drop.unwrap().1).abs() < 1e-3, "{two:?}");
    let said = openecraft_analysis::checked_analysis(&k.prj).issues;
    assert!(said.iter().any(|i| i.severity == Severity::Info && i.message() == "-W1: 20.0 A, the loads -E1, -E2 are added, taken as running together; no diversity factor is applied"));
    assert!(errors(&k).contains(&"-W1: 2.5 mm² carries 18.3 A, the loads -E1, -E2 taken as running together need 20.0 A".to_string()), "{:?}", errors(&k));
}

#[test]
fn socket_outlets_count_once_and_hide_no_other_load() {
    // Behind the breaker of 16 A: outlets of 10 A and 16 A, heaters of the given currents.
    let current = |heaters: &[&str]| {
        let (mut k, ends) = feeder(&["L1"]);
        for (i, (tag, current)) in [("-X11", "10 A"), ("-X12", "16 A")].into_iter().enumerate() {
            let x = k.sym("socket", 60.0 + 30.0 * i as f32, 120.0, tag, "");
            let pin = k.prj.pages[0].symbols.last().unwrap().pins[0].clone();
            k.part(tag, FnKind::SocketOutlet, "", |p| (p.current, p.voltage) = (current.into(), "230 V AC".into()));
            behind(&mut k, ends[0], x, &pin);
        }
        for (i, current) in heaters.iter().enumerate() {
            let e = heater(&mut k, 140.0 + 30.0 * i as f32, 120.0, &format!("-E{i}"), current);
            behind(&mut k, ends[0], e, "1");
        }
        let d = drops_of(&k)[0].clone();
        let told = openecraft_analysis::checked_analysis(&k.prj).issues.iter().any(|i| i.message().starts_with("-W1: its socket outlets count once"));
        assert!(told && d.outlets == 2, "{d:?}");
        (d.current, d.loads.len(), d.carries)
    };
    assert_eq!(current(&[]), (Some(16.0), 1, Some(true)));
    // The breaker leaves 10 A for the outlet.
    assert_eq!(current(&["6 A"]), (Some(16.0), 2, Some(true)));
    // The other loads alone are above the breaker and the cable: not limited.
    assert_eq!(current(&["12 A", "12 A"]), (Some(24.0), 2, Some(false)));
}

#[test]
fn the_loads_of_different_phases_are_added_per_conductor() {
    let (mut k, ends) = feeder(&["L1", "L2"]);
    let e1 = heater(&mut k, 60.0, 120.0, "-E1", "10 A");
    let e2 = heater(&mut k, 120.0, 120.0, "-E2", "8 A");
    behind(&mut k, ends[0], e1, "1");
    behind(&mut k, ends[1], e2, "1");
    let d = drops_of(&k)[0].clone();
    assert_eq!((d.current, d.load.as_str(), d.carries), (Some(10.0), "-E1", Some(true)), "{d:?}");
    // One more on the second phase: that conductor carries most now.
    let e3 = heater(&mut k, 160.0, 120.0, "-E3", "4 A");
    k.wire((e2, "1"), (e3, "1"));
    let d = drops_of(&k)[0].clone();
    assert_eq!((d.current, d.load.as_str()), (Some(12.0), "-E2, -E3"), "{d:?}");
}

/// -W1 with three phases, and two contactors from it to the pins `one` and `two` of motor -M1.
fn two_contactors(one: [&str; 3], two: [&str; 3]) -> Kit {
    let (mut k, ends) = feeder(&["L1", "L2", "L3"]);
    let m1 = k.sym("motor3_6", 60.0, 260.0, "-M1", "");
    k.part("-M1", FnKind::Motor3, "", |p| (p.current, p.voltage) = ("9 A".into(), "400 V AC".into()));
    for (tag, y, pins) in [("-K1", 140.0, one), ("-K2", 180.0, two)] {
        for (i, pin) in pins.iter().enumerate() {
            let x = 60.0 + 60.0 * i as f32 + if tag == "-K2" { 20.0 } else { 0.0 };
            let c = k.sym("main1", x, y, tag, "");
            behind(&mut k, ends[i], c, "1");
            k.wire((c, "2"), (m1, pin));
        }
    }
    k
}

#[test]
fn one_motor_reached_over_two_contactors_counts_once() {
    for (name, two) in [("reversing", ["W1", "V1", "U1"]), ("star-delta", ["W2", "U2", "V2"])] {
        let k = two_contactors(["U1", "V1", "W1"], two);
        let d = drops_of(&k)[0].clone();
        assert_eq!((d.current, d.loads.len(), d.three_phase), (Some(9.0), 1, true), "{name}: {d:?}");
    }
}

/// Motor -M1 of 10 A in star-delta behind breaker -F0: relay -F2 of `range` ahead of the contactors, or between the
/// main contactor -K1 and the windings.
fn star_delta(range: &str, ahead: bool, connect_second_ends: bool) -> Kit {
    let mut k = Kit::new();
    let m1 = k.sym("motor3_6", 60.0, 300.0, "-M1", "");
    for (i, (phase, one, two)) in [("L1", "U1", "W2"), ("L2", "V1", "U2"), ("L3", "W1", "V2")].into_iter().enumerate() {
        let x = 60.0 + 60.0 * i as f32;
        let l = k.sym(&format!("pot_{}", phase.to_lowercase()), x, 20.0, "", phase);
        let k1 = k.sym("main1", x, 100.0, "-K1", "");
        let k2 = k.sym("main1", x + 20.0, 180.0, "-K2", "");
        // One pole of the relay per phase.
        let f2 = k.sym("ol3", x, if ahead { 60.0 } else { 180.0 }, "-F2", "");
        if ahead {
            k.wire((l, ""), (f2, "1"));
            k.wire((f2, "2"), (k1, "1"));
            k.wire((k1, "2"), (m1, one));
            k.wire((f2, "2"), (k2, "1"));
        } else {
            k.wire((l, ""), (k1, "1"));
            k.wire((k1, "2"), (f2, "1"));
            k.wire((f2, "2"), (m1, one));
            k.wire((l, ""), (k2, "1"));
        }
        if connect_second_ends {
            k.wire((k2, "2"), (m1, two));
        }
    }
    k.part("-F2", FnKind::Overload, "1 2 3 4 5 6", |p| p.current = range.into());
    k.part("-M1", FnKind::Motor3, "", |p| p.current = "10 A".into());
    k
}

#[test]
fn the_place_of_a_relay_in_a_star_delta_starter_tells_the_current_it_carries() {
    let about = |k: &Kit| sizing_of(k).into_iter().filter(|x| x.1.starts_with("-F2")).collect::<Vec<_>>();
    let starts = |found: Vec<(Severity, String)>, severity: Severity, text: &str| assert!(found.len() == 1 && found[0].0 == severity && found[0].1.starts_with(text), "{text}: {found:?}");
    // Ahead of the contactors it carries the whole current.
    assert_eq!(about(&star_delta("9 - 13 A", true, true)), []);
    starts(about(&star_delta("5 - 8 A", true, true)), Severity::Warning, "-F2: cannot be set to the 10 A of -M1, its highest setting is 8 A");
    let mut k = star_delta("5 - 13 A", true, true);
    set_f2(&mut k, "5.8");
    starts(about(&k), Severity::Warning, "-F2: set to 5.8 A, below the 10 A of -M1");
    // Between the main contactor and the windings the 5.77 A of a winding.
    let within = star_delta("5 - 8 A", false, true);
    assert_eq!(about(&within), []);
    assert_eq!(motor_overloads(&within.prj, &Netlist::build(&within.prj, true))[0].current(), Some(5.77));
    starts(about(&star_delta("9 - 13 A", false, true)), Severity::Error, "-F2: set to 9 A or more, -M1 takes 5.77 A: no protection");
    let mut k = star_delta("5 - 13 A", false, true);
    set_f2(&mut k, "10");
    starts(about(&k), Severity::Error, "-F2: set to 10 A, -M1 takes 5.77 A: no protection");
    // The second ends are not drawn: bridged in the terminal box, the relay carries the current of the line.
    assert_eq!(about(&star_delta("9 - 13 A", false, false)), []);
}

/// L1 → -F1 → -W1 → heater -E1 of 1 A and, from the same point, -F2 → -W2 → motor -M1 of 14 A; -F1 and -F2 fed at the
/// odd side (1) or the even one (2).
fn two_stages(phase: &str, even: bool) -> Kit {
    let mut k = Kit::new();
    let (feed, load) = if even { ("2", "1") } else { ("1", "2") };
    let l1 = k.sym(if phase == "L1" { "pot_l1" } else { "pot_24" }, 100.0, 20.0, "", phase);
    let turned = |k: &mut Kit, x: f32, y: f32, tag: &str| {
        let id = k.sym("cb1", x, y, tag, "");
        if even {
            // The symbol turned over: its even connection point faces the supply.
            k.prj.pages[0].symbols.last_mut().unwrap().pins = vec!["2".into(), "1".into()];
        }
        id
    };
    let f1 = turned(&mut k, 100.0, 40.0, "-F1");
    let e1 = heater(&mut k, 100.0, 90.0, "-E1", "1 A");
    // A motor protection switch, one pole of it used.
    let f2 = k.sym("mps3", 150.0, 120.0, "-F2", "");
    if even {
        k.prj.pages[0].symbols.last_mut().unwrap().pins = ["2", "1", "4", "3", "6", "5"].map(String::from).into();
    }
    let m1 = k.sym("motor3", 150.0, 170.0, "-M1", "");
    k.wire((l1, ""), (f1, feed));
    k.core((f1, load), (e1, "1"), "-W1", "1");
    k.wire((e1, "1"), (f2, feed));
    k.core((f2, load), (m1, "U1"), "-W2", "1");
    for (tag, current) in [("-F1", "40 A"), ("-F2", "13 - 18 A")] {
        let kind = if tag == "-F1" { FnKind::Breaker1 } else { FnKind::MotorProtection };
        k.part(tag, kind, "1 2", |p| (p.current, p.tech_data) = (current.into(), "Breaking capacity: 10 kA\nLet-through energy: 0.1 kA: 5000; 10 kA: 28000".into()));
    }
    k.part("-M1", FnKind::Motor3, "", |p| (p.current, p.voltage) = ("14 A".into(), "230 V AC".into()));
    for (tag, cross_section) in [("-W1", "10 mm²"), ("-W2", "4 mm²")] {
        k.cable(tag, "1 2 GNYE", cross_section, 20.0);
    }
    k
}

#[test]
fn every_walk_finds_the_same_behind_devices_fed_at_the_odd_and_at_the_even_side() {
    let seen = |even: bool| {
        let k = two_stages("L1", even);
        let (nl, open) = (Netlist::build(&k.prj, true), Netlist::build(&k.prj, false));
        let an = openecraft_core::analysis::Analysis::build(&k.prj);
        let cables: Vec<_> = drops_of(&k).into_iter().map(|d| (d.cable, d.current, d.load, d.behind)).collect();
        let thin: Vec<_> = overloads(&k.prj, &nl, &open).into_iter().map(|o| (o.device, o.rated, o.cross_section)).collect();
        let motors: Vec<_> = motor_overloads(&k.prj, &nl).into_iter().map(|o| (o.device, o.motors)).collect();
        let faults: Vec<_> = openecraft_core::shortcircuit::faults(&k.prj, &nl, &an.connections).into_iter().map(|f| (f.device, f.cable, f.ik_max.round(), f.ik_min_end.round())).collect();
        let feeds: Vec<_> = openecraft_core::electrical::circuits(&k.prj, &nl).into_iter().map(|c| (c.device, c.parent)).collect();
        // The texts name connection points nowhere, so the findings of all checks are the same too.
        let issues: Vec<_> = openecraft_analysis::checked_analysis(&k.prj).issues.into_iter().filter(|i| ["cable_sizing", "short_circuit", "loads"].contains(&i.check.as_str())).map(|i| i.message()).collect();
        (cables, thin, motors, faults, feeds, issues)
    };
    let odd = seen(false);
    assert_eq!(odd.0, [("-W1".to_string(), Some(19.0), "-E1, -F2".to_string(), None), ("-W2".to_string(), Some(14.0), "-M1".to_string(), None)]);
    assert_eq!((odd.2.len(), odd.3.len(), odd.4.len()), (1, 2, 2), "{odd:?}");
    assert_eq!(odd, seen(true));
    // The control voltage too.
    let cables = |even: bool| drops_of(&two_stages("+24V", even)).into_iter().map(|d| (d.cable, d.current, d.behind)).collect::<Vec<_>>();
    assert_eq!(cables(false)[0], ("-W1".to_string(), Some(1.0), Some("-F2".to_string())));
    assert_eq!(cables(false), cables(true));
}

#[test]
fn what_contacts_carry_is_no_load_that_fails() {
    // The coil of a contactor whose part states 9 A for its contacts and nothing for the coil.
    let coil = |cross_section: &str, tech: &str| {
        let mut k = Kit::new();
        let l = k.sym("pot_24", 100.0, 20.0, "", "+24V");
        let x1 = k.sym("term", 100.0, 40.0, "-X1", "1");
        let k1 = k.sym("coil", 100.0, 80.0, "-K1", "");
        k.wire((l, ""), (x1, ""));
        k.core((x1, ""), (k1, "A1"), "-W1", "1");
        k.cable("-W1", "1 2", cross_section, 2.0);
        k.part("-K1", FnKind::Coil, "A1 A2", |p| (p.current, p.tech_data) = ("9 A".into(), tech.into()));
        let d = drops_of(&k)[0].clone();
        (d.current, d.carries, d.missing().iter().map(|t| t.text()).collect::<Vec<_>>())
    };
    // Enough for the contacts, enough for the coil.
    assert_eq!(coil("1.5 mm²", ""), (Some(9.0), Some(true), vec![]));
    assert_eq!(coil("0.75 mm²", ""), (None, None, vec!["-W1: not verified, what -K1 draws is not stated".to_string()]));
    assert_eq!(coil("0.75 mm²", "Coil power: 2.4 W").2, Vec::<String>::new());
}

#[test]
fn a_neutral_conductor_without_its_name_does_not_add_the_phases() {
    // Heaters on two phases with a common neutral that no potential names.
    let (mut k, ends) = feeder(&["L1", "L2"]);
    let t = k.sym("term", 200.0, 80.0, "-X1", "N1");
    let x0 = k.sym("term", 200.0, 40.0, "-X0", "N1");
    k.core((x0, ""), (t, ""), "-W1", "BU");
    for (i, tag) in ["-E1", "-E2"].into_iter().enumerate() {
        let e = heater(&mut k, 60.0 + 60.0 * i as f32, 120.0, tag, "10 A");
        behind(&mut k, ends[i], e, "1");
        k.wire((e, "2"), (t, ""));
    }
    assert_eq!(drops_of(&k)[0].current, Some(10.0), "{:?}", drops_of(&k)[0]);
}

#[test]
fn a_contact_passes_the_current_and_is_no_load() {
    // +24V → contact of -K1 → core of -W1 → terminal → contact of -K2 → lamp -P1; beside it a lamp the cable does not feed.
    let mut k = Kit::new();
    let l = k.sym("pot_24", 100.0, 20.0, "", "+24V");
    let k1 = k.sym("no", 100.0, 40.0, "-K1", "");
    let x1 = k.sym("term", 100.0, 80.0, "-X1", "1");
    let k2 = k.sym("no", 100.0, 100.0, "-K2", "");
    let p1 = k.sym("lamp", 100.0, 140.0, "-P1", "");
    let p2 = k.sym("lamp", 160.0, 60.0, "-P2", "");
    let pins = |k: &Kit, id: u64| { let s = k.prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap(); (s.pins[0].clone(), s.pins[1].clone()) };
    let ((a1, b1), (a2, b2), (lamp, _)) = (pins(&k, k1), pins(&k, k2), pins(&k, p1));
    k.wire((l, ""), (k1, &a1));
    k.core((k1, &b1), (x1, ""), "-W1", "1");
    k.wire((x1, ""), (k2, &a2));
    k.wire((k2, &b2), (p1, &lamp));
    k.wire((l, ""), (p2, &lamp));
    k.cable("-W1", "1 2", "0.75 mm²", 5.0);
    for tag in ["-K1", "-K2"] {
        k.part(tag, FnKind::Coil, "A1 A2", |p| (p.current, p.tech_data) = ("9 A".into(), "Coil power: 3 W".into()));
    }
    for tag in ["-P1", "-P2"] {
        k.part(tag, FnKind::Signal, "", |p| p.tech_data = "Current consumption: 20 mA".into());
    }
    let d = drops_of(&k)[0].clone();
    assert_eq!((d.load.as_str(), d.current, d.unstated.as_deref()), ("-P1", Some(0.02), None), "{d:?}");
}

#[test]
fn a_lamp_that_does_not_state_its_consumption_is_not_left_out() {
    let mut k = Kit::new();
    let l = k.sym("pot_24", 100.0, 20.0, "", "+24V");
    let x1 = k.sym("term", 100.0, 40.0, "-X1", "1");
    let p1 = k.sym("lamp", 100.0, 80.0, "-P1", "");
    let pin = k.prj.pages[0].symbols.last().unwrap().pins[0].clone();
    k.wire((l, ""), (x1, ""));
    k.core((x1, ""), (p1, &pin), "-W1", "1");
    k.cable("-W1", "1 2", "0.75 mm²", 2.0);
    k.part("-P1", FnKind::Signal, "", |_| {});
    assert_eq!(drops_of(&k)[0].missing().iter().map(|t| t.text()).collect::<Vec<_>>(), ["-W1: not verified, what -P1 draws is not stated"]);
}

#[test]
fn a_motor_current_in_ma_or_ka_is_read_for_the_sizing() {
    for (text, amps) in [("800 mA", 0.8), ("0.02 kA", 20.0)] {
        let mut k = starter("35 A", "4 - 6 A", text, "10 mm²");
        let w = k.prj.pages[0].wires[1].id;
        k.prj.pages[0].wires.iter_mut().find(|x| x.id == w).unwrap().set_cable("-W1");
        k.cable("-W1", "1 2 GNYE", "10 mm²", 10.0);
        k.prj.parts.last_mut().unwrap().voltage = "400 V AC".into();
        let d = &cable_drops(&k.prj, &openecraft_core::analysis::Analysis::build(&k.prj).connections)[0];
        assert_eq!((d.load.as_str(), d.current, d.missing().len()), ("-M1", Some(amps), 0), "{text}: {d:?}");
    }
}

/// A -48 V supply for telecommunication: its loads are rated by the size of the voltage.
#[test]
fn a_load_at_a_negative_voltage_is_sized_like_at_a_positive_one() {
    let drop = |name: &str, voltage: &str, rated: &str| {
        let mut k = Kit::new();
        k.prj.potentials.push(openecraft_core::model::potentials::PotentialDef { name: name.into(), kind: openecraft_core::model::potentials::PotentialKind::DcPlus, voltage: voltage.into(), ..Default::default() });
        let plus = k.sym("pot_24", 100.0, 20.0, "", name);
        let e1 = k.sym("heater", 100.0, 80.0, "-E1", "");
        let minus = k.sym("pot_0v", 100.0, 120.0, "", "0V");
        let f1 = k.sym("cb1", 100.0, 40.0, "-F1", "");
        k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "6 A".into());
        k.wire((plus, ""), (f1, "1"));
        k.core((f1, "2"), (e1, "1"), "-W1", "1");
        k.wire((e1, "2"), (minus, ""));
        k.cable("-W1", "1 2", "1.5 mm²", 10.0);
        k.part("-E1", FnKind::Heater, "1 2", |p| (p.power, p.voltage) = ("96 W".into(), rated.into()));
        let d = cable_drops(&k.prj, &openecraft_core::analysis::Analysis::build(&k.prj).connections).remove(0);
        assert_eq!(d.voltage, Some(48.0), "{name}: {d:?}");
        (d.current, d.voltage, d.drop)
    };
    let plus = drop("+48V", "48 V DC", "48 V DC");
    assert_eq!((plus.0, plus.1), (Some(2.0), Some(48.0)));
    assert_eq!(drop("-48V", "-48 V DC", "-48 V DC"), plus);
    assert_eq!(drop("-48V", "-48 V DC", ""), plus);
}
