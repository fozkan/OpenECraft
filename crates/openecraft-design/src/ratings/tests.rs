use super::*;
use crate::geom::p;
use crate::netlist::Netlist;
use crate::parts::{FunctionTemplate, PartRef, PartRole};
use crate::protection::of_device;
use crate::sizing::protective_current;

fn sym(prj: &mut Project, key: &str, x: f32, y: f32, tag: &str, label: &str) {
    let def = prj.symbol(key).unwrap();
    let id = prj.new_id();
    let pins = def.pins.iter().map(|x| x.label.to_string()).collect();
    prj.pages[0].symbols.push(SymbolInst { id, sym: key.into(), pos: p(x, y), tag: tag.into(), label: label.into(), pins, ..Default::default() });
}

fn assign(prj: &mut Project, tag: &str, part: Part) {
    prj.devices.entry(tag.into()).or_default().parts.push(PartRef { number: part.number.clone(), count: 1, ..Default::default() });
    prj.parts.push(part);
}

fn part_with(number: &str, kind: Option<FnKind>, current: &str, power: &str) -> Part {
    let functions = kind.map(|k| FunctionTemplate::new(k, "1 2")).into_iter().collect();
    Part { number: number.into(), functions, current: current.into(), power: power.into(), ..Default::default() }
}

fn set(prj: &mut Project, tag: &str, key: &str, value: &str) {
    properties::set(prj, &Object::Device(tag.into()), key, value).unwrap();
}

/// A device drawn as `symbol` with a part of the kind.
fn device(symbol: &str, tag: &str, kind: FnKind, current: &str, power: &str) -> Project {
    let mut prj = Project::default();
    sym(&mut prj, symbol, 100.0, 100.0, tag, "");
    assign(&mut prj, tag, part_with("P1", Some(kind), current, power));
    prj
}

/// The current and power a calculation reads, A and W.
fn read(prj: &Project, tag: &str, kind: FnKind) -> (Option<f32>, Option<f32>) {
    let p = rated_part(prj, tag, kind).unwrap();
    (parse_current(&p.current), parse_power(&p.power))
}

#[test]
fn the_ratings_of_the_device_come_before_those_of_its_part() {
    let mut prj = device("motor3", "-M1", FnKind::Motor3, "8 A", "4 kW");
    assert_eq!(read(&prj, "-M1", FnKind::Motor3), (Some(8.0), Some(4000.0)));
    // Units of the value set are read; the one that is not set follows in proportion.
    for (value, amps) in [("20 A", 20.0), ("20", 20.0), ("2,5", 2.5), ("500 mA", 0.5)] {
        set(&mut prj, "-M1", CURRENT, value);
        assert_eq!(read(&prj, "-M1", FnKind::Motor3), (Some(amps), Some(amps * 500.0)), "{value}");
    }
    set(&mut prj, "-M1", CURRENT, "");
    for value in ["5.5 kW", "5500 W"] {
        set(&mut prj, "-M1", POWER, value);
        assert_eq!(read(&prj, "-M1", FnKind::Motor3), (Some(11.0), Some(5500.0)), "{value}");
    }
    // A number without a unit in an older file is in kW.
    set(&mut prj, "-M1", POWER, "");
    prj.devices.get_mut("-M1").unwrap().values.insert(POWER.into(), "5,5".into());
    assert_eq!(read(&prj, "-M1", FnKind::Motor3), (Some(11.0), Some(5500.0)));
    set(&mut prj, "-M1", CURRENT, "20 A");
    assert_eq!(read(&prj, "-M1", FnKind::Motor3), (Some(20.0), Some(5500.0)));
    // A part that has only the other one: it is not taken for the device's.
    prj.parts[0].power.clear();
    set(&mut prj, "-M1", CURRENT, "");
    assert_eq!(read(&prj, "-M1", FnKind::Motor3), (None, Some(5500.0)));
    // A device without parts.
    prj.devices.get_mut("-M1").unwrap().parts.clear();
    assert_eq!(read(&prj, "-M1", FnKind::Motor3), (None, Some(5500.0)));
    assert!(rated_part(&prj, "-M2", FnKind::Motor3).is_none());
}

