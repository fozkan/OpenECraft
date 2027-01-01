//! Conductor sizes (mm², AWG, kcmil) and the sizing tables of the standards: the
//! current-carrying capacity with its corrections, the protection of motor circuits, standard
//! ratings, conductor impedances. The values are data files (`data/conductors/<standard>.json`),
//! each with the standard, its edition and the table numbers; another edition is one more file in
//! [`FILES`]. The project chooses ([`of`]): its setting, else its rule sets, else its symbols.
//! IEC 60204-1 stays the table for everything else, corrected as before (`ConditionsExt`).

use crate::model::electrical::Material;
use crate::model::Project;
use openecraft_i18n::{tr, tr_fmt};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};
use std::sync::OnceLock;

const FILES: [&str; 3] =
    [include_str!("../data/conductors/iec60204-1.json"), include_str!("../data/conductors/nfpa79-2024.json"), include_str!("../data/conductors/nfpa70-2026.json")];

pub const IEC_60204_1: &str = "iec60204-1";
pub const NFPA_79: &str = "nfpa79-2024";
pub const NFPA_70: &str = "nfpa70-2026";

/// A conductor size as it is sold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    Mm2(f32),
    /// 14 for 14 AWG, 0 for 1/0, -3 for 4/0.
    Awg(i8),
    Kcmil(u16),
}

impl Size {
    /// The size of a text: "14 AWG", "AWG 2/0", "250 kcmil", "1.5 mm²".
    pub fn parse(text: &str) -> Option<Size> {
        let lower = text.trim().to_ascii_lowercase();
        if let Some(g) = crate::production::awg(&lower) {
            return (g.fract() == 0.0).then_some(Size::Awg(g as i8));
        }
        if lower.contains("awg") {
            return None;
        }
        if lower.contains("kcmil") || lower.contains("mcm") {
            let digits: String = lower.chars().take_while(char::is_ascii_digit).collect();
            return digits.parse().ok().filter(|k| *k > 0).map(Size::Kcmil);
        }
        crate::production::cross_section_mm2(text).map(Size::Mm2)
    }

    /// The size of a text in a project of a US standard: as [`Size::parse`], but nothing may be left over, `2/0` is
    /// AWG, and a whole number that names a US size too has to state its unit.
    pub fn parse_us(text: &str) -> Result<Size, Gap> {
        let lower = text.trim().to_ascii_lowercase().replace('#', "");
        let number = |t: &str| t.trim().replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0);
        let gauge = |t: &str| crate::production::awg(&format!("{} awg", t.trim())).filter(|g| g.fract() == 0.0 && !t.trim().contains(' ')).map(|g| Size::Awg(g as i8));
        let unit = |units: &[&str]| units.iter().find_map(|u| lower.strip_suffix(u).or_else(|| lower.strip_prefix(u)));
        if let Some(rest) = unit(&["awg"]) {
            return gauge(rest).ok_or(Gap::Unreadable);
        }
        if let Some(rest) = unit(&["kcmil", "mcm"]) {
            return rest.trim().parse().ok().filter(|k| *k > 0).map(Size::Kcmil).ok_or(Gap::Unreadable);
        }
        if lower.ends_with("/0") {
            return gauge(&lower).ok_or(Gap::Unreadable);
        }
        // `3x2.5 mm²`, `5G1.5`: the conductors of a cable before the size of one.
        let of_one = |t: &str| match t.split_once(['x', 'g', '×']) {
            Some((n, one)) if n.trim().parse::<u32>().is_ok() => one.trim().to_string(),
            _ => t.trim().to_string(),
        };
        if let Some(rest) = ["mm²", "mm2", "mm^2"].iter().find_map(|u| lower.strip_suffix(u)) {
            return number(&of_one(rest)).map(Size::Mm2).ok_or(Gap::Unreadable);
        }
        let one = of_one(&lower);
        let value = number(&one).ok_or(Gap::Unreadable)?;
        let whole = one.chars().all(|c| c.is_ascii_digit());
        let sold = |v: f32| v <= 30.0 || all().iter().filter(|t| !t.metric()).flat_map(|t| &t.ampacity).flat_map(|t| &t.rows).any(|r| r.key == Size::Kcmil(v as u16));
        if whole && sold(value) { Err(Gap::Unreadable) } else { Ok(Size::Mm2(value)) }
    }

    /// The cross-section in mm², of AWG and kcmil by their definition.
    pub fn mm2(self) -> f32 {
        match self {
            Size::Mm2(a) => a,
            Size::Awg(g) => crate::parts::awg_mm2(g as f32),
            Size::Kcmil(k) => k as f32 * 0.506_707,
        }
    }

    /// As it is written at a wire: "14 AWG", "1/0 AWG", "250 kcmil", "2.5 mm²".
    pub fn label(self) -> String {
        match self {
            Size::Mm2(a) => format!("{a} mm²"),
            Size::Awg(g) if g <= 0 => format!("{}/0 AWG", 1 - g),
            Size::Awg(g) => format!("{g} AWG"),
            Size::Kcmil(k) => format!("{k} kcmil"),
        }
    }
}

