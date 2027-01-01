//! Whole circuits after NFPA 79 and NFPA 70, calculated by hand in the comments.

use openecraft_core::geom::{p, P};
use openecraft_core::issue::{Severity, Verdict};
use openecraft_core::netlist::{connections, Netlist};
use openecraft_core::parts::FnKind;
use openecraft_core::sizing::{cable_drops, problems, size_wires};
use openecraft_core::testkit::Kit;

/// A US project: 75 °C insulation, terminals for 60 °C, 30 °C ambient, so that the values are those of the tables.
fn us() -> Kit {
    let mut k = Kit::new();
    k.prj.electrical.standards = vec!["nfpa79".into()];
    k.prj.electrical.supply.voltage = 480.0;
    k.prj.electrical.conditions.ambient = 30.0;
    k.prj.electrical.conditions.nfpa.insulation = Some(75);
    k.prj.electrical.conditions.nfpa.terminals = Some(60);
    k
}

/// The findings but the one that stands in every US project and what is said of the preset conditions and feed sides.
fn all_found(k: &Kit) -> Vec<(Severity, String)> {
    let (nl, open) = (Netlist::build(&k.prj, true), Netlist::build(&k.prj, false));
    let mut all: Vec<_> = problems(&k.prj, &nl, &open, &connections(&k.prj, &nl, &open), &[]).into_iter().map(|i| (i.severity, i.message())).collect();
    all.retain(|i| !["Neutral and other return conductors", "No potential is drawn that feeds", "Current-carrying capacities: the preset"].iter().any(|x| i.1.starts_with(x)));
    all
}

/// The findings without what a result rests on.
fn found(k: &Kit) -> Vec<(Severity, String)> {
    all_found(k).into_iter().filter(|i| !i.1.contains("the result")).collect()
}

/// What the results rest on.
fn rests(k: &Kit) -> Vec<String> {
    all_found(k).into_iter().filter(|i| i.0 == Severity::Info && i.1.contains("the result")).map(|i| i.1).collect()
}

fn size_all(k: &mut Kit, size: &str) {
    k.prj.pages[0].wires.iter_mut().for_each(|w| w.cross_section = size.into());
}

fn set_current(k: &mut Kit, tag: &str, current: &str) {
    let number = k.prj.devices[tag].parts[0].number.clone();
    k.prj.parts.iter_mut().find(|p| p.number == number).unwrap().current = current.into();
}

fn set_tech(k: &mut Kit, tag: &str, data: &str) {
    let number = k.prj.devices[tag].parts[0].number.clone();
    k.prj.parts.iter_mut().find(|p| p.number == number).unwrap().tech_data = data.into();
}

const POLES: [(&str, &str); 3] = [("1", "2"), ("3", "4"), ("5", "6")];

/// The current of table 430.250 at 460 V, as the nameplates of the motors here state it.
fn nameplate(hp: &str) -> String {
    let table = [("1/2 hp", "1.1 A"), ("1 hp", "2.1 A"), ("3 hp", "4.8 A"), ("5 hp", "7.6 A"), ("10 hp", "14 A"), ("100 hp", "124 A")];
    table.iter().find(|x| x.0 == hp).map_or(String::new(), |x| x.1.to_string())
}

/// Breaker -Q`n`, contactor -K`n`, overload relay -F`n` and motor -M`n` of `hp` at `x`; returns the breaker.
fn branch(k: &mut Kit, n: usize, x: f32, y: f32, hp: &str, breaker: &str) -> u64 {
    let q = k.sym("cb3", x, y, &format!("-Q{n}"), "");
    let c = k.sym("main3", x, y + 20.0, &format!("-K{n}"), "");
    let f = k.sym("ol3", x, y + 40.0, &format!("-F{n}"), "");
    let m = k.sym("motor3", x, y + 80.0, &format!("-M{n}"), "");
    for ((line, load), u) in POLES.into_iter().zip(["U1", "V1", "W1"]) {
        k.wire((q, load), (c, line));
        k.wire((c, load), (f, line));
        k.wire((f, load), (m, u));
    }
    k.part(&format!("-Q{n}"), FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = breaker.into());
    let relay = |p: &mut openecraft_core::parts::Part| (p.current, p.tech_data) = ("1 - 25 A".into(), "Trip class: 10".into());
    k.part(&format!("-F{n}"), FnKind::Overload, "1 2 3 4 5 6", relay);
    k.part(&format!("-M{n}"), FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage, p.current) = (hp.into(), "460 V".into(), nameplate(hp)));
    q
}

fn point(k: &Kit, id: u64, pin: &str) -> P {
    let s = k.prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
    k.prj.symbol(&s.sym).unwrap().pin_world(s.pins.iter().position(|x| x == pin).unwrap(), s.pos, s.rot, s.mirror)
}

fn draw(k: &mut Kit, a: P, b: P) {
    let id = k.prj.new_id();
    k.prj.pages[0].wires.push(openecraft_core::model::Wire { id, a, b, ..Default::default() });
}

const TAPS: &str = "-Q0: not verified, wires for less than its ";

/// The findings but the one about the taps of the feeder, which has to be there.
fn but_taps(k: &Kit) -> Vec<(Severity, String)> {
    let mut all = found(k);
    let n = all.len();
    all.retain(|i| !i.1.starts_with(TAPS));
    assert_eq!(all.len() + 1, n, "{all:?}");
    all
}

/// The feeder -Q0 of 45 A with the first `count` of three motor branches: 10, 5 and 3 hp.
fn feeder(count: usize) -> Kit {
    let mut k = us();
    let q0 = k.sym("cb3", 20.0, 20.0, "-Q0", "");
    k.part("-Q0", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = "45 A".into());
    let branches: Vec<u64> = [(1, 60.0, "10 hp", "35 A"), (2, 160.0, "5 hp", "20 A"), (3, 260.0, "3 hp", "15 A")].into_iter().take(count).map(|(n, x, hp, breaker)| branch(&mut k, n, x, 60.0, hp, breaker)).collect();
    // A trunk to three bars, and a wire from each bar to each branch.
    for (i, (line, load)) in POLES.into_iter().enumerate() {
        let (from, y) = (point(&k, q0, load), 36.0 + 4.0 * i as f32);
        let to: Vec<_> = branches.iter().map(|q| point(&k, *q, line)).collect();
        draw(&mut k, from, p(from.x, y));
        draw(&mut k, p(from.x, y), p(to[to.len() - 1].x, y));
        to.into_iter().for_each(|q| draw(&mut k, p(q.x, y), q));
    }
    k
}

/// 10 hp at 460 V: 14 A (table 430.250). Conductors 1.25 × 14 = 17.5 A: 14 AWG carries 15 A, 12 AWG
/// 20 A. Inverse time breaker 2.5 × 14 = 35 A; up to 4 × 14 = 56 A if the motor does not start.
#[test]
fn a_motor_branch_at_480_v() {
    let mut k = us();
    branch(&mut k, 1, 100.0, 40.0, "10 hp", "35 A");
    size_all(&mut k, "12 AWG");
    assert_eq!(found(&k), [], "35 A in front of 20 A conductors is right for a motor");
    size_all(&mut k, "14 AWG");
    let thin = found(&k);
    assert!(!thin.is_empty() && thin.iter().all(|i| i.0 == Severity::Error && i.1.starts_with("Cross-section 14 AWG carries 15 A, -M1 behind -Q1 needs 17.5 A (NFPA 79 12.5.3; ")), "{thin:?}");
    assert!(thin[0].1.contains("table 12.5.1: 14 AWG at 75 °C") && thin[0].1.contains("NFPA 70:2026, table 430.250"), "{thin:?}");
    // Sized to the next conductor that fits, in AWG.
    assert_eq!(size_wires(&mut k.prj, |_, _| Vec::new()), 9);
    assert!(k.prj.pages[0].wires.iter().all(|w| w.cross_section == "12 AWG"));
    assert_eq!((found(&k), size_wires(&mut k.prj, |_, _| Vec::new())), (vec![], 0));
    // 2.5 mm² counts as 14 AWG, 4 mm² as 12 AWG.
    size_all(&mut k, "2.5 mm²");
    assert!(!found(&k).is_empty());
    size_all(&mut k, "4 mm²");
    assert_eq!(found(&k), []);

    set_current(&mut k, "-Q1", "50 A");
    assert_eq!(found(&k), [(Severity::Warning, "-Q1: not verified, 50 A for -M1: above 35 A only if the motor does not start otherwise (NFPA 79:2024, 7.2.10.1.5 to 7.2.10.1.8)".into())]);
    set_tech(&mut k, "-Q1", "Trip type: inverse time");
    set_current(&mut k, "-Q1", "60 A");
    assert_eq!(found(&k), [(Severity::Error, "-Q1: 60 A is above the 56 A allowed for -M1 (NFPA 79:2024, table 7.2.10.1.1, starting duty AC-3 assumed)".into())]);
}

/// 14 AWG for 17.5 A: too thin at 60 °C (15 A), enough at 75 °C (20 A). What decides is told once,
/// not at every wire.
#[test]
fn a_missing_temperature_that_decides_is_told_once() {
    let mut k = us();
    branch(&mut k, 1, 100.0, 40.0, "10 hp", "35 A");
    size_all(&mut k, "14 AWG");
    k.prj.electrical.conditions.nfpa.terminals = None;
    assert_eq!(found(&k), [(Severity::Warning, "Not verified, temperature rating of the terminals missing (Electrical calculations, installation conditions): it decides about -Q1".into())]);
    k.prj.electrical.conditions.nfpa.insulation = None;
    assert_eq!(found(&k), [(Severity::Warning, "Not verified, insulation temperature of the wires missing (Electrical calculations, installation conditions): it decides about -Q1".into())]);
    // 18 AWG is too thin with every insulation, 12 AWG enough with every one.
    size_all(&mut k, "18 AWG");
    assert!(found(&k).iter().any(|i| i.0 == Severity::Error));
    size_all(&mut k, "14 AWG");
    assert_eq!(size_wires(&mut k.prj, |_, _| Vec::new()), 9);
    assert!(k.prj.pages[0].wires.iter().all(|w| w.cross_section == "12 AWG"));
    assert_eq!(found(&k), []);
    // Both kinds of rule sets: NFPA decides and the user is told.
    k.prj.electrical.standards.push("iec60204-1".into());
    assert_eq!(found(&k), [(Severity::Info, "Rule sets of IEC and NFPA are both active: the conductors are sized with NFPA 79:2024".into())]);
}

/// A motor circuit protector trips at once and may be larger: 8 × 14 = 112 A, 11 × 14 = 154 A for some
/// motor designs, but only in a listed combination controller.
#[test]
fn an_instantaneous_trip_breaker_is_no_error() {
    let mut k = us();
    branch(&mut k, 1, 100.0, 40.0, "10 hp", "100 A");
    size_all(&mut k, "12 AWG");
    let only = "only allowed as an instantaneous trip breaker in a listed combination controller";
    let one = |k: &Kit| {
        let mut all = found(k);
        assert_eq!(all.len(), 1, "{all:?}");
        all.remove(0)
    };
    let (severity, text) = one(&k);
    assert!(severity == Severity::Warning && text.contains(only) && text.contains("up to 112 A ("), "{text}");
    set_current(&mut k, "-Q1", "125 A");
    assert!(one(&k).1.contains("up to 154 A for some motor designs"));
    set_current(&mut k, "-Q1", "160 A");
    assert_eq!(one(&k).0, Severity::Error);
    // Its part says how it trips: one that trips at once never passes as an ordinary breaker.
    set_current(&mut k, "-Q1", "30 A");
    assert_eq!(found(&k), []);
    set_tech(&mut k, "-Q1", "Trip type: instantaneous");
    assert!(one(&k).1.contains(only));
}

/// Motors of 14, 7.6 and 4.8 A behind 45 A: 47.4 A are allowed if they run together, 35 A if not.
#[test]
fn whether_motors_run_together_is_stated_at_the_device_or_the_project() {
    use openecraft_core::properties::{set, Object};
    let mut k = feeder(3);
    let q0 = Object::Device("-Q0".into());
    size_all(&mut k, "10 AWG");
    assert!(but_taps(&k)[0].1.contains("35 A are allowed if they are interlocked"));
    assert!(rests(&k).is_empty());
    // One answer for the project settles it, and stands beside every result that rests on it.
    set(&mut k.prj, &Object::Project, "project.motors_together", "yes").unwrap();
    assert_eq!(but_taps(&k), []);
    assert_eq!(rests(&k), ["-Q0: the result rests on the statement for the project that the motors behind a protective device run together"]);
    // 12 AWG is too thin for the sum, and that is known now.
    size_all(&mut k, "12 AWG");
    let thin = but_taps(&k);
    assert!(!thin.is_empty() && thin.iter().all(|i| i.0 == Severity::Error && i.1.ends_with("; the motors run together, stated for the project)")), "{thin:?}");
    // The device wins. Which of three motors run together is still open for the wires; the limit is 35 A.
    set(&mut k.prj, &q0, "device.motors_together", "no").unwrap();
    let messages = but_taps(&k);
    assert!(messages.iter().all(|i| i.0 == Severity::Warning) && messages.iter().any(|i| i.1.contains("need 29.9 A if they run together")), "{messages:?}");
    assert!(messages.iter().any(|i| i.1.contains("above 35 A only if") && i.1.ends_with("; the motors do not all run together, stated at -Q0)")), "{messages:?}");
    // Of two motors that never run together the larger decides: 17.5 A, 35 A.
    let mut k = feeder(2);
    size_all(&mut k, "12 AWG");
    set_current(&mut k, "-Q0", "35 A");
    assert!(!found(&k).is_empty());
    set(&mut k.prj, &q0, "device.motors_together", "no").unwrap();
    assert_eq!(but_taps(&k), []);
}

/// One motor behind two contactors is one motor, never two: reversing, with two phases crossed.
#[test]
fn a_reversing_motor_counts_once() {
    let mut k = us();
    let q = k.sym("cb3", 100.0, 20.0, "-Q1", "");
    let (k1, k2) = (k.sym("main3", 100.0, 60.0, "-K1", ""), k.sym("main3", 160.0, 63.0, "-K2", ""));
    let f = k.sym("ol3", 100.0, 110.0, "-F1", "");
    let m = k.sym("motor3", 100.0, 150.0, "-M1", "");
    for (((line, load), u), crossed) in POLES.into_iter().zip(["U1", "V1", "W1"]).zip(["5", "3", "1"]) {
        k.wire((q, load), (k1, line));
        k.wire((q, load), (k2, line));
        k.wire((k1, load), (f, line));
        k.wire((k2, load), (f, crossed));
        k.wire((f, load), (m, u));
    }
    k.part("-Q1", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = "35 A".into());
    k.part("-F1", FnKind::Overload, "1 2 3 4 5 6", |p| p.current = "11 - 17 A".into());
    k.part("-M1", FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage, p.current) = ("10 hp".into(), "460 V".into(), "14 A".into()));
    size_all(&mut k, "12 AWG");
    assert_eq!(found(&k), [], "17.5 A, not twice the motor");
}

