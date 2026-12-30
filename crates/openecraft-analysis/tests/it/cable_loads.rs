//! What the walk behind a cable makes of each end it reaches: counted, passed on, known to draw nothing or named as
//! not verified. Nothing disappears without a word.

use crate::sizing::{behind, drops_of, errors, feeder, heater, set_f2, sizing_of};
use openecraft_core::issue::{Severity, Verdict};
use openecraft_core::netlist::Netlist;
use openecraft_core::parts::{kind_of_symbol, FnKind};
use openecraft_core::sizing::*;
use openecraft_core::symbols::{library, Func};
use openecraft_core::testkit::Kit;

fn first(k: &Kit, id: u64) -> String {
    k.prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().pins[0].clone()
}

fn rename(k: &mut Kit, id: u64, pins: &[&str]) {
    k.prj.pages[0].symbols.iter_mut().find(|s| s.id == id).unwrap().pins = pins.iter().map(|p| p.to_string()).collect();
}

fn missing(d: &CableDrop) -> Vec<String> {
    d.missing().iter().map(|t| t.text()).collect()
}

/// -F1 (16 A) → -W1 → terminal → a heater of 1 A and the symbol `sym` as -Z1 with a part of the kind without any
/// data; behind its other end a heater of 2 A.
fn beside(sym: &str, kind: FnKind) -> CableDrop {
    beside_in(feeder(&["L1"]), sym, kind)
}

fn beside_in((mut k, ends): (Kit, Vec<u64>), sym: &str, kind: FnKind) -> CableDrop {
    let e1 = heater(&mut k, 60.0, 120.0, "-E1", "1 A");
    behind(&mut k, ends[0], e1, "1");
    let z = k.sym(sym, 120.0, 140.0, "-Z1", "");
    let s = k.prj.pages[0].symbols.last().unwrap().clone();
    k.part("-Z1", kind, "", |_| {});
    behind(&mut k, ends[0], z, &s.pins[0]);
    if s.pins.len() > 1 {
        let other = through_partner(&k.prj, &s, 0).unwrap_or(1);
        let e2 = heater(&mut k, 120.0, 220.0, "-E2", "2 A");
        rename(&mut k, z, &(0..s.pins.len()).map(|i| if i == other { "far" } else { &s.pins[i] }).collect::<Vec<_>>());
        k.wire((z, "far"), (e2, "1"));
        rename(&mut k, z, &s.pins.iter().map(String::as_str).collect::<Vec<_>>());
    }
    drops_of(&k)[0].clone()
}

/// The kinds that draw nothing over the cable, with the reason. Every other kind without data is counted, passes the
/// current on, or is named.
const DRAW_NOTHING: [(FnKind, &str); 7] = [
    (FnKind::SurgeProtection, "conducts an overvoltage only"),
    (FnKind::Thermistor, "the device that measures feeds it"),
    (FnKind::CurrentTransformer, "its primary passes the current, its secondary is a source"),
    (FnKind::PlcInput, "takes a signal of some mA"),
    (FnKind::PlcAnalogInput, "takes a signal of some mA"),
    (FnKind::PlcOutput, "a source"),
    (FnKind::PlcAnalogOutput, "a source"),
];

/// The same for symbols of other kinds.
const SYMBOLS_DRAW_NOTHING: [(&str, &str); 4] = [
    ("kwh3_ct", "takes the secondary currents of its transformers"),
    ("plug_m", "nothing is plugged into it"),
    ("plug_f", "nothing is plugged into it"),
    ("earth_electrode", "leads to earth"),
];

#[test]
fn no_kind_of_function_disappears_beside_a_load() {
    let mut silent = Vec::new();
    for kind in FnKind::ALL {
        let symbols = library().iter().filter(|d| kind_of_symbol(d.key) == Some(kind) && d.func != Func::Overview && !d.pins.is_empty());
        let mut any = false;
        for d in symbols {
            any = true;
            let drop = beside(d.key, kind);
            let current = drop.current.unwrap_or(0.0);
            // Counted, or what is behind it is.
            let judged = current >= 2.99 || !missing(&drop).is_empty() || drop.loads.iter().any(|l| l.0 == "-Z1");
            if !judged && !DRAW_NOTHING.iter().any(|x| x.0 == kind) && !SYMBOLS_DRAW_NOTHING.iter().any(|x| x.0 == d.key) {
                silent.push(format!("{kind:?} {}: {current} A", d.key));
            }
        }
        assert!(any, "{kind:?} has no symbol");
    }
    assert!(silent.is_empty(), "{silent:#?}");
}

