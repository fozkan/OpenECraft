//! Working sections (roadmap 2.39, ADR 0012): a part of the project as a saved filter, a [`ViewDef`]
//! marked [`ViewDef::working_section`]. It holds no members: the filter is evaluated on the pages,
//! devices or cables of the project whenever the section is asked for. The exports and reports take one by
//! its name. The numbered tree of pages is something else ([`crate::sections`]).

use crate::analysis::Analysis;
use crate::block_format::{describe, evaluate_text, parse};
use crate::ext::Report;
use crate::format_lang::Value;
use crate::forms::{ReportRoot, ViewDef};
use crate::model::{Page, Project, ReportId, ReportKind};
use crate::netlist::{Connection, PinRef};
use crate::properties::{device_place, keep_device_symbols, Object};
use crate::table::Table;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeSet, HashSet};

/// The objects a section selects at the moment, all of the kind of its definition.
#[derive(Clone, Debug, PartialEq)]
pub enum Members {
    /// Page ids.
    Pages(BTreeSet<u64>),
    /// Device tags.
    Devices(BTreeSet<String>),
    /// Cable tags.
    Cables(BTreeSet<String>),
}

/// The working sections of a project in their stored order.
pub fn all(prj: &Project) -> impl Iterator<Item = &ViewDef> {
    prj.forms.view_defs.iter().filter(|d| d.working_section)
}

pub fn find<'a>(prj: &'a Project, name: &str) -> Result<&'a ViewDef, String> {
    all(prj).find(|d| d.name == name).ok_or_else(|| tr_fmt!("No working section named {}", name))
}

/// Refuses a definition that can select nothing, with the reason.
pub fn check(def: &ViewDef) -> Result<(), String> {
    if !matches!(def.root, ReportRoot::Page | ReportRoot::Device | ReportRoot::Cable) {
        return Err(tr("A working section selects pages, devices or cables").into());
    }
    if !def.filter.trim().is_empty() {
        parse(&def.filter).map_err(|e| describe(&def.filter, &e))?;
    }
    Ok(())
}

/// The objects a section selects. A filter that fails at an object is an error: the object would be
/// missing without a word.
pub fn members(prj: &Project, def: &ViewDef) -> Result<Members, String> {
    check(def)?;
    let every = def.filter.trim().is_empty();
    let _kept = (!every).then(|| keep_device_symbols(prj));
    let selected = |object: Object| -> Result<bool, String> {
        if every {
            return Ok(true);
        }
        match evaluate_text(prj, &object, &def.filter).map(|c| c.value) {
            Ok(Value::Error(e)) => Err(tr_fmt!("The filter of the working section {} fails at {}: {}", def.name, object.title(prj), e)),
            Ok(v) => Ok(v.truth()),
            Err(e) => Err(describe(&def.filter, &e)),
        }
    };
    let tags = |tags: Vec<String>, object: fn(String) -> Object| -> Result<BTreeSet<String>, String> {
        tags.into_iter().filter_map(|t| selected(object(t.clone())).map(|on| on.then_some(t)).transpose()).collect()
    };
    Ok(match def.root {
        ReportRoot::Page => Members::Pages(prj.pages.iter().filter_map(|p| selected(Object::Page(p.id)).map(|on| on.then_some(p.id)).transpose()).collect::<Result<_, _>>()?),
        ReportRoot::Device => Members::Devices(tags(prj.all_tags(), Object::Device)?),
        _ => Members::Cables(tags(prj.cables.iter().map(|c| c.tag.clone()).collect(), Object::Cable)?),
    })
}

