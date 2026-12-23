//! Data of `crate::rules` that the project file holds (see `docs/architecture.md`).

use serde::{Deserialize, Serialize};
use openecraft_i18n::tr;

/// Highest voltage drop from the supply to a load (IEC 60204-1, 13.5): 5 %.
pub const VOLTAGE_DROP_LIMIT: f32 = 5.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RuleSet {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Standard, customer or plant the rules come from.
    pub source: String,
    /// Customer rule sets: the project is verified against it.
    pub active: bool,
    pub limits: LimitOverrides,
    pub checks: Vec<Check>,
}

/// Limits a rule set sets; unset ones keep the value of the other rule sets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LimitOverrides {
    /// Highest voltage drop from the supply to a load, %.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub voltage_drop: Option<f32>,
    /// Longest disconnection time of final circuits (up to 32 A), s.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disconnect_final: Option<f32>,
    /// Longest disconnection time of distribution circuits, s.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disconnect_distribution: Option<f32>,
    /// Smallest cross-section of power circuits (mains), mm².
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_cross_section_power: Option<f32>,
    /// Smallest cross-section of control circuits, mm².
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_cross_section_control: Option<f32>,
    /// Reserve to keep on protective devices, the supply and power supplies, %.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_reserve: Option<f32>,
    /// Highest unbalance of the phase currents, %.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_unbalance: Option<f32>,
    /// Protective devices must be selective up to the short-circuit current.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_selectivity: Option<bool>,
    /// Motor cables of frequency converters must be shielded at both ends.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shield_drive_cables: Option<bool>,
    /// Cables of analogue signals must be shielded.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shield_analog_cables: Option<bool>,
    /// The supply needs a surge protective device.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub surge_protection: Option<bool>,
}

/// The limits in effect: the defaults (IEC 60204-1, IEC 60364-4-41) tightened by
/// the active rule sets.
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub voltage_drop: f32,
    pub disconnect_final: f32,
    pub disconnect_distribution: f32,
    /// 0: no minimum.
    pub min_cross_section_power: f32,
    pub min_cross_section_control: f32,
    pub load_reserve: f32,
    /// 0: not checked.
    pub max_unbalance: f32,
    pub total_selectivity: bool,
    pub shield_drive_cables: bool,
    pub shield_analog_cables: bool,
    pub surge_protection: bool,
}

/// Every item of `scope` that meets all conditions of `when` must meet `require`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Check {
    pub scope: Scope,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<Condition>,
    pub require: Condition,
    pub level: Level,
    pub message: String,
}

/// What a check looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Scope {
    Project,
    Page,
    #[default]
    Device,
    /// Parts used in the project.
    Part,
    Cable,
    Connection,
    Potential,
    /// Enclosures of the panel layout with the field grid of their panels.
    Enclosure,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Condition {
    pub field: String,
    pub op: Op,
    pub value: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Op {
    #[default]
    NotEmpty,
    Empty,
    Equals,
    NotEquals,
    Contains,
    NotContains,
    StartsWith,
    /// One of a comma separated list.
    OneOf,
    NoneOf,
    AtLeast,
    AtMost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Level {
    Error,
    #[default]
    Warning,
    Info,
}

impl Check {
    pub fn new(scope: Scope, when: &[(&str, Op, &str)], require: (&str, Op, &str), level: Level, message: &str) -> Check {
        Check {
            scope,
            when: when.iter().map(|w| Condition::new(w.0, w.1, w.2)).collect(),
            require: Condition::new(require.0, require.1, require.2),
            level,
            message: message.into(),
        }
    }
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Error, Level::Warning, Level::Info];

    pub fn title(self) -> &'static str {
        match self {
            Level::Error => tr("Error"),
            Level::Warning => tr("Warning"),
            Level::Info => tr("Info"),
        }
    }
}

impl Condition {
    pub fn new(field: &str, op: Op, value: &str) -> Condition {
        Condition { field: field.into(), op, value: value.into() }
    }

    pub fn text(&self) -> String {
        if self.op.needs_value() {
            format!("{} {} {}", self.field, self.op.title(), self.value)
        } else {
            format!("{} {}", self.field, self.op.title())
        }
    }
}

impl Op {
    pub const ALL: [Op; 11] = [Op::NotEmpty, Op::Empty, Op::Equals, Op::NotEquals, Op::Contains, Op::NotContains, Op::StartsWith, Op::OneOf, Op::NoneOf, Op::AtLeast, Op::AtMost];