impl<'de> Deserialize<'de> for Size {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Size, D::Error> {
        let text = String::deserialize(d)?;
        Size::parse(&text).ok_or_else(|| D::Error::custom(format!("no conductor size: {text}")))
    }
}

/// A row of a table: its key, then the values (`None`: the table has none there).
#[derive(Clone, Debug, PartialEq)]
pub struct Row<K> {
    pub key: K,
    pub values: Vec<Option<f32>>,
}

impl<'de, K: serde::de::DeserializeOwned> Deserialize<'de> for Row<K> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Row<K>, D::Error> {
        let mut cells = Vec::<serde_json::Value>::deserialize(d)?.into_iter();
        let key = cells.next().ok_or_else(|| D::Error::custom("empty row"))?;
        let key = serde_json::from_value(key).map_err(D::Error::custom)?;
        let values = cells.map(|c| serde_json::from_value(c).map_err(D::Error::custom)).collect::<Result<_, _>>()?;
        Ok(Row { key, values })
    }
}

/// Current-carrying capacity (A) by size; the columns are [`Tables::columns`].
#[derive(Clone, Debug, Deserialize)]
pub struct Ampacity {
    pub table: String,
    /// `raceway` (raceway, cable or enclosure) or `free_air`.
    pub install: String,
    pub material: String,
    pub rows: Vec<Row<Size>>,
}

/// Factors by a range (from, to; `None`: open).
#[derive(Clone, Debug, Deserialize)]
pub struct Factors {
    pub table: String,
    pub rows: Vec<Vec<Option<f32>>>,
}

impl Factors {
    /// The factors of the first range that ends at `value` or above it.
    fn at(&self, value: f32) -> Option<&[Option<f32>]> {
        self.rows.iter().find(|r| r[1].is_none_or(|to| value <= to)).map(|r| &r[2..])
    }
}

/// Conductors of motor circuits: percent of the motor current.
#[derive(Clone, Debug, Deserialize)]
pub struct MotorConductor {
    pub table: String,
    /// The rule for several motors or mixed loads.
    pub several: String,
    pub percent: f32,
}

/// Highest rating of the short-circuit protection of a motor circuit, percent of the motor current.
#[derive(Clone, Debug, Deserialize)]
pub struct MotorProtection {
    pub table: String,
    /// Starting duties, or one column for all.
    pub columns: Vec<String>,
    pub rows: Vec<Row<String>>,
    /// A circuit breaker of this rating is always allowed, A.
    #[serde(default)]
    pub breaker_at_least: f32,
    /// Instantaneous trip breakers of the motor designs with the highest percentage (Design B energy-efficient).
    #[serde(default)]
    instantaneous_most: Option<f32>,
    /// The rules for a motor that does not start with the rating of the table.
    pub starting_table: String,
    starting: Vec<Row<String>>,
    /// Up to this motor current the percentage of the breaker row, above it this one.
    starting_breaker: (f32, f32),
}

