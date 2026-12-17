//! Generated 3D models of devices by what they are: pumps, motors, vessels, heat pumps,
//! compressors, valves and pipe fittings, air treatment, wall-mounted electronics,
//! 19-inch devices and batteries, PV modules, boxes, NH fuse switch disconnectors and
//! fuse bases, earthing busbars and earth electrode lugs, socket outlets, switches and
//! the other outlets of a room, lights, electric heating elements, heating circuit
//! manifolds and single-room control boxes, painted in their colours, with x to the right, y up and z towards the front; each
//! model fills the part's box. Floor-standing ones are drawn standing on the floor
//! (x width, y depth from the front, z height) and turned upright at the end.

use crate::{Mesh3d, Model2d, Part, Prim2d};

pub(super) const BODY: [u8; 3] = [214, 217, 222];
pub(super) const DARK: [u8; 3] = [64, 68, 76];
pub(super) const BLACK: [u8; 3] = [38, 40, 44];
pub(super) const DISPLAY: [u8; 3] = [30, 46, 66];
pub(super) const STEEL: [u8; 3] = [172, 178, 186];
pub(super) const WHITE: [u8; 3] = [234, 236, 238];
const MOTOR: [u8; 3] = [66, 106, 158];
const PUMP: [u8; 3] = [40, 88, 168];
const RED: [u8; 3] = [192, 50, 42];
const BRASS: [u8; 3] = [188, 150, 74];
const LED: [u8; 3] = [72, 196, 92];
const BOWL: [u8; 3] = [184, 210, 228];
const CELL: [u8; 3] = [28, 42, 94];
const VICTRON: [u8; 3] = [26, 94, 172];
/// Ceramic body of an NH fuse link.
const CERAMIC: [u8; 3] = [228, 222, 206];
const COPPER: [u8; 3] = [196, 120, 78];
const GREEN_YELLOW: [u8; 3] = [150, 196, 60];
const STAINLESS: [u8; 3] = [196, 200, 204];
/// Cap of a return valve.
const BLUE_CAP: [u8; 3] = [52, 96, 190];
/// Segments of round bodies.
const ROUND: usize = 16;

/// The end of the shaft of a motor or of a machine without its own motor and the
/// direction it points in, in the coordinates of the part's model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaft {
    pub at: [f32; 3],
    pub dir: [f32; 3],
}

/// A nozzle (pipe stub, port) of the model of a fluid device: the connection point of
/// the part named `pin` (in the order of its functions), its end and the direction a
/// pipe leaves it in, in the coordinates of the part's model.
#[derive(Clone, Debug, PartialEq)]
pub struct Nozzle {
    pub pin: String,
    pub at: [f32; 3],
    pub dir: [f32; 3],
}

/// What a part is modelled as.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// `bare`: without its own motor, the shaft end out of its bearing bracket.
    Pump { bare: bool },
    WallPump,
    Motor,
    Vessel([u8; 3]),
    HeatPump,
    /// `motor`: with its own motor on the receiver.
    Compressor { motor: bool },
    /// A floor-standing unit in a cabinet housing (refrigeration dryer).
    Unit,
    Valve { actuator: bool },
    Inline { dial: bool },
    Coupling,
    /// A pipe through the wall: wall plate and pipe stub.
    Entry,
    Manifold(usize),
    AirUnit { gauge: bool, long: bool },
    WallBox { color: [u8; 3], display: bool },
    Rack(RackKind),
    Pv,
    Housing,
    FuseSwitch,
    /// NH fuse bases side by side, each with its fuse link.
    FuseBase(usize),
    /// PEN terminal block: V-clamps on a bar between two insulating supports.
    PenBlock,
    /// Main earthing busbar on its insulating feet.
    EarthBar,
    /// Connection lug of a foundation earth electrode: out of the wall and upwards.
    EarthLug,
    /// A flush-mounted outlet or switch of a room: its frame and what is in it.
    Outlet(Outlet),
    /// Heating circuit manifold: flow bar with flow meters over the return bar with
    /// valves, the circuits downwards (this many).
    HeatingManifold(usize),
    /// Single-room control box of an underfloor heating: flush box with cover, and a
    /// thermostat knob.
    ControlBox { knob: bool },
    /// A light on a wall or ceiling (z out of it): round or rectangular, recessed (a
    /// flange round its diffuser) or surface-mounted, an emergency light with its sign.
    Light { round: bool, recessed: bool, emergency: bool },
    /// An electric heating element of a room.
    Heater(Heater),
    /// Surface-mounted CEE socket outlet: its box, the red socket under its hinged lid,
    /// the cable gland at the bottom.
    Cee,
    /// The round lid of a flush-mounted box in the wall (junction box).
    FlushLid,
    /// Smoke alarm on the ceiling: its base, the ring of smoke inlets, the dome with the
    /// test button and its light.
    Smoke,
    /// Splicing connector of a junction box: its clear housing with a lever (or a
    /// push-in opening) per conductor.
    Splice { conductors: usize, lever: bool },
    /// Enclosure heater on the mounting rail: its dark housing, the finned aluminium
    /// heat sink in front and, with a `fan`, the fan behind its grille below it.
    CabinetHeater { fan: bool },
    /// Thermostat of an enclosure on the mounting rail: the light grey modular housing
    /// with its setting dial, red for heating (opening contact), blue for cooling.
    RailThermostat { cooling: bool },
    /// Socket outlet on the mounting rail: the modular housing with the round socket in
    /// its front.
    RailSocket,
    /// A 22 mm command or signal device in the door: its front out of the door (part
    /// data `Outside`) and the holder with the contact or lamp block behind the door.
    Door22(Door22),
    /// A switchboard meter in the door: its front frame out of the door, the dial with
    /// the scale and the pointer (analog) or the LED display (digital), the housing with
    /// its terminals behind the door.
    Meter { digital: bool, volts: bool },
}

/// What is in the front of a 22 mm door device.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Door22 {
    /// Indicator lamp: the lens in its colour.
    Lamp([u8; 3]),
    /// Pushbutton: the button in its colour.
    Button([u8; 3]),
    /// Emergency stop: the red mushroom on its collar.
    Mushroom,
    /// Selector switch: the black knob with its lever.
    Selector,
    /// Key switch: the lock with the key in it.
    Key,
    /// Buzzer: the black dome with its sound holes.
    Buzzer,
}

/// The colour a part names in its description (red, green, …), `fallback` without.
fn named_color(p: &Part, fallback: [u8; 3]) -> [u8; 3] {
    let d = p.description.to_lowercase();
    [("red", [204, 38, 34]), ("green", [36, 160, 70]), ("yellow", [242, 196, 28]), ("amber", [240, 150, 30]), ("orange", [240, 130, 30]), ("blue", [36, 96, 204]), ("white", [236, 236, 232]), ("black", BLACK)]
        .into_iter()
        .find(|(name, _)| d.contains(name))
        .map_or(fallback, |(_, c)| c)
}

/// The shape of an electric heating element.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Heater {
    /// Panel heater: a flat body with the air grille at the top and its thermostat.
    Panel,
    /// Towel radiator: two upright tubes and the bars between them.
    Towel,
    /// Infrared heating panel: a thin panel in a frame.
    Infrared,
    /// Sauna heater: the steel housing on its wall bracket, the stones on top, the
    /// control panel at the front.
    Sauna,
}

/// Opal diffuser of a light.
const OPAL: [u8; 3] = [248, 246, 236];

/// What is in the frame of a room outlet.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Outlet {
    /// Socket outlets side by side, with hinged lids, with USB ports.
    Socket { gangs: usize, lid: bool, usb: bool },
    /// Data outlet with its ports.
    Data(usize),
    /// Antenna outlet with its coaxial sockets.
    Antenna(usize),
    /// Rockers of a switch or push button.
    Rockers(usize),
    Dimmer,
    /// Glass push button with its sensor areas.
    Glass,
    /// Room thermostat with its display.
    Thermostat,
    /// Cover plate of a device connection box, the cable out at its bottom.
    Cover,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum RackKind {
    Battery,
    Ports,
    Sockets,
    Vents,
}

fn kind_of(p: &Part) -> Option<Kind> {
    let floor = p.floor_standing();
    let has = |text: &str| p.description.to_lowercase().contains(text);
    let rack = (p.width - crate::mechanics::RACK_WIDTH).abs() < 1.0;
    let bare = has("without motor") || has("bare shaft");
    Some(match p.subgroup.as_str() {
        "Pump" | "Compressor" if !floor => Kind::WallPump,
        "Pump" => Kind::Pump { bare },
        "Compressor" => Kind::Compressor { motor: !bare },
        "Three-phase motor" | "Motor" if floor => Kind::Motor,
        "Vessel" | "Air receiver" | "Buffer tank" if floor => Kind::Vessel(if p.subgroup == "Air receiver" {
            [150, 156, 164]
        } else if has("pressure") || has("expansion") {
            [56, 98, 176]
        } else if has("buffer") || has("insulat") {
            [198, 202, 208]
        } else {
            WHITE
        }),
        "Heat pump" if floor => Kind::HeatPump,
        "Air dryer" if floor => Kind::Unit,
        "Air dryer" => Kind::AirUnit { gauge: false, long: true },
        "Service unit" | "Filter regulator" | "Pressure regulator" => Kind::AirUnit { gauge: true, long: false },
        "Lubricator" | "Filter" | "Intake filter" => Kind::AirUnit { gauge: false, long: false },
        "Shut-off valve" | "Ball valve" | "Motor valve" => Kind::Valve { actuator: has("motor") || has("actuat") },
        "Check valve" => Kind::Inline { dial: false },
        "Flow meter" | "Water meter" => Kind::Inline { dial: true },
        "Quick coupling" => Kind::Coupling,
        "Pipe connection" if p.functions.len() > 2 => Kind::Manifold(p.functions.len() - 1),
        "Pipe connection" => Kind::Entry,
        "PV module" => Kind::Pv,
        "Junction box" if has("flush") => Kind::FlushLid,
        "House connection box" | "Junction box" | "Generator junction box" => Kind::Housing,
        "Fuse switch disconnector" => Kind::FuseSwitch,
        "Fuse base" => Kind::FuseBase(p.functions.iter().map(|f| f.pin_list().len() / 2).sum::<usize>().max(1)),
        "PEN terminal block" => Kind::PenBlock,
        "Main earthing busbar" => Kind::EarthBar,
        "Earth electrode" => Kind::EarthLug,
        "Battery" if rack => Kind::Rack(RackKind::Battery),
        "19-inch device" if has("switch") || has("patch") => Kind::Rack(RackKind::Ports),
        "19-inch device" if has("socket") || has("power distribution") => Kind::Rack(RackKind::Sockets),
        "19-inch device" => Kind::Rack(RackKind::Vents),
        _ if p.manufacturer.starts_with("Victron") && !floor => Kind::WallBox { color: VICTRON, display: matches!(p.subgroup.as_str(), "Inverter / charger" | "Inverter" | "System monitoring" | "Battery monitor") },
        "Inverter / charger" | "Inverter" | "Solar charger" | "Charger" => Kind::WallBox { color: BODY, display: true },
        "Socket outlet" if has("cee") => Kind::Cee,
        "Device connection box" => Kind::Outlet(Outlet::Cover),
        "Smoke alarm" => Kind::Smoke,
        "Splicing connector" => Kind::Splice {
            conductors: p.tech_value("Conductors").and_then(|v| v.trim().parse().ok()).unwrap_or(2usize).clamp(1, 8),
            lever: has("lever"),
        },
        "Socket outlet" if p.wall_mountable() => Kind::Outlet(Outlet::Socket { gangs: ((p.width / 75.0).round() as usize).max(1), lid: has("lid"), usb: has("usb") }),
        "Socket outlet" => Kind::RailSocket,
        "Enclosure heater" => Kind::CabinetHeater { fan: has("fan") },
        "Temperature switch" => Kind::RailThermostat { cooling: !p.functions.iter().any(|f| f.kind == crate::FnKind::SensorNc) },
        "Indicator lamp" if p.height <= 60.0 => Kind::Door22(Door22::Lamp(named_color(p, WHITE))),
        "Pushbutton" => Kind::Door22(Door22::Button(named_color(p, BLACK))),
        "Emergency stop" => Kind::Door22(Door22::Mushroom),
        "Selector switch" => Kind::Door22(Door22::Selector),
        "Key switch" => Kind::Door22(Door22::Key),
        "Horn" | "Buzzer" => Kind::Door22(Door22::Buzzer),
        "Ammeter" | "Voltmeter" => Kind::Meter { digital: has("digital"), volts: p.subgroup == "Voltmeter" },
        "Data outlet" => Kind::Outlet(Outlet::Data(p.functions.iter().flat_map(|f| f.pin_list()).count().clamp(1, 4))),
        "Antenna outlet" => Kind::Outlet(Outlet::Antenna(p.functions.iter().flat_map(|f| f.pin_list()).count().clamp(1, 4))),
        "Switch" | "Push button" | "Blind switch" if p.wall_mountable() => {
            let rockers = p.tech_value("Rockers").and_then(|v| v.trim().parse().ok()).unwrap_or(if p.subgroup == "Blind switch" { 2 } else { 1 });
            Kind::Outlet(Outlet::Rockers(rockers))
        }
        "Dimmer" if p.wall_mountable() => Kind::Outlet(Outlet::Dimmer),
        "Glass push button" => Kind::Outlet(Outlet::Glass),
        "Room thermostat" => Kind::Outlet(Outlet::Thermostat),
        "Heating circuit manifold" => Kind::HeatingManifold(p.functions.iter().flat_map(|f| f.pin_list()).count().saturating_sub(2) / 2),
        "Control box" => Kind::ControlBox { knob: has("thermostat") },
        "Luminaire" | "Emergency light" | "Downlight" | "Ceiling light" | "Wall light" | "Panel light" | "Batten luminaire" => Kind::Light {
            round: has("round") || has("circular") || p.subgroup == "Downlight",
            recessed: has("recessed") || p.subgroup == "Downlight",
            emergency: p.subgroup == "Emergency light" || has("emergency"),
        },
        "Room heater" => Kind::Heater(Heater::Panel),
        "Towel radiator" => Kind::Heater(Heater::Towel),
        "Infrared heating panel" => Kind::Heater(Heater::Infrared),
        "Sauna heater" => Kind::Heater(Heater::Sauna),
        _ => return None,
    })
}

