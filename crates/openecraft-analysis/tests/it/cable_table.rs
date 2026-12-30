//! The circuits the walk behind a cable was measured on, in one table: for each cable the current, what is not
//! verified, or why nothing flows. The ordinary ones have to stay without a message.

use openecraft_core::issue::Verdict;
use openecraft_core::model::potentials::{PotentialDef, PotentialKind};
use openecraft_core::model::Project;
use openecraft_core::netlist::{Connection, Netlist};
use openecraft_core::symbols::Func;
use openecraft_core::parts::{FnKind, Part};
use openecraft_core::sizing::{cable_drops, CableDrop, Idle};
use openecraft_core::testkit::Kit;
use FnKind::*;

enum Want {
    /// A, without a message.
    Amps(f32),
    /// A part of the message.
    NotVerified(&'static str),
    Nothing(Idle),
}
use Want::*;

/// Tag (or potential), symbol, function and data (current; voltage; technical data) of its part.
type Device = (&'static str, &'static str, Option<(FnKind, &'static str, &'static str, &'static str)>);

struct Circuit {
    name: &'static str,
    devices: Vec<Device>,
    /// `-F1:2 -M1:U1 -W1.1`: from, to and the core of a cable, if it is one; `~` is the second side of a terminal.
    wires: Vec<&'static str>,
    want: Vec<(&'static str, Want)>,
    /// What differs from the preset project: the voltages of its potentials, a rating of a device.
    set: Vec<(&'static str, &'static str)>,
}

fn drawn(c: &Circuit) -> Project {
    // Placed so that no wire touches a connection point that is not its own.
    (0..200).find_map(|seed| placed(c, seed)).unwrap_or_else(|| panic!("{}: no place", c.name))
}

fn placed(c: &Circuit, seed: usize) -> Option<Project> {
    let mut k = Kit::new();
    let mut ids = Vec::new();
    for (i, (name, sym, part)) in c.devices.iter().enumerate() {
        let (x, y) = (40.0 + 40.0 * i as f32, 40.0 + 4.0 * ((i * i * 31 + i * (7 + seed * 13) + seed) % 60) as f32);
        // The label of a potential or a terminal follows its name.
        let (tag, label) = if name.starts_with('-') { name.split('#').next().unwrap().split_once('/').unwrap_or((name, "")) } else { ("", name.split('#').next().unwrap()) };
        ids.push(k.sym(sym, x, y, tag, label));
        if let Some((kind, current, voltage, data)) = part {
            k.part(tag, *kind, "", |p: &mut Part| {
                if *data == "power" {
                    (p.power, p.voltage) = (current.to_string(), voltage.to_string());
                } else {
                    (p.current, p.voltage, p.tech_data) = (current.to_string(), voltage.to_string(), data.to_string());
                }
            });
        }
    }
    let end = |text: &str| {
        let (name, pin) = text.rsplit_once(':').unwrap_or((text, ""));
        let i = c.devices.iter().position(|d| d.0 == name).unwrap_or_else(|| panic!("{}: {name}", c.name));
        (ids[i], pin.to_string())
    };
    // The other side of a terminal has no designation of its own: named for the drawing, then as it was.
    let terminals: Vec<usize> = (0..k.prj.pages[0].symbols.len()).filter(|&i| k.prj.pages[0].symbols[i].sym == "term").collect();
    terminals.iter().for_each(|&i| k.prj.pages[0].symbols[i].pins[1] = "~".into());
    for wire in &c.wires {
        let f: Vec<&str> = wire.split(' ').collect();
        let (a, b) = (end(f[0]), end(f[1]));
        match f.get(2).and_then(|w| w.split_once('.')) {
            Some((cable, core)) => k.core((a.0, &a.1), (b.0, &b.1), cable, core),
            None => k.wire((a.0, &a.1), (b.0, &b.1)),
        };
    }
    for (cable, _) in &c.want {
        k.cable(cable, "1 2 3 4 5", "10 mm²", 5.0);
    }
    terminals.iter().for_each(|&i| k.prj.pages[0].symbols[i].pins[1] = String::new());
    for (name, value) in &c.set {
        if name.starts_with('-') {
            openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Device(name.to_string()), "device.rated_power", value).unwrap();
        } else if *name == "supply" {
            k.prj.electrical.supply.voltage = value.parse().unwrap();
        } else if let Some(d) = k.prj.potentials.iter_mut().find(|d| d.name == *name) {
            d.voltage = value.to_string();
        } else {
            k.prj.potentials.push(PotentialDef { name: name.to_string(), kind: PotentialKind::DcPlus, voltage: value.to_string(), ..Default::default() });
        }
    }
    let page = &k.prj.pages[0];
    let points: Vec<_> = page.symbols.iter().flat_map(|s| (0..s.pins.len()).map(|i| k.prj.symbol(&s.sym).unwrap().pin_world(i, s.pos, s.rot, s.mirror))).collect();
    let touches = page.wires.iter().any(|w| points.iter().any(|&q| !w.a.same(q) && !w.b.same(q) && w.contact_inside(q)));
    (!touches).then_some(k.prj)
}

fn drops(prj: &Project) -> Vec<CableDrop> {
    cable_drops(prj, &openecraft_core::analysis::Analysis::build(prj).connections)
}

const COIL: Option<(FnKind, &str, &str, &str)> = Some((Coil, "9 A (AC-3)", "24 V DC", "Coil power: 3 W"));
const CARD: Option<(FnKind, &str, &str, &str)> = Some((Generic, "", "24 V DC", "Current consumption: 50 mA"));
const VALVE: Option<(FnKind, &str, &str, &str)> = Some((Valve, "", "24 V DC", "Current consumption: 500 mA"));
const SENSOR: Option<(FnKind, &str, &str, &str)> = Some((Sensor, "", "10 - 30 V DC", "Current consumption: 15 mA"));
const SUPPLY: Option<(FnKind, &str, &str, &str)> = Some((PowerSupply, "20 A", "230 V AC / 24 V DC", ""));

fn breaker(a: &'static str) -> Option<(FnKind, &'static str, &'static str, &'static str)> {
    Some((Breaker1, a, "", ""))
}

fn load(kind: FnKind, a: &'static str, v: &'static str) -> Option<(FnKind, &'static str, &'static str, &'static str)> {
    Some((kind, a, v, ""))
}

fn table() -> Vec<Circuit> {
    let mut all = Vec::new();
    let mut add = |name, devices: Vec<Device>, wires: Vec<&'static str>, want: Vec<(&'static str, Want)>| all.push(Circuit { name, devices, wires, want, set: Vec::new() });
    let phases = || vec![("L1", "pot_l1", None), ("L2", "pot_l2", None), ("L3", "pot_l3", None), ("-F1", "cb3", Some((Breaker3, "32 A", "", "")))];
    let infeed = ["L1 -F1:1", "L2 -F1:3", "L3 -F1:5"];
    let motor = |a| load(Motor3, a, "400 V AC");
    add(
        "motor with contactor and overload relay",
        [phases(), vec![("-Q1", "main3", None), ("-F2", "ol3", Some((Overload, "7 - 10 A", "", ""))), ("-M1", "motor3", motor("9 A"))]].concat(),
        [&infeed[..], &["-F1:2 -Q1:1 -W1.1", "-F1:4 -Q1:3 -W1.2", "-F1:6 -Q1:5 -W1.3", "-Q1:2 -F2:1", "-Q1:4 -F2:3", "-Q1:6 -F2:5", "-F2:2 -M1:U1 -W2.1", "-F2:4 -M1:V1 -W2.2", "-F2:6 -M1:W1 -W2.3"]].concat(),
        vec![("-W1", Amps(9.0)), ("-W2", Amps(9.0))],
    );
    add(
        "motor behind a converter",
        [phases(), vec![("-T1", "vfd", load(FrequencyConverter, "10 A", "400 V AC")), ("-M1", "motor3", motor("8 A"))]].concat(),
        [&infeed[..], &["-F1:2 -T1:L1 -W1.1", "-F1:4 -T1:L2 -W1.2", "-F1:6 -T1:L3 -W1.3", "-T1:U -M1:U1 -W2.1", "-T1:V -M1:V1 -W2.2", "-T1:W -M1:W1 -W2.3"]].concat(),
        vec![("-W1", Amps(10.0)), ("-W2", Amps(8.0))],
    );
    for (name, rated, m, want) in [("soft starter larger than its motor", "25 A", "9 A", 9.0), ("soft starter smaller than its motor", "16 A", "20 A", 20.0)] {
        add(
            name,
            [phases(), vec![("-T1", "softstarter", load(SoftStarter, rated, "400 V AC")), ("-M1", "motor3", motor(m))]].concat(),
            [&infeed[..], &["-F1:2 -T1:1L1 -W1.1", "-F1:4 -T1:3L2 -W1.2", "-F1:6 -T1:5L3 -W1.3", "-T1:2T1 -M1:U1 -W2.1", "-T1:4T2 -M1:V1 -W2.2", "-T1:6T3 -M1:W1 -W2.3"]].concat(),
            vec![("-W1", Amps(want)), ("-W2", Amps(want))],
        );
    }
    add(
        "star-delta starter",
        [phases(), vec![("-Q1", "main3", None), ("-Q2", "main3", None), ("-Q3", "main3", None), ("-X1/1", "term", None), ("-X1/2", "term", None), ("-X1/3", "term", None), ("-M1", "motor3_6", motor("20 A"))]].concat(),
        [
            &infeed[..],
            &["-F1:2 -X1/1 -W1.1", "-F1:4 -X1/2 -W1.2", "-F1:6 -X1/3 -W1.3", "-X1/1 -Q1:1", "-X1/2 -Q1:3", "-X1/3 -Q1:5", "-X1/1 -Q2:1", "-X1/2 -Q2:3", "-X1/3 -Q2:5"],
            &["-Q1:2 -M1:U1", "-Q1:4 -M1:V1", "-Q1:6 -M1:W1", "-Q2:2 -M1:W2", "-Q2:4 -M1:U2", "-Q2:6 -M1:V2", "-M1:W2 -Q3:1", "-M1:U2 -Q3:3", "-M1:V2 -Q3:5", "-Q3:2 -Q3:4", "-Q3:4 -Q3:6"],
        ]
        .concat(),
        vec![("-W1", Amps(20.0))],
    );
    add(
        "coil of the catalog behind a breaker and a push button",
        vec![("+24V", "pot_24", None), ("0V", "pot_0v", None), ("-F1", "cb1", breaker("6 A")), ("-X1/1", "term", None), ("-X1/2", "term", None), ("-S1", "pb_no", None), ("-K1", "coil", COIL)],
        vec!["+24V -F1:1", "-F1:2 -X1/1", "-X1/1:~ -S1:13 -W1.1", "-S1:14 -X1/2 -W1.2", "-X1/2:~ -K1:A1", "-K1:A2 0V"],
        vec![("-W1", Amps(0.125))],
    );
    add(
        "coil whose circuit gives no voltage, its part one of the contacts",
        vec![("-F1", "cb1", breaker("6 A")), ("-X1/1", "term", None), ("-K1", "coil", Some((Coil, "", "690 V AC", "Coil power: 12 W")))],
        vec!["-F1:2 -X1/1 -W1.1", "-X1/1 -K1:A1"],
        vec![("-W1", NotVerified("the voltage of -K1 is missing"))],
    );
    add(
        "coil for a range of voltages",
        vec![("-F1", "cb1", breaker("6 A")), ("-X1/1", "term", None), ("-K1", "coil", Some((Coil, "", "690 V AC", "Coil voltage: 24...60 V\nCoil power: 12 W")))],
        vec!["-F1:2 -X1/1 -W1.1", "-X1/1 -K1:A1"],
        vec![("-W1", Amps(0.5))],
    );
    add(
        "inputs of a card",
        vec![("+24V", "pot_24", None), ("+24V#2", "pot_24", None), ("0V", "pot_0v", None), ("-X1/1", "term", None), ("-X1/2", "term", None), ("-B1", "limit", None), ("-A1", "plcbox_di8", CARD)],
        vec!["+24V -X1/1", "-X1/1:~ -B1:13 -W1.1", "-B1:14 -X1/2 -W1.2", "-X1/2:~ -A1:0", "+24V#2 -A1:L+", "-A1:M 0V"],
        vec![("-W1", Nothing(Idle::Signals))],
    );
    add(
        "outputs of a card",
        vec![("+24V", "pot_24", None), ("0V", "pot_0v", None), ("0V#2", "pot_0v", None), ("-F1", "cb1", breaker("6 A")), ("-X1/1", "term", None), ("-A1", "plcbox_do8", CARD), ("-Y1", "valve", VALVE), ("-Y2", "valve", VALVE)],
        vec!["+24V -F1:1", "-F1:2 -X1/1 -W1.1", "-X1/1 -A1:L+", "-A1:M 0V", "-A1:0 -Y1:A1 -W2.1", "-Y1:A2 0V#2", "-A1:1 -Y2:A1", "-Y2:A2 -Y1:A2"],
        vec![("-W1", Amps(1.05)), ("-W2", Amps(0.5))],
    );
    add(
        "outputs of a card with a supply of their own",
        vec![("+24V", "pot_24", None), ("+24V#2", "pot_24", None), ("-F1", "cb1", breaker("6 A")), ("-F2", "cb1", breaker("6 A")), ("-X1/1", "term", None), ("-A1", "plcbox_do8", CARD), ("-A1/1L+", "term", None), ("-Y1", "valve", VALVE)],
        vec!["+24V -F1:1", "+24V#2 -F2:1", "-F1:2 -X1/1 -W1.1", "-X1/1 -A1:L+", "-F2:2 -A1/1L+", "-A1:0 -Y1:A1"],
        vec![("-W1", NotVerified("-A1 may be fed over it"))],
    );
    add(
        "sensor without a drawn plus",
        vec![("-T1", "psu", SUPPLY), ("-F3", "cb1", breaker("2 A")), ("-X1/1", "term", None), ("-X1/2", "term", None), ("-X1/3", "term", None), ("-B1", "box2", SENSOR), ("-A1", "plcbox_di8", CARD)],
        vec!["-T1:L+ -F3:1", "-F3:2 -X1/1", "-T1:M -X1/2", "-X1/3 -A1:0", "-X1/1:~ -B1:1 -W1.1", "-X1/2:~ -B1:2 -W1.2", "-X1/3:~ -B1:3 -W1.3"],
        vec![("-W1", Amps(0.015))],
    );
    add(
        "lighting behind a switch",
        vec![("L1", "pot_l1", None), ("N", "pot_n", None), ("-F1", "cb1", breaker("10 A")), ("-S1", "key_no", None), ("-E1", "lamp", Some((Signal, "", "230 V AC", "Current consumption: 0.5 A")))],
        vec!["L1 -F1:1", "-F1:2 -S1:13 -W1.1", "-S1:14 -E1:X1 -W2.1", "-E1:X2 N -W2.2"],
        vec![("-W1", Amps(0.5)), ("-W2", Amps(0.5))],
    );
    let outlet = || ("-X1", "socket", load(SocketOutlet, "16 A", "230 V AC"));
    let rcd = || ("-F1", "rcd2", Some((ResidualCurrent, "40 A", "", "")));
    add(
        "outlet behind the residual current device and the breaker",
        vec![("L1", "pot_l1", None), ("N", "pot_n", None), rcd(), ("-F2", "cb1", breaker("16 A")), outlet()],
        vec!["L1 -F1:1", "N -F1:3", "-F1:2 -F2:1", "-F2:2 -X1:L -W1.1", "-F1:4 -X1:N -W1.2"],
        vec![("-W1", Amps(16.0))],
    );
    add(
        "outlet behind the breaker and the residual current device",
        vec![("L1", "pot_l1", None), ("N", "pot_n", None), rcd(), ("-F2", "cb1", breaker("16 A")), outlet()],
        vec!["L1 -F2:1", "-F2:2 -F1:1", "N -F1:3", "-F1:2 -X1:L -W1.1", "-F1:4 -X1:N -W1.2"],
        vec![("-W1", Amps(16.0))],
    );
    let two = |a| vec![("L1", "pot_l1", None), ("L2", "pot_l2", None), ("N", "pot_n", None), ("-F1", "cb2", Some((Breaker2, "16 A", "", ""))), ("-Q1", "swdisc2", None), ("-E1", "heater", load(Heater, a, "230 V AC")), ("-E2", "heater", load(Heater, a, "230 V AC"))];
    let poles = ["L1 -F1:1", "L2 -F1:3", "-F1:2 -Q1:1 -W1.1", "-F1:4 -Q1:3 -W1.2", "-Q1:2 -E1:1", "-Q1:4 -E2:1"];
    add("two poles, a load on each", two("10 A"), poles.to_vec(), vec![("-W1", Amps(10.0))]);
    add("two poles, a load from each to the neutral", two("12 A"), [&poles[..], &["-E1:2 N", "-E2:2 N"]].concat(), vec![("-W1", Amps(12.0))]);
    add(
        "plus and minus of a power supply in two cables",
        vec![("-T1", "psu", SUPPLY), ("-E1", "box1", load(Generic, "18 A", "24 V DC"))],
        vec!["-T1:L+ -E1:1 -W1.1", "-E1:2 -T1:M -W2.1"],
        vec![("-W1", Amps(18.0)), ("-W2", Amps(18.0))],
    );
    add(
        "minus of several loads in a cable of its own",
        vec![("-T1", "psu", SUPPLY), ("-E1", "box1", load(Generic, "9 A", "24 V DC")), ("-E2", "box1", load(Generic, "9 A", "24 V DC")), ("-X1/1", "term", None), ("-X1/2", "term", None)],
        vec!["-T1:L+ -X1/1 -W1.1", "-X1/1:~ -E1:1", "-X1/1:~ -E2:1", "-E1:2 -X1/2:~", "-E2:2 -X1/2:~", "-X1/2 -T1:M -W2.1"],
        vec![("-W1", Amps(18.0)), ("-W2", NotVerified("only return conductors"))],
    );
    add(
        "drawing without a potential",
        vec![("-F1", "cb1", breaker("16 A")), ("-E1", "heater", load(Heater, "10 A", "230 V AC"))],
        vec!["-F1:2 -E1:1 -W1.1"],
        vec![("-W1", Amps(10.0))],
    );
    add(
        "box with a consumption and a load behind it",
        vec![("L1", "pot_l1", None), ("-F1", "cb1", breaker("40 A")), ("-Z1", "box1", Some((Generic, "", "230 V AC", "Current consumption: 20 mA"))), ("-E1", "heater", load(Heater, "30 A", "230 V AC"))],
        vec!["L1 -F1:1", "-F1:2 -Z1:1 -W1.1", "-Z1:2 -E1:1"],
        vec![("-W1", Amps(30.02))],
    );
    add(
        "protective conductor alone, and a cable that ends at terminals",
        vec![("PE", "pot_pe", None), ("L1", "pot_l1", None), ("-F1", "cb1", breaker("6 A")), ("-X1/1", "term", None), ("-X1/PE", "term", None), ("-M1", "motor3", motor("9 A"))],
        vec!["PE -X1/PE", "-X1/PE:~ -M1:PE -W1.1", "L1 -F1:1", "-F1:2 -X1/1 -W2.1"],
        vec![("-W1", Nothing(Idle::Protective)), ("-W2", Nothing(Idle::End))],
    );
    add(
        "load without data",
        vec![("L1", "pot_l1", None), ("-F1", "cb1", breaker("16 A")), ("-E1", "heater", load(Heater, "", ""))],
        vec!["L1 -F1:1", "-F1:2 -E1:1 -W1.1"],
        vec![("-W1", NotVerified("rated current of the load -E1 missing"))],
    );
    add(
        "coil with a suppressor diode across it",
        vec![("+24V", "pot_24", None), ("0V", "pot_0v", None), ("-F1", "cb1", breaker("6 A")), ("-X1/1", "term", None), ("-Y1", "valve", VALVE), ("-V1", "diode", None)],
        vec!["+24V -F1:1", "-F1:2 -X1/1 -W1.1", "-X1/1:~ -Y1:A1", "-Y1:A2 0V", "-Y1:A1 -V1:K", "-V1:A -Y1:A2"],
        vec![("-W1", Amps(0.5))],
    );
    all.extend(voltages());
    all
}

/// The rows for the voltage a load is at; the calculation of each stands beside it.
fn voltages() -> Vec<Circuit> {
    let mut all = Vec::new();
    let mut add = |name, set: Vec<(&'static str, &'static str)>, devices: Vec<Device>, wires: Vec<&'static str>, want: Vec<(&'static str, Want)>| all.push(Circuit { name, devices, wires, want, set });
    // A power alone, in W.
    let power = |kind: FnKind, p: &'static str, v: &'static str| Some((kind, p, v, "power"));
    let heater = |p, v| ("-E1", "heater", power(Heater, p, v));
    let one = |e: Device| vec![("L1", "pot_l1", None), ("N", "pot_n", None), ("-F1", "cb1", breaker("16 A")), e];
    let to_n = || vec!["L1 -F1:1", "-F1:2 -E1:1 -W1.1", "-E1:2 N"];
    // B2: the voltage stated at N. 1200 / 230 = 5.217; 1200 / 120 = 10; 1200 / 277 = 4.332.
    add("only a power on L1-N, 400/230 V", vec![], one(heater("1200 W", "")), to_n(), vec![("-W1", Amps(5.217))]);
    add("only a power on L1-N, 120/240 V", vec![("L1", "240 V AC"), ("L2", "240 V AC"), ("N", "120 V AC")], one(heater("1200 W", "")), to_n(), vec![("-W1", Amps(10.0))]);
    add("only a power on L1-N, 480Y/277 V", vec![("L1", "480 V AC"), ("L2", "480 V AC"), ("L3", "480 V AC"), ("N", "277 V AC")], one(heater("1200 W", "")), to_n(), vec![("-W1", Amps(4.332))]);
    // N states none: 400 / 1.732 = 230.9; 1200 / 230.9 = 5.196.
    add("only a power on L1-N, N without a voltage", vec![("N", "")], one(heater("1200 W", "")), to_n(), vec![("-W1", Amps(5.196))]);
    // 0 V is a reference, not a voltage: the same.
    add("only a power on L1-N, N of 0 V", vec![("N", "0 V")], one(heater("1200 W", "")), to_n(), vec![("-W1", Amps(5.196))]);
    // B1: the line voltage. 2400 / 400 = 6; 2400 / 240 = 10. L1 stating 230 V of a supply of 400 V: 400 V again.
    let two = |e: Device| vec![("L1", "pot_l1", None), ("L2", "pot_l2", None), ("-F1", "cb2", Some((Breaker2, "16 A", "", ""))), e];
    let between = || vec!["L1 -F1:1", "L2 -F1:3", "-F1:2 -E1:1 -W1.1", "-F1:4 -E1:2 -W1.2"];
    add("only a power on two phases, 400 V", vec![], two(heater("2400 W", "")), between(), vec![("-W1", Amps(6.0))]);
    add("only a power on two phases, 120/240 V", vec![("L1", "240 V AC"), ("L2", "240 V AC"), ("N", "120 V AC")], two(heater("2400 W", "")), between(), vec![("-W1", Amps(10.0))]);
    add("two phases that state their voltage to the neutral", vec![("L1", "230 V AC"), ("L2", "230 V AC")], two(heater("2400 W", "")), between(), vec![("-W1", Amps(6.0))]);
    // B3: 48 / 24 = 2.
    let dc = |e: Device| vec![("+24V", "pot_24", None), ("0V", "pot_0v", None), ("-F1", "cb1", breaker("6 A")), e];
    let to_0v = || vec!["+24V -F1:1", "-F1:2 -Y1:A1 -W1.1", "-Y1:A2 0V"];
    add("only a power between plus and minus", vec![], dc(("-Y1", "valve", power(Valve, "48 W", ""))), to_0v(), vec![("-W1", Amps(2.0))]);
    // (a) The plus alone: 48 / 24 = 2.
    add("only a power, the minus not drawn", vec![], dc(("-Y1", "valve", power(Valve, "48 W", ""))), vec!["+24V -F1:1", "-F1:2 -Y1:A1 -W1.1"], vec![("-W1", Amps(2.0))]);
    // B4: from +24V or +48V, the lower: 48 / 24 = 2, not 1.
    add(
        "a changeover contact between two voltages",
        vec![("+48V", "48 V DC")],
        vec![("+24V", "pot_24", None), ("+48V", "pot_24", None), ("0V", "pot_0v", None), ("-S1", "co", None), ("-Y1", "valve", power(Valve, "48 W", ""))],
        vec!["+24V -S1:12", "+48V -S1:14", "-S1:11 -Y1:A1 -W1.1", "-Y1:A2 0V"],
        vec![("-W1", Amps(2.0))],
    );
    // C2, traced lower: 24 / 24 = 1, not 24 / 48 = 0.5. A resistor never takes more than its power: 2000 / 400 = 5.
    add("a valve of 48 V on 24 V", vec![], dc(("-Y1", "valve", power(Valve, "24 W", "48 V DC"))), to_0v(), vec![("-W1", Amps(1.0))]);
    add("a heater of 400 V on 230 V", vec![], one(heater("2000 W", "400 V AC")), to_n(), vec![("-W1", Amps(5.0))]);
    // C2, traced higher: a silent pass otherwise.
    add("a heater of 230 V between two phases", vec![], two(heater("2300 W", "230 V AC")), between(), vec![("-W1", NotVerified("-E1 is rated for 230 V, but connected to 400 V"))]);
    // C1, a resistor of 220 V on 230 V: 2200 / 220 x 230 / 220 = 10.455. A valve takes the lower: 23 / 23 = 1 on 24 V.
    add("a heater of 220 V on 230 V", vec![], one(heater("2200 W", "220 V AC")), to_n(), vec![("-W1", Amps(10.455))]);
    add("a valve of 23 V on 24 V", vec![], dc(("-Y1", "valve", power(Valve, "23 W", "23 V DC"))), to_0v(), vec![("-W1", Amps(1.0))]);
    // A range holds the traced one: 24 / 24 = 1.
    add("a valve for a range of voltages", vec![], dc(("-Y1", "valve", power(Valve, "24 W", "12 - 48 V DC"))), to_0v(), vec![("-W1", Amps(1.0))]);
    // D: a phase alone tells nothing, nor do potentials without a voltage.
    add("only a power, only the phase drawn", vec![], one(heater("1200 W", "")), vec!["L1 -F1:1", "-F1:2 -E1:1 -W1.1"], vec![("-W1", NotVerified("the voltage of -E1 is missing"))]);
    add("only a power, potentials without a voltage", vec![("L1", ""), ("N", "")], one(heater("1200 W", "")), to_n(), vec![("-W1", NotVerified("the voltage of -E1 is missing"))]);
    // Four lamps of 230 W: 4 x 230 / 230 = 4, not 4 x 230 / 400 = 2.3.
    let lamp = |tag| (tag, "lamp", power(Signal, "230 W", "230 V AC"));
    add(
        "lamps on L1-N behind a breaker",
        vec![],
        vec![("L1", "pot_l1", None), ("N", "pot_n", None), ("-F1", "cb1", breaker("16 A")), ("-X1/1", "term", None), lamp("-E1"), lamp("-E2"), lamp("-E3"), lamp("-E4")],
        vec!["L1 -F1:1", "-F1:2 -X1/1 -W1.1", "-X1/1:~ -E1:X1", "-X1/1:~ -E2:X1", "-X1/1:~ -E3:X1", "-X1/1:~ -E4:X1", "-E1:X2 N", "-E2:X2 N", "-E3:X2 N", "-E4:X2 N"],
        vec![("-W1", Amps(4.0))],
    );
    // 23 / 230 = 0.1, not 23 / 400 = 0.0575.
    add(
        "coil of a contactor on L1-N behind a breaker",
        vec![],
        vec![("L1", "pot_l1", None), ("N", "pot_n", None), ("-F1", "cb1", breaker("6 A")), ("-K1", "coil", Some((Coil, "", "230 V AC", "Coil power: 23 W")))],
        vec!["L1 -F1:1", "-F1:2 -K1:A1 -W1.1", "-K1:A2 N"],
        vec![("-W1", Amps(0.1))],
    );
    // A device of 230 V with an input on 24 V: at L and N it is 230 V. 9 A as stated; 2000 / 230 = 8.696.
    let started = |part| vec![("L1", "pot_l1", None), ("N", "pot_n", None), ("+24V", "pot_24", None), ("0V", "pot_0v", None), ("-F1", "cb1", breaker("16 A")), ("-E1", "box2", part)];
    let inputs = || vec!["L1 -F1:1", "-F1:2 -E1:1 -W1.1", "-E1:2 N", "+24V -E1:3", "-E1:4 0V"];
    add("device of 230 V and 9 A with an input of 24 V", vec![], started(load(Generic, "9 A", "")), inputs(), vec![("-W1", Amps(9.0))]);
    add("device of 230 V and 2000 W with an input of 24 V", vec![], started(power(Generic, "2000 W", "")), inputs(), vec![("-W1", Amps(8.696))]);
    // The mating pin of the plug is drawn apart.
    add(
        "load behind a plug whose halves are drawn apart",
        vec![],
        vec![("+24V", "pot_24", None), ("-F1", "cb1", breaker("16 A")), ("-X7/1", "plug_m", None), ("-X7/1#2", "plug_f", None), ("-E1", "box1", load(Generic, "15 A", "24 V DC"))],
        vec!["+24V -F1:1", "-F1:2 -X7/1 -W1.1", "-X7/1#2 -E1:1"],
        vec![("-W1", Amps(15.0))],
    );
    // Three loads of 50 A in balance give no current in the PEN conductor, not 150 A.
    let on = |tag| (tag, "box1", load(Generic, "50 A", "230 V AC"));
    add(
        "PEN of three phases in a cable of its own",
        vec![],
        vec![("PEN", "pot_pe", None), ("L1", "pot_l1", None), ("L2", "pot_l2", None), ("L3", "pot_l3", None), ("-X1/1", "term", None), ("-X2/1", "term", None), on("-E1"), on("-E2"), on("-E3")],
        vec!["PEN -X1/1", "-X1/1:~ -X2/1 -W1.1", "-X2/1:~ -E1:2", "-X2/1:~ -E2:2", "-X2/1:~ -E3:2", "L1 -E1:1", "L2 -E2:1", "L3 -E3:1"],
        vec![("-W1", NotVerified("only return conductors"))],
    );
    // Behind one main breaker each circuit has its 8 A, not the 24 A of all three.
    let of = |tag| (tag, "heater", load(Heater, "8 A", "230 V AC"));
    add(
        "one terminal label in three circuits",
        vec![],
        vec![
            ("L1", "pot_l1", None), ("-F0", "cb1", breaker("40 A")),
            ("-F1", "cb1", breaker("10 A")), ("-F2", "cb1", breaker("10 A")), ("-F3", "cb1", breaker("10 A")),
            ("-X1/L", "term", None), ("-X1/L#2", "term", None), ("-X1/L#3", "term", None), of("-E1"), of("-E2"), of("-E3"),
        ],
        vec!["L1 -F0:1", "-F0:2 -F1:1", "-F0:2 -F2:1", "-F0:2 -F3:1", "-F1:2 -X1/L", "-F2:2 -X1/L#2", "-F3:2 -X1/L#3", "-X1/L:~ -E1:1 -W1.1", "-X1/L#2:~ -E2:1 -W2.1", "-X1/L#3:~ -E3:1 -W3.1"],
        vec![("-W1", Amps(8.0)), ("-W2", Amps(8.0)), ("-W3", Amps(8.0))],
    );
    // 3 x 20 = 60 A would be too much for 10 mm² (44 A): whether the three are one terminal nobody can tell.
    let of = |tag| (tag, "heater", load(Heater, "20 A", "230 V AC"));
    add(
        "one terminal label in three circuits, too much together",
        vec![],
        vec![
            ("L1", "pot_l1", None), ("-F0", "cb1", breaker("40 A")),
            ("-F1", "cb1", breaker("25 A")), ("-F2", "cb1", breaker("25 A")), ("-F3", "cb1", breaker("25 A")),
            ("-X1/L", "term", None), ("-X1/L#2", "term", None), ("-X1/L#3", "term", None), of("-E1"), of("-E2"), of("-E3"),
        ],
        vec!["L1 -F0:1", "-F0:2 -F1:1", "-F0:2 -F2:1", "-F0:2 -F3:1", "-F1:2 -X1/L -W1.1", "-F2:2 -X1/L#2", "-F3:2 -X1/L#3", "-X1/L:~ -E1:1", "-X1/L#2:~ -E2:1", "-X1/L#3:~ -E3:1"],
        vec![("-W1", NotVerified("-X1 has a terminal drawn several times"))],
    );
    // 5 A of its own, 45 A at the other drawing: 50 A are more than 44 A.
    add(
        "a small load here, a large one at the other drawing of the terminal",
        vec![],
        vec![("+24V", "pot_24", None), ("-F1", "cb1", breaker("50 A")), ("-F2", "cb1", breaker("50 A")), ("-X1/1", "term", None), ("-X1/1#2", "term", None), ("-E1", "box1", load(Generic, "5 A", "24 V DC")), ("-E2", "box1", load(Generic, "45 A", "24 V DC"))],
        vec!["+24V -F1:1", "+24V -F2:1", "-F1:2 -X1/1 -W1.1", "-X1/1:~ -E1:1", "-F2:2 -X1/1#2", "-X1/1#2:~ -E2:1"],
        vec![("-W1", NotVerified("-X1 has a terminal drawn several times"))],
    );
    // The supply is left at 400 V. 120 V is neither its line voltage nor 400 / 1.73 or / 2: which one is wrong is not known.
    add("phases that do not fit the supply of the project", vec![("L1", "120 V AC"), ("L2", "120 V AC"), ("N", "120 V AC")], two(heater("4800 W", "")), between(), vec![("-W1", NotVerified("its phases state 120 V, the supply of the project is set to 400 V"))]);
    // 240 V may be 400 / 1.73 too; without a third phase it is the line voltage: 4800 / 240 = 20, 1200 / 120 = 10.
    add("two phases of 240 V, N without a voltage", vec![("L1", "240 V AC"), ("L2", "240 V AC"), ("N", "")], two(heater("4800 W", "")), between(), vec![("-W1", Amps(20.0))]);
    add("one of two phases of 240 V, N without a voltage", vec![("L1", "240 V AC"), ("L2", "240 V AC"), ("N", "")], [one(heater("1200 W", "")), vec![("L2", "pot_l2", None)]].concat(), to_n(), vec![("-W1", Amps(10.0))]);
    // The supply set right, N left at its preset 230 V: between the phases the line voltage. 2300 / 230 = 10; 2080 / 208 = 10.
    add("two phases of a supply of 230 V", vec![("supply", "230"), ("L1", "230 V AC"), ("L2", "230 V AC")], two(heater("2300 W", "")), between(), vec![("-W1", Amps(10.0))]);
    add("two phases of a supply of 208 V", vec![("supply", "208"), ("L1", "208 V AC"), ("L2", "208 V AC"), ("N", "208 V AC")], two(heater("2080 W", "")), between(), vec![("-W1", Amps(10.0))]);
    // A load for a range does not tell which voltage it is: 1200 / 120 = 10, not 1200 / 240 = 5.
    for (name, own) in [("one of two phases of 240 V, a load for 100 - 240 V", "100 - 240 V AC"), ("one of two phases of 240 V, a load for 120/240 V", "120/240 V AC")] {
        add(name, vec![("L1", "240 V AC"), ("L2", "240 V AC"), ("N", "")], [one(("-E1", "box1", power(Generic, "1200 W", own))), vec![("L2", "pot_l2", None)]].concat(), to_n(), vec![("-W1", Amps(10.0))]);
    }
    // A control circuit of 230 V in a project of 480 V, whose other phases state 480 V: 46 / 230 = 0.2.
    add("control circuit of 230 V on a supply of 480 V", vec![("supply", "480"), ("L1", "230 V AC"), ("L2", "480 V AC"), ("L3", "480 V AC"), ("N", "")], one(("-E1", "box1", power(Generic, "46 W", ""))), to_n(), vec![("-W1", Amps(0.2))]);
    // Control circuits of their own: 24 / 24 = 1; 120 / 120 = 1.
    let control = |u: &'static str| vec![("L1", u), ("N", "0 V")];
    let small = |p| ("-E1", "box1", power(Generic, p, ""));
    add("control circuit of 24 V AC", control("24 V AC"), one(small("24 W")), to_n(), vec![("-W1", Amps(1.0))]);
    add("control circuit of 120 V on a supply of 480 V", [control("120 V AC"), vec![("supply", "480")]].concat(), one(small("120 W")), to_n(), vec![("-W1", Amps(1.0))]);
    // -X1:1 is drawn twice, fed from -F1 and from -F2: what hangs at the other drawing is not followed.
    add(
        "terminal fed from two sides on two drawings",
        vec![],
        vec![("+24V", "pot_24", None), ("-F1", "cb1", breaker("16 A")), ("-F2", "cb1", breaker("16 A")), ("-X1/1", "term", None), ("-X1/1#2", "term", None), ("-E1", "box1", load(Generic, "15 A", "24 V DC"))],
        vec!["+24V -F1:1", "+24V -F2:1", "-F1:2 -X1/1 -W1.1", "-F2:2 -X1/1#2", "-X1/1#2 -E1:1"],
        vec![("-W1", NotVerified("-X1 may be fed over it"))],
    );
    // Core 1: 230 / 230 = 1. Core 2: 72 / 24 = 3, not 72 / 400 = 0.18.
    add(
        "two voltages in one cable",
        vec![],
        vec![("L1", "pot_l1", None), ("N", "pot_n", None), ("+24V", "pot_24", None), ("0V", "pot_0v", None), ("-F1", "cb1", breaker("6 A")), ("-F2", "cb1", breaker("6 A")), lamp("-E1"), ("-Y1", "valve", power(Valve, "72 W", ""))],
        vec!["L1 -F1:1", "+24V -F2:1", "-F1:2 -E1:X1 -W1.1", "-F2:2 -Y1:A1 -W1.2", "-E1:X2 N", "-Y1:A2 0V"],
        vec![("-W1", Amps(3.0))],
    );
    // Reversing: each point of the motor is on L1 or L3. A power set for it: 1500 / 0.85 / 0.8 = 2206 VA; 2206 / (1.732 x 400) = 3.184.
    let motor = || ("-M1", "motor3", Some((Motor3, "", "230/400 V AC", "")));
    add(
        "motor with a reversing contactor",
        vec![("-M1", "1500")],
        vec![("L1", "pot_l1", None), ("L2", "pot_l2", None), ("L3", "pot_l3", None), ("-Q1", "main3", None), ("-Q2", "main3", None), motor()],
        vec!["L1 -Q1:1", "L2 -Q1:3", "L3 -Q1:5", "L1 -Q2:1", "L2 -Q2:3", "L3 -Q2:5", "-Q1:2 -M1:U1 -W1.1", "-Q1:4 -M1:V1 -W1.2", "-Q1:6 -M1:W1 -W1.3", "-Q2:6 -Q1:2", "-Q2:4 -Q1:4", "-Q2:2 -Q1:6"],
        vec![("-W1", Amps(3.184))],
    );
    let direct = || vec![("L1", "pot_l1", None), ("L2", "pot_l2", None), ("L3", "pot_l3", None), ("-F1", "cb3", Some((Breaker3, "16 A", "", ""))), motor()];
    let three = || vec!["L1 -F1:1", "L2 -F1:3", "L3 -F1:5", "-F1:2 -M1:U1 -W1.1", "-F1:4 -M1:V1 -W1.2", "-F1:6 -M1:W1 -W1.3"];
    add("230/400 V motor with a power set for it", vec![("-M1", "1500")], direct(), three(), vec![("-W1", Amps(3.184))]);
    // The power of a part gives no nameplate current.
    add("230/400 V motor with nothing but its voltage", vec![], direct(), three(), vec![("-W1", NotVerified("rated current of the load -M1 missing"))]);
    // The secondary is the source: 46 / 230 = 0.2.
    add(
        "control transformer without potentials at its secondary",
        vec![],
        vec![("-T1", "trafo", Some((Transformer, "", "400 V AC / 230 V AC", ""))), ("-F1", "cb1", breaker("2 A")), ("-Y1", "valve", power(Valve, "46 W", ""))],
        vec!["-T1:2.1 -F1:1", "-F1:2 -Y1:A1 -W1.1", "-Y1:A2 -T1:2.2"],
        vec![("-W1", Amps(0.2))],
    );
    // Its field states the output only: at the input no more than its rated current, and no contradiction of 24 and 230 V.
    add(
        "power supply that states its output",
        vec![],
        [one(("-T1", "psu", Some((PowerSupply, "10 A", "24 V DC", "Input: 100 - 240 V AC")))), vec![("+24V", "pot_24", None), ("0V", "pot_0v", None)]].concat(),
        vec!["L1 -F1:1", "-F1:2 -T1:L -W1.1", "-T1:N N", "-T1:L+ +24V", "-T1:M 0V"],
        vec![("-W1", Amps(10.0))],
    );
    // 1150 / 230 = 5 at the end of the neutral conductor too.
    add("phase and neutral in two cables", vec![], one(heater("1150 W", "")), vec!["L1 -F1:1", "-F1:2 -E1:1 -W1.1", "-E1:2 N -W2.1"], vec![("-W1", Amps(5.0))]);
    add(
        "PEN in a cable of its own",
        vec![],
        vec![("PEN", "pot_pe", None), ("-X1/1", "term", None), ("-X2/1", "term", None), ("-E1", "box1", Some((Generic, "10 A", "230 V AC", "")))],
        vec!["PEN -X1/1", "-X1/1:~ -X2/1 -W1.1", "-X2/1:~ -E1:2"],
        // The 10 A of the box come back over it.
        vec![("-W1", Amps(10.0))],
    );
    add(
        "device drawn as a connection point, without a potential",
        vec![],
        vec![("-X1/1", "term", None), ("-A1/3", "devconn", Some((Generic, "15 A", "230 V AC", "")))],
        vec!["-X1/1 -A1/3:1 -W1.1"],
        vec![("-W1", Amps(15.0))],
    );
    all
}

#[test]
fn every_circuit_of_the_table_gives_what_it_says() {
    let mut wrong = Vec::new();
    for c in table() {
        wrong.extend(wrong_in(&c, &drops(&drawn(&c))));
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Sized with NFPA 79: 75 °C insulation, terminals for 60 °C, 30 °C ambient, so that the values are those of the tables.
fn us(prj: &mut Project) {
    prj.electrical.standards = vec!["nfpa79".into()];
    prj.electrical.conditions.ambient = 30.0;
    (prj.electrical.conditions.nfpa.insulation, prj.electrical.conditions.nfpa.terminals) = (Some(75), Some(60));
}

/// The circuits of a US project; what each cable has to carry stands in `needs`.
fn us_table() -> Vec<(Circuit, Vec<f32>)> {
    let phases = || vec![("L1", "pot_l1", None), ("L2", "pot_l2", None), ("L3", "pot_l3", None), ("-F1", "cb3", Some((Breaker3, "60 A", "", "")))];
    let infeed = ["L1 -F1:1", "L2 -F1:3", "L3 -F1:5"];
    let volts = || vec![("supply", "480"), ("L1", "480 V"), ("L2", "480 V"), ("L3", "480 V")];
    let motor = |power| Some((Motor3, power, "460 V", "power"));
    let relay = || Some((Overload, "9 - 13 A", "", ""));
    vec![
        // Table 430.250: 14 A at 460 V, 1.25 × 14 = 17.5 A.
        (
            Circuit {
                name: "motor of 10 hp with contactor and overload relay",
                devices: [phases(), vec![("-Q1", "main3", None), ("-F2", "ol3", relay()), ("-M1", "motor3", motor("10 hp"))]].concat(),
                wires: [&infeed[..], &["-F1:2 -Q1:1 -W1.1", "-F1:4 -Q1:3 -W1.2", "-F1:6 -Q1:5 -W1.3", "-Q1:2 -F2:1", "-Q1:4 -F2:3", "-Q1:6 -F2:5", "-F2:2 -M1:U1 -W2.1", "-F2:4 -M1:V1 -W2.2", "-F2:6 -M1:W1 -W2.3"]].concat(),
                want: vec![("-W1", Amps(14.0)), ("-W2", Amps(14.0))],
                set: volts(),
            },
            vec![17.5, 17.5],
        ),
        // 14 + 7.6 = 21.6 A, 1.25 × 14 + 7.6 = 25.1 A.
        (
            Circuit {
                name: "motors of 10 and 5 hp on one cable",
                devices: [phases(), vec![("-X1/1", "term", None), ("-X1/2", "term", None), ("-X1/3", "term", None), ("-M1", "motor3", motor("10 hp")), ("-M2", "motor3", motor("5 hp"))]].concat(),
                wires: [&infeed[..], &["-F1:2 -X1/1 -W1.1", "-F1:4 -X1/2 -W1.2", "-F1:6 -X1/3 -W1.3", "-X1/1:~ -M1:U1", "-X1/2:~ -M1:V1", "-X1/3:~ -M1:W1", "-X1/1:~ -M2:U1", "-X1/2:~ -M2:V1", "-X1/3:~ -M2:W1"]].concat(),
                want: vec![("-W1", Amps(21.6))],
                set: volts(),
            },
            vec![25.1],
        ),
        // 1.25 × 10 A.
        (
            Circuit {
                name: "heater between two phases",
                devices: [phases(), vec![("-E1", "heater", load(Heater, "10 A", "480 V AC"))]].concat(),
                wires: [&infeed[..], &["-F1:2 -E1:1 -W1.1", "-F1:4 -E1:2 -W1.2"]].concat(),
                want: vec![("-W1", Amps(10.0))],
                set: volts(),
            },
            vec![12.5],
        ),
        (
            Circuit {
                name: "motor in kW",
                devices: [phases(), vec![("-M1", "motor3", motor("7.5 kW"))]].concat(),
                wires: [&infeed[..], &["-F1:2 -M1:U1 -W1.1", "-F1:4 -M1:V1 -W1.2", "-F1:6 -M1:W1 -W1.3"]].concat(),
                want: vec![("-W1", NotVerified("rated current of the load -M1 missing"))],
                set: volts(),
            },
            vec![],
        ),
        (
            Circuit {
                name: "motor behind a converter and terminals",
                devices: [phases(), vec![("-T1", "vfd", load(FrequencyConverter, "18 A", "480 V AC")), ("-X1/1", "term", None), ("-X1/2", "term", None), ("-X1/3", "term", None), ("-M1", "motor3", motor("10 hp"))]].concat(),
                wires: [&infeed[..], &["-F1:2 -T1:L1 -W1.1", "-F1:4 -T1:L2 -W1.2", "-F1:6 -T1:L3 -W1.3", "-T1:U -X1/1", "-T1:V -X1/2", "-T1:W -X1/3", "-X1/1:~ -M1:U1 -W2.1", "-X1/2:~ -M1:V1 -W2.2", "-X1/3:~ -M1:W1 -W2.3"]].concat(),
                want: vec![("-W1", NotVerified("conductors of drives are not checked yet")), ("-W2", NotVerified("conductors of drives are not checked yet"))],
                set: volts(),
            },
            vec![22.5, 17.5],
        ),
        (
            Circuit {
                name: "motor behind a soft starter",
                devices: [phases(), vec![("-T1", "softstarter", load(SoftStarter, "16 A", "480 V AC")), ("-M1", "motor3", motor("10 hp"))]].concat(),
                wires: [&infeed[..], &["-F1:2 -T1:1L1 -W1.1", "-F1:4 -T1:3L2 -W1.2", "-F1:6 -T1:5L3 -W1.3", "-T1:2T1 -M1:U1 -W2.1", "-T1:4T2 -M1:V1 -W2.2", "-T1:6T3 -M1:W1 -W2.3"]].concat(),
                want: vec![("-W1", NotVerified("conductors of drives are not checked yet")), ("-W2", NotVerified("conductors of drives are not checked yet"))],
                set: volts(),
            },
            vec![20.0, 17.5],
        ),
    ]
}

/// What is wrong with the cables of a circuit.
fn wrong_in(c: &Circuit, found: &[CableDrop]) -> Vec<String> {
    let mut wrong = Vec::new();
    for (cable, want) in &c.want {
        let d = found.iter().find(|d| d.cable == *cable).unwrap();
        let missing: Vec<String> = d.missing().iter().map(|t| t.text()).collect();
        let right = match want {
            Amps(i) => d.current.is_some_and(|x| (x - i).abs() < 0.006) && missing.is_empty() && d.verdict(4.0) == Some(Verdict::Pass),
            NotVerified(text) => d.verdict(4.0) == Some(Verdict::NotVerified) && missing.len() == 1 && missing[0].contains(text),
            Nothing(why) => d.idle == Some(*why) && d.verdict(4.0).is_none(),
        };
        if !right {
            wrong.push(format!("{} {cable}: {:?} A of {}, idle {:?}, {missing:?}", c.name, d.current, d.load, d.idle));
        }
    }
    wrong
}

#[test]
fn every_us_circuit_gives_what_it_says() {
    let mut wrong = Vec::new();
    for (c, needs) in us_table() {
        let mut prj = drawn(&c);
        us(&mut prj);
        prj.cables.iter_mut().for_each(|c| (c.cores, c.cross_section) = ("1 2 3 GNYE".into(), "8 AWG".into()));
        let found = drops(&prj);
        wrong.extend(wrong_in(&c, &found));
        for ((cable, _), need) in c.want.iter().zip(needs) {
            let d = found.iter().find(|d| d.cable == *cable).unwrap();
            if d.need.is_none_or(|x| (x - need).abs() > 0.006) {
                wrong.push(format!("{} {cable}: needs {:?} A, not {need}", c.name, d.need));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The standard changes what a cable has to carry, never which loads it has or that something is not known.
#[test]
fn the_circuits_of_the_table_have_the_same_loads_after_the_nfpa() {
    let mut wrong = Vec::new();
    for c in table().iter().filter(|c| !c.name.starts_with("soft starter")) {
        let mut prj = drawn(c);
        let iec = drops(&prj);
        us(&mut prj);
        for (a, b) in iec.iter().zip(drops(&prj)) {
            let motor = b.loads.iter().any(|l| l.0.starts_with("-M"));
            let texts = |d: &CableDrop| d.missing().iter().map(|t| t.text()).collect::<Vec<_>>();
            let (said, more) = (texts(a), texts(&b));
            if a.loads != b.loads || a.current != b.current || a.idle != b.idle || !said.iter().all(|t| more.contains(t)) || (motor && more.is_empty()) {
                wrong.push(format!("{} {}: {:?} {:?} {said:?}, after the NFPA {:?} {:?} {more:?}", c.name, a.cable, a.loads, a.idle, b.loads, b.idle));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The circuits of the table, the demo and the examples.
fn projects() -> Vec<(String, Project)> {
    let mut all: Vec<(String, Project)> = table().iter().map(|c| (c.name.to_string(), drawn(c))).collect();
    all.push(("demo".into(), openecraft_core::sample::demo_project()));
    all.extend(openecraft_core::sample::EXAMPLES.iter().map(|e| (e.key.to_string(), (e.build)())));
    all
}

/// The project with every symbol drawn with a copy of it in the project: nothing says more of one than what it is a copy of.
pub(crate) fn drawn_with_copies(prj: &Project) -> Project {
    let mut out = prj.clone();
    let keys: std::collections::BTreeSet<String> = prj.pages.iter().flat_map(|p| &p.symbols).map(|s| s.sym.clone()).filter(|k| !k.starts_with(openecraft_core::symlib::PREFIX)).collect();
    for key in keys {
        let Some(def) = prj.symbol(&key) else { continue };
        let copy = openecraft_core::symlib::from_def(&def, &out.symbols);
        for page in 0..out.pages.len() {
            for i in 0..out.pages[page].symbols.len() {
                if out.pages[page].symbols[i].sym == key {
                    out.pages[page].symbols[i].sym.clone_from(&copy.key);
                }
            }
        }
        out.symbols.push(copy);
    }
    out
}

#[test]
fn cables_are_calculated_alike_with_copied_symbols() {
    let mut other = Vec::new();
    for (name, prj) in projects() {
        let copied = drops(&drawn_with_copies(&prj));
        for (a, b) in drops(&prj).iter().zip(&copied).filter(|(a, b)| a != b) {
            other.push(format!("{name} {}: {:?} A, idle {:?}, {:?}; copied {:?} A, idle {:?}, {:?}", a.cable, a.current, a.idle, a.missing(), b.current, b.idle, b.missing()));
        }
    }
    assert!(other.is_empty(), "{other:#?}");
}

#[test]
fn no_connected_cable_is_left_without_a_word() {
    let mut silent = Vec::new();
    for (name, prj) in &projects() {
        let conns = openecraft_core::analysis::Analysis::build(prj).connections;
        for d in cable_drops(prj, &conns).iter().filter(|d| conns.iter().any(|c| c.cable == d.cable)) {
            // One of the three: a current, a message or why nothing flows, and that never beside one of the others.
            let said = d.current.is_some() || !d.missing().is_empty();
            if said == d.idle.is_some() {
                silent.push(format!("{name} {}: {:?} A, idle {:?}, {:?}", d.cable, d.current, d.idle, d.missing().iter().map(|t| t.text()).collect::<Vec<_>>()));
            }
        }
    }
    assert!(silent.is_empty(), "{silent:#?}");
}

/// The kinds whose figure does not flow over a conductor that only touches them, with the reason.
const ELSEWHERE: [(&[FnKind], &str); 8] = [
    (&[PlcInput, PlcAnalogInput, PlcOutput, PlcAnalogOutput], "its consumption flows over the supply of the card"),
    (&[SurgeProtection], "its rating is that of an overvoltage"),
    (&[Thermistor, CurrentTransformer, Meter], "the device that measures feeds it, or it measures"),
    (&[Terminal, PlugPin], "its rating is what it can carry"),
    (&[MainContact, MainContacts3, MainContacts4, Overload, Disconnector3, Disconnector4, ResidualCurrent], "its rating is what its contacts can carry"),
    (&[Breaker1, Breaker2, Breaker3, Breaker4, MotorProtection, Fuse, Fuse3], "its rating is what it lets through"),
    (&[No, Nc, Changeover, NoOnDelay, NcOnDelay, NoOffDelay, NcOffDelay, PushbuttonNo, PushbuttonNc, SwitchNo, SwitchNc, Sensor, SensorNc], "a contact: its rating is what it can carry"),
    (&[PowerSupply, Transformer, FrequencyConverter, SoftStarter, Battery, PvGenerator], "a source at its output"),
];

/// The devices with a figure of their own on the nets of the connected cores, found without the walk.
fn figures_at(prj: &Project, nl: &Netlist, conns: &[Connection], cable: &str) -> Vec<String> {
    let mut out = Vec::new();
    for c in conns.iter().filter(|c| c.cable == cable && (c.net.contains("PEN") || !openecraft_core::potentials::is_protective(prj, &c.net))) {
        for end in [c.a, c.b] {
            let net = &nl.nets[nl.pin_net[&(prj.pages[end.page].symbols[end.sym].id, end.pin)]];
            // What hangs on the net of a potential is fed there, not over the cable.
            for p in net.pins.iter().filter(|_| !net.named) {
                let s = &prj.pages[p.page].symbols[p.sym];
                let kind = openecraft_core::functions::kind_of(prj, s).unwrap_or(Generic);
                // The numbered points of a card are its signals.
                let signal = s.sym.starts_with("plcbox") && s.pins[p.pin].trim().parse::<u32>().is_ok();
                let drawn = prj.symbol(&s.sym).is_some_and(|d| !matches!(s.func(&d), Func::Potential | Func::Interruption | Func::Junction | Func::Terminal | Func::Plug(_)));
                let states = openecraft_core::sizing::device_parts(prj, &s.tag).iter().any(|x| !x.current.trim().is_empty() || !x.power.trim().is_empty() || x.tech_value("Current consumption").is_some());
                if drawn && states && !signal && !ELSEWHERE.iter().any(|(kinds, _)| kinds.contains(&kind)) {
                    out.push(format!("{}:{} ({kind:?})", s.tag, s.pins[p.pin]));
                }
            }
        }
    }
    out
}

#[test]
fn no_reason_for_none_hides_a_device_with_a_figure() {
    let mut hidden = Vec::new();
    for (name, prj) in projects() {
        let nl = Netlist::build(&prj, true);
        let conns = openecraft_core::analysis::Analysis::build(&prj).connections;
        for d in cable_drops(&prj, &conns).iter().filter(|d| d.idle.is_some()) {
            let at = figures_at(&prj, &nl, &conns, &d.cable);
            if !at.is_empty() {
                hidden.push(format!("{name} {}: {:?} beside {at:?}", d.cable, d.idle));
            }
        }
    }
    assert!(hidden.is_empty(), "{hidden:#?}");
}

#[test]
fn a_terminal_drawn_on_two_pages_does_not_turn_the_feed_side() {
    // -X1:1 at +24V on page 1 and again on page 2, there -W1 to -X2:1 with a load of 15 A and +24V behind it.
    let c = Circuit {
        name: "terminal on two pages",
        devices: vec![("+24V", "pot_24", None), ("-X1/1", "term", None), ("-X2/1", "term", None), ("+24V#2", "pot_24", None), ("-E1", "box1", load(Generic, "15 A", "24 V DC"))],
        wires: vec!["+24V -X1/1", "-X1/1 -X2/1 -W1.1", "+24V#2 -X2/1:~", "-X2/1:~ -E1:1"],
        want: vec![("-W1", Amps(15.0))],
        set: Vec::new(),
    };
    let mut prj = drawn(&c);
    // The first potential with its terminal goes to a page of its own.
    let mut page = prj.pages[0].clone();
    page.id = prj.new_id();
    page.name = "2".into();
    let up = prj.pages[0].symbols[1].clone();
    page.symbols.retain(|s| s.id == prj.pages[0].symbols[0].id || s.id == up.id);
    page.wires.truncate(1);
    prj.pages[0].symbols.remove(0);
    prj.pages[0].wires.remove(0);
    for i in 0..page.symbols.len() {
        page.symbols[i].id = prj.new_id();
    }
    page.wires[0].id = prj.new_id();
    prj.pages.push(page);
    let d = drops(&prj).remove(0);
    assert!(d.idle.is_none() && (d.current == Some(15.0) || !d.missing().is_empty()), "{d:?}");
}

#[test]
fn the_voltage_drop_of_a_device_with_an_input_of_24_v_is_a_part_of_230_v() {
    let c = table().into_iter().find(|c| c.name == "device of 230 V and 9 A with an input of 24 V").unwrap();
    let prj = drawn(&c);
    let d = drops(&prj).remove(0);
    // There and back over 5 m of 10 mm², as a part of 230 V, not of 24 V.
    let volts = 2.0 * 9.0 * 5.0 * prj.electrical.conditions.rho_hot() / 10.0;
    let (drop, percent) = d.drop.unwrap();
    assert!(d.voltage == Some(230.0) && (drop - volts).abs() < 0.001 && (percent - volts / 230.0 * 100.0).abs() < 0.001, "{d:?}");
}

#[test]
fn no_setting_of_the_supply_gives_too_little_current_without_a_word() {
    // 1000 W, no resistor, on every combination of the supply, what the phases and the neutral state, and the load.
    let (mut wrong, mut demanded) = (Vec::new(), 0);
    for supply in [400.0f32, 230.0, 208.0, 240.0, 480.0] {
        for phases in [2, 3] {
            // Two phases of 240 V have the neutral between them, all else is a part of three phases.
            let to_neutral = if supply == 240.0 && phases == 2 { 120.0 } else { supply / 3f32.sqrt() };
            for at_phase in [None, Some(supply), Some(to_neutral), Some(24.0), Some(120.0), Some(208.0), Some(240.0)] {
                for at_neutral in [None, Some(0.0), Some(230.0), Some(to_neutral)] {
                    let near = |a: f32, b: f32| (a / b).max(b / a) <= 1.1;
                    // What is really there, to the neutral and between the phases.
                    let real = match at_phase {
                        Some(u) if near(u, supply) || near(u, to_neutral) => match u {
                            // 240 V on the preset 400 V: two phases with the neutral between them, if N does not tell.
                            240.0 if supply == 400.0 && phases == 2 && !at_neutral.is_some_and(|n| near(n, 240.0)) => (120.0, 240.0),
                            _ => (to_neutral, supply),
                        },
                        // Two phases of half the line voltage have the neutral between them, 120 V on 230 V too.
                        Some(u) if phases == 2 && near(u, supply / 2.0) && supply != 400.0 => (u, supply),
                        // A network of 208 V or 240 V the supply was not set to.
                        Some(208.0) => (120.0, 208.0),
                        Some(240.0) => (if phases == 2 { 120.0 } else { 240.0 / 3f32.sqrt() }, 240.0),
                        // A control circuit.
                        Some(u) => (u, u),
                        None => (to_neutral, supply),
                    };
                    for (between, is) in [(false, real.0), (true, real.1)] {
                        for own in ["none", "one", "range"] {
                            let text = |u: Option<f32>| u.map_or(String::new(), |u| format!("{u:.1} V"));
                            let mut k = Kit::new();
                            k.prj.electrical.supply.voltage = supply;
                            for d in &mut k.prj.potentials {
                                match d.kind {
                                    PotentialKind::L => d.voltage = text(at_phase),
                                    PotentialKind::N => d.voltage = text(at_neutral),
                                    _ => {}
                                }
                            }
                            let l: Vec<u64> = (0..phases).map(|i| k.sym(["pot_l1", "pot_l2", "pot_l3"][i], 40.0 + 40.0 * i as f32, 20.0, "", ["L1", "L2", "L3"][i])).collect();
                            let n = k.sym("pot_n", 200.0, 20.0, "", "N");
                            let f = k.sym("cb1", 40.0, 60.0, "-F1", "");
                            let e = k.sym("box1", 40.0, 140.0, "-E1", "");
                            k.part("-F1", Breaker1, "1 2", |p| p.current = "63 A".into());
                            k.part("-E1", Generic, "", |p| (p.power, p.voltage) = ("1000 W".into(), match own {
                                "one" => format!("{is:.1} V"),
                                "range" => format!("{:.1} - {:.1} V", 0.8 * is, 1.2 * is),
                                _ => String::new(),
                            }));
                            k.wire((l[0], ""), (f, "1"));
                            k.core((f, "2"), (e, "1"), "-W1", "1");
                            k.wire((e, "2"), (if between { l[1] } else { n }, ""));
                            k.cable("-W1", "1 2", "10 mm²", 5.0);
                            let d = drops(&k.prj).remove(0);
                            let right = 1000.0 / is;
                            let missing: Vec<String> = d.missing().iter().map(|t| t.text()).collect();
                            // Within the 10 % voltages may differ by; more current is on the safe side.
                            let safe = d.current.map_or(!missing.is_empty(), |i| i >= right / 1.1 - 0.01);
                            // Setting and drawing agree and leave one reading only, also with N empty or left at 230 V.
                            let (line, pn) = (at_phase == Some(supply), at_phase == Some(to_neutral));
                            let sure = phases == 3 || at_neutral == Some(to_neutral) || (line && (between || ![208.0, 230.0].contains(&supply))) || (pn && (supply != 400.0 || at_neutral == Some(230.0)));
                            let agree = (line || pn) && sure && (between || at_neutral != Some(230.0) || supply != 480.0);
                            demanded += usize::from(agree);
                            let exact = d.current.is_some_and(|i| (i / right - 1.0).abs() < 0.01) && missing.is_empty();
                            if !safe || (agree && !exact) {
                                wrong.push(format!("supply {supply}, {phases} phases of {at_phase:?}, N {at_neutral:?}, between phases {between}, own {own}: {:?} A, right {right:.2}, {missing:?}", d.current));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(wrong.is_empty() && demanded > 300, "{demanded} exact, {} wrong {wrong:#?}", wrong.len());
}
