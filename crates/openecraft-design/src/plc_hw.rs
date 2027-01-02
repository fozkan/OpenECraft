//! PLC hardware configuration: stations (controllers, remote I/O, drives, HMIs) with
//! racks and modules (the PLC cards of the schematic), bus systems with the port
//! connections between the stations, the address schemes of the PLC types and the
//! automatic configuration from the schematic.

pub use crate::devdesc::{BusKind, DescPort, DeviceDescription, ModuleKind};
use crate::model::*;
use crate::issue::{Issue, Severity};
use openecraft_i18n::{tr_const, tr_fmt};
use std::collections::{BTreeMap, BTreeSet, HashMap};
pub use crate::model::plc_hw::{Address, AddressArea, AreaSpace, BusConnection, CardPoint, BusPort, BusSystem, Configuration, Hardware, PointGroup, PortRef, Rack, Scheme, Station, StationKind, Subdevice, signal_functions, MAX_DRIVES, MAX_SUBDEVICES};

/// Parses `I1.7`, `E1.7`, `%IX1.7`, `Q0.0`, `A0.0`, `%QX0.0`, `Local:3:I.Data.5`.
pub fn parse_address(addr: &str) -> Option<Address> {
    let a = addr.trim().trim_start_matches('%').to_ascii_uppercase();
    if let Some(rest) = a.strip_prefix("LOCAL:") {
        let (slot, rest) = rest.split_once(':')?;
        let input = match rest.chars().next()? {
            'I' => true,
            'O' => false,
            _ => return None,
        };
        let n: u32 = rest.rsplit('.').next()?.parse().ok()?;
        return Some(Address { input, byte: n / 8, bit: n % 8, slot: Some(slot.parse().ok()?) });
    }
    let prefix: String = a.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let input = match prefix.as_str() {
        "I" | "E" | "IX" => true,
        "Q" | "A" | "QX" => false,
        _ => return None,
    };
    let (byte, bit) = a[prefix.len()..].split_once('.')?;
    let bit: u32 = bit.parse().ok()?;
    (bit < 8).then_some(Address { input, byte: byte.parse().ok()?, bit, slot: None })
}

// ------------------------------------------------------------------ descriptions

/// All descriptions to choose from: imported ones, then the built-in list.
pub fn descriptions(prj: &Project) -> Vec<DeviceDescription> {
    let mut v = prj.plc.descriptions.clone();
    for p in &prj.parts {
        if let Some(d) = crate::devdesc::from_part(p) {
            if !v.iter().any(|x| x.id == d.id) {
                v.push(d);
            }
        }
    }
    for d in crate::devdesc::builtin() {
        if !v.iter().any(|x| x.id == d.id) {
            v.push(d);
        }
    }
    v
}

/// Description by id: imported, project parts, the built-in list, the built-in catalog (a
/// variant with the fields of its base, roadmap 2.22).
pub fn find_description(prj: &Project, id: &str) -> Option<DeviceDescription> {
    if id.is_empty() {
        return None;
    }
    let catalog = |n: &str| crate::parts::catalog().iter().find(|p| p.number == n);
    prj.plc
        .descriptions
        .iter()
        .find(|d| d.id == id)
        .cloned()
        .or_else(|| crate::parts::project_part(prj, id).and_then(|p| crate::devdesc::from_part(&crate::parts::shown(prj, p))))
        .or_else(|| crate::devdesc::builtin().into_iter().find(|d| d.id == id))
        .or_else(|| catalog(id).and_then(|p| crate::devdesc::from_part(&crate::parts::variant::resolve(p, &catalog))))
}

/// Description of a device: the one chosen for the card / station, otherwise from the
/// parts assigned to the device.
pub fn description_of(prj: &Project, tag: &str) -> Option<DeviceDescription> {
    let chosen = prj.plc_cards.get(tag).map(|c| c.device.as_str()).filter(|d| !d.is_empty());
    let chosen = chosen.or_else(|| prj.plc.stations.iter().find(|s| s.tag == tag && !tag.is_empty()).map(|s| s.device.as_str()));
    if let Some(d) = chosen.and_then(|id| find_description(prj, id)) {
        return Some(d);
    }
    let dev = prj.devices.get(tag)?;
    dev.parts.iter().find_map(|r| {
        let part = crate::parts::find_part(prj, None, &r.number)?;
        crate::devdesc::from_part(&crate::parts::shown(prj, part))
    })
}

/// Description of a station's head.
pub fn station_description(prj: &Project, st: &Station) -> Option<DeviceDescription> {
    find_description(prj, &st.device).or_else(|| (!st.tag.is_empty()).then(|| description_of(prj, &st.tag)).flatten())
}

/// Ports of a station: from its description, otherwise the defaults of its bus.
pub fn ports(prj: &Project, st: &Station) -> Vec<DescPort> {
    let desc = station_description(prj, st);
    if let Some(d)=&desc {
        if !d.ports.is_empty() {return d.ports.clone();}
        if prj.plc.bus(st.bus).is_none() {return Vec::new();}
    }
    let bus = prj.plc.bus(st.bus).map(|n| n.kind).unwrap_or_default();
    bus.default_ports().iter().map(|p| DescPort { name: p.to_string(), bus }).collect()
}

// ------------------------------------------------------------------ modules

/// A module of a station with its use in the schematic.
#[derive(Clone, Debug, PartialEq)]
pub struct Module {
    pub card: String,
    pub rack: u32,
    pub slot: u32,
    pub description: Option<DeviceDescription>,
    pub inputs_used: u32,
    pub outputs_used: u32,
    pub input_start: u32,
    pub output_start: u32,
    pub input_bytes: u32,
    pub output_bytes: u32,
    /// The card's stored address areas, or those of its start bytes and sizes (roadmap 2.30 PR 4).
    pub areas: Vec<AddressArea>,
}

fn parse_num(s: &str) -> Option<u32> {
    s.trim().parse().ok()
}

/// Number of input / output points placed for a card.
pub fn used(prj: &Project, card: &str) -> (u32, u32) {
    let [inputs, outputs] = point_counts(prj, card);
    (inputs.0, outputs.0)
}

/// (Placed points, digitally addressed points, bytes of single analog points) for each
/// direction. Analog channel names of modules do not allocate bits in the estimated
/// process image.
fn point_counts(prj: &Project, card: &str) -> Counts {
    counts_of(prj, |tag| tag == card).remove(card).unwrap_or_default()
}

type Counts = [(u32, u32, u32); 2];