/// The device may only be larger where something else protects the motor against overload and its
/// current is known.
#[test]
fn a_motor_branch_without_its_data_is_not_verified() {
    let mut k = us();
    branch(&mut k, 1, 100.0, 40.0, "", "35 A");
    size_all(&mut k, "12 AWG");
    let relay = (Severity::Warning, "-F1: not verified, rated current of the motor -M1 missing: its overload protection".to_string());
    assert_eq!(found(&k), [(Severity::Warning, "-Q1: not verified, current of -M1 missing".into()), relay]);
    // Neither where the wires carry the device.
    size_all(&mut k, "6 AWG");
    assert_eq!(found(&k).len(), 2);
    size_all(&mut k, "12 AWG");
    // Without horsepower the current of the part counts, and is not the one the standard asks for.
    set_current(&mut k, "-M1", "13 A");
    let amperes = |i: &str| (Severity::Warning, format!("-M1: not verified, its horsepower is missing: calculated with the {i} A of its nameplate, not with NFPA 70:2026, table 430.250"));
    assert_eq!(found(&k), [amperes("13")]);

    let mut k = us();
    let q = k.sym("cb3", 100.0, 40.0, "-Q1", "");
    let m = k.sym("motor3", 100.0, 80.0, "-M1", "");
    for ((_, load), u) in POLES.into_iter().zip(["U1", "V1", "W1"]) {
        k.wire((q, load), (m, u));
    }
    k.part("-Q1", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = "35 A".into());
    k.part("-M1", FnKind::Motor3, "U1 V1 W1", |p| p.current = "14 A".into());
    size_all(&mut k, "12 AWG");
    assert_eq!(found(&k), [(Severity::Warning, "-Q1: not verified, no overload protection found between it and -M1".into()), amperes("14")]);
}

/// 14 A with fuses: 1.75 × 14 = 24.5 A, the next standard size is 25 A; class CC time-delay and
/// the fast classes 3 × 14 = 42 A, 45 A.
#[test]
fn the_class_of_the_fuses_decides() {
    let mut k = us();
    branch(&mut k, 1, 100.0, 40.0, "10 hp", "25 A");
    size_all(&mut k, "12 AWG");
    let part = k.prj.devices["-Q1"].parts[0].number.clone();
    let fuse = |k: &mut Kit, current: &str, class: &str| {
        let p = k.prj.parts.iter_mut().find(|p| p.number == part).unwrap();
        p.functions[0].kind = FnKind::Fuse3;
        (p.current, p.tech_data) = (current.into(), if class.is_empty() { String::new() } else { format!("Fuse class: {class}") });
    };
    let messages = |k: &Kit| found(k).into_iter().map(|i| i.1).collect::<Vec<_>>();
    fuse(&mut k, "25 A", "");
    assert_eq!(messages(&k), [""; 0], "allowed for every class");
    fuse(&mut k, "45 A", "");
    assert_eq!(messages(&k), ["-Q1: not verified, 45 A for -M1: the fuse class is missing, 25 A are allowed for every class (NFPA 79:2024, table 7.2.10.1.1, starting duty AC-3 assumed)"]);
    fuse(&mut k, "45 A", "CC time-delay");
    assert_eq!(messages(&k), [""; 0]);
    fuse(&mut k, "45 A", "J non-time-delay");
    assert_eq!(messages(&k), [""; 0]);
    fuse(&mut k, "45 A", "J time-delay");
    assert_eq!(messages(&k), ["-Q1: 45 A is above the 31.5 A allowed for -M1 (NFPA 79:2024, table 7.2.10.1.1, starting duty AC-3 assumed)"]);
}

/// A 120 V control circuit: 14 AWG behind 15 A, 16 AWG behind 10 A, 18 AWG behind 7 A (240.4(D)).
#[test]
fn a_control_circuit_at_120_v() {
    let mut k = us();
    let f = k.sym("cb1", 100.0, 40.0, "-F1", "");
    let p = k.sym("lamp", 100.0, 80.0, "-P1", "");
    k.wire((f, "2"), (p, "X1"));
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "15 A".into());
    size_all(&mut k, "14 AWG");
    assert_eq!(found(&k), []);
    size_all(&mut k, "18 AWG");
    let small = |rated: &str, size: &str, amps: &str| [(Severity::Warning, format!("-F1: not verified, {rated} A in front of conductors below 14 AWG, {size} carries {amps} A: only right if its output is limited to that (electronic circuit breaker, part data: Trip type and Current limit) or as a tapped control circuit"))];
    assert_eq!(found(&k), small("15", "18 AWG", "7"));
    // The output of an electronic circuit breaker is limited, and its part says so.
    set_tech(&mut k, "-F1", "Trip type: electronic\nCurrent limit: 4 A");
    assert_eq!(found(&k), []);
    assert_eq!(rests(&k), ["-F1: the result for its wires rests on the output limit of 4 A its part states"]);
    // Not of an ordinary one.
    set_tech(&mut k, "-F1", "Current limit: 4 A");
    assert_eq!(found(&k), small("15", "18 AWG", "7"));
    set_tech(&mut k, "-F1", "");
    // With 90 °C insulation and terminals 18 AWG carries 14 A: the limit of small conductors stays.
    k.prj.electrical.conditions.nfpa.insulation = Some(90);
    k.prj.electrical.conditions.nfpa.terminals = Some(90);
    set_current(&mut k, "-F1", "10 A");
    assert_eq!(found(&k), small("10", "18 AWG", "7"));
    size_all(&mut k, "16 AWG");
    assert_eq!(found(&k), []);
    // No rounding up: 24 AWG carries 2 A, not the 10 A of the next standard rating.
    k.prj.electrical.conditions.nfpa.terminals = Some(60);
    size_all(&mut k, "24 AWG");
    assert_eq!(found(&k), small("10", "24 AWG", "2"));
    // A size, an insulation or a table that is not there is said, never taken from IEC.
    size_all(&mut k, "13 AWG");
    assert_eq!(found(&k), [(Severity::Warning, "-F1: not verified, cross-section 13 AWG behind it: the sizing table has no value for this size, material, installation or temperature".into())]);
    size_all(&mut k, "14 AWG");
    // NFPA 70 has the same limit in 240.4(D), and no value for 18 AWG in a raceway.
    k.prj.electrical.conditions.nfpa.tables = "nfpa70-2026".into();
    set_current(&mut k, "-F1", "20 A");
    assert_eq!(found(&k), [(Severity::Error, "Cross-section 14 AWG may be protected with 15 A at most, -F1 has 20 A (NFPA 70:2026 240.4(D))".into())]);
    k.prj.electrical.conditions.nfpa.tables = "nfpa70-2099".into();
    assert!(found(&k)[0].1.contains("not in this version"));
}

/// Motors of 10, 5 and 3 hp at 460 V: 14, 7.6 and 4.8 A. Feeder conductors 1.25 × 14 + 7.6 + 4.8 =
/// 29.9 A: 12 AWG (20 A) is too thin, 10 AWG carries 30 A. Feeder device: the largest branch device allowed, 35 A,
/// and 12.4 A = 47.4 A (430.62(A)); 56 + 12.4 = 68.4 A where the motor does not start otherwise.
#[test]
fn a_feeder_with_several_motors() {
    let mut k = feeder(3);
    size_all(&mut k, "10 AWG");
    // 45 A: allowed if they run together, not if they are interlocked. Told once.
    assert_eq!(but_taps(&k), [(Severity::Warning, "-Q0: not verified, 45 A for -M1, -M2, -M3: 35 A are allowed if they are interlocked, 47.4 A if they run together (NFPA 79:2024, table 7.2.10.1.1, starting duty AC-3 assumed)".into())]);
    set_current(&mut k, "-Q0", "35 A");
    assert_eq!(but_taps(&k), []);
    set_current(&mut k, "-Q0", "60 A");
    let messages: Vec<String> = but_taps(&k).into_iter().map(|i| i.1).collect();
    assert_eq!(messages, ["-Q0: not verified, 60 A for -M1, -M2, -M3: above 47.4 A only if the motor does not start otherwise (NFPA 79:2024, 7.2.10.1.5 to 7.2.10.1.8)"]);
    set_tech(&mut k, "-Q1", "Trip type: inverse time");
    set_current(&mut k, "-Q0", "70 A");
    assert!(but_taps(&k)[0].1.starts_with("-Q0: 70 A is above the 68.4 A allowed for -M1, -M2, -M3"));
    // Conductors that carry the device may have it (430.62(B)): 4 AWG, 70 A.
    size_all(&mut k, "4 AWG");
    assert_eq!(found(&k), []);
    // 20 A do for the largest motor alone (17.5 A), if the others never run with it.
    size_all(&mut k, "12 AWG");
    set_current(&mut k, "-Q0", "45 A");
    let messages: Vec<(Severity, String)> = but_taps(&k);
    assert_eq!(messages.len(), 2, "the wires and the device: {messages:?}");
    assert!(messages[0].0 == Severity::Warning && messages[0].1.starts_with("-Q0: not verified, cross-section 12 AWG carries 20 A: -M1, -M2, -M3 need 29.9 A if they run together"));
    size_all(&mut k, "14 AWG");
    let all = found(&k);
    let wrong = |text: &str| all.iter().any(|i| i.0 == Severity::Error && i.1.contains(text));
    assert!(wrong("carries 15 A, -M1, -M2, -M3 behind -Q0 needs 29.9 A (NFPA 79 12.5.4; "), "{all:?}");
    // The branch to the largest motor too, those to the others not.
    assert!(wrong("carries 15 A, -M1 behind -Q0 needs 17.5 A (NFPA 79 12.5.3; ") && !wrong("15 A, -M2 behind"), "{all:?}");
}

/// 14 A over 300 m of 12 AWG: Z = |6.6 + j0.223| = 6.604 Ω/km (table 9), √3 × 14 × 0.3 × 6.604 = 48 V, 10.4 % of 460 V.
/// Over 60 m 2.1 %.
#[test]
fn the_voltage_drop_recommended_is_no_requirement() {
    let mut k = us();
    let x = k.sym("cb3", 100.0, 40.0, "-Q1", "");
    let m = k.sym("motor3", 100.0, 80.0, "-M1", "");
    for (((_, load), u), core) in POLES.into_iter().zip(["U1", "V1", "W1"]).zip(["1", "2", "3"]) {
        k.core((x, load), (m, u), "-W1", core);
    }
    k.cable("-W1", "1 2 3 GNYE", "12 AWG", 300.0);
    k.part("-M1", FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage, p.current) = ("10 hp".into(), "460 V".into(), "14 A".into()));
    let drops = |k: &Kit| {
        let (nl, open) = (Netlist::build(&k.prj, true), Netlist::build(&k.prj, false));
        cable_drops(&k.prj, &connections(&k.prj, &nl, &open)).remove(0)
    };
    let d = drops(&k);
    let (v, pct) = d.drop.unwrap();
    assert!((v - 48.04).abs() < 0.05 && (pct - 10.44).abs() < 0.02, "{v} {pct}");
    assert_eq!((d.current, d.need, d.ampacity, d.carries), (Some(14.0), Some(17.5), Some(20.0), Some(true)));
    assert!(d.basis.contains("table 12.5.1") && d.basis.contains("chapter 9, table 9") && d.basis.contains("table 430.250"), "{}", d.basis);
    let about = |k: &Kit| found(k).into_iter().filter(|i| i.1.starts_with("-W1")).collect::<Vec<_>>();
    assert_eq!(about(&k), [(Severity::Warning, "-W1: voltage drop 48.0 V (10.4 %) above the 3 % NFPA 70 recommends (a recommendation, not a requirement)".into())]);
    assert_eq!(d.verdict(openecraft_core::sizing::drop_limits(&k.prj).0), Some(Verdict::Pass));
    k.prj.cables[0].length = 60.0;
    assert_eq!(about(&k), []);
    // A limit of the customer is one.
    k.prj.electrical.rule_sets.push(openecraft_core::rules::RuleSet { name: "ACME".into(), active: true, limits: openecraft_core::rules::LimitOverrides { voltage_drop: Some(2.0), ..Default::default() }, ..Default::default() });
    assert!(about(&k)[0].1.ends_with("above 2 %"));
    k.prj.cables[0].cross_section = "14 AWG".into();
    assert!(about(&k).iter().any(|i| i.0 == Severity::Error && i.1.starts_with("-W1: 14 AWG carries 15 A, the load -M1 of 14 A needs 17.5 A")));
}

/// 14 A over 12 AWG, 9.6 V for 60 m: two cables of 80 m have 2.8 % of 460 V each, below the 3 % recommended for one, and
/// together more than the 5 % recommended from the supply on.
#[test]
fn the_voltage_drop_recommended_in_total_counts_over_cables_in_series() {
    use openecraft_core::model::potentials::PotentialKind;
    let mut k = us();
    let x = k.sym("cb3", 100.0, 40.0, "-Q1", "");
    let m = k.sym("motor3", 100.0, 200.0, "-M1", "");
    for (i, (((line, load), u), core)) in POLES.into_iter().zip(["U1", "V1", "W1"]).zip(["1", "2", "3"]).enumerate() {
        let at = k.prj.symbol("cb3").unwrap().pin_world(2 * i + 1, p(100.0, 40.0), 0, false);
        let l = k.sym(["pot_l1", "pot_l2", "pot_l3"][i], at.x, 10.0, "", ["L1", "L2", "L3"][i]);
        k.wire((l, ""), (x, line));
        let t = k.sym("term", at.x, 120.0, "-X1", core);
        k.prj.pages[0].symbols.last_mut().unwrap().pins = vec!["in".into(), "out".into()];
        k.core((x, load), (t, "in"), "-W1", core);
        k.core((t, "out"), (m, u), "-W2", core);
    }
    k.prj.potentials.iter_mut().filter(|d| d.kind == PotentialKind::L).for_each(|d| d.voltage = "480 V".into());
    k.cable("-W1", "1 2 3 GNYE", "12 AWG", 80.0);
    k.cable("-W2", "1 2 3 GNYE", "12 AWG", 80.0);
    k.part("-M1", FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage, p.current) = ("10 hp".into(), "460 V".into(), "14 A".into()));
    let about = |k: &Kit| found(k).into_iter().filter(|i| i.1.contains("voltage drop")).collect::<Vec<_>>();
    assert_eq!(about(&k), [(Severity::Warning, "-W2: voltage drop 25.6 V (5.6 %) from the supply to -M1, above the 5 % NFPA 70 recommends in total (a recommendation, not a requirement): 2.8 % in this cable, 2.8 % in -W1".into())]);
    k.prj.cables[0].length = 60.0;
    assert_eq!(about(&k), []);
}

