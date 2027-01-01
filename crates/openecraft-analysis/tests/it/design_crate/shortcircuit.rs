use openecraft_core::shortcircuit::*;
// uses of the module
use openecraft_core::electrical::{circuits, Circuit};
use openecraft_core::model::*;
use openecraft_core::netlist::{Connection, Netlist};
use openecraft_core::parts::FnKind;
use openecraft_core::protection::Protection;
use openecraft_core::parts::Part;
use openecraft_core::analysis::Analysis;
use openecraft_core::issue::{Issue, Severity};
use openecraft_core::testkit::Kit;

/// L1 → -F1 → cable -W1 (one core) → heater -E1.
fn feeder(protection: (FnKind, &str, &str), cross_section: &str, length: f32) -> Kit {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let f1 = k.sym("cb1", 100.0, 40.0, "-F1", "");
    let e1 = k.sym("heater", 100.0, 80.0, "-E1", "");
    k.wire((l1, ""), (f1, "1"));
    k.core((f1, "2"), (e1, "1"), "-W1", "1");
    k.cable("-W1", "1 2 GNYE", cross_section, length);
    let (kind, current, tech) = protection;
    k.part("-F1", kind, "1 2", |p| {
        p.current = current.into();
        p.tech_data = tech.into();
    });
    k
}

fn faults_of(k: &Kit) -> Vec<Fault> {
    let an = Analysis::build(&k.prj);
    faults(&k.prj, &an.netlist, &an.connections)
}

#[test]
fn short_circuit_currents_at_the_device_and_the_end_of_the_cable() {
    let k = feeder((FnKind::Breaker1, "16 A", "Characteristic: C\nBreaking capacity: 10 kA"), "2.5 mm²", 0.0);
    let f = &faults_of(&k)[0];
    assert_eq!(f.ik_max, 10000.0);
    // Without cable: the loop impedance of the supply (2 × Zsupply).
    let z = C_MAX * 400.0 / (3f32.sqrt() * 10000.0);
    assert!((f.ik_min_end - C_MIN * 400.0 / 3f32.sqrt() / (2.0 * z)).abs() < 1.0, "{}", f.ik_min_end);
    assert_eq!(f.breaks(), Some(true));
    // Without a length nothing is known of the way through the cable.
    assert!(f.disconnects() && f.disconnection().is_none() && f.withstands().is_none());
    assert_eq!(f.verdict(), openecraft_core::issue::Verdict::NotVerified);

    let k = feeder((FnKind::Breaker1, "16 A", "Characteristic: C\nBreaking capacity: 10 kA"), "2.5 mm²", 50.0);
    let f = &faults_of(&k)[0];
    assert_eq!((f.cable.as_str(), f.cross_section), ("-W1", 2.5));
    // 2 × 50 m of 2.5 mm² at 0.0225 Ω·mm²/m: 0.9 Ω.
    assert!(f.ik_min_end < 260.0 && f.ik_min_end > 200.0, "{}", f.ik_min_end);
    assert!(f.ik_max_end > f.ik_min_end && f.ik_max_end < 10000.0);
    assert_eq!(f.limit, Some(0.4));
    assert!((f.trip_current - 160.0).abs() < 1.0);
    assert!(f.disconnects());
}

#[test]
fn disconnection_times_by_voltage() {
    assert_eq!([120.0, 230.0, 400.0, 600.0].map(|u| final_disconnection(u, false)), [0.8, 0.4, 0.2, 0.1]);
    assert_eq!([120.0, 230.0, 400.0, 600.0].map(|u| final_disconnection(u, true)), [0.3, 0.2, 0.07, 0.04]);
    let mut k = feeder((FnKind::Breaker1, "16 A", "Characteristic: C\nBreaking capacity: 10 kA"), "2.5 mm²", 10.0);
    k.prj.electrical.supply.voltage = 690.0;
    assert!((faults_of(&k)[0].limit.unwrap() - 0.2).abs() < 1e-6);
}