impl MotorProtection {
    /// Percent for an instantaneous trip breaker: of every motor, and of the designs that allow more.
    pub fn instantaneous(&self) -> Option<(f32, f32)> {
        let normal = self.rows.iter().find(|r| r.key == "instantaneous")?.values.iter().flatten().copied().reduce(f32::min)?;
        Some((normal, self.instantaneous_most.unwrap_or(normal)))
    }

    /// Percent for a kind of device at the duty AC-3 (medium starting), and where the motor does not start with it.
    pub fn percent(&self, device: &str, current: f32) -> Option<(f32, f32)> {
        let column = self.columns.iter().position(|c| c == "AC-3").unwrap_or(0);
        let normal = self.rows.iter().find(|r| r.key == device)?.values.get(column).copied()??;
        let starting = self.starting.iter().find(|r| r.key == device).and_then(|r| r.values[0]).unwrap_or(normal);
        let starting = if device == "breaker" && current > self.starting_breaker.0 { self.starting_breaker.1 } else { starting };
        Some((normal, starting.max(normal)))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct GroupProtection {
    pub table: String,
    pub rows: Vec<Row<Size>>,
}

/// Highest protective device of small conductors.
#[derive(Clone, Debug, Deserialize)]
pub struct SmallConductors {
    pub table: String,
    copper: Vec<Row<Size>>,
    aluminium: Vec<Row<Size>>,
}

/// Several small motors on one circuit.
#[derive(Clone, Debug, Deserialize)]
pub struct SmallMotors {
    pub table: String,
    /// Each motor at most, hp and A.
    pub hp: f32,
    pub current: f32,
    /// The device up to this voltage, and above it.
    pub low_voltage: f32,
    pub device_low: f32,
    pub device: f32,
}

/// Setting of the overload protection, percent of the nameplate current.
#[derive(Clone, Debug, Deserialize)]
pub struct OverloadLimit {
    pub table: String,
    /// Motors with a service factor of 1.15 or a temperature rise of 40 °C at most.
    pub service_factor: f32,
    pub other: f32,
    /// At most, for a motor that does not start with less.
    pub starting: f32,
}

/// Standard ratings of protective devices, A.
#[derive(Clone, Debug, Deserialize)]
pub struct Ratings {
    pub table: String,
    pub next_size_up: String,
    /// Above this the conductor must carry the rating of the device.
    pub next_size_up_to: f32,
    pub values: Vec<f32>,
    /// Further ratings of fuses.
    pub fuses: Vec<f32>,
}

impl Ratings {
    /// The next standard rating that is not below `current`.
    pub fn at_least(&self, current: f32, fuse: bool) -> f32 {
        let more = self.fuses.iter().filter(|_| fuse);
        self.values.iter().chain(more).copied().filter(|r| *r + 0.01 >= current).reduce(f32::min).unwrap_or(current)
    }
}

/// The temperature column the terminals allow.
#[derive(Clone, Debug, Deserialize)]
pub struct Terminations {
    pub table: String,
    /// Circuits up to this current (terminals for 14 to 1 AWG): `column`, else `above`.
    pub up_to: f32,
    pub column: f32,
    pub above: f32,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MotorCurrent {
    pub table: String,
    pub phases: u8,
    pub volts: Vec<f32>,
    pub rows: Vec<Row<String>>,
}

/// Values of a conductor by size, their meaning in `columns`.
#[derive(Clone, Debug, Deserialize)]
pub struct BySize {
    pub table: String,
    pub columns: Vec<String>,
    pub rows: Vec<Row<Size>>,
}

impl BySize {
    pub fn get(&self, size: Size, column: &str) -> Option<f32> {
        let i = self.columns.iter().position(|c| c == column)?;
        self.rows.iter().find(|r| r.key == size)?.values.get(i).copied()?
    }
}

/// The voltage drop a standard recommends, %.
#[derive(Clone, Debug, Deserialize)]
pub struct VoltageDrop {
    pub table: String,
    pub branch: f32,
    pub feeder: f32,
    pub total: f32,
}

/// The sizing tables of one edition of a standard.
#[derive(Clone, Debug, Deserialize)]
pub struct Tables {
    pub id: String,
    pub standard: String,
    /// Empty: not established.
    pub edition: String,
    /// Where the values come from and who checked them.
    pub note: String,
    /// The tables with the rules this standard refers to (those of NFPA 70 for NFPA 79).
    rules: String,
    /// Insulation temperatures of the columns, °C.
    pub columns: Vec<f32>,
    /// Ambient temperature of the table, °C.
    pub ambient: f32,
    /// Current-carrying conductors of the table.
    pub loaded: u32,
    pub ampacity: Vec<Ampacity>,
    pub correction: Option<Factors>,
    pub bundling: Option<Factors>,
    pub motor_conductor: Option<MotorConductor>,
    pub motor_protection: Option<MotorProtection>,
    pub group_protection: Option<GroupProtection>,
    /// Smallest sizes: the use and the place of the conductor, the size, the section.
    #[serde(default)]
    pub minimum: Vec<(String, Size, String)>,
    /// Highest load of power conductors below 14 AWG, A.
    pub small_power: Option<BySize>,
    pub small_conductors: Option<SmallConductors>,
    pub small_motors: Option<SmallMotors>,
    pub overload: Option<OverloadLimit>,
    pub ratings: Option<Ratings>,
    pub terminations: Option<Terminations>,
    #[serde(default)]
    pub motor_current: Vec<MotorCurrent>,
    pub resistance: Option<BySize>,
    pub impedance: Option<BySize>,
    pub voltage_drop: Option<VoltageDrop>,
}

/// The tables of every standard, IEC first.
pub fn all() -> &'static [Tables] {
    static ALL: OnceLock<Vec<Tables>> = OnceLock::new();
    ALL.get_or_init(|| FILES.iter().map(|f| serde_json::from_str(f).expect("the tables shipped with the program")).collect())
}

pub fn by_id(id: &str) -> Option<&'static Tables> {
    all().iter().find(|t| t.id == id)
}

/// The tables the project is sized with: those it names, else those of its rule sets, else NFPA 79
/// for a project with the NFPA symbols (a new project with the US conventions), else IEC 60204-1.
/// `None`: it names tables this version does not have.
pub fn of(prj: &Project) -> Option<&'static Tables> {
    let named = prj.electrical.conditions.nfpa.tables.as_str();
    if !named.is_empty() {
        return by_id(named);
    }
    let has = |id: &str| prj.electrical.standards.iter().any(|s| s == id);
    by_id(if has("nfpa79") || has("ul508a") {
        NFPA_79
    } else if has("nfpa70") {
        NFPA_70
    } else if !has("iec60204-1") && prj.standards.order.iter().find(|s| matches!(s.as_str(), "iec" | "nfpa")).is_some_and(|s| s == "nfpa") {
        NFPA_79
    } else {
        IEC_60204_1
    })
}

