//! Field wiring: cables outside the enclosures, routed through the plant or along the
//! machine. A 2D plant layout (nodes with an elevation, so routes have 3D lengths)
//! holds the route network of cable trays, ladders, trunking, conduits and drag
//! chains; enclosures and field devices are placed at its nodes. Cables are planned
//! through the network along the shortest allowed path (segregation classes, fill,
//! forced via points and avoided segments of their route definition; a closed segment is
//! never used), which gives their length, the fill of every segment and the topology
//! problems. Equipotential bonding ([`bonding`]) and the accessories at the cable ends
//! ([`accessories`]) belong to the field side as well.

use crate::model::Project;
use crate::netlist::Connection;
use crate::issue::{Issue, Severity};
use crate::routing3d::Class;
use openecraft_i18n::{tr, tr_fmt};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

pub mod accessories;
pub mod bonding;
pub mod draw;
pub(crate) mod routes;
pub use accessories::{Accessory, AccessoryKind};
pub use bonding::{Bond, BondKind};
pub use crate::model::field::{Field, FieldRules, FieldText, Node, Outline, Place, RouteDef, Segment, SegmentKind};

// ---------------------------------------------------------------------- planning

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Routed,
    /// An end is not placed in the plant layout (its tag).
    NotPlaced(String),
    /// No allowed path through the network.
    NoPath,
}

/// A cable planned through the field.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldCable {
    pub cable: String,
    pub class: Class,
    /// Device tags of both ends.
    pub ends: [String; 2],
    /// Places (indices) of both ends.
    pub places: [Option<usize>; 2],
    /// Nodes and segments along the route, in order.
    pub nodes: Vec<u64>,
    pub segments: Vec<u64>,
    /// Length in the network, metres.
    pub network: f32,
    /// What the devices at both ends add ([`extra_length`]), metres.
    pub extra: [f32; 2],
    /// Length with drops, enclosure lengths, reserves and the extra lengths of the devices, metres.
    pub length: f32,
    /// Cut length (rounded up), metres.
    pub cut: f32,
    /// The length of the cable, metres, when it is marked as known ([`crate::model::Cable::length_known`]): it stays.
    pub known: Option<f32>,
    pub diameter: f32,
    pub shielded: bool,
    /// Ends that lie in an enclosure.
    pub in_enclosure: [bool; 2],
    pub status: Status,
}

impl FieldCable {
    pub fn routed(&self) -> bool {
        self.status == Status::Routed
    }

    pub fn status_text(&self) -> String {
        match &self.status {
            Status::Routed => match self.known {
                Some(length) => tr_fmt!("routed, known length of {} m stays", (length * 100.0).round() / 100.0),
                None => tr("routed").to_string(),
            },
            Status::NotPlaced(tag) => tr_fmt!("{} is not placed in the plant layout", tag),
            Status::NoPath => tr("no path through the route network").to_string(),
        }
    }
}

/// Use of a segment by the planned cables.
#[derive(Clone, Debug, PartialEq)]
pub struct SegmentUse {
    pub segment: u64,
    pub cables: Vec<String>,
    /// Cross-section of the cables, mm².
    pub area: f32,
    pub capacity: Option<f32>,
    /// Bits of the classes running in it.
    pub classes: u8,
}

impl SegmentUse {
    /// Fill in percent of the whole cross-section.
    pub fn fill(&self, s: &Segment) -> Option<f32> {
        (s.width > 0.0 && s.height > 0.0).then(|| self.area / (s.width * s.height) * 100.0)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub cables: Vec<FieldCable>,
    pub segments: Vec<SegmentUse>,
    /// Connected parts of the network.
    pub islands: usize,
    pub issues: Vec<Issue>,
}

impl Plan {
    pub fn cable(&self, tag: &str) -> Option<&FieldCable> {
        self.cables.iter().find(|c| c.cable == tag)
    }

