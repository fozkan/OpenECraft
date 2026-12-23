//! Temperature-rise verification of an assembly by calculation (IEC 61439-1, 10.10.4),
//! next to the cooling estimate of [`super::calculate`]:
//!
//! - a single compartment up to 630 A (10.10.4.2): the power loss of the devices
//!   within the permissible power loss of the enclosure that its maker gives
//!   (`Permissible power loss: 250 W`, `Power loss at 20 K: 87.2 W`; with the rise,
//!   the devices must stand the air at that rise);
//! - assemblies up to 1600 A (10.10.4.3) with the method of IEC/TR 60890: the air
//!   temperature rise at mid-height Δt0.5 = d · k · P^x and at the top Δt1.0 = c · Δt0.5,
//!   compared at the top edge of every device with its highest ambient temperature.
//!
//! Every circuit is loaded to 80 % of the rated current of its devices (10.10.4.2.1 c),
//! so the power loss of a device with a rated current counts 0.8² of its loss at rated
//! current (losses scale with I²); devices without one count their whole loss. The
//! ambient is 35 °C (or the enclosure's highest ambient temperature when higher).
//!
//! Approximations: the rated current of the enclosure is the largest rated current of
//! its devices (the incoming device carries the current of the whole enclosure), and
//! the circuits are not limited to the rated current of the assembly together (on the
//! safe side). The factors k and c of IEC/TR 60890 are curves (figures 3 to 8 of the
//! 2014 edition): the tables below are graph readings, interpolated linearly. Below
//! mid-height the characteristic is the straight line continued (the report's curve
//! falls towards 0 there: on the safe side).

use crate::panel::EnclosureExt;
use openecraft_i18n::{tr, tr_const};
use super::{Climate, Installation};
use crate::issue::Issue;
use crate::model::Project;
use crate::panel::{part_by_number, Enclosure, ItemKind};
use crate::properties::Origin;
use crate::table::Table;

/// Load of every circuit against the rated current of its devices (IEC 61439-1,
/// 10.10.4.2.1 c and 10.10.4.3.1 c).
pub const LOAD: f32 = 0.8;
/// Highest rated current of the verification by the permissible power loss of a single
/// compartment (10.10.4.2).
pub const SINGLE_LIMIT: f32 = 630.0;
/// Highest rated current of the calculation with IEC/TR 60890 (10.10.4.3).
pub const CALCULATION_LIMIT: f32 = 1600.0;
/// Highest air temperature rise at a device whose part gives no highest ambient
/// temperature when the project gives no highest air temperature for such devices
/// either (`PanelRules::device_temperature`), K.
pub const RISE_LIMIT: f32 = 40.0;
/// Ambient air temperature of IEC 61439-1 (mean over 24 h), °C.
pub const AMBIENT: f32 = 35.0;
/// IEC/TR 60890 distinguishes enclosures by their effective cooling surface: above
/// this one figures 1 to 4, up to it figures 5 and 6 (m²).
pub const SMALL: f32 = 1.25;

/// How the temperature rise of an enclosure is verified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// Single compartment up to 630 A: within the permissible power loss of the
    /// enclosure (10.10.4.2).
    Permissible,
    /// Up to 1600 A: air temperature rise by IEC/TR 60890 (10.10.4.3).
    Calculation,
    /// Neither applies: verification by test (10.10.2) or derivation (10.10.3).
    Test,
}

impl Method {
    pub fn title(self) -> &'static str {
        match self {
            Method::Permissible => tr("Permissible power loss (10.10.4.2)"),
            Method::Calculation => tr("Calculation, IEC/TR 60890 (10.10.4.3)"),
            Method::Test => tr("Test or derivation (10.10.2, 10.10.3)"),
        }
    }
}

/// The air temperature rise of IEC/TR 60890 and its factors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Calculation {
    /// Effective cooling surface Ae (m²).
    pub surface: f32,
    /// Enclosure constant k, temperature distribution factor c, partition factor d,
    /// exponent x.
    pub k: f32,
    pub c: f32,
    pub d: f32,
    pub x: f32,
    /// Shape factor of the curves of c: f = h^1.35 / Ab above 1.25 m², g = h / w up to it.
    pub shape: f32,
    /// Air temperature rise at mid-height Δt0.5 and at the top Δt1.0 (K); up to
    /// 1.25 m² Δt1.0 is the rise at three quarters of the height Δt0.75, which holds
    /// up to the roof.
    pub half: f32,
    pub top: f32,
    /// The curves of the report end before the values of the enclosure: their last
    /// value is taken.
    pub beyond_curves: bool,
}