/// The 3D model and front view of a part that is one of the kinds above, or of a
/// device of the bundled catalogs drawn after its photos ([`brands`]).
pub(super) fn model(p: &Part) -> Option<(Model2d, Mesh3d)> {
    build(p).map(|(m2, m3, ..)| (m2, m3))
}

/// The shaft of the generated model of a motor or of a pump or compressor without its
/// own motor.
pub fn shaft(p: &Part) -> Option<Shaft> {
    build(p)?.2
}

/// The nozzles of the generated model of a pump, vessel, valve or pipe fitting, one
/// per connection point of the part as far as the model has them.
pub fn nozzles(p: &Part) -> Vec<Nozzle> {
    build(p).map(|b| b.3).unwrap_or_default()
}

#[allow(clippy::too_many_lines)]
fn build(p: &Part) -> Option<(Model2d, Mesh3d, Option<Shaft>, Vec<Nozzle>)> {
    let (w, h, d) = (p.width, p.height, p.depth);
    if let Some(brand) = brands::brand_of(p) {
        let mut f = brands::Frac::new(w, h, d, p.connection_points_or_default().0);
        brands::draw(&mut f, brand);
        fit(&mut f.m, [w, h, d], &mut []);
        let mut prims = vec![Prim2d::Rect { min: [0.0, 0.0], max: [w, h], fill: false }];
        prims.append(&mut f.prims);
        return Some((Model2d { width: w, height: h, prims, colors: Vec::new() }, f.m, None, Vec::new()));
    }
    let kind = kind_of(p)?;
    let mut m = Mesh3d::default();
    // Front view: the outline, from above for floor-standing parts.
    let floor = matches!(kind, Kind::Pump { .. } | Kind::Motor | Kind::Vessel(_) | Kind::HeatPump | Kind::Compressor { .. } | Kind::Unit);
    let mut prims = Vec::new();
    let circle = |prims: &mut Vec<Prim2d>, c: [f32; 2], r: f32| prims.push(Prim2d::Circle { c, r, fill: false });
    // The shaft end and a point one millimetre further out.
    let mut shaft: Option<[[f32; 3]; 2]> = None;
    // The ends of the nozzles and the directions out of them, in the order of the pins.
    let mut ports: Vec<([f32; 3], [f32; 3])> = Vec::new();
    let pins = p.functions.iter().flat_map(|f| f.pin_list()).count();
    match kind {
        Kind::Pump { .. } if h >= w.max(d) => {
            // Vertical multistage pump: base, pump body with the pipe stubs, motor on top.
            let (cx, cy) = (w / 2.0, d / 2.0);
            let r = 0.36 * w.min(d);
            m.add_painted_box([0.0, 0.0, 0.0], [w, d, 0.06 * h], DARK);
            m.add_cylinder([cx, cy, 0.06 * h], 2, r, 0.5 * h, ROUND, STEEL);
            m.add_cylinder([0.0, cy, 0.16 * h], 0, 0.3 * r, w, ROUND, STEEL);
            for x in [0.0, 0.94 * w] {
                m.add_cylinder([x, cy, 0.16 * h], 0, 0.5 * r, 0.06 * w, ROUND, DARK);
            }
            ports = vec![([0.0, cy, 0.16 * h], [-1.0, 0.0, 0.0]), ([w, cy, 0.16 * h], [1.0, 0.0, 0.0])];
            m.add_cylinder([cx, cy, 0.56 * h], 2, 0.5 * r, 0.02 * h, ROUND, DARK);
            m.add_cylinder([cx, cy, 0.58 * h], 2, 1.15 * r, 0.36 * h, ROUND, MOTOR);
            m.add_frustum([cx, cy, 0.94 * h], 2, 1.15 * r, 0.8 * r, 0.06 * h, ROUND, DARK);
            m.add_painted_box([cx - 0.3 * r, cy + 0.9 * r, 0.7 * h], [cx + 0.3 * r, cy + 1.35 * r, 0.82 * h], DARK);
            circle(&mut prims, [cx, cy], 1.15 * r);
        }
        Kind::Pump { bare: true } => {
            // Bare-shaft pump on its base frame lying along its longer side: the shaft
            // end out of the bearing bracket at the front (left), the volute casing,
            // the suction nozzle at the back and the discharge nozzle on top.
            let along_y = d >= w;
            let (len, across) = if along_y { (d, w) } else { (w, d) };
            let r = (across / 2.0).min(0.4 * h) * 0.85;
            let zc = 0.08 * h + r;
            let at = |s: f32, c: f32, z: f32| if along_y { [c, s, z] } else { [s, c, z] };
            let axis = if along_y { 1 } else { 0 };
            let span = |a: [f32; 3], b: [f32; 3]| ([0, 1, 2].map(|k| a[k].min(b[k])), [0, 1, 2].map(|k| a[k].max(b[k])));
            m.add_painted_box([0.0, 0.0, 0.0], [w, d, 0.08 * h], DARK);
            m.add_cylinder(at(0.0, across / 2.0, zc), axis, 0.15 * r, 0.1 * len, ROUND, STEEL);
            m.add_cylinder(at(0.1 * len, across / 2.0, zc), axis, 0.5 * r, 0.32 * len, ROUND, PUMP);
            let (a, b) = span(at(0.18 * len, 0.3 * across, 0.08 * h), at(0.36 * len, 0.7 * across, zc));
            m.add_painted_box(a, b, PUMP);
            m.add_cylinder(at(0.42 * len, across / 2.0, zc), axis, (1.15 * r).min(across / 2.0), 0.3 * len, ROUND + 8, PUMP);
            m.add_cylinder(at(0.72 * len, across / 2.0, zc), axis, 0.4 * r, 0.28 * len, ROUND, STEEL);
            m.add_cylinder(at(0.57 * len, across / 2.0, zc), 2, 0.3 * r, h - zc, ROUND, STEEL);
            shaft = Some([at(0.0, across / 2.0, zc), at(-1.0, across / 2.0, zc)]);
            ports = vec![(at(len, across / 2.0, zc), at(1.0, 0.0, 0.0)), (at(0.57 * len, across / 2.0, h), [0.0, 0.0, 1.0])];
        }
        Kind::Pump { bare: false } => {
            // Horizontal pump on a base frame: motor, pump casing, stubs.
            let r = (d / 2.0).min(0.4 * h) * 0.85;
            let zc = 0.08 * h + r;
            m.add_painted_box([0.0, 0.0, 0.0], [w, d, 0.08 * h], DARK);
            m.add_cylinder([0.04 * w, d / 2.0, zc], 0, r, 0.55 * w, ROUND, MOTOR);
            m.add_cylinder([0.6 * w, d / 2.0, zc], 0, 0.3 * r, 0.04 * w, ROUND, STEEL);
            m.add_cylinder([0.64 * w, d / 2.0, zc], 0, (1.15 * r).min(d / 2.0), 0.28 * w, ROUND, PUMP);
            m.add_cylinder([0.92 * w, d / 2.0, zc], 0, 0.35 * r, 0.08 * w, ROUND, STEEL);
            m.add_cylinder([0.78 * w, d / 2.0, zc], 2, 0.3 * r, h - zc, ROUND, STEEL);
            ports = vec![([w, d / 2.0, zc], [1.0, 0.0, 0.0]), ([0.78 * w, d / 2.0, h], [0.0, 0.0, 1.0])];
            prims.push(Prim2d::Rect { min: [0.04 * w, d / 2.0 - r], max: [0.59 * w, d / 2.0 + r], fill: false });
        }
        Kind::WallPump => {
            // Circulating pump in a vertical pipe: pipe, pump housing, motor and its
            // control box out of the wall.
            let (cx, rp) = (w / 2.0, 0.1 * w.min(h));
            m.add_painted_box([0.1 * w, 0.45 * h, 0.0], [0.9 * w, 0.55 * h, 0.12 * d], DARK);
            m.add_cylinder([cx, 0.0, 0.32 * d], 1, rp, h, ROUND, STEEL);
            ports = vec![([cx, 0.0, 0.32 * d], [0.0, -1.0, 0.0]), ([cx, h, 0.32 * d], [0.0, 1.0, 0.0])];
            m.add_cylinder([cx, 0.33 * h, 0.32 * d], 1, 0.3 * w, 0.34 * h, ROUND, PUMP);
            let rm = (0.32 * w.min(h)).min(0.5 * w);
            m.add_cylinder([cx, 0.5 * h, 0.32 * d], 2, rm, 0.5 * d, ROUND, PUMP);
            m.add_cylinder([cx, 0.5 * h, 0.82 * d], 2, 0.85 * rm, 0.18 * d, ROUND, BLACK);
            m.add_painted_box([cx - 0.3 * rm, 0.42 * h, 0.96 * d], [cx + 0.3 * rm, 0.48 * h, d], DISPLAY);
            circle(&mut prims, [cx, 0.5 * h], rm);
        }
        Kind::Motor => {
            // Foot-mounted motor lying along its longer side: feet, body, fan cover,
            // terminal box, shaft.
            let along_y = d >= w;
            let (len, across) = if along_y { (d, w) } else { (w, d) };
            let r = (across / 2.0).min(0.42 * h) * 0.92;
            let zc = 0.06 * h + r;
            let at = |s: f32, c: f32, z: f32| if along_y { [c, s, z] } else { [s, c, z] };
            let axis = if along_y { 1 } else { 0 };
            for s in [0.2 * len, 0.7 * len] {
                let (a, b) = (at(s, 0.08 * across, 0.0), at(s + 0.12 * len, 0.92 * across, 0.06 * h + 0.3 * r));
                m.add_painted_box([a[0].min(b[0]), a[1].min(b[1]), 0.0], [a[0].max(b[0]), a[1].max(b[1]), b[2]], DARK);
            }
            m.add_cylinder(at(0.0, across / 2.0, zc), axis, 0.15 * r, 0.12 * len, ROUND, STEEL);
            m.add_cylinder(at(0.12 * len, across / 2.0, zc), axis, r, 0.7 * len, ROUND, MOTOR);
            m.add_frustum(at(0.82 * len, across / 2.0, zc), axis, r, 0.85 * r, 0.18 * len, ROUND, DARK);
            let (a, b) = (at(0.35 * len, across / 2.0 - 0.35 * r, zc), at(0.6 * len, across / 2.0 + 0.35 * r, h));
            m.add_painted_box([a[0].min(b[0]), a[1].min(b[1]), zc + 0.7 * r], [a[0].max(b[0]), a[1].max(b[1]), h], MOTOR);
            shaft = Some([at(0.0, across / 2.0, zc), at(-1.0, across / 2.0, zc)]);
        }
        Kind::Vessel(color) => {
            // Vertical vessel on legs: shell, dished head, nozzles.
            let (cx, cy) = (w / 2.0, d / 2.0);
            let r = 0.48 * w.min(d);
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let (x, y) = (cx + sx * 0.6 * r, cy + sy * 0.6 * r);
                m.add_painted_box([x - 0.06 * r, y - 0.06 * r, 0.0], [x + 0.06 * r, y + 0.06 * r, 0.07 * h], DARK);
            }
            m.add_frustum([cx, cy, 0.06 * h], 2, 0.8 * r, r, 0.04 * h, ROUND + 8, color);
            m.add_cylinder([cx, cy, 0.1 * h], 2, r, 0.76 * h, ROUND + 8, color);
            m.add_frustum([cx, cy, 0.86 * h], 2, r, 0.72 * r, 0.08 * h, ROUND + 8, color);
            m.add_frustum([cx, cy, 0.94 * h], 2, 0.72 * r, 0.3 * r, 0.04 * h, ROUND + 8, color);
            m.add_cylinder([cx, cy, 0.98 * h], 2, 0.12 * r, 0.02 * h, ROUND, STEEL);
            // N1 above N2 at the right, further ones at the left.
            for z in [0.7 * h, 0.18 * h] {
                m.add_cylinder([cx + 0.9 * r, cy, z], 0, 0.08 * r, w - cx - 0.9 * r, ROUND, STEEL);
                ports.push(([w, cy, z], [1.0, 0.0, 0.0]));
            }
            if pins > 2 {
                for z in [0.7 * h, 0.18 * h] {
                    m.add_cylinder([0.0, cy, z], 0, 0.08 * r, cx - 0.9 * r, ROUND, STEEL);
                    ports.push(([0.0, cy, z], [-1.0, 0.0, 0.0]));
                }
            }
            circle(&mut prims, [cx, cy], r);
        }
        Kind::HeatPump => {
            // Outdoor unit standing on its plinth: housing, fan behind its grille in the
            // front (y 0), control panel.
            m.add_painted_box([0.02 * w, 0.06 * d, 0.0], [0.98 * w, 0.94 * d, 0.04 * h], DARK);
            m.add_painted_box([0.0, 0.03 * d, 0.04 * h], [w, d, h], WHITE);
            let r = (0.42 * w).min(0.2 * h);
            m.add_cylinder([w / 2.0, 0.01 * d, 0.68 * h], 1, r, 0.02 * d, ROUND + 8, DARK);
            m.add_cylinder([w / 2.0, 0.005 * d, 0.68 * h], 1, 0.2 * r, 0.02 * d, ROUND, BLACK);
            // The guard grille across the fan and the air outlet louvres at the top.
            for k in 0..7 {
                let z = 0.68 * h - r + (k as f32 + 0.5) * 2.0 * r / 7.0;
                m.add_painted_box([w / 2.0 - 1.05 * r, 0.0, z - 0.004 * h], [w / 2.0 + 1.05 * r, 0.01 * d, z + 0.004 * h], [150, 154, 160]);
            }
            for k in 0..5 {
                let z = 0.9 * h + k as f32 * 0.018 * h;
                m.add_painted_box([0.12 * w, 0.0, z], [0.88 * w, 0.03 * d, z + 0.008 * h], [180, 184, 190]);
            }
            m.add_painted_box([0.3 * w, 0.0, 0.3 * h], [0.7 * w, 0.03 * d, 0.36 * h], DISPLAY);
            for x in [0.25 * w, 0.75 * w] {
                m.add_cylinder([x, 0.97 * d, 0.12 * h], 1, 0.05 * w, 0.03 * d, ROUND, STEEL);
                ports.push(([x, d, 0.12 * h], [0.0, 1.0, 0.0]));
            }
        }
        Kind::Compressor { motor } => {
            // Piston compressor on its horizontal receiver: feet, tank, motor, belt
            // guard and compressor block on top; without a motor the crankshaft comes
            // out of the block at the front.
            let r = (d / 2.0).min(0.3 * h) * 0.95;
            let zc = 0.07 * h + r;
            for x in [0.12 * w, 0.82 * w] {
                m.add_painted_box([x, 0.1 * d, 0.0], [x + 0.06 * w, 0.9 * d, 0.07 * h + 0.2 * r], DARK);
            }
            m.add_frustum([0.0, d / 2.0, zc], 0, 0.6 * r, r, 0.05 * w, ROUND + 8, RED);
            m.add_cylinder([0.05 * w, d / 2.0, zc], 0, r, 0.9 * w, ROUND + 8, RED);
            m.add_frustum([0.95 * w, d / 2.0, zc], 0, r, 0.6 * r, 0.05 * w, ROUND + 8, RED);
            let top = zc + r;
            if motor {
                let rm = (0.16 * (h - top)).max(0.1 * d).min(0.3 * d);
                m.add_cylinder([0.12 * w, d / 2.0, top + rm], 0, rm, 0.3 * w, ROUND, MOTOR);
                m.add_painted_box([0.43 * w, 0.15 * d, top], [0.5 * w, 0.85 * d, 0.9 * h], RED);
            } else {
                let zk = top + 0.3 * (0.75 * h - top);
                m.add_cylinder([0.65 * w, 0.0, zk], 1, 0.035 * d, 0.25 * d, ROUND, STEEL);
                shaft = Some([[0.65 * w, 0.0, zk], [0.65 * w, -1.0, zk]]);
            }
            m.add_painted_box([0.52 * w, 0.25 * d, top], [0.78 * w, 0.75 * d, 0.75 * h], STEEL);
            m.add_cylinder([0.65 * w, d / 2.0, 0.75 * h], 2, 0.1 * d, 0.25 * h, ROUND, DARK);
            m.add_cylinder([0.86 * w, 0.0, top + 0.1 * h], 1, 0.06 * h, 0.1 * d, ROUND, WHITE);
        }
        Kind::Unit => {
            // Cabinet housing: plinth, body, air grille at the front, control panel.
            m.add_painted_box([0.03 * w, 0.03 * d, 0.0], [0.97 * w, 0.97 * d, 0.05 * h], DARK);
            m.add_painted_box([0.0, 0.02 * d, 0.05 * h], [w, d, h], BODY);
            for k in 0..6 {
                let z = 0.15 * h + k as f32 * 0.06 * h;
                m.add_painted_box([0.15 * w, 0.0, z], [0.85 * w, 0.02 * d, z + 0.03 * h], DARK);
            }
            m.add_painted_box([0.3 * w, 0.0, 0.8 * h], [0.7 * w, 0.02 * d, 0.88 * h], DISPLAY);
            for x in [0.3 * w, 0.7 * w] {
                m.add_cylinder([x, 0.98 * d, 0.9 * h], 1, 0.05 * w, 0.02 * d, ROUND, STEEL);
                ports.push(([x, d, 0.9 * h], [0.0, 1.0, 0.0]));
            }
        }
        Kind::Valve { actuator } => {
            // Pipe along the wall on its brackets, valve body, stem with the lever or the
            // actuator.
            let rb = (0.24 * h).min(0.3 * d);
            let (yc, zc) = (0.35 * h, d - rb);
            pipe_along_x(&mut m, w, yc, zc, 0.65 * rb, BRASS);
            ports = along_x(w, yc, zc);
            m.add_cylinder([0.3 * w, yc, zc], 0, rb, 0.4 * w, ROUND, BRASS);
            for x in [0.02 * w, 0.86 * w] {
                m.add_frustum([x, yc, zc], 0, 0.85 * rb, 0.85 * rb, 0.12 * w, 6, STEEL);
            }
            if actuator {
                m.add_cylinder([w / 2.0, yc + rb, zc], 1, 0.2 * rb, 0.1 * h, ROUND, STEEL);
                m.add_painted_box([0.22 * w, yc + rb + 0.1 * h, zc - 1.2 * rb], [0.78 * w, h, 0.98 * d], BODY);
                m.add_painted_box([0.4 * w, 0.82 * h, 0.98 * d], [0.6 * w, 0.9 * h, d], LED);
            } else {
                m.add_cylinder([w / 2.0, yc + rb, zc], 1, 0.2 * rb, h - 0.12 * h - yc - rb, ROUND, STEEL);
                m.add_painted_box([0.45 * w, 0.88 * h, zc - 0.25 * rb], [w, h, zc + 0.25 * rb], RED);
            }
            prims.push(Prim2d::Line { a: [0.0, h - yc], b: [w, h - yc] });
            circle(&mut prims, [w / 2.0, h - yc], rb);
        }
        Kind::Inline { dial } => {
            // Fitting in a pipe along the wall: brackets, pipe, body, register on top.
            let rb = (0.32 * h).min(0.42 * d);
            let (yc, zc) = (if dial { 0.32 * h } else { 0.5 * h }, d - rb);
            pipe_along_x(&mut m, w, yc, zc, 0.6 * rb, BRASS);
            ports = along_x(w, yc, zc);
            m.add_cylinder([0.25 * w, yc, zc], 0, rb, 0.5 * w, ROUND, if dial { BRASS } else { STEEL });
            if dial {
                m.add_cylinder([w / 2.0, yc + 0.8 * rb, zc], 1, 0.8 * rb, h - yc - 0.8 * rb - 0.04 * h, ROUND, BLACK);
                m.add_cylinder([w / 2.0, h - 0.04 * h, zc], 1, 0.7 * rb, 0.04 * h, ROUND, BOWL);
            } else {
                m.add_frustum([0.75 * w, yc, zc], 0, rb, 0.6 * rb, 0.1 * w, ROUND, STEEL);
            }
            circle(&mut prims, [w / 2.0, h - yc], rb);
        }
        Kind::Coupling => {
            // Quick coupling hanging from its outlet: nipple, sleeve with its collar.
            let (cx, zc) = (w / 2.0, d / 2.0);
            let r = 0.42 * w.min(d);
            m.add_painted_box([0.2 * w, 0.85 * h, 0.0], [0.8 * w, h, zc], DARK);
            ports.push(([cx, h, zc], [0.0, 1.0, 0.0]));
            m.add_cylinder([cx, 0.0, zc], 1, 0.35 * r, 0.25 * h, ROUND, BRASS);
            m.add_cylinder([cx, 0.25 * h, zc], 1, r, 0.45 * h, ROUND, STEEL);
            m.add_cylinder([cx, 0.45 * h, zc], 1, 1.1 * r.min(0.5 * w), 0.08 * h, ROUND, DARK);
            m.add_frustum([cx, 0.7 * h, zc], 1, 0.6 * r, 0.6 * r, 0.3 * h, 6, BRASS);
            circle(&mut prims, [cx, h / 2.0], r);
        }
        Kind::Entry => {
            // Pipe out of the wall: wall plate, pipe stub, flange.
            let (cx, cy) = (w / 2.0, h / 2.0);
            let r = 0.48 * w.min(h);
            m.add_cylinder([cx, cy, 0.0], 2, r, 0.1 * d, ROUND + 8, DARK);
            m.add_cylinder([cx, cy, 0.1 * d], 2, 0.3 * r, 0.9 * d, ROUND, STEEL);
            ports.push(([cx, cy, d], [0.0, 0.0, 1.0]));
            m.add_cylinder([cx, cy, 0.55 * d], 2, 0.55 * r, 0.06 * d, ROUND, STEEL);
            circle(&mut prims, [cx, cy], r);
            circle(&mut prims, [cx, cy], 0.3 * r);
        }
        Kind::Manifold(n) => {
            // Header pipe on brackets with its outlets downwards, each with a ball valve.
            let rp = (0.22 * h).min(0.3 * d);
            let (yc, zc) = (0.7 * h, d - rp);
            pipe_along_x(&mut m, w, yc, zc, rp, BRASS);
            ports.push(([0.0, yc, zc], [-1.0, 0.0, 0.0]));
            let n = n.max(1);
            for k in 0..n {
                let x = w * (k as f32 + 0.5) / n as f32;
                m.add_cylinder([x, 0.0, zc], 1, 0.4 * rp, yc, ROUND, BRASS);
                ports.push(([x, 0.0, zc], [0.0, -1.0, 0.0]));
                m.add_cylinder([x, 0.3 * h, zc], 1, 0.65 * rp, 0.12 * h, ROUND, BRASS);
                m.add_painted_box([x, 0.36 * h - 0.02 * h, zc - 0.15 * rp], [x + (0.45 * w / n as f32), 0.36 * h + 0.02 * h, zc + 0.15 * rp], RED);
                prims.push(Prim2d::Line { a: [x, h - yc], b: [x, h] });
            }
            prims.push(Prim2d::Line { a: [0.0, h - yc], b: [w, h - yc] });
        }
        Kind::AirUnit { gauge, long } => {
            // Air treatment unit on its wall bracket: head with the ports, bowl or
            // membrane cartridge, drain, regulator knob and gauge.
            let r = 0.4 * w.min(d);
            let (cx, zc) = (w / 2.0, 0.55 * d);
            let (head0, head1) = if long { (0.82 * h, 0.94 * h) } else { (0.6 * h, 0.82 * h) };
            m.add_painted_box([0.25 * w, head0, 0.0], [0.75 * w, head1, 0.12 * d], DARK);
            m.add_painted_box([0.05 * w, head0, 0.12 * d], [0.95 * w, head1, 0.96 * d], DARK);
            m.add_cylinder([0.0, (head0 + head1) / 2.0, zc], 0, 0.3 * r, w, ROUND, STEEL);
            ports = along_x(w, (head0 + head1) / 2.0, zc);
            m.add_cylinder([cx, 0.0, zc], 1, 0.25 * r, 0.06 * h, ROUND, BLACK);
            m.add_cylinder([cx, 0.06 * h, zc], 1, r, head0 - 0.06 * h, ROUND, if long { STEEL } else { BOWL });
            let top = if gauge { BLACK } else { BOWL };
            m.add_frustum([cx, head1, zc], 1, 0.7 * r, 0.4 * r, h - head1, ROUND, top);
            if gauge {
                m.add_cylinder([cx, (head0 + head1) / 2.0, 0.96 * d], 2, 0.6 * r, 0.04 * d, ROUND, WHITE);
            }
            circle(&mut prims, [cx, h - (0.06 * h + head0) / 2.0], r);
            prims.push(Prim2d::Rect { min: [0.05 * w, h - head1], max: [0.95 * w, h - head0], fill: false });
        }
        Kind::WallBox { color, display } => {
            // Wall-mounted electronics: housing, front cover, display, cable glands
            // underneath.
            m.add_painted_box([0.0, 0.06 * h, 0.0], [w, h, 0.9 * d], color);
            m.add_painted_box([0.04 * w, 0.1 * h, 0.9 * d], [0.96 * w, 0.96 * h, 0.97 * d], color);
            if display {
                m.add_painted_box([0.3 * w, 0.68 * h, 0.97 * d], [0.7 * w, 0.82 * h, d], DISPLAY);
            }
            m.add_painted_box([0.42 * w, 0.58 * h, 0.97 * d], [0.58 * w, 0.62 * h, d], LED);
            let n = ((w / 60.0) as usize).clamp(2, 6);
            for k in 0..n {
                let x = w * (k as f32 + 0.5) / n as f32;
                m.add_cylinder([x, 0.0, 0.45 * d], 1, (0.03 * w).clamp(3.0, 12.0).min(0.2 * d), 0.06 * h, ROUND, BLACK);
            }
            if display {
                prims.push(Prim2d::Rect { min: [0.3 * w, 0.18 * h], max: [0.7 * w, 0.32 * h], fill: false });
            }
        }
        Kind::Rack(kind) => {
            // 19-inch device: body behind the front panel with its mounting ears,
            // and what its front shows.
            let face = match kind {
                RackKind::Battery => [226, 226, 222],
                RackKind::Ports => [52, 56, 62],
                _ => DARK,
            };
            m.add_painted_box([0.05 * w, 0.02 * h, 0.0], [0.95 * w, 0.98 * h, 0.95 * d], DARK);
            m.add_painted_box([0.0, 0.0, 0.95 * d], [w, h, 0.98 * d], face);
            let front = |m: &mut Mesh3d, x0: f32, y0: f32, x1: f32, y1: f32, c: [u8; 3]| m.add_painted_box([x0 * w, y0 * h, 0.98 * d], [x1 * w, y1 * h, d], c);
            match kind {
                RackKind::Battery => {
                    for x in [0.06, 0.9] {
                        front(&mut m, x, 0.2, x + 0.04, 0.8, BLACK);
                    }
                    for k in 0..6 {
                        let x = 0.2 + k as f32 * 0.03;
                        front(&mut m, x, 0.6, x + 0.015, 0.68, LED);
                    }
                    front(&mut m, 0.7, 0.3, 0.74, 0.45, RED);
                    front(&mut m, 0.76, 0.3, 0.8, 0.45, BLACK);
                    front(&mut m, 0.5, 0.3, 0.6, 0.5, BLACK);
                }
                RackKind::Ports => {
                    for row in [0.2, 0.55] {
                        for k in 0..12 {
                            let x = 0.12 + k as f32 * 0.055;
                            front(&mut m, x, row, x + 0.04, row + 0.28, BLACK);
                        }
                    }
                    front(&mut m, 0.82, 0.35, 0.86, 0.55, LED);
                }
                RackKind::Sockets => {
                    for k in 0..8 {
                        let x = 0.1 + k as f32 * 0.1;
                        front(&mut m, x, 0.15, x + 0.07, 0.85, BLACK);
                    }
                }
                RackKind::Vents => {
                    let n = ((h / 15.0) as usize).clamp(1, 8);
                    for k in 0..n {
                        let y = (k as f32 + 0.3) / n as f32;
                        front(&mut m, 0.15, y, 0.6, y + 0.4 / n as f32, BLACK);
                    }
                    front(&mut m, 0.75, 0.4, 0.8, 0.6, LED);
                }
            }
        }
        Kind::Pv => {
            // Glass-glass module: frame and the cells behind the glass in a grid.
            m.add_painted_box([0.0, 0.0, 0.0], [w, h, 0.6 * d], [196, 200, 206]);
            m.add_painted_box([0.015 * w, 0.01 * h, 0.6 * d], [0.985 * w, 0.99 * h, 0.9 * d], CELL);
            for k in 1..6 {
                let x = w * k as f32 / 6.0;
                m.add_painted_box([x - 1.0, 0.01 * h, 0.9 * d], [x + 1.0, 0.99 * h, d], [150, 160, 180]);
            }
            for k in 1..10 {
                let y = h * k as f32 / 10.0;
                m.add_painted_box([0.015 * w, y - 1.0, 0.9 * d], [0.985 * w, y + 1.0, d], [150, 160, 180]);
            }
        }
        Kind::Housing => {
            // Insulated box: base, lid with its sealing screw.
            m.add_painted_box([0.0, 0.0, 0.0], [w, h, 0.65 * d], [196, 198, 192]);
            m.add_painted_box([0.02 * w, 0.02 * h, 0.65 * d], [0.98 * w, 0.98 * h, 0.96 * d], [210, 212, 206]);
            m.add_cylinder([w / 2.0, 0.85 * h, 0.96 * d], 2, 0.03 * w.min(h), 0.04 * d, ROUND, DARK);
            m.add_painted_box([0.3 * w, 0.4 * h, 0.96 * d], [0.7 * w, 0.5 * h, d], WHITE);
            for x in [0.2 * w, 0.5 * w, 0.8 * w] {
                m.add_cylinder([x, 0.0, 0.3 * d], 1, 0.05 * w, 0.02 * h, ROUND, BLACK);
            }
        }
        Kind::FuseSwitch => {
            // NH fuse switch disconnector: base, the cover with the fuse windows and
            // its grip, connection bolts top and bottom.
            m.add_painted_box([0.0, 0.0, 0.0], [w, h, 0.45 * d], BLACK);
            m.add_painted_box([0.04 * w, 0.12 * h, 0.45 * d], [0.96 * w, 0.88 * h, 0.9 * d], BODY);
            m.add_painted_box([0.2 * w, 0.78 * h, 0.9 * d], [0.8 * w, 0.86 * h, d], DARK);
            for k in 0..3 {
                let x = w * (k as f32 + 0.5) / 3.0;
                m.add_painted_box([x - 0.08 * w, 0.3 * h, 0.9 * d], [x + 0.08 * w, 0.6 * h, 0.92 * d], DISPLAY);
                for y in [0.02 * h, 0.94 * h] {
                    m.add_cylinder([x, y + 0.02 * h, 0.45 * d], 2, (0.1 * w).min(0.03 * h), 0.08 * d, 6, STEEL);
                }
                prims.push(Prim2d::Rect { min: [x - 0.08 * w, 0.4 * h], max: [x + 0.08 * w, 0.7 * h], fill: false });
            }
            prims.push(Prim2d::Rect { min: [0.04 * w, 0.12 * h], max: [0.96 * w, 0.88 * h], fill: false });
        }
        Kind::FuseBase(poles) => {
            // Insulating base, per pole the V-clamps at both ends, the contact jaws and
            // the fuse link between them with its grip lugs and indicator; phase
            // barriers between the poles stand out to the front.
            m.add_painted_box([0.0, 0.0, 0.0], [w, h, 0.12 * d], BLACK);
            let pitch = w / poles as f32;
            for k in 0..poles {
                let cx = pitch * (k as f32 + 0.5);
                let half = 0.3 * pitch;
                for (y0, y1) in [(0.0, 0.1), (0.9, 1.0)] {
                    m.add_painted_box([cx - half, y0 * h, 0.12 * d], [cx + half, y1 * h, 0.4 * d], STEEL);
                    m.add_cylinder([cx, (y0 + y1) / 2.0 * h, 0.4 * d], 2, 0.12 * pitch, 0.08 * d, 6, DARK);
                }
                for (y0, y1) in [(0.12, 0.3), (0.7, 0.88)] {
                    m.add_painted_box([cx - 0.7 * half, y0 * h, 0.12 * d], [cx + 0.7 * half, y1 * h, 0.5 * d], COPPER);
                }
                m.add_painted_box([cx - 0.85 * half, 0.28 * h, 0.2 * d], [cx + 0.85 * half, 0.72 * h, 0.78 * d], CERAMIC);
                for (y0, y1) in [(0.22, 0.32), (0.68, 0.78)] {
                    m.add_painted_box([cx - 0.35 * half, y0 * h, 0.5 * d], [cx + 0.35 * half, y1 * h, 0.86 * d], STEEL);
                }
                m.add_painted_box([cx - 0.15 * half, 0.48 * h, 0.78 * d], [cx + 0.15 * half, 0.52 * h, 0.8 * d], RED);
                prims.push(Prim2d::Rect { min: [cx - 0.85 * half, 0.28 * h], max: [cx + 0.85 * half, 0.72 * h], fill: false });
                for y in [0.05 * h, 0.95 * h] {
                    circle(&mut prims, [cx, y], 0.12 * pitch);
                }
            }
            for k in 1..poles {
                let x = pitch * k as f32;
                m.add_painted_box([x - 0.01 * w, 0.04 * h, 0.12 * d], [x + 0.01 * w, 0.96 * h, d], DARK);
                prims.push(Prim2d::Line { a: [x, 0.04 * h], b: [x, 0.96 * h] });
            }
            for x in [0.0, w - 0.01 * w] {
                m.add_painted_box([x, 0.04 * h, 0.12 * d], [x + 0.01 * w, 0.96 * h, d], DARK);
            }
        }
        Kind::PenBlock => {
            // Green-yellow insulating supports at both ends, the tinned bar, three
            // V-clamps and the smaller bridge clamp, the blue marking of the PEN.
            for x in [0.0, 0.88 * w] {
                m.add_painted_box([x, 0.0, 0.0], [x + 0.12 * w, h, 0.45 * d], GREEN_YELLOW);
            }
            m.add_painted_box([0.0, 0.3 * h, 0.45 * d], [w, 0.7 * h, 0.6 * d], STEEL);
            for k in 0..3 {
                let x = 0.16 * w + k as f32 * 0.2 * w;
                m.add_painted_box([x, 0.15 * h, 0.6 * d], [x + 0.16 * w, 0.85 * h, 0.85 * d], STEEL);
                m.add_cylinder([x + 0.08 * w, 0.5 * h, 0.85 * d], 2, 0.05 * w.min(h), 0.15 * d, 6, DARK);
                prims.push(Prim2d::Rect { min: [x, 0.15 * h], max: [x + 0.16 * w, 0.85 * h], fill: false });
            }
            m.add_painted_box([0.77 * w, 0.3 * h, 0.6 * d], [0.86 * w, 0.7 * h, 0.75 * d], STEEL);
            m.add_painted_box([0.89 * w, 0.4 * h, 0.45 * d], [0.99 * w, 0.6 * h, 0.5 * d], [44, 100, 190]);
        }
        Kind::EarthBar => {
            // Insulating feet, the brass bar with its clamping screws, the clamp for
            // the flat strip or round wire of the earth electrode at the left, the
            // marking plate at the right.
            for x in [0.0, 0.92 * w] {
                m.add_painted_box([x, 0.1 * h, 0.0], [x + 0.08 * w, 0.9 * h, 0.4 * d], BLACK);
            }
            m.add_painted_box([0.02 * w, 0.3 * h, 0.4 * d], [0.98 * w, 0.7 * h, 0.58 * d], BRASS);
            m.add_painted_box([0.08 * w, 0.0, 0.4 * d], [0.2 * w, h, 0.7 * d], BRASS);
            m.add_cylinder([0.14 * w, 0.5 * h, 0.7 * d], 2, 0.12 * h, 0.3 * d, 6, STEEL);
            for k in 0..7 {
                let x = 0.27 * w + k as f32 * 0.085 * w;
                m.add_cylinder([x, 0.5 * h, 0.58 * d], 2, 0.1 * h, 0.32 * d, 6, STEEL);
                circle(&mut prims, [x, 0.5 * h], 0.1 * h);
            }
            m.add_painted_box([0.86 * w, 0.72 * h, 0.4 * d], [0.98 * w, 0.95 * h, 0.45 * d], GREEN_YELLOW);
            prims.push(Prim2d::Rect { min: [0.02 * w, 0.3 * h], max: [0.98 * w, 0.7 * h], fill: false });
            prims.push(Prim2d::Rect { min: [0.08 * w, 0.0], max: [0.2 * w, h], fill: false });
        }
        Kind::Outlet(kind) => outlet(&mut m, &mut prims, kind, [w, h, d]),
        Kind::HeatingManifold(n) => {
            // The flow bar on top with a flow meter per circuit, the return bar below
            // with its valves, on two brackets; flow and return come in at the left,
            // each circuit leaves downwards in pairs.
            let n = n.max(1);
            let r = (0.05 * h).min(0.22 * d);
            let zc = 0.55 * d;
            let (y_flow, y_ret) = (0.78 * h, 0.42 * h);
            for x in [0.06 * w, 0.9 * w] {
                m.add_painted_box([x, 0.3 * h, 0.0], [x + 0.04 * w, 0.92 * h, 0.3 * d], DARK);
            }
            m.add_cylinder([0.0, y_flow, zc], 0, r, w, ROUND, STAINLESS);
            m.add_cylinder([0.0, y_ret, zc], 0, r, w, ROUND, STAINLESS);
            ports.push(([0.0, y_flow, zc], [-1.0, 0.0, 0.0]));
            ports.push(([0.0, y_ret, zc], [-1.0, 0.0, 0.0]));
            let pitch = (0.84 * w) / n as f32;
            for k in 0..n {
                let x = 0.12 * w + pitch * (k as f32 + 0.5);
                // Flow meter up from the flow bar, its window red; the valve cap on the return bar.
                m.add_cylinder([x, y_flow, zc], 1, 0.45 * r, 0.2 * h, ROUND, BOWL);
                m.add_cylinder([x, y_flow + 0.1 * h, zc], 1, 0.3 * r, 0.06 * h, ROUND, RED);
                m.add_cylinder([x, y_ret, zc], 2, 0.5 * r, d - zc, ROUND, BLUE_CAP);
                // The outlets of flow and return downwards, side by side.
                for (dx, y0) in [(-0.18 * pitch, y_flow), (0.18 * pitch, y_ret)] {
                    m.add_cylinder([x + dx, 0.0, zc - 1.2 * r], 1, 0.35 * r, y0, ROUND, BRASS);
                    ports.push(([x + dx, 0.0, zc - 1.2 * r], [0.0, -1.0, 0.0]));
                }
                prims.push(Prim2d::Line { a: [x, h - y_flow], b: [x, h] });
            }
            // Fill and drain valves and air vents at the right end.
            for y in [y_flow, y_ret] {
                m.add_cylinder([w - 0.04 * w, y, zc], 1, 0.4 * r, 0.08 * h, 6, RED);
            }
            prims.push(Prim2d::Line { a: [0.0, h - y_flow], b: [w, h - y_flow] });
            prims.push(Prim2d::Line { a: [0.0, h - y_ret], b: [w, h - y_ret] });
        }
        Kind::ControlBox { knob } => {
            // The cover on the wall, the return temperature limiter or the thermostat
            // knob in its middle.
            m.add_painted_box([0.0, 0.0, 0.0], [w, h, 0.35 * d], WHITE);
            m.add_painted_box([0.08 * w, 0.08 * h, 0.35 * d], [0.92 * w, 0.92 * h, 0.45 * d], [222, 224, 226]);
            let r = 0.18 * w.min(h);
            m.add_cylinder([w / 2.0, h / 2.0, 0.45 * d], 2, r, if knob { 0.55 * d } else { 0.3 * d }, ROUND, WHITE);
            if knob {
                m.add_painted_box([w / 2.0 - 0.1 * r, h / 2.0 + 0.4 * r, 0.9 * d], [w / 2.0 + 0.1 * r, h / 2.0 + 0.9 * r, d], DARK);
            }
            circle(&mut prims, [w / 2.0, h / 2.0], r);
        }
        Kind::Light { round, recessed, emergency } => {
            let (cx, cy) = (w / 2.0, h / 2.0);
            if round {
                let r = 0.5 * w.min(h);
                if recessed {
                    // The can in the ceiling, the flange on it and the diffuser in the flange.
                    m.add_cylinder([cx, cy, 0.0], 2, 0.62 * r, 0.82 * d, ROUND, STEEL);
                    m.add_cylinder([cx, cy, 0.82 * d], 2, r, 0.14 * d, ROUND + 8, WHITE);
                    m.add_cylinder([cx, cy, 0.96 * d], 2, 0.76 * r, 0.04 * d, ROUND + 8, OPAL);
                    circle(&mut prims, [cx, h - cy], 0.76 * r);
                } else {
                    // The base on the ceiling and the domed diffuser on it.
                    m.add_cylinder([cx, cy, 0.0], 2, r, 0.3 * d, ROUND + 8, WHITE);
                    m.add_frustum([cx, cy, 0.3 * d], 2, 0.96 * r, 0.78 * r, 0.6 * d, ROUND + 8, OPAL);
                    m.add_cylinder([cx, cy, 0.9 * d], 2, 0.78 * r, 0.1 * d, ROUND + 8, OPAL);
                    circle(&mut prims, [cx, h - cy], 0.78 * r);
                }
                if emergency {
                    // The escape sign on the front of the diffuser.
                    let s = 0.3 * r;
                    m.add_painted_box([cx - s, cy - 0.6 * s, 0.995 * d], [cx + s, cy + 0.6 * s, d], LED);
                }
                circle(&mut prims, [cx, h - cy], r);
            } else {
                // The housing and the diffuser in front of it, a flange when recessed.
                let (inset, body) = if recessed { (0.03 * w.min(h), 0.2 * d) } else { (0.06 * w.min(h), 0.45 * d) };
                m.add_painted_box([0.0, 0.0, 0.0], [w, h, body], WHITE);
                m.add_painted_box([inset, inset, body], [w - inset, h - inset, 0.97 * d], OPAL);
                prims.push(Prim2d::Rect { min: [inset, inset], max: [w - inset, h - inset], fill: false });
                if emergency {
                    // The escape sign in the middle of the diffuser.
                    let s = 0.35 * w.min(h);
                    m.add_painted_box([cx - s, cy - 0.6 * s, 0.97 * d], [cx + s, cy + 0.6 * s, d], LED);
                    prims.push(Prim2d::Rect { min: [cx - s, h - cy - 0.6 * s], max: [cx + s, h - cy + 0.6 * s], fill: true });
                } else {
                    m.add_painted_box([inset, inset, 0.97 * d], [w - inset, h - inset, d], OPAL);
                }
            }
        }
        Kind::Heater(Heater::Panel) => {
            // The body on its wall brackets, the front panel, the grille of the warm air
            // at the top and the thermostat at the right.
            for x in [0.15 * w, 0.8 * w] {
                m.add_painted_box([x, 0.2 * h, 0.0], [x + 0.05 * w, 0.8 * h, 0.25 * d], DARK);
            }
            m.add_painted_box([0.0, 0.0, 0.25 * d], [w, h, 0.9 * d], WHITE);
            m.add_painted_box([0.01 * w, 0.02 * h, 0.9 * d], [0.99 * w, 0.84 * h, d], [242, 243, 244]);
            let n = ((w / 25.0) as usize).clamp(6, 60);
            for k in 0..n {
                let x = 0.04 * w + k as f32 * 0.92 * w / n as f32;
                m.add_painted_box([x, 0.88 * h, 0.9 * d], [x + 0.45 * 0.92 * w / n as f32, 0.97 * h, 0.95 * d], DARK);
            }
            m.add_painted_box([0.86 * w, 0.62 * h, 0.9 * d], [0.96 * w, 0.78 * h, d], DISPLAY);
            prims.push(Prim2d::Rect { min: [0.04 * w, 0.03 * h], max: [0.96 * w, 0.12 * h], fill: false });
            prims.push(Prim2d::Rect { min: [0.86 * w, 0.22 * h], max: [0.96 * w, 0.38 * h], fill: true });
        }
        Kind::Heater(Heater::Towel) => {
            // The two upright tubes on their brackets and the bars between them, in
            // groups with a gap for the towels.
            let r = (0.04 * w).min(0.3 * d);
            for x in [r, w - r] {
                m.add_cylinder([x, 0.0, d - r], 1, r, h, ROUND, WHITE);
                for y in [0.15 * h, 0.85 * h] {
                    m.add_cylinder([x, y, 0.0], 2, 0.5 * r, d - r, 8, STEEL);
                }
                prims.push(Prim2d::Rect { min: [x - r, 0.0], max: [x + r, h], fill: false });
            }
            let bar = 0.45 * r;
            let pitch = (8.0 * bar).max(h / 40.0);
            let mut y = 0.06 * h;
            let mut k = 0;
            while y < 0.96 * h {
                m.add_cylinder([r, y, d - r], 0, bar, w - 2.0 * r, 10, WHITE);
                prims.push(Prim2d::Line { a: [r, h - y], b: [w - r, h - y] });
                k += 1;
                y += if k % 6 == 0 { 2.5 * pitch } else { pitch };
            }
        }
        Kind::Heater(Heater::Infrared) => {
            // The thin panel in its frame.
            let f = 0.02 * w.min(h);
            m.add_painted_box([0.0, 0.0, 0.0], [w, h, 0.7 * d], [210, 212, 216]);
            m.add_painted_box([f, f, 0.7 * d], [w - f, h - f, d], WHITE);
            prims.push(Prim2d::Rect { min: [f, f], max: [w - f, h - f], fill: false });
        }
        Kind::Heater(Heater::Sauna) => {
            // The wall bracket, the steel housing with its air slots, the stones heaped
            // in the basket on top and the control panel at the front.
            m.add_painted_box([0.15 * w, 0.25 * h, 0.0], [0.85 * w, 0.35 * h, 0.12 * d], DARK);
            m.add_painted_box([0.0, 0.0, 0.12 * d], [w, 0.78 * h, d], STAINLESS);
            for k in 0..6 {
                let y = 0.2 * h + k as f32 * 0.08 * h;
                m.add_painted_box([0.12 * w, y, 0.99 * d], [0.7 * w, y + 0.03 * h, d], DARK);
            }
            m.add_painted_box([0.0, 0.78 * h, 0.12 * d], [w, 0.82 * h, d], STEEL);
            // Two layers of flat stones, the upper one smaller and fewer.
            let r = 0.12 * w.min(d);
            for (k, (x, z, top)) in (0..4).flat_map(|i| (0..3).map(move |j| (0.13 + 0.25 * i as f32, 0.2 + 0.3 * j as f32, 0.92)))
                .chain([(0.3, 0.35, 1.0), (0.62, 0.4, 0.98), (0.45, 0.72, 0.99)])
                .enumerate() {
                let r = if k % 3 == 0 { 1.1 * r } else { r };
                let y0 = if top > 0.95 { 0.88 * h } else { 0.82 * h };
                m.add_frustum([x * w, y0, 0.12 * d + z * 0.88 * d], 1, r, 0.55 * r, top * h - y0, 10, if k % 2 == 0 { [92, 90, 86] } else { [122, 118, 112] });
            }
            m.add_painted_box([0.76 * w, 0.06 * h, 0.99 * d], [0.94 * w, 0.18 * h, d], DISPLAY);
            prims.push(Prim2d::Rect { min: [0.0, 0.18 * h], max: [w, h], fill: false });
            prims.push(Prim2d::Rect { min: [0.76 * w, 0.82 * h], max: [0.94 * w, 0.94 * h], fill: true });
        }
        Kind::Cee => {
            // The grey box, the red socket body in it and the red hinged lid over it,
            // hinged at the top; the cable gland at the bottom.
            let (cx, cy) = (w / 2.0, 0.48 * h);
            m.add_painted_box([0.0, 0.1 * h, 0.0], [w, h, 0.45 * d], [150, 154, 160]);
            m.add_cylinder([cx, cy, 0.45 * d], 2, 0.4 * w, 0.3 * d, ROUND + 8, RED);
            m.add_painted_box([0.06 * w, 0.88 * h, 0.45 * d], [0.94 * w, 0.98 * h, d], RED);
            m.add_painted_box([0.08 * w, 0.14 * h, 0.75 * d], [0.92 * w, 0.88 * h, d], RED);
            m.add_painted_box([0.3 * w, 0.14 * h, 0.95 * d], [0.7 * w, 0.2 * h, d], [160, 40, 34]);
            m.add_cylinder([cx, 0.0, 0.22 * d], 1, 0.14 * w, 0.1 * h, ROUND, BLACK);
            circle(&mut prims, [cx, h - cy], 0.4 * w);
            prims.push(Prim2d::Rect { min: [0.08 * w, 0.12 * h], max: [0.92 * w, 0.86 * h], fill: false });
        }
        Kind::CabinetHeater { fan } => {
            // The housing on the rail with the wire entries in its ends, the heat sink
            // profile with its fins over it, the fan at the bottom.
            let points = p.connection_points_or_default().0;
            super::base_with_entries(&mut m, [w, h, 0.5 * d], &points, HEATER_HOUSING);
            let f0 = if fan { 0.33 * h } else { 0.03 * h };
            m.add_painted_box([0.03 * w, f0, 0.5 * d], [0.97 * w, 0.97 * h, 0.58 * d], HEAT_SINK);
            let n = ((w / 9.0).round() as usize).max(3);
            for k in 0..n {
                let x = 0.03 * w + 0.94 * w * (k as f32 + 0.5) / n as f32;
                let t = 0.018 * w;
                m.add_painted_box([x - t, f0, 0.58 * d], [x + t, 0.97 * h, d], HEAT_SINK);
                prims.push(Prim2d::Rect { min: [x - t, 0.03 * h], max: [x + t, h - f0], fill: false });
            }
            if fan {
                // The dark opening of the fan, the bars of its grille across it (as long
                // as the circle is wide there) and the hub in the middle.
                m.add_painted_box([0.03 * w, 0.03 * h, 0.5 * d], [0.97 * w, 0.3 * h, 0.86 * d], HEATER_HOUSING);
                let (cx, cy) = (w / 2.0, 0.165 * h);
                let r = (0.42 * w).min(0.12 * h);
                m.add_cylinder([cx, cy, 0.86 * d], 2, r, 0.01 * d, ROUND + 8, BLACK);
                let bars = 6;
                for k in 0..bars {
                    let y = cy - r + (k as f32 + 0.5) * 2.0 * r / bars as f32;
                    let half = (r * r - (y - cy) * (y - cy)).max(0.0).sqrt();
                    m.add_painted_box([cx - half, y - 0.05 * r, 0.86 * d], [cx + half, y + 0.05 * r, 0.9 * d], GRILLE);
                }
                m.add_cylinder([cx, cy, 0.86 * d], 2, 0.22 * r, 0.06 * d, ROUND, GRILLE);
                circle(&mut prims, [cx, h - cy], r);
                // The warning sign of the hot surface on the housing beside the fan.
                m.add_painted_box([0.05 * w, 0.24 * h, 0.86 * d], [0.05 * w + 0.07 * h, 0.29 * h, 0.87 * d], WARNING);
            }
        }
        Kind::RailThermostat { cooling } => {
            // The modular housing, the dial with its grip and pointer in the upper half
            // of the front, the scale over it and the label field under it.
            din_body(&mut m, &mut prims, p, [w, h, d], RAL_7035, 0.86);
            let (cx, cy) = (w / 2.0, 0.55 * h);
            let r = (0.46 * w).min(0.17 * h);
            let dial = if cooling { BLUE_CAP } else { RED };
            m.add_cylinder([cx, cy, 0.86 * d], 2, r, 0.1 * d, ROUND + 8, dial);
            m.add_painted_box([cx - 0.18 * r, cy - 0.92 * r, 0.96 * d], [cx + 0.18 * r, cy + 0.92 * r, 0.995 * d], dial);
            m.add_painted_box([cx - 0.07 * r, cy + 0.4 * r, 0.96 * d], [cx + 0.07 * r, cy + 0.9 * r, d], WHITE);
            for k in 0..5 {
                let (x, rise) = (cx + (k as f32 - 2.0) * 0.36 * r, (2.0 - (k as f32 - 2.0).abs()) * 0.06 * r);
                m.add_painted_box([x - 0.04 * r, cy + 1.08 * r + rise, 0.86 * d], [x + 0.04 * r, cy + 1.2 * r + rise, 0.865 * d], DARK);
            }
            m.add_painted_box([0.12 * w, 0.3 * h, 0.86 * d], [0.88 * w, 0.37 * h, 0.865 * d], WHITE);
            circle(&mut prims, [cx, h - cy], r);
            prims.push(Prim2d::Rect { min: [0.12 * w, 0.63 * h], max: [0.88 * w, 0.7 * h], fill: false });
        }
        Kind::RailSocket => {
            // The modular housing, the round socket in its front: its rim, the darker
            // floor with the two contact holes and the earthing clips above and below.
            din_body(&mut m, &mut prims, p, [w, h, d], LIGHT_GREY, 0.8);
            let (cx, cy) = (w / 2.0, h / 2.0);
            let r = (0.42 * w).min(0.21 * h);
            m.add_cylinder([cx, cy, 0.8 * d], 2, r, 0.14 * d, ROUND + 8, [238, 240, 242]);
            m.add_cylinder([cx, cy, 0.94 * d], 2, 0.86 * r, 0.015 * d, ROUND + 8, [192, 195, 200]);
            for dx in [-0.4 * r, 0.4 * r] {
                m.add_cylinder([cx + dx, cy, 0.955 * d], 2, 0.1 * r, 0.02 * d, 10, BLACK);
                circle(&mut prims, [cx + dx, h - cy], 0.1 * r);
            }
            for sy in [-1.0, 1.0] {
                let y = cy + sy * 0.76 * r;
                m.add_painted_box([cx - 0.22 * r, y - 0.07 * r, 0.955 * d], [cx + 0.22 * r, y + 0.07 * r, d], STEEL);
            }
            circle(&mut prims, [cx, h - cy], r);
        }
        Kind::Door22(front) => door22(&mut m, &mut prims, front, [w, h, d], door_front(p, 0.3 * d)),
        Kind::Meter { digital, volts } => meter(&mut m, &mut prims, digital, volts, [w, h, d], door_front(p, 0.12 * d)),
        Kind::FlushLid => {
            // Only the lid shows on the plaster, its screw in the middle.
            let (cx, cy, r) = (w / 2.0, h / 2.0, 0.5 * w.min(h));
            m.add_cylinder([cx, cy, 0.0], 2, r, 0.7 * d, ROUND + 8, [226, 228, 230]);
            m.add_cylinder([cx, cy, 0.7 * d], 2, 0.9 * r, 0.3 * d, ROUND + 8, WHITE);
            m.add_painted_box([cx - 0.15 * r, cy - 0.02 * r, 0.98 * d], [cx + 0.15 * r, cy + 0.02 * r, d], DARK);
            circle(&mut prims, [cx, cy], r);
        }
        Kind::Splice { conductors, lever } => {
            // The clear housing with the conductor entries at its front end, per
            // conductor an orange lever (or the grey top of a push-in clamp).
            m.add_painted_box([0.0, 0.0, 0.0], [w, 0.85 * h, 0.7 * d], [214, 222, 226]);
            let pitch = w / conductors as f32;
            for k in 0..conductors {
                let x = pitch * k as f32;
                m.add_cylinder([x + pitch / 2.0, 0.0, 0.35 * d], 1, 0.25 * pitch.min(d), 0.05 * h, 10, [120, 126, 132]);
                if lever {
                    m.add_painted_box([x + 0.12 * pitch, 0.3 * h, 0.7 * d], [x + 0.88 * pitch, h, d], [236, 118, 26]);
                } else {
                    m.add_painted_box([x + 0.15 * pitch, 0.5 * h, 0.7 * d], [x + 0.85 * pitch, 0.85 * h, 0.85 * d], [150, 156, 162]);
                }
                prims.push(Prim2d::Rect { min: [x + 0.12 * pitch, 0.0], max: [x + 0.88 * pitch, 0.7 * h], fill: false });
            }
        }
        Kind::Smoke => {
            // Base on the ceiling, the grey ring of the smoke inlets, the dome with the
            // test button and the red light beside it.
            let (cx, cy, r) = (w / 2.0, h / 2.0, 0.5 * w.min(h));
            m.add_cylinder([cx, cy, 0.0], 2, r, 0.2 * d, ROUND + 8, WHITE);
            m.add_cylinder([cx, cy, 0.2 * d], 2, 0.94 * r, 0.35 * d, ROUND + 8, [196, 198, 202]);
            m.add_frustum([cx, cy, 0.55 * d], 2, 0.94 * r, 0.72 * r, 0.37 * d, ROUND + 8, WHITE);
            m.add_cylinder([cx, cy, 0.92 * d], 2, 0.3 * r, 0.08 * d, ROUND, [224, 226, 228]);
            m.add_cylinder([cx + 0.5 * r, cy, 0.9 * d], 2, 0.06 * r, 0.04 * d, 8, RED);
            circle(&mut prims, [cx, cy], r);
            circle(&mut prims, [cx, cy], 0.3 * r);
        }
        Kind::EarthLug => {
            // Sealing collar on the wall at the bottom, the round wire straight out of
            // the wall and bent upwards, its green-yellow marking tag.
            let r = 0.08 * w.min(d);
            let (zc, yb) = (0.65 * d, 0.5 * w);
            m.add_cylinder([w / 2.0, yb, 0.0], 2, 0.5 * w, 0.08 * d, ROUND, DARK);
            m.add_cylinder([w / 2.0, yb, 0.08 * d], 2, r, zc - 0.08 * d, ROUND, STAINLESS);
            m.add_cylinder([w / 2.0, yb, zc], 1, r, h - yb, ROUND, STAINLESS);
            m.add_painted_box([w / 2.0 - 2.0 * r, 0.6 * h, zc - r], [w / 2.0 + 2.0 * r, 0.7 * h, d], GREEN_YELLOW);
            circle(&mut prims, [w / 2.0, h - yb], 0.5 * w);
            prims.push(Prim2d::Line { a: [w / 2.0, 0.0], b: [w / 2.0, h - yb] });
        }
    }
    // The shaft and the nozzles: their ends and a point one millimetre further out.
    let mut ends: Vec<[f32; 3]> = shaft.unwrap_or_default().to_vec();
    ends.extend(ports.iter().flat_map(|&(at, dir)| [at, crate::vec3::add(at, dir)]));
    if floor {
        // Upright: the height along y, the front (y 0 of the floor) at z = depth; the
        // front view shows the outline only.
        for v in m.vertices.iter_mut().chain(&mut ends) {
            *v = [v[0], v[2], d - v[1]];
        }
        prims.clear();
    }
    fit(&mut m, [w, h, d], &mut ends);
    prims.insert(0, Prim2d::Rect { min: [0.0, 0.0], max: [w, h], fill: false });
    let out = |e: &[[f32; 3]]| (e[0], crate::vec3::norm(crate::vec3::sub(e[1], e[0])));
    let shaft = shaft.map(|_| {
        let (at, dir) = out(&ends[..2]);
        Shaft { at, dir }
    });
    let pins = p.functions.iter().flat_map(|f| f.pin_list());
    let nozzles = pins.zip(ends[2..].chunks(2)).map(|(pin, e)| {
        let (at, dir) = out(e);
        Nozzle { pin, at, dir }
    });
    Some((Model2d { width: w, height: h, prims, colors: Vec::new() }, m, shaft, nozzles.collect()))
}