/// [`point_counts`] of every card `wanted`, in one pass over the pages.
fn counts_of(prj: &Project, wanted: impl Fn(&str) -> bool) -> std::collections::HashMap<&str, Counts> {
    let mut all: std::collections::HashMap<&str, Counts> = std::collections::HashMap::new();
    let mut seen = std::collections::HashSet::new();
    for s in prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| &p.symbols).filter(|s| wanted(&s.tag) && !s.is_placement()) {
        if let Some(def) = prj.symbol(&s.sym) {
            if def.has_plc_channels() {
                let counts = all.entry(&s.tag).or_default();
                for (index, c) in def.plc_channels.iter().enumerate() {
                    if crate::model::plc_hw::bindings::group(s, index).is_some_and(|group| !seen.insert(group)) {
                        continue;
                    }
                    if let Some(input) = c.input {
                        let count = &mut counts[usize::from(!input)];
                        count.0 += 1;
                        count.1 += u32::from(!c.analog);
                    }
                }
                continue;
            }
            let (digital, analog) = (def.digital_input(), def.analog_input());
            if let Some(input) = digital.or(analog) {
                let count = &mut all.entry(&s.tag).or_default()[usize::from(!input)];
                count.0 += 1;
                count.1 += u32::from(digital.is_some());
                if analog.is_some() {
                    count.2 += parse_word_address(&s.label).map_or(2, |(prefix, _)| word_width(&prefix));
                }
            }
        }
    }
    all
}

fn module(prj: &Project, card: &str, data: &PlcCard) -> Module {
    module_with(prj, card, data, point_counts(prj, card))
}

fn module_with(prj: &Project, card: &str, data: &PlcCard, [inputs, outputs]: Counts) -> Module {
    let description = description_of(prj, card);
    // Analog words count where they are readdressed: without digital points beside them.
    let bytes = |desc: Option<u32>, (_, digital, analog): (u32, u32, u32)| desc.filter(|b| *b > 0).unwrap_or(if digital > 0 { digital.div_ceil(8) } else { analog });
    // Stored areas give the bytes from the start byte to the end of the last area.
    let stored = |input: bool| {
        let start = u64::from(data.start(input)) * 8;
        data.areas.iter().filter(|a| a.input() == input).map(|a| a.bits().end.saturating_sub(start).div_ceil(8) as u32).max()
    };
    let input_bytes = stored(true).unwrap_or_else(|| bytes(description.as_ref().map(|d| d.input_bytes), inputs));
    let output_bytes = stored(false).unwrap_or_else(|| bytes(description.as_ref().map(|d| d.output_bytes), outputs));
    let areas = if data.areas.is_empty() {
        [(true, input_bytes), (false, output_bytes)].into_iter().filter(|(_, b)| *b > 0).map(|(input, b)| AddressArea::new(input, data.start(input), b * 8)).collect()
    } else {
        data.areas.clone()
    };
    Module {
        card: card.to_string(),
        rack: parse_num(prj.plc.card_rack(data)).unwrap_or(0),
        slot: parse_num(&data.slot).unwrap_or(0),
        input_bytes,
        output_bytes,
        inputs_used: inputs.0,
        outputs_used: outputs.0,
        description,
        input_start: data.start(true),
        output_start: data.start(false),
        areas,
    }
}

/// The module of the card `card`, also of one without structure data.
pub fn card_module(prj: &Project, card: &str) -> Module {
    match prj.plc_cards.get(card) {
        Some(data) => module(prj, card, data),
        None => module(prj, card, &PlcCard::default()),
    }
}

/// The modules of `cards`, each as [`card_module`] gives it; the pages are read once for all of them.
pub fn card_modules(prj: &Project, cards: &[String]) -> Vec<Module> {
    let counts = counts_of(prj, |_| true);
    let none = PlcCard::default();
    cards.iter().map(|c| module_with(prj, c, prj.plc_cards.get(c).unwrap_or(&none), counts.get(c.as_str()).copied().unwrap_or_default())).collect()
}

/// Modules of the station of ID `station` (0: of no station), by rack and slot.
pub fn modules(prj: &Project, station: u64) -> Vec<Module> {
    let mut v: Vec<Module> = prj.plc_cards.iter().filter(|(_, c)| c.station == station).map(|(t, c)| module(prj, t, c)).collect();
    v.sort_by(|a, b| (a.rack, a.slot).cmp(&(b.rack, b.slot)).then_with(|| natural_cmp(&a.card, &b.card)));
    v
}

/// Slot of the head: 1 for controllers (slot 0: power supply), 0 for Rockwell
/// controllers and remote I/O.
pub fn head_slot(st: &Station) -> u32 {
    u32::from(st.kind == StationKind::Controller && st.scheme != Scheme::Rockwell)
}

/// Station of a card (if assigned to an existing one).
pub fn station_of<'a>(prj: &'a Project, card: &str) -> Option<&'a Station> {
    prj.plc_cards.get(card).and_then(|c| prj.plc.station_by_id(c.station))
}

/// Name of the address space a station's addresses are in: its controller's.
pub fn domain(prj: &Project, st: &Station) -> String {
    if let Some(c) = prj.plc.station_by_id(st.controller).filter(|_| st.kind != StationKind::Controller) {
        c.name.clone()
    } else {
        st.name.clone()
    }
}

/// Address space of a card ("" for cards without station).
pub fn card_domain(prj: &Project, card: &str) -> String {
    station_of(prj, card).map(|s| domain(prj, s)).unwrap_or_default()
}

/// Scheme of a card (that of its station).
pub fn scheme_of(prj: &Project, card: &str) -> Scheme {
    station_of(prj, card).map(|s| s.scheme).unwrap_or_default()
}

/// The scheme a new station gets: the project's setting.
pub fn default_scheme(prj: &Project) -> Scheme {
    Scheme::parse(&crate::settings::resolve(prj, crate::settings::PLC_SCHEME).0).unwrap_or_default()
}

/// Address of channel `n` of a card in the scheme of its station.
pub use crate::model::plc_hw::{card_address, sub_address, sub_word_address};

/// Analog (word) addresses of a card.
pub use crate::model::plc_hw::{card_word_address, parse_word_address, word_width};

/// Converts the addresses of all points to the schemes of their stations (same
/// channel). Returns the number of changed addresses.
pub fn convert_addresses(prj: &mut Project) -> usize {
    let mut changes = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for (si, s) in pg.symbols.iter().enumerate().filter(|(_, s)| !s.is_placement() && prj.symbol(&s.sym).is_some_and(|d|d.plc_channels.is_empty() && d.digital_input().is_some())) {
            let Some(a) = parse_address(&s.label) else { continue };
            let data = prj.plc_cards.get(&s.tag).cloned().unwrap_or_default();
            // Rockwell addresses count from the module already, others from the start byte of the card or subdevice.
            let sub = if a.slot.is_some() { 0 } else { crate::plc::counted_subdevice(prj, s, a.input) };
            let start = data.sub_start(sub, a.input);
            let n = if a.slot.is_some() { a.byte * 8 + a.bit } else { a.byte.saturating_sub(start) * 8 + a.bit };
            let new = sub_address(prj, &s.tag, sub, a.input, n);
            if new != s.label {
                changes.push((pi, si, new));
            }
        }
    }
    let n = changes.len();
    for (pi, si, a) in changes {
        prj.pages[pi].symbols[si].label = a;
    }
    n + crate::plc::channels::convert_addresses(prj) + crate::plc::convert_analog(prj)
}