impl Calculation {
    /// Air temperature rise at a height of the enclosure (0 bottom, 1 roof), K: the
    /// temperature-rise characteristic of IEC/TR 60890, a straight line through Δt0.5
    /// and Δt1.0 (Δt0.75 up to 1.25 m², constant above three quarters of the height),
    /// not below 0.
    pub fn rise_at(&self, height: f32) -> f32 {
        let h = height.clamp(0.0, 1.0);
        let (upper, span) = if self.surface > SMALL { (1.0, 0.5) } else { (0.75, 0.25) };
        let h = h.min(upper);
        (self.half + (self.top - self.half) * (h - 0.5) / span).max(0.0)
    }
}

/// A device against the air temperature at its height.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceRise {
    pub tag: String,
    /// Height of its top edge in the enclosure, 0 bottom to 1 roof.
    pub height: f32,
    /// Air temperature there, °C.
    pub air: f32,
    /// Highest ambient temperature of its part, °C; otherwise that of the project for
    /// devices without data, otherwise the ambient plus [`RISE_LIMIT`].
    pub limit: f32,
    pub from_part: bool,
}

impl DeviceRise {
    pub fn too_warm(&self) -> bool {
        self.air > self.limit + 0.05
    }
}

/// The temperature-rise verification of an enclosure.
#[derive(Clone, Debug, PartialEq)]
pub struct Verification {
    /// Power loss of the devices at their rated current plus the additional loss (W).
    pub rated_loss: f32,
    /// Power loss with every circuit at 80 % of its rated current (W).
    pub loss: f32,
    /// Largest rated current of the devices (A).
    pub current: Option<f32>,
    /// Devices with parts but without power loss data.
    pub without_data: Vec<String>,
    /// Permissible power loss of the enclosure from its part (W) and the temperature
    /// rise it holds for (K), when given.
    pub permissible: Option<(f32, Option<f32>)>,
    pub method: Method,
    /// Why the calculation does not apply (catalog key), for [`Method::Test`].
    pub reason: Option<&'static str>,
    /// The section with the highest air temperature rise at the top.
    pub calculation: Option<Calculation>,
    /// Number of fictitious sections the enclosure is divided into.
    pub sections: usize,
    pub devices: Vec<DeviceRise>,
}

impl Verification {
    /// Verified: `None` when it has to be verified by test.
    pub fn passed(&self) -> Option<bool> {
        match self.method {
            Method::Permissible => Some(self.permissible.is_some_and(|(p, _)| self.loss <= p + 0.05) && !self.devices.iter().any(DeviceRise::too_warm)),
            Method::Calculation => Some(!self.devices.iter().any(DeviceRise::too_warm)),
            Method::Test => None,
        }
    }
}

/// Rated current of a part (`Rated current: 250 A`, otherwise its current), A.
fn rated_current(part: &crate::parts::Part) -> Option<f32> {
    part.tech_value("Rated current").and_then(crate::sizing::parse_current).or_else(|| crate::sizing::parse_current(&part.current)).filter(|c| *c > 0.0)
}

/// Permissible power loss of an enclosure part (W) and the temperature rise it holds
/// for (K): `Permissible power loss: 250 W` or `Power loss at 20 K: 87.2 W`.
pub fn permissible_loss(part: &crate::parts::Part) -> Option<(f32, Option<f32>)> {
    if let Some(v) = part.tech_value("Permissible power loss").and_then(number) {
        return Some((v, None));
    }
    part.tech_data.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        let rise = k.trim().strip_prefix("Power loss at ")?.trim().strip_suffix('K')?;
        Some((number(v)?, Some(number(rise)?)))
    })
}

fn number(v: &str) -> Option<f32> {
    let num: String = v.trim().chars().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect();
    num.replace(',', ".").parse().ok().filter(|v: &f32| v.is_finite() && *v > 0.0)
}

