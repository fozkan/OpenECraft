use openecraft_core::electrical::*;
// uses of the module
use openecraft_core::model::*;
use openecraft_core::netlist::Netlist;
use openecraft_core::parts::FnKind;
use openecraft_core::potentials::PotentialKind;
use openecraft_core::model::electrical::{Conditions, Material};
use openecraft_core::testkit::Kit;

#[test]
fn installation_conditions_correct_the_capacity() {
    let mut c = Conditions::default();
    assert!((c.factor() - 1.0).abs() < 1e-6);
    c.ambient = 50.0;
    assert!((c.factor() - (20f32 / 30.0).sqrt()).abs() < 1e-5);
    c.ambient = 40.0;
    c.grouped = 3;
    assert!((c.factor() - 0.7).abs() < 1e-6);
    c.grouped = 10;
    assert!((c.factor() - 0.45).abs() < 1e-6);
    c.grouped = 1;
    c.material = Material::Aluminium;
    assert!((c.factor() - 0.78).abs() < 1e-6);
    assert!((c.rho_hot() - 0.036).abs() < 1e-6);
    assert_eq!(c.k(), 76.0);
    assert!((Conditions::default().rho_hot() - 0.0225).abs() < 1e-6);
}

/// IEC 60364-5-52, table B.52.17, item 1, has 9, 12, 16 and 20 circuits: a number between two of them never gets more
/// capacity than the larger one.
#[test]
fn a_number_of_circuits_between_two_of_the_table_takes_the_factor_of_the_larger_one() {
    let table = [(1..=1, 1.0), (2..=2, 0.8), (8..=8, 0.52), (9..=9, 0.5), (10..=12, 0.45), (13..=16, 0.41), (17..=20, 0.38), (21..=30, 0.38), (0..=0, 1.0)];
    for (numbers, factor) in table {
        for grouped in numbers {
            let c = Conditions { grouped, ..Default::default() };
            assert!((c.factor() - factor).abs() < 1e-6, "{grouped} circuits: {}", c.factor());
        }
    }
}

#[test]
fn values_with_units() {
    assert_eq!(value_with_unit("0.75 kW", "kW"), Some(0.75));
    assert_eq!(value_with_unit("60 W", "W"), Some(60.0));
    assert_eq!(value_with_unit("0.75 kW", "W"), None);
    assert_eq!(value_with_unit("1.5 kVA", "VA"), None);
    assert_eq!(value_with_unit("Breaking capacity 6,5 kA", "kA"), Some(6.5));
    assert_eq!(value_with_unit("30 mA, type A", "mA"), Some(30.0));
    assert_eq!(value_with_unit("4 kW / 400 V", "W"), None);
}

#[test]
fn potential_kinds_from_definitions_and_names() {
    let prj = Project::new_default();
    assert_eq!(net_kind(&prj, "L2"), PotentialKind::L);
    assert_eq!(net_kind(&prj, "+24V"), PotentialKind::DcPlus);
    let bare = Project::default();
    assert_eq!(net_kind(&bare, "L3"), PotentialKind::L);
    assert_eq!(net_kind(&bare, "PEN"), PotentialKind::Pe);
    assert_eq!(net_kind(&bare, "X"), PotentialKind::Other);
}

/// L1 → -F0 (C32) → -F1 (C16) → heater; a breaker on +24V is no circuit of the mains.
#[test]
fn circuits_of_the_mains_with_the_device_upstream() {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let f0 = k.sym("cb1", 100.0, 40.0, "-F0", "");
    let f1 = k.sym("cb1", 100.0, 60.0, "-F1", "");
    let e1 = k.sym("heater", 100.0, 80.0, "-E1", "");
    k.wire((l1, ""), (f0, "1"));
    k.wire((f0, "2"), (f1, "1"));
    k.wire((f1, "2"), (e1, "1"));
    let p24 = k.sym("pot_24", 200.0, 20.0, "", "+24V");
    let f9 = k.sym("cb1", 200.0, 40.0, "-F9", "");
    k.wire((p24, ""), (f9, "1"));
    k.part("-F0", FnKind::Breaker1, "1 2", |p| p.current = "32 A".into());
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "16 A".into());
    k.part("-F9", FnKind::Breaker1, "1 2", |p| p.current = "2 A".into());
    let nl = Netlist::build(&k.prj, true);
    let m = mains(&k.prj, &nl);
    assert!(m.values().all(|p| p == "L1"));
    let cs = circuits(&k.prj, &nl);
    assert_eq!(cs.iter().map(|c| c.device.as_str()).collect::<Vec<_>>(), ["-F0", "-F1"]);
    assert_eq!((cs[0].parent, cs[1].parent), (None, Some(0)));
    assert_eq!(cs[1].phases.iter().collect::<Vec<_>>(), ["L1"]);
    assert!(cs[1].is_final() && cs[1].residual.is_none());
    assert_eq!(cs[0].protection.rated, 32.0);
}

