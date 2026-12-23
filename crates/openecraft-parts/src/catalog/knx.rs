//! Generic KNX TP devices for the distribution board: power supplies, couplers and interfaces,
//! switch, dimmer, blind, heating and LED actuators and binary inputs, in the usual channel
//! counts. Each channel is a function template of its own named by its description
//! (`Channel A`), so that one device is placed as an overview with its bus connection and
//! channel by channel on the circuit pages, and the parts list counts it once. They stand in
//! for the parts of a manufacturer whose catalog lacks one.

use super::C;
use crate::FnKind::{self, *};
use crate::FunctionTemplate;

const INST: &str = "Installation devices";
const ACTUATOR: &str = "KNX actuator";
const SYSTEM: &str = "KNX system device";
const SENSOR: &str = "KNX sensor";
const SUPPLIES: &str = "Power supplies, transformers";
/// Width of one module of a DIN rail device, mm.
const MODULE: f32 = 18.0;

fn template(kind: FnKind, pins: &str, description: &str) -> FunctionTemplate {
    FunctionTemplate { description: description.into(), ..FunctionTemplate::new(kind, pins) }
}

/// The bus connection of a KNX device.
fn bus() -> FunctionTemplate {
    template(Generic, "KNX+ KNX-", "KNX bus")
}

/// Channel name `Channel A` … `Channel X` of the channel with index `i`.
fn channel(i: usize) -> String {
    format!("Channel {}", char::from(b'A' + u8::try_from(i).unwrap_or(0)))
}

/// Adds a DIN rail KNX device of `modules` modules with the functions `functions`.
#[allow(clippy::too_many_arguments)]
fn device(c: &mut C, number: &str, desc: &str, group: &str, subgroup: &str, ident: &str, price: f32, modules: f32, functions: Vec<FunctionTemplate>, tech: &str) {
    let p = c.add(number, desc, group, subgroup, ident, price, (modules * MODULE, 90.0, 64.0, 0.05 * modules + 0.05), &[]);
    p.functions = functions;
    p.tech_data = format!("Bus: KNX\n{tech}");
}