    pub fn title(self) -> &'static str {
        match self {
            Op::NotEmpty => tr("is not empty"),
            Op::Empty => tr("is empty"),
            Op::Equals => tr("equals"),
            Op::NotEquals => tr("does not equal"),
            Op::Contains => tr("contains"),
            Op::NotContains => tr("does not contain"),
            Op::StartsWith => tr("starts with"),
            Op::OneOf => tr("is one of"),
            Op::NoneOf => tr("is none of"),
            Op::AtLeast => tr("is at least"),
            Op::AtMost => tr("is at most"),
        }
    }

    pub fn needs_value(self) -> bool {
        !matches!(self, Op::NotEmpty | Op::Empty)
    }
}

impl Scope {
    pub const ALL: [Scope; 8] = [Scope::Project, Scope::Page, Scope::Device, Scope::Part, Scope::Cable, Scope::Connection, Scope::Potential, Scope::Enclosure];

    pub fn title(self) -> &'static str {
        match self {
            Scope::Project => tr("Project"),
            Scope::Page => tr("Pages"),
            Scope::Device => tr("Devices"),
            Scope::Part => tr("Parts"),
            Scope::Cable => tr("Cables"),
            Scope::Connection => tr("Connections"),
            Scope::Potential => tr("Potentials"),
            Scope::Enclosure => tr("Enclosures"),
        }
    }

    /// Fields of the items (besides `tech:<name>` of parts and enclosures and `prop:<name>` of the project).
    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Scope::Project => &["name", "description", "company", "creator", "date", "revision"],
            Scope::Page => &["name", "description", "function", "location", "kind"],
            Scope::Device => &["tag", "description", "part", "parts", "manufacturer"],
            Scope::Part => &["number", "type_number", "order_number", "manufacturer", "supplier", "description", "group", "certificates", "voltage", "current", "power", "power_loss", "datasheet"],
            Scope::Cable => &["tag", "type", "cores", "cross_section", "length", "part", "shielded", "bus"],
            Scope::Connection => &["potential", "kind", "color", "cross_section", "cable", "number", "from", "to"],
            Scope::Potential => &["name", "kind", "voltage", "color", "cross_section", "description"],
            Scope::Enclosure => &[
                "name", "part", "manufacturer", "width", "height", "depth", "panels", "meter_places", "mountings", "reserve_places", "control_places", "module_spaces", "apz", "rfz", "networks",
                "grid_country", "grid_operator",
            ],
        }
    }
}

impl Limits {
    /// Takes over the stricter values of a rule set.
    pub fn tighten(&mut self, o: &LimitOverrides) {
        let lower = |v: &mut f32, o: Option<f32>| {
            if let Some(x) = o.filter(|x| *x > 0.0) {
                *v = if *v > 0.0 { v.min(x) } else { x };
            }
        };
        lower(&mut self.voltage_drop, o.voltage_drop);
        lower(&mut self.disconnect_final, o.disconnect_final);
        lower(&mut self.disconnect_distribution, o.disconnect_distribution);
        lower(&mut self.max_unbalance, o.max_unbalance);
        for (v, x) in [
            (&mut self.min_cross_section_power, o.min_cross_section_power),
            (&mut self.min_cross_section_control, o.min_cross_section_control),
            (&mut self.load_reserve, o.load_reserve),
        ] {
            *v = v.max(x.unwrap_or(0.0));
        }
        for (v, x) in [
            (&mut self.total_selectivity, o.total_selectivity),
            (&mut self.shield_drive_cables, o.shield_drive_cables),
            (&mut self.shield_analog_cables, o.shield_analog_cables),
            (&mut self.surge_protection, o.surge_protection),
        ] {
            *v |= x.unwrap_or(false);
        }
    }

    /// Share of a rating that may be used, 0 … 1.
    pub fn usable(&self) -> f32 {
        (1.0 - self.load_reserve / 100.0).clamp(0.0, 1.0)
    }
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            voltage_drop: VOLTAGE_DROP_LIMIT,
            disconnect_final: 0.4,
            disconnect_distribution: 5.0,
            min_cross_section_power: 0.0,
            min_cross_section_control: 0.0,
            load_reserve: 0.0,
            max_unbalance: 0.0,
            total_selectivity: false,
            shield_drive_cables: true,
            shield_analog_cables: false,
            surge_protection: false,
        }
    }
}
