//! PLC overview: inputs / outputs per card, addressing from the card's start byte and
//! symbol table exchange with PLC programming tools (CSV: name, data type, address,
//! comment; IEC 61131-3 global variables; Siemens TIA Portal tag tables; Rockwell
//! Studio 5000 tags). The hardware (stations, racks, buses) is in `plc_hw`.

use crate::charset::{Changed, Charset, Names};
use crate::model::*;
use crate::netlist::{pin_designation, Netlist};
use crate::symbols::{Func, SymbolDef};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A PLC input or output placed in the schematic.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub page: usize,
    pub sym: usize,
    pub id: u64,
    pub card: String,
    pub address: String,
    pub input: bool,
    pub analog_type: Option<String>,
    pub data_type: String,
    /// DI, DO, AI, AO, or two of them for a multi-function point (`DI/DO`, E-10-013); empty: none given.
    pub signal_type: String,
    /// E.g. `4-20 mA` (E-10-011).
    pub signal_range: String,
    pub channel: String,
    pub terminal: String,
    pub function_text: String,
    /// Devices connected to the point.
    pub connected: String,
    pub location: String,
    /// Channel within a complete module symbol; absent for legacy single points.
    pub channel_index: Option<usize>,
    /// The symbolic address entered (E-10-036).
    pub symbolic: String,
    /// The symbolic address target tracking determined (E-10-037, E-10-038); empty while
    /// `project.plc_symbolic_automatic` is off.
    pub determined: String,
    /// The user-defined data type the symbolic address is in (E-10-039): its name and its data type.
    pub udt_name: String,
    pub udt_type: String,
    pub direction: Option<bool>,
    /// Function definition group (E-10-175): a supply point has no direction and no address.
    pub group: crate::model::plc_hw::PointGroup,
    /// Index of the subdevice of the card the point belongs to (E-10-157); 0: the card itself.
    pub subdevice: u8,
    /// A point of a safety controller (E-10-020): signal type `F-DI` / `F-DO` or `plc.fail_safe`.
    pub fail_safe: bool,
    /// The active point of a safety channel pair (`plc.active_channel`).
    pub active: bool,
}

impl Point {
    /// The symbolic address shown: the one entered, else the one determined (E-10-036).
    pub fn shown_symbolic(&self) -> &str {
        Some(self.symbolic.trim()).filter(|s| !s.is_empty()).unwrap_or(self.determined.trim())
    }

    /// The symbolic address the PLC program uses: the one shown after the name of the user-defined data type it is in
    /// (E-10-039), e.g. `Motor1.Start`; empty for a point without a symbolic address.
    pub fn full_symbolic(&self) -> String {
        match (self.udt_name.trim(), self.shown_symbolic()) {
            ("", symbolic) | (_, symbolic @ "") => symbolic.to_string(),
            (udt, symbolic) => format!("{udt}.{symbolic}"),
        }
    }

    pub fn io_kind(&self) -> &'static str {
        match self.group {
            crate::model::plc_hw::PointGroup::PowerSupply => return "PS",
            crate::model::plc_hw::PointGroup::CardSupply => return "CS",
            _ => {}
        }
        let functions = crate::model::plc_hw::signal_functions(&self.signal_type);
        if functions.len() > 1 {
            // In either order (`DO/DI`).
            return MULTI_KINDS.iter().find(|(f, _)| f.iter().all(|f| functions.contains(f))).map_or("IO", |(_, k)| k);
        }
        if self.direction.is_none() { return "IO"; }
        match (self.analog_type.is_some(), self.input) {
            (true, true) => "AI", (true, false) => "AO",
            (false, true) => "DI", (false, false) => "DO",
        }
    }
}

/// The kinds of the multi-function points of two functions (E-10-013): input and analog of each.
const MULTI_KINDS: [([(bool, bool); 2], &str); 2] = [([(true, false), (false, false)], "DI/DO"), ([(true, true), (false, true)], "AI/AO")];

/// The channel data of a PLC point (F10.2): channel designation, signal type, signal range and data type.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChannelData {
    pub channel: String,
    pub signal_type: String,
    pub signal_range: String,
    pub data_type: String,
}

impl ChannelData {
    /// Fills what is empty from `other`.
    fn or(mut self, other: ChannelData) -> ChannelData {
        for (own, other) in [(&mut self.channel, other.channel), (&mut self.signal_type, other.signal_type), (&mut self.signal_range, other.signal_range), (&mut self.data_type, other.data_type)] {
            if own.trim().is_empty() {
                *own = other;
            }
        }
        self
    }

    fn of_template(t: &crate::parts::FunctionTemplate) -> ChannelData {
        ChannelData { channel: t.channel.clone(), signal_type: t.signal_type.clone(), signal_range: t.signal_range.clone(), data_type: t.data_type.clone() }
    }

    fn of_kept(p: &crate::model::plc_hw::CardPoint) -> ChannelData {
        ChannelData { channel: p.channel.clone(), signal_type: p.signal_type.clone(), signal_range: p.signal_range.clone(), data_type: p.data_type.clone() }
    }
}

/// The function templates of the cards' parts by the points they fill (F10.2), paired once per card.
#[derive(Default)]
pub(crate) struct Templates(HashMap<String, Vec<(crate::parts::PlacedFn, crate::parts::FunctionTemplate)>>);

impl Templates {
    /// The template the point `id` (the channel `channel` of a module symbol) of `card` fills.
    pub(crate) fn of(&mut self, prj: &Project, card: &str, id: u64, channel: Option<usize>) -> Option<&crate::parts::FunctionTemplate> {
        let pairs = self.0.entry(card.to_string()).or_insert_with(|| {
            if prj.devices.get(card).is_some_and(|d| !d.parts.is_empty()) { crate::parts::pair_templates(prj, None, card).pairs } else { Vec::new() }
        });
        pairs.iter().find(|(f, _)| f.id == id && f.channel == channel).map(|(_, t)| t)
    }
}

/// The channel data of a single PLC point: its own values, else those of the point its card keeps with the
/// designation `terminal`, else those of the function template of the card's part it fills.
pub fn channel_data(prj: &Project, s: &SymbolInst, terminal: &str, template: Option<&crate::parts::FunctionTemplate>) -> ChannelData {
    let own = |key: &str| s.own(prj, key).map(|v| v.trim().to_string()).unwrap_or_default();
    let mut data = ChannelData { channel: own("plc.channel_designation"), signal_type: own("plc.signal_type"), signal_range: own("plc.signal_range"), data_type: own("plc.data_type") };
    if let Some(kept) = kept_point(prj, &s.tag, terminal) {
        data = data.or(ChannelData::of_kept(kept));
    }
    match template {
        Some(t) => data.or(ChannelData::of_template(t)),
        None => data,
    }
}

/// A signal type of a safety controller (`F-DI`, `F-DO`, E-10-020).
pub fn safety_signal(signal_type: &str) -> bool {
    signal_type.split('/').any(|t| t.trim().to_ascii_uppercase().starts_with("F-"))
}

/// Gives the supply points without a channel designation of their own the channel they feed (E-10-076, E-10-155):
/// that of the nearest I/O point of their card above them on their page (the help gives no distances).
fn supply_channels(prj: &Project, v: &mut [Point], supplies: &[usize]) {
    let at = |p: &Point| prj.pages[p.page].symbols[p.sym].pos;
    for &i in supplies {
        let (s, pos) = (&v[i], at(&v[i]));
        let fed = v.iter()
            .filter(|p| p.page == s.page && p.card == s.card && p.group == crate::model::plc_hw::PointGroup::Io && !p.channel.is_empty())
            .map(|p| (at(p), p))
            .filter(|(q, _)| q.y < pos.y - 1e-3)
            .min_by(|a, b| a.0.dist(pos).total_cmp(&b.0.dist(pos)))
            .map(|(_, p)| p.channel.clone());
        if let Some(channel) = fed {
            v[i].channel = channel;
        }
    }
}