/// L1 → -F0 → cable -W0 → -F1 → cable -W1 → heater -E1.
pub(crate) fn chain(w0: f32, w1: f32) -> Kit {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let f0 = k.sym("cb1", 100.0, 40.0, "-F0", "");
    let f1 = k.sym("cb1", 100.0, 70.0, "-F1", "");
    let e1 = k.sym("heater", 100.0, 100.0, "-E1", "");
    k.wire((l1, ""), (f0, "1"));
    k.core((f0, "2"), (f1, "1"), "-W0", "1");
    k.core((f1, "2"), (e1, "1"), "-W1", "1");
    k.cable("-W0", "1 2 GNYE", "10 mm²", w0);
    k.cable("-W1", "1 2 GNYE", "2.5 mm²", w1);
    k.part("-F0", FnKind::Breaker1, "1 2", |p| {
        p.current = "63 A".into();
        p.tech_data = "Characteristic: C\nBreaking capacity: 10 kA".into();
    });
    k.part("-F1", FnKind::Breaker1, "1 2", |p| {
        p.current = "16 A".into();
        p.tech_data = "Characteristic: C\nBreaking capacity: 6 kA".into();
    });
    k
}

#[test]
fn cables_upstream_lower_the_short_circuit_current() {
    let k = chain(20.0, 30.0);
    let fs = faults_of(&k);
    let (f0, f1) = (&fs[0], &fs[1]);
    assert_eq!((f0.device.as_str(), f0.feeders.len(), f0.cable.as_str()), ("-F0", 0, "-W0"));
    assert_eq!((f1.feeders.clone(), f1.cable.as_str()), (vec!["-W0".to_string()], "-W1"));
    assert_eq!(f0.ik_max, 10000.0);
    assert!(f1.ik_max < 0.7 * f0.ik_max, "{}", f1.ik_max);
    // The lowest fault current of -F1 takes both cables.
    let alone = feeder((FnKind::Breaker1, "16 A", "Characteristic: C"), "2.5 mm²", 30.0);
    assert!(f1.ik_min_end < faults_of(&alone)[0].ik_min_end);
    // 6 kA are enough behind 20 m of 10 mm²; directly at the supply they are not.
    assert_eq!(f1.breaks(), Some(true));
    assert_eq!(faults_of(&chain(0.0, 30.0))[1].breaks(), Some(false));
}

#[test]
fn fuses_upstream_select_by_their_pre_arcing_energy() {
    let fuse = protection("100 A", "Utilisation category: gG\nPre-arcing energy: 40000 A²s", FnKind::Fuse);
    let mcb = protection("16 A", "Characteristic: B\nLet-through energy: 1 kA: 3000; 6 kA: 20000", FnKind::Breaker1);
    assert_eq!(coordinate(&[], &fuse, &mcb, 6000.0), (6000.0, Basis::Energy));
    let (limit, basis) = coordinate(&[], &fuse, &mcb, 20000.0);
    assert!(limit < 20000.0 && basis == Basis::Curves, "{limit}");
    let f25 = protection("25 A", "", FnKind::Fuse);
    let f50 = protection("50 A", "", FnKind::Fuse);
    assert_eq!(coordinate(&[], &f50, &f25, 10000.0), (10000.0, Basis::FuseRatio));
}