    pub fn segment(&self, id: u64) -> Option<&SegmentUse> {
        self.segments.iter().find(|s| s.segment == id)
    }
}

fn same_location(a: &str, b: &str) -> bool {
    !a.is_empty() && a.trim_start_matches('+') == b.trim_start_matches('+')
}

/// Place where a device is reached, and whether that is an enclosure: the place of the
/// device itself, of the enclosure it is mounted in, or of its location.
pub fn place_of(prj: &Project, tag: &str) -> Option<(usize, bool)> {
    let places = &prj.field.places;
    if let Some(i) = places.iter().position(|p| p.tag == tag) {
        let enclosure = prj.layout.enclosures.iter().any(|e| same_location(&e.name, tag));
        return Some((i, enclosure));
    }
    if let Some((ei, _)) = crate::panel::locate(prj, tag) {
        let name = &prj.layout.enclosures[ei].name;
        if let Some(i) = places.iter().position(|p| same_location(&p.tag, name)) {
            return Some((i, true));
        }
    }
    let location = crate::structure::Dt::parse(tag).location;
    let i = places.iter().position(|p| p.tag.starts_with('+') && same_location(&p.tag, &location))?;
    Some((i, prj.layout.enclosures.iter().any(|e| same_location(&e.name, &location))))
}

/// Extra length of the field cables at their end at a device ([`extra_length`]).
pub const EXTRA_LENGTH: &str = "device.field_cable_extra_length";

/// The extra length a device gives the field cables at their end at it, metres; 0 without one.
pub fn extra_length(prj: &Project, tag: &str) -> f32 {
    prj.device_own(tag, EXTRA_LENGTH).and_then(|v| v.trim().parse::<f32>().ok()).filter(|m| m.is_finite()).unwrap_or(0.0)
}

/// Number of connected parts of the network (nodes without segments count alone); a closed
/// segment connects nothing.
fn islands(f: &Field) -> usize {
    let known: HashSet<u64> = f.nodes.iter().map(|n| n.id).collect();
    let links = f.segments.iter().filter(|s| !s.closed && known.contains(&s.a) && known.contains(&s.b)).map(|s| (s.a, s.b));
    let groups = routes::groups(links);
    known.iter().map(|n| groups.get(n).unwrap_or(n)).collect::<HashSet<_>>().len()
}

/// Plans the field cables: every cable with at least one end placed in the plant
/// layout is routed through the network, power first and thick cables before thin
/// ones; segments that would be overfilled are avoided while there is another way.
/// The queries of the analysis run the same steps, each part of the network by itself.
pub fn plan(prj: &Project, conns: &[Connection]) -> Plan {
    let f = &prj.field;
    if f.is_empty() {
        return Plan { islands: islands(f), ..Default::default() };
    }
    let jobs = routes::jobs(prj, conns);
    let split = routes::split(f, &jobs);
    let laid = split.parts.iter().map(|(key, part)| (*key, Arc::new(routes::lay(part)))).collect();
    joined(prj, &jobs, &split, &laid)
}

/// The plan from the cables and the routes of every part of the network.
pub(crate) fn joined(prj: &Project, jobs: &[routes::Job], split: &routes::Split, laid: &BTreeMap<u64, Arc<routes::Laid>>) -> Plan {
    let f = &prj.field;
    let rules = &f.rules;
    let mut out = Plan { islands: islands(f), ..Default::default() };
    for (job, at) in jobs.iter().zip(&split.at) {
        let mut fc = FieldCable {
            cable: job.cable.clone(),
            class: job.class,
            ends: job.ends.clone(),
            places: job.places.map(|p| p.map(|x| x.0)),
            nodes: Vec::new(),
            segments: Vec::new(),
            network: 0.0,
            extra: job.ends.each_ref().map(|tag| extra_length(prj, tag).max(0.0)),
            length: 0.0,
            cut: 0.0,
            known: prj.cable(&job.cable).filter(|c| c.length_known(prj)).map(|c| c.length),
            diameter: job.diameter,
            shielded: job.shielded,
            in_enclosure: job.places.map(|p| p.is_some_and(|x| x.1)),
            status: Status::NoPath,
        };
        if let [Some((pa, _)), Some((pb, _))] = job.places {
            if let Some((nodes, segments)) = at.and_then(|(key, i)| laid.get(&key)?.routes.get(i)?.clone()) {
                fc.network = segments.iter().filter_map(|&s| f.segment(s)).map(|s| f.segment_length(s)).sum();
                let drops = f.places[pa].drop + f.places[pb].drop;
                let cabinets = fc.in_enclosure.iter().filter(|e| **e).count() as f32 * rules.cabinet;
                fc.length = fc.network + drops + cabinets + 2.0 * rules.reserve + fc.extra.iter().sum::<f32>();
                fc.cut = if rules.cut > 0.0 { (fc.length / rules.cut - 1e-4).ceil() * rules.cut } else { fc.length };
                (fc.nodes, fc.segments, fc.status) = (nodes, segments, Status::Routed);
            }
        } else {
            let missing = usize::from(job.places[0].is_some());
            fc.status = Status::NotPlaced(job.ends[missing].clone());
        }
        out.cables.push(fc);
    }
    out.cables.sort_by(|a, b| crate::model::natural_cmp(&a.cable, &b.cable));
    out.segments = laid.values().flat_map(|l| l.segments.iter().cloned()).collect();
    out.segments.sort_by_key(|u| u.segment);
    out.issues = problems(prj, &out);
    out
}

/// Problems of the field wiring: broken references, cables without a route,
/// overfilled carriers, classes without divider, bend radii in drag chains, and the
/// problems of the bonding and the accessories.
fn problems(prj: &Project, plan: &Plan) -> Vec<Issue> {
    let f = &prj.field;
    let mut v = Vec::new();
    for s in &f.segments {
        for n in [s.a, s.b] {
            if f.node(n).is_none() {
                v.push(crate::issue!(Severity::Error, None, "Field segment {} refers to the missing node {}", f.segment_name(s.id), n));
            }
        }
    }
    for p in &f.places {
        if f.node(p.node).is_none() {
            v.push(crate::issue!(Severity::Error, None, "{} is placed at the missing node {}", p.tag, p.node));
        }
    }
    for r in &f.routes {
        if prj.cable(&r.cable).is_none() {
            v.push(crate::issue!(Severity::Warning, None, "Field route definition refers to the unknown cable {}", r.cable));
        }
        for n in r.via.iter().filter(|n| f.node(**n).is_none()) {
            v.push(crate::issue!(Severity::Warning, None, "Field route of {} runs via the missing node {}", r.cable, n));
        }
    }
    for c in &plan.cables {
        match &c.status {
            Status::Routed => match c.known {
                Some(length) if length <= 0.0 => v.push(crate::issue!(Severity::Warning, None, "Cable {}: its length is marked as known, but none is entered", c.cable)),
                Some(length) if length < c.length - 1e-3 => v.push(crate::issue!(Severity::Warning, None, "Cable {}: the known length of {} m is shorter than the {} m of its planned route", c.cable, format!("{length:.1}"), format!("{:.1}", c.length))),
                _ => {}
            },
            Status::NotPlaced(tag) => v.push(crate::issue!(Severity::Warning, None, "Field cable {}: {} is not placed in the plant layout", c.cable, tag)),
            Status::NoPath => v.push(crate::issue!(Severity::Error, None, "Field cable {} cannot be routed from {} to {}", c.cable, c.ends[0], c.ends[1])),
        }
    }
    let ends: BTreeSet<&String> = plan.cables.iter().flat_map(|c| &c.ends).collect();
    for tag in ends {
        let extra = extra_length(prj, tag);
        if extra < 0.0 {
            v.push(crate::issue!(Severity::Warning, None, "{}: the extra length of field cables of {} m is negative and not added", tag, format!("{extra:.2}")));
        }
    }
    for u in &plan.segments {
        let Some(s) = f.segment(u.segment) else { continue };
        let name = f.segment_name(s.id);
        if let Some(cap) = u.capacity.filter(|cap| u.area > *cap) {
            let fill = u.fill(s).unwrap_or(0.0);
            v.push(crate::issue!(Severity::Warning, None, "Field segment {} is filled to {} % (allowed {} %)", name, format!("{fill:.0}"), format!("{:.0}", cap / (s.width * s.height) * 100.0)));
        }
        let apart = Class::ALL.iter().any(|c| u.classes & c.bit() != 0 && u.classes & c.apart_bits() != 0);
        if apart && !s.divider {
            v.push(crate::issue!(Severity::Warning, None, "Field segment {} carries power together with signal cables without a divider", name));
        }
        if s.kind == SegmentKind::DragChain && s.bend_radius > 0.0 {
            for tag in &u.cables {
                let Some(c) = plan.cable(tag) else { continue };
                let need = c.diameter * f.rules.bend_factor;
                if need > s.bend_radius {
                    v.push(crate::issue!(Severity::Error, None, "Cable {} needs a bend radius of {} mm, drag chain {} has {} mm", tag, format!("{need:.0}"), name, format!("{:.0}", s.bend_radius)));
                }
            }
        }
    }
    v.extend(bonding::problems(prj));
    v.extend(accessories::problems(prj, plan));
    v
}

/// Takes the cut lengths of the routed field cables over as cable lengths, but for cables
/// whose length is known. Returns the number of cables changed.
pub fn apply_lengths(prj: &mut Project, plan: &Plan) -> usize {
    let mut n = 0;
    for fc in plan.cables.iter().filter(|c| c.routed() && c.known.is_none()) {
        if let Some(c) = prj.cables.iter_mut().find(|c| c.tag == fc.cable) {
            if (c.length - fc.cut).abs() > 1e-3 {
                c.length = fc.cut;
                n += 1;
            }
        }
    }
    n
}

/// The segments of the plant layout with the same carrier part.
#[derive(Clone, Debug, PartialEq)]
pub struct Carrier {
    pub part: String,
    /// The lengths of its segments, mm.
    pub lengths: Vec<f32>,
    pub segments: Vec<String>,
    /// The length the part is sold in, its data `Stock length`, mm.
    pub stock: Option<f32>,
    /// The part is counted by the piece, not by its length.
    by_piece: bool,
}

impl Carrier {
    /// The pieces of its stock length to order; `None` where the part states none.
    pub fn pieces(&self) -> Option<usize> {
        self.stock.map(|stock| crate::panel::bars_needed(&self.lengths, stock))
    }