/// Effective power loss of the devices placed in an enclosure: (at rated current,
/// with the circuits at 80 %, largest rated current, devices without data).
fn device_losses(prj: &Project, e: &Enclosure) -> (f32, f32, Option<f32>, Vec<String>) {
    let (mut rated, mut loaded, mut current, mut without) = (0.0, 0.0, None::<f32>, Vec::new());
    for super::PlacedLoss { tag, loss, parts } in super::placed_losses(prj, e) {
        // Every device counts with its rated current, also one without power loss data.
        for i in parts.iter().filter_map(|(p, _)| rated_current(p)) {
            current = Some(current.map_or(i, |c| c.max(i)));
        }
        match loss {
            // Set for the device: the loss at its real load, not reduced any further.
            Some((l, Origin::Stored)) => {
                rated += l;
                loaded += l;
            }
            Some((_, Origin::Part)) => {
                for (part, n) in &parts {
                    let l = part.power_loss().unwrap_or(0.0) * n;
                    rated += l;
                    loaded += if rated_current(part).is_some() { l * LOAD * LOAD } else { l };
                }
            }
            // A default stands for the loss at the rated current, like the one of a part.
            Some((l, _)) => {
                rated += l;
                loaded += if parts.iter().any(|(p, _)| rated_current(p).is_some()) { l * LOAD * LOAD } else { l };
            }
            None if prj.devices.get(tag).is_some_and(|d| !d.parts.is_empty()) => without.push(tag.to_string()),
            None => {}
        }
    }
    (rated, loaded, current, without)
}

/// The temperature-rise verification of an enclosure (not of rooms; an open mounting
/// assembly has no enclosure: it is verified by test).
pub fn verify(prj: &Project, e: &Enclosure) -> Verification {
    let c = &e.climate;
    let (rated, loaded, current, without_data) = device_losses(prj, e);
    let extra = c.extra_loss.max(0.0);
    let permissible = part_by_number(prj, &e.part).and_then(|p| permissible_loss(&p));
    let mut v = Verification {
        rated_loss: rated + extra,
        loss: loaded + extra,
        current,
        without_data,
        permissible,
        method: Method::Test,
        reason: None,
        calculation: None,
        sections: 0,
        devices: Vec::new(),
    };
    let amps = current.unwrap_or(0.0);
    if e.is_assembly() {
        v.reason = Some(tr_const!("No enclosure: an open assembly"));
    } else if permissible.is_some() && c.partitions == 0 && amps <= SINGLE_LIMIT {
        v.method = Method::Permissible;
    } else if amps > CALCULATION_LIMIT {
        v.reason = Some(tr_const!("Rated current above 1600 A"));
    } else if c.partitions > 3 {
        v.reason = Some(tr_const!("More than three horizontal partitions"));
    } else if c.inlet > 0.0 && c.outlet < 1.1 * c.inlet {
        v.reason = Some(tr_const!("Air outlet smaller than 1.1 times the inlet"));
    } else {
        v.method = Method::Calculation;
        let sections = calculate(c, e.width / 1000.0, e.height / 1000.0, e.depth / 1000.0, v.loss);
        v.devices = device_rises(prj, e, &sections, &|calc: &Calculation, h: f32| calc.rise_at(h));
        v.calculation = sections.iter().copied().max_by(|a, b| a.top.total_cmp(&b.top));
        v.sections = sections.len();
    }
    if let (Method::Permissible, Some((_, Some(rise)))) = (v.method, v.permissible) {
        // Within the permissible loss the air stays within the rise the enclosure's
        // maker gives it for: the devices must stand that.
        v.devices = device_rises(prj, e, &[], &|_: &Calculation, _: f32| rise);
    }
    v
}

/// Ambient air temperature of the verification: 35 °C, the mean over 24 h of the
/// normal service conditions (IEC 61439-1, 7.1.1), or the highest ambient temperature
/// of the enclosure when that is higher, °C.
pub fn ambient(c: &Climate) -> f32 {
    c.ambient_max.max(AMBIENT)
}

/// The devices of an enclosure against the air temperature at their top edge, in the
/// section they stand in; `rise` gives the rise of a section at a height.
fn device_rises(prj: &Project, e: &Enclosure, sections: &[Calculation], rise: &dyn Fn(&Calculation, f32) -> f32) -> Vec<DeviceRise> {
    let ambient = ambient(&e.climate);
    let default = Some(prj.layout.checks.device_temperature).filter(|t| *t > 0.0);
    let none = Calculation { surface: 0.0, k: 0.0, c: 1.0, d: 1.0, x: 0.0, shape: 0.0, half: 0.0, top: 0.0, beyond_curves: false };
    let mut seen = std::collections::BTreeSet::new();
    e.items
        .iter()
        .filter(|i| i.kind == ItemKind::Device && !i.tag.is_empty())
        .filter(|i| seen.insert(i.tag.as_str()))
        .map(|i| {
            let offset = e.face_offset(i.face);
            let top = offset.y + i.y;
            let height = if e.height > 0.0 { (1.0 - top / e.height).clamp(0.0, 1.0) } else { 1.0 };
            let x = (offset.x + i.x + i.w / 2.0) / e.width.max(1.0);
            let calc = sections.get(((x * sections.len() as f32) as usize).min(sections.len().saturating_sub(1))).unwrap_or(&none);
            let part_limit = part_by_number(prj, &i.part).and_then(|p| crate::panel::thermal::temperature_limit(&p));
            DeviceRise {
                tag: i.tag.clone(),
                height,
                air: ambient + rise(calc, height),
                limit: part_limit.or(default).unwrap_or(ambient + RISE_LIMIT),
                from_part: part_limit.is_some(),
            }
        })
        .collect()
}

