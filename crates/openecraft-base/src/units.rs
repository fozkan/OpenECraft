//! Physical quantities: the units of the properties, their conversion to the SI base
//! unit of the group and back, and the parsing of typed values ("1,5 kW"). The table is
//! data; a unit is found by its symbol (case sensitive) or an alias within one group.

use openecraft_i18n::{decimal, lang, tr, tr_const, tr_fmt};

/// A kind of quantity; its units convert into each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UnitGroup {
    Length,
    Area,
    Mass,
    Time,
    Frequency,
    Current,
    Voltage,
    Power,
    ApparentPower,
    Energy,
    Resistance,
    Temperature,
    Pressure,
    Flow,
    Angle,
}

impl UnitGroup {
    pub const ALL: &'static [UnitGroup] = &[
        UnitGroup::Length,
        UnitGroup::Area,
        UnitGroup::Mass,
        UnitGroup::Time,
        UnitGroup::Frequency,
        UnitGroup::Current,
        UnitGroup::Voltage,
        UnitGroup::Power,
        UnitGroup::ApparentPower,
        UnitGroup::Energy,
        UnitGroup::Resistance,
        UnitGroup::Temperature,
        UnitGroup::Pressure,
        UnitGroup::Flow,
        UnitGroup::Angle,
    ];

    /// The name of the group in files and commands (`power`, `apparent_power`).
    pub fn key(self) -> &'static str {
        match self {
            UnitGroup::Length => "length",
            UnitGroup::Area => "area",
            UnitGroup::Mass => "mass",
            UnitGroup::Time => "time",
            UnitGroup::Frequency => "frequency",
            UnitGroup::Current => "current",
            UnitGroup::Voltage => "voltage",
            UnitGroup::Power => "power",
            UnitGroup::ApparentPower => "apparent_power",
            UnitGroup::Energy => "energy",
            UnitGroup::Resistance => "resistance",
            UnitGroup::Temperature => "temperature",
            UnitGroup::Pressure => "pressure",
            UnitGroup::Flow => "flow",
            UnitGroup::Angle => "angle",
        }
    }

    pub fn from_key(key: &str) -> Option<UnitGroup> {
        UnitGroup::ALL.iter().copied().find(|g| g.key() == key.trim())
    }

    /// The translated name of the group.
    pub fn name(self) -> &'static str {
        match self {
            UnitGroup::Length => tr("Length"),
            UnitGroup::Area => tr("Surface area"),
            UnitGroup::Mass => tr("Mass"),
            UnitGroup::Time => tr("Time"),
            UnitGroup::Frequency => tr("Frequency"),
            UnitGroup::Current => tr("Current"),
            UnitGroup::Voltage => tr("Voltage"),
            UnitGroup::Power => tr("Power"),
            UnitGroup::ApparentPower => tr("Apparent power"),
            UnitGroup::Energy => tr("Energy"),
            UnitGroup::Resistance => tr("Resistance"),
            UnitGroup::Temperature => tr("Temperature"),
            UnitGroup::Pressure => tr("Pressure"),
            UnitGroup::Flow => tr("Flow"),
            UnitGroup::Angle => tr("Angle"),
        }
    }

    /// The units of the group; the first is the SI base unit.
    pub fn units(self) -> impl Iterator<Item = &'static Unit> {
        UNITS.iter().filter(move |u| u.group == self)
    }

    /// The unit of the group with this symbol or alias.
    pub fn unit(self, symbol: &str) -> Option<&'static Unit> {
        self.units().find(|u| u.symbol == symbol || u.aliases.contains(&symbol))
    }

    /// The SI base unit of the group.
    pub fn base(self) -> &'static Unit {
        self.units().next().expect("every group has a base unit")
    }
}

/// A unit: `si = value * factor + offset` (the offset is only used by temperatures), but for the American wire gauge.
#[derive(Debug, PartialEq)]
pub struct Unit {
    pub group: UnitGroup,
    /// The symbol stored and typed (ASCII).
    pub symbol: &'static str,
    /// The symbol shown ("°C" for `degC`); also accepted when typed.
    pub display: &'static str,
    /// English name, translated by [`Unit::name`].
    name: &'static str,
    pub factor: f64,
    pub offset: f64,
    pub aliases: &'static [&'static str],
}