#[test]
fn loads_known_by_an_upper_limit_are_added() {
    // Five devices, three valves and twenty lamps that state what they can carry, not what they draw.
    for (n, sym, kind, current, sum) in [(5, "box1", FnKind::Generic, "3 A", 15.0), (3, "valve", FnKind::Valve, "3 A", 9.0), (12, "lamp", FnKind::Signal, "0.9 A", 10.8)] {
        let loads = |cross_section: &str| {
            let mut k = Kit::new();
            let l = k.sym("pot_24", 60.0, 20.0, "", "+24V");
            let x1 = k.sym("term", 60.0, 60.0, "-X1", "1");
            k.core((l, ""), (x1, ""), "-W1", "1");
            k.cable("-W1", "1 2", cross_section, 1.0);
            for i in 0..n {
                let tag = format!("-Z{i}");
                let z = k.sym(sym, 60.0 + 20.0 * i as f32, 120.0, &tag, "");
                let pin = first(&k, z);
                k.part(&tag, kind, "", |p| p.current = current.into());
                behind(&mut k, x1, z, &pin);
            }
            drops_of(&k)[0].clone()
        };
        let d = loads("6 mm²");
        assert!((d.current.unwrap() - sum).abs() < 0.01 && d.loads.len() == n && missing(&d).is_empty(), "{sym}: {d:?}");
        // More than the cable carries: not a failure, since the limit is not what flows.
        let d = loads("0.75 mm²");
        assert_eq!((d.current, d.verdict(4.0)), (None, Some(Verdict::NotVerified)), "{sym}");
        assert!(missing(&d)[0].starts_with("-W1: not verified, what -Z0, -Z1, -Z"), "{:?}", missing(&d));
    }
}

#[test]
fn the_output_currents_of_power_supplies_at_their_input_are_added() {
    let (mut k, ends) = feeder(&["L1"]);
    for i in 0..3 {
        let tag = format!("-T{i}");
        let t = k.sym("psu", 60.0 + 60.0 * i as f32, 140.0, &tag, "");
        k.part(&tag, FnKind::PowerSupply, "", |p| p.current = "5 A".into());
        behind(&mut k, ends[0], t, "L");
    }
    k.prj.cables[0].length = 5.0;
    assert_eq!(drops_of(&k)[0].current, Some(15.0));
}

#[test]
fn a_contactor_passes_the_current_however_its_poles_are_named() {
    // A load of 1 A beside a contactor with one of 30 A behind it.
    let through = |sym: &str, pins: [&str; 2], at: usize, potential: bool| {
        let (mut k, ends) = feeder(&["L1"]);
        if !potential {
            k.prj.pages[0].symbols.retain(|s| s.sym != "pot_l1");
        }
        let e1 = heater(&mut k, 60.0, 120.0, "-E1", "1 A");
        behind(&mut k, ends[0], e1, "1");
        let k1 = k.sym(sym, 120.0, 140.0, "-K1", "");
        rename(&mut k, k1, &pins);
        behind(&mut k, ends[0], k1, pins[at]);
        let e2 = heater(&mut k, 160.0, 220.0, "-E2", "30 A");
        k.wire((k1, pins[1 - at]), (e2, "1"));
        let d = drops_of(&k)[0].clone();
        (d.current, d.behind)
    };
    for potential in [true, false] {
        for pins in [["1", "2"], ["1/L1", "2/T1"], ["L1", "T1"], ["L1", "L1'"], ["IN", "OUT"]] {
            for at in [0, 1] {
                assert_eq!(through("main1", pins, at, potential), (Some(31.0), None), "{pins:?} fed at {} {potential}", pins[at]);
            }
        }
        assert_eq!(through("ammeter", ["1", "2"], 0, potential), (Some(31.0), None));
    }
}

