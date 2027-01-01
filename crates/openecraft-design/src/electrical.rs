//! Electrical design data of a project: the supply (voltage, earthing system,
//! short-circuit currents), the installation conditions of the conductors, the
//! safety functions and the rule libraries / customer rule sets the project is
//! verified against. Also the circuits of the mains: the protective devices fed
//! from the supply, the nets behind them and the device upstream of each.

mod rotation;
pub use rotation::{reversed_motors, Reversed};

use crate::model::*;
use crate::netlist::Netlist;
use crate::functions::residual_release;
use crate::potentials::PotentialKind;
use crate::protection::Protection;
use crate::sizing::{conductor_partner, fed_at_even, is_protective, on_line_side, passes_current, protected_nets, through_partner, FeedSides};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
pub use crate::model::electrical::{Conditions, Coordination, Earthing, Electrical, Insulation, Material, Nfpa, Supply, Transformer};

/// Reduction factors for bunched circuits (IEC 60364-5-52, table B.52.17, item 1).
const GROUPING: [(u32, f32); 12] =
    [(1, 1.0), (2, 0.8), (3, 0.7), (4, 0.65), (5, 0.6), (6, 0.57), (7, 0.54), (8, 0.52), (9, 0.5), (12, 0.45), (16, 0.41), (20, 0.38)];

/// The net named `name` is a potential of the supply (L, N, PE …), not a net of its own.
pub fn is_supply_potential(prj: &Project, name: &str) -> bool {
    net_kind(prj, name) != PotentialKind::Other
}

/// Kind of the potential of a net: as defined, otherwise from its name (L1, N, PE …).
pub fn net_kind(prj: &Project, name: &str) -> PotentialKind {
    crate::potentials::net_kind(prj, name)
}

/// Nets of the mains: the phase potentials and every net reached from them through
/// protective devices, main contacts, the primaries of current transformers, the pairs
/// the function definitions declare (direct energy meters) and other pass-through
/// devices, with the phase potential each comes from.
pub fn mains(prj: &Project, nl: &Netlist) -> BTreeMap<usize, String> {
    fed_from(prj, nl, &[PotentialKind::L])
}

/// As [`mains`], with what a plus potential feeds.
pub(crate) fn live(prj: &Project, nl: &Netlist) -> BTreeMap<usize, String> {
    fed_from(prj, nl, &[PotentialKind::L, PotentialKind::DcPlus])
}

fn fed_from(prj: &Project, nl: &Netlist, kinds: &[PotentialKind]) -> BTreeMap<usize, String> {
    // A net of two names of one phase (`2L1 / L1`) has no definition under its joined name.
    let name = |n: &crate::netlist::Net| crate::potentials::common_name(prj, n).unwrap_or(&n.name).to_string();
    let start = nl.nets.iter().enumerate().filter(|(_, n)| n.named).map(|(i, n)| (i, name(n))).filter(|(_, n)| kinds.contains(&net_kind(prj, n))).collect();
    spread(prj, nl, start)
}

/// The nets a short circuit of a phase feeds, as [`mains`] finds those of the phases, with the potentials it
/// joins: no phase is known for them, so the calculations leave out what hangs there.
pub fn shorted(prj: &Project, nl: &Netlist) -> BTreeMap<usize, String> {
    let phase = |n: &crate::netlist::Net| n.labels.iter().any(|l| net_kind(prj, &l.0) == PotentialKind::L);
    spread(prj, nl, nl.nets.iter().enumerate().filter(|(_, n)| phase(n)).filter_map(|(i, n)| Some((i, crate::potentials::short_name(prj, n)?))).collect())
}

fn spread(prj: &Project, nl: &Netlist, mut todo: Vec<(usize, String)>) -> BTreeMap<usize, String> {
    let mut out: BTreeMap<usize, String> = BTreeMap::new();
    while let Some((n, phase)) = todo.pop() {
        if out.contains_key(&n) {
            continue;
        }
        out.insert(n, phase.clone());
        for p in &nl.nets[n].pins {
            let s = &prj.pages[p.page].symbols[p.sym];
            if !passes_current(prj, s) && !is_protective(prj, s) && conductor_partner(prj, s, p.pin).is_none() {
                continue;
            }
            if let Some(&m) = through_partner(prj, s, p.pin).and_then(|j| nl.pin_net.get(&(s.id, j))) {
                todo.push((m, phase.clone()));
            }
        }
    }
    out
}