impl Unit {
    pub fn name(&self) -> &'static str {
        tr(self.name)
    }

    /// Whether its numbers are American wire gauges (ASTM B258): each is a diameter of 0.127 mm × 92^((36 - n) / 39),
    /// with 0 for 1/0, -1 for 2/0 and so on.
    fn gauge(&self) -> bool {
        self.symbol == "AWG"
    }

    /// A number of this unit, as the caller has written it, with the unit: "1.5 kW", and "2/0 AWG" for the gauge -1.
    pub fn written(&self, number: &str) -> String {
        if self.gauge() {
            match number.replace(',', ".").parse::<f64>() {
                // No conductor at all has no gauge.
                Ok(n) if n == f64::INFINITY => return "0 mm²".into(),
                Ok(n) if n <= 0.0 && n.fract() == 0.0 => return format!("{}/0 AWG", 1.0 - n),
                _ => {}
            }
        }
        if self.display == "°" { format!("{number}°") } else { format!("{number} {}", self.display) }
    }

    pub fn to_si(&self, value: f64) -> f64 {
        if self.gauge() {
            let d = 0.000127 * 92f64.powf((36.0 - value) / 39.0);
            return std::f64::consts::FRAC_PI_4 * d * d;
        }
        value * self.factor + self.offset
    }

    pub fn from_si(&self, si: f64) -> f64 {
        if self.gauge() {
            let d = (si / std::f64::consts::FRAC_PI_4).sqrt();
            let n = 36.0 - 39.0 * (d / 0.000127).ln() / 92f64.ln();
            // Tables round the area of a gauge to 0.01 mm² (2.08 mm² is 14 AWG).
            return if (n - n.round()).abs() < 0.01 { n.round() } else { n };
        }
        (si - self.offset) / self.factor
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum UnitError {
    /// No number in front of the unit.
    NoNumber(String),
    /// The unit does not exist in the group.
    UnknownUnit(String),
}

macro_rules! u {
    ($g:ident, $s:expr, $n:expr, $f:expr, $o:expr, $a:expr) => {
        u!($g, $s, $n, $f, $o, $a, $s)
    };
    ($g:ident, $s:expr, $n:expr, $f:expr, $o:expr, $a:expr, $d:expr) => {
        Unit { group: UnitGroup::$g, symbol: $s, display: $d, name: $n, factor: $f, offset: $o, aliases: $a }
    };
}

static UNITS: &[Unit] = &[
    u!(Length, "m", tr_const!("Metre"), 1.0, 0.0, &[]),
    u!(Length, "mm", tr_const!("Millimetre"), 0.001, 0.0, &[]),
    u!(Length, "cm", tr_const!("Centimetre"), 0.01, 0.0, &[]),
    u!(Length, "km", tr_const!("Kilometre"), 1000.0, 0.0, &[]),
    u!(Length, "in", tr_const!("Inch"), 0.0254, 0.0, &["\""]),
    u!(Length, "ft", tr_const!("International foot"), 0.3048, 0.0, &[]),
    u!(Area, "m2", tr_const!("Square metre"), 1.0, 0.0, &["m²"], "m²"),
    u!(Area, "cm2", tr_const!("Square centimetre"), 0.0001, 0.0, &["cm²"], "cm²"),
    u!(Area, "mm2", tr_const!("Square millimetre"), 1e-06, 0.0, &["mm²"], "mm²"),
    u!(Area, "kcmil", tr_const!("Thousand circular mils"), 5.067074790974977e-07, 0.0, &["MCM", "mcm"]),
    // By its gauge number, not by a factor: [`Unit::gauge`].
    u!(Area, "AWG", tr_const!("American wire gauge"), 1.0, 0.0, &["awg"]),
    u!(Mass, "kg", tr_const!("Kilogram"), 1.0, 0.0, &[]),
    u!(Mass, "g", tr_const!("Gram"), 0.001, 0.0, &[]),
    u!(Mass, "t", tr_const!("Tonne"), 1000.0, 0.0, &[]),
    u!(Mass, "lb", tr_const!("Pound"), 0.45359237, 0.0, &[]),
    u!(Time, "s", tr_const!("Second"), 1.0, 0.0, &[]),
    u!(Time, "ms", tr_const!("Millisecond"), 0.001, 0.0, &[]),
    u!(Time, "min", tr_const!("Minute"), 60.0, 0.0, &[]),
    u!(Time, "h", tr_const!("Hour"), 3600.0, 0.0, &[]),
    u!(Frequency, "Hz", tr_const!("Hertz"), 1.0, 0.0, &[]),
    u!(Frequency, "kHz", tr_const!("Kilohertz"), 1000.0, 0.0, &[]),
    u!(Frequency, "MHz", tr_const!("Megahertz"), 1000000.0, 0.0, &[]),
    u!(Current, "A", tr_const!("Ampere"), 1.0, 0.0, &[]),
    u!(Current, "mA", tr_const!("Milliampere"), 0.001, 0.0, &[]),
    u!(Current, "kA", tr_const!("Kiloampere"), 1000.0, 0.0, &[]),
    u!(Voltage, "V", tr_const!("Volt"), 1.0, 0.0, &[]),
    u!(Voltage, "mV", tr_const!("Millivolt"), 0.001, 0.0, &[]),
    u!(Voltage, "kV", tr_const!("Kilovolt"), 1000.0, 0.0, &[]),
    u!(Power, "W", tr_const!("Watt"), 1.0, 0.0, &[]),
    u!(Power, "kW", tr_const!("Kilowatt"), 1000.0, 0.0, &[]),
    u!(Power, "MW", tr_const!("Megawatt"), 1000000.0, 0.0, &[]),
    u!(Power, "hp", tr_const!("Horsepower"), 745.699872, 0.0, &[]),
    u!(Power, "PS", tr_const!("Metric horsepower"), 735.49875, 0.0, &[]),
    u!(ApparentPower, "VA", tr_const!("Volt-ampere"), 1.0, 0.0, &[]),
    u!(ApparentPower, "kVA", tr_const!("Kilovolt-ampere"), 1000.0, 0.0, &[]),
    u!(ApparentPower, "MVA", tr_const!("Megavolt-ampere"), 1000000.0, 0.0, &[]),
    u!(Energy, "J", tr_const!("Joule"), 1.0, 0.0, &[]),
    u!(Energy, "kJ", tr_const!("Kilojoule"), 1000.0, 0.0, &[]),
    u!(Energy, "Wh", tr_const!("Watt-hour"), 3600.0, 0.0, &[]),
    u!(Energy, "kWh", tr_const!("Kilowatt-hour"), 3600000.0, 0.0, &[]),
    u!(Energy, "MWh", tr_const!("Megawatt-hour"), 3600000000.0, 0.0, &[]),
    u!(Resistance, "ohm", tr_const!("Ohm"), 1.0, 0.0, &["Ω"], "Ω"),
    u!(Resistance, "kohm", tr_const!("Kiloohm"), 1000.0, 0.0, &["kΩ"], "kΩ"),
    u!(Resistance, "Mohm", tr_const!("Megaohm"), 1000000.0, 0.0, &["MΩ"], "MΩ"),
    u!(Temperature, "K", tr_const!("Kelvin"), 1.0, 0.0, &[]),
    u!(Temperature, "degC", tr_const!("Degree Celsius"), 1.0, 273.15, &["°C"], "°C"),
    u!(Temperature, "degF", tr_const!("Degree Fahrenheit"), 0.5555555555555556, 255.37222222222223, &["°F"], "°F"),
    u!(Pressure, "Pa", tr_const!("Pascal"), 1.0, 0.0, &[]),
    u!(Pressure, "kPa", tr_const!("Kilopascal"), 1000.0, 0.0, &[]),
    u!(Pressure, "bar", tr_const!("Bar"), 100000.0, 0.0, &[]),
    u!(Pressure, "mbar", tr_const!("Millibar"), 100.0, 0.0, &[]),
    u!(Pressure, "psi", tr_const!("Pound per square inch"), 6894.757293168, 0.0, &[]),
    u!(Flow, "m3/s", tr_const!("Cubic metre per second"), 1.0, 0.0, &["m³/s"], "m³/s"),
    u!(Flow, "m3/h", tr_const!("Cubic metre per hour"), 0.0002777777777777778, 0.0, &["m³/h"], "m³/h"),
    u!(Flow, "l/s", tr_const!("Litre per second"), 0.001, 0.0, &["L/s"]),
    u!(Flow, "l/min", tr_const!("Litre per minute"), 1.6666666666666667e-05, 0.0, &["L/min"]),
    u!(Angle, "rad", tr_const!("Radian"), 1.0, 0.0, &[]),
    u!(Angle, "deg", tr_const!("Degree"), 0.017453292519943295, 0.0, &["°"], "°"),
];

/// Reads a number with a decimal point or comma and an optional unit ("1,5 kW"; no
/// unit means the base unit of the group) and returns the value in the SI base unit.
/// Thousands may be grouped with the other separator or with spaces ("1.234,5",
/// "1 234,5"); a single separator followed by three digits ("1,500") is read the way
/// the language of the user writes numbers.
pub fn parse(text: &str, group: UnitGroup) -> Result<f64, UnitError> {
    parse_in(text, group, group.base())
}

/// Like [`parse`], but a number without a unit is read in `default`.
pub fn parse_in(text: &str, group: UnitGroup, default: &Unit) -> Result<f64, UnitError> {
    parse_number(text, group, default, lang().decimal_comma())
}

const SPACES: [char; 3] = [' ', '\u{00A0}', '\u{202F}'];

#[cfg(test)]
fn parse_with(text: &str, group: UnitGroup, decimal_comma: bool) -> Result<f64, UnitError> {
    parse_number(text, group, group.base(), decimal_comma)
}

fn parse_number(text: &str, group: UnitGroup, default: &Unit, decimal_comma: bool) -> Result<f64, UnitError> {
    let text = text.trim();
    if group == UnitGroup::Area {
        if let Some(si) = parse_gauge(text) {
            return si;
        }
    }
    let in_number = |c: char| c.is_ascii_digit() || "+-.,".contains(c) || SPACES.contains(&c);
    let split = text.find(|c: char| !in_number(c)).unwrap_or(text.len());
    let (number, symbol) = (text[..split].trim(), text[split..].trim());
    let no_number = || UnitError::NoNumber(text.to_string());
    let number = normalize(number, decimal_comma).ok_or_else(no_number)?;
    let unit = if symbol.is_empty() {
        default
    } else {
        group.unit(symbol).ok_or_else(|| UnitError::UnknownUnit(symbol.to_string()))?
    };
    Ok(unit.to_si(number))
}

/// The area of a gauge that is written otherwise than a number and its unit: "2/0 AWG", "00 AWG", "AWG 14", "#14 AWG".
fn parse_gauge(text: &str) -> Option<Result<f64, UnitError>> {
    let awg = ["AWG", "awg"];
    let first = awg.iter().find_map(|a| text.strip_prefix(a));
    let number = first.or_else(|| awg.iter().find_map(|a| text.strip_suffix(a)))?.trim();
    let bare = number.trim_start_matches('#');
    let aught = match bare.strip_suffix("/0") {
        Some(n) => Some(n.parse::<u8>().ok().filter(|n| *n > 0)),
        None => (bare.len() > 1 && bare.bytes().all(|b| b == b'0')).then(|| u8::try_from(bare.len()).ok()),
    };
    let gauge = match aught {
        Some(n) => n.map(|n| 1.0 - f64::from(n)),
        None if first.is_some() || bare != number => bare.parse().ok().filter(|n: &f64| n.is_finite()),
        None => return None,
    };
    let unit = UnitGroup::Area.unit("AWG")?;
    Some(gauge.map(|n| unit.to_si(n)).ok_or_else(|| UnitError::NoNumber(text.to_string())))
}

/// A separator that occurs more than once groups thousands, and so does the first of
/// two different ones; the last one is the decimal separator ("1,234.5" and "1.234,5"
/// are fine, "1.2.3", "1,2.3,4" and "1.2,5" are not).
fn normalize(number: &str, decimal_comma: bool) -> Option<f64> {
    if number.contains(SPACES) {
        return spaced(number);
    }
    let count = |c: char| number.matches(c).count();
    let (dots, commas) = (count('.'), count(','));
    let first = |a: char, b: char| if number.find(a) < number.find(b) { (a, b) } else { (b, a) };
    let decimal = match (dots, commas) {
        (0, 0) => None,
        (d, 0) if d > 1 => return grouped(number, '.'),
        (0, c) if c > 1 => return grouped(number, ','),
        (1, 0) => Some('.'),
        (0, 1) => Some(','),
        (1, 1) => {
            let (group, decimal) = first('.', ',');
            return grouped_then_decimal(number, group, decimal);
        }
        (d, 1) if d > 1 => return grouped_then_decimal(number, '.', ','),
        (1, c) if c > 1 => return grouped_then_decimal(number, ',', '.'),
        _ => return None,
    };
    if let Some(sep) = decimal {
        // "1,500" or "1.500": a group of thousands for those who write the other separator
        let thousands = if decimal_comma { '.' } else { ',' };
        if sep == thousands && ambiguous(number, sep) {
            return grouped(number, sep);
        }
    }
    let mut s = String::new();
    for c in number.chars() {
        match c {
            '.' | ',' if Some(c) == decimal => s.push('.'),
            '.' | ',' => {}
            _ => s.push(c),
        }
    }
    s.parse().ok()
}

/// One separator after one to three digits (not a lone zero) and before three digits:
/// "1,500" can be a decimal or a group of thousands.
fn ambiguous(number: &str, sep: char) -> bool {
    let body = number.trim_start_matches(['+', '-']);
    let Some((int, frac)) = body.split_once(sep) else { return false };
    (1..=3).contains(&int.len()) && !int.starts_with('0') && frac.len() == 3
}

/// "1.234.567": groups of three digits after a first group of one to three.
fn grouped(number: &str, sep: char) -> Option<f64> {
    let body = number.trim_start_matches(['+', '-']);
    let mut parts = body.split(sep);
    let first = parts.next()?;
    let ok = (1..=3).contains(&first.len()) && parts.all(|p| p.len() == 3);
    if !ok {
        return None;
    }
    number.replace(sep, "").parse().ok()
}

/// "1.234.567,5": grouping separator first, decimal separator last.
fn grouped_then_decimal(number: &str, group: char, decimal: char) -> Option<f64> {
    let (int, frac) = number.split_once(decimal)?;
    if frac.contains(group) {
        return None;
    }
    let int = if int.contains(group) { grouped(int, group)? } else { int.parse().ok()? };
    format!("{int}.{frac}").parse().ok()
}

/// "1 234 567,5": thousands grouped with spaces, then an optional decimal part after a
/// point or a comma.
fn spaced(number: &str) -> Option<f64> {
    let (int, frac) = match number.find(['.', ',']) {
        Some(i) => (&number[..i], &number[i + 1..]),
        None => (number, ""),
    };
    if frac.contains(['.', ',']) || frac.contains(SPACES) {
        return None;
    }
    let body = int.trim_start_matches(['+', '-']);
    let mut parts = body.split(SPACES);
    let first = parts.next()?;
    let ok = (1..=3).contains(&first.len()) && parts.all(|p| p.len() == 3);
    if !ok {
        return None;
    }
    let int: String = int.chars().filter(|c| !SPACES.contains(c)).collect();
    format!("{int}.{frac}").parse().ok()
}

/// Shows an SI value in `unit` with a fixed number of decimals and the decimal
/// separator of the language ("1.50 kW", "20,0 °C").
pub fn format(si: f64, unit: &Unit, decimals: usize) -> String {
    unit.written(&decimal(unit.from_si(si), decimals))
}

/// Converts a value between two units of the same group; `None` for different groups.
pub fn convert(value: f64, from: &Unit, to: &Unit) -> Option<f64> {
    (from.group == to.group).then(|| to.from_si(from.to_si(value)))
}

/// Rated current from a current text, in A: the largest value given in A ("2.5 - 4 A" → 4,
/// "9 A (AC-3)" → 9); without one that in mA or kA, where the text states nothing else
/// ("800 mA" → 0.8, not "C16, 30 mA").
pub fn parse_current(text: &str) -> Option<f32> {
    let chars: Vec<char> = text.chars().collect();
    let mut best: Option<f32> = None;
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() && (i == 0 || !chars[i - 1].is_alphanumeric()) {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.' || chars[i] == ',') {
                i += 1;
            }
            let num: String = chars[start..i].iter().collect();
            let mut j = i;
            while j < chars.len() && chars[j] == ' ' {
                j += 1;
            }
            let unit = j < chars.len() && chars[j] == 'A' && (j + 1 == chars.len() || !chars[j + 1].is_alphabetic());
            if let (true, Ok(v)) = (unit, num.replace(',', ".").parse::<f32>()) {
                best = Some(best.map_or(v, |b: f32| b.max(v)));
            }
        } else {
            i += 1;
        }
    }
    best.or_else(|| current_range(text).map(|r| r.1)).or_else(|| scaled_current(text))
}