/// What the next steps bring is said, once for each drive and transformer, however large the wires are.
#[test]
fn drives_and_transformers_never_pass_silently() {
    for (symbol, kind, text) in [
        ("vfd", FnKind::FrequencyConverter, "-T1: not verified, conductors of drives are not checked yet (NFPA 70, 430.122)"),
        ("trafo", FnKind::Transformer, "-T1: not verified, the primary and secondary protection of transformers is not checked yet (NFPA 70, 450.5)"),
    ] {
        let mut k = us();
        let f = k.sym("cb1", 100.0, 40.0, "-F1", "");
        let t = k.sym(symbol, 100.0, 100.0, "-T1", "");
        let pin = k.prj.pages[0].symbols.last().unwrap().pins[0].clone();
        k.wire((f, "2"), (t, &pin));
        k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "15 A".into());
        k.part("-T1", kind, &pin, |p| p.current = "8 A".into());
        for size in ["6 AWG", "14 AWG"] {
            size_all(&mut k, size);
            assert_eq!(found(&k), [(Severity::Warning, text.into())], "{size}");
        }
    }
}

/// The same circuit after IEC 60204-1: 1.5 mm² carry 13.5 A at 40 °C behind 16 A, 2.5 mm² 18.3 A.
#[test]
fn an_iec_circuit_does_not_change() {
    let mut k = Kit::new();
    branch(&mut k, 1, 100.0, 40.0, "10 hp", "16 A");
    size_all(&mut k, "1.5 mm²");
    let found = |k: &Kit| found(k).into_iter().filter(|i| !i.1.starts_with("-F1: not verified, rated current of the motor -M1 missing")).collect::<Vec<_>>();
    assert!(found(&k).iter().all(|i| *i == (Severity::Error, "Cross-section 1.5 mm² carries 13.5 A, less than the 16 A of -Q1".into())));
    assert_eq!(size_wires(&mut k.prj, |_, _| Vec::new()), 9);
    assert!(k.prj.pages[0].wires.iter().all(|w| w.cross_section == "2.5 mm²"));
    assert_eq!(found(&k), []);
}

/// Gives the wires at symbol pin (`tag`, any of its pins) on the line (`true`) or load side a size.
fn size_at(k: &mut Kit, tag: &str, line: bool, size: &str) {
    let prj = &k.prj;
    let s = prj.pages[0].symbols.iter().find(|s| s.tag == tag).unwrap();
    let def = prj.symbol(&s.sym).unwrap();
    let odd = |x: &str| x.parse::<u32>().is_ok_and(|n| (n % 2 == 1) == line);
    let points: Vec<_> = (0..s.pins.len()).filter(|&i| odd(&s.pins[i])).map(|i| def.pin_world(i, s.pos, s.rot, s.mirror)).collect();
    k.prj.pages[0].wires.iter_mut().filter(|w| points.iter().any(|q| w.a.same(*q) || w.b.same(*q))).for_each(|w| w.cross_section = size.into());
}

/// A breaker with an overload relay and a motor for each (hp, relay setting) directly behind it.
fn group(breaker: &str, motors: &[(&str, &str)]) -> Kit {
    let mut k = us();
    let q = k.sym("cb3", 60.0, 20.0, "-Q1", "");
    k.part("-Q1", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = breaker.into());
    for (i, (hp, setting)) in motors.iter().enumerate() {
        let (n, x) = (i + 1, 60.0 + 100.0 * i as f32);
        let f = k.sym("ol3", x, 67.0 + 7.0 * i as f32, &format!("-F{n}"), "");
        let m = k.sym("motor3", x, 120.0, &format!("-M{n}"), "");
        for ((line, load), u) in POLES.into_iter().zip(["U1", "V1", "W1"]) {
            k.wire((q, load), (f, line));
            k.wire((f, load), (m, u));
        }
        k.part(&format!("-F{n}"), FnKind::Overload, "1 2 3 4 5 6", |p| p.current = setting.to_string());
        k.part(&format!("-M{n}"), FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage, p.current) = (hp.to_string(), "460 V".into(), nameplate(hp)));
    }
    k
}

/// 100 hp (124 A) and 3 hp (4.8 A) behind 350 A: right for the large motor, far too large for the
/// 14 AWG to the small one (table 7.2.10.4: 60 A).
#[test]
fn a_thin_branch_to_a_small_motor_behind_a_large_breaker_is_found() {
    let mut k = group("350 A", &[("100 hp", "90 - 130 A"), ("3 hp", "4 - 6 A")]);
    openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Project, "project.motors_together", "yes").unwrap();
    size_all(&mut k, "3/0 AWG");
    // 3/0 AWG for the small motor too: within the table, whose conditions are not checked.
    assert_eq!(found(&k), [(Severity::Warning, "-Q1: not verified, 350 A for the motor group -M1, -M2: the conditions of NFPA 79:2024, table 7.2.10.4 are not checked".into())]);
    size_at(&mut k, "-F2", true, "14 AWG");
    size_at(&mut k, "-F2", false, "14 AWG");
    let text = "Cross-section 14 AWG may be protected with 60 A at most, -Q1 has 350 A (NFPA 79:2024 table 7.2.10.4)";
    let all = found(&k);
    assert!(!all.is_empty() && all.iter().all(|i| *i == (Severity::Error, text.into())), "{all:?}");
    k.prj.electrical.conditions.nfpa.tables = "nfpa70-2026".into();
    let all = found(&k);
    assert!(all.len() == 1 && all[0].0 == Severity::Warning && all[0].1.contains("the thinnest 14 AWG: a person has to check the rules for taps"), "{all:?}");
}

/// The overload protection is set by the nameplate current: 125 % at most, 115 % for every motor.
#[test]
fn an_overload_relay_set_too_high_protects_nothing() {
    let about = |setting: &str| {
        let mut k = group("15 A", &[("3 hp", setting)]);
        size_all(&mut k, "14 AWG");
        found(&k)
    };
    assert_eq!(about("4 - 6 A"), []);
    // 1.15 × 4.8 = 5.52 A, 1.25 × 4.8 = 6 A.
    assert!(about("5.8 - 8 A")[0].1.contains("with a service factor of 1.15"));
    assert_eq!(about("25 - 40 A"), [(Severity::Error, "-F1: set to 25 A or more, above the 6.7 A for the overload protection of -M1 with 4.8 A (NFPA 70:2026, 430.32)".into())]);
    assert_eq!(about(""), [(Severity::Warning, "-F1: not verified, setting range or current setting missing: the overload protection of -M1".into())]);
}

/// A motor protection switch alone: its setting counts, and it needs a listing of its own.
#[test]
fn a_motor_protection_switch_as_the_only_device() {
    let mut k = us();
    let q = k.sym("cb3", 100.0, 40.0, "-Q1", "");
    let m = k.sym("motor3", 100.0, 80.0, "-M1", "");
    for ((_, load), u) in POLES.into_iter().zip(["U1", "V1", "W1"]) {
        k.wire((q, load), (m, u));
    }
    k.part("-Q1", FnKind::MotorProtection, "1 2 3 4 5 6", |p| p.current = "4 - 6 A".into());
    k.part("-M1", FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage, p.current) = ("3 hp".into(), "460 V".into(), "4.8 A".into()));
    size_all(&mut k, "14 AWG");
    let listed = (Severity::Warning, "-Q1: not verified, a motor protection switch as the only device has to be listed as a combination motor controller (type E or F)".to_string());
    assert_eq!(found(&k), std::slice::from_ref(&listed));
    set_current(&mut k, "-Q1", "25 - 40 A");
    let all = found(&k);
    assert!(all.contains(&listed) && all.iter().any(|i| i.0 == Severity::Error && i.1.starts_with("-Q1: set to 25 A or more")), "{all:?}");
}

/// A heater of 40 A on 14 AWG: too thin whatever protects it.
#[test]
fn a_wire_carries_at_least_each_load_beyond_it() {
    let mut k = us();
    let f = k.sym("cb1", 100.0, 40.0, "-F1", "");
    let e = k.sym("heater", 100.0, 80.0, "-E1", "");
    k.wire((f, "2"), (e, "1"));
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "50 A".into());
    k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "40 A".into());
    size_all(&mut k, "14 AWG");
    let all = found(&k);
    // 125 % of a heater: 50 A.
    assert!(all.len() == 1 && all[0].0 == Severity::Error && all[0].1.starts_with("Cross-section 14 AWG carries 15 A, -E1 behind -F1 needs 50 A"), "{all:?}");
    assert_eq!(size_wires(&mut k.prj, |_, _| Vec::new()), 1);
    assert_eq!(k.prj.pages[0].wires[0].cross_section, "6 AWG");
    assert_eq!(found(&k), []);
}

/// 16 AWG for a heater of 6 A behind 10 A: the device has to be made for the size, or a fuse of a
/// fast class.
#[test]
fn power_conductors_below_14_awg_have_conditions() {
    for tables in ["nfpa79-2024", "nfpa70-2026"] {
        let mut k = us();
        k.prj.electrical.conditions.nfpa.tables = tables.into();
        let f = k.sym("cb1", 100.0, 40.0, "-F1", "");
        let e = k.sym("heater", 100.0, 80.0, "-E1", "");
        k.wire((f, "2"), (e, "1"));
        k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "10 A".into());
        k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "6 A".into());
        size_all(&mut k, "16 AWG");
        let all = found(&k);
        assert!(all.len() == 1 && all[0].1.contains("has to be marked for that size or be a fuse of class CC, J, CF or T"), "{tables}: {all:?}");
        set_tech(&mut k, "-F1", "Marked for: 18 AWG, 16 AWG");
        assert_eq!(found(&k), [], "{tables}");
        set_current(&mut k, "-E1", "9 A");
        assert!(found(&k).iter().any(|i| i.0 == Severity::Error), "{tables}: 9 A");
        set_current(&mut k, "-E1", "6 A");
        set_current(&mut k, "-F1", "15 A");
        assert!(found(&k)[0].1.contains("in front of conductors below 14 AWG"), "{tables}");
    }
}

/// The branches of a feeder carry their own motor: 14 AWG to 3 hp behind 45 A is no error, and
/// enlarging the wires leaves it alone.
#[test]
fn a_branch_of_a_feeder_is_not_charged_with_all_motors() {
    let mut k = feeder(3);
    openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Project, "project.motors_together", "yes").unwrap();
    size_all(&mut k, "10 AWG");
    for (tag, line) in [("-Q3", true), ("-Q3", false), ("-F3", false)] {
        size_at(&mut k, tag, line, "14 AWG");
    }
    assert_eq!(but_taps(&k), []);
    assert_eq!(size_wires(&mut k.prj, |_, _| Vec::new()), 0);
    // A coil beside a motor is not charged with it: 18 AWG is a matter of the control circuit.
    let mut k = us();
    let q = branch(&mut k, 1, 100.0, 40.0, "10 hp", "35 A");
    let c = k.sym("coil", 200.0, 60.0, "-K9", "");
    size_all(&mut k, "12 AWG");
    let w = k.wire((q, "2"), (c, "A1"));
    k.prj.pages[0].wires.iter_mut().filter(|x| x.id == w).for_each(|x| x.cross_section = "18 AWG".into());
    let all = found(&k);
    assert!(all.len() == 1 && all[0].0 == Severity::Warning && all[0].1.contains("tapped control circuit"), "{all:?}");
}

/// A main breaker of 100 A with taps to two breakers of 20 A: no error of the main; a trunk that is
/// too thin is one.
#[test]
fn a_main_is_judged_by_its_trunk() {
    let mut k = us();
    let q = k.sym("cb1", 100.0, 20.0, "-Q0", "");
    let x = k.sym("term", 100.0, 50.0, "-X1", "1");
    let trunk = k.wire((q, "2"), (x, &k_pin(&k, x, 0)));
    for (n, at) in [(1, 60.0), (2, 160.0)] {
        let f = k.sym("cb1", at, 90.0 + n as f32, &format!("-F{n}"), "");
        let e = k.sym("heater", at, 130.0, &format!("-E{n}"), "");
        k.wire((x, &k_pin(&k, x, 1)), (f, "1"));
        k.wire((f, "2"), (e, "1"));
        k.part(&format!("-F{n}"), FnKind::Breaker1, "1 2", |p| p.current = "20 A".into());
        k.part(&format!("-E{n}"), FnKind::Heater, "1 2", |p| p.current = "12 A".into());
    }
    k.part("-Q0", FnKind::Breaker1, "1 2", |p| p.current = "100 A".into());
    size_all(&mut k, "12 AWG");
    let set = |k: &mut Kit, size: &str| k.prj.pages[0].wires.iter_mut().filter(|w| w.id == trunk).for_each(|w| w.cross_section = size.into());
    // 1 AWG: 110 A at 60 °C.
    set(&mut k, "1 AWG");
    let all = found(&k);
    assert!(all.len() == 1 && all[0].0 == Severity::Warning && all[0].1.contains("than its 100 A branch off to protective devices or motors, the thinnest 12 AWG"), "{all:?}");
    set(&mut k, "6 AWG");
    let all = found(&k);
    assert!(all.iter().any(|i| i.0 == Severity::Error && i.1.starts_with("Cross-section 6 AWG carries 55 A, less than the 100 A of -Q0")), "{all:?}");
}

fn k_pin(k: &Kit, id: u64, i: usize) -> String {
    k.prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().pins[i].clone()
}

