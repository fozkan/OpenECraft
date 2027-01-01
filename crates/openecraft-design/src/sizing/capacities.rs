//! The current-carrying capacities of IEC beyond the table of IEC 60204-1: cross-sections above its last one
//! (IEC 60364-5-52, tables B.52.4 and B.52.5), cables of another conductor material than the project's and the bars
//! of busbar systems, which carry the rated current their part states.

use super::*;
use crate::electrical::{Insulation, Material};
use openecraft_i18n::tr;
use serde::Deserialize;

/// The data file of IEC 60364-5-52.
#[derive(Deserialize)]
struct Large {
    standard: String,
    /// Reference method of installation.
    method: String,
    /// The ambient temperature the values are for, °C.
    ambient: f32,
    columns: Vec<Column>,
}

#[derive(Deserialize)]
struct Column {
    table: String,
    insulation: Insulation,
    material: Material,
    /// Cross-section, mm², and current, A.
    rows: Vec<(f32, f32)>,
}

impl Column {
    /// The row of the cross-section: that of the last one not above it. `None`: below or above the rows.
    fn row(&self, mm2: f32) -> Option<f32> {
        let last = self.rows.last()?.0;
        self.rows.iter().rev().find(|r| mm2 >= r.0 - 0.001).filter(|_| mm2 <= last + 0.001).map(|r| r.1)
    }
}

fn large() -> &'static Large {
    static LARGE: std::sync::OnceLock<Large> = std::sync::OnceLock::new();
    LARGE.get_or_init(|| serde_json::from_str(include_str!("../../data/conductors/iec60364-5-52.json")).expect("the table shipped with the program"))
}

fn column(c: &Conditions) -> Option<&'static Column> {
    large().columns.iter().find(|x| x.insulation == c.insulation && x.material == c.material)
}

/// The factor on the values of IEC 60364-5-52: they are for 30 °C and have columns of their own for insulation and
/// material.
fn factor(c: &Conditions) -> f32 {
    let tmax = c.insulation.max_temperature();
    ((tmax - c.ambient).max(0.0) / (tmax - large().ambient)).sqrt() * c.grouping()
}

/// The cross-sections above the table of IEC 60204-1, mm².
pub(super) fn sections() -> impl Iterator<Item = f32> {
    large().columns[0].rows.iter().map(|r| r.0)
}

/// The cross-section is above the table of IEC 60204-1.
pub(super) fn above(mm2: f32) -> bool {
    table().last().is_some_and(|last| mm2 > last.0 + 0.001)
}

/// Current-carrying capacity under the conditions; `None` above both tables.
pub(super) fn capacity(c: &Conditions, mm2: f32) -> Option<f32> {
    if !above(mm2) {
        return ampacity(mm2).map(|i| i * c.factor());
    }
    let column = column(c)?;
    if mm2 < column.rows.first()?.0 - 0.001 {
        // Between the two tables the last cross-section of the first counts.
        return table().last().map(|last| last.1 * c.factor());
    }
    column.row(mm2).map(|i| i * factor(c))
}

/// [`super::carries`] under the conditions.
pub(super) fn carries(c: &Conditions, mm2: f32, current: f32) -> Option<bool> {
    let enough = |iz: f32| iz + 0.01 >= current;
    match capacity(c, mm2) {
        Some(iz) => Some(enough(iz)),
        // Above the tables: it carries at least what the last cross-section does.
        None => (mm2 > 0.0 && super::sections().last().and_then(|last| capacity(c, last)).is_some_and(enough)).then_some(true),
    }
}

/// What the capacity rests on: the table and the factor of the conditions.
pub(super) fn basis(c: &Conditions, mm2: Option<f32>) -> String {
    let Some(column) = column(c).filter(|x| mm2.is_some_and(|a| x.row(a).is_some())) else { return conductors::iec_basis(c, mm2) };
    let material = match column.material {
        Material::Copper => tr("Copper"),
        Material::Aluminium => tr("Aluminium"),
    };
    tr_fmt!("{}, {}, installation method {}, {} × {}", large().standard, conductors::table_name(&column.table), large().method, material, format!("{:.2}", factor(c)))
}

/// The conditions of a cable: those of the project with the conductor material the cable or its part states.
pub(super) fn of_cable(prj: &Project, cable: &Cable) -> Conditions {
    let conditions = prj.electrical.conditions.clone();
    let own = cable.own(prj, "cable.conductor_material").filter(|v| !v.trim().is_empty()).map(Cow::into_owned);
    let stated = own.or_else(|| part(prj, &cable.part)?.tech_value("Conductor material").map(str::to_string));
    let material = match stated.as_deref().map(str::trim) {
        Some(m) if m.eq_ignore_ascii_case("Aluminium") => Material::Aluminium,
        Some(m) if m.eq_ignore_ascii_case("Copper") || m.eq_ignore_ascii_case("Tinned copper") => Material::Copper,
        _ => conditions.material,
    };
    Conditions { material, ..conditions }
}

/// The bars of a busbar system of the panel layout, drawn as wires of their cross-section.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RatedBar {
    /// The part, else the enclosure it is in.
    pub name: String,
    /// Cross-section of a pole, mm²; `None`: the part does not state it.
    pub area: Option<f32>,
    /// The rated current the part states, A.
    pub current: Option<f32>,
    /// The nets of its conductors (bridged netlist).
    pub nets: BTreeSet<usize>,
}