/// A room outlet: the frame flush on the wall and, per gang, what is in it.
fn outlet(m: &mut Mesh3d, prims: &mut Vec<Prim2d>, kind: Outlet, [w, h, d]: [f32; 3]) {
    // The cover frame: a flat base and a raised top a little smaller (its bevel).
    let bevel = 0.04 * w.min(h);
    m.add_painted_box([0.0, 0.0, 0.0], [w, h, 0.2 * d], WHITE);
    m.add_painted_box([bevel, bevel, 0.2 * d], [w - bevel, h - bevel, 0.35 * d], WHITE);
    let gangs = match kind {
        Outlet::Socket { gangs, .. } => gangs,
        _ => ((w / h).round() as usize).max(1),
    };
    let cell = w / gangs as f32;
    for g in 0..gangs {
        let (cx, cy) = (cell * (g as f32 + 0.5), h / 2.0);
        let s = 0.8 * cell.min(h);
        // The gap round the insert in the opening of the frame.
        m.add_painted_box([cx - s / 2.0, cy - s / 2.0, 0.3 * d], [cx + s / 2.0, cy + s / 2.0, 0.36 * d], [200, 202, 206]);
        let s = 0.94 * s;
        let inner = |m: &mut Mesh3d, z0: f32, z1: f32, c: [u8; 3]| m.add_painted_box([cx - s / 2.0, cy - s / 2.0, z0], [cx + s / 2.0, cy + s / 2.0, z1], c);
        match kind {
            Outlet::Socket { lid, usb, .. } => {
                // The central plate with the round socket in it: its white rim, the darker
                // floor of the well with the two contact holes and the earthing clips at
                // the top and bottom.
                inner(m, 0.36 * d, 0.45 * d, [230, 232, 234]);
                let r = 0.36 * s;
                let top = if lid { 0.62 * d } else { 0.82 * d };
                m.add_cylinder([cx, cy, 0.45 * d], 2, r, top - 0.45 * d, ROUND + 8, [238, 240, 242]);
                m.add_cylinder([cx, cy, top], 2, 0.86 * r, 0.02 * d, ROUND + 8, [190, 193, 198]);
                for dx in [-0.4 * r, 0.4 * r] {
                    m.add_cylinder([cx + dx, cy, top], 2, 0.085 * r, 0.03 * d, 10, BLACK);
                }
                for sy in [-1.0, 1.0] {
                    let y = cy + sy * 0.78 * r;
                    m.add_painted_box([cx - 0.2 * r, y - 0.07 * r, top], [cx + 0.2 * r, y + 0.07 * r, top + 0.04 * d], STEEL);
                }
                if usb {
                    m.add_painted_box([cx - 0.14 * s, cy - 0.47 * s, 0.45 * d], [cx + 0.14 * s, cy - 0.41 * s, 0.55 * d], BLACK);
                }
                if lid {
                    // The hinged lid over it, with its grip at the bottom.
                    m.add_painted_box([cx - 0.47 * s, cy - 0.47 * s, 0.7 * d], [cx + 0.47 * s, cy + 0.47 * s, 0.96 * d], [224, 226, 228]);
                    m.add_painted_box([cx - 0.2 * s, cy - 0.47 * s, 0.96 * d], [cx + 0.2 * s, cy - 0.4 * s, d], [214, 216, 220]);
                } else {
                    // The child protection shutter and the fixing screw over the well.
                    m.add_cylinder([cx, cy + 0.6 * r, 0.82 * d], 2, 0.05 * s, 0.18 * d, 8, [210, 212, 215]);
                }
                prims.push(Prim2d::Circle { c: [cx, cy], r, fill: false });
            }
            Outlet::Data(ports) => {
                // The cover with the ports, their label fields above them.
                inner(m, 0.36 * d, 0.85 * d, [230, 232, 234]);
                for k in 0..ports {
                    let x = cx + (k as f32 - (ports - 1) as f32 / 2.0) * 0.38 * s;
                    m.add_painted_box([x - 0.13 * s, cy - 0.22 * s, 0.85 * d], [x + 0.13 * s, cy + 0.02 * s, d], [222, 224, 226]);
                    m.add_painted_box([x - 0.1 * s, cy - 0.18 * s, 0.98 * d], [x + 0.1 * s, cy - 0.02 * s, d], BLACK);
                    m.add_painted_box([x - 0.1 * s, cy + 0.12 * s, 0.85 * d], [x + 0.1 * s, cy + 0.2 * s, 0.9 * d], [200, 204, 210]);
                    prims.push(Prim2d::Rect { min: [x - 0.1 * s, h - (cy - 0.02 * s)], max: [x + 0.1 * s, h - (cy - 0.18 * s)], fill: false });
                }
            }
            Outlet::Antenna(n) => {
                inner(m, 0.36 * d, 0.6 * d, [230, 232, 234]);
                for k in 0..n {
                    let x = cx + (k as f32 - (n - 1) as f32 / 2.0) * 0.3 * s;
                    m.add_cylinder([x, cy, 0.6 * d], 2, 0.1 * s, 0.25 * d, ROUND, [214, 216, 218]);
                    m.add_cylinder([x, cy, 0.85 * d], 2, 0.06 * s, 0.15 * d, ROUND, STEEL);
                    prims.push(Prim2d::Circle { c: [x, cy], r: 0.1 * s, fill: false });
                }
            }
            Outlet::Rockers(n) => {
                // Rockers side by side, in two rows from four on; each tilted, its upper
                // half proud of its lower one, with the line between them.
                let (cols, rows) = if n >= 4 { (n.div_ceil(2), 2) } else { (n.max(1), 1) };
                let (rw, rh) = (s / cols as f32, s / rows as f32);
                for k in 0..cols * rows {
                    let (x0, y0) = (cx - s / 2.0 + rw * (k % cols) as f32 + 0.025 * s, cy - s / 2.0 + rh * (k / cols) as f32 + 0.025 * s);
                    let (x1, y1) = (x0 + rw - 0.05 * s, y0 + rh - 0.05 * s);
                    let ym = (y0 + y1) / 2.0;
                    m.add_painted_box([x0, y0, 0.36 * d], [x1, ym, 0.8 * d], [232, 234, 236]);
                    m.add_painted_box([x0, ym, 0.36 * d], [x1, y1, d], [238, 240, 242]);
                    m.add_painted_box([x0 + 0.3 * (x1 - x0), ym - 0.012 * s, 0.8 * d], [x1 - 0.3 * (x1 - x0), ym + 0.012 * s, 0.86 * d], [206, 208, 212]);
                    prims.push(Prim2d::Rect { min: [x0, h - y1], max: [x1, h - y0], fill: false });
                }
            }
            Outlet::Dimmer => {
                // The knob on its plate, with its mark.
                inner(m, 0.36 * d, 0.5 * d, [230, 232, 234]);
                m.add_frustum([cx, cy, 0.5 * d], 2, 0.34 * s, 0.3 * s, 0.45 * d, ROUND + 8, [224, 226, 228]);
                m.add_cylinder([cx, cy, 0.95 * d], 2, 0.26 * s, 0.05 * d, ROUND + 8, [236, 238, 240]);
                m.add_painted_box([cx - 0.015 * s, cy + 0.12 * s, 0.95 * d], [cx + 0.015 * s, cy + 0.26 * s, d], DARK);
                prims.push(Prim2d::Circle { c: [cx, cy], r: 0.34 * s, fill: false });
            }
            Outlet::Glass => {
                m.add_painted_box([0.0, 0.0, 0.35 * d], [w, h, d], BLACK);
                for k in 0..6 {
                    let (x, y) = (cx + (k % 2) as f32 * 0.4 * s - 0.2 * s, cy + (k / 2) as f32 * 0.3 * s - 0.3 * s);
                    m.add_cylinder([x, y, d - 0.05 * d], 2, 0.03 * s, 0.06 * d, 8, LED);
                }
            }
            Outlet::Thermostat => {
                // The display in the upper half, the buttons under it.
                inner(m, 0.36 * d, 0.96 * d, [230, 232, 234]);
                m.add_painted_box([cx - 0.32 * s, cy - 0.02 * s, 0.96 * d], [cx + 0.32 * s, cy + 0.34 * s, d], DISPLAY);
                for dx in [-0.22 * s, 0.0, 0.22 * s] {
                    m.add_painted_box([cx + dx - 0.08 * s, cy - 0.3 * s, 0.96 * d], [cx + dx + 0.08 * s, cy - 0.16 * s, 0.99 * d], [214, 216, 220]);
                }
                prims.push(Prim2d::Rect { min: [cx - 0.32 * s, h - cy - 0.34 * s], max: [cx + 0.32 * s, h - cy + 0.02 * s], fill: false });
            }
            Outlet::Cover => {
                // The blank plate with its screw cap, the cable out of the grommet at its
                // bottom edge.
                inner(m, 0.36 * d, 0.7 * d, [230, 232, 234]);
                m.add_cylinder([cx, cy, 0.7 * d], 2, 0.09 * s, 0.06 * d, ROUND, [216, 218, 222]);
                m.add_cylinder([cx, cy - 0.47 * s, 0.6 * d], 2, 0.1 * s, 0.3 * d, ROUND, [214, 216, 218]);
                m.add_cylinder([cx, cy - 0.47 * s, 0.9 * d], 2, 0.06 * s, 0.1 * d, ROUND, BLACK);
                prims.push(Prim2d::Circle { c: [cx, h - cy + 0.47 * s], r: 0.1 * s, fill: false });
            }
        }
    }
}