/// NFPA 70, 430.53(A): motors up to 1 hp and 6 A may share 15 A. For a single one it is no error.
#[test]
fn small_motors_may_share_a_device() {
    let mut k = group("15 A", &[("1/2 hp", "0.8 - 1.2 A"), ("1/2 hp", "0.8 - 1.2 A")]);
    k.prj.electrical.conditions.nfpa.tables = "nfpa70-2026".into();
    size_all(&mut k, "14 AWG");
    assert_eq!(found(&k), []);
    let mut k = group("15 A", &[("1/2 hp", "0.8 - 1.2 A")]);
    k.prj.electrical.conditions.nfpa.tables = "nfpa70-2026".into();
    size_all(&mut k, "14 AWG");
    assert!(found(&k).iter().all(|i| i.0 == Severity::Warning), "{:?}", found(&k));
}

/// A drive with 28 A input on 10 AWG behind 30 A.
#[test]
fn a_drive_that_looks_right_is_not_verified() {
    let mut k = us();
    let f = k.sym("cb1", 100.0, 20.0, "-F1", "");
    let t = k.sym("vfd", 100.0, 80.0, "-T1", "");
    k.wire((f, "2"), (t, &k_pin(&k, t, 0)));
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "30 A".into());
    k.part("-T1", FnKind::FrequencyConverter, &k_pin(&k, t, 0), |p| p.current = "28 A".into());
    size_all(&mut k, "10 AWG");
    assert_eq!(found(&k), [(Severity::Warning, "-T1: not verified, conductors of drives are not checked yet (NFPA 70, 430.122)".into())]);
}

/// A cable of 24 cores and a protective one is not one of three conductors: 24 cores × 0.45.
#[test]
fn the_cores_of_a_cable_count() {
    let mut k = us();
    let f = k.sym("cb1", 100.0, 20.0, "-F1", "");
    let p = k.sym("lamp", 100.0, 80.0, "-P1", "");
    k.core((f, "2"), (p, "X1"), "-W1", "1");
    let cores = (1..=24).map(|i| i.to_string()).chain(["GNYE".to_string()]).collect::<Vec<_>>().join(" ");
    k.cable("-W1", &cores, "14 AWG", 10.0);
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "15 A".into());
    k.part("-P1", FnKind::Signal, "", |p| (p.voltage, p.tech_data) = ("230 V AC".into(), "Current consumption: 0.1 A".into()));
    size_all(&mut k, "14 AWG");
    let all = found(&k);
    let open = |all: &[(Severity, String)]| all.iter().any(|i| i.0 == Severity::Warning && i.1.contains("how many cores of its cable carry current is not known"));
    assert!(all.len() == 1 && open(&all), "{all:?}");
    // A number typed by hand never makes it pass.
    for n in [1, 3] {
        k.prj.electrical.conditions.nfpa.conductors = Some(n);
        assert!(open(&found(&k)), "{n}: {:?}", found(&k));
    }
    // Nor are its cores single conductors in free air.
    k.prj.electrical.conditions.nfpa.free_air = true;
    assert!(open(&found(&k)), "{:?}", found(&k));
}

/// 200 heaters along one wire: the loads beyond each piece in one pass of the net.
#[test]
fn many_branches_are_sized_fast() {
    let mut k = us();
    let f = k.sym("cb1", 100.0, 40.0, "-F1", "");
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "50 A".into());
    let start = point(&k, f, "2");
    let y = start.y + 6.0;
    draw(&mut k, start, p(start.x, y));
    for i in 0..200 {
        let x = 120.0 + 12.0 * i as f32;
        let e = k.sym("heater", x, 90.0, &format!("-E{i}"), "");
        k.part(&format!("-E{i}"), FnKind::Heater, "1 2", |p| p.current = "2 A".into());
        let to = point(&k, e, "1");
        draw(&mut k, p(if i == 0 { start.x } else { to.x - 12.0 }, y), p(to.x, y));
        draw(&mut k, p(to.x, y), to);
    }
    size_all(&mut k, "12 AWG");
    let (nl, open) = (Netlist::build(&k.prj, true), Netlist::build(&k.prj, false));
    let start = std::time::Instant::now();
    let found = openecraft_core::sizing::wires(&k.prj, &nl, &open, &[]);
    let time = start.elapsed();
    assert_eq!(found.thin.iter().map(|o| o.wires.len()).sum::<usize>(), 401);
    assert!(time < openecraft_base::timing::limit(std::time::Duration::from_secs(2)), "{time:?}");
}

/// The motor -M`n` of `hp` with its relay -F`n` at `x`, returns the relay.
fn motor(k: &mut Kit, n: usize, x: f32, y: f32, hp: &str) -> u64 {
    let f = k.sym("ol3", x, y, &format!("-F{n}"), "");
    let m = k.sym("motor3", x, y + 40.0, &format!("-M{n}"), "");
    for ((_, load), u) in POLES.into_iter().zip(["U1", "V1", "W1"]) {
        k.wire((f, load), (m, u));
    }
    k.part(&format!("-F{n}"), FnKind::Overload, "1 2 3 4 5 6", |p| p.current = "1 - 25 A".into());
    k.part(&format!("-M{n}"), FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage, p.current) = (hp.into(), "460 V".into(), nameplate(hp)));
    f
}

fn poles(k: &mut Kit, a: u64, a_side: bool, b: u64) {
    for (line, load) in POLES {
        k.wire((a, if a_side { load } else { line }), (b, line));
    }
}

/// -Q1 -> -K1 -> -K2 -> -F1 -> -M1, and -M2 before -K2. A bypass -K3 past both contactors must not
/// make the load of the long way disappear.
#[test]
fn a_bypass_never_hides_a_load() {
    let build = |bypass: bool, breaker: &str, size: &str| {
        let mut k = us();
        let q = k.sym("cb3", 100.0, 20.0, "-Q1", "");
        let (k1, k2) = (k.sym("main3", 100.0, 60.0, "-K1", ""), k.sym("main3", 100.0, 100.0, "-K2", ""));
        k.part("-Q1", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = breaker.into());
        let (f1, f2) = (motor(&mut k, 1, 100.0, 150.0, "10 hp"), motor(&mut k, 2, 300.0, 101.0, "1 hp"));
        poles(&mut k, q, true, k1);
        poles(&mut k, k1, true, k2);
        poles(&mut k, k1, true, f2);
        poles(&mut k, k2, true, f1);
        if bypass {
            let k3 = k.sym("main3", 200.0, 63.0, "-K3", "");
            poles(&mut k, q, true, k3);
            poles(&mut k, k3, true, f1);
        }
        size_all(&mut k, size);
        found(&k)
    };
    // 1.25 × 14 + 2.1 = 19.6 A on 14 AWG, 15 A.
    assert!(build(false, "30 A", "14 AWG").iter().any(|i| i.0 == Severity::Error));
    let with = build(true, "30 A", "14 AWG");
    assert!(with.iter().any(|i| i.1.contains("feed is not known") || i.0 == Severity::Error), "{with:?}");
    assert!(build(true, "35 A", "10 AWG").iter().all(|i| i.0 == Severity::Warning));
}

/// Two motors behind one contactor always run together, whatever is stated.
#[test]
fn motors_nothing_separates_run_together() {
    use openecraft_core::properties::{set, Object};
    let mut k = us();
    let q = k.sym("cb3", 100.0, 20.0, "-Q1", "");
    let k1 = k.sym("main3", 100.0, 60.0, "-K1", "");
    k.part("-Q1", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = "20 A".into());
    let (f1, f2) = (motor(&mut k, 1, 100.0, 110.0, "5 hp"), motor(&mut k, 2, 300.0, 111.0, "5 hp"));
    poles(&mut k, q, true, k1);
    poles(&mut k, k1, true, f1);
    poles(&mut k, k1, true, f2);
    size_all(&mut k, "14 AWG");
    let before = found(&k);
    assert!(!before.is_empty());
    // For the project "no" says nothing.
    set(&mut k.prj, &Object::Project, "project.motors_together", "no").unwrap();
    assert_eq!((found(&k), rests(&k).len()), (before, 0));
    set(&mut k.prj, &Object::Device("-Q1".into()), "device.motors_together", "no").unwrap();
    let after = found(&k);
    assert!(after.iter().any(|i| i.1.contains("no contactor or switch separates them")) && after.iter().any(|i| i.0 == Severity::Error && i.1.contains("needs 17.1 A")), "{after:?}");
}

/// A limit in the part data never settles a motor circuit.
#[test]
fn an_output_limit_does_not_change_the_rules_for_motors() {
    let mut k = us();
    branch(&mut k, 1, 100.0, 40.0, "3 hp", "250 A");
    size_all(&mut k, "14 AWG");
    assert!(found(&k).iter().any(|i| i.0 == Severity::Error));
    for data in ["Current limit: 10 A", "Trip type: electronic\nCurrent limit: 10 A"] {
        set_tech(&mut k, "-Q1", data);
        assert!(found(&k).iter().any(|i| i.0 == Severity::Error && i.1.starts_with("-Q1: 250 A is above")), "{data}: {:?}", found(&k));
    }
}

/// A setting outside the range of the relay is no setting: the nearest end of the range counts.
#[test]
fn the_setting_lies_in_the_range_of_the_relay() {
    use openecraft_core::properties::{set, Object};
    let mut k = group("15 A", &[("3 hp", "25 - 40 A")]);
    size_all(&mut k, "14 AWG");
    set(&mut k.prj, &Object::Device("-F1".into()), "device.current_setting", "5").unwrap();
    assert_eq!(found(&k), [(Severity::Error, "-F1: set to 25 A or more, above the 6.7 A for the overload protection of -M1 with 4.8 A (NFPA 70:2026, 430.32)".into())]);
    // 130 to 140 % is only for a motor that does not start: 6.5 A of 4.8 A.
    let mut k = group("15 A", &[("3 hp", "6.5 - 9 A")]);
    size_all(&mut k, "14 AWG");
    assert!(matches!(&found(&k)[..], [(Severity::Warning, t)] if t.contains("only if -M1 does not start otherwise")), "{:?}", found(&k));
}

/// Two breakers on one net, and one fed from its load side: what the wires feed is not known.
#[test]
fn another_feed_is_never_no_load() {
    let mut k = us();
    let (f1, f2) = (k.sym("cb1", 100.0, 40.0, "-F1", ""), k.sym("cb1", 160.0, 40.0, "-F2", ""));
    let e = k.sym("heater", 100.0, 90.0, "-E1", "");
    k.wire((f1, "2"), (e, "1"));
    k.wire((f2, "2"), (e, "1"));
    for f in ["-F1", "-F2"] {
        k.part(f, FnKind::Breaker1, "1 2", |p| p.current = "15 A".into());
    }
    k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "8 A".into());
    size_all(&mut k, "14 AWG");
    let all = found(&k);
    assert!(["-F1", "-F2"].iter().all(|f| all.iter().any(|i| i.1.starts_with(&format!("{f}: not verified, what wires 14 AWG behind it feed is not known")))), "{all:?}");
}

/// A supply with its load straight on the output.
#[test]
fn the_output_of_a_supply_needs_a_protective_device() {
    let mut k = us();
    let t = k.sym("psu", 100.0, 40.0, "-T1", "");
    let p = k.sym("lamp", 100.0, 100.0, "-P1", "");
    k.wire((t, "L+"), (p, "X1"));
    size_all(&mut k, "22 AWG");
    assert_eq!(found(&k), [(Severity::Warning, "-T1: not verified, wires on its output without a protective device are not checked".into())]);
}

/// Motors on 16 AWG: up to 5.5 A a relay of class 20 at most, above it class 10; class 30 or none stated
/// is never enough.
#[test]
fn small_motor_conductors_need_a_fast_relay() {
    for tables in ["nfpa79-2024", "nfpa70-2026"] {
        for (hp, class, needed) in [("3 hp", "20", None), ("3 hp", "10A", None), ("3 hp", "30", Some(20)), ("3 hp", "", Some(20)), ("5 hp", "10", None), ("5 hp", "20", Some(10))] {
            let mut k = group("10 A", &[(hp, "4 - 8 A")]);
            k.prj.electrical.conditions.nfpa.tables = tables.into();
            set_tech(&mut k, "-Q1", "Marked for: 16 AWG");
            set_tech(&mut k, "-F1", &if class.is_empty() { String::new() } else { format!("Trip class: {class}") });
            size_all(&mut k, "16 AWG");
            let about: Vec<String> = found(&k).into_iter().map(|i| i.1).filter(|m| m.contains("overload relay of class")).collect();
            match needed {
                None => assert!(about.is_empty(), "{tables} {hp} {class}: {about:?}"),
                Some(n) => assert!(about.len() == 1 && about[0].contains(&format!("of class {n} at most")), "{tables} {hp} {class}: {about:?}"),
            }
        }
    }
}

/// -M1 behind 35 A on `size`: its part, its rated current, speed and power, its relay.
fn one_motor(size: &str, part: (&str, &str, &str), set: &[(&str, &str)], relay: &str) -> Kit {
    use openecraft_core::properties::{set as put, Object};
    let mut k = us();
    branch(&mut k, 1, 100.0, 40.0, part.0, "35 A");
    let number = k.prj.devices["-M1"].parts[0].number.clone();
    k.prj.parts.iter_mut().filter(|p| p.number == number).for_each(|p| (p.voltage, p.current) = (part.1.into(), part.2.into()));
    set.iter().for_each(|(key, value)| put(&mut k.prj, &Object::Device("-M1".into()), key, value).unwrap());
    set_current(&mut k, "-F1", relay);
    size_all(&mut k, size);
    k
}

/// NFPA 70, 430.6: 10 hp at 460 V are 14 A for the wires (17.5 A) and the breaker (35 A), whatever is less on
/// the nameplate; the relay is set by the nameplate.
#[test]
fn the_nameplate_sets_the_relay_and_never_shrinks_the_wires() {
    // 12.5 A: 14 AWG (15 A) would do for 1.25 × 12 A.
    let thin = found(&one_motor("14 AWG", ("10 hp", "460 V", "12 A"), &[], "9 - 13 A"));
    assert!(!thin.is_empty() && thin.iter().all(|i| i.0 == Severity::Error && i.1.contains("-M1 behind -Q1 needs 17.5 A")), "{thin:?}");
    assert_eq!(found(&one_motor("12 AWG", ("10 hp", "460 V", "12 A"), &[], "9 - 13 A")), []);
    // The current only at the device, the horsepower at the part.
    assert_eq!(found(&one_motor("12 AWG", ("10 hp", "460 V", ""), &[("device.rated_current", "12")], "9 - 13 A")), []);
    // 1.4 × 12 = 16.8 A, which the 14 A of the table would allow up to 19.6 A.
    let high = found(&one_motor("12 AWG", ("10 hp", "460 V", "12 A"), &[], "17 - 25 A"));
    assert_eq!(high, [(Severity::Error, "-F1: set to 17 A or more, above the 16.8 A for the overload protection of -M1 with 12 A (NFPA 70:2026, 430.32)".into())]);
}

