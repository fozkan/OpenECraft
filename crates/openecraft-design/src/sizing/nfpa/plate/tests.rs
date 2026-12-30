use super::*;

#[test]
fn every_voltage_of_a_text_is_read() {
    let one = |u: f32| Some(vec![(u, u)]);
    let two = Some(vec![(230.0, 230.0), (460.0, 460.0)]);
    for text in ["230/460 V", "230 V / 460 V", "230V/460V", "230 V, 460 V", "230 VAC / 460 VAC", "230,460 V", "230 V 460 V", "230 V; 460 V", "230 V or 460 V", "3 x 230/460 V AC, 60 Hz", "230 V Δ / 460 V Y", "230/460 V ±10 %", "230/460 V +10/-15 %", "3 AC 230 V/460 V 50/60 Hz", "230 V (460 V)", "230/460"] {
        assert_eq!(volts(text), two, "{text}");
    }
    for text in ["460 V", "460 V AC", "3 x 460 V", "3~ 460 V 60 Hz", "460/3/60", "460 V/3 ph/60 Hz", "460 V, 3-phase", "3/PE AC 460 V", "460VAC60HZ", "AC 460 V"] {
        assert_eq!(volts(text), one(460.0), "{text}");
    }
    for text in ["208-230/460 V", "208 V - 230 V / 460 V", "208–230 V, 460 V", "208 to 230 V / 460 V", "208...230/460 V"] {
        assert_eq!(volts(text), Some(vec![(208.0, 230.0), (460.0, 460.0)]), "{text}");
    }
    assert_eq!((volts(""), volts("-")), (Some(vec![]), Some(vec![])));
    for text in ["0.46 kV", "230 V / 460", "460 V low, 230 V", "see nameplate", "460 V 75", "4,160 V x7"] {
        assert_eq!(volts(text), None, "{text}");
    }
}

#[test]
fn several_currents_are_told_from_one() {
    for text in ["", "14 A", "9 A (AC-3)", "14 A, 60 Hz", "17,5 A", "14 A S1 40 °C", "14/14 A", "x", "14 A, SF 1.15", "14 A SF1.15"] {
        assert_eq!(currents(text), Currents::One, "{text}");
    }
    for text in ["28/14 A", "28 A / 14 A", "28A/14A", "28 A, 14 A", "28 A or 14 A", "28 A (14 A)"] {
        assert_eq!(currents(text), Currents::Several(vec![28.0, 14.0]), "{text}");
    }
    assert_eq!(currents("35/17,5 A"), Currents::Several(vec![35.0, 17.5]));
    for text in ["28 A (230 V), 14 A (460 V)", "14 A at 460 V, 28 A at 230 V", "28 - 14 A", "28 (230 V) 14 A", "14 A / 28", "28/14 A AC-3", "1.2 A / 900 mA", "14 A, SFA 16 A", "14 A, 1.15"] {
        assert_eq!(currents(text), Currents::Unclear, "{text}");
    }
}