/// Surface factors b of IEC/TR 60890 (table 3 of the 2014 edition) of the roof, the
/// front, the rear, the left and the right side: exposed roof 1.4, covered roof 0.7,
/// exposed side faces 0.9, covered side faces and those of central enclosures 0.5; the
/// floor does not count.
pub fn surface_factors(i: Installation) -> [f32; 5] {
    match i {
        Installation::FreeStanding => [1.4, 0.9, 0.9, 0.9, 0.9],
        Installation::WallMounted => [1.4, 0.9, 0.5, 0.9, 0.9],
        Installation::EndFreeStanding => [1.4, 0.9, 0.9, 0.9, 0.5],
        Installation::EndWallMounted => [1.4, 0.9, 0.5, 0.9, 0.5],
        Installation::MiddleFreeStanding => [1.4, 0.9, 0.9, 0.5, 0.5],
        Installation::MiddleWallMounted => [1.4, 0.9, 0.5, 0.5, 0.5],
        Installation::MiddleWallMountedCovered => [0.7, 0.9, 0.5, 0.5, 0.5],
    }
}

/// Installation type 1 to 5 of the curves of c (figure 4 of the 2014 edition): 1
/// separate, detached on all sides; 2 first or last, detached; 3 separate for wall
/// mounting or central, detached; 4 first or last, wall mounted, or central, wall
/// mounted with covered top; 5 central, wall mounted.
pub fn installation_type(i: Installation) -> usize {
    match i {
        Installation::FreeStanding => 1,
        Installation::EndFreeStanding => 2,
        Installation::WallMounted | Installation::MiddleFreeStanding => 3,
        Installation::EndWallMounted | Installation::MiddleWallMountedCovered => 4,
        Installation::MiddleWallMounted => 5,
    }
}

/// Factor d by the number of horizontal partitions, 0 to 3 (tables 4 and 5 of the 2014
/// edition), without and with ventilation openings.
const PARTITIONS: [[f32; 4]; 2] = [[1.0, 1.05, 1.15, 1.3], [1.0, 1.05, 1.1, 1.15]];
/// Exponent x without and with ventilation openings.
const EXPONENT: [f32; 2] = [0.804, 0.715];
/// Ventilation openings smaller than this do not count (IEC/TR 60890:2022, 5.1), cm².
const SMALLEST_INLET: f32 = 10.0;
/// Enclosures wider than this, or with more effective surface, are divided into
/// fictitious sections (5.2.1 of the 2014 edition), m and m².
const SECTION_WIDTH: f32 = 1.5;
const SECTION_SURFACE: f32 = 11.5;

// The curves of the report as points (x, y) between which they are interpolated
// linearly. Approximation: graph readings, as tabulated in ABB's Electrical
// installation handbook (vol. 1, 4th edition 2006, annex B, tables 7 to 12); its table
// of figure 3 agrees with the figure of IEC/TR 60890:2014 within about 2 %.

/// k by Ae (m²), no ventilation openings, Ae > 1.25 m² (figure 3 of the 2014 edition).
const K_CLOSED: [(f32, f32); 22] = [
    (1.25, 0.524), (1.5, 0.45), (2.0, 0.35), (2.5, 0.275), (3.0, 0.225), (3.5, 0.2), (4.0, 0.185), (4.5, 0.17), (5.0, 0.16), (5.5, 0.15), (6.0, 0.14),
    (6.5, 0.135), (7.0, 0.13), (7.5, 0.125), (8.0, 0.12), (8.5, 0.115), (9.0, 0.11), (9.5, 0.105), (10.0, 0.1), (10.5, 0.095), (11.0, 0.09), (11.5, 0.085),
];