/// 17 A on the nameplate, 14 A in the table: the wires carry 1.25 × 17 = 21.3 A, the breaker stays at 35 A.
#[test]
fn a_nameplate_above_the_table_counts_for_the_wires_alone() {
    let k = one_motor("12 AWG", ("10 hp", "460 V", "17 A"), &[], "14 - 20 A");
    let thin = found(&k);
    assert!(!thin.is_empty() && thin.iter().all(|i| i.1.contains("needs 21.3 A") && i.1.contains("17 A of its nameplate, above the 14 A of NFPA 70:2026, table 430.250")), "{thin:?}");
    let mut k = one_motor("10 AWG", ("10 hp", "460 V", "17 A"), &[], "14 - 20 A");
    assert_eq!(found(&k), []);
    set_current(&mut k, "-Q1", "40 A");
    let all = found(&k);
    assert!(all.len() == 1 && all[0].1.contains("above 35 A only if"), "{all:?}");
}

/// A relay set too low, one without a motor and one no protective device leads to are told, each once.
#[test]
fn a_relay_is_never_passed_over() {
    let about = |k: &Kit| found(k).into_iter().filter(|i| i.1.starts_with("-F1")).collect::<Vec<_>>();
    // 4.8 A of the table for 3 hp, and 4.5 A on the nameplate.
    let mut k = group("15 A", &[("3 hp", "1 - 2 A")]);
    size_all(&mut k, "14 AWG");
    let low = |amps: &str| [(Severity::Warning, format!("-F1: cannot be set to the {amps} A of -M1, its highest setting is 2 A"))];
    assert_eq!(about(&k), low("4.8"));
    set_current(&mut k, "-M1", "4.5 A");
    assert_eq!(about(&k), low("4.5"));
    // Too high: the limits of the NFPA alone.
    set_current(&mut k, "-F1", "25 - 40 A");
    assert!(matches!(&about(&k)[..], [(Severity::Error, t)] if t.contains("NFPA 70:2026, 430.32")), "{:?}", about(&k));

    let mut k = us();
    let f = motor(&mut k, 1, 100.0, 60.0, "3 hp");
    set_current(&mut k, "-F1", "25 - 40 A");
    assert!(matches!(&about(&k)[..], [(Severity::Error, t)] if t.contains("NFPA 70:2026, 430.32")), "without a breaker: {:?}", about(&k));
    set_current(&mut k, "-F1", "");
    assert!(matches!(&about(&k)[..], [(Severity::Warning, t)] if t.contains("setting range or current setting missing")), "{:?}", about(&k));
    // The motor taken away.
    set_current(&mut k, "-F1", "4 - 6 A");
    k.prj.pages[0].symbols.retain(|s| s.id == f);
    assert_eq!(about(&k), [(Severity::Warning, "-F1: not verified, no motor found behind it: its overload protection".into())]);
}

/// Star-delta with the relay behind the line contactor, in the windings: it carries 14 / √3 = 8.1 A there, 1.4 times
/// that are 11.3 A.
#[test]
fn a_relay_in_the_windings_is_set_by_their_current() {
    let build = |setting: &str| {
        let mut k = us();
        let q = k.sym("cb3", 100.0, 20.0, "-Q1", "");
        let (k1, k2, k3) = (k.sym("main3", 100.0, 60.0, "-K1", ""), k.sym("main3", 200.0, 63.0, "-K2", ""), k.sym("main3", 300.0, 170.0, "-K3", ""));
        let f = k.sym("ol3", 100.0, 90.0, "-F1", "");
        let m = k.sym("motor3_6", 100.0, 130.0, "-M1", "");
        for (((line, load), one), other) in POLES.into_iter().zip(["U1", "V1", "W1"]).zip(["W2", "U2", "V2"]) {
            k.wire((q, load), (k1, line));
            k.wire((q, load), (k2, line));
            k.wire((k1, load), (f, line));
            k.wire((f, load), (m, one));
            k.wire((k2, load), (m, other));
            k.wire((m, other), (k3, line));
        }
        k.wire((k3, "2"), (k3, "4"));
        k.wire((k3, "4"), (k3, "6"));
        k.part("-Q1", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = "35 A".into());
        k.part("-F1", FnKind::Overload, "1 2 3 4 5 6", |p| p.current = setting.into());
        k.part("-M1", FnKind::Motor3, "", |p| (p.power, p.voltage, p.current) = ("10 hp".into(), "460 V".into(), "14 A".into()));
        size_all(&mut k, "12 AWG");
        found(&k)
    };
    let about = |all: &[(Severity, String)]| all.iter().filter(|i| i.1.contains("overload protection")).cloned().collect::<Vec<_>>();
    assert_eq!(about(&build("7 - 10 A")), []);
    assert_eq!(about(&build("12 - 16 A")), [(Severity::Error, "-F1: set to 12 A or more, above the 11.3 A for the overload protection of -M1 with 8.1 A (NFPA 70:2026, 430.32)".into())]);
}

/// Below 1200 rpm the larger current counts for the wires, the smaller for the breaker.
#[test]
fn a_slow_motor_takes_the_worse_of_nameplate_and_table() {
    for speed in ["1160", "900"] {
        // Nameplate 18 A: 22.5 A for the wires, 2.5 × 14 = 35 A for the breaker.
        let thin = found(&one_motor("12 AWG", ("10 hp", "460 V", "18 A"), &[("device.speed", speed)], "14 - 20 A"));
        let basis = format!("at {speed} rpm the larger of its nameplate, 18 A, and NFPA 70:2026, table 430.250, 14 A, for the conductors, the smaller for the protective device");
        assert!(!thin.is_empty() && thin.iter().all(|i| i.1.contains("needs 22.5 A") && i.1.contains(&basis)), "{thin:?}");
        assert_eq!(found(&one_motor("10 AWG", ("10 hp", "460 V", "18 A"), &[("device.speed", speed)], "14 - 20 A")), []);
        // Nameplate 12 A: 17.5 A for the wires, 2.5 × 12 = 30 A for the breaker of 35 A.
        let device = found(&one_motor("12 AWG", ("10 hp", "460 V", "12 A"), &[("device.speed", speed)], "9 - 13 A"));
        assert!(device.len() == 1 && device[0].1.contains("above 30 A only if"), "{device:?}");
        let open = found(&one_motor("12 AWG", ("10 hp", "460 V", ""), &[("device.speed", speed)], "9 - 14 A"));
        assert_eq!(open, [(Severity::Warning, format!("-M1: not verified, its rated current is missing: at {speed} rpm that of NFPA 70:2026, table 430.250 may not be enough")), (Severity::Warning, "-F1: not verified, rated current of the motor -M1 missing: its overload protection".into())]);
    }
    assert_eq!(found(&one_motor("12 AWG", ("10 hp", "460 V", "12 A"), &[("device.speed", "1750")], "9 - 13 A")), []);
}

/// 7.5 kW are 10.06 hp and 400 V no column: never taken as 10 hp at 460 V, and never silent.
#[test]
fn a_motor_the_tables_do_not_have_is_not_verified() {
    let open = |power: &str, volts: &str| [(Severity::Warning, format!("-M1: not verified, {power} at {volts} V is not in NFPA 70:2026, table 430.250: calculated with the 14.8 A of its nameplate"))];
    for (power, volts) in [("7.5 kW", "400"), ("7.5 kW", "460"), ("10 hp", "400")] {
        let k = one_motor("12 AWG", (power, &format!("{volts} V"), "14.8 A"), &[], "11 - 16 A");
        assert_eq!(found(&k), open(power, volts), "{power} {volts}");
    }
    // Set for the device: its own power without a current says nothing of the current of its part.
    let k = one_motor("12 AWG", ("", "460 V", ""), &[("device.rated_power", "7500"), ("device.rated_current", "14.8")], "11 - 16 A");
    assert_eq!(found(&k), open("7.5 kW", "460"));
    // The breaker is too large for 14.8 A, but another current may be the right one.
    let mut k = one_motor("12 AWG", ("7.5 kW", "400 V", "14.8 A"), &[], "11 - 16 A");
    set_current(&mut k, "-Q1", "175 A");
    let all = found(&k);
    assert!(all.iter().all(|i| i.0 == Severity::Warning) && all.iter().any(|i| i.1.contains("whether its 175 A are right for the motors")), "{all:?}");
}

/// 7457 W set for the device are 10 hp; a motor above 500 hp counts with its nameplate.
#[test]
fn the_power_of_the_device_finds_its_row() {
    let thin = found(&one_motor("14 AWG", ("5 hp", "460 V", ""), &[("device.rated_power", "7457"), ("device.rated_current", "13")], "9 - 14 A"));
    assert!(!thin.is_empty() && thin.iter().all(|i| i.1.contains("needs 17.5 A")), "{thin:?}");
    let large = found(&one_motor("14 AWG", ("900 hp", "460 V", "1000 A"), &[], "900 - 1100 A"));
    assert!(!large.is_empty() && large.iter().all(|i| i.0 == Severity::Error && i.1.contains("needs 1250 A") && i.1.contains("its power is above NFPA 70:2026, table 430.250")), "{large:?}");
}

/// A cable carries the same motor by the same current, and says the same about it once.
#[test]
fn a_cable_reads_the_motor_as_the_wires_do() {
    let mut k = us();
    let q = k.sym("cb3", 100.0, 40.0, "-Q1", "");
    let m = k.sym("motor3", 100.0, 80.0, "-M1", "");
    for (((_, load), u), core) in POLES.into_iter().zip(["U1", "V1", "W1"]).zip(["1", "2", "3"]) {
        k.core((q, load), (m, u), "-W1", core);
    }
    k.cable("-W1", "1 2 3 GNYE", "12 AWG", 5.0);
    k.part("-Q1", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = "35 A".into());
    k.part("-M1", FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage, p.current) = ("7.5 kW".into(), "400 V".into(), "14.8 A".into()));
    k.prj.electrical.supply.voltage = 400.0;
    let (nl, open) = (Netlist::build(&k.prj, true), Netlist::build(&k.prj, false));
    let d = cable_drops(&k.prj, &connections(&k.prj, &nl, &open)).remove(0);
    assert_eq!((d.current, d.need, d.carries, d.verdict(3.0)), (Some(14.8), Some(18.5), Some(true), Some(Verdict::NotVerified)));
    assert_eq!(found(&k).iter().filter(|i| i.1.contains("7.5 kW at 400 V is not in")).count(), 1);
}

/// `n` breakers of `rated` that feed one bar, and `loads` heaters of 8 A on it, each over a wire of its own.
fn bar(n: usize, rated: &str, loads: usize) -> Kit {
    let mut k = us();
    let bar = |i: usize| 60.0 + 12.0 * i as f32;
    for i in 0..n {
        let f = k.sym("cb1", bar(i), 40.0, &format!("-F{}", i + 1), "");
        k.part(&format!("-F{}", i + 1), FnKind::Breaker1, "1 2", |p| p.current = rated.into());
        let out = point(&k, f, "2");
        draw(&mut k, out, p(out.x, 60.0));
    }
    for i in 0..loads {
        let e = k.sym("heater", bar(n + i), 90.0, &format!("-E{}", i + 1), "");
        k.part(&format!("-E{}", i + 1), FnKind::Heater, "1 2", |p| p.current = "8 A".into());
        let to = point(&k, e, "1");
        draw(&mut k, p(to.x, 60.0), to);
    }
    for i in 1..n + loads {
        draw(&mut k, p(bar(i - 1), 60.0), p(bar(i), 60.0));
    }
    k
}

/// Breakers on one bar share the walk behind them, and each says the same: what the bar feeds is not known, while a
/// branch to one heater feeds that heater, whichever breaker asks.
#[test]
fn every_feeder_of_a_bar_judges_its_branches() {
    let mut k = bar(3, "50 A", 2);
    size_all(&mut k, "14 AWG");
    let all = found(&k);
    for f in ["-F1", "-F2", "-F3"] {
        assert!(all.iter().any(|i| i.0 == Severity::Warning && i.1.starts_with(&format!("{f}: not verified, what wires 14 AWG behind it feed is not known"))), "{f}: {all:?}");
        // 14 AWG: 15 A at most.
        assert!(all.iter().any(|i| i.0 == Severity::Error && i.1.contains(&format!("{f} has 50 A"))), "{f}: {all:?}");
    }
}

/// 60 breakers on a bar with 600 loads: the loads beyond the wires are looked for once, not for each breaker.
#[test]
fn many_feeders_of_a_bar_are_sized_fast() {
    let mut k = bar(60, "15 A", 600);
    size_all(&mut k, "14 AWG");
    let (nl, open) = (Netlist::build(&k.prj, true), Netlist::build(&k.prj, false));
    let start = std::time::Instant::now();
    let found = openecraft_core::sizing::wires(&k.prj, &nl, &open, &[]);
    let time = start.elapsed();
    assert_eq!(found.unknown.iter().filter(|u| u.0.text().contains("feed is not known")).count(), 60);
    assert!(time < openecraft_base::timing::limit(std::time::Duration::from_secs(3)), "{time:?}");
}