/// A residual current device protects the breakers behind it, not those beside it.
#[test]
fn residual_current_devices_protect_the_circuits_behind_them() {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let q1 = k.sym("rcd4", 100.0, 40.0, "-Q1", "");
    let f1 = k.sym("cb1", 100.0, 60.0, "-F1", "");
    let f2 = k.sym("cb1", 60.0, 40.0, "-F2", "");
    k.wire((l1, ""), (q1, "1"));
    k.wire((q1, "2"), (f1, "1"));
    k.wire((l1, ""), (f2, "1"));
    k.part("-Q1", FnKind::ResidualCurrent, "1 3 5 N 2 4 6 N'", |p| {
        p.current = "40 A".into();
        p.tech_data = "Rated residual current: 100 mA".into();
    });
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "16 A".into());
    k.part("-F2", FnKind::Breaker1, "1 2", |p| p.current = "16 A".into());
    let cs = circuits(&k.prj, &Netlist::build(&k.prj, true));
    let by = |t: &str| cs.iter().find(|c| c.device == t).unwrap();
    assert_eq!(by("-F1").residual, Some(100.0));
    assert_eq!(by("-F2").residual, None);
}

/// An RCBO (1P+N, its neutral switched, not protected) is the residual current device
/// of its own circuit and of the circuits behind it; the 4-pole breaker before it and
/// the breaker beside it are not protected by it.
#[test]
fn an_rcbo_protects_its_own_circuit() {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let q1 = k.sym("cb4_tm", 100.0, 40.0, "-Q1", "");
    let f1 = k.sym("rcbo1n", 100.0, 80.0, "-F1", "");
    let f2 = k.sym("cb1", 100.0, 120.0, "-F2", "");
    let f3 = k.sym("cb1", 160.0, 80.0, "-F3", "");
    k.wire((l1, ""), (q1, "1"));
    k.wire((q1, "2"), (f1, "1"));
    k.wire((f1, "2"), (f2, "1"));
    k.wire((q1, "2"), (f3, "1"));
    k.part("-Q1", FnKind::Breaker4, "1 3 5 7 2 4 6 8", |p| p.current = "63 A".into());
    k.part("-F1", FnKind::Breaker2, "1 N 2 N'", |p| {
        p.current = "16 A".into();
        p.tech_data = "Rated residual current: 100 mA".into();
    });
    for t in ["-F2", "-F3"] {
        k.part(t, FnKind::Breaker1, "1 2", |p| p.current = "10 A".into());
    }
    let cs = circuits(&k.prj, &Netlist::build(&k.prj, true));
    let by = |t: &str| cs.iter().find(|c| c.device == t).unwrap_or_else(|| panic!("{t}"));
    assert_eq!(by("-F1").residual, Some(100.0));
    assert_eq!(by("-F1").protection.rated, 16.0);
    assert_eq!(by("-F2").residual, Some(100.0));
    assert_eq!(by("-Q1").residual, None);
    assert_eq!(by("-F3").residual, None);
}

