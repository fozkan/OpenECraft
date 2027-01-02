//! Which connections carry a number for each of their wires: all with [`NumberPer::Wire`], else those a group of the
//! numbering with the extent of a wire takes (roadmap F25.4). Every other connection carries one number.

use super::plan::{spread, Taken};
use super::{potential_index, split, through, Chosen};
use crate::model::connection::Index;
use crate::model::designation_schemes::{ConnectionFilter, Extent};
use crate::model::{NumberPer, Project};
use crate::netlist::{Net, Netlist};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parts {
    every: bool,
    /// The first wire of each connection taken, by its ID.
    taken: BTreeSet<u64>,
}

impl Parts {
    /// [`Parts::new`] for a caller without the bridged netlist, which is built where a group reads it.
    // shortcut: a group by wire looks at the whole project on each call, keep the result beside the netlists once that is slow.
    pub fn of(prj: &Project, open: &Netlist) -> Parts {
        let settings = &prj.wire_numbering;
        let kinds = |f: &ConnectionFilter| !f.skip_kinds.is_empty();
        let reads = kinds(&settings.filter) || settings.groups.iter().any(|g| kinds(&g.filter) || g.extent == Extent::Potential);
        if reads && settings.by_wire() && settings.per != NumberPer::Wire {
            Parts::new(prj, open, &Netlist::build(prj, true))
        } else {
            Parts::new(prj, open, open)
        }
    }

    pub fn new(prj: &Project, open: &Netlist, bridged: &Netlist) -> Parts {
        let settings = &prj.wire_numbering;
        let mut parts = Parts { every: settings.per == NumberPer::Wire, taken: BTreeSet::new() };
        if parts.every || !settings.by_wire() {
            return parts;
        }
        // The groups in their order as [`super::Plan`] has them take, on whole connections.
        let nets: Vec<Cow<Net>> = open.nets.iter().map(Cow::Borrowed).collect();
        let chosen = Chosen::new(prj, &settings.filter, bridged);
        let mut free: Vec<bool> = nets.iter().map(|n| !n.fluid && chosen.keeps(n)).collect();
        let potential: Vec<Option<usize>> = nets.iter().map(|n| potential_index(prj, n, bridged)).collect();
        let (index, terminals) = (Index::all(prj), through(prj, &nets));
        for group in &settings.groups {
            let Some(by) = Taken::new(prj, group, bridged, &index) else { continue };
            let wire = group.extent == Extent::Wire;
            let takes = |net: &Net| if wire { split(prj, net).iter().any(|part| by.takes(part)) } else { by.takes(net) };
            let mut mine: HashSet<usize> = (0..nets.len()).filter(|&n| free[n] && takes(&nets[n])).collect();
            if wire {
                parts.taken.extend(mine.iter().filter_map(|&n| nets[n].wires.first()).map(|w| w.1));
            } else {
                spread(&mut mine, group, &free, &potential, &terminals);
            }
            for n in mine {
                free[n] = false;
            }
        }
        parts
    }

    /// Whether the wires of the connection `net` carry a number each.
    pub fn splits(&self, net: &Net) -> bool {
        !net.fluid && (self.every || net.wires.first().is_some_and(|w| self.taken.contains(&w.1)))
    }

    /// The parts of the connection `net` that carry one number each (see [`super::units`]); hoses and pipes stay whole.
    pub fn units_of<'n>(&self, prj: &Project, net: &'n Net) -> Vec<Cow<'n, Net>> {
        if self.splits(net) {
            split(prj, net).into_iter().map(Cow::Owned).collect()
        } else {
            vec![Cow::Borrowed(net)]
        }
    }
}