/// *Size wires* only makes wires thicker, and what it writes is right.
#[test]
fn sizing_never_makes_a_wire_thinner() {
    let area = |k: &Kit| k.prj.pages[0].wires.iter().map(|w| openecraft_core::conductors::Size::parse(&w.cross_section).unwrap().mm2()).collect::<Vec<_>>();
    let mut all: Vec<(String, Kit)> = Vec::new();
    for (main, size) in [("50 A", "8 AWG"), ("100 A", "3 AWG"), ("30 A", "10 AWG")] {
        let mut k = us();
        let (q, f, e) = (k.sym("cb1", 100.0, 20.0, "-Q0", ""), k.sym("cb1", 100.0, 60.0, "-F1", ""), k.sym("heater", 100.0, 100.0, "-E1", ""));
        k.wire((q, "2"), (f, "1"));
        k.wire((f, "2"), (e, "1"));
        for (tag, i) in [("-Q0", main), ("-F1", "15 A")] {
            k.part(tag, FnKind::Breaker1, "1 2", |p| p.current = i.into());
        }
        k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "8 A".into());
        size_all(&mut k, size);
        all.push((main.into(), k));
    }
    for size in ["18 AWG", "14 AWG", "12 AWG", "8 AWG", "4 mm²"] {
        let mut k = feeder(3);
        size_all(&mut k, size);
        all.push((format!("feeder {size}"), k));
    }
    for (name, mut k) in all {
        for (insulation, ambient) in [(None, 40.0), (Some(75), 30.0)] {
            (k.prj.electrical.conditions.nfpa.insulation, k.prj.electrical.conditions.ambient) = (insulation, ambient);
            let (before, errors) = (area(&k), found(&k).iter().filter(|i| i.0 == Severity::Error).count());
            size_wires(&mut k.prj, |_, _| Vec::new());
            assert!(area(&k).iter().zip(&before).all(|(a, b)| a >= b), "{name} {insulation:?}: thinner");
            let after = found(&k);
            assert!(after.iter().filter(|i| i.0 == Severity::Error).count() <= errors && !after.iter().any(|i| i.0 == Severity::Error && i.1.starts_with("Cross-section")), "{name} {insulation:?}: {after:?}");
            assert_eq!(size_wires(&mut k.prj, |_, _| Vec::new()), 0, "{name} {insulation:?}: not done in one go");
        }
    }
}

/// Heater of 40 A behind 50 A: a size that could be AWG or mm², or has more to it, is told; 1/0 is AWG.
#[test]
fn a_size_without_a_unit_is_not_verified() {
    let about = |size: &str| {
        let mut k = us();
        let (f, e) = (k.sym("cb1", 100.0, 40.0, "-F1", ""), k.sym("heater", 100.0, 80.0, "-E1", ""));
        k.wire((f, "2"), (e, "1"));
        k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "50 A".into());
        k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "40 A".into());
        size_all(&mut k, size);
        found(&k)
    };
    for size in ["14", "14/3", "14 THHN", "250", "3 AWG 14", "10"] {
        assert!(matches!(&about(size)[..], [(Severity::Warning, t)] if t.contains("its size cannot be read")), "{size}: {:?}", about(size));
    }
    for size in ["1/0", "2/0", "4/0", "AWG 1/0", "250 kcmil", "35", "16 mm²"] {
        assert_eq!(about(size), [], "{size}");
    }
    assert!(about("2.5").iter().all(|i| i.0 == Severity::Error) && !about("2.5").is_empty());
}

/// A motor without overload protection is told whatever its wires carry, and so is a DC motor.
#[test]
fn a_motor_without_overload_protection_is_never_silent() {
    for (kind, symbol, rated, size) in [(FnKind::Motor3, "motor3", "35 A", "8 AWG"), (FnKind::Motor3, "motor3", "35 A", "10 AWG"), (FnKind::Motor3, "motor3", "20 A", "12 AWG"), (FnKind::MotorDc, "motor_dc", "200 A", "4/0 AWG")] {
        let mut k = us();
        let (q, m) = (k.sym("cb3", 100.0, 40.0, "-Q1", ""), k.sym(symbol, 100.0, 80.0, "-M1", ""));
        let pins = k.prj.pages[0].symbols.iter().find(|s| s.id == m).unwrap().pins.clone();
        for ((_, load), u) in POLES.into_iter().zip(pins.iter().filter(|p| *p != "PE")) {
            k.wire((q, load), (m, u));
        }
        k.part("-Q1", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = rated.into());
        k.part("-M1", kind, "", |p| (p.power, p.voltage, p.current) = ("10 hp".into(), "460 V".into(), "14 A".into()));
        size_all(&mut k, size);
        let bare = "-Q1: not verified, no overload protection found between it and -M1";
        assert_eq!(found(&k).iter().filter(|i| i.1 == bare).count(), 1, "{kind:?} {size}: {:?}", found(&k));
    }
    // With a relay the rules for the DC motor are still not checked.
    let mut k = us();
    let (q, f, m) = (k.sym("cb1", 100.0, 40.0, "-Q1", ""), k.sym("ol3", 100.0, 80.0, "-F1", ""), k.sym("motor_dc", 100.0, 120.0, "-M1", ""));
    k.wire((q, "2"), (f, "1"));
    k.wire((f, "2"), (m, &k_pin(&k, m, 0)));
    k.part("-Q1", FnKind::Breaker1, "1 2", |p| p.current = "200 A".into());
    k.part("-F1", FnKind::Overload, "1 2 3 4 5 6", |p| p.current = "9 - 13 A".into());
    k.part("-M1", FnKind::MotorDc, "", |p| (p.voltage, p.current) = ("240 V".into(), "10 A".into()));
    size_all(&mut k, "4/0 AWG");
    assert_eq!(found(&k), [(Severity::Warning, "-Q1: not verified, the rules for the DC motor -M1 are not checked".into())]);
}

/// Without the current of its nameplate the relay of a motor is not verified, however it is set.
#[test]
fn a_relay_is_judged_by_the_nameplate_alone() {
    let missing = "-F1: not verified, rated current of the motor -M1 missing: its overload protection";
    for relay in ["16 - 20 A", "9 - 13 A", "0.1 - 0.16 A"] {
        let k = one_motor("12 AWG", ("10 hp", "460 V", ""), &[], relay);
        assert_eq!(found(&k), [(Severity::Warning, missing.into())], "{relay}");
    }
    let mut k = one_motor("12 AWG", ("10 hp", "460 V", "14 A"), &[], "7 - 20 A");
    openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Device("-F1".into()), "device.current_setting", "9").unwrap();
    assert_eq!(found(&k), [(Severity::Warning, "-F1: set to 9 A, below the 14 A of -M1: it trips before their rated load".into())]);
    // Behind a drive, and behind a breaker without a rating.
    let mut k = us();
    let (q, d) = (k.sym("cb3", 100.0, 20.0, "-Q1", ""), k.sym("vfd", 100.0, 60.0, "-T1", ""));
    let f = motor(&mut k, 1, 100.0, 110.0, "3 hp");
    for (((line, load), l), u) in POLES.into_iter().zip(["L1", "L2", "L3"]).zip(["U", "V", "W"]) {
        k.wire((q, load), (d, l));
        k.wire((d, u), (f, line));
    }
    k.part("-Q1", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = "15 A".into());
    k.part("-T1", FnKind::FrequencyConverter, "", |p| p.current = "6 A".into());
    set_current(&mut k, "-F1", "25 - 40 A");
    size_all(&mut k, "14 AWG");
    assert!(found(&k).iter().any(|i| i.0 == Severity::Error && i.1.starts_with("-F1: set to 25 A or more")), "{:?}", found(&k));
    let mut k = group("15 A", &[("3 hp", "25 - 40 A")]);
    size_all(&mut k, "14 AWG");
    set_current(&mut k, "-Q1", "");
    assert!(found(&k).iter().any(|i| i.0 == Severity::Error && i.1.starts_with("-F1: set to 25 A or more")), "{:?}", found(&k));
}

/// The voltage of the circuit counts, not the one the part or the project names.
#[test]
fn a_motor_takes_the_voltage_of_its_circuit() {
    use openecraft_core::model::potentials::PotentialKind;
    // 1 hp between L1 and N of 240 V on two phases: 115 V, 16 A, 1.25 x 16 = 20 A.
    let mut k = us();
    k.prj.electrical.supply.voltage = 240.0;
    k.prj.potentials.iter_mut().for_each(|d| match d.kind {
        PotentialKind::L => d.voltage = "240 V".into(),
        PotentialKind::N => d.voltage = "120 V".into(),
        _ => {}
    });
    let (l, n) = (k.sym("pot_l1", 100.0, 10.0, "", "L1"), k.sym("pot_n", 160.0, 10.0, "", "N"));
    k.sym("pot_l2", 220.0, 10.0, "", "L2");
    let (q, f, m) = (k.sym("cb1", 100.0, 40.0, "-Q1", ""), k.sym("ol3", 100.0, 80.0, "-F1", ""), k.sym("motor1", 100.0, 130.0, "-M1", ""));
    let pins = k.prj.pages[0].symbols.iter().find(|s| s.id == m).unwrap().pins.clone();
    k.wire((l, ""), (q, "1"));
    k.wire((q, "2"), (f, "1"));
    k.wire((f, "2"), (m, &pins[0]));
    k.wire((m, &pins[1]), (n, ""));
    k.part("-Q1", FnKind::Breaker1, "1 2", |p| p.current = "20 A".into());
    k.part("-F1", FnKind::Overload, "1 2 3 4 5 6", |p| p.current = "14 - 20 A".into());
    k.part("-M1", FnKind::Motor1, "", |p| (p.power, p.current) = ("1 hp".into(), "16 A".into()));
    size_all(&mut k, "14 AWG");
    let all = found(&k);
    assert!(all.iter().any(|i| i.0 == Severity::Error && i.1.contains("-M1 behind -Q1 needs 20 A")), "{pins:?} {all:?}");

    // 10 hp for 208-230/460 V: 30.8 A on 208 V, 14 A on 480 V; not told, the lowest counts and is not verified.
    let drawn = |supply: f32, volts: &str, part: &str| {
        let mut k = feeder(1);
        k.prj.electrical.supply.voltage = supply;
        k.prj.potentials.iter_mut().filter(|d| d.kind == PotentialKind::L).for_each(|d| d.voltage = volts.into());
        if !volts.is_empty() {
            let q = k.prj.pages[0].symbols.iter().find(|s| s.tag == "-Q0").unwrap().id;
            for (i, (line, _)) in POLES.into_iter().enumerate() {
                let l = k.sym(["pot_l1", "pot_l2", "pot_l3"][i], 5.0 + 30.0 * i as f32, 2.0, "", ["L1", "L2", "L3"][i]);
                k.wire((l, ""), (q, line));
            }
        }
        let number = k.prj.devices["-M1"].parts[0].number.clone();
        k.prj.parts.iter_mut().filter(|p| p.number == number).for_each(|p| p.voltage = part.into());
        size_all(&mut k, "14 AWG");
        found(&k).into_iter().map(|i| i.1).collect::<Vec<_>>()
    };
    let needs = |all: &[String], amps: &str| all.iter().any(|t| t.contains(&format!("needs {amps} A")));
    assert!(needs(&drawn(208.0, "208 V", "208-230/460 V"), "38.5"), "{:?}", drawn(208.0, "208 V", "208-230/460 V"));
    assert!(needs(&drawn(480.0, "480 V", "208-230/460 V"), "17.5"), "{:?}", drawn(480.0, "480 V", "208-230/460 V"));
    let open = drawn(480.0, "", "208-230/460 V");
    assert!(needs(&open, "38.5") && open.iter().any(|t| t.starts_with("-M1: not verified, the voltage of its circuit is not known")), "{open:?}");
    // Behind a transformer of 480 V to 208 V in a project of 480 V.
    let mut k = feeder(1);
    let t = k.sym("trafo3", 20.0, -40.0, "-T1", "");
    let pins: Vec<String> = k.prj.pages[0].symbols.last().unwrap().pins.iter().filter(|p| p.starts_with("2.") || p.starts_with("2")).cloned().collect();
    let q = k.prj.pages[0].symbols.iter().find(|s| s.tag == "-Q0").unwrap().id;
    for ((line, _), pin) in POLES.into_iter().zip(&pins) {
        k.wire((t, pin), (q, line));
    }
    k.part("-T1", FnKind::Transformer, "", |p| p.voltage = "480 V / 208 V".into());
    let number = k.prj.devices["-M1"].parts[0].number.clone();
    k.prj.parts.iter_mut().filter(|p| p.number == number).for_each(|p| p.voltage = "208-230/460 V".into());
    size_all(&mut k, "14 AWG");
    let all: Vec<String> = found(&k).into_iter().map(|i| i.1).collect();
    assert!(needs(&all, "38.5") && !all.iter().any(|t| t.starts_with("-M1: not verified, the voltage of its circuit")), "{pins:?} {all:?}");
    let wrong = drawn(208.0, "208 V", "460 V");
    assert!(wrong.iter().any(|t| t == "-M1: not verified, its part is made for 460 V, but its circuit has 208 V"), "{wrong:?}");
}

/// 14 A: time-delay fuses up to 25 A (175 %), fast ones 45 A (300 %).
#[test]
fn fuses_of_an_unknown_speed_are_not_taken_as_fast() {
    let about = |class: &str, rated: &str| {
        let mut k = us();
        k.prj.electrical.conditions.nfpa.tables = "nfpa70-2026".into();
        branch(&mut k, 1, 100.0, 40.0, "10 hp", rated);
        size_all(&mut k, "12 AWG");
        let part = k.prj.devices["-Q1"].parts[0].number.clone();
        k.prj.parts.iter_mut().filter(|p| p.number == part).for_each(|p| (p.functions[0].kind, p.tech_data) = (FnKind::Fuse3, format!("Fuse class: {class}")));
        found(&k)
    };
    for class in ["J", "RK5", "RK1", "CF"] {
        assert_eq!(about(class, "25 A"), [], "{class}");
        assert!(matches!(&about(class, "45 A")[..], [(Severity::Warning, t)] if t.contains("whether the fuses are time-delay ones is not stated, those may have 25 A")), "{class}: {:?}", about(class, "45 A"));
        assert!(matches!(&about(class, "60 A")[..], [(Severity::Error, _)]), "{class}: {:?}", about(class, "60 A"));
    }
    for class in ["J TD", "RK5 TD", "J slow", "J time delay", "J time-delay", "RK-1 dual-element"] {
        assert!(matches!(&about(class, "45 A")[..], [(Severity::Error, _)]), "{class}: {:?}", about(class, "45 A"));
    }
    for class in ["J non-time-delay", "T", "CC", "CC time-delay"] {
        assert_eq!(about(class, "45 A"), [], "{class}");
    }
}