/// The wires that are not conductors under the conditions of the project.
#[derive(Default)]
pub(super) struct Special<'a> {
    project: Conditions,
    /// The wires of cables of another conductor material.
    cores: HashMap<(usize, u64), Conditions>,
    /// The wires on the conductors of busbar systems that are no cable and have no wire type.
    bars: HashMap<(usize, u64), Vec<&'a RatedBar>>,
}

impl<'a> Special<'a> {
    pub fn new(prj: &Project, (nl, open): (&Netlist, &Netlist), cores: &crate::netlist::WireCores, rated: &'a [RatedBar]) -> Special<'a> {
        let project = prj.electrical.conditions.clone();
        let cables: HashMap<&str, Conditions> = prj.cables.iter().map(|c| (c.tag.as_str(), of_cable(prj, c))).filter(|c| c.1 != project).collect();
        let special = cores.iter().filter_map(|(wire, core)| Some((*wire, cables.get(core.0)?.clone()))).collect();
        let mut bars: HashMap<(usize, u64), Vec<&RatedBar>> = HashMap::new();
        if !rated.is_empty() {
            // The wires of a run have the wire type one of them or its connection class states.
            let on: BTreeSet<usize> = rated.iter().flat_map(|b| &b.nets).flat_map(|&n| &nl.nets[n].wires).filter_map(|w| open.wire_net.get(&w.1).copied()).collect();
            let runs = on.iter().flat_map(|&n| crate::potentials::runs(prj, &open.nets[n]));
            let typed: HashSet<u64> = runs.filter(|run| !crate::potentials::wire_type_of(prj, &crate::wirenum::wires_of(prj, run)).trim().is_empty()).flat_map(|run| run.wires).map(|w| w.1).collect();
            for bar in rated {
                for wire in bar.nets.iter().flat_map(|&n| &nl.nets[n].wires).filter(|w| !cores.contains_key(w) && !typed.contains(&w.1)) {
                    bars.entry(*wire).or_default().push(bar);
                }
            }
        }
        Special { project, cores: special, bars }
    }

    /// The wire may be one of them.
    pub fn has(&self, wire: (usize, u64)) -> bool {
        self.cores.contains_key(&wire) || self.bars.contains_key(&wire)
    }

    /// The bar the wire is: it has the cross-section of a busbar system on its conductor. One whose bars are not
    /// stated may be every wire above 120 mm². Of several the one with the least known or lowest rating.
    fn bar(&self, wire: (usize, u64), mm2: f32) -> Option<&'a RatedBar> {
        let bars = self.bars.get(&wire)?.iter().copied().filter(|b| b.area.map_or_else(|| above(mm2), |a| (a - mm2).abs() < 0.5));
        bars.min_by(|a, b| a.rated().unwrap_or(0.0).total_cmp(&b.rated().unwrap_or(0.0)))
    }

    pub fn is_bar(&self, wire: (usize, u64), mm2: Option<f32>) -> bool {
        mm2.is_some_and(|a| self.bar(wire, a).is_some())
    }

    fn conditions(&self, wire: (usize, u64)) -> &Conditions {
        self.cores.get(&wire).unwrap_or(&self.project)
    }

    pub fn capacity(&self, wire: (usize, u64), mm2: f32) -> Option<f32> {
        match self.bar(wire, mm2) {
            Some(bar) => bar.rated(),
            None => capacity(self.conditions(wire), mm2),
        }
    }

    pub fn carries(&self, wire: (usize, u64), mm2: f32, current: f32) -> Option<bool> {
        match self.bar(wire, mm2) {
            Some(bar) => bar.rated().map(|iz| iz + 0.01 >= current),
            None => carries(self.conditions(wire), mm2, current),
        }
    }

    /// What the capacity of the wire rests on, and whether the message names it: another source than the table of
    /// IEC 60204-1.
    pub fn basis(&self, wire: (usize, u64), mm2: Option<f32>) -> (String, bool) {
        match mm2.and_then(|a| self.bar(wire, a)) {
            Some(bar) => (tr_fmt!("rated current of the busbar {}", bar.name), true),
            None => (basis(self.conditions(wire), mm2), mm2.is_some_and(above)),
        }
    }

    /// The message for a wire behind `device` whose capacity is not known.
    pub fn gap(&self, device: &str, cross_section: &str, wire: (usize, u64), mm2: Option<f32>) -> IssueText {
        match mm2.and_then(|a| self.bar(wire, a)) {
            Some(bar) => IssueText::new(tr_const!("{}: not verified, the part data of the busbar {} behind it lacks the rated current or the bar size"), &[&device, &bar.name]),
            None => IssueText::new(tr_const!("{}: not verified, no current-carrying capacity known for the cross-section {} behind it"), &[&device, &cross_section]),
        }
    }
}

impl RatedBar {
    /// Its rated current, known only with the size the wire is recognised by.
    fn rated(&self) -> Option<f32> {
        self.current.filter(|_| self.area.is_some())
    }
}

#[cfg(test)]
mod tests;