/// Next address of a card for a new single point: the bit after its highest one; for
/// analog points the word after its highest one with the same prefix (`IW64`, `IW66`;
/// `AIW0`, `AIW2`; `AID0`, `AID4`), the first word after its digital bytes otherwise.
pub fn next_address(prj: &Project, card: &str, input: bool, analog: bool) -> String {
    let data = prj.plc_cards.get(card).cloned().unwrap_or_default();
    let start = if input { data.start_byte } else { data.output_byte.unwrap_or(data.start_byte) };
    let symbols = prj.symbol_table();
    let label = |&(pi, si): &(usize, usize)| prj.pages[pi].symbols[si].label.clone();
    if !analog {
        let max = prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.tag == card && !s.is_placement())
            .filter_map(|s| parse_address(&s.label))
            .filter(|a| a.input == input)
            .map(|a| if a.slot.is_some() { a.byte * 8 + a.bit } else { a.byte.saturating_sub(start) * 8 + a.bit })
            .max();
        return card_address(prj, card, input, max.map_or(0, |m| m + 1));
    }
    let labels: Vec<String> = crate::plc::single_points(prj, &symbols, card, input, true).iter().map(label).collect();
    let rockwell = scheme_of(prj, card) == Scheme::Rockwell;
    if let Some((prefix, byte)) = labels.iter().filter_map(|l| parse_word_address(l)).max_by_key(|(_, b)| *b).filter(|_| !rockwell) {
        return format!("{prefix}{}", byte + word_width(&prefix));
    }
    if let Some(n) = labels.iter().filter_map(|l| crate::plc::rockwell_channel(l)).max() {
        return card_word_address(prj, card, input, n + 1, None);
    }
    let digital_end = crate::plc::single_points(prj, &symbols, card, input, false).iter()
        .filter_map(|p| parse_address(&label(p)).filter(|a| a.slot.is_none()))
        .map(|a| a.byte + 1)
        .max();
    let n = digital_end.map_or(0, |end| end.saturating_sub(start).div_ceil(2));
    card_word_address(prj, card, input, n, None)
}

/// First bytes after the inputs and the outputs of all PLC points.
fn used_ends(prj: &Project) -> [u32; 2] {
    let symbols = prj.symbol_table();
    let mut ends = [0; 2];
    let mut add = |input: bool, end: u32| {
        let e = &mut ends[usize::from(!input)];
        *e = (*e).max(end);
    };
    for s in prj.pages.iter().flat_map(|p| &p.symbols) {
        let Some(def) = symbols.get(&s.sym).filter(|_| crate::plc::is_plc(&symbols, s)) else { continue };
        if let Some(input) = def.analog_input() {
            if let Some((prefix, byte)) = parse_word_address(&s.label) {
                add(input, byte + word_width(&prefix));
            }
        } else if let Some(a) = parse_address(&s.label).filter(|a| a.slot.is_none()) {
            add(a.input, a.byte + 1);
        }
    }
    for (pi, si, index) in crate::model::plc_hw::bindings::placed(prj) {
        let s = &prj.pages[pi].symbols[si];
        if let Some(a) = parse_address(&crate::plc::channels::value(s, "address", index)).filter(|a| a.slot.is_none()) {
            add(a.input, a.byte + 1);
        }
    }
    ends
}

/// A new card (no settings, no points yet) starts after the bytes the other cards use,
/// so that its addresses do not collide with theirs; an `analog` one on a word boundary.
pub fn claim_start_bytes(prj: &mut Project, card: &str, analog: bool) {
    let symbols = prj.symbol_table();
    if card.is_empty() || prj.plc_cards.contains_key(card) || prj.pages.iter().flat_map(|p| &p.symbols).any(|s| s.tag == card && crate::plc::is_plc(&symbols, s)) {
        return;
    }
    let [inputs, outputs] = used_ends(prj).map(|end| if analog { end.next_multiple_of(2) } else { end });
    if inputs > 0 || outputs > 0 {
        prj.plc_cards.insert(card.into(), PlcCard { start_byte: inputs, output_byte: (outputs != inputs).then_some(outputs), ..Default::default() });
    }
}

/// Removes a station; its cards become unassigned, its connections are removed.
pub fn remove_station(prj: &mut Project, name: &str) {
    prj.plc.remove_station(&mut prj.plc_cards, name);
}

/// Removes a bus system with its connections.
pub fn remove_network(prj: &mut Project, name: &str) {
    prj.plc.remove_network(name);
}

/// Connects two ports; replaces connections already on them.
pub fn connect(prj: &mut Project, a: PortRef, b: PortRef, cable: &str) -> Result<(), String> {
    prj.plc.connect(a, b, cable)
}

/// Port with the device tag of its station if there is one (`-A0:X1 P1`).
pub fn port_label(prj: &Project, p: &PortRef) -> String {
    match prj.plc.station_by_id(p.station).filter(|s| !s.tag.is_empty()) {
        Some(s) => format!("{}:{}", s.tag, p.port),
        None => prj.plc.port_text(p),
    }
}

/// Bus connections using a cable.
pub fn cable_links<'a>(prj: &'a Project, cable: &str) -> Vec<&'a BusConnection> {
    prj.plc.connections.iter().filter(|c| !cable.is_empty() && c.cable == cable).collect()
}

/// Bus kind of a connection: its bus system, otherwise the bus of the first port.
pub fn connection_bus(prj: &Project, c: &BusConnection) -> Option<BusKind> {
    prj.plc.bus(c.bus).map(|n| n.kind).or_else(|| {
        if let Some(p) = prj.plc.device_port(&c.a) {
            return Some(p.kind);
        }
        let st = prj.plc.station_by_id(c.a.station)?;
        ports(prj, st).into_iter().find(|p| p.name == c.a.port).map(|p| p.bus)
    })
}

/// The device a port is on: the head of its station or the device of its row; none without tag.
pub fn port_device<'a>(prj: &'a Project, p: &PortRef) -> Option<&'a str> {
    let tag = match prj.plc.device_port(p) {
        Some(d) => &d.device,
        None => &prj.plc.station_by_id(p.station)?.tag,
    };
    (!tag.is_empty()).then(|| tag.as_str())
}

