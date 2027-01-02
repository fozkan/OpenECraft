//! Which group of the wire numbering numbers each connection, and which connections carry one number (roadmap F25.4).

use super::{points_in, potential_index, through, Chosen, Parts, Through};
use crate::functions;
use crate::model::connection::{values_of, Index};
use crate::model::designation_schemes::{Extent, GroupBy, NumberGroup, SubScope};
use crate::model::functions::FnCategory;
use crate::model::plc_hw::PointGroup;
use crate::model::{NumberPer, Project, SymbolInst};
use crate::netlist::{Net, Netlist};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

/// What the settings make of the units of a project ([`super::units`]), by the index of each.
pub struct Plan {
    /// The groups in their order and last how the connections no group takes are numbered.
    groups: Vec<NumberGroup>,
    /// The index into `groups`.
    group: Vec<usize>,
    /// The first of the units that carry one number with it.
    number: Vec<usize>,
    /// The first of the units that carry one designation with it, apart from the subcounter.
    designation: Vec<usize>,
    /// The potential by its index in the bridged netlist.
    potential: Vec<Option<usize>>,
    /// Whether the filter of the settings keeps it.
    kept: Vec<bool>,
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// The first unit of each set of units with one key, joined in `parent`.
fn join<K: std::hash::Hash + Eq>(parent: &mut [usize], units: impl Iterator<Item = (K, usize)>) {
    let mut first: HashMap<K, usize> = HashMap::new();
    for (key, u) in units {
        let (a, b) = (root(parent, *first.entry(key).or_insert(u)), root(parent, u));
        parent[a.max(b)] = a.min(b);
    }
}

fn roots(mut parent: Vec<usize>) -> Vec<usize> {
    (0..parent.len()).map(|u| root(&mut parent, u)).collect()
}

/// Adds to the connections `mine` that `group` takes those of its extent that are still `free`.
pub(super) fn spread(mine: &mut HashSet<usize>, group: &NumberGroup, free: &[bool], potential: &[Option<usize>], terminals: &[Through]) {
    if group.extent == Extent::Potential {
        let potentials: HashSet<usize> = mine.iter().filter_map(|&u| potential[u]).collect();
        mine.extend((0..free.len()).filter(|&u| free[u] && potential[u].is_some_and(|p| potentials.contains(&p))));
    }
    // The sides of a feed-through terminal carry one number: the first group that takes one of them has them all.
    for t in terminals {
        if t.units.iter().any(|u| mine.contains(u)) {
            mine.extend(t.units.iter().copied().filter(|&u| free[u]));
        }
    }
}

impl Plan {
    /// `units` are those of `open` ([`super::units`]).
    pub fn new(prj: &Project, open: &Netlist, bridged: &Netlist, units: &[Cow<Net>]) -> Plan {
        let settings = &prj.wire_numbering;
        let mut groups = settings.groups.clone();
        let rest = groups.len();
        groups.push(settings.rest());
        // The connection of each unit: the unit itself but where its wires can have a number each.
        let net_of: Vec<Option<usize>> = units.iter().map(|u| open.wire_net.get(&u.wires.first()?.1).copied()).collect();
        let whole = |u: usize| -> &Net { net_of[u].map_or(&*units[u], |n| &open.nets[n]) };
        let potential: Vec<Option<usize>> = units.iter().map(|u| potential_index(prj, u, bridged)).collect();
        let chosen = Chosen::new(prj, &settings.filter, bridged);
        let kept: Vec<bool> = (0..units.len()).map(|u| chosen.keeps(if settings.per == NumberPer::Wire { &units[u] } else { whole(u) })).collect();
        let terminals = through(prj, units);
        let mut group = vec![rest; units.len()];
        if rest > 0 {
            let (index, parts) = (Index::all(prj), Parts::new(prj, open, bridged));
            // Hoses and pipes are counted apart.
            let mut free: Vec<bool> = (0..units.len()).map(|u| kept[u] && !units[u].fluid).collect();
            for (g, by) in settings.groups.iter().enumerate() {
                let Some(taken) = Taken::new(prj, by, bridged, &index) else { continue };
                let mut of_net: HashMap<usize, bool> = HashMap::new();
                let mut takes = |u: usize| match (by.extent, net_of[u]) {
                    (_, None) => taken.takes(&units[u]),
                    (Extent::Wire, Some(n)) => parts.splits(&open.nets[n]) && taken.takes(&units[u]),
                    (_, Some(n)) => *of_net.entry(n).or_insert_with(|| taken.takes(&open.nets[n])),
                };
                let mut mine: HashSet<usize> = (0..units.len()).filter(|&u| free[u] && takes(u)).collect();
                spread(&mut mine, by, &free, &potential, &terminals);
                for u in mine {
                    (group[u], free[u]) = (g, false);
                }
            }
        }
        let mut number: Vec<usize> = (0..units.len()).collect();
        join(&mut number, terminals.iter().enumerate().flat_map(|(t, of)| of.units.iter().map(move |&u| (t, u))));
        let shared = |u: &usize| !units[*u].fluid;
        join(&mut number, (0..units.len()).filter(shared).filter(|&u| groups[group[u]].extent != Extent::Wire).filter_map(|u| Some(((group[u], net_of[u]?), u))));
        let (all, of, at) = (&groups, &group, &potential);
        let over = |sub: bool| {
            let takes = move |u: &usize| all[of[*u]].extent == Extent::Potential && all[of[*u]].sub.is_some() == sub;
            (0..units.len()).filter(shared).filter(takes).filter_map(move |u| Some(((of[u], at[u]?), u)))
        };
        join(&mut number, over(false));
        let mut designation = number.clone();
        join(&mut designation, over(true));
        let (number, designation) = (roots(number), roots(designation));
        Plan { groups, group, number, designation, potential, kept }
    }