#[test]
fn a_protective_device_counts_however_its_poles_are_named() {
    // C63 before 60 m of 2.5 mm² to a motor protection switch, a relay and a motor.
    let seen = |a: [&str; 2]| {
        let mut k = Kit::new();
        let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
        let f1 = k.sym("cb1", 100.0, 40.0, "-F1", "");
        let k1 = k.sym("main1", 100.0, 100.0, "-K1", "");
        let f2 = k.sym("ol1", 100.0, 140.0, "-F2", "");
        let m1 = k.sym("motor3", 100.0, 200.0, "-M1", "");
        for id in [f1, k1, f2] {
            rename(&mut k, id, &a);
        }
        k.wire((l1, ""), (f1, a[0]));
        k.core((f1, a[1]), (k1, a[0]), "-W1", "1");
        k.wire((k1, a[1]), (f2, a[0]));
        k.wire((f2, a[1]), (m1, "U1"));
        k.cable("-W1", "1 2 GNYE", "2.5 mm²", 60.0);
        k.part("-F1", FnKind::Breaker1, "1 2", |p| (p.current, p.tech_data) = ("63 A".into(), "Characteristic: C\nBreaking capacity: 10 kA".into()));
        k.part("-F2", FnKind::Overload, "1 2", |p| p.current = "20 - 30 A".into());
        k.part("-M1", FnKind::Motor3, "", |p| (p.current, p.voltage) = ("10 A".into(), "230 V AC".into()));
        set_f2(&mut k, "30");
        let nl = Netlist::build(&k.prj, true);
        let conns = openecraft_core::analysis::Analysis::build(&k.prj).connections;
        let faults: Vec<_> = openecraft_core::shortcircuit::faults(&k.prj, &nl, &conns).into_iter().map(|f| (f.device.clone(), f.cable.clone(), f.disconnection())).collect();
        let motors: Vec<_> = motor_overloads(&k.prj, &nl).into_iter().map(|o| (o.device.clone(), o.motors.clone(), o.protects())).collect();
        (errors(&k), faults, motors, drops_of(&k)[0].load.clone())
    };
    let plain = seen(["1", "2"]);
    assert_eq!(plain.1, [("-F1".to_string(), "-W1".to_string(), Some(false))]);
    assert_eq!((plain.2.len(), plain.2[0].2, plain.3.as_str()), (1, Some(false), "-M1"), "{plain:?}");
    assert!(plain.0.iter().any(|m| m.contains("less than the 30 A of -F1")), "{plain:?}");
    for pins in [["1/L1", "2/T1"], ["L1", "T1"], ["L1", "L1'"], ["2/T1", "1/L1"], ["IN", "OUT"]] {
        assert_eq!(seen(pins), plain, "{pins:?}");
    }
}

#[test]
fn a_protective_device_that_does_not_tell_its_sides_is_not_verified() {
    // A circuit breaker drawn with a symbol whose points A and K name no pole.
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let f1 = k.sym("diode", 100.0, 40.0, "-F1", "");
    k.prj.pages[0].symbols.last_mut().unwrap().function_def = "fn.cb1".into();
    k.part("-F1", FnKind::Breaker1, "A K", |p| p.current = "63 A".into());
    let e1 = heater(&mut k, 100.0, 100.0, "-E1", "1 A");
    k.wire((l1, ""), (f1, "A"));
    k.wire((f1, "K"), (e1, "1"));
    let said: Vec<_> = openecraft_analysis::checked_analysis(&k.prj).issues.into_iter().filter(|i| i.message().starts_with("-F1: not verified, its connection points do not tell")).map(|i| (i.check.clone(), i.severity)).collect();
    assert_eq!(said, [("short_circuit".to_string(), Severity::Error), ("cable_sizing".to_string(), Severity::Warning)]);
}

#[test]
fn an_outlet_behind_a_contactor_is_limited_by_the_breaker_in_front_of_it() {
    for (sym, a, b) in [("main1", "1", "2"), ("rcd1", "1", "2")] {
        let mut k = Kit::new();
        let l1 = k.sym("pot_l1", 60.0, 20.0, "", "L1");
        let f1 = k.sym("cb1", 60.0, 40.0, "-F1", "");
        let q1 = k.sym(sym, 60.0, 60.0, "-Q1", "");
        let x1 = k.sym("term", 60.0, 100.0, "-X1", "1");
        k.wire((l1, ""), (f1, "1"));
        k.wire((f1, "2"), (q1, a));
        k.core((q1, b), (x1, ""), "-W1", "1");
        k.cable("-W1", "1 2 GNYE", "2.5 mm²", 5.0);
        k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "16 A".into());
        let e1 = heater(&mut k, 60.0, 140.0, "-E1", "5 A");
        behind(&mut k, x1, e1, "1");
        let x2 = k.sym("socket", 120.0, 140.0, "-X2", "");
        let pin = first(&k, x2);
        k.part("-X2", FnKind::SocketOutlet, "", |p| (p.current, p.voltage) = ("16 A".into(), "230 V AC".into()));
        behind(&mut k, x1, x2, &pin);
        let d = drops_of(&k)[0].clone();
        assert_eq!((d.current, d.carries), (Some(16.0), Some(true)), "{sym}: {d:?}");
    }
}