/// Why a conductor has no current-carrying capacity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    /// The project names tables this version does not have.
    Tables,
    /// The insulation temperature of the wires is not set and decides.
    Insulation,
    /// The temperature rating of the terminals is not set and decides.
    Terminals,
    /// How many cores of a cable carry current at a time is not known, and decides.
    Conductors,
    /// The size of a wire has no unit, or more text than a size.
    Unreadable,
    /// The tables have no value for the size at the temperature of the insulation or the terminals.
    Value,
    /// No correction factor for the ambient temperature.
    Ambient,
}

impl Gap {
    /// A setting of the project is missing.
    pub fn setting(self) -> bool {
        matches!(self, Gap::Insulation | Gap::Terminals | Gap::Conductors)
    }

    pub fn title(self) -> &'static str {
        match self {
            Gap::Tables => tr("the sizing tables the project names are not in this version"),
            Gap::Insulation => tr("insulation temperature of the wires missing (Electrical calculations, installation conditions)"),
            Gap::Terminals => tr("temperature rating of the terminals missing (Electrical calculations, installation conditions)"),
            Gap::Conductors => tr("how many cores of its cable carry current is not known, all of them are counted"),
            Gap::Unreadable => tr("its size cannot be read: write it alone and with its unit, as 14 AWG, 250 kcmil or 2.5 mm²"),
            Gap::Value => tr("the sizing table has no value for this size, material, installation or temperature"),
            Gap::Ambient => tr("the insulation is not suitable for the ambient temperature"),
        }
    }
}