#[test]
fn motors_feed_the_short_circuit() {
    let mut k = Kit::new();
    let pots: Vec<u64> = ["L1", "L2", "L3"].iter().enumerate().map(|(i, l)| k.sym(&format!("pot_{}", l.to_lowercase()), 100.0 + 8.0 * i as f32, 20.0, "", l)).collect();
    let q1 = k.sym("mps3", 100.0, 40.0, "-Q1", "");
    let m1 = k.sym("motor3", 100.0, 70.0, "-M1", "");
    for (i, (a, b)) in [("1", "2"), ("3", "4"), ("5", "6")].iter().enumerate() {
        k.wire((pots[i], ""), (q1, a));
        k.wire((q1, b), (m1, ["U1", "V1", "W1"][i]));
    }
    k.part("-Q1", FnKind::MotorProtection, "1 2 3 4 5 6", |p| p.current = "63 A".into());
    k.part("-M1", FnKind::Motor3, "U1 V1 W1 PE", |p| p.current = "60 A".into());
    k.prj.electrical.supply.ik_max = 1.0;
    let f = &faults_of(&k)[0];
    assert!((f.ik_motors - 1.1 * 5.0 * 60.0).abs() < 0.1, "{}", f.ik_motors);
    assert!((f.ik_max - 1000.0 - f.ik_motors).abs() < 0.1);
    k.prj.parts[1].tech_data = "Locked rotor current: 7 x In".into();
    assert!((faults_of(&k)[0].ik_motors - 1.1 * 7.0 * 60.0).abs() < 0.1);
    // Up to 1 % of the supply's current they are neglected.
    k.prj.electrical.supply.ik_max = 10.0;
    assert_eq!(faults_of(&k)[0].ik_motors, 0.0);
    k.prj.electrical.supply.ik_max = 1.0;
    k.prj.electrical.supply.motors = false;
    assert_eq!(faults_of(&k)[0].ik_motors, 0.0);
}

fn protection(current: &str, tech: &str, kind: FnKind) -> Protection {
    Protection::of_part(&Part { current: current.into(), tech_data: tech.into(), ..Default::default() }, kind).unwrap()
}

#[test]
fn selectivity_of_breakers_and_fuses() {
    let c32 = protection("32 A", "Characteristic: C", FnKind::Breaker1);
    let c16 = protection("16 A", "Characteristic: C", FnKind::Breaker1);
    // At most up to the lowest instantaneous trip of the upstream breaker (5 × 32 A).
    let limit = selectivity_limit(&c32, &c16, 10000.0);
    assert!(limit > 2.0 * 16.0 && limit <= 160.0, "{limit}");
    // Equal breakers are not selective.
    assert!(selectivity_limit(&c16, &c16, 10000.0) < 2.0 * 16.0);
    let (f50, f25, f32) = (protection("50 A", "", FnKind::Fuse), protection("25 A", "", FnKind::Fuse), protection("32 A", "", FnKind::Fuse));
    assert_eq!(selectivity_limit(&f50, &f25, 10000.0), 10000.0);
    assert!(selectivity_limit(&f32, &f25, 10000.0) < 10000.0);
    // Below the rated current of the downstream device there is nothing to select.
    assert_eq!(selectivity_limit(&c32, &c16, 10.0), 10.0);
}

#[test]
fn no_selectivity_beyond_the_band_of_a_fuse_upstream() {
    // The breaker's curve goes below the 4 ms where the band of the fuse ends: the
    // fuse's shortest time there is unknown, so it is not selective.
    let g63 = protection("63 A", "", FnKind::Fuse);
    let c16 = protection("16 A", "Characteristic: C\nTrip curve max: 1.45: 3600; 5: 10; 10: 0.01; 50: 0.003", FnKind::Breaker1);
    let limit = selectivity_limit(&g63, &c16, 6000.0);
    assert!(limit > 2.0 * 16.0 && limit < 1000.0, "{limit}");
}