#[test]
fn a_heater_on_three_phases_draws_less_than_on_one() {
    // 9 kW: 13 A at 400 V on three phases, whether its part names the voltage of the line or of an element.
    for voltage in ["400 V AC", "230 V AC"] {
        let (mut k, ends) = feeder(&["L1", "L2", "L3"]);
        let z = k.sym("box4", 60.0, 140.0, "-E1", "");
        k.prj.pages[0].symbols.last_mut().unwrap().function_def = "fn.heater".into();
        k.part("-E1", FnKind::Heater, "1 2 3", |p| (p.power, p.voltage) = ("9 kW".into(), voltage.into()));
        for (i, end) in ends.iter().enumerate() {
            let out = first(&k, *end);
            k.wire((*end, &out), (z, &(i + 1).to_string()));
        }
        let d = drops_of(&k)[0].clone();
        assert!((d.current.unwrap() - 13.0).abs() < 0.05 && d.three_phase, "{voltage}: {d:?}");
        assert_eq!(d.carries, Some(true));
    }
}

#[test]
fn the_loads_of_both_sides_count_where_the_drawing_does_not_tell_the_feed() {
    // No potential and no protective device: a heater of 1 A on one side, a power supply of 40 A on the other.
    let mut k = Kit::new();
    let x1 = k.sym("term", 60.0, 60.0, "-X1", "1");
    let x2 = k.sym("term", 160.0, 60.0, "-X2", "1");
    k.core((x1, ""), (x2, ""), "-W1", "1");
    k.cable("-W1", "1 2", "2.5 mm²", 1.0);
    let e1 = heater(&mut k, 60.0, 140.0, "-E1", "1 A");
    behind(&mut k, x1, e1, "1");
    let t1 = k.sym("psu", 160.0, 140.0, "-T1", "");
    k.part("-T1", FnKind::PowerSupply, "", |p| p.current = "40 A".into());
    behind(&mut k, x2, t1, "L");
    let d = drops_of(&k)[0].clone();
    assert_eq!((d.undirected, d.verdict(4.0)), (true, Some(Verdict::NotVerified)), "{d:?}");
}

#[test]
fn a_drawing_without_a_potential_is_told_once_and_never_passes_between_two_protective_devices() {
    let about = |k: &Kit| -> Vec<(Severity, String)> { openecraft_analysis::checked_analysis(&k.prj).issues.iter().map(|i| (i.severity, i.message())).filter(|x| x.1.contains("feed side is assumed")).collect() };
    // Two cables behind -F1, one after the other, and no potential.
    let (mut k, ends) = feeder(&["L1"]);
    let e1 = heater(&mut k, 60.0, 140.0, "-E1", "1 A");
    behind(&mut k, ends[0], e1, "1");
    let w = k.prj.pages[0].wires.last_mut().unwrap();
    w.set_cable("-W2");
    w.core = "1".into();
    k.cable("-W2", "1 2", "2.5 mm²", 5.0);
    assert_eq!(about(&k), []);
    k.prj.pages[0].symbols.retain(|s| s.sym != "pot_l1");
    assert_eq!(about(&k), [(Severity::Info, "No potential is drawn that feeds -F1, -W1, -W2: the feed side is assumed, for a protective device the odd connection points".to_string())]);
    assert!(drops_of(&k).iter().all(|d| d.current == Some(1.0) && d.verdict(4.0) == Some(Verdict::Pass)), "{:?}", drops_of(&k));
    // A second protective device at the other end: which of them protects the cable is not known.
    let f2 = k.sym("cb1", 160.0, 40.0, "-F2", "");
    k.part("-F2", FnKind::Breaker1, "1 2", |p| p.current = "63 A".into());
    k.wire((f2, "2"), (e1, "1"));
    for d in drops_of(&k) {
        assert_eq!(d.verdict(4.0), Some(Verdict::NotVerified), "{d:?}");
        assert!(d.behind.as_deref().is_some_and(|b| b.contains("-F2")), "{d:?}");
    }
}