/// What a current-carrying capacity of the NFPA tables rests on.
#[derive(Clone, Debug, PartialEq)]
pub struct Basis {
    pub standard: String,
    pub table: String,
    /// The size read in the table; another than the wire's for one in mm².
    pub size: Size,
    pub insulation: f32,
    /// The project does not state the insulation: the lowest column, which every insulation reaches.
    pub assumed: bool,
    pub ambient: f32,
    pub correction: f32,
    pub conductors: u32,
    /// The number of conductors is not stated: the cores of the cable, or three for each bunched circuit.
    pub counted: bool,
    /// The rating of the terminals is not stated: that of NFPA 70, 110.14(C).
    pub terminals_assumed: bool,
    pub bundling: f32,
    /// The terminals decided: their temperature.
    pub terminals: Option<f32>,
}

impl Basis {
    pub fn text(&self) -> String {
        let mut out = tr_fmt!(
            "{}, {}: {} at {} °C, ambient {} °C × {}, {} conductors × {}",
            self.standard,
            table_name(&self.table),
            self.size.label(),
            self.insulation,
            self.ambient,
            self.correction,
            self.conductors,
            self.bundling
        );
        if self.assumed {
            out.push_str("; ");
            out.push_str(&tr_fmt!("insulation not stated, {} °C column used", self.insulation));
        }
        if self.counted {
            out.push_str("; ");
            out.push_str(tr("number of conductors not stated"));
        }
        if self.terminals_assumed {
            out.push_str("; ");
            out.push_str(tr("terminals not stated, by the size (NFPA 70, 110.14(C))"));
        }
        if let Some(t) = self.terminals {
            out.push_str("; ");
            out.push_str(&tr_fmt!("limited by the terminals to the {} °C column", t));
        }
        out
    }
}

/// The current-carrying capacity of a conductor after the NFPA tables.
#[derive(Clone, Debug, PartialEq)]
pub struct Capacity {
    pub current: f32,
    /// Highest protective device whatever the capacity, but in motor circuits (NFPA 70, 240.4(D)).
    pub small: Option<f32>,
    pub basis: Basis,
}