/// The safety channel pairs (E-10-020): the fail-safe single points of a card that share a channel designation,
/// by card and designation. One of a pair is to be the active one.
pub fn safety_pairs(points: &[Point]) -> BTreeMap<(String, String), Vec<&Point>> {
    let mut by: BTreeMap<(String, String), Vec<&Point>> = BTreeMap::new();
    for p in points.iter().filter(|p| p.fail_safe && p.channel_index.is_none() && p.direction.is_some() && !p.channel.trim().is_empty()) {
        by.entry((p.card.clone(), p.channel.trim().to_string())).or_default().push(p);
    }
    by.retain(|_, v| v.len() > 1);
    by
}

/// The point the card `card` keeps with the designation `designation` (F10.2).
pub fn kept_point<'a>(prj: &'a Project, card: &str, designation: &str) -> Option<&'a crate::model::plc_hw::CardPoint> {
    let designation = designation.trim();
    prj.plc_cards.get(card)?.points.iter().find(|p| !designation.is_empty() && p.designation.trim() == designation)
}

/// The points cards keep that no placed point of their card has the designation of (F10.2): card and point, by card.
pub fn unplaced_points(prj: &Project) -> Vec<(&str, &crate::model::plc_hw::CardPoint)> {
    if prj.plc_cards.values().all(|c| c.points.is_empty()) {
        return Vec::new();
    }
    let symbols = prj.symbol_table();
    let mut placed: HashSet<(&str, &str)> = HashSet::new();
    for s in prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| prj.plc_cards.get(&s.tag).is_some_and(|c| !c.points.is_empty()) && is_plc(&symbols, s)) {
        placed.extend(s.pins.iter().map(|pin| (s.tag.as_str(), pin.trim())));
    }
    let mut out: Vec<(&str, &crate::model::plc_hw::CardPoint)> = prj.plc_cards.iter()
        .flat_map(|(card, c)| c.points.iter().map(move |p| (card.as_str(), p)))
        .filter(|(card, p)| !placed.contains(&(*card, p.designation.trim())))
        .collect();
    out.sort_by(|a, b| natural_cmp(a.0, b.0).then_with(|| natural_cmp(&a.1.designation, &b.1.designation)));
    out
}

/// The function definition group of a single PLC point (`plc.function_group`).
pub fn point_group(prj: &Project, s: &SymbolInst) -> crate::model::plc_hw::PointGroup {
    s.own(prj, "plc.function_group").map_or_else(Default::default, |v| crate::model::plc_hw::PointGroup::of(&v))
}

/// The subdevice a single PLC point names (`plc.subdevice`, E-10-157); 0: none.
pub fn point_subdevice(prj: &Project, s: &SymbolInst) -> u8 {
    s.own(prj, "plc.subdevice").and_then(|v| v.trim().parse().ok()).unwrap_or(0)
}

/// The subdevice whose own start byte a single PLC point counts from; 0: it counts with the points of its card,
/// as one of a subdevice without a start byte and one whose address names the slot (Rockwell) do.
pub(crate) fn counted_subdevice(prj: &Project, s: &SymbolInst, input: bool) -> u8 {
    let sub = point_subdevice(prj, s);
    let own = prj.plc_cards.get(&s.tag).and_then(|c| c.subdevices.iter().find(|d| d.index == sub)).and_then(|d| if input { d.input_start } else { d.output_start });
    if own.is_some() && crate::plc_hw::scheme_of(prj, &s.tag) != crate::plc_hw::Scheme::Rockwell { sub } else { 0 }
}

/// Takes the address of a supply point away, which has none; tells whether it had one.
pub fn clear_supply_address(prj: &mut Project, page: usize, sym: usize) -> bool {
    let s = &prj.pages[page].symbols[sym];
    let addressed = crate::plc_hw::parse_address(&s.label).is_some() || word_address(&s.label);
    if !addressed || !point_group(prj, s).is_supply() {
        return false;
    }
    prj.pages[page].symbols[sym].label = String::new();
    true
}

/// A PLC point or module symbol (not an overview or graphic of one).
pub fn is_plc(symbols: &crate::symlib::Symbols, s: &SymbolInst) -> bool {
    symbols.get(&s.sym).is_some_and(|d|s.func(&d)==Func::Plc || !d.plc_channels.is_empty() && !matches!(s.func(&d),Func::Overview|Func::Graphic))
}

/// Prefix, byte and bit of an address.
pub type AddressKey = (String, u32, u32);

/// Address sort key: prefix, byte, bit (`I1.7` → ('I', 1, 7)). Rockwell addresses
/// keep module and direction in the prefix (`Local:3:I.Data.5` → ("LOCAL:3:I", 0, 5)).
pub fn address_key(addr: &str) -> AddressKey {
    let a = addr.trim().trim_start_matches('%').to_uppercase();
    if let Some(r) = crate::plc_hw::parse_address(&a).filter(|r| r.slot.is_some()) {
        let prefix = a.split('.').next().unwrap_or_default().to_string();
        return (prefix, r.byte, r.bit);
    }
    let prefix: String = a.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let rest = &a[prefix.len()..];
    let (byte, bit) = rest.split_once('.').unwrap_or((rest, "0"));
    match (byte.parse(), bit.parse()) {
        (Ok(byte), Ok(bit)) => (prefix, byte, bit),
        // Not a byte.bit address: only the same text is the same address.
        _ => (a, u32::MAX, 0),
    }
}

/// Tags of all PLC cards.
pub fn cards(prj: &Project) -> Vec<String> {
    let symbols = prj.symbol_table();
    let mut v: Vec<String> =
        prj.pages.iter().flat_map(|p| p.symbols.iter()).filter(|s| is_plc(&symbols, s) && !s.tag.is_empty()).map(|s| s.tag.clone()).collect();
    v.extend(prj.plc_cards.keys().cloned());
    v.sort_by(|a, b| natural_cmp(a, b));
    v.dedup();
    v
}

/// Page and symbol index of a pin.
type PinAt = (usize, usize);

/// Targets listed per PLC point; further ones are counted.
const MAX_TARGETS: usize = 20;

/// Logical PLC points, preferring their electrical representation. With the fallback setting a point target tracking
/// determined nothing for is determined its address (E-10-038).
pub fn points(prj:&Project,nl:&Netlist)->Vec<Point> {
    let mut points=channels::logical_points(prj,representations(prj,nl));
    if tracking(prj) && crate::settings::get_bool(prj,crate::settings::PLC_SYMBOLIC_FALLBACK) {
        for p in points.iter_mut().filter(|p|p.determined.is_empty() && p.direction.is_some()) {p.determined=p.address.trim().to_string();}
    }
    points
}

