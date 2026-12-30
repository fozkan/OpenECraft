//! Wire harnesses: connections (point-to-point, identified by their two connection
//! point designations) assigned to a harness are made as one assembly. The harness data lists its wires with lengths and end treatment, its
//! connectors (device ends with their pin assignment) and the bundle diameter; the 3D
//! topology of the bundle is in [`topology`]. Harnesses are exported as KBL
//! (VDA 4964, [`crate::kbl`]) and through the harness interface
//! ([`crate::harness_export`]).

use crate::model::{natural_cmp, Project};
use crate::netlist::{pin_designation, PinRef};
use crate::netlist::ConnectionKey;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;
pub use crate::model::harness::{sort_ends, End, ExtraPart, Fixing, FixingKind, Harness, PartKind, Place, Protection, ProtectionKind};

pub mod queries;
pub mod routes;
pub mod rules;
pub mod space;
pub mod topology;

/// KBL connector usages ([`End::usage`]).
pub const USAGES: [&str; 4] = ["no end", "ring terminal", "splice", "dangler"];

/// End treatment of a wire end at `device:pin`: the entry of the pin, otherwise that
/// of the device.
pub fn end_of<'a>(h: &'a Harness, device: &str, pin: &str) -> Option<&'a End> {
    h.ends.iter().find(|e| e.device == device && !e.pin.is_empty() && e.pin == pin).or_else(|| h.ends.iter().find(|e| e.device == device && e.pin.is_empty()))
}

/// Terminal part, seal part and stripping length of a wire end: from the end
/// treatment of the harness, otherwise the termination chosen for the connection point
/// or device ([`crate::production::termination_of`]), ferrules (panel layout setting)
/// at device ends.
pub fn end_parts(prj: &Project, h: &Harness, device: &str, pin: &str, cross_section: &str) -> (String, String, f32) {
    let e = end_of(h, device, pin);
    let at = if pin.is_empty() { device.to_string() } else { format!("{device}:{pin}") };
    let default = match crate::production::termination_of(prj, &at, "") {
        Some(kind) => crate::production::treatment(cross_section, kind, prj.layout.ferrule_code),
        None => crate::production::end_treatment(cross_section, prj.layout.ferrules && !crate::plugs::plug_tags(prj).iter().any(|p| p == device), prj.layout.ferrule_code),
    };
    let terminal = e.map(|e| e.terminal.clone()).filter(|t| !t.is_empty()).or_else(|| default.map(|d| d.part()).filter(|p| !p.is_empty())).unwrap_or_default();
    let strip = e.map(|e| e.strip).filter(|s| *s > 0.0).or_else(|| default.map(|d| d.strip)).unwrap_or(0.0);
    (terminal, e.map(|e| e.seal.clone()).unwrap_or_default(), strip)
}

/// The two texts of a stored connection.
pub fn texts(c: &[crate::model::device_ref::DeviceText; 2]) -> [String; 2] {
    [c[0].to_string(), c[1].to_string()]
}

/// Order independent key of a connection.
pub fn key(a: &str, b: &str) -> [String; 2] {
    if natural_cmp(a, b) == std::cmp::Ordering::Greater { [b.into(), a.into()] } else { [a.into(), b.into()] }
}

/// The harness of each connection that is a wire of one (D-AG26): the single wires of the
/// harnesses and the connections the cores of their lines carry. Of a connection in two
/// harnesses the first counts.
pub fn assigned(prj: &Project) -> HashMap<ConnectionKey, String> {
    let mut out = HashMap::new();
    for h in &prj.harnesses {
        let lines = prj.cables.iter().filter(|c| h.lines.contains(&c.id)).flat_map(|c| c.core_rows.iter().filter_map(|r| r.connection));
        for key in h.wires.iter().copied().chain(lines) {
            out.entry(key).or_insert_with(|| h.tag.clone());
        }
    }
    out
}

/// Harness of the connection `key` (empty: none).
pub fn of(prj: &Project, key: ConnectionKey) -> String {
    assigned(prj).remove(&key).unwrap_or_default()
}

/// Assigns the connection `key` to the harness `tag` (empty: to none). A connection a core of a
/// line carries takes its whole line along: the harness owns lines, not single cores of them.
pub fn assign(prj: &mut Project, key: ConnectionKey, tag: &str) {
    let line = prj.cables.iter().find(|c| c.core_of(key).is_some()).map(|c| c.id);
    for h in &mut prj.harnesses {
        h.wires.retain(|k| *k != key);
        h.lines.retain(|id| Some(*id) != line);
    }
    if let Some(h) = prj.harnesses.iter_mut().find(|h| h.tag == tag) {
        match line {
            Some(id) => h.lines.push(id),
            None => h.wires.push(key),
        }
    }
}