/// A symbol of the user is what its function definition says, not what its key is: with that of a breaker a breaker,
/// with that of an RCBO (or one of the project derived from it) the residual current device of its circuit. Without one
/// it is what it is a copy of, the residual current release left out (a protection nobody stated), and no protective
/// device when it tells nothing.
#[test]
fn a_user_symbol_with_the_rcbo_definition_is_an_rcbo() {
    let mut k = Kit::new();
    let own = openecraft_core::symlib::from_def(&k.prj.symbol("rcbo2").unwrap(), &k.prj.symbols);
    let key = own.key.clone();
    k.prj.symbols.extend([own]);
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let f1 = k.sym(&key, 100.0, 80.0, "-F1", "");
    let f2 = k.sym("cb1", 100.0, 120.0, "-F2", "");
    k.wire((l1, ""), (f1, "1"));
    k.wire((f1, "2"), (f2, "1"));
    k.part("-F1", FnKind::Breaker2, "1 3 2 4", |p| {
        p.current = "16 A".into();
        p.tech_data = "Rated residual current: 100 mA".into();
    });
    k.part("-F2", FnKind::Breaker1, "1 2", |p| p.current = "10 A".into());
    let residual = |prj: &Project| circuits(prj, &Netlist::build(prj, true)).into_iter().map(|c| (c.device, c.residual)).collect::<Vec<_>>();
    assert_eq!(residual(&k.prj), [("-F1".to_string(), None), ("-F2".to_string(), None)]);
    let mut silent = k.prj.clone();
    let own = silent.symbols.iter_mut().find(|u| u.key == key).unwrap();
    own.based_on.clear();
    own.function_kind = None;
    assert!(residual(&silent).is_empty());
    let d = openecraft_core::functions::derive(&k.prj, openecraft_core::functions::builtin_def("fn.rcbo2").unwrap());
    openecraft_core::functions::define(&mut k.prj, d).unwrap();
    for (def, ma) in [("fn.cb2", None), ("fn.rcbo2", Some(100.0)), ("user.rcbo2", Some(100.0))] {
        openecraft_core::functions::assign(&mut k.prj, f1, def).unwrap();
        assert_eq!(residual(&k.prj), [("-F1".to_string(), ma), ("-F2".to_string(), ma)], "{def}");
    }
}

/// A fuse feeding a breaker directly and another through a residual current device:
/// only the one behind the residual current device is protected by it, not the fuse
/// nor the breaker beside it. An RCD right after a breaker that takes all its load
/// protects it.
#[test]
fn a_residual_current_device_behind_a_feeder_protects_only_what_is_behind_it() {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 40.0, 20.0, "", "L1");
    let f1 = k.sym("fuse", 40.0, 40.0, "-F1", "");
    let f2 = k.sym("cb1", 40.0, 80.0, "-F2", "");
    let f3 = k.sym("rcd4", 80.0, 80.0, "-F3", "");
    let f4 = k.sym("cb1", 80.0, 120.0, "-F4", "");
    let f5 = k.sym("cb1", 160.0, 40.0, "-F5", "");
    let f6 = k.sym("rcd4", 160.0, 80.0, "-F6", "");
    k.wire((l1, ""), (f1, "1"));
    k.wire((f1, "2"), (f2, "1"));
    k.wire((f1, "2"), (f3, "1"));
    k.wire((f3, "2"), (f4, "1"));
    k.wire((l1, ""), (f5, "1"));
    k.wire((f5, "2"), (f6, "1"));
    for t in ["-F3", "-F6"] {
        k.part(t, FnKind::ResidualCurrent, "1 3 5 N 2 4 6 N'", |p| p.current = "40 A".into());
    }
    k.part("-F1", FnKind::Fuse, "1 2", |p| p.current = "35 A".into());
    for t in ["-F2", "-F4", "-F5"] {
        k.part(t, FnKind::Breaker1, "1 2", |p| p.current = "16 A".into());
    }
    let cs = circuits(&k.prj, &Netlist::build(&k.prj, true));
    let by = |t: &str| cs.iter().find(|c| c.device == t).unwrap_or_else(|| panic!("{t}"));
    assert_eq!(by("-F1").residual, None);
    assert_eq!(by("-F2").residual, None);
    assert_eq!(by("-F4").residual, Some(30.0));
    assert_eq!(by("-F5").residual, Some(30.0));
}