#[test]
fn a_rating_that_is_no_number_above_0_falls_back_to_the_part_with_a_finding() {
    let mut prj = device("motor3", "-M1", FnKind::Motor3, "8 A", "4 kW");
    // As an imported or hand-written file may hold them.
    for (key, value) in [(CURRENT, "about 20"), (CURRENT, "0"), (CURRENT, "-3"), (POWER, "4 kW star"), (POWER, "0")] {
        let d = prj.devices.get_mut("-M1").unwrap();
        d.values.clear();
        d.values.insert(key.into(), value.into());
        assert_eq!(read(&prj, "-M1", FnKind::Motor3), (Some(8.0), Some(4000.0)), "{value}");
        let found = problems(&prj);
        assert_eq!(found.len(), 1, "{value}");
        assert!(found[0].message().starts_with("-M1: the rated ") && found[0].message().contains(&format!("\"{value}\"")), "{}", found[0].message());
        assert_eq!(found[0].target, Some((0, prj.pages[0].symbols[0].id)));
    }
    prj.devices.get_mut("-M1").unwrap().values.clear();
    set(&mut prj, "-M1", CURRENT, "20 A");
    assert!(problems(&prj).is_empty());
}

#[test]
fn a_power_supply_and_a_transformer_keep_their_kind_of_power() {
    let mut prj = device("psu", "-T1", FnKind::PowerSupply, "5 A", "");
    prj.parts[0].voltage = "230 V AC / 24 V DC".into();
    set(&mut prj, "-T1", CURRENT, "10 A");
    assert_eq!(read(&prj, "-T1", FnKind::PowerSupply), (Some(10.0), Some(240.0)));
    set(&mut prj, "-T1", CURRENT, "");
    set(&mut prj, "-T1", POWER, "480 W");
    assert_eq!(read(&prj, "-T1", FnKind::PowerSupply), (Some(20.0), Some(480.0)));
    let mut prj = device("trafo", "-T2", FnKind::Transformer, "", "100 VA");
    set(&mut prj, "-T2", POWER, "0.4 kW");
    assert_eq!(parse_apparent(&rated_part(&prj, "-T2", FnKind::Transformer).unwrap().power), Some(400.0));
}

#[test]
fn the_ratings_are_those_of_the_leading_function() {
    // A circuit breaker with a motor operator, a motor with a brake.
    let mut prj = device("cb3", "-Q1", FnKind::Breaker3, "100 - 160 A", "");
    sym(&mut prj, "motor1", 150.0, 100.0, "-Q1", "");
    assign(&mut prj, "-Q1", part_with("OPERATOR", Some(FnKind::Motor1), "0.5 A", ""));
    set(&mut prj, "-Q1", CURRENT, "125 A");
    assert_eq!(protective_current(&prj, "-Q1"), Some(125.0));
    assert_eq!(read(&prj, "-Q1", FnKind::Motor1).0, Some(0.5));
    let mut prj = device("motor3", "-M1", FnKind::Motor3, "8 A", "4 kW");
    assert_eq!(OwnRatings::of(&prj, "-M1", FnKind::Brake).power, None);
    set(&mut prj, "-M1", POWER, "5.5 kW");
    assert_eq!(OwnRatings::of(&prj, "-M1", FnKind::Brake).power, None);
    assert_eq!(OwnRatings::of(&prj, "-M1", FnKind::Motor3).power, Some(5500.0));
}

#[test]
fn a_protective_device_protects_at_the_rated_current_set_for_it() {
    let mut prj = device("cb1", "-F1", FnKind::Breaker1, "8 - 16 A", "");
    set(&mut prj, "-F1", CURRENT, "10 A");
    assert_eq!(protective_current(&prj, "-F1"), Some(10.0));
    let found = of_device(&prj, "-F1").unwrap();
    assert_eq!((found.part.as_str(), found.rated), ("P1", 10.0));
    let told = |prj: &Project| problems(prj).iter().map(|i| i.message()).collect::<Vec<_>>();
    assert!(told(&prj).is_empty());
    // One current and no characteristic: not known whether it can be set, the larger current counts.
    prj.parts[0].current = "16 A".into();
    for (value, counts) in [("10", 16.0), ("20", 20.0)] {
        set(&mut prj, "-F1", CURRENT, value);
        assert_eq!((protective_current(&prj, "-F1"), of_device(&prj, "-F1").unwrap().rated), (Some(counts), counts));
        assert_eq!(told(&prj), [format!("-F1: {value} A set for the device, but its part P1 states 16 A and not whether it can be set: the calculations take the larger, {counts} A")]);
    }
    set(&mut prj, "-F1", CURRENT, "10 A");
    // A characteristic that is not adjustable: the part counts, and the check says so.
    prj.parts[0].tech_data = "Characteristic: C".into();
    assert_eq!((protective_current(&prj, "-F1"), of_device(&prj, "-F1").unwrap().rated), (Some(16.0), 16.0));
    assert_eq!(told(&prj), ["-F1: 10 A set for the device, but its part P1 is rated 16 A and cannot be set to that: the calculations take 16 A"]);
    // So does the rated current of a fuse link.
    prj.parts[0].tech_data.clear();
    prj.parts[0].subgroup = crate::sizing::FUSE_LINK.into();
    assert_eq!((protective_current(&prj, "-F1"), of_device(&prj, "-F1").unwrap().rated), (Some(16.0), 16.0));
    assert_eq!(told(&prj).len(), 1);
    // Enough without any part, nothing for one with solid links.
    prj.devices.get_mut("-F1").unwrap().parts.clear();
    assert_eq!((protective_current(&prj, "-F1"), of_device(&prj, "-F1").unwrap().rated), (Some(10.0), 10.0));
    assign(&mut prj, "-F1", Part { subgroup: crate::sizing::SOLID_LINK.into(), ..part_with("SOLID", None, "400 A", "") });
    assert_eq!(protective_current(&prj, "-F1"), None);
}