/// Every authored graphical representation, retaining its own stored fields.
pub fn representations(prj: &Project, nl: &Netlist) -> Vec<Point> {
    let symbols = prj.symbol_table();
    let mut v = Vec::new();
    // Designations of the pins of each net, built once (nets of potentials can have
    // thousands of pins on large projects).
    let mut by_net: HashMap<usize, Vec<(String, PinAt)>> = HashMap::new();
    let mut templates = Templates::default();
    let tracking = tracking(prj);
    let mut untyped_supplies = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        if !prj.analysed(pg) {
            continue;
        }
        for (si, s) in pg.symbols.iter().enumerate() {
            let Some(def) = symbols.get(&s.sym).filter(|_|is_plc(&symbols,s)) else { continue };
            if !def.plc_channels.is_empty() {
                v.extend(channels::points(prj,nl,pi,si,&def,&symbols,&mut by_net,&mut templates,tracking));
                continue;
            }
            let channel = def.plc_channel.as_ref();
            let analog = channel.and_then(|c| c.analog.as_ref());
            let signal_pin = channel.and_then(|c| c.signal_terminal()).and_then(|pin| def.pins.iter().position(|p| p.label == pin)).unwrap_or(0);
            let connected = nl
                .pin_net
                .get(&(s.id, signal_pin))
                .map(|&n| {
                    let list = by_net.entry(n).or_insert_with(|| {
                        let mut t: Vec<(String, PinAt)> = nl.nets[n].pins.iter().map(|p| (pin_designation(prj, *p), (p.page, p.sym))).collect();
                        t.sort_by(|a, b| natural_cmp(&a.0, &b.0));
                        t
                    });
                    let mut shown: Vec<&str> = Vec::new();
                    let mut more = 0;
                    let mut last = "";
                    for (d, _) in list.iter().filter(|(_, at)| *at != (pi, si)) {
                        if d == last {
                            continue;
                        }
                        last = d;
                        if shown.len() < MAX_TARGETS {
                            shown.push(d);
                        } else {
                            more += 1;
                        }
                    }
                    let mut text = shown.join(", ");
                    if more > 0 {
                        text.push_str(&format!(", … (+{more})"));
                    }
                    text
                })
                .unwrap_or_default();
            let analog_type = analog.map(|a| a.data_type.clone()).or_else(|| def.analog_input().map(|_| word_type(&s.label)));
            let input = channel.map(|c| c.input).or_else(|| def.digital_input()).or_else(|| def.analog_input()).unwrap_or(false);
            let group = point_group(prj, s);
            let terminal = s.pins.get(signal_pin).cloned().unwrap_or_default();
            let data = channel_data(prj, s, &terminal, templates.of(prj, &s.tag, s.id, None));
            // The exports write the type of an analog point: the one chosen for it, as for a channel of a module.
            let chosen = Some(&data.data_type).filter(|t| !t.is_empty() && !t.eq_ignore_ascii_case("BOOL"));
            let analog_type = analog_type.map(|t| chosen.cloned().unwrap_or(t));
            let flag = |key: &str| s.own(prj, key).is_some_and(|v| v.trim() == "true");
            let text = |key: &str| s.own(prj, key).map(|v| v.trim().to_string()).unwrap_or_default();
            let fail_safe = safety_signal(&data.signal_type) || flag("plc.fail_safe");
            if group == crate::model::plc_hw::PointGroup::PowerSupply && data.channel.is_empty() {
                untyped_supplies.push(v.len());
            }
            v.push(Point {
                page: pi,
                sym: si,
                id: s.id,
                card: s.tag.clone(),
                address: s.label.clone(),
                input,
                data_type: Some(data.data_type).filter(|t| !t.is_empty()).or_else(|| analog_type.clone()).unwrap_or_else(|| "Bool".into()),
                analog_type,
                signal_type: data.signal_type,
                signal_range: data.signal_range,
                channel: Some(data.channel).filter(|c| !c.is_empty()).or_else(|| def.plc_channel.as_ref().map(|c| c.designation.clone())).unwrap_or_default(),
                terminal,
                function_text: crate::text::function_text(prj, pi, s).replace('\n', " "),
                connected,
                location: crate::frame::reference(prj, pi, s.pos),
                channel_index: None,
                symbolic: s.own(prj, "plc.symbolic").map(|v| v.into_owned()).unwrap_or_default(),
                // A supply point leads to whatever is on its supply.
                determined: if tracking && !group.is_supply() { determine(prj, nl, &symbols, pi, si, signal_pin, def.digital_input().or_else(|| def.analog_input())) } else { String::new() },
                udt_name: text("plc.udt_name"),
                udt_type: text("plc.udt_type"),
                direction: (!group.is_supply()).then_some(input),
                group,
                subdevice: point_subdevice(prj, s),
                fail_safe,
                active: flag("plc.active_channel"),
            });
        }
    }
    supply_channels(prj, &mut v, &untyped_supplies);
    v.sort_by(|a, b| natural_cmp(&a.card, &b.card).then_with(|| address_key(&a.address).cmp(&address_key(&b.address))));
    v
}

/// Whether PLC points are determined a symbolic address by target tracking (E-10-037).
fn tracking(prj: &Project) -> bool {
    crate::settings::get_bool(prj, crate::settings::PLC_SYMBOLIC_AUTOMATIC)
}

/// The symbolic address target tracking determines for the point `(pi, si)` with its signal at the connection point
/// `pin`: the tag of the device it leads to through terminals and plugs (E-10-037), else that of the last terminal
/// or plug it reaches; empty for a point without sensor / actuator search (E-10-038). `input`: its direction, None for
/// one that has none, which takes any device.
fn determine(prj: &Project, nl: &Netlist, symbols: &crate::symlib::Symbols, pi: usize, si: usize, pin: usize, input: Option<bool>) -> String {
    let s = &prj.pages[pi].symbols[si];
    if s.own(prj, "plc.no_target_search").is_some_and(|v| v.trim() == "true") {
        return String::new();
    }
    let alike = input.is_none() || crate::settings::get_bool(prj, crate::settings::PLC_TARGETS_ALIKE);
    let (mut devices, mut passed) = (Vec::new(), Vec::new());
    if let Some(&net) = nl.pin_net.get(&(s.id, pin)) {
        for p in nl.nets[net].pins.iter().filter(|p| (p.page, p.sym) != (pi, si)) {
            let o = &prj.pages[p.page].symbols[p.sym];
            let Some(def) = symbols.get(&o.sym) else { continue };
            match o.func(&def) {
                Func::Main { .. } | Func::Aux(_) | Func::Auxiliary | Func::Connection if !o.tag.trim().is_empty() => {
                    if alike || target_input(prj, o, &def).is_none_or(|i| Some(i) == input) {
                        devices.push(o.tag.trim().to_string());
                    }
                }
                Func::Terminal => passed.push(format!("{}:{}", o.tag, prj.terminal_key(o))),
                Func::Plug(_) => passed.push(format!("{}:{}", o.tag, o.label)),
                _ => {}
            }
        }
    }
    // The bridged netlist joins the sides of terminals, so the order they are reached in is not known: the last in
    // natural order stands for the last one reached.
    devices.into_iter().min_by(|a, b| natural_cmp(a, b)).or_else(|| passed.into_iter().max_by(|a, b| natural_cmp(a, b))).unwrap_or_default()
}

/// The classes of [`crate::letter_codes::CLASSES`] that give a signal, the targets of inputs.
const SENSORS: &[&str] = &["manual_switch", "position_switch", "temperature_sensor", "pressure_sensor", "level_sensor", "flow_sensor", "sensor", "smoke_detector"];
/// Those that take one, the targets of outputs.
const ACTUATORS: &[&str] = &[
    "relay", "contactor", "signal_lamp", "acoustic_signal", "motor", "linear_motor", "fan", "solenoid", "brake", "clutch", "valve", "heater", "luminaire",
];

/// Whether the function `s` is a target of inputs (a sensor, a contact) or of outputs (an actuator, a coil); None for
/// one that may be either, such as a drive or a device without a class.
fn target_input(prj: &Project, s: &SymbolInst, def: &SymbolDef) -> Option<bool> {
    if matches!(s.func(def), Func::Aux(_)) {
        return Some(true);
    }
    let class = crate::letter_codes::device_class(prj, &s.tag).or_else(|| crate::letter_codes::symbol_class(prj, def))?;
    if SENSORS.contains(&class.as_str()) {
        Some(true)
    } else {
        ACTUATORS.contains(&class.as_str()).then_some(false)
    }
}

/// Type of an analog point by the size of its address (`IW64`: Int, `AID0`: DInt).
pub fn word_type(address: &str) -> String {
    let width = crate::plc_hw::parse_word_address(address).map_or(2, |(prefix, _)| crate::plc_hw::word_width(&prefix));
    match width {
        1 => "Byte",
        4 => "DInt",
        8 => "LInt",
        _ => "Int",
    }
    .into()
}

/// A prefix of word addresses no scheme writes (`AIW`, `AID`, `PIW`): kept when the
/// card is readdressed; `IW` / `%QW` follow the scheme of the station.
fn own_prefix(prefix: &str) -> bool {
    !matches!(prefix.trim_start_matches('%').to_ascii_uppercase().as_str(), "IW" | "QW" | "EW" | "AW")
}

/// An analog address in the process image (`IW64`, `AID4`, `Local:3:I.Ch2Data`), not
/// the name of a channel (`U1`).
fn word_address(addr: &str) -> bool {
    crate::plc_hw::parse_word_address(addr).is_some() || rockwell_channel(addr).is_some()
}