/// A motor protection switch behind a device far too large for its motor is the only device that counts.
#[test]
fn a_motor_protection_switch_is_judged_with_the_device_in_front() {
    let about = |rated: &str, size: &str| {
        let mut k = us();
        let (q0, q) = (k.sym("cb3", 100.0, 20.0, "-Q0", ""), k.sym("cb3", 100.0, 60.0, "-Q1", ""));
        let m = k.sym("motor3", 100.0, 100.0, "-M1", "");
        poles(&mut k, q0, true, q);
        for ((_, load), u) in POLES.into_iter().zip(["U1", "V1", "W1"]) {
            k.wire((q, load), (m, u));
        }
        k.part("-Q0", FnKind::Breaker3, "1 2 3 4 5 6", |p| p.current = rated.into());
        k.part("-Q1", FnKind::MotorProtection, "1 2 3 4 5 6", |p| p.current = "4 - 6 A".into());
        k.part("-M1", FnKind::Motor3, "U1 V1 W1", |p| (p.power, p.voltage, p.current) = ("3 hp".into(), "460 V".into(), "4.8 A".into()));
        size_all(&mut k, "14 AWG");
        size_at(&mut k, "-Q1", true, size);
        found(&k)
    };
    let listed = "-Q1: not verified, a motor protection switch as the only device has to be listed as a combination motor controller (type E or F)";
    assert!(about("400 A", "600 kcmil").iter().any(|i| i.1 == listed), "{:?}", about("400 A", "600 kcmil"));
    assert_eq!(about("15 A", "14 AWG"), []);
}

/// 20 A in front of a contact, 22 AWG behind it.
#[test]
fn the_wires_behind_a_contact_are_looked_at() {
    let about = |size: &str| {
        let mut k = us();
        let (f, c, e) = (k.sym("cb1", 100.0, 20.0, "-F1", ""), k.sym("no", 100.0, 60.0, "-K1", ""), k.sym("heater", 100.0, 100.0, "-E1", ""));
        k.wire((f, "2"), (c, &k_pin(&k, c, 0)));
        k.wire((c, &k_pin(&k, c, 1)), (e, "1"));
        k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "20 A".into());
        k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "15 A".into());
        size_all(&mut k, "12 AWG");
        k.prj.pages[0].wires[1].cross_section = size.into();
        found(&k)
    };
    assert_eq!(about("12 AWG"), []);
    assert!(matches!(&about("22 AWG")[..], [(Severity::Warning, t)] if t.contains("in front of conductors below 14 AWG, 22 AWG")), "{:?}", about("22 AWG"));
    assert!(matches!(&about("14 AWG")[..], [(Severity::Warning, t)] if t.contains("cross-section 14 AWG behind -K1")), "{:?}", about("14 AWG"));
}

/// The preset conditions are named in a US project too.
#[test]
fn preset_conditions_are_named() {
    let mut k = us();
    branch(&mut k, 1, 100.0, 40.0, "10 hp", "35 A");
    k.prj.electrical.conditions.ambient = 40.0;
    let (nl, open) = (Netlist::build(&k.prj, true), Netlist::build(&k.prj, false));
    let all = problems(&k.prj, &nl, &open, &connections(&k.prj, &nl, &open), &[]);
    assert!(all.iter().any(|i| i.message().starts_with("Current-carrying capacities: the preset 40 °C")));
}

/// -M1 of 10 hp behind 35 A at `volts` between its phases, on 12 AWG, its relay -F1 set to `relay`; `part`: voltage and
/// current of its part.
fn on_mains(volts: f32, part: (&str, &str), relay: &str) -> Kit {
    use openecraft_core::model::potentials::PotentialKind;
    let mut k = one_motor("12 AWG", ("10 hp", part.0, part.1), &[], relay);
    k.prj.electrical.supply.voltage = volts;
    k.prj.potentials.iter_mut().filter(|d| d.kind == PotentialKind::L).for_each(|d| d.voltage = format!("{volts} V"));
    let q = k.prj.pages[0].symbols.iter().find(|s| s.tag == "-Q1").unwrap().id;
    for (i, (line, _)) in POLES.into_iter().enumerate() {
        let l = k.sym(["pot_l1", "pot_l2", "pot_l3"][i], 85.0 + 30.0 * i as f32, 2.0, "", ["L1", "L2", "L3"][i]);
        k.wire((l, ""), (q, line));
    }
    k.prj.pages[0].wires.iter_mut().for_each(|w| w.cross_section = "12 AWG".into());
    k
}

/// 10 hp are 14 A at 460 V: right behind 35 A on 12 AWG. At 230 V they are 28 A: 35 A for the wires.
#[test]
fn every_voltage_of_a_motor_counts() {
    for text in ["230/460 V", "230 V / 460 V", "230V/460V", "230 V, 460 V", "230 VAC / 460 VAC", "230 V or 460 V", "460 V / 230 V"] {
        let current = if text.starts_with('2') { "28/14 A" } else { "14/28 A" };
        assert_eq!(found(&on_mains(480.0, (text, current), "9 - 16 A")), [], "{text}");
        let low = found(&on_mains(240.0, (text, current), "23 - 32 A"));
        assert!(!low.is_empty() && low.iter().all(|i| i.0 == Severity::Error && i.1.contains("needs 35 A")), "{text}: {low:?}");
        // Without a supply in the drawing it is not known which of them holds.
        let open = found(&one_motor("4 AWG", ("10 hp", text, "14 A"), &[], "9 - 16 A"));
        assert!(open.iter().any(|i| i.1.starts_with("-M1: not verified, the voltage of its circuit is not known")), "{text}: {open:?}");
    }
    let open = found(&on_mains(480.0, ("460 V, 230 low", "14 A"), "9 - 16 A"));
    let told = |start: &str| open.iter().any(|i| i.1.starts_with(start));
    assert!(open.len() == 2 && told("-M1: not verified, the voltage of its part cannot be read completely (460 V, 230 low): calculated for 480 V") && told("-F1: not verified, which current"), "{open:?}");
}

/// Of two currents on the nameplate the one of the voltage of the circuit counts, by their places.
#[test]
fn the_nameplate_current_follows_the_voltage() {
    for (volts, current) in [("230/460 V", "28/14 A"), ("230 V / 460 V", "28 A / 14 A"), ("460/230 V", "14/28 A"), ("208-230/460 V", "28 A, 14 A")] {
        // On 480 V: 14 A, the wires carry 17.5 A, the relay may be set to 16.1 A, at most to 19.6 A.
        assert_eq!(found(&on_mains(480.0, (volts, current), "9 - 16 A")), [], "{volts} {current}");
        let high = found(&on_mains(480.0, (volts, current), "23 - 32 A"));
        assert_eq!(high, [(Severity::Error, "-F1: set to 23 A or more, above the 19.6 A for the overload protection of -M1 with 14 A (NFPA 70:2026, 430.32)".into())], "{volts} {current}");
        // On 240 V: 28 A, which 23 - 32 A fit and 9 - 16 A do not reach.
        let about = |relay: &str| found(&on_mains(240.0, (volts, current), relay)).into_iter().filter(|i| i.1.starts_with("-F1") || i.0 != Severity::Error).collect::<Vec<_>>();
        assert_eq!(about("23 - 32 A"), [], "{volts} {current}");
        assert_eq!(about("9 - 16 A"), [(Severity::Warning, "-F1: cannot be set to the 28 A of -M1, its highest setting is 16 A".into())], "{volts} {current}");
    }
    // Another number of them, no voltage of the circuit, a range: never one of them by chance.
    let relay = "-F1: not verified, which current on the nameplate of the motor -M1 holds is not known: its overload protection";
    let unclear = |k: &Kit, current: &str| {
        let all = found(k);
        assert!(all.iter().all(|i| i.0 == Severity::Warning) && all.iter().any(|i| i.1 == relay), "{current}: {all:?}");
        all
    };
    for (volts, current) in [("460 V", "28/14 A"), ("230/460 V", "28 A (230 V), 14 A (460 V)"), ("230/460 V", "30/28/14 A"), ("230/460 V", "14 - 28 A"), ("440/460 V", "15/14 A"), ("230/460 V", "14/28 A"), ("230/460 V", "14 A"), ("230/460 V", "28,14 A"), ("100-240 V / 460 V", "14 A")] {
        for setting in ["9 - 16 A", "23 - 32 A"] {
            let all = unclear(&on_mains(480.0, (volts, current), setting), current);
            assert!(all.iter().any(|i| i.1 == format!("-M1: not verified, which of the currents of its part holds for the voltage of its circuit is not known ({current})")), "{all:?}");
        }
    }
    unclear(&one_motor("4 AWG", ("10 hp", "230/460 V", "28/14 A"), &[], "23 - 32 A"), "without a supply");
    // One voltage, or a narrow range of it, needs one current; the service factor is none.
    for (volts, current) in [("460 V", "14 A"), ("440-480 V", "14 A"), ("460 V", "14 A, SF 1.15")] {
        assert_eq!(found(&on_mains(480.0, (volts, current), "9 - 16 A")), [], "{volts} {current}");
    }
    // The one set for the device goes before them.
    let mut k = on_mains(480.0, ("460 V", "28/14 A"), "9 - 16 A");
    openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Device("-M1".into()), "device.rated_current", "14").unwrap();
    assert_eq!(found(&k), []);
}

/// 230 V on a system of 208 V are within a tenth.
#[test]
fn a_motor_for_230_v_may_be_on_208_v() {
    let about = |volts: f32| found(&on_mains(volts, ("230 V", "28 A"), "23 - 32 A")).into_iter().filter(|i| i.1.contains("is made for")).count();
    assert_eq!((about(208.0), about(200.0), about(480.0)), (0, 1, 1));
}

/// 50 A - 6 AWG - a device - 22 AWG - heater of 38 A: whatever stands between them, it is told or known as the end of
/// the circuit. Over all symbols with two connection points, so that a new one is looked at too.
#[test]
fn no_device_hides_the_wires_behind_it() {
    use openecraft_core::parts::kind_of_symbol;
    use openecraft_core::symbols::{library, Category};
    let ends = [
        FnKind::Motor3, FnKind::Motor1, FnKind::MotorDc, FnKind::Brake, FnKind::FrequencyConverter, FnKind::SoftStarter, FnKind::Heater, FnKind::SocketOutlet, FnKind::Signal, FnKind::Coil,
        FnKind::Valve, FnKind::Actuator, FnKind::PowerSupply, FnKind::Transformer, FnKind::Battery, FnKind::PvGenerator, FnKind::SurgeProtection, FnKind::PlcInput, FnKind::PlcAnalogInput,
        FnKind::DirectionalValve, FnKind::Cylinder, FnKind::Pump, FnKind::FluidComponent,
    ];
    let (mut silent, mut seen) = (Vec::new(), 0);
    for def in library().iter().filter(|d| d.pins.len() == 2 && d.category != Category::SingleLine && !d.key.starts_with("fl_")) {
        if kind_of_symbol(def.key).is_some_and(|k| ends.contains(&k)) {
            continue;
        }
        let mut k = us();
        let (f, d, e) = (k.sym("cb1", 100.0, 20.0, "-F1", ""), k.sym(def.key, 100.0, 60.0, "-X1", ""), k.sym("heater", 100.0, 100.0, "-E1", ""));
        for (wire, (a, i), (b, j)) in [("6 AWG", (f, 1), (d, 0)), ("22 AWG", (d, 1), (e, 0))] {
            let at = |k: &Kit, id: u64, i: usize| {
                let s = k.prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
                k.prj.symbol(&s.sym).unwrap().pin_world(i, s.pos, s.rot, s.mirror)
            };
            let (a, b) = (at(&k, a, i), at(&k, b, j));
            draw(&mut k, a, b);
            k.prj.pages[0].wires.last_mut().unwrap().cross_section = wire.into();
        }
        k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "50 A".into());
        k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "38 A".into());
        seen += 1;
        if !found(&k).iter().any(|i| i.1.contains("22 AWG") || i.1.starts_with("-X1: not verified, rated current missing")) {
            silent.push((def.key, found(&k)));
        }
    }
    assert!(seen > 150 && silent.is_empty(), "{seen} {silent:#?}");
}

/// The box between the fuse and the wires, by its symbols: the output of a card is behind the fuse of its supply.
#[test]
fn a_device_drawn_in_parts_hides_nothing() {
    let about = |part: Option<FnKind>, fused: bool| {
        let mut k = us();
        let (f, a, b, e) = (k.sym("cb1", 100.0, 20.0, "-F1", ""), k.sym("box1", 100.0, 60.0, "-A1", ""), k.sym("box1", 160.0, 60.0, "-A1", ""), k.sym("heater", 160.0, 100.0, "-E1", ""));
        k.wire((f, "2"), (a, "1"));
        k.wire((b, "2"), (e, "1"));
        k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "50 A".into());
        k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "8 A".into());
        if let Some(kind) = part {
            k.part("-A1", kind, "1 2", |p| p.current = "8 A".into());
        }
        if fused {
            let g = k.sym("cb1", 160.0, 20.0, "-F2", "");
            k.part("-F2", FnKind::Breaker1, "1 2", |p| p.current = "15 A".into());
            k.wire((g, "2"), (b, "2"));
        }
        size_all(&mut k, "14 AWG");
        k.prj.pages[0].wires[0].cross_section = "6 AWG".into();
        found(&k).into_iter().filter(|i| i.1.starts_with("-F1") && i.1.contains("14 AWG")).count()
    };
    // A load by its part; a fuse of its own on the other side takes nothing away.
    assert_eq!((about(None, false), about(Some(FnKind::Generic), false), about(Some(FnKind::Heater), false), about(None, true)), (1, 1, 0, 1));
}

/// A voltmeter and a sensor lead to the neutral and the minus: nothing is behind them there.
#[test]
fn a_return_conductor_is_not_behind_a_device() {
    let mut k = us();
    let (l, n) = (k.sym("pot_l1", 100.0, 2.0, "", "L1"), k.sym("pot_n", 160.0, 2.0, "", "N"));
    let (f, v, q) = (k.sym("cb1", 100.0, 20.0, "-F1", ""), k.sym("voltmeter", 100.0, 60.0, "-P1", ""), k.sym("cb1", 160.0, 20.0, "-F2", ""));
    let e = k.sym("heater", 200.0, 60.0, "-E1", "");
    k.wire((l, ""), (f, "1"));
    k.wire((f, "2"), (v, "1"));
    k.wire((v, "2"), (n, ""));
    k.wire((l, ""), (q, "1"));
    k.wire((q, "2"), (e, "1"));
    k.wire((e, "2"), (n, ""));
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "40 A".into());
    k.part("-F2", FnKind::Breaker1, "1 2", |p| p.current = "15 A".into());
    k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "8 A".into());
    size_all(&mut k, "14 AWG");
    k.prj.pages[0].wires[1].cross_section = "6 AWG".into();
    assert_eq!(found(&k), []);
}