/// Housing and fins of an enclosure heater, the grille of its fan and the warning sign.
const HEATER_HOUSING: [u8; 3] = [54, 56, 60];
const HEAT_SINK: [u8; 3] = [184, 188, 194];
const GRILLE: [u8; 3] = [84, 88, 94];
const WARNING: [u8; 3] = [236, 188, 36];
/// Light grey of enclosure accessories and of the white of modular devices.
const RAL_7035: [u8; 3] = [203, 208, 204];
const LIGHT_GREY: [u8; 3] = [226, 228, 230];

/// The stepped body of a DIN rail device: the base with the wire entries in its ends
/// ([`super::base_with_entries`]), the shoulders and the front in the middle up to
/// `front` of the depth, a screw on the step above or below the shoulders at each
/// connection point leaving up or down.
fn din_body(m: &mut Mesh3d, prims: &mut Vec<Prim2d>, p: &Part, [w, h, d]: [f32; 3], c: [u8; 3], front: f32) {
    let points = p.connection_points_or_default().0;
    super::base_with_entries(m, [w, h, 0.6 * d], &points, c);
    m.add_painted_box([0.0, 0.14 * h, 0.6 * d], [w, 0.86 * h, 0.8 * d], c);
    m.add_painted_box([0.02 * w, 0.27 * h, 0.8 * d], [0.98 * w, 0.73 * h, front * d], c);
    prims.push(Prim2d::Rect { min: [0.0, 0.14 * h], max: [w, 0.86 * h], fill: false });
    prims.push(Prim2d::Rect { min: [0.02 * w, 0.27 * h], max: [0.98 * w, 0.73 * h], fill: false });
    for (exit, y) in [(crate::Exit::Up, 0.93 * h), (crate::Exit::Down, 0.07 * h)] {
        let xs: Vec<f32> = points.iter().filter(|c| c.exit == exit).map(|c| c.pos[0]).collect();
        let r = (w / xs.len().max(1) as f32 * 0.3).min(0.05 * h).min(3.0);
        for x in xs {
            m.add_cylinder([x, y, 0.6 * d], 2, r, 0.02 * d, ROUND, STEEL);
            m.add_painted_box([x - 0.8 * r, y - 0.15 * r, 0.6 * d], [x + 0.8 * r, y + 0.15 * r, 0.625 * d], DARK);
            prims.push(Prim2d::Circle { c: [x, h - y], r, fill: false });
        }
    }
}