/// Channel of a Rockwell analog address (`Local:3:I.Ch2Data` → 2).
pub(crate) fn rockwell_channel(addr: &str) -> Option<u32> {
    let a = addr.trim().to_ascii_uppercase();
    let rest = a.strip_prefix("LOCAL:")?.split_once(':')?.1;
    let digits: String = rest.get(1..)?.strip_prefix(".CH")?.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Converts the word addresses of single analog points to the schemes of their stations
/// (same channel); addresses with a prefix of their own stay. Returns the number of
/// changed addresses.
pub(crate) fn convert_analog(prj: &mut Project) -> usize {
    let symbols = prj.symbol_table();
    let mut changes = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for (si, s) in pg.symbols.iter().enumerate() {
            let Some(input) = symbols.get(&s.sym).filter(|d| d.plc_channels.is_empty()).and_then(|d| d.analog_input()) else { continue };
            let data = prj.plc_cards.get(&s.tag).cloned().unwrap_or_default();
            let start = if input { data.start_byte } else { data.output_byte.unwrap_or(data.start_byte) };
            let scheme = crate::plc_hw::scheme_of(prj, &s.tag);
            let new = match crate::plc_hw::parse_word_address(&s.label) {
                Some((prefix, _)) if own_prefix(&prefix) => continue,
                // Words keep their byte (odd ones too).
                Some((_, byte)) if scheme != crate::plc_hw::Scheme::Rockwell => scheme.format_word(input, byte, 0, 0),
                Some((_, byte)) => crate::plc_hw::card_word_address(prj, &s.tag, input, byte.saturating_sub(start) / 2, None),
                None => match rockwell_channel(&s.label) {
                    Some(n) => crate::plc_hw::card_word_address(prj, &s.tag, input, n, None),
                    None => continue,
                },
            };
            if new != s.label {
                changes.push((pi, si, new));
            }
        }
    }
    let n = changes.len();
    for (pi, si, a) in changes {
        prj.pages[pi].symbols[si].label = a;
    }
    n
}

/// Single (not module) PLC points of a card, digital or analog, in one direction.
pub(crate) fn single_points(prj: &Project, symbols: &crate::symlib::Symbols, card: &str, input: bool, analog: bool) -> Vec<(usize, usize)> {
    let mut list = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for (si, s) in pg.symbols.iter().enumerate().filter(|(_, s)| s.tag == card && !point_group(prj, s).is_supply()) {
            let Some(def) = symbols.get(&s.sym).filter(|d| d.plc_channels.is_empty()) else { continue };
            if (if analog { def.analog_input() } else { def.digital_input() }) == Some(input) {
                list.push((pi, si));
            }
        }
    }
    list
}

/// Stores the settings of a card; a new start byte (or slot, for Rockwell addresses
/// that name it) readdresses it. Returns the number of changed addresses.
pub fn set_card(prj: &mut Project, card: &str, data: PlcCard) -> usize {
    let old = prj.plc_cards.get(card).cloned().unwrap_or_default();
    let mut data = data;
    if data.areas == old.areas {
        data.follow_starts(&old);
    }
    prj.plc_cards.insert(card.into(), data.clone());
    let rockwell = crate::plc_hw::scheme_of(prj, card) == crate::plc_hw::Scheme::Rockwell;
    let moved = (old.start_byte, old.output_byte) != (data.start_byte, data.output_byte) || (rockwell && old.slot != data.slot);
    if moved { readdress(prj, card) } else { 0 }
}

/// Gives the points of a card consecutive addresses from its start byte (inputs and
/// outputs separately, in schematic order) in the address scheme of its station. Analog
/// points get words; next to digital points of the same direction they keep theirs.
/// Returns the number of changed addresses.
pub fn readdress(prj: &mut Project, card: &str) -> usize {
    let symbols = prj.symbol_table();
    let mut changed = channels::readdress(prj,card);
    let mut own = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for (si, s) in pg.symbols.iter().enumerate() {
            if s.tag == card && is_plc(&symbols, s) {
                own.push((pi, si));
            }
        }
    }
    for (pi, si) in own {
        if clear_supply_address(prj, pi, si) {
            changed += 1;
        }
    }
    for (input, analog) in [(true, false), (false, false), (true, true), (false, true)] {
        let mut list = single_points(prj, &symbols, card, input, analog);
        if analog {
            if !single_points(prj, &symbols, card, input, false).is_empty() {
                continue;
            }
            // Channel names (`U1`) are no addresses to renumber.
            list.retain(|&(pi, si)| {
                let label = &prj.pages[pi].symbols[si].label;
                label.trim().is_empty() || word_address(label)
            });
        }
        list.sort_by(|a, b| {
            let (sa, sb) = (&prj.pages[a.0].symbols[a.1], &prj.pages[b.0].symbols[b.1]);
            a.0.cmp(&b.0).then(sa.pos.x.total_cmp(&sb.pos.x)).then(sa.pos.y.total_cmp(&sb.pos.y))
        });
        let prefix = list.iter().find_map(|&(pi, si)| crate::plc_hw::parse_word_address(&prj.pages[pi].symbols[si].label)).map(|(p, _)| p).filter(|p| own_prefix(p));
        // The points of a subdevice count from its own start byte (E-10-157).
        let points: Vec<((usize, usize), u8)> = list.into_iter().map(|(pi, si)| ((pi, si), counted_subdevice(prj, &prj.pages[pi].symbols[si], input))).collect();
        let mut subs: Vec<u8> = points.iter().map(|p| p.1).collect();
        subs.sort_unstable();
        subs.dedup();
        for sub in subs {
            let list: Vec<(usize, usize)> = points.iter().filter(|p| p.1 == sub).map(|p| p.0).collect();
            let reserved: HashSet<_> = list.iter().filter_map(|&(pi, si)| {
                let def = symbols.get(&prj.pages[pi].symbols[si].sym)?;
                def.plc_channel.as_ref().map(|c| u32::from(c.index))
            }).collect();
            let mut next = (0..).filter(|n| !reserved.contains(n));
            for (pi, si) in list {
                let def = symbols.get(&prj.pages[pi].symbols[si].sym);
                let ordinal = def.as_ref().and_then(|d| d.plc_channel.as_ref()).map_or_else(|| next.next().unwrap(), |c| u32::from(c.index));
                let addr = if analog {
                    crate::plc_hw::sub_word_address(prj, card, sub, input, ordinal, prefix.as_deref())
                } else {
                    crate::plc_hw::sub_address(prj, card, sub, input, ordinal)
                };
                let s = &mut prj.pages[pi].symbols[si];
                if s.label != addr {
                    s.label = addr;
                    changed += 1;
                }
            }
        }
    }
    changed
}

/// The characters of PLC tag names: identifiers of IEC 61131-3 (letters, digits and
/// single underscores, not starting with a digit), which every PLC tool takes.
pub fn identifier() -> Charset {
    Charset::iec_identifier()
}

/// Tag names of Siemens TIA Portal: at most 128 characters.
pub fn tia_charset() -> Charset {
    identifier().with_max_len(128)
}

/// Tag names of Rockwell Studio 5000: at most 40 characters.
pub fn rockwell_charset() -> Charset {
    identifier().with_max_len(40)
}

/// Symbols of Siemens STEP 7 classic: at most 24 characters.
pub fn step7_charset() -> Charset {
    identifier().with_max_len(24)
}

/// Variables of Schneider Electric Control Expert: at most 32 characters.
pub fn schneider_charset() -> Charset {
    identifier().with_max_len(32)
}

/// PLC points with unique tag names: identifiers of IEC 61131-3.
pub fn tags(prj: &Project, nl: &Netlist) -> Vec<(String, Point)> {
    tags_in(prj, nl, &identifier()).0
}

/// PLC points with unique tag names in the characters of a PLC tool, and the symbolic
/// names it had to change. A point without a symbolic name is named after its function
/// text, else its card and address; such a generated name is not listed.
pub fn tags_in(prj: &Project, nl: &Netlist, charset: &Charset) -> (Vec<(String, Point)>, Vec<Changed>) {
    let (points, _, changed) = all_tags_in(prj, nl, charset);
    (points, changed)
}

/// A free symbolic address with its tag name and its card.
pub type FreeTag<'a> = (String, &'a str, &'a crate::model::plc_hw::FreeAddress);