/// A protective device of the mains and the circuit behind it.
#[derive(Clone, Debug)]
pub struct Circuit {
    pub device: String,
    pub page: usize,
    /// Id of the protective symbol.
    pub symbol: u64,
    pub protection: Protection,
    /// Nets on the line side of the device.
    pub line: BTreeSet<usize>,
    /// Nets behind the device ([`protected_nets`]).
    pub nets: BTreeSet<usize>,
    /// Phases the circuit is fed from.
    pub phases: BTreeSet<String>,
    /// Index of the circuit upstream.
    pub parent: Option<usize>,
    /// A residual current device protects the circuit, with this rated residual
    /// current in mA.
    pub residual: Option<f32>,
    /// Device tag of that residual current device.
    pub rcd: Option<String>,
}

impl Circuit {
    /// Final circuits (up to 32 A) must disconnect faster than distribution circuits.
    pub fn is_final(&self) -> bool {
        self.protection.rated <= 32.0
    }
}

/// A protective device fed from the mains, whether its parts give protection data or
/// not.
#[derive(Clone, Debug)]
pub struct Feed {
    pub device: String,
    pub page: usize,
    /// Id of the protective symbol.
    pub symbol: u64,
    /// Nets on the line side of the device.
    pub line: BTreeSet<usize>,
    /// Nets behind the device ([`protected_nets`]).
    pub nets: BTreeSet<usize>,
    /// Phases the device is fed from.
    pub phases: BTreeSet<String>,
    /// Index of the device upstream (among the devices of the same list).
    pub parent: Option<usize>,
    /// Device tag of the residual current device protecting it, its own or that of a
    /// device upstream.
    pub rcd: Option<String>,
}

/// Rated residual current of a residual current device (mA) as its data states it:
/// the property, `Rated residual current` of the tech data or a value in mA in the
/// description of its parts.
pub fn stated_residual_current(prj: &Project, tag: &str) -> Option<f32> {
    if let Some(v) = crate::properties::number_in_unit(prj, &crate::properties::Object::Device(tag.into()), "device.residual_current") {
        return Some(v as f32);
    }
    crate::sizing::device_parts(prj, tag).iter().find_map(|p| {
        let text = p.tech_value("Rated residual current").map(String::from).unwrap_or_else(|| p.description.clone());
        let i = text.find("mA")?;
        let num: String = text[..i].trim_end().chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<Vec<_>>().into_iter().rev().collect();
        num.parse().ok()
    })
}

/// Rated residual current of a residual current device (mA) for the calculations:
/// as stated ([`stated_residual_current`]), 30 mA otherwise.
fn residual_current(prj: &Project, tag: &str) -> f32 {
    stated_residual_current(prj, tag).unwrap_or(30.0)
}

/// The protective devices fed from the mains in schematic order, without the device
/// upstream and the residual current device ([`link`]). `turned`: [`fed_at_even`].
fn gather(prj: &Project, nl: &Netlist, turned: &FeedSides) -> Vec<Feed> {
    let mains = mains(prj, nl);
    let mut out: Vec<Feed> = Vec::new();
    let mut places: HashMap<&str, usize> = HashMap::new();
    for (pi, pg) in prj.pages.iter().enumerate().filter(|(_, p)| prj.analysed(p)) {
        for (si, s) in pg.symbols.iter().enumerate() {
            if !is_protective(prj, s) || s.tag.is_empty() {
                continue;
            }
            let line: BTreeSet<usize> =
                (0..s.pins.len()).filter(|&i| on_line_side(s, i, turned) == Some(true)).filter_map(|i| nl.pin_net.get(&(s.id, i)).copied()).collect();
            let phases: BTreeSet<String> = line.iter().filter_map(|n| mains.get(n).cloned()).collect();
            if phases.is_empty() {
                continue;
            }
            let nets = protected_nets(prj, nl, pi, si, turned);
            if let Some(&i) = places.get(s.tag.as_str()) {
                let c = &mut out[i];
                c.line.extend(line);
                c.nets.extend(nets);
                c.phases.extend(phases);
                continue;
            }
            places.insert(&s.tag, out.len());
            out.push(Feed { device: s.tag.clone(), page: pi, symbol: s.id, line, nets, phases, parent: None, rcd: None });
        }
    }
    out
}

/// The nets of the line side and of the load side of a device.
type Sides = (BTreeSet<usize>, BTreeSet<usize>);