#[test]
fn the_currents_behind_a_cable_are_those_of_a_circuit() {
    // The same feeder as a point behind its cable, without a schematic.
    let k = feeder((FnKind::Breaker1, "16 A", "Characteristic: C\nBreaking capacity: 10 kA"), "2.5 mm²", 30.0);
    let f = &faults_of(&k)[0];
    let (s, conditions) = (&k.prj.electrical.supply, &k.prj.electrical.conditions);
    let source = Source::of(s);
    let at_supply = source.behind(s, conditions, 0.0, 2.5);
    assert!((at_supply.ik_max - source.ik3).abs() < 1.0 && (at_supply.ik_min - source.ik1).abs() < 1.0);
    let end = source.behind(s, conditions, 30.0, 2.5);
    assert!((end.ik_max - f.ik_max_end).abs() < 1.0, "{} / {}", end.ik_max, f.ik_max_end);
    assert!((end.ik_min - f.ik_min_end).abs() < 1.0, "{} / {}", end.ik_min, f.ik_min_end);
    assert!(end.ik_max < at_supply.ik_max && end.ik_min < end.ik_max && end.ip > end.ik_max);
}

/// The bridged netlist and the connections of a project.
fn netlist(prj: &Project) -> (Netlist, Vec<Connection>) {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let conns = openecraft_core::netlist::connections(prj, &nl, &open);
    (nl, conns)
}

/// The messages of the busbar ratings check.
fn busbar_messages(prj: &Project) -> Vec<String> {
    let (nl, conns) = netlist(prj);
    busbar_problems(prj, &nl, &conns, &busbar_systems(prj, &nl)).iter().map(|i| i.message()).collect()
}

/// The industrial main distribution with the busbar system under `device` made of `part`.
fn distribution_with(device: &str, part: &str) -> Project {
    example_with("industrial_main_distribution", device, part)
}

/// The example `key` with the busbar system under `device` made of `part`.
fn example_with(key: &str, device: &str, part: &str) -> Project {
    let mut prj = openecraft_core::sample::example(key).unwrap();
    let nl = Netlist::build(&prj, true);
    let u = openecraft_core::panel::busbars::uses(&prj, &nl).into_iter().find(|u| u.devices.iter().any(|d| d == device)).unwrap();
    prj.layout.enclosures[u.enclosure].items.iter_mut().find(|i| i.id == u.busbar).unwrap().part = part.into();
    prj
}

#[test]
fn busbar_ratings_come_from_the_part_data() {
    let mut p = Part { tech_data: "Rated current: 800 A\nRated short-time withstand current: 25 kA 1 s\nRated peak withstand current: 52.5 kA".into(), ..Part::default() };
    assert_eq!(BarRatings::of(&p), BarRatings { current: Some(800.0), icw: Some((25000.0, 1.0)), ipk: Some(52500.0) });
    p.tech_data = "Icw: 30 kA 3 s\nIpk: 63 kA".into();
    p.current = "630 A".into();
    assert_eq!(BarRatings::of(&p), BarRatings { current: Some(630.0), icw: Some((30000.0, 3.0)), ipk: Some(63000.0) });
    // Without a time the short-time withstand current is the one of 1 s.
    p.tech_data = "Icw: 30 kA".into();
    assert_eq!(BarRatings::of(&p).icw, Some((30000.0, 1.0)));
    assert_eq!(BarRatings::of(&Part::default()), BarRatings::default());
    // The busbar systems of the catalog have them.
    let bars: Vec<&Part> = openecraft_core::parts::catalog().iter().filter(|p| p.subgroup == "Busbar system" && p.number.starts_with("GEN.")).collect();
    assert!(bars.len() >= 6);
    for p in bars {
        let r = BarRatings::of(p);
        assert!(r.current.is_some() && r.icw.is_some() && r.ipk.is_some(), "{}: {r:?}", p.number);
    }
}

