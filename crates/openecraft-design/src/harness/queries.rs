//! The wires and the topology of each harness as queries of the engine (`openecraft-query`, roadmap 2.42,
//! `docs/architecture/queries.md`), computed when they are asked for and kept from analysis to analysis.
//!
//! Inputs, each by the id of the harness:
//!
//! - `harness`: its length, nodes and segments in layout coordinates ([`super::space::in_layout`]), compared each time it
//!   is asked for, so an edit of it shows before the next analysis.
//! - `harness_listed`: its connections as wires, with the lengths of the panel wiring; `harness_ways`: their 3D routes,
//!   only of a harness without a stored topology. Taken from an analysis once.
//!
//! and `harness_grid`, the routing grid of the layout. On them:
//!
//! - `harness_wires(id)`: [`super::wires`];
//! - `harness_topology(id)`: [`topology::build`] of these wires.
//!
//! So an edit of one harness computes no other one, and an edit of the drawing or the layout those only whose wires or
//! routes it changed. The functions themselves stay as the oracle of the equality tests, and for a harness that cannot
//! be told from another one by its id and its tag (an older file).

use super::rules::{self, WireSteps};
use super::topology::{self, Topology};
use super::{joined, listed, measured, space, Harness, HarnessWire, Wired};
use crate::model::Project;
use openecraft_parts::vec3::V3;
use openecraft_query::{Db, Durability, Error, Query};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const WIRES: Query<u64, Vec<HarnessWire>> = Query { name: "harness_wires", run: wires };
const TOPOLOGY: Query<u64, Topology> = Query { name: "harness_topology", run: topology };

/// What the queries read of a harness; a number that is not a number equals itself.
struct Bundle(Harness);

impl PartialEq for Bundle {
    fn eq(&self, other: &Self) -> bool {
        self.0.same(&other.0)
    }
}

type Ways = Vec<Option<Vec<V3>>>;

fn wires(db: &Db, id: u64) -> Result<Vec<HarnessWire>, Error> {
    let listed = db.input::<u64, Vec<HarnessWire>>("harness_listed", &id)?;
    Ok(measured(&db.input::<u64, Bundle>("harness", &id)?.0, &db.input::<u64, Vec<WireSteps>>("harness_steps", &id)?, Vec::clone(&listed)))
}

fn topology(db: &Db, id: u64) -> Result<Topology, Error> {
    let (h, wires) = (db.input::<u64, Bundle>("harness", &id)?, db.get(&WIRES, id)?);
    if !h.0.nodes.is_empty() {
        return Ok(topology::stored(&h.0, &wires, &db.input::<u64, Vec<WireSteps>>("harness_steps", &id)?));
    }
    Ok(topology::along(*db.input::<(), f32>("harness_grid", &())?, &db.input::<u64, Ways>("harness_ways", &id)?, &wires))
}

/// Where the wires of the harnesses are in the lists of an analysis.
#[derive(Clone, Default)]
struct Places {
    /// The connections of each harness, by its tag.
    connections: HashMap<String, Vec<usize>>,
    /// The first wire of the panel wiring between two connection points, the smaller one first.
    wiring: HashMap<(String, String), usize>,
    /// The first route of each wire of the panel wiring and of each cable in the 3D routing.
    wire_routes: HashMap<usize, usize>,
    cable_routes: HashMap<String, usize>,
}

fn pair(a: &str, b: &str) -> (String, String) {
    (a.min(b).to_string(), a.max(b).to_string())
}

impl Places {
    fn new(an: &dyn Wired) -> Places {
        let mut out = Places::default();
        for (i, c) in an.connections().iter().enumerate().filter(|(_, c)| !c.harness.is_empty()) {
            out.connections.entry(c.harness.clone()).or_default().push(i);
        }
        if out.connections.is_empty() {
            return out;
        }
        for (i, w) in an.wiring().iter().enumerate() {
            out.wiring.entry(pair(&w.from, &w.to)).or_insert(i);
        }
        for (i, it) in an.routing().items.iter().enumerate().filter(|(_, it)| it.routed()) {
            match it.wire {
                Some(wire) => out.wire_routes.entry(wire).or_insert(i),
                None => out.cable_routes.entry(it.key.clone()).or_insert(i),
            };
        }
        out
    }

    fn listed(&self, prj: &Project, an: &dyn Wired, tag: &str) -> Vec<HarnessWire> {
        let conns = self.connections.get(tag).into_iter().flatten().map(|&i| &an.connections()[i]);
        listed(prj, conns, &|a, b| self.wiring.get(&pair(a, b)).map(|&i| &an.wiring()[i]).map(|w| (w.length, w.bundled.is_some())))
    }