/// How far a door device stands out of the door (part data `Outside`), `fallback`
/// without; never all of its depth.
fn door_front(p: &Part, fallback: f32) -> f32 {
    p.dimension_mm("Outside").filter(|o| *o > 0.0).unwrap_or(fallback).min(0.8 * p.depth)
}

/// Chrome of bezels and the black of holders and housings of door devices.
const CHROME: [u8; 3] = [196, 200, 206];
const HOLDER: [u8; 3] = [44, 46, 50];

/// A thin bar on a front from `a` to `b` (x, y), `t` wide, from `z0` to `z1`: the ticks
/// and pointer of a dial, the strokes of letters.
#[allow(clippy::too_many_arguments)]
fn bar(m: &mut Mesh3d, a: [f32; 2], b: [f32; 2], t: f32, z0: f32, z1: f32, c: [u8; 3]) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = (dx * dx + dy * dy).sqrt();
    if len <= 0.0 {
        return;
    }
    let (nx, ny) = (-dy / len * t / 2.0, dx / len * t / 2.0);
    let first = m.vertices.len();
    m.add_painted_box([0.0, 0.0, z0], [1.0, 1.0, z1], c);
    for v in &mut m.vertices[first..] {
        let (along, across) = (v[0], 2.0 * v[1] - 1.0);
        v[0] = a[0] + dx * along + nx * across;
        v[1] = a[1] + dy * along + ny * across;
    }
}