impl Tables {
    /// The starting duty assumed for motors, where the table of their protection tells them apart.
    pub fn duty(&self) -> Option<&'static str> {
        self.motor_protection.as_ref().filter(|m| m.columns.len() > 1).map(|_| "AC-3")
    }

    /// The sizes are metric (IEC).
    pub fn metric(&self) -> bool {
        matches!(self.ampacity[0].rows[0].key, Size::Mm2(_))
    }

    /// "NFPA 79:2024".
    pub fn title(&self) -> String {
        if self.edition.is_empty() {
            return self.standard.clone();
        }
        format!("{}:{}", self.standard, self.edition)
    }

    /// The tables with the rules this standard refers to: standard ratings, terminals, motor
    /// currents, impedances.
    pub fn rules(&self) -> &'static Tables {
        by_id(&self.rules).expect("the rules of a shipped standard")
    }

    /// The size the tables are read at: the largest whose area is not above that of a wire in mm².
    pub fn row_size(&self, size: Size) -> Option<Size> {
        let Size::Mm2(a) = size else { return Some(size) };
        let area = |s: Size| self.rules().resistance.as_ref().and_then(|t| t.get(s, "mm2")).unwrap_or_else(|| s.mm2());
        // Within 1 %: 3.3 mm² is 12 AWG (3.31 mm²).
        self.ampacity[0].rows.iter().map(|r| r.key).take_while(|s| area(*s) * 0.99 <= a).last()
    }

    /// The smallest size of a conductor by its use (`power`, `control`, `io`) and place (`inside`
    /// an enclosure, `raceway`, `cable`), and the section that says so.
    pub fn minimum(&self, usage: &str, place: &str) -> Option<(Size, &str)> {
        self.minimum.iter().find(|m| m.0.split_once(", ") == Some((usage, place))).map(|m| (m.1, m.2.as_str()))
    }

    /// The table of the material and the installation.
    pub fn table(&self, material: Material, free_air: bool) -> Option<&Ampacity> {
        let (m, i) = (if material == Material::Copper { "copper" } else { "aluminium" }, if free_air { "free_air" } else { "raceway" });
        self.ampacity.iter().find(|t| t.material == m && t.install == i)
    }

    /// The current-carrying capacity of `size` in the project, after the NFPA tables: without a
    /// stated insulation that of the lowest column, without stated terminals that of NFPA 70, 110.14(C).
    /// `cores`: those of its cable that may carry current; they count where the project states fewer, and a conductor
    /// of a cable is none in free air.
    pub fn capacity(&self, prj: &Project, size: Size, cores: Option<u32>) -> Result<Capacity, Gap> {
        let n = &prj.electrical.conditions.nfpa;
        let Some(insulation) = n.insulation else {
            let mut c = self.capacity_at(prj, size, self.columns[0], n.terminals.map(|t| t as f32), cores);
            if let Ok(c) = &mut c {
                c.basis.assumed = true;
            }
            // What the lowest column does not have, a higher one may.
            return c.map_err(|gap| if self.most(prj, size, true, cores).is_ok() { Gap::Insulation } else { gap });
        };
        self.capacity_at(prj, size, insulation as f32, n.terminals.map(|t| t as f32), cores)
    }

    /// The capacity with the best value for what the project does not state: the insulation and,
    /// with `terminals`, the terminals too.
    fn most(&self, prj: &Project, size: Size, terminals: bool, cores: Option<u32>) -> Result<Capacity, Gap> {
        let n = &prj.electrical.conditions.nfpa;
        let best = self.columns[self.columns.len() - 1];
        self.capacity_at(prj, size, n.insulation.map_or(best, |t| t as f32), n.terminals.map(|t| t as f32).or(terminals.then_some(best)), cores)
    }

    /// The setting the project lacks that decides about `size`, which does not fit as it is
    /// stated: `None` where it `fits` with no value of it.
    pub fn undecided(&self, prj: &Project, size: Size, cores: Option<u32>, fits: impl Fn(&Capacity) -> bool) -> Option<Gap> {
        let few = cores.map(|n| n.min(self.loaded));
        if few != cores && self.capacity(prj, size, few).is_ok_and(|c| fits(&c)) {
            return Some(Gap::Conductors);
        }
        let with = |terminals: bool| self.most(prj, size, terminals, few).is_ok_and(|c| fits(&c));
        let n = &prj.electrical.conditions.nfpa;
        match (n.insulation, n.terminals) {
            (None, _) if with(false) => Some(Gap::Insulation),
            (_, None) if with(true) => Some(if n.insulation.is_none() { Gap::Insulation } else { Gap::Terminals }),
            _ => None,
        }
    }

    fn capacity_at(&self, prj: &Project, size: Size, insulation: f32, terminals: Option<f32>, cores: Option<u32>) -> Result<Capacity, Gap> {
        let c = &prj.electrical.conditions;
        let column = self.columns.iter().position(|t| *t == insulation).ok_or(Gap::Value)?;
        let table = self.table(c.material, c.nfpa.free_air && cores.is_none()).ok_or(Gap::Value)?;
        let size = self.row_size(size).ok_or(Gap::Value)?;
        let row = &table.rows.iter().find(|r| r.key == size).ok_or(Gap::Value)?.values;
        let base = row[column].ok_or(Gap::Value)?;
        let factors = self.correction.as_ref().and_then(|f| f.at(c.ambient)).ok_or(Gap::Ambient)?;
        let correction = factors[column].ok_or(Gap::Ambient)?;
        let conductors = c.nfpa.conductors.unwrap_or(self.loaded * c.grouped.max(1)).max(cores.unwrap_or(0));
        // Up to the conductors of the table there is no factor.
        let bundling = if conductors <= self.loaded { 1.0 } else { self.bundling.as_ref().and_then(|f| f.at(conductors as f32)?[0]).ok_or(Gap::Value)? };
        let rules = self.rules();
        // By the size, which decides like the current of the circuit: 1/0 AWG and more carry above 100 A in every column.
        let t = rules.terminations.as_ref().ok_or(Gap::Value)?;
        let small_terminal = matches!(size, Size::Awg(g) if g >= 1);
        let terminal = terminals.unwrap_or(if small_terminal { t.column } else { t.above }).min(insulation);
        let at_terminals = row[self.columns.iter().position(|t| *t == terminal).ok_or(Gap::Value)?].ok_or(Gap::Value)?;
        let corrected = base * correction * bundling;
        let small = rules.small_conductors.as_ref().and_then(|s| {
            let rows = if c.material == Material::Copper { &s.copper } else { &s.aluminium };
            rows.iter().find(|r| r.key == size)?.values[0]
        });
        Ok(Capacity {
            current: corrected.min(at_terminals),
            small,
            basis: Basis {
                standard: self.title(),
                table: table.table.clone(),
                size,
                insulation,
                assumed: false,
                ambient: c.ambient,
                correction,
                conductors,
                counted: c.nfpa.conductors != Some(conductors),
                terminals_assumed: terminals.is_none(),
                bundling,
                terminals: (at_terminals < corrected).then_some(terminal),
            },
        })
    }

    /// The smallest size of the table for power circuits above `than` that `fits`.
    pub fn smallest(&self, prj: &Project, than: Size, cores: Option<u32>, fits: impl Fn(&Capacity) -> bool) -> Option<Size> {
        let c = &prj.electrical.conditions;
        let power = |s: &Size| !matches!(s, Size::Awg(g) if *g > 14) && s.mm2() > than.mm2() * 1.001;
        self.table(c.material, c.nfpa.free_air && cores.is_none())?.rows.iter().map(|r| r.key).filter(power).find(|s| self.capacity(prj, *s, cores).is_ok_and(|x| fits(&x)))
    }

    /// Impedance of a conductor in Ω/km and the table it is from: the highest of the kinds of
    /// conduit, at any power factor; the resistance for a size without one.
    pub fn impedance(&self, material: Material, size: Size) -> Option<(f32, &'static str)> {
        let (rules, size) = (self.rules(), self.row_size(size)?);
        let copper = material == Material::Copper;
        let z = rules.impedance.as_ref()?;
        let highest = |columns: &[&str]| columns.iter().filter_map(|c| z.get(size, c)).reduce(f32::max);
        let r = highest(if copper { &["cu_pvc", "cu_al", "cu_steel"] } else { &["al_pvc", "al_al", "al_steel"] });
        if let (Some(r), Some(x)) = (r, highest(&["x_pvc", "x_steel"])) {
            return Some((r.hypot(x), &z.table));
        }
        let dc = rules.resistance.as_ref()?;
        dc.get(size, if copper { "copper" } else { "aluminium" }).map(|r| (r, dc.table.as_str()))
    }

    /// Full-load current of a motor by its horsepower and voltage, and the table it is from.
    pub fn motor_current(&self, phases: u8, hp: f32, volts: f32) -> Option<(f32, &'static str)> {
        let t = self.motor_table(phases)?;
        t.current(hp, volts, 0.01).map(|i| (i, t.table.as_str()))
    }

    /// The full-load currents of motors with so many phases.
    pub fn motor_table(&self, phases: u8) -> Option<&'static MotorCurrent> {
        self.rules().motor_current.iter().find(|t| t.phases == phases)
    }
}