/// The tags of the points ([`tags_in`]) and after them those of the free symbolic addresses (E-10-040), which the
/// formats for memory addresses write too.
fn all_tags_in<'a>(prj: &'a Project, nl: &Netlist, charset: &Charset) -> (Vec<(String, Point)>, Vec<FreeTag<'a>>, Vec<Changed>) {
    let mut names = Names::new(charset.clone());
    let mut v = Vec::new();
    for p in points(prj, nl) {
        if p.direction.is_none() || p.address.is_empty() {continue;}
        let fallback = format!("{}_{}", p.card, p.address);
        let symbolic = p.full_symbolic();
        let name = if !symbolic.is_empty() {
            names.name(&symbolic, &fallback, true)
        } else if !p.function_text.trim().is_empty() {
            names.name(&p.function_text, &fallback, false)
        } else {
            names.name(&fallback, &fallback, false)
        };
        v.push((name, p));
    }
    let free = free_addresses(prj).map(|(card, f)| (names.name(&f.symbolic, &format!("{card}_{}", f.address), true), card, f)).collect();
    (v, free, names.into_changed())
}

/// The free symbolic addresses of all cards, by card.
pub fn free_addresses(prj: &Project) -> impl Iterator<Item = (&str, &crate::model::plc_hw::FreeAddress)> {
    prj.plc_cards.iter().flat_map(|(card, c)| c.free_addresses.iter().map(move |f| (card.as_str(), f)))
}

/// Area (`I`, `Q`, `M`), size (`X` for a bit) and number of a free address, from `M10.0`, `%MX10.0`, `MW20` or the
/// German `E` / `A`; `None` for anything else.
pub fn free_address_parts(address: &str) -> Option<(char, char, String)> {
    let a = address.trim().trim_start_matches('%').to_ascii_uppercase();
    let number = a.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let (area, size) = match &a.as_bytes()[..a.len() - number.len()] {
        [area] => (*area, b'X'),
        [area, size @ (b'X' | b'B' | b'W' | b'D' | b'L')] => (*area, *size),
        _ => return None,
    };
    let area = match area {
        b'I' | b'E' => 'I',
        b'Q' | b'A' => 'Q',
        b'M' => 'M',
        _ => return None,
    };
    let number = match number.split_once('.') {
        Some((byte, bit)) if size == b'X' => format!("{}.{}", byte.parse::<u32>().ok()?, bit.parse::<u8>().ok().filter(|b| *b < 8)?),
        None if size != b'X' => number.parse::<u32>().ok()?.to_string(),
        _ => return None,
    };
    Some((area, size as char, number))
}

/// Data type and address of a free address for a tag file, the bit address as `%M10.0` or, `iec`, `%MX10.0`.
fn free_type_address(f: &crate::model::plc_hw::FreeAddress, iec: bool) -> Option<(String, String)> {
    let (area, size, number) = free_address_parts(&f.address)?;
    let size = if size == 'X' && !iec { String::new() } else { size.to_string() };
    let ty = Some(f.data_type.trim()).filter(|t| !t.is_empty()).unwrap_or("BOOL");
    Some((ty.to_string(), format!("%{area}{size}{number}")))
}

fn free_comment(card: &str, f: &crate::model::plc_hw::FreeAddress) -> String {
    format!("{card} {}", f.comment).trim().to_string()
}

/// `Bool` as the points have it in the Siemens tables.
fn tia_type(ty: String) -> String {
    if ty.eq_ignore_ascii_case("BOOL") { "Bool".into() } else { ty }
}

/// Free symbolic addresses whose name another one or a point of the address space has (E-10-040), with the addresses.
pub fn duplicate_free_symbols(prj: &Project, nl: &Netlist) -> Vec<(String, Vec<String>)> {
    if free_addresses(prj).next().is_none() {
        return Vec::new();
    }
    let mut by: BTreeMap<(String, String), (String, Vec<String>)> = BTreeMap::new();
    for (card, f) in free_addresses(prj) {
        let e = by.entry((crate::plc_hw::card_domain(prj, card), f.symbolic.trim().to_lowercase())).or_default();
        e.0 = f.symbolic.trim().to_string();
        e.1.push(f.address.clone());
    }
    for p in points(prj, nl) {
        if let Some(e) = by.get_mut(&(crate::plc_hw::card_domain(prj, &p.card), p.full_symbolic().to_lowercase())) {
            e.1.push(p.address.clone());
        }
    }
    by.into_values().filter(|(_, a)| a.len() > 1).collect()
}

/// The symbolic names an export in `charset` changes.
pub fn changed_tags(prj: &Project, nl: &Netlist, charset: &Charset) -> Vec<Changed> {
    all_tags_in(prj, nl, charset).2
}

/// Comment of a tag: card and function text.
pub fn tag_comment(p: &Point) -> String {
    format!("{} {}", p.card, p.function_text).trim().to_string()
}

/// Symbol table for PLC programming tools: `Name;Data Type;Logical Address;Comment`.
pub fn symbol_table(prj: &Project, nl: &Netlist) -> String {
    symbol_table_in(prj, nl, &identifier())
}

/// [`symbol_table`] with the tag names in `charset` (an export profile).
pub fn symbol_table_in(prj: &Project, nl: &Netlist, charset: &Charset) -> String {
    let mut out = String::from("Name;Data Type;Logical Address;Comment\n");
    let (tags, free, _) = all_tags_in(prj, nl, charset);
    for (name, p) in tags {
        let comment = tag_comment(&p).replace(';', ",");
        if let Some(ty) = &p.analog_type {
            out.push_str(&format!("{name};{ty};{};{comment}\n", iec_word(&p.address).unwrap_or_else(|| p.address.clone())));
        } else {
            out.push_str(&format!("{name};Bool;%{};{comment}\n", p.address.trim_start_matches('%')));
        }
    }
    for (name, card, f) in free {
        if let Some((ty, address)) = free_type_address(f, false) {
            out.push_str(&format!("{name};{};{address};{}\n", tia_type(ty), free_comment(card, f).replace(';', ",")));
        }
    }
    out
}

/// IEC 61131-3 global variable list (CODESYS, TwinCAT, …): one `VAR_GLOBAL` block per
/// address space with direct addresses (`%IX0.0`).
pub fn global_variables(prj: &Project, nl: &Netlist) -> String {
    global_variables_in(prj, nl, &identifier())
}

/// [`global_variables`] with the tag names in `charset` (an export profile).
pub fn global_variables_in(prj: &Project, nl: &Netlist, charset: &Charset) -> String {
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let (tags, free, _) = all_tags_in(prj, nl, charset);
    for (name, p) in tags {
        if let Some(ty) = &p.analog_type {
            if !ty.is_empty() {
                let at = iec_word(&p.address).map(|a| format!(" AT {a}")).unwrap_or_default();
                groups.entry(crate::plc_hw::card_domain(prj, &p.card)).or_default().push(format!("    {name}{at} : {ty};"));
            }
            continue;
        }
        let Some((input, byte, bit)) = absolute(prj, &p) else { continue };
        let comment = tag_comment(&p).replace("*)", "* )");
        let dir = if input { 'I' } else { 'Q' };
        let line = format!("    {name} AT %{dir}X{byte}.{bit} : BOOL; (* {comment} *)");
        groups.entry(crate::plc_hw::card_domain(prj, &p.card)).or_default().push(line);
    }
    for (name, card, f) in free {
        if let Some((ty, address)) = free_type_address(f, true) {
            let line = format!("    {name} AT {address} : {ty}; (* {} *)", free_comment(card, f).replace("*)", "* )"));
            groups.entry(crate::plc_hw::card_domain(prj, card)).or_default().push(line);
        }
    }
    let mut out = String::new();
    for (station, lines) in groups {
        if !station.is_empty() {
            out.push_str(&format!("(* {station} *)\n"));
        }
        out.push_str("VAR_GLOBAL\n");
        for l in lines {
            out.push_str(&l);
            out.push('\n');
        }
        out.push_str("END_VAR\n\n");
    }
    out
}