#[test]
fn no_way_to_write_the_current_of_a_part_lets_an_error_pass_silently() {
    const FIXED: &str = "is rated 63 A and cannot be set to that: the calculations take 63 A";
    const LARGER: &str = "states 63 A and not whether it can be set: the calculations take the larger, 63 A";
    const UNREAD: &str = "cannot be read (expected as 63 A), the calculations take the 10 A set for the device: a lower current than that of the part can hide errors";
    // The current of the part; with the characteristic C and without one what counts with 10 A set for the device, and
    // the end of the message ("": none).
    let rows = [
        ("63 A", (63.0, FIXED), (63.0, LARGER)),
        ("3 x 63 A", (63.0, FIXED), (63.0, LARGER)),
        ("63 A (IEC 60947-2)", (63.0, FIXED), (63.0, LARGER)),
        ("6 - 63 A", (63.0, FIXED), (10.0, "")),
        ("6...63 A", (63.0, FIXED), (10.0, "")),
        ("6..63 A", (63.0, FIXED), (10.0, "")),
        ("6 … 63 A", (63.0, FIXED), (10.0, "")),
        ("6 to 63 A", (63.0, FIXED), (10.0, "")),
        ("6 A - 63 A", (63.0, FIXED), (10.0, "")),
        ("630 mA", (10.0, UNREAD), (10.0, UNREAD)),
        ("63", (10.0, UNREAD), (10.0, UNREAD)),
        ("C63", (10.0, UNREAD), (10.0, UNREAD)),
        ("63 AT", (10.0, UNREAD), (10.0, UNREAD)),
        ("on request", (10.0, UNREAD), (10.0, UNREAD)),
        // Not above 0: as if nothing were stated.
        ("0 A", (10.0, ""), (10.0, "")),
        ("", (10.0, ""), (10.0, "")),
    ];
    for (text, fixed, unknown) in rows {
        for (tech, (counts, told)) in [("Characteristic: C", fixed), ("", unknown)] {
            let mut prj = device("cb1", "-F1", FnKind::Breaker1, text, "");
            prj.parts[0].tech_data = tech.into();
            // The same part in two rows of the device.
            let row = prj.devices["-F1"].parts[0].clone();
            prj.devices.get_mut("-F1").unwrap().parts.push(row);
            set(&mut prj, "-F1", CURRENT, "10 A");
            assert_eq!((protective_current(&prj, "-F1"), of_device(&prj, "-F1").map(|p| p.rated)), (Some(counts), Some(counts)), "{text:?} {tech:?}");
            let found: Vec<String> = problems(&prj).iter().map(|i| i.message()).collect();
            assert!(if told.is_empty() { found.is_empty() } else { found.len() == 1 && found[0].ends_with(told) }, "{text:?} {tech:?}: {found:?}");
        }
    }
}

#[test]
fn a_setting_range_goes_before_a_letter_in_the_type() {
    let mut prj = device("cb3", "-Q1", FnKind::Breaker3, "12.5 - 63 A", "");
    prj.parts[0].type_number = "XT C63".into();
    set(&mut prj, "-Q1", CURRENT, "40 A");
    assert_eq!((protective_current(&prj, "-Q1"), problems(&prj).len()), (Some(40.0), 0));
    // Stated in words the characteristic counts.
    prj.parts[0].tech_data = "Characteristic: C".into();
    assert_eq!((protective_current(&prj, "-Q1"), problems(&prj).len()), (Some(63.0), 1));
    // A motor protection switch with a range as other catalogs write it keeps its setting.
    let mut prj = device("cb3", "-Q1", FnKind::MotorProtection, "10...16 A", "");
    set(&mut prj, "-Q1", CURRENT, "12 A");
    assert_eq!((of_device(&prj, "-Q1").map(|p| p.rated), problems(&prj).len()), (Some(12.0), 0));
}