/// L1 → -F0 (63 A) → energy meter -P1 (`meter`, wired at `into` and `out`) → -F1 (16 A)
/// → heater; N through the meter where it has N and N′. The symbol ids of -P1, the wires
/// into and out of it.
fn behind_a_meter(meter: &str, into: &str, out: &str) -> (Kit, u64, u64, u64) {
    let mut k = Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let n = k.sym("pot_n", 140.0, 20.0, "", "N");
    let f0 = k.sym("cb1", 100.0, 40.0, "-F0", "");
    let p1 = k.sym(meter, 100.0, 60.0, "-P1", "");
    let f1 = k.sym("cb1", 100.0, 90.0, "-F1", "");
    let e1 = k.sym("heater", 100.0, 110.0, "-E1", "");
    k.wire((l1, ""), (f0, "1"));
    let w_in = k.wire((f0, "2"), (p1, into));
    let w_out = k.wire((p1, out), (f1, "1"));
    k.wire((f1, "2"), (e1, "1"));
    if meter == "kwh3" {
        k.wire((n, ""), (p1, "N"));
    }
    k.part("-F0", FnKind::Breaker1, "1 2", |p| p.current = "63 A".into());
    k.part("-F1", FnKind::Breaker1, "1 2", |p| p.current = "16 A".into());
    (k, p1, w_in, w_out)
}

fn devices(prj: &Project) -> Vec<String> {
    circuits(prj, &Netlist::build(prj, true)).into_iter().map(|c| c.device).collect()
}

#[test]
fn a_direct_energy_meter_passes_the_current_on_without_joining_its_nets() {
    let (mut k, p1, w_in, w_out) = behind_a_meter("kwh3", "1", "2");
    let def = openecraft_core::functions::of_symbol(&k.prj, k.prj.pages[0].symbols.iter().find(|s| s.id == p1).unwrap()).unwrap();
    assert_eq!((def.key.as_str(), def.through_effective().0), ("fn.energy_meter", "1:2 3:4 5:6 N:N'"));
    assert_eq!(devices(&k.prj), ["-F0", "-F1"]);
    let nl = Netlist::build(&k.prj, true);
    let cs = circuits(&k.prj, &nl);
    assert_eq!(cs[1].parent, Some(0), "-F0 feeds -F1 through the meter");
    assert!(mains(&k.prj, &nl).values().all(|p| p == "L1"));
    // The nets on both sides stay apart: N and N′, 1 and 2, their wire numbers and connections.
    let pins = k.prj.pages[0].symbols.iter().find(|s| s.id == p1).unwrap().pins.clone();
    let pin = |d: &str| (p1, pins.iter().position(|x| x == d).unwrap());
    let net = |d: &str| nl.pin_net.get(&pin(d)).copied();
    assert!(net("1").is_some() && net("1") != net("2"));
    assert_ne!(net("N"), net("N'"));
    let open = Netlist::build(&k.prj, false);
    openecraft_core::wirenum::renumber(&mut k.prj, &open, &nl, true);
    let numbers = openecraft_core::wirenum::wire_numbers(&k.prj, &open, None);
    let number = |id: u64| numbers.get(&id).cloned().unwrap_or_default();
    assert!(!number(w_in).is_empty() && number(w_in) != number(w_out), "{} {}", number(w_in), number(w_out));
    let conns = openecraft_core::netlist::connections(&k.prj, &nl, &open);
    let at = |q: &openecraft_core::netlist::PinRef| (k.prj.pages[q.page].symbols[q.sym].id, q.pin);
    let tag = |q: &openecraft_core::netlist::PinRef| k.prj.pages[q.page].symbols[q.sym].tag.clone();
    let to = |d: &str| -> Vec<String> {
        conns.iter().filter_map(|c| if at(&c.a) == pin(d) { Some(tag(&c.b)) } else if at(&c.b) == pin(d) { Some(tag(&c.a)) } else { None }).collect()
    };
    assert_eq!((to("1"), to("2")), (vec!["-F0".to_string()], vec!["-F1".to_string()]));
}