#[test]
fn the_short_circuit_currents_at_the_bars() {
    let prj = openecraft_core::sample::example("industrial_main_distribution").unwrap();
    let (nl, conns) = netlist(&prj);
    let bars = busbar_systems(&prj, &nl);
    let at = at_bars(&prj, &nl, &conns, &bars);
    let on = |device: &str| at[bars.iter().position(|b| b.devices.iter().any(|d| d == device)).unwrap()].clone();
    // The supply busbar: the currents at the fuse of the measuring voltages fed from
    // it, behind the house connection fuses.
    let supply = on("=MS+HV1-F10").unwrap();
    let f11 = faults(&prj, &nl, &conns).into_iter().find(|f| f.device == "=MS+HV1-F11").unwrap();
    assert_eq!((supply.ik_max, supply.ip), (f11.ik_max, f11.ip));
    assert_eq!(supply.upstream.map(|u| u.0).as_deref(), Some("=GRID+HAK1-F1"));
    // The distribution busbar behind the strips and the transformers of the metering:
    // the currents at its strips, behind the house connection fuses too.
    let dist = on("=DIST+HV2-Q21").unwrap();
    let q21 = faults(&prj, &nl, &conns).into_iter().find(|f| f.device == "=DIST+HV2-Q21").unwrap();
    assert_eq!((dist.ik_max, dist.ip), (q21.ik_max, q21.ip));
    assert!(dist.ik_max < prj.electrical.supply.ik_max * 1000.0 && dist.ip > dist.ik_max * 2f32.sqrt(), "{dist:?}");
    assert_eq!(dist.upstream.map(|u| u.0).as_deref(), Some("=GRID+HAK1-F1"));
    // The PEN bar carries no phase.
    assert_eq!(on("=GRID+HV1-X1"), None);
    assert!(busbar_messages(&prj).is_empty(), "{:?}", busbar_messages(&prj));
}

