use super::*;
use crate::model::{DeviceData, PartRef};
use crate::properties::Object;

fn part(number: &str) -> Part {
    openecraft_parts::default_catalog().into_iter().find(|p| p.number == number).unwrap()
}

/// A project with the devices `tags` of parts `numbers` at their addresses (empty: none).
fn project(devices: &[(&str, &str, &str)]) -> Project {
    let mut prj = Project::default();
    for (tag, number, address) in devices {
        if !prj.parts.iter().any(|p| p.number == *number) {
            prj.parts.push(part(number));
        }
        prj.devices.insert(tag.to_string(), DeviceData { parts: vec![PartRef { number: number.to_string(), count: 1, ..Default::default() }], ..Default::default() });
        if !address.is_empty() {
            crate::properties::set(&mut prj, &Object::Device(tag.to_string()), ADDRESS, address).unwrap();
        }
    }
    prj
}

fn messages(prj: &Project) -> Vec<String> {
    problems(prj).iter().map(Issue::message).collect()
}

#[test]
fn the_devices_of_a_line_draw_their_bus_current_from_its_supplies() {
    let prj = project(&[("-T1", "GEN.KNX-PS-320", "1.1"), ("-K1", "GEN.KNX-SA-24-16A", "1.1.1"), ("-K2", "GEN.KNX-SA-8-16A", "1.1.2"), ("-K9", "GEN.CT-9A-24DC", "")]);
    let devices = devices(&prj);
    assert_eq!(devices.iter().map(|d| d.tag.as_str()).collect::<Vec<_>>(), ["-K1", "-K2", "-T1"], "a contactor is no KNX device");
    let k1 = &devices[0];
    assert_eq!((k1.functions, k1.bus_current, k1.current_known, k1.supply), ((0, 25), 10.0, true, 0.0));
    assert_eq!(devices[2].supply, 320.0);
    assert!(messages(&prj).is_empty(), "{:?}", messages(&prj));
    let lines = lines(&devices);
    assert_eq!(lines.keys().copied().collect::<Vec<_>>(), [Address::parse("1.1")]);
}

#[test]
fn addresses_given_twice_or_no_address_and_lines_without_enough_supply_are_reported() {
    let prj = project(&[("-K1", "GEN.KNX-SA-8-16A", "1.1.1"), ("-K2", "GEN.KNX-SA-8-16A", "1.1.1"), ("-K3", "GEN.KNX-SA-4-16A", "1.1.300"), ("-K4", "GEN.KNX-HA-6", "1.2.1"), ("-T2", "GEN.KNX-PS-320", "1.2")]);
    let m = messages(&prj);
    assert!(m.contains(&"-K2: individual address 1.1.1 is given to -K1 too".to_string()), "{m:?}");
    assert!(m.contains(&"-K3: '1.1.300' is no KNX individual address (area.line.device, e.g. 1.1.5)".to_string()), "{m:?}");
    assert!(m.contains(&"KNX line 1.1: no KNX power supply".to_string()), "{m:?}");
    assert!(!m.iter().any(|m| m.contains("1.2")), "line 1.2 has its supply: {m:?}");
    // Without addresses the devices are one line.
    let many: Vec<(String, &str)> = (1..=40).map(|i| (format!("-K{i}"), "GEN.KNX-SA-4-16A")).collect();
    let mut rows: Vec<(&str, &str, &str)> = many.iter().map(|(t, n)| (t.as_str(), *n, "")).collect();
    rows.push(("-T1", "GEN.KNX-PS-320", ""));
    assert_eq!(messages(&project(&rows)), ["KNX bus: the devices draw 400 mA, the power supplies give 320 mA"]);
    assert_eq!(messages(&project(&rows[..1])), ["KNX devices without a KNX power supply"]);
}

#[test]
fn a_line_segment_takes_64_devices() {
    let tags: Vec<(String, String)> = (1..=65).map(|i| (format!("-K{i}"), format!("1.1.{i}"))).collect();
    let mut rows: Vec<(&str, &str, &str)> = tags.iter().map(|(t, a)| (t.as_str(), "GEN.KNX-BE-4", a.as_str())).collect();
    rows.extend([("-T1", "GEN.KNX-PS-640", "1.1"), ("-T2", "GEN.KNX-PS-640", "1.1")]);
    assert_eq!(messages(&project(&rows)), ["KNX line 1.1: 65 devices, a line segment takes 64: add a line repeater"]);
}

#[test]
fn a_line_is_numbered_in_schematic_order_around_the_numbers_it_has() {
    let mut prj = project(&[("-K1", "GEN.KNX-SA-8-16A", ""), ("-K2", "GEN.KNX-SA-8-16A", "1.1.1"), ("-K3", "GEN.KNX-DIM-2", ""), ("-T1", "GEN.KNX-PS-640", ""), ("-K4", "GEN.KNX-JA-4", "1.2.7")]);
    prj.pages = vec![crate::model::Page::new(0, "1", "", crate::model::PageKind::Schematic), crate::model::Page::new(0, "2", "", crate::model::PageKind::Schematic)].into();
    let s = |id: u64, tag: &str, x: f32| crate::model::SymbolInst { id, sym: "box1".into(), tag: tag.into(), pos: crate::geom::p(x, 40.0), ..Default::default() };
    prj.pages[0].symbols = vec![s(1, "-K3", 80.0), s(2, "-T1", 20.0)];
    prj.pages[1].symbols = vec![s(3, "-K1", 20.0)];
    let line = Address::parse("1.1").unwrap();
    let text = |v: Vec<(String, Address)>| v.into_iter().map(|(t, a)| format!("{t}={a}")).collect::<Vec<_>>();
    assert_eq!(text(numbering(&prj, line, 1, false)), ["-T1=1.1", "-K3=1.1.2", "-K1=1.1.3"]);
    assert_eq!(text(numbering(&prj, line, 10, true)), ["-T1=1.1", "-K3=1.1.10", "-K1=1.1.11", "-K2=1.1.12"]);
}