    fn way(&self, an: &dyn Wired, w: &HarnessWire) -> Option<Vec<V3>> {
        if w.cable.is_empty() {
            let i = *self.wiring.get(&pair(&joined(&w.from), &joined(&w.to)))?;
            topology::points_of(an, w, Some(i), *self.wire_routes.get(&i)?)
        } else {
            topology::points_of(an, w, None, *self.cable_routes.get(&w.cable)?)
        }
    }
}

/// The wires and topologies of the harnesses of a project, brought up to date when they are asked for.
#[derive(Clone, Default)]
pub struct HarnessQueries {
    db: Db,
    /// The analysis `places` and the inputs named in `taken` and `ways` are of.
    analysis: u64,
    places: Places,
    /// The harnesses whose wires and whose routes were taken from the analysis, with the tag they were looked up by.
    taken: HashMap<u64, String>,
    ways: HashSet<u64>,
    /// The harnesses laid out in an enclosure, each with itself in layout coordinates by this analysis.
    placed: HashMap<u64, (Harness, Harness)>,
    /// The harnesses with inputs.
    held: HashSet<u64>,
}

impl HarnessQueries {
    /// [`super::wires`] of the harness `h` of `prj` and its analysis `an` with the number `analysis` (0: one that was not
    /// built); `None` where the queries cannot serve it.
    pub fn wires(&mut self, prj: &Project, an: &dyn Wired, analysis: u64, h: &Harness) -> Option<Arc<Vec<HarnessWire>>> {
        self.sync(prj, an, analysis, h)?;
        self.db.get(&WIRES, h.id).ok()
    }

    /// [`topology::build`] of these wires.
    pub fn topology(&mut self, prj: &Project, an: &dyn Wired, analysis: u64, h: &Harness) -> Option<Arc<Topology>> {
        self.sync(prj, an, analysis, h)?;
        if h.nodes.is_empty() {
            self.db.set_input("harness_grid", &(), prj.layout.routing.grid, Durability::High);
            if self.ways.insert(h.id) {
                let listed = self.db.input::<u64, Vec<HarnessWire>>("harness_listed", &h.id).ok()?;
                let ways: Ways = listed.iter().map(|w| self.places.way(an, w)).collect();
                self.db.set_input("harness_ways", &h.id, ways, Durability::Low);
            }
        }
        self.db.get(&TOPOLOGY, h.id).ok()
    }

    /// How often the query of this name ran, for tests.
    pub fn recomputed(&self, name: &str) -> usize {
        self.db.recomputed(name)
    }

    fn sync(&mut self, prj: &Project, an: &dyn Wired, analysis: u64, h: &Harness) -> Option<()> {
        if analysis == 0 || h.id == 0 || h.tag.is_empty() || prj.harnesses.iter().filter(|x| x.id == h.id || x.tag == h.tag).count() != 1 {
            return None;
        }
        if self.analysis != analysis {
            self.analysis = analysis;
            self.places = Places::new(an);
            self.taken.clear();
            self.ways.clear();
            self.placed.clear();
            let gone: Vec<u64> = self.held.iter().copied().filter(|id| prj.harnesses.iter().all(|x| x.id != *id)).collect();
            for name in ["harness", "harness_listed", "harness_steps", "harness_ways"] {
                self.db.remove_inputs(name, &gone);
            }
            gone.iter().for_each(|id| {
                self.held.remove(id);
            });
        }
        self.held.insert(h.id);
        if h.space != 0 && self.placed.get(&h.id).is_none_or(|(was, _)| !was.same(h)) {
            self.placed.insert(h.id, (h.clone(), space::in_layout(prj, an, h).into_owned()));
        }
        let own = self.placed.get(&h.id).filter(|_| h.space != 0).map_or(h, |(_, own)| own);
        let read = Harness { length: h.length, nodes: own.nodes.clone(), segments: own.segments.clone(), ..Default::default() };
        self.db.set_input("harness", &h.id, Bundle(read), Durability::Low);
        if self.taken.get(&h.id) != Some(&h.tag) {
            self.taken.insert(h.id, h.tag.clone());
            self.ways.remove(&h.id);
            self.db.set_input("harness_listed", &h.id, self.places.listed(prj, an, &h.tag), Durability::Low);
        }
        let listed = self.db.input::<u64, Vec<HarnessWire>>("harness_listed", &h.id).ok()?;
        self.db.set_input("harness_steps", &h.id, rules::steps(prj, h, &listed), Durability::Low);
        Some(())
    }
}

#[cfg(test)]
mod tests;