/// Creates a bus cable (type, cores and cross-section of the bus) for every bus
/// connection without one. Returns the number of new cables.
pub fn create_cables(prj: &mut Project) -> usize {
    let mut n = 0;
    for i in 0..prj.plc.connections.len() {
        if prj.plc.connections[i].cable.is_empty() {
            add_bus_cable(prj, i);
            n += 1;
        }
    }
    n
}

/// Adds the cable of bus connection `i`: the cable named by the connection if it is
/// missing in the project, otherwise a new one with the next free tag.
pub fn add_bus_cable(prj: &mut Project, i: usize) {
    let c = prj.plc.connections[i].clone();
    let bus = connection_bus(prj, &c).unwrap_or_default();
    let (ty, cores, cs) = bus.cable();
    let description = format!("{} - {}", port_label(prj, &c.a), port_label(prj, &c.b));
    let tag = crate::ops::add_cable(prj, "");
    let cable = prj.cables.iter_mut().find(|x| x.tag == tag).unwrap();
    if !c.cable.is_empty() {
        cable.tag = c.cable.to_string();
    }
    cable.cable_type = ty.into();
    cable.cores = cores.into();
    cable.cross_section = cs.into();
    cable.bus = Some(bus);
    cable.description = description;
    prj.plc.connections[i].cable.set(cable.tag.clone());
}

// ------------------------------------------------------------------ automatic configuration

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AutoResult {
    pub stations: usize,
    pub networks: usize,
    pub assigned: usize,
    pub addresses: usize,
    pub connections: usize,
    pub cables: usize,
}

fn next_name(prj: &Project, base: &str) -> String {
    (1..).map(|i| format!("{base}{i}")).find(|n| prj.plc.station(n).is_none() && prj.plc.network(n).is_none()).unwrap()
}

fn ip_add(base: &str, n: u32) -> Option<String> {
    let parts: Vec<u32> = base.split('.').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let [a, b, c, d] = parts[..] else { return None };
    let v = (a << 24 | b << 16 | c << 8 | d).checked_add(n)?;
    Some(format!("{}.{}.{}.{}", v >> 24, (v >> 16) & 255, (v >> 8) & 255, v & 255))
}

/// Builds the hardware configuration from the schematic and the parts: stations for
/// CPUs and bus couplers (or one generic PLC), bus systems, assignment of the cards,
/// racks and slots, start addresses from the module sizes, addresses of all points,
/// device numbers and IP addresses and a line topology for networks without
/// connections (with `cables`: a bus cable for each connection without one).
/// Existing settings are kept where they are consistent.
pub fn auto_configure(prj: &mut Project, cables: bool) -> AutoResult {
    let mut res = AutoResult::default();
    let cards = crate::plc::cards(prj);

    // Heads (CPUs, couplers) found in the parts of the devices.
    let mut heads: Vec<(String, DeviceDescription)> = Vec::new();
    for tag in prj.devices.keys() {
        if let Some(d) = description_of(prj, tag).filter(|d| d.kind.head()) {
            heads.push((tag.clone(), d));
        }
    }
    for (tag, d) in heads {
        if prj.plc.stations.iter().any(|s| s.tag == tag) {
            continue;
        }
        let (kind, base) = if d.kind == ModuleKind::Cpu { (StationKind::Controller, "PLC") } else { (StationKind::IoDevice, "IO") };
        let name = next_name(prj, base);
        let id = prj.new_id();
        let scheme = default_scheme(prj);
        prj.plc.stations.push(Station { id, name, kind, scheme, tag: tag.into(), device: d.id.clone(), ..Default::default() });
        res.stations += 1;
    }
    if prj.plc.stations.is_empty() && !cards.is_empty() {
        let name = next_name(prj, "PLC");
        let id = prj.new_id();
        let scheme = default_scheme(prj);
        prj.plc.stations.push(Station { id, name, scheme, device: "GEN.CPU-PN".into(), ..Default::default() });
        res.stations += 1;
    }
    if !prj.plc.stations.iter().any(|s| s.kind == StationKind::Controller) {
        return res;
    }

    // Bus systems: one per bus kind of the station heads.
    for i in 0..prj.plc.stations.len() {
        let st = prj.plc.stations[i].clone();
        if prj.plc.bus(st.bus).is_some() {
            continue;
        }
        let Some(bus) = station_description(prj, &st).and_then(|d| d.bus()) else { continue };
        let net = match prj.plc.networks.iter().find(|n| n.kind == bus) {
            Some(n) => n.id,
            None => {
                let name = next_name(prj, if bus == BusKind::EtherCat { "ECAT_" } else { "BUS_" });
                let subnet = if bus.ethernet() { "192.168.0.0".to_string() } else { String::new() };
                let id = prj.new_id();
                prj.plc.networks.push(BusSystem { id, name, kind: bus, subnet });
                res.networks += 1;
                id
            }
        };
        prj.plc.stations[i].bus = net;
        prj.plc.stations[i].network_name.clear();
    }
    // Remote I/O without controller: the controller in the same network.
    for i in 0..prj.plc.stations.len() {
        let st = &prj.plc.stations[i];
        if st.kind == StationKind::Controller || prj.plc.station_by_id(st.controller).is_some() {
            continue;
        }
        let ctrl = prj.plc.stations.iter().filter(|c| c.kind == StationKind::Controller);
        let ctrl = ctrl.clone().find(|c| c.bus == st.bus).or_else(|| ctrl.clone().next()).map(|c| c.id);
        prj.plc.stations[i].controller = ctrl.unwrap_or_default();
        prj.plc.stations[i].controller_name.clear();
    }

    // Cards without (existing) station go to the first controller.
    let first = prj.plc.stations.iter().find(|s| s.kind == StationKind::Controller).map(|s| s.id).unwrap_or_default();
    for card in &cards {
        let data = prj.plc_cards.entry(card.clone()).or_default();
        if !prj.plc.stations.iter().any(|s| s.id == data.station) {
            data.station = first;
            data.station_name.clear();
            res.assigned += 1;
        }
    }

    // Slots, consecutive after the head, in the present order.
    let stations = prj.plc.stations.clone();
    for st in &stations {
        let first_slot = head_slot(st) + 1;
        let mut list: Vec<String> = prj.plc_cards.iter().filter(|(_, c)| c.station == st.id).map(|(t, _)| t.clone()).collect();
        list.sort_by(|a, b| {
            let key = |t: &str| parse_num(&prj.plc_cards[t].slot).unwrap_or(u32::MAX);
            key(a).cmp(&key(b)).then_with(|| natural_cmp(a, b))
        });
        for (i, card) in list.iter().enumerate() {
            let c = prj.plc_cards.get_mut(card).unwrap();
            (c.rack, c.rack_number, c.slot) = (0, "0".into(), (first_slot + i as u32).to_string());
        }
    }
    prj.settle_racks();

    // Start addresses per address space: controller first, then its remote I/O.
    let mut order: Vec<&Station> = stations.iter().collect();
    order.sort_by(|a, b| {
        let (da, db) = (domain(prj, a), domain(prj, b));
        da.cmp(&db).then((a.kind != StationKind::Controller).cmp(&(b.kind != StationKind::Controller))).then(a.device_number.cmp(&b.device_number)).then_with(|| natural_cmp(&a.name, &b.name))
    });
    let mut next: HashMap<String, (u32, u32)> = HashMap::new();
    for st in order {
        let dom = domain(prj, st);
        for m in modules(prj, st.id) {
            let (ni, no) = next.entry(dom.clone()).or_insert((0, 0));
            let c = prj.plc_cards.get_mut(&m.card).unwrap();
            let old = c.clone();
            let (ib, ob) = (m.input_bytes, m.output_bytes);
            (c.start_byte, c.output_byte) = match (ib > 0, ob > 0) {
                (false, true) => (*no, None),
                (true, true) if *ni != *no => (*ni, Some(*no)),
                _ => (*ni, None),
            };
            c.follow_starts(&old);
            *ni += ib;
            *no += ob;
        }
    }
    for card in prj.plc_cards.keys().cloned().collect::<Vec<_>>() {
        res.addresses += crate::plc::readdress(prj, &card);
    }

    // Device numbers, IP addresses and a line topology per network.
    for net in prj.plc.networks.clone() {
        let mut members: Vec<usize> = (0..prj.plc.stations.len()).filter(|&i| prj.plc.stations[i].bus == net.id).collect();
        members.sort_by_key(|&i| (prj.plc.stations[i].kind != StationKind::Controller, prj.plc.stations[i].device_number, i));
        let mut used: Vec<u32> = members.iter().map(|&i| prj.plc.stations[i].device_number).filter(|n| *n > 0).collect();
        for &i in &members {
            let st = &mut prj.plc.stations[i];
            if st.kind != StationKind::Controller && st.device_number == 0 {
                st.device_number = (1..).find(|n| !used.contains(n)).unwrap();
                used.push(st.device_number);
            }
        }
        if net.kind.ethernet() {
            for &i in &members {
                if prj.plc.stations[i].address.is_empty() {
                    let n = prj.plc.stations[i].device_number;
                    let taken: Vec<String> = prj.plc.stations.iter().map(|s| s.address.clone()).collect();
                    let ip = (n + 1..n + 255).filter_map(|k| ip_add(&net.subnet, k)).find(|ip| !taken.contains(ip));
                    prj.plc.stations[i].address = ip.unwrap_or_default();
                }
            }
        }
        if members.len() < 2 || prj.plc.connections.iter().any(|c| c.bus == net.id) {
            continue;
        }
        for w in members.windows(2) {
            let (a, b) = (prj.plc.stations[w[0]].clone(), prj.plc.stations[w[1]].clone());
            let (pa, pb) = (ports(prj, &a), ports(prj, &b));
            let out = pa.get(1).or(pa.first()).map(|p| p.name.clone()).unwrap_or_default();
            let inp = pb.first().map(|p| p.name.clone()).unwrap_or_default();
            prj.plc.connections.push(BusConnection { bus: net.id, a: PortRef::new(a.id, &out), b: PortRef::new(b.id, &inp), ..Default::default() });
            res.connections += 1;
        }
    }
    if cables {
        res.cables = create_cables(prj);
    }
    res
}