/// Direction, byte and bit of a point in the process image: module relative
/// addresses (Rockwell) are placed at the card's start byte.
pub fn absolute(prj: &Project, p: &Point) -> Option<(bool, u32, u32)> {
    if p.analog_type.is_some() { return None; }
    let a = crate::plc_hw::parse_address(&p.address)?;
    let data = prj.plc_cards.get(&p.card).cloned().unwrap_or_default();
    let byte = match a.slot {
        Some(_) => a.byte + if a.input { data.start_byte } else { data.output_byte.unwrap_or(data.start_byte) },
        None => a.byte,
    };
    Some((a.input, byte, a.bit))
}

/// Rows of a Siemens TIA Portal PLC tag table (sheet `PLC Tags`, header first):
/// name, path (tag table), data type, logical address (`%I0.0`), comment and the HMI
/// flags.
pub fn tia_tags(prj: &Project, nl: &Netlist) -> Vec<Vec<String>> {
    tia_tags_in(prj, nl, &tia_charset())
}

/// [`tia_tags`] with the tag names in `charset` (an export profile).
pub fn tia_tags_in(prj: &Project, nl: &Netlist, charset: &Charset) -> Vec<Vec<String>> {
    let header = ["Name", "Path", "Data Type", "Logical Address", "Comment", "Hmi Visible", "Hmi Accessible", "Hmi Writeable", "Typeobject ID", "Version ID"];
    let mut rows = vec![header.iter().map(|h| h.to_string()).collect::<Vec<_>>()];
    let (tags, free, _) = all_tags_in(prj, nl, charset);
    for (name, p) in tags {
        let (ty, addr) = match (&p.analog_type, absolute(prj, &p)) {
            (Some(ty), _) => match iec_word(&p.address) {
                Some(addr) => (ty.clone(), addr),
                None => continue,
            },
            (None, Some((input, byte, bit))) => ("Bool".into(), format!("%{}{byte}.{bit}", if input { 'I' } else { 'Q' })),
            (None, None) => continue,
        };
        let station = crate::plc_hw::card_domain(prj, &p.card);
        let path = if station.is_empty() { "Default tag table".to_string() } else { station };
        rows.push([name, path, ty, addr, tag_comment(&p), "True".into(), "True".into(), "True".into(), String::new(), String::new()].to_vec());
    }
    for (name, card, f) in free {
        if let Some((ty, address)) = free_type_address(f, false) {
            let station = crate::plc_hw::card_domain(prj, card);
            let path = if station.is_empty() { "Default tag table".to_string() } else { station };
            rows.push([name, path, tia_type(ty), address, free_comment(card, f), "True".into(), "True".into(), "True".into(), String::new(), String::new()].to_vec());
        }
    }
    rows
}

/// Analog address as an IEC 61131-3 direct address (`IW64`, `EW64` → `%IW64`); `None`
/// for addresses of other forms (`AIW0`, channel names).
fn iec_word(addr: &str) -> Option<String> {
    let (prefix, byte) = crate::plc_hw::parse_word_address(addr)?;
    let prefix = prefix.trim_start_matches('%').to_ascii_uppercase();
    let (dir, size) = match prefix.as_bytes() {
        [b'I' | b'E', size] => ('I', *size as char),
        [b'Q' | b'A', size] => ('Q', *size as char),
        _ => return None,
    };
    Some(format!("%{dir}{size}{byte}"))
}

/// Input or output, slot of the card (otherwise 1) and channel on the card of a point
/// with a byte / bit address.
fn channel(prj: &Project, p: &Point) -> Option<(bool, u32, u32)> {
    if p.analog_type.is_some() { return None; }
    let a = crate::plc_hw::parse_address(&p.address)?;
    let data = prj.plc_cards.get(&p.card).cloned().unwrap_or_default();
    let start = if a.input { data.start_byte } else { data.output_byte.unwrap_or(data.start_byte) };
    let slot: u32 = data.slot.trim().parse().unwrap_or(1);
    Some((a.input, slot, a.byte.saturating_sub(start) * 8 + a.bit))
}

/// Rockwell Studio 5000 tag import (CSV): every point as an alias of its module
/// channel (`Local:3:I.Data.5`; the slot from the card, otherwise 1).
pub fn rockwell_tags(prj: &Project, nl: &Netlist) -> String {
    rockwell_tags_in(prj, nl, &rockwell_charset())
}

/// [`rockwell_tags`] with the tag names in `charset` (an export profile).
pub fn rockwell_tags_in(prj: &Project, nl: &Netlist, charset: &Charset) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let mut out = String::from("remark,\"CSV-Import-Export\"\nremark,\"Generated by OpenECraft\"\n0.3\nTYPE,SCOPE,NAME,DESCRIPTION,DATATYPE,SPECIFIER,ATTRIBUTES\n");
    for (name, p) in tags_in(prj, nl, charset).0 {
        let Some(a) = crate::plc_hw::parse_address(&p.address) else { continue };
        let specifier = if a.slot.is_some() {
            p.address.trim().trim_start_matches('%').to_string()
        } else {
            let Some((input, slot, channel)) = channel(prj, &p) else { continue };
            format!("Local:{slot}:{}.Data.{channel}", if input { 'I' } else { 'O' })
        };
        out.push_str(&format!("ALIAS,,{},{},,{},{}\n", q(&name), q(&tag_comment(&p)), q(&specifier), q("(RADIX := Decimal, ExternalAccess := Read/Write)")));
    }
    out
}

/// Siemens STEP 7 (classic) symbol table to import into the symbol editor (`.sdf`):
/// per point the quoted, blank padded fields symbol (24), address (12), data type (10)
/// and comment (80).
pub fn step7_sdf(prj: &Project, nl: &Netlist) -> String {
    step7_sdf_in(prj, nl, &step7_charset())
}

/// [`step7_sdf`] with the tag names in `charset` (an export profile).
pub fn step7_sdf_in(prj: &Project, nl: &Netlist, charset: &Charset) -> String {
    let field = |s: &str, w: usize| {
        let t: String = s.replace('"', "'").chars().take(w).collect();
        format!("\"{t:<w$}\"")
    };
    let mut out = String::new();
    let (tags, free, _) = all_tags_in(prj, nl, charset);
    for (name, p) in tags {
        let Some((input, byte, bit)) = absolute(prj, &p) else { continue };
        let addr = format!("{:<4}{byte:>4}.{bit}", if input { "I" } else { "Q" });
        out.push_str(&[field(&name, 24), field(&addr, 12), field("BOOL", 10), field(&tag_comment(&p), 80)].join(","));
        out.push_str("\r\n");
    }
    for (name, card, f) in free {
        if let (Some((ty, _)), Some((area, size, number))) = (free_type_address(f, false), free_address_parts(&f.address)) {
            let addr = if size == 'X' { format!("{area:<4}{:>6}", number) } else { format!("{:<4}{number:>4}", format!("{area}{size}")) };
            out.push_str(&[field(&name, 24), field(&addr, 12), field(&ty, 10), field(&free_comment(card, f), 80)].join(","));
            out.push_str("\r\n");
        }
    }
    out
}

/// Mitsubishi GX Works device comments (CSV): inputs `X` and outputs `Y` numbered in
/// octal (byte · 8 + bit), the comment from card and function text.
pub fn mitsubishi_comments(prj: &Project, nl: &Netlist) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let mut out = String::from("\"Device Name\",\"Comment\"\r\n");
    for (_, p) in tags(prj, nl) {
        let Some((input, byte, bit)) = absolute(prj, &p) else { continue };
        let device = format!("{}{:o}", if input { 'X' } else { 'Y' }, byte * 8 + bit);
        let comment: String = tag_comment(&p).chars().take(32).collect();
        out.push_str(&format!("{},{}\r\n", q(&device), q(&comment)));
    }
    out
}

/// Beckhoff TwinCAT 3 global variable list (`.TcGVL`): the points as `AT %I*` /
/// `AT %Q*` variables, linked to the terminals in the I/O configuration.
pub fn twincat_gvl(prj: &Project, nl: &Netlist) -> String {
    twincat_gvl_in(prj, nl, &identifier())
}