#[test]
fn a_fuse_base_with_an_unreadable_link_counts_with_the_current_set() {
    let mut prj = device("fuse", "-F1", FnKind::Fuse, "160 A", "");
    assign(&mut prj, "-F1", Part { subgroup: crate::sizing::FUSE_LINK.into(), ..part_with("LINK", None, "63", "") });
    set(&mut prj, "-F1", CURRENT, "63 A");
    assert_eq!((protective_current(&prj, "-F1"), of_device(&prj, "-F1").map(|p| p.rated)), (Some(63.0), Some(63.0)));
    let found: Vec<String> = problems(&prj).iter().map(|i| i.message()).collect();
    assert_eq!(found, ["-F1: the current \"63\" of its part LINK cannot be read (expected as 63 A), the calculations take the 63 A set for the device: a lower current than that of the part can hide errors"]);
}

#[test]
fn the_magnetic_release_of_a_motor_protection_switch_does_not_follow_its_setting() {
    let mut prj = device("cb3", "-Q1", FnKind::MotorProtection, "10 A", "");
    let release = |prj: &Project| of_device(prj, "-Q1").map(|p| (p.rated, (p.instantaneous.0 * p.rated).round(), (p.instantaneous.1 * p.rated).round())).unwrap();
    let (_, lo, hi) = release(&prj);
    set(&mut prj, "-Q1", CURRENT, "8 A");
    assert_eq!(release(&prj), (8.0, lo, hi));
    // It follows the top of a setting range, whatever way the range is written.
    prj.parts[0].current = "16 A".into();
    set(&mut prj, "-Q1", CURRENT, "");
    let (_, lo, hi) = release(&prj);
    set(&mut prj, "-Q1", CURRENT, "12 A");
    for range in ["10 - 16 A", "10...16 A", "10..16 A", "10 … 16 A", "10 to 16 A", "10 A - 16 A"] {
        prj.parts[0].current = range.into();
        assert_eq!(release(&prj), (12.0, lo, hi), "{range}");
    }
}

#[test]
fn the_main_part_protects_whatever_the_order_of_the_parts() {
    // A circuit breaker and its auxiliary contact, neither with function templates (#1842).
    let mut prj = device("cb1", "-F1", FnKind::Breaker1, "16 A", "");
    prj.parts[0].functions.clear();
    assign(&mut prj, "-F1", part_with("AUX", None, "6 A", ""));
    prj.settle_part_refs();
    let roles = |prj: &Project| prj.devices["-F1"].parts.iter().map(|r| r.role).collect::<Vec<_>>();
    assert_eq!(roles(&prj), [PartRole::Main, PartRole::Further]);
    prj.devices.get_mut("-F1").unwrap().parts.reverse();
    assert_eq!(of_device(&prj, "-F1").map(|p| (p.part, p.rated)), Some(("P1".into(), 16.0)));
    assert_eq!(protective_current(&prj, "-F1"), Some(16.0));
    // The contact has a template: no part before it hides the breaker either.
    prj.parts[1].functions = vec![FunctionTemplate::new(FnKind::No, "13 14")];
    assert_eq!(protective_current(&prj, "-F1"), Some(16.0));
    // With the contact as the main part no part protects, and the check says so.
    let nl = Netlist::build(&prj, true);
    let found = |prj: &Project| crate::shortcircuit::problems(prj, &nl, &[]).iter().filter(|i| i.message().starts_with("-F1: drawn as a protective device")).count();
    assert_eq!(found(&prj), 0);
    for r in prj.devices.get_mut("-F1").unwrap().parts.iter_mut() {
        r.role = if r.number == "AUX" { PartRole::Main } else { PartRole::Further };
    }
    assert_eq!((protective_current(&prj, "-F1"), found(&prj)), (None, 1));
    // Without a template and without a rated current: left out as well.
    prj.parts[1].functions.clear();
    prj.parts[1].current.clear();
    assert_eq!((protective_current(&prj, "-F1"), found(&prj)), (None, 1));
    // An accessory is passed over, also with the role.
    prj.parts[1].accessory = true;
    assert_eq!((protective_current(&prj, "-F1"), found(&prj)), (Some(16.0), 0));
}