#[test]
fn busbars_withstand_the_short_circuit_currents_at_them() {
    // 18.6 kA behind the supply cable at the busbar of the inverters of the metering
    // example, which withstands 15 kA for 1 s and 30 kA peak; the coupling switch before
    // it states no energy it lets through, so the current counts. The 30 x 10 mm systems
    // withstand 25 kA and 52.5 kA.
    let mut prj = example_with("pv_transformer_metering", "=PV+HV-Q41", "GEN.BB-3X12X5");
    prj.electrical.supply.ik_max = 21.0;
    // With the energy its part states the peak alone is too much.
    assert_eq!(busbar_messages(&prj).len(), 1);
    let mut switch = openecraft_core::sizing::part(&prj, "HAG.HNT161GR").unwrap().into_owned();
    switch.tech_data = "Breaking capacity: 40 kA".into();
    prj.parts.retain(|p| p.number != switch.number);
    prj.parts.push(switch);
    let messages = busbar_messages(&prj);
    assert_eq!(messages.len(), 2, "{messages:#?}");
    assert_eq!(messages[0], "+HV: short-circuit current 18.57 kA at the busbar system GEN.BB-3X12X5 above its rated short-time withstand current 15.00 kA");
    assert!(messages[1].starts_with("+HV: peak short-circuit current 38.") && messages[1].ends_with("at the busbar system GEN.BB-3X12X5 above its rated peak withstand current 30.00 kA"), "{}", messages[1]);
    // The distribution busbar of the industrial example lies behind the supply cable and
    // the house connection fuses: 17.7 kA and their energy stay within its ratings.
    let mut prj = distribution_with("=DIST+HV2-Q21", "GEN.BB-3X20X5");
    prj.electrical.supply.ik_max = 21.0;
    prj.electrical.diversity = 0.6;
    assert!(busbar_messages(&prj).is_empty(), "{:#?}", busbar_messages(&prj));
    // The supply busbar of 12 x 5 mm takes more than its 15 kA too, but the house
    // connection fuses limit the energy far below 15 kA for 1 s; the peak stays.
    let mut prj = distribution_with("=MS+HV1-F10", "GEN.BB-3X12X5");
    prj.electrical.supply.ik_max = 21.0;
    let (nl, conns) = netlist(&prj);
    let bars = busbar_systems(&prj, &nl);
    let at = at_bars(&prj, &nl, &conns, &bars);
    let supply = bars.iter().position(|b| b.part == "GEN.BB-3X12X5").unwrap();
    assert!(at[supply].as_ref().unwrap().ik_max > 15000.0, "{:?}", at[supply]);
    let messages = busbar_messages(&prj);
    assert_eq!(messages.len(), 1, "{messages:#?}");
    assert!(messages[0].starts_with("+HV1: peak short-circuit current"), "{}", messages[0]);
    // A system rated for a short time only: the energy the fuse lets through counts.
    let mut prj = openecraft_core::sample::example("industrial_main_distribution").unwrap();
    let mut bar = openecraft_core::sizing::part(&prj, "GEN.BB-3X30X10-185").unwrap().into_owned();
    bar.tech_data = "Bars: 3\nCentre distance: 185 mm\nRated current: 800 A\nIcw: 5 kA 0.01 s".into();
    prj.parts.retain(|p| p.number != bar.number);
    prj.parts.push(bar);
    // 9.21 kA over the supply cables of NAYY 4 x 300 mm²: a thinner one lets less through.
    let messages = busbar_messages(&prj);
    assert!(
        messages.iter().any(|m| m.starts_with("+HV1: =GRID+HAK1-F1 lets through ") && m.ends_with(" A²s at 9.21 kA, the busbar system GEN.BB-3X30X10-185 withstands 250000 A²s")),
        "{messages:#?}"
    );
    assert!(messages.iter().any(|m| m.starts_with("+HV2: =GRID+HAK1-F1 lets through ")), "{messages:#?}");
    // Behind the coupling switch the energy its part states.
    assert!(messages.contains(&"+HV1: =NA+HV1-Q30 lets through 2300000 A²s at 9.21 kA, the busbar system GEN.BB-3X30X10-185 withstands 250000 A²s".to_string()), "{messages:#?}");
    // No data: each system and each rating it lacks.
    let mut prj = openecraft_core::sample::example("industrial_main_distribution").unwrap();
    for p in prj.parts.iter_mut().filter(|p| p.number.starts_with("GEN.BB-")) {
        p.tech_data = p.tech_data.lines().filter(|l| !l.contains("withstand")).collect::<Vec<_>>().join("\n");
    }
    let messages = busbar_messages(&prj);
    let missing = |place: &str, rating: &str| messages.iter().filter(|m| **m == format!("{place}: not verified, rated {rating} of the busbar system GEN.BB-3X30X10-185 missing")).count();
    for rating in ["short-time withstand current (Icw)", "peak withstand current (Ipk)"] {
        assert_eq!((missing("+HV1", rating), missing("+HV2", rating)), (3, 1), "{messages:#?}");
    }
    assert_eq!(messages.len(), 8);
}

#[test]
fn busbars_carry_the_devices_they_feed() {
    // Six strips, 486 A, with the rated diversity factor of six circuits 0.7: 340 A on
    // a system of 200 A.
    let mut prj = distribution_with("=DIST+HV2-Q21", "GEN.BB-3X12X5");
    let messages = busbar_messages(&prj);
    let overload = "+HV2: the devices on the busbar system GEN.BB-3X12X5 take 340 A with the diversity factor 0.7, above its rated current 200 A";
    assert!(messages.contains(&overload.to_string()), "{messages:#?}");
    // The project's diversity factor replaces the rated one.
    prj.electrical.diversity = 0.4;
    assert!(busbar_messages(&prj).iter().all(|m| !m.contains("diversity")));
}