#[test]
fn cables_without_a_length_are_told_in_one_message() {
    let (mut k, ends) = feeder(&["L1"]);
    let mut from = ends[0];
    for i in 2..=8 {
        // Each cable behind the one before, to a terminal of the next strip.
        let t = k.sym("term", 60.0, 40.0 + 40.0 * i as f32, &format!("-X{i}"), "1");
        behind(&mut k, from, t, "");
        let w = k.prj.pages[0].wires.last_mut().unwrap();
        w.set_cable(format!("-W{i}"));
        w.core = "1".into();
        k.cable(&format!("-W{i}"), "1 2", "2.5 mm²", 0.0);
        from = t;
    }
    let e1 = heater(&mut k, 60.0, 420.0, "-E1", "1 A");
    behind(&mut k, from, e1, "1");
    let about = |k: &Kit| -> Vec<String> { sizing_of(k).into_iter().map(|x| x.1).filter(|m| m.contains("length missing")).collect() };
    assert_eq!(about(&k), ["Voltage drop not verified for 7 cables, length missing: -W2, -W3, -W4, -W5, -W6, … (7)"]);
    assert!(drops_of(&k).iter().skip(1).all(|d| d.verdict(4.0) == Some(Verdict::NotVerified) && missing(d).len() == 1));
    // One alone by its name.
    k.prj.cables.iter_mut().filter(|c| c.tag != "-W3").for_each(|c| c.length = 1.0);
    assert_eq!(about(&k), ["-W3: voltage drop not verified, length missing"]);
}

#[test]
fn cores_without_names_are_told_apart_by_their_nets() {
    let (mut k, ends) = feeder(&["L1", "L2", "L3"]);
    k.prj.pages[0].wires.iter_mut().filter(|w| !w.cable.is_empty()).for_each(|w| w.core.clear());
    for (i, end) in ends.iter().enumerate() {
        let e = heater(&mut k, 60.0 + 60.0 * i as f32, 140.0, &format!("-E{i}"), "10 A");
        behind(&mut k, *end, e, "1");
    }
    let d = drops_of(&k)[0].clone();
    assert_eq!((d.current, d.loads.len()), (Some(10.0), 1), "{d:?}");
}

#[test]
fn a_device_drawn_as_its_plug_pins_is_a_load() {
    let (mut k, ends) = feeder(&["L1"]);
    let l = k.sym("plug_f", 60.0, 140.0, "-E1", "L");
    k.part("-E1", FnKind::Generic, "L N PE", |p| (p.current, p.voltage) = ("10 A".into(), "3 x 230/400 V AC".into()));
    let pin = first(&k, l);
    behind(&mut k, ends[0], l, &pin);
    let d = drops_of(&k)[0].clone();
    assert_eq!((d.load.as_str(), d.current, missing(&d)), ("-E1", Some(10.0), Vec::new()));
    // A plug connector passes the current on.
    k.prj.parts.last_mut().unwrap().functions[0].kind = FnKind::PlugPin;
    assert_eq!(drops_of(&k)[0].current, None);
}

#[test]
fn a_fuse_link_whose_current_cannot_be_read_is_named() {
    let (mut k, ends) = feeder(&["L1"]);
    let e1 = heater(&mut k, 60.0, 120.0, "-E1", "10 A");
    behind(&mut k, ends[0], e1, "1");
    k.part("-F1", FnKind::Generic, "", |p| (p.subgroup, p.current) = (FUSE_LINK.into(), "63".into()));
    let link = k.prj.parts.last().unwrap().number.clone();
    k.prj.parts.last_mut().unwrap().functions.clear();
    assert_eq!(protective_current(&k.prj, "-F1"), None);
    let said = sizing_of(&k);
    assert!(said.iter().any(|x| x.1.contains("the current \"63\" of its part") && x.1.contains(&link)), "{said:?}");
}