/// [`twincat_gvl`] with the tag names in `charset` (an export profile).
pub fn twincat_gvl_in(prj: &Project, nl: &Netlist, charset: &Charset) -> String {
    let mut decl = String::from("{attribute 'qualified_only'}\nVAR_GLOBAL\n");
    for (name, p) in tags_in(prj, nl, charset).0 {
        if p.analog_type.is_none() && absolute(prj, &p).is_none() { continue; }
        let comment = tag_comment(&p).replace('\n', " ");
        let ty = p.analog_type.as_deref().unwrap_or("BOOL");
        if ty.is_empty() { continue; }
        decl.push_str(&format!("    {name} AT %{}* : {ty}; // {comment}\n", if p.input { 'I' } else { 'Q' }));
    }
    decl.push_str("END_VAR\n");
    let decl = decl.replace("]]>", "]] >");
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<TcPlcObject Version=\"1.1.0.1\" ProductVersion=\"3.1.4024.0\">\n  <GVL Name=\"GVL_IO\">\n    <Declaration><![CDATA[{decl}]]></Declaration>\n  </GVL>\n</TcPlcObject>\n"
    )
}

fn xml_attr(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Schneider Electric Control Expert (Unity Pro) variables (`.xsy`): `EBOOL` variables
/// with the topological address `%I0.<slot>.<channel>` of their card.
pub fn schneider_xsy(prj: &Project, nl: &Netlist) -> String {
    schneider_xsy_in(prj, nl, &schneider_charset())
}

/// [`schneider_xsy`] with the tag names in `charset` (an export profile).
pub fn schneider_xsy_in(prj: &Project, nl: &Netlist, charset: &Charset) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<VariablesExchangeFile>\n");
    out.push_str("<fileHeader company=\"OpenECraft\" product=\"OpenECraft\" content=\"Variable source file\" DTDVersion=\"41\"></fileHeader>\n");
    out.push_str(&format!("<contentHeader name=\"{}\" version=\"0.0.000\"></contentHeader>\n<dataBlock>\n", xml_attr(&prj.info.name)));
    for (name, p) in tags_in(prj, nl, charset).0 {
        let Some((input, slot, ch)) = channel(prj, &p) else { continue };
        out.push_str(&format!(
            "<variables name=\"{}\" typeName=\"EBOOL\" topologicalAddress=\"%{}0.{slot}.{ch}\"><comment>{}</comment></variables>\n",
            xml_attr(&name),
            if input { 'I' } else { 'Q' },
            xml_attr(&tag_comment(&p))
        ));
    }
    out.push_str("</dataBlock>\n</VariablesExchangeFile>\n");
    out
}

/// Phoenix Contact PLCnext Engineer: the points as global variables of a PLCopen XML
/// file (IEC 61131-10, `tc6_0201`), which PLCnext Engineer imports into a project.
/// Written from the public PLCopen schema; one `globalVars` block per address space
/// (station), digital points are `BOOL` with `%IX` / `%QX`, analog ones their data type
/// with the word address.
pub fn plcnext_xml(prj: &Project, nl: &Netlist) -> String {
    plcnext_xml_in(prj, nl, &identifier())
}