/// k by Ae (m²), no ventilation openings, Ae ≤ 1.25 m² (figure 7).
const K_SMALL: [(f32, f32); 26] = [
    (0.08, 3.973), (0.09, 3.643), (0.1, 3.371), (0.15, 2.5), (0.2, 2.022), (0.25, 1.716), (0.3, 1.5), (0.35, 1.339), (0.4, 1.213), (0.45, 1.113),
    (0.5, 1.029), (0.55, 0.96), (0.6, 0.9), (0.65, 0.848), (0.7, 0.803), (0.75, 0.764), (0.8, 0.728), (0.85, 0.696), (0.9, 0.668), (0.95, 0.641),
    (1.0, 0.618), (1.05, 0.596), (1.1, 0.576), (1.15, 0.557), (1.2, 0.54), (1.25, 0.524),
];

/// k with ventilation openings, Ae > 1.25 m² (figure 5): rows by the air inlet
/// (cm²), columns by Ae (m²).
const K_OPEN_AE: [f32; 13] = [1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 10.0, 12.0, 14.0];
const K_OPEN: [(f32, [f32; 13]); 14] = [
    (50.0, [0.36, 0.33, 0.3, 0.28, 0.26, 0.24, 0.22, 0.208, 0.194, 0.18, 0.165, 0.145, 0.135]),
    (100.0, [0.293, 0.27, 0.25, 0.233, 0.22, 0.203, 0.187, 0.175, 0.165, 0.153, 0.14, 0.128, 0.119]),
    (150.0, [0.247, 0.227, 0.21, 0.198, 0.187, 0.173, 0.16, 0.15, 0.143, 0.135, 0.123, 0.114, 0.107]),
    (200.0, [0.213, 0.196, 0.184, 0.174, 0.164, 0.152, 0.143, 0.135, 0.127, 0.12, 0.11, 0.103, 0.097]),
    (250.0, [0.19, 0.175, 0.165, 0.155, 0.147, 0.138, 0.13, 0.121, 0.116, 0.11, 0.1, 0.095, 0.09]),
    (300.0, [0.17, 0.157, 0.148, 0.14, 0.133, 0.125, 0.118, 0.115, 0.106, 0.1, 0.093, 0.088, 0.084]),
    (350.0, [0.152, 0.141, 0.135, 0.128, 0.121, 0.115, 0.109, 0.103, 0.098, 0.093, 0.087, 0.082, 0.079]),
    (400.0, [0.138, 0.129, 0.121, 0.117, 0.11, 0.106, 0.1, 0.096, 0.091, 0.088, 0.081, 0.078, 0.075]),
    (450.0, [0.126, 0.119, 0.111, 0.108, 0.103, 0.099, 0.094, 0.09, 0.086, 0.083, 0.078, 0.074, 0.07]),
    (500.0, [0.116, 0.11, 0.104, 0.1, 0.096, 0.092, 0.088, 0.085, 0.082, 0.078, 0.073, 0.07, 0.067]),
    (550.0, [0.107, 0.102, 0.097, 0.093, 0.09, 0.087, 0.083, 0.08, 0.078, 0.075, 0.07, 0.068, 0.065]),
    (600.0, [0.1, 0.095, 0.09, 0.088, 0.085, 0.082, 0.079, 0.076, 0.073, 0.07, 0.067, 0.065, 0.063]),
    (650.0, [0.094, 0.09, 0.086, 0.083, 0.08, 0.077, 0.075, 0.072, 0.07, 0.068, 0.065, 0.063, 0.061]),
    (700.0, [0.089, 0.085, 0.08, 0.078, 0.076, 0.074, 0.072, 0.07, 0.068, 0.066, 0.064, 0.062, 0.06]),
];