/// Adds the line `id` to the harness `tag` (empty: takes it out of its harness); it leaves any
/// other harness, and so do the single wires its cores carry.
pub fn assign_line(prj: &mut Project, id: u64, tag: &str) {
    let carried: Vec<ConnectionKey> = prj.cables.iter().filter(|c| c.id == id).flat_map(|c| c.core_rows.iter().filter_map(|r| r.connection)).collect();
    for h in &mut prj.harnesses {
        h.lines.retain(|l| *l != id);
        h.wires.retain(|k| !carried.contains(k));
    }
    if let Some(h) = prj.harnesses.iter_mut().find(|h| h.tag == tag) {
        h.lines.push(id);
    }
}

/// The designations of the two ends of a connection key, `<symbol id>:<pin>` for an end whose
/// symbol is gone.
pub fn ends_of(prj: &Project, key: ConnectionKey) -> [String; 2] {
    key.ends().map(|(id, pin)| {
        let at = prj.pages.iter().enumerate().find_map(|(page, pg)| pg.symbols.iter().position(|s| s.id == id).map(|sym| PinRef { page, sym, pin }));
        at.map_or_else(|| format!("{id}:{pin}"), |p| pin_designation(prj, p))
    })
}

/// Orders the connection points of a net (`pins`, in schematic order) so that the
/// connections assigned to a harness stay connections: they are wires of the harness,
/// so moving pages or symbols does not chain them anew. A run of assigned connections
/// keeps together where its first point is; the other points keep their order.
pub fn keep_assigned(prj: &Project, assigned: &HashMap<ConnectionKey, String>, pins: Vec<PinRef>) -> Vec<PinRef> {
    let n = pins.len();
    if assigned.is_empty() || n < 3 {
        return pins;
    }
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    // Links between assigned points, nearest in schematic order first; each point has
    // at most two and they form no ring, so the links make paths.
    let mut links: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut group: Vec<usize> = (0..n).collect();
    // The assigned pairs among the points, found by their ends and not by trying every pair:
    // a potential over every page has thousands of points.
    let end = |p: PinRef| (prj.pages[p.page].symbols[p.sym].id, p.pin);
    let mut at: HashMap<(u64, usize), Vec<usize>> = HashMap::new();
    for (i, &p) in pins.iter().enumerate() {
        at.entry(end(p)).or_default().push(i);
    }
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for key in assigned.keys() {
        let [a, b] = key.ends();
        let (Some(xs), Some(ys)) = (at.get(&a), at.get(&b)) else { continue };
        pairs.extend(xs.iter().flat_map(|&x| ys.iter().map(move |&y| (x.min(y), x.max(y)))).filter(|(i, j)| i != j));
    }
    pairs.sort_unstable_by_key(|&(i, j)| (j - i, i));
    pairs.dedup();
    for (i, j) in pairs {
        if links[i].len() < 2 && links[j].len() < 2 {
            let (ri, rj) = (root(&mut group, i), root(&mut group, j));
            if ri != rj {
                group[ri] = rj;
                links[i].push(j);
                links[j].push(i);
            }
        }
    }
    let mut done = vec![false; n];
    let mut out = Vec::with_capacity(n);
    for s in 0..n {
        if done[s] {
            continue;
        }
        let mut path = vec![s];
        let mut k = 0;
        while k < path.len() {
            for &m in &links[path[k]] {
                if !path.contains(&m) {
                    path.push(m);
                }
            }
            k += 1;
        }
        // From the end that comes first in schematic order.
        let mut cur = path.iter().copied().filter(|&m| links[m].len() < 2).min().unwrap_or(s);
        loop {
            done[cur] = true;
            out.push(pins[cur]);
            match links[cur].iter().copied().find(|&m| !done[m]) {
                Some(m) => cur = m,
                None => break,
            }
        }
    }
    out
}

/// What the harness functions read of the analysis of the project
/// (`openecraft_core::analysis::Analysis`).
pub trait Wired {
    /// The connections of the wiring list.
    fn connections(&self) -> &[crate::netlist::Connection];
    /// The netlist with the terminals open.
    fn open(&self) -> &crate::netlist::Netlist;
    /// The wires routed in the panel layout.
    fn wiring(&self) -> &[crate::panel::RoutedWire];
    /// The 3D routing of the cables.
    fn routing(&self) -> &crate::routing3d::Routing;
    /// The wires of the harness `h` of `prj`: [`wires`], kept while nothing they read changes ([`queries`]).
    fn harness_wires(&self, prj: &Project, h: &Harness) -> Arc<Vec<HarnessWire>>;
    /// The topology of the harness `h` of `prj` with these wires: [`topology::build`], kept likewise.
    fn harness_topology(&self, prj: &Project, h: &Harness) -> Arc<topology::Topology>;
}

