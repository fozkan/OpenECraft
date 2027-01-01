//! The US conventions of a project (inch units, NFPA symbols, ladder rungs), off by default:
//! every project measures in millimetres and draws after IEC until it is created with them
//! (the dialogs of a new project) or its property [`UNITS`] says `in`.

use crate::model::panel::LayoutUnits;
use crate::model::{Dimension, Project};
use crate::properties::{self, Object};
use openecraft_i18n::tr;

/// The units lengths are shown in: `mm` (none) or `in`.
pub const UNITS: &str = "project.units";
/// Millimetres in an inch.
pub const INCH: f32 = 25.4;

/// The project shows lengths in inches.
pub fn inches(prj: &Project) -> bool {
    properties::get(prj, &Object::Project, UNITS) == "in"
}

/// The real length per millimetre on the page, the unit and the decimals of a new dimension on
/// a page of drawing scale `scale`: in inches with two places, else in millimetres as they are.
pub fn dimension_units(prj: &Project, scale: f32) -> (f32, &'static str, u8) {
    if inches(prj) {
        (scale / INCH, "in", 2)
    } else {
        (scale, "", 0)
    }
}

/// A new dimension on a page of drawing scale `scale`, without its points: the units of the
/// project and its settings for new dimensions.
pub fn new_dimension(prj: &Project, scale: f32) -> Dimension {
    let (scale, unit, decimals) = dimension_units(prj, scale);
    let decimals = crate::settings::dimension_decimals(prj).unwrap_or(decimals);
    Dimension { scale, unit: unit.into(), decimals, end: crate::settings::dimension_end(prj), ..Default::default() }
}

/// Takes up the US conventions: lengths in inches, the NFPA symbols in front of the others and
/// the ladder frame of 11 x 17 in for the pages that choose none ([`crate::frame::LADDER`]), the panel layout in decimal inches.
pub fn adopt(prj: &mut Project) -> Result<(), String> {
    properties::set(prj, &Object::Project, UNITS, "in")?;
    properties::set(prj, &Object::Project, "project.standard", "NFPA")?;
    if !prj.standards.order.iter().any(|s| s == "nfpa") {
        prj.standards.order.insert(0, "nfpa".into());
    }
    prj.forms.default_frame = crate::frame::LADDER.into();
    if prj.layout.units == LayoutUnits::Millimetres {
        prj.layout.units = LayoutUnits::Inches;
    }
    Ok(())
}

impl LayoutUnits {
    pub const ALL: [LayoutUnits; 3] = [LayoutUnits::Millimetres, LayoutUnits::Inches, LayoutUnits::FractionalInches];

    /// Name in the command line and MCP.
    pub fn key(self) -> &'static str {
        match self {
            LayoutUnits::Millimetres => "mm",
            LayoutUnits::Inches => "in",
            LayoutUnits::FractionalInches => "fraction",
        }
    }

    pub fn from_key(key: &str) -> Option<LayoutUnits> {
        LayoutUnits::ALL.into_iter().find(|u| u.key() == key)
    }

    pub fn title(self) -> &'static str {
        match self {
            LayoutUnits::Millimetres => tr("Millimetres"),
            LayoutUnits::Inches => tr("Inches, decimal"),
            LayoutUnits::FractionalInches => tr("Inches, fractions"),
        }
    }

    /// A length without a unit where one follows for several: whole millimetres, inches with
    /// two decimals; fractions of an inch always carry their mark.
    pub fn value(self, mm: f32) -> String {
        match self {
            LayoutUnits::Millimetres => format!("{mm:.0}"),
            LayoutUnits::Inches => format!("{:.2}", mm / INCH),
            LayoutUnits::FractionalInches => fractional_inches(mm),
        }
    }

    /// `text`, written by [`Self::value`], with its unit.
    fn with_unit(self, text: String) -> String {
        match self {
            LayoutUnits::Millimetres => format!("{text} mm"),
            LayoutUnits::Inches => format!("{text} in"),
            LayoutUnits::FractionalInches => text,
        }
    }

    /// A length with its unit: `940 mm`, `37.01 in`, `37"`.
    pub fn length(self, mm: f32) -> String {
        self.with_unit(self.value(mm))
    }

    /// Sizes with their unit once: `600 × 800 mm`, `23.62 × 31.50 in`, `23 5/8" × 31 1/2"`.
    pub fn size(self, mm: &[f32]) -> String {
        self.with_unit(mm.iter().map(|v| self.value(*v)).collect::<Vec<_>>().join(" × "))
    }

    /// A length as drawings write it: millimetres without their unit, which is understood.
    pub fn drawn(self, mm: f32) -> String {
        if self == LayoutUnits::Millimetres { self.value(mm) } else { self.length(mm) }
    }

    /// The value of a dimension: as [`Self::drawn`], millimetres with a tenth where there is one.
    pub fn dimension(self, mm: f32) -> String {
        if self != LayoutUnits::Millimetres {
            return self.length(mm);
        }
        let text = format!("{mm:.1}");
        text.strip_suffix(".0").map(str::to_string).unwrap_or(text)
    }
}

/// A length in inches to the nearest 1/16, the fraction reduced: `12 3/8"`, `1/2"`, `-3"`.
fn fractional_inches(mm: f32) -> String {
    const PARTS: u64 = 16;
    let n = (f64::from(mm.abs()) / f64::from(INCH) * PARTS as f64).round() as u64;
    let sign = if mm < 0.0 && n > 0 { "-" } else { "" };
    let (whole, rest) = (n / PARTS, n % PARTS);
    // The rest is below 16: what it shares with 16 is its lowest bit.
    let shared = if rest == 0 { PARTS } else { 1 << rest.trailing_zeros() };
    match (whole, rest) {
        (_, 0) => format!("{sign}{whole}\""),
        (0, _) => format!("{sign}{}/{}\"", rest / shared, PARTS / shared),
        _ => format!("{sign}{whole} {}/{}\"", rest / shared, PARTS / shared),
    }
}

#[cfg(test)]
mod tests;