/// c by f = h^1.35 / Ab, no ventilation openings, Ae > 1.25 m² (figure 4): one column
/// per installation type 1 to 5.
const C_CLOSED: [(f32, [f32; 5]); 25] = [
    (0.6, [1.225, 1.21, 1.19, 1.17, 1.113]),
    (1.0, [1.24, 1.225, 1.21, 1.185, 1.14]),
    (1.5, [1.265, 1.245, 1.23, 1.21, 1.17]),
    (2.0, [1.285, 1.27, 1.25, 1.23, 1.19]),
    (2.5, [1.31, 1.29, 1.275, 1.25, 1.21]),
    (3.0, [1.325, 1.31, 1.295, 1.27, 1.23]),
    (3.5, [1.35, 1.33, 1.315, 1.29, 1.255]),
    (4.0, [1.37, 1.355, 1.34, 1.32, 1.275]),
    (4.5, [1.395, 1.375, 1.36, 1.34, 1.295]),
    (5.0, [1.415, 1.395, 1.38, 1.36, 1.32]),
    (5.5, [1.435, 1.415, 1.4, 1.38, 1.34]),
    (6.0, [1.45, 1.435, 1.42, 1.395, 1.355]),
    (6.5, [1.47, 1.45, 1.435, 1.41, 1.37]),
    (7.0, [1.48, 1.47, 1.45, 1.43, 1.39]),
    (7.5, [1.495, 1.48, 1.465, 1.44, 1.4]),
    (8.0, [1.51, 1.49, 1.475, 1.455, 1.415]),
    (8.5, [1.52, 1.505, 1.49, 1.47, 1.43]),
    (9.0, [1.535, 1.52, 1.5, 1.48, 1.44]),
    (9.5, [1.55, 1.53, 1.515, 1.49, 1.455]),
    (10.0, [1.56, 1.54, 1.52, 1.5, 1.47]),
    (10.5, [1.57, 1.55, 1.535, 1.51, 1.475]),
    (11.0, [1.575, 1.565, 1.549, 1.52, 1.485]),
    (11.5, [1.585, 1.57, 1.55, 1.525, 1.49]),
    (12.0, [1.59, 1.58, 1.56, 1.535, 1.5]),
    (12.5, [1.6, 1.585, 1.57, 1.54, 1.51]),
];

/// c with ventilation openings, Ae > 1.25 m² (figure 6): rows by the air inlet (cm²),
/// columns by f.
const C_OPEN_F: [f32; 10] = [1.5, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
const C_OPEN: [(f32, [f32; 10]); 14] = [
    (50.0, [1.3, 1.35, 1.43, 1.5, 1.57, 1.63, 1.68, 1.74, 1.78, 1.83]),
    (100.0, [1.41, 1.46, 1.55, 1.62, 1.68, 1.74, 1.79, 1.84, 1.88, 1.92]),
    (150.0, [1.5, 1.55, 1.63, 1.69, 1.75, 1.8, 1.85, 1.9, 1.94, 1.97]),
    (200.0, [1.56, 1.61, 1.67, 1.75, 1.8, 1.85, 1.9, 1.94, 1.97, 2.01]),
    (250.0, [1.61, 1.65, 1.73, 1.78, 1.84, 1.88, 1.93, 1.97, 2.01, 2.04]),
    (300.0, [1.65, 1.69, 1.75, 1.82, 1.86, 1.92, 1.96, 2.0, 2.03, 2.06]),
    (350.0, [1.68, 1.72, 1.78, 1.85, 1.9, 1.94, 1.97, 2.02, 2.05, 2.08]),
    (400.0, [1.71, 1.75, 1.81, 1.87, 1.92, 1.96, 2.0, 2.04, 2.07, 2.1]),
    (450.0, [1.74, 1.77, 1.83, 1.88, 1.94, 1.97, 2.02, 2.05, 2.08, 2.12]),
    (500.0, [1.76, 1.79, 1.85, 1.9, 1.95, 1.99, 2.04, 2.06, 2.1, 2.13]),
    (550.0, [1.77, 1.82, 1.88, 1.93, 1.97, 2.01, 2.05, 2.08, 2.11, 2.14]),
    (600.0, [1.8, 1.83, 1.88, 1.94, 1.98, 2.02, 2.06, 2.09, 2.12, 2.15]),
    (650.0, [1.81, 1.85, 1.9, 1.95, 1.99, 2.04, 2.07, 2.1, 2.14, 2.17]),
    (700.0, [1.83, 1.87, 1.92, 1.96, 2.0, 2.05, 2.08, 2.12, 2.15, 2.18]),
];

/// c by g = h / w, no ventilation openings, Ae ≤ 1.25 m² (figure 8).
const C_SMALL: [(f32, f32); 29] = [
    (0.0, 1.0), (0.1, 1.02), (0.2, 1.04), (0.3, 1.06), (0.4, 1.078), (0.5, 1.097), (0.6, 1.118), (0.7, 1.137), (0.8, 1.156), (0.9, 1.174),
    (1.0, 1.188), (1.1, 1.2), (1.2, 1.21), (1.3, 1.22), (1.4, 1.226), (1.5, 1.231), (1.6, 1.237), (1.7, 1.24), (1.8, 1.244), (1.9, 1.246),
    (2.0, 1.249), (2.1, 1.251), (2.2, 1.253), (2.3, 1.254), (2.4, 1.255), (2.5, 1.256), (2.6, 1.257), (2.7, 1.258), (2.8, 1.259),
];

/// A curve at x, linearly between its points; outside them its first or last value
/// and `true`.
fn curve(points: &[(f32, f32)], x: f32) -> (f32, bool) {
    let (first, last) = (points[0], points[points.len() - 1]);
    if x < first.0 {
        return (first.1, true);
    }
    if x > last.0 {
        return (last.1, true);
    }
    let i = points.windows(2).position(|w| x <= w[1].0).unwrap_or(0);
    let (a, b) = (points[i], points[i + 1]);
    (a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0), false)
}

