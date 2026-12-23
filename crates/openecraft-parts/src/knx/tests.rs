use super::*;
use crate::FunctionTemplate;

fn part(tech: &str, functions: &[(FnKind, &str)]) -> Part {
    Part { tech_data: tech.into(), functions: functions.iter().map(|(k, p)| FunctionTemplate::new(*k, p)).collect(), ..Default::default() }
}

#[test]
fn a_part_is_a_knx_device_by_its_bus_line_and_a_supply_by_its_function() {
    let actuator = part("Bus: KNX\nBus current: 7.5 mA", &[(FnKind::Generic, "KNX+ KNX-"), (FnKind::No, "1 2")]);
    assert!(is_knx(&actuator) && !is_supply(&actuator));
    assert_eq!(bus_current(&actuator), Some(7.5));
    assert_eq!(supply_current(&actuator), None);
    let mut supply = part("Bus: KNX\nOutput current: 640 mA", &[(FnKind::PowerSupply, "L N KNX+ KNX-")]);
    assert!(is_supply(&supply));
    assert_eq!((bus_current(&supply), supply_current(&supply)), (Some(0.0), Some(640.0)));
    supply.tech_data = "Bus: KNX".into();
    supply.current = "1.28 A".into();
    assert_eq!(supply_current(&supply), Some(1280.0));
    assert!(!is_knx(&part("Bus: DALI", &[])) && is_knx(&part("Bus: KNX, DALI", &[])));
    assert_eq!(bus_current(&part("Bus: KNX", &[])), None);
}

#[test]
fn individual_addresses_are_read_in_their_ranges() {
    assert_eq!(Address::parse("1.1.5"), Some(Address { area: 1, line: 1, device: Some(5) }));
    assert_eq!(Address::parse(" 15.15.255 "), Some(Address { area: 15, line: 15, device: Some(255) }));
    assert_eq!(Address::parse("1.2"), Some(Address { area: 1, line: 2, device: None }));
    for bad in ["", "1", "16.1.1", "1.16.1", "1.1.256", "1.1.1.1", "a.1.1", "1..1"] {
        assert_eq!(Address::parse(bad), None, "{bad}");
    }
    let a = Address::parse("1.1.5").unwrap();
    assert_eq!((a.to_string(), a.line_of().to_string()), ("1.1.5".to_string(), "1.1".to_string()));
    assert_eq!(milliamps("12 mA"), Some(12.0));
    assert_eq!(milliamps("12 V"), None);
}