impl MotorCurrent {
    /// The voltage of the column for motors at `volts`.
    pub fn named(&self, volts: f32) -> Option<f32> {
        self.column(volts).map(|i| self.volts[i])
    }

    fn column(&self, volts: f32) -> Option<usize> {
        // Motors are named by the voltage at their terminals, below that of the supply.
        let volts = match volts.round() as u32 {
            110..=120 => 115.0,
            220..=240 => 230.0,
            440..=480 => 460.0,
            550..=600 => 575.0,
            other => other as f32,
        };
        self.volts.iter().position(|v| *v == volts)
    }

    /// The current of the row no further than `within` from `hp`, A.
    pub fn current(&self, hp: f32, volts: f32, within: f32) -> Option<f32> {
        let column = self.column(volts)?;
        let row = self.rows.iter().find(|r| horsepower(&r.key).is_some_and(|h| (h - hp).abs() <= within))?;
        row.values.get(column).copied().flatten()
    }

    /// The horsepower of the largest motor with a current at the voltage.
    pub fn largest(&self, volts: f32) -> Option<f32> {
        let column = self.column(volts)?;
        self.rows.iter().filter(|r| r.values.get(column).copied().flatten().is_some()).filter_map(|r| horsepower(&r.key)).reduce(f32::max)
    }
}