/// A family of curves (one per row value) at (row, x), linearly between rows and points.
fn family<const N: usize>(rows: &[(f32, [f32; N])], columns: &[f32; N], row: f32, x: f32) -> (f32, bool) {
    let at = |r: &[f32; N]| curve(&columns.iter().copied().zip(r.iter().copied()).collect::<Vec<_>>(), x);
    let points: Vec<(f32, f32)> = rows.iter().map(|(r, v)| (*r, at(v).0)).collect();
    let (v, outside_rows) = curve(&points, row);
    (v, outside_rows || at(&rows[0].1).1)
}

/// The air temperature rise of one section (fictitious or the whole enclosure) of width
/// `w`, height `h` and depth `d` (m) with the power loss `p` (W); `sides` are the
/// surface factors of its left and right side (0 for a fictitious side).
fn section(c: &Climate, w: f32, h: f32, d: f32, sides: [f32; 2], p: f32) -> Calculation {
    let [top, front, rear, ..] = surface_factors(c.installation);
    let surface = (top * w * d + (front + rear) * w * h + (sides[0] + sides[1]) * d * h).max(0.01);
    let open = c.inlet >= SMALLEST_INLET && surface > SMALL;
    let x = EXPONENT[usize::from(open)];
    let p = p.max(0.0);
    let (k, c_factor, d_factor, shape, beyond) = if surface <= SMALL {
        // Ventilation openings are not considered up to 1.25 m² (the report has no
        // curves for them): on the safe side.
        let (k, bk) = curve(&K_SMALL, surface);
        let g = h / w.max(0.01);
        let (cf, bc) = curve(&C_SMALL, g);
        (k, cf, 1.0, g, bk || bc)
    } else {
        let f = h.powf(1.35) / (w * d).max(0.001);
        let n = usize::from(c.partitions.min(3));
        if open {
            let (k, bk) = family(&K_OPEN, &K_OPEN_AE, c.inlet, surface);
            let (cf, bc) = family(&C_OPEN, &C_OPEN_F, c.inlet, f);
            (k, cf, PARTITIONS[1][n], f, bk || bc)
        } else {
            let (k, bk) = curve(&K_CLOSED, surface);
            let t = installation_type(c.installation) - 1;
            let column: Vec<(f32, f32)> = C_CLOSED.iter().map(|(f, v)| (*f, v[t])).collect();
            let (cf, bc) = curve(&column, f);
            (k, cf, PARTITIONS[0][n], f, bk || bc)
        }
    };
    let half = d_factor * k * p.powf(x);
    Calculation { surface, k, c: c_factor, d: d_factor, x, shape, half, top: c_factor * half, beyond_curves: beyond }
}

/// The air temperature rise by IEC/TR 60890 of an enclosure of width, height and depth
/// (m) with the power loss `p` (W), per section from the left: an enclosure wider than
/// 1.5 m or with an effective surface above 11.5 m² is divided into fictitious sections
/// of equal width, the loss shared by their width (the losses evenly spread), the sides
/// between them not counted (5.2.1 of the 2014 edition).
pub fn calculate(c: &Climate, w: f32, h: f32, d: f32, p: f32) -> Vec<Calculation> {
    let [_, _, _, left, right] = surface_factors(c.installation);
    let sections = |n: usize| -> Vec<Calculation> {
        let sw = w / n as f32;
        (0..n).map(|i| section(c, sw, h, d, [if i == 0 { left } else { 0.0 }, if i + 1 == n { right } else { 0.0 }], p / n as f32)).collect()
    };
    let mut n = if w > SECTION_WIDTH { (w / SECTION_WIDTH - 1e-4).ceil() as usize } else { 1 };
    let mut v = sections(n);
    while n < 16 && v.iter().any(|s| s.surface > SECTION_SURFACE) {
        n += 1;
        v = sections(n);
    }
    v
}