#[test]
fn a_transformer_operated_meter_stops_the_trace_one_of_an_older_definition_does_not() {
    let (k, ..) = behind_a_meter("kwh3_ct", "V1", "1S1");
    assert_eq!(devices(&k.prj), ["-F0"]);
    // A project definition derived from the energy meter before it declared its pairs.
    let (mut k, p1, ..) = behind_a_meter("kwh3", "1", "2");
    let base = openecraft_core::functions::builtin_def("fn.energy_meter").unwrap().clone();
    let own = openecraft_core::model::functions::FunctionDef { key: "user.meter".into(), through: None, builtin: false, ..base.clone() };
    openecraft_core::functions::define(&mut k.prj, own).unwrap();
    k.prj.pages[0].symbols.iter_mut().find(|s| s.id == p1).unwrap().function_def = "user.meter".into();
    assert_eq!(devices(&k.prj), ["-F0", "-F1"]);
    // Its pairs cleared: none.
    let cleared = openecraft_core::model::functions::FunctionDef { key: "user.meter".into(), through: Some(String::new()), builtin: false, ..base };
    openecraft_core::functions::define(&mut k.prj, cleared).unwrap();
    assert_eq!(devices(&k.prj), ["-F0"]);
    // The built-in definition of a transformer-operated meter on a kwh3: none either.
    let s = k.prj.pages[0].symbols.iter_mut().find(|s| s.id == p1).unwrap();
    s.function_def = "fn.energy_meter_ct".into();
    let s = s.clone();
    assert!((0..s.pins.len()).all(|i| openecraft_core::sizing::declared_partner(&k.prj, &s, i).is_none()));
    assert_eq!(devices(&k.prj), ["-F0"]);
}

/// The pairs name the meter's connection points, not their designations on the page:
/// renamed ones still pass (#644).
#[test]
fn a_meter_with_renamed_designations_still_passes() {
    let (mut k, p1, ..) = behind_a_meter("kwh3", "1", "2");
    let s = k.prj.pages[0].symbols.iter_mut().find(|s| s.id == p1).unwrap();
    s.pins = s.pins.iter().map(|d| format!("X{d}")).collect();
    assert_eq!(devices(&k.prj), ["-F0", "-F1"]);
}

/// The feeds as they were found before issue #2342, which went through all pages for each device and compared the nets of
/// every two of them: what [`feeds`] and [`circuits`] have to go on giving.
mod before {
    use super::*;
    use openecraft_core::functions::residual_release;
    use openecraft_core::sizing::{fed_at_even, is_protective, on_line_side, protected_nets};
    use std::collections::BTreeSet;

    pub fn gather(prj: &Project, nl: &Netlist) -> Vec<Feed> {
        let mains = mains(prj, nl);
        let turned = fed_at_even(prj, nl);
        let mut out: Vec<Feed> = Vec::new();
        for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
            for (si, s) in pg.symbols.iter().enumerate() {
                if !is_protective(prj, s) || s.tag.is_empty() {
                    continue;
                }
                let line: BTreeSet<usize> = (0..s.pins.len()).filter(|&i| on_line_side(s, i, &turned) == Some(true)).filter_map(|i| nl.pin_net.get(&(s.id, i)).copied()).collect();
                let phases: BTreeSet<String> = line.iter().filter_map(|n| mains.get(n).cloned()).collect();
                if phases.is_empty() {
                    continue;
                }
                let nets = protected_nets(prj, nl, pi, si, &turned);
                if let Some(c) = out.iter_mut().find(|c| c.device == s.tag) {
                    c.line.extend(line);
                    c.nets.extend(nets);
                    c.phases.extend(phases);
                    continue;
                }
                out.push(Feed { device: s.tag.clone(), page: pi, symbol: s.id, line, nets, phases, parent: None, rcd: None });
            }
        }
        out
    }

    fn sides(prj: &Project, nl: &Netlist, tag: &str, turned: &openecraft_core::sizing::FeedSides) -> (BTreeSet<usize>, BTreeSet<usize>) {
        let (mut line, mut load) = (BTreeSet::new(), BTreeSet::new());
        for s in prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| p.symbols.iter()).filter(|s| s.tag == tag) {
            for i in 0..s.pins.len() {
                let (Some(line_side), Some(&n)) = (on_line_side(s, i, turned), nl.pin_net.get(&(s.id, i))) else { continue };
                if line_side { line.insert(n) } else { load.insert(n) };
            }
        }
        (line, load)
    }

    pub fn link(prj: &Project, nl: &Netlist, feeds: &mut [Feed]) {
        let mut tags: Vec<String> =
            prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| p.symbols.iter()).filter(|s| residual_release(prj, s) && !s.tag.is_empty()).map(|s| s.tag.clone()).collect();
        tags.dedup();
        let turned = fed_at_even(prj, nl);
        let rcds: Vec<(String, BTreeSet<usize>, BTreeSet<usize>)> = tags
            .into_iter()
            .map(|t| {
                let (line, load) = sides(prj, nl, &t, &turned);
                (t, line, load)
            })
            .collect();
        let alone = |nets: &BTreeSet<usize>, own: &str, rcd: &str| {
            nets.iter().filter_map(|&n| nl.nets.get(n)).flat_map(|net| net.pins.iter()).all(|p| {
                let s = &prj.pages[p.page].symbols[p.sym];
                s.tag.is_empty() || s.tag == own || s.tag == rcd
            })
        };
        for i in 0..feeds.len() {
            feeds[i].parent = (0..feeds.len()).find(|&j| j != i && !feeds[j].nets.is_disjoint(&feeds[i].line));
            let c = &feeds[i];
            let out = sides(prj, nl, &c.device, &turned).1;
            let before = rcds.iter().find(|(_, _, load)| !load.is_disjoint(&c.line));
            let after = || rcds.iter().find(|(tag, line, _)| !line.is_disjoint(&out) && alone(&out, &c.device, tag));
            let own = rcds.iter().find(|(tag, _, _)| *tag == c.device);
            feeds[i].rcd = own.or(before).or_else(after).map(|r| r.0.clone());
        }
        for i in 0..feeds.len() {
            let mut p = feeds[i].parent;
            let mut depth = 0;
            while let (Some(j), None, true) = (p, &feeds[i].rcd, depth < feeds.len()) {
                feeds[i].rcd = feeds[j].rcd.clone();
                p = feeds[j].parent;
                depth += 1;
            }
        }
    }
}