// ------------------------------------------------------------------ checks

/// The bus ports of devices without station.
fn device_port_problems(prj: &Project, v: &mut Vec<Issue>) {
    let hw = &prj.plc;
    let known: BTreeSet<String> = if hw.ports.is_empty() { BTreeSet::new() } else { prj.all_tags().into_iter().chain(prj.unplaced_tags().map(Into::into)).collect() };
    for (i, p) in hw.ports.iter().enumerate() {
        if !known.contains(p.device.as_str()) {
            v.push(crate::issue!(Severity::Error, None, "Bus port {}: the device does not exist", p.text()));
        } else if hw.stations.iter().any(|s| s.tag == p.device) {
            v.push(crate::issue!(Severity::Warning, None, "Bus port {}: the device is a station, which has ports of its own", p.text()));
        }
        if hw.ports[..i].iter().any(|o| o.device == p.device && o.name == p.name) {
            v.push(crate::issue!(Severity::Error, None, "Bus port {} exists more than once", p.text()));
        }
        if !p.network_name.is_empty() {
            v.push(crate::issue!(Severity::Error, None, "Bus port {}: bus system {} does not exist", p.text(), p.network_name));
        } else if let Some(net) = hw.bus(p.bus) {
            if net.kind != p.kind {
                v.push(crate::issue!(Severity::Warning, None, "{}: port {} is not a {} port", p.device, p.name, net.kind.title()));
            }
        } else if p.bus != 0 {
            v.push(crate::issue!(Severity::Error, None, "Bus port {}: its bus system was deleted", p.text()));
        }
    }
}

/// The addresses on each bus system and what is not connected to it.
fn network_problems(hw: &Hardware, v: &mut Vec<Issue>) {
    for net in &hw.networks {
        let members: Vec<&Station> = hw.stations.iter().filter(|s| s.bus == net.id).collect();
        // The ports of a device may share its address.
        let on_net: Vec<&BusPort> = hw.ports.iter().filter(|p| p.bus == net.id).collect();
        let mut used: Vec<(&str, &str)> = members.iter().map(|s| (s.address.as_str(), s.name.as_str())).collect();
        for p in &on_net {
            let own = (p.address.as_str(), p.device.as_str());
            if !used[members.len()..].contains(&own) {
                used.push(own);
            }
        }
        for (i, a) in used.iter().enumerate() {
            if let Some(b) = used[i + 1..].iter().find(|b| !a.0.is_empty() && b.0 == a.0) {
                v.push(crate::issue!(Severity::Error, None, "Address {} is used by {} and {}", a.0, a.1, b.1));
            }
        }
        let linked = hw.connections.iter().any(|c| c.bus == net.id);
        for st in &members {
            if linked && !hw.connections.iter().any(|c| c.a.station == st.id || c.b.station == st.id) {
                v.push(crate::issue!(Severity::Warning, None, "Station {} is not connected to bus {}", st.name, net.name));
            }
        }
        // A device is connected with one of its ports.
        let connected: BTreeSet<&str> = hw.connections.iter().flat_map(|c| [&c.a, &c.b]).filter_map(|p| hw.device_port(p)).filter(|p| p.bus == net.id).map(|p| p.device.as_str()).collect();
        let devices: BTreeSet<&str> = on_net.iter().map(|p| p.device.as_str()).collect();
        for tag in devices.difference(&connected).filter(|_| linked) {
            v.push(crate::issue!(Severity::Warning, None, "Device {} is not connected to bus {}", tag, net.name));
        }
    }
}

