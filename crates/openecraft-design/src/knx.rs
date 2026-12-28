//! KNX TP: the KNX devices of a project with their individual addresses (the device property
//! `device.bus_address`, `area.line.device`), the lines they form, the bus current their parts
//! draw against the KNX power supplies of each line, and the numbering of the addresses of a line.
//! A device is a KNX device when a part assigned to it is (`Bus: KNX` in its technical data,
//! [`openecraft_parts::knx`]) or its fieldbus is KNX.

use crate::issue::{Issue, Severity};
use crate::model::Project;
use crate::parts::{self, Part};
use openecraft_parts::knx as data;
pub use openecraft_parts::knx::Address;
use std::collections::{BTreeMap, HashMap};

/// The device property that holds the individual address.
pub const ADDRESS: &str = "device.bus_address";
/// The device property of the fieldbus; `KNX` makes a device without KNX parts one.
pub const FIELDBUS: &str = "device.fieldbus";

/// A KNX device of the project.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    pub tag: String,
    /// The individual address as entered.
    pub address_text: String,
    /// The individual address, if the text is one.
    pub address: Option<Address>,
    /// The part numbers of its KNX parts.
    pub parts: Vec<String>,
    /// The description of its first KNX part.
    pub description: String,
    /// Bus current it draws in mA; parts without a value count [`data::DEFAULT_BUS_CURRENT_MA`].
    pub bus_current: f32,
    /// Whether every KNX part of it states its bus current.
    pub current_known: bool,
    /// Current its power supplies give to the bus in mA (0 for other devices).
    pub supply: f32,
    /// Its placed functions paired with a function template, and the templates of its parts.
    pub functions: (usize, usize),
    /// Where its first function is placed: page index and symbol id.
    pub at: Option<(usize, u64)>,
}

impl Device {
    pub fn is_supply(&self) -> bool {
        self.supply > 0.0
    }
}

/// The resolved parts of device `tag` in the project, each as often as it is assigned.
fn device_parts<'a>(prj: &'a Project, tag: &str) -> Vec<std::borrow::Cow<'a, Part>> {
    let find = |n: &str| prj.parts.iter().find(|p| p.number == n);
    let Some(d) = prj.devices.get(tag) else { return Vec::new() };
    d.parts
        .iter()
        .filter_map(|r| find(&r.number).map(|p| (openecraft_parts::variant::resolve(p, &find), r.quantity())))
        .flat_map(|(p, n)| std::iter::repeat_n(p, n as usize))
        .collect()
}

/// The KNX devices of the project by tag.
pub fn devices(prj: &Project) -> Vec<Device> {
    let mut first: HashMap<&str, (usize, u64)> = HashMap::new();
    for (pi, pg) in prj.pages.iter().enumerate() {
        for s in pg.symbols.iter().filter(|s| !s.tag.is_empty() && !s.is_placement()) {
            first.entry(s.tag.as_str()).or_insert((pi, s.id));
        }
    }
    let mut out = Vec::new();
    for tag in prj.devices.keys() {
        let all = device_parts(prj, tag);
        let knx: Vec<&Part> = all.iter().map(AsRef::as_ref).filter(|p| data::is_knx(p)).collect();
        let fieldbus = prj.device_own(tag, FIELDBUS).is_some_and(|v| v.trim().eq_ignore_ascii_case("KNX"));
        if knx.is_empty() && !fieldbus {
            continue;
        }
        let address_text = prj.device_own(tag, ADDRESS).map(|v| v.trim().to_string()).unwrap_or_default();
        let currents: Vec<Option<f32>> = knx.iter().map(|p| data::bus_current(p)).collect();
        let pairing = parts::pair_templates(prj, None, tag);
        // The rated current set for a power supply comes before those of its parts, in mA.
        let of_parts: f32 = knx.iter().filter_map(|p| data::supply_current(p)).sum();
        let supply = crate::ratings::own_current(prj, tag).filter(|_| of_parts > 0.0).map_or(of_parts, |i| i * 1000.0);
        out.push(Device {
            tag: tag.clone(),
            address: Address::parse(&address_text),
            address_text,
            parts: knx.iter().map(|p| p.number.clone()).collect(),
            description: knx.first().map(|p| p.description_in(&prj.languages.source).to_string()).unwrap_or_default(),
            bus_current: if knx.is_empty() { data::DEFAULT_BUS_CURRENT_MA } else { currents.iter().map(|c| c.unwrap_or(data::DEFAULT_BUS_CURRENT_MA)).sum() },
            current_known: !knx.is_empty() && currents.iter().all(Option::is_some),
            supply,
            functions: (pairing.pairs.len(), pairing.pairs.len() + pairing.open.len()),
            at: first.get(tag.as_str()).copied(),
        });
    }
    out
}

/// The devices of each line: by the line of their address; those without one under `None`.
pub fn lines(devices: &[Device]) -> BTreeMap<Option<Address>, Vec<&Device>> {
    let mut m: BTreeMap<Option<Address>, Vec<&Device>> = BTreeMap::new();
    for d in devices {
        m.entry(d.address.map(Address::line_of)).or_default().push(d);
    }
    m
}

