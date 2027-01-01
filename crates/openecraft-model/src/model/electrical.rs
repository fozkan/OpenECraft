//! Data of `crate::electrical` that the project file holds (see `docs/architecture.md`).

use serde::{Deserialize, Serialize};
use openecraft_i18n::tr;

/// Electrical design data of a project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Electrical {
    pub supply: Supply,
    pub conditions: Conditions,
    /// Diversity factor of the loads; 0: rated diversity factor of IEC 61439-1,
    /// table 101, by the number of circuits.
    pub diversity: f32,
    /// Safety functions (ISO 13849-1).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub safety: Vec<super::safety::SafetyFunction>,
    /// Ids of the built-in rule libraries the project is verified against.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub standards: Vec<String>,
    /// Customer rule sets.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rule_sets: Vec<super::rules::RuleSet>,
    /// Selectivity and back-up protection of device pairs from the manufacturers'
    /// tables; they replace the estimate from the time-current curves.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub coordination: Vec<Coordination>,
}

/// Coordination of two protective devices as tested by the manufacturer (IEC 60947-2,
/// annex A), by part number.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Coordination {
    pub upstream: String,
    pub downstream: String,
    /// Selective up to this short-circuit current, kA; 0: not given.
    pub selectivity: f32,
    /// The upstream device protects the downstream one up to this short-circuit
    /// current (back-up protection), kA; 0: not given.
    pub backup: f32,
}

/// Transformer feeding the supply, with the network upstream (IEC 60909-0).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transformer {
    /// Rated apparent power, kVA.
    pub power: f32,
    /// Rated short-circuit voltage, %.
    pub uk: f32,
    /// Load losses at rated current, W; 0: from typical values of the rated power.
    pub losses: f32,
    /// Short-circuit power of the network on the high-voltage side, MVA; 0: infinite.
    pub network: f32,
}

/// Installation conditions of the conductors: correct the current-carrying capacity
/// of IEC 60204-1 table 6 (copper, PVC, 40 °C, one circuit) and IEC 60364-5-52.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Conditions {
    /// Ambient temperature in °C.
    pub ambient: f32,
    /// Loaded circuits bunched together (IEC 60364-5-52, table B.52.17).
    pub grouped: u32,
    pub material: Material,
    pub insulation: Insulation,
    /// The tables the conductors are sized with, and what the NFPA tables ask for.
    #[serde(skip_serializing_if = "Nfpa::is_default")]
    pub nfpa: Nfpa,
}

/// Which sizing tables the project takes and the conditions only those of the NFPA know
/// (`openecraft_design::conductors`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Nfpa {
    /// Id of the sizing tables; empty: by the standard of the project.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub tables: String,
    /// Temperature rating of the insulation: 60, 75 or 90 °C.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insulation: Option<u32>,
    /// Temperature rating of the terminals in °C; none: by the size of the conductor (NFPA 70, 110.14(C)).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminals: Option<u32>,
    /// Current-carrying conductors in a raceway, cable or bundle; none: three for each bunched circuit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conductors: Option<u32>,
    /// Single conductors in free air (NFPA 70, table 310.17).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub free_air: bool,
}