/// The unit of a meter as strokes, `s` high with its middle at `c`: V or A.
fn unit_letter(m: &mut Mesh3d, volts: bool, c: [f32; 2], s: f32, z: f32, t: f32, color: [u8; 3]) {
    let (x, y) = (c[0], c[1]);
    let (bottom, top) = (y - s / 2.0, y + s / 2.0);
    if volts {
        bar(m, [x - 0.35 * s, top], [x, bottom], t, z, z + 0.01, color);
        bar(m, [x, bottom], [x + 0.35 * s, top], t, z, z + 0.01, color);
    } else {
        bar(m, [x - 0.35 * s, bottom], [x, top], t, z, z + 0.01, color);
        bar(m, [x, top], [x + 0.35 * s, bottom], t, z, z + 0.01, color);
        bar(m, [x - 0.18 * s, y - 0.1 * s], [x + 0.18 * s, y - 0.1 * s], t, z, z + 0.01, color);
    }
}

/// A 22 mm door device (x across, y up, z out of the door): behind the door (up to
/// `d - out`) the contact or lamp block with its screws at the back and the black
/// holder against the door; in front of it the chrome bezel and what is in it.
fn door22(m: &mut Mesh3d, prims: &mut Vec<Prim2d>, front: Door22, [w, h, d]: [f32; 3], out: f32) {
    let b = d - out;
    let (cx, cy) = (w / 2.0, h / 2.0);
    let r = 0.5 * w.min(h);
    // Behind the door: the block with its two terminal screws at the back, the holder.
    let block = if matches!(front, Door22::Lamp(_) | Door22::Buzzer) { [206, 208, 212] } else { [226, 228, 230] };
    m.add_painted_box([0.18 * w, 0.12 * h, 0.06 * b], [0.82 * w, 0.88 * h, 0.72 * b], block);
    for y in [0.25 * h, 0.75 * h] {
        m.add_cylinder([cx, y, 0.0], 2, 0.1 * w, 0.06 * b, ROUND, STEEL);
    }
    m.add_painted_box([0.08 * w, 0.08 * h, 0.72 * b], [0.92 * w, 0.92 * h, b], HOLDER);
    // In front of the door.
    let ring = if front == Door22::Buzzer { HOLDER } else { CHROME };
    match front {
        Door22::Mushroom => {
            // The collar, the mushroom over it and its dome.
            m.add_cylinder([cx, cy, b], 2, 0.36 * w, 0.35 * out, ROUND + 8, [214, 190, 40]);
            m.add_cylinder([cx, cy, b + 0.35 * out], 2, r, 0.3 * out, ROUND + 8, [204, 38, 34]);
            m.add_frustum([cx, cy, b + 0.65 * out], 2, r, 0.62 * r, 0.35 * out, ROUND + 8, [204, 38, 34]);
        }
        _ => {
            let k = match front {
                Door22::Lamp(_) => 0.3,
                Door22::Selector | Door22::Key => 0.35,
                _ => 0.45,
            };
            m.add_cylinder([cx, cy, b], 2, r, k * out, ROUND + 8, ring);
            let z = b + k * out;
            let rest = d - z;
            match front {
                Door22::Lamp(c) => {
                    // The lens, lighter towards its middle.
                    let light = c.map(|v| (v as f32 + 0.45 * (255.0 - v as f32)) as u8);
                    m.add_frustum([cx, cy, z], 2, 0.78 * r, 0.7 * r, 0.85 * rest, ROUND + 8, c);
                    m.add_cylinder([cx, cy, z + 0.85 * rest], 2, 0.45 * r, 0.15 * rest, ROUND + 8, light);
                }
                Door22::Button(c) => {
                    m.add_cylinder([cx, cy, z - 0.2 * out], 2, 0.76 * r, 0.2 * out + rest, ROUND + 8, c);
                }
                Door22::Selector => {
                    // The black knob, its lever across it with the white mark.
                    m.add_cylinder([cx, cy, z], 2, 0.74 * r, 0.4 * rest, ROUND + 8, BLACK);
                    m.add_painted_box([cx - 0.16 * r, cy - 0.74 * r, z], [cx + 0.16 * r, cy + 0.74 * r, d], BLACK);
                    m.add_painted_box([cx - 0.04 * r, cy + 0.3 * r, z], [cx + 0.04 * r, cy + 0.7 * r, d + 0.01], WHITE);
                }
                Door22::Key => {
                    // The lock with its keyway, the key in it.
                    m.add_cylinder([cx, cy, z], 2, 0.62 * r, 0.35 * rest, ROUND + 8, CHROME);
                    m.add_painted_box([cx - 0.05 * r, cy - 0.3 * r, z + 0.35 * rest], [cx + 0.05 * r, cy + 0.3 * r, z + 0.36 * rest], DARK);
                    m.add_painted_box([cx - 0.04 * r, cy - 0.22 * r, z], [cx + 0.04 * r, cy + 0.22 * r, z + 0.6 * rest], BRASS);
                    m.add_painted_box([cx - 0.05 * r, cy - 0.5 * r, z + 0.6 * rest], [cx + 0.05 * r, cy + 0.5 * r, d], BRASS);
                }
                Door22::Buzzer => {
                    // The dome with the ring of sound holes and the one in its middle.
                    m.add_frustum([cx, cy, z], 2, 0.86 * r, 0.7 * r, rest, ROUND + 8, BLACK);
                    for k in 0..8 {
                        let a = k as f32 / 8.0 * std::f32::consts::TAU;
                        m.add_cylinder([cx + 0.4 * r * a.cos(), cy + 0.4 * r * a.sin(), d - 0.02 * rest], 2, 0.07 * r, 0.03 * rest, 8, DARK);
                    }
                    m.add_cylinder([cx, cy, d - 0.02 * rest], 2, 0.1 * r, 0.03 * rest, 8, DARK);
                }
                Door22::Mushroom => {}
            }
        }
    }
    prims.push(Prim2d::Circle { c: [cx, h - cy], r, fill: false });
    prims.push(Prim2d::Circle { c: [cx, h - cy], r: 0.75 * r, fill: front == Door22::Mushroom });
}