/// Assigned connections that do not exist in the schematic (any more): (harness, ends). The
/// single wires of a harness and the connections of an older file not moved yet, by their texts;
/// the rows of its lines are the business of the check `cable_cores`.
pub fn stale(prj: &Project, an: &dyn Wired) -> Vec<(String, [String; 2])> {
    let existing: HashSet<ConnectionKey> = an.connections().iter().map(|c| c.key).collect();
    let named: HashSet<[String; 2]> = if prj.harnesses.iter().any(|h| !h.connections.is_empty()) {
        an.connections().iter().map(|c| key(&pin_designation(prj, c.a), &pin_designation(prj, c.b))).collect()
    } else {
        HashSet::new()
    };
    prj.harnesses
        .iter()
        .flat_map(|h| {
            let wires = h.wires.iter().filter(|k| !existing.contains(k)).map(|&k| {
                let [a, b] = ends_of(prj, k);
                key(&a, &b)
            });
            wires.chain(h.connections.iter().map(texts).filter(|c| !named.contains(c))).map(|c| (h.tag.clone(), c))
        })
        .collect()
}

/// Connections (indices into `an.connections()`) whose two ends both lie on end
/// points of the given wires of a page: selecting the wires between two devices
/// selects their connection.
pub fn connections_at(prj: &Project, an: &dyn Wired, page: usize, wires: &BTreeSet<u64>) -> Vec<usize> {
    let ends: Vec<crate::geom::P> = prj.pages[page].wires.iter().filter(|w| wires.contains(&w.id)).flat_map(|w| [w.a, w.b]).collect();
    let pos = |pin: PinRef| {
        let s = &prj.pages[pin.page].symbols[pin.sym];
        prj.symbol(&s.sym).map(|d| d.pin_world(pin.pin, s.pos, s.rot, s.mirror))
    };
    let touched = |pin: PinRef| pin.page == page && pos(pin).map(|q| ends.iter().any(|e| e.same(q))).unwrap_or(false);
    (0..an.connections().len()).filter(|&i| touched(an.connections()[i].a) && touched(an.connections()[i].b)).collect()
}

/// Connections of the net a wire belongs to (indices into `an.connections()`).
pub fn connections_of_wire(an: &dyn Wired, wire: u64) -> Vec<usize> {
    let Some(net) = an.open().wire_net.get(&wire).map(|&n| &an.open().nets[n]) else { return Vec::new() };
    (0..an.connections().len()).filter(|&i| net.pins.contains(&an.connections()[i].a) && net.pins.contains(&an.connections()[i].b)).collect()
}

/// One wire of a harness.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HarnessWire {
    pub number: String,
    /// Device tag and connection point of both ends.
    pub from: (String, String),
    pub to: (String, String),
    pub color: String,
    pub cross_section: String,
    /// Length in mm (routed in the panel layout, along the stored topology, or the
    /// harness length); 0 = unknown.
    pub length: f32,
    pub routed: bool,
    /// The bundle of the harness gives the panel wiring its way and length ([`routes`]).
    pub bundled: bool,
    pub target: Option<(usize, u64)>,
    /// Potential of the wire.
    pub net: String,
    /// Potential as the wiring shows it ([`crate::netlist::Connection::potential`]).
    pub potential: String,
    /// Cable tag and core, if the wire is a cable core.
    pub cable: String,
    pub core: String,
    /// The key of its connection: its two connection points.
    pub key: crate::netlist::ConnectionKey,
}

/// A device end of a harness with its pin assignment: (pin, wire number, other end).
#[derive(Clone, Debug, PartialEq)]
pub struct Connector {
    pub device: String,
    pub pins: Vec<(String, String, String)>,
}

fn end(prj: &Project, pin: PinRef) -> (String, String) {
    let tag = prj.pages[pin.page].symbols[pin.sym].tag.clone();
    let d = pin_designation(prj, pin);
    let pin_name = d.strip_prefix(tag.as_str()).unwrap_or(&d).trim_start_matches(':').to_string();
    (tag, pin_name)
}