impl Nfpa {
    pub fn is_default(&self) -> bool {
        *self == Nfpa::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Insulation {
    /// PVC, 70 °C.
    #[default]
    Pvc,
    /// XLPE / EPR, 90 °C.
    Xlpe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Material {
    #[default]
    Copper,
    Aluminium,
}

/// The supply at the incoming terminals of the machine / assembly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Supply {
    /// Line-to-line voltage in V.
    pub voltage: f32,
    pub frequency: f32,
    pub earthing: Earthing,
    /// Highest three-phase short-circuit current at the supply point in kA.
    pub ik_max: f32,
    /// Lowest single-phase fault current (line to PE) at the supply point in kA;
    /// 0: from the highest short-circuit current.
    pub ik_min: f32,
    /// Rated current of the supply in A; 0: not limited.
    pub rated_current: f32,
    /// R/X ratio of the supply impedance behind `ik_max`.
    pub rx: f32,
    /// TT system: resistance of the earth electrode and the protective conductor to the exposed parts (RA), Ω;
    /// 0: not given.
    #[serde(skip_serializing_if = "no_resistance")]
    pub earth_resistance: f32,
    /// Transformer feeding the supply: its impedances replace `ik_max` and `ik_min`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transformer: Option<Transformer>,
    /// Asynchronous motors fed directly from the mains add to the short-circuit
    /// current (IEC 60909-0, 3.8).
    pub motors: bool,
    /// IT system with a distributed neutral: the second fault is checked at the
    /// line-to-earth voltage.
    pub neutral: bool,
}

fn no_resistance(r: &f32) -> bool {
    *r == 0.0
}

/// Earthing system of the supply (IEC 60364-1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Earthing {
    #[default]
    TnS,
    TnC,
    TnCS,
    Tt,
    It,
}

impl Default for Conditions {
    fn default() -> Self {
        Conditions { ambient: 40.0, grouped: 1, material: Material::Copper, insulation: Insulation::Pvc, nfpa: Nfpa::default() }
    }
}

impl Default for Transformer {
    fn default() -> Self {
        Transformer { power: 630.0, uk: 6.0, losses: 0.0, network: 500.0 }
    }
}

impl Default for Supply {
    fn default() -> Self {
        Supply {
            voltage: 400.0,
            frequency: 50.0,
            earthing: Earthing::TnS,
            ik_max: 10.0,
            ik_min: 0.0,
            rated_current: 0.0,
            rx: 0.1,
            earth_resistance: 0.0,
            transformer: None,
            motors: true,
            neutral: false,
        }
    }
}

impl Electrical {
    pub fn is_default(&self) -> bool {
        *self == Electrical::default()
    }
}

impl Conditions {
    /// Resistivity in operation (voltage drop, lowest fault current): 1.25 × ρ20
    /// (IEC 60364-5-52, G.52.1), Ω·mm²/m.
    pub fn rho_hot(&self) -> f32 {
        self.material.rho20() * 1.25
    }

    /// Factor k of the adiabatic short-circuit withstand (IEC 60364-4-43, table 43A).
    pub fn k(&self) -> f32 {
        match (self.material, self.insulation) {
            (Material::Copper, Insulation::Pvc) => 115.0,
            (Material::Copper, Insulation::Xlpe) => 143.0,
            (Material::Aluminium, Insulation::Pvc) => 76.0,
            (Material::Aluminium, Insulation::Xlpe) => 94.0,
        }
    }
}

impl Insulation {
    pub const ALL: [Insulation; 2] = [Insulation::Pvc, Insulation::Xlpe];

    pub fn title(self) -> &'static str {
        match self {
            Insulation::Pvc => tr("PVC (70 °C)"),
            Insulation::Xlpe => tr("XLPE / EPR (90 °C)"),
        }
    }

    /// Highest conductor temperature in operation, °C.
    pub fn max_temperature(self) -> f32 {
        match self {
            Insulation::Pvc => 70.0,
            Insulation::Xlpe => 90.0,
        }
    }
}

impl Material {
    pub const ALL: [Material; 2] = [Material::Copper, Material::Aluminium];

    pub fn title(self) -> &'static str {
        match self {
            Material::Copper => tr("Copper"),
            Material::Aluminium => tr("Aluminium"),
        }
    }

    /// Resistivity at 20 °C in Ω·mm²/m.
    pub fn rho20(self) -> f32 {
        match self {
            Material::Copper => 0.018,
            Material::Aluminium => 0.0288,
        }
    }
}

impl Supply {
    /// Line-to-earth voltage.
    pub fn u0(&self) -> f32 {
        self.voltage / 3f32.sqrt()
    }
}

impl Transformer {
    /// Load losses: as given, otherwise about 1.1 % of the rated power (oil-immersed
    /// distribution transformers of EN 50588-1).
    pub fn load_losses(&self) -> f32 {
        if self.losses > 0.0 {
            self.losses
        } else {
            self.power * 11.0
        }
    }
}

impl Earthing {
    pub const ALL: [Earthing; 5] = [Earthing::TnS, Earthing::TnC, Earthing::TnCS, Earthing::Tt, Earthing::It];

    pub fn title(self) -> &'static str {
        match self {
            Earthing::TnS => "TN-S",
            Earthing::TnC => "TN-C",
            Earthing::TnCS => "TN-C-S",
            Earthing::Tt => "TT",
            Earthing::It => "IT",
        }
    }
}