#[test]
fn the_poles_of_a_switch_stay_apart() {
    // Every contact and pass-through symbol with numbered poles: what enters at one leaves at its partner only.
    let mut seen = 0;
    for d in library().iter().filter(|d| d.pins.len() > 2 && matches!(d.func, Func::Main { .. } | Func::Aux(_))) {
        let mut k = Kit::new();
        k.sym(d.key, 100.0, 100.0, "-Q1", "");
        let s = k.prj.pages[0].symbols[0].clone();
        let poles: Vec<(usize, usize)> = (0..s.pins.len()).filter_map(|i| Some((i, partner_pin(&k.prj, &s, i)?))).filter(|(i, j)| i < j).collect();
        let kind = kind_of_symbol(d.key);
        let switching = matches!(kind, Some(FnKind::SwitchNo | FnKind::SwitchNc | FnKind::No | FnKind::Nc | FnKind::PushbuttonNo | FnKind::PushbuttonNc)) || passes_current(&k.prj, &s);
        if poles.len() < 2 || !switching {
            continue;
        }
        seen += 1;
        // Two loads of 10 A, each behind a pole of its own, the cable in front with a core for each.
        let (mut k, ends) = feeder(&["L1", "L2"]);
        let q = k.sym(d.key, 100.0, 140.0, "-Q1", "");
        for (n, (a, b)) in poles.iter().take(2).enumerate() {
            behind(&mut k, ends[n], q, &s.pins[*a]);
            let e = heater(&mut k, 60.0 + 80.0 * n as f32, 240.0, &format!("-E{n}"), "10 A");
            k.wire((q, &s.pins[*b]), (e, "1"));
        }
        assert_eq!(drops_of(&k)[0].current, Some(10.0), "{}", d.key);
    }
    assert!(seen >= 8, "{seen}");
}

/// The coil -K1 on the cable -W1; without a potential the voltage of the circuit is not known.
fn contactor(voltage: &str, data: &str, potential: Option<&str>) -> CableDrop {
    let mut k = Kit::new();
    let x0 = k.sym("term", 60.0, 40.0, "-X0", "1");
    if let Some(label) = potential {
        let p = k.sym("pot_24", 60.0, 20.0, "", label);
        k.wire((p, ""), (x0, ""));
    }
    let x1 = k.sym("term", 60.0, 80.0, "-X1", "1");
    k.core((x0, ""), (x1, ""), "-W1", "1");
    k.cable("-W1", "1 2", "0.75 mm²", 1.0);
    for i in 0..12 {
        let tag = format!("-K{i}");
        let c = k.sym("coil", 60.0 + 20.0 * i as f32, 140.0, &tag, "");
        k.part(&tag, FnKind::Coil, "A1 A2", |p| (p.voltage, p.tech_data) = (voltage.into(), data.into()));
        behind(&mut k, x1, c, "A1");
    }
    drops_of(&k)[0].clone()
}

#[test]
fn the_voltage_of_the_contacts_is_not_that_of_the_coil() {
    // 12 coils of 12 W at 24 V: 6 A, not 0.21 A at the 690 V of the contacts.
    let near = |d: &CableDrop, i: f32| d.current.is_some_and(|c| (c - i).abs() < 0.01);
    let stated = contactor("690 V AC", "Coil voltage: 24 V DC\nCoil power: 12 W", None);
    assert!(near(&stated, 6.0), "{stated:?}");
    // The coil voltage counts before that of the circuit, else that of the circuit.
    let mut k = contactor("690 V AC", "Coil power: 12 W", None);
    assert_eq!((k.current, k.verdict(4.0)), (None, Some(Verdict::NotVerified)));
    assert!(missing(&k).iter().any(|m| m.starts_with("-W1: not verified, the voltage of -K0, -K1")), "{:?}", missing(&k));
    k = contactor("690 V AC", "Coil power: 12 W", Some("L1"));
    assert!(missing(&k).iter().any(|m| m.contains("the voltage of")) || k.current.is_some(), "{k:?}");
    // A stated current needs no voltage.
    assert!(near(&contactor("690 V AC", "Current consumption: 500 mA", None), 6.0));
}