/// The nets of the two sides ([`on_line_side`]) of the devices `tags`, from their symbols on the schematic pages: one
/// walk of the pages for all of them.
fn sides<'a>(prj: &'a Project, nl: &Netlist, tags: &HashSet<&str>, turned: &FeedSides) -> HashMap<&'a str, Sides> {
    let mut out: HashMap<&str, Sides> = HashMap::new();
    for s in prj.pages.iter().filter(|p| prj.analysed(p)).flat_map(|p| p.symbols.iter()).filter(|s| tags.contains(s.tag.as_str())) {
        let (line, load) = out.entry(s.tag.as_str()).or_default();
        for i in 0..s.pins.len() {
            let (Some(line_side), Some(&n)) = (on_line_side(s, i, turned), nl.pin_net.get(&(s.id, i))) else { continue };
            if line_side { line.insert(n) } else { load.insert(n) };
        }
    }
    out
}

/// Sets the device upstream of each feed and the residual current device protecting it:
/// one right before it (its load side on the line side of the feed), or one right after
/// it that takes all of its load (nothing else on its outgoing nets); a feed without one
/// is protected by that of the feed upstream. A residual current device behind a feed
/// that also feeds other circuits past it protects only the circuits behind it. A
/// circuit breaker with a residual current release (RCBO) protects its own circuit.
fn link(prj: &Project, nl: &Netlist, feeds: &mut [Feed], turned: &FeedSides) {
    let mut rcds: Vec<&str> = prj
        .pages
        .iter()
        .filter(|p| prj.analysed(p))
        .flat_map(|p| p.symbols.iter())
        .filter(|s| residual_release(prj, s) && !s.tag.is_empty())
        .map(|s| s.tag.as_str())
        .collect();
    rcds.dedup();
    let tags: HashSet<&str> = rcds.iter().copied().chain(feeds.iter().map(|f| f.device.as_str())).collect();
    let sides = sides(prj, nl, &tags, turned);
    // The feeds by the nets behind them; the residual current devices by tag, by the nets of their line side and the first
    // one by those of its load side.
    let mut fed: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, f) in feeds.iter().enumerate() {
        f.nets.iter().for_each(|&n| fed.entry(n).or_default().push(i));
    }
    let mut by_tag: HashMap<&str, usize> = HashMap::new();
    let mut by_line: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut by_load: HashMap<usize, usize> = HashMap::new();
    for (r, tag) in rcds.iter().copied().enumerate() {
        by_tag.entry(tag).or_insert(r);
        let Some((line, load)) = sides.get(tag) else { continue };
        line.iter().for_each(|&n| by_line.entry(n).or_default().push(r));
        load.iter().for_each(|&n| {
            by_load.entry(n).or_insert(r);
        });
    }
    // Only the feed itself and `rcd` on the nets.
    let alone = |nets: &BTreeSet<usize>, own: &str, rcd: &str| {
        nets.iter().filter_map(|&n| nl.nets.get(n)).flat_map(|net| net.pins.iter()).all(|p| {
            let s = &prj.pages[p.page].symbols[p.sym];
            s.tag.is_empty() || s.tag == own || s.tag == rcd
        })
    };
    // The first of the list that fits, each time.
    let found = feeds.iter().enumerate().map(|(i, c)| {
        let parent = c.line.iter().filter_map(|n| fed.get(n)?.iter().copied().find(|&j| j != i)).min();
        let before = || c.line.iter().filter_map(|n| by_load.get(n).copied()).min();
        let after = || {
            let out = &sides.get(c.device.as_str())?.1;
            let near: BTreeSet<usize> = out.iter().filter_map(|n| by_line.get(n)).flatten().copied().collect();
            near.into_iter().find(|&r| alone(out, &c.device, rcds[r]))
        };
        let rcd = by_tag.get(c.device.as_str()).copied().or_else(before).or_else(after).map(|r| rcds[r].to_string());
        (parent, rcd)
    });
    let found: Vec<(Option<usize>, Option<String>)> = found.collect();
    for (f, (parent, rcd)) in feeds.iter_mut().zip(found) {
        f.parent = parent;
        f.rcd = rcd;
    }
    // A residual current device upstream protects the devices below it.
    for i in 0..feeds.len() {
        let mut p = feeds[i].parent;
        let mut depth = 0;
        while let (Some(j), None, true) = (p, &feeds[i].rcd, depth < feeds.len()) {
            feeds[i].rcd = feeds[j].rcd.clone();
            p = feeds[j].parent;
            depth += 1;
        }
    }
}

/// Every protective device fed from the mains, also those whose parts give no
/// protection data, with the device upstream and the residual current device.
pub fn feeds(prj: &Project, nl: &Netlist) -> Vec<Feed> {
    let turned = fed_at_even(prj, nl);
    let mut out = gather(prj, nl, &turned);
    link(prj, nl, &mut out, &turned);
    out
}