/// Consistency of the hardware configuration.
pub fn problems(prj: &Project) -> Vec<Issue> {
    let hw = &prj.plc;
    let mut v = Vec::new();
    let err = |message: String| Issue::plain(Severity::Error, message, None);
    let mut names = BTreeMap::new();
    for st in &hw.stations {
        *names.entry(st.name.as_str()).or_insert(0) += 1;
    }
    for (name, n) in names {
        if n > 1 {
            v.push(crate::issue!(Severity::Error, None, "Station name {} is used {} times", name, n));
        }
    }
    for st in &hw.stations {
        if !st.network_name.is_empty() {
            v.push(crate::issue!(Severity::Error, None, "Station {}: bus system {} does not exist", st.name, st.network_name));
        } else if st.bus != 0 && hw.bus(st.bus).is_none() {
            v.push(crate::issue!(Severity::Error, None, "Station {}: its bus system was deleted", st.name));
        }
        // A controller named by an older file that no station has is no controller either.
        if st.kind == StationKind::IoDevice && hw.station_by_id(st.controller).is_none() {
            v.push(crate::issue!(Severity::Warning, None, "Remote I/O {} has no controller", st.name));
        }
    }
    for card in crate::plc::cards(prj) {
        if !hw.stations.is_empty() && prj.plc_cards.get(&card).is_none_or(|d| d.station == 0 && d.station_name.is_empty()) {
            v.push(crate::issue!(Severity::Warning, None, "PLC card {} is not assigned to a station", card));
        }
    }
    for (card, data) in &prj.plc_cards {
        if !data.station_name.is_empty() {
            v.push(crate::issue!(Severity::Error, None, "PLC card {}: station {} does not exist", card, data.station_name));
        } else if data.station != 0 && hw.station_by_id(data.station).is_none() {
            v.push(crate::issue!(Severity::Error, None, "PLC card {}: its station was deleted", card));
        }
        // Racks (roadmap 2.30 PR 3): a card on a rack its station lacks, a slot beyond the rack's.
        let Some(st) = hw.station_by_id(data.station) else { continue };
        match st.racks.iter().find(|r| if data.rack_number.is_empty() { data.rack != 0 && r.id == data.rack } else { r.number == data.rack_number }) {
            Some(r) => {
                let slot = parse_num(&data.slot).unwrap_or(0);
                if r.slots > 0 && slot >= r.slots {
                    v.push(crate::issue!(Severity::Error, None, "PLC card {}: slot {} is beyond the {} slots of rack {} of {}", card, slot, r.slots, r.number, st.name));
                }
            }
            None if !data.rack_number.is_empty() => v.push(crate::issue!(Severity::Error, None, "PLC card {}: rack {} of station {} does not exist", card, data.rack_number, st.name)),
            None if data.rack != 0 => v.push(crate::issue!(Severity::Error, None, "PLC card {}: its rack was deleted", card)),
            None => {}
        }
    }
    // Slots, channels, address areas.
    // Address space -> card, its areas
    let mut ranges: BTreeMap<String, Vec<(String, Vec<AddressArea>)>> = BTreeMap::new();
    for st in &hw.stations {
        let mods = modules(prj, st.id);
        for (i, a) in mods.iter().enumerate() {
            if let Some(b) = mods[i + 1..].iter().find(|b| (b.rack, b.slot) == (a.rack, a.slot)) {
                v.push(crate::issue!(Severity::Error, None, "{}: slot {} of rack {} is used by {} and {}", st.name, a.slot, a.rack, a.card, b.card));
            }
            if let Some(d) = &a.description {
                if a.inputs_used > d.inputs {
                    v.push(crate::issue!(Severity::Error, None, "{}: {} inputs used, the module has {}", a.card, a.inputs_used, d.inputs));
                }
                if a.outputs_used > d.outputs {
                    v.push(crate::issue!(Severity::Error, None, "{}: {} outputs used, the module has {}", a.card, a.outputs_used, d.outputs));
                }
            }
            ranges.entry(domain(prj, st)).or_default().push((a.card.clone(), a.areas.clone()));
        }
        if let Some(d) = station_description(prj, st).filter(|d| d.slots > 0) {
            if mods.len() as u32 > d.slots {
                v.push(crate::issue!(Severity::Error, None, "{}: {} modules, the head has {} slots", st.name, mods.len(), d.slots));
            }
        }
    }
    for list in ranges.values() {
        for (i, a) in list.iter().enumerate() {
            for b in &list[i + 1..] {
                if a.1.iter().any(|x| b.1.iter().any(|y| x.overlaps(y))) {
                    v.push(crate::issue!(Severity::Error, None, "Address ranges of {} and {} overlap", a.0, b.0));
                }
            }
        }
    }
    structure_problems(prj, &mut v);
    device_port_problems(prj, &mut v);
    network_problems(hw, &mut v);
    // Port -> cables on it, cables the port takes.
    let mut seen: HashMap<&PortRef, (usize, usize)> = HashMap::new();
    let mut cable_use: BTreeMap<&str, usize> = BTreeMap::new();
    for c in &hw.connections {
        let bus = connection_bus(prj, c);
        if !c.cable.is_empty() {
            *cable_use.entry(c.cable.as_str()).or_default() += 1;
            match prj.cable(&c.cable) {
                None => v.push(crate::issue!(Severity::Warning, None, "Bus connection {} - {}: cable {} does not exist", hw.port_text(&c.a), hw.port_text(&c.b), c.cable)),
                Some(cable) => {
                    if let (Some(cb), Some(b)) = (cable.bus, bus) {
                        if cb != b {
                            v.push(crate::issue!(Severity::Warning, None, "Cable {} is a {} cable on a {} connection", cable.tag, cb.title(), b.title()));
                        }
                    }
                }
            }
        }
        for p in [&c.a, &c.b] {
            let e = seen.entry(p).or_insert((0, 1));
            e.0 += 1;
            e.1 = e.1.max(bus.map(|b| b.cables_per_port()).unwrap_or(1));
            if let Some(port) = hw.device_port(p) {
                // On its own bus system the kind is checked above.
                if let Some(net) = hw.bus(c.bus).filter(|n| n.id != port.bus && n.kind != port.kind) {
                    v.push(crate::issue!(Severity::Warning, None, "{}: port {} is not a {} port", port.device, port.name, net.kind.title()));
                }
                continue;
            }
            if p.device_port != 0 || !p.device_name.is_empty() {
                v.push(crate::issue!(Severity::Error, None, "Bus connection {} - {}: a bus port was deleted", hw.port_text(&c.a), hw.port_text(&c.b)));
                continue;
            }
            let Some(st) = hw.station_by_id(p.station).filter(|_| p.station_name.is_empty()) else {
                v.push(crate::issue!(Severity::Error, None, "Bus connection to {}: the station does not exist", hw.port_text(p)));
                continue;
            };
            let list = ports(prj, st);
            match list.iter().find(|x| x.name == p.port) {
                None => v.push(crate::issue!(Severity::Warning, None, "{}: the station has no port {}", st.name, p.port)),
                Some(port) => {
                    if let Some(net) = hw.bus(c.bus).filter(|n| n.kind != port.bus) {
                        v.push(crate::issue!(Severity::Warning, None, "{}: port {} is not a {} port", st.name, p.port, net.kind.title()));
                    }
                }
            }
        }
    }
    let mut full: Vec<(&&PortRef, &(usize, usize))> = seen.iter().filter(|(_, (n, limit))| n > limit).collect();
    full.sort();
    for (p, (_, limit)) in full {
        let p = hw.port_text(p);
        v.push(err(if *limit > 1 { tr_fmt!("Port {} has more than {} cables", p, limit) } else { tr_fmt!("Port {} is connected more than once", p) }));
    }
    for (cable, n) in cable_use.into_iter().filter(|(_, n)| *n > 1) {
        v.push(crate::issue!(Severity::Warning, None, "Cable {} is used for {} bus connections", cable, n));
    }
    v
}