#[test]
fn faults_are_traced_through_fuse_switches_and_current_transformers() {
    // The strips and breakers of the industrial main distribution sit behind the
    // fuse switch disconnectors and the transformers of the metering: their currents
    // come through the supply cable, behind the house connection fuses.
    let prj = openecraft_core::sample::example("industrial_main_distribution").unwrap();
    let (nl, conns) = netlist(&prj);
    let cs = circuits(&prj, &nl);
    let all = faults(&prj, &nl, &conns);
    let f11 = all.iter().find(|f| f.device == "=MS+HV1-F11").unwrap();
    let dist: Vec<(&Circuit, &Fault)> = cs.iter().zip(&all).filter(|(c, _)| c.device.starts_with("=DIST+HV2-")).collect();
    assert_eq!(dist.len(), 10);
    for (c, f) in dist {
        assert_eq!(c.parent.map(|p| cs[p].device.as_str()), Some("=GRID+HAK1-F1"), "{}", c.device);
        assert_eq!(f.feeders, ["=GRID-W1"], "{}", c.device);
        assert_eq!(f.ik_max, f11.ik_max, "{}", c.device);
    }
    assert!(selectivity(&prj, &nl, &conns).iter().any(|s| s.upstream == "=GRID+HAK1-F1" && s.downstream == "=DIST+HV2-Q21"));
}

#[test]
fn faults_reach_the_devices_behind_a_switch_fed_at_its_even_connection_points() {
    // The fuse switch before the consumption meter and the switch after it are fed at
    // 2, 4, 6: the distribution busbar behind them, the coupling switch and the busbar
    // of the inverters behind it take their currents through the supply cable.
    let prj = openecraft_core::sample::example("pv_transformer_metering").unwrap();
    let (nl, conns) = netlist(&prj);
    let cs = circuits(&prj, &nl);
    let all = faults(&prj, &nl, &conns);
    let parent = |device: &str| {
        let c = cs.iter().position(|c| c.device == device).unwrap_or_else(|| panic!("{device}"));
        assert_eq!(all[c].feeders, ["=GRID-W1"], "{device}");
        cs[c].parent.map(|p| cs[p].device.clone()).unwrap_or_default()
    };
    assert_eq!(parent("=MS1+HV-F10"), "=GRID+HAK-F1");
    for device in ["=DIST+HV-Q21", "=DIST+HV-Q22", "=NA+HV-Q30", "=MS1+HV-F11"] {
        assert_eq!(parent(device), "=MS1+HV-F10");
    }
    for device in ["=PV+HV-Q41", "=PV+HV-Q42", "=MS2+HV-F41"] {
        assert_eq!(parent(device), "=NA+HV-Q30");
    }
    let sel = selectivity(&prj, &nl, &conns);
    let limit = |up: &str, down: &str| sel.iter().find(|s| s.upstream == up && s.downstream == down).map(|s| (s.limit, s.ik));
    let (limit, ik) = limit("=MS1+HV-F10", "=DIST+HV-Q22").unwrap();
    assert_eq!(limit, ik, "125 A over 63 A gG");
    // The fuse switch on the supply busbar takes its current from the bars at 2, 4, 6:
    // only the terminals of the supply cable feed them.
    let uses = openecraft_core::panel::busbars::uses(&prj, &nl);
    let supply = uses.iter().find(|u| u.devices.iter().any(|d| d == "=MS1+HV-F10")).unwrap();
    assert!(supply.incoming.is_empty(), "{:?}", supply.incoming);
}

#[test]
fn a_busbar_system_without_withstand_data_is_not_verified() {
    let mut prj = distribution_with("=MS+HV1-F10", "GEN.BB-3X12X5");
    let mut part = openecraft_core::sizing::part(&prj, "GEN.BB-3X12X5").unwrap().into_owned();
    part.tech_data = "Rated current: 200 A\nIcw: 30 kA".into();
    prj.parts.retain(|p| p.number != part.number);
    prj.parts.push(part);
    let (nl, conns) = netlist(&prj);
    let found = busbar_problems(&prj, &nl, &conns, &busbar_systems(&prj, &nl));
    let missing: Vec<&Issue> = found.iter().filter(|i| i.message().contains("not verified")).collect();
    assert!(!missing.is_empty() && missing.iter().all(|i| i.severity == Severity::Error && i.message().ends_with("rated peak withstand current (Ipk) of the busbar system GEN.BB-3X12X5 missing")), "{found:#?}");
}