impl Members {
    pub fn len(&self) -> usize {
        match self {
            Members::Pages(ids) => ids.len(),
            Members::Devices(tags) | Members::Cables(tags) => tags.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The indices of the pages of the section: its pages, or those its devices or cables are drawn on.
    pub fn pages(&self, prj: &Project) -> Vec<usize> {
        (0..prj.pages.len()).filter(|&i| self.on_page(&prj.pages[i])).collect()
    }

    fn on_page(&self, p: &Page) -> bool {
        match self {
            Members::Pages(ids) => ids.contains(&p.id),
            Members::Devices(tags) => p.symbols.iter().any(|s| tags.contains(&s.tag)),
            Members::Cables(tags) => cables_of(p).any(|(_, tag)| tags.contains(tag)),
        }
    }

    /// Whether the section holds a device: one it selects, or one whose main function is on a page of it.
    pub fn has_device(&self, prj: &Project, tag: &str) -> bool {
        match self {
            Members::Pages(ids) => device_place(prj, tag).is_some_and(|(page, _)| ids.contains(&prj.pages[page].id)),
            Members::Devices(tags) => tags.contains(tag),
            Members::Cables(_) => false,
        }
    }

    /// Whether the section holds a cable: one it selects, or one first drawn on a page of it.
    pub fn has_cable(&self, prj: &Project, tag: &str) -> bool {
        match self {
            Members::Pages(ids) => prj.pages.iter().find(|p| cables_of(p).any(|(_, t)| t == tag)).is_some_and(|p| ids.contains(&p.id)),
            Members::Devices(_) => false,
            Members::Cables(tags) => tags.contains(tag),
        }
    }

    /// Whether the section holds a connection: one of a cable it selects, or with an end at a device or on a page of it.
    fn has_connection(&self, prj: &Project, c: &Connection) -> bool {
        let end = |p: PinRef| match self {
            Members::Pages(ids) => ids.contains(&prj.pages[p.page].id),
            Members::Devices(tags) => tags.contains(&prj.pages[p.page].symbols[p.sym].tag),
            Members::Cables(tags) => tags.contains(&c.cable),
        };
        end(c.a) || end(c.b)
    }

    /// How many objects both sections hold. A section of pages holds the devices and cables placed on them.
    pub fn overlap(&self, prj: &Project, other: &Members) -> usize {
        match (self, other) {
            (Members::Pages(a), Members::Pages(b)) => a.intersection(b).count(),
            (Members::Devices(tags), _) => tags.iter().filter(|t| other.has_device(prj, t)).count(),
            (Members::Cables(tags), _) => tags.iter().filter(|t| other.has_cable(prj, t)).count(),
            (Members::Pages(_), _) => other.overlap(prj, self),
        }
    }

    /// Whether the object at a place of a report row is in the section; none when nothing of the kind the
    /// section selects is there.
    fn holds(&self, prj: &Project, (page, item): (usize, u64)) -> Option<bool> {
        let p = prj.pages.get(page)?;
        match self {
            Members::Pages(ids) => Some(ids.contains(&p.id)),
            Members::Devices(tags) => p.symbols.iter().find(|s| s.id == item && !s.tag.is_empty()).map(|s| tags.contains(&s.tag)),
            Members::Cables(tags) => cables_of(p).find(|(id, _)| *id == item).map(|(_, tag)| tags.contains(tag)),
        }
    }
}

/// The cable definitions, wires and connection definitions of a page that name a cable: id and tag.
pub(crate) fn cables_of(p: &Page) -> impl Iterator<Item = (u64, &str)> {
    let defs = p.cable_defs.iter().map(|d| (d.id, d.cable.as_str()));
    defs.chain(p.wires.iter().map(|w| (w.id, w.cable.as_str()))).chain(p.conn_defs.iter().map(|d| (d.id, d.cable.as_str()))).filter(|(_, tag)| !tag.is_empty())
}

/// The table of report `id` limited to a section. Each row belongs to the page, device or cable it is about
/// and is that of the whole project; the total rows are left out. A connection belongs to the sections of both
/// its ends. The bill of materials, the assembly overview and the cable totals add up only the devices and cables
/// of the section. A report whose rows cannot be told apart is refused.
pub fn limited_report(prj: &Project, an: &Analysis, reports: &[Report], id: ReportId, def: &ViewDef) -> Result<Table, String> {
    let members = members(prj, def)?;
    let refused = || tr_fmt!("This report cannot be limited to the working section {}: its rows are not each about one object of the kind it selects", def.name);
    if gathers(prj, id) {
        return Err(refused());
    }
    let kind = id.builtin();
    if matches!(kind, Some(ReportKind::BillOfMaterials | ReportKind::AssemblyOverview | ReportKind::CableTotals)) {
        let prj = material_of(prj, &members);
        let mut an = Analysis::build(&prj);
        an.set_reports(reports.to_vec());
        return Ok(an.report(&prj, id).map(|t| (*t).clone()).unwrap_or_default());
    }
    let mut table = an.report(prj, id).map(|t| (*t).clone()).unwrap_or_default();
    if table.failed {
        return Ok(table);
    }
    let rows = table.rows.len().saturating_sub(table.sum_rows);
    // The connection list has the supply connections behind the others.
    let supply = if kind == Some(ReportKind::ConnectionList) { crate::netlist::supply_connections(prj, &an.netlist, &an.open, &an.connections) } else { Vec::new() };
    let keep = match kind {
        Some(ReportKind::ConnectionList) if rows == an.connections.len() + supply.len() => an.connections.iter().chain(&supply).map(|c| Some(members.has_connection(prj, c))).collect(),
        // Their rows lead to an end of the cable, or nowhere: the cable is in the first column.
        Some(ReportKind::CableOverview | ReportKind::CableDiagram | ReportKind::CableConnections | ReportKind::CableSizing) => {
            table.rows[..rows].iter().map(|r| (!matches!(members, Members::Devices(_))).then(|| members.has_cable(prj, &r[0]))).collect()
        }
        _ => (0..rows).map(|i| table.targets.get(i).copied().flatten().and_then(|at| members.holds(prj, at))).collect::<Option<Vec<bool>>>(),
    };
    let keep = keep.ok_or_else(refused)?;
    let mut kept = keep.iter();
    table.rows.retain(|_| kept.next() == Some(&true));
    let mut kept = keep.iter();
    table.targets.retain(|_| kept.next() == Some(&true));
    let mut kept = keep.iter();
    table.parts.retain(|_| kept.next() == Some(&true));
    table.sum_rows = 0;
    // The rows above may be gone.
    table.tree_column = None;
    table.depth.clear();
    Ok(table)
}

/// Whether the rows of a report each stand for several objects, though they lead to one of them: a net, a hose
/// or a circuit is more than the place it is shown at.
fn gathers(prj: &Project, id: ReportId) -> bool {
    if let Some(d) = prj.library_report_definition(id.as_str()) {
        use ReportRoot as R;
        let one = matches!(d.root, R::Page | R::Device | R::Function | R::Cable | R::PlcChannel | R::Terminal | R::PlugPin | R::ConnectionPoint | R::TerminalStrip | R::StripElement);
        return !one || d.groups.iter().any(|g| !g.trim().is_empty());
    }
    use ReportKind as K;
    matches!(
        id.builtin(),
        Some(K::StructureOverview | K::PotentialList | K::HoseList | K::HoseConfiguration | K::FluidNetlist | K::ElectroFluid | K::PctLoops | K::Selectivity | K::PowerSupplyBudget | K::LoadCalculation | K::Inspection | K::Verification)
    )
}

/// The project with only what the devices and cables of a section are made of: the panel, the field, the
/// harnesses and the marking belong to no section.
fn material_of(prj: &Project, members: &Members) -> Project {
    let _kept = keep_device_symbols(prj);
    let devices: HashSet<String> = prj.devices.keys().filter(|t| members.has_device(prj, t)).cloned().collect();
    let cables: HashSet<String> = prj.cables.iter().filter(|c| members.has_cable(prj, &c.tag)).map(|c| c.tag.clone()).collect();
    let mut out = prj.clone();
    out.devices.retain(|t, _| devices.contains(t));
    out.cables.retain(|c| cables.contains(&c.tag));
    out.layout = Default::default();
    out.field = Default::default();
    out.harnesses.clear();
    // The default names materials.
    let m = &mut out.marking;
    for material in [&mut m.device_material, &mut m.door_material, &mut m.terminal_material, &mut m.wire_material, &mut m.cable_material] {
        material.clear();
    }
    out
}

#[cfg(test)]
mod tests;