/// The cards on the rack of ID `rack` in the order of its rack table (E-10-095): those with a sort
/// key by it, then the others by slot and tag.
pub fn rack_cards(prj: &Project, rack: u64) -> Vec<String> {
    let mut v: Vec<(&String, &PlcCard)> = prj.plc_cards.iter().filter(|(_, c)| rack != 0 && c.rack == rack).collect();
    let slot = |c: &PlcCard| parse_num(&c.slot).unwrap_or(u32::MAX);
    v.sort_by(|(ta, a), (tb, b)| {
        (a.sort_key.is_empty(), &a.sort_key, slot(a)).cmp(&(b.sort_key.is_empty(), &b.sort_key, slot(b))).then_with(|| natural_cmp(ta, tb))
    });
    v.into_iter().map(|(t, _)| t.clone()).collect()
}

/// A PLC device (E-10-004): a PLC box of the schematic, a card configured already or a device with a PLC
/// part (one with a device description or with functions of PLC points), placed or not. Asked for the selected
/// device in every frame: only the symbols with its tag are looked up.
pub fn is_plc_device(prj: &Project, tag: &str) -> bool {
    use crate::parts::FnKind;
    if tag.is_empty() {
        return false;
    }
    if prj.plc_cards.get(tag).is_some() || description_of(prj, tag).is_some() {
        return true;
    }
    let symbols = prj.symbol_table();
    if prj.pages.iter().flat_map(|p| p.symbols.iter()).any(|s| s.tag == tag && crate::plc::is_plc(&symbols, s)) {
        return true;
    }
    let functions = crate::parts::available_functions(prj, None, tag);
    functions.iter().any(|t| matches!(t.kind, FnKind::PlcInput | FnKind::PlcOutput | FnKind::PlcAnalogInput | FnKind::PlcAnalogOutput))
}

/// A row of the rack table (E-10-083): a card of a rack, in the order of [`rack_cards`].
#[derive(Clone, Debug, PartialEq)]
pub struct RackRow {
    pub card: String,
    /// The slot: its position in the rack.
    pub slot: String,
    /// The order number of its device description, else the name of the description.
    pub type_designation: String,
    /// The card name (`PlcCard::description`).
    pub name: String,
    /// The roles of its structure data, untranslated: `tr` where they are shown.
    pub roles: Vec<&'static str>,
}

/// The rows of the table of the rack of ID `rack`.
pub fn rack_rows(prj: &Project, rack: u64) -> Vec<RackRow> {
    rack_cards(prj, rack)
        .into_iter()
        .map(|card| {
            let c = &prj.plc_cards[card.as_str()];
            let type_designation = description_of(prj, &card).map(|d| if d.order_number.is_empty() { d.name } else { d.order_number }).unwrap_or_default();
            RackRow { slot: c.slot.clone(), type_designation, name: c.description.clone(), roles: roles(c), card }
        })
        .collect()
}

/// The roles of the structure data of a card (E-10-109), untranslated.
pub fn roles(c: &PlcCard) -> Vec<&'static str> {
    [
        (c.cpu, tr_const!("CPU")),
        (c.bus_coupler, tr_const!("Bus coupler")),
        (c.power_supply, tr_const!("Power supply")),
        (c.bus_distributor, tr_const!("Bus distributor")),
        (c.on_head, tr_const!("On the head station")),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .map(|(_, t)| t)
    .collect()
}

/// Puts `card` before `before` in the table of its rack (None: at the end); only sort keys change.
pub fn move_card(prj: &mut Project, card: &str, before: Option<&str>) -> Result<(), String> {
    let rack = prj.plc_cards.get(card).map(|c| c.rack).filter(|r| *r != 0).ok_or_else(|| tr_fmt!("PLC card {} is on no rack", card))?;
    let order = rack_cards(prj, rack);
    let at = |t: &str| order.iter().position(|o| o == t);
    let before = match before {
        Some(b) => Some(at(b).ok_or_else(|| tr_fmt!("PLC card {} is not on the rack of {}", b, card))?),
        None => None,
    };
    let mut keys: Vec<String> = order.iter().map(|t| prj.plc_cards[t.as_str()].sort_key.clone()).collect();
    openecraft_model::sort_key::place(&mut keys, at(card).unwrap_or_default(), before);
    for (t, k) in order.iter().zip(keys) {
        if let Some(c) = prj.plc_cards.get_mut(t.as_str()) {
            c.sort_key = k;
        }
    }
    Ok(())
}

/// Numbers the slots of the cards of the rack `rack` in the order of its table from `start` by
/// `step`; `only` limits it to those cards (E-10-095). Returns the cards numbered.
pub fn number_rack(prj: &mut Project, rack: u64, start: u32, step: u32, only: &[String]) -> usize {
    let mut slot = start;
    let mut n = 0;
    for t in rack_cards(prj, rack).into_iter().filter(|t| only.is_empty() || only.contains(t)) {
        if let Some(c) = prj.plc_cards.get_mut(t.as_str()) {
            c.slot = slot.to_string();
            slot = slot.saturating_add(step);
            n += 1;
        }
    }
    n
}