/// `device:pin` of a wire end (the device alone without a pin).
pub fn joined(e: &(String, String)) -> String {
    if e.1.is_empty() { e.0.clone() } else { format!("{}:{}", e.0, e.1) }
}

/// Wires of a harness, in wire number order.
pub fn wires(prj: &Project, an: &dyn Wired, tag: &str) -> Vec<HarnessWire> {
    let routed = |a: &str, b: &str| an.wiring().iter().find(|w| (w.from == a && w.to == b) || (w.from == b && w.to == a)).map(|w| (w.length, w.bundled.is_some()));
    let wires = listed(prj, an.connections().iter().filter(|c| c.harness == tag), &routed);
    match prj.harnesses.iter().find(|h| h.tag == tag) {
        Some(h) => measured(&space::in_layout(prj, an, h), &rules::steps(prj, h, &wires), wires),
        None => wires,
    }
}

/// Of the wire between two connection points its length in the panel layout, and whether its bundle gives it.
type Routed<'a> = dyn Fn(&str, &str) -> Option<(f32, bool)> + 'a;

/// The wires of the connections `conns` in wire number order, those the panel layout routes with their length
/// (`routed`), the others without one.
fn listed<'a>(prj: &Project, conns: impl Iterator<Item = &'a crate::netlist::Connection>, routed: &Routed) -> Vec<HarnessWire> {
    let mut v: Vec<HarnessWire> = conns
        .map(|c| {
            let (from, to) = (end(prj, c.a), end(prj, c.b));
            let routed = routed(&pin_designation(prj, c.a), &pin_designation(prj, c.b));
            HarnessWire {
                number: c.number.clone(),
                from,
                to,
                color: c.color.clone(),
                cross_section: c.cross_section.clone(),
                length: routed.map_or(0.0, |r| r.0),
                routed: routed.is_some(),
                bundled: routed.is_some_and(|r| r.1),
                target: Some((c.a.page, prj.pages[c.a.page].symbols[c.a.sym].id)),
                net: c.net.clone(),
                potential: c.potential.clone(),
                cable: c.cable.clone(),
                core: c.core.clone(),
                key: c.key,
            }
        })
        .collect();
    v.sort_by(|a, b| natural_cmp(&a.number, &b.number).then(natural_cmp(&joined(&a.from), &joined(&b.from))));
    v
}

/// The wires of the harness `h` (in layout coordinates, [`space::in_layout`]) with the lengths of those outside the panel layout: along the stored topology, if it
/// routes them, otherwise the length of the harness.
fn measured(h: &Harness, steps: &[rules::WireSteps], mut v: Vec<HarnessWire>) -> Vec<HarnessWire> {
    v.iter_mut().filter(|w| !w.routed).for_each(|w| w.length = h.length * 1000.0);
    if !h.nodes.is_empty() {
        let t = topology::stored(h, &v, steps);
        for (i, w) in v.iter_mut().enumerate().filter(|(_, w)| !w.routed) {
            if let Some(l) = t.wire_length(i).filter(|l| *l > 0.0) {
                w.length = l;
            }
        }
    }
    v
}

/// Device ends of the wires with their pin assignment.
pub fn connectors(wires: &[HarnessWire]) -> Vec<Connector> {
    let mut v: Vec<Connector> = Vec::new();
    let mut add = |dev: &str, pin: &str, number: &str, other: &(String, String)| {
        let entry = (pin.to_string(), number.to_string(), joined(other));
        match v.iter_mut().find(|c| c.device == dev) {
            Some(c) => c.pins.push(entry),
            None => v.push(Connector { device: dev.to_string(), pins: vec![entry] }),
        }
    };
    for w in wires {
        add(&w.from.0, &w.from.1, &w.number, &w.to);
        add(&w.to.0, &w.to.1, &w.number, &w.from);
    }
    for c in &mut v {
        c.pins.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    }
    v.sort_by(|a, b| natural_cmp(&a.device, &b.device));
    v
}

/// Outer diameter of a single core wire (PVC insulated, H05V-K / H07V-K like).
pub fn outer_diameter(cross_section: &str) -> f32 {
    let cs = crate::production::cross_section_mm2(cross_section).unwrap_or(1.0);
    1.0 + 1.6 * cs.sqrt()
}

/// Diameter of the bundle (wires packed round, 15 % gaps).
pub fn bundle_diameter(wires: &[HarnessWire]) -> f32 {
    let sum: f32 = wires.iter().map(|w| outer_diameter(&w.cross_section).powi(2)).sum();
    sum.sqrt() * 1.15
}

#[cfg(test)]
mod tests;
