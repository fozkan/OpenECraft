//! KNX part data: whether a part is a KNX device, the bus current it draws and the current a KNX
//! power supply gives, read from the `Name: value` lines of its technical data (`Bus: KNX`,
//! `Bus current: 10 mA`, `Output current: 640 mA`), and the individual addresses of KNX
//! devices (`area.line.device`).

use crate::{FnKind, Part};

/// The bus current a KNX device draws when its data sheet value is not in the part data: the
/// typical value of a bus device.
pub const DEFAULT_BUS_CURRENT_MA: f32 = 10.0;

/// At most this many bus devices on one line segment of KNX TP; more need a line repeater.
pub const DEVICES_PER_SEGMENT: usize = 64;

/// Whether the part is a KNX device: its technical data has `Bus: KNX`.
pub fn is_knx(part: &Part) -> bool {
    part.tech_value("Bus").is_some_and(|v| v.split([',', '/']).any(|b| b.trim().eq_ignore_ascii_case("KNX")))
}

/// Whether the part is a KNX power supply: a KNX part with a power supply function.
pub fn is_supply(part: &Part) -> bool {
    is_knx(part) && part.functions.iter().any(|f| f.kind == FnKind::PowerSupply)
}

/// The current in mA a text such as `640 mA` or `1.28 A` gives.
pub fn milliamps(text: &str) -> Option<f32> {
    let t = text.trim();
    let (number, unit) = t.split_at(t.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).unwrap_or(t.len()));
    let value: f32 = number.replace(',', ".").parse().ok()?;
    match unit.trim() {
        "mA" => Some(value),
        "A" => Some(value * 1000.0),
        _ => None,
    }
}

/// The bus current a KNX device draws in mA (its `Bus current` line); `None` without one. A power
/// supply draws none.
pub fn bus_current(part: &Part) -> Option<f32> {
    if is_supply(part) {
        return Some(0.0);
    }
    part.tech_value("Bus current").and_then(milliamps)
}

/// The current a KNX power supply gives to the bus in mA: its `Output current` line, else its
/// rated current.
pub fn supply_current(part: &Part) -> Option<f32> {
    if !is_supply(part) {
        return None;
    }
    part.tech_value("Output current").and_then(milliamps).or_else(|| milliamps(&part.current))
}

/// An individual address of KNX TP: area, line and device. A device without a number (`1.1`)
/// only names its line: a power supply or a choke, which has no address of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Address {
    pub area: u8,
    pub line: u8,
    pub device: Option<u8>,
}

impl Address {
    /// Reads `area.line.device` (area and line 0 to 15, device 0 to 255) or `area.line`.
    pub fn parse(text: &str) -> Option<Address> {
        let mut parts = text.trim().split('.');
        let number = |p: Option<&str>, most: u32| p.and_then(|p| p.trim().parse::<u32>().ok()).filter(|n| *n <= most).and_then(|n| u8::try_from(n).ok());
        let area = number(parts.next(), 15)?;
        let line = number(parts.next(), 15)?;
        let device = match parts.next() {
            None => None,
            Some(d) => Some(number(Some(d), 255)?),
        };
        parts.next().is_none().then_some(Address { area, line, device })
    }

    /// The line the address is on (`1.1`).
    pub fn line_of(self) -> Address {
        Address { device: None, ..self }
    }
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.device {
            Some(d) => write!(f, "{}.{}.{}", self.area, self.line, d),
            None => write!(f, "{}.{}", self.area, self.line),
        }
    }
}

#[cfg(test)]
mod tests;