/// The one current a text states in mA or kA, in A. A second number may be the rated
/// current, that in mA or kA a residual current or a breaking capacity; "1,500 mA" is a
/// decimal in one language and a group of thousands in another: neither is read.
fn scaled_current(text: &str) -> Option<f32> {
    let text = text.trim();
    let end = text.find("mA").or_else(|| text.find("kA"))? + 2;
    let (value, rest) = text.split_at(end);
    if !value.starts_with(|c: char| c.is_ascii_digit()) || rest.starts_with(char::is_alphabetic) || rest.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let read = |decimal_comma| parse_number(value, UnitGroup::Current, UnitGroup::Current.base(), decimal_comma).ok();
    read(true).filter(|v| read(false) == Some(*v)).map(|v| v as f32)
}

/// The range a current text states, in A: two numbers, the second one higher, and the unit
/// (`2.5 - 4 A`, `10...16 A`, `10 to 16 A`, `10 A - 16 A`, `400 - 800 mA`). Nothing else is
/// one, not `3 x 63 A`, not `63 A (IEC 60947-2)` and not `63 A - 10 kA`.
pub fn current_range(text: &str) -> Option<(f32, f32)> {
    let number = |t: &str| t.trim().replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0);
    let (low, rest) = ["...", "..", "…", "-", "–", " to "].iter().find_map(|s| text.split_once(s))?;
    let (high, unit) = rest.split_once('A')?;
    let low = low.trim();
    let (low, high) = match ["mA", "kA"].into_iter().find(|u| high.ends_with(&u[..1])) {
        Some(u) => (scaled_current(&format!("{} {u}", low.strip_suffix(u).unwrap_or(low)))?, scaled_current(rest)?),
        None => (number(low.strip_suffix('A').unwrap_or(low))?, number(high)?),
    };
    (low < high && !unit.starts_with(char::is_alphabetic)).then_some((low, high))
}

