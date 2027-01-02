//! Which connections a filter of the wire numbering keeps (roadmap F25.3).

use crate::functions;
use crate::model::designation_schemes::{ConductorType, ConnectionFilter, Trade};
use crate::model::functions::FnCategory;
use crate::model::potentials::PotentialKind;
use crate::model::{Project, SymbolInst};
use crate::netlist::{Net, Netlist, PinRef};
use std::collections::{HashMap, HashSet};

/// A connection point: the id of its symbol and its index.
type Point = (u64, usize);

/// A filter with what it reads of the project, found once for a run.
pub struct Chosen<'a> {
    prj: &'a Project,
    filter: &'a ConnectionFilter,
    bridged: &'a Netlist,
    /// The connection points a cable core or a harness wire starts at, each with the other end; read only for a filter by
    /// conductors.
    carried: HashMap<Point, Vec<(Point, ConductorType)>>,
}

impl<'a> Chosen<'a> {
    pub fn new(prj: &'a Project, filter: &'a ConnectionFilter, bridged: &'a Netlist) -> Chosen<'a> {
        let mut carried: HashMap<Point, Vec<(Point, ConductorType)>> = HashMap::new();
        if !filter.conductors.is_empty() {
            let wires = prj.harnesses.iter().flat_map(|h| &h.wires).map(|key| (*key, ConductorType::Bundle));
            let cores = prj.cables.iter().flat_map(|c| {
                let of_harness = prj.harnesses.iter().any(|h| h.lines.contains(&c.id));
                let by = if of_harness { ConductorType::Bundle } else { ConductorType::Cable };
                c.core_rows.iter().filter_map(move |r| Some((r.connection?, by)))
            });
            for (key, by) in wires.chain(cores) {
                let [from, to] = key.ends();
                carried.entry(from).or_default().push((to, by));
            }
        }
        Chosen { prj, filter, bridged, carried }
    }

    /// Whether the connection (of [`super::units`]) gets a number; one without a connection point does not.
    pub fn keeps(&self, unit: &Net) -> bool {
        let f = self.filter;
        let skipped = |kind: PotentialKind| f.skip_kinds.contains(&kind);
        !unit.pins.is_empty()
            && (unit.fluid || f.skip_kinds.is_empty() || !self.kind(unit).is_some_and(skipped))
            && (unit.fluid || f.conductors.is_empty() || f.conductors.contains(&self.conductor(unit)))
            && (f.trades.is_empty() || f.trades.contains(&self.trade(unit)))
            && (f.functions.is_empty() || self.symbols(unit).any(|s| functions::of_symbol(self.prj, s).is_some_and(|d| f.functions.contains(&d.key))))
    }

    fn symbol(&self, p: &PinRef) -> &'a SymbolInst {
        &self.prj.pages[p.page].symbols[p.sym]
    }

    pub(super) fn symbols<'n>(&'n self, unit: &'n Net) -> impl Iterator<Item = &'a SymbolInst> + 'n {
        unit.pins.iter().map(move |p| self.symbol(p))
    }

    /// The kind the definition of its potential has.
    fn kind(&self, unit: &Net) -> Option<PotentialKind> {
        let potential = super::potential_of(self.prj, unit, self.bridged).filter(|p| p.named)?;
        self.prj.potentials.iter().find(|d| d.name == potential.name).map(|d| d.kind)
    }

    fn trade(&self, unit: &Net) -> Trade {
        if unit.fluid {
            Trade::Fluid
        } else if self.symbols(unit).any(|s| functions::category_of_function(self.prj, s) == Some(FnCategory::Process)) {
            Trade::Process
        } else {
            Trade::Electrical
        }
    }

    fn conductor(&self, unit: &Net) -> ConductorType {
        let points: HashSet<Point> = unit.pins.iter().map(|p| (self.symbol(p).id, p.pin)).collect();
        let by_rows = points.iter().filter_map(|p| self.carried.get(p)).flatten().filter(|(to, _)| points.contains(to)).map(|(_, by)| *by);
        // A core drawn on a wire, which has no row when its connection cannot be told apart.
        let drawn = super::found(self.prj, &unit.wires).any(|w| !w.cable.is_empty()).then_some(ConductorType::Cable);
        by_rows.chain(drawn).max().unwrap_or(ConductorType::Wire)
    }
}