/// The protective devices fed from the mains with their circuits, in schematic order.
pub fn circuits(prj: &Project, nl: &Netlist) -> Vec<Circuit> {
    let _symbols = crate::ratings::keep_symbols(prj);
    let turned = fed_at_even(prj, nl);
    circuits_of(prj, nl, gather(prj, nl, &turned), &turned)
}

/// [`feeds`] and [`circuits`] together: the devices without protection data are in the first only.
pub fn network(prj: &Project, nl: &Netlist) -> (Vec<Feed>, Vec<Circuit>) {
    let _symbols = crate::ratings::keep_symbols(prj);
    let turned = fed_at_even(prj, nl);
    let mut feeds = gather(prj, nl, &turned);
    let circuits = circuits_of(prj, nl, feeds.clone(), &turned);
    if circuits.len() < feeds.len() {
        link(prj, nl, &mut feeds, &turned);
    } else {
        for (f, c) in feeds.iter_mut().zip(&circuits) {
            (f.parent, f.rcd) = (c.parent, c.rcd.clone());
        }
    }
    (feeds, circuits)
}

fn circuits_of(prj: &Project, nl: &Netlist, feeds: Vec<Feed>, turned: &FeedSides) -> Vec<Circuit> {
    let (mut kept, mut protections) = (Vec::new(), Vec::new());
    for f in feeds {
        if let Some(p) = crate::protection::of_device(prj, &f.device) {
            kept.push(f);
            protections.push(p);
        }
    }
    link(prj, nl, &mut kept, turned);
    kept.into_iter()
        .zip(protections)
        .map(|(f, protection)| Circuit {
            residual: f.rcd.as_deref().map(|tag| residual_current(prj, tag)),
            rcd: f.rcd,
            device: f.device,
            page: f.page,
            symbol: f.symbol,
            protection,
            line: f.line,
            nets: f.nets,
            phases: f.phases,
            parent: f.parent,
        })
        .collect()
}

/// Value with a unit from a text: the number before `unit` ("0.75 kW" → 0.75 for "kW").
pub fn value_with_unit(text: &str, unit: &str) -> Option<f32> {
    let mut rest = text;
    while let Some(i) = rest.find(unit) {
        let before = rest[..i].trim_end();
        let after = &rest[i + unit.len()..];
        let num: String = before.chars().rev().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',').collect::<Vec<_>>().into_iter().rev().collect();
        let starts_word = before.len() == num.len() || !before[..before.len() - num.len()].ends_with(|c: char| c.is_alphanumeric());
        if !num.is_empty() && starts_word && !after.starts_with(|c: char| c.is_alphabetic()) {
            if let Ok(v) = num.replace(',', ".").parse() {
                return Some(v);
            }
        }
        rest = after;
    }
    None
}

/// Behaviour of [`Conditions`] that needs more than the model.
pub trait ConditionsExt {
    /// Factor applied to the current-carrying capacity of the table.
    fn factor(&self) -> f32;
    /// The part of it for the circuits bunched together.
    fn grouping(&self) -> f32;
}

impl ConditionsExt for Conditions {
    fn factor(&self) -> f32 {
        let tmax = self.insulation.max_temperature();
        let temp = ((tmax - self.ambient).max(0.0) / (tmax - 40.0)).sqrt();
        let insulation = match self.insulation {
            Insulation::Pvc => 1.0,
            Insulation::Xlpe => 1.2,
        };
        let material = match self.material {
            Material::Copper => 1.0,
            Material::Aluminium => 0.78,
        };
        temp * insulation * material * self.grouping()
    }

    fn grouping(&self) -> f32 {
        // Between two numbers of the table the factor of the larger one, above the table its last.
        GROUPING.iter().find(|g| self.grouped <= g.0).unwrap_or(&GROUPING[GROUPING.len() - 1]).1
    }
}

/// Rated diversity factor of IEC 61439-1, table 101, by the number of circuits.
pub fn rated_diversity(circuits: usize) -> f32 {
    match circuits {
        0 | 1 => 1.0,
        2 | 3 => 0.9,
        4 | 5 => 0.8,
        6..=9 => 0.7,
        _ => 0.6,
    }
}

/// The diversity factor of `circuits` circuits: the one of the project, otherwise the
/// rated one ([`rated_diversity`]).
pub fn diversity(el: &Electrical, circuits: usize) -> f32 {
    if el.diversity > 0.0 {
        el.diversity.min(1.0)
    } else {
        rated_diversity(circuits)
    }
}