/// [`plcnext_xml`] with the tag names in `charset` (an export profile).
pub fn plcnext_xml_in(prj: &Project, nl: &Netlist, charset: &Charset) -> String {
    let mut groups: BTreeMap<String, String> = BTreeMap::new();
    let (tags, free, _) = all_tags_in(prj, nl, charset);
    for (name, p) in tags {
        let (ty, addr) = match &p.analog_type {
            Some(t) if t.is_empty() => continue,
            Some(t) => (plcopen_type(t), iec_word(&p.address)),
            None => {
                let Some((input, byte, bit)) = absolute(prj, &p) else { continue };
                ("<BOOL/>".to_string(), Some(format!("%{}X{byte}.{bit}", if input { 'I' } else { 'Q' })))
            }
        };
        let addr = addr.map(|a| format!(" address=\"{a}\"")).unwrap_or_default();
        let comment = tag_comment(&p);
        let doc = if comment.is_empty() { String::new() } else { format!("            <documentation><xhtml xmlns=\"http://www.w3.org/1999/xhtml\">{}</xhtml></documentation>
", xml_attr(&comment)) };
        groups.entry(crate::plc_hw::card_domain(prj, &p.card)).or_default().push_str(&format!(
            "          <variable name=\"{}\"{addr}>
            <type>{ty}</type>
{doc}          </variable>
", xml_attr(&name)));
    }
    for (name, card, f) in free {
        if let Some((ty, address)) = free_type_address(f, true) {
            groups.entry(crate::plc_hw::card_domain(prj, card)).or_default().push_str(&format!(
                "          <variable name=\"{}\" address=\"{address}\">\n            <type>{}</type>\n            <documentation><xhtml xmlns=\"http://www.w3.org/1999/xhtml\">{}</xhtml></documentation>\n          </variable>\n",
                xml_attr(&name), plcopen_type(&ty), xml_attr(&free_comment(card, f))));
        }
    }
    let mut out = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>
<project xmlns=\"http://www.plcopen.org/xml/tc6_0201\">
  <fileHeader companyName=\"OpenECraft\" productName=\"OpenECraft\" productVersion=\"1\" creationDateTime=\"2000-01-01T00:00:00\"/>
  <contentHeader name=\"{}\">
    <coordinateInfo>
      <fbd><scaling x=\"1\" y=\"1\"/></fbd>
      <ld><scaling x=\"1\" y=\"1\"/></ld>
      <sfc><scaling x=\"1\" y=\"1\"/></sfc>
    </coordinateInfo>
  </contentHeader>
  <types>
    <dataTypes/>
    <pous/>
  </types>
  <instances>
    <configurations>
      <configuration name=\"Config\">
", xml_attr(&prj.info.name));
    for (station, vars) in groups {
        let name = if station.is_empty() { "GVL_IO".to_string() } else { xml_attr(&station) };
        out.push_str(&format!("        <globalVars name=\"{name}\">
{vars}        </globalVars>
"));
    }
    out.push_str("      </configuration>
    </configurations>
  </instances>
</project>
");
    out
}

/// The PLCopen XML element of a data type: an elementary type of `tc6_0201` (`<INT/>`,
/// `<string/>`), anything else a derived (user) type by its name.
pub fn plcopen_type(ty: &str) -> String {
    const ELEMENTARY: [&str; 19] = [
        "BOOL", "BYTE", "WORD", "DWORD", "LWORD", "SINT", "INT", "DINT", "LINT", "USINT", "UINT", "UDINT", "ULINT",
        "REAL", "LREAL", "TIME", "DATE", "DT", "TOD",
    ];
    let ty = ty.trim();
    let upper = ty.to_ascii_uppercase();
    let element = match upper.as_str() {
        "STRING" => "string",
        "WSTRING" => "wstring",
        "DATE_AND_TIME" => "DT",
        "TIME_OF_DAY" => "TOD",
        u => match ELEMENTARY.iter().find(|e| **e == u) {
            Some(e) => e,
            None => return format!("<derived name=\"{}\"/>", xml_attr(ty)),
        },
    };
    format!("<{element}/>")
}

/// Takes the comments (or names) of a PLC symbol table as function texts of the
/// points with the same address. Columns are found by their header (`Address` /
/// `Logical Address`, `Comment`, `Name`); `;`, `,` or tab separated. Returns the
/// number of updated points.
pub fn import_symbol_table(prj: &mut Project, text: &str) -> Result<usize, String> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header = lines.next().ok_or("empty file")?;
    let sep = [';', '\t', ','].into_iter().max_by_key(|c| header.matches(*c).count()).unwrap_or(';');
    let cols: Vec<String> = header.split(sep).map(|c| c.trim().trim_matches('"').to_lowercase()).collect();
    let find = |names: &[&str]| cols.iter().position(|c| names.contains(&c.as_str()));
    let addr_col = find(&["logical address", "address", "adresse"]).ok_or("no address column")?;
    let comment_col = find(&["comment", "kommentar"]);
    let name_col = find(&["name", "symbol"]);
    let mut texts = Vec::new();
    let mut channel_rows=Vec::new();
    for line in lines {
        let cells: Vec<&str> = line.split(sep).map(|c| c.trim().trim_matches('"')).collect();
        let Some(addr) = cells.get(addr_col).filter(|a| !a.is_empty()) else { continue };
        let comment = comment_col.and_then(|i| cells.get(i)).filter(|c| !c.is_empty());
        let text = comment.or(name_col.and_then(|i| cells.get(i))).map(|t| t.to_string()).unwrap_or_default();
        channel_rows.push((addr.to_string(),name_col.and_then(|i|cells.get(i)).map(|s|s.to_string()).unwrap_or_default(),comment.map(|s|s.to_string()).unwrap_or_default()));
        texts.push((addr.to_string(), text));
    }
    let mut free = 0;
    // An exported comment begins with its card: it is dropped, and tells two PLCs with the same address apart.
    let named = |comment: &str| comment.split_whitespace().next().unwrap_or_default().to_string();
    let cards: HashSet<String> = prj.plc_cards.keys().cloned().collect();
    for card in &cards {
        let Some(c) = prj.plc_cards.get_mut(card) else { continue };
        for f in &mut c.free_addresses {
            let Some(parts) = free_address_parts(&f.address) else { continue };
            let rows: Vec<&(String, String, String)> = channel_rows.iter().filter(|(a, ..)| free_address_parts(a).as_ref() == Some(&parts)).collect();
            let own = rows.iter().copied().find(|(.., comment)| named(comment) == *card);
            let Some((_, name, comment)) = own.or_else(|| rows.iter().copied().find(|(.., comment)| !cards.contains(&named(comment)))) else { continue };
            let comment = if own.is_some() { comment.trim().strip_prefix(card.as_str()).unwrap_or(comment) } else { comment.as_str() };
            let before = f.clone();
            for (field, value) in [(&mut f.symbolic, name.as_str()), (&mut f.comment, comment)] {
                if !value.trim().is_empty() {
                    *field = value.trim().to_string();
                }
            }
            free += usize::from(*f != before);
        }
    }
    Ok(free+channels::import_rows(prj,&channel_rows)+apply_legacy_texts(prj,None,&texts))
}

/// Sets the function texts of the points by address (only on the cards of address
/// space `domain` if given). A leading card tag (as in exported comments) is dropped.
/// Returns the number of changed points.
pub fn apply_texts(prj: &mut Project, domain: Option<&str>, texts: &[(String, String)]) -> usize {
    channels::apply_texts(prj,domain,texts)+apply_legacy_texts(prj,domain,texts)
}

fn apply_legacy_texts(prj:&mut Project,domain:Option<&str>,texts:&[(String,String)])->usize {
    let symbols = prj.symbol_table();
    let cards: HashSet<_> = cards(prj).into_iter().filter(|c| domain.is_none_or(|d| crate::plc_hw::card_domain(prj, c) == d)).collect();
    let local_key = |addr: &str| addr.trim().trim_start_matches('%').to_ascii_uppercase();
    let analog = |s: &SymbolInst| symbols.get(&s.sym).is_some_and(|d| d.plc_channel.as_ref().is_some_and(|c| c.analog.is_some()));
    let mut owners = BTreeMap::<String, HashSet<String>>::new();
    for s in prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| cards.contains(&s.tag) && analog(s)) {
        owners.entry(local_key(&s.label)).or_default().insert(s.tag.clone());
    }
    let mut global = BTreeMap::new();
    let mut local = BTreeMap::new();
    for (address, text) in texts {
        let key = local_key(address);
        if let Some(tags) = owners.get(&key) {
            let (prefix, rest) = text.trim().split_once(' ').unwrap_or((text.trim(), ""));
            if tags.contains(prefix) {
                local.insert((key, prefix.to_owned()), rest);
            } else if tags.len() == 1 && !cards.contains(prefix) {
                local.insert((key, tags.iter().next().unwrap().clone()), text);
            }
        } else {
            global.insert(address_key(address), text.as_str());
        }
    }
    let mut n = 0;
    for s in prj.pages.iter_mut().filter(|p| p.symbols.iter().any(|s| cards.contains(&s.tag))).flat_map(|p| &mut p.symbols).filter(|s| cards.contains(&s.tag) && is_plc(&symbols, s) && symbols.get(&s.sym).is_some_and(|d|d.plc_channels.is_empty())) {
        let text = if analog(s) {
            local.get(&(local_key(&s.label), s.tag.clone())).copied()
        } else {
            global.get(&address_key(&s.label)).map(|t| t.strip_prefix(&format!("{} ", s.tag)).unwrap_or(t))
        };
        if let Some(t) = text.map(str::trim).filter(|t| !t.is_empty() && *t != s.function_text) {
            s.function_text = t.to_owned();
            n += 1;
        }
    }
    n
}

/// Addresses used by more than one point (over all cards of an address space: a
/// controller with its remote I/O).
pub fn duplicate_addresses(prj: &Project, nl: &Netlist) -> Vec<(String, Vec<Point>)> {
    let mut by: BTreeMap<(String, AddressKey), Vec<Point>> = BTreeMap::new();
    for p in points(prj, nl) {
        // Analog channels named locally (`U1`) allocate no process-image address.
        if (p.analog_type.is_some() && !word_address(&p.address)) || p.direction.is_none() || p.address.trim().is_empty() { continue; }
        by.entry((crate::plc_hw::card_domain(prj, &p.card), address_key(&p.address))).or_default().push(p);
    }
    by.into_values().filter(|v| v.len() > 1).map(|v| (v[0].address.clone(), v)).collect()
}

/// Symbolic addresses used by more than one point of an address space (E-10-036), compared
/// without case as PLC tools do, with the user-defined data type they are in (E-10-039). The points of a safety channel pair share theirs: a pair counts once,
/// so two pairs on one symbolic address are listed.
pub fn duplicate_symbols(prj: &Project, nl: &Netlist) -> Vec<(String, Vec<Point>)> {
    let all = points(prj, nl);
    let paired: HashMap<u64, (String, String)> = safety_pairs(&all).into_iter().flat_map(|(key, v)| v.into_iter().map(move |p| (p.id, key.clone()))).collect();
    let mut by: BTreeMap<(String, String), Vec<Point>> = BTreeMap::new();
    let mut seen = HashSet::new();
    for p in all.iter().filter(|p| !p.shown_symbolic().is_empty()) {
        let symbol = p.full_symbolic().to_lowercase();
        if paired.get(&p.id).is_some_and(|pair| !seen.insert((symbol.clone(), pair.clone()))) {
            continue;
        }
        by.entry((crate::plc_hw::card_domain(prj, &p.card), symbol)).or_default().push(p.clone());
    }
    by.into_values().filter(|v| v.len() > 1).map(|v| (v[0].full_symbolic(), v)).collect()
}

/// Apply a PLC overview row without changing the other channels of its module.
pub fn edit_point(prj:&mut Project,point:&Point,address:&str,symbolic:&str,comment:&str)->Result<bool,String> {
    use openecraft_i18n::tr_fmt;
    if let Some(index)=point.channel_index {
        let mut changed=channels::set(prj,point.id,index,"address",address)?;
        changed|=channels::set(prj,point.id,index,"symbol",symbolic)?;
        changed|=channels::set(prj,point.id,index,"comment",comment)?;
        return Ok(changed);
    }
    let Some((pi,si))=prj.pages.iter().enumerate().find_map(|(pi,p)|p.symbols.iter().position(|s|s.id==point.id).map(|si|(pi,si))) else {
        return Err(tr_fmt!("No connection point {}",point.id));
    };
    if prj.pages[pi].locked {return Err(crate::model::released::Refusal::of(prj,[prj.pages[pi].id]).refuse());}
    let s=&prj.pages[pi].symbols[si];
    if !is_plc(&prj.symbol_table(),s) || prj.symbol(&s.sym).is_some_and(|d|!d.plc_channels.is_empty()) {
        return Err(tr_fmt!("No connection point {}",point.id));
    }
    let (id, own) = (s.id, s.own(prj, "plc.symbolic").map(|v| v.into_owned()).unwrap_or_default());
    let s=&mut prj.pages[pi].symbols[si];
    let changed=s.label!=address || s.function_text!=comment || own!=symbolic;
    s.label=address.into();s.function_text=comment.into();
    if own != symbolic {prj.put_function_value(id, "plc.symbolic", symbolic);}
    Ok(changed)
}

pub mod channels;