/// What a capacity of IEC 60204-1 rests on: the table and the factor of the installation conditions.
/// (`mm2`: smaller cross-sections than the table's are scaled down from its first).
pub fn iec_basis(conditions: &crate::electrical::Conditions, mm2: Option<f32>) -> String {
    use crate::electrical::ConditionsExt;
    let iec = by_id(IEC_60204_1).map(|t| (t.title(), table_name(&t.ampacity[0].table))).unwrap_or_default();
    let mut out = tr_fmt!("{}, {} × {}", iec.0, iec.1, format!("{:.2}", conditions.factor()));
    if mm2.is_some_and(|a| crate::sizing::sections().next().is_some_and(|first| a < first)) {
        out.push_str("; ");
        out.push_str(tr("below the table, scaled down from its smallest cross-section"));
    }
    out
}

/// The name of a table or a section as the data files have it, in the current language.
pub fn table_name(name: &str) -> String {
    match (name.strip_prefix("table "), name.strip_prefix("chapter 9, table ")) {
        (Some(number), _) => tr_fmt!("table {}", number),
        (_, Some(number)) => tr_fmt!("chapter 9, table {}", number),
        _ => name.to_string(),
    }
}

/// Horsepower of a text: "5", "1/2", "7 1/2", "7.5 hp"; `None` for another unit.
pub fn horsepower(text: &str) -> Option<f32> {
    let lower = text.trim().to_ascii_lowercase();
    let number = lower.strip_suffix("hp").unwrap_or(&lower).trim();
    let mut sum = 0.0;
    for word in number.replace('-', " ").split_whitespace() {
        sum += match word.split_once('/') {
            // A part of one, not two powers (`10/5 hp`).
            Some((a, b)) => match (a.parse::<u8>().ok()?, b.parse::<u8>().ok()?) {
                (a, b @ (2 | 3 | 4 | 6 | 8)) if (1..b).contains(&a) => a as f32 / b as f32,
                _ => return None,
            },
            None => word.replace(',', ".").parse::<f32>().ok()?,
        };
    }
    (sum > 0.0).then_some(sum)
}

#[cfg(test)]
mod tests;
