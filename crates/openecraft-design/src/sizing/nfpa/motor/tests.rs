use super::*;

#[test]
fn a_power_is_read_in_horsepower() {
    let hp = |text: &str| Power::parse(text).and_then(|p| p.hp);
    assert_eq!([hp("10 hp"), hp("1 1/2 HP"), hp("7.5 kW / 10 hp"), hp("7.5 kW (10 hp)"), hp("")], [Some(10.0), Some(1.5), Some(10.0), Some(10.0), None]);
    // Two powers are none that can be read.
    assert_eq!([hp("1/2 hp"), hp("1-1/2 hp"), hp("10/5 hp"), hp("7.5/10 hp"), hp("5/10 hp")], [Some(0.5), Some(1.5), None, None, None]);
    // 7.5 kW are 10.06 hp, no row of the table; 7.457 kW are the 10 hp of a device.
    let table = crate::conductors::by_id("nfpa70-2026").unwrap().motor_table(3).unwrap();
    let row = |p: Power| table.current(p.hp?, 460.0, p.within);
    assert_eq!((row(Power::parse("7.5 kW").unwrap()), row(Power::of_watts(7457.0))), (None, Some(14.0)));
}