/// Power supply -T1 → breaker -F3 → -W5 → sensor -B1 (drawn as a box) → input of the card -A1, with and without a
/// drawn plus and the function of a sensor assigned.
fn sensor_circuit(plus: bool, assigned: bool) -> CableDrop {
    let mut k = Kit::new();
    let t = k.sym("psu", 60.0, 40.0, "-T1", "");
    let f = k.sym("cb1", 60.0, 100.0, "-F3", "");
    let ids: Vec<u64> = (0..3).map(|i| k.sym("term", 60.0 + 20.0 * i as f32, 140.0, "-X1", &(i + 1).to_string())).collect();
    let b = k.sym("box4", 60.0, 220.0, "-B1", "");
    rename(&mut k, b, &["1", "3", "4", "", "", "", "", ""]);
    if assigned {
        k.prj.pages[0].symbols.last_mut().unwrap().function_def = "fn.proximity".into();
    }
    let a = k.sym("plcbox_di8", 160.0, 40.0, "-A1", "");
    k.wire((t, "L+"), (f, "1"));
    k.wire((f, "2"), (ids[0], ""));
    k.wire((t, "M"), (ids[1], ""));
    k.wire((ids[2], ""), (a, "0"));
    for (i, pin) in ["1", "3", "4"].iter().enumerate() {
        k.core((ids[i], ""), (b, pin), "-W5", &(i + 1).to_string());
    }
    if plus {
        let p = k.sym("pot_24", 20.0, 20.0, "", "+24V");
        k.wire((p, ""), (t, "L+"));
    }
    k.cable("-W5", "1 2 3", "0.34 mm²", 5.0);
    k.part("-F3", FnKind::Breaker1, "1 2", |p| (p.current, p.tech_data) = ("2 A".into(), "Characteristic: C\nBreaking capacity: 10 kA".into()));
    k.part("-T1", FnKind::PowerSupply, "L N PE L+ M", |p| (p.current, p.voltage) = ("5 A".into(), "230 V AC / 24 V DC".into()));
    k.part("-B1", FnKind::Sensor, "1 3 4", |p| (p.voltage, p.tech_data) = ("10 - 30 V DC".into(), "Current consumption: 15 mA".into()));
    k.part("-A1", FnKind::PlcInput, "0 1 2 3 4 5 6 7", |p| p.tech_data = "Current consumption: 200 mA".into());
    drops_of(&k)[0].clone()
}

#[test]
fn the_output_of_a_power_supply_feeds_without_a_drawn_plus() {
    for assigned in [false, true] {
        let (drawn, bare) = (sensor_circuit(true, assigned), sensor_circuit(false, assigned));
        assert_eq!((drawn.current, missing(&drawn)), (Some(0.015), vec![]), "{drawn:?}");
        assert_eq!((bare.current, missing(&bare), bare.assumed), (Some(0.015), vec![], drawn.assumed), "{assigned}: {bare:?}");
    }
}

/// +24V → -W1 → terminal -X1 → the supply of the card -A1 (50 mA), eight valves of 2 A on its outputs; `second`: where
/// a second supply of it is connected.
fn card(points: bool, second: Option<&str>) -> CableDrop {
    let mut k = Kit::new();
    let l = k.sym("pot_24", 60.0, 20.0, "", "+24V");
    let x1 = k.sym("term", 60.0, 60.0, "-X1", "1");
    k.core((l, ""), (x1, ""), "-W1", "1");
    k.cable("-W1", "1 2", "0.75 mm²", 1.0);
    // The outputs on the card or as symbols of their own.
    let a = k.sym("plcbox_do8", 60.0, 120.0, "-A1", "");
    k.part("-A1", FnKind::Generic, "", |p| p.tech_data = "Current consumption: 50 mA".into());
    behind(&mut k, x1, a, "L+");
    for i in 0..8 {
        let tag = format!("-Y{i}");
        let y = k.sym("valve", 40.0 + 20.0 * i as f32, 240.0, &tag, "");
        let pin = first(&k, y);
        k.part(&tag, FnKind::Valve, "", |p| p.tech_data = "Current consumption: 2 A".into());
        if points {
            let o = k.sym("plc_out", 40.0 + 20.0 * i as f32, 200.0, "-A1", &format!("Q0.{i}"));
            k.wire((o, ""), (y, &pin));
        } else {
            k.wire((a, &i.to_string()), (y, &pin));
        }
    }
    if let Some(at) = second {
        let c = k.sym("term", 100.0, 100.0, "-A1", "1L+");
        if at == "same" {
            k.wire((x1, ""), (c, ""));
        } else {
            let p = k.sym("pot_24", 200.0, 20.0, "", "+24V2");
            k.wire((p, ""), (c, ""));
        }
    }
    drops_of(&k)[0].clone()
}