/// The problems of the KNX bus: addresses that are none or given twice, lines without a power
/// supply or drawing more current than their supplies give, lines with more devices than one line
/// segment takes. Devices without an address are checked as one line while no device has one.
pub fn problems(prj: &Project) -> Vec<Issue> {
    let devices = devices(prj);
    let mut v = Vec::new();
    let mut given: BTreeMap<Address, &Device> = BTreeMap::new();
    for d in &devices {
        if !d.address_text.is_empty() && d.address.is_none() {
            v.push(crate::issue!(Severity::Warning, d.at, "{}: '{}' is no KNX individual address (area.line.device, e.g. 1.1.5)", d.tag, d.address_text).discriminated(d.address_text.clone()));
        }
        let Some(a) = d.address.filter(|a| a.device.is_some()) else { continue };
        match given.get(&a) {
            Some(other) => v.push(crate::issue!(Severity::Error, d.at, "{}: individual address {} is given to {} too", d.tag, a.to_string(), other.tag).discriminated(a.to_string())),
            None => {
                given.insert(a, d);
            }
        }
    }
    let lines = lines(&devices);
    let addressed = lines.keys().any(Option::is_some);
    for (line, members) in &lines {
        if line.is_none() && addressed {
            continue;
        }
        let at = members.first().and_then(|d| d.at);
        let supply: f32 = members.iter().map(|d| d.supply).sum();
        let draw: f32 = members.iter().filter(|d| !d.is_supply()).map(|d| d.bus_current).sum();
        let (draw_text, supply_text) = (format!("{draw:.0}"), format!("{supply:.0}"));
        match line {
            Some(l) if supply <= 0.0 => v.push(crate::issue!(Severity::Warning, at, "KNX line {}: no KNX power supply", l.to_string()).discriminated(l.to_string())),
            None if supply <= 0.0 => v.push(crate::issue!(Severity::Warning, at, "KNX devices without a KNX power supply").discriminated("")),
            Some(l) if draw > supply => v.push(crate::issue!(Severity::Warning, at, "KNX line {}: the devices draw {} mA, the power supplies give {} mA", l.to_string(), draw_text, supply_text).discriminated(l.to_string())),
            None if draw > supply => v.push(crate::issue!(Severity::Warning, at, "KNX bus: the devices draw {} mA, the power supplies give {} mA", draw_text, supply_text).discriminated("")),
            _ => {}
        }
        let bus_devices = members.iter().filter(|d| !d.is_supply()).count();
        if let Some(l) = line.filter(|_| bus_devices > data::DEVICES_PER_SEGMENT) {
            v.push(crate::issue!(Severity::Warning, at, "KNX line {}: {} devices, a line segment takes {}: add a line repeater", l.to_string(), bus_devices, data::DEVICES_PER_SEGMENT).discriminated(l.to_string()));
        }
    }
    v
}

/// Individual addresses for the KNX devices of line `line` (`1.1`) in schematic order (page,
/// then position), from device number `start` on, skipping the numbers other devices of the line
/// have: with `all`, for every device of the line and those without an address, else only for
/// those without one. Power supplies get the line without a device number. Returns tag and
/// address of each device whose address changes.
pub fn numbering(prj: &Project, line: Address, start: u8, all: bool) -> Vec<(String, Address)> {
    let line = line.line_of();
    let devices = devices(prj);
    let order = |d: &Device| d.at.map(|(page, id)| {
        let s = prj.pages[page].symbols.iter().find(|s| s.id == id);
        (page, s.map_or(0.0, |s| s.pos.x), s.map_or(0.0, |s| s.pos.y))
    });
    let mut todo: Vec<&Device> = devices.iter().filter(|d| d.address.is_none_or(|a| all && a.line_of() == line)).collect();
    todo.sort_by(|a, b| {
        let (a, b) = (order(a).unwrap_or((usize::MAX, 0.0, 0.0)), order(b).unwrap_or((usize::MAX, 0.0, 0.0)));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.total_cmp(&b.2))
    });
    let renumbered: Vec<&str> = todo.iter().map(|d| d.tag.as_str()).collect();
    let mut taken: Vec<u8> = devices.iter().filter(|d| !renumbered.contains(&d.tag.as_str())).filter_map(|d| d.address.filter(|a| a.line_of() == line)?.device).collect();
    let mut next = u16::from(start.max(1));
    let mut out = Vec::new();
    for d in todo {
        let address = if d.is_supply() {
            line
        } else {
            while next <= 255 && taken.contains(&u8::try_from(next).unwrap_or(255)) {
                next += 1;
            }
            let Ok(n) = u8::try_from(next) else { break };
            taken.push(n);
            next += 1;
            Address { device: Some(n), ..line }
        };
        if d.address != Some(address) {
            out.push((d.tag.clone(), address));
        }
    }
    out
}

#[cfg(test)]
mod tests;