    /// Its quantity in the bill of materials: the pieces of a part counted by the piece, else metres.
    pub fn quantity(&self) -> f32 {
        match self.pieces().filter(|_| self.by_piece) {
            Some(n) => n as f32,
            None => self.lengths.iter().sum::<f32>() / 1000.0,
        }
    }
}

/// The cable carriers of the plant layout with a part, by part number.
pub fn carriers(prj: &Project) -> Vec<Carrier> {
    let f = &prj.field;
    let mut out: BTreeMap<&str, Carrier> = BTreeMap::new();
    for s in f.segments.iter().filter(|s| !s.part.is_empty()) {
        let c = out.entry(&s.part).or_insert_with(|| {
            let part = crate::panel::part_by_number(prj, &s.part);
            Carrier {
                part: s.part.clone(),
                lengths: Vec::new(),
                segments: Vec::new(),
                stock: part.as_deref().and_then(|p| crate::panel::data_number(p, "Stock length")).filter(|mm| *mm > 0.0),
                by_piece: part.as_deref().is_some_and(|p| crate::parts::tidy::quantity_unit(&p.quantity_unit) == "Piece"),
            }
        });
        c.lengths.push(f.segment_length(s) * 1000.0);
        c.segments.push(f.segment_name(s.id));
    }
    out.into_values().collect()
}

/// Carriers, bonding conductors and cable accessories by part number, for the bill of materials.
pub fn material(prj: &Project) -> Vec<(String, f32, Vec<String>)> {
    let f = &prj.field;
    let mut m: BTreeMap<String, (f32, Vec<String>)> = BTreeMap::new();
    for c in carriers(prj) {
        let e = m.entry(c.part.clone()).or_default();
        e.0 += c.quantity();
        e.1.extend(c.segments);
    }
    for b in f.bonds.iter().filter(|b| !b.part.is_empty()) {
        let e = m.entry(b.part.clone()).or_default();
        e.0 += b.length;
        e.1.push(format!("{} – {}", b.a, b.b));
    }
    for (part, n, used) in accessories::material(prj) {
        let e = m.entry(part).or_default();
        e.0 += n;
        e.1.extend(used);
    }
    m.into_iter().map(|(k, (q, u))| (k, (q * 100.0).round() / 100.0, u)).collect()
}

#[cfg(test)]
mod tests;