#[test]
fn what_a_card_switches_is_added_to_what_it_takes_itself() {
    for points in [false, true] {
        let d = card(points, None);
        assert!(d.current.is_some_and(|i| (i - 16.05).abs() < 0.01) && d.loads.len() == 9, "{points}: {d:?}");
        assert_eq!(d.verdict(4.0), Some(Verdict::Fail));
        // Its two supplies over the same core.
        let d = card(points, Some("same"));
        assert!(d.current.is_some_and(|i| (i - 16.05).abs() < 0.01), "{points}: {:?} {d:?}", missing(&d));
        // The outputs may be supplied elsewhere: one message.
        let d = card(points, Some("else"));
        assert_eq!((d.current, missing(&d).len()), (Some(0.05), 1), "{points}: {:?} {d:?}", missing(&d));
        assert!(missing(&d)[0].contains("-A1") && d.verdict(4.0) == Some(Verdict::NotVerified));
    }
}

#[test]
fn what_is_behind_a_device_with_a_consumption_of_its_own_counts() {
    let behind_a = |sym: &str, kind: FnKind, pins: [&str; 2], data: fn(&mut openecraft_core::parts::Part)| {
        let (mut k, ends) = feeder(&["L1"]);
        let z = k.sym(sym, 60.0, 120.0, "-Z1", "");
        k.part("-Z1", kind, "", data);
        behind(&mut k, ends[0], z, pins[0]);
        let e = heater(&mut k, 60.0, 240.0, "-E1", "30 A");
        k.wire((z, pins[1]), (e, "1"));
        drops_of(&k)[0].clone()
    };
    let d = behind_a("box1", FnKind::Generic, ["1", "2"], |p| p.tech_data = "Current consumption: 20 mA".into());
    assert!((d.current.unwrap() - 30.02).abs() < 0.01, "{d:?}");
    // The rating of a converter contains what is behind it.
    let d = behind_a("psu", FnKind::PowerSupply, ["L", "L+"], |p| (p.power, p.voltage) = ("120 W".into(), "230 V AC / 24 V DC".into()));
    assert!(d.current.unwrap() < 1.0 && d.loads.len() == 1, "{d:?}");
    // The motor of a soft starter flows through it: its own rating is a limit, no load.
    let starter = |a: &str| {
        let (mut k, ends) = feeder(&["L1", "L2", "L3"]);
        let def = library().iter().find(|d| kind_of_symbol(d.key) == Some(FnKind::SoftStarter)).unwrap();
        let g = k.sym(def.key, 120.0, 140.0, "-G1", "");
        let m = k.sym("motor3", 120.0, 240.0, "-M1", "");
        k.part("-G1", FnKind::SoftStarter, "", |p| p.current = a.into());
        k.part("-M1", FnKind::Motor3, "U1 V1 W1 PE", |p| (p.current, p.voltage) = ("20 A".into(), "400 V AC".into()));
        let s = k.prj.pages[0].symbols.iter().find(|s| s.id == g).unwrap().clone();
        for (i, end) in ends.iter().enumerate() {
            let at = (0..s.pins.len()).filter(|&p| through_partner(&k.prj, &s, p).is_some()).nth(i).unwrap();
            // Slanted: the phases do not touch.
            k.wire((*end, ""), (g, &s.pins[at]));
            k.wire((g, &s.pins[through_partner(&k.prj, &s, at).unwrap()]), (m, ["U1", "V1", "W1"][i]));
        }
        drops_of(&k)[0].clone()
    };
    let (small, large) = (starter("16 A"), starter("25 A"));
    assert_eq!((small.current, large.current), (Some(20.0), Some(20.0)), "{large:?}");
}

/// The kit with a copy of the symbol `of` in the library of its project, and the key of the copy.
fn with_copy(mut k: Kit, of: &str) -> (Kit, String) {
    let copy = openecraft_core::symlib::from_def(&k.prj.symbol(of).unwrap(), &k.prj.symbols);
    let key = copy.key.clone();
    k.prj.symbols.push(copy);
    (k, key)
}

/// What the walk makes of a symbol it makes of a copy of it in the project too.
#[test]
fn copied_symbols_load_a_cable_like_the_ones_they_are_copies_of() {
    let mut other = Vec::new();
    for d in library().iter().filter(|d| d.func != Func::Overview && !d.pins.is_empty()) {
        let Some(kind) = kind_of_symbol(d.key) else { continue };
        let (k, ends) = feeder(&["L1"]);
        let (k, key) = with_copy(k, d.key);
        let (shipped, copied) = (beside(d.key, kind), beside_in((k, ends), &key, kind));
        if shipped != copied {
            other.push(format!("{}: {:?} {:?}, copied {:?} {:?}", d.key, shipped.current, missing(&shipped), copied.current, missing(&copied)));
        }
    }
    assert!(other.is_empty(), "{other:#?}");
}