    /// The group that numbers the unit `u`, the last one being the settings themselves.
    pub(super) fn group_index(&self, u: usize) -> usize {
        self.group[u]
    }

    pub fn group(&self, u: usize) -> &NumberGroup {
        &self.groups[self.group[u]]
    }

    pub(super) fn groups(&self) -> &[NumberGroup] {
        &self.groups
    }

    /// The first of the units that carry one number with the unit `u`.
    pub fn number(&self, u: usize) -> usize {
        self.number[u]
    }

    /// The first of the units that carry one designation with the unit `u`, apart from the subcounter.
    pub(super) fn designation(&self, u: usize) -> usize {
        self.designation[u]
    }

    pub(super) fn kept(&self, u: usize) -> bool {
        self.kept[u]
    }

    /// Where the subcounter of the unit `u` counts; 0 for the whole project and for a group without one.
    pub fn scope(&self, u: usize, unit: &Net) -> usize {
        match self.group(u).sub.as_ref().map(|s| s.scope) {
            None | Some(SubScope::Project) => 0,
            Some(SubScope::Page) => 1 + unit.wires.iter().map(|w| w.0).min().unwrap_or_default(),
            // One without a potential counts alone.
            Some(SubScope::Potential) => self.potential[u].map_or(usize::MAX - u, |p| 1 + p),
        }
    }
}

/// A group with what it reads of the project.
pub(super) struct Taken<'a> {
    prj: &'a Project,
    by: &'a NumberGroup,
    chosen: Chosen<'a>,
    index: &'a Index<'a>,
    /// The tag its device has now.
    tag: &'a str,
}

impl<'a> Taken<'a> {
    /// `None` for a group by a device the project does not have: it takes nothing.
    pub(super) fn new(prj: &'a Project, by: &'a NumberGroup, bridged: &'a Netlist, index: &'a Index<'a>) -> Option<Taken<'a>> {
        let tag = if by.by == GroupBy::Device { by.device.as_ref()?.tag(prj)? } else { "" };
        Some(Taken { prj, by, chosen: Chosen::new(prj, &by.filter, bridged), index, tag })
    }

    pub(super) fn takes(&self, unit: &Net) -> bool {
        let by = match self.by.by {
            GroupBy::General => true,
            GroupBy::Plc => self.chosen.symbols(unit).any(|s| is_plc_point(self.prj, s)),
            GroupBy::Device => self.chosen.symbols(unit).any(|s| s.tag == self.tag),
            GroupBy::Property => values_of(&points_in(self.prj, self.index, unit)).group.text.trim() == self.by.group.trim(),
        };
        by && self.chosen.keeps(unit)
    }
}

/// Whether the symbol is a connection point of a PLC that carries a signal.
fn is_plc_point(prj: &Project, s: &SymbolInst) -> bool {
    functions::category_of_function(prj, s) == Some(FnCategory::Plc) && !s.own(prj, "plc.function_group").is_some_and(|v| PointGroup::of(&v).is_supply())
}