/// Checks a rated current (`part.current`) or voltage (`part.voltage`) typed for a part:
/// empty, or a text the sizing reads ("16 A", "400 V AC"). `16` alone would be kept
/// and shown, yet the protection and the loads would find no rating in it. A voltage
/// written with a slash ("400/690 V", "230 V AC / 24 V DC") is accepted when a piece
/// of it has the unit.
pub fn check_rating(key: &str, value: &str) -> Result<(), String> {
    let value = value.trim();
    match key {
        _ if value.is_empty() => Ok(()),
        "part.current" if parse_current(value).is_none() => Err(tr_fmt!("Not a current in A: {}", value)),
        "part.voltage" if !value.split('/').any(|piece| parse_voltage(piece.trim()).is_some()) && cable_rating(value).is_none() => Err(tr_fmt!("Not a voltage in V: {}", value)),
        _ => Ok(()),
    }
}

/// The size of the second voltage of a text: the output of "230 V AC / 24 V DC".
pub fn output_voltage(text: &str) -> Option<f32> {
    text.split_once('/').and_then(|(_, b)| voltage_size(b.trim()))
}

/// The size of the first voltage of a text, for ratings and calculations the polarity
/// does not matter to ("-48 V DC" → 48).
pub fn voltage_size(text: &str) -> Option<f32> {
    parse_voltage(text).map(f32::abs)
}