/// The PLC structure (F10.1): configuration projects, CPUs, head stations and subdevices.
fn structure_problems(prj: &Project, v: &mut Vec<Issue>) {
    let hw = &prj.plc;
    let mut names = BTreeMap::new();
    for c in &hw.configurations {
        *names.entry(c.name.as_str()).or_insert(0) += 1;
    }
    for (name, n) in names.into_iter().filter(|(_, n)| *n > 1) {
        v.push(crate::issue!(Severity::Error, None, "Configuration project name {} is used {} times", name, n));
    }
    for st in &hw.stations {
        if !st.configuration_name.is_empty() {
            v.push(crate::issue!(Severity::Error, None, "Station {}: configuration project {} does not exist", st.name, st.configuration_name));
        } else if st.configuration != 0 && hw.configurations.iter().all(|c| c.id != st.configuration) {
            v.push(crate::issue!(Severity::Error, None, "Station {}: its configuration project was deleted", st.name));
        }
    }
    let rack_of = |c: &PlcCard| hw.card_rack(c).to_string();
    // Every configuration project needs a CPU on a main rack (E-10-003); a card without rack counts as on it.
    for conf in &hw.configurations {
        let stations: Vec<u64> = hw.stations.iter().filter(|s| s.configuration == conf.id).map(|s| s.id).collect();
        let cpu = prj.plc_cards.values().any(|c| c.cpu && stations.contains(&c.station) && matches!(rack_of(c).as_str(), "" | "0"));
        if !stations.is_empty() && !cpu {
            v.push(crate::issue!(Severity::Warning, None, "Configuration project {} has no CPU on a main rack", conf.name));
        }
    }
    // A CPU by configuration project, station and CPU identifier (E-10-003).
    let mut cpus: BTreeMap<(String, String, String), Vec<&str>> = BTreeMap::new();
    for (tag, c) in prj.plc_cards.iter().filter(|(_, c)| c.cpu) {
        if c.cpu_name.is_empty() {
            v.push(crate::issue!(Severity::Warning, None, "PLC card {} is a CPU without a CPU name", tag));
            continue;
        }
        let conf = hw.station_by_id(c.station).map(|s| hw.station_configuration(s).to_string()).unwrap_or_default();
        cpus.entry((conf, hw.card_station(c).to_string(), c.cpu_name.clone())).or_default().push(tag);
    }
    for ((_, _, name), tags) in cpus.into_iter().filter(|(_, t)| t.len() > 1) {
        v.push(crate::issue!(Severity::Error, None, "CPU name {} is used by {} and {}", name, tags[0], tags[1]));
    }
    for (tag, c) in &prj.plc_cards {
        if c.on_head && !c.is_head() && (c.rack == 0 || !prj.plc_cards.values().any(|o| o.rack == c.rack && o.is_head())) {
            v.push(crate::issue!(Severity::Warning, None, "PLC card {} is placed on a head station its rack does not have", tag));
        }
        for (i, s) in c.subdevices.iter().enumerate() {
            if !(1..=MAX_SUBDEVICES).contains(&s.index) {
                v.push(crate::issue!(Severity::Error, None, "PLC card {}: subdevice index {} is not between 1 and 12", tag, s.index));
            }
            if s.name.trim().is_empty() || s.position.trim().is_empty() {
                v.push(crate::issue!(Severity::Error, None, "PLC card {}: subdevice {} needs a name and a position", tag, s.index));
            }
            if let Some(o) = c.subdevices[i + 1..].iter().find(|o| o.index == s.index) {
                v.push(crate::issue!(Severity::Error, None, "PLC card {}: subdevice index {} is used twice", tag, o.index));
            }
            if let Some(o) = c.subdevices[i + 1..].iter().find(|o| !s.position.trim().is_empty() && o.position.trim() == s.position.trim()) {
                v.push(crate::issue!(Severity::Error, None, "PLC card {}: subdevices {} and {} have the position {}", tag, s.index, o.index, o.position));
            }
        }
    }
    // A point is addressed from the subdevice it names (E-10-157).
    let symbols = prj.symbol_table();
    for s in prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| crate::plc::is_plc(&symbols, s)) {
        let sub = crate::plc::point_subdevice(prj, s);
        if sub != 0 && !prj.plc_cards.get(&s.tag).is_some_and(|c| c.subdevices.iter().any(|d| d.index == sub)) {
            v.push(crate::issue!(Severity::Warning, None, "A PLC point of {} names subdevice {}, which its card does not have", s.tag, sub));
        }
    }
}

/// A function in a drive (E-10-008, E-10-154).
#[derive(Clone, Debug, PartialEq)]
pub struct DriveFunction {
    /// The name of the drive, a value of `function.drive`.
    pub drive: String,
    /// The index of that value, 1 to [`MAX_DRIVES`].
    pub index: u16,
    /// Hidden ID of the function.
    pub function: u64,
    pub tag: String,
    /// `function.drive_device_type`, else that of its part.
    pub device_type: String,
    pub page: usize,
}

/// The functions of the drives, by drive name and then tag; a function in several drives is listed in each.
pub fn drives(prj: &Project) -> Vec<DriveFunction> {
    let Some(id) = crate::properties::def(prj, "function.drive").map(|d| d.id) else { return Vec::new() };
    let mut v = Vec::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for s in pg.symbols.iter().filter(|s| !s.is_placement()) {
            let names: Vec<(u16, String)> = prj.property_rows.of_object(s.id).filter(|(p, _, _)| *p == id)
                .map(|(_, i, value)| (i, crate::properties::rows::text_of(value).trim().to_string())).filter(|(_, t)| !t.is_empty()).collect();
            if names.is_empty() {
                continue;
            }
            let device_type = crate::properties::get(prj, &crate::properties::Object::Function(s.id), "function.drive_device_type");
            v.extend(names.into_iter().map(|(index, drive)| DriveFunction { drive, index, function: s.id, tag: s.tag.clone(), device_type: device_type.clone(), page: pi }));
        }
    }
    v.sort_by(|a, b| natural_cmp(&a.drive, &b.drive).then_with(|| natural_cmp(&a.tag, &b.tag)));
    v
}

/// Behaviour of [`Hardware`] that needs more than the model.
pub trait HardwareExt {
    /// Removes a station; its cards of `cards` become unassigned, its remote I/O loses its
    /// controller, its connections are removed.
    fn remove_station(&mut self, cards: &mut ByDevice<PlcCard>, name: &str);
}

impl HardwareExt for Hardware {
    fn remove_station(&mut self, cards: &mut ByDevice<PlcCard>, name: &str) {
        let id = self.station_id(name);
        // Its cards keep the number of their rack, which goes with the station.
        for c in cards.values_mut().filter(|c| id != 0 && c.station == id) {
            self.leave_station(c);
        }
        self.stations.retain(|s| s.name != name);
        if id == 0 {
            return;
        }
        for st in self.stations.iter_mut().filter(|s| s.controller == id) {
            st.controller = 0;
        }
        self.connections.retain(|c| c.a.station != id && c.b.station != id);
    }
}