/// Compares the feeds and the circuits of `prj` with those before; gives the feeds.
fn same_feeds(name: &str, prj: &Project) -> Vec<Feed> {
    let nl = Netlist::build(prj, true);
    let mut then = before::gather(prj, &nl);
    let mut protected: Vec<Feed> = then.iter().filter(|f| openecraft_core::protection::of_device(prj, &f.device).is_some()).cloned().collect();
    before::link(prj, &nl, &mut then);
    let now = feeds(prj, &nl);
    assert_eq!(now.len(), then.len(), "{name}: feeds");
    for (n, t) in now.iter().zip(&then) {
        assert_eq!(format!("{n:?}"), format!("{t:?}"), "{name}");
    }
    before::link(prj, &nl, &mut protected);
    let circuits = circuits(prj, &nl);
    assert_eq!(circuits.len(), protected.len(), "{name}: circuits");
    for (n, t) in circuits.iter().zip(&protected) {
        assert_eq!((&n.device, n.symbol, &n.line, &n.nets), (&t.device, t.symbol, &t.line, &t.nets), "{name}");
        assert_eq!((n.parent, n.residual.is_some()), (t.parent, t.rcd.is_some()), "{name}: {}", n.device);
    }
    now
}

/// Issue #2342: the devices upstream and the residual current devices found by their nets are those found before.
#[test]
fn the_feeds_are_those_before_on_the_examples() {
    let examples = openecraft_core::sample::EXAMPLES.iter().map(|e| (e.key, (e.build)()));
    let (mut parents, mut rcds) = (0, 0);
    for (name, prj) in examples.chain([("scale", openecraft_core::sample::scale_project(40))]) {
        let feeds = same_feeds(name, &prj);
        parents += feeds.iter().filter(|f| f.parent.is_some()).count();
        rcds += feeds.iter().filter(|f| f.rcd.is_some()).count();
    }
    assert!(parents > 0 && rcds > 0, "{parents} feeds below another, {rcds} with a residual current device");
}

/// A breaker symbol with its connection point 1 at the potential `phase`.
fn fed_breaker(k: &mut Kit, x: f32, tag: &str, phase: &str) -> u64 {
    let supply = k.sym("pot_l1", x, 20.0, "", phase);
    let breaker = k.sym("cb1", x, 40.0, tag, "");
    k.wire((supply, ""), (breaker, "1"));
    breaker
}