/// The report: the verification of every enclosure, then its devices too warm.
pub fn table(prj: &Project) -> Table {
    let mut t = Table::with_widths(&[
        (tr_const!("Enclosure"), 0.8),
        (tr_const!("Method"), 1.6),
        (tr_const!("Rated current (A)"), 0.7),
        (tr_const!("Power loss at 80 % (W)"), 0.8),
        (tr_const!("Permissible (W)"), 0.7),
        (tr_const!("Ae (m²)"), 0.6),
        (tr_const!("k / c / d / x"), 1.1),
        (tr_const!("Δt0.5 (K)"), 0.6),
        (tr_const!("Δt1.0 (K)"), 0.6),
        (tr_const!("Result"), 2.2),
    ]);
    let dash = || "–".to_string();
    for e in prj.layout.enclosures.iter().filter(|e| !e.is_room()) {
        let v = verify(prj, e);
        let calc = v.calculation;
        let result = match v.passed() {
            Some(true) => tr("Verified").to_string(),
            Some(false) if v.method == Method::Permissible && v.permissible.is_some_and(|(p, _)| v.loss > p + 0.05) => tr("Permissible power loss exceeded").to_string(),
            Some(false) => {
                let hot: Vec<String> = v.devices.iter().filter(|d| d.too_warm()).map(|d| format!("{} {:.0} > {:.0} °C", d.tag, d.air, d.limit)).collect();
                openecraft_i18n::tr_fmt!("Too warm: {}", hot.join(", "))
            }
            None => v.reason.map(tr).unwrap_or_default().to_string(),
        };
        t.push(
            vec![
                e.name.clone(),
                v.method.title().to_string(),
                v.current.map(|i| format!("{i:.0}")).unwrap_or_else(dash),
                format!("{:.0}", v.loss),
                v.permissible.map(|(p, _)| format!("{p:.0}")).unwrap_or_else(dash),
                calc.map(|c| format!("{:.2}", c.surface)).unwrap_or_else(dash),
                calc.map(|c| format!("{:.3} / {:.2} / {:.2} / {:.3}", c.k, c.c, c.d, c.x)).unwrap_or_else(dash),
                calc.map(|c| format!("{:.1}", c.half)).unwrap_or_else(dash),
                calc.map(|c| format!("{:.1}", c.top)).unwrap_or_else(dash),
                result,
            ],
            None,
        );
    }
    t
}

/// Enclosures whose temperature rise is not verified by calculation (IEC 61439-1,
/// 10.10.4): the power loss above the permissible loss of the enclosure, devices in
/// too warm air; enclosures beyond the calculation get a hint to verify by test.
pub fn problems(prj: &Project) -> Vec<Issue> {
    let mut v = Vec::new();
    for e in prj.layout.enclosures.iter().filter(|e| !e.is_room() && !e.is_assembly()) {
        let r = verify(prj, e);
        if r.loss <= 0.0 {
            continue;
        }
        let target = prj.pages.iter().position(|pg| pg.kind.enclosure() == Some(e.id)).map(|pi| (pi, 0));
        match (r.method, r.passed()) {
            (Method::Permissible, Some(false)) => {
                let (p, _) = r.permissible.unwrap_or_default();
                if r.loss > p + 0.05 {
                    v.push(crate::issue!(crate::issue::Severity::Warning, target, "{}: {} W power loss at 80 % of the rated currents exceed the permissible {} W of the enclosure (IEC 61439-1, 10.10.4.2)", e.name, format!("{:.0}", r.loss), format!("{p:.0}")));
                }
                for d in r.devices.iter().filter(|d| d.too_warm()) {
                    v.push(crate::issue!(crate::issue::Severity::Warning, target, "{}: the air at {} reaches {} °C, more than its {} °C (IEC 61439-1, 10.10.4.2)", e.name, d.tag, format!("{:.0}", d.air), format!("{:.0}", d.limit)));
                }
            }
            (Method::Calculation, Some(false)) => {
                for d in r.devices.iter().filter(|d| d.too_warm()) {
                    v.push(crate::issue!(crate::issue::Severity::Warning, target, "{}: the air at {} reaches {} °C, more than its {} °C (IEC 61439-1, 10.10.4.3)", e.name, d.tag, format!("{:.0}", d.air), format!("{:.0}", d.limit)));
                }
            }
            (Method::Test, _) => {
                if let Some(reason) = r.reason {
                    v.push(crate::issue!(crate::issue::Severity::Info, target, "{}: the temperature rise must be verified by test ({})", e.name, openecraft_i18n::tr(reason)));
                }
            }
            _ => {}
        }
    }
    v
}

#[cfg(test)]
mod tests;