/// 100 A - 1 AWG - 20 A - 12 AWG - contact - 12 AWG - heater of 15 A: the 20 A protect the wires behind the contact.
#[test]
fn only_the_nearest_device_is_judged_with_a_contact() {
    let about = |main: (&str, &str), branch: &str, size: (&str, &str), load: &str| {
        let mut k = us();
        let (q, f, c, e) = (k.sym("cb1", 100.0, 20.0, "-Q0", ""), k.sym("cb1", 100.0, 50.0, "-F1", ""), k.sym("no", 100.0, 80.0, "-K1", ""), k.sym("heater", 100.0, 110.0, "-E1", ""));
        k.wire((q, "2"), (f, "1"));
        k.wire((f, "2"), (c, &k_pin(&k, c, 0)));
        k.wire((c, &k_pin(&k, c, 1)), (e, "1"));
        k.part("-Q0", FnKind::Breaker1, "1 2", |p| p.current = main.0.into());
        k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = branch.into());
        k.part("-E1", FnKind::Heater, "1 2", |p| p.current = load.into());
        for (w, s) in k.prj.pages[0].wires.iter_mut().zip([main.1, size.0, size.1]) {
            w.cross_section = s.into();
        }
        found(&k)
    };
    assert_eq!(about(("100 A", "1 AWG"), "20 A", ("12 AWG", "12 AWG"), "15 A"), []);
    let low = about(("30 A", "10 AWG"), "5 A", ("18 AWG", "18 AWG"), "1 A");
    assert!(low.iter().all(|i| !i.1.starts_with("-Q0")), "{low:?}");
    let thin = about(("100 A", "1 AWG"), "20 A", ("12 AWG", "14 AWG"), "15 A");
    assert!(matches!(&thin[..], [(Severity::Warning, t)] if t.starts_with("-F1: not verified, cross-section 14 AWG behind -K1 carries 15 A, less than its 20 A")), "{thin:?}");
    // One without a rating protects nothing that is known: the next in front counts.
    let bare = about(("100 A", "1 AWG"), "", ("1 AWG", "12 AWG"), "15 A");
    assert!(bare.iter().any(|i| i.1.starts_with("-Q0: not verified, cross-section 12 AWG behind -K1")), "{bare:?}");
}

/// The old key of the one-pole breaker is one: 22 AWG behind its 20 A.
#[test]
fn the_old_nfpa_breaker_protects() {
    let mut k = us();
    let (f, e) = (k.sym("nfpa_cb1", 100.0, 20.0, "-F1", ""), k.sym("heater", 100.0, 60.0, "-E1", ""));
    k.wire((f, "2"), (e, "1"));
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "20 A".into());
    k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "1 A".into());
    size_all(&mut k, "22 AWG");
    assert!(found(&k).iter().any(|i| i.1.contains("22 AWG")), "{:?}", found(&k));
}

/// In front of several motors a motor protection switch may be listed for group installation instead.
#[test]
fn a_motor_protection_switch_of_a_group_names_the_listing() {
    let about = |count: usize| {
        let mut k = group("20 A", &[("3 hp", "4 - 6 A"), ("1 hp", "1 - 2.4 A")][..count]);
        let part = k.prj.devices["-Q1"].parts[0].number.clone();
        k.prj.parts.iter_mut().filter(|p| p.number == part).for_each(|p| (p.functions[0].kind, p.current) = (FnKind::MotorProtection, "6 - 10 A".into()));
        size_all(&mut k, "14 AWG");
        found(&k).into_iter().filter(|i| i.1.contains("motor protection switch as the only device")).map(|i| i.1.contains("430.53(C)")).collect::<Vec<_>>()
    };
    assert_eq!((about(1), about(2)), (vec![false], vec![true]));
}

/// The devices of the symbol `key` drawn with a copy of it in the project; `told`: the copy says what it is a copy of.
fn own_symbol(k: &mut Kit, key: &str, told: bool) {
    let mut own = openecraft_core::symlib::from_def(&k.prj.symbol(key).unwrap(), &k.prj.symbols);
    if !told {
        own.based_on.clear();
        own.function_kind = None;
    }
    k.prj.pages[0].symbols.iter_mut().filter(|s| s.sym == key).for_each(|s| s.sym.clone_from(&own.key));
    k.prj.symbols.push(own);
}

/// Breaker, contactor, relay and motor drawn with symbols of the project count as the shipped ones do.
#[test]
fn symbols_of_the_project_count_alike() {
    for (size, relay) in [("12 AWG", "9 - 16 A"), ("14 AWG", "9 - 16 A"), ("12 AWG", "23 - 32 A")] {
        let mut k = on_mains(480.0, ("230/460 V", "28/14 A"), relay);
        size_all(&mut k, size);
        let shipped = found(&k);
        ["cb3", "main3", "ol3", "motor3"].iter().for_each(|key| own_symbol(&mut k, key, true));
        assert_eq!(found(&k), shipped, "{size} {relay}");
    }
}

/// 20 A - 12 AWG - contact - 14 AWG - heater: with a copy of the contact that says what it is the wires behind it are
/// told, with one that does not the device is, and nothing twice.
#[test]
fn a_device_of_an_unknown_kind_is_told_once() {
    let about = |told: Option<bool>, fed: bool| {
        let mut k = us();
        let (f, c, e) = (k.sym("cb1", 100.0, 20.0, "-F1", ""), k.sym("box1", 100.0, 60.0, "-K1", ""), k.sym("heater", 100.0, 100.0, "-E1", ""));
        k.wire((f, "2"), (c, "1"));
        k.wire((c, "2"), (e, "1"));
        k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "20 A".into());
        k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "8 A".into());
        size_all(&mut k, "12 AWG");
        k.prj.pages[0].wires[1].cross_section = "14 AWG".into();
        if fed {
            let l = k.sym("pot_l1", 100.0, 2.0, "", "L1");
            k.wire((l, ""), (f, "1"));
        }
        if let Some(told) = told {
            own_symbol(&mut k, "box1", told);
        }
        found(&k).into_iter().map(|i| i.1).collect::<Vec<_>>()
    };
    let (kind, wires) = ("-K1: not verified, neither its symbol", "-F1: not verified, cross-section 14 AWG behind -K1");
    for (told, fed, text) in [(None, true, wires), (Some(true), true, wires), (Some(false), true, kind), (Some(false), false, wires)] {
        let all = about(told, fed);
        assert!(matches!(&all[..], [t] if t.starts_with(text)), "{told:?} {fed}: {all:?}");
    }
    // A contact is one in a copy too.
    let mut k = us();
    let (f, c, e) = (k.sym("cb1", 100.0, 20.0, "-F1", ""), k.sym("no", 100.0, 60.0, "-K1", ""), k.sym("heater", 100.0, 100.0, "-E1", ""));
    k.wire((f, "2"), (c, &k_pin(&k, c, 0)));
    k.wire((c, &k_pin(&k, c, 1)), (e, "1"));
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "20 A".into());
    k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "8 A".into());
    size_all(&mut k, "14 AWG");
    k.prj.pages[0].wires[0].cross_section = "12 AWG".into();
    let shipped = found(&k);
    assert!(matches!(&shipped[..], [(_, t)] if t.starts_with(wires)), "{shipped:?}");
    ["cb1", "no", "heater"].iter().for_each(|key| own_symbol(&mut k, key, true));
    assert_eq!(found(&k), shipped);
}

/// The walks of a US project ask for the cancel at least as often as those of an IEC one, and end there.
#[test]
fn a_cancelled_check_ends_in_a_us_project_too() {
    use openecraft_base::cancel::until;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    let asked = |standard: Option<&str>, limit: usize| {
        let mut prj = openecraft_core::sample::scale_project(24);
        prj.electrical.standards.extend(standard.map(String::from));
        let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
        let conns = connections(&prj, &nl, &open);
        let times = AtomicUsize::new(0);
        let (_, told) = until(&|| times.fetch_add(1, SeqCst) >= limit, || problems(&prj, &nl, &open, &conns, &[]));
        (times.into_inner(), told)
    };
    let ((iec, _), (us, told)) = (asked(None, usize::MAX), asked(Some("nfpa79"), usize::MAX));
    assert!(iec > 10 && us >= iec && !told, "{iec} {us}");
    let (after, told) = asked(Some("nfpa79"), us / 2);
    assert!(told && after < us / 2 + 10, "{after} of {us}");
}

/// The two-pole device `key` as -X1 behind -F1 of `rated`, on 6 AWG or 14 AWG to it.
fn behind_a_device(key: &str, rated: &str, size: &str) -> (Kit, u64, String) {
    let mut k = us();
    let (f, x) = (k.sym("cb1", 100.0, 20.0, "-F1", ""), k.sym(key, 100.0, 60.0, "-X1", ""));
    k.wire((f, "2"), (x, &k_pin(&k, x, 0)));
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = rated.into());
    size_all(&mut k, size);
    let out = k_pin(&k, x, 1);
    (k, x, out)
}

fn sized(k: &mut Kit, a: (u64, &str), b: (u64, &str), size: &str) {
    k.wire(a, b);
    k.prj.pages[0].wires.last_mut().unwrap().cross_section = size.into();
}

fn tells(k: &Kit, size: &str) -> bool {
    found(k).iter().any(|i| i.1.starts_with("-F1: not verified") && i.1.contains(size))
}

/// The potential `name` of the kind.
fn potential(k: &mut Kit, name: &str, kind: openecraft_core::model::potentials::PotentialKind) {
    let mut of = k.prj.potentials.iter().find(|d| d.kind == kind).unwrap().clone();
    of.name = name.into();
    k.prj.potentials.push(of);
    assert_eq!(openecraft_core::potentials::net_kind(&k.prj, name), kind);
}

/// The name of a potential on the bus behind a device is no feed: only the device feeds it.
#[test]
fn a_named_bus_behind_a_device_is_not_fed() {
    use openecraft_core::model::potentials::PotentialKind;
    for key in ["ammeter", "box1", "inductor"] {
        let (mut k, x, out) = behind_a_device(key, "50 A", "6 AWG");
        potential(&mut k, "1L1", PotentialKind::L);
        let (l, e) = (k.sym("pot_l1", 100.0, 100.0, "", "1L1"), k.sym("heater", 160.0, 140.0, "-E1", ""));
        k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "38 A".into());
        sized(&mut k, (x, &out), (l, ""), "6 AWG");
        sized(&mut k, (l, ""), (e, "1"), "14 AWG");
        assert!(tells(&k, "14 AWG"), "{key}: {:?}", found(&k));
    }
    // A safety relay drawn as a box.
    let (mut k, x, _) = behind_a_device("box2", "10 A", "14 AWG");
    potential(&mut k, "24VS", PotentialKind::DcPlus);
    let (l, e) = (k.sym("pot_24", 160.0, 100.0, "", "24VS"), k.sym("lamp", 160.0, 140.0, "-P1", ""));
    let out = k_pin(&k, x, 3);
    let lamp = k_pin(&k, e, 0);
    sized(&mut k, (x, &out), (l, ""), "22 AWG");
    sized(&mut k, (l, ""), (e, &lamp), "22 AWG");
    assert!(tells(&k, "22 AWG"), "{:?}", found(&k));
}

/// A second feed behind a device takes nothing away of what its own circuit asks for.
#[test]
fn a_second_feed_hides_no_wire_behind_a_device() {
    // An output with a hand switch from 2 A beside it.
    for (key, input, output) in [("plcbox_do8", "L+", "0"), ("ammeter", "1", "2"), ("box1", "1", "2"), ("inductor", "1", "2")] {
        let mut k = us();
        let (f, x, e) = (k.sym("cb1", 100.0, 20.0, "-F1", ""), k.sym(key, 100.0, 60.0, "-X1", ""), k.sym("lamp", 160.0, 160.0, "-P1", ""));
        let (g, h) = (k.sym("cb1", 260.0, 20.0, "-F2", ""), k.sym("no", 260.0, 60.0, "-S1", ""));
        let (lamp, line, load) = (k_pin(&k, e, 0), k_pin(&k, h, 0), k_pin(&k, h, 1));
        sized(&mut k, (f, "2"), (x, input), "14 AWG");
        sized(&mut k, (x, output), (e, &lamp), "22 AWG");
        sized(&mut k, (g, "2"), (h, &line), "14 AWG");
        sized(&mut k, (h, &load), (e, &lamp), "14 AWG");
        k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "10 A".into());
        k.part("-F2", FnKind::Breaker1, "1 2", |p| p.current = "2 A".into());
        assert!(tells(&k, "22 AWG"), "{key}: {:?}", found(&k));
    }
    // A changeover of two contactors in front of one heater.
    for key in ["ammeter", "box1", "inductor"] {
        let (mut k, x, out) = behind_a_device(key, "50 A", "6 AWG");
        let (c, d, g, e) = (k.sym("no", 100.0, 100.0, "-K1", ""), k.sym("no", 260.0, 100.0, "-K2", ""), k.sym("cb1", 260.0, 20.0, "-F2", ""), k.sym("heater", 160.0, 160.0, "-E1", ""));
        let (line, load) = (k_pin(&k, c, 0), k_pin(&k, c, 1));
        sized(&mut k, (x, &out), (c, &line), "14 AWG");
        sized(&mut k, (c, &load), (e, "1"), "14 AWG");
        sized(&mut k, (g, "2"), (d, &line), "14 AWG");
        sized(&mut k, (d, &load), (e, "1"), "14 AWG");
        k.part("-F2", FnKind::Breaker1, "1 2", |p| p.current = "15 A".into());
        k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "38 A".into());
        assert!(tells(&k, "14 AWG"), "{key}: {:?}", found(&k));
    }
}

/// A voltmeter between two phases with a fuse each lies across them: nothing goes on through it.
#[test]
fn a_voltmeter_between_two_fuses_leads_nowhere() {
    let (mut k, x, out) = behind_a_device("voltmeter", "50 A", "6 AWG");
    let (g, e) = (k.sym("cb1", 200.0, 20.0, "-F2", ""), k.sym("heater", 200.0, 100.0, "-E1", ""));
    sized(&mut k, (g, "2"), (x, &out), "14 AWG");
    sized(&mut k, (g, "2"), (e, "1"), "14 AWG");
    k.part("-F2", FnKind::Breaker1, "1 2", |p| p.current = "15 A".into());
    k.part("-E1", FnKind::Heater, "1 2", |p| p.current = "8 A".into());
    assert_eq!(found(&k), []);
    // A copy of the symbol in the project measures too.
    own_symbol(&mut k, "voltmeter", true);
    assert_eq!(found(&k), []);
}