/// What the examples lack: a device of two symbols, two feeds that feed each other, feeds whose load net is their own line
/// net, and two residual current devices on one net, before a feed and behind one.
fn special_feeds() -> Project {
    let mut k = Kit::new();
    // -F1 has a pole on L1 and one on L2, -F2 is behind the second.
    fed_breaker(&mut k, 40.0, "-F1", "L1");
    let second = fed_breaker(&mut k, 80.0, "-F1", "L2");
    let f2 = k.sym("cb1", 80.0, 60.0, "-F2", "");
    k.wire((second, "2"), (f2, "1"));
    // L1, a pole of -F3, -F4, the other pole of -F3.
    let f3 = fed_breaker(&mut k, 120.0, "-F3", "L1");
    let f4 = k.sym("cb1", 120.0, 60.0, "-F4", "");
    let f3b = k.sym("cb1", 120.0, 80.0, "-F3", "");
    k.wire((f3, "2"), (f4, "1"));
    k.wire((f4, "2"), (f3b, "1"));
    // -F5 and -F7 have L3 on both sides, -F6 on its line side only.
    for (x, tag) in [(160.0, "-F5"), (240.0, "-F7")] {
        let bridged = fed_breaker(&mut k, x, tag, "L3");
        let below = k.sym("pot_l1", x, 52.0, "", "L3");
        k.wire((bridged, "2"), (below, ""));
    }
    fed_breaker(&mut k, 200.0, "-F6", "L3");
    // -Q1 and -Q2 side by side before -F8.
    let f8 = k.sym("cb1", 330.0, 80.0, "-F8", "");
    for (x, tag) in [(300.0, "-Q1"), (360.0, "-Q2")] {
        let supply = k.sym("pot_l1", x, 20.0, "", "L2");
        let rcd = k.sym("rcd4", x, 40.0, tag, "");
        k.wire((supply, ""), (rcd, "1"));
        k.wire((rcd, "2"), (f8, "1"));
    }
    // -Q3 and -Q4 share the load of -F9, -Q5 has that of -F10 alone.
    let f9 = fed_breaker(&mut k, 450.0, "-F9", "L1");
    let f10 = fed_breaker(&mut k, 560.0, "-F10", "L1");
    for (x, tag, feed) in [(420.0, "-Q3", f9), (480.0, "-Q4", f9), (560.0, "-Q5", f10)] {
        let rcd = k.sym("rcd4", x, 80.0, tag, "");
        k.wire((feed, "2"), (rcd, "1"));
    }
    for n in 1..=10 {
        k.part(&format!("-F{n}"), FnKind::Breaker1, "1 2", |p| p.current = "16 A".into());
    }
    for n in 1..=5 {
        k.part(&format!("-Q{n}"), FnKind::ResidualCurrent, "1 3 5 N 2 4 6 N'", |p| p.current = "40 A".into());
    }
    k.prj
}

/// Issue #2342: as [`the_feeds_are_those_before_on_the_examples`], where several devices are on one net.
#[test]
fn the_feeds_are_those_before_on_special_circuits() {
    let feeds = same_feeds("special circuits", &special_feeds());
    let by = |tag: &str| feeds.iter().find(|f| f.device == tag).unwrap_or_else(|| panic!("{tag} is fed"));
    let parent = |tag: &str| by(tag).parent.map(|i| feeds[i].device.as_str());
    // The project has what it is made for.
    assert_eq!(feeds.len(), 10, "one feed for each device: {feeds:?}");
    assert_eq!((by("-F1").phases.len(), parent("-F2")), (2, Some("-F1")), "a device of two symbols");
    assert_eq!((parent("-F3"), parent("-F4")), (Some("-F4"), Some("-F3")), "they feed each other");
    assert!(!by("-F5").line.is_disjoint(&by("-F5").nets), "the load net is the line net");
    assert_eq!((parent("-F5"), parent("-F6"), parent("-F7")), (Some("-F7"), Some("-F5"), Some("-F5")), "never itself");
    assert_eq!(by("-F8").rcd.as_deref(), Some("-Q1"), "the first of two before it");
    assert_eq!((by("-F9").rcd.as_deref(), by("-F10").rcd.as_deref()), (None, Some("-Q5")), "only one that takes all of the load");
}