/// A switchboard meter (x across, y up, z out of the door): behind the door its black
/// housing with the stud terminals (analog) or the plug-in terminal block (digital) at
/// the back; in front of the door the black frame round the window with the dial, its
/// scale, the red mark and the pointer, or the display with the red digits.
fn meter(m: &mut Mesh3d, prims: &mut Vec<Prim2d>, digital: bool, volts: bool, [w, h, d]: [f32; 3], out: f32) {
    let b = d - out;
    let (cx, cy) = (w / 2.0, h / 2.0);
    m.add_painted_box([0.05 * w, 0.05 * h, 0.12 * b], [0.95 * w, 0.95 * h, b], HOLDER);
    if digital {
        m.add_painted_box([0.15 * w, 0.1 * h, 0.0], [0.85 * w, 0.32 * h, 0.12 * b], [60, 150, 72]);
        for k in 0..4 {
            let x = 0.24 * w + k as f32 * 0.173 * w;
            m.add_cylinder([x, 0.21 * h, 0.0], 2, 0.03 * w, 0.02 * b, 10, STEEL);
        }
    } else {
        for x in [0.3 * w, 0.7 * w] {
            m.add_cylinder([x, cy, 0.0], 2, 0.03 * w, 0.12 * b, 10, BRASS);
            m.add_cylinder([x, cy, 0.04 * b], 2, 0.06 * w, 0.04 * b, 6, STEEL);
        }
    }
    // The frame: its plate against the door and the rim round the window.
    let (z0, z1) = (b, b + 0.4 * out);
    let i = 0.07 * w.min(h);
    m.add_painted_box([0.0, 0.0, z0], [w, h, z1], HOLDER);
    for (lo, hi) in [([0.0, 0.0], [w, i]), ([0.0, h - i], [w, h]), ([0.0, i], [i, h - i]), ([w - i, i], [w, h - i])] {
        m.add_painted_box([lo[0], lo[1], z1], [hi[0], hi[1], d], HOLDER);
    }
    let face = z1 + 0.05 * out;
    let top = face + 0.02 * out;
    prims.push(Prim2d::Rect { min: [i, i], max: [w - i, h - i], fill: false });
    if digital {
        // The window of the display with four red digits (230.4 V, 86.4 A), the unit
        // beside them and the buttons under them.
        m.add_painted_box([i, i, z1], [w - i, h - i, face], [32, 34, 38]);
        m.add_painted_box([0.12 * w, 0.42 * h, face], [0.88 * w, 0.8 * h, top], [18, 18, 20]);
        let digits: [u8; 4] = if volts { [2, 3, 0, 4] } else { [10, 8, 6, 4] };
        let (dw, dh) = (0.13 * w, 0.28 * h);
        let t = 0.025 * h.min(w);
        let red = [255, 64, 40];
        for (k, digit) in digits.into_iter().enumerate() {
            let x0 = 0.15 * w + k as f32 * 0.155 * w;
            let y0 = 0.47 * h;
            seven_segments(m, digit, [x0, y0], [dw, dh], t, top, red);
            if k == 2 {
                m.add_painted_box([x0 + dw + 0.25 * t, y0, top], [x0 + dw + 1.25 * t, y0 + t, top + 0.01], red);
            }
        }
        unit_letter(m, volts, [0.8 * w, 0.32 * h], 0.1 * h, face, 0.018 * h, WHITE);
        for k in 0..3 {
            let x = 0.2 * w + k as f32 * 0.18 * w;
            m.add_painted_box([x, 0.14 * h, face], [x + 0.12 * w, 0.22 * h, top + 0.03 * out], [120, 124, 130]);
        }
        prims.push(Prim2d::Rect { min: [0.12 * w, 0.2 * h], max: [0.88 * w, 0.58 * h], fill: false });
    } else {
        // The white dial, the scale of 90 degrees round the pivot at the bottom with a
        // long tick at every fifth, the red mark at the rated value, the pointer at three
        // quarters, the unit under the scale.
        m.add_painted_box([i, i, z1], [w - i, h - i, face], [244, 244, 238]);
        let pivot = [cx, 0.2 * h];
        let radius = 0.6 * h.min(w);
        let at = |f: f32, r: f32| {
            let a = (-45.0f32 + 90.0 * f).to_radians();
            [pivot[0] + r * a.sin(), pivot[1] + r * a.cos()]
        };
        let t = 0.012 * w.min(h);
        for k in 0..=20 {
            let f = k as f32 / 20.0;
            let long = if k % 5 == 0 { 0.13 } else { 0.07 };
            bar(m, at(f, radius * (1.0 - long)), at(f, radius), t, face, face + 0.01, BLACK);
        }
        bar(m, at(0.8, radius * 1.02), at(0.8, radius * 1.1), 3.0 * t, face, face + 0.01, [204, 38, 34]);
        bar(m, pivot, at(0.72, radius * 0.98), 1.4 * t, top, top + 0.02 * out, BLACK);
        m.add_cylinder([pivot[0], pivot[1], face], 2, 0.05 * w, top + 0.03 * out - face, 12, BLACK);
        unit_letter(m, volts, [cx, 0.45 * h], 0.1 * h, face, 1.6 * t, BLACK);
        prims.push(Prim2d::Circle { c: [pivot[0], h - pivot[1]], r: 0.02 * w, fill: true });
    }
}