pub(super) fn parts(c: &mut C) {
    for (ma, modules, price) in [(320, 2.0, 140.0), (640, 4.0, 190.0), (1280, 6.0, 330.0)] {
        let number = format!("GEN.KNX-PS-{ma}");
        let desc = format!("KNX power supply {ma} mA with choke, 230 V AC, DIN rail");
        let tech = format!("Output current: {ma} mA\nAuxiliary output: 30 V DC");
        device(c, &number, &desc, SUPPLIES, "Power supply", "T", price, modules, vec![template(PowerSupply, "L N KNX+ KNX-", ""), template(Generic, "AUX+ AUX-", "Auxiliary voltage 30 V DC")], &tech);
        let p = c.parts.last_mut().unwrap();
        p.voltage = "230 V AC".into();
        p.current = format!("{ma} mA");
    }
    device(c, "GEN.KNX-LC", "KNX line / area coupler, DIN rail", INST, SYSTEM, "A", 290.0, 2.0, vec![template(Generic, "1+ 1-", "Main line"), template(Generic, "2+ 2-", "Subline")], "Function: Line coupler, area coupler or line repeater\nBus current: 10 mA");
    device(c, "GEN.KNX-IPR", "KNX IP router with KNX Secure, DIN rail", INST, SYSTEM, "A", 390.0, 2.0, vec![template(Generic, "KNX+ KNX- LAN", "KNX bus and Ethernet")], "Function: IP router (KNXnet/IP routing and tunnelling)\nBus current: 10 mA");
    device(c, "GEN.KNX-IPI", "KNX IP interface with KNX Secure, DIN rail", INST, SYSTEM, "A", 240.0, 2.0, vec![template(Generic, "KNX+ KNX- LAN", "KNX bus and Ethernet")], "Function: IP interface (KNXnet/IP tunnelling)\nBus current: 10 mA");
    device(c, "GEN.KNX-USB", "KNX USB interface, DIN rail", INST, SYSTEM, "A", 150.0, 2.0, vec![template(Generic, "KNX+ KNX- USB", "KNX bus and USB")], "Function: USB interface\nBus current: 10 mA");
    // Switch actuators: one normally open contact per channel, 16 A, C-load.
    for (n, modules, price) in [(4, 4.0, 190.0), (8, 8.0, 300.0), (12, 12.0, 420.0), (16, 12.0, 520.0), (24, 18.0, 720.0)] {
        let mut functions = vec![bus()];
        functions.extend((0..n).map(|i| template(No, &format!("{} {}", 2 * i + 1, 2 * i + 2), &channel(i))));
        let p = format!("GEN.KNX-SA-{n}-16A");
        device(c, &p, &format!("KNX switch actuator {n}-fold, 16 A, 230 V AC, C-load, DIN rail"), INST, ACTUATOR, "K", price, modules, functions, &format!("Channels: {n}\nLoad: C-load, 16 A AC1\nBus current: 10 mA"));
        let p = c.parts.last_mut().unwrap();
        (p.voltage, p.current) = ("230 V AC".into(), "16 A".into());
    }
    // Universal dimmers: the supply, then per channel the phase in (1) and the dimmed output (2).
    for (n, modules, watts, price) in [(1, 4.0, 500, 210.0), (2, 4.0, 300, 260.0), (4, 8.0, 300, 450.0)] {
        let mut functions = vec![bus(), template(Generic, "L N", "Supply 230 V AC")];
        functions.extend((0..n).map(|i| template(Generic, &format!("{}.1 {}.2", i + 1, i + 1), &channel(i))));
        let number = format!("GEN.KNX-DIM-{n}");
        let desc = if n == 1 { format!("KNX universal dimmer actuator, {watts} W, LED, DIN rail") } else { format!("KNX universal dimmer actuator {n}-fold, {watts} W per channel, LED, DIN rail") };
        device(c, &number, &desc, INST, ACTUATOR, "K", price, modules, functions, &format!("Channels: {n}\nLoad per channel: {watts} W (R, L, C, LED)\nBus current: 10 mA"));
        let p = c.parts.last_mut().unwrap();
        (p.voltage, p.power) = ("230 V AC".into(), format!("{watts} W"));
    }
    // Blind and shutter actuators: per channel a common feed and the interlocked up and down
    // outputs, drawn as a changeover contact (common, down, up).
    for (n, modules, price) in [(4, 4.0, 260.0), (8, 8.0, 430.0)] {
        let mut functions = vec![bus()];
        functions.extend((0..n).map(|i| template(Changeover, &format!("{} {} {}", 3 * i + 1, 3 * i + 2, 3 * i + 3), &format!("{} up / down", channel(i)))));
        device(c, &format!("GEN.KNX-JA-{n}"), &format!("KNX blind / shutter actuator {n}-fold, 230 V AC, 6 A, DIN rail"), INST, ACTUATOR, "K", price, modules, functions, &format!("Channels: {n}\nMotor outputs: up / down, interlocked\nBus current: 10 mA"));
        let p = c.parts.last_mut().unwrap();
        (p.voltage, p.current) = ("230 V AC".into(), "6 A".into());
    }
    // Heating actuators: electronic outputs for thermal valve drives, 24 or 230 V AC.
    for (n, modules, price) in [(6, 4.0, 240.0), (12, 8.0, 390.0)] {
        let mut functions = vec![bus(), template(Generic, "L N", "Supply of the valve drives")];
        functions.extend((0..n).map(|i| template(No, &format!("{} {}", 2 * i + 1, 2 * i + 2), &channel(i))));
        device(c, &format!("GEN.KNX-HA-{n}"), &format!("KNX heating actuator {n}-fold, electronic outputs for thermal valve drives 24 / 230 V AC, DIN rail"), INST, ACTUATOR, "K", price, modules, functions, &format!("Channels: {n}\nOutputs: electronic, 24 / 230 V AC\nBus current: 10 mA"));
    }
    // LED controller: the supply and one PWM output per colour against the common plus of the supply.
    let mut functions = vec![bus(), template(Generic, "V+ V-", "Supply 12 / 24 V DC")];
    functions.extend([("R", "Channel R (red)"), ("G", "Channel G (green)"), ("B", "Channel B (blue)"), ("W", "Channel W (white)")].iter().map(|(pin, d)| template(Generic, pin, d)));
    device(c, "GEN.KNX-LED-RGBW", "KNX LED controller RGBW, 4 channels, 12 / 24 V DC, constant voltage, DIN rail", INST, ACTUATOR, "K", 230.0, 4.0, functions, "Channels: 4\nOutputs: PWM, 12 / 24 V DC, 4 A per channel\nBus current: 10 mA");
    // Binary inputs for potential-free contacts: per channel the input and its common.
    for (n, modules, price) in [(4, 2.0, 110.0), (8, 4.0, 170.0), (16, 8.0, 290.0)] {
        let mut functions = vec![bus()];
        functions.extend((0..n).map(|i| {
            let letter = char::from(b'A' + u8::try_from(i).unwrap_or(0));
            template(Generic, &format!("{letter}1 {letter}2"), &channel(i))
        }));
        device(c, &format!("GEN.KNX-BE-{n}"), &format!("KNX binary input {n}-fold for potential-free contacts, DIN rail"), INST, SENSOR, "B", price, modules, functions, &format!("Channels: {n}\nInputs: potential-free contacts, scanning voltage from the bus\nBus current: 10 mA"));
    }
}