/// First voltage value of a text with its sign ("400 V AC" → 400, "230 V AC / 24 V DC" →
/// 230, "-48 V DC" → -48).
pub fn parse_voltage(text: &str) -> Option<f32> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let num: String = text[start..].chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',').collect();
    let rest = text[start + num.len()..].trim_start();
    if !rest.starts_with('V') {
        return None;
    }
    // Not the hyphen of "DC-24 V" and "DC - 24 V", nor the tolerance "+/-15 V".
    let before = &text[..start];
    let minus = before.trim_end().strip_suffix(['-', '\u{2212}']).is_some_and(|b| b.trim().is_empty() || (before == before.trim_end() && b.ends_with([' ', '('])));
    num.replace(',', ".").parse().ok().map(|v: f32| if minus { -v } else { v })
}

/// Rated voltage of a cable in V: of U0/U the one between two conductors ("300/500 V" → 500,
/// "0.6/1 kV" → 1000), else the first value ("600 V" → 600).
pub fn cable_rating(text: &str) -> Option<f32> {
    let digits = &text[text.find(|c: char| c.is_ascii_digit())?..];
    let end = digits.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '/' | ' '))).unwrap_or(digits.len());
    let unit = &digits[end..];
    let scale = if unit.starts_with('V') { 1.0 } else if unit.starts_with("kV") { 1000.0 } else { return None };
    let volts = digits[..end].split('/').map(|n| n.trim().replace(',', ".").parse::<f32>().ok()).collect::<Option<Vec<f32>>>()?;
    volts.into_iter().reduce(f32::max).map(|v| v * scale).filter(|v| *v > 0.0)
}

#[cfg(test)]
mod tests;