/// Digit `n` (0 - 9; 10 for a blank) of a seven-segment display at `o` (its bottom left),
/// `size` wide and high, the segments `t` thick.
fn seven_segments(m: &mut Mesh3d, n: u8, o: [f32; 2], [dw, dh]: [f32; 2], t: f32, z: f32, c: [u8; 3]) {
    // Segments a - g of the digits (top, top right, bottom right, bottom, bottom left,
    // top left, middle).
    const ON: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];
    let Some(&bits) = ON.get(n as usize) else { return };
    let [x, y] = o;
    let half = dh / 2.0;
    let segments = [
        ([x + t, y + dh - t], [x + dw - t, y + dh]),
        ([x + dw - t, y + half], [x + dw, y + dh - t]),
        ([x + dw - t, y + t], [x + dw, y + half]),
        ([x + t, y], [x + dw - t, y + t]),
        ([x, y + t], [x + t, y + half]),
        ([x, y + half], [x + t, y + dh - t]),
        ([x + t, y + half - t / 2.0], [x + dw - t, y + half + t / 2.0]),
    ];
    for (k, (lo, hi)) in segments.into_iter().enumerate() {
        if bits >> k & 1 == 1 {
            m.add_painted_box([lo[0], lo[1], z], [hi[0], hi[1], z + 0.01], c);
        }
    }
}

/// The nozzles at both ends of a pipe along x (see [`pipe_along_x`]).
fn along_x(w: f32, yc: f32, zc: f32) -> Vec<([f32; 3], [f32; 3])> {
    vec![([0.0, yc, zc], [-1.0, 0.0, 0.0]), ([w, yc, zc], [1.0, 0.0, 0.0])]
}

/// Stretches the mesh to fill the box from the origin to `size` exactly, and `points`
/// with it.
fn fit(m: &mut Mesh3d, size: [f32; 3], points: &mut [[f32; 3]]) {
    let (lo, hi) = m.bounds();
    for v in m.vertices.iter_mut().chain(points) {
        for k in 0..3 {
            let span = hi[k] - lo[k];
            v[k] = if span > 0.0 { (v[k] - lo[k]) / span * size[k] } else { 0.0 };
        }
    }
}

/// A pipe along the wall over the whole width at height `yc` and `zc` out of the wall,
/// held by two brackets.
fn pipe_along_x(m: &mut Mesh3d, w: f32, yc: f32, zc: f32, r: f32, c: [u8; 3]) {
    for x in [0.1 * w, 0.82 * w] {
        m.add_painted_box([x, yc - 0.6 * r, 0.0], [x + 0.08 * w, yc + 0.6 * r, zc], DARK);
    }
    m.add_cylinder([0.0, yc, zc], 0, r, w, ROUND, c);
}

mod brands;

#[cfg(test)]
mod tests;
